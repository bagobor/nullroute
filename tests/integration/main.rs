//! Integration tests: the game's own plugins in a headless `App` (no window, no GPU),
//! driven by simulated input and fixed time steps. Run with `cargo test --test integration`.
//!
//! The level is injected directly (grid + `EnterSector`), so no render assets are needed.

use bevy::input::InputPlugin;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use nullroute::common::{CommonPlugin, LevelGrid, SpawnEnemy, SpawnOrigin, Vitals};
use nullroute::config::{ConfigPlugin, Tune};
use nullroute::enemies::{EnemiesPlugin, Enemy};
use nullroute::level::{EnterSector, Run};
use nullroute::menus::MenusPlugin;
use nullroute::player::{Look, Player, PlayerPlugin};
use nullroute::rules::grid::{CELL, Grid};
use nullroute::rules::level_data::LevelDef;
use nullroute::rules::spawn::EnemyKind;
use nullroute::state::{AppState, StatePlugin};
use nullroute::weapons::WeaponsPlugin;
use std::time::Duration;

/// A corridor 12 cells long, 3 wide inside walls: start at the west end facing east.
const CORRIDOR: &[&str] = &[
    "##############",
    "#............#",
    "#P...........#",
    "#............#",
    "##############",
];

fn corridor() -> LevelDef {
    let rows = CORRIDOR
        .iter()
        .map(|r| format!("\"{r}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let text = format!(
        r#"(name: "TEST", subtitle: "", accent: (1.0, 0.5, 0.2), ceiling: 3.0, fog_density: 0.07,
            drone: (base_hz: 55.0, color: 0.5), breaches: [], logs: [], ambushes: [],
            viewpoints: [], map: [{rows}])"#
    );
    LevelDef::parse(&text).expect("test corridor parses")
}

/// Builds a headless app with the gameplay plugins, steps until play begins, and enters
/// the corridor facing +X (east).
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        InputPlugin,
    ))
    .init_asset::<Mesh>()
    .init_asset::<StandardMaterial>()
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 60.0,
    )))
    .add_plugins((ConfigPlugin, StatePlugin, CommonPlugin))
    .add_message::<EnterSector>()
    .add_plugins((PlayerPlugin, WeaponsPlugin, EnemiesPlugin, MenusPlugin));
    let tune = app.world().resource::<Tune>().clone();
    app.insert_resource(Run::fresh(&tune, 0));
    let def = corridor();
    app.insert_resource(LevelGrid(def.build_grid()));
    // Title -> Playing (the menu skips straight in when no menu UI is present).
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::Playing
    );
    let c = Grid::center(def.player_start());
    let checkpoint = app.world().resource::<Run>().checkpoint.clone();
    app.world_mut().write_message(EnterSector {
        index: 0,
        start: Vec3::new(c.x, 0.0, c.y),
        // Yaw 0 looks down -Z; -90 degrees turns to face +X.
        yaw: -std::f32::consts::FRAC_PI_2,
        checkpoint,
    });
    for _ in 0..2 {
        app.update();
    }
    app
}

fn player_pos(app: &mut App) -> Vec3 {
    let mut q = app.world_mut().query_filtered::<&Transform, With<Player>>();
    q.single(app.world()).expect("one player").translation
}

