//! One unloading berth per transfer station. Both the chosen receiver and
//! the time its approach queue was joined survive save and lockstep replay.

use std::collections::{BTreeMap, BTreeSet};

use sta_content::{ContentDb, Profile};
use sta_core::{ContentKey, EntityId, Fixed, Vec3};

use super::rules::BerthApproach;
use super::{DOCK_ARRIVE, Economy, Phase, dist, mining_range, per_tick, reach};
use crate::avoid::surface_gap;
use crate::repair::dock::{DockFrame, DockMotion};
use crate::view::{ProducerRow, UnitFlags};
use crate::world::{Entities, Entity, Table};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Ticket {
    pub station: EntityId,
    pub joined: Option<u64>,
    pub motion: Option<DockMotion>,
}

pub(crate) type DockRec = Vec<(EntityId, EntityId, Option<u64>)>;

pub(crate) struct Berth {
    pub pos: Vec3,
    pub heading: (Fixed, Fixed),
    pub extent: Fixed,
    pub authored: bool,
    approach: BerthApproach,
}

impl Berth {
    pub(crate) fn of(db: &ContentDb, station: &Entity) -> Self {
        let def = db.unit(station.def);
        let extent = def.map_or(Fixed::ZERO, sta_content::UnitDef::class_radius);
        let approach = BerthApproach::of(db.profile());
        let Some(point) = def
            .and_then(|d| d.dock.as_ref())
            .filter(|p| p.node.is_some())
        else {
            return Self {
                pos: station.pos,
                heading: station.heading,
                extent,
                authored: false,
                approach,
            };
        };
        let (x, z) = turn(station.heading, point.offset);
        let heading = turn(station.heading, point.dir);
        // Free ship placement still uses the node itself.
        let buffer = approach.behind_node(def.and_then(|d| d.stats.docking_buffer));
        Self {
            pos: Vec3 {
                x: station.pos.x + x - heading.0 * buffer,
                y: station.pos.y + point.height,
                z: station.pos.z + z - heading.1 * buffer,
            },
            heading,
            extent,
            authored: true,
            approach,
        }
    }

    /// Keep normal steering outside the station. Use the yard's guided motion for the
    /// last leg. Clearance includes the offset so even a recessed node clears the hull; a station
    /// whose shield outline lies off its origin moves the entry and the exit further out (Armada II family).
    /// `None`: the ship steers to the berth itself.
    pub(super) fn corridor(&self, db: &ContentDb, ship: ContentKey, station: &Entity) -> Option<DockFrame> {
        if !self.authored || self.approach == BerthApproach::SteeredToNode {
            return None;
        }
        let width = span(db, ship, true);
        let clearance = dist(station.pos, self.pos) + width;
        let craft = db.unit(ship)?;
        let frame = DockFrame {
            entry: self.waiting_point(clearance),
            exit: self.along(self.extent + clearance),
            a1_limits: (self.approach == BerthApproach::GuidedWithBuffer).then(|| DockFrame::limits(craft)),
            heading: self.heading,
            point: self.pos,
        };
        Some(if self.approach == BerthApproach::GuidedToNode { frame.clear_of_station(db, station, craft) } else { frame })
    }

    pub(super) fn waiting_point(&self, waiting_span: Fixed) -> Vec3 {
        self.along(-self.extent - waiting_span)
    }

    fn along(&self, distance: Fixed) -> Vec3 {
        Vec3 {
            x: self.pos.x + self.heading.0 * distance,
            y: self.pos.y,
            z: self.pos.z + self.heading.1 * distance,
        }
    }
}

/// The approach must reach beyond the smooth model's minimum turn distance.
pub(super) fn arrival(db: &ContentDb, def: ContentKey, authored: bool) -> Fixed {
    if authored || mining_range(db, def, sta_content::resources::DILITHIUM as u8).is_some() {
        let turn_gap = db
            .unit(def)
            .map_or(Fixed::ZERO, |d| d.movement.too_close_to_turn);
        Fixed::from_int(DOCK_ARRIVE).max(turn_gap + Fixed::from_int(10))
    } else {
        reach()
    }
}

