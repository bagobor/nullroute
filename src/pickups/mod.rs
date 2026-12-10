//! Pickups (repair and cycles caches, weapons, auth tokens) and log terminals.
//!
//! The rules live in `rules::pickups`; this plugin places the things, animates them,
//! applies them when walked into and opens log fragments on `E`.
//!
//! A cycles cache shares its mesh and materials with the trojan that imitates it, so the
//! two can never drift apart: only a scan (or a glitch frame) tells them apart.

use crate::common::{LevelGrid, OpenLog, PickedUp, PlaySfx, PlayerView, SectorScoped, Sfx, Vitals};
use crate::config::Tune;
use crate::enemies::hazards::RansomLock;
use crate::enemies::visuals::EnemyAssets;
use crate::level::props::KEY_COLORS;
use crate::level::{CurrentSector, EnterSector, Run, SpawnLog, SpawnPickup};
use crate::player::PlayerInput;
use crate::rules::combat::WeaponSlot;
use crate::rules::pickups::{Collect, PickupKind, Pocket, collect};
use crate::state::{AppState, InRun, SimSet};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// Height a pickup floats at (m): matches the trojan's cache disguise.
const FLOAT: f32 = 0.5;
/// Bob amplitude (m) and rate (rad/s); spin rate (rad/s). Shared with the disguise.
const BOB: f32 = 0.05;
const BOB_RATE: f32 = 2.0;
const SPIN_RATE: f32 = 0.8;
/// Glow light that makes weapons and tokens findable in the dark (lm, m).
const BEACON_LM: f32 = 900.0;
const BEACON_RANGE: f32 = 5.0;
/// A log closes when the player walks this much beyond interact range (m).
const LOG_CLOSE_SLACK: f32 = 1.5;
/// Facing needed to read a log: dot of view and direction to the terminal.
const LOG_FACING: f32 = 0.5;

/// Something lying on the floor, waiting to be walked into.
#[derive(Component, Debug, Clone, Copy)]
pub struct Pickup {
    /// What it is.
    pub kind: PickupKind,
    /// Per-item phase for the bob, so a row of caches does not move in step.
    phase: f32,
}

/// The floating part of a pickup (bobs and spins).
#[derive(Component, Debug, Clone, Copy)]
struct Float;

/// The magenta lock ring shown while ransomware holds a cache.
#[derive(Component, Debug, Clone, Copy)]
struct LockRing;

/// A terminal that holds a log fragment.
#[derive(Component, Debug, Clone, Copy)]
pub struct LogPoint {
    /// Index into the current sector's `logs`.
    pub index: usize,
}

/// Meshes and materials for pickups.
#[derive(Resource, Debug, Clone)]
struct PickupAssets {
    cube: Handle<Mesh>,
    ring: Handle<Mesh>,
    repair_body: Handle<StandardMaterial>,
    repair_cross: Handle<StandardMaterial>,
    weapon: Handle<StandardMaterial>,
    keys: [Handle<StandardMaterial>; 3],
    lock: Handle<StandardMaterial>,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let glow = |c: LinearRgba, k: f32| StandardMaterial {
        base_color: Color::BLACK,
        emissive: crate::common::glow(c.red * k, c.green * k, c.blue * k),
        ..default()
    };
    let keys = KEY_COLORS.map(|c| materials.add(glow(c, 3.0)));
    commands.insert_resource(PickupAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        ring: meshes.add(Torus::new(0.36, 0.4)),
        repair_body: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.03, 0.035, 0.035),
            perceptual_roughness: 0.5,
            ..default()
        }),
        repair_cross: materials.add(glow(LinearRgba::rgb(0.85, 1.0, 0.95), 2.4)),
        weapon: materials.add(glow(LinearRgba::rgb(0.7, 0.92, 1.0), 2.0)),
        keys,
        lock: materials.add(glow(crate::level::surface::CORRUPTION_RGB, 3.0)),
    });
}

