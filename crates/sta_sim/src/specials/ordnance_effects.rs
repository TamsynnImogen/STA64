//! What an ordnance with an effect of its own does when it lands, whatever launched it
//! ([`sta_content::weapon::OrdnanceEffect`]): the chant, the shield charge, the pause and the made object, the same in
//! every Armada II family game (read from the executables, static), and the Fleet Operations hooks' cloak detector.
//!
//! The running shield charges are sim state: hashed, and saved as a record of their own.

use serde::{Deserialize, Serialize};
use sta_content::ContentDb;
use sta_content::weapon::OrdnanceEffect;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use super::a2::{give_shields, shield_room};
use crate::{Sim, SimEvent};
use crate::combat::weapons::sphere_gap;
use crate::view::{Relation, UnitFlags};
use crate::world::{Entity, EntityKind, Fnv};

/// STA64's own limit on the objects of one class that live at once: ordnance makes no more of a class at its limit. The original has none: an object whose weapon
/// makes more of its kind faster than they expire grows without end there.
pub(crate) const MADE_OBJECTS: usize = 4096;

/// A shield charge at work: from `source`'s special energy into `target`'s shields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Charge {
    source: EntityId,
    target: EntityId,
    weapon: ContentKey,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct State {
    /// In launch order. Two charges on one target both work.
    charges: Vec<Charge>,
    /// The limit was reached and reported. Not saved: a loaded match reports again.
    capped: bool,
}

/// [`State`] in the snapshot.
pub(crate) type Rows = Vec<Charge>;

impl State {
    pub(crate) fn is_empty(&self) -> bool {
        self.charges.is_empty()
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("ordnance-effects-v1");
        h.u64(self.charges.len() as u64);
        for c in &self.charges {
            for v in [c.source.0 as u64, c.target.0 as u64, c.weapon.0 as u64] {
                h.u64(v);
            }
        }
    }

    pub(crate) fn rows(&self) -> Rows {
        let State { charges, capped: _ } = self;
        charges.clone()
    }

    /// Restore [`Self::rows`]: `None` for a charge whose weapon does not charge shields.
    pub(crate) fn from_rows(charges: Rows, db: Option<&ContentDb>) -> Option<State> {
        let charging = |c: &Charge| db.and_then(|db| charge_rate(db, c.weapon)).is_some();
        charges.iter().all(charging).then_some(State { charges, capped: false })
    }
}

fn charge_rate(db: &ContentDb, weapon: ContentKey) -> Option<Fixed> {
    match db.weapon(weapon)?.ordnance_effect {
        Some(OrdnanceEffect::ShieldCharge { rate }) => Some(rate),
        _ => None,
    }
}

/// Who fired a shot. Carries the team, so that a pause, a chant or a made object lands also when the shooter is gone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Shooter {
    pub id: EntityId,
    pub owner: PlayerId,
}

/// Where a shot lands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Landing {
    On(EntityId),
    At(Vec3),
}

/// A shot of the weapons step whose ordnance has an effect of its own. It acts in the same tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Landed {
    pub shooter: Shooter,
    pub weapon: ContentKey,
    pub landing: Landing,
}

impl Landed {
    pub(crate) fn new(shooter: &Entity, weapon: &sta_content::WeaponDef, landing: Landing) -> Landed {
        Landed { shooter: Shooter { id: shooter.id, owner: shooter.owner }, weapon: weapon.key, landing }
    }
}

fn craft(u: &Entity) -> bool {
    matches!(u.kind, EntityKind::Craft | EntityKind::Station) && u.hull[0] > Fixed::ZERO && !u.flags.contains(UnitFlags::DYING)
}

impl Sim {
    /// The shot of `weapon` that `shooter` fired lands. Returns whether it did anything; the shot is paid for either way.
    pub(crate) fn land_ordnance_effect(&mut self, db: &ContentDb, weapon: ContentKey, shooter: Shooter, landing: Landing) -> bool {
        let Some(effect) = db.weapon(weapon).and_then(|w| w.ordnance_effect.as_ref()) else { return false };
        let target = match landing {
            Landing::On(id) => self.units.get(id),
            Landing::At(_) => None,
        };
        let place = match landing {
            Landing::On(_) => target.map(|t| t.pos),
            Landing::At(at) => Some(at),
        };
        match effect {
            OrdnanceEffect::Chant { duration, .. } => {
                let Some(target) = target.filter(|t| craft(t)).map(|t| t.id) else { return false };
                let until = self.clock.saturating_add(*duration);
                self.specials.begin_chant(target, shooter.id, weapon, until);
                true
            }
            OrdnanceEffect::ShieldCharge { .. } => {
                let charge = target.map(|t| Charge { source: shooter.id, target: t.id, weapon });
                let Some(charge) = charge.filter(|c| self.charge_holds(db, c)) else { return false };
                self.specials.ordnance.charges.push(charge);
                true
            }
            OrdnanceEffect::Pause { radius, duration } => {
                let Some(place) = place else { return false };
                self.pause_craft_around(shooter, weapon, place, *radius, self.clock.saturating_add(*duration));
                true
            }
            OrdnanceEffect::DisableWeapons { duration } => {
                let Some(target) = target.filter(|t| craft(t)).map(|t| t.id) else { return false };
                let until = self.clock.saturating_add((*duration).max(1));
                self.specials.disable_weapons_by(target, shooter.id, weapon, until);
                true
            }
            // It marks any craft, and the mark counts only while that is fully cloaked.
            OrdnanceEffect::RevealCloak { duration } => {
                let Some(target) = target.filter(|t| craft(t)).map(|t| t.id).filter(|_| shooter.owner.is_player()) else { return false };
                self.specials.reveal_cloak(target, shooter.id, shooter.owner, weapon, self.clock.saturating_add(*duration));
                true
            }
            OrdnanceEffect::MakeObject { object } => {
                place.zip(db.key(object)).is_some_and(|(place, class)| self.make_object(class, shooter.owner, place).is_some())
            }
        }
    }

