//! What the HUD shows, kept apart from what is true.
//!
//! Corruption makes the HUD lie, but always briefly and always about display values only:
//! the true state is never touched, so a lie can mislead a decision but never cheat the
//! player of a resource.

use super::rng::Rng;
use super::tuning::CorruptionTuning;

/// The real numbers the HUD is meant to show.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RealReadout {
    /// Integrity.
    pub integrity: f32,
    /// Cycles.
    pub cycles: f32,
    /// Sidearm rounds.
    pub rounds: u32,
}

/// The numbers the HUD actually shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShownReadout {
    /// Integrity as displayed.
    pub integrity: f32,
    /// Cycles as displayed.
    pub cycles: f32,
    /// Sidearm rounds as displayed.
    pub rounds: u32,
    /// True while any value shown is false.
    pub lying: bool,
}

/// Lie episodes in progress.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LieState {
    /// Seconds left in the current episode.
    pub remaining: f32,
    /// Offset added to cycles while lying.
    pub cycles_offset: f32,
    /// Offset added to rounds while lying.
    pub rounds_offset: i32,
    /// Offset added to integrity while lying.
    pub integrity_offset: f32,
}

fn intensity(value: f32, from: f32) -> f32 {
    ((value - from) / (100.0 - from).max(1e-3)).clamp(0.0, 1.0)
}

impl LieState {
    /// Advances the episode clock and maybe starts a new episode.
    pub fn tick(&mut self, dt: f32, corruption: f32, rng: &mut Rng, t: &CorruptionTuning) {
        if self.remaining > 0.0 {
            self.remaining -= dt;
            if self.remaining <= 0.0 {
                *self = LieState::default();
            }
            return;
        }
        let k = intensity(corruption, t.lie_ammo_from);
        if k <= 0.0 {
            return;
        }
        if rng.chance(t.lie_rate_max * k * dt) {
            self.remaining = t.lie_time * rng.range(0.6, 1.4);
            let mag = 0.25 + 0.75 * k;
            self.cycles_offset = rng.signed() * 40.0 * mag;
            self.rounds_offset = (rng.signed() * 8.0 * mag).round() as i32;
            // Integrity lies only appear at the top of the scale.
            self.integrity_offset = if corruption >= t.lie_dialog_from {
                rng.signed() * 30.0 * mag
            } else {
                0.0
            };
        }
    }

    /// Produces the displayed readout from the real one.
    pub fn apply(&self, real: RealReadout) -> ShownReadout {
        if self.remaining <= 0.0 {
            return ShownReadout {
                integrity: real.integrity,
                cycles: real.cycles,
                rounds: real.rounds,
                lying: false,
            };
        }
        ShownReadout {
            integrity: (real.integrity + self.integrity_offset).clamp(1.0, 100.0),
            cycles: (real.cycles + self.cycles_offset).clamp(0.0, 100.0),
            rounds: (real.rounds as i32 + self.rounds_offset).clamp(0, 99) as u32,
            lying: true,
        }
    }
}

/// Phantom enemy pings expected per second at this corruption.
pub fn phantom_ping_rate(corruption: f32, t: &CorruptionTuning) -> f32 {
    t.ping_rate_max * intensity(corruption, t.lie_ping_from)
}

/// Fake system-error dialogs expected per second at this corruption.
pub fn dialog_rate(corruption: f32, t: &CorruptionTuning) -> f32 {
    t.dialog_rate_max * intensity(corruption, t.lie_dialog_from)
}
