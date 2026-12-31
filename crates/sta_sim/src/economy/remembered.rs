//! The drop-off station a freighter remembers (Armada II family; read from the executables,
//! static, the same in stock Armada II, the Fleet Operations 3.x and Evolution engines and Roots
//! except where noted):
//!
//! - A Mine order aimed at a station of a transfer class (`starbase`, `mining`,
//!   `trading_station`) makes the freighter remember it, whoever owns it and whatever its state;
//!   the engine tests for such a station before a freighter's weapon for ships, so an enemy's
//!   is remembered, not attacked.
//!   A freighter of a seat no computer player runs drops its node with it; a computer player's
//!   keeps its node. The player gives this order by right-clicking an own, finished station that
//!   takes the freighter's carried resource ([`crate::context`]); a mission by aiming Mine at it.
//! - A Mine order without a node, and a stop while the freighter is mining, make it forget. Moves,
//!   attacks and a Mine order aimed at a node do not. Docking does not set it.
//! - It is used where the freighter chooses where to unload: when the station is still valid
//!   (its own, alive, finished, not closed to freight, takes the cargo at a rate above zero, and the hold is not empty)
//!   the freighter goes there whatever the nearest station is; when it is not, the freighter
//!   forgets it and takes the nearest. An empty freighter with no node forgets it at once, so a
//!   freighter without a node forgets it after unloading there, as does a computer player's
//!   freighter (the engine drops its node when it reaches the station; STA64 keeps it while the
//!   skirmish computer player names its nodes, see `docs/todo/odf-mine-order-differences.md`).
//!   The no-node step runs every update on the way
//!   to the station, so a station lost on the way sends the freighter to the nearest other one, or
//!   to a node (stock, Fleet Operations 3.x and Evolution).
//! - Roots replaces the step a freighter with no node runs: a valid remembered station takes the
//!   load whatever its size; an invalid one is forgotten and the nearest station is sought only
//!   with a full hold; with none remembered the freighter goes mining with its load. The step runs
//!   again every update while the freighter heads home, so after an invalid station is forgotten
//!   the next update already decides as with none remembered. A remembered
//!   station that is dying is neither forgotten nor checked further there: a full hold still
//!   heads for it (the engine's own quirk, kept).
//!
//! Armada I has the field but never sets it, and Native has no such rule: both keep their nearest
//! station.

use std::collections::BTreeMap;

use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId};

use super::rules::{FreighterRules, FreighterWork};
use super::{Economy, Miner, Phase, capacity_for, cfg_of, dock, full, script_world};
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind};

/// What a freighter's remembered station is worth at a use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Memory {
    /// None remembered, or the station is gone.
    None,
    /// It takes the load now.
    Valid,
    /// It is still there but dying: the engine's liveness test fails before any other.
    Dying,
    /// Alive, but it does not take the load (another owner, unfinished, closed, no rate, empty hold).
    Invalid,
}

/// A station a Mine order may aim at to be remembered: a live unit of a transfer class.
pub(crate) fn is_drop_off_target(db: &ContentDb, station: &Entity) -> bool {
    FreighterRules::of(db.profile()).work == FreighterWork::RunByFreighter
        && !station.flags.contains(UnitFlags::DYING)
        && station.hull[0] > Fixed::ZERO
        && db.unit(station.def).is_some_and(|d| d.receives_freight() && EntityKind::of_def(d) == EntityKind::Station)
}

/// The slot a freighter counts as carrying: its record's (the load's, or the last it carried),
/// else its class's first hold.
pub(crate) fn carried_slot(db: &ContentDb, def: sta_core::ContentKey, held: Option<u8>) -> u8 {
    held.unwrap_or_else(|| script_world::default_slot(db, def))
}

