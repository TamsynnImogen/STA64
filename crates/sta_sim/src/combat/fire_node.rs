//! The node a shot leaves from, and planets in the line of fire.
//!
//! Armada II family, read from the executable (static) of stock Armada II; the Fleet Operations hooks
//! (FO 3.x, FO 4) and Roots' own engine keep these routines unchanged:
//!
//! - **Node pick.** Over the weapon's resolved node list in list order
//!   (`sta_content::target_hardpoints::HitHardpoints::firing_nodes`), a node is usable when no
//!   planet blocks the segment from the node to the target's centre; the shot leaves from the
//!   usable node nearest the target's centre, the first listed winning ties. Reach and arc are
//!   tested for the weapon from the unit's centre (`weapons`), not per node.
//! - **No usable node, no shot.** An empty list (an absent or empty `weaponHardpoints#`, a
//!   list of names the model lacks) or every node blocked: the weapon does not fire, does not
//!   reload and makes no sound; target choice passes over a target no node can fire at.
//! - **`HardpointShift`** (the Fleet Operations hooks' cannon class, read from the hooks,
//!   static): the node the mount fired from last is passed over unless no other node is
//!   usable, so shots alternate between the best two usable nodes; the cannon cycle's reset
//!   forgets it.
//! - **Planet test.** Every unit of the planet class other than the target itself, a sphere
//!   of its class radius ([`UnitDef::class_radius`]): blocked when the segment comes strictly closer to its centre than
//!   that radius.
//! - **Launch point.** The chosen node is where the shot starts, the shooter's firing node for
//!   the hit location's facing blend and aim node, and what the client draws the muzzle at
//!   ([`crate::event::SimEvent::ShotNodes`]).
//!
//! - **Artillery** fires at a point: the listed node nearest it, whatever stands between ([`choose_for_point`]).
//!
//! Armada I, read from its executable (static), chooses from the same list by another rule
//! ([`ShotOrigin::NodeInReach`]):
//!
//! - **Node pick.** The node nearest the target's centre, the first listed winning ties, among those no farther from
//!   it than the weapon's range, measured in space from each node. The reach is asked of the nodes alone, not of the
//!   unit's centre, and of no radius; no planet is asked. The same at a point, where the arc is not asked either.
//! - **No usable node.** An ordinary weapon launches nothing, makes no sound and does not reload. An area cannon goes
//!   off and reloads, and skips each target no node reaches. What specials do: `specials::nodes`.
//! - **Target choice** does not ask the nodes: the unit takes its target by its own distance and may then stay silent.
//!   STA64's own: without an order each weapon takes the nearest enemy one of its nodes reaches, a unit on yellow alert
//!   counts one that fires at it by a node as well, and an attacker closes in until a node reaches
//!   (`movement::approach`; `docs/DIFFERENCES.md`).
//!
//! Native keeps its own rule: every shot leaves from the unit's centre here ([`ShotOrigin`]).

use sta_content::{ContentDb, UnitDef};
use sta_core::{EntityId, Fixed, Vec3};

use super::rules::ShotOrigin;
use crate::world::{Entities, Entity};

/// The planets that may block a line of fire this tick: id, centre and class radius.
#[derive(Debug, Default)]
pub(crate) struct Planets(Vec<(EntityId, Vec3, Fixed)>);

impl Planets {
    /// Every unit of the planet class with a radius; none where planets do not stop a
    /// shot ([`ShotOrigin`]). The engines' planet query answers yes for the planet class only; background
    /// planets and moons do not block (read from the executable, static).
    pub(crate) fn of(db: &ContentDb, units: &Entities) -> Self {
        match ShotOrigin::of(db.profile()) {
            ShotOrigin::Centre | ShotOrigin::NodeInReach => return Self::default(),
            ShotOrigin::ClearNode => {}
        }
        Self(units.iter().filter_map(|unit| {
            let def = db.unit(unit.def)?;
            (def.planet_role == Some(sta_content::PlanetRole::Producer) && def.class_radius() > Fixed::ZERO)
                .then_some((unit.id, unit.pos, def.class_radius()))
        }).collect())
    }

    /// Whether a planet other than `target` lies across the segment from `from` to `to`.
    pub(crate) fn block(&self, from: Vec3, to: Vec3, target: EntityId) -> bool {
        self.0.iter().any(|&(id, centre, radius)| id != target && super::ordnance_motion::sphere_blocks_segment(from, to, centre, radius))
    }
}

/// Where a shot leaves from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Muzzle {
    /// The unit's centre ([`ShotOrigin::Centre`]), or a unit whose model was not read.
    Centre,
    /// Node `index` of the weapon's resolved list, at `at` (world space).
    Node { index: u16, at: Vec3 },
}

impl Muzzle {
    /// The muzzle's world position on `shooter`.
    pub(crate) fn at(self, shooter: &Entity) -> Vec3 {
        match self {
            Self::Centre => shooter.pos,
            Self::Node { at, .. } => at,
        }
    }

    /// The node's index in the weapon's resolved list, if a node fires.
    pub(crate) fn index(self) -> Option<u16> {
        match self {
            Self::Centre => None,
            Self::Node { index, .. } => Some(index),
        }
    }
}

/// What a shot at a unit asks of the nodes.
#[derive(Clone, Copy)]
pub(crate) struct Asks<'a> {
    pub planets: &'a Planets,
    /// A `HardpointShift` mount's last node, taken only when no other node is usable.
    pub skip: Option<u16>,
    /// The weapon's reach, asked of the nodes under [`ShotOrigin::NodeInReach`] alone.
    pub range: Fixed,
}

