//! The sector status strip (top centre), the patch prompt and compile bar (under the
//! crosshair), and the corruption's fake error dialogs.

use super::HudRng;
use super::widgets::{HUD_COLOR, HUD_CORRUPT, HUD_DIM, HUD_WARN, hud_text};
use crate::breach::BreachCensus;
use crate::common::{CorruptionView, PlaySfx, Sfx};
use crate::config::{Settings, Tune};
use crate::level::{CurrentSector, Run};
use crate::rules::hud_lies;
use crate::state::InRun;
use bevy::prelude::*;

/// Seconds a fake error dialog stays up.
const DIALOG_LIFE: f32 = 2.4;
/// At most this many fake dialogs at once.
const DIALOG_MAX: usize = 3;
/// Width of the status bars (px).
const BAR_W: f32 = 220.0;

/// Sector name line.
#[derive(Component)]
pub struct SectorText;
/// "BREACHES n OPEN" / "ROUTE OPEN" line.
#[derive(Component)]
pub struct BreachText;
/// Corruption percentage text.
#[derive(Component)]
pub struct CorruptionText;
/// Corruption bar fill.
#[derive(Component)]
pub struct CorruptionFill;
/// Centre prompt ("[E] DEPLOY PATCH", "HOLD THE AREA").
#[derive(Component)]
pub struct PromptText;
/// Compile bar frame and fill.
#[derive(Component)]
pub struct CompileFrame;
/// Compile bar fill.
#[derive(Component)]
pub struct CompileFill;
/// A fake error dialog.
#[derive(Component)]
pub struct ErrorDialog {
    life: f32,
}
/// Where fake dialogs are parented.
#[derive(Component)]
pub struct DialogLayer;

fn fill_bar(parent: &mut ChildSpawnerCommands, fill: impl Component, color: Color) {
    parent
        .spawn((
            Node {
                width: px(BAR_W),
                height: px(4.0),
                border: UiRect::all(px(1.0)),
                ..default()
            },
            BorderColor::from(HUD_DIM),
        ))
        .with_children(|b| {
            b.spawn((
                fill,
                Node {
                    width: percent(0.0),
                    height: percent(100.0),
                    ..default()
                },
                BackgroundColor(color),
            ));
        });
}

/// Spawns the status strip, prompt and dialog layer.
pub fn spawn_status(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(18.0),
                width: percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(4.0),
                ..default()
            },
            DespawnOnExit(InRun),
        ))
        .with_children(|c| {
            c.spawn((SectorText, hud_text("", 14.0, HUD_DIM)));
            c.spawn((BreachText, hud_text("", 18.0, HUD_COLOR)));
            c.spawn((CorruptionText, hud_text("", 12.0, HUD_CORRUPT)));
            fill_bar(c, CorruptionFill, HUD_CORRUPT);
        });
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: percent(66.0),
                width: percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(6.0),
                ..default()
            },
            DespawnOnExit(InRun),
        ))
        .with_children(|c| {
            c.spawn((PromptText, hud_text("", 16.0, HUD_COLOR)));
            c.spawn((CompileFrame, Node::default(), Visibility::Hidden))
                .with_children(|f| fill_bar(f, CompileFill, HUD_COLOR));
        });
    commands.spawn((
        DialogLayer,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100.0),
            height: percent(100.0),
            ..default()
        },
        DespawnOnExit(InRun),
    ));
}

