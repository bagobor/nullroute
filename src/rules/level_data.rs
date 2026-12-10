//! Hand-authored sector layouts: an ASCII map plus RON metadata, parsed into plain data.
//!
//! Legend (one character per 2 m cell):
//!
//! | char | meaning |
//! |------|---------|
//! | `#` ` ` | wall / solid rock of the address space |
//! | `.` | floor |
//! | `=` | low sorting rack (blocks walking, you can see and shoot over it) |
//! | `H` | tall server stack (full height) |
//! | `P` | player start |
//! | `D` | door (opens on approach) |
//! | `G` | sector gate (opens when every breach is sealed) |
//! | `X` | exit to the next sector |
//! | `B` | breach (metadata in `breaches`, in reading order) |
//! | `v` | vent (worms crawl out during waves and ambushes) |
//! | `w` `t` `T` `r` `k` `b` | worm, trojan-as-cache, trojan-as-terminal, ransomware, rootkit, logic bomb |
//! | `+` `c` | repair cache, cycles cache |
//! | `l` | log fragment (text in `logs`, in reading order) |
//! | `2` `3` `4` | weapon pickup: FRAG, CHECKSUM, QUARANTINE |
//! | `q` `u` `y` | auth token; opens locked door `Q` `U` `Y` |
//! | `S` | safe-room floor |
//! | `!` | ambush trigger (connected groups, metadata in `ambushes`) |
//! | `e` | real terminal (decor; trojans imitate these) |
//! | `Z` | boss spawn |

use super::combat::WeaponSlot;
use super::grid::{FULL, Grid};
use super::spawn::EnemyKind;
use glam::IVec2;
use serde::Deserialize;
use std::collections::{HashSet, VecDeque};

/// Height of a low sorting rack (m).
pub const RACK_HEIGHT: f32 = 1.1;

/// Breach metadata.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct BreachDef {
    /// Seconds the patch takes to compile.
    pub compile_secs: f32,
    /// Extra spawns during the compile: (fraction of compile, kind).
    #[serde(default)]
    pub elites: Vec<(f32, EnemyKind)>,
}

/// A log fragment.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct LogDef {
    /// Header line.
    pub title: String,
    /// Body text.
    pub body: String,
}

/// An ambush fired by stepping on a `!` group.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AmbushDef {
    /// Worms that pour from the nearest vents.
    #[serde(default)]
    pub worms: u32,
    /// Extra enemies placed behind the player, out of sight.
    #[serde(default)]
    pub extra: Vec<EnemyKind>,
}

/// A named camera position for debug captures.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ViewpointDef {
    /// Name used by `--viewpoint`.
    pub name: String,
    /// Cell coordinates (fractional allowed): (column, row).
    pub at: (f32, f32),
    /// Yaw in degrees (0 = looking toward -Z / up the map, 90 = toward -X).
    pub yaw: f32,
    /// Pitch in degrees.
    #[serde(default)]
    pub pitch: f32,
}

/// Synth parameters for the sector's ambient drone.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DroneDef {
    /// Fundamental frequency (Hz).
    pub base_hz: f32,
    /// Brightness 0..1 (filter opening).
    pub color: f32,
}

/// Everything in a sector file except the map itself.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SectorFile {
    /// Title shown on entry.
    pub name: String,
    /// One-line subtitle.
    pub subtitle: String,
    /// Accent colour (linear RGB 0..1).
    pub accent: (f32, f32, f32),
    /// Ceiling height (m).
    pub ceiling: f32,
    /// Fog density (exponential).
    pub fog_density: f32,
    /// Ambient drone.
    pub drone: DroneDef,
    /// Breaches in reading order.
    #[serde(default)]
    pub breaches: Vec<BreachDef>,
    /// Log fragments in reading order.
    #[serde(default)]
    pub logs: Vec<LogDef>,
    /// Ambushes in reading order of their trigger groups.
    #[serde(default)]
    pub ambushes: Vec<AmbushDef>,
    /// Debug viewpoints.
    #[serde(default)]
    pub viewpoints: Vec<ViewpointDef>,
    /// The ASCII map, one string per row (row 0 is the top, toward -Z).
    pub map: Vec<String>,
}

