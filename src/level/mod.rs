//! Sectors: loading hand-authored layouts, building their geometry, doors, the exit and
//! the run's checkpoint. Enemies, breaches and pickups are requested through messages
//! so their own plugins own them.

pub mod geometry;
pub mod props;
pub mod surface;

use crate::common::{LevelGrid, PlaySfx, SectorScoped, Sfx, SpawnEnemy, SpawnOrigin, Vitals};
use crate::config::Tune;
use crate::rules::grid::{CELL, FULL, Grid};
use crate::rules::level_data::{LevelDef, MarkerKind, Tile};
use crate::rules::pickups::PickupKind;
use crate::rules::progress::{self, Checkpoint};
use crate::state::{AppState, InRun, SimSet};
use bevy::prelude::*;
use geometry::Surface;
use surface::{SurfaceMaterial, SurfaceMaterials};

/// The sector files, compiled into the binary.
pub const SECTOR_SOURCES: [&str; progress::SECTOR_COUNT] = [
    include_str!("../../assets/levels/mail.ron"),
    include_str!("../../assets/levels/database.ron"),
    include_str!("../../assets/levels/auth.ron"),
    include_str!("../../assets/levels/arena.ron"),
];

/// All parsed sectors.
#[derive(Resource, Debug, Clone)]
pub struct Sectors(pub Vec<LevelDef>);

impl Sectors {
    /// Parses every sector file; panics with the file's problem if one is invalid
    /// (the test suite guarantees they are not).
    pub fn load() -> Self {
        Self(
            SECTOR_SOURCES
                .iter()
                .map(|s| LevelDef::parse(s).unwrap_or_else(|e| panic!("invalid sector: {e}")))
                .collect(),
        )
    }
}

/// The run in progress.
#[derive(Resource, Debug, Clone)]
pub struct Run {
    /// Restart point (start of the current sector).
    pub checkpoint: Checkpoint,
    /// Sector being played.
    pub sector: usize,
    /// Auth tokens held in this sector.
    pub keys: [bool; 3],
    /// Breaches in this sector.
    pub breaches_total: usize,
    /// Breaches sealed so far.
    pub breaches_sealed: usize,
    /// The boss is dead.
    pub boss_defeated: bool,
    /// Seconds played (for the victory screen).
    pub elapsed: f32,
    /// Deaths so far.
    pub deaths: u32,
    /// Log fragments read this run: (sector, index).
    pub logs_read: Vec<(usize, usize)>,
}

impl Run {
    /// A fresh run starting in `sector`.
    pub fn fresh(t: &Tune, sector: usize) -> Self {
        let mut checkpoint = Checkpoint::fresh(t);
        checkpoint.sector = sector;
        if sector > 0 {
            checkpoint.weapons = [true, true, sector >= 2, sector >= 3];
        }
        Self {
            checkpoint,
            sector,
            keys: [false; 3],
            breaches_total: 0,
            breaches_sealed: 0,
            boss_defeated: false,
            elapsed: 0.0,
            deaths: 0,
            logs_read: Vec::new(),
        }
    }

    /// True when the sector gate may open.
    pub fn gate_open(&self) -> bool {
        progress::gate_open(self.breaches_sealed, self.breaches_total)
    }
}

/// The sector currently built.
#[derive(Resource, Debug, Clone)]
pub struct CurrentSector {
    /// Index into [`Sectors`].
    pub index: usize,
    /// Its definition.
    pub def: LevelDef,
}

impl CurrentSector {
    /// Accent colour as linear RGB.
    pub fn accent(&self) -> LinearRgba {
        let (r, g, b) = self.def.meta.accent;
        LinearRgba::rgb(r, g, b)
    }
}

/// A sector was built; the player should be placed and restored.
#[derive(Message, Debug, Clone)]
pub struct EnterSector {
    /// Sector index.
    pub index: usize,
    /// Feet position.
    pub start: Vec3,
    /// Initial yaw (radians).
    pub yaw: f32,
    /// State to restore.
    pub checkpoint: Checkpoint,
}

