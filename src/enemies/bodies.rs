//! Bodies for the non-worm enemies. Each is a small rig of primitive parts posed every
//! frame from the enemy's state machine, so every tell the AI has is also visible:
//! a trojan's disguise and unfold, a wind-up's glow, ransomware's spinning lock, a
//! rootkit's absence, a bomb's quickening blink.

use super::visuals::{EnemyAssets, EnemyPart};
use super::{Brain, Enemy};
use crate::common::PlayerView;
use crate::config::Tune;
use crate::rules::ai::{LogicBomb, Ransomware, Rootkit, Trojan};
use crate::rules::spawn::EnemyKind;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// What a rig part does when posed.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Role {
    /// Trojan diamond core / bomb core.
    Core,
    /// Trojan petal `i` of 4.
    Petal(u8),
    /// Ransomware hull.
    Hull,
    /// Ransomware lock ring.
    Ring,
    /// Ransomware orbiting key `i` of 3.
    Key(u8),
    /// Rootkit spine.
    Spine,
    /// Rootkit head.
    Head,
    /// Rootkit arm (-1 left, 1 right).
    Arm(i8),
    /// Bomb digit `i` of 8.
    Digit(u8),
    /// Bomb blink light.
    Blink,
}

/// The parts of a non-worm enemy.
#[derive(Component, Debug, Clone)]
pub struct Rig {
    /// The loot disguise (trojans only).
    disguise: Option<Entity>,
    /// Pivot that faces the player and holds the body parts.
    body: Entity,
    parts: Vec<(Entity, Role)>,
    yaw: f32,
}

/// Bomb blink: on for this long after each tick (s).
const BLINK_ON: f32 = 0.07;
/// How fast bodies turn to face the player (1/s).
const TURN_RATE: f32 = 6.0;

fn part(
    p: &mut ChildSpawnerCommands,
    owner: Entity,
    mesh: &Handle<Mesh>,
    base: &Handle<StandardMaterial>,
    lit: &Handle<StandardMaterial>,
    tf: Transform,
) -> Entity {
    p.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(base.clone()),
        tf,
        NotShadowCaster,
        EnemyPart {
            base: base.clone(),
            lit: lit.clone(),
            owner,
        },
    ))
    .id()
}

/// Builds the rig for a trojan, ransomware, rootkit or logic bomb.
pub fn attach(
    commands: &mut Commands,
    e: Entity,
    kind: EnemyKind,
    as_terminal: bool,
    a: &EnemyAssets,
) {
    let mut parts = Vec::new();
    let mut disguise = None;
    let mut body = Entity::PLACEHOLDER;
    commands.entity(e).with_children(|root| {
        if kind == EnemyKind::Trojan {
            // The disguise: a cycles cache, or a terminal. Under a scan its parts turn
            // magenta (their `lit` material): the tell that it is not what it seems.
            let d = root
                .spawn((Transform::default(), Visibility::default()))
                .with_children(|d| {
                    if as_terminal {
                        part(
                            d,
                            e,
                            &a.cube,
                            &a.terminal,
                            &a.body_lit,
                            Transform::from_xyz(0.0, 0.55, 0.0)
                                .with_scale(Vec3::new(0.7, 1.1, 0.45)),
                        );
                        part(
                            d,
                            e,
                            &a.cube,
                            &a.terminal_screen,
                            &a.body_lit,
                            Transform::from_xyz(0.0, 0.75, 0.23)
                                .with_scale(Vec3::new(0.55, 0.4, 0.02)),
                        );
                    } else {
                        part(
                            d,
                            e,
                            &a.cube,
                            &a.cache,
                            &a.body_lit,
                            Transform::from_xyz(0.0, 0.5, 0.0).with_scale(Vec3::splat(0.5)),
                        );
                        part(
                            d,
                            e,
                            &a.cube,
                            &a.cache_glow,
                            &a.body_lit,
                            Transform::from_xyz(0.0, 0.5, 0.0)
                                .with_scale(Vec3::new(0.56, 0.08, 0.56)),
                        );
                    }
                })
                .id();
            disguise = Some(d);
        }
        body = root
            .spawn((Transform::default(), Visibility::default()))
            .with_children(|b| match kind {
                EnemyKind::Trojan => {
                    parts.push((
                        part(
                            b,
                            e,
                            &a.octa,
                            &a.body,
                            &a.body_lit,
                            Transform::from_xyz(0.0, 1.0, 0.0),
                        ),
                        Role::Core,
                    ));
                    for i in 0..4 {
                        parts.push((
                            part(b, e, &a.cube, &a.shell, &a.shell, Transform::default()),
                            Role::Petal(i),
                        ));
                    }
                }
                EnemyKind::Ransomware => {
                    parts.push((
                        part(b, e, &a.cube, &a.shell, &a.shell, Transform::default()),
                        Role::Hull,
                    ));
                    parts.push((
                        part(b, e, &a.torus, &a.body, &a.body_lit, Transform::default()),
                        Role::Ring,
                    ));
                    for i in 0..3 {
                        parts.push((
                            part(b, e, &a.cube, &a.body, &a.body_lit, Transform::default()),
                            Role::Key(i),
                        ));
                    }
                }
                EnemyKind::Rootkit => {
                    parts.push((
                        part(b, e, &a.cube, &a.body, &a.body_lit, Transform::default()),
                        Role::Spine,
                    ));
                    parts.push((
                        part(b, e, &a.cone, &a.body, &a.body_lit, Transform::default()),
                        Role::Head,
                    ));
                    for s in [-1, 1] {
                        parts.push((
                            part(b, e, &a.cube, &a.shell, &a.body_lit, Transform::default()),
                            Role::Arm(s),
                        ));
                    }
                }
                EnemyKind::LogicBomb => {
                    parts.push((
                        part(b, e, &a.sphere, &a.shell, &a.body_lit, Transform::default()),
                        Role::Core,
                    ));
                    for i in 0..8 {
                        parts.push((
                            part(b, e, &a.cube, &a.body, &a.body_lit, Transform::default()),
                            Role::Digit(i),
                        ));
                    }
                    parts.push((
                        b.spawn((
                            Mesh3d(a.cube.clone()),
                            MeshMaterial3d(a.flash.clone()),
                            Transform::default(),
                            NotShadowCaster,
                        ))
                        .id(),
                        Role::Blink,
                    ));
                }
                EnemyKind::Worm => {}
            })
            .id();
    });
    commands.entity(e).insert(Rig {
        disguise,
        body,
        parts,
        yaw: 0.0,
    });
}

