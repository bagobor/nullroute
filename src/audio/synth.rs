//! Procedural sound synthesis for NULL ROUTE.
//!
//! Every sound in the game is generated from code at startup: there are no audio
//! files. This module is deliberately self-contained (it depends only on `std`) so
//! it can be unit-tested and auditioned without the engine.
//!
//! * [`render`] turns a [`SoundId`] into a mono `Vec<f32>` at [`SAMPLE_RATE`].
//!   Each one-shot is deterministic (seeded per sound), peak-normalised to about
//!   0.9, DC-free and faded in/out over a few milliseconds so it never clicks.
//! * [`Drone`] is a real-time ambient bed (one per sector) pulled sample by sample
//!   from the audio thread. Its parameters are smoothed internally, it never
//!   allocates, and it costs a small fraction of a microsecond per sample.

use std::f32::consts::{PI, SQRT_2, TAU};

/// Output sample rate in Hz for every one-shot and drone produced by this module.
pub const SAMPLE_RATE: u32 = 44_100;

const SR: f32 = SAMPLE_RATE as f32;
const DT: f32 = 1.0 / SR;
const TARGET_PEAK: f32 = 0.9;

// ---------------------------------------------------------------------------
// Sound identifiers
// ---------------------------------------------------------------------------

/// Identifiers of every one-shot sound. Keep exactly these variants and this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundId {
    /// Sidearm "packet" bolt: fast downward sweep with a low thump.
    Ping,
    /// Trigger pulled with no energy: tiny dull click.
    DryFire,
    /// Spread weapon: heavy noise burst, thump and crackle tail.
    Frag,
    /// Charged beam release: crack, resonant zap, metallic ring.
    Checksum,
    /// Beam charging: rising tone with growing vibrato and buzz.
    Charge,
    /// Quarantine grenade leaving the launcher: hollow thunk.
    QuarantineLaunch,
    /// Quarantine field deploying: swelling hum with electric fizz.
    QuarantineDeploy,
    /// Shot hitting level geometry: gritty metallic tick.
    ImpactWall,
    /// Shot hitting malicious code: bitcrushed digital squelch.
    ImpactFlesh,
    /// Enemy disintegrating: descending glitch arpeggio and noise.
    EnemyDeath,
    /// Player damaged: distorted low buzz and static.
    PlayerHurt,
    /// Player dash: band-passed noise whoosh.
    Dash,
    /// Sonar-like scan pulse: resonant ping with a long echo tail.
    Scan,
    /// Action refused: two-tone low error buzz.
    Denied,
    /// Worm tell: rapid irregular high digital chirps.
    WormChitter,
    /// Worm attack: short snap.
    WormBite,
    /// Trojan unmasking: friendly chime twisting into a mechanical screech.
    TrojanReveal,
    /// Enemy projectile: warbling FM "glob".
    EnemyShot,
    /// Ransomware lock: heavy chain clank with a low ominous chime.
    Lock,
    /// Ransomware lock released: rising chime.
    Unlock,
    /// Rootkit strike warning: rising whispery hiss with a sub swell.
    RootkitWindup,
    /// Rootkit tell: quiet breathy whisper with formant resonances.
    RootkitWhisper,
    /// Logic bomb countdown tick.
    Tick,
    /// Logic bomb countdown tick near detonation: higher and tenser.
    TickFast,
    /// Large explosion: pitch-dropping boom, noise body, crackle tail.
    Explosion,
    /// Repair pickup: warm rising two-note chime.
    PickupRepair,
    /// Cycles (currency/ammo) pickup: bright rising sparkle.
    PickupCycles,
    /// Key pickup: three-note authoritative chime.
    PickupKey,
    /// Log terminal opened: soft data-blip sequence.
    LogOpen,
    /// Door opening: hydraulic hiss and motor whirr.
    DoorOpen,
    /// Door closing: heavy thud.
    DoorClose,
    /// Patch upload started: ascending compile arpeggio.
    PatchStart,
    /// Patch progress beep.
    PatchBeep,
    /// Sector sealed: resolving major chord swell and whoosh.
    Seal,
    /// Ambush stinger: harsh dissonant cluster stab.
    Stinger,
    /// System error: two-tone beep.
    ErrorBeep,
    /// Menu cursor moved: soft tick.
    UiMove,
    /// Menu item confirmed: clean blip.
    UiConfirm,
    /// Zero-day boss roar: layered, formant-swept growl.
    BossRoar,
    /// Boss phase change: descending glitch sweep and boom.
    BossPhase,
    /// Teleport: reversed-sounding swelling zip that cuts off.
    Teleport,
    /// Sector gate opening: deep clunks and rising mechanism tone.
    GateOpen,
    /// Ambush flank: a scrabbling burst of digital clicks over a short hiss, played
    /// where enemies arrive behind the player so the ear can place them.
    Flank,
}

impl SoundId {
    /// Every variant, in declaration order.
    pub const ALL: [SoundId; 43] = [
        SoundId::Ping,
        SoundId::DryFire,
        SoundId::Frag,
        SoundId::Checksum,
        SoundId::Charge,
        SoundId::QuarantineLaunch,
        SoundId::QuarantineDeploy,
        SoundId::ImpactWall,
        SoundId::ImpactFlesh,
        SoundId::EnemyDeath,
        SoundId::PlayerHurt,
        SoundId::Dash,
        SoundId::Scan,
        SoundId::Denied,
        SoundId::WormChitter,
        SoundId::WormBite,
        SoundId::TrojanReveal,
        SoundId::EnemyShot,
        SoundId::Lock,
        SoundId::Unlock,
        SoundId::RootkitWindup,
        SoundId::RootkitWhisper,
        SoundId::Tick,
        SoundId::TickFast,
        SoundId::Explosion,
        SoundId::PickupRepair,
        SoundId::PickupCycles,
        SoundId::PickupKey,
        SoundId::LogOpen,
        SoundId::DoorOpen,
        SoundId::DoorClose,
        SoundId::PatchStart,
        SoundId::PatchBeep,
        SoundId::Seal,
        SoundId::Stinger,
        SoundId::ErrorBeep,
        SoundId::UiMove,
        SoundId::UiConfirm,
        SoundId::BossRoar,
        SoundId::BossPhase,
        SoundId::Teleport,
        SoundId::GateOpen,
        SoundId::Flank,
    ];
}

/// Renders one sound to mono samples at [`SAMPLE_RATE`].
///
/// The result is deterministic, peak-normalised to about 0.9, free of NaN/inf,
/// and starts and ends at zero.
pub fn render(id: SoundId) -> Vec<f32> {
    let raw = match id {
        SoundId::Ping => ping(),
        SoundId::DryFire => dry_fire(),
        SoundId::Frag => frag(),
        SoundId::Checksum => checksum(),
        SoundId::Charge => charge(),
        SoundId::QuarantineLaunch => quarantine_launch(),
        SoundId::QuarantineDeploy => quarantine_deploy(),
        SoundId::ImpactWall => impact_wall(),
        SoundId::ImpactFlesh => impact_flesh(),
        SoundId::EnemyDeath => enemy_death(),
        SoundId::PlayerHurt => player_hurt(),
        SoundId::Dash => dash(),
        SoundId::Scan => scan(),
        SoundId::Denied => denied(),
        SoundId::WormChitter => worm_chitter(),
        SoundId::WormBite => worm_bite(),
        SoundId::TrojanReveal => trojan_reveal(),
        SoundId::EnemyShot => enemy_shot(),
        SoundId::Lock => lock(),
        SoundId::Unlock => unlock(),
        SoundId::RootkitWindup => rootkit_windup(),
        SoundId::RootkitWhisper => rootkit_whisper(),
        SoundId::Tick => tick(1.0, 0.08, 0.0),
        SoundId::TickFast => tick(1.45, 0.07, 1.0),
        SoundId::Explosion => explosion(),
        SoundId::PickupRepair => pickup_repair(),
        SoundId::PickupCycles => pickup_cycles(),
        SoundId::PickupKey => pickup_key(),
        SoundId::LogOpen => log_open(),
        SoundId::DoorOpen => door_open(),
        SoundId::DoorClose => door_close(),
        SoundId::PatchStart => patch_start(),
        SoundId::PatchBeep => patch_beep(),
        SoundId::Seal => seal(),
        SoundId::Stinger => stinger(),
        SoundId::ErrorBeep => error_beep(),
        SoundId::UiMove => ui_move(),
        SoundId::UiConfirm => ui_confirm(),
        SoundId::BossRoar => boss_roar(),
        SoundId::BossPhase => boss_phase(),
        SoundId::Teleport => teleport(),
        SoundId::GateOpen => gate_open(),
        SoundId::Flank => flank(),
    };
    finish(raw)
}

// ---------------------------------------------------------------------------
// DSP building blocks
// ---------------------------------------------------------------------------

/// SplitMix64: tiny, fast, deterministic, good enough for audio noise.
#[derive(Clone)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed ^ 0x6A09_E667_F3BC_C908)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1).
    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 * (1.0 / 16_777_216.0)
    }

    /// Uniform in [-1, 1).
    fn bi(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    /// Uniform in [a, b).
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}