/// Ask for a sector change (exit reached).
#[derive(Message, Debug, Clone, Copy)]
pub struct RequestSector(pub usize);

/// Rebuild the current sector from its checkpoint (pause menu: restart sector).
#[derive(Message, Debug, Clone, Copy)]
pub struct RestartSector;

/// A breach marker for the breach plugin to instantiate.
#[derive(Message, Debug, Clone)]
pub struct SpawnBreach {
    /// Index in the sector's breach list.
    pub index: usize,
    /// Floor position of the breach centre.
    pub pos: Vec3,
    /// Compile time and elites.
    pub def: crate::rules::level_data::BreachDef,
}

/// A pickup for the pickups plugin to instantiate.
#[derive(Message, Debug, Clone, Copy)]
pub struct SpawnPickup {
    /// What it is.
    pub kind: crate::rules::pickups::PickupKind,
    /// Floor position.
    pub pos: Vec3,
}

/// A readable log terminal (the props build its look; this is its text slot).
#[derive(Message, Debug, Clone, Copy)]
pub struct SpawnLog {
    /// Index in the sector's `logs`.
    pub index: usize,
    /// Floor position.
    pub pos: Vec3,
}

/// The zero-day's spawn point, for the boss plugin.
#[derive(Message, Debug, Clone, Copy)]
pub struct SpawnBoss {
    /// Floor position (the arena centre).
    pub pos: Vec3,
}

/// Everything a sector build announces to other plugins.
#[derive(bevy::ecs::system::SystemParam)]
pub struct SectorOut<'w> {
    enemies: MessageWriter<'w, SpawnEnemy>,
    breaches: MessageWriter<'w, SpawnBreach>,
    pickups: MessageWriter<'w, SpawnPickup>,
    logs: MessageWriter<'w, SpawnLog>,
    boss: MessageWriter<'w, SpawnBoss>,
    enter: MessageWriter<'w, EnterSector>,
}

/// Door behaviour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorKind {
    /// Opens on approach.
    Auto,
    /// Opens on approach once the sector is clean.
    Gate,
    /// Needs auth token `n`.
    Locked(u8),
}

/// A sliding door in one cell.
#[derive(Component, Debug, Clone)]
pub struct Door {
    /// Cell.
    pub cell: IVec2,
    /// Behaviour.
    pub kind: DoorKind,
    /// 0 = shut, 1 = open.
    pub open: f32,
    /// Held shut by ransomware.
    pub ransom_locks: u32,
}

impl Door {
    /// True if the door would open for the player now.
    pub fn unlocked(&self, run: &Run) -> bool {
        if self.ransom_locks > 0 {
            return false;
        }
        match self.kind {
            DoorKind::Auto => true,
            DoorKind::Gate => run.gate_open(),
            DoorKind::Locked(k) => run.keys[k as usize],
        }
    }
}

/// The visible panel of a door (moves up as it opens).
#[derive(Component, Debug, Clone, Copy)]
struct DoorPanel;

/// The exit trigger cell.
#[derive(Component, Debug, Clone, Copy)]
struct ExitCell(IVec2);

