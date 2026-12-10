//! What enemies leave in the world: slow magenta bolts, logic-bomb blasts, and the
//! locks ransomware holds on doors and caches while it lives.

use super::{Brain, Enemy};
use crate::common::{
    DamageEnemy, DamagePlayer, Explosion, Impact, ImpactKind, LevelGrid, PlaySfx, PlayerView,
    SectorScoped, Sfx, SimPos, Trauma, glow,
};
use crate::config::Tune;
use crate::level::Door;
use crate::level::surface::CORRUPTION_RGB;
use crate::rules::ai::Ransomware;
use crate::rules::combat::blast_damage;
use crate::rules::grid::Grid;
use crate::rules::spawn::EnemyKind;
use crate::state::InRun;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// Seconds a bolt lives before it fizzles.
const BOLT_LIFE: f32 = 4.0;
/// Bolt hit sphere around the player's chest (m).
const BOLT_HIT_RADIUS: f32 = 0.45;
/// Height of the player's chest above their feet (m).
pub const CHEST: f32 = 1.0;
/// Bolt visual radius (m).
const BOLT_SIZE: f32 = 0.14;

/// Ask for an enemy bolt.
#[derive(Message, Debug, Clone, Copy)]
pub struct FireBolt {
    /// Muzzle.
    pub from: Vec3,
    /// Aim point.
    pub target: Vec3,
    /// m/s.
    pub speed: f32,
    /// Damage on hit.
    pub damage: f32,
    /// Aim error (radians, x yaw and y pitch).
    pub spread: Vec2,
}

/// A slow enemy projectile: dodgeable by design.
#[derive(Component, Debug, Clone, Copy)]
pub struct Bolt {
    vel: Vec3,
    damage: f32,
    life: f32,
}

/// Locks a pickup (or anything) while any ransomware holds it.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RansomLock {
    /// Ransomware holding it.
    pub holders: u32,
}

/// What a woken ransomware has locked.
#[derive(Component, Debug, Clone, Default)]
pub struct RansomHold {
    targets: Vec<Entity>,
}

#[derive(Resource)]
pub(super) struct BoltAssets {
    mesh: Handle<Mesh>,
    mat: Handle<StandardMaterial>,
}

pub(super) fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let m = CORRUPTION_RGB;
    commands.insert_resource(BoltAssets {
        mesh: meshes.add(Sphere::new(BOLT_SIZE).mesh().ico(1).expect("ico sphere")),
        mat: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(m.red * 6.0, m.green * 6.0, m.blue * 6.0),
            emissive: glow(m.red * 4.0, m.green * 4.0, m.blue * 4.0),
            unlit: true,
            ..default()
        }),
    });
}

pub(super) fn spawn_bolts(
    mut commands: Commands,
    mut msgs: MessageReader<FireBolt>,
    assets: Res<BoltAssets>,
) {
    for m in msgs.read() {
        let aim = (m.target - m.from).normalize_or(Vec3::NEG_Z);
        let rot = Quat::from_euler(EulerRot::YXZ, m.spread.x, m.spread.y, 0.0);
        let vel = rot * aim * m.speed;
        commands.spawn((
            Bolt {
                vel,
                damage: m.damage,
                life: BOLT_LIFE,
            },
            SimPos::at(m.from),
            Transform::from_translation(m.from).with_scale(Vec3::new(1.0, 1.0, 2.2)),
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(assets.mat.clone()),
            NotShadowCaster,
            SectorScoped,
            DespawnOnExit(InRun),
        ));
    }
}

/// Moves bolts in the fixed step; walls stop them, the player takes their damage.
#[allow(clippy::too_many_arguments)]
pub(super) fn move_bolts(
    mut commands: Commands,
    time: Res<Time>,
    grid: Option<Res<LevelGrid>>,
    view: Res<PlayerView>,
    mut q: Query<(Entity, &mut Bolt, &mut SimPos, &mut Transform)>,
    mut hurt: MessageWriter<DamagePlayer>,
    mut impacts: MessageWriter<Impact>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let Some(grid) = grid else { return };
    let dt = time.delta_secs();
    let chest = view.pos + Vec3::Y * CHEST;
    for (e, mut bolt, mut sim, mut tf) in &mut q {
        bolt.life -= dt;
        let from = sim.cur;
        let step = bolt.vel * dt;
        let len = step.length();
        let dir = step / len.max(1e-6);
        // Player first: a bolt that reaches you hits you even right next to a wall.
        let closest = from + dir * (chest - from).dot(dir).clamp(0.0, len);
        if view.alive && closest.distance(chest) <= BOLT_HIT_RADIUS {
            hurt.write(DamagePlayer::hit(bolt.damage, from));
            impacts.write(Impact {
                point: closest,
                normal: -dir,
                kind: ImpactKind::Enemy,
                scale: 1.5,
            });
            commands.entity(e).despawn();
            continue;
        }
        // Safe rooms are firewalled: a bolt dies at their edge.
        let next = from + step;
        if grid.0.is_safe(Grid::cell_of(Vec2::new(next.x, next.z))) {
            impacts.write(Impact {
                point: next,
                normal: -dir,
                kind: ImpactKind::Enemy,
                scale: 1.0,
            });
            commands.entity(e).despawn();
            continue;
        }
        if let Some(hit) = grid.raycast(from, dir, len) {
            impacts.write(Impact {
                point: hit.point,
                normal: hit.normal,
                kind: ImpactKind::Enemy,
                scale: 1.2,
            });
            sfx.write(PlaySfx::at(Sfx::ImpactWall, hit.point).gain(0.4).pitch(0.7));
            commands.entity(e).despawn();
            continue;
        }
        if bolt.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        sim.cur = from + step;
        tf.rotation = Quat::from_rotation_arc(Vec3::Z, dir);
    }
}

