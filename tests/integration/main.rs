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
use nullroute::debug::DebugFlags;
use nullroute::enemies::{EnemiesPlugin, Enemy};
use nullroute::level::{EnterSector, Run};
use nullroute::menus::{Item, Menu, MenuCommand, MenusPlugin};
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
    parse_sector(CORRIDOR, "[]", "[]")
}

/// Parses a test sector from map rows plus its `logs` and `ambushes` lists (RON).
fn parse_sector(rows: &[&str], logs: &str, ambushes: &str) -> LevelDef {
    let rows = rows
        .iter()
        .map(|r| format!("\"{r}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let text = format!(
        r#"(name: "TEST", subtitle: "", accent: (1.0, 0.5, 0.2), ceiling: 3.0, fog_density: 0.07,
            drone: (base_hz: 55.0, color: 0.5), breaches: [], logs: {logs}, ambushes: {ambushes},
            viewpoints: [], map: [{rows}])"#
    );
    LevelDef::parse(&text).expect("test sector parses")
}

/// Swaps in `def` as the current sector and places the player at `cell`, facing east.
fn enter_level(app: &mut App, def: &LevelDef, cell: IVec2) {
    use nullroute::level::{CurrentSector, Sectors};
    app.insert_resource(LevelGrid(def.build_grid()))
        .insert_resource(Sectors(vec![def.clone()]))
        .insert_resource(CurrentSector {
            index: 0,
            def: def.clone(),
        });
    let c = Grid::center(cell);
    let checkpoint = app.world().resource::<Run>().checkpoint.clone();
    app.world_mut().write_message(EnterSector {
        index: 0,
        start: Vec3::new(c.x, 0.0, c.y),
        yaw: -std::f32::consts::FRAC_PI_2,
        checkpoint,
    });
    step(app, 2);
}

/// Builds a headless app with the gameplay plugins, steps until play begins, and enters
/// the corridor facing +X (east).
fn app() -> App {
    app_with(|_| {})
}

/// Like [`app`], with extra plugins or resources added before play begins.
fn app_with(extra: impl FnOnce(&mut App)) -> App {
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
    extra(&mut app);
    let tune = app.world().resource::<Tune>().clone();
    app.insert_resource(Run::fresh(&tune, 0));
    // As `--sector 0` does: skip the title screen straight into play.
    app.insert_resource(DebugFlags {
        sector: Some(0),
        ..default()
    });
    let def = corridor();
    app.insert_resource(LevelGrid(def.build_grid()));
    // Title -> Playing.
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

    // The death screen waits for the player: nothing happens on its own, and a held
    // confirm during the first beat is ignored.
    app.world_mut().write_message(MenuCommand::Confirm);
    step(&mut app, 90);
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::Dead,
        "no retry without the player's choice, and none during the grace beat"
    );
    assert_eq!(app.world().resource::<Menu>().current(), Some(Item::Retry));
    // RECONNECT. Step one frame at a time: without a level plugin nothing would restore
    // vitals, so the player would die again on the next fixed step.
    app.world_mut().write_message(MenuCommand::Confirm);
    let mut frames = 0;
    while *app.world().resource::<State<AppState>>().get() == AppState::Dead {
        app.update();
        frames += 1;
        assert!(frames < 5, "retry never happened");
    }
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

fn press_key(app: &mut App, key: KeyCode) {
    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput};
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code: key,
            logical_key: Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }
}

