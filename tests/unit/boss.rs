//! The zero-day's phases, transitions and arena hazards.

use glam::Vec2;
use nullroute::rules::boss::{Act, Charge, Mind, Phase, arena_dps, phase_for, quadrant_of};

/// Fixed simulation step (s).
const DT: f32 = 1.0 / 60.0;

/// Runs the mind for `secs` at a fixed hp fraction, collecting every act.
fn run(mind: &mut Mind, secs: f32, hp_frac: f32) -> Vec<Act> {
    let t = super::tuning().boss;
    let mut acts = Vec::new();
    for _ in 0..(secs / DT).round() as usize {
        acts.extend(mind.step(DT, t.hp * hp_frac, t.hp, &t));
    }
    acts
}

#[test]
fn phases_follow_the_thresholds() {
    let t = super::tuning().boss;
    assert_eq!(phase_for(t.hp, t.hp, &t), Phase::Signature);
    assert_eq!(phase_for(t.hp * 0.5, t.hp, &t), Phase::Escalation);
    assert_eq!(phase_for(t.hp * 0.1, t.hp, &t), Phase::Payload);
}

#[test]
fn a_phase_change_roars_once_and_is_untouchable_for_the_transition() {
    let t = super::tuning().boss;
    let mut m = Mind::new(&t);
    let acts = run(&mut m, 0.1, 0.5);
    assert_eq!(acts.first(), Some(&Act::Roar(Phase::Escalation)));
    assert_eq!(acts.iter().filter(|a| matches!(a, Act::Roar(_))).count(), 1);
    assert!(m.invulnerable());
    let during = run(&mut m, t.transition_time - 0.2, 0.5);
    assert!(
        during.is_empty(),
        "does nothing while transitioning: {during:?}"
    );
    run(&mut m, 0.3, 0.5);
    assert!(!m.invulnerable());
}

#[test]
fn signature_phase_fires_turning_volleys_and_summons() {
    let t = super::tuning().boss;
    let mut m = Mind::new(&t);
    let acts = run(&mut m, t.volley_interval * 3.0 + 0.05, 1.0);
    let offsets: Vec<f32> = acts
        .iter()
        .filter_map(|a| match a {
            Act::Volley { count, offset } => {
                assert_eq!(*count, t.volley_count);
                Some(*offset)
            }
            _ => None,
        })
        .collect();
    assert_eq!(offsets.len(), 3);
    assert!(offsets[0] != offsets[1], "each volley turns: {offsets:?}");
    assert!(acts.contains(&Act::Summon(t.summon_count)));
    assert!(
        !acts
            .iter()
            .any(|a| matches!(a, Act::Teleport | Act::Charge))
    );
}

#[test]
fn escalation_teleports_and_walks_the_corrupted_floor_with_a_warning() {
    let t = super::tuning().boss;
    let mut m = Mind::new(&t);
    run(&mut m, t.transition_time + 0.1, 0.5);
    // Right after the first shift the quadrant only warns.
    let (q, burning) = m.floor(&t).expect("a quadrant is corrupted");
    assert!(!burning, "warns before it burns");
    run(&mut m, t.floor_warn, 0.5);
    assert_eq!(m.floor(&t), Some((q, true)));
    let acts = run(&mut m, t.floor_cycle.max(t.teleport_interval) + 0.1, 0.5);
    assert!(acts.contains(&Act::Teleport));
    let shifts: Vec<u8> = acts
        .iter()
        .filter_map(|a| match a {
            Act::FloorShift(n) => Some(*n),
            _ => None,
        })
        .collect();
    assert!(
        !shifts.is_empty() && shifts[0] != q,
        "the quadrant moves on: {shifts:?}"
    );
}

#[test]
fn payload_closes_the_ring_to_its_minimum_and_winds_up_before_each_charge() {
    let t = super::tuning().boss;
    let mut m = Mind::new(&t);
    run(&mut m, t.transition_time + 0.1, 0.5);
    run(&mut m, t.transition_time + 0.1, 0.1);
    assert_eq!(m.phase, Phase::Payload);
    let acts = run(&mut m, t.charge_interval + t.charge_windup + 0.1, 0.1);
    let windup = acts.iter().position(|a| *a == Act::ChargeWindup);
    let charge = acts.iter().position(|a| *a == Act::Charge);
    assert!(
        matches!((windup, charge), (Some(w), Some(c)) if w < c),
        "wind-up comes before the charge: {acts:?}"
    );
    assert_eq!(m.charge, Charge::Idle);
    run(
        &mut m,
        (t.ring_start - t.ring_min) / t.ring_speed + 1.0,
        0.1,
    );
    assert_eq!(m.ring, t.ring_min);
}

#[test]
fn quadrants_split_the_floor_around_the_centre() {
    assert_eq!(quadrant_of(Vec2::new(1.0, 1.0)), 0);
    assert_eq!(quadrant_of(Vec2::new(-1.0, 1.0)), 1);
    assert_eq!(quadrant_of(Vec2::new(-1.0, -1.0)), 2);
    assert_eq!(quadrant_of(Vec2::new(1.0, -1.0)), 3);
}

#[test]
fn arena_hurts_only_on_a_burning_quadrant_or_outside_the_ring() {
    let t = super::tuning().boss;
    let mut m = Mind::new(&t);
    assert_eq!(
        arena_dps(&m, Vec2::new(3.0, 3.0), &t),
        0.0,
        "phase 1 floor is safe"
    );
    run(&mut m, t.transition_time + 0.1 + t.floor_warn + 0.05, 0.5);
    let (q, burning) = m.floor(&t).expect("corrupted quadrant");
    assert!(burning);
    let dirs = [
        Vec2::new(3.0, 3.0),
        Vec2::new(-3.0, 3.0),
        Vec2::new(-3.0, -3.0),
        Vec2::new(3.0, -3.0),
    ];
    for (i, d) in dirs.iter().enumerate() {
        let want = if i as u8 == q { t.floor_dps } else { 0.0 };
        assert_eq!(arena_dps(&m, *d, &t), want, "quadrant {i}");
    }
    run(&mut m, t.transition_time + 0.1, 0.1);
    assert_eq!(
        arena_dps(&m, Vec2::ZERO, &t),
        0.0,
        "inside the ring is safe"
    );
    assert_eq!(
        arena_dps(&m, Vec2::new(m.ring + 1.0, 0.0), &t),
        t.ring_dps,
        "outside the ring burns"
    );
}