/// Builds a sector: geometry, doors, markers. Assumes the previous one was despawned.
#[allow(clippy::too_many_arguments)]
fn build_sector(
    index: usize,
    commands: &mut Commands,
    sectors: &Sectors,
    meshes: &mut Assets<Mesh>,
    surfaces: &mut SurfaceMaterials,
    materials: &mut Assets<SurfaceMaterial>,
    std_materials: &mut Assets<StandardMaterial>,
    run: &mut Run,
    tune: &Tune,
    out: &mut SectorOut,
) {
    let index = index.min(sectors.0.len() - 1);
    let def = sectors.0[index].clone();
    info!("building sector {index}: {}", def.meta.name);
    let current = CurrentSector { index, def };
    let accent = current.accent();
    surfaces.rebuild(materials, accent, current.def.meta.ceiling);

    for piece in geometry::build(&current.def) {
        let material = surfaces.get(piece.surface);
        let mut e = commands.spawn((
            Mesh3d(meshes.add(piece.mesh)),
            MeshMaterial3d(material),
            Transform::IDENTITY,
            SectorScoped,
            DespawnOnExit(InRun),
        ));
        if matches!(piece.surface, Surface::Floor | Surface::Ceiling) {
            e.insert(bevy::light::NotShadowCaster);
        }
    }

    let mut grid: Grid = current.def.build_grid();
    let door_mesh_x = meshes.add(Cuboid::new(CELL, current.def.meta.ceiling, 0.3));
    let door_mesh_z = meshes.add(Cuboid::new(0.3, current.def.meta.ceiling, CELL));
    let ceiling = current.def.meta.ceiling;
    let door_mat = surfaces.get(Surface::Stack);
    let seam_x = meshes.add(Cuboid::new(CELL * 0.9, 0.06, 0.34));
    let seam_z = meshes.add(Cuboid::new(0.34, 0.06, CELL * 0.9));
    for r in 0..current.def.h {
        for c in 0..current.def.w {
            let cell = IVec2::new(c, r);
            let kind = match current.def.tile(cell) {
                Tile::Door => DoorKind::Auto,
                Tile::Gate => DoorKind::Gate,
                Tile::Locked(k) => DoorKind::Locked(k),
                _ => continue,
            };
            grid.set_overlay(cell, FULL);
            // Walls to the left and right mean the door spans X.
            let spans_x = current.def.tile(cell + IVec2::X) == Tile::Solid
                || current.def.tile(cell - IVec2::X) == Tile::Solid;
            let centre = Grid::center(cell);
            let trim = props::door_trim_material(std_materials, kind, accent);
            commands
                .spawn((
                    Door {
                        cell,
                        kind,
                        open: 0.0,
                        ransom_locks: 0,
                    },
                    Transform::from_xyz(centre.x, 0.0, centre.y),
                    Visibility::default(),
                    SectorScoped,
                    DespawnOnExit(InRun),
                ))
                .with_children(|p| {
                    p.spawn((
                        DoorPanel,
                        Mesh3d(if spans_x {
                            door_mesh_x.clone()
                        } else {
                            door_mesh_z.clone()
                        }),
                        MeshMaterial3d(door_mat.clone()),
                        Transform::from_xyz(0.0, ceiling * 0.5, 0.0),
                    ))
                    .with_children(|panel| {
                        // Emissive seam across the middle of the door: its colour is the lock state.
                        panel.spawn((
                            props::DoorSeam,
                            Mesh3d(if spans_x {
                                seam_x.clone()
                            } else {
                                seam_z.clone()
                            }),
                            MeshMaterial3d(trim.clone()),
                            Transform::from_xyz(0.0, -ceiling * 0.5 + 1.25, 0.0),
                        ));
                    });
                });
        }
    }

    // Markers.
    let start = current.def.player_start();
    for m in &current.def.markers {
        let p2 = Grid::center(m.cell);
        let pos = Vec3::new(p2.x, 0.0, p2.y);
        match m.kind {
            MarkerKind::Enemy(kind, as_terminal) => {
                out.enemies.write(SpawnEnemy {
                    kind,
                    pos,
                    as_terminal,
                    origin: SpawnOrigin::Placed,
                });
            }
            MarkerKind::Breach(i) => {
                out.breaches.write(SpawnBreach {
                    index: i,
                    pos,
                    def: current.def.meta.breaches[i].clone(),
                });
            }
            MarkerKind::Exit => {
                commands.spawn((ExitCell(m.cell), SectorScoped, DespawnOnExit(InRun)));
            }
            MarkerKind::RepairCache => {
                out.pickups.write(SpawnPickup {
                    kind: PickupKind::Repair,
                    pos,
                });
            }
            MarkerKind::CyclesCache => {
                out.pickups.write(SpawnPickup {
                    kind: PickupKind::Cycles,
                    pos,
                });
            }
            MarkerKind::Weapon(slot) => {
                out.pickups.write(SpawnPickup {
                    kind: PickupKind::Weapon(slot),
                    pos,
                });
            }
            MarkerKind::Key(k) => {
                out.pickups.write(SpawnPickup {
                    kind: PickupKind::Key(k),
                    pos,
                });
            }
            MarkerKind::Log(index) => {
                out.logs.write(SpawnLog { index, pos });
            }
            MarkerKind::BossSpawn => {
                out.boss.write(SpawnBoss { pos });
            }
            _ => {}
        }
    }
    props::spawn_props(commands, meshes, std_materials, &current, accent);

    // Face the most open direction from the start.
    let yaw = best_start_yaw(&grid, start);
    run.sector = index;
    run.keys = [false; 3];
    run.breaches_total = current.def.meta.breaches.len();
    run.breaches_sealed = 0;
    run.checkpoint.sector = index;
    let sp = Grid::center(start);
    out.enter.write(EnterSector {
        index,
        start: Vec3::new(sp.x, 0.0, sp.y),
        yaw,
        checkpoint: run.checkpoint.clone(),
    });
    let _ = tune;
    commands.insert_resource(LevelGrid(grid));
    commands.insert_resource(current);
}

