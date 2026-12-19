//! The craft key `missileDetonator`: a weapon an attack order uses as its own.
//!
//! Armada II and every Fleet Operations build (read from the executables, static): an attack
//! order on a unit becomes the commanded special-weapon task with that weapon, so the craft
//! closes to that weapon's range and fires it; the attack cursor is offered on enemies even
//! without a regular weapon. Armada I has no such key: ignored in its profile (read from the
//! executable, static).
//!
//! INTERIM, not measured: the approach is the attack approach run with the detonator's range;
//! once the weapon fires, the attack order ends. The original's third use: the push out of an
//! overlapped planet skips the planet the detonator targets ([`Sim::detonator_planet`]).

use sta_content::{ContentDb, Profile, UnitDef, WeaponDef};
use sta_core::{EntityId, Fixed, PlayerId};

use crate::Sim;
use crate::command::Target;
use crate::world::Entities;

/// The weapon `def` names in `missileDetonator`, when the profile reads the key and the
/// craft carries it: its special slot (none for a regular weapon) and the weapon.
pub(crate) fn detonator<'a>(db: &'a ContentDb, def: &'a UnitDef) -> Option<(Option<u8>, &'a WeaponDef)> {
    if db.profile() == Profile::Sta1Classic {
        return None;
    }
    let name = def.stats.missile_detonator.as_deref()?;
    let named = |odf: &str| odf.strip_suffix(".odf").unwrap_or(odf).eq_ignore_ascii_case(name);
    let weapon = def.hardpoints.iter().find(|hp| named(&hp.weapon.odf)).and_then(|hp| db.weapon(hp.weapon.key))?;
    let slot = crate::specials::specials_of(db, def).position(|(_, w)| w.key == weapon.key)
        .and_then(|slot| u8::try_from(slot).ok());
    Some((slot, weapon))
}

/// The range an attack order closes to: the detonator's, else the longest regular weapon's.
pub(crate) fn attack_order_range(db: &ContentDb, def: &UnitDef) -> Option<Fixed> {
    detonator(db, def).map(|(_, w)| w.range).or_else(|| crate::movement::approach::attack_range(db, def))
}

/// May a player order `def` to attack (the attack cursor): armed, or carrying a detonator,
/// and not refused by its class ([`crate::combat::weapons::class_refuses_attack_order`]).
pub(crate) fn can_order_attack(db: &ContentDb, def: &UnitDef) -> bool {
    crate::combat::weapons::can_attack(db, def)
        || detonator(db, def).is_some() && !crate::combat::weapons::class_refuses_attack_order(db, def)
}

/// Does `id` take an attack order on `target` through its detonator alone (an unarmed craft
/// the plain attack order refuses)?
pub(crate) fn takes_attack(db: &ContentDb, units: &Entities, player: PlayerId, id: EntityId, target: EntityId) -> bool {
    id != target && units.get(id).is_some_and(|u| {
        !u.is_unfinished()
            && (!player.is_player() || u.owner == player)
            && db.unit(u.def).is_some_and(|d| detonator(db, d).is_some()
                && (!player.is_player() || !crate::combat::weapons::class_refuses_attack_order(db, d)))
    })
}

impl Sim {
    /// The planet `id`'s detonator is aimed at, if any: the Armada II family's push of a craft out
    /// of a planet it overlaps skips the planet its `missileDetonator` weapon targets, so such a
    /// craft can fly into the planet it attacks; every other solid, and other craft, still push
    /// it (read from the executable, static). The weapon's target is taken as the craft's attack
    /// target (inferred: the attack order is what aims the weapon).
    pub(crate) fn detonator_planet(&self, id: EntityId) -> Option<EntityId> {
        let db = self.content.as_deref()?;
        let target = self.weapons.attack_of(id)?;
        let def = db.unit(self.units.get(id)?.def)?;
        detonator(db, def)?;
        let t = self.units.get(target)?;
        let planet = t.kind == crate::world::EntityKind::Resource
            && db.unit(t.def).is_some_and(|d| matches!(d.class.0.as_str(), "planet" | "planet_obj"));
        planet.then_some(target)
    }

    /// Fire the detonator of every craft attacking a unit, once the special can be cast on it;
    /// a fired detonator ends the attack (INTERIM).
    pub(crate) fn step_missile_detonators(&mut self, db: &ContentDb) {
        if db.profile() == Profile::Sta1Classic {
            return;
        }
        for (id, target) in self.weapons.attacks() {
            let Some(unit) = self.units.get(id) else { continue };
            let owner = unit.owner;
            let Some((Some(slot), _)) = db.unit(unit.def).and_then(|def| detonator(db, def)) else { continue };
            if self.order_a2_special(db, owner, id, slot, Target::Entity(target)) == Some(true) {
                self.weapons.stop_attack(&self.units, owner, &[id]);
            }
        }
    }
}

#[cfg(test)]
#[path = "missile_detonator_tests.rs"]
mod tests;