/// Whether a weapon of `def` reaches whatever one of its nodes reaches, and nothing else
/// ([`ShotOrigin::NodeInReach`]). Without a model the callers keep the distance from the unit's centre.
pub(crate) fn nodes_ask_the_reach(db: &ContentDb, def: &UnitDef) -> bool {
    ShotOrigin::of(db.profile()) == ShotOrigin::NodeInReach && def.hit_hardpoints.resolved
}

/// Whether a node of one of the regular weapons of `u` reaches `t`, or with `specials` of any weapon that is fired at a
/// unit. `None` where the nodes do not ask the reach, or no such weapon has a node: the distance from the unit's centre
/// counts then.
pub(crate) fn a_node_reaches(db: &ContentDb, u: &Entity, t: &Entity, specials: bool) -> Option<bool> {
    let def = db.unit(u.def).filter(|def| nodes_ask_the_reach(db, def))?;
    let mut any = None;
    for (slot, hp) in def.hardpoints.iter().enumerate() {
        let Some(w) = db.weapon(hp.weapon.key) else { continue };
        let regular = super::weapons::attacks_units(w) && w.resource.is_none();
        let special = specials && (w.base.special == Some(true) || crate::specials::is_special(w));
        if !(regular || special) || def.hit_hardpoints.firing_nodes(slot, def.hardpoints.len()).is_empty() {
            continue;
        }
        if choose_for_point(db, def, slot, u, t.pos, w.range).is_some() {
            return Some(true);
        }
        any = Some(false);
    }
    any
}

/// The muzzle a shot from mount `slot` of `def` (on `shooter`) at `target` leaves from, or
/// `None` when the weapon has no usable node and launches nothing (see the module notes).
pub(crate) fn choose(db: &ContentDb, def: &UnitDef, slot: usize, shooter: &Entity, target: &Entity, asks: Asks<'_>) -> Option<Muzzle> {
    let Asks { planets, skip, range } = asks;
    match ShotOrigin::of(db.profile()) {
        ShotOrigin::Centre => return Some(Muzzle::Centre),
        ShotOrigin::NodeInReach => return choose_for_point(db, def, slot, shooter, target.pos, range),
        ShotOrigin::ClearNode => {}
    }
    let hit = &def.hit_hardpoints;
    let nodes = hit.firing_nodes(slot, def.hardpoints.len());
    if nodes.is_empty() {
        // Without a model STA64 has no nodes to choose from: the unit's centre stands in.
        return (!hit.resolved && !planets.block(shooter.pos, target.pos, target.id)).then_some(Muzzle::Centre);
    }
    let mut best: Option<(u128, u16, Vec3)> = None;
    let mut last = None;
    for (index, &local) in nodes.iter().enumerate() {
        let Ok(index) = u16::try_from(index) else { break };
        let at = on_unit(shooter, local);
        if planets.block(at, target.pos, target.id) {
            continue;
        }
        if Some(index) == skip {
            last = Some(Muzzle::Node { index, at });
            continue;
        }
        let distance = distance_sq(at, target.pos);
        if best.is_none_or(|(nearest, _, _)| distance < nearest) {
            best = Some((distance, index, at));
        }
    }
    best.map(|(_, index, at)| Muzzle::Node { index, at }).or(last)
}

/// The muzzle an artillery round from mount `slot` of `def` (on `shooter`) to the point `at` leaves from: the listed
/// node nearest the point, the first listed winning ties. The engines ask no arc and no planet at a point; without any
/// node the weapon does not fire (read from the executables, static). An object it fires at is a point too, the
/// object's place. Under [`ShotOrigin::NodeInReach`] only the nodes within `range` of the point count, for every weapon.
pub(crate) fn choose_for_point(db: &ContentDb, def: &UnitDef, slot: usize, shooter: &Entity, at: Vec3, range: Fixed) -> Option<Muzzle> {
    let reach = match ShotOrigin::of(db.profile()) {
        ShotOrigin::Centre => return Some(Muzzle::Centre),
        ShotOrigin::ClearNode => u128::MAX,
        ShotOrigin::NodeInReach if range < Fixed::ZERO => return None,
        ShotOrigin::NodeInReach => u128::from(range.to_bits().unsigned_abs()).pow(2),
    };
    let hit = &def.hit_hardpoints;
    let nodes = hit.firing_nodes(slot, def.hardpoints.len());
    if nodes.is_empty() {
        // Without a model the unit's centre stands in, as in [`choose`].
        return (!hit.resolved).then_some(Muzzle::Centre);
    }
    nodes.iter().enumerate()
        .filter_map(|(index, &local)| Some(Muzzle::Node { index: u16::try_from(index).ok()?, at: on_unit(shooter, local) }))
        .filter(|muzzle| distance_sq(muzzle.at(shooter), at) <= reach)
        .min_by_key(|muzzle| distance_sq(muzzle.at(shooter), at))
}

/// `local` (scaled model space) on `unit` in world space.
pub(crate) fn on_unit(unit: &Entity, local: Vec3) -> Vec3 {
    // An Armada I Director's Cut craft banks and pitches by its own flight.
    let offset = if unit.a1_flight.is_some() {
        crate::kinematics::a1::flight::model_offset(unit, local)
    } else {
        crate::kinematics::attitude::body_offset(unit, local)
    };
    Vec3 { x: unit.pos.x + offset.x, y: unit.pos.y + offset.y, z: unit.pos.z + offset.z }
}

/// Squared distance between two points in raw fixed-point bits, exact and overflow-free.
pub(crate) fn distance_sq(a: Vec3, b: Vec3) -> u128 {
    [(a.x, b.x), (a.y, b.y), (a.z, b.z)].into_iter()
        .map(|(p, q)| { let d = p.to_bits().abs_diff(q.to_bits()) as u128; d * d })
        .fold(0u128, u128::saturating_add)
}
