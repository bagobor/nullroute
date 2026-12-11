//! Title, pause, settings, death and victory screens.
//!
//! One menu is open at a time. Input (keys and mouse) becomes [`MenuCommand`] messages;
//! one system applies them to the open screen; another rebuilds or restyles the UI. Tests
//! drive the menus by writing commands directly.

use crate::common::{PlaySfx, Sfx};
use crate::config::{Settings, SettingsStore, Tune};
use crate::debug::DebugFlags;
use crate::level::{RestartSector, Run, Sectors};
use crate::rules::level_data::MarkerKind;
use crate::state::{AppState, InRun};
use bevy::app::AppExit;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;

/// Menu text colour (matches the HUD).
const TEXT: Color = Color::srgb(0.72, 0.93, 1.0);
/// Unselected items.
const DIM: Color = Color::srgba(0.72, 0.93, 1.0, 0.42);
/// Titles of hostile screens and the enemy colour.
const HOSTILE: Color = Color::srgb(1.0, 0.25, 0.65);
/// Screen backdrop over the paused game.
const SHADE: Color = Color::srgba(0.0, 0.0, 0.0, 0.72);
/// Seconds a death or victory screen ignores input (a held trigger must not skip it).
const INPUT_GRACE: f32 = 0.6;
/// Rows and columns of the title's hex backdrop, and its refresh interval (s).
const HEX_ROWS: usize = 70;
const HEX_COLS: usize = 22;
const HEX_TICK: f32 = 0.09;

/// A menu screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// Title.
    Title,
    /// Pause.
    Pause,
    /// Settings (returns to the screen it was opened from).
    Settings,
    /// Integrity lost.
    Dead,
    /// The zero-day is gone.
    Victory,
}

/// A menu entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// Start a new run.
    Begin,
    /// Close the pause menu.
    Resume,
    /// Rebuild the sector from its checkpoint.
    Restart,
    /// Retry the sector after dying.
    Retry,
    /// Open settings.
    Settings,
    /// Mouse sensitivity (left/right adjusts).
    Sensitivity,
    /// Master volume (left/right adjusts).
    Volume,
    /// Reduce flashing and screen motion (toggle).
    ReduceFlashing,
    /// Leave settings.
    Back,
    /// Abandon the run.
    QuitToTitle,
    /// Close the game.
    Quit,
}

/// The entries of a screen, top to bottom.
pub fn items(screen: Screen) -> &'static [Item] {
    match screen {
        Screen::Title => &[Item::Begin, Item::Settings, Item::Quit],
        Screen::Pause => &[
            Item::Resume,
            Item::Restart,
            Item::Settings,
            Item::QuitToTitle,
        ],
        Screen::Settings => &[
            Item::Sensitivity,
            Item::Volume,
            Item::ReduceFlashing,
            Item::Back,
        ],
        Screen::Dead => &[Item::Retry, Item::QuitToTitle],
        Screen::Victory => &[Item::Begin, Item::QuitToTitle],
    }
}

fn label(item: Item, screen: Screen, s: &Settings) -> String {
    match item {
        Item::Begin if screen == Screen::Victory => "RUN AGAIN".into(),
        Item::Begin => "BEGIN RUN".into(),
        Item::Resume => "RESUME".into(),
        Item::Restart => "RESTART SECTOR".into(),
        Item::Retry => "RECONNECT".into(),
        Item::Settings => "SETTINGS".into(),
        Item::Sensitivity => format!("MOUSE SENSITIVITY   < {:.1} >", s.sensitivity),
        Item::Volume => format!("VOLUME   < {:>3.0}% >", s.volume * 100.0),
        Item::ReduceFlashing => format!(
            "REDUCE FLASHING   [{}]",
            if s.reduce_effects { "ON" } else { "OFF" }
        ),
        Item::Back => "BACK".into(),
        Item::QuitToTitle => "QUIT TO TITLE".into(),
        Item::Quit => "QUIT".into(),
    }
}

/// A navigation command for the open menu.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub enum MenuCommand {
    /// Previous item.
    Up,
    /// Next item.
    Down,
    /// Decrease a value.
    Left,
    /// Increase a value.
    Right,
    /// Activate the selected item.
    Confirm,
    /// Close or go back.
    Back,
    /// The pointer moved onto item `n`.
    Hover(usize),
}