#[test]
fn holding_a_compiling_patch_seals_the_breach_opens_the_gate_and_derezzes_its_spawn() {
    use nullroute::audio::AmbienceCue;
    use nullroute::breach::{BreachCensus, BreachPlugin};
    use nullroute::corruption::{Corruption, CorruptionPlugin};
    use nullroute::level::SpawnBreach;
    use nullroute::player::Invulnerable;
    use nullroute::rules::level_data::BreachDef;

    const COMPILE_SECS: f32 = 4.0;
    let mut app = app_with(|app| {
        app.add_message::<SpawnBreach>()
            .add_message::<AmbienceCue>()
            .add_plugins((BreachPlugin, CorruptionPlugin));
    });
    let tune = app.world().resource::<Tune>().clone();
    app.insert_resource(Invulnerable(true));
    app.world_mut().resource_mut::<Run>().breaches_total = 1;
    let p = player_pos(&mut app);
    app.world_mut().write_message(SpawnBreach {
        index: 0,
        pos: p + Vec3::new(2.0, 0.0, 0.0),
        def: BreachDef {
            compile_secs: COMPILE_SECS,
            elites: vec![],
        },
    });
    step(&mut app, 3);
    {
        let census = app.world().resource::<BreachCensus>();
        assert_eq!(census.open, 1);
        assert!(census.can_patch, "player 2 m away can deploy");
        assert!(!app.world().resource::<Run>().gate_open());
    }

    press_key(&mut app, KeyCode::KeyE);
    step(&mut app, 2);
    assert!(app.world().resource::<BreachCensus>().compiling);
    let before_seal = app.world().resource::<Corruption>().value;
    assert!(before_seal >= tune.corruption.start);

    // Hold until just before the compile ends: waves have come out of the breach.
    step(&mut app, ((COMPILE_SECS - 0.5) * 60.0) as usize);
    let from_breach = |app: &mut App| {
        app.world_mut()
            .query::<&Enemy>()
            .iter(app.world())
            .filter(|e| matches!(e.origin, SpawnOrigin::Breach(_)) && e.hp.hp > 0.0)
            .count()
    };
    assert!(from_breach(&mut app) > 0, "the compile released a wave");
    assert_eq!(app.world().resource::<Run>().breaches_sealed, 0);

    step(&mut app, 60);
    let run = app.world().resource::<Run>();
    assert_eq!(run.breaches_sealed, 1);
    assert!(run.gate_open(), "the last seal opens the gate");
    assert_eq!(app.world().resource::<BreachCensus>().open, 0);
    let after = app.world().resource::<Corruption>().value;
    assert!(
        after < before_seal,
        "sealing dropped corruption: {before_seal} -> {after}"
    );
    step(&mut app, 30);
    assert_eq!(
        from_breach(&mut app),
        0,
        "the breach's spawn de-rezzed with it"
    );
}

fn spawn_ahead(app: &mut App, kind: EnemyKind, metres: f32) -> Entity {
    let p = player_pos(app);
    app.world_mut().write_message(SpawnEnemy {
        kind,
        pos: p + Vec3::new(metres, 0.0, 0.0),
        as_terminal: false,
        origin: SpawnOrigin::Placed,
    });
    step(app, 2);
    let mut q = app.world_mut().query::<(Entity, &Enemy, &Transform)>();
    q.iter(app.world())
        .filter(|(_, e, tf)| e.kind == kind && (tf.translation.x - p.x - metres).abs() < 0.6)
        .map(|(id, _, _)| id)
        .next()
        .expect("spawned enemy")
}

fn alive(app: &App, e: Entity) -> bool {
    app.world().get::<Enemy>(e).is_some()
}

fn integrity(app: &App) -> f32 {
    app.world().resource::<Vitals>().integrity.hp
}

#[test]
fn a_shot_logic_bomb_blasts_the_player_in_range_and_sets_off_its_neighbour() {
    use nullroute::common::DamageEnemy;
    let mut app = app();
    let tune = app.world().resource::<Tune>().clone();
    let bomb = &tune.enemies.logic_bomb;
    // Outside its trigger range, inside its blast radius; the second bomb sits inside
    // the first one's blast but far from the player.
    let near = bomb.trigger_range + 0.6;
    let a = spawn_ahead(&mut app, EnemyKind::LogicBomb, near);
    let b = spawn_ahead(
        &mut app,
        EnemyKind::LogicBomb,
        near + bomb.area_radius * 0.6,
    );
    step(&mut app, 30);
    assert!(alive(&app, a) && alive(&app, b), "nothing set them off yet");
    let before = integrity(&app);

    let at = app.world().get::<Transform>(a).unwrap().translation;
    app.world_mut().write_message(DamageEnemy {
        target: a,
        amount: 5.0,
        point: at,
        dir: Vec3::X,
        knockback: 0.0,
    });
    step(&mut app, 10);
    assert!(!alive(&app, a), "the shot bomb went off");
    assert!(!alive(&app, b), "its blast set off the neighbour");
    assert!(
        integrity(&app) < before,
        "the player {near} m away took blast damage"
    );
}

