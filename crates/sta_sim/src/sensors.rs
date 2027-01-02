//! Sensors and per-player visibility (SIM-12), behind
//! `WorldView::visible_to` (S3).
//!
//! Visibility is a pure function of the entities, the content (for sensor
//! ranges) and the seats, recomputed at the end of every tick. Nothing here is
//! stored in `Sim`, so it is not in the digest and snapshots need no change.
//!
//! Rules:
//!
//! - A player sees every entity of its own team (allies share vision), but one with `clearsFog = 0`
//!   (Fleet Operations hooks) only while another scanner of the team covers it ([`Seer::shown_to_owner`]).
//! - Armada II family: a seat that has just taken a starbase by fighting boarders sees what the
//!   station's old owner sees, one way, for a few seconds ([`Specials::capture_views`]).
//! - A player also sees every other entity that is within the sensor range of
//!   any non-projectile entity of its team, measured in the XZ plane. Exactly
//!   at the range is not seen (the grid's overlap test is strict).
//! - Armada II family: an object that is large for its map is seen as soon as any part of the circle of its class
//!   radius is, not only its middle ([`edge_limit`]). A cloaked one goes by its middle, as every small one does.
//! - A spot on the ground is in sight of a seat by the same rule: strictly inside one of the
//!   discs its own and its allies' sensors and scanners cover ([`SightDisc::covers`]). The
//!   sim asks it of an aim point ([`Memo::covers`]); the view carries the discs
//!   ([`SightMap`], `WorldView::sight`) so the client's fog and its last-seen copies ask
//!   the same question of the same discs instead of a grid of its own (#2484). The original
//!   decides both with one grid of cells; STA64's one rule is this point test.
//! - A live probe torpedo's scanner sees for its owner as a craft's sensors do
//!   ([`crate::specials::probe`]).
//! - Cloaked entities require a researched Armada I tachyon detector, a Roots probe that detects
//!   cloaks, or shared allied sight. A Fleet Operations cloak detector (`cloakdetector`) marks its target for a
//!   while: its team's own sensors then see it cloaked too (read from the hooks, static).
//! - An object with `clearsFog = 0` (Fleet Operations hooks) sees nothing, but uncovers explored ground
//!   ([`SightMap::explored`]).
//! - A station under construction sees and explores nothing: until it is finished the originals keep a
//!   placeholder object in its place, which has no scanner (read from the executables, static). Its owner
//!   sees it.
//! - An effect object sees nothing in Roots, and explores nothing ([`effect_object_is_blind`]).
//! - Neutral entities (owner not seated) see nothing and are seen like any
//!   other non-allied entity.
//!
//! Sensor range is `UnitDef::sensor` (zero means blind). Entities not made
//! from content (the legacy `Sim::spawn`), or whose definition is gone, use
//! [`DEFAULT_SENSOR`].

use serde::{Deserialize, Serialize};
use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId, Tick, Vec3};

use crate::combat::damage::Subsystems;
use crate::combat::rules::large_objects_are_seen_by_their_edge;
use crate::command::Subsystem;
use crate::relations::Diplomacy;
use crate::specials::Specials;
use crate::spatial::{Body, Grid};
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind};

/// Sensor range, in world units, of entities with no definition.
pub const DEFAULT_SENSOR: i32 = 800;

/// Grid cells are 2^9 = 512 units wide, about half a typical sensor range.
const CELL_LOG2: u32 = 9;

/// The class radius above which an object is seen by its edge on a map of these bounds: two cells of the original's
/// sight grid, which has 128 along the map's longer side (read from the executable, static). The original asks one
/// corner of each cell within the radius; STA64 has no grid of cells for sight and asks the circle itself, so an
/// object can be seen up to about a cell earlier or later.
pub(crate) fn edge_limit((lo, hi): (Vec3, Vec3)) -> Fixed {
    (hi.x - lo.x).max(hi.z - lo.z) / Fixed::from_int(64)
}

/// How far from its middle an object of this class is seen on a map of these bounds: its class radius (`shieldPad`
/// included) when that is above [`edge_limit`], in a game that has the rule; else none, and its middle decides.
pub fn edge_radius(db: &ContentDb, def: &sta_content::UnitDef, bounds: (Vec3, Vec3)) -> Option<Fixed> {
    Some(def.class_radius()).filter(|&r| large_objects_are_seen_by_their_edge(db.profile()) && r > edge_limit(bounds))
}

/// Sensor range of `e`: none for a projectile or a station under construction.
pub fn range(e: &Entity, content: Option<&ContentDb>) -> Fixed {
    if e.kind == EntityKind::Projectile || e.is_unfinished() {
        return Fixed::ZERO;
    }
    match content.and_then(|c| c.unit(e.def)) {
        Some(def) => def.sensor,
        None => Fixed::from_int(DEFAULT_SENSOR),
    }
}

/// Whether `def` is an effect object (`u_ball_obj`) of Roots: it gives no sight, live or explored, whatever its
/// `rangeScan` and `clearsFog` say (measured on Roots). The other games were not measured.
fn effect_object_is_blind(db: &ContentDb, def: &sta_content::UnitDef) -> bool {
    db.profile() == sta_content::Profile::Fo4 && def.class.0 == sta_content::lifecycle::U_BALL_CLASS
}

/// Stock craft fall back to `damagedScan` when their sensors fail. Armada II
/// also uses it during timed disables such as the Positronic Jammer. A station under construction has none.
pub(crate) fn range_override(
    e: &Entity,
    content: Option<&ContentDb>,
    subsystems: &Subsystems,
    specials: &Specials,
    tick: Tick,
) -> Option<Fixed> {
    if e.is_unfinished() {
        return Some(Fixed::ZERO);
    }
    let held = specials.a2_held(e.id, Subsystem::Sensors, tick);
    let Some(def) = content.filter(|db| db.profile().is_original_game()).and_then(|db| db.unit(e.def)) else {
        return held.then_some(Fixed::ZERO);
    };
    let n = crate::combat::damage::system(Subsystem::Sensors);
    let hp = def.system_hit_points[n];
    let failed = subsystems.get(e.id).is_some_and(|row| {
        row.off & (1 << n) != 0 || hp > Fixed::ZERO && row.damage[n] >= hp.to_bits()
    });
    (held || failed).then_some(def.stats.damaged_scan.unwrap_or(Fixed::ZERO))
}

/// What each seat sees: `(player, entity ids ascending)`, ascending player.
pub type Sight = Vec<(PlayerId, Vec<EntityId>)>;

