//! Enemy state machines: every attack has a tell before it lands, and each kind's
//! signature behaviour (disguise, burst, flee-when-seen, fuse) holds.

use crate::tuning;
use nullroute::rules::ai::{Action, LogicBomb, Ransomware, Rootkit, Senses, Trojan};
use nullroute::rules::spawn::EnemyKind;

/// One fixed step at 64 Hz.
const DT: f32 = 1.0 / 64.0;

fn senses(dist: f32) -> Senses {
    Senses {
        dt: DT,
        dist,
        sees_player: true,
        watched: false,
        revealed: false,
        hurt: false,
    }
}

/// Steps a machine `n` times with fixed senses, returning the final state and every
/// action taken.
fn run<M: Copy>(
    mut m: M,
    s: &Senses,
    n: usize,
    step: impl Fn(M, &Senses) -> (M, Action),
) -> (M, Vec<Action>) {
    let mut acts = Vec::with_capacity(n);
    for _ in 0..n {
        let (next, a) = step(m, s);
        m = next;
        acts.push(a);
    }
    (m, acts)
}

fn steps(secs: f32) -> usize {
    (secs / DT).ceil() as usize
}

#[test]
fn trojan_stays_disguised_until_the_player_is_close_then_unfolds_before_acting() {
    let t = tuning();
    let st = t.enemy(EnemyKind::Trojan).clone();
    let step = |m: Trojan, s: &Senses| m.step(s, &st);

    let (m, acts) = run(
        Trojan::Disguised,
        &senses(st.trigger_range * 2.0),
        200,
        step,
    );
    assert_eq!(m, Trojan::Disguised, "a far player does not wake it");
    assert!(acts.iter().all(|a| *a == Action::Idle));

    let (m, _) = run(m, &senses(st.trigger_range * 0.8), 1, step);
    assert!(matches!(m, Trojan::Unfold { .. }), "close player: {m:?}");
    // The unfold is its tell: nothing hostile happens while it plays.
    let (m, acts) = run(m, &senses(st.trigger_range * 0.8), steps(st.fuse) - 1, step);
    assert!(acts.iter().all(|a| *a == Action::Idle), "{acts:?}");
    let (m, _) = run(m, &senses(st.trigger_range * 0.8), 2, step);
    assert!(matches!(m, Trojan::Hunt { .. }), "{m:?}");
}

#[test]
fn trojan_wakes_when_shot_even_from_far_away() {
    let t = tuning();
    let st = t.enemy(EnemyKind::Trojan).clone();
    let s = Senses {
        hurt: true,
        ..senses(st.trigger_range * 4.0)
    };
    let (m, _) = Trojan::Disguised.step(&s, &st);
    assert!(matches!(m, Trojan::Unfold { .. }));
}

#[test]
fn trojan_fires_only_after_a_windup_of_the_configured_length() {
    let t = tuning();
    let st = t.enemy(EnemyKind::Trojan).clone();
    let step = |m: Trojan, s: &Senses| m.step(s, &st);
    let mid = senses(st.attack_range * 0.5);
    let (m, acts) = run(Trojan::Hunt { cool: 0.0 }, &mid, 1, step);
    assert!(matches!(m, Trojan::Windup { .. }), "{m:?}");
    assert_eq!(acts, vec![Action::Idle]);
    let (_, acts) = run(m, &mid, steps(st.windup) + 1, step);
    let first_fire = acts.iter().position(|a| *a == Action::Fire);
    let expected = steps(st.windup) - 1;
    assert!(
        first_fire.is_some_and(|i| i.abs_diff(expected) <= 1),
        "fired at step {first_fire:?}, windup is {expected} steps"
    );
}

#[test]
fn trojan_closes_distance_when_it_cannot_see_the_player() {
    let t = tuning();
    let st = t.enemy(EnemyKind::Trojan).clone();
    let s = Senses {
        sees_player: false,
        ..senses(8.0)
    };
    let (_, a) = Trojan::Hunt { cool: 0.0 }.step(&s, &st);
    assert_eq!(a, Action::Approach);
}

#[test]
fn ransomware_fires_a_burst_of_the_configured_size_after_its_windup() {
    let t = tuning();
    let st = t.enemy(EnemyKind::Ransomware).clone();
    let step = |m: Ransomware, s: &Senses| m.step(s, &st);
    let mid = senses(st.attack_range * 0.5);
    let (m, _) = run(Ransomware::Dormant, &mid, 1, step);
    assert!(matches!(m, Ransomware::Advance { .. }), "seeing wakes it");
    // Reaction + windup + the whole burst fit well inside 4 s; the cooldown after it
    // (attack_cooldown) keeps a second burst out of the window.
    let window = st.reaction + st.windup + Ransomware::BURST_GAP * st.burst as f32 + 0.5;
    assert!(window < st.reaction + st.windup + st.attack_cooldown);
    let (_, acts) = run(m, &mid, steps(window), step);
    let fires = acts.iter().filter(|a| **a == Action::Fire).count();
    assert_eq!(fires, st.burst as usize, "{acts:?}");
    let first = acts.iter().position(|a| *a == Action::Fire).unwrap();
    assert!(
        first as f32 * DT >= st.reaction + st.windup - 2.0 * DT,
        "no shot before the reaction and windup tell"
    );
}

