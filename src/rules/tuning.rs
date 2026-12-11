//! Every gameplay number in one serde schema, loaded from `assets/tuning.ron`.
//!
//! The file is also embedded at compile time ([`Tuning::embedded`]) so the game and the
//! tests always have a valid copy even when the asset folder is missing.

use serde::Deserialize;

/// The embedded copy of `assets/tuning.ron`.
pub const EMBEDDED_RON: &str = include_str!("../../assets/tuning.ron");

/// Root of the tuning file.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Tuning {
    /// Movement and body.
    pub player: PlayerTuning,
    /// The shared cycles pool.
    pub energy: EnergyTuning,
    /// The scan pulse (the player's only light).
    pub scan: ScanTuning,
    /// The four weapons.
    pub weapons: WeaponsTuning,
    /// The five enemy types.
    pub enemies: EnemiesTuning,
    /// The zero-day boss.
    pub boss: BossTuning,
    /// Breaches and patching.
    pub breach: BreachTuning,
    /// Sector corruption and its symptoms.
    pub corruption: CorruptionTuning,
    /// Caches and pickups.
    pub pickups: PickupTuning,
    /// Doors, ambushes and safe rooms.
    pub world: WorldTuning,
    /// Camera shake, recoil and flash.
    pub feel: FeelTuning,
    /// Mix levels.
    pub audio: AudioTuning,
}

impl Tuning {
    /// Parses a tuning document.
    pub fn from_ron(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(text)
    }

    /// The copy compiled into the binary. Panics only if the shipped file is invalid,
    /// which the test suite rules out.
    pub fn embedded() -> Self {
        Self::from_ron(EMBEDDED_RON).expect("embedded assets/tuning.ron must parse")
    }

    /// Stats for one weapon slot.
    pub fn weapon(&self, slot: crate::rules::combat::WeaponSlot) -> &WeaponStats {
        use crate::rules::combat::WeaponSlot::*;
        match slot {
            Ping => &self.weapons.ping,
            Frag => &self.weapons.frag,
            Checksum => &self.weapons.checksum,
            Quarantine => &self.weapons.quarantine,
        }
    }

    /// Stats for one enemy kind.
    pub fn enemy(&self, kind: crate::rules::spawn::EnemyKind) -> &EnemyStats {
        use crate::rules::spawn::EnemyKind::*;
        match kind {
            Worm => &self.enemies.worm,
            Trojan => &self.enemies.trojan,
            Ransomware => &self.enemies.ransomware,
            Rootkit => &self.enemies.rootkit,
            LogicBomb => &self.enemies.logic_bomb,
        }
    }
}

/// Player movement and body.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PlayerTuning {
    /// Walk speed (m/s).
    pub walk_speed: f32,
    /// Sprint speed (m/s).
    pub sprint_speed: f32,
    /// Ground acceleration (m/s²).
    pub accel: f32,
    /// Deceleration when no input (m/s²).
    pub decel: f32,
    /// Dash speed (m/s).
    pub dash_speed: f32,
    /// Dash duration (s).
    pub dash_time: f32,
    /// Dash cooldown (s).
    pub dash_cooldown: f32,
    /// Collision radius (m).
    pub radius: f32,
    /// Eye height (m).
    pub eye_height: f32,
    /// Maximum integrity.
    pub max_integrity: f32,
    /// Starting integrity for a fresh run.
    pub start_integrity: f32,
    /// Seconds of invulnerability after taking a hit.
    pub hurt_grace: f32,
    /// Head-bob amplitude (m) at walk speed.
    pub bob_amount: f32,
    /// Head-bob frequency (Hz) at walk speed.
    pub bob_freq: f32,
    /// Default mouse sensitivity (radians per count).
    pub mouse_sensitivity: f32,
    /// Horizontal field of view in degrees at 16:9.
    pub fov_deg: f32,
    /// Interaction reach (m).
    pub interact_range: f32,
    /// Suit lamp brightness (lumens): just enough to read the floor near you.
    pub lamp_intensity: f32,
    /// Suit lamp reach (m).
    pub lamp_range: f32,
}

