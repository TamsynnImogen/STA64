//! Effect objects: invisible objects of the utritium ball's class whose weapons go off by themselves.
//!
//! The object triggers its weapons on every update, with no target. Nothing a ship's own fire asks is asked: no alert,
//! no autonomy, no cease-fire, no technology, no ammunition, no hold at the start of a game. Only the shot timer and the
//! special energy hold a weapon back. What a weapon does without a target is its class's own rule; the area launchers
//! search around the object, pay and reload before they know whether anybody is there. An object goes at the start of the
//! update its life ends in, so it does not fire in that one, and one without a life never fires (read from the
//! executables, static; the Fleet Operations hooks keep it).
//!
//! Its beams end with it, its projectiles fly on (read from the executables, static). What they destroy counts for the
//! object's team, and no ship gains by it (measured in Roots). A unit destroyed goes through its dying phase first, and
//! by then the object is mostly gone: [`GoneObjects`] keeps its team that long.

use std::collections::BTreeMap;

use sta_content::{ContentDb, Profile, UnitDef, WeaponDef};
use sta_core::{EntityId, Fixed, PlayerId, Tick, Vec3};

use crate::Rng;
use crate::relations::Diplomacy;
use crate::specials::Specials;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity};

use super::fire_node::Planets;
use super::rules::{ObjectTriggers, object_triggers};
use super::weapons::{Weapons, attacks_units, random_point, shot_reload, squared_3d};

/// Is `def` an object whose weapons this module fires? Armada I's own area hazard has its path in
/// [`super::a1_area_cannon`].
pub(crate) fn is_effect_object(profile: Profile, def: &UnitDef) -> bool {
    object_triggers(profile) != ObjectTriggers::Nothing && def.class.0 == sta_content::lifecycle::U_BALL_CLASS
}

/// Does an effect object trigger `w`?
fn triggers(profile: Profile, w: &WeaponDef) -> bool {
    match object_triggers(profile) {
        ObjectTriggers::Nothing => false,
        ObjectTriggers::NoSpecials => w.base.special != Some(true),
        ObjectTriggers::NoReplacements => w.replace.is_none(),
    }
}

/// Does the ordnance of `w` do something STA64 knows when it hits? Another one would only count as an attack.
fn ordnance_acts(w: &WeaponDef) -> bool {
    w.damage > Fixed::ZERO || w.uni_ordnance.is_some() || w.fleet_cloak_reveal > 0
}

/// Does [`Weapons::object_volleys`] fire `w` on an object of class `def`?
pub(crate) fn fires(db: &ContentDb, def: &UnitDef, w: &WeaponDef) -> bool {
    is_effect_object(db.profile(), def) && w.area_volley.is_some() && attacks_units(w) && ordnance_acts(w) && triggers(db.profile(), w)
}

/// The teams of effect objects that are gone while something of theirs may still destroy a unit: a shot in flight, a
/// lasting effect, or a unit already dying by them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct GoneObjects(BTreeMap<EntityId, PlayerId>);

impl GoneObjects {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn rows(&self) -> Vec<(EntityId, PlayerId)> {
        self.0.iter().map(|(&id, &owner)| (id, owner)).collect()
    }

    /// `None`: the ids do not ascend, or one is still in the world.
    pub(crate) fn from_rows(rows: Vec<(EntityId, PlayerId)>, units: &Entities) -> Option<GoneObjects> {
        (rows.windows(2).all(|w| w[0].0 < w[1].0) && rows.iter().all(|(id, _)| !units.contains(*id)))
            .then(|| GoneObjects(rows.into_iter().collect()))
    }

    pub(crate) fn hash_into(&self, h: &mut crate::world::Fnv) {
        h.str("gone-effect-objects");
        h.u64(self.0.len() as u64);
        for (id, owner) in &self.0 {
            h.u64(u64::from(id.0));
            h.u64(u64::from(owner.0));
        }
    }
}

