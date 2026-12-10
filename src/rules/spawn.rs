//! Enemy kinds and spawn schedules (breach leaks and the escalating patch waves).

use super::tuning::BreachTuning;
use serde::Deserialize;

/// The five kinds of malicious code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub enum EnemyKind {
    /// Fast, weak, swarms through vents.
    Worm,
    /// Disguised as a cache or terminal until close.
    Trojan,
    /// Locks doors and caches nearby until killed.
    Ransomware,
    /// Invisible stalker, only seen in a scan pulse.
    Rootkit,
    /// Dormant ticking mine.
    LogicBomb,
}

impl EnemyKind {
    /// Every kind, for iteration and debug flags.
    pub const ALL: [EnemyKind; 5] = [
        EnemyKind::Worm,
        EnemyKind::Trojan,
        EnemyKind::Ransomware,
        EnemyKind::Rootkit,
        EnemyKind::LogicBomb,
    ];

    /// Parses a lower-case name (`worm`, `trojan`, `ransomware`, `rootkit`, `bomb`).
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "worm" => Some(EnemyKind::Worm),
            "trojan" => Some(EnemyKind::Trojan),
            "ransomware" | "ransom" => Some(EnemyKind::Ransomware),
            "rootkit" => Some(EnemyKind::Rootkit),
            "bomb" | "logicbomb" | "logic_bomb" => Some(EnemyKind::LogicBomb),
            _ => None,
        }
    }

    /// Display label used in logs and pings.
    pub fn label(self) -> &'static str {
        match self {
            EnemyKind::Worm => "WORM",
            EnemyKind::Trojan => "TROJAN",
            EnemyKind::Ransomware => "RANSOMWARE",
            EnemyKind::Rootkit => "ROOTKIT",
            EnemyKind::LogicBomb => "LOGIC BOMB",
        }
    }
}

/// One scheduled spawn during a patch compile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveSpawn {
    /// Seconds after the compile started.
    pub at: f32,
    /// What spawns.
    pub kind: EnemyKind,
    /// How many.
    pub count: u32,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

/// The escalating waves for a compile of `compile_secs`.
///
/// Worm waves start after `first_wave_delay` (a beat of silence), come faster and bigger as
/// the compile advances, and stop one second before it completes. Each `(fraction, kind)`
/// elite spawns once at that fraction of the compile.
pub fn patch_schedule(
    compile_secs: f32,
    elites: &[(f32, EnemyKind)],
    t: &BreachTuning,
) -> Vec<WaveSpawn> {
    let mut out = Vec::new();
    let mut time = t.first_wave_delay;
    let end = compile_secs - 1.0;
    let mut guard = 0;
    while time < end && guard < 256 {
        guard += 1;
        let frac = time / compile_secs.max(1e-3);
        let size = lerp(t.wave_size_start as f32, t.wave_size_end as f32, frac).round() as u32;
        out.push(WaveSpawn {
            at: time,
            kind: EnemyKind::Worm,
            count: size.max(1),
        });
        time += lerp(t.wave_interval_start, t.wave_interval_end, frac).max(0.5);
    }
    for &(frac, kind) in elites {
        out.push(WaveSpawn {
            at: (frac.clamp(0.0, 1.0) * compile_secs).min(end.max(0.0)),
            kind,
            count: 1,
        });
    }
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

/// Walks a schedule as time advances, handing out each entry exactly once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScheduleCursor {
    next: usize,
}

impl ScheduleCursor {
    /// Entries that became due at or before `elapsed` since the previous call.
    pub fn due<'a>(&mut self, schedule: &'a [WaveSpawn], elapsed: f32) -> &'a [WaveSpawn] {
        let start = self.next.min(schedule.len());
        let mut end = start;
        while end < schedule.len() && schedule[end].at <= elapsed {
            end += 1;
        }
        self.next = end;
        &schedule[start..end]
    }

    /// True once every entry has been handed out.
    pub fn finished(&self, schedule: &[WaveSpawn]) -> bool {
        self.next >= schedule.len()
    }
}

/// Idle leak: an open breach that is not being patched trickles worms out.
/// Advances `timer` and returns true when a worm should spawn.
pub fn idle_leak(timer: &mut f32, dt: f32, alive_from_breach: u32, t: &BreachTuning) -> bool {
    if alive_from_breach >= t.idle_spawn_cap {
        *timer = 0.0;
        return false;
    }
    *timer += dt;
    if *timer >= t.idle_spawn_interval {
        *timer -= t.idle_spawn_interval;
        true
    } else {
        false
    }
}

/// Compile progress after `dt`: advances inside the hold radius, slips back outside it.
/// Returns the new progress in seconds, clamped to `[0, compile_secs]`.
pub fn compile_step(
    progress: f32,
    compile_secs: f32,
    dt: f32,
    inside: bool,
    t: &BreachTuning,
) -> f32 {
    let next = if inside {
        progress + dt
    } else {
        progress - t.regress_rate * compile_secs * dt
    };
    next.clamp(0.0, compile_secs)
}