pub(super) fn span(db: &ContentDb, def: ContentKey, authored: bool) -> Fixed {
    let radius = db.unit(def).map_or(Fixed::ZERO, sta_content::UnitDef::class_radius);
    // Native queue positions accumulate ship diameters. Keep a wider gap
    // when a smooth mover would otherwise stall or enter the next slot.
    (radius + Fixed::from_int(10)).max(arrival(db, def, authored)) * Fixed::from_int(2)
}

fn turn(h: (Fixed, Fixed), v: (Fixed, Fixed)) -> (Fixed, Fixed) {
    (h.1 * v.0 + h.0 * v.1, h.1 * v.1 - h.0 * v.0)
}

/// Stock transfer interfaces expose positive rates for the cargo they take.
pub(super) fn rate(
    db: &ContentDb,
    station: &Entity,
    miner: &Entity,
    cargo: u8,
    fallback: Fixed,
) -> Option<Fixed> {
    if station.id == miner.id
        || station.owner != miner.owner
        || station.hull[0] <= Fixed::ZERO
        || station.flags.contains(UnitFlags::DYING)
        || station.progress.is_some_and(|p| p < Fixed::ONE)
    {
        return None;
    }
    let def = db.unit(station.def)?;
    let orbital_stations_take_freight = match db.profile() {
        Profile::Native => true, // ours, for the economy fixtures
        // S: Armada I reads the transfer interface on `mining` alone, Armada II's class has none.
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
    };
    if !def.receives_freight_in(db.profile()) && !(orbital_stations_take_freight && def.class.0 == "p_mining") {
        return None;
    }
    let Some(rates) = def.freight_transfer else {
        // Programmatically constructed stations retain their synthetic transfer rate.
        return Some(fallback);
    };
    let authored = *rates.get(usize::from(cargo))?;
    (authored > Fixed::ZERO).then(|| per_tick(authored).max(Fixed::from_bits(1)))
}

/// What decides which stations a freighter may head for.
#[derive(Clone, Copy)]
pub(super) struct DropOffs<'a> {
    /// The rate of a station whose data gives none.
    pub fallback: Fixed,
    /// [`crate::Sim::stations_closed_to_freight`].
    pub closed: &'a [EntityId],
}

impl DropOffs<'_> {
    /// Whether `miner` may head for `station` with a load of `cargo`.
    pub(super) fn takes(&self, db: &ContentDb, station: &Entity, miner: &Entity, cargo: u8) -> bool {
        !self.closed.contains(&station.id) && rate(db, station, miner, cargo, self.fallback).is_some()
    }
}

impl crate::Sim {
    /// The stations no freighter heads for: derelict, being decommissioned or under a timed takeover. Armada II family:
    /// S; Armada I: inferred from it; Native: ours. One already being unloaded there goes on, unless the station is
    /// derelict.
    pub(crate) fn stations_closed_to_freight(&self) -> Vec<EntityId> {
        self.units.iter().filter(|s| {
            s.kind == crate::world::EntityKind::Station
                && (self.is_derelict(s.id) == Some(true)
                    || self.recycles.job_of(s.id).is_some()
                    || self.specials.temporarily_controlled_by(s, self.clock).is_some())
        }).map(|s| s.id).collect()
    }
}

impl Economy {
    pub(crate) fn guiding_miner(&self, id: EntityId) -> bool {
        self.docks.get(id).is_some_and(|ticket| ticket.motion.is_some())
    }

    pub(crate) fn freight_motions(&self) -> Vec<(EntityId, DockMotion)> {
        self.docks.iter().filter_map(|(id, ticket)| Some((id, ticket.motion?))).collect()
    }

    pub(crate) fn restore_freight_motions(&mut self, rows: Vec<(EntityId, DockMotion)>) -> Option<()> {
        for (id, motion) in rows {
            let ticket = self.docks.get_mut(id)?;
            let miner = self.miners.get(id)?;
            ticket.joined?;
            let valid = match motion {
                DockMotion::Aligning { t, .. } => miner.phase == Phase::ToDock && (Fixed::ZERO..Fixed::ONE).contains(&t),
                DockMotion::Leaving => miner.phase == Phase::Unloading && miner.cargo == Fixed::ZERO,
                DockMotion::Docked => miner.phase == Phase::Unloading,
                DockMotion::Launching { .. } => false,
            };
            if !valid || ticket.motion.is_some() { return None; }
            ticket.motion = Some(motion);
        }
        Some(())
    }