/// Static tile classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    /// Solid rock / wall.
    Solid,
    /// Walkable floor.
    Floor,
    /// Low rack.
    Rack,
    /// Tall stack.
    Stack,
    /// Automatic door.
    Door,
    /// Sector gate.
    Gate,
    /// Door that needs auth token `n` (0..3).
    Locked(u8),
}

/// Floor attributes that can be combined with markers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FloorFlags {
    /// Safe-room floor.
    pub safe: bool,
    /// Ambush trigger group, if any.
    pub ambush: Option<u8>,
}

/// Things placed on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    /// Player start.
    PlayerStart,
    /// Breach `n`.
    Breach(usize),
    /// Worm vent.
    Vent,
    /// Enemy; `true` for a trojan disguised as a terminal.
    Enemy(EnemyKind, bool),
    /// Repair cache.
    RepairCache,
    /// Cycles cache.
    CyclesCache,
    /// Log fragment `n`.
    Log(usize),
    /// Weapon pickup.
    Weapon(WeaponSlot),
    /// Auth token `n`.
    Key(u8),
    /// Exit to the next sector.
    Exit,
    /// Real terminal (decor).
    Terminal,
    /// Boss spawn.
    BossSpawn,
}

/// A marker in a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marker {
    /// What it is.
    pub kind: MarkerKind,
    /// Where (column, row).
    pub cell: IVec2,
}

/// A parsed sector.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelDef {
    /// Metadata.
    pub meta: SectorFile,
    /// Width in cells.
    pub w: i32,
    /// Depth in cells.
    pub h: i32,
    /// Tiles, row-major.
    pub tiles: Vec<Tile>,
    /// Floor flags, row-major.
    pub flags: Vec<FloorFlags>,
    /// Placed things.
    pub markers: Vec<Marker>,
}

/// A parse or validation problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LevelError(pub String);

