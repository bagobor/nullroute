//! The sector title card, pickup toasts, held auth tokens, context hints (locked doors,
//! encrypted caches, logs, safe rooms) and the log reader.

use super::widgets::{HUD_COLOR, HUD_CORRUPT, HUD_DIM, HUD_WARN, hud_text};
use crate::common::{OpenLog, PickedUp, PlayerView};
use crate::config::Tune;
use crate::encounters::InSafeRoom;
use crate::enemies::hazards::RansomLock;
use crate::level::props::KEY_COLORS;
use crate::level::{CurrentSector, Door, DoorKind, EnterSector, Run};
use crate::pickups::{LogPoint, Pickup};
use crate::rules::pickups::PickupKind;
use crate::state::InRun;
use bevy::prelude::*;

/// Title card timing (s): fade in, hold, fade out.
const CARD_IN: f32 = 0.5;
const CARD_HOLD: f32 = 3.2;
const CARD_OUT: f32 = 1.2;
/// Seconds a pickup toast stays up, and how many can stack.
const TOAST_LIFE: f32 = 2.6;
const TOAST_MAX: usize = 4;
/// Log text types on at this many characters per second.
const LOG_CPS: f32 = 90.0;
/// Hints for doors show within this distance of the door's centre (m).
const DOOR_HINT_RANGE: f32 = 3.0;
/// Facing needed for the "read log" hint (matches the pickups plugin).
const LOG_FACING: f32 = 0.5;

/// Width of the boss integrity bar (px).
const BOSS_BAR_W: f32 = 520.0;

/// Names of the auth token colours, by index.
pub const KEY_NAMES: [&str; 3] = ["BLUE", "AMBER", "WHITE"];

#[derive(Component)]
pub(super) struct CardRoot;
#[derive(Component)]
pub(super) struct CardTitle;
#[derive(Component)]
pub(super) struct CardSub;
#[derive(Component)]
pub(super) struct ToastLayer;
#[derive(Component)]
pub(super) struct Toast {
    life: f32,
}
#[derive(Component)]
pub(super) struct KeySlot(usize);
#[derive(Component)]
pub(super) struct HintText;
#[derive(Component)]
pub(super) struct BossRoot;
#[derive(Component)]
pub(super) struct BossName;
#[derive(Component)]
pub(super) struct BossFill;
#[derive(Component)]
pub(super) struct LogPanel;
#[derive(Component)]
pub(super) struct LogTitle;
#[derive(Component)]
pub(super) struct LogBody;

/// Seconds since the current sector was entered (drives the title card).
#[derive(Resource, Debug)]
pub(super) struct CardClock(f32);

impl Default for CardClock {
    fn default() -> Self {
        Self(f32::MAX)
    }
}

/// Builds the feed widgets for a run.
pub(super) fn spawn_feed(mut commands: Commands) {
    // Title card, upper middle.
    commands
        .spawn((
            CardRoot,
            Node {
                position_type: PositionType::Absolute,
                top: percent(30.0),
                width: percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(8.0),
                ..default()
            },
            Visibility::Hidden,
            DespawnOnExit(InRun),
        ))
        .with_children(|c| {
            c.spawn((CardTitle, hud_text("", 34.0, HUD_COLOR)));
            c.spawn((CardSub, hud_text("", 15.0, HUD_DIM)));
        });
    // Toasts, bottom left above the integrity readout.
    commands.spawn((
        ToastLayer,
        Node {
            position_type: PositionType::Absolute,
            left: px(24.0),
            bottom: px(110.0),
            flex_direction: FlexDirection::ColumnReverse,
            row_gap: px(4.0),
            ..default()
        },
        DespawnOnExit(InRun),
    ));
    // Held tokens, top left.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(24.0),
                top: px(22.0),
                column_gap: px(6.0),
                align_items: AlignItems::Center,
                ..default()
            },
            DespawnOnExit(InRun),
        ))
        .with_children(|c| {
            for (k, color) in KEY_COLORS.iter().enumerate() {
                c.spawn((
                    KeySlot(k),
                    Node {
                        width: px(22.0),
                        height: px(14.0),
                        border: UiRect::all(px(1.0)),
                        ..default()
                    },
                    BackgroundColor(Color::from(*color).with_alpha(0.85)),
                    BorderColor::from(HUD_COLOR),
                    Visibility::Hidden,
                ));
            }
        });
    // Context hint, under the patch prompt.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: percent(73.0),
                width: percent(100.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            DespawnOnExit(InRun),
        ))
        .with_children(|c| {
            c.spawn((HintText, hud_text("", 15.0, HUD_COLOR)));
        });
    // Boss bar, under the status strip.
    commands
        .spawn((
            BossRoot,
            Node {
                position_type: PositionType::Absolute,
                top: px(64.0),
                width: percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(5.0),
                ..default()
            },
            Visibility::Hidden,
            DespawnOnExit(InRun),
        ))
        .with_children(|c| {
            c.spawn((BossName, hud_text("", 15.0, HUD_CORRUPT)));
            c.spawn((
                Node {
                    width: px(BOSS_BAR_W),
                    height: px(8.0),
                    border: UiRect::all(px(1.0)),
                    padding: UiRect::all(px(1.0)),
                    ..default()
                },
                BorderColor::from(HUD_DIM),
            ))
            .with_children(|b| {
                b.spawn((
                    BossFill,
                    Node {
                        width: percent(100.0),
                        height: percent(100.0),
                        ..default()
                    },
                    BackgroundColor(HUD_CORRUPT),
                ));
            });
        });
    // Log reader, left of centre so the crosshair stays clear.
    commands
        .spawn((
            LogPanel,
            Node {
                position_type: PositionType::Absolute,
                left: percent(6.0),
                top: percent(16.0),
                width: percent(40.0),
                flex_direction: FlexDirection::Column,
                row_gap: px(10.0),
                padding: UiRect::all(px(18.0)),
                border: UiRect::all(px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.02, 0.03, 0.88)),
            BorderColor::from(HUD_DIM),
            Visibility::Hidden,
            DespawnOnExit(InRun),
        ))
        .with_children(|c| {
            c.spawn((LogTitle, hud_text("", 16.0, HUD_WARN)));
            c.spawn((LogBody, hud_text("", 14.0, HUD_COLOR)));
            c.spawn(hud_text("[E] CLOSE", 12.0, HUD_DIM));
        });
}