impl crate::Sim {
    /// May something of `id` still destroy a unit?
    fn outlived(&self, id: EntityId) -> bool {
        self.weapons.has_shot_by(id) || self.dying.killed_by(id) || self.specials.a2.has_effect_by(id)
    }

    /// `object` has just left the world.
    pub(crate) fn remember_effect_object(&mut self, object: &Entity) {
        let known = self.content.as_deref().is_some_and(|db| db.unit(object.def).is_some_and(|def| is_effect_object(db.profile(), def)));
        if known && self.outlived(object.id) {
            self.gone_objects.0.insert(object.id, object.owner);
        }
    }

    /// At the end of a step: forget the objects nothing is left of.
    pub(crate) fn forget_effect_objects(&mut self) {
        if self.gone_objects.is_empty() {
            return;
        }
        let mut gone = std::mem::take(&mut self.gone_objects);
        gone.0.retain(|&id, _| self.outlived(id));
        self.gone_objects = gone;
    }
}

/// What one weapon of an effect object fires this tick.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Volley {
    At(Vec<EntityId>),
    /// Nobody in reach: one shot at a point.
    Point(Vec3),
}

impl Weapons {
    /// The volleys the weapons of the effect object `u` fire this tick, by hardpoint, paid and with their reload
    /// started. An area launcher without anybody in reach pays too.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn object_volleys<'p>(&mut self, tick: Tick, db: &ContentDb, units: &Entities, u: &Entity, def: &UnitDef,
        teams: Diplomacy<'_>, planets: &dyn Fn() -> &'p Planets, specials: &mut Specials, rng: &mut Rng) -> Vec<(usize, Volley)>
    {
        let mut volleys = Vec::new();
        // The object's own pause stops its update, triggers included.
        if u.flags.contains(UnitFlags::DYING) || specials.stasis(u.id, tick) {
            return volleys;
        }
        for (i, hp) in def.hardpoints.iter().enumerate() {
            let Some(w) = db.weapon(hp.weapon.key) else { continue };
            let Some(area) = w.area_volley.filter(|_| fires(db, def, w)) else { continue };
            // An ordnance makes its object after the objects' update, which comes round to it on the next tick. Asked
            // once: from then on the object has its timers.
            if !self.has_mounts(u.id) && specials.field_made_at(db, u.id, tick) {
                break;
            }
            // Only for an object that has something to fire.
            self.init_mounts(tick, db, u.id, def, rng);
            if !self.may_fire(u.id, i, tick) {
                continue;
            }
            if w.shot_energy > Fixed::ZERO && specials.energy_left(u.id, def) < w.shot_energy {
                continue;
            }
            if w.shot_energy != Fixed::ZERO {
                specials.pay_energy(u.id, def, w.shot_energy);
            }
            let reload = shot_reload(db.weapon_features(w).weapon_shot_timing, w, Fixed::ONE, rng);
            self.set_mount_ready(u.id, def.hardpoints.len(), i, tick.saturating_add(reload));
            let mut found: Vec<_> = self.area_candidates(db, units, u, w, area.hit_condition, teams, specials)
                // The missile's search passes over a target behind a planet; the cannon's does not ask.
                .filter(|t| !w.is_area_missile() || !planets().block(u.pos, t.pos, t.id))
                .map(|t| (squared_3d(u.pos, t.pos), t.id)).collect();
            found.sort_unstable();
            found.truncate(area.max_targets as usize);
            if !found.is_empty() {
                volleys.push((i, Volley::At(found.into_iter().map(|(_, id)| id).collect())));
            } else if !w.is_area_missile() && w.special_wave.is_none() {
                // The missile fires nothing then; a cannon with a wave shows that.
                volleys.push((i, Volley::Point(random_point(u.pos, w.range, rng))));
            }
        }
        volleys
    }
}

#[cfg(test)]
#[path = "effect_objects_tests.rs"]
mod tests;
