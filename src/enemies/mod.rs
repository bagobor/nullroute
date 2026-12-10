//! Malicious code. Each enemy holds its state machine in the [`Brain`] component; the
//! machines themselves are pure functions in `rules::ai`.

pub mod visuals;

use crate::common::{
    DamageEnemy, DamagePlayer, EnemyKilled, Hittable, LevelGrid, PlaySfx, PlayerView, SectorScoped,
    Sfx, SimPos, SlowZone, SpawnEnemy, SpawnOrigin, Trauma,
};
use crate::config::Tune;
use crate::rules::ai::{Action, Senses, Worm};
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
}

/// The per-kind state machine.
#[derive(Component, Debug, Clone, Copy)]
pub enum Brain {
    /// Worm machine.
    Worm(Worm),
}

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
        let brain = match m.kind {
            EnemyKind::Worm => Brain::Worm(Worm::Emerge { t: Worm::EMERGE }),
            // Other kinds arrive in later stages; until then they spawn as worms.
            _ => Brain::Worm(Worm::Emerge { t: Worm::EMERGE }),
        };
        let center_y = match m.kind {
            EnemyKind::Worm => 0.3,
            _ => 0.9,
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
        visuals::attach_body(&mut commands, e, m.kind, &mats, &mut rng.0);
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

#[allow(clippy::too_many_arguments)]
fn think(
    time: Res<Time>,
    tune: Res<Tune>,
    view: Res<PlayerView>,
    grid: Option<Res<LevelGrid>>,
    swarm: Res<Swarm>,
    zones: Query<(&Transform, &SlowZone)>,
    mut q: Query<(&mut Enemy, &mut Brain, &mut SimPos)>,
    scan: Res<crate::common::ScanField>,
    mut rng: ResMut<EnemyRng>,
    mut hurt: MessageWriter<DamagePlayer>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let Some(grid) = grid else { return };
    let dt = time.delta_secs();
    let player = Vec2::new(view.pos.x, view.pos.z);
    // Snapshot positions for separation.
    let others: Vec<(Vec2, EnemyKind)> = q
        .iter()
        .map(|(e, _, s)| (Vec2::new(s.cur.x, s.cur.z), e.kind))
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

    for (mut enemy, mut brain, mut sim) in &mut q {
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
            revealed: false,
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

        let mut desired = Vec2::ZERO;
        match *brain {
            Brain::Worm(state) => {
                // Placed worms lie dormant until they see the player.
                let dormant = matches!(state, Worm::Emerge { .. })
                    && enemy.origin == SpawnOrigin::Placed
                    && !sees;
                let (next, action) = if dormant {
                    (state, Action::Idle)
                } else {
                    state.step(&senses, &stats)
                };
                *brain = Brain::Worm(next);
                match action {
                    Action::Approach => {
                        desired = swarm_dir(&swarm, pos, player, sees && dist < 5.0) * speed;
                    }
                    Action::Retreat => {
                        desired = (pos - player).normalize_or_zero() * speed * 0.6;
                    }
                    Action::Strike if enemy.cooldown <= 0.0 && view.alive => {
                        hurt.write(DamagePlayer::hit(stats.damage, sim.cur));
                        sfx.write(PlaySfx::at(Sfx::WormBite, sim.cur).gain(0.9));
                        enemy.cooldown = tune.enemies.melee_cooldown;
                    }
                    _ => {}
                }
                enemy.voice -= dt;
                if enemy.voice <= 0.0 && !dormant {
                    enemy.voice = rng.0.range(1.2, 3.5);
                    if dist < 22.0 {
                        let pitch = rng.0.range(0.85, 1.2);
                        sfx.write(
                            PlaySfx::at(Sfx::WormChitter, sim.cur)
                                .gain(0.55)
                                .pitch(pitch),
                        );
                    }
                }
            }
        }

        // Separation keeps the swarm from collapsing into one blob.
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
            .add_systems(Startup, visuals::setup_assets)
            .add_systems(
                FixedUpdate,
                (spawn_enemies, update_swarm_field, think)
                    .chain()
                    .in_set(SimSet::Enemies),
            )
            .add_systems(FixedUpdate, resolve_damage.in_set(SimSet::Resolve))
            .add_systems(
                Update,
                (visuals::animate_bodies, visuals::hit_flash)
                    .in_set(FrameSet::Visual)
                    .after(crate::common::InterpolateSet),
            )
            .add_systems(OnExit(InRun), clear_swarm);
    }
}

fn clear_swarm(mut swarm: ResMut<Swarm>) {
    swarm.field = None;
}
