//! Shared vocabulary between feature plugins: messages, a few shared components and the
//! fixed-step interpolation. Plugins talk through these instead of each other's internals.

use crate::rules::combat::WeaponSlot;
use crate::rules::grid::Grid;
use crate::rules::spawn::EnemyKind;
use crate::state::{AppState, FrameSet};
use bevy::prelude::*;

/// Render layer of the world.
pub const WORLD_LAYER: usize = 0;
/// Render layer of the first-person weapon.
pub const VIEW_LAYER: usize = 1;

/// Simulation position, advanced in `FixedUpdate` and interpolated into `Transform`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SimPos {
    /// Position after the latest fixed tick.
    pub cur: Vec3,
    /// Position after the tick before.
    pub prev: Vec3,
}

impl SimPos {
    /// A position with no motion history.
    pub fn at(p: Vec3) -> Self {
        Self { cur: p, prev: p }
    }

    /// Teleports without interpolating across the jump.
    pub fn snap(&mut self, p: Vec3) {
        self.cur = p;
        self.prev = p;
    }
}

/// Something weapons can hit: a sphere of `radius` centred `center_y` above the
/// entity's position.
#[derive(Component, Debug, Clone, Copy)]
pub struct Hittable {
    /// Hit sphere radius (m).
    pub radius: f32,
    /// Height of the sphere centre above the position (m).
    pub center_y: f32,
}

/// Despawned whenever the sector changes.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SectorScoped;

/// The collision grid of the current sector.
#[derive(Resource, Debug, Clone, Deref, DerefMut)]
pub struct LevelGrid(pub Grid);

/// The player's integrity and cycles, shared by the player (damage, scan), weapons
/// (spending) and the HUD (display).
#[derive(Resource, Debug, Clone)]
pub struct Vitals {
    /// Integrity (health).
    pub integrity: crate::rules::combat::Health,
    /// Cycles (energy).
    pub cycles: crate::rules::energy::EnergyPool,
    /// Weapons owned, by slot index.
    pub owned: [bool; 4],
}

impl Default for Vitals {
    fn default() -> Self {
        Self {
            integrity: crate::rules::combat::Health::full(100.0),
            cycles: crate::rules::energy::EnergyPool::new(60.0, 100.0),
            owned: [true, false, false, false],
        }
    }
}

/// Parent of the first-person weapon models (child of the eye pivot).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ViewModelAnchor;

/// The player's world camera.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct WorldCamera;

/// A zone that slows enemies inside it (quarantine cells).
#[derive(Component, Debug, Clone, Copy)]
pub struct SlowZone {
    /// Radius (m).
    pub radius: f32,
    /// Fraction of speed removed (0..1).
    pub slow: f32,
}

/// Kick the view (degrees of pitch and yaw).
#[derive(Message, Debug, Clone, Copy)]
pub struct Recoil {
    /// Upward pitch kick (degrees).
    pub pitch: f32,
    /// Sideways yaw kick (degrees, signed).
    pub yaw: f32,
}

/// The scan pulse as the world sees it (written by the player plugin, read by surface,
/// enemy and breach materials).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct ScanField {
    /// Pulse origin.
    pub origin: Vec3,
    /// Current wavefront radius (m).
    pub radius: f32,
    /// Overall strength 0..1 (fades out at the end of the pulse).
    pub strength: f32,
    /// Seconds since the pulse began.
    pub age: f32,
}

impl ScanField {
    /// True if `p` has been swept by the wavefront of a live pulse.
    pub fn reveals(&self, p: Vec3) -> bool {
        self.strength > 0.05 && p.distance(self.origin) <= self.radius
    }
}

/// Sector corruption as the world sees it (written by the corruption plugin).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct CorruptionView {
    /// 0..100.
    pub value: f32,
    /// Symptom strengths.
    pub symptoms: crate::rules::corruption::Symptoms,
}

/// A read-only view of the player for other plugins.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct PlayerView {
    /// Feet position.
    pub pos: Vec3,
    /// Eye position.
    pub eye: Vec3,
    /// Look direction.
    pub forward: Vec3,
    /// Integrity left.
    pub integrity: f32,
    /// False once dead.
    pub alive: bool,
}