/// Shows the sector's name and subtitle on entry, then fades it.
#[allow(clippy::type_complexity)]
pub(super) fn title_card(
    time: Res<Time>,
    mut clock: ResMut<CardClock>,
    mut enter: MessageReader<EnterSector>,
    current: Option<Res<CurrentSector>>,
    mut root: Query<&mut Visibility, With<CardRoot>>,
    mut title: Query<(&mut Text, &mut TextColor), (With<CardTitle>, Without<CardSub>)>,
    mut sub: Query<(&mut Text, &mut TextColor), (With<CardSub>, Without<CardTitle>)>,
) {
    if enter.read().last().is_some() {
        clock.0 = 0.0;
    }
    clock.0 += time.delta_secs();
    let t = clock.0;
    let alpha = if t < CARD_IN {
        t / CARD_IN
    } else if t < CARD_IN + CARD_HOLD {
        1.0
    } else {
        (1.0 - (t - CARD_IN - CARD_HOLD) / CARD_OUT).max(0.0)
    };
    let Ok(mut vis) = root.single_mut() else {
        return;
    };
    *vis = if alpha > 0.0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let Some(current) = current else { return };
    if let Ok((mut text, mut color)) = title.single_mut() {
        text.0.clone_from(&current.def.meta.name);
        color.0 = HUD_COLOR.with_alpha(alpha);
    }
    if let Ok((mut text, mut color)) = sub.single_mut() {
        text.0 = current.def.meta.subtitle.to_uppercase();
        color.0 = HUD_DIM.with_alpha(0.45 * alpha);
    }
}

/// Adds a toast per pickup and ages them out.
pub(super) fn toasts(
    mut commands: Commands,
    time: Res<Time>,
    tune: Res<Tune>,
    mut picked: MessageReader<PickedUp>,
    layer: Query<Entity, With<ToastLayer>>,
    mut q: Query<(Entity, &mut Toast, &mut TextColor)>,
) {
    let Ok(layer) = layer.single() else { return };
    let dt = time.delta_secs();
    let mut live = q.iter().count();
    for p in picked.read() {
        let (line, color) = match p.kind {
            PickupKind::Repair => (format!("+{:.0} INTEGRITY", p.amount), HUD_COLOR),
            PickupKind::Cycles => (format!("+{:.0} CYCLES", p.amount), HUD_COLOR),
            PickupKind::Weapon(slot) if p.amount == 0.0 => (
                format!(
                    "{} ACQUIRED  [{}]",
                    tune.weapon(slot).name,
                    slot.index() + 1
                ),
                HUD_WARN,
            ),
            PickupKind::Weapon(_) => (format!("+{:.0} CYCLES", p.amount), HUD_COLOR),
            PickupKind::Key(k) => {
                let k = (k as usize).min(2);
                (
                    format!("AUTH TOKEN // {}", KEY_NAMES[k]),
                    Color::from(KEY_COLORS[k]),
                )
            }
        };
        if live >= TOAST_MAX {
            // Oldest goes first.
            if let Some((e, _, _)) = q.iter().min_by(|a, b| a.1.life.total_cmp(&b.1.life)) {
                commands.entity(e).despawn();
                live -= 1;
            }
        }
        commands
            .entity(layer)
            .with_child((Toast { life: TOAST_LIFE }, hud_text(line, 15.0, color)));
        live += 1;
    }
    for (e, mut toast, mut color) in &mut q {
        toast.life -= dt;
        if toast.life <= 0.0 {
            commands.entity(e).despawn();
        } else {
            color.0 = color.0.with_alpha((toast.life / 0.6).min(1.0));
        }
    }
}