/// The open menu.
#[derive(Resource, Debug, Clone, Default)]
pub struct Menu {
    /// Open screen, if any.
    pub screen: Option<Screen>,
    /// Selected item.
    pub selected: usize,
    /// Where settings return to.
    settings_from: Option<Screen>,
    /// Seconds since the screen opened (real time).
    age: f32,
    /// The UI must be rebuilt.
    dirty: bool,
}

impl Menu {
    fn open(&mut self, screen: Screen) {
        self.screen = Some(screen);
        self.selected = 0;
        self.age = 0.0;
        self.dirty = true;
    }

    fn close(&mut self) {
        self.screen = None;
        self.dirty = true;
    }

    /// The selected item of the open screen.
    pub fn current(&self) -> Option<Item> {
        self.screen
            .and_then(|s| items(s).get(self.selected).copied())
    }
}

#[derive(Component)]
struct MenuRoot;
#[derive(Component)]
struct MenuItem(usize);
#[derive(Component)]
struct MenuCamera;
#[derive(Component)]
struct HexBackdrop;

fn open_title(
    mut menu: ResMut<Menu>,
    flags: Option<Res<DebugFlags>>,
    mut skipped: Local<bool>,
    mut next: ResMut<NextState<AppState>>,
) {
    // Debug flags that jump into play skip the title once, on launch.
    if !*skipped && flags.is_some_and(|f| f.skips_title()) {
        *skipped = true;
        next.set(AppState::Playing);
        return;
    }
    *skipped = true;
    menu.open(Screen::Title);
}

fn open_pause(mut menu: ResMut<Menu>) {
    menu.open(Screen::Pause);
}

fn open_dead(mut menu: ResMut<Menu>) {
    menu.open(Screen::Dead);
}

fn open_victory(mut menu: ResMut<Menu>) {
    menu.open(Screen::Victory);
}

fn close_menu(mut menu: ResMut<Menu>) {
    menu.close();
}

fn toggle_pause(keys: Res<ButtonInput<KeyCode>>, mut next: ResMut<NextState<AppState>>) {
    if keys.just_pressed(KeyCode::Escape) {
        next.set(AppState::Paused);
    }
}

/// Keys and mouse become menu commands.
fn read_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    menu: Res<Menu>,
    buttons: Query<(&MenuItem, &RelativeCursorPosition)>,
    mut last_cursor: Local<Option<Vec2>>,
    mut out: MessageWriter<MenuCommand>,
) {
    if menu.screen.is_none() {
        return;
    }
    let any = |k: &[KeyCode]| k.iter().any(|k| keys.just_pressed(*k));
    if any(&[KeyCode::KeyW, KeyCode::ArrowUp]) {
        out.write(MenuCommand::Up);
    }
    if any(&[KeyCode::KeyS, KeyCode::ArrowDown]) {
        out.write(MenuCommand::Down);
    }
    if any(&[KeyCode::KeyA, KeyCode::ArrowLeft]) {
        out.write(MenuCommand::Left);
    }
    if any(&[KeyCode::KeyD, KeyCode::ArrowRight]) {
        out.write(MenuCommand::Right);
    }
    if any(&[KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space]) {
        out.write(MenuCommand::Confirm);
    }
    if any(&[KeyCode::Escape, KeyCode::Backspace]) {
        out.write(MenuCommand::Back);
    }
    // The pointer selects only when it moves, so a resting mouse does not fight the keys.
    let cursor = windows.iter().find_map(|w| w.cursor_position());
    let moved = cursor.is_some() && cursor != *last_cursor;
    *last_cursor = cursor;
    let clicked = mouse.just_pressed(MouseButton::Left);
    for (item, rel) in &buttons {
        if !rel.cursor_over() {
            continue;
        }
        if moved && item.0 != menu.selected {
            out.write(MenuCommand::Hover(item.0));
        }
        if clicked {
            if item.0 != menu.selected {
                out.write(MenuCommand::Hover(item.0));
            }
            // Clicking a value's left or right half adjusts it; elsewhere it activates.
            let value = matches!(
                menu.screen.map(|s| items(s)[item.0]),
                Some(Item::Sensitivity | Item::Volume)
            );
            let left = rel.normalized.is_some_and(|n| n.x < 0.5);
            out.write(match (value, left) {
                (true, true) => MenuCommand::Left,
                (true, false) => MenuCommand::Right,
                _ => MenuCommand::Confirm,
            });
        }
    }
}

