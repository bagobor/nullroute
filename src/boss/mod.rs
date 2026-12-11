//! The zero-day: the boss in RING 0. Its decisions live in `rules::boss::Mind`; this
//! plugin turns them into bolts, summons, teleports, charges and arena hazards, takes its
//! damage, plays its death and ends the run in victory.

mod visuals;

use crate::audio::AmbienceCue;
use crate::common::{
    DamageEnemy, DamagePlayer, EnemyKilled, Explosion, Hittable, Impact, ImpactKind, LevelGrid,
    PlaySfx, PlayerView, ScanField, SectorScoped, Sfx, SimPos, SpawnEnemy, SpawnOrigin, Trauma,
};
use crate::config::Tune;
use crate::enemies::Enemy;
use crate::enemies::hazards::{CHEST, FireBolt};
use crate::level::{CurrentSector, Run, SpawnBoss};
use crate::rules::boss::{self, Act, Mind, Phase};
use crate::rules::combat::{DamageOutcome, Health};
use crate::rules::grid::Grid;
use crate::rules::level_data::MarkerKind;
use crate::rules::rng::Rng;
use crate::rules::spawn::EnemyKind;
use crate::state::{AppState, InRun, SimSet};
use bevy::prelude::*;

/// Height the boss floats at (m).
pub const HOVER: f32 = 2.4;
/// Seconds the death lasts (explosions) before the run is won.
const DEATH_TIME: f32 = 3.0;
/// Seconds between explosions while it dies.
const DEATH_POP: f32 = 0.22;
/// Seconds of quiet between the boss dying and the victory screen.
const VICTORY_DELAY: f32 = 1.5;
/// Teleport destinations: this far from the player (m)…
const TELEPORT_RANGE: (f32, f32) = (7.0, 14.0);
/// …and at least this far from the arena centre's edge of play (cells from walls).
const TELEPORT_WALL_CLEARANCE: i32 = 2;
/// A charge stops when it covers less than this fraction of its step (it hit a wall).
const CHARGE_BLOCKED: f32 = 0.4;
/// The boss drifts back to the centre at this speed when not charging (m/s).
const DRIFT_SPEED: f32 = 2.5;
/// A volley leaves the boss from this far out (m), so bolts do not start inside it.
const VOLLEY_MUZZLE: f32 = 1.4;
/// Hit-flash time (s).
const FLASH_TIME: f32 = 0.1;

/// What the boss is doing with its body.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Motion {
    /// Holding position (centre, or where it teleported).
    Hold,
    /// Charging along `dir` for `t` more seconds.
    Dash {
        /// Unit direction on the floor.
        dir: Vec2,
        /// Seconds left.
        t: f32,
    },
}

/// The zero-day.
#[derive(Component, Debug)]
pub struct ZeroDay {
    /// Its decisions.
    pub mind: Mind,
    /// Integrity.
    pub hp: Health,
    /// Arena centre (where the boss spawned).
    pub centre: Vec3,
    /// Seconds of hit flash left.
    pub flash: f32,
    /// Seconds a scan keeps it fully visible.
    pub tagged: f32,
    /// Seconds of death left; `None` while alive.
    pub dying: Option<f32>,
    motion: Motion,
    pop: f32,
}

impl ZeroDay {
    /// True during the wind-up before a charge (the tell).
    pub fn winding_up(&self) -> bool {
        matches!(self.mind.charge, boss::Charge::Windup { .. })
    }
}

/// What the HUD shows about the boss.
#[derive(Resource, Debug, Clone, Default)]
pub struct BossView {
    /// A boss is in the sector.
    pub active: bool,
    /// Integrity fraction 0..1.
    pub hp: f32,
    /// Phase name.
    pub phase: &'static str,
    /// Untouchable right now.
    pub shielded: bool,
}

#[derive(Resource, Debug)]
struct BossRng(Rng);

impl Default for BossRng {
    fn default() -> Self {
        Self(Rng::new(0x0DA7_0BAD))
    }
}