/// One sensor pass, per seat.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Passes {
    /// What each seat sees, its confirmed allies' sight included.
    pub shared: Sight,
    /// Each seat's own scan: its entities, their sensors and the ones it borrows through an
    /// intel effect. No ally's sight.
    pub own: Sight,
}

/// A disc of ground a seat sees through, in the XZ plane: one entity's sensor range or one probe
/// scanner's, at its centre on this tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SightDisc {
    pub x: Fixed,
    pub z: Fixed,
    pub range: Fixed,
}

impl SightDisc {
    /// Whether the ground point `(x, z)` is in sight of this disc: strictly inside its range in
    /// the XZ plane, in the arithmetic of the sensor pass's own test (`spatial::overlaps` of a
    /// point body against the seer's disc), so an entity is seen exactly when its position is
    /// covered. A point at least the range away along one axis is out before squaring: the
    /// squares of map-wide distances leave the fixed-point range, and such a point is out by the
    /// squares too.
    pub fn covers(self, x: Fixed, z: Fixed) -> bool {
        let (dx, dz) = (x - self.x, z - self.z);
        dx.abs() < self.range && dz.abs() < self.range && dx * dx + dz * dz < self.range * self.range
    }

    /// Whether any part of the circle of `radius` around `(x, z)` is in sight of this disc: how a large object is
    /// seen ([`edge_radius`]). With no radius, [`Self::covers`].
    pub fn reaches(self, x: Fixed, z: Fixed, radius: Fixed) -> bool {
        SightDisc { range: self.range + radius, ..self }.covers(x, z)
    }
}

/// Where each seat sees the ground, as the sensor pass sees it (#2484): each seat's own discs
/// and whose discs it shares. Derived from the pass's [`Inputs`]; no state, not in the digest.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SightMap {
    /// Each seat's own scan, in seat order: the sensors of its entities and of the entities it
    /// borrows through an intel effect (ascending id), then its probes' scanners. Only discs
    /// with a range.
    pub own: Vec<(PlayerId, Vec<SightDisc>)>,
    /// Each seat, in seat order, with the seats whose own scan it shares: itself, its
    /// confirmed allies and the old owner of a starbase it has just taken by boarding
    /// ([`Specials::capture_views`]), in seat order.
    pub shares: Vec<(PlayerId, Vec<PlayerId>)>,
    /// Each seat's discs that uncover explored ground only, in seat order: its entities with `clearsFog = 0`.
    #[serde(default)]
    pub explored: Vec<(PlayerId, Vec<SightDisc>)>,
}

impl SightMap {
    fn read(inputs: &Inputs) -> SightMap {
        let n = inputs.players.len();
        SightMap {
            own: inputs.players.iter().enumerate().map(|(q, &player)| (player, inputs.own_discs(q).collect())).collect(),
            explored: inputs.players.iter().enumerate().map(|(q, &player)| (player, inputs.explored_discs(q).collect())).collect(),
            shares: inputs.players.iter().enumerate()
                .map(|(p, &player)| (player, inputs.players.iter().enumerate().filter(|&(q, _)| inputs.allies[p * n + q]).map(|(_, &q)| q).collect()))
                .collect(),
        }
    }

    /// The discs that uncover explored ground for `player` without showing it live (its own and its allies').
    pub fn exploring_discs(&self, player: PlayerId) -> impl Iterator<Item = SightDisc> + '_ {
        let shared = self.shares.iter().find(|(p, _)| *p == player).map_or(&[][..], |(_, seats)| seats.as_slice());
        self.explored.iter().filter(move |(seat, _)| shared.contains(seat)).flat_map(|(_, discs)| discs.iter().copied())
    }

    /// Every disc `player` sees the ground through (its own and its allies'); none for a player
    /// without a seat.
    pub fn discs(&self, player: PlayerId) -> impl Iterator<Item = SightDisc> + '_ {
        let shared = self.shares.iter().find(|row| row.0 == player).map_or(&[][..], |row| &row.1[..]);
        shared.iter().flat_map(move |&q| self.own.iter().filter(move |row| row.0 == q).flat_map(|row| row.1.iter().copied()))
    }

    /// Whether any part of the circle of `radius` around `(x, z)` is in `player`'s sight ([`SightDisc::reaches`]).
    pub fn reaches(&self, player: PlayerId, x: Fixed, z: Fixed, radius: Fixed) -> bool {
        self.discs(player).any(|disc| disc.reaches(x, z, radius))
    }

    /// Whether the ground point `(x, z)` is in `player`'s sight: the one rule ([`SightDisc::covers`]).
    pub fn covers(&self, player: PlayerId, x: Fixed, z: Fixed) -> bool {
        self.discs(player).any(|disc| disc.covers(x, z))
    }
}

/// One entity as the sensor pass reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seer {
    id: EntityId,
    owner: PlayerId,
    pos: Vec3,
    /// Hidden from sensors without a detector: the cloaked flag. (An allied cloak aura hides
    /// nothing: it lets craft already cloaked fire; `Specials::cloak_enhanced`.)
    cloaked: bool,
    /// How far it sees this tick: its definition's range, or the [`range_override`] of a
    /// failed or jammed sensor system, times its owner's upgrades; zero for a projectile or a
    /// blind definition.
    range: Fixed,
    /// How far it uncovers explored ground without seeing it live (`clearsFog = 0`); zero for one that sees,
    /// whose sight explores as well. No rule of the sim asks it.
    explores: Fixed,
    /// Its owner sees it wherever it is. Off for `clearsFog = 0` under the three Fleet Operations hooks, which leave
    /// the owner's own bit out of the object's sight mask (read from the hooks, static): then it takes another
    /// scanner of the owner or an ally, as for a stranger's object.
    shown_to_owner: bool,
    /// How far from its middle it is seen: the class radius of a large object ([`edge_limit`]), else zero.
    edge: Fixed,
    /// It sees cloaked entities (only asked of an entity that sees at all).
    detector: bool,
}

