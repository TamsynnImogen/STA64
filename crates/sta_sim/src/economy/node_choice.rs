//! How an Armada II family freighter picks its own resource node (#2028): after a Mine order
//! without a node, and again when its node is no longer worth mining.
//!
//! When (read from the executable, static; the same in every Fleet Operations engine):
//!
//! - A Mine order without a node clears the freighter's node and its dock. Its mining step
//!   then unloads any cargo first, and only with an empty hold picks a node from where it stands.
//!   With none to pick, the work ends (the freighter stops).
//! - The node is kept across unload trips. The freighter picks again, from wherever it is, only
//!   when the node it is headed for or working is no longer valid: it is gone, has none of the
//!   resource the freighter takes from it, has an orbital mining station, or holds no more of that
//!   resource than its `trickleAmount`. This applies to a node a Mine order named, too.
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
//!     with the penalty twice and the trickle penalty added (the engine's own quirk, kept).
//!     STA64 has no lockstep source for the computer player's resource priorities yet (they live
//!     in the AI's build plan), so only that race's rule fills the first set (interim).
//!
//! The threat map is computed here, on demand, from the sim's own state (every peer agrees on it):
//! it is the computer team's view of every craft and station on the map of a seat it does not
//! count as an ally (neutral owners included), as stock Armada II builds it. The engine also adds
//! a bonus from the computer player's build plan for planets; the plan is not lockstep state, so
//! planets are left out (interim).
//!
//! What a seat has seen: every resource node in its sight (its allies' shared sight included) at
//! the end of a tick is remembered, saved and hashed (`Economy::record_seen`). Whether the engine's
//! seen bit counts an ally's sight was not read (interim).

use std::collections::{BTreeMap, BTreeSet};

use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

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
const ALWAYS_PREFERRED_RACE: &str = "species8472";

/// What the pick reads besides the economy: the seats, the relations and the map.
#[derive(Clone, Copy)]
pub(crate) struct ChoiceWorld<'a> {
    pub ai_seats: &'a [PlayerId],
    pub diplomacy: Diplomacy<'a>,
    pub subsystems: &'a crate::combat::damage::Subsystems,
    /// The playable volume, `None` for a sim made without a map.
    pub bounds: Option<(Vec3, Vec3)>,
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

fn sat_add(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(a.to_bits().saturating_add(b.to_bits()))
}

/// Whole units toward zero, as the engine's float-to-int conversion.
fn trunc(v: Fixed) -> i64 {
    let b = v.to_bits();
    if b >= 0 { b >> 32 } else { -((-b) >> 32) }
}

/// Whether the profile runs a freighter's own node choice (the Armada II family). Armada I (not
/// measured) and Native keep STA64's earlier rule: the nearest node, chosen at the order.
pub(crate) fn picks_in_step(db: &ContentDb) -> bool {
    db.profile().is_armada2()
}

/// The resource nodes that have an orbital mining station: the planets an orbital station
/// belongs to (built or being built).
pub(super) fn orbited_nodes(db: &ContentDb, units: &Entities) -> BTreeSet<EntityId> {
    let (planets, orbiters) = crate::production::orbit::from_entities(db, units);
    orbiters.iter().filter_map(|&at| crate::production::orbit::owner(&planets, at)).map(|p| p.id).collect()
}

/// One computer team's threat map, as cells `(row, column)`.
pub(super) struct ThreatMap {
    cells: BTreeMap<(i64, i64), Fixed>,
    origin: (i64, i64),
    resolution: i64,
    /// `(rows, columns)` when the map has bounds.
    size: Option<(i64, i64)>,
}

impl ThreatMap {
    fn cell(&self, pos: Vec3) -> (i64, i64) {
        ((self.origin.1 - trunc(pos.z)) / self.resolution, (trunc(pos.x) - self.origin.0) / self.resolution)
    }

    fn inside(&self, (row, col): (i64, i64)) -> bool {
        self.size.is_none_or(|(rows, cols)| (0..rows).contains(&row) && (0..cols).contains(&col))
    }

