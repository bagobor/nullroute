//! Unit tests for NULL ROUTE's pure rules (no Bevy app, no I/O beyond compile-time
//! fixtures). Run with `cargo test --test unit`.

mod ai;
mod boss;
mod combat;
mod encounters;
mod flags;
mod grid;
mod level;
mod pickups;
mod settings;
mod synth;
mod systems;

use nullroute::rules::tuning::Tuning;

/// The shipped tuning, compiled in: every test reads the same numbers the game does.
pub fn tuning() -> Tuning {
    Tuning::embedded()
}