/// Everything the sensor pass reads, and nothing else: [`sight`] computes from this value alone,
/// so two passes with equal inputs give equal results. That is what makes [`Memo`] exact: it
/// needs no claim about which systems ran between two passes.
///
/// Read from the world to build it ([`Inputs::read`]): per entity its id, owner, position, the
/// cloaked flag, its definition's sensor range (or
/// the default without one), the [`range_override`] of its sensor system (failed, switched off
/// or held on this tick), its owner's sensor upgrades, its class radius against the map's size, and for one that sees at all the
/// detector test (hull, construction state, its weapons' definitions and research). Of the
/// running marks of cloak detectors: the craft and the team. Of the seats: their order, who is a confirmed ally of whom (teams and mission relations), whose sight
/// each seat shares through a running starbase capture view, and the entities whose sight each
/// seat borrows through a stock intel effect on this tick.
/// Nothing else is read: not the fog a client draws, no nebula, no mission switch, no dying or
/// hidden state (the callers filter those from the result themselves).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Inputs {
    /// Ascending id, as [`Entities`] iterates.
    seers: Vec<Seer>,
    players: Vec<PlayerId>,
    /// `allies[p * players.len() + q]`: seat `p` shares the sight of seat `q` (a confirmed ally, or
    /// the old owner of a starbase `p` has just taken by boarding, one way).
    allies: Vec<bool>,
    /// `intel[p]`: the ids, ascending, of the entities whose sensors seat `p` uses as its own
    /// through a stock intel effect (on one target, or on the target's whole fleet).
    intel: Vec<Vec<EntityId>>,
    /// The entities cloak detectors have marked and the teams that did ([`Specials::fleet_cloak_reveals`]), ascending.
    /// Only the marking team's own sensors see through the cloak.
    revealed: Vec<(EntityId, PlayerId)>,
    /// The live probe torpedoes' scanners, in launch order ([`crate::specials::probe`]): each sees for
    /// its owner as a craft's sensors do.
    eyes: Vec<crate::specials::probe::Eye>,
}

impl Inputs {
    fn read(units: &Entities, content: Option<&ContentDb>, dip: Diplomacy<'_>, specials: &Specials, subsystems: &Subsystems, tick: Tick, bounds: Option<(Vec3, Vec3)>) -> Inputs {
        let upgrades = content.map(|db| crate::ship_upgrades::ShipUpgrades::collect(db, units));
        let mut revealed: Vec<_> = specials.fleet_cloak_reveals(tick).collect();
        revealed.sort_unstable();
        revealed.dedup();
        let seers = units
            .iter()
            .map(|e| {
                let base = range_override(e, content, subsystems, specials, tick).unwrap_or_else(|| range(e, content));
                let base = base * upgrades.as_ref().map_or(Fixed::ONE, |u| u.sensor_multiplier(e.owner));
                let def = content.filter(|db| db.profile().has_fo_hook()).and_then(|db| Some((db, db.unit(e.def)?)));
                // With `clearsFog = 0` the live scan passes the object over; the one that uncovers explored ground
                // has no such test (read from the hooks and the executables, static).
                let (range, explores) = match def {
                    Some((db, def)) if effect_object_is_blind(db, def) => (Fixed::ZERO, Fixed::ZERO),
                    Some((_, def)) if !def.clears_fog => (Fixed::ZERO, base),
                    _ => (base, Fixed::ZERO),
                };
                let shown_to_owner = def.is_none_or(|(_, def)| def.clears_fog);
                let detector = range > Fixed::ZERO && content.is_some_and(|db| crate::specials::Specials::a1_detector(db, units, dip, e));
                let cloaked = e.flags.contains(UnitFlags::CLOAKED);
                // A cloaked one goes by its middle, also while something reveals it.
                let edge = if e.flags.contains(UnitFlags::CLOAKED) { None } else { content.zip(bounds).and_then(|(db, bounds)| edge_radius(db, db.unit(e.def)?, bounds)) };
                Seer { id: e.id, owner: e.owner, pos: e.pos, cloaked, range, explores, shown_to_owner, edge: edge.unwrap_or(Fixed::ZERO), detector }
            })
            .collect();
        let players: Vec<PlayerId> = dip.players.iter().map(|&(p, _)| p).collect();
        let mut allies: Vec<bool> = players.iter().flat_map(|&p| players.iter().map(move |&q| dip.confirmed_ally(p, q))).collect();
        // A starbase taken by fighting boarders: the capturing seat shares the old owner's own
        // scan for a while, one way only (`Specials::capture_views`).
        let n = players.len();
        for (team, from) in specials.capture_views(units, tick) {
            if let (Some(p), Some(q)) = (players.iter().position(|&x| x == team), players.iter().position(|&x| x == from)) {
                allies[p * n + q] = true;
            }
        }
        let intel = players
            .iter()
            .map(|&owner| {
                let mut ids = Vec::new();
                for (target, fleet) in specials.intel(owner, tick) {
                    if let Some(target) = units.get(target) {
                        if fleet {
                            ids.extend(units.iter().filter(|e| e.owner == target.owner).map(|e| e.id));
                        } else {
                            ids.push(target.id);
                        }
                    }
                }
                ids.sort_unstable();
                ids.dedup();
                ids
            })
            .collect();
        Inputs { seers, players, allies, intel, revealed, eyes: specials.probe_eyes(content) }
    }

    /// The discs of seat `q` that explore without clearing ([`SightMap::explored`]).
    fn explored_discs(&self, q: usize) -> impl Iterator<Item = SightDisc> + '_ {
        let owner = self.players[q];
        self.seers.iter().filter(move |e| e.owner == owner && e.explores > Fixed::ZERO)
            .map(|e| SightDisc { x: e.pos.x, z: e.pos.z, range: e.explores })
    }

    /// The discs of seat `q`'s own scan ([`SightMap::own`]): what the pass stamps for it.
    fn own_discs(&self, q: usize) -> impl Iterator<Item = SightDisc> + '_ {
        let owner = self.players[q];
        let borrowed = &self.intel[q];
        let seers = self.seers.iter()
            .filter(move |e| e.range > Fixed::ZERO && (e.owner == owner || borrowed.binary_search(&e.id).is_ok()))
            .map(|e| SightDisc { x: e.pos.x, z: e.pos.z, range: e.range });
        let eyes = self.eyes.iter()
            .filter(move |eye| eye.owner == owner && eye.range > Fixed::ZERO)
            .map(|eye| SightDisc { x: eye.pos.x, z: eye.pos.z, range: eye.range });
        seers.chain(eyes)
    }

    /// Whether `owner`'s sight (its own and its confirmed allies' discs) covers the ground point
    /// `(x, z)`: [`SightMap::covers`] on these inputs, without building the map.
    fn covers(&self, owner: PlayerId, x: Fixed, z: Fixed) -> bool {
        let Some(p) = self.players.iter().position(|&q| q == owner) else { return false };
        let n = self.players.len();
        (0..n).any(|q| self.allies[p * n + q] && self.own_discs(q).any(|disc| disc.covers(x, z)))
    }
}

