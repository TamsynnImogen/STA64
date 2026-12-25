//! The craft key `missileDetonator`: a weapon an attack order uses as its own.
//!
//! Armada II and every Fleet Operations build (read from the executables, static; the Roots
//! engine and the hooks leave these parts alone): an attack order on a unit becomes the
//! commanded special-weapon order with that weapon; the attack cursor is offered on enemies
//! even without a regular weapon. What the craft then does depends on its controller:
//!
//! - **The missile controller** (`aiName` names it, [`sta_content::UnitStatsDef::missile_controller`];
//!   every shipped detonator craft): its own ram runs every tick instead of the special-weapon
//!   task ([`Sim::step_missile_detonators`], [`missile_course`]). It fires whenever the gap
//!   between the bounding spheres (in 3D) is below the weapon's range and keeps the order after
//!   the shot; the order ends when the target is gone or dying, or under a cease-fire. It
//!   consults no visibility, alert, attack pattern or regular fire.
//! - **Any other controller** (mods): the commanded special-weapon task. The craft closes to
//!   the weapon's range at the target's centre (a planet: at its edge), fires, and the order
//!   follows the shot as every commanded special's does ([`Sim::after_commanded_special`]):
//!   with `switchToAttack` on and an enemy target it attacks again, so the detonator fires each
//!   time it is ready.
//!
//! The original's third use: the push out of an overlapped planet skips the planet the
//! detonator targets ([`Sim::detonator_planet`]). Armada I has no such key: ignored in its
//! profile (read from the executable, static). Native keeps STA64's earlier rule: the attack
//! approach with the detonator's range, and the order ends once it fires.

use sta_content::{ContentDb, Profile, UnitDef, WeaponDef};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Vec3};

use crate::Sim;
use crate::command::Target;
use crate::event::SimEvent;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity};

/// Rule: the missile controller steers straight at a craft target's centre once the gap
/// between their bounding spheres is no more than this; farther off it moves there as any
/// move does (read from the executables, static).
const MISSILE_CLOSE_GAP: i32 = 100;

/// Rule: the missile controller aims beside a planet target while the gap is above this, and
/// at its centre within it (read from the executables, static).
const MISSILE_PLANET_FAR_GAP: i32 = 1000;

/// Rule: the far aim beside a planet lies the craft's own radius plus this many planet radii
/// from the planet's centre, on the craft's side in the map plane (read from the executables,
/// static).
const MISSILE_PLANET_AIM_RADII: f64 = 1.5;

/// The class labels of the planet object type, the only type whose planet query answers yes
/// (read from the executables, static).
const PLANET_CLASSES: [&str; 2] = ["planet", "planet_obj"];

/// What becomes of the craft key `missileDetonator` (see the module notes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DetonatorUse {
    /// The key is ignored.
    Ignored,
    /// The attack approach closes to the detonator's range, and the attack ends once it fires.
    EndsTheAttack,
    /// The attack is the order to use the weapon, with all that belongs to it: the missile controller, a special
    /// order on an object that becomes the detonator's, and what follows a shot.
    IsTheOrder,
}

impl DetonatorUse {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            // Read from the executables, static; the Fleet Operations hooks and the Roots engine leave it alone.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::IsTheOrder,
            // Read from the executable, static: it has no such key.
            Profile::Sta1Classic => Self::Ignored,
            // Ours, STA64's earlier rule.
            Profile::Native => Self::EndsTheAttack,
        }
    }
}

/// How the missile controller moves its craft this tick ([`missile_course`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum MissileCourse {
    /// Move to `goal` as a move order does; `warp`: the controller asks for warp first.
    Move { goal: Vec3, warp: bool },
    /// Steer straight at the target's centre at impulse speed, with no combat-speed cap.
    Ram(Vec3),
    /// No steering this tick: the craft slows down.
    Coast,
}

