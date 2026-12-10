//! Small static props: vents, terminals, the exit marker, door seams.
//! Each is a readable network metaphor: vents are open ports, terminals are endpoints,
//! the exit is the uplink to the next segment.

use super::{CurrentSector, Door, DoorKind, Run};
use crate::common::SectorScoped;
use crate::rules::grid::{CELL, Grid};
use crate::rules::level_data::{MarkerKind, Tile};
use crate::state::InRun;
use bevy::prelude::*;

/// Auth token colours (linear), shared with the HUD.
pub const KEY_COLORS: [LinearRgba; 3] = [
    LinearRgba::rgb(0.3, 0.75, 1.0),
    LinearRgba::rgb(1.0, 0.85, 0.3),
    LinearRgba::rgb(0.85, 0.85, 1.0),
];

/// The emissive strip across a door; its colour shows the lock state.
#[derive(Component, Debug, Clone, Copy)]
pub struct DoorSeam;

/// Seam materials for the door states.
#[derive(Resource, Debug, Clone)]
pub struct SeamMaterials {
    /// Opens on approach.
    pub open: Handle<StandardMaterial>,
    /// Gate still sealed.
    pub sealed: Handle<StandardMaterial>,
    /// Held by ransomware.
    pub ransom: Handle<StandardMaterial>,
    /// Needs a token.
    pub keys: [Handle<StandardMaterial>; 3],
}

/// Blinking prop light.
#[derive(Component, Debug, Clone, Copy)]
pub struct Blink {
    /// Blink rate (Hz).
    pub rate: f32,
    /// Phase offset.
    pub phase: f32,
}

fn emissive(
    materials: &mut Assets<StandardMaterial>,
    c: LinearRgba,
    k: f32,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: crate::common::glow(c.red * k, c.green * k, c.blue * k),
        unlit: false,
        ..default()
    })
}

/// The seam material a door starts with.
pub fn door_trim_material(
    materials: &mut Assets<StandardMaterial>,
    kind: DoorKind,
    accent: LinearRgba,
) -> Handle<StandardMaterial> {
    match kind {
        DoorKind::Auto => emissive(materials, accent, 3.0),
        DoorKind::Gate => emissive(materials, LinearRgba::rgb(1.0, 0.25, 0.15), 2.5),
        DoorKind::Locked(k) => emissive(materials, KEY_COLORS[k as usize], 3.0),
    }
}

fn dark(materials: &mut Assets<StandardMaterial>, v: f32) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: Color::linear_rgb(v, v, v * 1.1),
        perceptual_roughness: 0.5,
        metallic: 0.6,
        ..default()
    })
}

