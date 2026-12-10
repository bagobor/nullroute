//! Damage, fire timing, spread and hit tests.

use super::tuning::WeaponStats;
use glam::Vec3;
use serde::Deserialize;

/// The four weapon slots, in number-key order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub enum WeaponSlot {
    /// Sidearm (1).
    Ping,
    /// Spread (2).
    Frag,
    /// Charged pierce (3).
    Checksum,
    /// Area denial (4).
    Quarantine,
}

impl WeaponSlot {
    /// All slots in order.
    pub const ALL: [WeaponSlot; 4] = [
        WeaponSlot::Ping,
        WeaponSlot::Frag,
        WeaponSlot::Checksum,
        WeaponSlot::Quarantine,
    ];

    /// Zero-based index.
    pub fn index(self) -> usize {
        match self {
            WeaponSlot::Ping => 0,
            WeaponSlot::Frag => 1,
            WeaponSlot::Checksum => 2,
            WeaponSlot::Quarantine => 3,
        }
    }

    /// Slot from a zero-based index.
    pub fn from_index(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }
}

/// Hit points with a maximum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Health {
    /// Current hit points.
    pub hp: f32,
    /// Maximum hit points.
    pub max: f32,
}

/// What a single damage application did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageOutcome {
    /// Target was already dead or the damage was zero.
    Ignored,
    /// Target survived.
    Hurt,
    /// This hit killed the target.
    Killed,
}

impl Health {
    /// Full health.
    pub fn full(max: f32) -> Self {
        Self { hp: max, max }
    }

    /// True once hit points reach zero.
    pub fn is_dead(&self) -> bool {
        self.hp <= 0.0
    }

    /// Applies damage. Only the hit that crosses zero reports `Killed`.
    pub fn damage(&mut self, amount: f32) -> DamageOutcome {
        if self.is_dead() || amount <= 0.0 {
            return DamageOutcome::Ignored;
        }
        self.hp = (self.hp - amount).max(0.0);
        if self.is_dead() {
            DamageOutcome::Killed
        } else {
            DamageOutcome::Hurt
        }
    }

    /// Heals up to the maximum. Returns the amount healed.
    pub fn heal(&mut self, amount: f32) -> f32 {
        if self.is_dead() {
            return 0.0;
        }
        let before = self.hp;
        self.hp = (self.hp + amount.max(0.0)).min(self.max);
        self.hp - before
    }

    /// Fraction in `[0, 1]`.
    pub fn fraction(&self) -> f32 {
        if self.max <= 0.0 {
            0.0
        } else {
            (self.hp / self.max).clamp(0.0, 1.0)
        }
    }
}

/// Fire timing on a scheduled clock, so the fire rate does not depend on frame rate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FireClock {
    /// Time at which the next shot may fire.
    pub next_shot: f64,
}

impl FireClock {
    /// Returns how many shots are due at time `now` while the trigger is held.
    /// An idle gap does not bank shots.
    pub fn shots_due(&mut self, now: f64, interval: f64, held: bool, max_burst: u32) -> u32 {
        if !held || interval <= 0.0 {
            return 0;
        }
        if self.next_shot < now - interval {
            self.next_shot = now;
        }
        let mut n = 0;
        while self.next_shot <= now && n < max_burst {
            n += 1;
            self.next_shot += interval;
        }
        n
    }

    /// True if a shot could fire at `now`.
    pub fn ready(&self, now: f64) -> bool {
        self.next_shot <= now
    }

    /// Forces the next shot to wait `interval` from `now` (charged releases).
    pub fn delay_from(&mut self, now: f64, interval: f64) {
        self.next_shot = now + interval;
    }
}

/// Damage after range falloff.
pub fn falloff_damage(w: &WeaponStats, dist: f32) -> f32 {
    if w.falloff_end <= w.falloff_start || dist <= w.falloff_start {
        return w.damage;
    }
    let t = ((dist - w.falloff_start) / (w.falloff_end - w.falloff_start)).clamp(0.0, 1.0);
    w.damage * (1.0 - t * (1.0 - w.falloff_floor))
}

/// Charge fraction (0..1) after holding for `held` seconds.
pub fn charge_fraction(w: &WeaponStats, held: f32) -> f32 {
    if w.charge_time <= 0.0 {
        1.0
    } else {
        (held / w.charge_time).clamp(0.0, 1.0)
    }
}

/// Damage of a charged shot: scales from `min_charge` to full.
pub fn charged_damage(w: &WeaponStats, charge: f32) -> f32 {
    let c = charge.clamp(0.0, 1.0);
    w.damage * (w.min_charge + (1.0 - w.min_charge) * c)
}

/// Blast damage at `dist` from the centre: full at the centre, zero at `radius`.
pub fn blast_damage(base: f32, radius: f32, dist: f32) -> f32 {
    if radius <= 0.0 || dist >= radius {
        0.0
    } else {
        base * (1.0 - (dist / radius).powf(1.5))
    }
}

/// Ray versus sphere. `dir` is normalised. Returns the entry distance if the ray hits
/// within `max`. A ray starting inside the sphere hits at 0.
pub fn ray_sphere(origin: Vec3, dir: Vec3, center: Vec3, radius: f32, max: f32) -> Option<f32> {
    let oc = origin - center;
    let b = oc.dot(dir);
    let c = oc.length_squared() - radius * radius;
    if c <= 0.0 {
        return Some(0.0);
    }
    if b > 0.0 {
        return None;
    }
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    (t >= 0.0 && t <= max).then_some(t)
}

/// Shot direction inside a cone of half-angle `spread_deg` around `forward`,
/// given a point `disc` in the unit disc (uniform sampling keeps the pattern round).
pub fn spread_dir(forward: Vec3, right: Vec3, up: Vec3, spread_deg: f32, disc: glam::Vec2) -> Vec3 {
    let tan = spread_deg.to_radians().tan();
    (forward + right * disc.x * tan + up * disc.y * tan).normalize_or(forward)
}

/// Shots and seconds to kill `hp` with `damage` per shot at `interval` (first shot at t=0).
pub fn time_to_kill(hp: f32, damage: f32, interval: f32) -> (u32, f32) {
    if damage <= 0.0 {
        return (u32::MAX, f32::INFINITY);
    }
    let shots = (hp / damage).ceil().max(1.0) as u32;
    (shots, (shots - 1) as f32 * interval)
}
