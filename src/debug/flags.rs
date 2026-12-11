//! Parsing of the debug flags (pure, unit-tested).

use crate::rules::spawn::EnemyKind;
use bevy::prelude::Resource;

/// Parsed debug flags.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct DebugFlags {
    /// Start sector.
    pub sector: Option<usize>,
    /// Invulnerable.
    pub god: bool,
    /// Own every weapon.
    pub all_weapons: bool,
    /// Enemies to spawn ahead of the player.
    pub spawn: Vec<EnemyKind>,
    /// How far ahead `--spawn` places enemies (m).
    pub spawn_dist: Option<f32>,
    /// Corruption held at this value.
    pub corruption: Option<f32>,
    /// Named viewpoint.
    pub viewpoint: Option<String>,
    /// Screenshot output path.
    pub screenshot: Option<String>,
    /// Frames before the screenshot.
    pub frames: u32,
    /// Frame at which to fire a scan pulse.
    pub scan_at: Option<u32>,
    /// Frame at which to press interact (deploy a patch, read a log).
    pub interact_at: Option<u32>,
    /// Hold fire from this frame.
    pub fire_from: Option<u32>,
    /// Hold fire until this frame.
    pub fire_to: Option<u32>,
    /// Weapon slot (0-based).
    pub weapon: Option<usize>,
    /// Frames to benchmark.
    pub bench: Option<u32>,
    /// Show the title screen.
    pub title: bool,
    /// Open a menu screen once play begins: pause, settings, dead or victory.
    pub menu: Option<String>,
    /// Start the boss at this fraction of its integrity (0..1).
    pub boss_hp: Option<f32>,
}

impl DebugFlags {
    /// True if any flag asks to jump straight into play.
    pub fn skips_title(&self) -> bool {
        !self.title
            && (self.sector.is_some()
                || self.viewpoint.is_some()
                || self.screenshot.is_some()
                || self.bench.is_some()
                || self.menu.is_some()
                || !self.spawn.is_empty())
    }
}

fn num<T: std::str::FromStr>(flag: &str, v: Option<&String>) -> Result<T, String> {
    v.ok_or_else(|| format!("{flag} needs a value"))?
        .parse()
        .map_err(|_| format!("{flag}: not a number"))
}

/// Parses the argument list (without the program name).
pub fn parse(args: &[String]) -> Result<DebugFlags, String> {
    let mut f = DebugFlags {
        frames: 90,
        ..Default::default()
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--sector" => f.sector = Some(num(a, it.next())?),
            "--god" => f.god = true,
            "--all-weapons" => f.all_weapons = true,
            "--spawn" => {
                let v = it.next().ok_or("--spawn needs a value")?;
                for name in v.split(',') {
                    f.spawn.push(
                        EnemyKind::parse(name).ok_or_else(|| format!("unknown enemy {name:?}"))?,
                    );
                }
            }
            "--spawn-dist" => f.spawn_dist = Some(num::<f32>(a, it.next())?.clamp(1.0, 40.0)),
            "--corruption" => f.corruption = Some(num::<f32>(a, it.next())?.clamp(0.0, 100.0)),
            "--viewpoint" => {
                f.viewpoint = Some(it.next().ok_or("--viewpoint needs a name")?.clone())
            }
            "--screenshot" => {
                f.screenshot = Some(it.next().ok_or("--screenshot needs a path")?.clone())
            }
            "--frames" => f.frames = num(a, it.next())?,
            "--scan-at" => f.scan_at = Some(num(a, it.next())?),
            "--interact-at" => f.interact_at = Some(num(a, it.next())?),
            "--fire-from" => f.fire_from = Some(num(a, it.next())?),
            "--fire-to" => f.fire_to = Some(num(a, it.next())?),
            "--weapon" => {
                let n: usize = num(a, it.next())?;
                if !(1..=4).contains(&n) {
                    return Err("--weapon takes 1-4".into());
                }
                f.weapon = Some(n - 1);
            }
            "--bench" => f.bench = Some(num(a, it.next())?),
            "--title" => f.title = true,
            "--menu" => {
                let v = it.next().ok_or("--menu needs a screen")?;
                if !["pause", "settings", "dead", "victory"].contains(&v.as_str()) {
                    return Err(format!("unknown menu {v:?}"));
                }
                f.menu = Some(v.clone());
            }
            "--boss-hp" => f.boss_hp = Some(num::<f32>(a, it.next())?.clamp(0.01, 1.0)),
            other => return Err(format!("unknown flag {other:?}")),
        }
    }
    Ok(f)
}
