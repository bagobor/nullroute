//! Pickups: what is taken, what stays, and ransomware locks.

use nullroute::rules::combat::{Health, WeaponSlot};
use nullroute::rules::energy::EnergyPool;
use nullroute::rules::pickups::{Collect, PickupKind, Pocket, collect};

/// Player state for one test: integrity, cycles, weapons owned, keys held.
struct Kit {
    hp: Health,
    cycles: EnergyPool,
    owned: [bool; 4],
    keys: [bool; 3],
}

impl Kit {
    fn new(hp: f32, cycles: f32) -> Self {
        let t = super::tuning();
        let mut h = Health::full(t.player.max_integrity);
        h.hp = hp;
        Self {
            hp: h,
            cycles: EnergyPool::new(cycles, t.energy.max_cycles),
            owned: [true, false, false, false],
            keys: [false; 3],
        }
    }

    fn take(&mut self, kind: PickupKind, locked: bool) -> Collect {
        let t = super::tuning();
        collect(
            kind,
            locked,
            Pocket {
                integrity: &mut self.hp,
                cycles: &mut self.cycles,
                owned: &mut self.owned,
                keys: &mut self.keys,
            },
            &t.pickups,
        )
    }
}

#[test]
fn repair_cache_heals_by_its_amount_up_to_max() {
    let t = super::tuning();
    let max = t.player.max_integrity;
    let mut kit = Kit::new(max - 5.0, 50.0);
    assert_eq!(
        kit.take(PickupKind::Repair, false),
        Collect::Taken { amount: 5.0 }
    );
    assert_eq!(kit.hp.hp, max);

    let mut low = Kit::new(10.0, 50.0);
    low.take(PickupKind::Repair, false);
    assert_eq!(low.hp.hp, 10.0 + t.pickups.integrity);
}

#[test]
fn repair_cache_at_full_integrity_stays() {
    let t = super::tuning();
    let mut kit = Kit::new(t.player.max_integrity, 50.0);
    assert_eq!(kit.take(PickupKind::Repair, false), Collect::Full);
}

#[test]
fn cycles_cache_stays_when_the_pool_is_full() {
    let t = super::tuning();
    let mut kit = Kit::new(50.0, t.energy.max_cycles);
    assert_eq!(kit.take(PickupKind::Cycles, false), Collect::Full);
    let mut low = Kit::new(50.0, 0.0);
    assert_eq!(
        low.take(PickupKind::Cycles, false),
        Collect::Taken {
            amount: t.pickups.cycles
        }
    );
}

#[test]
fn ransom_locked_cache_cannot_be_taken() {
    let mut kit = Kit::new(10.0, 0.0);
    assert_eq!(kit.take(PickupKind::Repair, true), Collect::Locked);
    assert_eq!(kit.hp.hp, 10.0, "a locked cache changes nothing");
}

#[test]
fn new_weapon_is_granted_and_a_duplicate_gives_cycles() {
    let t = super::tuning();
    let mut kit = Kit::new(50.0, 0.0);
    assert_eq!(
        kit.take(PickupKind::Weapon(WeaponSlot::Frag), false),
        Collect::Taken { amount: 0.0 }
    );
    assert!(kit.owned[WeaponSlot::Frag.index()]);
    assert_eq!(
        kit.take(PickupKind::Weapon(WeaponSlot::Frag), false),
        Collect::Taken {
            amount: t.pickups.cycles
        }
    );
}

#[test]
fn auth_token_is_held_once() {
    let mut kit = Kit::new(50.0, 50.0);
    assert_eq!(
        kit.take(PickupKind::Key(1), false),
        Collect::Taken { amount: 0.0 }
    );
    assert_eq!(kit.keys, [false, true, false]);
    assert_eq!(kit.take(PickupKind::Key(1), false), Collect::Full);
}
