//! Ambushes and safe rooms (rules in `rules::encounters`).
//!
//! An ambush is announced by silence: the drone cuts out when the player steps on its
//! trigger, and only then do worms pour from the vents in view (so the trap is seen
//! springing). A beat later the extras arrive behind the player, each announced by a
//! flank cue played where it stands. Safe rooms are isolated segments: the enemies plugin keeps out of
//! them, bolts die at their edge, corruption cannot drain there, and integrity repairs
//! slowly up to a cap.

use crate::audio::AmbienceCue;
use crate::common::{LevelGrid, PlaySfx, PlayerView, Sfx, SpawnEnemy, SpawnOrigin, Trauma, Vitals};
use crate::config::Tune;
use crate::level::{CurrentSector, EnterSector, Sectors};
use crate::rules::encounters::{self, Ambush};
use crate::rules::grid::Grid;
use crate::rules::level_data::MarkerKind;
use crate::rules::rng::Rng;
use crate::rules::spawn::EnemyKind;
use crate::state::{AppState, InRun, SimSet};
use bevy::prelude::*;

/// Extra seconds the drone stays down after the ambush arrives.
const SILENCE_TAIL: f32 = 0.6;
/// Scatter of worms around a vent mouth (m).
const VENT_SCATTER: f32 = 0.6;
/// Camera shake when an ambush arrives.
const AMBUSH_TRAUMA: f32 = 0.35;

/// Flankers waiting to arrive: seconds left and what comes.
#[derive(Resource, Debug, Default)]
pub struct Flanks(pub Vec<(f32, Vec<EnemyKind>)>);

/// The sector's ambush triggers, in the order of `ambushes` in its file.
#[derive(Resource, Debug, Default)]
pub struct Ambushes(pub Vec<Ambush>);

/// True while the player stands in a safe room (the HUD shows it).
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct InSafeRoom(pub bool);

#[derive(Resource, Debug)]
struct EncounterRng(Rng);

impl Default for EncounterRng {
    fn default() -> Self {
        Self(Rng::new(0x0A3B_0511))
    }
}

/// Arms every ambush of a newly entered (or re-entered) sector. Sized from the static
/// sector list: `CurrentSector` may not be swapped in yet on the frame this runs.
fn arm(
    mut msgs: MessageReader<EnterSector>,
    sectors: Option<Res<Sectors>>,
    mut ambushes: ResMut<Ambushes>,
    mut flanks: ResMut<Flanks>,
) {
    let Some(enter) = msgs.read().last() else {
        return;
    };
    let n = sectors
        .and_then(|s| s.0.get(enter.index).map(|d| d.meta.ambushes.len()))
        .unwrap_or(0);
    ambushes.0 = vec![Ambush::Armed; n];
    flanks.0.clear();
}

/// Runs the triggers: silence first, then the enemies.
#[allow(clippy::too_many_arguments)]
fn ambush(
    time: Res<Time>,
    tune: Res<Tune>,
    view: Res<PlayerView>,
    current: Option<Res<CurrentSector>>,
    mut ambushes: ResMut<Ambushes>,
    mut flanks: ResMut<Flanks>,
    mut rng: ResMut<EncounterRng>,
    mut out: (
        MessageWriter<SpawnEnemy>,
        MessageWriter<AmbienceCue>,
        MessageWriter<PlaySfx>,
        MessageWriter<Trauma>,
    ),
) {
    let Some(current) = current else { return };
    let def = &current.def;
    let dt = time.delta_secs();
    let silence = tune.audio.ambush_silence;
    let here = def
        .flags(Grid::cell_of(Vec2::new(view.pos.x, view.pos.z)))
        .ambush;
    for (i, state) in ambushes.0.iter_mut().enumerate() {
        let Some(meta) = def.meta.ambushes.get(i) else {
            continue;
        };
        let was_armed = !state.triggered();
        let stepped = view.alive && here == Some(i as u8);
        let fire = state.step(dt, stepped, silence);
        if was_armed && state.triggered() {
            out.1.write(AmbienceCue::Silence(silence + SILENCE_TAIL));
        }
        if !fire {
            continue;
        }
        let me = Vec2::new(view.pos.x, view.pos.z);
        let vents: Vec<Vec2> = def
            .cells_of(MarkerKind::Vent)
            .into_iter()
            .map(Grid::center)
            .collect();
        let fwd = Vec2::new(view.forward.x, view.forward.z);
        let mouths = encounters::ambush_vents(
            &vents,
            me,
            fwd,
            tune.world.ambush_vents,
            tune.world.ambush_vent_reach,
        );
        if !mouths.is_empty() {
            for n in 0..meta.worms as usize {
                let p = mouths[n % mouths.len()] + rng.0.in_disc() * VENT_SCATTER;
                spawn_enemy(&mut out.0, EnemyKind::Worm, p);
            }
            for m in &mouths {
                out.2
                    .write(PlaySfx::at(Sfx::WormChitter, Vec3::new(m.x, 0.3, m.y)));
            }
        }
        if !meta.extra.is_empty() {
            flanks.0.push((tune.world.flank_delay, meta.extra.clone()));
        }
        out.2.write(PlaySfx::ui(Sfx::Stinger));
        out.3.write(Trauma(AMBUSH_TRAUMA));
        info!(
            "ambush {i}: {} worms from {} vents, {} to flank",
            if mouths.is_empty() { 0 } else { meta.worms },
            mouths.len(),
            meta.extra.len()
        );
    }
}