/// Builds the pickups a sector asked for.
fn spawn_pickups(
    mut commands: Commands,
    mut msgs: MessageReader<SpawnPickup>,
    assets: Res<PickupAssets>,
    enemy: Res<EnemyAssets>,
) {
    for m in msgs.read() {
        let phase = m.pos.x * 0.7 + m.pos.z * 1.3;
        let mut root = commands.spawn((
            Pickup {
                kind: m.kind,
                phase,
            },
            Transform::from_translation(m.pos),
            Visibility::default(),
            SectorScoped,
            DespawnOnExit(InRun),
        ));
        if matches!(m.kind, PickupKind::Repair | PickupKind::Cycles) {
            // Ransomware can hold caches hostage.
            root.insert(RansomLock::default());
        }
        let a = &*assets;
        root.with_children(|p| {
            p.spawn((
                LockRing,
                Mesh3d(a.ring.clone()),
                MeshMaterial3d(a.lock.clone()),
                Transform::from_xyz(0.0, FLOAT, 0.0).with_scale(Vec3::splat(1.6)),
                Visibility::Hidden,
                NotShadowCaster,
            ));
            p.spawn((Float, Transform::default(), Visibility::default()))
                .with_children(|f| match m.kind {
                    PickupKind::Cycles => {
                        // Exactly the trojan's cache disguise.
                        f.spawn((
                            Mesh3d(enemy.cube.clone()),
                            MeshMaterial3d(enemy.cache.clone()),
                            Transform::from_xyz(0.0, FLOAT, 0.0).with_scale(Vec3::splat(0.5)),
                        ));
                        f.spawn((
                            Mesh3d(enemy.cube.clone()),
                            MeshMaterial3d(enemy.cache_glow.clone()),
                            Transform::from_xyz(0.0, FLOAT, 0.0)
                                .with_scale(Vec3::new(0.56, 0.08, 0.56)),
                            NotShadowCaster,
                        ));
                    }
                    PickupKind::Repair => {
                        f.spawn((
                            Mesh3d(a.cube.clone()),
                            MeshMaterial3d(a.repair_body.clone()),
                            Transform::from_xyz(0.0, FLOAT, 0.0).with_scale(Vec3::splat(0.45)),
                        ));
                        // A white cross through the box, readable from every side.
                        for s in [Vec3::new(0.52, 0.12, 0.12), Vec3::new(0.12, 0.52, 0.12)] {
                            for r in [0.0, std::f32::consts::FRAC_PI_2] {
                                f.spawn((
                                    Mesh3d(a.cube.clone()),
                                    MeshMaterial3d(a.repair_cross.clone()),
                                    Transform::from_xyz(0.0, FLOAT, 0.0)
                                        .with_rotation(Quat::from_rotation_y(r))
                                        .with_scale(s * Vec3::new(1.0, 1.0, 4.0)),
                                    NotShadowCaster,
                                ));
                            }
                        }
                    }
                    PickupKind::Weapon(slot) => {
                        // A floating barrel inside rings: one ring per slot number.
                        f.spawn((
                            Mesh3d(a.cube.clone()),
                            MeshMaterial3d(enemy.cache.clone()),
                            Transform::from_xyz(0.0, FLOAT + 0.2, 0.0)
                                .with_scale(Vec3::new(0.14, 0.16, 0.8)),
                        ));
                        let rings = slot.index() + 1;
                        for i in 0..rings {
                            let z = (i as f32 - (rings - 1) as f32 * 0.5) * 0.2;
                            f.spawn((
                                Mesh3d(a.ring.clone()),
                                MeshMaterial3d(a.weapon.clone()),
                                Transform::from_xyz(0.0, FLOAT + 0.2, z)
                                    .with_rotation(Quat::from_rotation_x(
                                        std::f32::consts::FRAC_PI_2,
                                    ))
                                    .with_scale(Vec3::splat(0.55)),
                                NotShadowCaster,
                            ));
                        }
                        f.spawn(beacon(LinearRgba::rgb(0.7, 0.92, 1.0)));
                    }
                    PickupKind::Key(k) => {
                        let k = (k as usize).min(2);
                        // An auth token: a thin glowing card.
                        f.spawn((
                            Mesh3d(a.cube.clone()),
                            MeshMaterial3d(a.keys[k].clone()),
                            Transform::from_xyz(0.0, FLOAT + 0.25, 0.0)
                                .with_scale(Vec3::new(0.42, 0.26, 0.03)),
                            NotShadowCaster,
                        ));
                        f.spawn(beacon(KEY_COLORS[k]));
                    }
                });
        });
    }
}