/// Applies every blast: the player (if in sight of it), every enemy in range, shake and
/// sound. Bombs caught in a blast die and blast in turn on the next step.
#[allow(clippy::too_many_arguments)]
pub(super) fn explosions(
    mut msgs: MessageReader<Explosion>,
    grid: Option<Res<LevelGrid>>,
    view: Res<PlayerView>,
    enemies: Query<(Entity, &SimPos), With<Enemy>>,
    mut hurt: MessageWriter<DamagePlayer>,
    mut dmg: MessageWriter<DamageEnemy>,
    mut trauma: MessageWriter<Trauma>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let Some(grid) = grid else { return };
    for x in msgs.read() {
        sfx.write(PlaySfx::at(Sfx::Explosion, x.pos));
        let centre = x.pos + Vec3::Y * 0.5;
        let d = view.pos.distance(x.pos);
        // Shake falls off over three blast radii.
        let shake = (1.0 - d / (x.radius * 3.0)).clamp(0.0, 1.0);
        if shake > 0.0 {
            trauma.write(Trauma(0.8 * shake));
        }
        if x.hurts_player && view.alive && d < x.radius && grid.line_of_sight(centre, view.eye) {
            hurt.write(DamagePlayer::hit(
                blast_damage(x.damage, x.radius, d),
                x.pos,
            ));
        }
        for (e, sim) in &enemies {
            let de = sim.cur.distance(x.pos);
            if de < x.radius && de > 1e-3 {
                dmg.write(DamageEnemy {
                    target: e,
                    amount: blast_damage(x.damage, x.radius, de),
                    point: sim.cur,
                    dir: (sim.cur - x.pos).normalize_or(Vec3::X),
                    knockback: 9.0,
                });
            }
        }
    }
}

/// A ransomware that wakes locks every door and lockable within its area; the locks lift
/// when it dies (see [`release_locks`]).
pub(super) fn take_locks(
    mut commands: Commands,
    tune: Res<Tune>,
    wakers: Query<(Entity, &Enemy, &Brain, &SimPos), Without<RansomHold>>,
    mut doors: Query<(Entity, &mut Door)>,
    mut lockables: Query<(Entity, &Transform, &mut RansomLock)>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let r = tune.enemies.ransomware.area_radius;
    for (e, enemy, brain, sim) in &wakers {
        if enemy.kind != EnemyKind::Ransomware
            || matches!(brain, Brain::Ransomware(Ransomware::Dormant))
        {
            continue;
        }
        let mut hold = RansomHold::default();
        let here = Vec2::new(sim.cur.x, sim.cur.z);
        for (de, mut door) in &mut doors {
            if Grid::center(door.cell).distance(here) <= r {
                door.ransom_locks += 1;
                hold.targets.push(de);
                sfx.write(PlaySfx::at(Sfx::Lock, sim.cur).gain(0.8));
            }
        }
        for (le, tf, mut lock) in &mut lockables {
            if Vec2::new(tf.translation.x, tf.translation.z).distance(here) <= r {
                lock.holders += 1;
                hold.targets.push(le);
            }
        }
        commands.entity(e).insert(hold);
    }
}

/// Lifts a dead ransomware's locks.
pub(super) fn release_locks(
    event: On<Remove<RansomHold>>,
    holds: Query<&RansomHold>,
    mut doors: Query<&mut Door>,
    mut lockables: Query<&mut RansomLock>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let Ok(hold) = holds.get(event.entity) else {
        return;
    };
    let mut any = false;
    for &t in &hold.targets {
        if let Ok(mut d) = doors.get_mut(t) {
            d.ransom_locks = d.ransom_locks.saturating_sub(1);
            any = true;
        }
        if let Ok(mut l) = lockables.get_mut(t) {
            l.holders = l.holders.saturating_sub(1);
            any = true;
        }
    }
    if any {
        sfx.write(PlaySfx::ui(Sfx::Unlock));
    }
}