#[test]
fn woken_ransomware_locks_nearby_doors_until_it_dies() {
    use nullroute::common::DamageEnemy;
    use nullroute::level::{Door, DoorKind};
    let mut app = app();
    app.insert_resource(nullroute::player::Invulnerable(true));
    let p = player_pos(&mut app);
    let cell = Grid::cell_of(Vec2::new(p.x + 2.0 * CELL, p.z));
    let door = app
        .world_mut()
        .spawn(Door {
            cell,
            kind: DoorKind::Auto,
            open: 0.0,
            ransom_locks: 0,
        })
        .id();
    let r = spawn_ahead(&mut app, EnemyKind::Ransomware, 8.0);
    step(&mut app, 10);
    assert_eq!(
        app.world().get::<Door>(door).unwrap().ransom_locks,
        1,
        "seeing the player woke it and it locked the door"
    );

    app.world_mut().write_message(DamageEnemy {
        target: r,
        amount: f32::MAX,
        point: p,
        dir: Vec3::X,
        knockback: 0.0,
    });
    step(&mut app, 3);
    assert!(!alive(&app, r));
    assert_eq!(app.world().get::<Door>(door).unwrap().ransom_locks, 0);
}

#[test]
fn an_unfolded_trojan_shoots_a_bolt_that_hurts_the_player() {
    let mut app = app();
    let tune = app.world().resource::<Tune>().clone();
    let tr = &tune.enemies.trojan;
    let t = spawn_ahead(&mut app, EnemyKind::Trojan, tr.trigger_range - 0.5);
    let before = integrity(&app);
    // Unfold + reaction + wind-up, then the bolt's flight; nothing lands before the
    // unfold and wind-up tells have played.
    let tells = tr.fuse + tr.reaction + tr.windup;
    step(&mut app, ((tells - 0.1) * 60.0) as usize);
    assert_eq!(integrity(&app), before, "no damage during its tells");
    step(&mut app, 90);
    assert!(alive(&app, t));
    assert!(
        integrity(&app) <= before - tr.damage + 0.01,
        "a bolt hit for {}: {before} -> {}",
        tr.damage,
        integrity(&app)
    );
}

fn enemies(app: &mut App) -> Vec<(EnemyKind, Vec3)> {
    let mut q = app.world_mut().query::<(&Enemy, &Transform)>();
    q.iter(app.world())
        .map(|(e, tf)| (e.kind, tf.translation))
        .collect()
}

