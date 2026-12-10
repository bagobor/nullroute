//! The level grid: collision for the kinematic character controller, hitscan rays,
//! line of sight, A* for single stalkers and a shared flow field for swarms.
//!
//! The world plane is X/Z with Y up. Cell `(c, r)` covers
//! `x ∈ [c·CELL, (c+1)·CELL)`, `z ∈ [r·CELL, (r+1)·CELL)`.

use glam::{IVec2, Vec2, Vec3};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Edge length of one grid cell in metres.
pub const CELL: f32 = 2.0;

/// Height used for "full" blockers (walls, closed doors, out of bounds).
pub const FULL: f32 = 1000.0;

/// Anything lower than this does not block walking (e.g. floor decals).
const WALK_BLOCK: f32 = 0.05;

/// A hit returned by [`Grid::raycast`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    /// Distance along the (normalised) ray.
    pub dist: f32,
    /// World-space hit point.
    pub point: Vec3,
    /// Surface normal at the hit.
    pub normal: Vec3,
}

/// Static and dynamic blocker heights per cell.
#[derive(Clone, Debug)]
pub struct Grid {
    /// Width in cells (X).
    pub w: i32,
    /// Depth in cells (Z).
    pub h: i32,
    /// Ceiling height in metres.
    pub ceiling: f32,
    base: Vec<f32>,
    overlay: Vec<f32>,
    safe: Vec<bool>,
}

impl Grid {
    /// Creates an empty (all floor) grid.
    pub fn new(w: i32, h: i32, ceiling: f32) -> Self {
        let n = (w.max(0) * h.max(0)) as usize;
        Self {
            w,
            h,
            ceiling,
            base: vec![0.0; n],
            overlay: vec![0.0; n],
            safe: vec![false; n],
        }
    }

    fn idx(&self, c: IVec2) -> Option<usize> {
        if c.x < 0 || c.y < 0 || c.x >= self.w || c.y >= self.h {
            None
        } else {
            Some((c.y * self.w + c.x) as usize)
        }
    }

    /// True if the cell lies inside the grid.
    pub fn in_bounds(&self, c: IVec2) -> bool {
        self.idx(c).is_some()
    }

    /// Sets the static blocker height of a cell (0 = open floor).
    pub fn set_base(&mut self, c: IVec2, height: f32) {
        if let Some(i) = self.idx(c) {
            self.base[i] = height;
        }
    }

    /// Marks a cell as safe-room floor: enemies never step into it.
    pub fn set_safe(&mut self, c: IVec2, safe: bool) {
        if let Some(i) = self.idx(c) {
            self.safe[i] = safe;
        }
    }

    /// True if the cell is safe-room floor (false outside the grid).
    pub fn is_safe(&self, c: IVec2) -> bool {
        self.idx(c).is_some_and(|i| self.safe[i])
    }

    /// Sets the dynamic blocker height of a cell (doors, barriers). 0 clears it.
    pub fn set_overlay(&mut self, c: IVec2, height: f32) {
        if let Some(i) = self.idx(c) {
            self.overlay[i] = height;
        }
    }

    /// Effective blocker height of a cell. Out-of-bounds cells are full walls.
    pub fn height(&self, c: IVec2) -> f32 {
        match self.idx(c) {
            Some(i) => self.base[i].max(self.overlay[i]),
            None => FULL,
        }
    }

    /// True if walkers cannot enter the cell.
    pub fn blocks_move(&self, c: IVec2) -> bool {
        self.height(c) > WALK_BLOCK
    }

