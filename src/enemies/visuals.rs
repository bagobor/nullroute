//! Enemy bodies: abstract procedural forms that twitch and reassemble. Everything here is
//! presentation; the simulation only knows positions and hit spheres.

use super::Enemy;
use crate::rules::rng::Rng;
use crate::rules::spawn::EnemyKind;
use bevy::prelude::*;
use std::collections::VecDeque;

/// Shared meshes and materials for enemy bodies.
#[derive(Resource, Debug, Clone)]
pub struct EnemyAssets {
    /// Body material while unseen: a faint magenta smoulder.
    pub body: Handle<StandardMaterial>,
    /// Body material while tagged by a scan: full corruption glow.
    pub body_lit: Handle<StandardMaterial>,
    /// Darker shell material.
    pub shell: Handle<StandardMaterial>,
    /// Hit-flash material.
    pub flash: Handle<StandardMaterial>,
    /// Small cube.
    pub cube: Handle<Mesh>,
    /// Cone (worm head).
    pub cone: Handle<Mesh>,
    /// Low-poly sphere (bomb core).
    pub sphere: Handle<Mesh>,
    /// Faceted gem (trojan core).
    pub octa: Handle<Mesh>,
    /// Ring (ransomware lock).
    pub torus: Handle<Mesh>,
    /// Trojan disguise: cache body.
    pub cache: Handle<StandardMaterial>,
    /// Trojan disguise: cache glow band.
    pub cache_glow: Handle<StandardMaterial>,
    /// Trojan disguise: terminal case.
    pub terminal: Handle<StandardMaterial>,
    /// Trojan disguise: terminal screen.
    pub terminal_screen: Handle<StandardMaterial>,
}

/// Emission of an unseen enemy body relative to a scanned one (3.0): visible up close
/// in the dark, easy to lose at range.
const UNSEEN_GLOW: f32 = 0.35;

/// A mesh part of an enemy, remembering its normal material for hit flashes.
#[derive(Component, Debug, Clone)]
pub struct EnemyPart {
    /// Material while unseen.
    pub base: Handle<StandardMaterial>,
    /// Material while tagged by a scan.
    pub lit: Handle<StandardMaterial>,
    /// Owning enemy root.
    pub owner: Entity,
}

/// A worm's trail of past positions; segments follow it.
#[derive(Component, Debug, Clone)]
pub struct WormBody {
    trail: VecDeque<Vec3>,
    segs: Vec<Entity>,
    seed: f32,
}

/// Creates the shared enemy assets.
pub fn setup_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let magenta = crate::level::surface::CORRUPTION_RGB;
    commands.insert_resource(EnemyAssets {
        body: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.05, 0.0, 0.03),
            emissive: crate::common::glow(
                magenta.red * UNSEEN_GLOW,
                magenta.green * UNSEEN_GLOW,
                magenta.blue * UNSEEN_GLOW,
            ),
            perceptual_roughness: 0.7,
            ..default()
        }),
        body_lit: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.05, 0.0, 0.03),
            emissive: crate::common::glow(
                magenta.red * 3.0,
                magenta.green * 3.0,
                magenta.blue * 3.0,
            ),
            perceptual_roughness: 0.7,
            ..default()
        }),
        shell: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.02, 0.0, 0.015),
            emissive: crate::common::glow(
                magenta.red * 0.4,
                magenta.green * 0.4,
                magenta.blue * 0.4,
            ),
            metallic: 0.1,
            perceptual_roughness: 0.65,
            ..default()
        }),
        flash: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(4.0, 4.0, 4.0),
            unlit: true,
            ..default()
        }),
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        cone: meshes.add(Cone::new(0.5, 1.0)),
        sphere: meshes.add(Sphere::new(0.5).mesh().ico(2).expect("ico sphere")),
        octa: meshes.add(Sphere::new(0.5).mesh().ico(0).expect("ico gem")),
        torus: meshes.add(Torus::new(0.38, 0.5)),
        // Disguises copy the look of real caches and terminals (cyan loot, amber screens).
        cache: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.02, 0.03, 0.035),
            perceptual_roughness: 0.6,
            ..default()
        }),
        cache_glow: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.4, 1.6, 2.0),
            unlit: true,
            ..default()
        }),
        terminal: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.02, 0.02, 0.025),
            perceptual_roughness: 0.7,
            ..default()
        }),
        terminal_screen: materials.add(StandardMaterial {
            base_color: Color::linear_rgb(1.2, 0.6, 0.15),
            unlit: true,
            ..default()
        }),
    });
}

/// Adds the visible body of a freshly spawned enemy.
pub fn attach_body(
    commands: &mut Commands,
    e: Entity,
    kind: EnemyKind,
    as_terminal: bool,
    assets: &EnemyAssets,
    rng: &mut Rng,
) {
    if kind != EnemyKind::Worm {
        super::bodies::attach(commands, e, kind, as_terminal, assets);
        return;
    }
    let mut segs = Vec::new();
    commands.entity(e).with_children(|p| {
        let head = p
            .spawn((
                Mesh3d(assets.cone.clone()),
                MeshMaterial3d(assets.body.clone()),
                Transform::from_scale(Vec3::new(0.22, 0.34, 0.22)),
                EnemyPart {
                    base: assets.body.clone(),
                    lit: assets.body_lit.clone(),
                    owner: e,
                },
            ))
            .id();
        segs.push(head);
        for i in 0..6 {
            let s = 0.2 - i as f32 * 0.022;
            let mat = if i % 2 == 0 {
                &assets.shell
            } else {
                &assets.body
            };
            let seg = p
                .spawn((
                    Mesh3d(assets.cube.clone()),
                    MeshMaterial3d(mat.clone()),
                    Transform::from_scale(Vec3::splat(s)),
                    EnemyPart {
                        base: mat.clone(),
                        lit: if *mat == assets.body {
                            assets.body_lit.clone()
                        } else {
                            mat.clone()
                        },
                        owner: e,
                    },
                ))
                .id();
            segs.push(seg);
        }
    });
    commands.entity(e).insert(WormBody {
        trail: VecDeque::new(),
        segs,
        seed: rng.range(0.0, 100.0),
    });
}