/// What applying a command changed outside the menu.
#[allow(clippy::too_many_arguments)]
fn apply(
    time: Res<Time<Real>>,
    tune: Res<Tune>,
    flags: Option<Res<DebugFlags>>,
    store: Option<Res<SettingsStore>>,
    mut msgs: MessageReader<MenuCommand>,
    mut menu: ResMut<Menu>,
    mut settings: ResMut<Settings>,
    mut run: ResMut<Run>,
    mut next: ResMut<NextState<AppState>>,
    mut out: (
        MessageWriter<PlaySfx>,
        MessageWriter<RestartSector>,
        MessageWriter<AppExit>,
    ),
) {
    let (sfx, restart, exit) = &mut out;
    menu.age += time.delta_secs();
    let Some(screen) = menu.screen else {
        msgs.clear();
        return;
    };
    let grace = matches!(screen, Screen::Dead | Screen::Victory) && menu.age < INPUT_GRACE;
    let list = items(screen);
    for cmd in msgs.read() {
        if grace {
            continue;
        }
        let item = list[menu.selected.min(list.len() - 1)];
        match *cmd {
            MenuCommand::Up => {
                menu.selected = (menu.selected + list.len() - 1) % list.len();
                sfx.write(PlaySfx::ui(Sfx::UiMove));
            }
            MenuCommand::Down => {
                menu.selected = (menu.selected + 1) % list.len();
                sfx.write(PlaySfx::ui(Sfx::UiMove));
            }
            MenuCommand::Hover(n) if n < list.len() => {
                menu.selected = n;
                sfx.write(PlaySfx::ui(Sfx::UiMove).gain(0.5));
            }
            MenuCommand::Hover(_) => {}
            MenuCommand::Left | MenuCommand::Right => {
                let step = if *cmd == MenuCommand::Left { -1.0 } else { 1.0 };
                match item {
                    Item::Sensitivity => settings.nudge_sensitivity(step),
                    Item::Volume => settings.nudge_volume(step),
                    Item::ReduceFlashing => settings.reduce_effects = !settings.reduce_effects,
                    _ => continue,
                }
                sfx.write(PlaySfx::ui(Sfx::UiMove));
            }
            MenuCommand::Back => match screen {
                Screen::Settings => {
                    if let Some(store) = &store {
                        store.save(&settings);
                    }
                    let from = menu.settings_from.unwrap_or(Screen::Title);
                    menu.open(from);
                    menu.selected = items(from)
                        .iter()
                        .position(|i| *i == Item::Settings)
                        .unwrap_or(0);
                    sfx.write(PlaySfx::ui(Sfx::UiMove));
                }
                Screen::Pause => {
                    next.set(AppState::Playing);
                    sfx.write(PlaySfx::ui(Sfx::UiConfirm));
                }
                _ => {}
            },
            MenuCommand::Confirm => {
                sfx.write(PlaySfx::ui(Sfx::UiConfirm));
                match item {
                    Item::Begin => {
                        let flags = flags.as_deref().cloned().unwrap_or_default();
                        *run = Run::fresh(&tune, flags.sector.unwrap_or(0));
                        if flags.all_weapons {
                            run.checkpoint.weapons = [true; 4];
                        }
                        next.set(AppState::Playing);
                    }
                    Item::Resume => next.set(AppState::Playing),
                    Item::Restart => {
                        restart.write(RestartSector);
                        next.set(AppState::Playing);
                    }
                    Item::Retry => {
                        run.checkpoint = run.checkpoint.for_retry(&tune);
                        run.deaths += 1;
                        next.set(AppState::Playing);
                    }
                    Item::Settings => {
                        menu.settings_from = Some(screen);
                        menu.open(Screen::Settings);
                    }
                    Item::ReduceFlashing => {
                        settings.reduce_effects = !settings.reduce_effects;
                    }
                    Item::Sensitivity | Item::Volume => {}
                    Item::Back => {
                        if let Some(store) = &store {
                            store.save(&settings);
                        }
                        let from = menu.settings_from.unwrap_or(Screen::Title);
                        menu.open(from);
                    }
                    Item::QuitToTitle => next.set(AppState::Title),
                    Item::Quit => {
                        exit.write(AppExit::Success);
                    }
                }
                // Activating something on one screen ends this frame's input for it.
                break;
            }
        }
    }
}

