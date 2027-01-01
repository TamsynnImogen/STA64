//! How an Armada II family freighter picks its own resource node (#2028): after a Mine order
//! without a node, and again when its node is no longer worth mining.
//!
//! When (read from the executable, static; the same in every Fleet Operations engine):
//!
//! - A Mine order without a node clears the freighter's node and its dock. In stock Armada II and
//!   the Fleet Operations 3.x and Evolution engines its mining step then unloads any cargo first,
//!   when a station of its own takes that cargo, and only with an empty hold picks a node from
//!   where it stands. With no such station it keeps its load and picks a node at once. Roots'
//!   engine replaces that step: with its dock cleared it never looks for a station there and picks
//!   a node at once, whatever it carries; the full hold sends it home as usual.
//! - With no node to pick and no station to unload at, the freighter waits where it is, with any
//!   load, and looks again every update: its mining step falls to the idle routine, which leaves
//!   the Mine order as it is.
//! - The node is kept across unload trips. The freighter picks again, from wherever it is, only
//!   when the node it is headed for or working is no longer valid: it is gone, has none of the
//!   resource the freighter takes from it, has an orbital mining station, or holds no more of that
//!   resource than its `trickleAmount`. This applies to a node a Mine order named, too.
//! - A freighter that picks again with cargo aboard heads for the new node and goes home only
//!   when full. The hold holds one resource: a node that does not give the carried one switches
//!   the hold to the node's resource and the old cargo is lost. With no node to pick it does as
//!   after a Mine order without a node: the cargo goes home where a station takes it.
//!
//! What (read from the executable, static): nodes are taken in creation order (STA64: ascending
//! id), skipping those with an orbital mining station. Distance is the squared 3D distance from
//! the freighter. Ties keep the first node.
//!
//! - A freighter of a seat no computer player runs takes the nearest node its team has seen that
//!   holds something it carries. Stock Armada II tests the team's own seen bit; the Fleet
//!   Operations hooks also count a node that a higher-numbered team has seen.
//! - A computer player's freighter:
//!   - skips a node that already has `cfgFREIGHTERS_PER_MOON` freighters on it, of any team and
//!     not derelict (stock: a count; Fleet Operations: the summed `freighterSize`, its own
//!     included, may not exceed the value);
//!   - adds a squared-distance penalty when the most the node holds of anything the freighter
//!     carries is no more than its `trickleAmount`;
//!   - in stock Armada II adds `(threat x cfgRESOURCE_THREAT_PENALTY_COEFFICIENT)^2` when the
//!     threat of the node's cell on the team's threat map is above 1. The Fleet Operations hooks
//!     read one fixed cell of the map for every node instead (a hook bug), so the penalty there
//!     moves every node alike: STA64 adds none (interim, inferred from the hook code, not measured;
//!     through the fallback quirk below a nonzero corner threat would still let a later node win
//!     by that margin).
//!   - ranks nodes holding the team's top-priority resource first (stock Armada II: every node
//!     for one race the engine names), else falls back to the rest, whose running best is stored
//!     with the penalty twice and the trickle penalty added (the engine's own quirk, kept). The
//!     priority is the team's, computed at the pick from its stock and the build plan its
//!     computer player sends ([`super::ai_priority`]).
//! - A computer player's freighter drops its node when it docks to unload, and picks again from
//!   the station once empty (read from the executables, static).
//!
//! A computer player here is a seat whose AI-team flag is set: the engines ask that one flag of the
//! freighter's owner (read from the executable, static; the Fleet Operations hooks and Roots ask the
//! same). A mission's own computer sides count, and a mission script's switch of the flag decides
//! ([`crate::Sim::computer_seat`]).
//!
//! The threat map is computed here, on demand, from the sim's own state (every peer agrees on it):
//! it is the computer team's view of every craft and station on the map of a seat it does not
//! count as an ally (neutral owners included), as stock Armada II builds it. The engine also adds
//! a bonus from the computer player's build plan for planets; the plan is not lockstep state, so
//! planets are left out (interim).
//!
//! What a seat has seen: every resource node in its own sight at the end of a tick is remembered,
//! saved and hashed (`Economy::record_seen`). An ally's sight does not count: the engine sets the
//! bit of the seat whose sensors, or borrowed sensors, cover the node (read from the executable, static).
//! In a match without fog and shroud every seat has seen every node (`crate::match_switches`).

