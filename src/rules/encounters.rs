//! Ambushes and safe rooms.
//!
//! An ambush is a beat, not a spawn: stepping on its trigger kills the ambient drone,
//! and only after that silence do worms pour from the nearest vents and the extras step
//! out behind the player, where they could not have been seen arriving.
//!
//! Safe rooms are isolated segments: enemies cannot enter, corruption does not drain
//! integrity there, and integrity slowly repairs up to a cap.

use super::grid::Grid;
use super::rng::Rng;
use glam::{IVec2, Vec2, Vec3};

/// The life of one ambush trigger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ambush {
    /// Waiting for the player to step on it.
    Armed,
    /// Triggered: the drone is silent; spawns when `t` runs out.
    Silence {
        /// Seconds left.
        t: f32,
    },
    /// Done.
    Spent,
}

impl Ambush {
    /// Advances the trigger. `stepped_on` is true while the player stands on one of its
    /// cells. Returns true on the step the enemies should arrive.
    pub fn step(&mut self, dt: f32, stepped_on: bool, silence: f32) -> bool {
        match *self {
            Ambush::Armed if stepped_on => {
                if silence <= 0.0 {
                    *self = Ambush::Spent;
                    return true;
                }
                *self = Ambush::Silence { t: silence };
                false
            }
            Ambush::Armed | Ambush::Spent => false,
            Ambush::Silence { t } => {
                let t = t - dt;
                if t <= 0.0 {
                    *self = Ambush::Spent;
                    true
                } else {
                    *self = Ambush::Silence { t };
                    false
                }
            }
        }
    }

    /// True once the ambush has been triggered (silent or spent).
    pub fn triggered(&self) -> bool {
        !matches!(self, Ambush::Armed)
    }
}

/// Where ambush extras appear: open floor `min..max` metres away, never in a safe room.
/// Preference, best first: behind the player (against `forward`, the view direction on
/// the floor plane) and out of sight from `eye`; behind but visible; anywhere in range
/// out of sight; anywhere in range. Returns `count` positions (repeating spots when few
/// qualify), or none only when no open cell lies in range at all.
pub fn spots_behind(
    grid: &Grid,
    eye: Vec3,
    forward: Vec2,
    count: usize,
    (min, max): (f32, f32),
    rng: &mut Rng,
) -> Vec<Vec2> {
    let me = Vec2::new(eye.x, eye.z);
    let fwd = forward.normalize_or(Vec2::Y);
    let reach = (max / super::grid::CELL).ceil() as i32 + 1;
    let centre = Grid::cell_of(me);
    // Tiers: [behind+hidden, behind+seen, elsewhere+hidden, elsewhere+seen].
    let mut tiers: [Vec<Vec2>; 4] = Default::default();
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let cell = centre + IVec2::new(dx, dy);
            if !grid.in_bounds(cell) || grid.blocks_move(cell) || grid.is_safe(cell) {
                continue;
            }
            let p = Grid::center(cell);
            let to = p - me;
            let d = to.length();
            if d < min || d > max {
                continue;
            }
            let behind = to.dot(fwd) <= -0.2 * d;
            let seen = grid.line_of_sight(eye, Vec3::new(p.x, eye.y, p.y));
            let tier = match (behind, seen) {
                (true, false) => 0,
                (true, true) => 1,
                (false, false) => 2,
                (false, true) => 3,
            };
            tiers[tier].push(p);
        }
    }
    let Some(pool) = tiers.iter().find(|t| !t.is_empty()) else {
        return Vec::new();
    };
    (0..count).map(|_| pool[rng.index(pool.len())]).collect()
}

/// The `n` vents closest to `to` (fewer if there are fewer vents).
pub fn nearest_vents(vents: &[Vec2], to: Vec2, n: usize) -> Vec<Vec2> {
    let mut v = vents.to_vec();
    v.sort_by(|a, b| a.distance_squared(to).total_cmp(&b.distance_squared(to)));
    v.truncate(n);
    v
}

/// A vent counts as "ahead" when it lies within this cosine of the view direction
/// (about 53° either side: inside a 90° field of view with a little margin).
pub const AHEAD_COS: f32 = 0.6;

/// The vents (at most `n`) an ambush's worms pour from. If any vent lies in view and
/// within `reach`, only those are used, nearest first, so the trap is seen springing;
/// otherwise the `n` nearest.
pub fn ambush_vents(vents: &[Vec2], eye: Vec2, forward: Vec2, n: usize, reach: f32) -> Vec<Vec2> {
    let fwd = forward.normalize_or_zero();
    let in_view = |v: &Vec2| {
        let to = *v - eye;
        to.length() <= reach && to.normalize_or_zero().dot(fwd) >= AHEAD_COS
    };
    let (ahead, rest): (Vec<Vec2>, Vec<Vec2>) = vents.iter().copied().partition(in_view);
    if ahead.is_empty() {
        nearest_vents(&rest, eye, n)
    } else {
        nearest_vents(&ahead, eye, n)
    }
}

/// Integrity after `dt` seconds in a safe room: repairs at `rate` per second up to
/// `cap` (a fraction of `max`), never lowering integrity already above the cap.
pub fn safe_regen(hp: f32, max: f32, dt: f32, rate: f32, cap: f32) -> f32 {
    let limit = max * cap;
    if hp >= limit {
        hp
    } else {
        (hp + rate * dt).min(limit)
    }
}