/// The cycles pool shared by scan pulse and weapons.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct EnergyTuning {
    /// Pool capacity.
    pub max_cycles: f32,
    /// Cycles at the start of a fresh run.
    pub start_cycles: f32,
    /// Idle trickle regeneration (cycles/s), only below `trickle_cap`.
    pub trickle_rate: f32,
    /// Trickle stops at this level; above it only pickups help.
    pub trickle_cap: f32,
    /// Delay after spending before the trickle resumes (s).
    pub trickle_delay: f32,
}

/// The scan pulse.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ScanTuning {
    /// Cycles per pulse.
    pub cost: f32,
    /// Minimum time between pulses (s).
    pub cooldown: f32,
    /// How fast the wavefront expands (m/s).
    pub expand_speed: f32,
    /// Maximum radius (m).
    pub max_radius: f32,
    /// Total lifetime of the reveal (s), including fade.
    pub duration: f32,
    /// Fraction of `duration` spent fading out at the end.
    pub fade_fraction: f32,
    /// Peak intensity of the pulse light (lumens).
    pub light_intensity: f32,
    /// Range of the pulse light at full radius (m).
    pub light_range: f32,
    /// How long an enemy stays tagged after the wavefront passes (s).
    pub tag_time: f32,
}

/// Stats for one weapon. Unused fields stay at zero.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct WeaponStats {
    /// Display name.
    pub name: String,
    /// Cycles per shot (0 for the sidearm).
    pub cost: f32,
    /// Damage per pellet / bolt at full charge.
    pub damage: f32,
    /// Pellets per shot.
    pub pellets: u32,
    /// Spread cone half-angle (degrees).
    pub spread_deg: f32,
    /// Seconds between shots.
    pub fire_interval: f32,
    /// Maximum range (m).
    pub range: f32,
    /// Damage falloff starts here (m).
    pub falloff_start: f32,
    /// Damage reaches `falloff_floor` here (m).
    pub falloff_end: f32,
    /// Fraction of damage left past `falloff_end`.
    pub falloff_floor: f32,
    /// Sidearm magazine size (0 = uses cycles only).
    pub magazine: u32,
    /// Sidearm: seconds per regenerated round.
    pub regen_interval: f32,
    /// Sidearm: idle seconds before regeneration starts.
    pub regen_delay: f32,
    /// Charge time to full power (s), 0 = no charge.
    pub charge_time: f32,
    /// Minimum damage fraction of an uncharged shot.
    pub min_charge: f32,
    /// Shot passes through every enemy on its line.
    pub pierce: bool,
    /// Projectile speed (m/s), 0 = hitscan.
    pub projectile_speed: f32,
    /// Area field radius (m).
    pub field_radius: f32,
    /// Area field lifetime (s).
    pub field_time: f32,
    /// Area field damage per second.
    pub field_dps: f32,
    /// Area field movement slow (0..1 fraction removed).
    pub field_slow: f32,
    /// View recoil kick in pitch (degrees).
    pub recoil_pitch: f32,
    /// View recoil random yaw (degrees).
    pub recoil_yaw: f32,
    /// View-model kick back (m).
    pub kick: f32,
    /// Muzzle-flash light intensity (lumens).
    pub flash_intensity: f32,
    /// Muzzle-flash light range (m).
    pub flash_range: f32,
    /// Camera trauma added per shot.
    pub trauma: f32,
    /// Knockback impulse applied to enemies (m/s).
    pub knockback: f32,
}

/// The four weapon stat blocks.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct WeaponsTuning {
    /// Sidearm.
    pub ping: WeaponStats,
    /// Close-range spread.
    pub frag: WeaponStats,
    /// Charged piercing shot.
    pub checksum: WeaponStats,
    /// Area denial.
    pub quarantine: WeaponStats,
}