    /// Only a freighter's assigned facility is passable during docking.
    pub(crate) fn collision_dock_of(&self, id: EntityId) -> Option<EntityId> {
        self.docks.get(id).map(|ticket| ticket.station).or_else(|| self.trade_dock_of(id))
    }

    /// Whether any station would take freighter `id`'s cargo of `cargo` now (the same test as
    /// [`Self::destination`], without choosing or booking one).
    pub(super) fn has_drop_off(&self, db: &ContentDb, units: &Entities, id: EntityId, cargo: u8, drop_offs: DropOffs<'_>) -> bool {
        units.get(id).is_some_and(|miner| units.iter().any(|s| drop_offs.takes(db, s, miner, cargo)))
    }

    pub(super) fn destination(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        id: EntityId,
        cargo: u8,
        drop_offs: DropOffs<'_>,
        dying_ok: bool,
    ) -> Option<Ticket> {
        let miner = units.get(id)?;
        // A remembered station that takes the load wins over the nearest; one that does not is
        // forgotten. Roots' step with no node still heads for a dying one (`remembered`).
        let load = self.miners.get(id).map_or(Fixed::ZERO, |m| m.cargo);
        if let Some(remembered) = self.remembered_of(id) {
            match self.memory(db, units, id, cargo, load, drop_offs) {
                super::remembered::Memory::Valid => return Some(self.book(id, remembered)),
                super::remembered::Memory::Dying if dying_ok => return Some(self.book(id, remembered)),
                super::remembered::Memory::Invalid => self.forget_station(id),
                _ => {}
            }
        }
        if let Some(ticket) = self.docks.get(id).copied() {
            if units.get(ticket.station).is_some_and(|s| drop_offs.takes(db, s, miner, cargo)) {
                return Some(ticket);
            }
            self.docks.remove(id);
        }
        let speed = miner.stats.max_speed.max(Fixed::ONE);
        let station = units
            .iter()
            .filter(|s| drop_offs.takes(db, s, miner, cargo))
            .min_by_key(|s| {
                let waiting = self
                    .docks
                    .iter()
                    .filter(|&(other, ticket)| {
                        ticket.station == s.id
                            && ticket.joined.is_some()
                            && self
                                .miners
                                .get(other)
                                .is_some_and(|m| m.phase == Phase::ToDock)
                    })
                    .count();
                // Stock estimates travel between the bounding spheres and
                // adds five seconds per queued freighter.
                let cost = surface_gap(db, miner, s) / speed
                    + Fixed::from_int(5) * Fixed::from_int(waiting.min(32767) as i32);
                (cost, s.id)
            })?;
        let ticket = Ticket {
            station: station.id,
            joined: None,
            motion: None,
        };
        self.docks.insert(id, ticket);
        Some(ticket)
    }

    /// The ticket of `id` for `station`: the one it holds there, else a fresh one.
    fn book(&mut self, id: EntityId, station: EntityId) -> Ticket {
        match self.docks.get(id).copied() {
            Some(ticket) if ticket.station == station => ticket,
            _ => {
                let ticket = Ticket { station, joined: None, motion: None };
                self.docks.insert(id, ticket);
                ticket
            }
        }
    }

