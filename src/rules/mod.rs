//! The rules of the game as plain Rust: no Bevy types, no I/O, no global state.
//!
//! Systems elsewhere are thin wrappers that call into these modules, which is what makes
//! them unit-testable (`tests/unit`).

pub mod ai;
pub mod boss;
pub mod combat;
pub mod corruption;
pub mod encounters;
pub mod energy;
pub mod grid;
pub mod hud_lies;
pub mod level_data;
pub mod pickups;
pub mod progress;
pub mod rng;
pub mod spawn;
pub mod tuning;
