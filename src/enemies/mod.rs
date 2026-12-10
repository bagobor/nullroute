//! Malicious code. Each enemy holds its state machine in the [`Brain`] component; the
//! machines themselves are pure functions in `rules::ai`.

pub mod bodies;
pub mod hazards;
pub mod visuals;

use crate::common::{
    DamageEnemy, DamagePlayer, EnemyKilled, Explosion, Hittable, LevelGrid, PlaySfx, PlayerView,
    SectorScoped, Sfx, SimPos, SlowZone, SpawnEnemy, SpawnOrigin, Trauma,
};
use crate::config::Tune;
use crate::rules::ai::{Action, LogicBomb, Ransomware, Rootkit, Senses, Trojan, Worm};
use crate::rules::combat::{DamageOutcome, Health};
use crate::rules::grid::{FlowField, Grid};
use crate::rules::rng::Rng;
use crate::rules::spawn::EnemyKind;
use crate::state::{FrameSet, InRun, SimSet};
use bevy::prelude::*;

/// Common enemy state.
#[derive(Component, Debug, Clone)]
pub struct Enemy {
    /// Kind.
    pub kind: EnemyKind,
    /// Hit points.
    pub hp: Health,
    /// Seconds of hit stagger left.
    pub stagger: f32,
    /// Seconds of hit flash left.
    pub flash: f32,
    /// Knockback velocity (decays).
    pub knock: Vec2,
    /// Current velocity.
    pub vel: Vec2,
    /// Where it came from.
    pub origin: SpawnOrigin,
    /// Seconds until the next idle sound.
    pub voice: f32,
    /// Seconds alive.
    pub age: f32,
    /// Melee cooldown.
    pub cooldown: f32,
    /// Seconds it stays lit after a scan pulse swept it (its position is known).
    pub tagged: f32,
    /// Per-enemy random value 0..1 (strafe side, animation phase).
    pub seed: f32,
}

/// The per-kind state machine.
#[derive(Component, Debug, Clone, Copy)]
pub enum Brain {
    /// Worm machine.
    Worm(Worm),
    /// Trojan machine.
    Trojan(Trojan),
    /// Ransomware machine.
    Ransomware(Ransomware),
    /// Rootkit machine.
    Rootkit(Rootkit),
    /// Logic bomb machine.
    LogicBomb(LogicBomb),
}

impl Brain {
    /// The starting machine for a kind.
    pub fn new(kind: EnemyKind) -> Self {
        match kind {
            EnemyKind::Worm => Brain::Worm(Worm::Emerge { t: Worm::EMERGE }),
            EnemyKind::Trojan => Brain::Trojan(Trojan::Disguised),
            EnemyKind::Ransomware => Brain::Ransomware(Ransomware::Dormant),
            EnemyKind::Rootkit => Brain::Rootkit(Rootkit::Stalk),
            EnemyKind::LogicBomb => Brain::LogicBomb(LogicBomb::Armed),
        }
    }

    /// 0..1 how far into an attack wind-up the enemy is (for the visual tell).
    pub fn windup(&self, tune: &Tune) -> f32 {
        let frac = |t: f32, total: f32| (1.0 - t / total.max(0.01)).clamp(0.0, 1.0);
        match *self {
            Brain::Trojan(Trojan::Windup { t }) => frac(t, tune.enemies.trojan.windup),
            Brain::Ransomware(Ransomware::Windup { t }) => frac(t, tune.enemies.ransomware.windup),
            Brain::Ransomware(Ransomware::Burst { .. }) => 1.0,
            Brain::Rootkit(Rootkit::Windup { t }) => frac(t, tune.enemies.rootkit.windup),
            Brain::LogicBomb(LogicBomb::Fuse { t }) => frac(t, tune.enemies.logic_bomb.fuse),
            _ => 0.0,
        }
    }
}

/// An A* route toward the player, for stalkers (trojans, ransomware, rootkits).
#[derive(Component, Debug, Default)]
pub struct Path {
    cells: Vec<IVec2>,
    repath: f32,
}

/// Seconds between A* replans.
const REPATH: f32 = 0.45;
/// A* node budget per plan.
const PATH_BUDGET: usize = 2400;
/// Within this range and in sight, stalkers walk straight at the player (m).
const DIRECT_RANGE: f32 = 6.0;
/// A rootkit's strike connects if the player is still within this multiple of its reach.
const STRIKE_LEEWAY: f32 = 1.4;
/// Rootkits whisper when the player is closer than this (m).
const WHISPER_RANGE: f32 = 11.0;

