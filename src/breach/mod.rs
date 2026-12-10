//! Breaches: glowing tears in the network that leak malware until patched.
//!
//! A breach is **open** (leaks a worm now and then), **compiling** (the player deployed
//! a patch and must hold the area while escalating waves pour out of the breach and
//! nearby vents) or gone (sealed). Sealing de-rezzes everything that breach spawned,
//! drops corruption, and when every breach in a sector is sealed the gate opens.

mod visuals;

use crate::audio::AmbienceCue;
use crate::common::{
    DamageEnemy, LevelGrid, PlaySfx, PlayerView, SectorScoped, Sfx, SpawnEnemy, SpawnOrigin, Trauma,
};
use crate::config::Tune;
use crate::enemies::Enemy;
use crate::level::{CurrentSector, Run, SpawnBreach};
use crate::player::PlayerInput;
use crate::rules::grid::Grid;
use crate::rules::level_data::{BreachDef, MarkerKind};
use crate::rules::rng::Rng;
use crate::rules::spawn::{self, EnemyKind, ScheduleCursor, WaveSpawn};
use crate::state::{InRun, SimSet};
use bevy::prelude::*;

/// Vents further than this from a compiling breach do not join its waves (m).
const VENT_REACH: f32 = 20.0;
/// Seconds between the compile's progress beeps.
const BEEP_INTERVAL: f32 = 1.0;

/// What a breach is doing.
#[derive(Debug, Clone, PartialEq)]
pub enum BreachState {
    /// Leaking now and then; waiting for a patch.
    Open,
    /// A patch is compiling.
    Compiling {
        /// Seconds of compile done.
        progress: f32,
        /// Seconds since the compile began.
        elapsed: f32,
        /// The wave plan for this compile.
        schedule: Vec<WaveSpawn>,
        /// Next wave to release.
        cursor: ScheduleCursor,
        /// Time to the next beep.
        beep: f32,
    },
}

/// A breach in the current sector.
#[derive(Component, Debug, Clone)]
pub struct Breach {
    /// Index in the sector's breach list.
    pub index: usize,
    /// Its definition from the sector file.
    pub def: BreachDef,
    /// Current state.
    pub state: BreachState,
    /// Idle-leak timer.
    pub leak: f32,
}

impl Breach {
    /// Compile fraction 0..1 (0 while open).
    pub fn fraction(&self) -> f32 {
        match &self.state {
            BreachState::Open => 0.0,
            BreachState::Compiling { progress, .. } => progress / self.def.compile_secs.max(0.01),
        }
    }
}

/// A breach was sealed.
#[derive(Message, Debug, Clone, Copy)]
pub struct BreachSealed {
    /// Where it was.
    pub pos: Vec3,
    /// True if this was the sector's last breach.
    pub last: bool,
}

/// What the HUD and corruption need to know about breaches.
#[derive(Resource, Debug, Clone, Default)]
pub struct BreachCensus {
    /// Breaches not yet sealed.
    pub open: u32,
    /// A patch is compiling.
    pub compiling: bool,
    /// Compile fraction 0..1 of the compiling breach.
    pub progress: f32,
    /// The player is inside the compiling breach's hold radius.
    pub holding: bool,
    /// The player is close enough to deploy a patch.
    pub can_patch: bool,
}

#[derive(Resource, Debug)]
struct BreachRng(Rng);

impl Default for BreachRng {
    fn default() -> Self {
        Self(Rng::new(0xB4EA_C400))
    }
}

fn spawn_breaches(
    mut commands: Commands,
    mut msgs: MessageReader<SpawnBreach>,
    assets: Res<visuals::BreachAssets>,
) {
    for m in msgs.read() {
        let e = commands
            .spawn((
                Breach {
                    index: m.index,
                    def: m.def.clone(),
                    state: BreachState::Open,
                    leak: 0.0,
                },
                Transform::from_translation(m.pos),
                Visibility::default(),
                SectorScoped,
                DespawnOnExit(InRun),
            ))
            .id();
        visuals::attach(&mut commands, e, &assets);
    }
}