/// Keeps the strip, prompt and compile bar in step with the run.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn refresh_status(
    run: Res<Run>,
    census: Res<BreachCensus>,
    corruption: Res<CorruptionView>,
    sector: Option<Res<CurrentSector>>,
    time: Res<Time<Real>>,
    mut texts: ParamSet<(
        Query<(&mut Text, &mut TextColor), With<SectorText>>,
        Query<(&mut Text, &mut TextColor), With<BreachText>>,
        Query<&mut Text, With<CorruptionText>>,
        Query<(&mut Text, &mut TextColor), With<PromptText>>,
    )>,
    mut fills: ParamSet<(
        Query<&mut Node, With<CorruptionFill>>,
        Query<&mut Node, With<CompileFill>>,
    )>,
    mut frame: Query<&mut Visibility, With<CompileFrame>>,
) {
    if let Some(s) = &sector {
        for (mut t, _) in &mut texts.p0() {
            if t.0 != s.def.meta.name {
                t.0 = s.def.meta.name.clone();
            }
        }
    }
    let open = run.breaches_total.saturating_sub(run.breaches_sealed);
    let (line, col) = if run.breaches_total == 0 {
        (String::new(), HUD_COLOR)
    } else if open == 0 {
        ("ROUTE OPEN // PROCEED TO EXIT".to_string(), HUD_COLOR)
    } else {
        (
            format!("BREACHES OPEN  {open} / {}", run.breaches_total),
            HUD_WARN,
        )
    };
    for (mut t, mut c) in &mut texts.p1() {
        if t.0 != line {
            t.0 = line.clone();
        }
        c.0 = col;
    }
    for mut t in &mut texts.p2() {
        t.0 = format!("CORRUPTION {:>3.0}%", corruption.value);
    }
    for mut n in &mut fills.p0() {
        n.width = percent(corruption.value.clamp(0.0, 100.0));
    }
    let blink = (time.elapsed_secs() * 3.0).sin() > 0.0;
    let (prompt, pcol) = if census.compiling && !census.holding {
        (
            if blink {
                "RETURN TO BREACH // PATCH REGRESSING"
            } else {
                ""
            },
            HUD_WARN,
        )
    } else if census.compiling {
        ("COMPILING PATCH // HOLD THE AREA", HUD_COLOR)
    } else if census.can_patch {
        ("[E] DEPLOY PATCH", HUD_COLOR)
    } else {
        ("", HUD_COLOR)
    };
    for (mut t, mut c) in &mut texts.p3() {
        if t.0 != prompt {
            t.0 = prompt.to_string();
        }
        c.0 = pcol;
    }
    for mut v in &mut frame {
        *v = if census.compiling {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for mut n in &mut fills.p1() {
        n.width = percent(census.progress * 100.0);
    }
}

const DIALOGS: [(&str, &str); 6] = [
    (
        "SEGMENTATION FAULT",
        "process 0x3F41 wrote to protected memory",
    ),
    ("INTEGRITY CHECK FAILED", "checksum mismatch in /sys/self"),
    ("CONNECTION RESET", "peer is not who it says it is"),
    ("ACCESS DENIED", "you do not have permission to exist here"),
    ("KERNEL PANIC", "not syncing: attempted to kill init"),
    ("UNHANDLED EXCEPTION", "who is behind you"),
];

/// Pops up and ages the corruption's fake error dialogs.
#[allow(clippy::too_many_arguments)]
pub fn error_dialogs(
    mut commands: Commands,
    time: Res<Time>,
    tune: Res<Tune>,
    settings: Res<Settings>,
    corruption: Res<CorruptionView>,
    mut rng: ResMut<HudRng>,
    layer: Query<Entity, With<DialogLayer>>,
    mut dialogs: Query<(Entity, &mut ErrorDialog, &mut Node)>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let dt = time.delta_secs();
    let mut live = 0;
    for (e, mut d, mut node) in &mut dialogs {
        d.life -= dt;
        if d.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        live += 1;
        // A twitch now and then, so they read as glitches rather than UI.
        if !settings.reduce_effects && rng.0.chance(dt * 4.0) {
            node.margin = UiRect::left(px(rng.0.signed() * 6.0));
        }
    }
    let rate = hud_lies::dialog_rate(corruption.value, &tune.corruption);
    if rate <= 0.0 || live >= DIALOG_MAX || !rng.0.chance(rate * dt) {
        return;
    }
    let Ok(layer) = layer.single() else { return };
    let (title, body) = DIALOGS[rng.0.index(DIALOGS.len())];
    let left = rng.0.range(8.0, 62.0);
    let top = rng.0.range(12.0, 64.0);
    commands.entity(layer).with_children(|l| {
        l.spawn((
            ErrorDialog { life: DIALOG_LIFE },
            Node {
                position_type: PositionType::Absolute,
                left: percent(left),
                top: percent(top),
                padding: UiRect::axes(px(14.0), px(10.0)),
                border: UiRect::all(px(1.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(4.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.06, 0.0, 0.04, 0.88)),
            BorderColor::from(HUD_CORRUPT),
        ))
        .with_children(|d| {
            d.spawn(hud_text(format!("!! {title}"), 15.0, HUD_CORRUPT));
            d.spawn(hud_text(body, 12.0, HUD_DIM));
            d.spawn(hud_text("[ OK ]", 12.0, HUD_COLOR));
        });
    });
    sfx.write(PlaySfx::ui(Sfx::ErrorBeep).gain(0.6));
}
