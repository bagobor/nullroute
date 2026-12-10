//! What a pickup does when the player walks into it.
//!
//! A pickup the player cannot use stays where it is (a repair cache at full integrity,
//! a cycles cache with the pool full), so it is still there when it is needed. A cache
//! held by ransomware cannot be taken at all until that ransomware dies.

use super::combat::{Health, WeaponSlot};
use super::energy::EnergyPool;
use super::tuning::PickupTuning;

/// The kinds of thing lying on the floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PickupKind {
    /// Restores integrity.
    Repair,
    /// Restores cycles.
    Cycles,
    /// Grants a weapon (or, if already owned, acts as a cycles cache).
    Weapon(WeaponSlot),
    /// Auth token `n`: opens locked doors of that colour.
    Key(u8),
}

/// The result of touching a pickup.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Collect {
    /// Taken; the pickup disappears. `amount` is what it restored (0 for keys and new
    /// weapons).
    Taken {
        /// Integrity or cycles restored.
        amount: f32,
    },
    /// Nothing to gain right now; the pickup stays.
    Full,
    /// Held by ransomware; the pickup stays.
    Locked,
}

/// The player state a pickup can change.
#[derive(Debug)]
pub struct Pocket<'a> {
    /// Integrity.
    pub integrity: &'a mut Health,
    /// Cycles.
    pub cycles: &'a mut EnergyPool,
    /// Weapons owned, by slot index.
    pub owned: &'a mut [bool; 4],
    /// Auth tokens held.
    pub keys: &'a mut [bool; 3],
}

/// Applies a pickup to the player. `locked` is true while ransomware holds it.
pub fn collect(kind: PickupKind, locked: bool, p: Pocket<'_>, t: &PickupTuning) -> Collect {
    if locked {
        return Collect::Locked;
    }
    let restore_cycles = |cycles: &mut EnergyPool, amount: f32| {
        if cycles.cycles >= cycles.max {
            Collect::Full
        } else {
            Collect::Taken {
                amount: cycles.restore(amount),
            }
        }
    };
    match kind {
        PickupKind::Repair => {
            if p.integrity.hp >= p.integrity.max {
                Collect::Full
            } else {
                Collect::Taken {
                    amount: p.integrity.heal(t.integrity),
                }
            }
        }
        PickupKind::Cycles => restore_cycles(p.cycles, t.cycles),
        PickupKind::Weapon(slot) => {
            let i = slot.index();
            if p.owned[i] {
                restore_cycles(p.cycles, t.cycles)
            } else {
                p.owned[i] = true;
                Collect::Taken { amount: 0.0 }
            }
        }
        PickupKind::Key(k) => {
            let k = k as usize;
            if k >= p.keys.len() || p.keys[k] {
                Collect::Full
            } else {
                p.keys[k] = true;
                Collect::Taken { amount: 0.0 }
            }
        }
    }
}
