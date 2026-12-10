//! The countermeasure process: movement, mouse look, dash, the scan pulse, integrity,
//! and the camera rig (world camera plus a separate view-model camera).

pub mod camera;

use crate::common::{
    DamagePlayer, LevelGrid, PlaySfx, PlayerView, ScanField, ScanPulse, Sfx, SimPos, Trauma, Vitals,
};
use crate::config::{Settings, Tune};
use crate::level::EnterSector;
use crate::rules::combat::Health;
use crate::rules::energy::EnergyPool;
use crate::rules::progress::Checkpoint;
use crate::state::{AppState, FrameSet, InRun, SimSet};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use std::f32::consts::FRAC_PI_2;

/// The player root (feet position, yaw only).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Player;

/// Look angles in radians. Yaw 0 looks toward -Z.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Look {
    /// Yaw (radians).
    pub yaw: f32,
    /// Pitch (radians).
    pub pitch: f32,
}

impl Look {
    /// Unit look direction.
    pub fn forward(&self) -> Vec3 {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0) * Vec3::NEG_Z
    }
}

/// Movement state advanced in the fixed step.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Body {
    /// Ground velocity (x, z).
    pub vel: Vec2,
    /// Seconds left in the current dash.
    pub dash_t: f32,
    /// Seconds until the next dash.
    pub dash_cd: f32,
    /// Dash direction.
    pub dash_dir: Vec2,
    /// Seconds of post-hit invulnerability left.
    pub grace: f32,
}

/// Inputs gathered per frame and consumed by the fixed step. Presses are latched so a
/// frame without a fixed tick does not lose them.
#[derive(Resource, Debug, Clone, Default)]
pub struct PlayerInput {
    /// Desired movement in local space (x right, y forward), length ≤ 1.
    pub move_axis: Vec2,
    /// Sprint held.
    pub sprint: bool,
    /// Dash pressed since the last tick.
    pub dash: bool,
    /// Fire held.
    pub fire_held: bool,
    /// Fire pressed since the last tick.
    pub fire_pressed: bool,
    /// Fire released since the last tick.
    pub fire_released: bool,
    /// Scan pressed since the last tick.
    pub scan: bool,
    /// Interact pressed since the last tick.
    pub interact: bool,
    /// Weapon slot requested since the last tick.
    pub select: Option<usize>,
    /// Mouse wheel steps since the last tick.
    pub cycle: i32,
}

/// State of the current scan pulse.
#[derive(Resource, Debug, Clone, Default)]
pub struct ScanState {
    /// Seconds since the pulse began, `None` when no pulse is live.
    pub age: Option<f32>,
    /// Origin.
    pub origin: Vec3,
    /// Cooldown left.
    pub cooldown: f32,
    /// The light entity.
    pub light: Option<Entity>,
}

/// Debug: ignore damage.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Invulnerable(pub bool);

fn gather_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    wheel: Res<bevy::input::mouse::AccumulatedMouseScroll>,
    mut input: ResMut<PlayerInput>,
) {
    let mut axis = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        axis.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        axis.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        axis.x += 1.0;
    }
    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        axis.x -= 1.0;
    }
    input.move_axis = axis.clamp_length_max(1.0);
    input.sprint = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    input.dash |= keys.just_pressed(KeyCode::Space);
    input.fire_held = mouse.pressed(MouseButton::Left);
    input.fire_pressed |= mouse.just_pressed(MouseButton::Left);
    input.fire_released |= mouse.just_released(MouseButton::Left);
    input.scan |= mouse.just_pressed(MouseButton::Right) || keys.just_pressed(KeyCode::KeyF);
    input.interact |= keys.just_pressed(KeyCode::KeyE);
    for (i, k) in [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
    ]
    .into_iter()
    .enumerate()
    {
        if keys.just_pressed(k) {
            input.select = Some(i);
        }
    }
    if keys.just_pressed(KeyCode::KeyQ) {
        input.cycle += 1;
    }
    if wheel.delta.y.abs() > 0.0 {
        input.cycle += if wheel.delta.y > 0.0 { -1 } else { 1 };
    }
}