/// Shared swarm flow field toward the player.
#[derive(Resource, Debug, Default)]
pub struct Swarm {
    field: Option<FlowField>,
    timer: f32,
}

/// Enemy-side randomness.
#[derive(Resource, Debug)]
pub struct EnemyRng(pub Rng);

impl Default for EnemyRng {
    fn default() -> Self {
        Self(Rng::new(0xBADC0DE))
    }
}

fn spawn_enemies(
    mut commands: Commands,
    mut msgs: MessageReader<SpawnEnemy>,
    tune: Res<Tune>,
    mats: Res<visuals::EnemyAssets>,
    mut rng: ResMut<EnemyRng>,
) {
    for m in msgs.read() {
        let stats = tune.enemy(m.kind);
        let brain = Brain::new(m.kind);
        let center_y = match m.kind {
            EnemyKind::Worm => 0.3,
            EnemyKind::LogicBomb => 0.35,
            EnemyKind::Trojan => 0.9,
            EnemyKind::Ransomware | EnemyKind::Rootkit => 1.0,
        };
        let e = commands
            .spawn((
                Enemy {
                    kind: m.kind,
                    hp: Health::full(stats.hp),
                    stagger: 0.0,
                    flash: 0.0,
                    knock: Vec2::ZERO,
                    vel: Vec2::ZERO,
                    origin: m.origin,
                    voice: rng.0.range(0.5, 3.0),
                    age: 0.0,
                    cooldown: 0.0,
                    tagged: 0.0,
                    seed: rng.0.f32(),
                },
                brain,
                Hittable {
                    radius: stats.radius.max(0.3) + 0.1,
                    center_y,
                },
                SimPos::at(m.pos),
                Transform::from_translation(m.pos),
                Visibility::default(),
                SectorScoped,
                DespawnOnExit(InRun),
            ))
            .id();
        if !matches!(m.kind, EnemyKind::Worm | EnemyKind::LogicBomb) {
            commands.entity(e).insert(Path::default());
        }
        visuals::attach_body(&mut commands, e, m.kind, m.as_terminal, &mats, &mut rng.0);
    }
}

fn update_swarm_field(
    time: Res<Time>,
    view: Res<PlayerView>,
    grid: Option<Res<LevelGrid>>,
    mut swarm: ResMut<Swarm>,
) {
    let Some(grid) = grid else { return };
    swarm.timer -= time.delta_secs();
    let goal = Grid::cell_of(Vec2::new(view.pos.x, view.pos.z));
    let stale = swarm.field.as_ref().is_none_or(|f| f.goal != goal);
    if stale || swarm.timer <= 0.0 {
        swarm.field = Some(FlowField::build(&grid, goal, 10 * 48));
        swarm.timer = 0.5;
    }
}

/// Direction toward the player along the swarm field (or straight if close and visible).
fn swarm_dir(swarm: &Swarm, pos: Vec2, target: Vec2, direct: bool) -> Vec2 {
    if direct {
        return (target - pos).normalize_or_zero();
    }
    let cell = Grid::cell_of(pos);
    match swarm.field.as_ref().and_then(|f| f.next_cell(cell)) {
        Some(next) => (Grid::center(next) - pos).normalize_or_zero(),
        None => (target - pos).normalize_or_zero(),
    }
}

/// Direction along an A* path toward the player, replanning every [`REPATH`] seconds.
fn path_dir(grid: &Grid, path: &mut Path, pos: Vec2, target: Vec2, dt: f32) -> Vec2 {
    path.repath -= dt;
    let here = Grid::cell_of(pos);
    if path.repath <= 0.0 || path.cells.is_empty() {
        path.repath = REPATH;
        path.cells = grid
            .astar(here, Grid::cell_of(target), PATH_BUDGET)
            .unwrap_or_default();
    }
    // Drop cells already reached.
    while let Some(&c) = path.cells.first() {
        if c == here || Grid::center(c).distance(pos) < 0.35 {
            path.cells.remove(0);
        } else {
            break;
        }
    }
    match path.cells.first() {
        Some(&c) => (Grid::center(c) - pos).normalize_or_zero(),
        None => (target - pos).normalize_or_zero(),
    }
}

/// Everything an enemy can cause in one step.
type EnemyOut<'w> = (
    MessageWriter<'w, DamagePlayer>,
    MessageWriter<'w, PlaySfx>,
    MessageWriter<'w, hazards::FireBolt>,
    MessageWriter<'w, DamageEnemy>,
    MessageWriter<'w, Trauma>,
);