/// A random open floor point between `min` and `max` metres from `around`.
fn open_point(grid: &Grid, around: Vec3, min: f32, max: f32, rng: &mut Rng) -> Vec3 {
    for _ in 0..16 {
        let a = rng.range(0.0, std::f32::consts::TAU);
        let r = rng.range(min, max);
        let p = Vec2::new(around.x + a.cos() * r, around.z + a.sin() * r);
        let c = Grid::cell_of(p);
        let neighbours_open = [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y]
            .iter()
            .filter(|d| !grid.blocks_move(c + **d))
            .count();
        if !grid.blocks_move(c)
            && neighbours_open >= 2
            && grid.line_of_sight(around + Vec3::Y, Vec3::new(p.x, 1.0, p.y))
        {
            return Vec3::new(p.x, 0.0, p.y);
        }
    }
    around
}

/// Everything a breach can announce in one step.
type BreachOut<'w> = (
    MessageWriter<'w, SpawnEnemy>,
    MessageWriter<'w, PlaySfx>,
    MessageWriter<'w, BreachSealed>,
    MessageWriter<'w, DamageEnemy>,
    MessageWriter<'w, Trauma>,
    MessageWriter<'w, AmbienceCue>,
);

#[allow(clippy::too_many_arguments)]
fn breach_logic(
    mut commands: Commands,
    time: Res<Time>,
    tune: Res<Tune>,
    input: Res<PlayerInput>,
    view: Res<PlayerView>,
    grid: Option<Res<LevelGrid>>,
    sector: Option<Res<CurrentSector>>,
    mut run: ResMut<Run>,
    mut census: ResMut<BreachCensus>,
    mut rng: ResMut<BreachRng>,
    mut breaches: Query<(Entity, &mut Breach, &Transform)>,
    enemies: Query<(Entity, &Enemy, &Transform)>,
    mut out: BreachOut,
) {
    let (spawn_w, sfx, sealed_w, damage, trauma, ambience) = &mut out;
    let Some(grid) = grid else { return };
    let dt = time.delta_secs();
    let t = &tune.breach;
    let vents: Vec<Vec3> = sector
        .as_ref()
        .map(|s| {
            s.def
                .cells_of(MarkerKind::Vent)
                .into_iter()
                .map(|c| {
                    let p = Grid::center(c);
                    Vec3::new(p.x, 0.0, p.y)
                })
                .collect()
        })
        .unwrap_or_default();
    let compiling_any = breaches
        .iter()
        .any(|(_, b, _)| matches!(b.state, BreachState::Compiling { .. }));

    let mut new_census = BreachCensus::default();
    let mut sealed = Vec::new();
    for (e, mut breach, tf) in &mut breaches {
        let pos = tf.translation;
        let dist = Vec2::new(pos.x - view.pos.x, pos.z - view.pos.z).length();
        new_census.open += 1;
        let compile_secs = breach.def.compile_secs;
        let from_here = enemies
            .iter()
            .filter(|(_, en, _)| en.origin == SpawnOrigin::Breach(e))
            .count() as u32;
        match &mut breach.state {
            BreachState::Open => {
                let mut leak = breach.leak;
                if spawn::idle_leak(&mut leak, dt, from_here, t) {
                    spawn_w.write(SpawnEnemy {
                        kind: EnemyKind::Worm,
                        pos: open_point(&grid.0, pos, 0.6, 1.6, &mut rng.0),
                        as_terminal: false,
                        origin: SpawnOrigin::Breach(e),
                    });
                }
                breach.leak = leak;
                let close = view.alive && dist <= t.interact_range;
                new_census.can_patch |= close && !compiling_any;
                if close && !compiling_any && input.interact {
                    let schedule = spawn::patch_schedule(compile_secs, &breach.def.elites, t);
                    breach.state = BreachState::Compiling {
                        progress: 0.0,
                        elapsed: 0.0,
                        schedule,
                        cursor: ScheduleCursor::default(),
                        beep: BEEP_INTERVAL,
                    };
                    sfx.write(PlaySfx::at(Sfx::PatchStart, pos));
                    trauma.write(Trauma(0.2));
                    ambience.write(AmbienceCue::Tension(0.8));
                }
            }
            BreachState::Compiling {
                progress,
                elapsed,
                schedule,
                cursor,
                beep,
            } => {
                let inside = view.alive && dist <= t.hold_radius;
                *progress = spawn::compile_step(*progress, compile_secs, dt, inside, t);
                *elapsed += dt;
                *beep -= dt;
                if *beep <= 0.0 {
                    *beep = BEEP_INTERVAL * if inside { 1.0 } else { 0.5 };
                    let pitch = 0.8 + *progress / compile_secs.max(0.01) * 0.6;
                    sfx.write(PlaySfx::at(Sfx::PatchBeep, pos).pitch(pitch));
                }
                for wave in cursor.due(schedule, *elapsed) {
                    for i in 0..wave.count {
                        // Worms pour out of the breach and the nearest vents alternately;
                        // elites always come through the breach itself.
                        let near_vents: Vec<&Vec3> = vents
                            .iter()
                            .filter(|v| v.distance(pos) < VENT_REACH)
                            .collect();
                        let at =
                            if wave.kind == EnemyKind::Worm && !near_vents.is_empty() && i % 2 == 1
                            {
                                *near_vents[rng.0.index(near_vents.len())]
                            } else {
                                open_point(&grid.0, pos, 0.8, 2.5, &mut rng.0)
                            };
                        spawn_w.write(SpawnEnemy {
                            kind: wave.kind,
                            pos: at,
                            as_terminal: false,
                            origin: SpawnOrigin::Breach(e),
                        });
                    }
                }
                new_census.compiling = true;
                new_census.progress = *progress / compile_secs.max(0.01);
                new_census.holding = inside;
                if *progress >= compile_secs {
                    sealed.push((e, pos));
                }
            }
        }
    }

    for (e, pos) in sealed {
        commands.entity(e).despawn();
        new_census.open -= 1;
        new_census.compiling = false;
        run.breaches_sealed += 1;
        let last = run.gate_open();
        sealed_w.write(BreachSealed { pos, last });
        sfx.write(PlaySfx::at(Sfx::Seal, pos));
        if last {
            sfx.write(PlaySfx::ui(Sfx::GateOpen));
        }
        trauma.write(Trauma(0.4));
        ambience.write(AmbienceCue::Tension(0.0));
        // Everything this breach let in de-rezzes with it.
        for (ee, en, etf) in &enemies {
            if en.origin == SpawnOrigin::Breach(e) {
                damage.write(DamageEnemy {
                    target: ee,
                    amount: f32::MAX,
                    point: etf.translation,
                    dir: Vec3::Y,
                    knockback: 0.0,
                });
            }
        }
        info!(
            "breach sealed ({}/{})",
            run.breaches_sealed, run.breaches_total
        );
    }
    *census = new_census;
}

fn reset(mut census: ResMut<BreachCensus>) {
    *census = BreachCensus::default();
}

/// The breach systems, for ordering (corruption reads their census after them).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct BreachSet;

/// Breach spawning, patch compiles and sealing.
pub struct BreachPlugin;

impl Plugin for BreachPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BreachCensus>()
            .init_resource::<BreachRng>()
            .add_message::<BreachSealed>()
            .add_systems(Startup, visuals::setup)
            .add_systems(
                FixedUpdate,
                (spawn_breaches, breach_logic)
                    .chain()
                    .in_set(SimSet::World)
                    .in_set(BreachSet),
            )
            .add_systems(
                Update,
                visuals::animate.run_if(in_state(crate::state::AppState::Playing)),
            )
            .add_systems(OnExit(InRun), reset);
    }
}