/// Clears latched presses after the fixed step has seen them.
fn clear_latches(mut input: ResMut<PlayerInput>) {
    input.dash = false;
    input.fire_pressed = false;
    input.fire_released = false;
    input.scan = false;
    input.interact = false;
    input.select = None;
    input.cycle = 0;
}

fn mouse_look(
    motion: Res<AccumulatedMouseMotion>,
    tune: Res<Tune>,
    settings: Res<Settings>,
    mut q: Query<&mut Look, With<Player>>,
) {
    let Ok(mut look) = q.single_mut() else { return };
    let d = motion.delta;
    if d == Vec2::ZERO {
        return;
    }
    let sens = tune.player.mouse_sensitivity * settings.sensitivity;
    look.yaw -= d.x * sens;
    look.pitch = (look.pitch - d.y * sens).clamp(-FRAC_PI_2 + 0.02, FRAC_PI_2 - 0.02);
}

/// Sets integrity, cycles and owned weapons from a checkpoint.
pub fn restore_vitals(vitals: &mut Vitals, cp: &Checkpoint, tune: &Tune) {
    vitals.integrity = Health {
        hp: cp.integrity.min(tune.player.max_integrity),
        max: tune.player.max_integrity,
    };
    vitals.cycles = EnergyPool::new(cp.cycles, tune.energy.max_cycles);
    vitals.owned = cp.weapons;
}

fn spawn_player(
    mut commands: Commands,
    tune: Res<Tune>,
    run: Res<crate::level::Run>,
    mut vitals: ResMut<Vitals>,
) {
    // Restore vitals now, not when the sector message arrives: the first fixed step of
    // a retry would otherwise see the dead integrity and end the run again.
    restore_vitals(&mut vitals, &run.checkpoint, &tune);
    let eye = tune.player.eye_height;
    commands
        .spawn((
            Player,
            Look::default(),
            Body::default(),
            SimPos::default(),
            Transform::default(),
            Visibility::default(),
            DespawnOnExit(InRun),
        ))
        .with_children(|p| camera::spawn_rig(p, eye, &tune));
}

fn enter_sector(
    mut msgs: MessageReader<EnterSector>,
    mut q: Query<(&mut SimPos, &mut Transform, &mut Look, &mut Body), With<Player>>,
    mut vitals: ResMut<Vitals>,
    mut scan: ResMut<ScanState>,
    tune: Res<Tune>,
) {
    let Some(msg) = msgs.read().last() else {
        return;
    };
    let Ok((mut sim, mut tf, mut look, mut body)) = q.single_mut() else {
        return;
    };
    sim.snap(msg.start);
    tf.translation = msg.start;
    look.yaw = msg.yaw;
    look.pitch = 0.0;
    *body = Body::default();
    restore_vitals(&mut vitals, &msg.checkpoint, &tune);
    scan.age = None;
    scan.cooldown = 0.0;
}

