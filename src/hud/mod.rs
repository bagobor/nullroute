//! The HUD. It reads true values but shows a separate [`HudDisplay`], so corruption can
//! make it lie without touching game state.

mod feed;
mod status;
pub mod widgets;

use crate::common::{CorruptionView, DamageEnemy, DamagePlayer, EnemyKilled, PlayerView, Vitals};
use crate::config::Tune;
use crate::rules::hud_lies::{LieState, RealReadout, ShownReadout};
use crate::rules::rng::Rng;
use crate::state::{AppState, InRun};
use crate::weapons::Arsenal;
use bevy::prelude::*;

/// What the HUD currently shows (possibly false).
#[derive(Resource, Debug, Clone, Default)]
pub struct HudDisplay {
    /// Displayed readout.
    pub shown: ShownReadout,
    /// Lie episode state.
    pub lies: LieState,
    /// Seconds of hit marker left (negative = kill marker).
    pub hitmarker: f32,
    /// True if the last marker was a kill.
    pub kill: bool,
    /// Hurt overlay strength 0..1.
    pub hurt: f32,
    /// Direction of the last hit in view space (x right, y forward), if any.
    pub hurt_dir: Option<Vec2>,
}

/// HUD randomness (lies).
#[derive(Resource, Debug)]
struct HudRng(Rng);

impl Default for HudRng {
    fn default() -> Self {
        Self(Rng::new(0x4D55))
    }
}

#[allow(clippy::too_many_arguments)]
fn update_display(
    time: Res<Time>,
    tune: Res<Tune>,
    vitals: Res<Vitals>,
    arsenal: Res<Arsenal>,
    corruption: Res<CorruptionView>,
    view: Res<PlayerView>,
    mut hud: ResMut<HudDisplay>,
    mut rng: ResMut<HudRng>,
    mut hits: MessageReader<DamageEnemy>,
    mut kills: MessageReader<EnemyKilled>,
    mut hurts: MessageReader<DamagePlayer>,
) {
    let dt = time.delta_secs();
    let real = RealReadout {
        integrity: vitals.integrity.hp,
        cycles: vitals.cycles.cycles,
        rounds: arsenal.magazine.rounds,
    };
    hud.lies
        .tick(dt, corruption.value, &mut rng.0, &tune.corruption);
    hud.shown = hud.lies.apply(real);
    hud.hitmarker = (hud.hitmarker - dt).max(0.0);
    if hits.read().any(|h| h.amount >= 1.0) {
        hud.hitmarker = tune.feel.hitmarker_time;
        hud.kill = false;
    }
    if kills.read().count() > 0 {
        hud.hitmarker = tune.feel.hitmarker_time * 2.0;
        hud.kill = true;
    }
    for h in hurts.read() {
        if h.silent {
            continue;
        }
        hud.hurt = (hud.hurt + 0.35 + h.amount / 40.0).min(1.0);
        if let Some(from) = h.from {
            let d = from - view.pos;
            let fwd = Vec2::new(view.forward.x, view.forward.z).normalize_or(Vec2::NEG_Y);
            let right = Vec2::new(-fwd.y, fwd.x);
            let flat = Vec2::new(d.x, d.z);
            hud.hurt_dir = Some(Vec2::new(flat.dot(right), flat.dot(fwd)).normalize_or_zero());
        }
    }
    hud.hurt = (hud.hurt - dt * 1.6).max(0.0);
    if hud.hurt <= 0.0 {
        hud.hurt_dir = None;
    }
}

fn reset_display(mut hud: ResMut<HudDisplay>) {
    *hud = HudDisplay::default();
}

/// HUD widgets and the display model.
pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudDisplay>()
            .init_resource::<feed::CardClock>()
            .init_resource::<HudRng>()
            .add_systems(
                OnEnter(InRun),
                (
                    reset_display,
                    widgets::spawn_hud,
                    status::spawn_status,
                    feed::spawn_feed,
                ),
            )
            .add_systems(
                Update,
                (
                    update_display,
                    widgets::refresh_hud,
                    widgets::refresh_hurt_arrow,
                    status::refresh_status,
                    status::error_dialogs,
                    feed::title_card,
                    feed::toasts,
                    feed::key_slots,
                    feed::hints,
                    feed::log_panel,
                    feed::boss_bar,
                )
                    .chain()
                    .run_if(in_state(AppState::Playing)),
            );
    }
}