use std::collections::{BTreeMap, BTreeSet};

use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

use super::rules::{FreighterRules, FreighterWork, NodeSearch};
use super::{Economy, RESOURCES, cfg_of, node_resource};
use crate::relations::Diplomacy;
use crate::view::Relation;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind};

/// The squared-distance penalty of a node at or below its `trickleAmount` for a computer
/// player's freighter: 5000 units squared (the engine's constant, read from the executable, static).
const TRICKLE_PENALTY_RANGE: i64 = 5000;

/// `cfgFREIGHTERS_PER_MOON` when `RTS_CFG.h` does not set it (the engine's default, read from the
/// executable, static).
const DEFAULT_FREIGHTERS_PER_MOON: i64 = 3;

/// `cfgRESOURCE_THREAT_PENALTY_COEFFICIENT` when `RTS_CFG.h` does not set it (the engine's default,
/// read from the executable, static).
const DEFAULT_THREAT_PENALTY_COEFFICIENT: Fixed = Fixed::ONE;

/// `freighterSize` when a class does not set it (the Fleet Operations hooks' default, read from the
/// hooks, static).
const DEFAULT_FREIGHTER_SIZE: i64 = 1;

/// A craft's `attackPower` when its ODF and parents omit it: the craft root class value (read from
/// data).
const DEFAULT_ATTACK_POWER: f64 = 0.5;

/// Threat at or below this adds no penalty (read from the executable, static).
const PENALTY_THRESHOLD: Fixed = Fixed::ONE;

/// Only a cell above this threat spreads it; a spread value below it is written as zero (read from
/// the executable, static).
const RELAX_FLOOR: i32 = 25;

/// A diagonal neighbour feels the spread divided by this (the constant the engine passes for the
/// diagonals, read from the executable, static; the helper that applies it was not read, so the
/// division is STA64's reading, interim).
const DIAGONAL_FALLOFF: f64 = 1.41;

/// The race whose computer-player freighters rank every node in the preferred set (stock Armada II
/// only; a lookup name the engine compares exactly, read from the executable, static).
pub(super) const ALWAYS_PREFERRED_RACE: &str = "species8472";

/// What the pick reads besides the economy: the seats, the relations and the map.
#[derive(Clone, Copy)]
pub(crate) struct ChoiceWorld<'a> {
    /// The seats whose freighters choose as a computer player's ([`crate::Sim::computer_seats`]).
    pub computer_seats: &'a [PlayerId],
    pub diplomacy: Diplomacy<'a>,
    pub subsystems: &'a crate::combat::damage::Subsystems,
    /// The playable volume, `None` for a sim made without a map.
    pub bounds: Option<(Vec3, Vec3)>,
    /// The craft whose update is skipped this tick, ascending ([`crate::specials::Specials::update_skipped`]).
    pub paused: &'a [EntityId],
    /// The stations no freighter heads for ([`crate::Sim::stations_closed_to_freight`]).
    pub closed: &'a [EntityId],
    /// What stands still and stops craft ([`crate::Sim::obstacles`]).
    pub solids: &'a [crate::avoid::Obstacle],
}

/// Squared distances and penalties, in squared fixed-point bits (64 fractional bits).
type Score = u128;

fn squared(v: Fixed) -> Score {
    let b = u128::from(v.to_bits().unsigned_abs());
    b.saturating_mul(b)
}

fn dist_sq_3d(a: Vec3, b: Vec3) -> Score {
    squared(a.x - b.x).saturating_add(squared(a.y - b.y)).saturating_add(squared(a.z - b.z))
}

