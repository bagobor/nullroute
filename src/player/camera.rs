//! The camera rig: a world camera and a view-model camera that draws the weapon on its
//! own render layer (so it never clips into walls), plus shake, recoil and head-bob.

use super::{Body, Look, Player};
use crate::common::{Recoil, Trauma, VIEW_LAYER, ViewModelAnchor, WorldCamera};
use crate::config::{Settings, Tune};
use crate::state::FrameSet;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Exposure, Hdr};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::NotShadowCaster;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;

/// The pitch pivot at eye height; parent of both cameras.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct EyePivot;

/// The camera that renders the first-person weapon (and the screen-space post effect).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ViewCamera;

/// Transient camera effects.
#[derive(Resource, Debug, Clone, Default)]
pub struct CameraFx {
    /// Shake trauma 0..1.
    pub trauma: f32,
    /// Recoil offset in degrees (pitch up, yaw).
    pub recoil: Vec2,
    /// Head-bob phase (radians).
    pub bob_phase: f32,
    /// Extra FOV in degrees (dash, sprint).
    pub fov_kick: f32,
    /// Shake clock.
    pub t: f32,
}

/// Vertical FOV (radians) giving `h_deg` horizontal at 16:9.
pub fn vertical_fov(h_deg: f32) -> f32 {
    2.0 * ((h_deg.to_radians() * 0.5).tan() / (16.0 / 9.0)).atan()
}

/// Spawns the eye pivot with both cameras under the player root.
pub fn spawn_rig(p: &mut ChildSpawnerCommands, eye: f32, tune: &Tune) {
    p.spawn((
        EyePivot,
        Transform::from_xyz(0.0, eye, 0.0),
        Visibility::default(),
    ))
    .with_children(|e| {
        // World camera: HDR scene and fog, no tonemapping. The view-model camera draws
        // over the same HDR target and applies bloom, post effects and tonemapping to
        // the composite, so everything is tonemapped exactly once.
        e.spawn((
            WorldCamera,
            Camera3d::default(),
            Camera {
                order: 0,
                clear_color: ClearColorConfig::Custom(Color::BLACK),
                ..default()
            },
            Hdr,
            Tonemapping::None,
            Exposure::INDOOR,
            Projection::from(PerspectiveProjection {
                fov: vertical_fov(tune.player.fov_deg),
                near: 0.05,
                far: 120.0,
                ..default()
            }),
            DistanceFog {
                color: Color::linear_rgb(0.0, 0.0, 0.0),
                falloff: FogFalloff::Exponential { density: 0.07 },
                ..default()
            },
            AmbientLight {
                color: Color::linear_rgb(0.6, 0.7, 1.0),
                brightness: 6.0,
                ..default()
            },
            SpatialListener::new(0.3),
            RenderLayers::layer(crate::common::WORLD_LAYER),
        ));
        e.spawn((
            ViewCamera,
            Camera3d::default(),
            Camera {
                order: 1,
                clear_color: ClearColorConfig::None,
                ..default()
            },
            Hdr,
            Tonemapping::TonyMcMapface,
            Exposure::INDOOR,
            Bloom {
                intensity: 0.22,
                ..Bloom::NATURAL
            },
            Projection::from(PerspectiveProjection {
                fov: 62.0_f32.to_radians(),
                near: 0.01,
                far: 10.0,
                ..default()
            }),
            AmbientLight {
                color: Color::linear_rgb(0.6, 0.7, 1.0),
                brightness: 30.0,
                ..default()
            },
            RenderLayers::layer(VIEW_LAYER),
        ));
        e.spawn((
            ViewModelAnchor,
            Transform::default(),
            Visibility::default(),
            RenderLayers::layer(VIEW_LAYER),
            NotShadowCaster,
        ));
    });
}

fn read_fx_messages(
    mut fx: ResMut<CameraFx>,
    mut trauma: MessageReader<Trauma>,
    mut recoil: MessageReader<Recoil>,
    settings: Res<Settings>,
) {
    let scale = if settings.reduce_effects { 0.35 } else { 1.0 };
    for t in trauma.read() {
        fx.trauma = (fx.trauma + t.0 * scale).clamp(0.0, 1.0);
    }
    for r in recoil.read() {
        fx.recoil += Vec2::new(r.pitch, r.yaw);
    }
}

#[allow(clippy::type_complexity)]
fn apply_camera(
    time: Res<Time<Real>>,
    tune: Res<Tune>,
    mut fx: ResMut<CameraFx>,
    mut roots: Query<(&Look, &Body, &mut Transform), (With<Player>, Without<EyePivot>)>,
    mut pivots: Query<&mut Transform, With<EyePivot>>,
    mut proj: Query<&mut Projection, With<WorldCamera>>,
) {
    let dt = time.delta_secs();
    let f = &tune.feel;
    fx.t += dt;
    fx.trauma = (fx.trauma - f.trauma_decay * dt).max(0.0);
    let k = (-f.recoil_recover * dt).exp();
    fx.recoil *= k;

    let Ok((look, body, mut root_tf)) = roots.single_mut() else {
        return;
    };
    let speed = body.vel.length();
    let walk = (speed / tune.player.walk_speed).clamp(0.0, 1.5);
    if body.dash_t <= 0.0 {
        fx.bob_phase += dt * tune.player.bob_freq * std::f32::consts::TAU * walk;
    }
    let bob = fx.bob_phase.sin().abs() * tune.player.bob_amount * walk;
    let sway = (fx.bob_phase * 0.5).sin() * tune.player.bob_amount * 0.5 * walk;

    let shake = fx.trauma * fx.trauma * f.shake_angle;
    let t = fx.t * 30.0;
    let shake_pitch = shake * (t * 1.7).sin() * 0.6 + shake * (t * 3.1).sin() * 0.4;
    let shake_yaw = shake * (t * 2.3).sin() * 0.6 + shake * (t * 4.3).cos() * 0.4;
    let shake_roll = shake * (t * 1.1).sin() * 0.5;

    root_tf.rotation = Quat::from_rotation_y(look.yaw + (fx.recoil.y + shake_yaw).to_radians());
    for mut tf in &mut pivots {
        tf.translation = Vec3::new(sway, tune.player.eye_height + bob - 0.02, 0.0);
        tf.rotation = Quat::from_euler(
            EulerRot::YXZ,
            0.0,
            (look.pitch + (fx.recoil.x + shake_pitch).to_radians()).clamp(-1.55, 1.55),
            shake_roll.to_radians(),
        );
    }

    let target_kick = if body.dash_t > 0.0 {
        7.0
    } else if speed > tune.player.walk_speed + 0.5 {
        3.0
    } else {
        0.0
    };
    fx.fov_kick += (target_kick - fx.fov_kick) * (1.0 - (-10.0 * dt).exp());
    for mut p in &mut proj {
        if let Projection::Perspective(pp) = p.as_mut() {
            pp.fov = vertical_fov(tune.player.fov_deg + fx.fov_kick);
        }
    }
}

/// Camera shake, recoil, bob and FOV kick.
pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (read_fx_messages, apply_camera)
                .chain()
                .in_set(FrameSet::Visual)
                .after(crate::common::InterpolateSet),
        );
    }
}