/// Yaw (radians, 0 = toward -Z) facing the longest free run from `start`.
fn best_start_yaw(grid: &Grid, start: IVec2) -> f32 {
    let dirs = [
        (IVec2::NEG_Y, 0.0_f32),
        (IVec2::NEG_X, 90.0),
        (IVec2::Y, 180.0),
        (IVec2::X, -90.0),
    ];
    let mut best = (0, 0.0);
    for (d, yaw) in dirs {
        let mut n = 0;
        let mut c = start + d;
        while !grid.blocks_move(c) && n < 64 {
            n += 1;
            c += d;
        }
        if n > best.0 {
            best = (n, yaw);
        }
    }
    best.1.to_radians()
}

#[allow(clippy::too_many_arguments)]
fn start_run_sector(
    mut commands: Commands,
    sectors: Res<Sectors>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surfaces: ResMut<SurfaceMaterials>,
    mut materials: ResMut<Assets<SurfaceMaterial>>,
    mut std_materials: ResMut<Assets<StandardMaterial>>,
    mut run: ResMut<Run>,
    tune: Res<Tune>,
    mut out: SectorOut,
) {
    let index = run.checkpoint.sector;
    build_sector(
        index,
        &mut commands,
        &sectors,
        &mut meshes,
        &mut surfaces,
        &mut materials,
        &mut std_materials,
        &mut run,
        &tune,
        &mut out,
    );
}

#[allow(clippy::too_many_arguments)]
fn change_sector(
    mut commands: Commands,
    mut requests: MessageReader<RequestSector>,
    mut restarts: MessageReader<RestartSector>,
    scoped: Query<Entity, With<SectorScoped>>,
    sectors: Res<Sectors>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surfaces: ResMut<SurfaceMaterials>,
    mut materials: ResMut<Assets<SurfaceMaterial>>,
    mut std_materials: ResMut<Assets<StandardMaterial>>,
    mut run: ResMut<Run>,
    vitals: Res<Vitals>,
    tune: Res<Tune>,
    mut out: SectorOut,
) {
    let restart = restarts.read().last().is_some();
    let request = requests.read().last().map(|r| r.0);
    let next = match (restart, request) {
        (_, Some(next)) => {
            run.checkpoint = run.checkpoint.advance(
                next,
                vitals.integrity.hp,
                vitals.cycles.cycles,
                vitals.owned,
            );
            next
        }
        // The checkpoint already holds the state on entry.
        (true, None) => run.checkpoint.sector,
        (false, None) => return,
    };
    for e in &scoped {
        commands.entity(e).despawn();
    }
    build_sector(
        next,
        &mut commands,
        &sectors,
        &mut meshes,
        &mut surfaces,
        &mut materials,
        &mut std_materials,
        &mut run,
        &tune,
        &mut out,
    );
}