/// Point at arc length `d` along a polyline starting at `start`.
fn along(start: Vec3, trail: &VecDeque<Vec3>, d: f32) -> Vec3 {
    let mut prev = start;
    let mut left = d;
    for &p in trail {
        let seg = prev.distance(p);
        if seg >= left && seg > 1e-5 {
            return prev.lerp(p, left / seg);
        }
        left -= seg;
        prev = p;
    }
    prev
}

/// Seconds a worm's head stays reared after a bite.
const LUNGE_TIME: f32 = 0.3;
/// Height the head rears to during a bite (metres above its crawl height).
const LUNGE_HEIGHT: f32 = 0.9;

/// Moves worm segments along their trail with a nervous twitch.
pub fn animate_bodies(
    time: Res<Time>,
    tune: Res<crate::config::Tune>,
    mut worms: Query<(&Transform, &mut WormBody, &Enemy)>,
    mut parts: Query<&mut Transform, (With<EnemyPart>, Without<WormBody>)>,
) {
    let t = time.elapsed_secs();
    for (root, mut body, enemy) in &mut worms {
        let pos = root.translation;
        let moved = body.trail.front().is_none_or(|f| f.distance(pos) > 0.04);
        if moved {
            body.trail.push_front(pos);
            body.trail.truncate(48);
        }
        let seed = body.seed;
        let head_dir = match (body.trail.front(), body.trail.get(3)) {
            (Some(a), Some(b)) if a.distance(*b) > 1e-3 => (*a - *b).normalize(),
            _ => Vec3::NEG_Z,
        };
        let emerging = enemy.age < 0.5;
        let stagger = enemy.stagger > 0.0;
        // A bite makes the head rear up toward the player's face for a moment.
        let since_bite = tune.enemies.melee_cooldown - enemy.cooldown;
        let lunge = if enemy.cooldown > 0.0 {
            (1.0 - since_bite / LUNGE_TIME).clamp(0.0, 1.0)
        } else {
            0.0
        };
        for (i, &seg) in body.segs.iter().enumerate() {
            let Ok(mut tf) = parts.get_mut(seg) else {
                continue;
            };
            let fi = i as f32;
            let p = along(pos, &body.trail, fi * 0.19);
            let wave = (t * 9.0 - fi * 0.9 + seed).sin() * 0.06;
            let jitter =
                ((t * 37.0 + fi * 13.0 + seed).sin() * (t * 23.0 + fi).cos()).powi(3) * 0.05;
            let rise = if emerging {
                -0.3 * (1.0 - enemy.age / 0.5)
            } else {
                0.0
            } + lunge * LUNGE_HEIGHT * (1.0 - fi / body.segs.len() as f32).powi(2);
            let side = head_dir.cross(Vec3::Y).normalize_or(Vec3::X);
            tf.translation =
                p - pos + Vec3::Y * (0.26 + wave * 0.5 + rise) + side * (wave + jitter);
            if i == 0 {
                tf.rotation =
                    Quat::from_rotation_arc(Vec3::Y, (head_dir + Vec3::Y * 0.15).normalize());
                let pulse = 1.0 + 0.15 * (t * 14.0 + seed).sin();
                tf.scale = Vec3::new(0.2, 0.34 * pulse, 0.2);
            } else {
                let spin = if stagger { 6.0 } else { 1.0 };
                tf.rotation = Quat::from_euler(
                    EulerRot::XYZ,
                    (t * 3.1 * spin + fi + seed).sin() * 1.2,
                    (t * 2.3 * spin + fi * 0.7).cos() * 1.2,
                    jitter * 10.0,
                );
                // Segments occasionally "reassemble": a quick shrink-and-pop.
                let glitch = ((t * 1.7 + fi * 0.37 + seed).sin() > 0.985) as i32 as f32;
                let s = (0.2 - fi * 0.022) * (1.0 - glitch * 0.6);
                tf.scale = Vec3::splat(s.max(0.04));
            }
        }
    }
}

/// Swaps enemy parts to the flash material while their owner is flashing.
pub fn hit_flash(
    tune: Res<crate::config::Tune>,
    enemies: Query<(&Enemy, &super::Brain)>,
    assets: Res<EnemyAssets>,
    mut parts: Query<(&EnemyPart, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    for (part, mut mat) in &mut parts {
        let Ok((e, brain)) = enemies.get(part.owner) else {
            continue;
        };
        // A wind-up glows at full strength even in the dark: attacks are always telegraphed.
        let winding = brain.windup(&tune) > 0.0;
        let want = if e.flash > 0.0 {
            &assets.flash
        } else if e.tagged > 0.0 || winding {
            &part.lit
        } else {
            &part.base
        };
        if mat.0 != *want {
            mat.0 = want.clone();
        }
    }
}