impl std::fmt::Display for LevelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl LevelDef {
    /// Parses a sector file (RON).
    pub fn parse(text: &str) -> Result<Self, LevelError> {
        let meta: SectorFile =
            ron::from_str(text).map_err(|e| LevelError(format!("sector RON: {e}")))?;
        let h = meta.map.len() as i32;
        let w = meta
            .map
            .iter()
            .map(|r| r.chars().count())
            .max()
            .unwrap_or(0) as i32;
        let mut tiles = vec![Tile::Solid; (w * h) as usize];
        let mut flags = vec![FloorFlags::default(); (w * h) as usize];
        let mut markers = Vec::new();
        let mut breach_n = 0;
        let mut log_n = 0;
        let mut ambush_cells = Vec::new();
        for (r, row) in meta.map.iter().enumerate() {
            for (c, ch) in row.chars().enumerate() {
                let cell = IVec2::new(c as i32, r as i32);
                let i = r * w as usize + c;
                let mut mark = |kind| markers.push(Marker { kind, cell });
                tiles[i] = match ch {
                    '#' | ' ' => Tile::Solid,
                    '=' => Tile::Rack,
                    'H' => Tile::Stack,
                    'D' => Tile::Door,
                    'G' => Tile::Gate,
                    'Q' => Tile::Locked(0),
                    'U' => Tile::Locked(1),
                    'Y' => Tile::Locked(2),
                    _ => Tile::Floor,
                };
                match ch {
                    '.' | '#' | ' ' | '=' | 'H' | 'D' | 'G' | 'Q' | 'U' | 'Y' => {}
                    'P' => mark(MarkerKind::PlayerStart),
                    'B' => {
                        mark(MarkerKind::Breach(breach_n));
                        breach_n += 1;
                    }
                    'v' => mark(MarkerKind::Vent),
                    'w' => mark(MarkerKind::Enemy(EnemyKind::Worm, false)),
                    't' => mark(MarkerKind::Enemy(EnemyKind::Trojan, false)),
                    'T' => mark(MarkerKind::Enemy(EnemyKind::Trojan, true)),
                    'r' => mark(MarkerKind::Enemy(EnemyKind::Ransomware, false)),
                    'k' => mark(MarkerKind::Enemy(EnemyKind::Rootkit, false)),
                    'b' => mark(MarkerKind::Enemy(EnemyKind::LogicBomb, false)),
                    '+' => mark(MarkerKind::RepairCache),
                    'c' => mark(MarkerKind::CyclesCache),
                    'l' => {
                        mark(MarkerKind::Log(log_n));
                        log_n += 1;
                    }
                    '2' => mark(MarkerKind::Weapon(WeaponSlot::Frag)),
                    '3' => mark(MarkerKind::Weapon(WeaponSlot::Checksum)),
                    '4' => mark(MarkerKind::Weapon(WeaponSlot::Quarantine)),
                    'q' => mark(MarkerKind::Key(0)),
                    'u' => mark(MarkerKind::Key(1)),
                    'y' => mark(MarkerKind::Key(2)),
                    'X' => mark(MarkerKind::Exit),
                    'e' => mark(MarkerKind::Terminal),
                    'Z' => mark(MarkerKind::BossSpawn),
                    'S' => flags[i].safe = true,
                    '!' => ambush_cells.push(cell),
                    other => {
                        return Err(LevelError(format!(
                            "unknown map character {other:?} at column {c}, row {r}"
                        )));
                    }
                }
            }
        }
        // Group ambush cells (4-connected) in reading order.
        let set: HashSet<IVec2> = ambush_cells.iter().copied().collect();
        let mut seen = HashSet::new();
        let mut group = 0u8;
        for &start in &ambush_cells {
            if !seen.insert(start) {
                continue;
            }
            let mut q = VecDeque::from([start]);
            while let Some(c) = q.pop_front() {
                flags[(c.y * w + c.x) as usize].ambush = Some(group);
                for d in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                    let n = c + d;
                    if set.contains(&n) && seen.insert(n) {
                        q.push_back(n);
                    }
                }
            }
            group += 1;
        }
        let def = Self {
            meta,
            w,
            h,
            tiles,
            flags,
            markers,
        };
        def.check_counts(breach_n, log_n, group as usize)?;
        Ok(def)
    }

    fn check_counts(
        &self,
        breaches: usize,
        logs: usize,
        ambushes: usize,
    ) -> Result<(), LevelError> {
        let starts = self
            .markers
            .iter()
            .filter(|m| m.kind == MarkerKind::PlayerStart)
            .count();
        if starts != 1 {
            return Err(LevelError(format!(
                "{}: expected one P, found {starts}",
                self.meta.name
            )));
        }
        if breaches != self.meta.breaches.len() {
            return Err(LevelError(format!(
                "{}: map has {breaches} breaches, metadata has {}",
                self.meta.name,
                self.meta.breaches.len()
            )));
        }
        if logs != self.meta.logs.len() {
            return Err(LevelError(format!(
                "{}: map has {logs} logs, metadata has {}",
                self.meta.name,
                self.meta.logs.len()
            )));
        }
        if ambushes != self.meta.ambushes.len() {
            return Err(LevelError(format!(
                "{}: map has {ambushes} ambush groups, metadata has {}",
                self.meta.name,
                self.meta.ambushes.len()
            )));
        }
        Ok(())
    }

    /// Tile at a cell (solid outside the map).
    pub fn tile(&self, c: IVec2) -> Tile {
        if c.x < 0 || c.y < 0 || c.x >= self.w || c.y >= self.h {
            Tile::Solid
        } else {
            self.tiles[(c.y * self.w + c.x) as usize]
        }
    }

    /// Floor flags at a cell.
    pub fn flags(&self, c: IVec2) -> FloorFlags {
        if c.x < 0 || c.y < 0 || c.x >= self.w || c.y >= self.h {
            FloorFlags::default()
        } else {
            self.flags[(c.y * self.w + c.x) as usize]
        }
    }

    /// The player start cell.
    pub fn player_start(&self) -> IVec2 {
        self.markers
            .iter()
            .find(|m| m.kind == MarkerKind::PlayerStart)
            .map_or(IVec2::ONE, |m| m.cell)
    }

    /// Cells of all markers of a kind.
    pub fn cells_of(&self, kind: MarkerKind) -> Vec<IVec2> {
        self.markers
            .iter()
            .filter(|m| m.kind == kind)
            .map(|m| m.cell)
            .collect()
    }

    /// The static collision grid (doors and gates start open in the grid; the door
    /// system closes them through the overlay).
    pub fn build_grid(&self) -> Grid {
        let mut g = Grid::new(self.w, self.h, self.meta.ceiling);
        for r in 0..self.h {
            for c in 0..self.w {
                let cell = IVec2::new(c, r);
                let height = match self.tile(cell) {
                    Tile::Solid | Tile::Stack => FULL,
                    Tile::Rack => RACK_HEIGHT,
                    Tile::Floor | Tile::Door | Tile::Gate | Tile::Locked(_) => 0.0,
                };
                g.set_base(cell, height);
                g.set_safe(cell, self.flags(cell).safe);
            }
        }
        g
    }

    /// Cells reachable from the start, given which tokens are held and whether the gate
    /// is open. Doors always open; locked doors open with their token.
    pub fn reachable(&self, keys: &[bool; 3], gate_open: bool) -> HashSet<IVec2> {
        let mut seen = HashSet::new();
        let start = self.player_start();
        let mut q = VecDeque::from([start]);
        seen.insert(start);
        while let Some(c) = q.pop_front() {
            for d in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let n = c + d;
                let pass = match self.tile(n) {
                    Tile::Floor | Tile::Door => true,
                    Tile::Gate => gate_open,
                    Tile::Locked(k) => keys[k as usize],
                    Tile::Solid | Tile::Rack | Tile::Stack => false,
                };
                if pass && seen.insert(n) {
                    q.push_back(n);
                }
            }
        }
        seen
    }

    /// Checks the layout cannot soft-lock: every token is reachable before the door it
    /// opens, every breach is reachable without the gate, and the exit (or boss) is
    /// reachable once the gate opens. Returns every problem found.
    pub fn validate_flow(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut keys = [false; 3];
        loop {
            let reach = self.reachable(&keys, false);
            let mut changed = false;
            for m in &self.markers {
                if let MarkerKind::Key(k) = m.kind
                    && !keys[k as usize]
                    && reach.contains(&m.cell)
                {
                    keys[k as usize] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let before_gate = self.reachable(&keys, false);
        let after_gate = self.reachable(&keys, true);
        for m in &self.markers {
            let ok = match m.kind {
                MarkerKind::Exit | MarkerKind::BossSpawn => after_gate.contains(&m.cell),
                MarkerKind::Breach(_) | MarkerKind::Key(_) | MarkerKind::Weapon(_) => {
                    before_gate.contains(&m.cell)
                }
                _ => true,
            };
            if !ok {
                problems.push(format!(
                    "{}: {:?} at {:?} is unreachable",
                    self.meta.name, m.kind, m.cell
                ));
            }
        }
        for r in 0..self.h {
            for c in 0..self.w {
                if let Tile::Locked(k) = self.tile(IVec2::new(c, r))
                    && !keys[k as usize]
                {
                    problems.push(format!(
                        "{}: locked door {k} at ({c},{r}) has no reachable token",
                        self.meta.name
                    ));
                }
            }
        }
        problems
    }
}
