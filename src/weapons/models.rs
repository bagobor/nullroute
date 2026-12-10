//! First-person weapon models built from primitives, and their animation: kick, sway,
//! bob, switch, muzzle flash (a short-lived real light) and the diegetic readouts
//! (PING's round LEDs, CHECKSUM's charge core).

use super::{Arsenal, SWITCH_TIME};
use crate::common::{ShotFired, VIEW_LAYER, ViewModelAnchor, WORLD_LAYER};
use crate::config::{Settings, Tune};
use crate::player::camera::CameraFx;
use crate::rules::combat::WeaponSlot;
use bevy::camera::visibility::RenderLayers;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// Root of one weapon model.
#[derive(Component, Debug, Clone, Copy)]
pub struct WeaponModel(pub WeaponSlot);

/// The flash sprite at a muzzle.
#[derive(Component, Debug, Clone, Copy)]
pub struct FlashMesh(pub WeaponSlot);

/// One of PING's round indicators.
#[derive(Component, Debug, Clone, Copy)]
pub struct RoundLed(pub u32);

/// A light that flashes on every shot. One lights the world at full strength; a second,
/// much weaker one lights the weapon itself, so the gun reads but never blows out.
#[derive(Component, Debug, Clone, Copy)]
pub struct MuzzleLight {
    /// Fraction of the weapon's flash intensity this light gets.
    share: f32,
}

/// How far ahead of the eye the room-lighting muzzle flash sits (m).
const ROOM_FLASH_AHEAD: f32 = 2.2;
/// Share of the muzzle flash that lights the view model.
const VIEW_FLASH_SHARE: f32 = 0.015;

/// Shared view-model materials.
#[derive(Resource, Debug, Clone)]
pub struct ViewMaterials {
    led_on: Handle<StandardMaterial>,
    led_off: Handle<StandardMaterial>,
    core: Handle<StandardMaterial>,
}

/// Per-frame animation state.
#[derive(Resource, Debug, Clone, Default)]
pub struct ViewAnim {
    flash: f32,
    flash_slot: Option<WeaponSlot>,
    sway: Vec2,
}

const LAYER: usize = VIEW_LAYER;

/// Muzzle offset from the model root per weapon.
fn muzzle_offset(slot: WeaponSlot) -> Vec3 {
    match slot {
        WeaponSlot::Ping => Vec3::new(0.0, 0.03, -0.36),
        WeaponSlot::Frag => Vec3::new(0.0, 0.02, -0.5),
        WeaponSlot::Checksum => Vec3::new(0.0, 0.0, -0.66),
        WeaponSlot::Quarantine => Vec3::new(0.0, 0.03, -0.5),
    }
}

