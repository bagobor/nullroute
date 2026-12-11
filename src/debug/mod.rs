//! Debug command-line flags, compiled only into dev builds (or with `--features debug-tools`).
//!
//! ```text
//! --sector N          start in sector N (0 mail, 1 database, 2 gateway, 3 core)
//! --god               invulnerable
//! --all-weapons       own every weapon
//! --spawn KIND[,KIND] spawn enemies 6 m ahead (worm, trojan, ransomware, rootkit, bomb)
//! --corruption V      hold sector corruption at V (0..100)
//! --viewpoint NAME    place the camera at a named viewpoint from the sector file
//! --screenshot PATH   save a screenshot after --frames frames, then exit
//! --frames N          frames to wait before the screenshot (default 90)
//! --scan-at N         fire a scan pulse at frame N
//! --fire-from N       hold the trigger from frame N (until --fire-to)
//! --fire-to N
//! --weapon N          equip weapon slot N (1-4)
//! --bench N           measure N frames of frame time after warm-up, log it, exit
//! --title             show the title screen even with other flags
//! --menu SCREEN       open pause, settings, dead or victory once play begins
//! --boss-hp F         start the zero-day at fraction F of its integrity
//!
//! Screenshots render offscreen at 1920x1080, so they work with the screen locked.
//! ```

pub mod flags;

pub use flags::DebugFlags;

use bevy::prelude::*;

/// Registers the debug flags (no-op in release builds without `debug-tools`).
pub struct DebugPlugin;

#[cfg(any(debug_assertions, feature = "debug-tools"))]
mod active;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(any(debug_assertions, feature = "debug-tools"))]
        {
            let args: Vec<String> = std::env::args().skip(1).collect();
            match flags::parse(&args) {
                Ok(f) => active::install(app, f),
                Err(e) => {
                    eprintln!("debug flags: {e}");
                    std::process::exit(2);
                }
            }
        }
        #[cfg(not(any(debug_assertions, feature = "debug-tools")))]
        {
            app.insert_resource(DebugFlags::default());
        }
    }
}