#[test]
fn an_ambush_goes_silent_then_springs_in_view_and_flanks_with_a_cue() {
    use nullroute::audio::AmbienceCue;
    use nullroute::common::{PlaySfx, Sfx};
    use nullroute::encounters::{Ambushes, EncountersPlugin};
    use nullroute::rules::encounters::Ambush;

    // The player walks east onto the trigger. One vent is ahead (east), one is closer
    // but behind (west): the worms must come from the one in view.
    const ROWS: &[&str] = &[
        "################",
        "#..v.........v.#",
        "#P....!........#",
        "#..............#",
        "################",
    ];
    let def = parse_sector(ROWS, "[]", "[(worms: 3, extra: [Rootkit])]");
    let mut app = app_with(|app| {
        app.add_message::<AmbienceCue>()
            .add_plugins(EncountersPlugin);
    });
    let tune = app.world().resource::<Tune>().clone();
    enter_level(&mut app, &def, IVec2::new(1, 2));
    step(&mut app, 10);
    assert!(enemies(&mut app).is_empty(), "nothing before the trigger");

    // Step onto the trigger, facing east (+x).
    enter_level(&mut app, &def, IVec2::new(6, 2));
    {
        let mut q = app.world_mut().query_filtered::<&mut Look, With<Player>>();
        q.single_mut(app.world_mut()).unwrap().yaw = -std::f32::consts::FRAC_PI_2;
    }
    step(&mut app, 2);
    let state = app.world().resource::<Ambushes>().0[0];
    assert!(
        matches!(state, Ambush::Silence { .. }),
        "stepping on it starts the silence: {state:?}"
    );
    let view = *app.world().resource::<nullroute::common::PlayerView>();
    assert!(view.forward.x > 0.9, "facing east: {:?}", view.forward);
    assert!(
        enemies(&mut app).is_empty(),
        "the silence comes before the enemies"
    );

    // Collect every sound from here on, one frame at a time.
    let mut cursor = app.world().resource::<Messages<PlaySfx>>().get_cursor();
    let mut flank_cues: Vec<Vec3> = Vec::new();
    let mut run = |app: &mut App, frames: usize, cues: &mut Vec<Vec3>| {
        for _ in 0..frames {
            app.update();
            let msgs = app.world().resource::<Messages<PlaySfx>>();
            cues.extend(
                cursor
                    .read(msgs)
                    .filter(|m| m.sfx == Sfx::Flank)
                    .filter_map(|m| m.at),
            );
        }
    };
    run(
        &mut app,
        (tune.audio.ambush_silence * 60.0) as usize + 10,
        &mut flank_cues,
    );
    let all = enemies(&mut app);
    let worms: Vec<_> = all.iter().filter(|(k, _)| *k == EnemyKind::Worm).collect();
    assert_eq!(worms.len(), 3, "{all:?}");
    let ahead = Grid::center(IVec2::new(13, 1));
    for (_, p) in &worms {
        assert!(
            Vec2::new(p.x, p.z).distance(ahead) < 3.0,
            "worm {p:?} came out of the vent in view at {ahead:?}"
        );
    }
    assert!(
        !all.iter().any(|(k, _)| *k == EnemyKind::Rootkit),
        "the flank waits a beat after the worms: {all:?}"
    );
    assert!(flank_cues.is_empty(), "no flank cue before the flank");

    // A beat later the extra arrives behind, announced where it stands.
    run(
        &mut app,
        (tune.world.flank_delay * 60.0) as usize + 5,
        &mut flank_cues,
    );
    let all = enemies(&mut app);
    let extras: Vec<_> = all
        .iter()
        .filter(|(k, _)| *k == EnemyKind::Rootkit)
        .collect();
    assert_eq!(extras.len(), 1, "{all:?}");
    let me = player_pos(&mut app);
    assert!(extras[0].1.x < me.x, "the extra arrived behind the player");
    assert_eq!(flank_cues.len(), 1, "one cue per flanker: {flank_cues:?}");
    // Compared on the floor; the flanker has moved a few frames since it arrived.
    assert!(
        flank_cues[0].xz().distance(extras[0].1.xz()) < 1.5,
        "the cue plays where the flanker is: {:?} vs {:?}",
        flank_cues[0],
        extras[0].1
    );

    // Standing on a spent trigger sends nothing more.
    step(&mut app, (tune.audio.ambush_silence * 60.0) as usize + 10);
    assert_eq!(enemies(&mut app).len(), 4);
}

#[test]
fn enemies_stop_at_a_safe_room_while_it_repairs_the_player() {
    use nullroute::encounters::EncountersPlugin;

    const ROWS: &[&str] = &[
        "##############",
        "#SSSS........#",
        "#SSSS.......P#",
        "#SSSS........#",
        "##############",
    ];
    let def = parse_sector(ROWS, "[]", "[]");
    let mut app = app_with(|app| {
        app.add_plugins(EncountersPlugin);
    });
    let tune = app.world().resource::<Tune>().clone();
    enter_level(&mut app, &def, IVec2::new(2, 2));
    app.world_mut().resource_mut::<Vitals>().integrity.hp = 20.0;
    let worm = spawn_ahead(&mut app, EnemyKind::Worm, 14.0);
    step(&mut app, 240);
    let grid = app.world().resource::<LevelGrid>().0.clone();
    let p = app
        .world()
        .get::<Transform>(worm)
        .expect("worm alive")
        .translation;
    assert!(
        !grid.is_safe(Grid::cell_of(Vec2::new(p.x, p.z))),
        "the worm entered the safe room: {p:?}"
    );
    assert!(
        p.x < 6.0 * CELL,
        "the worm did come to the threshold: {p:?}"
    );
    let hp = integrity(&app);
    let cap = tune.player.max_integrity * tune.world.safe_regen_cap;
    assert!(hp > 30.0 && hp <= cap, "repaired to {hp} (cap {cap})");
}