/// Spawns the decorative props of a sector and the door seam materials.
pub fn spawn_props(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    current: &CurrentSector,
    accent: LinearRgba,
) {
    commands.insert_resource(SeamMaterials {
        open: emissive(materials, accent, 3.0),
        sealed: emissive(materials, LinearRgba::rgb(1.0, 0.25, 0.15), 2.5),
        ransom: emissive(materials, crate::level::surface::CORRUPTION_RGB, 4.0),
        keys: [
            emissive(materials, KEY_COLORS[0], 3.0),
            emissive(materials, KEY_COLORS[1], 3.0),
            emissive(materials, KEY_COLORS[2], 3.0),
        ],
    });
    let body = dark(materials, 0.03);
    let screen = emissive(materials, accent, 1.6);
    let grate_glow = emissive(materials, accent, 0.5);
    let exit_glow = emissive(materials, LinearRgba::rgb(0.9, 0.95, 1.0), 4.0);
    let def = &current.def;
    let firewall = emissive(materials, SAFE_LIGHT_RGB, 2.5);
    spawn_safe_rooms(commands, meshes, &firewall, def);
    for m in &def.markers {
        let c = Grid::center(m.cell);
        let pos = Vec3::new(c.x, 0.0, c.y);
        match m.kind {
            MarkerKind::Vent => {
                // A floor grate against the nearest wall: an open port.
                let mut dir = Vec2::ZERO;
                for (d, v) in [
                    (IVec2::X, Vec2::X),
                    (IVec2::NEG_X, Vec2::NEG_X),
                    (IVec2::Y, Vec2::Y),
                    (IVec2::NEG_Y, Vec2::NEG_Y),
                ] {
                    if def.tile(m.cell + d) == Tile::Solid {
                        dir = v;
                        break;
                    }
                }
                let at = pos + Vec3::new(dir.x, 0.0, dir.y) * (CELL * 0.5 - 0.02);
                let yaw = if dir.x.abs() > 0.5 {
                    std::f32::consts::FRAC_PI_2
                } else {
                    0.0
                };
                commands
                    .spawn((
                        Transform::from_translation(at + Vec3::Y * 0.45)
                            .with_rotation(Quat::from_rotation_y(yaw)),
                        Visibility::default(),
                        SectorScoped,
                        DespawnOnExit(InRun),
                    ))
                    .with_children(|p| {
                        p.spawn((
                            Mesh3d(meshes.add(Cuboid::new(1.3, 0.8, 0.08))),
                            MeshMaterial3d(body.clone()),
                        ));
                        for i in 0..5 {
                            p.spawn((
                                Mesh3d(meshes.add(Cuboid::new(1.1, 0.035, 0.1))),
                                MeshMaterial3d(grate_glow.clone()),
                                Transform::from_xyz(0.0, -0.3 + i as f32 * 0.15, 0.0),
                            ));
                        }
                    });
            }
            // Log fragments live on real terminals: reading means walking up to one,
            // and trojans wear the same shape.
            MarkerKind::Terminal | MarkerKind::Log(_) => {
                spawn_terminal(commands, meshes, &body, &screen, pos, def, m.cell);
            }
            MarkerKind::Exit => {
                commands.spawn((
                    Mesh3d(meshes.add(Torus::new(0.55, 0.62))),
                    MeshMaterial3d(exit_glow.clone()),
                    Transform::from_translation(pos + Vec3::Y * 0.04),
                    Blink {
                        rate: 0.6,
                        phase: 0.0,
                    },
                    SectorScoped,
                    DespawnOnExit(InRun),
                ));
            }
            _ => {}
        }
    }
}

/// Pale light that marks a safe room from its doorway (lm, m).
const SAFE_LIGHT_LM: f32 = 12000.0;
const SAFE_LIGHT_RANGE: f32 = 9.0;
const SAFE_LIGHT_RGB: LinearRgba = LinearRgba::rgb(0.75, 0.95, 1.0);

/// Width of the glowing threshold line at a safe room's entrances (m).
const FIREWALL_WIDTH: f32 = 0.12;

/// One soft light at the centre of each safe room (4-connected group of safe cells), and
/// a glowing "firewall" line on the floor across each door into it.
fn spawn_safe_rooms(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    line: &Handle<StandardMaterial>,
    def: &crate::rules::level_data::LevelDef,
) {
    let line_x = meshes.add(Cuboid::new(CELL, 0.02, FIREWALL_WIDTH));
    let line_z = meshes.add(Cuboid::new(FIREWALL_WIDTH, 0.02, CELL));
    use std::collections::{HashSet, VecDeque};
    let mut seen = HashSet::new();
    for r in 0..def.h {
        for c in 0..def.w {
            let start = IVec2::new(c, r);
            if !def.flags(start).safe || !seen.insert(start) {
                continue;
            }
            let mut sum = Vec2::ZERO;
            let mut n = 0.0;
            let mut q = VecDeque::from([start]);
            while let Some(cell) = q.pop_front() {
                sum += Grid::center(cell);
                n += 1.0;
                for d in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                    let next = cell + d;
                    if def.flags(next).safe {
                        if seen.insert(next) {
                            q.push_back(next);
                        }
                    } else if matches!(def.tile(next), Tile::Door | Tile::Gate | Tile::Locked(_)) {
                        // An entrance (safe rooms are entered through doors): draw the line
                        // on the shared edge.
                        let edge = Grid::center(cell) + d.as_vec2() * CELL * 0.5;
                        let mesh = if d.x == 0 { &line_x } else { &line_z };
                        commands.spawn((
                            Mesh3d(mesh.clone()),
                            MeshMaterial3d(line.clone()),
                            Transform::from_xyz(edge.x, 0.012, edge.y),
                            bevy::light::NotShadowCaster,
                            SectorScoped,
                            DespawnOnExit(InRun),
                        ));
                    }
                }
            }
            let at = sum / n;
            commands.spawn((
                PointLight {
                    color: SAFE_LIGHT_RGB.into(),
                    intensity: SAFE_LIGHT_LM,
                    range: SAFE_LIGHT_RANGE,
                    radius: 0.5,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(at.x, def.meta.ceiling - 0.4, at.y),
                SectorScoped,
                DespawnOnExit(InRun),
            ));
        }
    }
}