fn sat_mul(a: Fixed, b: Fixed) -> Fixed {
    let wide = (i128::from(a.to_bits()) * i128::from(b.to_bits())) >> 32;
    Fixed::from_bits(wide.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

pub(crate) fn sat_add(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(a.to_bits().saturating_add(b.to_bits()))
}

/// Whole units toward zero, as the engine's float-to-int conversion.
fn trunc(v: Fixed) -> i64 {
    let b = v.to_bits();
    if b >= 0 { b >> 32 } else { -((-b) >> 32) }
}

/// Whether a freighter of `owner` whose mining step finds no node is ordered to mine again, which
/// forgets its remembered station. The Armada II family engines' idle routine orders that for a
/// computer player's freighter, and Roots' does the same for a freighter of a marked class
/// (`stop_resumes_mining`) whose seat no computer player runs (read from the executables,
/// static). Every other freighter of the family waits and looks again on the order it has.
pub(crate) fn mines_again(db: &ContentDb, def: sta_core::ContentKey, owner: PlayerId, computer_seats: &[PlayerId]) -> bool {
    picks_in_step(db)
        && (computer_seats.contains(&owner)
            || FreighterRules::of(db.profile()).marked_freighters_resume_mining
                && db.unit(def).and_then(|d| d.latinum_freighter).is_some_and(|l| l.stop_resumes_mining))
}

/// Whether the profile runs a freighter's own node choice (the Armada II family). Armada I (not
/// measured) and Native keep STA64's earlier rule: the nearest node, chosen at the order.
pub(crate) fn picks_in_step(db: &ContentDb) -> bool {
    FreighterRules::of(db.profile()).work == FreighterWork::RunByFreighter
}

/// The resource nodes that have an orbital mining station: the planets an orbital station
/// belongs to (built or being built).
fn orbited_nodes(db: &ContentDb, units: &Entities) -> BTreeSet<EntityId> {
    let (planets, orbiters) = crate::production::orbit::from_entities(db, units);
    orbiters.iter().filter_map(|&at| crate::production::orbit::owner(&planets, at)).map(|p| p.id).collect()
}

/// The cells of a team's threat map, `(row, column)`: rows from the largest z, columns from the
/// smallest x. Shared by the node choice and the threat peak (`crate::threat_peak`), which put
/// different values into it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ThreatGrid {
    origin: (i64, i64),
    resolution: i64,
    /// `(rows, columns)` when the map has bounds.
    size: Option<(i64, i64)>,
}

impl ThreatGrid {
    /// `None` when the content sets no cell size (the engine's value without the file was not read).
    pub(crate) fn new(db: &ContentDb, bounds: Option<(Vec3, Vec3)>) -> Option<Self> {
        let resolution = db.strategic_map().threat_map_resolution.filter(|&r| r > 0)?;
        let (origin, size) = match bounds {
            Some((min, max)) => {
                let (x0, z0) = (trunc(min.x), trunc(max.z));
                let span = |a: i64, b: i64| ((b - a).max(0) + resolution - 1) / resolution;
                ((x0, z0), Some((span(trunc(min.z), z0).max(1), span(x0, trunc(max.x)).max(1))))
            }
            None => ((0, 0), None),
        };
        Some(ThreatGrid { origin, resolution, size })
    }

    fn cell(&self, pos: Vec3) -> (i64, i64) {
        ((self.origin.1 - trunc(pos.z)) / self.resolution, (trunc(pos.x) - self.origin.0) / self.resolution)
    }

    /// The cell of `pos`, moved onto the grid's edge when outside, as the unit pass does.
    pub(crate) fn clamped(&self, pos: Vec3) -> (i64, i64) {
        let (row, col) = self.cell(pos);
        self.size.map_or((row, col), |(rows, cols)| (row.clamp(0, rows - 1), col.clamp(0, cols - 1)))
    }

    fn inside(&self, (row, col): (i64, i64)) -> bool {
        self.size.is_none_or(|(rows, cols)| (0..rows).contains(&row) && (0..cols).contains(&col))
    }
}

/// The units a unit pass over `team`'s threat map counts, ascending id: every craft and station on
/// the map whose owner `team` does not count as an ally (neutral owners included), seen or not.
pub(crate) fn threatening<'a>(
    units: &'a Entities, diplomacy: Diplomacy<'a>, bounds: Option<(Vec3, Vec3)>, team: PlayerId,
) -> impl Iterator<Item = &'a Entity> {
    units.iter().filter(move |e| {
        matches!(e.kind, EntityKind::Craft | EntityKind::Station) && !e.flags.contains(UnitFlags::DYING) && e.owner != team
            && diplomacy.view(team, e.owner) != Relation::Ally
            && bounds.is_none_or(|(min, max)| e.pos.x >= min.x && e.pos.x <= max.x && e.pos.z >= min.z && e.pos.z <= max.z)
    })
}

