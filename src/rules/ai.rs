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

/// Trojan: sits disguised as a cache or terminal until the player comes close (or shoots
/// it), unfolds (its tell), then keeps mid range and fires slow bolts after a wind-up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trojan {
    /// Looks like loot. Waiting.
    Disguised,
    /// Unfolding out of the disguise; harmless.
    Unfold {
        /// Seconds left.
        t: f32,
    },
    /// Hunting the player.
    Hunt {
        /// Seconds until it may wind up a shot.
        cool: f32,
    },
    /// Charging a shot (glows brighter).
    Windup {
        /// Seconds left.
        t: f32,
    },
}

impl Trojan {
    /// Closer than this, a hunting trojan backs off instead of strafing (m).
    pub const KEEP_AWAY: f32 = 4.0;

    /// Advances the machine one tick.
    pub fn step(self, s: &Senses, st: &EnemyStats) -> (Trojan, Action) {
        match self {
            Trojan::Disguised => {
                if s.hurt || (s.sees_player && s.dist <= st.trigger_range) {
                    (Trojan::Unfold { t: st.fuse }, Action::Idle)
                } else {
                    (Trojan::Disguised, Action::Idle)
                }
            }
            Trojan::Unfold { t } => {
                let t = t - s.dt;
                if t <= 0.0 {
                    (Trojan::Hunt { cool: st.reaction }, Action::Idle)
                } else {
                    (Trojan::Unfold { t }, Action::Idle)
                }
            }
            Trojan::Hunt { cool } => {
                let cool = cool - s.dt;
                if !s.sees_player || s.dist > st.attack_range {
                    (Trojan::Hunt { cool }, Action::Approach)
                } else if cool <= 0.0 {
                    (Trojan::Windup { t: st.windup }, Action::Idle)
                } else if s.dist < Self::KEEP_AWAY {
                    (Trojan::Hunt { cool }, Action::Retreat)
                } else {
                    (Trojan::Hunt { cool }, Action::Strafe)
                }
            }
            Trojan::Windup { t } => {
                let t = t - s.dt;
                if t <= 0.0 {
                    (
                        Trojan::Hunt {
                            cool: st.attack_cooldown,
                        },
                        Action::Fire,
                    )
                } else {
                    (Trojan::Windup { t }, Action::Idle)
                }
            }
        }
    }
}

/// Ransomware: a slow, heavy lock-holder. Dormant until it sees the player, then
/// advances relentlessly and fires bursts after a long wind-up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ransomware {
    /// Waiting.
    Dormant,
    /// Advancing on the player.
    Advance {
        /// Seconds until it may wind up a burst.
        cool: f32,
    },
    /// Charging a burst.
    Windup {
        /// Seconds left.
        t: f32,
    },
    /// Firing a burst.
    Burst {
        /// Shots left.
        left: u32,
        /// Seconds to the next shot.
        t: f32,
    },
}

impl Ransomware {
    /// Seconds between shots in a burst.
    pub const BURST_GAP: f32 = 0.18;
    /// It stops advancing inside this distance (m).
    pub const HOLD: f32 = 3.0;

    /// Advances the machine one tick.
    pub fn step(self, s: &Senses, st: &EnemyStats) -> (Ransomware, Action) {
        match self {
            Ransomware::Dormant => {
                if s.hurt || s.sees_player {
                    (Ransomware::Advance { cool: st.reaction }, Action::Idle)
                } else {
                    (Ransomware::Dormant, Action::Idle)
                }
            }
            Ransomware::Advance { cool } => {
                let cool = cool - s.dt;
                if s.sees_player && s.dist <= st.attack_range && cool <= 0.0 {
                    (Ransomware::Windup { t: st.windup }, Action::Idle)
                } else if s.dist <= Self::HOLD && s.sees_player {
                    (Ransomware::Advance { cool }, Action::Idle)
                } else {
                    (Ransomware::Advance { cool }, Action::Approach)
                }
            }
            Ransomware::Windup { t } => {
                let t = t - s.dt;
                if t <= 0.0 {
                    (
                        Ransomware::Burst {
                            left: st.burst.max(1),
                            t: 0.0,
                        },
                        Action::Idle,
                    )
                } else {
                    (Ransomware::Windup { t }, Action::Idle)
                }
            }
            Ransomware::Burst { left, t } => {
                let t = t - s.dt;
                if t > 0.0 {
                    return (Ransomware::Burst { left, t }, Action::Idle);
                }
                let left = left - 1;
                if left == 0 {
                    (
                        Ransomware::Advance {
                            cool: st.attack_cooldown,
                        },
                        Action::Fire,
                    )
                } else {
                    (
                        Ransomware::Burst {
                            left,
                            t: Self::BURST_GAP,
                        },
                        Action::Fire,
                    )
                }
            }
        }
    }
}

