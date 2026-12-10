//! Visual effects: tracers, impact sparks, death bursts, kill hit-stop. The full-screen
//! glitch pass lives in [`post`].

pub mod post;

use crate::common::{EnemyKilled, Explosion, Impact, ImpactKind, SectorScoped, ShotTrace};
use crate::config::{Settings, Tune};
use crate::rules::combat::WeaponSlot;
use crate::rules::rng::Rng;
use crate::state::{AppState, InRun};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// Most particles alive at once.
const MAX_PARTICLES: usize = 500;

/// Shared effect assets.
#[derive(Resource, Debug, Clone)]
pub struct FxAssets {
    cube: Handle<Mesh>,
    spark: Handle<StandardMaterial>,
    corrupt: Handle<StandardMaterial>,
    tracer: Handle<StandardMaterial>,
    beam: Handle<StandardMaterial>,
}

/// A simple ballistic particle.
#[derive(Component, Debug, Clone, Copy)]
pub struct Particle {
    vel: Vec3,
    life: f32,
    total: f32,
    size: f32,
    gravity: f32,
}

/// A fading tracer.
#[derive(Component, Debug, Clone, Copy)]
pub struct Tracer {
    life: f32,
    total: f32,
    width: f32,
}

/// A short-lived light (death bursts).
#[derive(Component, Debug, Clone, Copy)]
pub struct FlashLight {
    life: f32,
    total: f32,
    peak: f32,
}

/// Real-time hit-stop.
#[derive(Resource, Debug, Default)]
pub struct HitStop {
    left: f32,
}

#[derive(Resource, Debug)]
struct FxRng(Rng);

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let m = crate::level::surface::CORRUPTION_RGB;
    // Unlit materials output base_color directly (HDR, so values above 1 bloom).
    let unlit = |c: LinearRgba| StandardMaterial {
        base_color: c.into(),
        unlit: true,
        ..default()
    };
    commands.insert_resource(FxAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        spark: materials.add(unlit(LinearRgba::rgb(3.0, 5.0, 6.0))),
        corrupt: materials.add(unlit(LinearRgba::rgb(
            m.red * 6.0,
            m.green * 6.0,
            m.blue * 6.0,
        ))),
        tracer: materials.add(unlit(LinearRgba::rgb(2.0, 4.0, 5.0))),
        beam: materials.add(unlit(LinearRgba::rgb(6.0, 12.0, 14.0))),
    });
    commands.insert_resource(FxRng(Rng::new(77)));
}

/// Tracers begin this far along the shot from the muzzle (m).
const TRACER_START: f32 = 0.8;

fn spawn_tracers(mut commands: Commands, mut traces: MessageReader<ShotTrace>, fx: Res<FxAssets>) {
    for t in traces.read() {
        // Start past the muzzle flash: a beam's near end beside the camera would fill
        // the screen.
        let dir = (t.to - t.from).normalize_or_zero();
        let from = t.from + dir * TRACER_START;
        let d = t.to - from;
        let len = d.length();
        if len < 0.2 || d.dot(dir) <= 0.0 {
            continue;
        }
        let (width, life, mat) = match t.slot {
            WeaponSlot::Checksum => (0.035, 0.35, fx.beam.clone()),
            WeaponSlot::Frag => (0.012, 0.05, fx.tracer.clone()),
            _ => (0.018, 0.06, fx.tracer.clone()),
        };
        let mid = from + d * 0.5;
        commands.spawn((
            Tracer {
                life,
                total: life,
                width,
            },
            Mesh3d(fx.cube.clone()),
            MeshMaterial3d(mat),
            Transform::from_translation(mid)
                .looking_to(d / len, Vec3::Y)
                .with_scale(Vec3::new(width, width, len)),
            NotShadowCaster,
            SectorScoped,
            DespawnOnExit(InRun),
        ));
    }
}

/// Particles in a logic-bomb blast.
const BLAST_PARTICLES: usize = 40;
/// Peak blast light (lumens).
const BLAST_LIGHT: f32 = 120000.0;

