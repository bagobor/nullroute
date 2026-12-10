//! Turns a parsed sector into merged, chunked meshes: one mesh per surface class per
//! 8×8-cell chunk, so draw calls stay low and frustum culling still works.

use crate::rules::grid::CELL;
use crate::rules::level_data::{LevelDef, RACK_HEIGHT, Tile};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::collections::HashMap;

/// Cells per chunk edge.
const CHUNK: i32 = 8;
/// Visual inset of racks and stacks from their cell edges (m).
const INSET: f32 = 0.14;

/// Surface classes, each with its own material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    /// Walls.
    Wall,
    /// Floor.
    Floor,
    /// Ceiling.
    Ceiling,
    /// Low racks.
    Rack,
    /// Tall server stacks.
    Stack,
}

/// One merged mesh.
pub struct Piece {
    /// Surface class.
    pub surface: Surface,
    /// Geometry in world coordinates.
    pub mesh: Mesh,
}

#[derive(Default)]
struct Builder {
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    idx: Vec<u32>,
}

impl Builder {
    /// Adds a quad from four corners in counter-clockwise order seen from the front.
    fn quad(&mut self, c: [Vec3; 4], n: Vec3, uv: [Vec2; 4]) {
        let base = self.pos.len() as u32;
        for i in 0..4 {
            self.pos.push(c[i].to_array());
            self.nrm.push(n.to_array());
            self.uv.push(uv[i].to_array());
        }
        self.idx
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// A vertical quad from ground segment `a`→`b` (seen from the side `n` points to).
    fn wall(&mut self, a: Vec2, b: Vec2, y0: f32, y1: f32, n: Vec3) {
        let len = a.distance(b);
        let ua = a.x + a.y; // continuous-ish texture coordinate along walls
        self.quad(
            [
                Vec3::new(a.x, y0, a.y),
                Vec3::new(b.x, y0, b.y),
                Vec3::new(b.x, y1, b.y),
                Vec3::new(a.x, y1, a.y),
            ],
            n,
            [
                Vec2::new(ua, y0),
                Vec2::new(ua + len, y0),
                Vec2::new(ua + len, y1),
                Vec2::new(ua, y1),
            ],
        );
    }

    /// A horizontal quad over `[min, max]` at height `y`, facing up or down.
    fn flat(&mut self, min: Vec2, max: Vec2, y: f32, up: bool) {
        let c = [
            Vec3::new(min.x, y, min.y),
            Vec3::new(min.x, y, max.y),
            Vec3::new(max.x, y, max.y),
            Vec3::new(max.x, y, min.y),
        ];
        let uv = [
            Vec2::new(min.x, min.y),
            Vec2::new(min.x, max.y),
            Vec2::new(max.x, max.y),
            Vec2::new(max.x, min.y),
        ];
        if up {
            self.quad(c, Vec3::Y, uv);
        } else {
            self.quad(
                [c[0], c[3], c[2], c[1]],
                -Vec3::Y,
                [uv[0], uv[3], uv[2], uv[1]],
            );
        }
    }

    /// An axis-aligned box's side faces (only those in `faces`: +x, -x, +z, -z) and top.
    fn boxed(&mut self, min: Vec2, max: Vec2, h: f32, faces: [bool; 4]) {
        if faces[0] {
            self.wall(
                Vec2::new(max.x, max.y),
                Vec2::new(max.x, min.y),
                0.0,
                h,
                Vec3::X,
            );
        }
        if faces[1] {
            self.wall(
                Vec2::new(min.x, min.y),
                Vec2::new(min.x, max.y),
                0.0,
                h,
                -Vec3::X,
            );
        }
        if faces[2] {
            self.wall(
                Vec2::new(min.x, max.y),
                Vec2::new(max.x, max.y),
                0.0,
                h,
                Vec3::Z,
            );
        }
        if faces[3] {
            self.wall(
                Vec2::new(max.x, min.y),
                Vec2::new(min.x, min.y),
                0.0,
                h,
                -Vec3::Z,
            );
        }
        self.flat(min, max, h, true);
    }

    fn finish(self) -> Option<Mesh> {
        if self.idx.is_empty() {
            return None;
        }
        Some(
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::RENDER_WORLD,
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_indices(Indices::U32(self.idx)),
        )
    }
}

fn get(b: &mut HashMap<(IVec2, Surface), Builder>, chunk: IVec2, s: Surface) -> &mut Builder {
    b.entry((chunk, s)).or_default()
}

fn open(t: Tile) -> bool {
    !matches!(t, Tile::Solid | Tile::Stack)
}

/// Builds all static geometry of a sector.
pub fn build(def: &LevelDef) -> Vec<Piece> {
    let ceiling = def.meta.ceiling;
    let mut builders: HashMap<(IVec2, Surface), Builder> = HashMap::new();
    for r in 0..def.h {
        for c in 0..def.w {
            let cell = IVec2::new(c, r);
            let tile = def.tile(cell);
            let chunk = IVec2::new(c / CHUNK, r / CHUNK);
            let min = Vec2::new(c as f32 * CELL, r as f32 * CELL);
            let max = min + Vec2::splat(CELL);
            if tile == Tile::Solid {
                continue;
            }
            get(&mut builders, chunk, Surface::Floor).flat(min, max, 0.0, true);
            get(&mut builders, chunk, Surface::Ceiling).flat(min, max, ceiling, false);
            let nb = |dx: i32, dy: i32| def.tile(IVec2::new(c + dx, r + dy));
            match tile {
                Tile::Stack => {
                    let faces = [
                        open(nb(1, 0)),
                        open(nb(-1, 0)),
                        open(nb(0, 1)),
                        open(nb(0, -1)),
                    ];
                    let lo = min
                        + Vec2::new(
                            if faces[1] { INSET } else { 0.0 },
                            if faces[3] { INSET } else { 0.0 },
                        );
                    let hi = max
                        - Vec2::new(
                            if faces[0] { INSET } else { 0.0 },
                            if faces[2] { INSET } else { 0.0 },
                        );
                    get(&mut builders, chunk, Surface::Stack).boxed(lo, hi, ceiling, faces);
                    continue;
                }
                Tile::Rack => {
                    let not_rack = |t: Tile| t != Tile::Rack;
                    let faces = [
                        not_rack(nb(1, 0)),
                        not_rack(nb(-1, 0)),
                        not_rack(nb(0, 1)),
                        not_rack(nb(0, -1)),
                    ];
                    let lo = min
                        + Vec2::new(
                            if faces[1] { INSET } else { 0.0 },
                            if faces[3] { INSET } else { 0.0 },
                        );
                    let hi = max
                        - Vec2::new(
                            if faces[0] { INSET } else { 0.0 },
                            if faces[2] { INSET } else { 0.0 },
                        );
                    get(&mut builders, chunk, Surface::Rack).boxed(lo, hi, RACK_HEIGHT, faces);
                }
                _ => {}
            }
            // Walls where this open cell meets solid rock.
            let wall = get(&mut builders, chunk, Surface::Wall);
            if nb(1, 0) == Tile::Solid {
                wall.wall(
                    Vec2::new(max.x, min.y),
                    Vec2::new(max.x, max.y),
                    0.0,
                    ceiling,
                    -Vec3::X,
                );
            }
            if nb(-1, 0) == Tile::Solid {
                wall.wall(
                    Vec2::new(min.x, max.y),
                    Vec2::new(min.x, min.y),
                    0.0,
                    ceiling,
                    Vec3::X,
                );
            }
            if nb(0, 1) == Tile::Solid {
                wall.wall(
                    Vec2::new(max.x, max.y),
                    Vec2::new(min.x, max.y),
                    0.0,
                    ceiling,
                    -Vec3::Z,
                );
            }
            if nb(0, -1) == Tile::Solid {
                wall.wall(
                    Vec2::new(min.x, min.y),
                    Vec2::new(max.x, min.y),
                    0.0,
                    ceiling,
                    Vec3::Z,
                );
            }
        }
    }
    let mut keys: Vec<_> = builders.keys().copied().collect();
    keys.sort_by_key(|(c, s)| (c.y, c.x, *s as u8));
    keys.into_iter()
        .filter_map(|k| {
            let b = builders.remove(&k)?;
            b.finish().map(|mesh| Piece { surface: k.1, mesh })
        })
        .collect()
}
