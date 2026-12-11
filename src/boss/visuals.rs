//! The zero-day's body and the arena's phase dressing.
//!
//! The body is an impossible object: a dark faceted core inside three crossed rings, with
//! a cloud of shards that orbit it. Phase one holds the shards close and glows; phase two
//! goes dark (only a scan shows it whole) and scatters them; phase three throws them out
//! as spikes. A wind-up pulls everything in and flares the core: the tell for a charge.

use super::ZeroDay;
use crate::common::SectorScoped;
use crate::config::Settings;
use crate::level::surface::CORRUPTION_RGB;
use crate::rules::boss::Phase;
use crate::state::InRun;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// Shards orbiting the core.
const SHARDS: usize = 28;
/// Core radius (m).
const CORE: f32 = 1.0;
/// Orbit radius of the shards per phase (m).
const ORBIT: [f32; 3] = [1.9, 2.8, 2.2];
/// Boss light per phase (lm) and its range (m).
const BOSS_LIGHT: [f32; 3] = [9000.0, 1200.0, 14000.0];
const BOSS_LIGHT_RANGE: f32 = 14.0;
/// Overhead arena lights (lm), on in phase one only; their range (m) and offset (m).
const ARENA_LIGHT: f32 = 40000.0;
const ARENA_LIGHT_RANGE: f32 = 26.0;
const ARENA_LIGHT_OFFSET: f32 = 9.0;
/// Half the size of a corrupted floor quadrant (m).
const QUAD_HALF: f32 = 11.0;
/// Pillars that draw the closing ring.
const RING_PILLARS: usize = 72;
/// Height of the ring's light wall (m).
const RING_HEIGHT: f32 = 2.4;
/// Accent trace level per phase: lit, lights dead, payload glow.
const TRACES: [f32; 3] = [1.0, 0.16, 0.5];
/// How fast the traces follow the phase (per second).
const TRACE_RATE: f32 = 1.5;
/// Warning flicker rate of a corrupting quadrant (Hz).
const WARN_HZ: f32 = 7.0;

/// A piece of the boss.
#[derive(Component, Debug, Clone, Copy)]
pub(super) enum Part {
    Core,
    Ring(usize),
    Shard(usize),
    Shield,
    Light,
}

/// An overhead arena light (phase one).
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct ArenaLight;

/// A floor quadrant overlay (0..4) for the corrupted floor.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct FloorQuad(u8);

/// One pillar of the closing ring, at this angle (radians).
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct RingPillar(f32);

/// Where the arena dressing is centred.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct ArenaCentre(Vec3);

/// Meshes and materials for the boss and its arena.
#[derive(Resource, Debug, Clone)]
pub(super) struct BossAssets {
    core: Handle<Mesh>,
    ring: Handle<Mesh>,
    shard: Handle<Mesh>,
    shield: Handle<Mesh>,
    quad: Handle<Mesh>,
    pillar: Handle<Mesh>,
    dark: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
    glow_lit: Handle<StandardMaterial>,
    flash: Handle<StandardMaterial>,
    shield_mat: Handle<StandardMaterial>,
    quad_warn: Handle<StandardMaterial>,
    quad_burn: Handle<StandardMaterial>,
    pillar_mat: Handle<StandardMaterial>,
}

pub(super) fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let c = CORRUPTION_RGB;
    let glow = |k: f32| StandardMaterial {
        base_color: Color::BLACK,
        emissive: crate::common::glow(c.red * k, c.green * k, c.blue * k),
        ..default()
    };
    let additive = |k: f32| StandardMaterial {
        base_color: Color::linear_rgba(c.red * k, c.green * k, c.blue * k, 1.0),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        ..default()
    };
    commands.insert_resource(BossAssets {
        core: meshes.add(Sphere::new(CORE).mesh().ico(1).expect("ico core")),
        ring: meshes.add(Torus::new(CORE * 1.45, CORE * 1.55)),
        shard: meshes.add(Tetrahedron::default()),
        shield: meshes.add(Sphere::new(CORE * 2.6).mesh().ico(3).expect("ico shield")),
        quad: meshes.add(Cuboid::new(QUAD_HALF * 2.0, 0.02, QUAD_HALF * 2.0)),
        pillar: meshes.add(Cuboid::new(0.08, RING_HEIGHT, 0.08)),
        dark: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.02, 0.01, 0.02),
            metallic: 0.7,
            perceptual_roughness: 0.25,
            ..default()
        }),
        glow: materials.add(glow(0.8)),
        glow_lit: materials.add(glow(3.0)),
        flash: materials.add(StandardMaterial {
            base_color: Color::BLACK,
            emissive: crate::common::glow(4.0, 4.0, 4.0),
            ..default()
        }),
        shield_mat: materials.add(additive(0.08)),
        quad_warn: materials.add(additive(0.05)),
        quad_burn: materials.add(additive(0.22)),
        pillar_mat: materials.add(additive(1.2)),
    });
}