/// Phase accumulator oscillator (phase in [0, 1)).
#[derive(Clone, Copy, Default)]
struct Osc {
    p: f32,
}

impl Osc {
    fn tick(&mut self, hz: f32) -> f32 {
        let p = self.p;
        self.p += hz * DT;
        self.p -= self.p.floor();
        p
    }

    fn sin(&mut self, hz: f32) -> f32 {
        sin_p(self.tick(hz))
    }

    fn saw(&mut self, hz: f32) -> f32 {
        let dt = (hz * DT).abs().clamp(1e-6, 0.5);
        let p = self.tick(hz);
        2.0 * p - 1.0 - poly_blep(p, dt)
    }

    fn sqr(&mut self, hz: f32, pw: f32) -> f32 {
        let dt = (hz * DT).abs().clamp(1e-6, 0.5);
        let p = self.tick(hz);
        let mut s = if p < pw { 1.0 } else { -1.0 };
        s += poly_blep(p, dt);
        let q = p + 1.0 - pw;
        s -= poly_blep(q - q.floor(), dt);
        s
    }
}

fn sin_p(p: f32) -> f32 {
    (p * TAU).sin()
}

/// Triangle from a phase, starting at zero.
fn tri_p(p: f32) -> f32 {
    let q = p + 0.25;
    1.0 - 4.0 * (q - q.floor() - 0.5).abs()
}

fn poly_blep(p: f32, dt: f32) -> f32 {
    if p < dt {
        let x = p / dt;
        2.0 * x - x * x - 1.0
    } else if p > 1.0 - dt {
        let x = (p - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}

/// Fixed-frequency sine at absolute time `t`.
fn sin_t(hz: f32, t: f32) -> f32 {
    (TAU * hz * t).sin()
}

/// One-pole low-pass (and derived high-pass).
#[derive(Clone, Copy, Default)]
struct OnePole(f32);

impl OnePole {
    fn lp(&mut self, x: f32, hz: f32) -> f32 {
        let a = 1.0 - (-TAU * hz / SR).exp();
        self.0 += a * (x - self.0);
        self.0
    }

    fn hp(&mut self, x: f32, hz: f32) -> f32 {
        x - self.lp(x, hz)
    }
}

/// Outputs of one state-variable filter step.
struct SvfOut {
    lp: f32,
    /// Band-pass normalised to unity gain at the centre frequency.
    bp: f32,
}

/// Topology-preserving (Simper) state-variable filter: stable under fast sweeps.
#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    fn run(&mut self, x: f32, hz: f32, q: f32) -> SvfOut {
        let g = (PI * hz.clamp(20.0, SR * 0.45) / SR).tan();
        let k = 1.0 / q.max(0.1);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        SvfOut { lp: v2, bp: v1 * k }
    }

    fn lp(&mut self, x: f32, hz: f32, q: f32) -> f32 {
        self.run(x, hz, q).lp
    }

    fn bp(&mut self, x: f32, hz: f32, q: f32) -> f32 {
        self.run(x, hz, q).bp
    }
}

/// Sample-rate reducer and amplitude quantiser.
#[derive(Clone, Copy)]
struct Crush {
    held: f32,
    count: f32,
}

impl Default for Crush {
    fn default() -> Self {
        Crush {
            held: 0.0,
            count: f32::MAX,
        }
    }
}

impl Crush {
    /// `hold`: samples per held value (>= 1). `levels`: quantisation steps per unit.
    fn run(&mut self, x: f32, hold: f32, levels: f32) -> f32 {
        self.count += 1.0;
        if self.count >= hold {
            self.count = 0.0;
            let lv = levels.max(1.0);
            self.held = (x * lv).round() / lv;
        }
        self.held
    }
}

/// Random tiny clicks at a given density, high-passed.
#[derive(Clone, Copy, Default)]
struct Crackle {
    v: f32,
    hp: OnePole,
}

impl Crackle {
    fn run(&mut self, rng: &mut Rng, per_sec: f32, hp_hz: f32) -> f32 {
        if rng.unit() < per_sec * DT {
            self.v += rng.bi();
        }
        self.v *= 0.55;
        self.hp.hp(self.v, hp_hz)
    }
}

/// Random sample-and-hold value updated `hz` times per second, linearly smoothed.
#[derive(Clone, Copy, Default)]
struct SampleHold {
    phase: Osc,
    from: f32,
    to: f32,
}

impl SampleHold {
    fn run(&mut self, rng: &mut Rng, hz: f32) -> f32 {
        let before = self.phase.p;
        let p = self.phase.tick(hz);
        if self.phase.p < before {
            self.from = self.to;
            self.to = rng.bi();
        }
        self.from + (self.to - self.from) * p.min(1.0)
    }
}

fn synth(dur: f32, mut f: impl FnMut(f32) -> f32) -> Vec<f32> {
    let n = (dur * SR).round() as usize;
    (0..n).map(|i| f(i as f32 * DT)).collect()
}

fn decay(t: f32, tau: f32) -> f32 {
    if t < 0.0 { 0.0 } else { (-t / tau).exp() }
}