fn total_logs(sectors: &Sectors) -> usize {
    sectors
        .0
        .iter()
        .map(|d| {
            d.markers
                .iter()
                .filter(|m| matches!(m.kind, MarkerKind::Log(_)))
                .count()
        })
        .sum()
}

fn header(screen: Screen, run: &Run, sectors: Option<&Sectors>) -> (String, Color, Vec<String>) {
    match screen {
        Screen::Title => (
            "NULL ROUTE".into(),
            TEXT,
            vec![
                "// the network is compromised. something is listening.".into(),
                String::new(),
            ],
        ),
        Screen::Pause => ("LINK SUSPENDED".into(), TEXT, vec![]),
        Screen::Settings => ("SETTINGS".into(), TEXT, vec![]),
        Screen::Dead => (
            "CONNECTION TERMINATED".into(),
            HOSTILE,
            vec![
                "integrity reached zero. the sector rolls back to its last checkpoint.".into(),
                String::new(),
            ],
        ),
        Screen::Victory => {
            let secs = run.elapsed.max(0.0) as u32;
            let logs = sectors.map_or(0, total_logs);
            (
                "ZERO-DAY REMOVED".into(),
                TEXT,
                vec![
                    "route restored. the network is quiet.".into(),
                    String::new(),
                    format!("TIME          {:02}:{:02}", secs / 60, secs % 60),
                    format!("DISCONNECTS   {}", run.deaths),
                    format!("LOGS READ     {} / {}", run.logs_read.len(), logs),
                    String::new(),
                ],
            )
        }
    }
}

fn text(s: impl Into<String>, size: f32, color: Color) -> (Text, TextFont, TextColor) {
    (
        Text::new(s),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

/// Rebuilds the open screen when it changes; restyles items every frame.
#[allow(clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    mut menu: ResMut<Menu>,
    settings: Res<Settings>,
    run: Res<Run>,
    sectors: Option<Res<Sectors>>,
    roots: Query<Entity, With<MenuRoot>>,
    mut entries: Query<(&MenuItem, &mut Text, &mut TextColor)>,
) {
    if menu.dirty {
        menu.dirty = false;
        for e in &roots {
            commands.entity(e).despawn();
        }
        let Some(screen) = menu.screen else { return };
        let (title, title_color, lines) = header(screen, &run, sectors.as_deref());
        let backdrop = match screen {
            Screen::Pause | Screen::Settings => SHADE,
            _ => Color::BLACK,
        };
        commands
            .spawn((
                MenuRoot,
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100.0),
                    height: percent(100.0),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    padding: UiRect::left(percent(12.0)),
                    row_gap: px(10.0),
                    ..default()
                },
                BackgroundColor(backdrop),
                GlobalZIndex(10),
            ))
            .with_children(|c| {
                if screen == Screen::Title {
                    c.spawn((
                        HexBackdrop,
                        Node {
                            position_type: PositionType::Absolute,
                            right: percent(6.0),
                            top: px(0.0),
                            ..default()
                        },
                        text("", 13.0, Color::srgba(0.72, 0.93, 1.0, 0.045)),
                    ));
                }
                let size = if screen == Screen::Title { 72.0 } else { 44.0 };
                c.spawn(text(title, size, title_color));
                for l in lines {
                    c.spawn(text(l, 17.0, DIM));
                }
                if screen == Screen::Title {
                    c.spawn(text(
                        "[!] UNKNOWN PROCESS IN RING 0  //  SIGNATURE: NONE",
                        14.0,
                        HOSTILE.with_alpha(0.8),
                    ));
                }
                c.spawn(Node {
                    height: px(18.0),
                    ..default()
                });
                for (i, item) in items(screen).iter().enumerate() {
                    c.spawn((
                        MenuItem(i),
                        RelativeCursorPosition::default(),
                        Node {
                            padding: UiRect::axes(px(0.0), px(4.0)),
                            min_width: px(420.0),
                            ..default()
                        },
                        text(label(*item, screen, &settings), 24.0, DIM),
                    ));
                }
                c.spawn(Node {
                    height: px(26.0),
                    ..default()
                });
                c.spawn(text(
                    match screen {
                        Screen::Settings => {
                            "W/S or mouse to choose  -  A/D or click to adjust  -  ESC back"
                        }
                        Screen::Pause => {
                            "W/S or mouse to choose  -  ENTER to select  -  ESC resume"
                        }
                        _ => "W/S or mouse to choose  -  ENTER to select",
                    },
                    13.0,
                    Color::srgba(0.72, 0.93, 1.0, 0.28),
                ));
            });
        return;
    }
    let Some(screen) = menu.screen else { return };
    for (item, mut t, mut col) in &mut entries {
        let Some(&it) = items(screen).get(item.0) else {
            continue;
        };
        let selected = item.0 == menu.selected;
        let want = if selected {
            format!("> {}", label(it, screen, &settings))
        } else {
            format!("  {}", label(it, screen, &settings))
        };
        if t.0 != want {
            t.0 = want;
        }
        col.0 = if selected { TEXT } else { DIM };
    }
}

