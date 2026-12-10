//! Weapons, damage and the energy economy.

use crate::tuning;
use glam::Vec3;
use nullroute::rules::combat::{
    DamageOutcome, FireClock, Health, WeaponSlot, falloff_damage, ray_sphere, time_to_kill,
};
use nullroute::rules::energy::{EnergyPool, Magazine};

/// Simulates holding the trigger for `secs` at a fixed frame rate.
fn rounds_fired(fps: f64, secs: f64, interval: f64) -> u32 {
    let mut clock = FireClock::default();
    let dt = 1.0 / fps;
    let mut t = 0.0;
    let mut n = 0;
    while t < secs {
        n += clock.shots_due(t, interval, true, 8);
        t += dt;
    }
    n
}

#[test]
fn fire_rate_is_frame_rate_independent() {
    let interval = tuning().weapon(WeaponSlot::Ping).fire_interval as f64;
    let expected = (10.0_f64 / interval).ceil() as i64;
    for fps in [30.0, 60.0, 144.0] {
        let n = rounds_fired(fps, 10.0, interval) as i64;
        assert!(
            (n - expected).abs() <= 1,
            "{fps} fps fired {n}, expected {expected}"
        );
    }
}

#[test]
fn idle_gap_does_not_bank_shots() {
    let mut clock = FireClock::default();
    assert_eq!(clock.shots_due(0.0, 0.2, true, 8), 1);
    // Released for five seconds, then pressed: one shot, not twenty-five.
    assert_eq!(clock.shots_due(5.0, 0.2, true, 8), 1);
}

#[test]
fn ping_kills_a_worm_in_one_hit_and_ransomware_takes_a_magazine() {
    let t = tuning();
    let ping = t.weapon(WeaponSlot::Ping);
    let worm = t.enemy(nullroute::rules::spawn::EnemyKind::Worm);
    let (shots, _) = time_to_kill(worm.hp, ping.damage, ping.fire_interval);
    assert_eq!(
        shots, 1,
        "worms die to one PING: swarms are about positioning"
    );
    let rans = t.enemy(nullroute::rules::spawn::EnemyKind::Ransomware);
    let (shots, secs) = time_to_kill(rans.hp, ping.damage, ping.fire_interval);
    assert!(
        shots >= ping.magazine,
        "ransomware should outlast one PING magazine"
    );
    assert!(secs > 2.0);
}

#[test]
fn health_reports_kill_once_then_ignores() {
    let mut h = Health::full(20.0);
    assert_eq!(h.damage(5.0), DamageOutcome::Hurt);
    assert_eq!(h.damage(50.0), DamageOutcome::Killed);
    assert_eq!(h.damage(5.0), DamageOutcome::Ignored);
    assert!(h.is_dead());
}

#[test]
fn frag_falloff_is_monotonic_and_floored() {
    let t = tuning();
    let frag = t.weapon(WeaponSlot::Frag);
    let near = falloff_damage(frag, 1.0);
    let mid = falloff_damage(frag, 9.0);
    let far = falloff_damage(frag, 100.0);
    assert_eq!(near, frag.damage);
    assert!(mid < near && mid > far);
    assert!((far - frag.damage * frag.falloff_floor).abs() < 1e-4);
}

#[test]
fn ray_sphere_hits_front_and_misses_behind() {
    let d = ray_sphere(Vec3::ZERO, Vec3::X, Vec3::new(5.0, 0.0, 0.0), 1.0, 100.0);
    assert!((d.unwrap() - 4.0).abs() < 1e-4);
    assert!(ray_sphere(Vec3::ZERO, Vec3::X, Vec3::new(-5.0, 0.0, 0.0), 1.0, 100.0).is_none());
}

#[test]
fn energy_spend_restore_and_trickle_cap() {
    let t = tuning();
    let mut pool = EnergyPool::new(10.0, t.energy.max_cycles);
    assert!(!pool.try_spend(t.scan.cost), "cannot scan with 10 cycles");
    assert_eq!(pool.cycles, 10.0, "a failed spend costs nothing");
    for _ in 0..600 {
        pool.tick(0.1, &t.energy);
    }
    assert!(
        (pool.cycles - t.energy.trickle_cap).abs() < 1e-3,
        "trickle stops at its cap"
    );
    pool.restore(1000.0);
    assert_eq!(pool.cycles, t.energy.max_cycles);
}

#[test]
fn magazine_regenerates_only_after_idle_delay() {
    let t = tuning();
    let w = t.weapon(WeaponSlot::Ping);
    let mut m = Magazine::full(w.magazine);
    while m.take() {}
    assert_eq!(m.rounds, 0);
    m.tick(w.regen_delay * 0.5, w);
    assert_eq!(m.rounds, 0, "no regen while recently fired");
    for _ in 0..200 {
        m.tick(0.05, w);
    }
    assert_eq!(m.rounds, w.magazine);
}