fn spawn_boss(
    mut commands: Commands,
    tune: Res<Tune>,
    mut msgs: MessageReader<SpawnBoss>,
    assets: Res<visuals::BossAssets>,
) {
    for m in msgs.read() {
        let at = m.pos + Vec3::Y * HOVER;
        let e = commands
            .spawn((
                ZeroDay {
                    mind: Mind::new(&tune.boss),
                    hp: Health::full(tune.boss.hp),
                    centre: m.pos,
                    flash: 0.0,
                    tagged: 0.0,
                    dying: None,
                    motion: Motion::Hold,
                    pop: 0.0,
                },
                SimPos::at(at),
                Transform::from_translation(at),
                Visibility::default(),
                Hittable {
                    radius: tune.boss.radius,
                    center_y: 0.0,
                },
                SectorScoped,
                DespawnOnExit(InRun),
            ))
            .id();
        visuals::attach(&mut commands, e, &assets);
        visuals::spawn_arena(&mut commands, m.pos, &assets);
    }
}

/// Picks a teleport destination: open floor at range from the player, clear of walls.
fn teleport_spot(grid: &Grid, player: Vec2, rng: &mut Rng) -> Option<Vec2> {
    let mut spots = Vec::new();
    let c = TELEPORT_WALL_CLEARANCE;
    for y in 0..grid.h {
        for x in 0..grid.w {
            let cell = IVec2::new(x, y);
            let clear =
                (-c..=c).all(|dy| (-c..=c).all(|dx| !grid.blocks_move(cell + IVec2::new(dx, dy))));
            if !clear {
                continue;
            }
            let p = Grid::center(cell);
            let d = p.distance(player);
            if d >= TELEPORT_RANGE.0 && d <= TELEPORT_RANGE.1 {
                spots.push(p);
            }
        }
    }
    (!spots.is_empty()).then(|| spots[rng.index(spots.len())])
}

/// Everything the boss's mind writes.
#[derive(bevy::ecs::system::SystemParam)]
struct BossOut<'w> {
    bolts: MessageWriter<'w, FireBolt>,
    spawns: MessageWriter<'w, SpawnEnemy>,
    hurt: MessageWriter<'w, DamagePlayer>,
    sfx: MessageWriter<'w, PlaySfx>,
    trauma: MessageWriter<'w, Trauma>,
    ambience: MessageWriter<'w, AmbienceCue>,
    blasts: MessageWriter<'w, Explosion>,
}

