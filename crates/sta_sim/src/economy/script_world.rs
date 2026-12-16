//! Mission script reads and writes of mining freighters and resource nodes (the Roots loader's
//! `Freighter` and `ResourceInterface`, #2028 batch R3 part 2). The loader reads and writes the
//! engine's raw fields (its source and binary, read statically); here they map onto the miner
//! records and node state the economy keeps:
//!
//! - a freighter's `amount` and `resource` are its miner record's cargo and slot. A write sets
//!   them raw, as the loader's setters do (the amount kept within 0..1e9); a freighter with no
//!   job gets an idle record with no node holding the write, which stays while it holds a load
//!   or a resource other than the freighter's first;
//! - `source` is the node of its job, `station` the station it remembers from a Mine order aimed
//!   at one (`remembered`), and
//!   `droppingOff` is set while it heads for a station to unload until it joins the station's
//!   line (the engine sets the flag while the freighter moves to the station and clears it when
//!   it queues there);
//! - a node's `infinite` is its data's `infinite` until a mission writes it (`Edit::NodeInfinite`);
//!   `miner` is the freighter working it now, `orbitalStation` the finished orbital station on
//!   its orbit (the engine names the station when it is finished on the planet).

use std::collections::BTreeMap;

use sta_content::ContentDb;
use sta_core::{ContentKey, EntityId, Fixed};

use super::{capacity_for, cfg_of, is_infinite, Economy, Miner, Phase, RESOURCES};
use crate::command::FreighterHold;
use crate::mission_objects::{FreighterRow, NodeRow, OrbitalRow};
use crate::view::UnitFlags;
use crate::world::{Entities, EntityKind};
use crate::Sim;

/// The largest amount a script write keeps (STA64's bound).
const LIMIT: i32 = 1_000_000_000;

/// The slot an empty freighter of `def` counts as: its first hold, else dilithium.
pub(super) fn default_slot(db: &ContentDb, def: ContentKey) -> u8 {
    db.unit(def)
        .and_then(|d| d.holds)
        .and_then(|holds| holds.iter().position(|h| *h > Fixed::ZERO))
        .map_or(sta_content::resources::DILITHIUM as u8, |slot| slot as u8)
}

impl Economy {
    /// Whether the node `id` (definition `def`) never depletes: what a mission wrote, else its data.
    pub(super) fn is_infinite(&self, db: &ContentDb, id: EntityId, def: ContentKey) -> bool {
        self.infinite.get(&id).copied().unwrap_or_else(|| is_infinite(db, def))
    }

    /// The "never depletes" flags missions wrote, ascending id, for the snapshot.
    pub(crate) fn infinite_rows(&self) -> Vec<(EntityId, bool)> {
        self.infinite.iter().map(|(&id, &on)| (id, on)).collect()
    }

    /// Restore [`Economy::infinite_rows`]; `None` for rows out of order or of anything but a
    /// resource node.
    pub(crate) fn restore_infinite(&mut self, rows: Vec<(EntityId, bool)>, units: &Entities, db: Option<&ContentDb>) -> Option<()> {
        let node = |id: EntityId| units.get(id).zip(db).is_some_and(|(u, db)| db.unit(u.def).is_some_and(EntityKind::mineable_def));
        if rows.windows(2).any(|w| w[0].0 >= w[1].0) || !rows.iter().all(|r| node(r.0)) {
            return None;
        }
        self.infinite = rows.into_iter().collect::<BTreeMap<_, _>>();
        Some(())
    }

    /// The flag of a node that is removed goes with it.
    pub(crate) fn forget_infinite(&mut self, id: EntityId) {
        self.infinite.remove(&id);
    }

    /// Every mining freighter's hold and job, ascending id.
    pub(crate) fn freighter_rows(&self, db: &ContentDb, units: &Entities) -> Vec<FreighterRow> {
        units
            .iter()
            .filter(|u| u.kind == EntityKind::Craft)
            .filter_map(|u| {
                let def = db.unit(u.def)?;
                let cfg = cfg_of(db, u.def)?;
                let job = self.miners.get(u.id);
                let holds = std::array::from_fn(|slot| {
                    if def.can_mine_resource(slot) { capacity_for(db, u.def, slot as u8, cfg.capacity) } else { Fixed::ZERO }
                });
                let ticket = self.docks.get(u.id);
                Some(FreighterRow {
                    id: u.id,
                    resource: job.map_or_else(|| default_slot(db, u.def), |m| m.res),
                    amount: job.map_or(Fixed::ZERO, |m| m.cargo),
                    holds,
                    source: job.map(|m| m.node).filter(|&n| units.get(n).is_some_and(|n| n.kind == EntityKind::Resource)),
                    // The loader's `station` is the remembered drop-off station (`remembered`; the
                    // loader reads the same engine field, static), not the one it is headed for.
                    station: self.remembered_of(u.id).filter(|&s| units.contains(s)),
                    dropping_off: job.is_some_and(|m| m.phase == Phase::ToDock) && ticket.is_none_or(|t| t.joined.is_none()),
                })
            })
            .collect()
    }

