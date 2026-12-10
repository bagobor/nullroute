//! HUD widgets built with Bevy UI. Sparse on purpose: two corner readouts, a thin
//! crosshair, a hit marker and a hurt overlay.

use super::HudDisplay;
use crate::common::Vitals;
use crate::config::{Settings, Tune};
use crate::rules::combat::WeaponSlot;
use crate::state::InRun;
use crate::weapons::Arsenal;
use bevy::prelude::*;

/// The HUD's own colour: a calm system cyan.
pub const HUD_COLOR: Color = Color::srgb(0.72, 0.93, 1.0);
/// Dim variant for labels.
pub const HUD_DIM: Color = Color::srgba(0.72, 0.93, 1.0, 0.45);
/// Warning colour.
pub const HUD_WARN: Color = Color::srgb(1.0, 0.62, 0.25);
/// Corruption colour in the HUD.
pub const HUD_CORRUPT: Color = Color::srgb(1.0, 0.25, 0.65);

/// Crosshair tick (direction it moves when spread grows).
#[derive(Component, Debug, Clone, Copy)]
pub struct CrossTick(pub Vec2);

/// Hit-marker dot.
#[derive(Component, Debug, Clone, Copy)]
pub struct HitDot(pub Vec2);

/// Text showing integrity.
#[derive(Component, Debug, Clone, Copy)]
pub struct IntegrityText;

/// Bar showing integrity.
#[derive(Component, Debug, Clone, Copy)]
pub struct IntegrityBar;

/// Text showing cycles.
#[derive(Component, Debug, Clone, Copy)]
pub struct CyclesText;

/// Bar showing cycles.
#[derive(Component, Debug, Clone, Copy)]
pub struct CyclesBar;

/// Weapon name and ammo line.
#[derive(Component, Debug, Clone, Copy)]
pub struct WeaponText;

/// Owned weapon slot indicators.
#[derive(Component, Debug, Clone, Copy)]
pub struct SlotPip(pub usize);

/// Full-screen hurt tint.
#[derive(Component, Debug, Clone, Copy)]
pub struct HurtOverlay;

/// Damage direction marker.
#[derive(Component, Debug, Clone, Copy)]
pub struct HurtArrow;

/// Root of everything the HUD draws (other plugins add children to it).
#[derive(Component, Debug, Clone, Copy)]
pub struct HudRoot;

/// A text bundle in the HUD font.
pub fn hud_text(s: impl Into<String>, size: f32, color: Color) -> (Text, TextFont, TextColor) {
    (
        Text::new(s),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

fn bar(parent: &mut ChildSpawnerCommands, marker: impl Component, width: f32, color: Color) {
    parent
        .spawn((
            Node {
                width: px(width),
                height: px(6.0),
                border: UiRect::all(px(1.0)),
                padding: UiRect::all(px(1.0)),
                ..default()
            },
            BorderColor::from(HUD_DIM),
        ))
        .with_children(|b| {
            b.spawn((
                marker,
                Node {
                    width: percent(100.0),
                    height: percent(100.0),
                    ..default()
                },
                BackgroundColor(color),
            ));
        });
}

/// Builds the HUD for a run.
pub fn spawn_hud(mut commands: Commands) {
    commands
        .spawn((
            HudRoot,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.0),
                height: percent(100.0),
                ..default()
            },
            DespawnOnExit(InRun),
        ))
        .with_children(|root| {
            // Hurt overlay (below everything else).
            root.spawn((
                HurtOverlay,
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100.0),
                    height: percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::NONE),
            ));
            // Crosshair: four ticks and a dot around the centre.
            root.spawn(Node {
                position_type: PositionType::Absolute,
                left: percent(50.0),
                top: percent(50.0),
                ..default()
            })
            .with_children(|c| {
                for d in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
                    let (w, h) = if d.x != 0.0 { (7.0, 1.5) } else { (1.5, 7.0) };
                    c.spawn((
                        CrossTick(d),
                        Node {
                            position_type: PositionType::Absolute,
                            width: px(w),
                            height: px(h),
                            ..default()
                        },
                        BackgroundColor(HUD_COLOR.with_alpha(0.8)),
                    ));
                }
                c.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(-1.0),
                        top: px(-1.0),
                        width: px(2.0),
                        height: px(2.0),
                        ..default()
                    },
                    BackgroundColor(HUD_COLOR),
                ));
                for d in [
                    Vec2::new(1.0, 1.0),
                    Vec2::new(-1.0, 1.0),
                    Vec2::new(1.0, -1.0),
                    Vec2::new(-1.0, -1.0),
                ] {
                    for k in 0..3 {
                        let o = d * (9.0 + k as f32 * 2.5);
                        c.spawn((
                            HitDot(d),
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(o.x - 1.25),
                                top: px(o.y - 1.25),
                                width: px(2.5),
                                height: px(2.5),
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                        ));
                    }
                }
                c.spawn((
                    HurtArrow,
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(10.0),
                        height: px(10.0),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                ));
            });
            // Bottom-left: integrity.
            root.spawn(Node {
                position_type: PositionType::Absolute,
                left: px(36.0),
                bottom: px(30.0),
                flex_direction: FlexDirection::Column,
                row_gap: px(3.0),
                ..default()
            })
            .with_children(|p| {
                p.spawn(hud_text("INTEGRITY", 12.0, HUD_DIM));
                p.spawn((IntegrityText, hud_text("100", 34.0, HUD_COLOR)));
                bar(p, IntegrityBar, 180.0, HUD_COLOR);
            });
            // Bottom-right: weapon and cycles.
            root.spawn(Node {
                position_type: PositionType::Absolute,
                right: px(36.0),
                bottom: px(30.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: px(3.0),
                ..default()
            })
            .with_children(|p| {
                p.spawn(Node {
                    column_gap: px(5.0),
                    ..default()
                })
                .with_children(|row| {
                    for i in 0..4 {
                        row.spawn((SlotPip(i), hud_text(format!("{}", i + 1), 12.0, HUD_DIM)));
                    }
                });
                p.spawn((WeaponText, hud_text("PING", 16.0, HUD_COLOR)));
                p.spawn(hud_text("CYCLES", 12.0, HUD_DIM));
                p.spawn((CyclesText, hud_text("60", 34.0, HUD_COLOR)));
                bar(p, CyclesBar, 180.0, HUD_COLOR);
            });
        });
}

