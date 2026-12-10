//! Shaders compiled into the binary (WESL: WGSL plus module imports), so the game does not
//! depend on the working directory to find them.

use bevy::asset::embedded_asset;
use bevy::prelude::*;

/// World surfaces: data traces, scan wavefront, corruption tears.
pub const SURFACE: &str = "embedded://nullroute/shaders/mat_env_surface.wesl";
/// Enemy skin: twitching magenta static.
pub const ENEMY: &str = "embedded://nullroute/shaders/mat_enemy_skin.wesl";
/// Breach tear.
pub const BREACH: &str = "embedded://nullroute/shaders/mat_fx_breach.wesl";
/// Full-screen glitch, chromatic aberration and scanlines.
pub const POST: &str = "embedded://nullroute/shaders/post_fx_glitch.wesl";

/// Registers the embedded shader files.
pub struct ShadersPlugin;

impl Plugin for ShadersPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "mat_env_surface.wesl");
        embedded_asset!(app, "post_fx_glitch.wesl");
    }
}
