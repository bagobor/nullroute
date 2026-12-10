//! Sector corruption: rises while breaches stay open (faster while a patch compiles),
//! drops when one is sealed, and drives the world's symptoms. At the top of the scale it
//! drains integrity, and from `lie_ping_from` it shows phantom contacts: a magenta smear
//! and chitter in the dark that is not there when you scan or shoot it.

use crate::audio::AmbienceCue;
use crate::breach::{BreachCensus, BreachSealed};
use crate::common::{
    CorruptionView, DamagePlayer, LevelGrid, PlaySfx, PlayerView, Sfx, Trauma, glow,
};
use crate::config::Tune;
use crate::level::EnterSector;
use crate::level::surface::CORRUPTION_RGB;
use crate::rules::corruption;
use crate::rules::grid::Grid;
use crate::rules::hud_lies;
use crate::rules::rng::Rng;
use crate::state::{AppState, InRun, SimSet};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// Seconds a phantom contact lingers.
const PHANTOM_LIFE: f32 = 1.3;
/// Distance band a phantom appears at (m).
const PHANTOM_NEAR: f32 = 6.0;
const PHANTOM_FAR: f32 = 13.0;
/// Phantom light brightness (lumens).
const PHANTOM_LIGHT: f32 = 2500.0;

/// The true corruption value of the current sector.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Corruption {
    /// 0..100.
    pub value: f32,
}

#[derive(Resource, Debug)]
struct CorruptionRng(Rng);

impl Default for CorruptionRng {
    fn default() -> Self {
        Self(Rng::new(0xC0_4407))
    }
}

/// A phantom contact: drawn like a scanned worm, gone in a breath.
#[derive(Component)]
struct Phantom {
    life: f32,
}

#[derive(Resource)]
struct PhantomAssets {
    mesh: Handle<Mesh>,
    mat: Handle<StandardMaterial>,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let m = CORRUPTION_RGB;
    commands.insert_resource(PhantomAssets {
        mesh: meshes.add(Capsule3d::new(0.25, 0.5)),
        mat: materials.add(StandardMaterial {
            base_color: Color::linear_rgba(0.05, 0.0, 0.03, 0.6),
            emissive: glow(m.red * 2.5, m.green * 2.5, m.blue * 2.5),
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
    });
}

fn reset_on_sector(
    mut msgs: MessageReader<EnterSector>,
    tune: Res<Tune>,
    mut c: ResMut<Corruption>,
) {
    if msgs.read().last().is_some() {
        c.value = tune.corruption.start;
    }
}

#[allow(clippy::too_many_arguments)]
fn simulate(
    time: Res<Time>,
    tune: Res<Tune>,
    census: Res<BreachCensus>,
    mut sealed: MessageReader<BreachSealed>,
    mut c: ResMut<Corruption>,
    mut sfx: MessageWriter<PlaySfx>,
    mut hurt: MessageWriter<DamagePlayer>,
    mut trauma: MessageWriter<Trauma>,
    mut ambience: MessageWriter<AmbienceCue>,
    safe: Option<Res<crate::encounters::InSafeRoom>>,
) {
    let t = &tune.corruption;
    let dt = time.delta_secs();
    let before = c.value;
    let mut v = corruption::tick(before, dt, census.open, census.compiling, t);
    for _ in sealed.read() {
        v = corruption::on_seal(v, t);
    }
    if let Some(x) = corruption::crossing(before, v, t) {
        if x.rising {
            sfx.write(PlaySfx::ui(Sfx::Stinger).gain(0.5 + 0.2 * x.level as f32));
            trauma.write(Trauma(0.15 * x.level as f32));
            ambience.write(AmbienceCue::Tension(0.3 * x.level as f32));
            info!("corruption rose to band {}", x.level);
        } else {
            info!("corruption fell to band {}", x.level);
        }
    }
    let drain = corruption::drain(v, t) * dt;
    // Safe rooms are isolated segments: corruption cannot reach integrity there.
    if drain > 0.0 && !safe.is_some_and(|s| s.0) {
        hurt.write(DamagePlayer::drain(drain));
    }
    c.value = v;
}

fn publish(c: Res<Corruption>, tune: Res<Tune>, mut view: ResMut<CorruptionView>) {
    view.value = c.value;
    view.symptoms = corruption::symptoms(c.value, &tune.corruption);
}

#[allow(clippy::too_many_arguments)]
fn phantoms(
    mut commands: Commands,
    time: Res<Time>,
    tune: Res<Tune>,
    c: Res<Corruption>,
    view: Res<PlayerView>,
    grid: Option<Res<LevelGrid>>,
    assets: Res<PhantomAssets>,
    scan: Res<crate::common::ScanField>,
    mut rng: ResMut<CorruptionRng>,
    mut q: Query<(Entity, &mut Phantom, &mut Transform)>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let dt = time.delta_secs();
    for (e, mut p, mut tf) in &mut q {
        p.life -= dt;
        // Swept by a scan, a phantom is exposed as nothing at all.
        if p.life <= 0.0 || scan.reveals(tf.translation) {
            commands.entity(e).despawn();
        } else {
            let k = (p.life / PHANTOM_LIFE).clamp(0.0, 1.0);
            tf.scale = Vec3::new(1.0, k.max(0.2), 1.0);
        }
    }
    let Some(grid) = grid else { return };
    let rate = hud_lies::phantom_ping_rate(c.value, &tune.corruption);
    if rate <= 0.0 || !rng.0.chance(rate * dt) || !q.is_empty() {
        return;
    }
    // Somewhere in view-ish, in the dark, with a line of sight.
    let fwd = Vec2::new(view.forward.x, view.forward.z).normalize_or_zero();
    for _ in 0..8 {
        let ang = rng.0.range(-1.0, 1.0);
        let dir = Vec2::from_angle(ang).rotate(fwd);
        let d = rng.0.range(PHANTOM_NEAR, PHANTOM_FAR);
        let p = Vec2::new(view.pos.x, view.pos.z) + dir * d;
        if grid.0.blocks_move(Grid::cell_of(p))
            || !grid.0.line_of_sight(view.eye, Vec3::new(p.x, 0.5, p.y))
        {
            continue;
        }
        let at = Vec3::new(p.x, 0.35, p.y);
        let m = CORRUPTION_RGB;
        commands.spawn((
            Phantom { life: PHANTOM_LIFE },
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(assets.mat.clone()),
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
            NotShadowCaster,
            DespawnOnExit(InRun),
            children![(
                PointLight {
                    color: Color::linear_rgb(m.red, m.green, m.blue),
                    intensity: PHANTOM_LIGHT,
                    range: 4.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, 0.4, 0.0),
            )],
        ));
        sfx.write(PlaySfx::at(Sfx::WormChitter, at).gain(0.7));
        break;
    }
}

fn reset(mut c: ResMut<Corruption>) {
    c.value = 0.0;
}

/// Corruption value, its consequences and its symptoms.
pub struct CorruptionPlugin;

impl Plugin for CorruptionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Corruption>()
            .init_resource::<CorruptionRng>()
            .add_systems(Startup, setup)
            .add_systems(
                FixedUpdate,
                (reset_on_sector, simulate)
                    .chain()
                    .in_set(SimSet::World)
                    .after(crate::breach::BreachSet),
            )
            .add_systems(Update, publish)
            .add_systems(Update, phantoms.run_if(in_state(AppState::Playing)))
            .add_systems(OnExit(InRun), reset);
    }
}