fn spawn_enemy(w: &mut MessageWriter<SpawnEnemy>, kind: EnemyKind, p: Vec2) {
    w.write(SpawnEnemy {
        kind,
        pos: Vec3::new(p.x, 0.0, p.y),
        as_terminal: false,
        origin: SpawnOrigin::Ambush,
    });
}

/// Brings in waiting flankers behind wherever the player now faces, each with a cue.
#[allow(clippy::too_many_arguments)]
fn flank(
    time: Res<Time>,
    tune: Res<Tune>,
    view: Res<PlayerView>,
    grid: Res<LevelGrid>,
    mut flanks: ResMut<Flanks>,
    mut rng: ResMut<EncounterRng>,
    mut spawns: MessageWriter<SpawnEnemy>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let dt = time.delta_secs();
    let mut due = Vec::new();
    flanks.0.retain_mut(|(t, kinds)| {
        *t -= dt;
        if *t <= 0.0 {
            due.append(kinds);
            false
        } else {
            true
        }
    });
    if due.is_empty() || !view.alive {
        return;
    }
    let fwd = Vec2::new(view.forward.x, view.forward.z);
    let spots = encounters::spots_behind(
        &grid.0,
        view.eye,
        fwd,
        due.len(),
        (tune.world.ambush_min_dist, tune.world.ambush_max_dist),
        &mut rng.0,
    );
    for (kind, p) in due.into_iter().zip(spots) {
        spawn_enemy(&mut spawns, kind, p);
        sfx.write(PlaySfx::at(Sfx::Flank, Vec3::new(p.x, 1.0, p.y)));
    }
}

/// Repairs integrity in safe rooms and publishes whether the player is in one.
fn safe_rooms(
    time: Res<Time>,
    tune: Res<Tune>,
    view: Res<PlayerView>,
    grid: Res<LevelGrid>,
    mut vitals: ResMut<Vitals>,
    mut inside: ResMut<InSafeRoom>,
) {
    let safe = view.alive
        && grid
            .0
            .is_safe(Grid::cell_of(Vec2::new(view.pos.x, view.pos.z)));
    inside.0 = safe;
    if safe {
        let h = &mut vitals.integrity;
        h.hp = encounters::safe_regen(
            h.hp,
            h.max,
            time.delta_secs(),
            tune.world.safe_regen_rate,
            tune.world.safe_regen_cap,
        );
    }
}

fn reset(
    mut ambushes: ResMut<Ambushes>,
    mut flanks: ResMut<Flanks>,
    mut inside: ResMut<InSafeRoom>,
) {
    ambushes.0.clear();
    flanks.0.clear();
    inside.0 = false;
}

/// Ambushes and safe rooms.
pub struct EncountersPlugin;

impl Plugin for EncountersPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<AmbienceCue>()
            .init_resource::<Ambushes>()
            .init_resource::<InSafeRoom>()
            .init_resource::<Flanks>()
            .init_resource::<EncounterRng>()
            .add_systems(Update, arm.run_if(in_state(AppState::Playing)))
            .add_systems(
                FixedUpdate,
                (ambush, flank, safe_rooms)
                    .chain()
                    .in_set(SimSet::World)
                    .run_if(resource_exists::<LevelGrid>),
            )
            .add_systems(OnExit(InRun), reset);
    }
}
