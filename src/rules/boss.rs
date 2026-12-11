//! The zero-day boss: phases from remaining integrity, and the timers that decide what it
//! does in each. The plugin turns the returned [`Act`]s into bolts, spawns and motion.
//!
//! Each phase changes the arena as well as the boss:
//! - **Signature** (unknown attack): the arena is lit; the boss holds the centre, fires
//!   rotating volleys and summons worms.
//! - **Escalation** (privilege escalation): the lights die; the boss teleports and one
//!   quadrant of the floor is corrupted at a time, announced a beat before it burns.
//! - **Payload**: a corruption ring closes on the centre; the boss winds up and charges.
//!
//! Between phases it roars and is untouchable for `transition_time`.

use super::tuning::BossTuning;
use glam::Vec2;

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

impl Phase {
    /// HUD name.
    pub fn label(self) -> &'static str {
        match self {
            Phase::Signature => "SIGNATURE UNKNOWN",
            Phase::Escalation => "PRIVILEGE ESCALATION",
            Phase::Payload => "PAYLOAD DEPLOYED",
        }
    }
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

/// Something the boss does this step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// A phase change begins (roar, arena change, invulnerable).
    Roar(Phase),
    /// Fire `count` bolts evenly around the boss, the pattern turned by `offset` radians.
    Volley {
        /// Bolts in the ring.
        count: u32,
        /// Rotation of the ring (each volley turns, so the gaps move).
        offset: f32,
    },
    /// Summon this many worms from the vents.
    Summon(u32),
    /// Jump to a new spot.
    Teleport,
    /// The corrupted quadrant moves to this one (0..4); it burns after `floor_warn`.
    FloorShift(u8),
    /// Start winding up a charge (the tell).
    ChargeWindup,
    /// Charge now, at the player's current position.
    Charge,
}

/// Order the corrupted quadrant moves through: across, then around.
const FLOOR_ORDER: [u8; 4] = [0, 2, 1, 3];
/// Each volley turns by this fraction of the gap between bolts.
const VOLLEY_TURN: f32 = 0.5;
/// Volleys slow by this factor once the boss also teleports or charges.
const LATE_VOLLEY_SLOWDOWN: f32 = 1.4;
/// Summons slow by this factor in the escalation phase.
const LATE_SUMMON_SLOWDOWN: f32 = 1.5;

/// Charge state (payload phase).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Charge {
    /// Waiting for the next charge.
    Idle,
    /// Winding up; charges when `t` runs out.
    Windup {
        /// Seconds left.
        t: f32,
    },
}

/// The boss's timers.
#[derive(Clone, Debug, PartialEq)]
pub struct Mind {
    /// Current phase.
    pub phase: Phase,
    /// Seconds of phase transition left (untouchable while > 0).
    pub transition: f32,
    /// Index into the corrupted-floor order; `None` before the escalation phase.
    floor_step: Option<usize>,
    /// Seconds since the corrupted quadrant last moved.
    pub since_shift: f32,
    /// Radius of the closing ring (payload phase).
    pub ring: f32,
    /// Charge state.
    pub charge: Charge,
    volley: f32,
    summon: f32,
    teleport: f32,
    floor: f32,
    charge_timer: f32,
    volleys: u32,
}

impl Mind {
    /// A fresh boss in its first phase. The first volley and summon come after a beat.
    pub fn new(t: &BossTuning) -> Self {
        Self {
            phase: Phase::Signature,
            transition: 0.0,
            floor_step: None,
            since_shift: 0.0,
            ring: t.ring_start,
            charge: Charge::Idle,
            volley: t.volley_interval,
            summon: t.summon_interval * 0.5,
            teleport: t.teleport_interval,
            floor: t.floor_cycle,
            charge_timer: t.charge_interval,
            volleys: 0,
        }
    }

    /// True while hits do nothing.
    pub fn invulnerable(&self) -> bool {
        self.transition > 0.0
    }