/// A real press-and-release through input messages, so `just_pressed` is seen by the
/// game's input system (setting `ButtonInput` directly is cleared in `PreUpdate`).
fn click(app: &mut App, button: MouseButton) {
    use bevy::input::ButtonState;
    use bevy::input::mouse::MouseButtonInput;
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(MouseButtonInput {
            button,
            state,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }
}

fn step(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

#[test]
fn holding_forward_walks_the_player_and_the_wall_stops_them() {
    let mut app = app();
    let start = player_pos(&mut app);
    let yaw = app
        .world_mut()
        .query::<&Look>()
        .single(app.world())
        .unwrap()
        .yaw;
    assert!(
        (yaw + std::f32::consts::FRAC_PI_2).abs() < 1e-3,
        "faces east, yaw {yaw}"
    );

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyW);
    step(&mut app, 60);
    let after_1s = player_pos(&mut app);
    let walk = app.world().resource::<Tune>().player.walk_speed;
    let moved = after_1s.x - start.x;
    assert!(
        moved > walk * 0.7 && moved < walk * 1.05,
        "moved {moved} m in 1 s at walk {walk}"
    );

    step(&mut app, 600);
    let end = player_pos(&mut app);
    let radius = app.world().resource::<Tune>().player.radius;
    let wall_x = 13.0 * CELL;
    assert!(
        end.x <= wall_x - radius + 1e-3,
        "inside the east wall: {end:?}"
    );
    assert!(end.x > wall_x - radius - 0.1, "reached the wall: {end:?}");
}

#[test]
fn ping_kills_a_worm_in_front_of_the_player() {
    let mut app = app();
    let p = player_pos(&mut app);
    app.world_mut().write_message(SpawnEnemy {
        kind: EnemyKind::Worm,
        pos: p + Vec3::new(8.0, 0.0, 0.0),
        as_terminal: false,
        origin: SpawnOrigin::Ambush,
    });
    step(&mut app, 2);
    let count = |app: &mut App| app.world_mut().query::<&Enemy>().iter(app.world()).count();
    assert_eq!(count(&mut app), 1, "worm spawned");

    // Aim slightly down at the worm's body height, then hold the trigger.
    app.world_mut()
        .query::<&mut Look>()
        .single_mut(app.world_mut())
        .unwrap()
        .pitch = -0.15;
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    step(&mut app, 30);
    assert_eq!(count(&mut app), 0, "the worm died to PING fire");
}

#[test]
fn draining_integrity_kills_the_player_and_retry_restores_play() {
    let mut app = app();
    let tune = app.world().resource::<Tune>().clone();
    app.world_mut().resource_mut::<Vitals>().integrity.hp = 0.5;
    app.world_mut()
        .write_message(nullroute::common::DamagePlayer::drain(5.0));
    step(&mut app, 3);
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::Dead
    );

    // The death screen retries after a short beat, with integrity topped up. Step one
    // frame at a time and stop on the transition: without a level plugin nothing would
    // restore vitals, so the player would die again on the next fixed step.
    let mut frames = 0;
    while *app.world().resource::<State<AppState>>().get() == AppState::Dead {
        app.update();
        frames += 1;
        assert!(frames < 300, "retry never happened");
    }
    assert!(
        frames >= 60,
        "the death beat lasts at least a second ({frames} frames)"
    );
    let run = app.world().resource::<Run>();
    assert_eq!(run.deaths, 1);
    let checkpoint = run.checkpoint.clone();
    assert!(checkpoint.integrity >= tune.player.max_integrity * tune.pickups.retry_min_integrity);

    // What the level plugin does on a retry: rebuild the sector and enter it.
    app.world_mut().write_message(EnterSector {
        index: 0,
        start: Vec3::new(3.0, 0.0, 5.0),
        yaw: 0.0,
        checkpoint: checkpoint.clone(),
    });
    step(&mut app, 30);
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::Playing
    );
    assert_eq!(
        app.world().resource::<Vitals>().integrity.hp,
        checkpoint.integrity
    );
}

#[test]
fn scan_pulse_costs_cycles_and_tags_enemies_it_sweeps() {
    let mut app = app();
    let tune = app.world().resource::<Tune>().clone();
    let p = player_pos(&mut app);
    app.world_mut().write_message(SpawnEnemy {
        kind: EnemyKind::Worm,
        pos: p + Vec3::new(6.0, 0.0, 0.0),
        as_terminal: false,
        origin: SpawnOrigin::Placed,
    });
    step(&mut app, 2);
    let tagged = |app: &mut App| {
        app.world_mut()
            .query::<&Enemy>()
            .single(app.world())
            .expect("one enemy")
            .tagged
    };
    assert_eq!(tagged(&mut app), 0.0, "unseen before the scan");
    let before = app.world().resource::<Vitals>().cycles.cycles;

    click(&mut app, MouseButton::Right);
    // Input latches in Update; the fixed step that consumes it runs next frame.
    step(&mut app, 2);
    let after = app.world().resource::<Vitals>().cycles.cycles;
    assert!(
        (before - after - tune.scan.cost).abs() < 0.5,
        "scan spent {} cycles, cost is {}",
        before - after,
        tune.scan.cost
    );

    // The wavefront reaches 6 m in well under a second.
    step(&mut app, 40);
    assert!(tagged(&mut app) > 0.0, "the sweep tagged the worm");
}
