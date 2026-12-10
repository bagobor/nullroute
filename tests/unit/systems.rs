//! Corruption, breach schedules, HUD lies, progress and enemy state machines.

use crate::tuning;
use nullroute::rules::ai::{Action, Senses, Worm};
use nullroute::rules::corruption;
use nullroute::rules::hud_lies::{LieState, RealReadout};
use nullroute::rules::progress::{Checkpoint, Outcome, evaluate, gate_open};
use nullroute::rules::rng::Rng;
use nullroute::rules::spawn::{EnemyKind, ScheduleCursor, compile_step, patch_schedule};

#[test]
fn corruption_rises_with_open_breaches_and_drops_on_seal() {
    let t = tuning().corruption;
    let calm = corruption::tick(20.0, 10.0, 0, false, &t);
    let two_open = corruption::tick(20.0, 10.0, 2, false, &t);
    assert!(two_open > calm, "open breaches raise corruption");
    let sealed = corruption::on_seal(60.0, &t);
    assert!((sealed - (60.0 - t.seal_drop)).abs() < 1e-4);
    assert!(corruption::on_seal(1.0, &t) >= 0.0, "never below zero");
}

#[test]
fn corruption_symptoms_appear_in_order() {
    let t = tuning().corruption;
    let low = corruption::symptoms(t.thresholds.0 * 0.4, &t);
    assert_eq!(low.glitch, 0.0);
    let mid = corruption::symptoms(t.thresholds.1 + 5.0, &t);
    assert!(mid.tear > 0.0 && mid.flicker > 0.0);
    let high = corruption::symptoms(100.0, &t);
    assert!(high.glitch > mid.glitch && high.glitch <= 1.0);
}

#[test]
fn patch_schedule_escalates_and_fits_the_compile() {
    let t = tuning().breach;
    let waves = patch_schedule(30.0, &[(0.5, EnemyKind::Trojan)], &t);
    assert!(
        waves.windows(2).all(|w| w[0].at <= w[1].at),
        "sorted by time"
    );
    assert!(waves.iter().all(|w| w.at < 30.0));
    let worms: Vec<_> = waves.iter().filter(|w| w.kind == EnemyKind::Worm).collect();
    assert!(
        worms.last().unwrap().count >= worms.first().unwrap().count,
        "waves grow"
    );
    assert_eq!(
        waves.iter().filter(|w| w.kind == EnemyKind::Trojan).count(),
        1
    );

    let mut cursor = ScheduleCursor::default();
    let first = cursor.due(&waves, waves[0].at).len();
    assert!(first >= 1);
    assert_eq!(
        cursor.due(&waves, waves[0].at).len(),
        0,
        "a wave is released once"
    );
    cursor.due(&waves, 1000.0);
    assert!(cursor.finished(&waves));
}

#[test]
fn compile_progress_regresses_when_player_leaves() {
    let t = tuning().breach;
    let p = compile_step(10.0, 30.0, 1.0, true, &t);
    assert_eq!(p, 11.0);
    let back = compile_step(10.0, 30.0, 1.0, false, &t);
    assert!(back < 10.0);
    assert_eq!(
        compile_step(30.0, 30.0, 5.0, true, &t),
        30.0,
        "clamped at done"
    );
}

#[test]
fn hud_never_lies_below_lie_threshold_and_does_lie_at_max() {
    let t = tuning().corruption;
    let real = RealReadout {
        integrity: 80.0,
        cycles: 40.0,
        rounds: 9,
    };
    let mut rng = Rng::new(7);
    let mut lies = LieState::default();
    for _ in 0..2000 {
        lies.tick(0.05, t.lie_ammo_from - 1.0, &mut rng, &t);
        let shown = lies.apply(real);
        assert!(!shown.lying);
        assert_eq!(shown.cycles, real.cycles);
    }
    let mut lied = false;
    for _ in 0..4000 {
        lies.tick(0.05, 100.0, &mut rng, &t);
        lied |= lies.apply(real).lying;
    }
    assert!(lied, "at full corruption the HUD lies within 200 s");
}

#[test]
fn death_beats_victory_and_gate_needs_every_breach() {
    assert_eq!(evaluate(0.0, true), Outcome::Dead);
    assert_eq!(evaluate(10.0, true), Outcome::Victory);
    assert!(!gate_open(1, 2));
    assert!(gate_open(2, 2));
}

#[test]
fn retry_tops_up_to_minimums_but_keeps_progress() {
    let t = tuning();
    let mut cp = Checkpoint::fresh(&t).advance(2, 5.0, 3.0, [true, true, false, false]);
    cp.logs_read.push(4);
    let retry = cp.for_retry(&t);
    assert_eq!(retry.sector, 2);
    assert_eq!(retry.weapons, [true, true, false, false]);
    assert_eq!(retry.logs_read, vec![4]);
    assert!(retry.integrity >= t.player.max_integrity * t.pickups.retry_min_integrity);
    assert!(retry.cycles >= t.pickups.retry_min_cycles);
}

#[test]
fn worm_emerges_swarms_bites_then_recoils() {
    let t = tuning();
    let stats = t.enemy(EnemyKind::Worm);
    let far = Senses {
        dt: 0.1,
        dist: 10.0,
        sees_player: true,
        watched: false,
        revealed: false,
        hurt: false,
    };
    let mut w = Worm::Emerge { t: Worm::EMERGE };
    let mut a;
    (w, a) = w.step(&far, stats);
    assert_eq!(
        a,
        Action::Idle,
        "a fresh worm is harmless while emerging (its tell)"
    );
    for _ in 0..10 {
        (w, a) = w.step(&far, stats);
    }
    assert_eq!((w, a), (Worm::Swarm, Action::Approach));
    let close = Senses {
        dist: stats.attack_range * 0.5,
        ..far
    };
    (w, a) = w.step(&close, stats);
    assert_eq!(a, Action::Strike);
    (_, a) = w.step(&close, stats);
    assert_eq!(a, Action::Retreat, "after a bite the worm backs off");
}
