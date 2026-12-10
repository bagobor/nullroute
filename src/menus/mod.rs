//! Title, pause, death and victory screens. (Stage 1: minimal flow only.)

use crate::config::Tune;
use crate::level::Run;
use crate::state::AppState;
use bevy::prelude::*;

fn skip_title(mut next: ResMut<NextState<AppState>>) {
    next.set(AppState::Playing);
}

fn toggle_pause(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        match state.get() {
            AppState::Playing => next.set(AppState::Paused),
            AppState::Paused => next.set(AppState::Playing),
            _ => {}
        }
    }
}

fn retry_after_death(
    time: Res<Time<Real>>,
    mut t: Local<f32>,
    mut run: ResMut<Run>,
    tune: Res<Tune>,
    mut next: ResMut<NextState<AppState>>,
) {
    *t += time.delta_secs();
    if *t > 1.5 {
        *t = 0.0;
        run.checkpoint = run.checkpoint.for_retry(&tune);
        run.deaths += 1;
        next.set(AppState::Playing);
    }
}

/// Screens and top-level navigation.
pub struct MenusPlugin;

impl Plugin for MenusPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Title), skip_title)
            .add_systems(Update, toggle_pause)
            .add_systems(Update, retry_after_death.run_if(in_state(AppState::Dead)));
    }
}