/// Facing (yaw) toward the most open neighbour, so props face into the room.
pub fn facing_open(def: &crate::rules::level_data::LevelDef, cell: IVec2) -> f32 {
    for (d, yaw) in [
        (IVec2::NEG_Y, 0.0_f32),
        (IVec2::Y, 180.0),
        (IVec2::NEG_X, 90.0),
        (IVec2::X, -90.0),
    ] {
        if def.tile(cell + d) == Tile::Solid {
            // Back against this wall, face away from it.
            return (yaw + 180.0).to_radians();
        }
    }
    0.0
}

/// A terminal: a pedestal with a glowing screen. Trojans copy this silhouette.
pub fn spawn_terminal(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    body: &Handle<StandardMaterial>,
    screen: &Handle<StandardMaterial>,
    pos: Vec3,
    def: &crate::rules::level_data::LevelDef,
    cell: IVec2,
) {
    let yaw = facing_open(def, cell);
    commands
        .spawn((
            Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(yaw)),
            Visibility::default(),
            SectorScoped,
            DespawnOnExit(InRun),
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.7, 1.0, 0.5))),
                MeshMaterial3d(body.clone()),
                Transform::from_xyz(0.0, 0.5, 0.0),
            ));
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.9, 0.6, 0.06))),
                MeshMaterial3d(body.clone()),
                Transform::from_xyz(0.0, 1.35, 0.0).with_rotation(Quat::from_rotation_x(-0.35)),
            ));
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.78, 0.48, 0.02))),
                MeshMaterial3d(screen.clone()),
                Transform::from_xyz(0.0, 1.36, -0.045).with_rotation(Quat::from_rotation_x(-0.35)),
                Blink {
                    rate: 0.15,
                    phase: pos.x,
                },
            ));
        });
}

/// Blinks props and recolours door seams by lock state.
pub fn animate_props(
    time: Res<Time>,
    mut blink: Query<(&Blink, &mut Transform)>,
    doors: Query<(&Door, &Children)>,
    panels: Query<&Children>,
    mut seams: Query<&mut MeshMaterial3d<StandardMaterial>, With<DoorSeam>>,
    seam_mats: Option<Res<SeamMaterials>>,
    run: Res<Run>,
) {
    let t = time.elapsed_secs();
    for (b, mut tf) in &mut blink {
        let s = 0.92 + 0.08 * (t * b.rate * std::f32::consts::TAU + b.phase).sin();
        tf.scale = Vec3::splat(s);
    }
    let Some(seam_mats) = seam_mats else { return };
    for (door, children) in &doors {
        let want = if door.ransom_locks > 0 {
            &seam_mats.ransom
        } else {
            match door.kind {
                DoorKind::Auto => &seam_mats.open,
                DoorKind::Gate if run.gate_open() => &seam_mats.open,
                DoorKind::Gate => &seam_mats.sealed,
                DoorKind::Locked(k) if run.keys[k as usize] => &seam_mats.open,
                DoorKind::Locked(k) => &seam_mats.keys[k as usize],
            }
        };
        for panel in children.iter() {
            let Ok(kids) = panels.get(panel) else {
                continue;
            };
            for kid in kids.iter() {
                if let Ok(mut m) = seams.get_mut(kid)
                    && m.0 != *want
                {
                    m.0 = want.clone();
                }
            }
        }
    }
}