/// Poses every rig from its enemy's state.
#[allow(clippy::type_complexity)]
pub fn animate(
    time: Res<Time>,
    tune: Res<Tune>,
    view: Res<PlayerView>,
    mut rigs: Query<(&Enemy, &Brain, &Transform, &mut Rig, &mut Visibility)>,
    mut parts: Query<(&mut Transform, &mut Visibility), Without<Enemy>>,
) {
    let t = time.elapsed_secs();
    let dt = time.delta_secs();
    for (enemy, brain, root, mut rig, mut vis) in &mut rigs {
        let s = enemy.seed * 10.0;
        let wind = brain.windup(&tune);
        let to = view.pos - root.translation;
        let want = to.x.atan2(to.z);
        let turn = (TURN_RATE * dt).min(1.0);
        let diff = (want - rig.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        rig.yaw += diff * turn;
        let stagger = if enemy.stagger > 0.0 {
            (t * 60.0).sin() * 0.06
        } else {
            0.0
        };

        // Trojan disguise and unfold.
        let unfold = match *brain {
            Brain::Trojan(Trojan::Disguised) => 0.0,
            Brain::Trojan(Trojan::Unfold { t: left }) => {
                (1.0 - left / tune.enemies.trojan.fuse.max(0.01)).clamp(0.0, 1.0)
            }
            _ => 1.0,
        };
        if let Some(d) = rig.disguise
            && let Ok((mut tf, mut v)) = parts.get_mut(d)
        {
            // A cache bobs like real loot; a glitch frame now and then is its other tell.
            let bob = (t * 2.0 + s).sin() * 0.05;
            let glitch = ((t * 1.3 + s).sin() > 0.995) as u8 as f32;
            tf.translation = Vec3::new(glitch * 0.08, bob, 0.0);
            tf.rotation = Quat::from_rotation_y(t * 0.8 + s);
            tf.scale = Vec3::splat((1.0 - unfold).max(0.001));
            *v = if unfold >= 1.0 {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
        if let Ok((mut tf, mut v)) = parts.get_mut(rig.body) {
            tf.rotation = Quat::from_rotation_y(rig.yaw);
            tf.translation = Vec3::new(stagger, 0.0, 0.0);
            let shown = enemy.kind != EnemyKind::Trojan || unfold > 0.0;
            tf.scale = Vec3::splat(if enemy.kind == EnemyKind::Trojan {
                unfold.max(0.001)
            } else {
                1.0
            });
            *v = if shown {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }

        // Rootkits are not there unless scanned, hit, or flickering through a wind-up.
        if enemy.kind == EnemyKind::Rootkit {
            let shimmer = wind > 0.0 && (t * 40.0 + s).sin() > 0.55;
            let seen = enemy.tagged > 0.0 || enemy.flash > 0.0 || shimmer;
            *vis = if seen {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }

        let fleeing = matches!(*brain, Brain::Rootkit(Rootkit::Flee { .. }));
        let holding = matches!(
            *brain,
            Brain::Ransomware(Ransomware::Advance { .. } | Ransomware::Windup { .. })
                | Brain::Ransomware(Ransomware::Burst { .. })
        );
        let tick_phase = match *brain {
            Brain::LogicBomb(b) => {
                let iv = b.tick_interval(&tune.enemies.logic_bomb);
                // `voice` counts down to the next tick; it just ticked if it is near `iv`.
                (iv - enemy.voice) <= BLINK_ON && !matches!(b, LogicBomb::Spent)
            }
            _ => false,
        };

        for &(e, role) in &rig.parts {
            let Ok((mut tf, _)) = parts.get_mut(e) else {
                continue;
            };
            match role {
                Role::Core if enemy.kind == EnemyKind::Trojan => {
                    let pulse = 1.0 + 0.08 * (t * 6.0 + s).sin() + wind * 0.45;
                    tf.translation = Vec3::new(0.0, 1.0 + (t * 1.7 + s).sin() * 0.06, 0.0);
                    tf.rotation = Quat::from_rotation_y(t * (1.0 + wind * 8.0));
                    tf.scale = Vec3::new(0.42, 0.75, 0.42) * pulse;
                }
                Role::Core => {
                    // Logic bomb: swells through its fuse.
                    let k = 1.0 + wind * 0.5;
                    tf.translation = Vec3::Y * 0.35;
                    tf.scale = Vec3::splat(0.55 * k);
                }
                Role::Petal(i) => {
                    let a = i as f32 * std::f32::consts::FRAC_PI_2 + t * 0.6;
                    // Petals splay wider and spin faster through a wind-up.
                    let open = 0.45 + wind * 0.25 + (t * 3.0 + i as f32).sin() * 0.04;
                    tf.translation = Vec3::new(a.sin() * open, 1.0, a.cos() * open);
                    tf.rotation = Quat::from_rotation_y(a) * Quat::from_rotation_x(0.6);
                    tf.scale = Vec3::new(0.32, 0.6, 0.05);
                }
                Role::Hull => {
                    let breathe = 1.0 + (t * 1.1 + s).sin() * 0.02;
                    tf.translation = Vec3::Y * 0.85;
                    tf.scale = Vec3::new(1.25, 1.5 * breathe, 0.95);
                }
                Role::Ring => {
                    let spin = if holding { 1.5 + wind * 10.0 } else { 0.3 };
                    tf.translation = Vec3::new(0.0, 1.05, 0.52);
                    tf.rotation = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
                        * Quat::from_rotation_y(t * spin);
                    tf.scale = Vec3::splat(0.55 + wind * 0.15);
                }
                Role::Key(i) => {
                    let speed = if holding { 2.4 } else { 0.5 };
                    let a = t * speed + i as f32 * std::f32::consts::TAU / 3.0;
                    tf.translation = Vec3::new(a.cos() * 1.0, 1.0 + a.sin() * 0.55, a.sin() * 0.4);
                    tf.rotation = Quat::from_rotation_z(a);
                    tf.scale = Vec3::new(0.12, 0.32, 0.12);
                }
                Role::Spine => {
                    let lean = if fleeing { -0.35 } else { 0.25 + wind * 0.3 };
                    tf.translation = Vec3::Y * 1.0;
                    tf.rotation = Quat::from_rotation_x(lean);
                    tf.scale = Vec3::new(0.14, 1.7, 0.1);
                }
                Role::Head => {
                    let lean = if fleeing { -0.35 } else { 0.25 + wind * 0.3 };
                    tf.translation = Vec3::new(0.0, 1.95, lean.sin() * 0.95);
                    tf.rotation = Quat::from_rotation_x(std::f32::consts::PI + lean);
                    tf.scale = Vec3::new(0.24, 0.42, 0.24);
                }
                Role::Arm(side) => {
                    let sd = side as f32;
                    // Arms rise through the wind-up: the strike is coming.
                    let raise = wind * 1.9;
                    tf.translation = Vec3::new(sd * 0.28, 1.45, 0.2);
                    tf.rotation = Quat::from_rotation_z(sd * (0.35 + raise * 0.4))
                        * Quat::from_rotation_x(-raise);
                    tf.scale = Vec3::new(0.06, 1.1, 0.06);
                }
                Role::Digit(i) => {
                    let a = i as f32 * std::f32::consts::TAU / 8.0 + t * (0.4 + wind * 6.0);
                    let r = 0.55 + wind * 0.2;
                    tf.translation = Vec3::new(a.cos() * r, 0.35, a.sin() * r);
                    tf.rotation = Quat::from_rotation_y(-a);
                    tf.scale = Vec3::new(0.07, 0.16, 0.07);
                }
                Role::Blink => {
                    tf.translation = Vec3::Y * (0.35 + 0.55 * (1.0 + wind * 0.5) * 0.5 + 0.06);
                    tf.scale = Vec3::splat(if tick_phase { 0.14 } else { 0.0001 });
                }
            }
        }
    }
}