/// What a unit adds to its threat cell for `toughness` (its maximum hull, or hull and shields).
pub(crate) fn threat_value(db: &ContentDb, e: &Entity, toughness: Fixed) -> Fixed {
    let power = db.unit(e.def).and_then(|d| d.attack_power).unwrap_or(Fixed::from_f64(DEFAULT_ATTACK_POWER));
    sat_mul(toughness, power)
}

/// One computer team's threat map.
pub(super) struct ThreatMap {
    cells: BTreeMap<(i64, i64), Fixed>,
    grid: ThreatGrid,
}

impl ThreatMap {
    /// The threat at `pos`. Off the map the engine reads past its grid (not determinable); STA64
    /// reads none there.
    fn at(&self, pos: Vec3) -> Fixed {
        let cell = self.grid.cell(pos);
        if !self.grid.inside(cell) {
            return Fixed::ZERO;
        }
        self.cells.get(&cell).copied().unwrap_or(Fixed::ZERO)
    }

    /// Team `ai`'s map: every craft and station on the map whose owner `ai` does not count as
    /// an ally adds its maximum hull times its `attackPower` to its cell, then the threat spreads
    /// `relaxation_cycles` times. `None` when the content sets no cell size (the engine's value
    /// without the file was not read).
    fn build(db: &ContentDb, units: &Entities, world: ChoiceWorld<'_>, ai: PlayerId) -> Option<ThreatMap> {
        let cfg = db.strategic_map();
        let grid = ThreatGrid::new(db, world.bounds)?;
        // The engine's parser gives an absent entry -1, which spreads nothing either (read from the executable, static).
        let coefficient = cfg.relaxation_coefficient.unwrap_or(Fixed::ZERO);
        let cycles = cfg.relaxation_cycles.unwrap_or(0).clamp(0, 64);
        let mut map = ThreatMap { cells: BTreeMap::new(), grid };
        for e in threatening(units, world.diplomacy, world.bounds, ai) {
            let cell = map.cells.entry(grid.clamped(e.pos)).or_insert(Fixed::ZERO);
            *cell = sat_add(*cell, threat_value(db, e, e.hull[1]));
        }
        map.relax(coefficient, cycles);
        Some(map)
    }

    /// An empty map with no bounds (tests).
    #[cfg(test)]
    pub(super) fn empty(resolution: i64) -> ThreatMap {
        ThreatMap { cells: BTreeMap::new(), grid: ThreatGrid { origin: (0, 0), resolution, size: None } }
    }

    #[cfg(test)]
    pub(super) fn insert(&mut self, cell: (i64, i64), value: Fixed) {
        self.cells.insert(cell, value);
    }

    #[cfg(test)]
    pub(super) fn cell_value(&self, cell: (i64, i64)) -> Fixed {
        self.cells.get(&cell).copied().unwrap_or(Fixed::ZERO)
    }