/// Builds the boss's body under `e`.
pub(super) fn attach(commands: &mut Commands, e: Entity, a: &BossAssets) {
    commands.entity(e).with_children(|b| {
        b.spawn((
            Part::Core,
            Mesh3d(a.core.clone()),
            MeshMaterial3d(a.dark.clone()),
            Transform::default(),
        ));
        for i in 0..3 {
            b.spawn((
                Part::Ring(i),
                Mesh3d(a.ring.clone()),
                MeshMaterial3d(a.glow.clone()),
                Transform::default(),
                NotShadowCaster,
            ));
        }
        for i in 0..SHARDS {
            b.spawn((
                Part::Shard(i),
                Mesh3d(a.shard.clone()),
                MeshMaterial3d(a.glow.clone()),
                Transform::from_scale(Vec3::splat(0.35)),
                NotShadowCaster,
            ));
        }
        b.spawn((
            Part::Shield,
            Mesh3d(a.shield.clone()),
            MeshMaterial3d(a.shield_mat.clone()),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
        ));
        b.spawn((
            Part::Light,
            PointLight {
                color: CORRUPTION_RGB.into(),
                intensity: BOSS_LIGHT[0],
                range: BOSS_LIGHT_RANGE,
                radius: CORE,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::default(),
        ));
    });
}

/// Builds the arena's phase dressing around `centre` (floor level).
pub(super) fn spawn_arena(commands: &mut Commands, centre: Vec3, a: &BossAssets) {
    let scoped = || (SectorScoped, DespawnOnExit(InRun));
    commands.spawn((ArenaCentre(centre), scoped()));
    for (dx, dz) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        commands.spawn((
            ArenaLight,
            PointLight {
                color: Color::linear_rgb(0.75, 0.8, 1.0),
                intensity: ARENA_LIGHT,
                range: ARENA_LIGHT_RANGE,
                radius: 1.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(
                centre + Vec3::new(dx * ARENA_LIGHT_OFFSET, 5.4, dz * ARENA_LIGHT_OFFSET),
            ),
            scoped(),
        ));
    }
    for (q, (dx, dz)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
        .into_iter()
        .enumerate()
    {
        commands.spawn((
            FloorQuad(q as u8),
            Mesh3d(a.quad.clone()),
            MeshMaterial3d(a.quad_warn.clone()),
            Transform::from_translation(centre + Vec3::new(dx * QUAD_HALF, 0.02, dz * QUAD_HALF)),
            Visibility::Hidden,
            NotShadowCaster,
            scoped(),
        ));
    }
    for i in 0..RING_PILLARS {
        let a_ = i as f32 / RING_PILLARS as f32 * std::f32::consts::TAU;
        commands.spawn((
            RingPillar(a_),
            Mesh3d(a.pillar.clone()),
            MeshMaterial3d(a.pillar_mat.clone()),
            Transform::from_translation(centre),
            Visibility::Hidden,
            NotShadowCaster,
            scoped(),
        ));
    }
}

fn phase_index(p: Phase) -> usize {
    match p {
        Phase::Signature => 0,
        Phase::Escalation => 1,
        Phase::Payload => 2,
    }
}

/// Animates the body: orbit, phase look, wind-up tell, hit flash, shield, death throes.
#[allow(clippy::type_complexity)]
pub(super) fn animate(
    time: Res<Time>,
    settings: Res<Settings>,
    assets: Res<BossAssets>,
    boss: Query<&ZeroDay>,
    mut parts: Query<(
        &Part,
        &mut Transform,
        Option<&mut MeshMaterial3d<StandardMaterial>>,
        Option<&mut PointLight>,
        &mut Visibility,
    )>,
) {
    let Ok(b) = boss.single() else { return };
    let t = time.elapsed_secs();
    let p = phase_index(b.mind.phase);
    let calm = if settings.reduce_effects { 0.4 } else { 1.0 };
    let seen = b.mind.phase != Phase::Escalation || b.tagged > 0.0;
    let windup = b.winding_up();
    let dying = b.dying.is_some();
    // Wind-up pulls the shards in and flares the core.
    let pull = if windup { 0.55 } else { 1.0 };
    let spin = if b.mind.invulnerable() { 4.0 } else { 1.0 };
    let glow = if b.flash > 0.0 {
        &assets.flash
    } else if (windup || dying || b.mind.phase == Phase::Payload) && seen {
        &assets.glow_lit
    } else if seen {
        &assets.glow
    } else {
        &assets.dark
    };
    for (part, mut tf, mat, light, mut vis) in &mut parts {
        let set = |m: &Handle<StandardMaterial>| {
            if let Some(mut mm) = mat
                && mm.0 != *m
            {
                mm.0 = m.clone();
            }
        };
        match *part {
            Part::Core => {
                let pulse = if windup {
                    1.0 + 0.25 * (t * 18.0).sin().abs()
                } else if dying {
                    1.0 + 0.15 * (t * 40.0).sin() * calm
                } else {
                    1.0 + 0.04 * (t * 2.0).sin()
                };
                tf.scale = Vec3::splat(pulse);
                tf.rotation = Quat::from_rotation_y(t * 0.6) * Quat::from_rotation_x(t * 0.37);
                set(if b.flash > 0.0 {
                    &assets.flash
                } else {
                    &assets.dark
                });
            }
            Part::Ring(i) => {
                let axis = [Vec3::X, Vec3::Z, Vec3::new(1.0, 0.0, 1.0).normalize()][i];
                tf.rotation = Quat::from_axis_angle(axis, t * (0.8 + i as f32 * 0.35) * spin)
                    * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 * i as f32);
                set(glow);
            }
            Part::Shard(i) => {
                let k = i as f32 / SHARDS as f32;
                let a = k * std::f32::consts::TAU + t * (0.5 + 0.3 * (i % 3) as f32) * spin;
                let tilt = (k * 13.0).sin() * 0.9;
                let mut r = ORBIT[p] * pull;
                if b.mind.phase == Phase::Escalation {
                    // Scattered and jittering.
                    r += (t * 9.0 + i as f32).sin() * 0.25 * calm;
                }
                if b.mind.phase == Phase::Payload {
                    // Thrown out as spikes that pulse.
                    r += (t * 3.0 + k * 6.0).sin().max(0.0) * 0.6;
                }
                tf.translation = Vec3::new(a.cos() * r, tilt * r * 0.45, a.sin() * r);
                tf.rotation = Quat::from_rotation_y(-a) * Quat::from_rotation_z(t + k * 5.0);
                let s = if b.mind.phase == Phase::Payload {
                    0.5
                } else {
                    0.35
                };
                tf.scale = Vec3::new(s * 0.6, s * 1.6, s * 0.6);
                set(glow);
            }
            Part::Shield => {
                *vis = if b.mind.invulnerable() {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                tf.scale = Vec3::splat(1.0 + 0.03 * (t * 6.0).sin());
            }
            Part::Light => {
                if let Some(mut l) = light {
                    let base = if seen {
                        BOSS_LIGHT[p]
                    } else {
                        BOSS_LIGHT[1] * 0.3
                    };
                    let flare = if windup || dying { 2.5 } else { 1.0 };
                    l.intensity = base * flare * calm.max(0.6);
                }
            }
        }
    }
}

/// Lights, corrupted floor and closing ring, by phase.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn animate_arena(
    time: Res<Time>,
    tune: Res<crate::config::Tune>,
    settings: Res<Settings>,
    assets: Res<BossAssets>,
    boss: Query<&ZeroDay>,
    mut lights: Query<&mut PointLight, (With<ArenaLight>, Without<super::visuals::Part>)>,
    mut quads: Query<
        (
            &FloorQuad,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<RingPillar>,
    >,
    mut pillars: Query<(&RingPillar, &mut Transform, &mut Visibility), Without<FloorQuad>>,
    centre: Query<&ArenaCentre>,
    mut traces: ResMut<crate::level::surface::TraceLevel>,
) {
    let t = time.elapsed_secs();
    let b = boss.single().ok();
    let phase = b.map(|b| b.mind.phase);
    let want = match b {
        Some(b) if b.dying.is_some() => 1.0,
        Some(b) => TRACES[phase_index(b.mind.phase)],
        None => 1.0,
    };
    if centre.is_empty() {
        traces.0 = 1.0;
    } else {
        let step = TRACE_RATE * time.delta_secs();
        traces.0 += (want - traces.0).clamp(-step, step);
    }
    // Lights: on in phase one, dying out over the transition into phase two.
    let lit = match b {
        Some(_) if phase == Some(Phase::Signature) => 1.0,
        Some(b) if b.mind.invulnerable() && phase == Some(Phase::Escalation) => {
            (b.mind.transition / tune.boss.transition_time).clamp(0.0, 1.0)
        }
        _ => 0.0,
    };
    for mut l in &mut lights {
        l.intensity = ARENA_LIGHT * lit;
    }
    let floor = b.and_then(|b| b.mind.floor(&tune.boss));
    for (q, mut vis, mut mat) in &mut quads {
        match floor {
            Some((n, burning)) if n == q.0 => {
                let flicker =
                    (t * WARN_HZ * std::f32::consts::TAU).sin() > 0.0 || settings.reduce_effects;
                let want = if burning {
                    &assets.quad_burn
                } else {
                    &assets.quad_warn
                };
                if mat.0 != *want {
                    mat.0 = want.clone();
                }
                *vis = if burning || flicker {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
            _ => *vis = Visibility::Hidden,
        }
    }
    let ring = b
        .filter(|b| b.mind.phase == Phase::Payload && !b.mind.invulnerable())
        .map(|b| b.mind.ring);
    let Ok(c) = centre.single() else { return };
    for (p, mut tf, mut vis) in &mut pillars {
        match ring {
            Some(r) => {
                *vis = Visibility::Inherited;
                tf.translation = c.0 + Vec3::new(p.0.cos() * r, RING_HEIGHT * 0.5, p.0.sin() * r);
            }
            None => *vis = Visibility::Hidden,
        }
    }
}