/// Linear attack then exponential decay; zero before `t = 0`.
fn ad(t: f32, attack: f32, tau: f32) -> f32 {
    if t < 0.0 {
        0.0
    } else if t < attack {
        t / attack
    } else {
        (-(t - attack) / tau).exp()
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let u = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Smooth on/off gate between `start` and `end` with `ramp`-second edges.
fn gate(t: f32, start: f32, end: f32, ramp: f32) -> f32 {
    smoothstep(start, start + ramp, t) * (1.0 - smoothstep(end - ramp, end, t))
}

/// Raised-sine hump over [a, b], zero outside.
fn hump(t: f32, a: f32, b: f32) -> f32 {
    if t <= a || t >= b {
        0.0
    } else {
        let s = (PI * (t - a) / (b - a)).sin();
        s * s
    }
}

/// Exponential frequency sweep from `f0` to `f1` as `u` goes 0 → 1.
fn sweep(f0: f32, f1: f32, u: f32) -> f32 {
    f0 * (f1 / f0).powf(u.clamp(0.0, 1.0))
}

/// Sum of exponentially decaying sines `(hz, amp, tau)` at time `t` (modal synthesis).
fn modal(t: f32, modes: &[(f32, f32, f32)]) -> f32 {
    if t < 0.0 {
        return 0.0;
    }
    modes
        .iter()
        .map(|&(hz, amp, tau)| amp * sin_t(hz, t) * decay(t, tau))
        .sum()
}

/// Bell-like chime note starting at `t = 0`.
fn chime(t: f32, hz: f32, tau: f32) -> f32 {
    if t < 0.0 {
        return 0.0;
    }
    let a = (t / 0.003).min(1.0);
    a * (sin_t(hz, t) * decay(t, tau)
        + 0.4 * sin_t(2.0 * hz, t) * decay(t, tau * 0.6)
        + 0.15 * sin_t(3.0 * hz, t) * decay(t, tau * 0.4)
        + 0.1 * sin_t(4.16 * hz, t) * decay(t, tau * 0.25))
}

/// Naive saw from absolute time (only for heavily filtered layers).
fn saw_t(hz: f32, t: f32) -> f32 {
    let p = hz * t;
    2.0 * (p - p.floor()) - 1.0
}

/// Cheap bounded soft clipper (Padé tanh approximation), output in [-1, 1].
fn soft_clip(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

/// Feedback echo in place: `v[i] += feedback * lowpass(v[i - delay])`.
fn echo(v: &mut [f32], delay: f32, feedback: f32, damp_hz: f32) {
    let d = ((delay * SR) as usize).max(1);
    let mut lp = OnePole::default();
    for i in d..v.len() {
        let fb = lp.lp(v[i - d], damp_hz);
        v[i] += feedback * fb;
    }
}

/// Small Schroeder/Freeverb-style reverb; returns the wet signal only.
fn reverb(input: &[f32], feedback: f32, damp: f32) -> Vec<f32> {
    const COMBS: [usize; 6] = [1116, 1188, 1277, 1356, 1422, 1491];
    const ALLPASSES: [usize; 3] = [556, 441, 341];
    let mut out = vec![0.0f32; input.len()];
    for &len in &COMBS {
        let mut buf = vec![0.0f32; len];
        let mut idx = 0;
        let mut store = 0.0f32;
        for (o, &x) in out.iter_mut().zip(input) {
            let y = buf[idx];
            store = y * (1.0 - damp) + store * damp;
            buf[idx] = x + store * feedback;
            idx += 1;
            if idx == len {
                idx = 0;
            }
            *o += y;
        }
    }
    for &len in &ALLPASSES {
        let mut buf = vec![0.0f32; len];
        let mut idx = 0;
        for o in out.iter_mut() {
            let b = buf[idx];
            let y = b - *o;
            buf[idx] = *o + b * 0.5;
            idx += 1;
            if idx == len {
                idx = 0;
            }
            *o = y;
        }
    }
    let g = 1.0 / COMBS.len() as f32;
    out.iter_mut().for_each(|s| *s *= g);
    out
}

/// Squared fade-out over the last `secs` seconds (for long tails).
fn fade_tail(v: &mut [f32], secs: f32) {
    let len = v.len();
    let n = ((secs * SR) as usize).min(len);
    if n == 0 {
        return;
    }
    for (i, s) in v[len - n..].iter_mut().enumerate() {
        let u = 1.0 - i as f32 / n as f32;
        *s *= u * u;
    }
}

/// Sanitise, remove DC, apply click-free fades and peak-normalise.
fn finish(mut v: Vec<f32>) -> Vec<f32> {
    let (mut x1, mut y1) = (0.0f32, 0.0f32);
    for s in v.iter_mut() {
        let x = if s.is_finite() {
            s.clamp(-64.0, 64.0)
        } else {
            0.0
        };
        let y = x - x1 + 0.9995 * y1;
        x1 = x;
        y1 = y;
        *s = y;
    }
    let len = v.len();
    let fade_in = ((0.0015 * SR) as usize).min(len / 2);
    let fade_out = ((0.006 * SR) as usize).min(len / 2);
    for (i, s) in v.iter_mut().take(fade_in).enumerate() {
        let u = i as f32 / fade_in as f32;
        *s *= 0.5 - 0.5 * (PI * u).cos();
    }
    for (i, s) in v.iter_mut().skip(len - fade_out).enumerate() {
        let u = 1.0 - (i + 1) as f32 / fade_out as f32;
        *s *= 0.5 - 0.5 * (PI * u).cos();
    }
    let peak = v.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 1e-9 {
        let g = TARGET_PEAK / peak;
        v.iter_mut().for_each(|s| *s *= g);
    }
    v
}

// ---------------------------------------------------------------------------
// Weapons
// ---------------------------------------------------------------------------

fn ping() -> Vec<f32> {
    let mut rng = Rng::new(0x01);
    let (mut body, mut thump) = (Osc::default(), Osc::default());
    let (mut hp, mut lp) = (OnePole::default(), OnePole::default());
    synth(0.18, |t| {
        let f = 300.0 + 1500.0 * decay(t, 0.022);
        let p = body.tick(f);
        let tone = (0.75 * sin_p(p) + 0.25 * tri_p(p)) * ad(t, 0.001, 0.05);
        let th = thump.sin(78.0 + 70.0 * decay(t, 0.008)) * ad(t, 0.002, 0.03);
        let click = hp.hp(rng.bi(), 2500.0) * decay(t, 0.003);
        lp.lp(
            (1.2 * (0.8 * tone + 0.9 * th + 0.45 * click)).tanh(),
            7000.0,
        )
    })
}

fn dry_fire() -> Vec<f32> {
    let mut rng = Rng::new(0x02);
    let (mut bp, mut o, mut lp) = (Svf::default(), Osc::default(), OnePole::default());
    synth(0.04, |t| {
        let n = bp.bp(rng.bi(), 1700.0, 2.5) * decay(t, 0.003);
        let k = o.sin(420.0) * decay(t, 0.007);
        lp.lp(0.8 * n + 0.6 * k, 3000.0)
    })
}

fn frag() -> Vec<f32> {
    let mut rng = Rng::new(0x03);
    let (mut svf, mut o, mut cr) = (Svf::default(), Osc::default(), Crackle::default());
    let mut v = synth(0.5, |t| {
        let n = svf.lp(rng.bi(), 250.0 + 6000.0 * decay(t, 0.07), 0.9) * ad(t, 0.001, 0.11);
        let th = o.sin(55.0 + 110.0 * decay(t, 0.012)) * ad(t, 0.002, 0.1);
        let dens = 1100.0 * decay(t, 0.18) * smoothstep(0.0, 0.03, t);
        let c = cr.run(&mut rng, dens, 1500.0) * (0.4 + 0.6 * smoothstep(0.02, 0.1, t));
        (1.6 * (1.1 * n + th + 0.7 * c)).tanh()
    });
    fade_tail(&mut v, 0.1);
    v
}

fn checksum() -> Vec<f32> {
    let mut rng = Rng::new(0x04);
    let (mut hp, mut saw, mut bp, mut zap) = (
        OnePole::default(),
        Osc::default(),
        Svf::default(),
        Osc::default(),
    );
    let ring_hz = 1318.5;
    let mut v = synth(0.9, |t| {
        let crack = hp.hp(rng.bi(), 3000.0) * decay(t, 0.005) * 1.2;
        let s = saw.saw(sweep(900.0, 70.0, t / 0.5));
        let z = bp.bp(s, sweep(5000.0, 250.0, t / 0.55), 7.0) * ad(t, 0.001, 0.22) * 1.6;
        let fm = zap.sin(200.0 + 2200.0 * decay(t, 0.08)) * decay(t, 0.12) * 0.35;
        let ring = modal(
            t,
            &[
                (ring_hz, 0.35, 0.45),
                (ring_hz * 2.756, 0.2, 0.3),
                (ring_hz * 5.404, 0.12, 0.16),
                (ring_hz * 8.933, 0.06, 0.09),
            ],
        );
        (1.3 * (crack + z + fm + ring)).tanh()
    });
    fade_tail(&mut v, 0.15);
    v
}

fn charge() -> Vec<f32> {
    let dur = 0.85;
    let (mut vib, mut o, mut sub, mut lp) = (
        Osc::default(),
        Osc::default(),
        Osc::default(),
        Svf::default(),
    );
    synth(dur, |t| {
        let u = t / dur;
        let vb = vib.sin(5.0 + 14.0 * u) * (0.002 + 0.03 * u * u);
        let f = sweep(200.0, 900.0, u) * (1.0 + vb);
        let p = o.tick(f);
        let tone = sin_p(p) * (1.0 - 0.7 * u) + (2.0 * p - 1.0) * (0.15 + 0.5 * u);
        let buzz = lp.lp(tone, 1200.0 + 4000.0 * u, 0.9) + 0.2 * u * sub.sin(f * 0.5);
        (1.4 * buzz * (0.35 + 0.65 * u)).tanh()
    })
}

fn quarantine_launch() -> Vec<f32> {
    let mut rng = Rng::new(0x06);
    let (mut o, mut lp) = (Osc::default(), OnePole::default());
    let d = (SR / 210.0) as usize;
    let mut line = vec![0.0f32; d];
    let mut idx = 0;
    let mut damp = OnePole::default();
    let mut v = synth(0.25, |t| {
        let thunk = o.sin(85.0 + 75.0 * decay(t, 0.05)) * ad(t, 0.002, 0.05);
        let n = lp.lp(rng.bi(), 1500.0) * decay(t, 0.006);
        let x = thunk + 1.5 * n;
        let y = line[idx];
        line[idx] = x + 0.75 * damp.lp(y, 2500.0);
        idx = (idx + 1) % d;
        x + 0.8 * y
    });
    fade_tail(&mut v, 0.06);
    v
}

fn quarantine_deploy() -> Vec<f32> {
    let mut rng = Rng::new(0x07);
    let (mut saw, mut s2, mut s3, mut buzz) = (
        Osc::default(),
        Osc::default(),
        Osc::default(),
        Osc::default(),
    );
    let (mut lp, mut cr, mut sh, mut hiss_hp) = (
        Svf::default(),
        Crackle::default(),
        SampleHold::default(),
        OnePole::default(),
    );
    synth(1.2, |t| {
        let swell = smoothstep(0.0, 0.45, t) * (1.0 - smoothstep(0.85, 1.2, t));
        let hum_src = 0.5 * saw.saw(58.0) + 0.3 * s2.sin(116.0) + 0.15 * s3.sin(174.5);
        let hum = lp.lp(hum_src, 500.0, 0.8) * (1.0 + 0.25 * sin_t(7.5, t));
        let g = sh.run(&mut rng, 25.0);
        let gate_on = smoothstep(-0.2, 0.4, g);
        let fizz = cr.run(&mut rng, 300.0 + 2500.0 * swell * gate_on, 2500.0);
        let hiss = hiss_hp.hp(rng.bi(), 4000.0) * gate_on * 0.25;
        let zap = buzz.sqr(116.0, 0.3) * 0.08 * gate_on;
        (1.3 * swell * (hum + 0.9 * fizz + hiss + zap)).tanh()
    })
}

// ---------------------------------------------------------------------------
// Impacts, damage, movement
// ---------------------------------------------------------------------------

fn impact_wall() -> Vec<f32> {
    let mut rng = Rng::new(0x08);
    let (mut bp, mut cr) = (Svf::default(), Crush::default());
    synth(0.12, |t| {
        let n = bp.bp(rng.bi(), 2600.0, 1.5) * decay(t, 0.006) * 1.4;
        let metal = modal(
            t,
            &[
                (1870.0, 0.25, 0.03),
                (2950.0, 0.18, 0.022),
                (4130.0, 0.12, 0.015),
            ],
        );
        let knock = sin_t(190.0, t) * decay(t, 0.012) * 0.6;
        cr.run(n + metal + knock, 2.0, 20.0)
    })
}

fn impact_flesh() -> Vec<f32> {
    let mut rng = Rng::new(0x09);
    let (mut o, mut svf, mut cr) = (Osc::default(), Svf::default(), Crush::default());
    synth(0.15, |t| {
        let src = 0.6 * o.saw(110.0 + 700.0 * decay(t, 0.03)) + 0.5 * rng.bi();
        let y = svf.lp(src, 300.0 + 3500.0 * decay(t, 0.035), 5.0);
        cr.run(y * ad(t, 0.002, 0.045), 3.0, 14.0)
    })
}

fn enemy_death() -> Vec<f32> {
    let dur = 0.6;
    let mut rng = Rng::new(0x0A);
    // Schedule a descending, stuttering arpeggio.
    let mut notes: Vec<(f32, f32, f32)> = Vec::new();
    let (mut at, mut semis) = (0.0f32, 0.0f32);
    while at < 0.48 {
        if rng.unit() > 0.15 {
            let hz = 1400.0 * 2f32.powf(-semis / 12.0);
            notes.push((at, hz, rng.range(0.03, 0.06)));
        }
        semis += [1.0, 2.0, 3.0, 5.0, 7.0][(rng.unit() * 5.0) as usize % 5];
        at += rng.range(0.03, 0.055);
    }
    let mut oscs = vec![Osc::default(); notes.len()];
    let (mut bp, mut cr) = (Svf::default(), Crush::default());
    let mut v = synth(dur, |t| {
        let u = t / dur;
        let mut arp = 0.0;
        for (&(start, hz, len), o) in notes.iter().zip(oscs.iter_mut()) {
            let lt = t - start;
            if (0.0..len).contains(&lt) {
                arp += o.sqr(hz, 0.5) * decay(lt, len * 0.5) * (1.0 - u);
            }
        }
        let noise = bp.bp(rng.bi(), sweep(4000.0, 500.0, u), 1.2) * hump(t, 0.0, 0.5) * 1.2;
        let x = 0.5 * arp + noise;
        cr.run(x, 1.0 + 9.0 * u, 40.0 - 34.0 * u)
    });
    fade_tail(&mut v, 0.08);
    v
}

fn player_hurt() -> Vec<f32> {
    let dur = 0.35;
    let mut rng = Rng::new(0x0B);
    let (mut a, mut b, mut lp) = (Osc::default(), Osc::default(), Svf::default());
    let (mut sh, mut hp) = (SampleHold::default(), OnePole::default());
    synth(dur, |t| {
        let f = sweep(95.0, 62.0, t / dur);
        let buzz = lp.lp(
            (4.0 * 0.5 * (a.saw(f) + b.saw(f * 1.031))).tanh(),
            1400.0,
            1.0,
        );
        let g = if sh.run(&mut rng, 40.0) > -0.2 {
            1.0
        } else {
            0.25
        };
        let stat = hp.hp(rng.bi(), 1800.0) * g * decay(t, 0.08);
        let alarm = (sin_t(830.0, t) + sin_t(880.0, t)) * 0.12 * ad(t, 0.004, 0.1);
        (1.2 * (buzz * ad(t, 0.003, 0.14) + 0.7 * stat + alarm)).tanh()
    })
}

fn dash() -> Vec<f32> {
    let dur = 0.25;
    let mut rng = Rng::new(0x0C);
    let (mut bp, mut lp) = (Svf::default(), OnePole::default());
    synth(dur, |t| {
        let shape = (PI * (t / dur).powf(0.7)).sin().max(0.0);
        let n = rng.bi();
        let w = bp.bp(n, 500.0 + 4000.0 * shape * shape, 1.8);
        let body = lp.lp(n, 300.0) * 0.8;
        (w + body) * shape.powf(1.5)
    })
}

// ---------------------------------------------------------------------------
// Player abilities and feedback
// ---------------------------------------------------------------------------

fn scan() -> Vec<f32> {
    let mut rng = Rng::new(0x0D);
    let mut hp = OnePole::default();
    let mut dry = synth(2.5, |t| {
        let env = ad(t, 0.0015, 0.22);
        let tone = sin_t(1000.0, t) + 0.45 * sin_t(2000.0, t) * decay(t, 0.15);
        let shimmer = 0.12 * (sin_t(1003.0, t) + 0.8 * sin_t(1059.5, t)) * ad(t, 0.01, 0.6);
        let click = hp.hp(rng.bi(), 3000.0) * decay(t, 0.0015) * 0.3;
        tone * env + shimmer + click
    });
    echo(&mut dry, 0.27, 0.42, 3500.0);
    echo(&mut dry, 0.41, 0.3, 2500.0);
    let wet = reverb(&dry, 0.86, 0.35);
    let mut v: Vec<f32> = dry.iter().zip(&wet).map(|(d, w)| d + 0.45 * w).collect();
    fade_tail(&mut v, 0.6);
    v
}

fn denied() -> Vec<f32> {
    let (mut sq, mut sw, mut lp) = (Osc::default(), Osc::default(), OnePole::default());
    synth(0.2, |t| {
        let (f, g) = if t < 0.095 {
            (196.0, gate(t, 0.0, 0.085, 0.004))
        } else {
            (147.0, gate(t, 0.1, 0.2, 0.004))
        };
        let x = 0.5 * sq.sqr(f, 0.5) + 0.5 * sw.saw(f * 1.005);
        (1.5 * lp.lp(x, 1800.0) * g).tanh()
    })
}

// ---------------------------------------------------------------------------
// Enemies
// ---------------------------------------------------------------------------

fn worm_chitter() -> Vec<f32> {
    let dur = 0.4;
    let mut rng = Rng::new(0x0E);
    let mut v = vec![0.0f32; (dur * SR) as usize];
    for _voice in 0..4 {
        let mut at = rng.unit() * 0.03;
        while at < dur - 0.03 {
            let hz = rng.range(2800.0, 7500.0);
            let glide = rng.range(-0.5, 0.6);
            let len = rng.range(0.004, 0.014);
            let mut o = Osc::default();
            let chirp = synth(len, |t| {
                let u = t / len;
                o.sin(hz * (1.0 + glide * u)) * (PI * u).sin()
            });
            let start = (at * SR) as usize;
            let gain = rng.range(0.3, 1.0);
            for (d, s) in v.iter_mut().skip(start).zip(&chirp) {
                *d += s * gain;
            }
            if rng.unit() < 0.4
                && let Some(s) = v.get_mut(start)
            {
                *s += rng.bi() * 0.8;
            }
            // Irregular rhythm with occasional rapid bursts.
            at += if rng.unit() < 0.25 {
                rng.range(0.003, 0.006)
            } else {
                rng.range(0.008, 0.03)
            };
        }
    }
    let mut cr = Crush::default();
    for (i, s) in v.iter_mut().enumerate() {
        let t = i as f32 * DT;
        *s = cr.run(*s * gate(t, 0.0, dur, 0.02), 1.0, 24.0);
    }
    v
}

fn worm_bite() -> Vec<f32> {
    let mut rng = Rng::new(0x0F);
    let (mut bp, mut sq) = (Svf::default(), Osc::default());
    synth(0.12, |t| {
        let snap = |tt: f32| decay(tt, 0.003);
        let env = snap(t) + 0.8 * snap(t - 0.025);
        let n = bp.bp(rng.bi(), 3200.0, 3.0) * env * 2.0;
        let jaw = sq.sqr(200.0 + 700.0 * decay(t, 0.012), 0.5) * ad(t, 0.001, 0.012) * 0.5;
        let thud = sin_t(120.0, t) * ad(t, 0.002, 0.025) * 0.7;
        (1.4 * (n + jaw + thud)).tanh()
    })
}

fn trojan_reveal() -> Vec<f32> {
    let dur = 0.7;
    let mut rng = Rng::new(0x10);
    let (mut saw, mut fm, mut bp, mut rat_bp) = (
        Osc::default(),
        Osc::default(),
        Svf::default(),
        Svf::default(),
    );
    let mut ratchet = Osc::default();
    let mut v = synth(dur, |t| {
        let u = t / dur;
        // A friendly chime that drifts out of tune and gets ring-modulated.
        let det = 1.0 + 0.06 * smoothstep(0.12, 0.4, t) * (1.0 + sin_t(9.0, t));
        let bell = chime(t, 1046.5 * det, 0.3) + chime(t, 1318.5 / det, 0.3);
        let m = smoothstep(0.15, 0.35, t);
        let ring = 1.0 - m + m * sin_t(70.0 + 400.0 * u, t);
        let bell = bell * ring * (1.0 - smoothstep(0.25, 0.45, t));
        // The harsh mechanical unfolding.
        let f = 1500.0 * (1.0 + 0.3 * fm.sin(23.0));
        let scr = bp.bp(
            saw.saw(f),
            sweep(1200.0, 3800.0, smoothstep(0.2, 0.6, t)),
            6.0,
        );
        let scr = scr * smoothstep(0.22, 0.38, t) * (1.0 - smoothstep(0.55, 0.7, t)) * 2.0;
        let before = ratchet.p;
        ratchet.tick(25.0 + 90.0 * u);
        let imp = if ratchet.p < before {
            rng.range(0.6, 1.0)
        } else {
            0.0
        };
        let rat = rat_bp.bp(imp, 2200.0, 8.0) * 6.0 * smoothstep(0.2, 0.3, t);
        (1.5 * (0.5 * bell + scr + rat)).tanh()
    });
    fade_tail(&mut v, 0.05);
    v
}

fn enemy_shot() -> Vec<f32> {
    let dur = 0.3;
    let (mut car, mut md, mut lp) = (Osc::default(), Osc::default(), OnePole::default());
    synth(dur, |t| {
        let fc = sweep(330.0, 190.0, t / dur);
        let idx = 2.5 + 1.8 * sin_t(17.0, t);
        let m = md.sin(fc * 1.5);
        let y = (TAU * car.tick(fc) + idx * m).sin();
        let env = ad(t, 0.012, 0.1) * (1.0 - smoothstep(0.22, 0.3, t));
        (1.2 * lp.lp(y, 2200.0) * env).tanh()
    })
}

fn lock() -> Vec<f32> {
    let mut rng = Rng::new(0x12);
    let clanks: Vec<(f32, f32, f32)> = [0.0, 0.045, 0.085, 0.15, 0.21]
        .iter()
        .zip([1.0, 0.7, 0.8, 0.5, 0.4])
        .map(|(&at, g)| (at, g, rng.range(0.92, 1.08)))
        .collect();
    let mut nlp = OnePole::default();
    let mut v = synth(0.5, |t| {
        let n = nlp.hp(rng.bi(), 1000.0);
        let mut chain = 0.0;
        for &(at, g, j) in &clanks {
            let lt = t - at;
            if lt >= 0.0 {
                chain += g
                    * (n * decay(lt, 0.004) * 0.6
                        + modal(
                            lt,
                            &[
                                (620.0 * j, 0.2, 0.06),
                                (1280.0 * j, 0.3, 0.05),
                                (2130.0 * j, 0.25, 0.035),
                                (3480.0 * j, 0.18, 0.02),
                            ],
                        ));
            }
        }
        let thud = sin_t(70.0, t) * ad(t, 0.002, 0.06) * 0.8;
        let ct = t - 0.18;
        let low_chime = if ct > 0.0 {
            (sin_t(196.0, ct) + 0.6 * sin_t(233.1, ct) + 0.3 * sin_t(392.0, ct))
                * ad(ct, 0.005, 0.25)
                * 0.45
        } else {
            0.0
        };
        chain + thud + low_chime
    });
    fade_tail(&mut v, 0.1);
    v
}

fn unlock() -> Vec<f32> {
    let mut rng = Rng::new(0x13);
    let mut bp = Svf::default();
    let mut v = synth(0.5, |t| {
        let click = modal(t, &[(2400.0, 0.3, 0.01), (3700.0, 0.2, 0.008)])
            + rng.bi() * decay(t, 0.002) * 0.3;
        let notes = chime(t - 0.02, 784.0, 0.2)
            + chime(t - 0.09, 1046.5, 0.2)
            + chime(t - 0.16, 1568.0, 0.3);
        let air = bp.bp(rng.bi(), sweep(800.0, 5000.0, t / 0.4), 1.5) * hump(t, 0.0, 0.45) * 0.2;
        click + 0.6 * notes + air
    });
    fade_tail(&mut v, 0.1);
    v
}

fn rootkit_windup() -> Vec<f32> {
    let dur = 0.6;
    let mut rng = Rng::new(0x14);
    let (mut b1, mut b2, mut sub) = (Svf::default(), Svf::default(), Osc::default());
    synth(dur, |t| {
        let u = t / dur;
        let cut = sweep(700.0, 7000.0, u.powf(1.3));
        let n = rng.bi();
        let hiss = (b1.bp(n, cut, 2.5) + 0.6 * b2.bp(n, cut * 0.55, 3.0)) * u.powf(1.6);
        let trem = 1.0 + 0.25 * u * sin_t(9.0, t);
        let s = sub.sin(sweep(40.0, 62.0, u)) * smoothstep(0.0, 1.0, u) * 0.8;
        (1.5 * (hiss * trem * 1.6 + s)).tanh()
    })
}

fn rootkit_whisper() -> Vec<f32> {
    let dur = 1.4;
    let mut rng = Rng::new(0x15);
    let (mut f1, mut f2, mut f3) = (Svf::default(), Svf::default(), Svf::default());
    let (mut hp, mut hiss) = (OnePole::default(), OnePole::default());
    synth(dur, |t| {
        let breath = hump(t, 0.05, 0.62) + 0.8 * hump(t, 0.72, 1.35);
        // Formants glide "ah" -> "ee" on the first breath, "oh" -> "oo" on the second.
        let (a, b, k) = if t < 0.67 {
            (
                [650.0, 1080.0, 2650.0],
                [350.0, 2000.0, 2800.0],
                smoothstep(0.05, 0.62, t),
            )
        } else {
            (
                [500.0, 900.0, 2400.0],
                [300.0, 870.0, 2240.0],
                smoothstep(0.72, 1.35, t),
            )
        };
        let fm = |i: usize| a[i] + (b[i] - a[i]) * k;
        let n = hp.hp(rng.bi(), 300.0);
        let voiced =
            f1.bp(n, fm(0), 6.0) + 0.7 * f2.bp(n, fm(1), 8.0) + 0.4 * f3.bp(n, fm(2), 10.0);
        let air = hiss.hp(n, 4000.0) * 0.15;
        let flutter = 1.0 + 0.2 * sin_t(5.5, t);
        (voiced * 1.5 + air) * breath * flutter
    })
}

// ---------------------------------------------------------------------------
// Logic bombs and explosions
// ---------------------------------------------------------------------------

fn tick(pitch: f32, dur: f32, tense: f32) -> Vec<f32> {
    let mut rng = Rng::new(0x16 + tense as u64);
    let mut hp = OnePole::default();
    synth(dur, |t| {
        let wood = modal(
            t,
            &[(1150.0 * pitch, 0.6, 0.006), (2380.0 * pitch, 0.3, 0.004)],
        );
        let metal = modal(
            t,
            &[
                (3900.0 * pitch, 0.25 + 0.15 * tense, 0.012 + 0.006 * tense),
                (5730.0 * pitch, 0.12 + 0.1 * tense, 0.009),
            ],
        );
        let click = hp.hp(rng.bi(), 2000.0) * decay(t, 0.0008) * 0.5;
        wood + metal + click
    })
}

fn explosion() -> Vec<f32> {
    let mut rng = Rng::new(0x18);
    let (mut boom, mut body, mut r1, mut r2) = (
        Osc::default(),
        Svf::default(),
        OnePole::default(),
        OnePole::default(),
    );
    let mut cr = Crackle::default();
    let mut v = synth(1.8, |t| {
        let b = boom.sin(30.0 + 60.0 * decay(t, 0.14)) * ad(t, 0.002, 0.45) * 1.2;
        let n = rng.bi();
        let nb = body.lp(n, 150.0 + 7000.0 * decay(t, 0.09), 0.8) * ad(t, 0.001, 0.35);
        let rumble = r2.lp(r1.lp(n, 90.0), 90.0) * decay(t, 0.8) * 8.0;
        let dens = 1500.0 * smoothstep(0.03, 0.15, t) * decay(t, 0.35);
        let c = cr.run(&mut rng, dens, 1500.0) * 0.5;
        (1.5 * (b + nb + rumble + c)).tanh()
    });
    fade_tail(&mut v, 0.5);
    v
}

// ---------------------------------------------------------------------------
// Pickups, terminals, doors, patching
// ---------------------------------------------------------------------------

fn pickup_repair() -> Vec<f32> {
    let mut v = synth(0.5, |t| {
        let warm = |tt: f32, hz: f32| {
            chime(tt, hz, 0.25)
                + 0.5 * chime(tt, hz * 1.003, 0.25)
                + 0.1 * tri_p(hz * tt) * ad(tt, 0.004, 0.2)
        };
        warm(t, 659.3) + warm(t - 0.11, 880.0)
    });
    fade_tail(&mut v, 0.1);
    v
}

fn pickup_cycles() -> Vec<f32> {
    const STEPS: [f32; 9] = [1.0, 1.125, 1.25, 1.5, 1.667, 2.0, 2.25, 2.5, 3.0];
    let mut rng = Rng::new(0x1A);
    let mut oscs = [Osc::default(); 9];
    let mut hp = OnePole::default();
    let mut v = synth(0.45, |t| {
        let mut s = 0.0;
        for (i, (step, o)) in STEPS.iter().zip(oscs.iter_mut()).enumerate() {
            let lt = t - i as f32 * 0.028;
            if lt >= 0.0 {
                let hz = 1046.5 * step;
                let tau = if i == STEPS.len() - 1 { 0.12 } else { 0.04 };
                let p = o.tick(hz);
                s += (0.7 * sin_p(p) + 0.2 * tri_p(p * 2.0)) * ad(lt, 0.002, tau);
            }
        }
        let sparkle = hp.hp(rng.bi(), 6000.0) * if rng.unit() < 0.02 { 1.0 } else { 0.1 };
        0.5 * s + sparkle * 0.3 * hump(t, 0.0, 0.4)
    });
    fade_tail(&mut v, 0.08);
    v
}

fn pickup_key() -> Vec<f32> {
    let (mut lp1, mut lp2) = (OnePole::default(), OnePole::default());
    let mut v = synth(0.7, |t| {
        let note = |tt: f32, hz: f32, tau: f32| {
            chime(tt, hz, tau) + 0.35 * saw_t(hz, tt.max(0.0)) * ad(tt, 0.004, tau * 0.6)
        };
        let s = note(t, 523.25, 0.18) + note(t - 0.11, 784.0, 0.18) + note(t - 0.22, 1046.5, 0.35);
        let lt = t - 0.22;
        let support = if lt > 0.0 {
            lp2.lp(saw_t(261.6, lt), 1200.0) * ad(lt, 0.01, 0.3) * 0.6
        } else {
            0.0
        };
        lp1.lp(s, 5000.0) + support
    });
    fade_tail(&mut v, 0.12);
    v
}

fn log_open() -> Vec<f32> {
    const BLIPS: [f32; 7] = [1760.0, 2093.0, 1568.0, 2349.0, 1975.0, 2637.0, 2093.0];
    let mut lp = OnePole::default();
    let mut chirp = Osc::default();
    synth(0.4, |t| {
        let mut s = 0.0;
        for (i, &hz) in BLIPS.iter().enumerate() {
            let lt = t - i as f32 * 0.04;
            if (0.0..0.025).contains(&lt) {
                let p = hz * lt;
                let sq = if p - p.floor() < 0.5 { 1.0 } else { -1.0 };
                s += (sin_t(hz, lt) + 0.3 * sq) * gate(lt, 0.0, 0.025, 0.003);
            }
        }
        let ct = t - 0.3;
        if (0.0..0.08).contains(&ct) {
            s += chirp.sin(sweep(1200.0, 2400.0, ct / 0.08)) * gate(ct, 0.0, 0.08, 0.005);
        }
        lp.lp(s, 3500.0)
    })
}

fn door_open() -> Vec<f32> {
    let dur = 0.8;
    let mut rng = Rng::new(0x1D);
    let (mut bp, mut m1, mut m2, mut mlp, mut clp) = (
        Svf::default(),
        Osc::default(),
        Osc::default(),
        Svf::default(),
        OnePole::default(),
    );
    let mut v = synth(dur, |t| {
        let u = t / dur;
        let n = rng.bi();
        let clunk = sin_t(95.0, t) * ad(t, 0.002, 0.04) + clp.lp(n, 1200.0) * decay(t, 0.01);
        let hiss_env = smoothstep(0.02, 0.08, t) * (1.0 - smoothstep(0.45, 0.8, t));
        let hiss = bp.bp(n, 3800.0 + 1200.0 * u, 1.2) * hiss_env * 0.5;
        let f = 48.0 + 30.0 * smoothstep(0.05, 0.5, t);
        let motor = mlp.lp(m1.saw(f) + 0.5 * m2.saw(2.0 * f), 500.0, 0.9)
            * (1.0 + 0.35 * sin_t(22.0, t))
            * smoothstep(0.05, 0.2, t)
            * (1.0 - smoothstep(0.6, 0.8, t));
        (1.2 * (clunk + hiss + 0.6 * motor)).tanh()
    });
    fade_tail(&mut v, 0.05);
    v
}

fn door_close() -> Vec<f32> {
    let mut rng = Rng::new(0x1E);
    let (mut o, mut lp) = (Osc::default(), OnePole::default());
    let mut v = synth(0.4, |t| {
        let thud = o.sin(38.0 + 32.0 * decay(t, 0.05)) * ad(t, 0.002, 0.1);
        let n = lp.lp(rng.bi(), 700.0) * decay(t, 0.025) * 2.0;
        let metal = modal(
            t,
            &[
                (420.0, 0.15, 0.09),
                (980.0, 0.1, 0.06),
                (1730.0, 0.06, 0.04),
            ],
        );
        let latch = modal(t - 0.06, &[(2600.0, 0.08, 0.01)]);
        (2.0 * (thud + n + metal + latch)).tanh()
    });
    fade_tail(&mut v, 0.08);
    v
}

fn patch_start() -> Vec<f32> {
    const SEMIS: [f32; 12] = [
        0.0, 3.0, 7.0, 10.0, 12.0, 15.0, 19.0, 22.0, 24.0, 27.0, 31.0, 34.0,
    ];
    let mut oscs = [Osc::default(); 12];
    let (mut p1, mut p2, mut padlp, mut lp) = (
        Osc::default(),
        Osc::default(),
        Svf::default(),
        OnePole::default(),
    );
    synth(1.0, |t| {
        let mut s = 0.0;
        for (i, (semi, o)) in SEMIS.iter().zip(oscs.iter_mut()).enumerate() {
            let lt = t - i as f32 * 0.075;
            if lt >= 0.0 {
                let hz = 220.0 * 2f32.powf(semi / 12.0);
                let env = ad(lt, 0.002, 0.05);
                if env > 1e-4 {
                    s += (0.6 * o.sqr(hz, 0.3) + 0.4 * sin_t(hz, lt)) * env;
                }
                s += modal(lt, &[(4200.0, 0.15, 0.002)]);
            }
        }
        let pad = padlp.lp(
            p1.saw(110.0) + p2.saw(110.0 * 1.007),
            200.0 + 1800.0 * t,
            1.2,
        ) * 0.25
            * gate(t, 0.0, 1.0, 0.1);
        lp.lp(0.6 * s, 4000.0) + pad
    })
}

fn patch_beep() -> Vec<f32> {
    synth(0.08, |t| {
        (sin_t(1320.0, t) + 0.15 * sin_t(2640.0, t)) * gate(t, 0.0, 0.08, 0.004)
    })
}

fn seal() -> Vec<f32> {
    const SUS4: [f32; 4] = [261.6, 349.2, 392.0, 523.3];
    const MAJOR: [f32; 4] = [261.6, 329.6, 392.0, 523.3];
    let mut rng = Rng::new(0x22);
    let mut voices = [[Osc::default(); 2]; 4];
    let (mut lp, mut bp, mut sub) = (Svf::default(), Svf::default(), Osc::default());
    let mut v = synth(1.6, |t| {
        let resolve = smoothstep(0.35, 0.5, t);
        let mut chord = 0.0;
        for (i, pair) in voices.iter_mut().enumerate() {
            let hz = SUS4[i] + (MAJOR[i] - SUS4[i]) * resolve;
            chord += pair[0].saw(hz * 0.997) + pair[1].saw(hz * 1.003) + sin_t(hz, t);
        }
        let chord = lp.lp(chord * 0.25, 600.0 + 2500.0 * smoothstep(0.0, 0.6, t), 0.8);
        let swell = smoothstep(0.0, 0.35, t);
        let whoosh = bp.bp(rng.bi(), sweep(300.0, 5000.0, t / 0.7), 1.5) * hump(t, 0.0, 0.8);
        let s = sub.sin(65.4) * 0.3 * swell;
        (1.2 * (chord * swell + 0.6 * whoosh + s)).tanh()
    });
    fade_tail(&mut v, 0.6);
    v
}

// ---------------------------------------------------------------------------
// Alerts and UI
// ---------------------------------------------------------------------------

fn stinger() -> Vec<f32> {
    const CLUSTER: [f32; 7] = [92.5, 98.0, 138.6, 146.8, 207.7, 220.0, 311.1];
    let mut rng = Rng::new(0x23);
    let detune: Vec<f32> = CLUSTER.iter().map(|_| rng.range(0.995, 1.005)).collect();
    let mut oscs = [Osc::default(); 7];
    let (mut hp, mut nlp, mut sub) = (OnePole::default(), Svf::default(), Osc::default());
    let dry = synth(1.2, |t| {
        let mut c = 0.0;
        for ((hz, d), o) in CLUSTER.iter().zip(&detune).zip(oscs.iter_mut()) {
            c += o.saw(hz * d);
        }
        let env = ad(t, 0.003, 0.25) * 0.85 + 0.15 * decay(t, 0.8);
        let stab = (3.0 * c / CLUSTER.len() as f32).tanh() * env;
        let n = rng.bi();
        let noise = hp.hp(n, 1000.0) * decay(t, 0.05)
            + nlp.lp(n, 200.0 + 5000.0 * decay(t, 0.1), 0.9) * decay(t, 0.15);
        let shriek = modal(
            t,
            &[(1864.0, 0.2, 0.4), (1975.0, 0.2, 0.35), (2793.0, 0.1, 0.3)],
        );
        let s = sub.sin(35.0 + 6.0 * decay(t, 0.1)) * ad(t, 0.003, 0.3) * 0.8;
        (1.3 * (stab + 0.6 * noise + shriek + s)).tanh()
    });
    let wet = reverb(&dry, 0.8, 0.4);
    let mut v: Vec<f32> = dry.iter().zip(&wet).map(|(d, w)| d + 0.3 * w).collect();
    fade_tail(&mut v, 0.4);
    v
}

fn error_beep() -> Vec<f32> {
    let (mut o, mut lp) = (Osc::default(), OnePole::default());
    synth(0.25, |t| {
        let (f, g) = if t < 0.118 {
            (740.0, gate(t, 0.0, 0.11, 0.004))
        } else {
            (554.4, gate(t, 0.125, 0.25, 0.005))
        };
        let p = o.tick(f);
        let sq = if p < 0.5 { 1.0 } else { -1.0 };
        lp.lp((0.6 * tri_p(p) + 0.25 * sq) * g, 3000.0)
    })
}

fn ui_move() -> Vec<f32> {
    synth(0.03, |t| {
        sin_t(2400.0, t) * decay(t, 0.005) * 0.6 + sin_t(900.0, t) * decay(t, 0.008) * 0.4
    })
}

fn ui_confirm() -> Vec<f32> {
    synth(0.15, |t| {
        let a = sin_t(880.0, t) * gate(t, 0.0, 0.05, 0.003);
        let lt = t - 0.05;
        let b = (sin_t(1320.0, lt) + 0.2 * tri_p(1320.0 * lt.max(0.0))) * ad(lt, 0.003, 0.04);
        a + b
    })
}

// ---------------------------------------------------------------------------
// Boss and world events
// ---------------------------------------------------------------------------

fn boss_roar() -> Vec<f32> {
    const RATIOS: [f32; 5] = [1.0, 1.011, 0.989, 1.498, 2.013];
    let mut rng = Rng::new(0x27);
    let mut oscs = [Osc::default(); 5];
    let (mut sq, mut sub, mut growl) = (Osc::default(), Osc::default(), Osc::default());
    let (mut f1, mut f2, mut f3) = (Svf::default(), Svf::default(), Svf::default());
    let (mut jit, mut cr) = (SampleHold::default(), Crush::default());
    let mut v = synth(2.5, |t| {
        let contour = 0.85 + 0.2 * smoothstep(0.0, 0.35, t) - 0.12 * smoothstep(1.2, 2.5, t);
        let f0 = 52.0 * contour * (1.0 + 0.03 * jit.run(&mut rng, 14.0));
        let mut src = 0.0;
        for (r, o) in RATIOS.iter().zip(oscs.iter_mut()) {
            src += o.saw(f0 * r);
        }
        src = src * 0.25 + 0.4 * sq.sqr(f0 * 0.5, 0.5) + 0.3 * rng.bi();
        let g = 1.0 - 0.55 * (0.5 + 0.5 * growl.sin(27.0 + 8.0 * sin_t(0.7, t)));
        let src = src * g;
        let c1 = 380.0 + 500.0 * smoothstep(0.1, 0.6, t) - 250.0 * smoothstep(1.2, 2.3, t);
        let c2 = 1000.0 + 1300.0 * smoothstep(0.1, 0.7, t) - 700.0 * smoothstep(1.3, 2.4, t);
        let y = f1.bp(src, c1, 4.0) + 0.6 * f2.bp(src, c2, 6.0) + 0.5 * f3.lp(src, 300.0, 0.7);
        let y = y + sub.sin(38.0) * 0.5;
        let env = smoothstep(0.0, 0.3, t) * (1.0 - smoothstep(1.7, 2.5, t));
        (2.0 * cr.run(y * env, 3.0, 40.0)).tanh()
    });
    fade_tail(&mut v, 0.1);
    v
}

fn boss_phase() -> Vec<f32> {
    let mut rng = Rng::new(0x28);
    let (mut sq, mut sw, mut boom) = (Osc::default(), Osc::default(), Osc::default());
    let (mut sh, mut gate_lp, mut cr, mut nlp) = (
        SampleHold::default(),
        OnePole::default(),
        Crush::default(),
        Svf::default(),
    );
    let mut v = synth(2.0, |t| {
        let u = (t / 1.4).min(1.0);
        let f = sweep(3200.0, 55.0, u);
        let stutter = gate_lp.lp(
            if sh.run(&mut rng, 18.0) > -0.3 {
                1.0
            } else {
                0.0
            },
            300.0,
        );
        let glitch = (0.5 * sq.sqr(f, 0.5) + 0.3 * sw.saw(f * 1.5)) * stutter;
        let glitch = cr.run(glitch, 1.0 + 8.0 * u, 64.0 - 58.0 * u) * gate(t, 0.0, 1.45, 0.05);
        let bt = t - 1.3;
        let n = rng.bi();
        let blast = if bt >= 0.0 {
            boom.sin(28.0 + 57.0 * decay(bt, 0.12)) * ad(bt, 0.002, 0.4) * 1.3
                + nlp.lp(n, 150.0 + 5000.0 * decay(bt, 0.08), 0.8) * ad(bt, 0.001, 0.25)
        } else {
            0.0
        };
        (1.4 * (0.7 * glitch + blast)).tanh()
    });
    fade_tail(&mut v, 0.4);
    v
}

fn teleport() -> Vec<f32> {
    let mut rng = Rng::new(0x29);
    let (mut bp, mut zip) = (Svf::default(), Osc::default());
    let cut = 0.47;
    synth(0.5, |t| {
        let u = (t / cut).min(1.0);
        let n = bp.bp(rng.bi(), sweep(400.0, 7000.0, u), 3.0) * u * u * u;
        let z = zip.sin(sweep(150.0, 2600.0, u * u)) * u * u * 0.6;
        let swell = (n * 1.5 + z) * (1.0 - smoothstep(cut - 0.003, cut, t));
        let pop = sin_t(1800.0, t - cut) * ad(t - cut, 0.001, 0.008) * 0.3;
        swell + pop
    })
}

fn flank() -> Vec<f32> {
    // Clicks come faster as the burst goes on (a scrabble closing in); a bright band keeps
    // them easy to locate, the hiss underneath swells and dies with them.
    const DUR: f32 = 0.7;
    let mut rng = Rng::new(0x2B);
    let (mut bp, mut hp) = (Svf::default(), OnePole::default());
    let (mut next, mut last) = (0.0f32, -1.0f32);
    synth(DUR, |t| {
        if t >= next {
            last = t;
            next = t + 0.05 - 0.035 * (t / DUR) + rng.range(0.0, 0.012);
        }
        let n = rng.bi();
        let click = bp.bp(n, 3200.0, 4.0) * ad(t - last, 0.0005, 0.012);
        let hiss = hp.hp(n, 2500.0) * ad(t, 0.25, 0.25) * 0.35;
        (click * 1.4 + hiss) * (1.0 - smoothstep(DUR - 0.08, DUR, t))
    })
}

fn gate_open() -> Vec<f32> {
    let mut rng = Rng::new(0x2A);
    let clunks = [(0.0, 1.0), (0.32, 0.8), (0.62, 0.9), (1.78, 1.0)];
    let (mut nlp, mut s1, mut s2, mut tlp, mut bp) = (
        OnePole::default(),
        Osc::default(),
        Osc::default(),
        Svf::default(),
        Svf::default(),
    );
    let mut v = synth(2.0, |t| {
        let n = rng.bi();
        let nl = nlp.lp(n, 1500.0);
        let mut c = 0.0;
        for &(at, g) in &clunks {
            let lt = t - at;
            if lt >= 0.0 {
                c += g
                    * (modal(
                        lt,
                        &[(85.0, 0.8, 0.12), (610.0, 0.25, 0.06), (1460.0, 0.15, 0.04)],
                    ) + nl * decay(lt, 0.01));
            }
        }
        let k = smoothstep(0.6, 1.9, t);
        let f = sweep(45.0, 110.0, k);
        let tone = tlp.lp(s1.saw(f) + 0.4 * s2.saw(f * 1.5), 200.0 + 1500.0 * k, 1.0)
            * smoothstep(0.6, 1.0, t)
            * (1.0 - smoothstep(1.85, 2.0, t));
        let hiss = bp.bp(n, 3000.0, 1.2) * hump(t, 0.7, 1.9) * 0.15;
        (1.3 * (c + 0.5 * tone + hiss)).tanh()
    });
    fade_tail(&mut v, 0.15);
    v
}

// ---------------------------------------------------------------------------
// Real-time ambient drone
// ---------------------------------------------------------------------------

/// Gain slew: full scale in this many seconds (then lightly smoothed).
const GAIN_RAMP_SECS: f32 = 0.6;
/// One-pole smoothing coefficients (≈ 1 / (time-constant · SR)).
const K_DETUNE: f32 = 1.0 / (1.0 * SR);
const K_TENSION: f32 = 1.0 / (0.5 * SR);
const K_GAIN: f32 = 1.0 / (0.05 * SR);
const K_SUB: f32 = 1.0 / (0.8 * SR);
/// Final output scale: keeps the drone peak around 0.3–0.5 at gain 1.
const DRONE_LEVEL: f32 = 0.52;

/// One slowly beating partial of the drone.
#[derive(Clone, Copy, Default)]
struct Partial {
    phase: f32,
    ratio: f32,
    amp: f32,
    /// Signed fractional pitch drift applied at full corruption.
    drift: f32,
    lfo_phase: f32,
    lfo_hz: f32,
}

/// Advance a phase and return its sine.
#[inline]
fn osc_step(phase: &mut f32, hz: f32) -> f32 {
    let p = *phase;
    let mut n = p + hz * DT;
    if n >= 1.0 {
        n -= n.floor();
    }
    *phase = n;
    sin_p(p)
}

/// Clamp a live parameter to 0..1, mapping NaN/inf to 0.
fn sane01(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Real-time ambient drone generator (one per sector), pulled sample by sample from the audio thread.
///
/// A low server-room hum turned dread: detuned beating partials, a filtered noise
/// "air" layer, and very slow swells. `detune` corrupts it (drift, wobble,
/// dissonance, sample-and-hold grit, sub-harmonic events); `tension` adds a
/// pulsing low throb and a thin high whine. A new drone fades in from silence
/// over about 0.6 s.
pub struct Drone {
    base_hz: f32,
    color: f32,
    rng: Rng,
    partials: [Partial; 4],
    swell_phase: f32,
    swell_hz: f32,
    wobble_phase: [f32; 2],
    diss_phase: [f32; 2],
    sub_phase: f32,
    sub_env: f32,
    sub_target: f32,
    sub_timer: u32,
    throb_phase: f32,
    throb_lfo: f32,
    whine_phase: f32,
    whine_lfo: f32,
    whine_hz: f32,
    air_lp: [f32; 3],
    air_coef: f32,
    air_hp_coef: f32,
    air_gain: f32,
    hold_value: f32,
    hold_count: f32,
    dc_x: f32,
    dc_y: f32,
    target_detune: f32,
    target_gain: f32,
    target_tension: f32,
    detune: f32,
    tension: f32,
    gain_ramp: f32,
    gain: f32,
}

impl Drone {
    /// base_hz: fundamental (≈ 30–60 Hz); color: 0..1 brightness; seed: variation per sector.
    pub fn new(base_hz: f32, color: f32, seed: u64) -> Self {
        let base_hz = if base_hz.is_finite() {
            base_hz.clamp(20.0, 120.0)
        } else {
            45.0
        };
        let color = sane01(color);
        let mut rng = Rng::new(seed ^ 0x00D2_0E5E_C702_0000);
        let base_ratios = [
            1.0,
            1.0 + rng.range(0.002, 0.006),
            1.5 * (1.0 + rng.range(-0.004, 0.004)),
            2.0 * (1.0 + rng.range(0.001, 0.005)),
        ];
        let amps = [0.5, 0.35, 0.18 + 0.1 * color, 0.12 + 0.1 * color];
        let mut partials = [Partial::default(); 4];
        for (p, (&ratio, &amp)) in partials.iter_mut().zip(base_ratios.iter().zip(&amps)) {
            let sign = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
            *p = Partial {
                phase: rng.unit(),
                ratio,
                amp,
                drift: sign * rng.range(0.015, 0.05),
                lfo_phase: rng.unit(),
                lfo_hz: rng.range(0.05, 0.2),
            };
        }
        let air_hz = 120.0 + color * 2400.0;
        let air_coef = 1.0 - (-TAU * air_hz / SR).exp();
        // Compensate the level loss of the two-pole noise filter.
        let air_gain = 0.06 / (air_coef / (2.0 - air_coef)).sqrt().max(1e-3) * 0.6;
        Drone {
            base_hz,
            color,
            swell_phase: rng.unit(),
            swell_hz: rng.range(0.05, 0.12),
            wobble_phase: [rng.unit(), rng.unit()],
            diss_phase: [0.0, 0.0],
            sub_phase: 0.0,
            sub_env: 0.0,
            sub_target: 0.0,
            sub_timer: (SR * rng.range(2.0, 5.0)) as u32,
            throb_phase: 0.0,
            throb_lfo: 0.75,
            whine_phase: 0.0,
            whine_lfo: rng.unit(),
            whine_hz: rng.range(2800.0, 3600.0),
            air_lp: [0.0; 3],
            air_coef,
            air_hp_coef: 1.0 - (-TAU * 70.0 / SR).exp(),
            air_gain,
            hold_value: 0.0,
            hold_count: 0.0,
            dc_x: 0.0,
            dc_y: 0.0,
            target_detune: 0.0,
            target_gain: 1.0,
            target_tension: 0.0,
            detune: 0.0,
            tension: 0.0,
            gain_ramp: 0.0,
            gain: 0.0,
            partials,
            rng,
        }
    }

    /// Live parameters, called from the game thread via shared state; all smoothed internally to avoid zipper noise:
    /// detune 0..1 (corruption: pitch wobble, beating partials, bit-crush-ish grit, rising dissonance),
    /// gain 0..1 (used to duck to silence before ambushes; fades smoothly over ~0.6 s internally),
    /// tension 0..1 (combat/patch in progress: adds a slow pulsing low throb and a high thin whine).
    pub fn set_params(&mut self, detune: f32, gain: f32, tension: f32) {
        self.target_detune = sane01(detune);
        self.target_gain = sane01(gain);
        self.target_tension = sane01(tension);
    }

    /// Next mono sample. Cheap (a small fraction of a microsecond) and never allocates.
    pub fn next_sample(&mut self) -> f32 {
        // Parameter smoothing.
        self.detune += (self.target_detune - self.detune) * K_DETUNE;
        self.tension += (self.target_tension - self.tension) * K_TENSION;
        let step = 1.0 / (GAIN_RAMP_SECS * SR);
        self.gain_ramp += (self.target_gain - self.gain_ramp).clamp(-step, step);
        self.gain += (self.gain_ramp - self.gain) * K_GAIN;
        let d = self.detune;
        let ten = self.tension;
        let base = self.base_hz;

        // Global pitch wobble grows with corruption.
        let wob = if d > 1e-4 {
            1.0 + d
                * (0.025 * osc_step(&mut self.wobble_phase[0], 0.37)
                    + 0.006 * osc_step(&mut self.wobble_phase[1], 4.7))
        } else {
            1.0
        };

        // Beating partials drifting apart under corruption.
        let mut tone = 0.0;
        for p in &mut self.partials {
            let lfo = osc_step(&mut p.lfo_phase, p.lfo_hz);
            let drift = 1.0 + d * p.drift * (0.6 + 0.4 * lfo);
            let beat = 1.0 + 0.0015 * lfo;
            let f = base * p.ratio * drift * beat * wob;
            tone += p.amp * osc_step(&mut p.phase, f) * (0.8 + 0.2 * lfo);
        }

        // Rising dissonance: tritone and minor ninth partials.
        let da = d * d;
        if da > 1e-4 {
            tone += da
                * (0.22 * osc_step(&mut self.diss_phase[0], base * 2.0 * SQRT_2 * wob)
                    + 0.16 * osc_step(&mut self.diss_phase[1], base * 2.12 * wob));
        }
        tone = soft_clip(tone * (1.2 + 0.8 * self.color));

        // Occasional sub-harmonic swells, more likely the more corrupted.
        if self.sub_timer == 0 {
            if self.sub_target > 0.5 {
                self.sub_target = 0.0;
                self.sub_timer = (SR * self.rng.range(3.0, 8.0)) as u32;
            } else if self.rng.unit() < d * 0.8 {
                self.sub_target = 1.0;
                self.sub_timer = (SR * self.rng.range(1.5, 3.5)) as u32;
            } else {
                self.sub_timer = (SR * 2.0) as u32;
            }
        } else {
            self.sub_timer -= 1;
        }
        self.sub_env += (self.sub_target * d - self.sub_env) * K_SUB;
        if self.sub_env > 1e-4 {
            tone += self.sub_env * 0.45 * osc_step(&mut self.sub_phase, base * 0.5 * wob);
        }

        // Filtered noise "air", breathing with a very slow swell.
        let swell = osc_step(&mut self.swell_phase, self.swell_hz);
        let n = self.rng.bi();
        let c = self.air_coef;
        self.air_lp[0] += c * (n - self.air_lp[0]);
        self.air_lp[1] += c * (self.air_lp[0] - self.air_lp[1]);
        self.air_lp[2] += self.air_hp_coef * (self.air_lp[1] - self.air_lp[2]);
        let air = (self.air_lp[1] - self.air_lp[2]) * self.air_gain * (0.7 + 0.3 * swell);

        let mut x = tone * (0.75 + 0.25 * swell) + air;

        // Sample-and-hold grit.
        if d > 0.01 {
            self.hold_count += 1.0;
            if self.hold_count >= 1.0 + da * 14.0 {
                self.hold_count = 0.0;
                let inv = 1.0 - d;
                let levels = 6.0 + inv * inv * 250.0;
                self.hold_value = (x * levels).round() / levels;
            }
            x += (self.hold_value - x) * (d * 1.3).min(1.0);
        }

        // Tension: 1.4 Hz pulsing throb on the fundamental and a thin high whine.
        if ten > 1e-4 {
            let pulse = 0.5 + 0.5 * osc_step(&mut self.throb_lfo, 1.4);
            let pulse = pulse * pulse * pulse;
            let throb = soft_clip(2.0 * osc_step(&mut self.throb_phase, base));
            let vib = 1.0 + 0.004 * osc_step(&mut self.whine_lfo, 0.23);
            let whine = osc_step(&mut self.whine_phase, self.whine_hz * vib * wob);
            x += ten * (0.5 * pulse * throb + 0.03 * whine);
        }

        // DC blocker, soft limit, gain.
        let y = x - self.dc_x + 0.999 * self.dc_y;
        self.dc_x = x;
        self.dc_y = y;
        let out = soft_clip(y * 0.9) * DRONE_LEVEL * self.gain;
        if out.is_finite() {
            out
        } else {
            self.air_lp = [0.0; 3];
            self.dc_x = 0.0;
            self.dc_y = 0.0;
            self.hold_value = 0.0;
            0.0
        }
    }
}
