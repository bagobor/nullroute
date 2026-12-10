//! Top-level flow (title, playing, paused, dead, victory) and simulation ordering.

use bevy::prelude::*;

/// The top-level application state.
#[derive(States, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppState {
    /// Title screen.
    #[default]
    Title,
    /// In a sector, simulation running.
    Playing,
    /// In a sector, simulation frozen, pause menu open.
    Paused,
    /// Integrity reached zero; retry or quit.
    Dead,
    /// The zero-day was removed.
    Victory,
}

/// Exists while a run is in progress (playing or paused). Level entities are scoped to
/// it, so pausing keeps them and dying or winning despawns them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InRun;

impl ComputedStates for InRun {
    type SourceStates = AppState;

    fn compute(sources: AppState) -> Option<Self> {
        matches!(sources, AppState::Playing | AppState::Paused).then_some(InRun)
    }
}

/// Phases of one fixed simulation tick, in order.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SimSet {
    /// Player movement.
    Player,
    /// Weapons fire and projectiles.
    Weapons,
    /// Enemy decisions and movement.
    Enemies,
    /// Damage application and deaths.
    Resolve,
    /// Breaches, pickups, doors, corruption.
    World,
    /// Win and lose checks.
    Outcome,
}

/// Per-frame presentation phases.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameSet {
    /// Read input (mouse look, buttons).
    Input,
    /// Interpolate and animate visuals.
    Visual,
}

/// Registers the states and the ordering of the simulation sets.
pub struct StatePlugin;

impl Plugin for StatePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<AppState>()
            .add_computed_state::<InRun>()
            .configure_sets(
                FixedUpdate,
                (
                    SimSet::Player,
                    SimSet::Weapons,
                    SimSet::Enemies,
                    SimSet::Resolve,
                    SimSet::World,
                    SimSet::Outcome,
                )
                    .chain()
                    .run_if(in_state(AppState::Playing)),
            )
            .configure_sets(
                Update,
                (FrameSet::Input, FrameSet::Visual)
                    .chain()
                    .run_if(in_state(AppState::Playing)),
            );
    }
}
