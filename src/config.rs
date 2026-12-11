//! Loads `assets/tuning.ron` into the [`Tune`] resource and re-reads it when it changes.
//! Also holds the player-facing [`Settings`].

use crate::rules::tuning::Tuning;
use bevy::prelude::*;
use std::path::PathBuf;
use std::time::SystemTime;

/// The live tuning values.
#[derive(Resource, Debug, Clone, Deref, DerefMut)]
pub struct Tune(pub Tuning);

/// Player settings (menu-adjustable, saved between runs).
#[derive(Resource, Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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

/// Sensitivity multiplier range and step.
pub const SENSITIVITY_RANGE: (f32, f32) = (0.2, 3.0);
/// Step for menu adjustments of sensitivity and volume.
pub const SETTINGS_STEP: f32 = 0.1;

impl Settings {
    /// Clamps every value into its range (a hand-edited file may hold anything).
    pub fn clamped(mut self) -> Self {
        self.sensitivity = self
            .sensitivity
            .clamp(SENSITIVITY_RANGE.0, SENSITIVITY_RANGE.1);
        self.volume = self.volume.clamp(0.0, 1.0);
        if !self.sensitivity.is_finite() {
            self.sensitivity = 1.0;
        }
        if !self.volume.is_finite() {
            self.volume = 0.8;
        }
        self
    }

    /// Parses saved settings; anything unreadable falls back to the defaults.
    pub fn from_ron(text: &str) -> Self {
        ron::from_str::<Settings>(text)
            .map(Settings::clamped)
            .unwrap_or_default()
    }

    /// Serialises the settings for saving.
    pub fn to_ron(&self) -> String {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).unwrap_or_default()
    }

    /// Moves sensitivity by `steps` menu steps, within range.
    pub fn nudge_sensitivity(&mut self, steps: f32) {
        self.sensitivity = ((self.sensitivity + steps * SETTINGS_STEP) * 10.0).round() / 10.0;
        *self = self.clone().clamped();
    }

    /// Moves volume by `steps` menu steps, within 0..1.
    pub fn nudge_volume(&mut self, steps: f32) {
        self.volume = ((self.volume + steps * SETTINGS_STEP) * 10.0).round() / 10.0;
        *self = self.clone().clamped();
    }
}

/// Where settings are saved: the platform's per-user config folder.
fn settings_path() -> Option<PathBuf> {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("nullroute").join("settings.ron"))
}

fn load_settings() -> Settings {
    settings_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| Settings::from_ron(&t))
        .unwrap_or_default()
}

/// Where the player's settings live on disk. Present only in the real game, so tests
/// and headless runs never write the player's files.
#[derive(Resource, Debug, Clone)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    /// Writes `settings`; failures are logged, never fatal.
    pub fn save(&self, settings: &Settings) {
        let result = self
            .path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&self.path, settings.to_ron()));
        if let Err(e) = result {
            warn!("cannot save settings to {}: {e}", self.path.display());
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

/// Loads the player's saved settings and provides the [`SettingsStore`] the menus save to. Separate from
/// [`ConfigPlugin`] so headless tests never touch the user's files.
pub struct SettingsFilePlugin;

impl Plugin for SettingsFilePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(load_settings());
        if let Some(path) = settings_path() {
            app.insert_resource(SettingsStore { path });
        }
    }
}
