//! The node a special leaves from where the weapon's listed nodes ask the reach (Armada I,
//! [`crate::combat::fire_node::nodes_ask_the_reach`]; read from the executable, static).
//!
//! - An order at a unit or a point: a node must be within the weapon's range of it, else the special is not used and
//!   nothing is paid. The automatic choice asks the same of a weapon that needs a target.
//! - Without a target each launcher class has its own way ([`LaunchNode`]).
//! - An area launcher goes off whatever its nodes reach, and then asks them for each target it has found.
//!
//! Every other game, and a unit whose model was not read, keeps the distance from the unit's centre.

use sta_content::{ContentDb, UnitDef, WeaponDef};
use sta_core::{Fixed, Vec3};

use super::rules::LaunchNode;
use crate::combat::fire_node::{self, Muzzle};
use crate::command::Target;
use crate::view::UnitView;
use crate::world::Entity;

/// How far behind the unit's centre an untargeted special looks for its nearest node.
const BEHIND: i32 = 10;

/// A special weapon with the mount that carries it.
#[derive(Clone, Copy)]
pub(in crate::specials) struct Mounted<'a> {
    pub def: &'a UnitDef,
    pub mount: usize,
    pub weapon: &'a WeaponDef,
}

/// Where a cast goes, and where its ordnance leaves the caster.
#[derive(Clone, Copy)]
pub(in crate::specials) struct Line {
    pub from: Vec3,
    pub to: Target,
}

/// What becomes of a special that is about to go off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::specials) enum Start {
    From(Muzzle),
    /// It is switched on, heard, paid and recharged, and nothing leaves it.
    Nothing,
    /// It is not used, and nothing is paid.
    Refused,
}

impl Start {
    pub(in crate::specials) fn node(self) -> Option<u16> {
        match self {
            Self::From(muzzle) => muzzle.index(),
            Self::Nothing | Self::Refused => None,
        }
    }

    /// Where its ordnance starts on `caster`.
    pub(in crate::specials) fn at(self, caster: &Entity) -> Vec3 {
        match self {
            Self::From(muzzle) => muzzle.at(caster),
            Self::Nothing | Self::Refused => caster.pos,
        }
    }
}

/// The node `weapon` at mount `mount` of `caster` (of definition `def`) goes off from at `target`, which stands at
/// `at` if it is a unit.
pub(in crate::specials) fn start(db: &ContentDb, caster: &Entity, def: &UnitDef, mount: usize, weapon: &WeaponDef, target: Target, at: Vec3) -> Start {
    let behind = || fire_node::on_unit(caster, Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(-BEHIND) });
    if weapon.a2_special.is_some_and(|s| s.effect == sta_content::A2Effect::Stock(sta_content::stock_special::StockSpecial::Probe)) {
        // A probe is let go at the listed node nearest its target, or nearest a point just behind the unit, whatever the
        // distance; without a node nothing is (read from the executable, static).
        let near = if target == Target::None { behind() } else { at };
        return fire_node::choose_for_point(db, def, mount, caster, near, weapon.range).map_or(Start::Refused, Start::From);
    }
    if !fire_node::nodes_ask_the_reach(db, def) {
        return Start::From(Muzzle::Centre);
    }
    let nearest = |at| fire_node::choose_for_point(db, def, mount, caster, at, weapon.range).map(Start::From);
    match (target, LaunchNode::of(weapon)) {
        (Target::Point(at), _) => nearest(at).unwrap_or(Start::Refused),
        (Target::Entity(_), _) => nearest(at).unwrap_or(Start::Refused),
        (Target::None, LaunchNode::NotAsked | LaunchNode::PerTarget) => Start::From(Muzzle::Centre),
        (Target::None, LaunchNode::ForItsObject) => nearest(caster.pos).unwrap_or(Start::Nothing),
        (Target::None, LaunchNode::Needed) => {
            nearest(behind()).unwrap_or(Start::Refused)
        }
    }
}

/// Whether `weapon` at mount `mount` of `caster` reaches `at` by one of its nodes, or by `from_centre` where the nodes
/// are not asked.
pub(crate) fn reaches(db: &ContentDb, caster: &Entity, def: &UnitDef, mount: usize, weapon: &WeaponDef, at: Vec3, from_centre: impl FnOnce() -> bool) -> bool {
    if fire_node::nodes_ask_the_reach(db, def) {
        fire_node::choose_for_point(db, def, mount, caster, at, weapon.range).is_some()
    } else {
        from_centre()
    }
}

/// [`reaches`] as far as the view shows it: a craft's pitch and bank are left out.
pub(in crate::specials) fn reaches_in_view(db: &ContentDb, caster: &UnitView, mount: usize, weapon: &WeaponDef, at: Vec3, from_centre: impl FnOnce() -> bool) -> bool {
    match db.unit(caster.def).filter(|def| fire_node::nodes_ask_the_reach(db, def)) {
        Some(def) => def.hit_hardpoints.firing_nodes(mount, def.hardpoints.len()).iter().any(|&local| {
            let offset = crate::group::rotate_offset(local, caster.heading);
            let node = Vec3 { x: caster.pos.x + offset.x, y: caster.pos.y + offset.y, z: caster.pos.z + offset.z };
            crate::combat::weapons::within_3d(node, at, weapon.range)
        }),
        None => from_centre(),
    }
}

/// Whether the weapon at mount `mount` of `def` names no node its model has, so that it never reaches a target however
/// near the unit comes.
pub(crate) fn never_reaches(db: &ContentDb, def: &UnitDef, mount: usize) -> bool {
    fire_node::nodes_ask_the_reach(db, def) && def.hit_hardpoints.firing_nodes(mount, def.hardpoints.len()).is_empty()
}