/// Stats for one enemy kind. Unused fields stay at zero.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct EnemyStats {
    /// Hit points.
    pub hp: f32,
    /// Move speed (m/s).
    pub speed: f32,
    /// Damage per attack.
    pub damage: f32,
    /// Distance at which an attack starts (m).
    pub attack_range: f32,
    /// Seconds between attacks.
    pub attack_cooldown: f32,
    /// Telegraph before the attack lands (s).
    pub windup: f32,
    /// Projectile speed for ranged attacks (m/s).
    pub projectile_speed: f32,
    /// Notices the player within this range (m).
    pub sight_range: f32,
    /// Collision radius (m).
    pub radius: f32,
    /// Seconds before first attack after noticing the player.
    pub reaction: f32,
    /// Trojan: reveal distance (m). Logic bomb: trigger distance (m).
    pub trigger_range: f32,
    /// Logic bomb fuse (s) / trojan unfold time (s).
    pub fuse: f32,
    /// Logic bomb blast radius (m) / ransomware lock radius (m).
    pub area_radius: f32,
    /// Rootkit: seconds it flees once seen.
    pub flee_time: f32,
    /// Fraction of knockback ignored (0..1).
    pub knock_resist: f32,
    /// Projectiles per burst (ransomware).
    pub burst: u32,
}

/// All five enemy stat blocks.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct EnemiesTuning {
    /// Fast, weak swarmers.
    pub worm: EnemyStats,
    /// Disguised ambushers.
    pub trojan: EnemyStats,
    /// Lockers of doors and caches.
    pub ransomware: EnemyStats,
    /// Invisible stalkers.
    pub rootkit: EnemyStats,
    /// Ticking mines.
    pub logic_bomb: EnemyStats,
    /// Seconds an enemy flashes and staggers after a hit.
    pub hit_stagger: f32,
    /// Contact damage cooldown for melee hits (s).
    pub melee_cooldown: f32,
}

/// The zero-day boss.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct BossTuning {
    /// Hit points.
    pub hp: f32,
    /// HP fractions where phase 2 and phase 3 begin.
    pub phase_thresholds: (f32, f32),
    /// Seconds of invulnerable transition between phases.
    pub transition_time: f32,
    /// Phase 1: seconds between projectile volleys.
    pub volley_interval: f32,
    /// Phase 1: projectiles per volley.
    pub volley_count: u32,
    /// Boss projectile speed (m/s).
    pub projectile_speed: f32,
    /// Boss projectile damage.
    pub projectile_damage: f32,
    /// Phase 1: seconds between worm summons.
    pub summon_interval: f32,
    /// Phase 1: worms per summon.
    pub summon_count: u32,
    /// Phase 2: seconds between teleports.
    pub teleport_interval: f32,
    /// Phase 2: corrupted floor damage per second.
    pub floor_dps: f32,
    /// Phase 2: seconds per rotation step of the corrupted floor pattern.
    pub floor_cycle: f32,
    /// Phase 3: starting radius of the closing ring (m).
    pub ring_start: f32,
    /// Phase 3: minimum ring radius (m).
    pub ring_min: f32,
    /// Phase 3: ring shrink speed (m/s).
    pub ring_speed: f32,
    /// Phase 3: damage per second outside the ring.
    pub ring_dps: f32,
    /// Phase 3: charge speed (m/s).
    pub charge_speed: f32,
    /// Phase 3: charge contact damage.
    pub charge_damage: f32,
    /// Phase 3: seconds between charges.
    pub charge_interval: f32,
    /// Phase 3: wind-up (the tell) before a charge (s).
    pub charge_windup: f32,
    /// Phase 2: seconds a newly corrupted quadrant glows before it burns.
    pub floor_warn: f32,
    /// Phase 3: a charge ends after this many seconds or at a wall.
    pub charge_time: f32,
    /// Boss hit sphere radius (m).
    pub radius: f32,
    /// Phase 2: teleport destinations lie this far from the player (m, min and max).
    pub teleport_range: (f32, f32),
    /// Phases 1 and 3: speed the boss drifts back to the centre at (m/s).
    pub drift_speed: f32,
    /// Seconds the death sequence lasts before the run is won.
    pub death_time: f32,
}

