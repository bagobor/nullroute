//! What a breach looks like: a rotating cluster of torn magenta shards over a floor ring,
//! a hard magenta light, and a cyan compile ring that fills as the patch builds.

use super::{Breach, BreachState};
use crate::common::glow;
use crate::level::surface::CORRUPTION_RGB;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// Number of shards in a breach tear.
const SHARDS: usize = 14;
/// Breach light brightness while open (lumens) and range (m).
const LIGHT_OPEN: f32 = 4000.0;
const LIGHT_RANGE: f32 = 9.0;
/// Shard size (m).
const SHARD_SCALE: f32 = 0.2;
/// Height of the tear's centre above the floor (m).
const TEAR_Y: f32 = 1.4;
/// Segments in the compile ring.
const RING_SEGMENTS: usize = 32;
/// Compile ring radius (m).
const RING_RADIUS: f32 = 1.6;

/// Meshes and materials shared by every breach.
#[derive(Resource)]
pub struct BreachAssets {
    shard: Handle<Mesh>,
    ring_seg: Handle<Mesh>,
    floor: Handle<Mesh>,
    tear: Handle<StandardMaterial>,
    floor_mat: Handle<StandardMaterial>,
    core: Handle<StandardMaterial>,
    seg_off: Handle<StandardMaterial>,
    seg_on: Handle<StandardMaterial>,
}

pub(super) fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let m = CORRUPTION_RGB;
    commands.insert_resource(BreachAssets {
        shard: meshes.add(Tetrahedron::default()),
        ring_seg: meshes.add(Cuboid::new(0.22, 0.04, 0.08)),
        floor: meshes.add(Annulus::new(1.1, 1.25)),
        tear: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.02, 0.0, 0.015),
            emissive: glow(m.red * 1.6, m.green * 1.6, m.blue * 1.6),
            perceptual_roughness: 0.8,
            ..default()
        }),
        floor_mat: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(m.red * 0.6, m.green * 0.6, m.blue * 0.6),
            unlit: true,
            ..default()
        }),
        core: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(m.red * 12.0, m.green * 12.0, m.blue * 12.0),
            unlit: true,
            ..default()
        }),
        seg_off: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.02, 0.05, 0.06),
            unlit: true,
            ..default()
        }),
        seg_on: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(1.5, 5.0, 6.0),
            unlit: true,
            ..default()
        }),
    });
}

/// One shard of the tear, orbiting its centre.
#[derive(Component)]
pub(super) struct Shard {
    phase: f32,
    radius: f32,
    speed: f32,
}

/// The tear's central sliver.
#[derive(Component)]
pub(super) struct Core;

/// A compile ring segment, lit in order as the patch builds.
#[derive(Component)]
pub(super) struct RingSeg(usize);

/// The breach's own light.
#[derive(Component)]
pub(super) struct BreachLight;