/// Sound effects the audio plugin synthesises (see `audio::synth`).
pub use crate::audio::synth::SoundId as Sfx;

/// Emissive colour that ignores camera exposure (alpha 0 in Bevy's emissive). 1.0 is
/// display white before tonemapping; values above 1 bloom.
pub fn glow(r: f32, g: f32, b: f32) -> LinearRgba {
    LinearRgba::new(r, g, b, 0.0)
}

/// Play a sound, positional if `at` is given.
#[derive(Message, Debug, Clone, Copy)]
pub struct PlaySfx {
    /// Which sound.
    pub sfx: Sfx,
    /// World position for spatial playback.
    pub at: Option<Vec3>,
    /// Linear gain.
    pub gain: f32,
    /// Playback speed (pitch).
    pub pitch: f32,
}

impl PlaySfx {
    /// A non-positional sound at unit gain and pitch.
    pub fn ui(sfx: Sfx) -> Self {
        Self {
            sfx,
            at: None,
            gain: 1.0,
            pitch: 1.0,
        }
    }

    /// A positional sound at unit gain and pitch.
    pub fn at(sfx: Sfx, pos: Vec3) -> Self {
        Self {
            sfx,
            at: Some(pos),
            gain: 1.0,
            pitch: 1.0,
        }
    }

    /// Sets the gain.
    pub fn gain(mut self, gain: f32) -> Self {
        self.gain = gain;
        self
    }

    /// Sets the pitch.
    pub fn pitch(mut self, pitch: f32) -> Self {
        self.pitch = pitch;
        self
    }
}

/// The player fired a weapon.
#[derive(Message, Debug, Clone, Copy)]
pub struct ShotFired {
    /// Weapon.
    pub slot: WeaponSlot,
    /// Muzzle position in the world.
    pub muzzle: Vec3,
    /// Aim direction.
    pub dir: Vec3,
    /// Charge fraction (CHECKSUM), 1 otherwise.
    pub charge: f32,
}

/// A visible shot path for tracers.
#[derive(Message, Debug, Clone, Copy)]
pub struct ShotTrace {
    /// Start.
    pub from: Vec3,
    /// End.
    pub to: Vec3,
    /// Weapon.
    pub slot: WeaponSlot,
}

/// What a shot struck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImpactKind {
    /// Walls, floor, props.
    World,
    /// An enemy.
    Enemy,
}

/// A shot or blast struck something.
#[derive(Message, Debug, Clone, Copy)]
pub struct Impact {
    /// Point of impact.
    pub point: Vec3,
    /// Surface normal (or reversed shot direction for enemies).
    pub normal: Vec3,
    /// Surface class.
    pub kind: ImpactKind,
    /// Relative size of the effect (1 = sidearm).
    pub scale: f32,
}

/// Damage dealt to a hittable entity (enemy or boss).
#[derive(Message, Debug, Clone, Copy)]
pub struct DamageEnemy {
    /// Target.
    pub target: Entity,
    /// Amount.
    pub amount: f32,
    /// Where it hit.
    pub point: Vec3,
    /// Shot direction (for knockback).
    pub dir: Vec3,
    /// Knockback speed (m/s).
    pub knockback: f32,
}

/// Damage dealt to the player.
#[derive(Message, Debug, Clone, Copy)]
pub struct DamagePlayer {
    /// Amount.
    pub amount: f32,
    /// Where it came from (for the damage indicator).
    pub from: Option<Vec3>,
    /// Ongoing drain (corruption, hazards): ignores the hit grace and plays no hurt cue.
    pub silent: bool,
}

impl DamagePlayer {
    /// A hit from a position.
    pub fn hit(amount: f32, from: Vec3) -> Self {
        Self {
            amount,
            from: Some(from),
            silent: false,
        }
    }

    /// A silent drain.
    pub fn drain(amount: f32) -> Self {
        Self {
            amount,
            from: None,
            silent: true,
        }
    }
}

