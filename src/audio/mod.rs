//! Audio: every sound is synthesised at startup (`synth`), played through Bevy's audio
//! with spatial playback for anything that has a place in the world. Each sector has a
//! live drone whose detune follows corruption and which falls silent before ambushes.

pub mod synth;

use crate::common::{CorruptionView, PlaySfx, Sfx};
use crate::config::{Settings, Tune};
use crate::level::EnterSector;
use crate::state::{AppState, InRun};
use bevy::audio::{AddAudioSource, ChannelCount, SampleRate, Source, SpatialScale, Volume};
use bevy::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// Distance compression for spatial sounds. Rodio attenuates by 1/d², so world metres are
/// scaled down: a sound 4 m away plays at full level, 20 m away at about 4 %.
pub const SPATIAL_SCALE: f32 = 0.25;

/// A synthesised one-shot.
#[derive(Asset, TypePath, Debug, Clone)]
pub struct SynthClip {
    samples: Arc<[f32]>,
}

/// Iterates a clip's samples.
pub struct ClipDecoder {
    samples: Arc<[f32]>,
    pos: usize,
}

impl Iterator for ClipDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let s = self.samples.get(self.pos).copied();
        self.pos += 1;
        s
    }
}

impl Source for ClipDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        ChannelCount::new(1).expect("1 is non-zero")
    }

    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(synth::SAMPLE_RATE).expect("sample rate is non-zero")
    }

    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(
            self.samples.len() as f64 / synth::SAMPLE_RATE as f64,
        ))
    }
}

impl Decodable for SynthClip {
    type Decoder = ClipDecoder;

    fn decoder(&self) -> ClipDecoder {
        ClipDecoder {
            samples: self.samples.clone(),
            pos: 0,
        }
    }
}

/// Parameters shared between the game thread and the drone on the audio thread.
#[derive(Debug, Default)]
pub struct DroneShared {
    detune: AtomicU32,
    gain: AtomicU32,
    tension: AtomicU32,
}

impl DroneShared {
    fn set(&self, detune: f32, gain: f32, tension: f32) {
        self.detune.store(detune.to_bits(), Ordering::Relaxed);
        self.gain.store(gain.to_bits(), Ordering::Relaxed);
        self.tension.store(tension.to_bits(), Ordering::Relaxed);
    }

    fn get(&self) -> (f32, f32, f32) {
        (
            f32::from_bits(self.detune.load(Ordering::Relaxed)),
            f32::from_bits(self.gain.load(Ordering::Relaxed)),
            f32::from_bits(self.tension.load(Ordering::Relaxed)),
        )
    }
}

/// A sector drone as an audio source.
#[derive(Asset, TypePath, Debug, Clone)]
pub struct DroneSource {
    base_hz: f32,
    color: f32,
    seed: u64,
    shared: Arc<DroneShared>,
}

/// Streams the drone, polling the shared parameters every block.
pub struct DroneDecoder {
    drone: synth::Drone,
    shared: Arc<DroneShared>,
    counter: u32,
}

impl Iterator for DroneDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.counter == 0 {
            let (d, g, t) = self.shared.get();
            self.drone.set_params(d, g, t);
            self.counter = 256;
        }
        self.counter -= 1;
        Some(self.drone.next_sample())
    }
}

impl Source for DroneDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        ChannelCount::new(1).expect("1 is non-zero")
    }

    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(synth::SAMPLE_RATE).expect("sample rate is non-zero")
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Decodable for DroneSource {
    type Decoder = DroneDecoder;

    fn decoder(&self) -> DroneDecoder {
        DroneDecoder {
            drone: synth::Drone::new(self.base_hz, self.color, self.seed),
            shared: self.shared.clone(),
            counter: 0,
        }
    }
}