#[test]
fn a_ransom_locked_cache_stays_until_its_ransomware_dies() {
    use nullroute::common::DamageEnemy;
    use nullroute::level::{SpawnLog, SpawnPickup};
    use nullroute::pickups::{Pickup, PickupsPlugin};
    use nullroute::rules::pickups::PickupKind;

    let mut app = app_with(|app| {
        app.add_message::<SpawnPickup>()
            .add_message::<SpawnLog>()
            .add_plugins(PickupsPlugin);
    });
    let tune = app.world().resource::<Tune>().clone();
    // Its bolts would muddy the integrity sums.
    app.insert_resource(nullroute::player::Invulnerable(true));
    let p = player_pos(&mut app);
    app.world_mut().write_message(SpawnPickup {
        kind: PickupKind::Repair,
        pos: p + Vec3::new(4.0, 0.0, 0.0),
    });
    // The cache is in the world before the ransomware wakes (as in a real sector).
    step(&mut app, 2);
    let ransom = spawn_ahead(&mut app, EnemyKind::Ransomware, 10.0);
    step(&mut app, 120);
    // Move the (now locked) cache under the player.
    let mut q = app
        .world_mut()
        .query_filtered::<(Entity, &mut Transform), With<Pickup>>();
    let (cache, mut tf) = q.single_mut(app.world_mut()).expect("one cache");
    tf.translation = p;
    app.world_mut().resource_mut::<Vitals>().integrity.hp = 40.0;
    step(&mut app, 10);
    assert!(
        app.world().get::<Pickup>(cache).is_some(),
        "locked cache stayed"
    );
    assert!(integrity(&app) <= 40.0, "a locked cache heals nothing");

    app.world_mut().write_message(DamageEnemy {
        target: ransom,
        amount: f32::MAX,
        point: p,
        dir: Vec3::X,
        knockback: 0.0,
    });
    step(&mut app, 10);
    assert!(!alive(&app, ransom));
    assert!(
        app.world().get::<Pickup>(cache).is_none(),
        "taken once unlocked"
    );
    assert!(
        integrity(&app) >= 40.0 + tune.pickups.integrity - 1.0,
        "healed to {}",
        integrity(&app)
    );
}