#[test]
fn rootkit_flees_while_revealed_and_returns_once_unseen_for_its_flee_time() {
    let t = tuning();
    let st = t.enemy(EnemyKind::Rootkit).clone();
    let step = |m: Rootkit, s: &Senses| m.step(s, &st);
    let seen = Senses {
        revealed: true,
        ..senses(6.0)
    };
    let (m, acts) = run(Rootkit::Stalk, &seen, 30, step);
    assert!(matches!(m, Rootkit::Flee { .. }));
    assert!(acts.iter().all(|a| *a == Action::Retreat), "{acts:?}");

    let unseen = senses(6.0);
    let (m, acts) = run(m, &unseen, steps(st.flee_time) - 2, step);
    assert!(matches!(m, Rootkit::Flee { .. }), "still fleeing: {m:?}");
    assert!(acts.iter().all(|a| *a == Action::Retreat));
    let (m, acts) = run(m, &unseen, 4, step);
    assert_eq!(m, Rootkit::Stalk);
    assert_eq!(*acts.last().unwrap(), Action::Approach);
}

#[test]
fn rootkit_strike_needs_a_windup_and_a_scan_during_it_cancels_the_strike() {
    let t = tuning();
    let st = t.enemy(EnemyKind::Rootkit).clone();
    let step = |m: Rootkit, s: &Senses| m.step(s, &st);
    let close = senses(st.attack_range * 0.8);
    let (m, acts) = run(Rootkit::Stalk, &close, 1, step);
    assert!(matches!(m, Rootkit::Windup { .. }));
    assert_eq!(acts, vec![Action::Idle]);

    // Scanned halfway through the windup: it bolts instead of striking.
    let (m, _) = run(m, &close, steps(st.windup * 0.5), step);
    let seen = Senses {
        revealed: true,
        ..close
    };
    let (m, acts) = run(m, &seen, steps(st.windup), step);
    assert!(matches!(m, Rootkit::Flee { .. }));
    assert!(!acts.contains(&Action::Strike));

    // Unscanned, the windup completes into exactly one strike.
    let (_, acts) = run(Rootkit::Stalk, &close, steps(st.windup) + 2, step);
    assert_eq!(acts.iter().filter(|a| **a == Action::Strike).count(), 1);
}

#[test]
fn logic_bomb_arms_on_proximity_and_explodes_when_its_fuse_runs_out() {
    let t = tuning();
    let st = t.enemy(EnemyKind::LogicBomb).clone();
    let step = |m: LogicBomb, s: &Senses| m.step(s, &st);
    let (m, acts) = run(LogicBomb::Armed, &senses(st.trigger_range * 2.0), 100, step);
    assert_eq!(m, LogicBomb::Armed);
    assert!(acts.iter().all(|a| *a == Action::Idle));

    let near = senses(st.trigger_range * 0.5);
    let (m, _) = run(m, &near, 1, step);
    assert!(matches!(m, LogicBomb::Fuse { .. }));
    // Backing off does not disarm it: the fuse is committed.
    let (m, acts) = run(m, &senses(50.0), steps(st.fuse) + 1, step);
    assert_eq!(m, LogicBomb::Spent);
    assert_eq!(acts.iter().filter(|a| **a == Action::Explode).count(), 1);
}

#[test]
fn logic_bomb_shot_while_armed_explodes_at_once() {
    let t = tuning();
    let st = t.enemy(EnemyKind::LogicBomb).clone();
    let s = Senses {
        hurt: true,
        ..senses(30.0)
    };
    assert_eq!(
        LogicBomb::Armed.step(&s, &st),
        (LogicBomb::Spent, Action::Explode)
    );
}

#[test]
fn logic_bomb_fuse_quickens_its_tick_toward_the_end() {
    let t = tuning();
    let st = t.enemy(EnemyKind::LogicBomb).clone();
    let early = LogicBomb::Fuse { t: st.fuse }.tick_interval(&st);
    let late = LogicBomb::Fuse { t: st.fuse * 0.1 }.tick_interval(&st);
    let armed = LogicBomb::Armed.tick_interval(&st);
    assert!(armed > early && early > late, "{armed} > {early} > {late}");
}
