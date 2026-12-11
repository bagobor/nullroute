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
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::ui::IsDefaultUiCamera;

/// A bench frame slower than this is logged as a hitch (s).
const HITCH: f32 = 0.025;

/// Offscreen capture size.
const CAPTURE_SIZE: (u32, u32) = (1920, 1080);

/// The image every camera renders into while capturing.
#[derive(Resource, Debug, Clone)]
struct Offscreen(Handle<Image>);

/// Frames counted since play began.
#[derive(Resource, Debug, Default)]
struct DebugClock {
    frames: u32,
    shot_requested: bool,
    /// Frames since launch (menu and title captures count from here).
    app_frames: u32,
    menu_step: u32,
    exit_wait: u32,
    bench: Vec<f32>,
    entered: bool,
}

/// Installs the debug systems for the parsed flags.
pub fn install(app: &mut App, flags: DebugFlags) {
    if flags != DebugFlags::default() {
        info!("debug flags: {flags:?}");
    }
    // Captures and benchmarks render offscreen at 1920x1080: the same pixels whether or
    // not the screen is locked, and the bench measures the 1080p target.
    if flags.screenshot.is_some() || flags.bench.is_some() {
        app.add_systems(PreStartup, setup_offscreen);
    }
    if flags.screenshot.is_some() {
        // Offscreen frames are not paced by the display, so each one advances exactly
        // 1/60 s: `--frames N` always means N/60 s of game time, at any render speed.
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 60.0),
        ));
    }
    if flags.bench.is_some() {
        // Unfocused windows (e.g. behind a lock screen) are otherwise paced at 60 Hz.
        app.insert_resource(bevy::winit::WinitSettings {
            focused_mode: bevy::winit::UpdateMode::Continuous,
            unfocused_mode: bevy::winit::UpdateMode::Continuous,
        })
        .add_systems(Startup, uncap);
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
        .add_systems(Update, hold_corruption)
        .add_systems(
            Update,
            (open_menu, take_screenshot, boss_hp).run_if(resource_exists::<Offscreen>),
        )
        .add_systems(
            Update,
            retarget_cameras.run_if(resource_exists::<Offscreen>),
        );
}

/// The bench measures frame cost, not the display's refresh: vsync off.
fn uncap(mut windows: Query<&mut Window>) {
    for mut w in &mut windows {
        w.present_mode = bevy::window::PresentMode::AutoNoVsync;
    }
}

fn setup_offscreen(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let image = Image::new_target_texture(
        CAPTURE_SIZE.0,
        CAPTURE_SIZE.1,
        TextureFormat::Bgra8UnormSrgb,
        None,
    );
    commands.insert_resource(Offscreen(images.add(image)));
}

/// Points every window camera at the capture image; the top camera draws the UI.
fn retarget_cameras(
    mut commands: Commands,
    target: Res<Offscreen>,
    mut cams: Query<(Entity, &Camera, &mut RenderTarget, Has<IsDefaultUiCamera>)>,
) {
    let top = cams
        .iter()
        .filter(|(_, c, _, _)| c.is_active)
        .max_by_key(|(e, c, _, _)| (c.order, *e))
        .map(|(e, ..)| e);
    for (e, _, mut rt, is_ui) in &mut cams {
        if matches!(*rt, RenderTarget::Window(_)) {
            *rt = RenderTarget::Image(target.0.clone().into());
        }
        match (Some(e) == top, is_ui) {
            (true, false) => {
                commands.entity(e).insert(IsDefaultUiCamera);
            }
            (false, true) => {
                commands.entity(e).remove::<IsDefaultUiCamera>();
            }
            _ => {}
        }
    }
}

/// `--menu`: opens a screen once play has begun.
fn open_menu(
    flags: Res<DebugFlags>,
    mut clock: ResMut<DebugClock>,
    state: Res<State<AppState>>,
    menu: Res<crate::menus::Menu>,
    mut next: ResMut<NextState<AppState>>,
    mut cmds: MessageWriter<crate::menus::MenuCommand>,
) {
    use crate::menus::{MenuCommand, Screen};
    let Some(m) = flags.menu.as_deref() else {
        return;
    };
    if !clock.entered || clock.menu_step > 3 {
        return;
    }
    match (m, clock.menu_step, state.get()) {
        (_, 0, AppState::Playing) if clock.frames >= 20 => {
            next.set(match m {
                "dead" => AppState::Dead,
                "victory" => AppState::Victory,
                _ => AppState::Paused,
            });
            clock.menu_step = if m == "settings" { 1 } else { 4 };
        }
        ("settings", 1, AppState::Paused) if menu.screen == Some(Screen::Pause) => {
            cmds.write(MenuCommand::Hover(2));
            cmds.write(MenuCommand::Confirm);
            clock.menu_step = 4;
        }
        _ => {}
    }
}

/// `--boss-hp`: starts the zero-day lower, to reach a later phase.
fn boss_hp(
    flags: Res<DebugFlags>,
    mut q: Query<&mut crate::boss::ZeroDay, Added<crate::boss::ZeroDay>>,
) {
    let Some(f) = flags.boss_hp else { return };
    for mut b in &mut q {
        b.hp.hp = b.hp.max * f;
    }
}

/// Saves the capture image after the requested frame, then exits.
fn take_screenshot(
    mut commands: Commands,
    clocks: (Res<Time<Real>>, Res<Time<Virtual>>),
    flags: Res<DebugFlags>,
    target: Res<Offscreen>,
    mut clock: ResMut<DebugClock>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(path) = &flags.screenshot else {
        return;
    };
    clock.app_frames += 1;
    let f = if flags.title || flags.menu.is_some() {
        clock.app_frames
    } else {
        clock.frames
    };
    if f >= flags.frames && !clock.shot_requested {
        clock.shot_requested = true;
        info!(
            "capture at frame {f}: real {:.1} s, game {:.1} s (speed {:.2})",
            clocks.0.elapsed_secs(),
            clocks.1.elapsed_secs(),
            clocks.1.relative_speed()
        );
        if let Some(dir) = std::path::Path::new(path).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::remove_file(path);
        commands
            .spawn(Screenshot::image(target.0.clone()))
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
    if (flags.viewpoint.is_some() || flags.screenshot.is_some())
        && flags.menu.as_deref() != Some("settings")
    {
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

fn drive_capture(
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
        if time.delta_secs() > HITCH {
            warn!("hitch: frame {f} took {:.1} ms", time.delta_secs() * 1000.0);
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
}