    /// The engine's spread: two buffers, each cycle reads one and max-merges the spread into the
    /// other (first the copy of the map, then the map the cycle before last wrote).
    pub(super) fn relax(&mut self, coefficient: Fixed, cycles: i64) {
        let floor = Fixed::from_int(RELAX_FLOOR);
        let diagonal = Fixed::from_f64(DIAGONAL_FALLOFF);
        let mut scratch = self.cells.clone();
        for _ in 0..cycles {
            for (&(row, col), &value) in self.cells.iter().filter(|&(_, v)| *v > floor) {
                let side = sat_mul(value, coefficient);
                let corner = side / diagonal;
                for (dr, dc, spread) in [(-1, 0, side), (1, 0, side), (0, -1, side), (0, 1, side),
                    (-1, -1, corner), (-1, 1, corner), (1, -1, corner), (1, 1, corner)]
                {
                    let at = (row + dr, col + dc);
                    if !self.grid.inside(at) {
                        continue;
                    }
                    let merged = scratch.get(&at).copied().unwrap_or(Fixed::ZERO).max(spread);
                    if merged < floor {
                        scratch.remove(&at);
                    } else {
                        scratch.insert(at, merged);
                    }
                }
            }
            std::mem::swap(&mut self.cells, &mut scratch);
        }
    }
}

/// Computer teams' threat maps, built at most once per team and tick.
#[derive(Default)]
pub(super) struct Threats(BTreeMap<PlayerId, Option<ThreatMap>>);

impl Threats {
    fn of(&mut self, db: &ContentDb, units: &Entities, world: ChoiceWorld<'_>, ai: PlayerId) -> Option<&ThreatMap> {
        self.0.entry(ai).or_insert_with(|| ThreatMap::build(db, units, world, ai)).as_ref()
    }
}

/// The live, not derelict freighters headed for or working each node, kept for one step: built
/// at the first computer pick and moved as each freighter's record is written.
struct OnNode {
    /// Each counted freighter's node and `freighterSize`.
    of: BTreeMap<EntityId, (EntityId, i64)>,
    /// Per node: how many freighters, and their summed sizes.
    totals: BTreeMap<EntityId, (i64, i64)>,
}

#[cfg(test)]
thread_local! {
    /// How many times a step built [`OnNode`] (tests bound the per-step cost with it).
    pub(super) static ON_NODE_BUILDS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn size_of(def: &sta_content::UnitDef) -> i64 {
    def.freighter_size.unwrap_or(DEFAULT_FREIGHTER_SIZE)
}

impl OnNode {
    fn build(economy: &Economy, db: &ContentDb, units: &Entities, world: ChoiceWorld<'_>) -> Self {
        #[cfg(test)]
        ON_NODE_BUILDS.with(|n| n.set(n.get() + 1));
        let mut on = OnNode { of: BTreeMap::new(), totals: BTreeMap::new() };
        for (id, m) in economy.miners.iter() {
            if m.node == EntityId::NONE {
                continue;
            }
            if let Some(size) = Self::counted(db, units, world, id) {
                on.add(id, m.node, size);
            }
        }
        on
    }

    /// The `freighterSize` of the freighter `id` if it counts (live, not derelict, a freighter).
    fn counted(db: &ContentDb, units: &Entities, world: ChoiceWorld<'_>, id: EntityId) -> Option<i64> {
        let unit = units.get(id).filter(|u| !u.flags.contains(UnitFlags::DYING) && cfg_of(db, u.def).is_some())?;
        if world.subsystems.get(id).is_some_and(|r| r.derelict) {
            return None;
        }
        Some(db.unit(unit.def).map_or(DEFAULT_FREIGHTER_SIZE, size_of))
    }

    fn add(&mut self, id: EntityId, node: EntityId, size: i64) {
        self.of.insert(id, (node, size));
        let total = self.totals.entry(node).or_insert((0, 0));
        total.0 += 1;
        total.1 = total.1.saturating_add(size);
    }

    fn remove(&mut self, id: EntityId) -> Option<i64> {
        let (node, size) = self.of.remove(&id)?;
        if let Some(total) = self.totals.get_mut(&node) {
            total.0 -= 1;
            total.1 = total.1.saturating_sub(size);
            if total.0 == 0 {
                self.totals.remove(&node);
            }
        }
        Some(size)
    }

    /// The others on `node`: everyone counted there but `id`.
    fn others(&self, node: EntityId, id: EntityId) -> (i64, i64) {
        let (count, sizes) = self.totals.get(&node).copied().unwrap_or((0, 0));
        match self.of.get(&id) {
            Some(&(own, size)) if own == node => (count - 1, sizes.saturating_sub(size)),
            _ => (count, sizes),
        }
    }
}

/// What a pick needs that does not change during a step, each part worked out the first time a
/// pick needs it.
pub(super) struct PickCtx<'a> {
    world: ChoiceWorld<'a>,
    orbited: Option<BTreeSet<EntityId>>,
    threats: Threats,
    on_node: Option<OnNode>,
    /// The live resource nodes without an orbital mining station, ascending id.
    candidates: Option<std::rc::Rc<Vec<EntityId>>>,
}