/// Mood cues for the drone from other plugins.
#[derive(Message, Debug, Clone, Copy)]
pub enum AmbienceCue {
    /// Fade the drone out for this many seconds (the beat before an ambush).
    Silence(f32),
    /// Set the combat tension 0..1 (patch compiling, boss).
    Tension(f32),
}

/// The live drone controls.
#[derive(Resource, Debug, Default)]
pub struct Ambience {
    shared: Arc<DroneShared>,
    silence: f32,
    tension: f32,
}

/// Rendered clips.
#[derive(Resource, Debug, Default)]
pub struct SfxBank {
    clips: HashMap<Sfx, Handle<SynthClip>>,
}

/// A playing one-shot (for voice limiting).
#[derive(Component, Debug, Clone, Copy)]
pub struct Voice(pub Sfx);

/// Mix category of a sound.
fn category(s: Sfx, a: &crate::rules::tuning::AudioTuning) -> f32 {
    use Sfx::*;
    match s {
        Ping | DryFire | Frag | Checksum | Charge | QuarantineLaunch | QuarantineDeploy => {
            a.weapons
        }
        WormChitter | WormBite | TrojanReveal | EnemyShot | Lock | RootkitWindup
        | RootkitWhisper | Tick | TickFast | BossRoar | BossPhase | Teleport | Flank
        | EnemyDeath | ImpactFlesh => a.enemies,
        UiMove | UiConfirm | ErrorBeep | Denied | LogOpen => a.ui,
        _ => a.world,
    }
}

/// Per-sound level (the synth normalises every clip to the same peak).
fn base_gain(s: Sfx) -> f32 {
    use Sfx::*;
    match s {
        Ping => 0.45,
        DryFire => 0.5,
        Frag => 0.85,
        Checksum => 0.9,
        Charge => 0.5,
        QuarantineLaunch => 0.6,
        QuarantineDeploy => 0.7,
        ImpactWall => 0.3,
        ImpactFlesh => 0.45,
        EnemyDeath => 0.6,
        PlayerHurt => 0.7,
        Dash => 0.4,
        Scan => 0.75,
        Denied => 0.45,
        WormChitter => 0.5,
        WormBite => 0.6,
        TrojanReveal => 0.8,
        EnemyShot => 0.55,
        Lock => 0.7,
        Unlock => 0.6,
        RootkitWindup => 0.85,
        RootkitWhisper => 0.35,
        Tick => 0.5,
        TickFast => 0.6,
        Explosion => 1.0,
        PickupRepair | PickupCycles => 0.6,
        PickupKey => 0.7,
        LogOpen => 0.45,
        DoorOpen | DoorClose => 0.5,
        PatchStart => 0.7,
        PatchBeep => 0.35,
        Seal => 0.85,
        Stinger => 0.9,
        ErrorBeep => 0.5,
        UiMove => 0.35,
        UiConfirm => 0.45,
        BossRoar => 1.0,
        BossPhase => 0.95,
        Teleport => 0.6,
        GateOpen => 0.8,
        Flank => 0.8,
    }
}

/// Maximum simultaneous voices of one sound.
fn voice_limit(s: Sfx) -> usize {
    match s {
        Sfx::Ping | Sfx::ImpactWall | Sfx::ImpactFlesh => 6,
        Sfx::WormChitter => 4,
        _ => 3,
    }
}

fn render_bank(mut bank: ResMut<SfxBank>, mut clips: ResMut<Assets<SynthClip>>) {
    let start = std::time::Instant::now();
    for id in Sfx::ALL {
        let samples: Arc<[f32]> = synth::render(id).into();
        bank.clips.insert(id, clips.add(SynthClip { samples }));
    }
    info!(
        "synthesised {} sounds in {:?}",
        Sfx::ALL.len(),
        start.elapsed()
    );
}

