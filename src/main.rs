//! NULL ROUTE entry point: assembles the engine and game plugins, nothing else.

use bevy::prelude::*;

fn main() {
    App::new()
        .add_plugins(nullroute::engine_plugins())
        .add_plugins(nullroute::GamePlugins)
        .run();
}
