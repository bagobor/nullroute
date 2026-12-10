//! The four countermeasures: PING (sidearm), FRAG (spread), CHECKSUM (charged pierce)
//! and QUARANTINE (area denial). Firing runs in the fixed step; view models animate per
//! frame.

pub mod models;

use crate::common::{
    DamageEnemy, Hittable, Impact, ImpactKind, LevelGrid, PlaySfx, PlayerView, Recoil,
    SectorScoped, Sfx, ShotFired, ShotTrace, SimPos, SlowZone, Trauma, Vitals,
};
use crate::config::Tune;
use crate::level::EnterSector;
use crate::player::PlayerInput;
use crate::rules::combat::{
    self, FireClock, WeaponSlot, charge_fraction, charged_damage, falloff_damage,
};
use crate::rules::energy::Magazine;
use crate::rules::rng::Rng;
use crate::state::{AppState, FrameSet, InRun, SimSet};
use bevy::prelude::*;

/// Everything a shot can announce, grouped to keep the system signature readable.
type FireWriters<'w> = (
    MessageWriter<'w, ShotFired>,
    MessageWriter<'w, ShotTrace>,
    MessageWriter<'w, DamageEnemy>,
    MessageWriter<'w, Impact>,
    MessageWriter<'w, PlaySfx>,
    MessageWriter<'w, Recoil>,
    MessageWriter<'w, Trauma>,
);

/// Seconds to lower one weapon and raise the next.
pub const SWITCH_TIME: f32 = 0.28;

/// The player's weapons.
#[derive(Resource, Debug, Clone)]
pub struct Arsenal {
    /// Equipped slot.
    pub current: WeaponSlot,
    /// Slot before the last switch (quick swap).
    pub previous: WeaponSlot,
    /// Fire clocks per slot.
    pub clocks: [FireClock; 4],
    /// The sidearm's regenerating buffer.
    pub magazine: Magazine,
    /// CHECKSUM charge time held (s), `None` when not charging.
    pub charge: Option<f32>,
    /// Seconds left in a weapon switch.
    pub switching: f32,
    /// Seconds since the last shot (view-model kick).
    pub since_shot: f32,
    /// Kick strength of the last shot (m).
    pub last_kick: f32,
    /// Shot counter (recoil pattern and RNG stream).
    pub shots: u32,
    rng: Rng,
}

impl Arsenal {
    /// A fresh arsenal holding the sidearm.
    pub fn new(tune: &Tune) -> Self {
        Self {
            current: WeaponSlot::Ping,
            previous: WeaponSlot::Ping,
            clocks: Default::default(),
            magazine: Magazine::full(tune.weapons.ping.magazine),
            charge: None,
            switching: 0.0,
            since_shot: 10.0,
            last_kick: 0.0,
            shots: 0,
            rng: Rng::new(0x000A_55E7),
        }
    }

    /// Switches to `slot` (as if selected), unless it is already equipped.
    pub fn request(&mut self, slot: WeaponSlot) {
        if slot != self.current {
            self.previous = self.current;
            self.current = slot;
            self.switching = SWITCH_TIME;
            self.charge = None;
        }
    }

    /// Charge fraction 0..1 for the view model.
    pub fn charge_fraction(&self, tune: &Tune) -> f32 {
        self.charge
            .map_or(0.0, |c| charge_fraction(&tune.weapons.checksum, c))
    }
}

/// A QUARANTINE canister in flight.
#[derive(Component, Debug, Clone, Copy)]
pub struct Canister {
    /// Velocity.
    pub vel: Vec3,
    /// Seconds alive.
    pub age: f32,
}

/// A deployed quarantine cell.
#[derive(Component, Debug, Clone, Copy)]
pub struct QuarantineField {
    /// Seconds left.
    pub life: f32,
    /// Total lifetime.
    pub total: f32,
}

fn reset_arsenal(mut commands: Commands, tune: Res<Tune>) {
    commands.insert_resource(Arsenal::new(&tune));
}