    pub(super) fn queue_ahead(
        &self,
        id: EntityId,
        at: Ticket,
    ) -> impl Iterator<Item = EntityId> + '_ {
        self.docks
            .iter()
            .filter(move |&(other, ticket)| {
                other != id
                    && ticket.station == at.station
                    && self
                        .miners
                        .get(other)
                        .is_some_and(|m| m.phase == Phase::ToDock)
                    && ticket.joined.is_some_and(|joined| {
                        at.joined.is_none_or(|ours| (joined, other) < (ours, id))
                    })
            })
            .map(|(other, _)| other)
    }

    /// Craft that have arrived at a transfer berth's line (their ticket is joined) and not left it, mining or
    /// trade, for [`crate::view::WorldView::dock_queued`].
    pub(crate) fn queued_at_berths<'a>(&'a self, units: &'a Entities) -> impl Iterator<Item = EntityId> + 'a {
        self.docks
            .iter()
            .filter(|(_, ticket)| ticket.joined.is_some())
            .map(|(id, _)| id)
            .chain(self.trade_queued())
            .filter(|id| units.contains(*id))
    }

    pub(crate) fn docked_stations(&self, units: &Entities) -> BTreeSet<EntityId> {
        self.unloading(units).map(|(_, station)| station).collect()
    }

    /// Each freighter or trader that loads or unloads at a station, with the station.
    pub(crate) fn craft_at_berths<'a>(&'a self, units: &'a Entities) -> impl Iterator<Item = (EntityId, EntityId)> + 'a {
        self.unloading(units).chain(self.loading_traders().filter(|&(craft, station)| units.contains(craft) && units.contains(station)))
    }

    /// Each freighter that unloads, with its station.
    fn unloading<'a>(&'a self, units: &'a Entities) -> impl Iterator<Item = (EntityId, EntityId)> + 'a {
        self.docks
            .iter()
            .filter(|&(id, ticket)| {
                self.miners
                    .get(id)
                    .is_some_and(|m| m.phase == Phase::Unloading)
                    && units.contains(id)
                    && units.contains(ticket.station)
            })
            .map(|(id, ticket)| (id, ticket.station))
    }

    pub(crate) fn remove_docks(&mut self, entity: EntityId) {
        self.docks.remove(entity);
        let gone: Vec<_> = self
            .docks
            .iter()
            .filter(|(_, ticket)| ticket.station == entity)
            .map(|(id, _)| id)
            .collect();
        for id in gone {
            self.docks.remove(id);
            if let Some(miner) = self
                .miners
                .get_mut(id)
                .filter(|m| m.phase == Phase::Unloading)
            {
                miner.phase = if miner.cargo > Fixed::ZERO {
                    Phase::ToDock
                } else if miner.node == EntityId::NONE {
                    Phase::Idle
                } else {
                    Phase::ToNode
                };
                miner.unloaded = Fixed::ZERO;
                self.announce.push(id);
            }
        }
    }

    /// The berth parts of the mission rows ([`crate::Sim::producer_rows`]): who holds each transfer
    /// berth and its line, the craft at the berth first, then the rest by the tick they joined.
    pub(crate) fn fill_berth_rows(&self, units: &Entities, rows: &mut BTreeMap<EntityId, ProducerRow>) {
        // (station, docked, joined, id): `docked` sorts first.
        let mut lines: Vec<(EntityId, bool, u64, EntityId)> = Vec::new();
        for (id, ticket) in self.docks.iter() {
            let phase = self.miners.get(id).map(|m| m.phase);
            let docked = phase == Some(Phase::Unloading);
            if let Some(joined) = ticket.joined.filter(|_| docked || phase == Some(Phase::ToDock)) {
                lines.push((ticket.station, !docked, joined, id));
            }
        }
        lines.extend(self.trade_lines());
        lines.retain(|&(station, _, _, id)| units.contains(station) && units.contains(id));
        lines.sort_unstable();
        for (station, waiting, _, id) in lines {
            let row = ProducerRow::entry(rows, station);
            if !waiting && row.docked.is_none() {
                row.docked = Some(id);
            }
            row.dock_line.push(id);
        }
        self.fill_trade_rows(units, rows);
    }

    pub(crate) fn dock_rows(&self) -> DockRec {
        let row = |(id, &Ticket { station, joined, motion: _ /* `freight_motions` */ }): (EntityId, &Ticket)| (id, station, joined);
        self.docks
            .iter()
            .map(row)
            .collect()
    }

    pub(crate) fn restore_docks(
        &mut self,
        rows: DockRec,
        units: &Entities,
        tick: u64,
    ) -> Option<()> {
        let mut occupied = BTreeSet::new();
        let rows = rows
            .into_iter()
            .map(|(id, station, joined)| {
                let phase = self.miners.get(id)?.phase;
                let miner = units.get(id)?;
                let home = units.get(station)?;
                (id != station
                    && miner.owner == home.owner
                    && matches!(phase, Phase::ToDock | Phase::Unloading)
                    && joined.is_none_or(|arrival| arrival <= tick)
                    && (phase != Phase::Unloading
                        || (joined.is_some() && occupied.insert(station))))
                .then_some((id, Ticket { station, joined, motion: None }))
            })
            .collect::<Option<Vec<_>>>()?;
        let docks = Table::from_rows(rows)?;
        if self
            .miners
            .iter()
            .any(|(id, m)| m.phase == Phase::Unloading && docks.get(id).is_none())
        {
            return None;
        }
        self.docks = docks;
        Some(())
    }
}