/// A small coloured light so weapons and tokens can be found in the dark.
fn beacon(c: LinearRgba) -> impl Bundle {
    (
        PointLight {
            color: c.into(),
            intensity: BEACON_LM,
            range: BEACON_RANGE,
            radius: 0.1,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(0.0, FLOAT + 0.6, 0.0),
    )
}

/// Registers the log points a sector asked for.
fn spawn_logs(mut commands: Commands, mut msgs: MessageReader<SpawnLog>) {
    for m in msgs.read() {
        commands.spawn((
            LogPoint { index: m.index },
            Transform::from_translation(m.pos),
            SectorScoped,
            DespawnOnExit(InRun),
        ));
    }
}

/// Applies pickups the player walks into.
#[allow(clippy::too_many_arguments)]
fn collect_pickups(
    mut commands: Commands,
    tune: Res<Tune>,
    view: Res<PlayerView>,
    mut vitals: ResMut<Vitals>,
    mut run: ResMut<Run>,
    q: Query<(Entity, &Pickup, &Transform, Option<&RansomLock>)>,
    mut picked: MessageWriter<PickedUp>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    if !view.alive {
        return;
    }
    let me = Vec2::new(view.pos.x, view.pos.z);
    let r = tune.pickups.radius;
    for (e, p, tf, lock) in &q {
        let at = Vec2::new(tf.translation.x, tf.translation.z);
        if at.distance_squared(me) > r * r {
            continue;
        }
        let locked = lock.is_some_and(|l| l.holders > 0);
        let Vitals {
            integrity,
            cycles,
            owned,
        } = &mut *vitals;
        let result = collect(
            p.kind,
            locked,
            Pocket {
                integrity,
                cycles,
                owned,
                keys: &mut run.keys,
            },
            &tune.pickups,
        );
        if let Collect::Taken { amount } = result {
            commands.entity(e).despawn();
            picked.write(PickedUp {
                kind: p.kind,
                amount,
                pos: tf.translation,
            });
            let sound = match p.kind {
                PickupKind::Repair => Sfx::PickupRepair,
                PickupKind::Cycles | PickupKind::Weapon(_) => Sfx::PickupCycles,
                PickupKind::Key(_) => Sfx::PickupKey,
            };
            sfx.write(PlaySfx::ui(sound));
        }
    }
}

/// Opens the log on the terminal the player faces with `E`; closes it on `E` again or
/// on walking away.
#[allow(clippy::too_many_arguments)]
fn read_logs(
    time: Res<Time>,
    tune: Res<Tune>,
    view: Res<PlayerView>,
    input: Res<PlayerInput>,
    points: Query<(&LogPoint, &Transform)>,
    current: Option<Res<CurrentSector>>,
    mut open: ResMut<OpenLog>,
    mut run: ResMut<Run>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let Some(current) = current else { return };
    open.age += time.delta_secs();
    let range = tune.player.interact_range;
    let me = Vec2::new(view.pos.x, view.pos.z);
    let fwd = Vec2::new(view.forward.x, view.forward.z).normalize_or_zero();
    if let Some(i) = open.index {
        let far = points
            .iter()
            .find(|(p, _)| p.index == i)
            .is_none_or(|(_, tf)| {
                Vec2::new(tf.translation.x, tf.translation.z).distance(me) > range + LOG_CLOSE_SLACK
            });
        if far || input.interact || !view.alive {
            open.index = None;
            return;
        }
    }
    if !input.interact || !view.alive || open.index.is_some() {
        return;
    }
    let target = points
        .iter()
        .filter_map(|(p, tf)| {
            let to = Vec2::new(tf.translation.x, tf.translation.z) - me;
            let d = to.length();
            (d <= range && to.normalize_or_zero().dot(fwd) >= LOG_FACING).then_some((p.index, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((i, _)) = target
        && i < current.def.meta.logs.len()
    {
        open.index = Some(i);
        open.age = 0.0;
        if !run.logs_read.contains(&(current.index, i)) {
            run.logs_read.push((current.index, i));
        }
        sfx.write(PlaySfx::ui(Sfx::LogOpen));
    }
}

/// A new weapon is equipped the moment it is picked up.
fn equip_new_weapons(
    mut picked: MessageReader<PickedUp>,
    mut arsenal: ResMut<crate::weapons::Arsenal>,
) {
    for p in picked.read() {
        if let PickupKind::Weapon(slot) = p.kind
            && p.amount == 0.0
            && slot != WeaponSlot::Ping
        {
            arsenal.request(slot);
        }
    }
}

/// Bobs and spins pickups; shows the lock ring while ransomware holds a cache.
#[allow(clippy::type_complexity)]
fn animate(
    time: Res<Time>,
    pickups: Query<(&Pickup, &Children, Option<&RansomLock>)>,
    mut floats: Query<&mut Transform, (With<Float>, Without<LockRing>)>,
    mut rings: Query<(&mut Transform, &mut Visibility), (With<LockRing>, Without<Float>)>,
) {
    let t = time.elapsed_secs();
    for (p, children, lock) in &pickups {
        let locked = lock.is_some_and(|l| l.holders > 0);
        for c in children.iter() {
            if let Ok(mut tf) = floats.get_mut(c) {
                // Caches bob exactly like the trojan disguise; tokens and weapons lazily.
                let (bob, spin) = match p.kind {
                    PickupKind::Repair | PickupKind::Cycles => (BOB_RATE, SPIN_RATE),
                    _ => (BOB_RATE * 0.6, SPIN_RATE * 1.4),
                };
                tf.translation.y = (t * bob + p.phase).sin() * BOB;
                tf.rotation = Quat::from_rotation_y(t * spin + p.phase);
            }
            if let Ok((mut tf, mut vis)) = rings.get_mut(c) {
                *vis = if locked {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                tf.rotation = Quat::from_rotation_y(t * 3.0) * Quat::from_rotation_x(0.4);
            }
        }
    }
}

/// Closes any open log when a sector is entered.
fn reset_log(mut msgs: MessageReader<EnterSector>, mut open: ResMut<OpenLog>) {
    if msgs.read().last().is_some() {
        *open = OpenLog::default();
    }
}

/// Caches, weapons, tokens and logs.
pub struct PickupsPlugin;

impl Plugin for PickupsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(
                FixedUpdate,
                (collect_pickups, read_logs)
                    .chain()
                    .in_set(SimSet::World)
                    .run_if(resource_exists::<LevelGrid>),
            )
            .add_systems(
                Update,
                (
                    (spawn_pickups, spawn_logs, reset_log),
                    equip_new_weapons,
                    animate,
                )
                    .chain()
                    .run_if(in_state(AppState::Playing)),
            );
    }
}