impl<'a> PickCtx<'a> {
    pub(super) fn new(world: ChoiceWorld<'a>) -> Self {
        PickCtx { world, orbited: None, threats: Threats::default(), on_node: None, candidates: None }
    }

    /// The nodes a pick may take ([`Self::candidates`]), listed once per step.
    fn candidates(&mut self, db: &ContentDb, units: &Entities) -> std::rc::Rc<Vec<EntityId>> {
        if let Some(c) = &self.candidates {
            return c.clone();
        }
        let orbited = self.orbited(db, units);
        let list: Vec<EntityId> = units.iter()
            .filter(|n| n.kind == EntityKind::Resource && !n.flags.contains(UnitFlags::DYING)
                && db.unit(n.def).is_none_or(EntityKind::mineable_def) && !orbited.contains(&n.id))
            .map(|n| n.id)
            .collect();
        self.candidates.insert(std::rc::Rc::new(list)).clone()
    }

    /// The nodes that have an orbital mining station.
    pub(super) fn orbited(&mut self, db: &ContentDb, units: &Entities) -> &BTreeSet<EntityId> {
        self.orbited.get_or_insert_with(|| orbited_nodes(db, units))
    }

    /// The freighter `id`'s record now heads for `node` (`EntityId::NONE`: none, or the record
    /// went). Keeps the counts the computer picks read in step with the records.
    pub(super) fn moved(&mut self, db: &ContentDb, units: &Entities, id: EntityId, node: EntityId) {
        let world = self.world;
        let Some(on) = self.on_node.as_mut() else { return };
        on.remove(id);
        if node != EntityId::NONE
            && let Some(size) = OnNode::counted(db, units, world, id)
        {
            on.add(id, node, size);
        }
    }
}

/// The seen bits of every seat of the setup.
fn seat_bits(players: &[(PlayerId, sta_core::TeamId)]) -> u64 {
    players.iter().filter_map(|(p, _)| 1u64.checked_shl(u32::from(p.0))).fold(0, |all, bit| all | bit)
}

impl Economy {
    /// The bits of the seats that have seen the node `id`.
    fn seen_mask(&self, id: EntityId) -> u64 {
        self.seen.get(&id).copied().unwrap_or(0)
    }

    /// Remember the resource nodes each seat sees now (`sight`: what each seat's own sensors see,
    /// no ally's). Armada II family only.
    pub(crate) fn record_seen(&mut self, sight: &crate::sensors::Sight, units: &Entities) {
        for (player, ids) in sight {
            let Some(bit) = 1u64.checked_shl(u32::from(player.0)) else { continue };
            for &id in ids {
                if units.get(id).is_some_and(|u| u.kind == EntityKind::Resource) {
                    *self.seen.entry(id).or_insert(0) |= bit;
                }
            }
        }
        self.seen.retain(|&id, _| units.contains(id));
    }