/// Refreshes every widget from the display model.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn refresh_hud(
    hud: Res<HudDisplay>,
    tune: Res<Tune>,
    vitals: Res<Vitals>,
    arsenal: Res<Arsenal>,
    settings: Res<Settings>,
    fx: Res<crate::player::camera::CameraFx>,
    mut texts: ParamSet<(
        Query<(&mut Text, &mut TextColor), With<IntegrityText>>,
        Query<(&mut Text, &mut TextColor), With<CyclesText>>,
        Query<&mut Text, With<WeaponText>>,
        Query<(&SlotPip, &mut TextColor)>,
    )>,
    mut bars: ParamSet<(
        Query<(&mut Node, &mut BackgroundColor), With<IntegrityBar>>,
        Query<(&mut Node, &mut BackgroundColor), With<CyclesBar>>,
        Query<(&CrossTick, &mut Node)>,
        Query<(&HitDot, &mut BackgroundColor)>,
        Query<&mut BackgroundColor, With<HurtOverlay>>,
    )>,
) {
    let s = hud.shown;
    let max_hp = tune.player.max_integrity.max(1.0);
    let max_cy = tune.energy.max_cycles.max(1.0);
    let lie_color = |c: Color| if s.lying { HUD_CORRUPT } else { c };
    if let Ok((mut t, mut c)) = texts.p0().single_mut() {
        t.0 = format!("{:>3}", s.integrity.ceil() as i32);
        c.0 = lie_color(if s.integrity < 30.0 {
            HUD_WARN
        } else {
            HUD_COLOR
        });
    }
    if let Ok((mut t, mut c)) = texts.p1().single_mut() {
        t.0 = format!("{:>3}", s.cycles.floor() as i32);
        let w = tune.weapon(arsenal.current);
        let short = w.cost > 0.0 && s.cycles < w.cost || s.cycles < tune.scan.cost;
        c.0 = lie_color(if short { HUD_WARN } else { HUD_COLOR });
    }
    if let Ok(mut t) = texts.p2().single_mut() {
        let w = tune.weapon(arsenal.current);
        t.0 = match arsenal.current {
            WeaponSlot::Ping => format!("{}  {:02}/{:02}", w.name, s.rounds, w.magazine),
            _ => format!("{}  -{:.0}", w.name, w.cost),
        };
    }
    for (pip, mut c) in &mut texts.p3() {
        c.0 = if pip.0 == arsenal.current.index() {
            HUD_COLOR
        } else if vitals.owned[pip.0] {
            HUD_DIM
        } else {
            Color::NONE
        };
    }
    if let Ok((mut n, mut bg)) = bars.p0().single_mut() {
        n.width = percent((s.integrity / max_hp * 100.0).clamp(0.0, 100.0));
        bg.0 = lie_color(if s.integrity < 30.0 {
            HUD_WARN
        } else {
            HUD_COLOR
        });
    }
    if let Ok((mut n, mut bg)) = bars.p1().single_mut() {
        n.width = percent((s.cycles / max_cy * 100.0).clamp(0.0, 100.0));
        bg.0 = lie_color(HUD_COLOR);
    }
    let spread = 6.0 + fx.recoil.x.abs() * 3.0 + arsenal.charge_fraction(&tune) * -3.0;
    for (tick, mut n) in &mut bars.p2() {
        let len = if tick.0.x != 0.0 { 7.0 } else { 1.5 };
        let hei = if tick.0.x != 0.0 { 1.5 } else { 7.0 };
        let c = tick.0 * (spread + 3.5);
        n.left = px(c.x - len * 0.5);
        n.top = px(c.y - hei * 0.5);
    }
    let marker = if hud.hitmarker > 0.0 {
        if hud.kill { HUD_CORRUPT } else { Color::WHITE }
    } else {
        Color::NONE
    };
    for (_, mut bg) in &mut bars.p3() {
        bg.0 = marker;
    }
    if let Ok(mut bg) = bars.p4().single_mut() {
        let k = if settings.reduce_effects { 0.02 } else { 0.04 };
        bg.0 = Color::srgba(0.6, 0.0, 0.2, hud.hurt * k);
    }
}

/// Places the damage-direction marker around the crosshair.
pub fn refresh_hurt_arrow(
    hud: Res<HudDisplay>,
    mut arrow: Query<(&mut BackgroundColor, &mut Node), With<HurtArrow>>,
) {
    let Ok((mut bg, mut node)) = arrow.single_mut() else {
        return;
    };
    match hud.hurt_dir {
        Some(d) if hud.hurt > 0.05 => {
            let p = Vec2::new(d.x, -d.y) * 110.0;
            node.left = px(p.x - 5.0);
            node.top = px(p.y - 5.0);
            bg.0 = HUD_CORRUPT.with_alpha(hud.hurt.min(1.0));
        }
        _ => bg.0 = Color::NONE,
    }
}
