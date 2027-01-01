//! Effect objects: invisible objects of the utritium ball's class whose weapons go off by themselves.
//!
//! The object triggers its weapons on every update, with no target. Nothing a ship's own fire asks is asked: no alert,
//! no autonomy, no cease-fire, no technology, no ammunition, no hold at the start of a game. Only the shot timer and the
//! special energy hold a weapon back. What a weapon does without a target is its class's own rule; the area launchers
//! search around the object, pay and reload before they know whether anybody is there. The Fleet Operations cannon
//! searches by its own keys ([`super::cannon_targets`]) and pays and reloads only for a shot, or with
//! `alwaysDeductValues`; one that uses its primary target (the default) has none here and does nothing, as every other
//! launcher (read from the hooks and the executables, static). With `targetLocation` such a weapon shoots at a stored
//! point in the original; which point that is on an object is not established, and STA64 fires nothing. An object goes at the start of the
//! update its life ends in, so it does not fire in that one, and one without a life never fires (read from the
//! executables, static; the Fleet Operations hooks keep it).
//!
//! Its beams end with it, its projectiles fly on (read from the executables, static). What they destroy counts for the
//! object's team, and no ship gains by it (measured in Roots). A unit destroyed goes through its dying phase first, and
//! by then the object is mostly gone: [`GoneObjects`] keeps its team that long.

use std::collections::BTreeMap;

use sta_content::def::AreaVolley;
use sta_content::{A2Effect, ContentDb, Profile, UnitDef, WeaponDef};
use sta_core::{EntityId, Fixed, PlayerId, Tick, Vec3};

use crate::Rng;
use crate::relations::Diplomacy;
use crate::specials::{CloakState, Specials};
use crate::view::UnitFlags;
use crate::world::{Entities, Entity};

use super::fire_node::Planets;
use super::rules::{ObjectTriggers, object_triggers};
use super::target_lists::TargetLists;
use super::weapons::{ArcGate, Weapons, attacks_units, fires_ordnance, random_point, squared_3d};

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
pub(super) fn ordnance_acts(w: &WeaponDef) -> bool {
    w.damage > Fixed::ZERO || w.uni_ordnance.is_some() || w.ordnance_effect.is_some()
}

/// Is there anything to a shot of `w`? One that gains energy goes off for that alone.
pub(super) fn worth_firing(w: &WeaponDef) -> bool {
    ordnance_acts(w) || w.shot_energy < Fixed::ZERO
}

/// Does [`Weapons::object_volleys`] fire `w` on an object of class `def`?
pub(crate) fn fires(db: &ContentDb, def: &UnitDef, w: &WeaponDef) -> bool {
    // The shot of a special does what its ordnance does; the other effects of specials are not made here.
    let shoots = attacks_units(w)
        || w.ordnance_effect.is_some() && w.replace.is_none()
        || w.base.special == Some(true) && w.a2_special.is_none_or(|s| s.effect == A2Effect::Damage) && w.replace.is_none() && fires_ordnance(w);
    is_effect_object(db.profile(), def) && (w.area_volley.is_some() || searches(w)) && shoots && worth_firing(w) && triggers(db.profile(), w)
}

/// A cannon that finds its targets itself.
fn searches(w: &WeaponDef) -> bool {
    w.cannon_targets.is_some_and(|rule| !rule.primary)
}