pub(super) fn attach(commands: &mut Commands, e: Entity, a: &BreachAssets) {
    let m = CORRUPTION_RGB;
    commands.entity(e).with_children(|p| {
        for i in 0..SHARDS {
            let f = i as f32 / SHARDS as f32;
            p.spawn((
                Shard {
                    phase: f * std::f32::consts::TAU,
                    radius: 0.25 + 0.35 * ((i * 7 % 5) as f32 / 4.0),
                    speed: 0.6 + 0.9 * ((i * 3 % 4) as f32 / 3.0),
                },
                Mesh3d(a.shard.clone()),
                MeshMaterial3d(a.tear.clone()),
                Transform::from_xyz(0.0, TEAR_Y, 0.0).with_scale(Vec3::splat(SHARD_SCALE)),
                NotShadowCaster,
            ));
        }
        p.spawn((
            Core,
            Mesh3d(a.shard.clone()),
            MeshMaterial3d(a.core.clone()),
            Transform::from_xyz(0.0, TEAR_Y, 0.0).with_scale(Vec3::new(0.08, 1.4, 0.08)),
            NotShadowCaster,
        ));
        p.spawn((
            Mesh3d(a.floor.clone()),
            MeshMaterial3d(a.floor_mat.clone()),
            Transform::from_xyz(0.0, 0.02, 0.0)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            NotShadowCaster,
        ));
        for i in 0..RING_SEGMENTS {
            let a_ = i as f32 / RING_SEGMENTS as f32 * std::f32::consts::TAU;
            p.spawn((
                RingSeg(i),
                Mesh3d(a.ring_seg.clone()),
                MeshMaterial3d(a.seg_off.clone()),
                Transform::from_xyz(a_.sin() * RING_RADIUS, 0.03, a_.cos() * RING_RADIUS)
                    .with_rotation(Quat::from_rotation_y(a_)),
                Visibility::Hidden,
                NotShadowCaster,
            ));
        }
        p.spawn((
            BreachLight,
            PointLight {
                color: Color::linear_rgb(m.red, m.green, m.blue),
                intensity: LIGHT_OPEN,
                range: LIGHT_RANGE,
                radius: 0.4,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_xyz(0.0, TEAR_Y, 0.0),
        ));
    });
}

/// Spins the shards, flickers the light, and fills the compile ring.
#[allow(clippy::type_complexity)]
pub(super) fn animate(
    time: Res<Time>,
    assets: Res<BreachAssets>,
    settings: Res<crate::config::Settings>,
    breaches: Query<(&Breach, &Children)>,
    mut parts: ParamSet<(
        Query<(&Shard, &mut Transform)>,
        Query<&mut Transform, With<Core>>,
        Query<(
            &RingSeg,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        )>,
        Query<&mut PointLight, With<BreachLight>>,
    )>,
) {
    let t = time.elapsed_secs();
    let calm = if settings.reduce_effects { 0.3 } else { 1.0 };
    for (breach, children) in &breaches {
        let frac = breach.fraction();
        let compiling = matches!(breach.state, BreachState::Compiling { .. });
        // A compiling tear shrinks as the patch takes hold.
        let size = 1.0 - 0.6 * frac;
        let agitation = if compiling { 1.8 } else { 1.0 };
        {
            let mut q = parts.p0();
            for &c in children {
                if let Ok((s, mut tf)) = q.get_mut(c) {
                    let a = s.phase + t * s.speed * agitation;
                    let wob = (t * 3.1 + s.phase * 2.0).sin() * 0.12;
                    tf.translation = Vec3::new(
                        a.cos() * s.radius * size,
                        TEAR_Y + (a * 1.7).sin() * 0.45 * size + wob,
                        a.sin() * s.radius * size,
                    );
                    tf.rotation = Quat::from_euler(EulerRot::XYZ, a * 1.3, a * 0.7, s.phase);
                    tf.scale = Vec3::splat(SHARD_SCALE * size);
                }
            }
        }
        {
            let mut q = parts.p1();
            for &c in children {
                if let Ok(mut tf) = q.get_mut(c) {
                    let jitter = ((t * 23.0).sin() * (t * 17.0).cos()) * 0.25 * calm;
                    tf.scale = Vec3::new(0.08, 1.4 * size * (1.0 + jitter), 0.08);
                    tf.rotation = Quat::from_rotation_y(t * 2.0);
                }
            }
        }
        {
            let lit = (frac * RING_SEGMENTS as f32).floor() as usize;
            let mut q = parts.p2();
            for &c in children {
                if let Ok((seg, mut vis, mut mat)) = q.get_mut(c) {
                    *vis = if compiling {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    };
                    let want = if seg.0 < lit {
                        &assets.seg_on
                    } else {
                        &assets.seg_off
                    };
                    if mat.0 != *want {
                        mat.0 = want.clone();
                    }
                }
            }
        }
        {
            let mut q = parts.p3();
            for &c in children {
                if let Ok(mut l) = q.get_mut(c) {
                    let flicker = 0.75 + 0.25 * ((t * 13.0).sin() * (t * 7.3).sin()) * calm;
                    l.intensity = LIGHT_OPEN * size * flicker;
                }
            }
        }
    }
}