/// A starburst: a triangle fan in the XY plane whose vertex colour fades from white at
/// the centre to black at the tips, so with additive blending its edges vanish.
fn starburst(points: u32, long: f32, short: f32, seed: u64) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let mut rng = crate::rules::rng::Rng::new(seed);
    let n = points * 2;
    let mut pos = vec![[0.0, 0.0, 0.0]];
    let mut col = vec![[1.0, 1.0, 1.0, 1.0]];
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let r = if i % 2 == 0 {
            long * rng.range(0.6, 1.0)
        } else {
            short
        };
        pos.push([a.cos() * r, a.sin() * r, 0.0]);
        let k = if i % 2 == 0 { 0.0 } else { 0.35 };
        col.push([k, k, k, 1.0]);
    }
    let mut idx = Vec::new();
    for i in 0..n {
        idx.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    let normals = vec![[0.0, 0.0, 1.0]; pos.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
    .with_inserted_indices(Indices::U32(idx))
}

/// Spawns one mesh part of a view model.
fn part(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    layer: &RenderLayers,
    mesh: Mesh,
    mat: &Handle<StandardMaterial>,
    tf: Transform,
) {
    parent.spawn((
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(mat.clone()),
        tf,
        layer.clone(),
        NotShadowCaster,
    ));
}

/// Builds the four weapon models under the anchor as soon as it exists.
pub fn build_view_models(
    add: On<Add<ViewModelAnchor>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let anchor = add.entity;
    let metal = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(0.05, 0.055, 0.065),
        metallic: 0.85,
        perceptual_roughness: 0.45,
        ..default()
    });
    let grip = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(0.015, 0.015, 0.02),
        perceptual_roughness: 0.8,
        ..default()
    });
    let trim = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: crate::common::glow(0.9, 2.6, 3.2),
        ..default()
    });
    let led_on = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: crate::common::glow(1.5, 4.5, 5.5),
        ..default()
    });
    let led_off = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(0.02, 0.03, 0.035),
        emissive: crate::common::glow(0.02, 0.05, 0.06),
        ..default()
    });
    let core = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: crate::common::glow(0.2, 0.6, 0.8),
        ..default()
    });
    let flash = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(2.2, 3.0, 3.6),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        ..default()
    });
    commands.insert_resource(ViewMaterials {
        led_on: led_on.clone(),
        led_off: led_off.clone(),
        core: core.clone(),
    });

    let layer = RenderLayers::layer(LAYER);
    commands.entity(anchor).with_children(|a| {
        // One light for the room, one (much weaker) for the weapon. Layers alone do not
        // keep the room light off the view model, so it sits well ahead of the muzzle:
        // it lights what you shoot at, and falls off before it reaches the gun.
        for (share, layers, ahead) in [
            (1.0, RenderLayers::layer(WORLD_LAYER), ROOM_FLASH_AHEAD),
            (VIEW_FLASH_SHARE, RenderLayers::layer(LAYER), 0.9),
        ] {
            a.spawn((
                MuzzleLight { share },
                PointLight {
                    color: Color::linear_rgb(0.7, 0.92, 1.0),
                    intensity: 0.0,
                    range: 10.0,
                    radius: 0.05,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.2, -0.1, -ahead),
                Visibility::Hidden,
                layers,
            ));
        }

        for slot in WeaponSlot::ALL {
            a.spawn((
                WeaponModel(slot),
                Transform::from_xyz(0.24, -0.22, -0.48),
                Visibility::Hidden,
                layer.clone(),
            ))
            .with_children(|m| {
                match slot {
                    WeaponSlot::Ping => {
                        part(
                            m,
                            &mut meshes,
                            &layer,
                            Cuboid::new(0.07, 0.08, 0.3).into(),
                            &metal,
                            Transform::from_xyz(0.0, 0.03, -0.12),
                        );
                        part(
                            m,
                            &mut meshes,
                            &layer,
                            Cuboid::new(0.06, 0.16, 0.08).into(),
                            &grip,
                            Transform::from_xyz(0.0, -0.08, 0.02)
                                .with_rotation(Quat::from_rotation_x(0.25)),
                        );
                        part(
                            m,
                            &mut meshes,
                            &layer,
                            Cylinder::new(0.022, 0.12).into(),
                            &metal,
                            Transform::from_xyz(0.0, 0.03, -0.3)
                                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                        );
                        part(
                            m,
                            &mut meshes,
                            &layer,
                            Torus::new(0.018, 0.03).into(),
                            &trim,
                            Transform::from_xyz(0.0, 0.03, -0.35)
                                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                        );
                        // Twelve round LEDs along the slide: the sidearm's honest ammo count.
                        for i in 0..12 {
                            m.spawn((
                                RoundLed(i),
                                Mesh3d(meshes.add(Cuboid::new(0.012, 0.01, 0.014))),
                                MeshMaterial3d(led_on.clone()),
                                Transform::from_xyz(-0.037, 0.06, -0.24 + i as f32 * 0.019),
                                layer.clone(),
                                NotShadowCaster,
                            ));
                        }
                    }
                    WeaponSlot::Frag => {
                        part(
                            m,
                            &mut meshes,
                            &layer,
                            Cuboid::new(0.14, 0.1, 0.36).into(),
                            &metal,
                            Transform::from_xyz(0.0, 0.0, -0.15),
                        );
                        part(
                            m,
                            &mut meshes,
                            &layer,
                            Cuboid::new(0.07, 0.17, 0.08).into(),
                            &grip,
                            Transform::from_xyz(0.0, -0.11, 0.0)
                                .with_rotation(Quat::from_rotation_x(0.3)),
                        );
                        for (i, x) in [-0.04_f32, 0.0, 0.04].into_iter().enumerate() {
                            let y = if i == 1 { 0.055 } else { 0.02 };
                            part(
                                m,
                                &mut meshes,
                                &layer,
                                Cylinder::new(0.022, 0.2).into(),
                                &metal,
                                Transform::from_xyz(x, y, -0.4).with_rotation(
                                    Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                                ),
                            );
                        }
                        for i in 0..4 {
                            part(
                                m,
                                &mut meshes,
                                &layer,
                                Cuboid::new(0.145, 0.012, 0.02).into(),
                                &trim,
                                Transform::from_xyz(0.0, -0.02 + i as f32 * 0.022, -0.02),
                            );
                        }
                    }
                    WeaponSlot::Checksum => {
                        part(
                            m,
                            &mut meshes,
                            &layer,
                            Cuboid::new(0.09, 0.09, 0.3).into(),
                            &metal,
                            Transform::from_xyz(0.0, 0.0, -0.05),
                        );
                        part(
                            m,
                            &mut meshes,
                            &layer,
                            Cuboid::new(0.06, 0.16, 0.08).into(),
                            &grip,
                            Transform::from_xyz(0.0, -0.11, 0.05)
                                .with_rotation(Quat::from_rotation_x(0.25)),
                        );
                        for x in [-0.035_f32, 0.035] {
                            part(
                                m,
                                &mut meshes,
                                &layer,
                                Cuboid::new(0.018, 0.05, 0.5).into(),
                                &metal,
                                Transform::from_xyz(x, 0.0, -0.4),
                            );
                        }
                        m.spawn((
                            Mesh3d(meshes.add(Cylinder::new(0.012, 0.46))),
                            MeshMaterial3d(core.clone()),
                            Transform::from_xyz(0.0, 0.0, -0.4)
                                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                            layer.clone(),
                            NotShadowCaster,
                        ));
                    }
                    WeaponSlot::Quarantine => {
                        part(
                            m,
                            &mut meshes,
                            &layer,
                            Cylinder::new(0.07, 0.42).into(),
                            &metal,
                            Transform::from_xyz(0.0, 0.02, -0.2)
                                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                        );
                        part(
                            m,
                            &mut meshes,
                            &layer,
                            Cuboid::new(0.07, 0.16, 0.08).into(),
                            &grip,
                            Transform::from_xyz(0.0, -0.11, 0.0)
                                .with_rotation(Quat::from_rotation_x(0.3)),
                        );
                        part(
                            m,
                            &mut meshes,
                            &layer,
                            Cuboid::new(0.1, 0.1, 0.1).into(),
                            &trim,
                            Transform::from_xyz(0.0, 0.02, -0.44)
                                .with_rotation(Quat::from_rotation_z(0.6)),
                        );
                        part(
                            m,
                            &mut meshes,
                            &layer,
                            Torus::new(0.06, 0.075).into(),
                            &trim,
                            Transform::from_xyz(0.0, 0.02, -0.36)
                                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                        );
                    }
                }
                // Muzzle flash: a soft starburst facing the camera, hidden until a shot.
                // (A side spike in the barrel's plane was tried: under recoil it lay along
                // the barrel as a white blade.)
                let o = muzzle_offset(slot);
                let star = meshes.add(starburst(9, 0.11, 0.035, slot as u64 + 3));
                m.spawn((
                    FlashMesh(slot),
                    Mesh3d(star),
                    MeshMaterial3d(flash.clone()),
                    Transform::from_translation(o),
                    Visibility::Hidden,
                    layer.clone(),
                    NotShadowCaster,
                ));
            });
        }
    });
}