/// An enemy (or the boss) died.
#[derive(Message, Debug, Clone, Copy)]
pub struct EnemyKilled {
    /// Kind, `None` for the boss.
    pub kind: Option<EnemyKind>,
    /// Where.
    pub pos: Vec3,
}

/// A blast that damages everything in range (logic bombs, boss).
#[derive(Message, Debug, Clone, Copy)]
pub struct Explosion {
    /// Centre.
    pub pos: Vec3,
    /// Radius.
    pub radius: f32,
    /// Damage at the centre.
    pub damage: f32,
    /// Also damages the player.
    pub hurts_player: bool,
}

/// Request a camera shake (trauma 0..1).
#[derive(Message, Debug, Clone, Copy)]
pub struct Trauma(pub f32);

/// Where a spawned enemy came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnOrigin {
    /// Placed in the map.
    Placed,
    /// Crawled from a vent or ambush.
    Ambush,
    /// Leaked or waved from a breach entity.
    Breach(Entity),
    /// Summoned by the boss.
    Boss,
}

/// Ask the enemies plugin to spawn an enemy.
#[derive(Message, Debug, Clone, Copy)]
pub struct SpawnEnemy {
    /// Kind.
    pub kind: EnemyKind,
    /// Feet position.
    pub pos: Vec3,
    /// Trojan only: disguised as a terminal rather than a cache.
    pub as_terminal: bool,
    /// Origin.
    pub origin: SpawnOrigin,
}

/// A scan pulse was emitted.
#[derive(Message, Debug, Clone, Copy)]
pub struct ScanPulse {
    /// Origin.
    pub origin: Vec3,
}

/// The system set that writes interpolated transforms; camera effects run after it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InterpolateSet;

/// Interpolates every [`SimPos`] into its `Transform` between fixed ticks.
fn interpolate(fixed: Res<Time<Fixed>>, mut q: Query<(&SimPos, &mut Transform)>) {
    let a = fixed.overstep_fraction();
    for (sim, mut tf) in &mut q {
        tf.translation = sim.prev.lerp(sim.cur, a);
    }
}

/// Records the previous position before each fixed tick.
fn snapshot(mut q: Query<&mut SimPos>) {
    for mut sim in &mut q {
        sim.prev = sim.cur;
    }
}

/// The player took a pickup.
#[derive(Message, Debug, Clone, Copy)]
pub struct PickedUp {
    /// What it was.
    pub kind: crate::rules::pickups::PickupKind,
    /// Integrity or cycles restored (0 for tokens and new weapons).
    pub amount: f32,
    /// Where it was.
    pub pos: Vec3,
}

/// The log fragment on screen, if any (the HUD draws it; the pickups plugin opens it).
#[derive(Resource, Debug, Clone, Default)]
pub struct OpenLog {
    /// Index into the current sector's `logs`.
    pub index: Option<usize>,
    /// Seconds since it opened (drives the type-on effect).
    pub age: f32,
}

/// Registers the shared messages and the interpolation systems.
pub struct CommonPlugin;

impl Plugin for CommonPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PlaySfx>()
            .add_message::<ShotFired>()
            .add_message::<ShotTrace>()
            .add_message::<Impact>()
            .add_message::<DamageEnemy>()
            .add_message::<DamagePlayer>()
            .add_message::<EnemyKilled>()
            .add_message::<Explosion>()
            .add_message::<Trauma>()
            .add_message::<SpawnEnemy>()
            .add_message::<ScanPulse>()
            .add_message::<Recoil>()
            .add_message::<PickedUp>()
            .init_resource::<OpenLog>()
            .init_resource::<PlayerView>()
            .init_resource::<Vitals>()
            .init_resource::<ScanField>()
            .init_resource::<CorruptionView>()
            .add_systems(FixedPreUpdate, snapshot.run_if(in_state(AppState::Playing)))
            .add_systems(
                Update,
                interpolate.in_set(FrameSet::Visual).in_set(InterpolateSet),
            );
    }
}