    /// Every seat has seen every resource node: a match without fog and shroud.
    pub(crate) fn mark_all_seen(&mut self, units: &Entities, players: &[(PlayerId, sta_core::TeamId)]) {
        let seats = seat_bits(players);
        for node in units.iter().filter(|u| u.kind == EntityKind::Resource && seats != 0) {
            self.seen.insert(node.id, seats);
        }
    }

    /// The seen rows, ascending id, for the snapshot.
    pub(crate) fn seen_rows(&self) -> Vec<(EntityId, u64)> {
        self.seen.iter().map(|(&id, &bits)| (id, bits)).collect()
    }

    /// Restore [`Economy::seen_rows`]; `None` for rows out of order, of anything but a node,
    /// without a bit, or with the bit of a seat the setup does not have.
    pub(crate) fn restore_seen(&mut self, rows: Vec<(EntityId, u64)>, units: &Entities, players: &[(PlayerId, sta_core::TeamId)]) -> Option<()> {
        let seats = seat_bits(players);
        if rows.windows(2).any(|w| w[0].0 >= w[1].0)
            || !rows.iter().all(|&(id, bits)| bits != 0 && bits & !seats == 0 && units.get(id).is_some_and(|u| u.kind == EntityKind::Resource))
        {
            return None;
        }
        self.seen = rows.into_iter().collect();
        Some(())
    }

    /// Whether the node `node` is still worth mining for a freighter that takes `res` from it:
    /// it is there, has no orbital mining station, and holds more of `res` than its
    /// `trickleAmount` (anything, when it has none).
    pub(super) fn node_valid(&self, db: &ContentDb, units: &Entities, orbited: &BTreeSet<EntityId>, node: EntityId, res: u8) -> bool {
        let Some(n) = units.get(node).filter(|n| n.kind == EntityKind::Resource && !n.flags.contains(UnitFlags::DYING)
            && db.unit(n.def).is_none_or(EntityKind::mineable_def)) else {
            return false;
        };
        if orbited.contains(&node) {
            return false;
        }
        let offered = db.unit(n.def).map_or([true, false, false, false], sta_content::resources::node_slots);
        if !offered.get(usize::from(res)).copied().unwrap_or(false) {
            return false;
        }
        if self.is_infinite(db, node, n.def) && res == node_resource(db, n.def) {
            return true;
        }
        let left = self.left_of(db, node, n.def, res);
        left > trickle_amount(db, n).unwrap_or(Fixed::ZERO)
    }

