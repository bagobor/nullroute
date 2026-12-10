//! Sector corruption: rises while breaches stay open, falls when they are sealed, and
//! drives how far the world (and the HUD) degrades.

use super::tuning::CorruptionTuning;

/// Upper bound of the corruption scale.
pub const MAX: f32 = 100.0;

/// Corruption change per second.
pub fn rise_rate(open_breaches: u32, compiling: bool, t: &CorruptionTuning) -> f32 {
    open_breaches as f32 * t.rise_per_breach + if compiling { t.compile_rise } else { 0.0 }
}

/// Advances corruption by `dt` seconds.
pub fn tick(value: f32, dt: f32, open_breaches: u32, compiling: bool, t: &CorruptionTuning) -> f32 {
    (value + rise_rate(open_breaches, compiling, t) * dt).clamp(0.0, MAX)
}

/// Corruption after sealing a breach.
pub fn on_seal(value: f32, t: &CorruptionTuning) -> f32 {
    (value - t.seal_drop).clamp(0.0, MAX)
}

/// Which band (0..=3) a value falls in, using the three ascending thresholds.
pub fn level(value: f32, t: &CorruptionTuning) -> u8 {
    let (a, b, c) = t.thresholds;
    if value >= c {
        3
    } else if value >= b {
        2
    } else if value >= a {
        1
    } else {
        0
    }
}

/// A threshold crossing: the new band and whether it went up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crossing {
    /// The band now in force.
    pub level: u8,
    /// True for a rise, false for a fall.
    pub rising: bool,
}

/// Reports a band change between two values, if any.
pub fn crossing(prev: f32, next: f32, t: &CorruptionTuning) -> Option<Crossing> {
    let (a, b) = (level(prev, t), level(next, t));
    (a != b).then_some(Crossing {
        level: b,
        rising: b > a,
    })
}

/// Integrity drained per second by corruption. Only the top of the scale hurts.
pub fn drain(value: f32, t: &CorruptionTuning) -> f32 {
    let top = t.thresholds.2;
    if value <= top {
        0.0
    } else {
        t.max_drain * ((value - top) / (MAX - top)).clamp(0.0, 1.0)
    }
}

/// How strongly each symptom shows, all in `[0, 1]`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Symptoms {
    /// Surface tearing on walls (shader).
    pub tear: f32,
    /// Geometry flicker.
    pub flicker: f32,
    /// Audio detune.
    pub detune: f32,
    /// Full-screen glitch (post-process).
    pub glitch: f32,
}

/// Maps corruption to symptom strengths. Each symptom fades in above its own threshold,
/// so the world degrades in a readable order: tears, then flicker and detune, then glitch.
pub fn symptoms(value: f32, t: &CorruptionTuning) -> Symptoms {
    let (a, b, c) = t.thresholds;
    let ramp = |from: f32, to: f32| ((value - from) / (to - from).max(1e-3)).clamp(0.0, 1.0);
    Symptoms {
        tear: ramp(a * 0.5, MAX),
        flicker: ramp(b, MAX),
        detune: ramp(a, MAX) * 0.6 + ramp(c, MAX) * 0.4,
        glitch: ramp(b, MAX) * 0.5 + ramp(c, MAX) * 0.5,
    }
}