/// Breaches and the patch minigame.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct BreachTuning {
    /// Distance at which a patch can be started (m).
    pub interact_range: f32,
    /// Compile only advances while the player stays within this radius (m).
    pub hold_radius: f32,
    /// Progress lost per second while outside the radius (fraction of total).
    pub regress_rate: f32,
    /// An open, idle breach leaks one worm every this many seconds…
    pub idle_spawn_interval: f32,
    /// …until this many of its worms are alive.
    pub idle_spawn_cap: u32,
    /// Seconds between waves at the start of a compile.
    pub wave_interval_start: f32,
    /// Seconds between waves at the end of a compile.
    pub wave_interval_end: f32,
    /// Worms in the first wave.
    pub wave_size_start: u32,
    /// Worms in the last wave.
    pub wave_size_end: u32,
    /// Seconds of silence before the first wave.
    pub first_wave_delay: f32,
    /// Compile waves also pour from vents within this distance of the breach (m).
    pub vent_reach: f32,
    /// Seconds between compile beeps while the player holds the area.
    pub beep_interval: f32,
}

/// Sector corruption.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct CorruptionTuning {
    /// Corruption at sector start.
    pub start: f32,
    /// Rise per second per open breach.
    pub rise_per_breach: f32,
    /// Extra rise per second during an active compile (the breach fights back).
    pub compile_rise: f32,
    /// Drop applied when a breach is sealed.
    pub seal_drop: f32,
    /// Thresholds that change how the world degrades (ascending).
    pub thresholds: (f32, f32, f32),
    /// Integrity lost per second at 100 corruption.
    pub max_drain: f32,
    /// HUD starts lying about ammo above this value.
    pub lie_ammo_from: f32,
    /// Phantom enemy pings appear above this value.
    pub lie_ping_from: f32,
    /// Fake error dialogs appear above this value.
    pub lie_dialog_from: f32,
    /// Phantom pings per second at 100 corruption.
    pub ping_rate_max: f32,
    /// Fake dialogs per second at 100 corruption.
    pub dialog_rate_max: f32,
    /// Chance per second of a lie episode at 100 corruption.
    pub lie_rate_max: f32,
    /// How long a lie episode lasts (s).
    pub lie_time: f32,
}

/// Pickup amounts.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PickupTuning {
    /// Integrity restored by a repair cache.
    pub integrity: f32,
    /// Cycles restored by a cycles cache.
    pub cycles: f32,
    /// Pickup radius (m).
    pub radius: f32,
    /// Integrity restored on retry if below this fraction of max.
    pub retry_min_integrity: f32,
    /// Cycles restored on retry if below this value.
    pub retry_min_cycles: f32,
}

/// Doors, ambushes and safe rooms.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct WorldTuning {
    /// A door opens when the player is this close (m).
    pub door_open_range: f32,
    /// Door opening speed (fraction per second).
    pub door_open_speed: f32,
    /// Door closing speed (fraction per second).
    pub door_close_speed: f32,
    /// Worms an ambush sends from each of its nearest vents, at most this many vents.
    pub ambush_vents: usize,
    /// Ambush extras appear at least this far behind the player (m).
    pub ambush_min_dist: f32,
    /// …and at most this far (m).
    pub ambush_max_dist: f32,
    /// Integrity repaired per second in a safe room.
    pub safe_regen_rate: f32,
    /// Safe rooms repair up to this fraction of max integrity.
    pub safe_regen_cap: f32,
    /// Ambush worms prefer vents in view and within this distance (m).
    pub ambush_vent_reach: f32,
    /// Seconds between an ambush springing and its flankers arriving behind.
    pub flank_delay: f32,
}

/// Feel parameters.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct FeelTuning {
    /// Trauma decay per second.
    pub trauma_decay: f32,
    /// Max camera shake offset in pitch/yaw (degrees).
    pub shake_angle: f32,
    /// Recoil recovery speed (1/s, exponential).
    pub recoil_recover: f32,
    /// Muzzle-flash light lifetime (s).
    pub flash_time: f32,
    /// Trauma when the player is hit.
    pub hurt_trauma: f32,
    /// Hit-marker display time (s).
    pub hitmarker_time: f32,
    /// Hit-stop on kills (s of slowed time).
    pub kill_stop: f32,
}

/// Mix levels (linear gain).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AudioTuning {
    /// Master gain.
    pub master: f32,
    /// Ambient drone gain.
    pub drone: f32,
    /// Weapon gain.
    pub weapons: f32,
    /// Enemy gain.
    pub enemies: f32,
    /// UI gain.
    pub ui: f32,
    /// World/props gain.
    pub world: f32,
    /// Seconds of silence before an ambush.
    pub ambush_silence: f32,
}
