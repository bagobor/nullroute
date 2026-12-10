//! The debug systems (dev builds only).

use super::DebugFlags;
use crate::common::{PlayerView, SimPos, SpawnEnemy, SpawnOrigin, Vitals};
use crate::config::{Settings, Tune};
use crate::corruption::Corruption;
use crate::level::{CurrentSector, EnterSector, Run};
use crate::player::{Invulnerable, Look, Player, PlayerInput};
use crate::rules::grid::CELL;
use crate::state::{AppState, FrameSet};
use crate::weapons::Arsenal;
use bevy::app::AppExit;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

/// Frames counted since play began.
#[derive(Resource, Debug, Default)]
struct DebugClock {
    frames: u32,
    shot_requested: bool,
    exit_wait: u32,
    bench: Vec<f32>,
    entered: bool,
}

/// Installs the debug systems for the parsed flags.
pub fn install(app: &mut App, flags: DebugFlags) {
    if flags != DebugFlags::default() {
        info!("debug flags: {flags:?}");
    }
    app.insert_resource(flags)
        .init_resource::<DebugClock>()
        .add_systems(Startup, apply_start_flags)
        .add_systems(
            Update,
            (on_enter_sector, drive_capture)
                .chain()
                .after(FrameSet::Input)
                .after(crate::player::SectorEntrySet)
                .run_if(in_state(AppState::Playing)),
        )
        .add_systems(Update, hold_corruption);
}

fn apply_start_flags(
    flags: Res<DebugFlags>,
    tune: Res<Tune>,
    mut run: ResMut<Run>,
    mut god: ResMut<Invulnerable>,
    mut settings: ResMut<Settings>,
) {
    if let Some(s) = flags.sector {
        *run = Run::fresh(&tune, s);
    }
    if flags.all_weapons {
        run.checkpoint.weapons = [true; 4];
    }
    god.0 = flags.god;
    if flags.viewpoint.is_some() || flags.screenshot.is_some() {
        // Captures must not drift with stray mouse motion.
        settings.sensitivity = 0.0;
    }
}

/// How far ahead `--spawn` places enemies when `--spawn-dist` is not given (m).
const DEFAULT_SPAWN_DIST: f32 = 6.0;

fn hold_corruption(flags: Res<DebugFlags>, mut c: ResMut<Corruption>) {
    if let Some(v) = flags.corruption {
        c.value = v;
    }
}

#[allow(clippy::too_many_arguments)]
fn on_enter_sector(
    mut msgs: MessageReader<EnterSector>,
    flags: Res<DebugFlags>,
    current: Option<Res<CurrentSector>>,
    mut clock: ResMut<DebugClock>,
    mut player: Query<(&mut SimPos, &mut Transform, &mut Look), With<Player>>,
    mut spawn: MessageWriter<SpawnEnemy>,
    mut arsenal: ResMut<Arsenal>,
    mut vitals: ResMut<Vitals>,
) {
    if msgs.read().last().is_none() {
        return;
    }
    clock.entered = true;
    clock.frames = 0;
    if flags.all_weapons {
        vitals.owned = [true; 4];
    }
    if let Some(w) = flags.weapon
        && let Some(slot) = crate::rules::combat::WeaponSlot::from_index(w)
    {
        vitals.owned[w] = true;
        arsenal.current = slot;
    }
    let Ok((mut sim, mut tf, mut look)) = player.single_mut() else {
        return;
    };
    if let (Some(name), Some(current)) = (&flags.viewpoint, &current) {
        match current.def.meta.viewpoints.iter().find(|v| &v.name == name) {
            Some(vp) => {
                let p = Vec3::new(vp.at.0 * CELL, 0.0, vp.at.1 * CELL);
                sim.snap(p);
                tf.translation = p;
                look.yaw = vp.yaw.to_radians();
                look.pitch = vp.pitch.to_radians();
            }
            None => warn!(
                "no viewpoint {name:?} in {}; available: {:?}",
                current.def.meta.name,
                current
                    .def
                    .meta
                    .viewpoints
                    .iter()
                    .map(|v| &v.name)
                    .collect::<Vec<_>>()
            ),
        }
    }
    let fwd = look.forward();
    let flat = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or(Vec3::NEG_Z);
    let right = flat.cross(Vec3::Y);
    for (i, kind) in flags.spawn.iter().enumerate() {
        let off = (i as f32 - (flags.spawn.len() as f32 - 1.0) * 0.5) * 1.6;
        spawn.write(SpawnEnemy {
            kind: *kind,
            pos: sim.cur + flat * flags.spawn_dist.unwrap_or(DEFAULT_SPAWN_DIST) + right * off,
            as_terminal: false,
            origin: SpawnOrigin::Ambush,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn drive_capture(
    mut commands: Commands,
    time: Res<Time<Real>>,
    flags: Res<DebugFlags>,
    mut clock: ResMut<DebugClock>,
    mut input: ResMut<PlayerInput>,
    view: Res<PlayerView>,
    mut exit: MessageWriter<AppExit>,
) {
    if !clock.entered {
        return;
    }
    clock.frames += 1;
    let f = clock.frames;
    if flags.scan_at == Some(f) {
        input.scan = true;
    }
    if flags.interact_at == Some(f) {
        input.interact = true;
    }
    if let Some(from) = flags.fire_from {
        let to = flags.fire_to.unwrap_or(u32::MAX);
        if f >= from && f <= to {
            input.fire_held = true;
            if f == from {
                input.fire_pressed = true;
            }
        } else if f == to + 1 {
            input.fire_released = true;
        }
    }
    if let Some(n) = flags.bench {
        const WARMUP: u32 = 120;
        if f > WARMUP {
            clock.bench.push(time.delta_secs() * 1000.0);
        }
        if f > WARMUP + n {
            let mut v = clock.bench.clone();
            v.sort_by(f32::total_cmp);
            let avg = v.iter().sum::<f32>() / v.len().max(1) as f32;
            let p99 = v[((v.len() as f32 * 0.99) as usize).min(v.len() - 1)];
            let max = v.last().copied().unwrap_or(0.0);
            info!(
                "BENCH frames={} avg={avg:.2}ms ({:.0} fps) p99={p99:.2}ms max={max:.2}ms at {:?}",
                v.len(),
                1000.0 / avg,
                view.pos
            );
            exit.write(AppExit::Success);
        }
    }
    if let Some(path) = &flags.screenshot {
        if f == flags.frames && !clock.shot_requested {
            clock.shot_requested = true;
            if let Some(dir) = std::path::Path::new(path).parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::remove_file(path);
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path.clone()));
        }
        if clock.shot_requested {
            if std::path::Path::new(path).exists() {
                clock.exit_wait += 1;
                if clock.exit_wait > 5 {
                    info!("screenshot saved to {path}");
                    exit.write(AppExit::Success);
                }
            } else if f > flags.frames + 600 {
                error!("screenshot was not written to {path}");
                exit.write(AppExit::error());
            }
        }
    }
}