fn on_enter_sector(
    mut msgs: MessageReader<EnterSector>,
    mut arsenal: ResMut<Arsenal>,
    vitals: Res<Vitals>,
    tune: Res<Tune>,
) {
    if msgs.read().last().is_none() {
        return;
    }
    arsenal.magazine = Magazine::full(tune.weapons.ping.magazine);
    arsenal.charge = None;
    if !vitals.owned[arsenal.current.index()] {
        arsenal.current = WeaponSlot::Ping;
    }
}

fn switch_weapons(
    time: Res<Time>,
    input: Res<PlayerInput>,
    vitals: Res<Vitals>,
    mut arsenal: ResMut<Arsenal>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    arsenal.switching = (arsenal.switching - time.delta_secs()).max(0.0);
    let mut want = input.select.and_then(WeaponSlot::from_index);
    if input.cycle != 0 {
        let mut i = arsenal.current.index() as i32;
        for _ in 0..4 {
            i = (i + input.cycle.signum()).rem_euclid(4);
            if vitals.owned[i as usize] {
                break;
            }
        }
        want = WeaponSlot::from_index(i as usize);
    }
    if let Some(slot) = want
        && slot != arsenal.current
        && vitals.owned[slot.index()]
    {
        arsenal.previous = arsenal.current;
        arsenal.current = slot;
        arsenal.switching = SWITCH_TIME;
        arsenal.charge = None;
        sfx.write(PlaySfx::ui(Sfx::UiMove).gain(0.6).pitch(0.8));
    }
}

/// Everything a shot needs to resolve.
struct ShotCtx<'a> {
    grid: &'a LevelGrid,
    targets: &'a [(Entity, Vec3, f32)],
}

/// Resolves one hitscan ray. Returns the end point.
#[allow(clippy::too_many_arguments)]
fn hitscan(
    ctx: &ShotCtx,
    origin: Vec3,
    dir: Vec3,
    range: f32,
    pierce: bool,
    damage_at: impl Fn(f32) -> f32,
    knockback: f32,
    scale: f32,
    dmg: &mut MessageWriter<DamageEnemy>,
    impacts: &mut MessageWriter<Impact>,
) -> Vec3 {
    let wall = ctx.grid.raycast(origin, dir, range);
    let wall_dist = wall.map_or(range, |h| h.dist);
    let mut hits: Vec<(f32, Entity, Vec3)> = ctx
        .targets
        .iter()
        .filter_map(|&(e, c, r)| {
            combat::ray_sphere(origin, dir, c, r, wall_dist).map(|t| (t, e, c))
        })
        .collect();
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    if !pierce {
        hits.truncate(1);
    }
    for &(t, e, _) in &hits {
        let p = origin + dir * t;
        dmg.write(DamageEnemy {
            target: e,
            amount: damage_at(t),
            point: p,
            dir,
            knockback,
        });
        impacts.write(Impact {
            point: p,
            normal: -dir,
            kind: ImpactKind::Enemy,
            scale,
        });
    }
    if let (false, Some(&(t, _, _))) = (pierce, hits.first()) {
        return origin + dir * t;
    }
    if let Some(h) = wall {
        impacts.write(Impact {
            point: h.point,
            normal: h.normal,
            kind: ImpactKind::World,
            scale,
        });
        h.point
    } else {
        origin + dir * range
    }
}

/// Approximate muzzle position in the world for tracers and projectiles.
fn muzzle_world(view: &PlayerView) -> Vec3 {
    let fwd = view.forward;
    let right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = right.cross(fwd);
    view.eye + fwd * 0.55 + right * 0.16 - up * 0.13
}