/// Animates the equipped model and the muzzle flash.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn animate_view_model(
    time: Res<Time>,
    tune: Res<Tune>,
    settings: Res<Settings>,
    arsenal: Res<Arsenal>,
    fx: Res<CameraFx>,
    motion: Res<AccumulatedMouseMotion>,
    mut anim: Local<ViewAnim>,
    mut shots: MessageReader<ShotFired>,
    mut models: Query<
        (&WeaponModel, &mut Transform, &mut Visibility),
        (Without<MuzzleLight>, Without<FlashMesh>),
    >,
    mut flashes: Query<
        (&FlashMesh, &mut Visibility, &mut Transform),
        (Without<WeaponModel>, Without<MuzzleLight>),
    >,
    mut light: Query<
        (&MuzzleLight, &mut PointLight, &mut Visibility),
        (Without<WeaponModel>, Without<FlashMesh>),
    >,
    mut leds: Query<(&RoundLed, &mut MeshMaterial3d<StandardMaterial>)>,
    view_mats: Option<Res<ViewMaterials>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let dt = time.delta_secs();
    for shot in shots.read() {
        anim.flash = tune.feel.flash_time
            * if shot.slot == WeaponSlot::Checksum {
                2.0
            } else {
                1.0
            };
        anim.flash_slot = Some(shot.slot);
    }
    anim.flash = (anim.flash - dt).max(0.0);
    // Sway lags behind mouse motion.
    let target = Vec2::new(-motion.delta.x, motion.delta.y) * 0.00035;
    let sway = anim.sway;
    anim.sway = sway + (target.clamp_length_max(0.05) - sway) * (1.0 - (-12.0 * dt).exp());

    let current = arsenal.current;
    let switch = (arsenal.switching / SWITCH_TIME).clamp(0.0, 1.0);
    let lower = (switch * std::f32::consts::PI).sin() * 0.32;
    let kick = arsenal.last_kick * (-arsenal.since_shot * 16.0).exp();
    let tilt = arsenal.last_kick * 4.0 * (-arsenal.since_shot * 12.0).exp();
    let bob = fx.bob_phase;
    let charge = arsenal.charge_fraction(&tune);
    let shiver = if charge > 0.0 {
        Vec3::new(
            (time.elapsed_secs() * 61.0).sin(),
            (time.elapsed_secs() * 47.0).cos(),
            0.0,
        ) * 0.002
            * charge
    } else {
        Vec3::ZERO
    };

    for (model, mut tf, mut vis) in &mut models {
        let show = model.0 == current;
        *vis = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if !show {
            continue;
        }
        let base = Vec3::new(0.24, -0.22, -0.48);
        tf.translation =
            base + Vec3::new(
                anim.sway.x + (bob * 0.5).sin() * 0.008,
                anim.sway.y - (bob).sin().abs() * 0.01 - lower,
                kick,
            ) + shiver;
        tf.rotation = Quat::from_euler(
            EulerRot::YXZ,
            anim.sway.x * 2.0,
            tilt + anim.sway.y * 1.5,
            -anim.sway.x * 1.5,
        );
    }

    let calm = settings.reduce_effects;
    let k = if tune.feel.flash_time > 0.0 {
        (anim.flash / tune.feel.flash_time).clamp(0.0, 1.0)
    } else {
        0.0
    };
    for (f, mut vis, mut tf) in &mut flashes {
        let on = anim.flash > 0.0 && anim.flash_slot == Some(f.0) && f.0 != WeaponSlot::Quarantine;
        *vis = if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        let s = if calm { 0.6 } else { 1.0 } * (0.7 + k * 0.6);
        tf.scale = Vec3::new(s * (1.0 + f.0.index() as f32 * 0.4), s, s);
    }
    for (ml, mut pl, mut vis) in &mut light {
        if anim.flash > 0.0 {
            let w = tune.weapon(anim.flash_slot.unwrap_or(current));
            let scale = if calm { 0.4 } else { 1.0 };
            pl.intensity = w.flash_intensity * k * scale * ml.share;
            pl.range = w.flash_range;
            *vis = Visibility::Visible;
        } else {
            *vis = Visibility::Hidden;
        }
    }
    if let Some(vm) = view_mats {
        for (led, mut mat) in &mut leds {
            let want = if led.0 < arsenal.magazine.rounds {
                &vm.led_on
            } else {
                &vm.led_off
            };
            if mat.0 != *want {
                mat.0 = want.clone();
            }
        }
        if let Some(mut m) = materials.get_mut(&vm.core) {
            let c = 0.3 + charge * charge * 9.0;
            m.emissive = crate::common::glow(0.25 * c, 0.75 * c, c);
        }
    }
}
