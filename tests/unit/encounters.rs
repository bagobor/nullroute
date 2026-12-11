//! Ambush triggers, where ambushers appear, and safe-room repair.

use glam::{IVec2, Vec2, Vec3};
use nullroute::rules::encounters::{Ambush, ambush_vents, nearest_vents, safe_regen, spots_behind};
use nullroute::rules::grid::{FULL, Grid};
use nullroute::rules::rng::Rng;

/// Fixed step used to advance triggers (s).
const DT: f32 = 0.1;

#[test]
fn ambush_waits_out_its_silence_then_fires_once() {
    let mut a = Ambush::Armed;
    assert!(!a.step(DT, false, 1.0), "nothing until stepped on");
    assert_eq!(a, Ambush::Armed);
    assert!(!a.step(DT, true, 1.0), "stepping on starts the silence");
    assert!(a.triggered());
    let mut fired = 0;
    for _ in 0..30 {
        // Leaving the trigger does not cancel the beat.
        if a.step(DT, false, 1.0) {
            fired += 1;
        }
    }
    assert_eq!(fired, 1);
    assert_eq!(a, Ambush::Spent);
    assert!(!a.step(DT, true, 1.0), "a spent ambush never refires");
}

#[test]
fn ambush_without_silence_fires_immediately() {
    let mut a = Ambush::Armed;
    assert!(a.step(DT, true, 0.0));
    assert_eq!(a, Ambush::Spent);
}

/// A 12x5 corridor with a wall stub at column 3 that hides cells behind it.
fn corridor() -> Grid {
    let mut g = Grid::new(12, 5, 3.0);
    for y in 0..5 {
        for x in 0..12 {
            let edge = x == 0 || y == 0 || x == 11 || y == 4;
            g.set_base(IVec2::new(x, y), if edge { FULL } else { 0.0 });
        }
    }
    g.set_base(IVec2::new(3, 1), FULL);
    g.set_base(IVec2::new(3, 2), FULL);
    g
}

#[test]
fn ambushers_appear_behind_the_player_out_of_sight() {
    let g = corridor();
    let me = Grid::center(IVec2::new(5, 2));
    let eye = Vec3::new(me.x, 1.6, me.y);
    // Looking east (+X): "behind" is west.
    let mut rng = Rng::new(7);
    let spots = spots_behind(&g, eye, Vec2::X, 6, (3.0, 14.0), &mut rng);
    assert_eq!(spots.len(), 6);
    for p in &spots {
        assert!(p.x < me.x, "spot {p:?} is not behind the player at {me:?}");
        let at = Vec3::new(p.x, 1.6, p.y);
        assert!(!g.line_of_sight(eye, at), "spot {p:?} is visible");
    }
}

#[test]
fn ambushers_never_appear_in_a_safe_room() {
    let mut g = corridor();
    for y in 1..4 {
        for x in 1..5 {
            g.set_safe(IVec2::new(x, y), true);
        }
    }
    let me = Grid::center(IVec2::new(8, 2));
    let eye = Vec3::new(me.x, 1.6, me.y);
    let mut rng = Rng::new(3);
    for p in spots_behind(&g, eye, Vec2::X, 10, (2.0, 20.0), &mut rng) {
        assert!(
            !g.is_safe(Grid::cell_of(p)),
            "spawned in the safe room at {p:?}"
        );
    }
}

#[test]
fn nearest_vents_are_ordered_by_distance() {
    let vents = [
        Vec2::new(10.0, 0.0),
        Vec2::new(1.0, 0.0),
        Vec2::new(5.0, 0.0),
    ];
    let got = nearest_vents(&vents, Vec2::ZERO, 2);
    assert_eq!(got, vec![Vec2::new(1.0, 0.0), Vec2::new(5.0, 0.0)]);
}

#[test]
fn safe_room_repairs_up_to_its_cap_only() {
    // 10 hp/s for 1 s, capped at half of 100.
    assert_eq!(safe_regen(20.0, 100.0, 1.0, 10.0, 0.5), 30.0);
    assert_eq!(safe_regen(45.0, 100.0, 1.0, 10.0, 0.5), 50.0);
    assert_eq!(
        safe_regen(80.0, 100.0, 1.0, 10.0, 0.5),
        80.0,
        "never lowers integrity"
    );
}

#[test]
fn ambushers_still_come_when_nothing_is_behind_the_player() {
    let g = corridor();
    // Back against the east wall, looking west: no floor behind at all.
    let me = Grid::center(IVec2::new(10, 2));
    let eye = Vec3::new(me.x, 1.6, me.y);
    let mut rng = Rng::new(11);
    let spots = spots_behind(&g, eye, Vec2::NEG_X, 3, (3.0, 14.0), &mut rng);
    assert_eq!(spots.len(), 3, "fell back to cells elsewhere in range");
    for p in &spots {
        let d = p.distance(me);
        assert!(
            (3.0..=14.0).contains(&d),
            "spot {p:?} at {d} m is out of range"
        );
    }
}

/// Reach used by the vent tests (m).
const REACH: f32 = 20.0;

#[test]
fn ambush_worms_come_from_a_vent_in_view_before_a_closer_one_behind() {
    let ahead = Vec2::new(12.0, 0.0);
    let behind = Vec2::new(-3.0, 0.0);
    let got = ambush_vents(&[behind, ahead], Vec2::ZERO, Vec2::X, 1, REACH);
    assert_eq!(got, vec![ahead]);
}

#[test]
fn a_vent_in_view_but_out_of_reach_loses_to_the_nearest() {
    let far_ahead = Vec2::new(REACH + 5.0, 0.0);
    let side = Vec2::new(0.0, 4.0);
    let got = ambush_vents(&[far_ahead, side], Vec2::ZERO, Vec2::X, 1, REACH);
    assert_eq!(got, vec![side]);
}

#[test]
fn only_vents_in_view_are_used_when_there_are_any() {
    let ahead = Vec2::new(10.0, 1.0);
    let near_behind = Vec2::new(-2.0, 0.0);
    let got = ambush_vents(&[near_behind, ahead], Vec2::ZERO, Vec2::X, 2, REACH);
    assert_eq!(
        got,
        vec![ahead],
        "a vent behind would spring the trap unseen"
    );
}

#[test]
fn with_no_vent_in_view_the_nearest_are_used() {
    let near_behind = Vec2::new(-2.0, 0.0);
    let far_behind = Vec2::new(-9.0, 0.0);
    let side = Vec2::new(0.0, -5.0);
    let got = ambush_vents(
        &[far_behind, side, near_behind],
        Vec2::ZERO,
        Vec2::X,
        2,
        REACH,
    );
    assert_eq!(got, vec![near_behind, side]);
}