/// Runs the boss: its mind, its body and the arena's hazards.
#[allow(clippy::too_many_arguments)]
fn think(
    time: Res<Time>,
    tune: Res<Tune>,
    view: Res<PlayerView>,
    scan: Res<ScanField>,
    grid: Res<LevelGrid>,
    current: Option<Res<CurrentSector>>,
    mut rng: ResMut<BossRng>,
    mut q: Query<(&mut ZeroDay, &mut SimPos)>,
    mut out: BossOut,
) {
    let BossOut {
        bolts,
        spawns,
        hurt,
        sfx,
        trauma,
        ambience,
        blasts,
    } = &mut out;
    let dt = time.delta_secs();
    let t = &tune.boss;
    let player = Vec2::new(view.pos.x, view.pos.z);
    for (mut boss, mut sim) in &mut q {
        boss.flash = (boss.flash - dt).max(0.0);
        boss.tagged = if scan.reveals(sim.cur) {
            tune.scan.tag_time
        } else {
            (boss.tagged - dt).max(0.0)
        };
        if boss.dying.is_some() || !view.alive {
            continue;
        }
        let here = Vec2::new(sim.cur.x, sim.cur.z);
        let hp = boss.hp.hp;
        let max = boss.hp.max;
        for act in boss.mind.step(dt, hp, max, t) {
            match act {
                Act::Roar(phase) => {
                    sfx.write(PlaySfx::at(Sfx::BossRoar, sim.cur));
                    sfx.write(PlaySfx::ui(Sfx::BossPhase));
                    trauma.write(Trauma(0.7));
                    let tension = match phase {
                        Phase::Signature => 0.5,
                        Phase::Escalation => 0.8,
                        Phase::Payload => 1.0,
                    };
                    ambience.write(AmbienceCue::Tension(tension));
                    // A shockwave that clears the summons; the player only feels it.
                    blasts.write(Explosion {
                        pos: sim.cur,
                        radius: 8.0,
                        damage: 0.0,
                        hurts_player: false,
                    });
                    boss.motion = Motion::Hold;
                    info!("zero-day: {}", phase.label());
                }
                Act::Volley { count, offset } => {
                    let gap = std::f32::consts::TAU / count as f32;
                    for i in 0..count {
                        let a = offset + gap * i as f32;
                        let dir = Vec3::new(a.cos(), 0.0, a.sin());
                        let from = Vec3::new(sim.cur.x, CHEST, sim.cur.z) + dir * VOLLEY_MUZZLE;
                        bolts.write(FireBolt {
                            from,
                            target: from + dir * 10.0,
                            speed: t.projectile_speed,
                            damage: t.projectile_damage,
                            spread: Vec2::ZERO,
                        });
                    }
                    sfx.write(PlaySfx::at(Sfx::EnemyShot, sim.cur).pitch(0.6).gain(1.2));
                }
                Act::Summon(n) => {
                    let vents: Vec<Vec2> = current
                        .as_ref()
                        .map(|c| c.def.cells_of(MarkerKind::Vent))
                        .unwrap_or_default()
                        .into_iter()
                        .map(Grid::center)
                        .collect();
                    if vents.is_empty() {
                        continue;
                    }
                    for i in 0..n as usize {
                        let v = vents[(i + rng.0.index(vents.len())) % vents.len()];
                        let p = v + rng.0.in_disc() * 0.6;
                        spawns.write(SpawnEnemy {
                            kind: EnemyKind::Worm,
                            pos: Vec3::new(p.x, 0.0, p.y),
                            as_terminal: false,
                            origin: SpawnOrigin::Boss,
                        });
                    }
                }
                Act::Teleport => {
                    if let Some(p) = teleport_spot(&grid.0, player, &mut rng.0) {
                        sfx.write(PlaySfx::at(Sfx::Teleport, sim.cur));
                        let to = Vec3::new(p.x, HOVER, p.y);
                        sim.cur = to;
                        sim.prev = to;
                        sfx.write(PlaySfx::at(Sfx::Teleport, to).pitch(1.3));
                    }
                }
                Act::FloorShift(_) => {
                    sfx.write(PlaySfx::ui(Sfx::Lock).gain(0.7).pitch(0.6));
                }
                Act::ChargeWindup => {
                    sfx.write(PlaySfx::at(Sfx::BossRoar, sim.cur).pitch(1.6).gain(0.8));
                }
                Act::Charge => {
                    let dir = (player - here).normalize_or(Vec2::X);
                    boss.motion = Motion::Dash {
                        dir,
                        t: t.charge_time,
                    };
                    trauma.write(Trauma(0.3));
                }
            }
        }
        // Body.
        let radius = t.radius * 0.6;
        match boss.motion {
            Motion::Dash { dir, t: left } => {
                let want = dir * t.charge_speed * dt;
                let next = grid.0.move_circle(here, want, radius);
                let moved = (next - here).length();
                sim.cur = Vec3::new(next.x, HOVER, next.y);
                let contact = next.distance(player) <= t.radius + tune.player.radius;
                if contact {
                    hurt.write(DamagePlayer::hit(t.charge_damage, sim.cur));
                    trauma.write(Trauma(0.6));
                }
                let left = left - dt;
                boss.motion = if contact || left <= 0.0 || moved < want.length() * CHARGE_BLOCKED {
                    if moved < want.length() * CHARGE_BLOCKED {
                        sfx.write(PlaySfx::at(Sfx::ImpactWall, sim.cur).pitch(0.4));
                        trauma.write(Trauma(0.4));
                    }
                    Motion::Hold
                } else {
                    Motion::Dash { dir, t: left }
                };
            }
            Motion::Hold => {
                // The first and last phases hold the centre; escalation stays put.
                if boss.mind.phase != Phase::Escalation {
                    let centre = Vec2::new(boss.centre.x, boss.centre.z);
                    let to = centre - here;
                    let step = to.clamp_length_max(DRIFT_SPEED * dt);
                    let next = grid.0.move_circle(here, step, radius);
                    sim.cur = Vec3::new(next.x, HOVER, next.y);
                }
            }
        }
        // Arena hazards.
        let offset = player - Vec2::new(boss.centre.x, boss.centre.z);
        let dps = boss::arena_dps(&boss.mind, offset, t);
        if dps > 0.0 {
            hurt.write(DamagePlayer::drain(dps * dt));
        }
    }
}

