//! Win and lose conditions, sector gating and retry checkpoints.

use super::tuning::Tuning;

/// Number of playable sectors, including the boss core.
pub const SECTOR_COUNT: usize = 4;

/// Index of the boss sector.
pub const BOSS_SECTOR: usize = 3;

/// What the run state says should happen next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Keep playing.
    Continue,
    /// Integrity reached zero.
    Dead,
    /// The zero-day is gone.
    Victory,
}

/// Evaluates the run. Death wins ties: dying on the same frame as the boss is still death.
pub fn evaluate(integrity: f32, boss_defeated: bool) -> Outcome {
    if integrity <= 0.0 {
        Outcome::Dead
    } else if boss_defeated {
        Outcome::Victory
    } else {
        Outcome::Continue
    }
}

/// The sector exit opens once every breach in the sector is sealed.
pub fn gate_open(sealed: usize, total: usize) -> bool {
    sealed >= total
}

/// State saved at the start of each sector and restored on retry.
#[derive(Clone, Debug, PartialEq)]
pub struct Checkpoint {
    /// Sector to restart.
    pub sector: usize,
    /// Integrity on entry.
    pub integrity: f32,
    /// Cycles on entry.
    pub cycles: f32,
    /// Weapons owned, by slot index.
    pub weapons: [bool; 4],
    /// Log fragments already read (ids).
    pub logs_read: Vec<u32>,
}

impl Checkpoint {
    /// The checkpoint for a fresh run.
    pub fn fresh(t: &Tuning) -> Self {
        Self {
            sector: 0,
            integrity: t.player.start_integrity,
            cycles: t.energy.start_cycles,
            weapons: [true, false, false, false],
            logs_read: Vec::new(),
        }
    }

    /// The state to restart from after dying: same sector and weapons, with integrity and
    /// cycles topped up to the retry minimums so a retry is never hopeless.
    pub fn for_retry(&self, t: &Tuning) -> Self {
        let min_hp = t.player.max_integrity * t.pickups.retry_min_integrity;
        Self {
            integrity: self.integrity.max(min_hp).min(t.player.max_integrity),
            cycles: self
                .cycles
                .max(t.pickups.retry_min_cycles)
                .min(t.energy.max_cycles),
            ..self.clone()
        }
    }

    /// The checkpoint for entering `next_sector` with the current state.
    pub fn advance(
        &self,
        next_sector: usize,
        integrity: f32,
        cycles: f32,
        weapons: [bool; 4],
    ) -> Self {
        Self {
            sector: next_sector,
            integrity,
            cycles,
            weapons,
            logs_read: self.logs_read.clone(),
        }
    }
}
