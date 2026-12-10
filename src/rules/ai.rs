//! Enemy state machines as pure transition functions.
//!
//! Each enemy holds one of these enums in a component. A thin system gathers what the
//! enemy can sense into a [`Senses`] value, calls the step function, and acts on the
//! returned [`Action`]. Movement itself (paths, flow fields, collision) lives in the
//! systems; the machines only decide *what* to do.

use super::tuning::EnemyStats;

/// What an enemy perceives this tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Senses {
    /// Fixed timestep (s).
    pub dt: f32,
    /// Distance to the player (m).
    pub dist: f32,
    /// Clear line of sight to the player.
    pub sees_player: bool,
    /// The player is looking roughly at this enemy (rootkits care).
    pub watched: bool,
    /// Currently revealed by a scan pulse (rootkits care).
    pub revealed: bool,
    /// The enemy was damaged this tick.
    pub hurt: bool,
}

/// What the system should do this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Stay put.
    Idle,
    /// Move toward the player (flow field or A*).
    Approach,
    /// Move away from the player.
    Retreat,
    /// Strafe sideways around the player while keeping distance.
    Strafe,
    /// Deal melee damage now.
    Strike,
    /// Fire a projectile (or a burst) now.
    Fire,
    /// Detonate now.
    Explode,
}

/// Worm: crawls out, swarms along the flow field, bites, recoils, repeats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Worm {
    /// Crawling out of a vent or breach; harmless for a moment.
    Emerge {
        /// Seconds left.
        t: f32,
    },
    /// Following the flow field toward the player.
    Swarm,
    /// Pulling back after a bite.
    Recoil {
        /// Seconds left.
        t: f32,
    },
}

impl Worm {
    /// Seconds a fresh worm spends emerging.
    pub const EMERGE: f32 = 0.45;
    /// Seconds a worm recoils after biting.
    pub const RECOIL: f32 = 0.35;

    /// Advances the machine one tick.
    pub fn step(self, s: &Senses, stats: &EnemyStats) -> (Worm, Action) {
        match self {
            Worm::Emerge { t } => {
                let t = t - s.dt;
                if t <= 0.0 {
                    (Worm::Swarm, Action::Approach)
                } else {
                    (Worm::Emerge { t }, Action::Idle)
                }
            }
            Worm::Swarm => {
                if s.dist <= stats.attack_range {
                    (Worm::Recoil { t: Self::RECOIL }, Action::Strike)
                } else {
                    (Worm::Swarm, Action::Approach)
                }
            }
            Worm::Recoil { t } => {
                let t = t - s.dt;
                if t <= 0.0 {
                    (Worm::Swarm, Action::Approach)
                } else {
                    (Worm::Recoil { t }, Action::Retreat)
                }
            }
        }
    }
}