fn play_sfx(
    mut commands: Commands,
    mut msgs: MessageReader<PlaySfx>,
    bank: Res<SfxBank>,
    tune: Res<Tune>,
    settings: Res<Settings>,
    voices: Query<&Voice>,
) {
    let mut counts: HashMap<Sfx, usize> = HashMap::new();
    for v in &voices {
        *counts.entry(v.0).or_default() += 1;
    }
    let master = tune.audio.master * settings.volume;
    for m in msgs.read() {
        let n = counts.entry(m.sfx).or_default();
        if *n >= voice_limit(m.sfx) {
            continue;
        }
        *n += 1;
        let Some(clip) = bank.clips.get(&m.sfx) else {
            continue;
        };
        let gain = m.gain * base_gain(m.sfx) * category(m.sfx, &tune.audio) * master;
        let settings = PlaybackSettings::DESPAWN
            .with_volume(Volume::Linear(gain))
            .with_speed(m.pitch.clamp(0.25, 4.0));
        match m.at {
            Some(pos) => {
                commands.spawn((
                    Voice(m.sfx),
                    AudioPlayer(clip.clone()),
                    settings
                        .with_spatial(true)
                        .with_spatial_scale(SpatialScale::new(SPATIAL_SCALE)),
                    Transform::from_translation(pos),
                ));
            }
            None => {
                commands.spawn((Voice(m.sfx), AudioPlayer(clip.clone()), settings));
            }
        }
    }
}

fn start_drone(
    mut commands: Commands,
    mut msgs: MessageReader<EnterSector>,
    current: Option<Res<crate::level::CurrentSector>>,
    mut drones: ResMut<Assets<DroneSource>>,
    ambience: Res<Ambience>,
    existing: Query<Entity, With<DroneMarker>>,
) {
    if msgs.read().last().is_none() {
        return;
    }
    let Some(current) = current else { return };
    for e in &existing {
        commands.entity(e).despawn();
    }
    let d = &current.def.meta.drone;
    let src = drones.add(DroneSource {
        base_hz: d.base_hz,
        color: d.color,
        seed: current.index as u64 * 7919 + 17,
        shared: ambience.shared.clone(),
    });
    commands.spawn((
        DroneMarker,
        AudioPlayer(src),
        PlaybackSettings::LOOP,
        DespawnOnExit(InRun),
    ));
}

/// The entity playing the sector drone.
#[derive(Component, Debug, Clone, Copy)]
pub struct DroneMarker;

fn drive_drone(
    time: Res<Time<Real>>,
    mut cues: MessageReader<AmbienceCue>,
    mut ambience: ResMut<Ambience>,
    corruption: Res<CorruptionView>,
    tune: Res<Tune>,
    settings: Res<Settings>,
    state: Res<State<AppState>>,
) {
    for c in cues.read() {
        match *c {
            AmbienceCue::Silence(s) => ambience.silence = ambience.silence.max(s),
            AmbienceCue::Tension(t) => ambience.tension = t.clamp(0.0, 1.0),
        }
    }
    ambience.silence = (ambience.silence - time.delta_secs()).max(0.0);
    let paused = *state.get() == AppState::Paused;
    let gain = if ambience.silence > 0.0 {
        0.0
    } else {
        tune.audio.drone * tune.audio.master * settings.volume * if paused { 0.5 } else { 1.0 }
    };
    let detune = corruption.symptoms.detune;
    ambience.shared.set(detune, gain, ambience.tension);
}

fn reset_ambience(mut ambience: ResMut<Ambience>) {
    ambience.silence = 0.0;
    ambience.tension = 0.0;
}

/// Synthesised sound effects and the sector drone.
pub struct AudioFxPlugin;

impl Plugin for AudioFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<SynthClip>()
            .add_audio_source::<DroneSource>()
            .init_resource::<SfxBank>()
            .init_resource::<Ambience>()
            .add_message::<AmbienceCue>()
            .add_systems(Startup, render_bank)
            .add_systems(Update, (play_sfx, start_drone, drive_drone))
            .add_systems(OnExit(InRun), reset_ambience);
    }
}