    /// The threat at `pos`. Off the map the engine reads past its grid (not determinable); STA64
    /// reads none there.
    fn at(&self, pos: Vec3) -> Fixed {
        let cell = self.cell(pos);
        if !self.inside(cell) {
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
        let resolution = cfg.threat_map_resolution.filter(|&r| r > 0)?;
        // An absent entry reads as zero (interim: the engine's parser default was not read).
        let coefficient = cfg.relaxation_coefficient.unwrap_or(Fixed::ZERO);
        let cycles = cfg.relaxation_cycles.unwrap_or(0).clamp(0, 64);
        let (origin, size) = match world.bounds {
            Some((min, max)) => {
                let (x0, z0) = (trunc(min.x), trunc(max.z));
                let span = |a: i64, b: i64| ((b - a).max(0) + resolution - 1) / resolution;
                ((x0, z0), Some((span(trunc(min.z), z0).max(1), span(x0, trunc(max.x)).max(1))))
            }
            None => ((0, 0), None),
        };
        let mut map = ThreatMap { cells: BTreeMap::new(), origin, resolution, size };
        let default_power = Fixed::from_f64(DEFAULT_ATTACK_POWER);
        for e in units.iter() {
            if !matches!(e.kind, EntityKind::Craft | EntityKind::Station) || e.flags.contains(UnitFlags::DYING) || e.owner == ai
                || world.diplomacy.view(ai, e.owner) == Relation::Ally
            {
                continue;
            }
            if let Some((min, max)) = world.bounds && (e.pos.x < min.x || e.pos.x > max.x || e.pos.z < min.z || e.pos.z > max.z) {
                continue;
            }
            let power = db.unit(e.def).and_then(|d| d.attack_power).unwrap_or(default_power);
            let (mut row, mut col) = map.cell(e.pos);
            if let Some((rows, cols)) = map.size {
                (row, col) = (row.clamp(0, rows - 1), col.clamp(0, cols - 1));
            }
            let cell = map.cells.entry((row, col)).or_insert(Fixed::ZERO);
            *cell = sat_add(*cell, sat_mul(e.hull[1], power));
        }
        map.relax(coefficient, cycles);
        Some(map)
    }

    /// An empty map with no bounds (tests).
    #[cfg(test)]
    pub(super) fn empty(resolution: i64) -> ThreatMap {
        ThreatMap { cells: BTreeMap::new(), origin: (0, 0), resolution, size: None }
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
                    if !self.inside(at) {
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

/// What a pick needs that does not change during a step.
pub(super) struct PickCtx<'a> {
    pub world: ChoiceWorld<'a>,
    pub orbited: BTreeSet<EntityId>,
    pub threats: Threats,
}

impl Economy {
    /// The bits of the seats that have seen the node `id`.
    fn seen_mask(&self, id: EntityId) -> u64 {
        self.seen.get(&id).copied().unwrap_or(0)
    }

    /// Remember the resource nodes each seat sees now (`sight`: what each seat sees, its allies'
    /// sight included). Armada II family only.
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

    /// The seen rows, ascending id, for the snapshot.
    pub(crate) fn seen_rows(&self) -> Vec<(EntityId, u64)> {
        self.seen.iter().map(|(&id, &bits)| (id, bits)).collect()
    }

    /// Restore [`Economy::seen_rows`]; `None` for rows out of order or of anything but a node.
    pub(crate) fn restore_seen(&mut self, rows: Vec<(EntityId, u64)>, units: &Entities) -> Option<()> {
        if rows.windows(2).any(|w| w[0].0 >= w[1].0) || !rows.iter().all(|r| units.get(r.0).is_some_and(|u| u.kind == EntityKind::Resource)) {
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
        let fleet_ops = db.profile().has_fo_hook();
        let owner = freighter.owner;
        let nodes = units.iter().filter(|n| n.kind == EntityKind::Resource && !n.flags.contains(UnitFlags::DYING)
            && db.unit(n.def).is_none_or(EntityKind::mineable_def) && !ctx.orbited.contains(&n.id));
        if !ctx.world.ai_seats.contains(&owner) {
            let seen = |id: EntityId| {
                let mask = self.seen_mask(id);
                let shift = u32::from(owner.0);
                if fleet_ops { mask.checked_shr(shift).unwrap_or(0) != 0 } else { mask.checked_shr(shift).unwrap_or(0) & 1 != 0 }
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
        let size_of = |def: &sta_content::UnitDef| def.freighter_size.unwrap_or(DEFAULT_FREIGHTER_SIZE);
        let always_preferred = !fleet_ops && race == ALWAYS_PREFERRED_RACE;
        let trickle_penalty = squared(Fixed::from_int(TRICKLE_PENALTY_RANGE as i32));
        let nodes: Vec<&Entity> = nodes.collect();
        // The other live, not derelict freighters headed for or working each node.
        let mut on_node: BTreeMap<EntityId, (i64, i64)> = BTreeMap::new();
        for (id, m) in self.miners.iter() {
            if id == freighter.id || m.node == EntityId::NONE {
                continue;
            }
            let Some(other) = units.get(id).filter(|u| !u.flags.contains(UnitFlags::DYING) && cfg_of(db, u.def).is_some()) else { continue };
            if ctx.world.subsystems.get(id).is_some_and(|r| r.derelict) {
                continue;
            }
            let entry = on_node.entry(m.node).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += db.unit(other.def).map_or(DEFAULT_FREIGHTER_SIZE, size_of);
        }
        let own_size = size_of(miner);
        let mut preferred: Option<(Score, EntityId)> = None;
        let mut fallback: Option<(Score, EntityId)> = None;
        for n in nodes {
            let (count, sizes) = on_node.get(&n.id).copied().unwrap_or((0, 0));
            let full = if fleet_ops { own_size.saturating_add(sizes) > cap } else { count >= cap };
            if full {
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
            let pen = if fleet_ops {
                // The hooks read one fixed cell for every node (see the module notes): the same
                // amount for every node, so STA64 adds none (interim, inferred, not measured). It
                // cannot change the preferred ranking; in the fallback a nonzero corner threat
                // would widen the engine's quirk margin, which STA64 does not model.
                0
            } else {
                let threat = ctx.threats.of(db, units, ctx.world, owner).map_or(Fixed::ZERO, |m| m.at(n.pos));
                if threat > PENALTY_THRESHOLD { squared(sat_mul(threat, coefficient)) } else { 0 }
            };
            let low = if trickle_amount(db, n).is_some_and(|t| most <= t) { trickle_penalty } else { 0 };
            if fallback.is_none_or(|(b, _)| d.saturating_add(pen) < b) {
                // The engine stores the penalty twice and the trickle penalty, but compares
                // without them (read from the executable, static).
                fallback = Some((d.saturating_add(pen).saturating_add(pen).saturating_add(low), n.id));
            }
            if always_preferred {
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