    /// The hits among the events since `from` whose ordnance acts when it hits. A ship's special switches the weapons off
    /// on its own too (`a2_impact`); the two are one effect, which lasts as long as the later one.
    pub(crate) fn land_hit_effects(&mut self, db: &ContentDb, from: usize) {
        let hits: Vec<_> = self.events[from..].iter().filter_map(|event| match *event {
            SimEvent::Hit { by, target, weapon, .. }
                if db.weapon(weapon).and_then(|w| w.ordnance_effect.as_ref()).is_some_and(|e| !e.at_once()) => Some((by, target, weapon)),
            _ => None,
        }).collect();
        for (by, target, weapon) in hits {
            let safe = self.units.get(target).is_none_or(|t| self.specials.phased(db, t))
                || self.specials.stasis(target, self.clock) || self.specials.a2_invulnerable(target, self.clock);
            if !safe {
                let owner = self.units.get(by).map_or(PlayerId::SCRIPT, |u| u.owner);
                self.land_ordnance_effect(db, weapon, Shooter { id: by, owner }, Landing::On(target));
            }
        }
    }

    /// Every craft and station within `radius` (flat) of `place`, but for the shooter and whoever its team holds for an
    /// ally, cloaked or without a crew too. The computer warns of it, whoever is there.
    pub(super) fn pause_craft_around(&mut self, shooter: Shooter, weapon: ContentKey, place: Vec3, radius: Fixed, until: sta_core::Tick) {
        self.events.push(SimEvent::PauseLanded { owner: shooter.owner, weapon, at: place });
        let teams = self.diplomacy();
        let paused: Vec<_> = self.units.iter()
            .filter(|t| t.id != shooter.id && craft(t) && !t.is_unfinished()
                && teams.view(shooter.owner, t.owner) != Relation::Ally && super::a1::in_range(place, t.pos, radius))
            .map(|t| t.id).collect();
        for id in paused {
            self.specials.a1.pause(id, until);
        }
    }

    /// An object of class `class` for the team `owner`. It first triggers its weapons on the next tick, so a chain
    /// of objects takes one step a tick; [`MADE_OBJECTS`] bounds how many there are.
    fn make_object(&mut self, class: ContentKey, owner: PlayerId, place: Vec3) -> Option<EntityId> {
        if self.units.iter().filter(|u| u.def == class).count() >= MADE_OBJECTS {
            if !std::mem::replace(&mut self.specials.ordnance.capped, true) {
                eprintln!("sta_sim: {MADE_OBJECTS} objects of one class are alive; weapons make no more of it until some expire. Does an object make its own kind?");
            }
            return None;
        }
        self.spawn_unqueued_def(class, owner, place, (Fixed::ZERO, Fixed::ONE))
    }

    /// Both ends are there, the target lacks shields and is within one and a half times the weapon's range by the class
    /// radii (read from the executable, static), and the source has energy.
    fn charge_holds(&self, db: &ContentDb, charge: &Charge) -> bool {
        let (Some(source), Some(target)) = (self.units.get(charge.source), self.units.get(charge.target)) else { return false };
        let Some(from) = db.unit(source.def) else { return false };
        let Some(w) = db.weapon(charge.weapon) else { return false };
        !source.flags.contains(UnitFlags::DYING) && craft(target)
            && sphere_gap(db, source, target) <= w.range * Fixed::from_f64(1.5)
            && shield_room(&target.shields) > Fixed::ZERO
            && self.specials.energy_left(source.id, from) > Fixed::ZERO
    }

    /// One tick of the running charges.
    pub(crate) fn step_ordnance_effects(&mut self, db: &ContentDb) {
        if self.specials.ordnance.is_empty() {
            return;
        }
        for charge in std::mem::take(&mut self.specials.ordnance.charges) {
            if !self.charge_holds(db, &charge) {
                continue;
            }
            self.specials.ordnance.charges.push(charge);
            // A paused target takes nothing in, but keeps the charge.
            if self.specials.stasis(charge.target, self.clock) {
                continue;
            }
            let Some(def) = self.units.get(charge.source).and_then(|u| db.unit(u.def)) else { continue };
            let left = self.specials.energy_left(charge.source, def);
            let amount = (charge_rate(db, charge.weapon).unwrap_or(Fixed::ZERO) / Fixed::from_int(TICK_HZ as i32)).min(left);
            // The whole amount is taken, also where the shields have less room.
            self.specials.pay_energy(charge.source, def, amount);
            if let Some(target) = self.units.get_mut(charge.target) {
                give_shields(&mut target.shields, amount);
            }
        }
    }
}

#[cfg(test)]
#[path = "ordnance_effects_tests.rs"]
mod tests;