/// Whether a right-click of `freighter` on `station` is its Mine order on that station: the
/// engine's test when it offers the order (own station, not dying, finished, a transfer rate
/// above zero for the carried resource; no cargo needed).
pub(crate) fn offers_drop_off(db: &ContentDb, freighter: &crate::view::UnitView, station: &crate::view::UnitView, carried: u8) -> bool {
    freighter.id != station.id
        && freighter.owner == station.owner
        && !station.flags.contains(UnitFlags::DYING)
        && station.progress.is_none_or(|p| p >= Fixed::ONE)
        && FreighterRules::of(db.profile()).work == FreighterWork::RunByFreighter
        && db.unit(freighter.def).is_some_and(|d| d.mines())
        && db.unit(station.def).is_some_and(|d| {
            d.receives_freight()
                && EntityKind::of_def(d) == EntityKind::Station
                && d.freight_transfer.is_none_or(|rates| rates.get(usize::from(carried)).is_some_and(|r| *r > Fixed::ZERO))
        })
}

impl Economy {
    pub(super) fn remembered_of(&self, id: EntityId) -> Option<EntityId> {
        self.remembered.get(&id).copied()
    }

    pub(super) fn forget_station(&mut self, id: EntityId) {
        self.remembered.remove(&id);
    }

    /// A removed unit: as a freighter it remembers nothing, as a station nobody remembers it.
    pub(crate) fn forget_removed(&mut self, id: EntityId) {
        self.remembered.remove(&id);
        self.remembered.retain(|_, station| *station != id);
        // A converted Mine attack of or on it ends (`ships`).
        self.ship_attacks.remove(&id);
        self.ship_attacks.retain(|_, (target, _, _)| *target != id);
    }

    /// A stop of `ids`: the mining ones forget their station.
    pub(crate) fn forget_on_stop(&mut self, ids: &[EntityId]) {
        for &id in ids {
            if self.miners.get(id).is_some_and(|m| m.phase != Phase::Idle) {
                self.remembered.remove(&id);
            }
        }
    }

    /// The remembered station of `id` at a use, for a load of `cargo` of `res`.
    pub(super) fn memory(&self, db: &ContentDb, units: &Entities, id: EntityId, res: u8, cargo: Fixed, drop_offs: dock::DropOffs<'_>) -> Memory {
        let (Some(station), Some(miner)) = (self.remembered_of(id).and_then(|s| units.get(s)), units.get(id)) else {
            return Memory::None;
        };
        if station.flags.contains(UnitFlags::DYING) || station.hull[0] <= Fixed::ZERO {
            Memory::Dying
        } else if cargo > Fixed::ZERO && drop_offs.takes(db, station, miner, res) {
            Memory::Valid
        } else {
            Memory::Invalid
        }
    }

    /// Whether a freighter with no node and the load `m` heads for a station now (its mining step
    /// with no node). An invalid remembered station is forgotten.
    pub(super) fn no_node_drop_off(&mut self, db: &ContentDb, units: &Entities, id: EntityId, m: &Miner, def: sta_core::ContentKey, closed: &[EntityId]) -> bool {
        let Some(cfg) = cfg_of(db, def) else { return false };
        let drop_offs = dock::DropOffs { fallback: cfg.unload, closed };
        let memory = self.memory(db, units, id, m.res, m.cargo, drop_offs);
        if memory == Memory::Invalid {
            self.forget_station(id);
        }
        if m.cargo <= Fixed::ZERO {
            return false;
        }
        let loaded_full = full(capacity_for(db, def, m.res, cfg.capacity), m.cargo);
        if !FreighterRules::of(db.profile()).keeps_load_without_node {
            // Stock, Fleet Operations 3.x and Evolution: the remembered station, else the nearest.
            memory == Memory::Valid || self.has_drop_off(db, units, id, m.res, drop_offs)
        } else {
            // Roots: the remembered one whatever the load; a dying one, or the nearest after an
            // invalid one, only with a full hold; none remembered, no search at all.
            match memory {
                Memory::Valid => true,
                Memory::Dying => loaded_full,
                Memory::Invalid => loaded_full && self.has_drop_off(db, units, id, m.res, drop_offs),
                Memory::None => false,
            }
        }
    }