/// The sensor pass on its inputs alone.
fn sight(inputs: &Inputs) -> Passes {
    let bodies: Vec<Body> = inputs.seers.iter().map(|e| Body { id: e.id, pos: e.pos, radius: Fixed::ZERO, movable: false }).collect();
    let grid = Grid::build(&bodies, CELL_LOG2);
    // The few large objects are asked one by one: with their radii in the grid every search would widen by the largest.
    let large: Vec<usize> = inputs.seers.iter().enumerate().filter(|(_, e)| e.edge > Fixed::ZERO).map(|(i, _)| i).collect();
    let in_reach = |pos: Vec3, range: Fixed| {
        let disc = SightDisc { x: pos.x, z: pos.z, range };
        let edges = large.iter().copied().filter(move |&j| disc.reaches(inputs.seers[j].pos.x, inputs.seers[j].pos.z, inputs.seers[j].edge));
        grid.overlapping_indices(pos, range).chain(edges)
    };

    // What each seat's own units, and the units it borrows the sight of, and their sensors
    // cover. The grid's bodies and the seers both ascend by id, so a grid index is a seer
    // index: mark by position, without collecting the duplicates of overlapping sensors.
    let own: Vec<Vec<bool>> = inputs
        .players
        .iter()
        .zip(&inputs.intel)
        .map(|(&owner, borrowed)| {
            let mut seen = vec![false; inputs.seers.len()];
            let plain = |j: usize| !inputs.seers[j].cloaked || inputs.revealed.binary_search(&(inputs.seers[j].id, owner)).is_ok();
            for (i, e) in inputs.seers.iter().enumerate().filter(|(_, e)| e.owner == owner || borrowed.binary_search(&e.id).is_ok()) {
                seen[i] |= e.shown_to_owner;
                if e.range > Fixed::ZERO {
                    for j in in_reach(e.pos, e.range) {
                        seen[j] |= e.detector || plain(j);
                    }
                }
            }
            for eye in inputs.eyes.iter().filter(|eye| eye.owner == owner && eye.range > Fixed::ZERO) {
                for j in in_reach(eye.pos, eye.range) {
                    seen[j] |= eye.sees_cloaked || plain(j);
                }
            }
            seen
        })
        .collect();

    let n = inputs.players.len();
    let mut visible = vec![false; inputs.seers.len()];
    let listed = |seen: &[bool]| -> Vec<EntityId> { inputs.seers.iter().zip(seen).filter_map(|(e, &seen)| seen.then_some(e.id)).collect() };
    let shared = inputs
        .players
        .iter()
        .enumerate()
        .map(|(p, &player)| {
            visible.fill(false);
            for (q, seen) in own.iter().enumerate() {
                if inputs.allies[p * n + q] {
                    for (out, &one) in visible.iter_mut().zip(seen) {
                        *out |= one;
                    }
                }
            }
            (player, listed(&visible))
        })
        .collect();
    let own = inputs.players.iter().zip(&own).map(|(&player, seen)| (player, listed(seen))).collect();
    Passes { shared, own }
}

/// What each seat sees ([`Passes`]). Seats with no mission override share sight with their
/// team; a mission relation shares it only between mutual allies (SIM-63, read from the
/// executable: confirmed Ally).
pub fn compute(
    units: &Entities,
    content: Option<&ContentDb>,
    dip: Diplomacy<'_>,
    specials: &Specials,
    subsystems: &Subsystems,
    tick: Tick,
    bounds: Option<(Vec3, Vec3)>,
) -> Passes {
    // No seats (bench, legacy): nothing to compute.
    if dip.players.is_empty() {
        return Passes::default();
    }
    sight(&Inputs::read(units, content, dip, specials, subsystems, tick, bounds))
}

/// [`compute`] and the [`SightMap`] of the same pass.
pub(crate) fn compute_with_map(
    units: &Entities,
    content: Option<&ContentDb>,
    dip: Diplomacy<'_>,
    specials: &Specials,
    subsystems: &Subsystems,
    tick: Tick,
    bounds: Option<(Vec3, Vec3)>,
) -> (Passes, SightMap) {
    if dip.players.is_empty() {
        return (Passes::default(), SightMap::default());
    }
    let inputs = Inputs::read(units, content, dip, specials, subsystems, tick, bounds);
    (sight(&inputs), SightMap::read(&inputs))
}

/// The last sensor pass with the inputs it read (#1017). The sim asks for the same sight up to
/// five times a tick (the scripted orders, the idle assist, the attack approach, the weapons
/// step, the view); where the inputs of a pass equal the stored ones, value for value, the
/// stored result is that pass's result.
///
/// Never wrong, at worst unused: it holds no claim about the world, only a value and the value
/// it was computed from. A sim rebuilt from a snapshot starts with an empty memo; a cloned sim
/// carries a memo that is as true for the clone as for the original. It is outside the digest
/// and the snapshot. Its size is that of one pass: an [`Inputs`] row per entity and the ids
/// each seat sees.
#[derive(Debug, Clone, Default)]
pub(crate) struct Memo {
    last: Option<(Inputs, Passes)>,
    /// Passes answered from the memo and passes computed, for the tests.
    #[cfg(test)]
    pub(crate) counts: (u64, u64),
    /// Never answer from the memo: the tests' run to compare a memoised one with.
    #[cfg(test)]
    pub(crate) off: bool,
}

impl Memo {
    /// Whether a team's allied sensor coverage includes a ground position: the one rule for a
    /// spot ([`SightDisc::covers`]) on the last pass's inputs.
    pub(crate) fn covers(&self, owner: PlayerId, point: Vec3) -> bool {
        self.last.as_ref().is_some_and(|(inputs, _)| inputs.covers(owner, point.x, point.z))
    }

    /// The discs of the last pass ([`SightMap`]); empty before the first.
    pub(crate) fn sight_map(&self) -> SightMap {
        self.last.as_ref().map_or_else(SightMap::default, |(inputs, _)| SightMap::read(inputs))
    }
}

