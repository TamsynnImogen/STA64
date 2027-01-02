//! What ends with a weapon a craft gained in play. The state of a special names its slot, and a
//! gained special has the slot after the craft's own and those gained before it.

use super::*;

/// Where `slot` is once the special in slot `gone` has left; `None` for that special itself.
pub(in crate::specials) fn slot_without(slot: u8, gone: u8) -> Option<u8> {
    match slot.cmp(&gone) {
        std::cmp::Ordering::Less => Some(slot),
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some(slot - 1),
    }
}

/// [`slot_without`] in place; `false` when the row goes with its special.
pub(in crate::specials) fn close_gap(slot: &mut u8, gone: u8) -> bool {
    slot_without(*slot, gone).map(|moved| *slot = moved).is_some()
}

impl State {
    /// The special slot the weapon given by effect `index` has; `None` for one with no button.
    fn gained_slot(&self, db: &ContentDb, units: &Entities, index: usize) -> Option<u8> {
        let given = self.effects.get(index)?;
        let Status::Fleet(fleet_ops4::Status::ExtraWeapon(key)) = given.status else { return None };
        SpecialKind::of(db.weapon(key)?)?;
        let def = db.unit(units.get(given.target)?.def)?;
        let before = self.effects[..index].iter().filter(|e| e.target == given.target).filter_map(|e| e.status.gained_weapon());
        u8::try_from(super::super::with_assimilated(db, def, before).count()).ok()
    }

    /// Ends what runs from `id`'s special in slot `gone` and moves the later specials' state along.
    /// An effect whose time is up on `now` still acts, and a committed self-destruct keeps its blast.
    fn vacate_slot(&mut self, id: EntityId, gone: u8, now: Tick) {
        self.cooling.retain_mut(|r| r.0 != id || close_gap(&mut r.1, gone));
        self.channels.retain_mut(|c| c.source != id || close_gap(&mut c.slot, gone));
        self.pulses.iter_mut().for_each(|pulse| pulse.vacate_slot(id, gone));
        self.effects.retain_mut(|e| {
            if e.target != id || e.until <= now || e.committed_destruct() {
                return true;
            }
            e.status.toggled_slot_mut().is_none_or(|slot| close_gap(slot, gone))
        });
    }
}

impl Sim {
    /// Takes away the weapons given for a time whose effect `over` picks. The engine deletes the weapon
    /// object, and its wait and what it has switched on are kept in that object (read from the hooks and
    /// the Armada II executable, static; that a beam, reflector, gate, projection or fusion ends too is inferred).
    pub(super) fn end_given_weapons(&mut self, db: &ContentDb, over: impl Fn(&Effect) -> bool) {
        while let Some(index) = self.specials.a2.effects.iter()
            .position(|e| matches!(e.status, Status::Fleet(fleet_ops4::Status::ExtraWeapon(_))) && over(e))
        {
            let slot = self.specials.a2.gained_slot(db, &self.units, index);
            let given = self.specials.a2.effects.remove(index);
            let id = given.target;
            if let Status::Fleet(fleet_ops4::Status::ExtraWeapon(weapon)) = given.status {
                self.forget_granted_replacement(id, weapon);
            }
            let Some(gone) = slot else { continue };
            self.specials.a1.vacate_slot(id, gone);
            self.specials.a2.vacate_slot(id, gone, self.clock);
            self.vacate_federation_slot(id, gone);
            self.scripted.vacate_special_slot(id, gone);
            self.automatic_specials.vacate_slot(id, gone);
        }
    }
}

#[cfg(test)]
mod tests;
