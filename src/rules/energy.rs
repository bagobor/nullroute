//! The cycles economy: one pool feeds the scan pulse and every weapon but the sidearm.
//!
//! The tension the game rests on: every pulse you spend on seeing is a shot you cannot
//! fire. A slow trickle refills the pool, but never above `trickle_cap`.

use super::tuning::{EnergyTuning, WeaponStats};

/// The shared cycles pool.
#[derive(Clone, Debug, PartialEq)]
pub struct EnergyPool {
    /// Current cycles.
    pub cycles: f32,
    /// Capacity.
    pub max: f32,
    /// Seconds since cycles were last spent (drives the trickle delay).
    pub since_spend: f32,
}

impl EnergyPool {
    /// A pool with the given fill and capacity.
    pub fn new(cycles: f32, max: f32) -> Self {
        Self {
            cycles: cycles.clamp(0.0, max),
            max,
            since_spend: f32::INFINITY,
        }
    }

    /// Spends `cost` if the pool holds it. Returns whether the spend happened;
    /// a failed spend changes nothing.
    pub fn try_spend(&mut self, cost: f32) -> bool {
        if cost <= 0.0 {
            return true;
        }
        if self.cycles + 1e-4 < cost {
            return false;
        }
        self.cycles = (self.cycles - cost).max(0.0);
        self.since_spend = 0.0;
        true
    }

    /// True if `cost` could be spent right now.
    pub fn can_afford(&self, cost: f32) -> bool {
        cost <= 0.0 || self.cycles + 1e-4 >= cost
    }

    /// Adds cycles (pickups). Returns the amount actually added.
    pub fn restore(&mut self, amount: f32) -> f32 {
        let before = self.cycles;
        self.cycles = (self.cycles + amount.max(0.0)).min(self.max);
        self.cycles - before
    }

    /// Advances the trickle regeneration by `dt` seconds.
    pub fn tick(&mut self, dt: f32, t: &EnergyTuning) {
        self.since_spend += dt;
        if self.since_spend >= t.trickle_delay && self.cycles < t.trickle_cap {
            self.cycles = (self.cycles + t.trickle_rate * dt).min(t.trickle_cap);
        }
    }

    /// Fill fraction in `[0, 1]`.
    pub fn fraction(&self) -> f32 {
        if self.max <= 0.0 {
            0.0
        } else {
            (self.cycles / self.max).clamp(0.0, 1.0)
        }
    }
}

/// The sidearm's private regenerating buffer.
#[derive(Clone, Debug, PartialEq)]
pub struct Magazine {
    /// Rounds loaded.
    pub rounds: u32,
    /// Capacity.
    pub max: u32,
    /// Seconds since the last shot.
    pub since_fire: f32,
    /// Accumulated regeneration time.
    pub regen_acc: f32,
}

impl Magazine {
    /// A full magazine of `max` rounds.
    pub fn full(max: u32) -> Self {
        Self {
            rounds: max,
            max,
            since_fire: f32::INFINITY,
            regen_acc: 0.0,
        }
    }

    /// Takes one round. Returns false when empty.
    pub fn take(&mut self) -> bool {
        if self.rounds == 0 {
            return false;
        }
        self.rounds -= 1;
        self.since_fire = 0.0;
        self.regen_acc = 0.0;
        true
    }

    /// Regenerates rounds once the weapon has been idle for `regen_delay`.
    pub fn tick(&mut self, dt: f32, w: &WeaponStats) {
        self.since_fire += dt;
        if self.rounds >= self.max || self.since_fire < w.regen_delay || w.regen_interval <= 0.0 {
            self.regen_acc = 0.0;
            return;
        }
        self.regen_acc += dt;
        while self.regen_acc >= w.regen_interval && self.rounds < self.max {
            self.regen_acc -= w.regen_interval;
            self.rounds += 1;
        }
    }
}