    /// Every resource node's flag, miner and orbital station, ascending id.
    pub(crate) fn node_script_rows(&self, db: &ContentDb, units: &Entities, orbitals: &[OrbitalRow]) -> Vec<NodeRow> {
        units
            .iter()
            .filter(|u| db.unit(u.def).is_some_and(EntityKind::mineable_def))
            .map(|u| NodeRow {
                id: u.id,
                infinite: self.is_infinite(db, u.id, u.def),
                miner: self.miners.iter().find(|(_, m)| m.node == u.id && m.phase == Phase::Mining).map(|(id, _)| id),
                orbital: orbitals.iter().find(|o| o.planet == u.id).map(|o| o.id),
            })
            .collect()
    }

    /// Write a freighter's hold (`Edit::FreighterHold`); the caller has checked the freighter.
    fn write_hold(&mut self, db: &ContentDb, id: EntityId, def: ContentKey, hold: FreighterHold) {
        let mut m = self.miners.get(id).copied().unwrap_or(Miner {
            node: EntityId::NONE,
            res: default_slot(db, def),
            cargo: Fixed::ZERO,
            unloaded: Fixed::ZERO,
            phase: Phase::Idle,
        });
        match hold {
            FreighterHold::Amount(amount) => m.cargo = amount.max(Fixed::ZERO).min(Fixed::from_int(LIMIT)),
            FreighterHold::Resource(slot) => {
                m.res = slot;
                // An idle record keeps a written resource only without a node (see the step).
                if m.phase == Phase::Idle {
                    m.node = EntityId::NONE;
                }
            }
        }
        self.miners.insert(id, m);
    }
}

impl Economy {
    /// The Fleet Operations hook's script replacement of one mining freighter by another: the
    /// load keeps its resource, capped at the new hold for it, when the new class mines that
    /// resource (read from the hook, static); the new freighter has no job.
    pub(crate) fn carry_cargo(&mut self, db: &ContentDb, old: EntityId, new: EntityId, new_def: ContentKey) {
        let (Some(m), Some(cfg)) = (self.miners.get(old).copied(), cfg_of(db, new_def)) else { return };
        if m.cargo <= Fixed::ZERO || !db.unit(new_def).is_some_and(|d| d.can_mine_resource(usize::from(m.res))) {
            return;
        }
        let hold = capacity_for(db, new_def, m.res, cfg.capacity);
        self.miners.insert(new, Miner { node: EntityId::NONE, res: m.res, cargo: m.cargo.min(hold), unloaded: Fixed::ZERO, phase: Phase::Idle });
    }
}

impl Sim {
    /// `Edit::FreighterHold`: false for anything but a live mining freighter and a slot outside
    /// the stock.
    pub(crate) fn edit_freighter_hold(&mut self, id: EntityId, hold: FreighterHold) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let Some(def) = self
            .units
            .get(id)
            .filter(|u| u.kind == EntityKind::Craft && !u.flags.contains(UnitFlags::DYING) && cfg_of(&db, u.def).is_some())
            .map(|u| u.def)
        else {
            return false;
        };
        if matches!(hold, FreighterHold::Resource(slot) if usize::from(slot) >= RESOURCES) {
            return false;
        }
        self.economy.write_hold(&db, id, def, hold);
        true
    }

    /// `Edit::NodeInfinite`: false for anything but a live resource node.
    pub(crate) fn edit_node_infinite(&mut self, id: EntityId, on: bool) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let node = self.units.get(id).is_some_and(|u| {
            !u.flags.contains(UnitFlags::DYING) && db.unit(u.def).is_some_and(EntityKind::mineable_def)
        });
        if node {
            self.economy.infinite.insert(id, on);
        }
        node
    }
}