#[allow(clippy::too_many_arguments)]
fn fire(
    mut commands: Commands,
    time: Res<Time>,
    tune: Res<Tune>,
    input: Res<PlayerInput>,
    view: Res<PlayerView>,
    grid: Option<Res<LevelGrid>>,
    mut vitals: ResMut<Vitals>,
    mut arsenal: ResMut<Arsenal>,
    targets: Query<(Entity, &SimPos, &Hittable)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut writers: FireWriters,
) {
    let Some(grid) = grid else { return };
    let dt = time.delta_secs();
    let now = time.elapsed_secs_f64();
    arsenal.since_shot += dt;
    let ping = tune.weapons.ping.clone();
    arsenal.magazine.tick(dt, &ping);
    if arsenal.switching > 0.0 || !view.alive {
        return;
    }
    let slot = arsenal.current;
    let w = tune.weapon(slot).clone();
    let list: Vec<(Entity, Vec3, f32)> = targets
        .iter()
        .map(|(e, s, h)| (e, s.cur + Vec3::Y * h.center_y, h.radius))
        .collect();
    let ctx = ShotCtx {
        grid: &grid,
        targets: &list,
    };
    let (shot_w, trace_w, dmg_w, impact_w, sfx_w, recoil_w, trauma_w) = &mut writers;
    let fwd = view.forward;
    let right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = right.cross(fwd);
    let muzzle = muzzle_world(&view);

    // Shots that went off this tick: (charge, sound). Feedback is applied after.
    let mut fired: Vec<(f32, Sfx)> = Vec::new();

    match slot {
        WeaponSlot::Ping => {
            let due = arsenal.clocks[0].shots_due(now, w.fire_interval as f64, input.fire_held, 2);
            for _ in 0..due {
                if !arsenal.magazine.take() {
                    if input.fire_pressed {
                        sfx_w.write(PlaySfx::ui(Sfx::DryFire));
                    }
                    break;
                }
                let disc = arsenal.rng.in_disc();
                let dir = combat::spread_dir(fwd, right, up, w.spread_deg, disc);
                let end = hitscan(
                    &ctx,
                    view.eye,
                    dir,
                    w.range,
                    false,
                    |_| w.damage,
                    w.knockback,
                    1.0,
                    dmg_w,
                    impact_w,
                );
                trace_w.write(ShotTrace {
                    from: muzzle,
                    to: end,
                    slot,
                });
                fired.push((1.0, Sfx::Ping));
            }
        }
        WeaponSlot::Frag => {
            let due = arsenal.clocks[1].shots_due(now, w.fire_interval as f64, input.fire_held, 1);
            if due > 0 {
                if vitals.cycles.try_spend(w.cost) {
                    for _ in 0..w.pellets {
                        let disc = arsenal.rng.in_disc();
                        let dir = combat::spread_dir(fwd, right, up, w.spread_deg, disc);
                        let end = hitscan(
                            &ctx,
                            view.eye,
                            dir,
                            w.range,
                            false,
                            |d| falloff_damage(&w, d),
                            w.knockback / w.pellets.max(1) as f32,
                            0.7,
                            dmg_w,
                            impact_w,
                        );
                        trace_w.write(ShotTrace {
                            from: muzzle,
                            to: end,
                            slot,
                        });
                    }
                    fired.push((1.0, Sfx::Frag));
                } else {
                    if input.fire_pressed {
                        sfx_w.write(PlaySfx::ui(Sfx::Denied).gain(0.6));
                    }
                    arsenal.clocks[1].delay_from(now, 0.3);
                }
            }
        }
        WeaponSlot::Checksum => {
            if let Some(c) = arsenal.charge {
                arsenal.charge = Some(c + dt);
            }
            if input.fire_pressed && arsenal.charge.is_none() && arsenal.clocks[2].ready(now) {
                if vitals.cycles.can_afford(w.cost) {
                    arsenal.charge = Some(0.0);
                    sfx_w.write(PlaySfx::ui(Sfx::Charge).gain(0.7));
                } else {
                    sfx_w.write(PlaySfx::ui(Sfx::Denied).gain(0.6));
                }
            }
            if let Some(held) = arsenal.charge
                && !input.fire_held
            {
                arsenal.charge = None;
                if vitals.cycles.try_spend(w.cost) {
                    let charge = charge_fraction(&w, held);
                    let end = hitscan(
                        &ctx,
                        view.eye,
                        fwd,
                        w.range,
                        w.pierce,
                        |_| charged_damage(&w, charge),
                        w.knockback * (0.4 + 0.6 * charge),
                        1.6 + charge,
                        dmg_w,
                        impact_w,
                    );
                    trace_w.write(ShotTrace {
                        from: muzzle,
                        to: end,
                        slot,
                    });
                    fired.push((charge, Sfx::Checksum));
                    arsenal.clocks[2].delay_from(now, w.fire_interval as f64);
                }
            }
        }
        WeaponSlot::Quarantine => {
            let due = arsenal.clocks[3].shots_due(now, w.fire_interval as f64, input.fire_held, 1);
            if due > 0 {
                if vitals.cycles.try_spend(w.cost) {
                    let vel = (fwd + Vec3::Y * 0.12).normalize() * w.projectile_speed;
                    let mesh = meshes.add(Cuboid::new(0.22, 0.22, 0.22));
                    let mat = materials.add(StandardMaterial {
                        base_color: Color::BLACK,
                        emissive: crate::common::glow(2.0, 6.0, 7.0),
                        ..default()
                    });
                    commands.spawn((
                        Canister { vel, age: 0.0 },
                        SimPos::at(muzzle),
                        Transform::from_translation(muzzle),
                        Mesh3d(mesh),
                        MeshMaterial3d(mat),
                        SectorScoped,
                        DespawnOnExit(InRun),
                    ));
                    fired.push((1.0, Sfx::QuarantineLaunch));
                } else {
                    if input.fire_pressed {
                        sfx_w.write(PlaySfx::ui(Sfx::Denied).gain(0.6));
                    }
                    arsenal.clocks[3].delay_from(now, 0.3);
                }
            }
        }
    }
    for (charge, sound) in fired {
        let side = if arsenal.shots.is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        arsenal.shots += 1;
        arsenal.since_shot = 0.0;
        arsenal.last_kick = w.kick * (0.5 + 0.5 * charge);
        let jitter = arsenal.rng.range(0.4, 1.0);
        recoil_w.write(Recoil {
            pitch: w.recoil_pitch * (0.6 + 0.4 * charge),
            yaw: w.recoil_yaw * side * jitter,
        });
        trauma_w.write(Trauma(w.trauma * (0.5 + 0.5 * charge)));
        let pitch = arsenal.rng.range(0.96, 1.04);
        sfx_w.write(PlaySfx::ui(sound).gain(0.9).pitch(pitch));
        shot_w.write(ShotFired {
            slot,
            muzzle,
            dir: fwd,
            charge,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn canisters(
    mut commands: Commands,
    time: Res<Time>,
    tune: Res<Tune>,
    grid: Option<Res<LevelGrid>>,
    mut q: Query<(Entity, &mut Canister, &mut SimPos), Without<Hittable>>,
    targets: Query<(&SimPos, &Hittable)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut sfx: MessageWriter<PlaySfx>,
    mut impacts: MessageWriter<Impact>,
) {
    let Some(grid) = grid else { return };
    let dt = time.delta_secs();
    let w = &tune.weapons.quarantine;
    for (e, mut can, mut sim) in &mut q {
        can.age += dt;
        can.vel.y -= 9.0 * dt;
        let from = sim.cur;
        let step = can.vel * dt;
        let len = step.length();
        let dir = step / len.max(1e-6);
        let mut hit: Option<Vec3> = grid
            .raycast(from, dir, len)
            .map(|h| h.point + h.normal * 0.15);
        for (s, h) in &targets {
            if combat::ray_sphere(from, dir, s.cur + Vec3::Y * h.center_y, h.radius, len).is_some()
            {
                hit = Some(s.cur);
            }
        }
        if hit.is_none() && can.age > 3.0 {
            hit = Some(from);
        }
        match hit {
            None => sim.cur = from + step,
            Some(p) => {
                commands.entity(e).despawn();
                let at = Vec3::new(p.x, 0.0, p.z);
                sfx.write(PlaySfx::at(Sfx::QuarantineDeploy, at));
                impacts.write(Impact {
                    point: p,
                    normal: Vec3::Y,
                    kind: ImpactKind::World,
                    scale: 2.0,
                });
                let mat = materials.add(StandardMaterial {
                    base_color: Color::linear_rgba(0.2, 0.8, 1.0, 0.06),
                    alpha_mode: AlphaMode::Add,
                    unlit: true,
                    cull_mode: None,
                    ..default()
                });
                commands
                    .spawn((
                        QuarantineField {
                            life: w.field_time,
                            total: w.field_time,
                        },
                        SlowZone {
                            radius: w.field_radius,
                            slow: w.field_slow,
                        },
                        Transform::from_translation(at),
                        Visibility::default(),
                        SectorScoped,
                        DespawnOnExit(InRun),
                    ))
                    .with_children(|c| {
                        // A cage of light: the quarantine cell.
                        let r = w.field_radius;
                        c.spawn((
                            Mesh3d(meshes.add(Cylinder::new(r, 2.4))),
                            MeshMaterial3d(mat.clone()),
                            Transform::from_xyz(0.0, 1.2, 0.0),
                        ));
                        let bar = meshes.add(Cuboid::new(0.04, 2.4, 0.04));
                        let bar_mat = materials.add(StandardMaterial {
                            base_color: Color::BLACK,
                            emissive: crate::common::glow(0.6, 3.0, 4.0),
                            ..default()
                        });
                        for i in 0..12 {
                            let a = i as f32 / 12.0 * std::f32::consts::TAU;
                            c.spawn((
                                Mesh3d(bar.clone()),
                                MeshMaterial3d(bar_mat.clone()),
                                Transform::from_xyz(a.cos() * r, 1.2, a.sin() * r),
                            ));
                        }
                    });
            }
        }
    }
}

fn quarantine_fields(
    mut commands: Commands,
    time: Res<Time>,
    tune: Res<Tune>,
    mut fields: Query<(Entity, &mut QuarantineField, &Transform, &SlowZone)>,
    targets: Query<(Entity, &SimPos, &Hittable)>,
    mut dmg: MessageWriter<DamageEnemy>,
) {
    let dt = time.delta_secs();
    for (e, mut f, tf, zone) in &mut fields {
        f.life -= dt;
        if f.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        for (target, s, h) in &targets {
            let d = Vec2::new(s.cur.x - tf.translation.x, s.cur.z - tf.translation.z).length();
            if d <= zone.radius + h.radius * 0.5 {
                dmg.write(DamageEnemy {
                    target,
                    amount: tune.weapons.quarantine.field_dps * dt,
                    point: s.cur + Vec3::Y * h.center_y,
                    dir: Vec3::ZERO,
                    knockback: 0.0,
                });
            }
        }
    }
}

fn field_visuals(
    time: Res<Time>,
    fields: Query<(&QuarantineField, &Children)>,
    mut tfs: Query<&mut Transform>,
) {
    let t = time.elapsed_secs();
    for (f, kids) in &fields {
        let k = (f.life / 0.4).min(1.0) * ((f.total - f.life) / 0.25).min(1.0);
        for (i, kid) in kids.iter().enumerate() {
            if let Ok(mut tf) = tfs.get_mut(kid) {
                let flick = 1.0 + 0.04 * (t * 23.0 + i as f32).sin();
                tf.scale = Vec3::new(1.0, k.max(0.01) * flick, 1.0);
            }
        }
    }
}

/// Weapons, projectiles and view models.
pub struct WeaponsPlugin;

impl Plugin for WeaponsPlugin {
    fn build(&self, app: &mut App) {
        let tune = app.world().resource::<Tune>().clone();
        app.insert_resource(Arsenal::new(&tune))
            .add_systems(OnEnter(InRun), reset_arsenal)
            .add_systems(
                FixedUpdate,
                (switch_weapons, fire, canisters, quarantine_fields)
                    .chain()
                    .in_set(SimSet::Weapons),
            )
            .add_systems(
                Update,
                (on_enter_sector, field_visuals).run_if(in_state(AppState::Playing)),
            )
            .add_systems(Update, models::animate_view_model.in_set(FrameSet::Visual))
            .add_observer(models::build_view_models);
    }
}
