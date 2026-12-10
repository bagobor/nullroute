//! Loads `assets/tuning.ron` into the [`Tune`] resource and re-reads it when it changes.
//! Also holds the player-facing [`Settings`].

use crate::rules::tuning::Tuning;
use bevy::prelude::*;
use std::path::PathBuf;
use std::time::SystemTime;

/// The live tuning values.
#[derive(Resource, Debug, Clone, Deref, DerefMut)]
pub struct Tune(pub Tuning);

/// Player settings (menu-adjustable).
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct Settings {
    /// Multiplier on the tuned mouse sensitivity.
    pub sensitivity: f32,
    /// Master volume 0..1.
    pub volume: f32,
    /// Reduce flashing, glitch and shake effects.
    pub reduce_effects: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sensitivity: 1.0,
            volume: 0.8,
            reduce_effects: false,
        }
    }
}

/// Where the tuning file was found and when it last changed.
#[derive(Resource, Debug, Default)]
struct TuningSource {
    path: Option<PathBuf>,
    modified: Option<SystemTime>,
    timer: f32,
}

/// Finds `assets/tuning.ron`: next to the working directory first, then the crate root.
fn locate() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("assets/tuning.ron"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/tuning.ron"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn load_initial() -> (Tuning, TuningSource) {
    let mut source = TuningSource::default();
    if let Some(path) = locate() {
        source.modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        match std::fs::read_to_string(&path).map(|s| Tuning::from_ron(&s)) {
            Ok(Ok(t)) => {
                info!("tuning loaded from {}", path.display());
                source.path = Some(path);
                return (t, source);
            }
            Ok(Err(e)) => warn!("{} is invalid, using built-in tuning: {e}", path.display()),
            Err(e) => warn!("cannot read {}: {e}", path.display()),
        }
        source.path = Some(path);
    }
    (Tuning::embedded(), source)
}

fn hot_reload(time: Res<Time<Real>>, mut source: ResMut<TuningSource>, mut tune: ResMut<Tune>) {
    source.timer += time.delta_secs();
    if source.timer < 1.0 {
        return;
    }
    source.timer = 0.0;
    let Some(path) = source.path.clone() else {
        return;
    };
    let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    if modified.is_none() || modified == source.modified {
        return;
    }
    source.modified = modified;
    match std::fs::read_to_string(&path).map(|s| Tuning::from_ron(&s)) {
        Ok(Ok(t)) => {
            info!("tuning reloaded from {}", path.display());
            tune.0 = t;
        }
        Ok(Err(e)) => warn!("tuning edit rejected, keeping previous values: {e}"),
        Err(e) => warn!("cannot read {}: {e}", path.display()),
    }
}

/// Loads tuning at build time and hot-reloads it.
pub struct ConfigPlugin;

impl Plugin for ConfigPlugin {
    fn build(&self, app: &mut App) {
        let (tuning, source) = load_initial();
        app.insert_resource(Tune(tuning))
            .insert_resource(source)
            .init_resource::<Settings>()
            .add_systems(Update, hot_reload);
    }
}