    /// The cell containing a ground-plane point.
    pub fn cell_of(p: Vec2) -> IVec2 {
        IVec2::new((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
    }

    /// Ground-plane centre of a cell.
    pub fn center(c: IVec2) -> Vec2 {
        Vec2::new((c.x as f32 + 0.5) * CELL, (c.y as f32 + 0.5) * CELL)
    }

    /// Moves a circle of `radius` by `delta`, sliding along blocked cells.
    ///
    /// The motion is sub-stepped so fast movement (dashes) cannot tunnel through walls.
    pub fn move_circle(&self, pos: Vec2, delta: Vec2, radius: f32) -> Vec2 {
        let len = delta.length();
        let steps = ((len / (radius * 0.5).max(0.05)).ceil() as i32).clamp(1, 32);
        let step = delta / steps as f32;
        let mut p = pos;
        for _ in 0..steps {
            p += step;
            p = self.resolve_circle(p, radius);
        }
        p
    }

    /// Pushes a circle out of every blocked cell it overlaps.
    pub fn resolve_circle(&self, mut p: Vec2, radius: f32) -> Vec2 {
        for _ in 0..3 {
            let mut moved = false;
            let lo = Self::cell_of(p - Vec2::splat(radius));
            let hi = Self::cell_of(p + Vec2::splat(radius));
            for r in lo.y..=hi.y {
                for c in lo.x..=hi.x {
                    let cell = IVec2::new(c, r);
                    if !self.blocks_move(cell) {
                        continue;
                    }
                    let min = Vec2::new(c as f32 * CELL, r as f32 * CELL);
                    let max = min + Vec2::splat(CELL);
                    let closest = p.clamp(min, max);
                    let d = p - closest;
                    let dist = d.length();
                    if dist < radius {
                        if dist > 1e-5 {
                            p += d / dist * (radius - dist);
                        } else {
                            // Centre inside the box: leave along the shallowest axis.
                            let pens = [
                                (p.x - min.x, Vec2::new(-1.0, 0.0)),
                                (max.x - p.x, Vec2::new(1.0, 0.0)),
                                (p.y - min.y, Vec2::new(0.0, -1.0)),
                                (max.y - p.y, Vec2::new(0.0, 1.0)),
                            ];
                            let (pen, dir) = pens
                                .iter()
                                .copied()
                                .min_by(|a, b| a.0.total_cmp(&b.0))
                                .unwrap_or((0.0, Vec2::ZERO));
                            p += dir * (pen + radius);
                        }
                        moved = true;
                    }
                }
            }
            if !moved {
                break;
            }
        }
        p
    }

    /// Casts a ray against blockers, the floor (y = 0) and the ceiling.
    ///
    /// `dir` must be normalised. Returns the first hit within `max`.
    pub fn raycast(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<RayHit> {
        // Floor and ceiling.
        let mut best: Option<RayHit> = None;
        if dir.y < -1e-6 {
            let t = -origin.y / dir.y;
            if t >= 0.0 && t <= max {
                best = Some(RayHit {
                    dist: t,
                    point: origin + dir * t,
                    normal: Vec3::Y,
                });
            }
        } else if dir.y > 1e-6 {
            let t = (self.ceiling - origin.y) / dir.y;
            if t >= 0.0 && t <= max {
                best = Some(RayHit {
                    dist: t,
                    point: origin + dir * t,
                    normal: -Vec3::Y,
                });
            }
        }
        let limit = best.map_or(max, |h| h.dist);

        let flat = Vec2::new(dir.x, dir.z);
        let mut cell = Self::cell_of(Vec2::new(origin.x, origin.z));
        if flat.length_squared() < 1e-12 {
            return best;
        }
        let step = IVec2::new(
            if dir.x > 0.0 { 1 } else { -1 },
            if dir.z > 0.0 { 1 } else { -1 },
        );
        let next_boundary = |pos: f32, c: i32, s: i32| -> f32 {
            if s > 0 {
                (c + 1) as f32 * CELL - pos
            } else {
                pos - c as f32 * CELL
            }
        };
        let t_delta_x = if dir.x.abs() > 1e-9 {
            CELL / dir.x.abs()
        } else {
            f32::INFINITY
        };
        let t_delta_z = if dir.z.abs() > 1e-9 {
            CELL / dir.z.abs()
        } else {
            f32::INFINITY
        };
        let mut t_max_x = if dir.x.abs() > 1e-9 {
            next_boundary(origin.x, cell.x, step.x) / dir.x.abs()
        } else {
            f32::INFINITY
        };
        let mut t_max_z = if dir.z.abs() > 1e-9 {
            next_boundary(origin.z, cell.y, step.y) / dir.z.abs()
        } else {
            f32::INFINITY
        };
        let mut t_enter = 0.0_f32;
        let mut normal = -dir;
        for _ in 0..4096 {
            let t_exit = t_max_x.min(t_max_z);
            let h = self.height(cell);
            if h > 0.0 && t_enter > 0.0 {
                let y_in = origin.y + dir.y * t_enter;
                let y_out = origin.y + dir.y * t_exit.min(limit);
                if y_in < h {
                    return Some(RayHit {
                        dist: t_enter,
                        point: origin + dir * t_enter,
                        normal,
                    });
                } else if y_out < h && dir.y < 0.0 {
                    let t = (h - origin.y) / dir.y;
                    return Some(RayHit {
                        dist: t,
                        point: origin + dir * t,
                        normal: Vec3::Y,
                    });
                }
            }
            if t_exit > limit {
                break;
            }
            if t_max_x < t_max_z {
                t_enter = t_max_x;
                t_max_x += t_delta_x;
                cell.x += step.x;
                normal = Vec3::new(-step.x as f32, 0.0, 0.0);
            } else {
                t_enter = t_max_z;
                t_max_z += t_delta_z;
                cell.y += step.y;
                normal = Vec3::new(0.0, 0.0, -step.y as f32);
            }
        }
        best
    }

    /// True if nothing blocks the straight segment from `a` to `b`.
    pub fn line_of_sight(&self, a: Vec3, b: Vec3) -> bool {
        let d = b - a;
        let len = d.length();
        if len < 1e-4 {
            return true;
        }
        match self.raycast(a, d / len, len) {
            Some(hit) => hit.dist >= len - 0.05,
            None => true,
        }
    }

    fn neighbours(&self, c: IVec2) -> impl Iterator<Item = (IVec2, u32)> + '_ {
        const DIRS: [(i32, i32, u32); 8] = [
            (1, 0, 10),
            (-1, 0, 10),
            (0, 1, 10),
            (0, -1, 10),
            (1, 1, 14),
            (1, -1, 14),
            (-1, 1, 14),
            (-1, -1, 14),
        ];
        DIRS.iter().filter_map(move |&(dx, dy, cost)| {
            let n = IVec2::new(c.x + dx, c.y + dy);
            if self.blocks_move(n) {
                return None;
            }
            if dx != 0 && dy != 0 {
                // No corner cutting.
                if self.blocks_move(IVec2::new(c.x + dx, c.y))
                    || self.blocks_move(IVec2::new(c.x, c.y + dy))
                {
                    return None;
                }
            }
            Some((n, cost))
        })
    }

    /// A* path from `start` to `goal` (both cells). The returned path excludes `start`
    /// and ends at `goal`. Gives up after `max_nodes` expansions.
    pub fn astar(&self, start: IVec2, goal: IVec2, max_nodes: usize) -> Option<Vec<IVec2>> {
        if self.blocks_move(goal) || !self.in_bounds(start) {
            return None;
        }
        if start == goal {
            return Some(Vec::new());
        }
        let n = (self.w * self.h) as usize;
        let mut g = vec![u32::MAX; n];
        let mut came = vec![u32::MAX; n];
        let mut open = BinaryHeap::new();
        let h = |c: IVec2| -> u32 {
            let d = (c - goal).abs();
            let (a, b) = (d.x.max(d.y) as u32, d.x.min(d.y) as u32);
            10 * (a - b) + 14 * b
        };
        let si = self.idx(start)?;
        g[si] = 0;
        open.push(Reverse((h(start), 0u32, start.x, start.y)));
        let mut expanded = 0;
        while let Some(Reverse((_, cost, x, y))) = open.pop() {
            let c = IVec2::new(x, y);
            let ci = self.idx(c)?;
            if cost > g[ci] {
                continue;
            }
            if c == goal {
                let mut path = vec![c];
                let mut cur = ci;
                while came[cur] != u32::MAX && came[cur] as usize != si {
                    cur = came[cur] as usize;
                    path.push(IVec2::new(cur as i32 % self.w, cur as i32 / self.w));
                }
                path.reverse();
                return Some(path);
            }
            expanded += 1;
            if expanded > max_nodes {
                return None;
            }
            for (nb, step) in self.neighbours(c) {
                let Some(ni) = self.idx(nb) else { continue };
                let ng = cost + step;
                if ng < g[ni] {
                    g[ni] = ng;
                    came[ni] = ci as u32;
                    open.push(Reverse((ng + h(nb), ng, nb.x, nb.y)));
                }
            }
        }
        None
    }
}

/// A Dijkstra distance field toward one goal cell, shared by every swarm member.
#[derive(Clone, Debug)]
pub struct FlowField {
    /// Goal cell the field flows toward.
    pub goal: IVec2,
    w: i32,
    h: i32,
    dist: Vec<u32>,
}

impl FlowField {
    /// Builds the field over walkable cells, expanding at most `max_cost`
    /// (10 per orthogonal cell) from the goal.
    pub fn build(grid: &Grid, goal: IVec2, max_cost: u32) -> Self {
        let n = (grid.w * grid.h) as usize;
        let mut dist = vec![u32::MAX; n];
        let mut heap = BinaryHeap::new();
        if let Some(gi) = grid.idx(goal) {
            dist[gi] = 0;
            heap.push(Reverse((0u32, goal.x, goal.y)));
        }
        while let Some(Reverse((d, x, y))) = heap.pop() {
            let c = IVec2::new(x, y);
            let Some(ci) = grid.idx(c) else { continue };
            if d > dist[ci] || d > max_cost {
                continue;
            }
            for (nb, step) in grid.neighbours(c) {
                let Some(ni) = grid.idx(nb) else { continue };
                let nd = d + step;
                if nd < dist[ni] {
                    dist[ni] = nd;
                    heap.push(Reverse((nd, nb.x, nb.y)));
                }
            }
        }
        Self {
            goal,
            w: grid.w,
            h: grid.h,
            dist,
        }
    }

    /// Cost-to-goal of a cell, or `None` if unreachable within the field.
    pub fn distance(&self, c: IVec2) -> Option<u32> {
        if c.x < 0 || c.y < 0 || c.x >= self.w || c.y >= self.h {
            return None;
        }
        let d = self.dist[(c.y * self.w + c.x) as usize];
        (d != u32::MAX).then_some(d)
    }

    /// The neighbouring cell one step closer to the goal, if any.
    pub fn next_cell(&self, c: IVec2) -> Option<IVec2> {
        let here = self.distance(c)?;
        let mut best = (here, c);
        for dy in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let n = IVec2::new(c.x + dx, c.y + dy);
                if dx != 0 && dy != 0 {
                    // Respect the no-corner-cutting rule used to build the field.
                    if self.distance(IVec2::new(c.x + dx, c.y)).is_none()
                        || self.distance(IVec2::new(c.x, c.y + dy)).is_none()
                    {
                        continue;
                    }
                }
                if let Some(d) = self.distance(n)
                    && d < best.0
                {
                    best = (d, n);
                }
            }
        }
        (best.1 != c).then_some(best.1)
    }
}
