//! NULL ROUTE: a first-person horror shooter inside a compromised network.
//!
//! The crate is a library so integration tests can build an `App` from its plugins;
//! `main.rs` only assembles them. Pure game rules live in [`rules`] and have no Bevy types.

pub mod audio;
pub mod boss;
pub mod breach;
pub mod common;
pub mod config;
pub mod corruption;
pub mod debug;
pub mod encounters;
pub mod enemies;
pub mod hud;
pub mod level;
pub mod menus;
pub mod pickups;
pub mod player;
pub mod rules;
pub mod shaders;
pub mod state;
pub mod vfx;
pub mod weapons;

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use bevy::window::{PresentMode, WindowResolution};

/// Window title.
pub const GAME_TITLE: &str = "NULL ROUTE";

/// Bevy's default plugins configured for the game window.
pub fn engine_plugins() -> PluginGroupBuilder {
    DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: GAME_TITLE.into(),
            resolution: WindowResolution::new(1600, 900),
            present_mode: PresentMode::AutoVsync,
            ..default()
        }),
        ..default()
    })
}

/// Every game feature, one plugin each.
pub struct GamePlugins;

impl PluginGroup for GamePlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(config::ConfigPlugin)
            .add(config::SettingsFilePlugin)
            .add(shaders::ShadersPlugin)
            .add(state::StatePlugin)
            .add(common::CommonPlugin)
            .add(level::LevelPlugin)
            .add(player::PlayerPlugin)
            .add(weapons::WeaponsPlugin)
            .add(enemies::EnemiesPlugin)
            .add(breach::BreachPlugin)
            .add(corruption::CorruptionPlugin)
            .add(pickups::PickupsPlugin)
            .add(encounters::EncountersPlugin)
            .add(boss::BossPlugin)
            .add(hud::HudPlugin)
            .add(menus::MenusPlugin)
            .add(audio::AudioFxPlugin)
            .add(vfx::VfxPlugin)
            .add(debug::DebugPlugin)
    }
}