#[allow(clippy::too_many_arguments)]
fn spawn_particles(
    mut commands: Commands,
    mut impacts: MessageReader<Impact>,
    mut kills: MessageReader<EnemyKilled>,
    mut blasts: MessageReader<Explosion>,
    fx: Res<FxAssets>,
    mut rng: ResMut<FxRng>,
    live: Query<(), With<Particle>>,
    tune: Res<Tune>,
    settings: Res<Settings>,
    mut stop: ResMut<HitStop>,
) {
    let mut budget = MAX_PARTICLES.saturating_sub(live.iter().count());
    let mut burst = |commands: &mut Commands,
                     rng: &mut Rng,
                     at: Vec3,
                     normal: Vec3,
                     n: usize,
                     speed: f32,
                     size: f32,
                     life: f32,
                     mat: &Handle<StandardMaterial>| {
        for _ in 0..n.min(budget) {
            budget -= 1;
            let dir = (normal + Vec3::new(rng.signed(), rng.signed(), rng.signed()) * 0.8)
                .normalize_or(Vec3::Y);
            let l = life * rng.range(0.6, 1.2);
            commands.spawn((
                Particle {
                    vel: dir * speed * rng.range(0.4, 1.2),
                    life: l,
                    total: l,
                    size: size * rng.range(0.6, 1.3),
                    gravity: 9.0,
                },
                Mesh3d(fx.cube.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(at).with_scale(Vec3::splat(size)),
                NotShadowCaster,
                SectorScoped,
                DespawnOnExit(InRun),
            ));
        }
    };
    for i in impacts.read() {
        let (n, mat) = match i.kind {
            ImpactKind::World => ((4.0 * i.scale) as usize, &fx.spark),
            ImpactKind::Enemy => ((5.0 * i.scale) as usize, &fx.corrupt),
        };
        burst(
            &mut commands,
            &mut rng.0,
            i.point,
            i.normal,
            n,
            4.5,
            0.02,
            0.3,
            mat,
        );
    }
    for x in blasts.read() {
        let at = x.pos + Vec3::Y * 0.5;
        burst(
            &mut commands,
            &mut rng.0,
            at,
            Vec3::Y,
            BLAST_PARTICLES,
            x.radius * 1.6,
            0.06,
            0.9,
            &fx.spark,
        );
        burst(
            &mut commands,
            &mut rng.0,
            at,
            Vec3::Y,
            BLAST_PARTICLES / 2,
            x.radius,
            0.09,
            1.1,
            &fx.corrupt,
        );
        let peak = if settings.reduce_effects {
            BLAST_LIGHT * 0.3
        } else {
            BLAST_LIGHT
        };
        commands.spawn((
            FlashLight {
                life: 0.3,
                total: 0.3,
                peak,
            },
            PointLight {
                color: Color::linear_rgb(1.0, 0.45, 0.5),
                intensity: peak,
                range: x.radius * 2.5,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(at),
            SectorScoped,
            DespawnOnExit(InRun),
        ));
    }
    for k in kills.read() {
        let at = k.pos + Vec3::Y * 0.5;
        burst(
            &mut commands,
            &mut rng.0,
            at,
            Vec3::Y,
            26,
            5.5,
            0.07,
            0.8,
            &fx.corrupt,
        );
        commands.spawn((
            FlashLight {
                life: 0.18,
                total: 0.18,
                peak: 60000.0,
            },
            PointLight {
                color: Color::linear_rgb(1.0, 0.2, 0.6),
                intensity: 60000.0,
                range: 7.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(at),
            SectorScoped,
            DespawnOnExit(InRun),
        ));
        if !settings.reduce_effects {
            stop.left = stop.left.max(tune.feel.kill_stop);
        }
    }
}

fn update_fx(
    mut commands: Commands,
    time: Res<Time>,
    mut particles: Query<(Entity, &mut Particle, &mut Transform), Without<Tracer>>,
    mut tracers: Query<(Entity, &mut Tracer, &mut Transform), Without<Particle>>,
    mut lights: Query<(Entity, &mut FlashLight, &mut PointLight)>,
) {
    let dt = time.delta_secs();
    for (e, mut p, mut tf) in &mut particles {
        p.life -= dt;
        if p.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        p.vel.y -= p.gravity * dt;
        p.vel *= (-2.5 * dt).exp();
        tf.translation += p.vel * dt;
        if tf.translation.y < 0.02 {
            tf.translation.y = 0.02;
            p.vel.y = -p.vel.y * 0.3;
        }
        // Streak along the direction of travel: thin and long while fast, a dot at rest.
        let k = p.size * (p.life / p.total).sqrt();
        let speed = p.vel.length();
        if speed > 0.05 {
            tf.rotation = Transform::IDENTITY
                .looking_to(p.vel / speed, Vec3::Y)
                .rotation;
        }
        tf.scale = Vec3::new(k * 0.35, k * 0.35, k * (0.35 + speed * 0.5));
    }
    for (e, mut t, mut tf) in &mut tracers {
        t.life -= dt;
        if t.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        let k = t.life / t.total;
        tf.scale.x = t.width * k;
        tf.scale.y = t.width * k;
    }
    for (e, mut l, mut pl) in &mut lights {
        l.life -= dt;
        if l.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        pl.intensity = l.peak * (l.life / l.total);
    }
}

fn hit_stop(real: Res<Time<Real>>, mut stop: ResMut<HitStop>, mut virt: ResMut<Time<Virtual>>) {
    if stop.left > 0.0 {
        stop.left -= real.delta_secs();
        virt.set_relative_speed(if stop.left > 0.0 { 0.08 } else { 1.0 });
    } else if virt.relative_speed() != 1.0 {
        virt.set_relative_speed(1.0);
    }
}

/// Effects plugin.
pub struct VfxPlugin;

impl Plugin for VfxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HitStop>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (spawn_tracers, spawn_particles, update_fx, hit_stop)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_plugins(post::PostPlugin);
    }
}