/// The title's backdrop: a slowly rewriting hex dump.
fn animate_hex(
    time: Res<Time<Real>>,
    settings: Res<Settings>,
    mut q: Query<&mut Text, With<HexBackdrop>>,
    mut clock: Local<f32>,
    mut seed: Local<u64>,
) {
    let Ok(mut t) = q.single_mut() else { return };
    *clock -= time.delta_secs();
    if *clock > 0.0 && !t.0.is_empty() {
        return;
    }
    *clock = if settings.reduce_effects {
        2.0
    } else {
        HEX_TICK
    };
    let mut rng = crate::rules::rng::Rng::new(0x5EED ^ *seed);
    *seed = seed.wrapping_add(1);
    let mut s = String::with_capacity(HEX_ROWS * (HEX_COLS * 3 + 12));
    for row in 0..HEX_ROWS {
        s.push_str(&format!("{:08x}  ", (row as u64 + *seed) * 16));
        for _ in 0..HEX_COLS / 2 {
            s.push_str(&format!("{:02x} ", rng.index(256)));
        }
        s.push('\n');
    }
    t.0 = s;
}

/// Outside a run there is no player camera, so the menus bring their own.
fn menu_camera(
    mut commands: Commands,
    in_run: Option<Res<State<InRun>>>,
    cams: Query<Entity, With<MenuCamera>>,
) {
    match (in_run.is_some(), cams.is_empty()) {
        (false, true) => {
            commands.spawn((
                MenuCamera,
                Camera2d,
                Camera {
                    clear_color: ClearColorConfig::Custom(Color::BLACK),
                    ..default()
                },
            ));
        }
        (true, false) => {
            for e in &cams {
                commands.entity(e).despawn();
            }
        }
        _ => {}
    }
}

/// Screens and top-level navigation.
pub struct MenusPlugin;

impl Plugin for MenusPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Menu>()
            .add_message::<MenuCommand>()
            .add_message::<RestartSector>()
            .add_message::<AppExit>()
            .add_systems(OnEnter(AppState::Title), open_title)
            .add_systems(OnEnter(AppState::Paused), open_pause)
            .add_systems(OnEnter(AppState::Dead), open_dead)
            .add_systems(OnEnter(AppState::Victory), open_victory)
            .add_systems(OnEnter(AppState::Playing), close_menu)
            .add_systems(Update, toggle_pause.run_if(in_state(AppState::Playing)))
            .add_systems(
                Update,
                (read_input, apply, draw, animate_hex, menu_camera).chain(),
            );
    }
}