/// The weapon `def` names in `missileDetonator`, when the game reads the key and the
/// craft carries it: its special slot (none for a regular weapon) and the weapon.
pub(crate) fn detonator<'a>(db: &'a ContentDb, def: &'a UnitDef) -> Option<(Option<u8>, &'a WeaponDef)> {
    if DetonatorUse::of(db.profile()) == DetonatorUse::Ignored {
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

/// Does `def` run the missile controller: its `aiName` names it and it carries its
/// `missileDetonator` weapon, where that weapon is the attack ([`DetonatorUse::IsTheOrder`])?
pub(crate) fn missile_controller(db: &ContentDb, def: &UnitDef) -> bool {
    DetonatorUse::of(db.profile()) == DetonatorUse::IsTheOrder && def.stats.missile_controller && detonator(db, def).is_some()
}

/// The gap between the bounding spheres of `u` and `t`, in 3D (negative when they overlap),
/// as the missile controller measures it.
pub(crate) fn sphere_gap(db: &ContentDb, u: &Entity, t: &Entity) -> Fixed {
    use crate::combat::ordnance_motion::{difference, length};
    let radius = |e: &Entity| db.unit(e.def).map_or(Fixed::ZERO, |d| d.radius);
    length(difference(t.pos, u.pos)) - radius(u) - radius(t)
}

/// Is `t` a planet as the engine's planet query answers it: the planet object type (class
/// labels `planet` and `planet_obj`, a resource object here) and no other (read from the
/// executables, static). Shared by the planet push and the missile controller.
pub(crate) fn is_planet(db: &ContentDb, t: &Entity) -> bool {
    t.kind == crate::world::EntityKind::Resource
        && db.unit(t.def).is_some_and(|d| PLANET_CLASSES.contains(&d.class.0.as_str()))
}

/// The missile controller's course for `u` attacking `t` (Armada II family, read from the
/// executables, static). A planet farther than [`MISSILE_PLANET_FAR_GAP`] is approached
/// beside it, with a warp request; nearer, at its centre. Any other target farther than
/// [`MISSILE_CLOSE_GAP`] is approached at its centre; nearer, the craft rams it while its
/// weapons system is on and it is not dying, and otherwise gets no steering.
pub(crate) fn missile_course(db: &ContentDb, u: &Entity, t: &Entity, weapons_off: bool) -> MissileCourse {
    let gap = sphere_gap(db, u, t);
    if is_planet(db, t) {
        if gap <= Fixed::from_int(MISSILE_PLANET_FAR_GAP) {
            return MissileCourse::Move { goal: t.pos, warp: false };
        }
        let r_own = db.unit(u.def).map_or(Fixed::ZERO, |d| d.radius);
        let r_t = db.unit(t.def).map_or(Fixed::ZERO, |d| d.radius);
        let (dx, dz) = (u.pos.x - t.pos.x, u.pos.z - t.pos.z);
        let flat = (dx * dx + dz * dz).sqrt();
        let off = r_own + r_t * Fixed::from_f64(MISSILE_PLANET_AIM_RADII);
        let (ux, uz) = if flat == Fixed::ZERO { (Fixed::ZERO, Fixed::ZERO) } else { (dx / flat, dz / flat) };
        return MissileCourse::Move { goal: Vec3 { x: t.pos.x + ux * off, y: t.pos.y, z: t.pos.z + uz * off }, warp: true };
    }
    if gap > Fixed::from_int(MISSILE_CLOSE_GAP) {
        MissileCourse::Move { goal: t.pos, warp: false }
    } else if weapons_off || u.flags.contains(UnitFlags::DYING) {
        MissileCourse::Coast
    } else {
        MissileCourse::Ram(t.pos)
    }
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

/// Does a special order on `target` to `id` become its detonator's order? An explicit special
/// order on an object is redirected to the `missileDetonator` weapon, as an attack order is
/// (Armada II family, read from the executables, static); a location order is not.
pub(crate) fn converts_special_order(db: &ContentDb, units: &Entities, player: PlayerId, id: EntityId, target: EntityId) -> bool {
    DetonatorUse::of(db.profile()) == DetonatorUse::IsTheOrder && takes_attack(db, units, player, id, target)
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
        is_planet(db, t).then_some(target)
    }

    /// A special order on the object `target` to `id`, become the detonator's order
    /// ([`converts_special_order`]): the craft takes it as an attack on `target` whatever the
    /// target's relation, armed or not, as the engine redirects the special order to the
    /// detonator weapon on any object (read from the executables, static). The order replaces
    /// the craft's course, mining and pending build as an attack order does. `false` when the
    /// target is dead or dying.
    pub(crate) fn take_detonator_order(&mut self, db: &ContentDb, player: PlayerId, id: EntityId, target: EntityId) -> bool {
        if !self.units.get(target).is_some_and(|t| t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING)) {
            return false;
        }
        self.weapons.set_attack(id, target);
        self.clear_scripted(player, &[id]);
        self.a1_maneuvers.remove(id);
        self.clear_invalid_mark_on_order(&[id], target);
        self.movement.clear_waypoints(id);
        self.economy.cancel_keeping_node(Some(db), &self.units, player, &[id]);
        self.production.cancel(db, &self.units, &mut self.economy, player, &[id]);
        true
    }

    /// Does `id` run the missile controller ([`missile_controller`])?
    pub(crate) fn runs_missile_controller(&self, db: &ContentDb, id: EntityId) -> bool {
        self.units.get(id).and_then(|u| db.unit(u.def)).is_some_and(|d| missile_controller(db, d))
    }

    /// Whether `id`'s weapons system is off for the missile controller's ram: switched or
    /// knocked out, or held by a special.
    pub(crate) fn weapons_system_off(&self, id: EntityId) -> bool {
        self.units.get(id).is_some_and(|u| u.flags.contains(UnitFlags::WEAPONS_OFF))
            || self.specials.a2_held(id, crate::command::Subsystem::Weapons, self.clock)
    }

    /// The fire rules of the missile controllers in an attack (the ram has no regular fire): one
    /// whose detonator is a special holds its regular weapons (the first list); one whose
    /// detonator is a regular weapon fires that weapon alone (the second). Ascending id.
    pub(crate) fn missile_controller_fire(&self, db: &ContentDb) -> (Vec<EntityId>, Vec<(EntityId, ContentKey)>) {
        let (mut held, mut sole) = (Vec::new(), Vec::new());
        for (id, _) in self.weapons.attacks() {
            let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { continue };
            if !missile_controller(db, def) {
                continue;
            }
            match detonator(db, def) {
                Some((Some(_), _)) => held.push(id),
                Some((None, weapon)) => sole.push((id, weapon.key)),
                None => {}
            }
        }
        (held, sole)
    }

    /// What follows a shot of a regular detonator weapon at the craft's attack target, without
    /// the missile controller (Armada II family, read from the executables, static): the
    /// follow-up of a commanded special-weapon shot ([`Sim::follow_commanded_weapon`]).
    pub(crate) fn follow_regular_detonator_shots(&mut self, db: &ContentDb, from: usize) {
        if DetonatorUse::of(db.profile()) != DetonatorUse::IsTheOrder {
            return;
        }
        let mut shots: Vec<(EntityId, EntityId, ContentKey)> = self.events[from..].iter().filter_map(|e| match *e {
            SimEvent::Fired { shooter, weapon, target: Target::Entity(t), .. } => Some((shooter, t, weapon)),
            _ => None,
        }).collect();
        shots.sort_unstable();
        shots.dedup();
        for (id, target, key) in shots {
            if self.weapons.attack_of(id) != Some(target) {
                continue;
            }
            let Some(unit) = self.units.get(id) else { continue };
            let owner = unit.owner;
            let Some(def) = db.unit(unit.def) else { continue };
            let Some((None, weapon)) = detonator(db, def) else { continue };
            if weapon.key != key || missile_controller(db, def) {
                continue;
            }
            let weapon = weapon.clone();
            self.follow_commanded_weapon(db, (owner, 0), id, &weapon, Some(false), Target::Entity(target), false, true);
        }
    }

    /// Fire the detonator of every craft attacking a unit, once it can be cast on it.
    ///
    /// The missile controller fires whenever the bounding-sphere gap is below the weapon's
    /// range and keeps its order; its order ends when the target is gone or dying, or under a
    /// cease-fire. Otherwise the cast is a commanded special's, followed as one
    /// ([`Sim::after_commanded_special`]). Native: a fired detonator ends the attack.
    pub(crate) fn step_missile_detonators(&mut self, db: &ContentDb) {
        let detonator_use = DetonatorUse::of(db.profile());
        if detonator_use == DetonatorUse::Ignored {
            return;
        }
        let cease_fire = self.fleet_cease_fire();
        for (id, target) in self.weapons.attacks() {
            let Some(unit) = self.units.get(id) else { continue };
            let owner = unit.owner;
            let Some(def) = db.unit(unit.def) else { continue };
            let Some((slot, weapon)) = detonator(db, def) else { continue };
            if missile_controller(db, def) {
                let live = self.units.get(target).filter(|t| t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING));
                let Some(t) = live.filter(|_| !cease_fire) else {
                    self.weapons.stop_attack(&self.units, owner, &[id]);
                    continue;
                };
                if let Some(slot) = slot && weapon.range > sphere_gap(db, unit, t) {
                    self.order_a2_special(db, owner, id, slot, Target::Entity(target));
                }
                continue;
            }
            let Some(slot) = slot else { continue };
            if self.order_a2_special(db, owner, id, slot, Target::Entity(target)) == Some(true) {
                match detonator_use {
                    DetonatorUse::IsTheOrder => self.after_commanded_special(db, (owner, 0), id, slot, Target::Entity(target), false),
                    DetonatorUse::EndsTheAttack | DetonatorUse::Ignored => self.weapons.stop_attack(&self.units, owner, &[id]),
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "missile_detonator_tests.rs"]
mod tests;