/// Shows the auth tokens held.
pub(super) fn key_slots(run: Res<Run>, mut q: Query<(&KeySlot, &mut Visibility)>) {
    for (slot, mut vis) in &mut q {
        *vis = if run.keys[slot.0] {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// Picks the most useful hint for where the player stands.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn hints(
    tune: Res<Tune>,
    view: Res<PlayerView>,
    run: Res<Run>,
    open: Res<OpenLog>,
    safe: Res<InSafeRoom>,
    logs: Query<&Transform, With<LogPoint>>,
    pickups: Query<(&Transform, &RansomLock), With<Pickup>>,
    doors: Query<&Door>,
    mut hint: Query<(&mut Text, &mut TextColor), With<HintText>>,
) {
    let Ok((mut text, mut color)) = hint.single_mut() else {
        return;
    };
    let me = Vec2::new(view.pos.x, view.pos.z);
    let fwd = Vec2::new(view.forward.x, view.forward.z).normalize_or_zero();
    let flat = |tf: &Transform| Vec2::new(tf.translation.x, tf.translation.z);
    let (line, c): (String, Color) = if !view.alive || open.index.is_some() {
        (String::new(), HUD_COLOR)
    } else if logs.iter().any(|tf| {
        let to = flat(tf) - me;
        to.length() <= tune.player.interact_range && to.normalize_or_zero().dot(fwd) >= LOG_FACING
    }) {
        ("[E] READ LOG".into(), HUD_COLOR)
    } else if pickups
        .iter()
        .any(|(tf, lock)| lock.holders > 0 && flat(tf).distance(me) <= tune.pickups.radius * 2.0)
    {
        (
            "CACHE ENCRYPTED // TERMINATE THE RANSOMWARE".into(),
            HUD_CORRUPT,
        )
    } else if let Some(door) = doors.iter().find(|d| {
        d.open < 0.5
            && !d.unlocked(&run)
            && crate::rules::grid::Grid::center(d.cell).distance(me) <= DOOR_HINT_RANGE
    }) {
        if door.ransom_locks > 0 {
            ("DOOR HELD BY RANSOMWARE".into(), HUD_CORRUPT)
        } else {
            match door.kind {
                DoorKind::Locked(k) => {
                    let k = (k as usize).min(2);
                    (
                        format!("REQUIRES {} AUTH TOKEN", KEY_NAMES[k]),
                        Color::from(KEY_COLORS[k]),
                    )
                }
                DoorKind::Gate => ("GATE SEALED // PATCH EVERY BREACH".into(), HUD_WARN),
                DoorKind::Auto => (String::new(), HUD_COLOR),
            }
        }
    } else if safe.0 {
        ("ISOLATED SEGMENT // SAFE".into(), HUD_DIM)
    } else {
        (String::new(), HUD_COLOR)
    };
    if text.0 != line {
        text.0 = line;
    }
    color.0 = c;
}

/// Draws the open log, typing its body on.
#[allow(clippy::type_complexity)]
pub(super) fn log_panel(
    open: Res<OpenLog>,
    settings: Res<crate::config::Settings>,
    current: Option<Res<CurrentSector>>,
    mut panel: Query<&mut Visibility, With<LogPanel>>,
    mut title: Query<&mut Text, (With<LogTitle>, Without<LogBody>)>,
    mut body: Query<&mut Text, (With<LogBody>, Without<LogTitle>)>,
) {
    let Ok(mut vis) = panel.single_mut() else {
        return;
    };
    let log = current
        .as_ref()
        .and_then(|c| open.index.and_then(|i| c.def.meta.logs.get(i)));
    let Some(log) = log else {
        *vis = Visibility::Hidden;
        return;
    };
    *vis = Visibility::Inherited;
    if let Ok(mut t) = title.single_mut()
        && t.0 != log.title
    {
        t.0.clone_from(&log.title);
    }
    if let Ok(mut b) = body.single_mut() {
        let shown = if settings.reduce_effects {
            log.body.chars().count()
        } else {
            (open.age * LOG_CPS) as usize
        };
        let s: String = log.body.chars().take(shown).collect();
        if b.0 != s {
            b.0 = s;
        }
    }
}

/// The zero-day's name, phase and integrity.
#[allow(clippy::type_complexity)]
pub(super) fn boss_bar(
    boss: Res<crate::boss::BossView>,
    mut root: Query<&mut Visibility, With<BossRoot>>,
    mut name: Query<&mut Text, With<BossName>>,
    mut fill: Query<(&mut Node, &mut BackgroundColor), With<BossFill>>,
) {
    let Ok(mut vis) = root.single_mut() else {
        return;
    };
    if !boss.active {
        *vis = Visibility::Hidden;
        return;
    }
    *vis = Visibility::Inherited;
    if let Ok(mut t) = name.single_mut() {
        let line = if boss.shielded {
            format!("ZERO-DAY // {} // SHIELDED", boss.phase)
        } else {
            format!("ZERO-DAY // {}", boss.phase)
        };
        if t.0 != line {
            t.0 = line;
        }
    }
    if let Ok((mut n, mut bg)) = fill.single_mut() {
        n.width = percent(boss.hp.clamp(0.0, 1.0) * 100.0);
        bg.0 = if boss.shielded {
            HUD_COLOR
        } else {
            HUD_CORRUPT
        };
    }
}
