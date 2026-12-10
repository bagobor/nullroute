//! The zero-day boss: phase selection from remaining hit points.

use super::tuning::BossTuning;

/// The boss's three phases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    /// Unknown signature: lit arena, volleys and summons.
    Signature,
    /// Privilege escalation: darkness, teleports, corrupted floor.
    Escalation,
    /// Payload: closing ring, charges.
    Payload,
}

/// The phase that applies at `hp` out of `max`.
pub fn phase_for(hp: f32, max: f32, t: &BossTuning) -> Phase {
    let f = if max > 0.0 { hp / max } else { 0.0 };
    if f > t.phase_thresholds.0 {
        Phase::Signature
    } else if f > t.phase_thresholds.1 {
        Phase::Escalation
    } else {
        Phase::Payload
    }
}