/// [`compute`], answered from `memo` where the inputs are the ones of its last pass.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_memo(
    memo: &mut Memo,
    units: &Entities,
    content: Option<&ContentDb>,
    dip: Diplomacy<'_>,
    specials: &Specials,
    subsystems: &Subsystems,
    tick: Tick,
    bounds: Option<(Vec3, Vec3)>,
) -> Passes {
    let inputs = Inputs::read(units, content, dip, specials, subsystems, tick, bounds);
    #[cfg(test)]
    if memo.off {
        memo.counts.1 += 1;
        let seen = sight(&inputs);
        memo.last = Some((inputs, seen.clone()));
        return seen;
    }
    if let Some((had, seen)) = &memo.last
        && *had == inputs
    {
        // In test builds every answer from the memo is checked against a fresh pass, so every
        // test that steps a sim guards the memo.
        #[cfg(test)]
        {
            assert_eq!(*seen, sight(&inputs), "the sensor memo answered differently from a fresh pass");
            memo.counts.0 += 1;
        }
        return seen.clone();
    }
    let seen = sight(&inputs);
    memo.last = Some((inputs, seen.clone()));
    #[cfg(test)]
    {
        memo.counts.1 += 1;
    }
    seen
}

#[cfg(test)]
mod edge_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use sta_core::TeamId;
    use crate::WorldSource;
    use crate::command::{Command, CommandKind, Order};
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use crate::{Sim, WorldView};
    use std::sync::Arc;

    fn at(x: i32, z: i32) -> Vec3 {
        Vec3 {
            x: Fixed::from_int(x),
            y: Fixed::ZERO,
            z: Fixed::from_int(z),
        }
    }

    fn seat(id: u8, team: u8) -> PlayerSetup {
        PlayerSetup {
            id: PlayerId(id),
            team: TeamId(team),
            race: "fx".into(),
            control: Control::Idle,
        }
    }

    /// Players 0 and 1 are allies (team 0), player 2 is the enemy (team 1).
    /// The map's own objects are far from the test area.
    fn sim() -> Sim {
        let setup = GameSetup {
            seed: 3,
            map: Arc::new(sta_content::fake::two_bases()),
            content: Arc::new(sta_content::fake::db()),
            players: vec![seat(0, 0), seat(1, 0), seat(2, 1)],
            options: GameOptions::default(),
        };
        Sim::from_setup(&setup)
    }

    #[test]
    fn a_seats_own_scan_leaves_out_what_only_an_ally_sees() {
        let mut sim = sim();
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let mut spawn = |player: u8, x: i32| sim.spawn_def(db.key("fx_frigate").unwrap(), PlayerId(player), at(x, 8000), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let (mine, allys) = (spawn(0, 0), spawn(1, 5000));
        let out = sim.step(&[]);
        let holds = |units: Vec<&crate::view::UnitView>, id| units.iter().any(|u| u.id == id);
        assert!(holds(out.view.visible_to(PlayerId(0)), allys), "allies share sight");
        assert!(holds(out.view.scanned_by(PlayerId(0)), mine), "own units");
        assert!(!holds(out.view.scanned_by(PlayerId(0)), allys), "not by the ally's sight");
        assert!(holds(out.view.scanned_by(PlayerId(1)), allys));
    }

    /// The memo against a run that never uses it, tick for tick, through everything that
    /// changes what the sensor pass reads: craft that move, craft destroyed by fire inside a
    /// step (between the weapons step and the view), craft killed and spawned by a command
    /// (between the view and the next step), a craft that cloaks and uncloaks, and a snapshot
    /// loaded in the middle. Every answer from the memo is also checked against a fresh pass by
    /// `compute_memo` itself in test builds.
    #[test]
    fn the_memo_changes_nothing_through_moves_deaths_spawns_cloaks_and_a_snapshot_load() {
        use crate::command::Edit;
        let mut memoised = sim();
        let db = Arc::clone(memoised.content.as_ref().unwrap());
        let spawn = |seq: u32, odf: &str, player: u8, pos: Vec3| Command {
            player: PlayerId::BENCH,
            seq,
            kind: CommandKind::Edit(Edit::Spawn { odf: db.key(odf).unwrap(), player: PlayerId(player), pos, heading: (Fixed::ZERO, Fixed::ONE) }),
        };
        let mut first = Vec::new();
        for i in 0..6 {
            first.push(spawn(i, "fx_cruiser", 0, at(-600 + 60 * i as i32, 8000)));
            first.push(spawn(10 + i, "fx_frigate", 2, at(-600 + 60 * i as i32, 8500)));
        }
        first.push(spawn(30, "fx_frigate", 1, at(3000, 9000)));
        memoised.step(&first);
        let ids = |sim: &Sim, p: u8| -> Vec<EntityId> { sim.view().units.iter().filter(|u| u.owner == PlayerId(p)).map(|u| u.id).collect() };
        let (ours, theirs, ally) = (ids(&memoised, 0), ids(&memoised, 2), ids(&memoised, 1)[0]);
        assert_eq!((ours.len(), theirs.len()), (6, 6));
        let mut plain = memoised.clone();
        plain.nav.sight = Memo { off: true, ..Memo::default() };

        let order = |player: u8, o: Order| Command { player: PlayerId(player), seq: 0, kind: CommandKind::Order(o) };
        let bench = |e: Edit| Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(e) };
        let mut loaded = false;
        for t in 0..500u32 {
            let cmds = match t {
                // both sides attack; the ally flies across
                0 => vec![
                    order(0, Order::Attack { units: ours.clone(), target: theirs[0] }),
                    order(2, Order::Attack { units: theirs.clone(), target: ours[0] }),
                    order(1, Order::Move { units: vec![ally], to: at(-600, 8200), queue: false, mode: None }),
                ],
                // the enemy is left with little hull: fire destroys it inside later steps
                20 => theirs.iter().map(|id| bench(Edit::Damage(*id, Fixed::from_int(100_000)))).collect(),
                // a command kills one craft and spawns another between two steps
                150 => vec![bench(Edit::Kill(ours[5])), spawn(40, "fx_cruiser", 2, at(0, 8600))],
                _ => Vec::new(),
            };
            // a craft cloaks, and later uncloaks, between two steps
            if t == 80 || t == 260 {
                for sim in [&mut memoised, &mut plain] {
                    let u = sim.units.get_mut(ally).unwrap();
                    if t == 80 { u.flags.0 |= UnitFlags::CLOAKED.0 } else { u.flags.0 &= !UnitFlags::CLOAKED.0 }
                }
            }
            // a snapshot loaded mid-game: the rebuilt sim starts with an empty memo
            if t == 300 {
                memoised = Sim::from_snapshot(&memoised.snapshot(), Some(Arc::clone(&db))).unwrap();
                assert!(memoised.nav.sight.last.is_none() && memoised.nav.sight.counts == (0, 0));
                loaded = true;
            }
            let (a, b) = (memoised.step(&cmds), plain.step(&cmds));
            assert_eq!(a.view, b.view, "tick {t}: the same view, sight included");
            assert_eq!(memoised.digest(), plain.digest(), "tick {t}");
        }
        assert!(loaded);
        // the scene did what it is for: craft died by fire and by command, and both paths ran
        let left = ids(&memoised, 2).len();
        assert!(left < 7, "enemy craft were destroyed ({left} left of 7)");
        assert!(!ids(&memoised, 0).contains(&ours[5]));
        let (hits, misses) = memoised.nav.sight.counts;
        assert!(hits > 100 && misses > 100, "answered {hits} from the memo, computed {misses}");
        assert_eq!(plain.nav.sight.counts.0, 0, "the comparison run never used its memo");
    }

    /// `clearsFog = 0` on any class: the craft's sensors clear nothing, for its owner or an ally who shares its sight,
    /// but uncover explored ground for both; a craft without the key sees. Loading a save changes nothing. Read from the hooks, static.
    #[test]
    fn an_object_without_clears_fog_reveals_nothing_under_every_fleet_operations_hook() {
        use sta_content::{ContentDb, MapDef, Profile, UnitDef};
        for profile in Profile::ALL {
            for class in ["fighter", "craft", "starbase"] {
                let scout = |name: &str, clears| {
                    let mut unit = UnitDef::new(name, class);
                    (unit.hull, unit.sensor, unit.clears_fog) = (Fixed::from_int(10), Fixed::from_int(100), clears);
                    unit
                };
                let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
                    .unit(scout("fx_blind", false)).unit(scout("fx_plain", true)).build().unwrap());
                let mut sim = Sim::from_setup(&GameSetup { seed: 3, content: Arc::clone(&db), map: Arc::new(MapDef::empty()),
                    players: vec![seat(0, 0), seat(1, 0), seat(2, 1)], options: GameOptions::default() });
                let mut spawn = |name: &str, owner, x| sim.spawn_def(db.key(name).unwrap(), PlayerId(owner), at(x, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
                spawn("fx_blind", 0, 0);
                let near_blind = spawn("fx_blind", 2, 50);
                spawn("fx_plain", 0, 5000);
                let near_plain = spawn("fx_blind", 2, 5050);
                sim.step(&[]);
                let loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
                for sim in [&sim, &loaded] {
                    let view = sim.view();
                    for viewer in [0, 1] {
                        let sees = |id| view.visible_to(PlayerId(viewer)).iter().any(|u| u.id == id);
                        assert_eq!(sees(near_blind), !profile.has_fo_hook(), "{profile:?} {class}: seat {viewer} beside the blind one");
                        let explores = view.sight.as_ref().unwrap().exploring_discs(PlayerId(viewer)).any(|d| d.covers(Fixed::from_int(50), Fixed::ZERO));
                        assert_eq!(explores, profile.has_fo_hook(), "{profile:?} {class}: seat {viewer} explores by the blind one");
                        assert!(sees(near_plain), "{profile:?} {class}: seat {viewer} beside the plain one");
                    }
                }
            }
        }
    }

    /// `clearsFog = 0` under the Fleet Operations hooks: the owner sees its own object, a craft or an effect object, only
    /// while another craft of its own or of an ally covers it. The other games show an owner all it has. Read from the
    /// hooks, static.
    #[test]
    fn an_object_without_clears_fog_is_seen_by_its_owner_only_through_another_scanner() {
        use sta_content::{ContentDb, MapDef, Profile, UnitDef};
        for profile in Profile::ALL {
            for class in ["craft", "u_ball_obj"] {
                let def = |name: &str, class: &str, clears| {
                    let mut unit = UnitDef::new(name, class);
                    (unit.hull, unit.sensor, unit.clears_fog) = (Fixed::from_int(10), Fixed::from_int(100), clears);
                    // Without a lifetime an effect object is gone on its first update.
                    unit.life = Some(1000);
                    unit
                };
                let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
                    .unit(def("fx_blind", class, false)).unit(def("fx_shown", class, true)).unit(def("fx_scout", "craft", true)).build().unwrap());
                let mut sim = Sim::from_setup(&GameSetup { seed: 3, content: Arc::clone(&db), map: Arc::new(MapDef::empty()),
                    players: vec![seat(0, 0), seat(1, 0), seat(2, 1)], options: GameOptions::default() });
                let mut spawn = |name: &str, owner, x| sim.spawn_def(db.key(name).unwrap(), PlayerId(owner), at(x, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
                let alone = spawn("fx_blind", 0, 0);
                let shown = spawn("fx_shown", 0, 1000);
                let by_own = spawn("fx_blind", 0, 3000);
                spawn("fx_scout", 0, 3050);
                let by_ally = spawn("fx_blind", 0, 5000);
                spawn("fx_scout", 1, 5050);
                let by_enemy = spawn("fx_blind", 0, 7000);
                spawn("fx_scout", 2, 7050);
                sim.step(&[]);
                let view = sim.view();
                let sees = |viewer, id| view.visible_to(PlayerId(viewer)).iter().any(|u| u.id == id);
                let hook = profile.has_fo_hook();
                for viewer in [0, 1] {
                    assert_eq!(sees(viewer, alone), !hook, "{profile:?} {class}: seat {viewer}, nobody near");
                    assert_eq!(sees(viewer, by_enemy), !hook, "{profile:?} {class}: seat {viewer}, an enemy near");
                    assert!(sees(viewer, shown), "{profile:?} {class}: seat {viewer}, the key at 1");
                    assert!(sees(viewer, by_own), "{profile:?} {class}: seat {viewer}, an own craft near");
                    assert!(sees(viewer, by_ally), "{profile:?} {class}: seat {viewer}, an ally's craft near");
                }
                assert!(sees(2, by_enemy), "{profile:?} {class}: the enemy beside it sees it");
            }
        }
    }

    /// Roots: an effect object with a sensor range gives no sight, with `clearsFog` on or off; a craft with the same
    /// range does (measured). In the other hook games `clearsFog` alone decides (read from the hooks, static).
    #[test]
    fn a_roots_effect_object_sees_nothing_whatever_clears_fog_says() {
        use sta_content::{ContentDb, MapDef, Profile, UnitDef};
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            for (class, clears) in [("u_ball_obj", true), ("u_ball_obj", false), ("craft", true)] {
                let mut def = UnitDef::new("fx_seer", class);
                (def.hull, def.sensor, def.clears_fog) = (Fixed::from_int(10), Fixed::from_int(100), clears);
                let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features()).unit(def).build().unwrap());
                let mut sim = Sim::from_setup(&GameSetup { seed: 3, content: Arc::clone(&db), map: Arc::new(MapDef::empty()),
                    players: vec![seat(0, 0)], options: GameOptions::default() });
                sim.spawn_def(db.key("fx_seer").unwrap(), PlayerId(0), at(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
                let inputs = Inputs::read(&sim.units, sim.content.as_deref(), sim.diplomacy(), &sim.specials, &sim.subsystems, sim.tick, sim.bounds);
                assert_eq!(inputs.seers.len(), 1);
                let sees = clears && (class == "craft" || profile != Profile::Fo4);
                assert_eq!(inputs.seers[0].range > Fixed::ZERO, sees, "{profile:?} {class} {clears}");
                let explores = !clears && profile != Profile::Fo4;
                assert_eq!(inputs.explored_discs(0).count(), usize::from(explores), "{profile:?} {class} {clears}: explores");
            }
        }
    }

    /// The inputs are everything the pass reads: two worlds that differ in something it does not
    /// read (a craft's hull, its target, its speed) have equal inputs, and each thing it does
    /// read makes them differ.
    #[test]
    fn the_inputs_hold_exactly_what_the_pass_reads() {
        let mut sim = sim();
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let a = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), at(0, 8000), (Fixed::ZERO, Fixed::ONE)).unwrap();
        sim.spawn_def(db.key("fx_frigate").unwrap(), PlayerId(2), at(300, 8000), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let read = |sim: &Sim| Inputs::read(&sim.units, sim.content.as_deref(), sim.diplomacy(), &sim.specials, &sim.subsystems, sim.tick, sim.bounds);
        let base = read(&sim);
        assert_eq!(sight(&base), compute(&sim.units, sim.content.as_deref(), sim.diplomacy(), &sim.specials, &sim.subsystems, sim.tick, sim.bounds));
        // not read: equal inputs
        let mut other = sim.clone();
        let u = other.units.get_mut(a).unwrap();
        u.target = Some(at(5, 5));
        u.speed = Fixed::ONE;
        u.hull[0] = u.hull[0] - Fixed::ONE;
        assert_eq!(read(&other), base);
        // read: each one alone changes the inputs
        let changed = |edit: &dyn Fn(&mut Sim)| {
            let mut other = sim.clone();
            edit(&mut other);
            read(&other) != base
        };
        assert!(changed(&|s| s.units.get_mut(a).unwrap().pos.x = Fixed::ONE), "a position");
        assert!(changed(&|s| s.units.get_mut(a).unwrap().owner = PlayerId(1)), "an owner");
        assert!(changed(&|s| s.units.get_mut(a).unwrap().flags.0 |= UnitFlags::CLOAKED.0), "the cloaked flag");
        assert!(changed(&|s| {
            s.units.remove(a);
        }), "an entity gone");
        assert!(changed(&|s| s.players[1].1 = TeamId(1)), "who is allied with whom");
        assert!(changed(&|s| s.specials.give_capture_view(a, a, PlayerId(0), PlayerId(2), s.clock + 10)), "a capture view");
        assert!(!changed(&|s| s.specials.give_capture_view(a, a, PlayerId(2), PlayerId(0), s.clock + 10)),
            "a capture view of a station its capturer no longer holds");
        assert!(changed(&|s| {
            s.players.pop();
        }), "the seats");
    }

    #[test]
    fn shared_sight_stays_sorted_with_gaps_in_entity_ids() {
        let db = sta_content::fake::db();
        let def = db.unit(db.key("fx_cruiser").unwrap()).unwrap();
        let mut units = Entities::new();
        let mut spawn = |player, x| {
            units.spawn(Entity::from_def(
                def, db.features(), PlayerId(player), at(x, 0), (Fixed::ZERO, Fixed::ONE),
            ))
        };
        let far = spawn(0, 5_000);
        let removed = spawn(2, 25);
        let enemy = spawn(2, 50);
        let ally = spawn(1, 0);
        units.remove(removed).unwrap();

        let seats = [(PlayerId(0), TeamId(0)), (PlayerId(1), TeamId(0)), (PlayerId(2), TeamId(1))];
        let seen = compute(&units, Some(&db), Diplomacy::plain(&seats), &Specials::default(), &Subsystems::default(), 0, None);
        assert_eq!(seen.shared, vec![
            (PlayerId(0), vec![far, enemy, ally]),
            (PlayerId(1), vec![far, enemy, ally]),
            (PlayerId(2), vec![enemy, ally]),
        ]);
    }

    fn sees(v: &WorldView, p: u8, id: EntityId) -> bool {
        v.visible_to(PlayerId(p)).iter().any(|u| u.id == id)
    }

    fn within(a: Vec3, b: Vec3, r: i32) -> bool {
        let (dx, dz) = (a.x - b.x, a.z - b.z);
        dx * dx + dz * dz < Fixed::from_int(r) * Fixed::from_int(r)
    }

    /// #2484: one rule for an entity and for a spot. Enemies on a ring just inside, at and just
    /// outside a cruiser's range (along the axes and off them): each is seen exactly when the view's
    /// sight discs cover its position, through the view of a step (the memo's pass) and of a
    /// fresh pass, and the sim's own spot test (`Memo::covers`, the aim of an artillery shot)
    /// answers as the view's discs do.
    #[test]
    fn a_spot_is_in_sight_exactly_when_an_entity_there_is_seen() {
        let mut sim = sim();
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let key = |n: &str| db.key(n).unwrap();
        let range = db.unit(key("fx_cruiser")).unwrap().sensor;
        let home = at(0, 8000);
        let seer = sim.spawn_def(key("fx_cruiser"), PlayerId(0), home, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let bit = Fixed::from_bits(1);
        let (three, four, five) = (Fixed::from_int(3), Fixed::from_int(4), Fixed::from_int(5));
        let mut spots = Vec::new();
        for r in [range - bit, range, range + bit] {
            spots.push((r, Fixed::ZERO));
            spots.push((Fixed::ZERO - r, Fixed::ZERO));
            spots.push((Fixed::ZERO, r));
            // Off the axes: (3, 4, 5) scaled to the radius, and one bit either side of it.
            let (dx, dz) = (r * three / five, r * four / five);
            for (ex, ez) in [(Fixed::ZERO, Fixed::ZERO), (bit, Fixed::ZERO), (Fixed::ZERO - bit, Fixed::ZERO), (Fixed::ZERO, bit)] {
                spots.push((dx + ex, dz + ez));
            }
        }
        let ids: Vec<EntityId> = spots.iter()
            .map(|&(dx, dz)| sim.spawn_def(key("fx_station"), PlayerId(2), Vec3 { x: home.x + dx, y: Fixed::ZERO, z: home.z + dz }, (Fixed::ZERO, Fixed::ONE)).unwrap())
            .collect();
        let fresh = sim.view();
        let stepped = sim.step(&[]).view;
        for view in [&fresh, &stepped] {
            let map = view.sight.as_ref().expect("the sim's view carries its sight discs");
            assert!(map.discs(PlayerId(0)).any(|d| d.x == home.x && d.z == home.z && d.range == range), "the seer's disc");
            let mut outcomes = (0, 0);
            for &id in &ids {
                let u = view.unit(id).unwrap();
                let seen = sees(view, 0, id);
                assert_eq!(seen, map.covers(PlayerId(0), u.pos.x, u.pos.z), "entity {id:?} at {:?}", u.pos);
                assert_eq!(seen, sees(view, 1, id), "an ally shares the discs");
                assert!(!map.covers(PlayerId(2), u.pos.x, u.pos.z) || sees(view, 2, id));
                if seen { outcomes.0 += 1 } else { outcomes.1 += 1 }
            }
            assert!(outcomes.0 > 0 && outcomes.1 > 0, "the ring straddles the edge: {outcomes:?}");
        }
        // The sim's spot test on the same pass agrees, point for point.
        let map = stepped.sight.as_ref().unwrap();
        for &(dx, dz) in &spots {
            let p = Vec3 { x: home.x + dx, y: Fixed::ZERO, z: home.z + dz };
            for player in [PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(7)] {
                assert_eq!(sim.nav.sight.covers(player, p), map.covers(player, p.x, p.z), "{player:?} at {dx:?}, {dz:?}");
            }
        }
        assert!(!map.covers(PlayerId(0), home.x + range, home.z), "exactly at the range is out, as for an entity");
        assert!(sim.view().unit(seer).is_some());
    }

    /// The visibility scenario: an enemy cruiser flies past a station, and
    /// the station's owner (and its ally) sees it exactly while it is inside
    /// the range.
    #[test]
    fn enemy_enters_and_leaves_sensor_range() {
        let mut sim = sim();
        let content = sim.content().unwrap().clone();
        let key = |n: &str| content.key(n).unwrap();
        // Far off the map's own objects.
        let home = at(90_000, 90_000);
        let station = sim
            .spawn_def(
                key("fx_station"),
                PlayerId(0),
                home,
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        let ally = sim
            .spawn_def(
                key("fx_miner"),
                PlayerId(1),
                at(90_000, 80_000),
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        let cruiser = sim
            .spawn_def(
                key("fx_cruiser"),
                PlayerId(2),
                at(88_000, 90_000),
                (Fixed::ONE, Fixed::ZERO),
            )
            .unwrap();
        assert_eq!(
            content.unit(key("fx_station")).unwrap().sensor,
            Fixed::from_int(1500)
        );
        assert_eq!(
            content.unit(key("fx_cruiser")).unwrap().sensor,
            Fixed::from_int(1000)
        );

        let go = Command {
            player: PlayerId(2),
            seq: 0,
            kind: CommandKind::Order(Order::Move {
                units: vec![cruiser],
                to: at(92_000, 90_000),
                queue: false,
                mode: None,
            }),
        };
        let mut cmds = vec![go];
        let (mut entered, mut left) = (None, None);
        let mut digest = 0xcbf2_9ce4_8422_2325u64;
        for _ in 0..60 * 120 {
            let v = sim.step(&cmds).view;
            cmds.clear();
            let p = v.unit(cruiser).unwrap().pos;
            let inside = within(p, home, 1500);
            assert_eq!(sees(&v, 0, cruiser), inside, "tick {}", v.tick);
            assert_eq!(
                sees(&v, 1, cruiser),
                inside,
                "ally shares vision, tick {}",
                v.tick
            );
            // The cruiser's own 1000 reaches the station only when closer.
            assert_eq!(sees(&v, 2, station), within(p, home, 1000));
            assert!(sees(&v, 2, cruiser));
            // Allies always see each other; the enemy never sees the far miner.
            assert!(sees(&v, 0, ally) && sees(&v, 1, station));
            assert!(!sees(&v, 2, ally));
            if inside && entered.is_none() {
                entered = Some(v.tick);
            }
            if !inside && entered.is_some() && left.is_none() {
                left = Some(v.tick);
            }
            for id in &v.visibility.iter().find(|x| x.0 == PlayerId(0)).unwrap().1 {
                digest = (digest ^ id.0 as u64 ^ (v.tick << 32)).wrapping_mul(0x100_0000_01b3);
            }
        }
        println!("entered {entered:?} left {left:?} digest {digest:#x}");
        assert_eq!((entered, left), EXPECTED_TICKS);
        assert_eq!(digest, EXPECTED_DIGEST);
    }

    #[test]
    fn cloaked_is_hidden_from_enemies_only() {
        let mut sim = sim();
        let content = sim.content().unwrap().clone();
        let key = |n: &str| content.key(n).unwrap();
        let a = sim
            .spawn_def(
                key("fx_cruiser"),
                PlayerId(0),
                at(90_000, 90_000),
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        let c = sim
            .spawn_def(
                key("fx_cruiser"),
                PlayerId(2),
                at(90_100, 90_000),
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        assert!(sees(&sim.view(), 0, c));
        let e = sim.units.get_mut(c).unwrap();
        e.flags = e.flags | UnitFlags::CLOAKED;
        let v = sim.view();
        assert!(!sees(&v, 0, c) && !sees(&v, 1, c));
        assert!(sees(&v, 2, c) && sees(&v, 2, a));
    }

    #[test]
    fn views_without_visibility_data_are_omniscient() {
        let v = WorldView {
            units: sim().view().units.clone(),
            ..Default::default()
        };
        assert_eq!(v.visible_to(PlayerId(9)).len(), v.units.len());
    }

    #[test]
    fn sensors_are_deterministic() {
        assert_eq!(sim().view().visibility, sim().view().visibility);
    }

    const EXPECTED_TICKS: (Option<u64>, Option<u64>) = (Some(122), Some(765));
    const EXPECTED_DIGEST: u64 = 0xeb35_965c_18a5_09b9;
}