/// Rootkit: invisible stalker. Approaches unseen, winds up (a whisper) and strikes hard;
/// a scan reveals it and it bolts until it has been unseen for its flee time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rootkit {
    /// Closing in.
    Stalk,
    /// About to strike (whispers).
    Windup {
        /// Seconds left.
        t: f32,
    },
    /// Backing off after a strike.
    Recover {
        /// Seconds left.
        t: f32,
    },
    /// Seen: running.
    Flee {
        /// Unseen seconds left before it returns.
        t: f32,
    },
}

impl Rootkit {
    /// Advances the machine one tick.
    pub fn step(self, s: &Senses, st: &EnemyStats) -> (Rootkit, Action) {
        if s.revealed {
            return (Rootkit::Flee { t: st.flee_time }, Action::Retreat);
        }
        match self {
            Rootkit::Stalk => {
                if s.dist <= st.attack_range {
                    (Rootkit::Windup { t: st.windup }, Action::Idle)
                } else {
                    (Rootkit::Stalk, Action::Approach)
                }
            }
            Rootkit::Windup { t } => {
                let t = t - s.dt;
                if t <= 0.0 {
                    (
                        Rootkit::Recover {
                            t: st.attack_cooldown,
                        },
                        Action::Strike,
                    )
                } else {
                    (Rootkit::Windup { t }, Action::Idle)
                }
            }
            Rootkit::Recover { t } => {
                let t = t - s.dt;
                if t <= 0.0 {
                    (Rootkit::Stalk, Action::Approach)
                } else {
                    (Rootkit::Recover { t }, Action::Retreat)
                }
            }
            Rootkit::Flee { t } => {
                let t = t - s.dt;
                if t <= 0.0 {
                    (Rootkit::Stalk, Action::Approach)
                } else {
                    (Rootkit::Flee { t }, Action::Retreat)
                }
            }
        }
    }
}

/// Logic bomb: ticks where it lies. Coming close lights the fuse (which cannot be undone);
/// shooting it sets it off at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LogicBomb {
    /// Waiting for a trigger.
    Armed,
    /// Counting down.
    Fuse {
        /// Seconds left.
        t: f32,
    },
    /// Detonated.
    Spent,
}

impl LogicBomb {
    /// Tick interval while armed (s).
    pub const ARMED_TICK: f32 = 1.1;

    /// Advances the machine one tick.
    pub fn step(self, s: &Senses, st: &EnemyStats) -> (LogicBomb, Action) {
        match self {
            LogicBomb::Armed => {
                if s.hurt {
                    (LogicBomb::Spent, Action::Explode)
                } else if s.dist <= st.trigger_range {
                    (LogicBomb::Fuse { t: st.fuse }, Action::Idle)
                } else {
                    (LogicBomb::Armed, Action::Idle)
                }
            }
            LogicBomb::Fuse { t } => {
                let t = t - s.dt;
                if s.hurt || t <= 0.0 {
                    (LogicBomb::Spent, Action::Explode)
                } else {
                    (LogicBomb::Fuse { t }, Action::Idle)
                }
            }
            LogicBomb::Spent => (LogicBomb::Spent, Action::Idle),
        }
    }

    /// Seconds between ticks: slow while armed, quickening through the fuse.
    pub fn tick_interval(&self, st: &EnemyStats) -> f32 {
        match *self {
            LogicBomb::Armed => Self::ARMED_TICK,
            LogicBomb::Fuse { t } => {
                let k = (t / st.fuse.max(0.01)).clamp(0.0, 1.0);
                0.06 + 0.3 * k
            }
            LogicBomb::Spent => f32::INFINITY,
        }
    }
}