#[allow(clippy::too_many_arguments)]
fn think(
    time: Res<Time>,
    tune: Res<Tune>,
    view: Res<PlayerView>,
    grid: Option<Res<LevelGrid>>,
    swarm: Res<Swarm>,
    zones: Query<(&Transform, &SlowZone)>,
    mut q: Query<(
        Entity,
        &mut Enemy,
        &mut Brain,
        &mut SimPos,
        Option<&mut Path>,
    )>,
    scan: Res<crate::common::ScanField>,
    mut rng: ResMut<EnemyRng>,
    mut out: EnemyOut,
) {
    let (hurt, sfx, bolts, dmg, trauma) = &mut out;
    let Some(grid) = grid else { return };
    let dt = time.delta_secs();
    let player = Vec2::new(view.pos.x, view.pos.z);
    // Snapshot positions for separation.
    let others: Vec<(Vec2, EnemyKind)> = q
        .iter()
        .map(|(_, e, _, s, _)| (Vec2::new(s.cur.x, s.cur.z), e.kind))
        .collect();
    let zone_list: Vec<(Vec2, f32, f32)> = zones
        .iter()
        .map(|(tf, z)| {
            (
                Vec2::new(tf.translation.x, tf.translation.z),
                z.radius,
                z.slow,
            )
        })
        .collect();

    for (id, mut enemy, mut brain, mut sim, mut path) in &mut q {
        enemy.age += dt;
        enemy.stagger = (enemy.stagger - dt).max(0.0);
        enemy.flash = (enemy.flash - dt).max(0.0);
        enemy.cooldown = (enemy.cooldown - dt).max(0.0);
        enemy.tagged = (enemy.tagged - dt).max(0.0);
        if scan.reveals(sim.cur) {
            enemy.tagged = tune.scan.tag_time;
        }
        let stats = tune.enemy(enemy.kind).clone();
        let pos = Vec2::new(sim.cur.x, sim.cur.z);
        let dist = pos.distance(player);
        let eye = sim.cur + Vec3::Y * 0.5;
        let sees = view.alive && dist < stats.sight_range && grid.line_of_sight(eye, view.eye);
        let senses = Senses {
            dt,
            dist,
            sees_player: sees,
            watched: false,
            revealed: enemy.tagged > 0.0,
            hurt: enemy.stagger > 0.0,
        };
        let slow = zone_list
            .iter()
            .filter(|(c, r, _)| c.distance(pos) <= *r)
            .map(|(_, _, s)| *s)
            .fold(0.0_f32, f32::max);
        let mut speed = stats.speed * (1.0 - slow);
        if enemy.stagger > 0.0 {
            speed *= 0.15;
        }

        // 1. Decide.
        let before = *brain;
        let action = match *brain {
            Brain::Worm(state) => {
                // Placed worms lie dormant until they see the player.
                let dormant = matches!(state, Worm::Emerge { .. })
                    && enemy.origin == SpawnOrigin::Placed
                    && !sees;
                let (next, a) = if dormant {
                    (state, Action::Idle)
                } else {
                    state.step(&senses, &stats)
                };
                *brain = Brain::Worm(next);
                a
            }
            Brain::Trojan(state) => {
                let (next, a) = state.step(&senses, &stats);
                *brain = Brain::Trojan(next);
                a
            }
            Brain::Ransomware(state) => {
                let (next, a) = state.step(&senses, &stats);
                *brain = Brain::Ransomware(next);
                a
            }
            Brain::Rootkit(state) => {
                let (next, a) = state.step(&senses, &stats);
                *brain = Brain::Rootkit(next);
                a
            }
            Brain::LogicBomb(state) => {
                let (next, a) = state.step(&senses, &stats);
                *brain = Brain::LogicBomb(next);
                a
            }
        };

        // 2. Tells on state entry.
        match (before, *brain) {
            (Brain::Trojan(Trojan::Disguised), Brain::Trojan(Trojan::Unfold { .. })) => {
                sfx.write(PlaySfx::at(Sfx::TrojanReveal, sim.cur));
                trauma.write(Trauma(0.15));
            }
            (Brain::Ransomware(Ransomware::Dormant), Brain::Ransomware(_)) => {
                sfx.write(PlaySfx::at(Sfx::Lock, sim.cur));
            }
            (Brain::Rootkit(Rootkit::Stalk), Brain::Rootkit(Rootkit::Windup { .. })) => {
                sfx.write(PlaySfx::at(Sfx::RootkitWindup, sim.cur));
            }
            (Brain::Rootkit(r), Brain::Rootkit(Rootkit::Flee { .. }))
                if !matches!(r, Rootkit::Flee { .. }) =>
            {
                sfx.write(PlaySfx::at(Sfx::RootkitWhisper, sim.cur).pitch(1.4));
            }
            _ => {}
        }

        // 3. Act.
        let toward = |path: Option<&mut Path>| -> Vec2 {
            match path {
                Some(p) if !(sees && dist < DIRECT_RANGE) => path_dir(&grid, p, pos, player, dt),
                _ => swarm_dir(&swarm, pos, player, sees && dist < 5.0),
            }
        };
        let mut desired = Vec2::ZERO;
        match action {
            Action::Approach => desired = toward(path.as_deref_mut()) * speed,
            Action::Retreat => {
                let away = (pos - player).normalize_or_zero();
                let side = Vec2::new(-away.y, away.x) * (enemy.seed - 0.5);
                desired = (away + side).normalize_or_zero() * speed * 0.8;
            }
            Action::Strafe => {
                let to = (player - pos).normalize_or_zero();
                let flip = if (enemy.age * 0.4 + enemy.seed * 7.0).sin() > 0.0 {
                    1.0
                } else {
                    -1.0
                };
                desired = Vec2::new(-to.y, to.x) * flip * speed * 0.7;
            }
            Action::Strike if enemy.cooldown <= 0.0 && view.alive => {
                let reach = stats.attack_range * STRIKE_LEEWAY;
                if dist <= reach {
                    hurt.write(DamagePlayer::hit(stats.damage, sim.cur));
                    let (sound, pitch) = match enemy.kind {
                        EnemyKind::Rootkit => (Sfx::WormBite, 0.55),
                        _ => (Sfx::WormBite, 1.0),
                    };
                    sfx.write(PlaySfx::at(sound, sim.cur).gain(0.9).pitch(pitch));
                    if enemy.kind == EnemyKind::Rootkit {
                        trauma.write(Trauma(0.45));
                    }
                }
                enemy.cooldown = tune.enemies.melee_cooldown;
            }
            Action::Fire if view.alive => {
                let from = sim.cur + Vec3::Y * (stats.radius + 0.6);
                bolts.write(hazards::FireBolt {
                    from,
                    // Aim at the chest: bolts read as incoming fire, not a face-full.
                    target: view.pos + Vec3::Y * hazards::CHEST,
                    speed: stats.projectile_speed,
                    damage: stats.damage,
                    spread: rng.0.in_disc() * 0.04,
                });
                sfx.write(PlaySfx::at(Sfx::EnemyShot, from));
            }
            Action::Explode => {
                dmg.write(DamageEnemy {
                    target: id,
                    amount: f32::MAX,
                    point: sim.cur,
                    dir: Vec3::Y,
                    knockback: 0.0,
                });
            }
            _ => {}
        }

        // 4. Voices: chitter, whisper, tick.
        enemy.voice -= dt;
        if enemy.voice <= 0.0 {
            match *brain {
                Brain::Worm(state) => {
                    enemy.voice = rng.0.range(1.2, 3.5);
                    let dormant =
                        matches!(state, Worm::Emerge { .. }) && enemy.origin == SpawnOrigin::Placed;
                    if dist < 22.0 && !dormant {
                        let pitch = rng.0.range(0.85, 1.2);
                        sfx.write(
                            PlaySfx::at(Sfx::WormChitter, sim.cur)
                                .gain(0.55)
                                .pitch(pitch),
                        );
                    }
                }
                Brain::Rootkit(_) => {
                    enemy.voice = rng.0.range(2.5, 5.0);
                    if dist < WHISPER_RANGE {
                        sfx.write(PlaySfx::at(Sfx::RootkitWhisper, sim.cur).gain(0.7));
                    }
                }
                Brain::LogicBomb(b) => {
                    enemy.voice = b.tick_interval(&stats);
                    let fast = matches!(b, LogicBomb::Fuse { .. });
                    let sound = if fast { Sfx::TickFast } else { Sfx::Tick };
                    sfx.write(PlaySfx::at(sound, sim.cur));
                }
                _ => enemy.voice = rng.0.range(3.0, 6.0),
            }
        }

        // Anchored kinds don't move.
        let anchored = matches!(
            *brain,
            Brain::Trojan(Trojan::Disguised | Trojan::Unfold { .. }) | Brain::LogicBomb(_)
        );
        if anchored {
            enemy.vel = Vec2::ZERO;
            enemy.knock = Vec2::ZERO;
            continue;
        }

        // Separation keeps groups from collapsing into one blob.
        let mut push = Vec2::ZERO;
        for (o, _) in &others {
            let d = pos - *o;
            let l = d.length();
            if l > 1e-4 && l < 0.75 {
                push += d / l * (0.75 - l);
            }
        }
        desired += push * 4.0;

        let blend = 1.0 - (-10.0 * dt).exp();
        let v = enemy.vel;
        enemy.vel = v + (desired - v) * blend;
        let knock = enemy.knock;
        enemy.knock *= (-8.0 * dt).exp();
        let radius = stats.radius.max(0.2);
        let mut next = grid.move_circle(pos, (enemy.vel + knock) * dt, radius);
        // Personal space: enemies never overlap the player's body (or the camera).
        let min_d = tune.player.radius + radius + 0.15;
        let off = next - player;
        if view.alive && off.length() < min_d {
            let dir = off
                .try_normalize()
                .unwrap_or_else(|| (pos - player).normalize_or(Vec2::X));
            next = grid.move_circle(next, dir * (min_d - off.length()), radius);
        }
        // Safe rooms are isolated: enemies stop at the threshold (sliding along it).
        if grid.is_safe(Grid::cell_of(next)) && !grid.is_safe(Grid::cell_of(pos)) {
            let along_x = Vec2::new(next.x, pos.y);
            let along_z = Vec2::new(pos.x, next.y);
            next = if !grid.is_safe(Grid::cell_of(along_x)) {
                along_x
            } else if !grid.is_safe(Grid::cell_of(along_z)) {
                along_z
            } else {
                pos
            };
        }
        sim.cur = Vec3::new(next.x, sim.cur.y, next.y);
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_damage(
    mut commands: Commands,
    tune: Res<Tune>,
    mut msgs: MessageReader<DamageEnemy>,
    mut q: Query<(&mut Enemy, &SimPos)>,
    mut killed: MessageWriter<EnemyKilled>,
    mut sfx: MessageWriter<PlaySfx>,
    mut trauma: MessageWriter<Trauma>,
    mut blasts: MessageWriter<Explosion>,
) {
    for m in msgs.read() {
        let Ok((mut enemy, sim)) = q.get_mut(m.target) else {
            continue;
        };
        let stats = tune.enemy(enemy.kind);
        match enemy.hp.damage(m.amount) {
            DamageOutcome::Ignored => {}
            DamageOutcome::Hurt => {
                if m.amount >= 1.0 {
                    enemy.flash = 0.08;
                    enemy.stagger = tune.enemies.hit_stagger;
                    let k = m.knockback * (1.0 - stats.knock_resist);
                    enemy.knock += Vec2::new(m.dir.x, m.dir.z).normalize_or_zero() * k;
                    sfx.write(PlaySfx::at(Sfx::ImpactFlesh, m.point).gain(0.6));
                }
            }
            DamageOutcome::Killed => {
                if enemy.kind == EnemyKind::LogicBomb {
                    blasts.write(Explosion {
                        pos: sim.cur,
                        radius: stats.area_radius,
                        damage: stats.damage,
                        hurts_player: true,
                    });
                }
                killed.write(EnemyKilled {
                    kind: Some(enemy.kind),
                    pos: sim.cur,
                });
                sfx.write(PlaySfx::at(Sfx::EnemyDeath, sim.cur));
                trauma.write(Trauma(0.12));
                commands.entity(m.target).despawn();
            }
        }
    }
}

/// Enemy spawning, AI and damage.
pub struct EnemiesPlugin;

impl Plugin for EnemiesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Swarm>()
            .init_resource::<EnemyRng>()
            .add_message::<hazards::FireBolt>()
            .add_observer(hazards::release_locks)
            .add_systems(Startup, (visuals::setup_assets, hazards::setup))
            .add_systems(
                FixedUpdate,
                (
                    spawn_enemies,
                    update_swarm_field,
                    think,
                    hazards::take_locks,
                    hazards::spawn_bolts,
                    hazards::move_bolts,
                )
                    .chain()
                    .in_set(SimSet::Enemies),
            )
            .add_systems(FixedUpdate, resolve_damage.in_set(SimSet::Resolve))
            .add_systems(FixedUpdate, hazards::explosions.in_set(SimSet::World))
            .add_systems(
                Update,
                (visuals::animate_bodies, visuals::hit_flash, bodies::animate)
                    .in_set(FrameSet::Visual)
                    .after(crate::common::InterpolateSet),
            )
            .add_systems(OnExit(InRun), clear_swarm);
    }
}

fn clear_swarm(mut swarm: ResMut<Swarm>) {
    swarm.field = None;
}