    /// The corrupted quadrant and whether it burns yet (`false` = still the warning).
    pub fn floor(&self, t: &BossTuning) -> Option<(u8, bool)> {
        if self.phase != Phase::Escalation || self.invulnerable() {
            return None;
        }
        self.floor_step.map(|i| {
            (
                FLOOR_ORDER[i % FLOOR_ORDER.len()],
                self.since_shift >= t.floor_warn,
            )
        })
    }

    /// Advances the boss by `dt` at `hp` of `max`, returning what it does.
    pub fn step(&mut self, dt: f32, hp: f32, max: f32, t: &BossTuning) -> Vec<Act> {
        let mut acts = Vec::new();
        let want = phase_for(hp, max, t);
        if want > self.phase {
            self.phase = want;
            self.transition = t.transition_time;
            self.charge = Charge::Idle;
            acts.push(Act::Roar(want));
            return acts;
        }
        if self.transition > 0.0 {
            self.transition = (self.transition - dt).max(0.0);
            return acts;
        }
        let late = self.phase > Phase::Signature;
        // Volleys in every phase, slower once other attacks join in.
        self.volley -= dt;
        if self.volley <= 0.0 {
            self.volley = t.volley_interval * if late { LATE_VOLLEY_SLOWDOWN } else { 1.0 };
            let count = t.volley_count.max(1);
            let gap = std::f32::consts::TAU / count as f32;
            let offset = (self.volleys as f32 * VOLLEY_TURN * gap) % std::f32::consts::TAU;
            self.volleys += 1;
            acts.push(Act::Volley { count, offset });
        }
        match self.phase {
            Phase::Signature | Phase::Escalation => {
                self.summon -= dt;
                if self.summon <= 0.0 {
                    self.summon = t.summon_interval * if late { LATE_SUMMON_SLOWDOWN } else { 1.0 };
                    acts.push(Act::Summon(t.summon_count));
                }
            }
            Phase::Payload => {}
        }
        if self.phase == Phase::Escalation {
            self.teleport -= dt;
            if self.teleport <= 0.0 {
                self.teleport = t.teleport_interval;
                acts.push(Act::Teleport);
            }
            self.since_shift += dt;
            self.floor -= dt;
            if self.floor_step.is_none() || self.floor <= 0.0 {
                self.floor = t.floor_cycle;
                self.since_shift = 0.0;
                let i = self.floor_step.map_or(0, |i| i + 1);
                self.floor_step = Some(i);
                acts.push(Act::FloorShift(FLOOR_ORDER[i % FLOOR_ORDER.len()]));
            }
        }
        if self.phase == Phase::Payload {
            self.ring = (self.ring - t.ring_speed * dt).max(t.ring_min);
            match self.charge {
                Charge::Idle => {
                    self.charge_timer -= dt;
                    if self.charge_timer <= 0.0 {
                        self.charge_timer = t.charge_interval;
                        self.charge = Charge::Windup { t: t.charge_windup };
                        acts.push(Act::ChargeWindup);
                    }
                }
                Charge::Windup { t: left } => {
                    let left = left - dt;
                    if left <= 0.0 {
                        self.charge = Charge::Idle;
                        acts.push(Act::Charge);
                    } else {
                        self.charge = Charge::Windup { t: left };
                    }
                }
            }
        }
        acts
    }
}

/// The floor quadrant (0..4) of an offset from the arena centre:
/// 0 = +x +z, 1 = -x +z, 2 = -x -z, 3 = +x -z.
pub fn quadrant_of(offset: Vec2) -> u8 {
    match (offset.x >= 0.0, offset.y >= 0.0) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    }
}

/// Damage per second the arena deals to the player at `offset` from its centre.
pub fn arena_dps(mind: &Mind, offset: Vec2, t: &BossTuning) -> f32 {
    let mut dps = 0.0;
    if let Some((q, true)) = mind.floor(t)
        && quadrant_of(offset) == q
    {
        dps += t.floor_dps;
    }
    if mind.phase == Phase::Payload && !mind.invulnerable() && offset.length() > mind.ring {
        dps += t.ring_dps;
    }
    dps
}