/// Applies hits to the boss and starts its death.
#[allow(clippy::too_many_arguments)]
fn take_damage(
    mut msgs: MessageReader<DamageEnemy>,
    mut q: Query<(Entity, &mut ZeroDay, &SimPos)>,
    mut impacts: MessageWriter<Impact>,
    mut sfx: MessageWriter<PlaySfx>,
    mut trauma: MessageWriter<Trauma>,
) {
    let hits: Vec<DamageEnemy> = msgs.read().copied().collect();
    for (e, mut boss, sim) in &mut q {
        if boss.dying.is_some() {
            continue;
        }
        for m in hits.iter().filter(|m| m.target == e) {
            if boss.mind.invulnerable() {
                impacts.write(Impact {
                    point: m.point,
                    normal: -m.dir,
                    kind: ImpactKind::World,
                    scale: 1.2,
                });
                sfx.write(PlaySfx::at(Sfx::Denied, m.point).gain(0.5));
                continue;
            }
            boss.flash = FLASH_TIME;
            if boss.hp.damage(m.amount) == DamageOutcome::Killed {
                boss.dying = Some(DEATH_TIME);
                sfx.write(PlaySfx::ui(Sfx::BossPhase).pitch(0.5));
                sfx.write(PlaySfx::at(Sfx::BossRoar, sim.cur).pitch(0.7).gain(1.4));
                trauma.write(Trauma(1.0));
                break;
            }
        }
    }
}

/// The death: a string of explosions, then the run is won.
#[allow(clippy::too_many_arguments)]
fn die(
    mut commands: Commands,
    time: Res<Time>,
    mut rng: ResMut<BossRng>,
    mut run: ResMut<Run>,
    mut q: Query<(Entity, &mut ZeroDay, &SimPos)>,
    enemies: Query<Entity, With<Enemy>>,
    mut blasts: MessageWriter<Explosion>,
    mut killed: MessageWriter<EnemyKilled>,
    mut trauma: MessageWriter<Trauma>,
    mut purge: MessageWriter<DamageEnemy>,
) {
    let dt = time.delta_secs();
    for (e, mut boss, sim) in &mut q {
        let Some(left) = boss.dying else { continue };
        if left >= DEATH_TIME {
            // Everything it summoned goes with it.
            for enemy in &enemies {
                purge.write(DamageEnemy {
                    target: enemy,
                    amount: f32::MAX,
                    point: sim.cur,
                    dir: Vec3::Y,
                    knockback: 0.0,
                });
            }
        }
        let left = left - dt;
        boss.pop -= dt;
        if boss.pop <= 0.0 {
            boss.pop = DEATH_POP;
            let off = rng.0.in_disc() * 1.8;
            blasts.write(Explosion {
                pos: sim.cur + Vec3::new(off.x, rng.0.signed() * 1.2, off.y),
                radius: 3.0,
                damage: 0.0,
                hurts_player: false,
            });
            trauma.write(Trauma(0.25));
        }
        if left <= 0.0 {
            blasts.write(Explosion {
                pos: sim.cur,
                radius: 9.0,
                damage: 0.0,
                hurts_player: false,
            });
            killed.write(EnemyKilled {
                kind: None,
                pos: sim.cur,
            });
            run.boss_defeated = true;
            commands.entity(e).despawn();
        } else {
            boss.dying = Some(left);
        }
    }
}

/// Moves to the victory screen a beat after the boss is gone.
fn victory(
    time: Res<Time>,
    run: Res<Run>,
    mut wait: Local<f32>,
    mut next: ResMut<NextState<AppState>>,
) {
    if !run.boss_defeated {
        *wait = 0.0;
        return;
    }
    *wait += time.delta_secs();
    if *wait >= VICTORY_DELAY {
        *wait = 0.0;
        next.set(AppState::Victory);
    }
}

fn publish(q: Query<&ZeroDay>, mut view: ResMut<BossView>) {
    *view = match q.iter().next() {
        Some(b) => BossView {
            active: true,
            hp: b.hp.fraction(),
            phase: b.mind.phase.label(),
            shielded: b.mind.invulnerable(),
        },
        None => BossView::default(),
    };
}

/// The zero-day boss.
pub struct BossPlugin;

impl Plugin for BossPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BossView>()
            .init_resource::<BossRng>()
            .add_message::<AmbienceCue>()
            .add_systems(Startup, visuals::setup)
            .add_systems(
                FixedUpdate,
                think
                    .in_set(SimSet::Enemies)
                    .run_if(resource_exists::<LevelGrid>),
            )
            .add_systems(
                FixedUpdate,
                (take_damage, die).chain().in_set(SimSet::Resolve),
            )
            .add_systems(FixedUpdate, victory.in_set(SimSet::Outcome))
            .add_systems(
                Update,
                (
                    spawn_boss,
                    publish,
                    visuals::animate,
                    visuals::animate_arena,
                )
                    .chain()
                    .run_if(in_state(AppState::Playing)),
            );
    }
}