#[test]
fn pressing_e_at_a_log_terminal_opens_it_and_records_it_and_e_closes_it() {
    use nullroute::common::OpenLog;
    use nullroute::level::{SpawnLog, SpawnPickup};
    use nullroute::pickups::PickupsPlugin;

    const ROWS: &[&str] = &[
        "##############",
        "#............#",
        "#P..l........#",
        "#............#",
        "##############",
    ];
    let def = parse_sector(ROWS, r#"[(title: "T", body: "B")]"#, "[]");
    let mut app = app_with(|app| {
        app.add_message::<SpawnPickup>()
            .add_message::<SpawnLog>()
            .add_plugins(PickupsPlugin);
    });
    enter_level(&mut app, &def, IVec2::new(2, 2));
    // One cell (2 m) ahead: inside interact range.
    let at = Grid::center(IVec2::new(3, 2));
    app.world_mut().write_message(SpawnLog {
        index: 0,
        pos: Vec3::new(at.x, 0.0, at.y),
    });
    step(&mut app, 2);
    assert_eq!(app.world().resource::<OpenLog>().index, None);

    press_key(&mut app, KeyCode::KeyE);
    step(&mut app, 3);
    assert_eq!(app.world().resource::<OpenLog>().index, Some(0));
    assert!(app.world().resource::<Run>().logs_read.contains(&(0, 0)));

    press_key(&mut app, KeyCode::KeyE);
    step(&mut app, 3);
    assert_eq!(app.world().resource::<OpenLog>().index, None);
}

#[test]
fn the_zero_day_is_shielded_between_phases_and_its_death_wins_the_run() {
    use nullroute::boss::{BossPlugin, ZeroDay};
    use nullroute::common::DamageEnemy;
    use nullroute::level::SpawnBoss;

    let mut app = app_with(|app| {
        app.add_message::<SpawnBoss>().add_plugins(BossPlugin);
    });
    let tune = app.world().resource::<Tune>().clone();
    app.insert_resource(nullroute::player::Invulnerable(true));
    let p = player_pos(&mut app);
    app.world_mut().write_message(SpawnBoss {
        pos: p + Vec3::new(12.0, 0.0, 0.0),
    });
    step(&mut app, 3);
    let mut q = app.world_mut().query_filtered::<Entity, With<ZeroDay>>();
    let boss = q.single(app.world()).expect("the boss spawned");
    let hp = |app: &App| app.world().get::<ZeroDay>(boss).map(|b| b.hp.hp);
    let hit = |app: &mut App, amount: f32| {
        app.world_mut().write_message(DamageEnemy {
            target: boss,
            amount,
            point: p,
            dir: Vec3::X,
            knockback: 0.0,
        });
        step(app, 2);
    };

    // Down past the first threshold: it roars and shields.
    hit(&mut app, tune.boss.hp * 0.5);
    step(&mut app, 2);
    let after = hp(&app).expect("alive");
    assert!(
        app.world()
            .get::<ZeroDay>(boss)
            .unwrap()
            .mind
            .invulnerable(),
        "shielded during the phase change"
    );
    hit(&mut app, 100.0);
    assert_eq!(hp(&app), Some(after), "a shielded hit does nothing");

    // After the transition it can be hurt again, and killed.
    step(&mut app, (tune.boss.transition_time * 60.0) as usize + 10);
    hit(&mut app, 100.0);
    assert!(hp(&app).unwrap() < after, "hurt again after the transition");
    hit(&mut app, f32::MAX);
    assert!(app.world().get::<ZeroDay>(boss).unwrap().dying.is_some());
    step(&mut app, 60 * 6);
    assert!(app.world().resource::<Run>().boss_defeated);
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::Victory
    );
}

#[test]
fn pause_menu_resumes_restarts_and_quits_to_title() {
    use nullroute::level::RestartSector;
    let mut app = app();
    let state = |app: &App| *app.world().resource::<State<AppState>>().get();
    let send = |app: &mut App, c: MenuCommand| {
        app.world_mut().write_message(c);
        step(app, 2);
    };
    // (ESC in play does this; key presses cannot be injected past the input plugin.)
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Paused);
    step(&mut app, 2);
    assert_eq!(state(&app), AppState::Paused);
    assert_eq!(app.world().resource::<Menu>().current(), Some(Item::Resume));

    // ESC (back) resumes.
    send(&mut app, MenuCommand::Back);
    assert_eq!(state(&app), AppState::Playing);

    // RESTART SECTOR asks the level to rebuild and resumes play.
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Paused);
    step(&mut app, 2);
    send(&mut app, MenuCommand::Down);
    assert_eq!(
        app.world().resource::<Menu>().current(),
        Some(Item::Restart)
    );
    send(&mut app, MenuCommand::Confirm);
    assert_eq!(state(&app), AppState::Playing);
    let restarts = app.world().resource::<Messages<RestartSector>>();
    assert!(!restarts.is_empty(), "a restart was requested");

    // Settings and back, then QUIT TO TITLE ends the run and shows the title.
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Paused);
    step(&mut app, 2);
    send(&mut app, MenuCommand::Hover(2));
    send(&mut app, MenuCommand::Confirm);
    assert_eq!(
        app.world().resource::<Menu>().current(),
        Some(Item::Sensitivity)
    );
    send(&mut app, MenuCommand::Back);
    assert_eq!(
        app.world().resource::<Menu>().current(),
        Some(Item::Settings)
    );
    send(&mut app, MenuCommand::Down);
    send(&mut app, MenuCommand::Confirm);
    assert_eq!(state(&app), AppState::Title);
    assert_eq!(app.world().resource::<Menu>().current(), Some(Item::Begin));
    let mut players = app.world_mut().query_filtered::<Entity, With<Player>>();
    assert_eq!(players.iter(app.world()).count(), 0, "the run is torn down");
}
