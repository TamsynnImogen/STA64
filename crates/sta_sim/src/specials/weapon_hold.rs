//! `overrideSubSystem` (Fleet Operations hooks): weapons that can be switched on while their
//! carrier's weapons are down.
//!
//! Rule (read from the hooks, static; all three alike): the weapon trigger works while the
//! carrier's weapons are up or the weapon sets the key. When the weapons go down, every running
//! weapon is switched off once, the key or not (replacement and utility weapons and a
//! self-destruct excepted). Nothing switches off a weapon that is triggered after that: neither
//! the reflect weapon, the speed boost, the area affector, the regeneration nor the ordnance
//! defence tests its carrier's weapons while it runs (read from the executable and the hook, static).
//!
//! A weapon without the key is held down on every tick by each system's own test, as before. This
//! module switches off the ones with the key, once per outage, and remembers for which craft it did.

use sta_content::{ContentDb, WeaponDef};
use sta_core::EntityId;

use crate::Sim;
use crate::command::Subsystem;
use crate::view::UnitFlags;

/// Whether `w` works while its carrier's weapons are down. A weapon that fires at terrain only
/// keeps the ordinary rule (`a2`).
pub(crate) fn overrides(w: &WeaponDef) -> bool {
    w.fleet_policy.override_subsystem && !w.fleet_policy.terrain_only
}

impl Sim {
    /// Whether `id`'s weapons are down for its triggers: switched off, destroyed or held by an
    /// effect. The hold of its own cloak is another rule and does not count.
    fn weapons_down(&self, db: &ContentDb, id: EntityId) -> bool {
        let Some(unit) = self.units.get(id) else { return false };
        let off = unit.flags.contains(UnitFlags::WEAPONS_OFF)
            && !db.unit(unit.def).is_some_and(|def| self.specials.cloak_only_weapon_hold(db, id, def, &self.subsystems));
        off || self.specials.a2_held(id, Subsystem::Weapons, self.clock)
    }

    /// At the end of a tick: switch off the running `overrideSubSystem` weapons of each craft whose
    /// weapons went down since the last one. A craft whose weapons stay down is left alone.
    pub(crate) fn drop_weapons_gone_down(&mut self, db: &ContentDb) {
        if !super::hook_rules::an_outage_switches_off_once(db.profile()) {
            return;
        }
        let mut candidates: Vec<EntityId> = self.units.iter().filter(|u| u.flags.contains(UnitFlags::WEAPONS_OFF)).map(|u| u.id)
            .chain(self.specials.a2.affected()).collect();
        candidates.sort_unstable();
        candidates.dedup();
        candidates.retain(|&id| self.carries_override(db, id) && self.weapons_down(db, id));
        for &id in &candidates {
            if self.specials.weapons_dropped.binary_search(&id).is_ok() {
                continue;
            }
            self.specials.a1.drop_override_reflector(db, id);
            self.specials.a2.drop_override_toggles(db, id);
            if let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) {
                self.weapons.switch_off_override_point_defence(db, id, def, &mut self.events);
            }
        }
        self.specials.weapons_dropped = candidates;
    }

    fn carries_override(&self, db: &ContentDb, id: EntityId) -> bool {
        self.units.get(id).and_then(|u| db.unit(u.def)).is_some_and(|def| {
            super::with_assimilated(db, def, self.specials.assimilated(id)).any(|(_, _, w)| overrides(w))
        })
    }

    /// The saved list of craft whose outage has had its switch-off. `None` unless the ids ascend and
    /// the content's game has the key. A craft that left the world later in the tick may be listed;
    /// the next tick drops it.
    pub(crate) fn restore_weapons_dropped(&mut self, ids: Vec<EntityId>) -> Option<()> {
        let hooks = self.content.as_deref().is_some_and(|db| super::hook_rules::an_outage_switches_off_once(db.profile()));
        let good = ids.is_empty() || hooks && ids.windows(2).all(|pair| pair[0] < pair[1]);
        good.then(|| self.specials.weapons_dropped = ids)
    }
}