fn movement(
    time: Res<Time>,
    tune: Res<Tune>,
    input: Res<PlayerInput>,
    grid: Option<Res<LevelGrid>>,
    mut q: Query<(&mut SimPos, &mut Body, &Look), With<Player>>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let Some(grid) = grid else { return };
    let Ok((mut sim, mut body, look)) = q.single_mut() else {
        return;
    };
    let dt = time.delta_secs();
    let p = &tune.player;
    let fwd = Vec2::new(-look.yaw.sin(), -look.yaw.cos());
    let right = Vec2::new(-fwd.y, fwd.x);
    let wish = right * input.move_axis.x + fwd * input.move_axis.y;

    body.dash_cd = (body.dash_cd - dt).max(0.0);
    body.grace = (body.grace - dt).max(0.0);
    if input.dash && body.dash_cd <= 0.0 {
        body.dash_dir = if wish.length_squared() > 0.01 {
            wish.normalize()
        } else {
            fwd
        };
        body.dash_t = p.dash_time;
        body.dash_cd = p.dash_cooldown;
        sfx.write(PlaySfx::ui(Sfx::Dash).gain(0.7));
    }

    if body.dash_t > 0.0 {
        body.dash_t -= dt;
        body.vel = body.dash_dir * p.dash_speed;
    } else {
        let max = if input.sprint && input.move_axis.y > 0.1 {
            p.sprint_speed
        } else {
            p.walk_speed
        };
        let target = wish * max;
        let rate = if wish.length_squared() > 0.01 {
            p.accel
        } else {
            p.decel
        };
        let delta = target - body.vel;
        let step = rate * dt;
        body.vel = if delta.length() <= step {
            target
        } else {
            body.vel + delta.normalize() * step
        };
    }

    let pos = Vec2::new(sim.cur.x, sim.cur.z);
    let next = grid.move_circle(pos, body.vel * dt, p.radius);
    // Lose the velocity component that hit a wall, so sliding feels clean.
    let moved = (next - pos) / dt.max(1e-5);
    if body.dash_t <= 0.0 {
        body.vel = moved;
    }
    sim.cur = Vec3::new(next.x, 0.0, next.y);
}