/// What an effect object's weapon asks of the world around it, beside the target lists.
pub(super) struct Scene<'a> {
    pub derelicts: super::targeting::Derelicts<'a>,
    /// The units the object's team sees, if [`Weapons::object_asks_sight`].
    pub seen: Option<&'a [EntityId]>,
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
    /// May a weapon of the effect object `u` search this tick for valid enemies, which its team has to see?
    pub(super) fn object_asks_sight(&self, tick: Tick, db: &ContentDb, u: &Entity, def: &UnitDef) -> bool {
        def.hardpoints.iter().enumerate().any(|(i, hp)| self.may_fire(u.id, i, tick) && db.weapon(hp.weapon.key).is_some_and(|w|
            w.cannon_targets.is_some_and(|rule| !matches!(rule.relation, 1..=6)) && fires(db, def, w)))
    }

    /// The volleys the weapons of the effect object `u` fire this tick, by hardpoint, paid and with their reload
    /// started. An area launcher without anybody in reach pays too.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn object_volleys<'a, 'p>(&mut self, tick: Tick, db: &ContentDb, lists: &mut TargetLists<'a>, u: &'a Entity, def: &UnitDef,
        scene: &Scene<'_>, planets: &dyn Fn() -> &'p Planets, specials: &mut Specials, rng: &mut Rng) -> Vec<(usize, Volley)>
    {
        let mut volleys = Vec::new();
        // The object's own pause stops its update, triggers included.
        if u.flags.contains(UnitFlags::DYING) || specials.stasis(u.id, tick) {
            return volleys;
        }
        for (i, hp) in def.hardpoints.iter().enumerate() {
            let Some(w) = db.weapon(hp.weapon.key).filter(|w| fires(db, def, w)) else { continue };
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
            if let Some(area) = w.area_volley {
                self.pay_and_reload(tick, db, u, def, (i, w), specials, rng);
                volleys.extend(self.area_volley(db, lists.units, u, w, area, w.range, lists.teams, planets, specials, rng).map(|volley| (i, volley)));
                continue;
            }
            let clear = |t: &Entity| super::hit_roll::valid_target(db, w, t) && !planets().block(u.pos, t.pos, t.id);
            let changing = |id| matches!(specials.cloak_state(id), Some(CloakState::Engaging(_) | CloakState::Disengaging(_)));
            let found: Vec<_> = self.cannon_targets(tick, db, lists, u, w, Some(i as u8), ArcGate::for_unit_mount(db, def, w, hp.arc), None, &clear,
                scene.derelicts.searching(), scene.seen, &changing, w.range, usize::MAX, rng)
                .into_iter().map(|t| t.id).collect();
            // With nobody there it pays nothing and searches again on the next update.
            if !found.is_empty() || w.always_deduct_values {
                self.pay_and_reload(tick, db, u, def, (i, w), specials, rng);
            }
            if !found.is_empty() {
                volleys.push((i, Volley::At(found)));
            }
        }
        volleys
    }

    /// What an area launcher of `u` fires, reaching `range`, without a target in hand.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn area_volley<'p>(&self, db: &ContentDb, units: &Entities, u: &Entity, w: &WeaponDef, area: AreaVolley, range: Fixed, teams: Diplomacy<'_>,
        planets: &dyn Fn() -> &'p Planets, specials: &Specials, rng: &mut Rng) -> Option<Volley>
    {
        let mut found: Vec<_> = self.area_candidates(db, units, u, w, range, area.hit_condition, teams, specials)
            // The missile's search passes over a target behind a planet; the cannon's does not ask.
            .filter(|t| !w.is_area_missile() || !planets().block(u.pos, t.pos, t.id))
            .map(|t| (squared_3d(u.pos, t.pos), t.id)).collect();
        found.sort_unstable();
        found.truncate(area.max_targets as usize);
        if !found.is_empty() {
            Some(Volley::At(found.into_iter().map(|(_, id)| id).collect()))
        } else if !w.is_area_missile() && w.special_wave.is_none() {
            // The missile fires nothing then; a cannon with a wave shows that.
            Some(Volley::Point(random_point(u.pos, range, rng)))
        } else {
            None
        }
    }

    /// Once per volley, whatever the number of targets.
    #[allow(clippy::too_many_arguments)]
    fn pay_and_reload(&mut self, tick: Tick, db: &ContentDb, u: &Entity, def: &UnitDef, (i, w): (usize, &WeaponDef), specials: &mut Specials, rng: &mut Rng) {
        if w.shot_energy != Fixed::ZERO {
            specials.pay_energy(u.id, def, w.shot_energy);
        }
        self.reload_object_weapon(tick, db, u.id, def.hardpoints.len(), i, w, rng);
    }
}

#[cfg(test)]
#[path = "effect_objects_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "cloak_detector_tests.rs"]
mod cloak_detector_tests;