    /// The node the freighter `freighter` picks from where it is now, and the resource it takes
    /// there (`carried`: the one it carries, kept where the node has it). `None`: no node.
    pub(super) fn choose_node(&self, db: &ContentDb, units: &Entities, ctx: &mut PickCtx<'_>, freighter: &Entity, race: &str, carried: Option<u8>) -> Option<(EntityId, u8)> {
        let miner = db.unit(freighter.def)?;
        let search = NodeSearch::of(db.profile());
        let owner = freighter.owner;
        let candidates = ctx.candidates(db, units);
        if candidates.is_empty() {
            return None;
        }
        let nodes = candidates.iter().filter_map(|&id| units.get(id));
        if !ctx.world.computer_seats.contains(&owner) {
            let seen = |id: EntityId| {
                let mask = self.seen_mask(id);
                let shift = u32::from(owner.0);
                search.sees(mask.checked_shr(shift).unwrap_or(0))
            };
            let mut best: Option<(Score, EntityId, u8)> = None;
            for n in nodes.filter(|n| seen(n.id)) {
                let Some(res) = self.preferred(db, miner, n.id, n.def, carried, |_| true) else { continue };
                let d = dist_sq_3d(freighter.pos, n.pos);
                if best.is_none_or(|(b, _, _)| d < b) {
                    best = Some((d, n.id, res));
                }
            }
            return best.map(|(_, id, res)| (id, res));
        }
        // A computer player's freighter.
        let cfg = &db.rules().cfg;
        let cap = cfg.freighters_per_moon.unwrap_or(DEFAULT_FREIGHTERS_PER_MOON);
        let coefficient = cfg.resource_threat_penalty_coefficient.unwrap_or(DEFAULT_THREAT_PENALTY_COEFFICIENT);
        let always_preferred = search == NodeSearch::OwnSightAndFreighterCount && race == ALWAYS_PREFERRED_RACE;
        let trickle_penalty = squared(Fixed::from_int(TRICKLE_PENALTY_RANGE as i32));
        let nodes: Vec<&Entity> = nodes.collect();
        let world = ctx.world;
        let on_node = &*ctx.on_node.get_or_insert_with(|| OnNode::build(self, db, units, world));
        let threats = &mut ctx.threats;
        let own_size = size_of(miner);
        // The resource the team ranks highest among those the freighter carries
        // (`ai_priority`): nodes holding any of it form the preferred set.
        let best = super::ai_priority::best_resource(miner, &self.resource_priorities(owner));
        let mut preferred: Option<(Score, EntityId)> = None;
        let mut fallback: Option<(Score, EntityId)> = None;
        for n in nodes {
            let (count, sizes) = on_node.others(n.id, freighter.id);
            if search.is_full(count, sizes, own_size, cap) {
                continue;
            }
            // The most the node holds of anything the freighter carries.
            let offered = db.unit(n.def).map_or([true, false, false, false], sta_content::resources::node_slots);
            let most = (0..RESOURCES as u8)
                .filter(|&r| offered[usize::from(r)] && miner.can_mine_resource(usize::from(r)))
                .map(|r| self.left_of(db, n.id, n.def, r))
                .max()
                .filter(|&m| m > Fixed::ZERO);
            let Some(most) = most else { continue };
            let d = dist_sq_3d(freighter.pos, n.pos);
            let pen = if search == NodeSearch::LaterTeamsSightAndFreighterSizes {
                // The hooks read one fixed cell for every node (see the module notes): the same
                // amount for every node, so STA64 adds none (interim, inferred, not measured). It
                // cannot change the preferred ranking; in the fallback a nonzero corner threat
                // would widen the engine's quirk margin, which STA64 does not model.
                0
            } else {
                let threat = threats.of(db, units, world, owner).map_or(Fixed::ZERO, |m| m.at(n.pos));
                if threat > PENALTY_THRESHOLD { squared(sat_mul(threat, coefficient)) } else { 0 }
            };
            let low = if trickle_amount(db, n).is_some_and(|t| most <= t) { trickle_penalty } else { 0 };
            if fallback.is_none_or(|(b, _)| d.saturating_add(pen) < b) {
                // The engine stores the penalty twice and the trickle penalty, but compares
                // without them (read from the executable, static).
                fallback = Some((d.saturating_add(pen).saturating_add(pen).saturating_add(low), n.id));
            }
            let holds_best = best.is_some_and(|b| offered[usize::from(b)]
                && (self.left_of(db, n.id, n.def, b) > Fixed::ZERO
                    || self.is_infinite(db, n.id, n.def) && b == node_resource(db, n.def)));
            if always_preferred || holds_best {
                let score = d.saturating_add(low).saturating_add(pen);
                if preferred.is_none_or(|(b, _)| score < b) {
                    preferred = Some((score, n.id));
                }
            }
        }
        let (_, id) = preferred.or(fallback)?;
        let n = units.get(id)?;
        self.preferred(db, miner, id, n.def, carried, |_| true).map(|res| (id, res))
    }
}

/// The node's `trickleAmount`, in any class (`None`: it has none).
fn trickle_amount(db: &ContentDb, n: &Entity) -> Option<Fixed> {
    db.unit(n.def)?.node_income?.trickle_amount
}