#[allow(clippy::too_many_arguments)]
fn scan_pulse(
    mut commands: Commands,
    time: Res<Time>,
    tune: Res<Tune>,
    input: Res<PlayerInput>,
    mut state: ResMut<ScanState>,
    mut field: ResMut<ScanField>,
    mut vitals: ResMut<Vitals>,
    view: Res<PlayerView>,
    mut lights: Query<&mut PointLight>,
    mut sfx: MessageWriter<PlaySfx>,
    mut pulses: MessageWriter<ScanPulse>,
) {
    let dt = time.delta_secs();
    let s = &tune.scan;
    state.cooldown = (state.cooldown - dt).max(0.0);
    if input.scan && state.cooldown <= 0.0 {
        if vitals.cycles.try_spend(s.cost) {
            state.age = Some(0.0);
            state.origin = view.eye;
            state.cooldown = s.cooldown;
            sfx.write(PlaySfx::ui(Sfx::Scan).gain(0.9));
            pulses.write(ScanPulse { origin: view.eye });
            if let Some(old) = state.light.take() {
                commands.entity(old).despawn();
            }
            let light = commands
                .spawn((
                    PointLight {
                        color: Color::linear_rgb(0.75, 0.9, 1.0),
                        intensity: 0.0,
                        range: 1.0,
                        // A large source softens highlights on anything right beside the player.
                        radius: 1.0,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_translation(view.eye),
                    DespawnOnExit(InRun),
                ))
                .id();
            state.light = Some(light);
        } else {
            sfx.write(PlaySfx::ui(Sfx::Denied).gain(0.6));
        }
    }
    let Some(age) = state.age else {
        field.strength = 0.0;
        return;
    };
    let age = age + dt;
    let radius = (age * s.expand_speed).min(s.max_radius);
    let fade_start = s.duration * (1.0 - s.fade_fraction);
    let strength = if age < fade_start {
        1.0
    } else {
        (1.0 - (age - fade_start) / (s.duration - fade_start).max(1e-3)).clamp(0.0, 1.0)
    };
    *field = ScanField {
        origin: state.origin,
        radius,
        strength,
        age,
    };
    if let Some(light) = state.light
        && let Ok(mut pl) = lights.get_mut(light)
    {
        // The light swells with the wavefront, then fades with it.
        let swell = (radius / s.max_radius).clamp(0.0, 1.0);
        pl.intensity = s.light_intensity * strength * (0.15 + 0.85 * swell);
        pl.range = (radius * 1.15 + 2.0).min(s.light_range);
    }
    if age >= s.duration {
        state.age = None;
        field.strength = 0.0;
        if let Some(light) = state.light.take() {
            commands.entity(light).despawn();
        }
    } else {
        state.age = Some(age);
    }
}

fn trickle(time: Res<Time>, tune: Res<Tune>, mut vitals: ResMut<Vitals>) {
    let dt = time.delta_secs();
    vitals.cycles.tick(dt, &tune.energy);
}

fn take_damage(
    mut msgs: MessageReader<DamagePlayer>,
    mut q: Query<&mut Body, With<Player>>,
    mut vitals: ResMut<Vitals>,
    tune: Res<Tune>,
    god: Res<Invulnerable>,
    mut sfx: MessageWriter<PlaySfx>,
    mut trauma: MessageWriter<Trauma>,
) {
    let Ok(mut body) = q.single_mut() else {
        msgs.clear();
        return;
    };
    for m in msgs.read() {
        if god.0 {
            continue;
        }
        if m.silent {
            vitals.integrity.damage(m.amount);
            continue;
        }
        if body.grace > 0.0 {
            continue;
        }
        vitals.integrity.damage(m.amount);
        body.grace = tune.player.hurt_grace;
        sfx.write(PlaySfx::ui(Sfx::PlayerHurt).gain(0.8));
        trauma.write(Trauma(
            tune.feel.hurt_trauma * (m.amount / 20.0).clamp(0.4, 1.5),
        ));
    }
}

fn publish_view(
    q: Query<(&SimPos, &Look), With<Player>>,
    tune: Res<Tune>,
    vitals: Res<Vitals>,
    mut view: ResMut<PlayerView>,
) {
    let Ok((sim, look)) = q.single() else { return };
    *view = PlayerView {
        pos: sim.cur,
        eye: sim.cur + Vec3::Y * tune.player.eye_height,
        forward: look.forward(),
        integrity: vitals.integrity.hp,
        alive: !vitals.integrity.is_dead(),
    };
}

fn check_death(vitals: Res<Vitals>, mut next: ResMut<NextState<AppState>>) {
    if vitals.integrity.is_dead() {
        next.set(AppState::Dead);
    }
}

fn grab_cursor(mut q: Query<&mut CursorOptions>) {
    for mut c in &mut q {
        c.grab_mode = CursorGrabMode::Locked;
        c.visible = false;
    }
}

fn release_cursor(mut q: Query<&mut CursorOptions>) {
    for mut c in &mut q {
        c.grab_mode = CursorGrabMode::None;
        c.visible = true;
    }
}

/// Where the player is placed on `EnterSector`. Anything that overrides the placement
/// (debug viewpoints) must run after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SectorEntrySet;

/// Player movement, look, scan, damage and camera.
pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerInput>()
            .init_resource::<ScanState>()
            .init_resource::<Invulnerable>()
            .init_resource::<camera::CameraFx>()
            .add_systems(OnEnter(InRun), spawn_player)
            .add_systems(OnEnter(AppState::Playing), grab_cursor)
            .add_systems(OnExit(AppState::Playing), release_cursor)
            .add_systems(Update, (gather_input, mouse_look).in_set(FrameSet::Input))
            .add_systems(
                Update,
                (enter_sector, publish_view)
                    .chain()
                    .in_set(SectorEntrySet)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                FixedUpdate,
                (movement, publish_view, scan_pulse, trickle)
                    .chain()
                    .in_set(SimSet::Player),
            )
            .add_systems(FixedUpdate, take_damage.in_set(SimSet::Resolve))
            .add_systems(FixedUpdate, check_death.in_set(SimSet::Outcome))
            .add_systems(
                FixedPostUpdate,
                clear_latches.run_if(in_state(AppState::Playing)),
            )
            .add_plugins(camera::CameraPlugin);
    }
}