/// Opens doors near the player, closes them behind, and keeps the grid in sync.
fn doors(
    time: Res<Time>,
    tune: Res<Tune>,
    run: Res<Run>,
    view: Res<crate::common::PlayerView>,
    grid: Option<ResMut<LevelGrid>>,
    mut q: Query<&mut Door>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let Some(mut grid) = grid else { return };
    let dt = time.delta_secs();
    let player_cell = Grid::cell_of(Vec2::new(view.pos.x, view.pos.z));
    for mut door in &mut q {
        let c = Grid::center(door.cell);
        let dist = Vec2::new(view.pos.x, view.pos.z).distance(c);
        let near = dist < tune.world.door_open_range;
        let want = (near && door.unlocked(&run)) || player_cell == door.cell;
        let before = door.open;
        let target = if want { 1.0 } else { 0.0 };
        let speed = if want {
            tune.world.door_open_speed
        } else {
            tune.world.door_close_speed
        };
        door.open = if before < target {
            (before + speed * dt).min(target)
        } else {
            (before - speed * dt).max(target)
        };
        let pos = Vec3::new(c.x, 1.4, c.y);
        if before == 0.0 && door.open > 0.0 {
            sfx.write(PlaySfx::at(Sfx::DoorOpen, pos).gain(0.8));
        }
        if before > 0.0 && door.open == 0.0 {
            sfx.write(PlaySfx::at(Sfx::DoorClose, pos).gain(0.7));
        }
        grid.set_overlay(door.cell, if door.open > 0.85 { 0.0 } else { FULL });
    }
}

fn door_visuals(
    doors: Query<(&Door, &Children)>,
    mut panels: Query<&mut Transform, With<DoorPanel>>,
    current: Option<Res<CurrentSector>>,
) {
    let Some(current) = current else { return };
    let h = current.def.meta.ceiling;
    for (door, children) in &doors {
        for child in children.iter() {
            if let Ok(mut tf) = panels.get_mut(child) {
                // Ease the slide so it starts with a jolt and settles.
                let t = door.open;
                let eased = 1.0 - (1.0 - t) * (1.0 - t);
                tf.translation.y = h * 0.5 + eased * (h - 0.25);
            }
        }
    }
}

fn exit_trigger(
    view: Res<crate::common::PlayerView>,
    exits: Query<&ExitCell>,
    run: Res<Run>,
    sectors: Res<Sectors>,
    mut req: MessageWriter<RequestSector>,
    mut fired: Local<Option<usize>>,
) {
    let cell = Grid::cell_of(Vec2::new(view.pos.x, view.pos.z));
    for exit in &exits {
        if exit.0 == cell && *fired != Some(run.sector) {
            let next = run.sector + 1;
            if next < sectors.0.len() {
                *fired = Some(run.sector);
                req.write(RequestSector(next));
            }
        }
    }
    if exits.is_empty() {
        *fired = None;
    }
}

fn tick_run_clock(time: Res<Time>, mut run: ResMut<Run>) {
    run.elapsed += time.delta_secs();
}

/// Sector loading, doors and exits.
pub struct LevelPlugin;

impl Plugin for LevelPlugin {
    fn build(&self, app: &mut App) {
        let tune = app.world().resource::<Tune>().clone();
        app.insert_resource(Sectors::load())
            .insert_resource(Run::fresh(&tune, 0))
            .add_message::<EnterSector>()
            .add_message::<RequestSector>()
            .add_message::<RestartSector>()
            .add_message::<SpawnBreach>()
            .add_message::<SpawnPickup>()
            .add_message::<SpawnLog>()
            .add_message::<SpawnBoss>()
            .add_plugins(surface::SurfacePlugin)
            .add_systems(OnEnter(InRun), start_run_sector)
            .add_systems(
                FixedUpdate,
                (doors, exit_trigger, tick_run_clock).in_set(SimSet::World),
            )
            .add_systems(Update, door_visuals.run_if(in_state(AppState::Playing)))
            .add_systems(Update, change_sector.run_if(in_state(AppState::Playing)))
            .add_systems(
                Update,
                props::animate_props.run_if(in_state(AppState::Playing)),
            );
    }
}