    /// An `Order::Mine` aimed at the transfer station `station` ([`is_drop_off_target`]): the
    /// freighters among `ids` (own units for players) remember it. The freighters of `computer_seats`
    /// ([`crate::Sim::computer_seats`]) keep their node.
    pub(crate) fn order_mine_station(&mut self, db: &ContentDb, units: &Entities, player: PlayerId, ids: &[EntityId], station: EntityId, computer_seats: &[PlayerId]) -> Vec<EntityId> {
        let mut ids: Vec<EntityId> = ids
            .iter()
            .copied()
            .filter(|&id| {
                id != station
                    && units.get(id).is_some_and(|u| {
                        u.kind == EntityKind::Craft && (!player.is_player() || u.owner == player) && cfg_of(db, u.def).is_some()
                    })
            })
            .collect();
        ids.sort();
        ids.dedup();
        for &id in &ids {
            let u = units.get(id).expect("checked above");
            self.remembered.insert(id, station);
            let old = self.miners.get(id).copied();
            let keeps_node = computer_seats.contains(&u.owner) && old.is_some_and(|m| m.node != EntityId::NONE);
            let mut m = old.unwrap_or(Miner {
                node: EntityId::NONE,
                res: script_world::default_slot(db, u.def),
                cargo: Fixed::ZERO,
                unloaded: Fixed::ZERO,
                phase: Phase::ToNode,
            });
            m.unloaded = Fixed::ZERO;
            if keeps_node {
                // Its mining goes on; a trip home starts over towards the remembered station.
                m.phase = match m.phase {
                    Phase::ToDock | Phase::Unloading => Phase::ToDock,
                    Phase::Idle => Phase::ToNode,
                    other => other,
                };
            } else {
                // No node: its mining step decides at once (`no_node_drop_off`).
                m.node = EntityId::NONE;
                m.phase = Phase::ToNode;
            }
            if old.is_some_and(|o| o.phase != m.phase || o.node != m.node) {
                self.announce.push(id);
            }
            self.docks.remove(id);
            self.miners.insert(id, m);
        }
        ids
    }

    /// The remembered stations, ascending freighter id, for the snapshot.
    pub(crate) fn remembered_rows(&self) -> Vec<(EntityId, EntityId)> {
        self.remembered.iter().map(|(&f, &s)| (f, s)).collect()
    }

    /// Restore [`Self::remembered_rows`]; `None` for rows out of order, outside the Armada II
    /// family, of anything but a mining freighter, or naming anything but a transfer station.
    pub(crate) fn restore_remembered(&mut self, rows: Vec<(EntityId, EntityId)>, units: &Entities, db: Option<&ContentDb>) -> Option<()> {
        if rows.windows(2).any(|w| w[0].0 >= w[1].0) {
            return None;
        }
        if !rows.is_empty() {
            let db = db.filter(|db| FreighterRules::of(db.profile()).work == FreighterWork::RunByFreighter)?;
            let ok = rows.iter().all(|&(f, s)| {
                f != s
                    && units.get(f).is_some_and(|u| u.kind == EntityKind::Craft && cfg_of(db, u.def).is_some())
                    && units.get(s).and_then(|u| db.unit(u.def)).is_some_and(|d| d.receives_freight() && EntityKind::of_def(d) == EntityKind::Station)
            });
            if !ok {
                return None;
            }
        }
        self.remembered = rows.into_iter().collect::<BTreeMap<_, _>>();
        Some(())
    }

    pub(super) fn hash_remembered(&self, h: &mut crate::world::Fnv) {
        if self.remembered.is_empty() {
            return;
        }
        h.u64(0x6472_6f70_7374_6174);
        h.u64(self.remembered.len() as u64);
        for (&f, &s) in &self.remembered {
            h.u64(u64::from(f.0));
            h.u64(u64::from(s.0));
        }
    }
}
