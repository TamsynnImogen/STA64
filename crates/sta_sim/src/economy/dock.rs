//! One unloading berth per transfer station. Both the chosen receiver and
//! the time its approach queue was joined survive save and lockstep replay.

use std::collections::{BTreeMap, BTreeSet};

use sta_content::ContentDb;
use sta_core::{ContentKey, EntityId, Fixed, Vec3};

use super::{DOCK_ARRIVE, Economy, Phase, dist, mining_range, per_tick, reach};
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

pub(super) struct Berth {
    pub pos: Vec3,
    pub heading: (Fixed, Fixed),
    pub extent: Fixed,
    pub authored: bool,
}

impl Berth {
    pub(super) fn of(db: &ContentDb, station: &Entity) -> Self {
        let def = db.unit(station.def);
        let extent = def.map_or(Fixed::ZERO, |d| d.radius);
        let Some(point) = def
            .and_then(|d| d.dock.as_ref())
            .filter(|p| p.node.is_some())
        else {
            return Self {
                pos: station.pos,
                heading: station.heading,
                extent,
                authored: false,
            };
        };
        let (x, z) = turn(station.heading, point.offset);
        let heading = turn(station.heading, point.dir);
        // Armada I offsets the queue behind the node (executable, static).
        // Free ship placement still uses the node itself.
        let buffer = if db.profile() == sta_content::Profile::Sta1Classic {
            def.and_then(|d| d.stats.docking_buffer).unwrap_or(Fixed::from_int(70))
        } else { Fixed::ZERO };
        Self {
            pos: Vec3 {
                x: station.pos.x + x - heading.0 * buffer,
                y: station.pos.y + point.height,
                z: station.pos.z + z - heading.1 * buffer,
            },
            heading,
            extent,
            authored: true,
        }
    }

    /// The berth for one freighter. Armada I unloads alongside the station, never inside
    /// it: when the queue offset behind the node would leave the two hulls overlapping,
    /// the stop moves further back along the dock axis until they only touch. The node
    /// and offset are authored; the hull clearance is STA64's (interim, not measured).
    pub(super) fn for_craft(db: &ContentDb, station: &Entity, craft: ContentKey) -> Self {
        let mut berth = Self::of(db, station);
        if !berth.authored || db.profile() != sta_content::Profile::Sta1Classic {
            return berth;
        }
        let Some(radius) = db.unit(craft).map(|d| d.radius) else { return berth };
        let clear = berth.extent + radius;
        let (hx, hz) = berth.heading;
        let (ox, oz) = (berth.pos.x - station.pos.x, berth.pos.z - station.pos.z);
        // Distance d back along the axis with |o - h·d| = clear (h is a unit vector).
        let along = ox * hx + oz * hz;
        if ox * ox + oz * oz >= clear * clear {
            return berth;
        }
        let disc = along * along - (ox * ox + oz * oz) + clear * clear;
        if disc <= Fixed::ZERO {
            return berth;
        }
        let back = along + disc.sqrt();
        if back > Fixed::ZERO {
            berth.pos.x = berth.pos.x - hx * back;
            berth.pos.z = berth.pos.z - hz * back;
        }
        berth
    }

    /// Armada I freighters turn away from their berth under normal steering; the other
    /// profiles leave along the dock axis through the output plane (executable, static).
    pub(super) fn guided_exit(db: &ContentDb) -> bool {
        db.profile() != sta_content::Profile::Sta1Classic
    }

    /// Keep normal steering outside the station. Use the yard's guided motion for the
    /// last leg. Clearance includes the offset so even a recessed node clears the hull.
    /// The node is authored. The corridor length and motion for mining are interim.
    pub(super) fn corridor(&self, db: &ContentDb, ship: ContentKey, station: Vec3) -> Option<DockFrame> {
        if !self.authored || db.profile() == sta_content::Profile::Native {
            return None;
        }
        let width = span(db, ship, true);
        let clearance = dist(station, self.pos) + width;
        let craft = db.unit(ship)?;
        Some(DockFrame {
            entry: self.waiting_point(clearance),
            exit: self.along(self.extent + clearance),
            a1_limits: (db.profile() == sta_content::Profile::Sta1Classic).then(|| DockFrame::limits(craft)),
            heading: self.heading,
            point: self.pos,
        })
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
    if authored || mining_range(db, def, None).is_some() {
        let turn_gap = db
            .unit(def)
            .map_or(Fixed::ZERO, |d| d.movement.too_close_to_turn);
        Fixed::from_int(DOCK_ARRIVE).max(turn_gap + Fixed::from_int(10))
    } else {
        reach()
    }
}

pub(super) fn span(db: &ContentDb, def: ContentKey, authored: bool) -> Fixed {
    let radius = db.unit(def).map_or(Fixed::ZERO, |d| d.radius);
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
    // Orbital processors remain compatible with Native economy fixtures.
    // Armada II's PlanetMiningBase is a separate class without a transfer interface.
    if !def.receives_freight_in(db.profile())
        && !(db.profile() == sta_content::Profile::Native && def.class.0 == "p_mining")
    {
        return None;
    }
    let Some(rates) = def.freight_transfer else {
        // Programmatically constructed stations retain their synthetic transfer rate.
        return Some(fallback);
    };
    let authored = *rates.get(usize::from(cargo))?;
    (authored > Fixed::ZERO).then(|| per_tick(authored).max(Fixed::from_bits(1)))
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
    pub(super) fn has_drop_off(&self, db: &ContentDb, units: &Entities, id: EntityId, cargo: u8, fallback: Fixed) -> bool {
        units.get(id).is_some_and(|miner| units.iter().any(|s| rate(db, s, miner, cargo, fallback).is_some()))
    }

    pub(super) fn destination(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        id: EntityId,
        cargo: u8,
        fallback: Fixed,
        dying_ok: bool,
    ) -> Option<Ticket> {
        let miner = units.get(id)?;
        // A remembered station that takes the load wins over the nearest; one that does not is
        // forgotten. Roots' step with no node still heads for a dying one (`remembered`).
        let load = self.miners.get(id).map_or(Fixed::ZERO, |m| m.cargo);
        if let Some(remembered) = self.remembered_of(id) {
            match self.memory(db, units, id, cargo, load, fallback) {
                super::remembered::Memory::Valid => return Some(self.book(id, remembered)),
                super::remembered::Memory::Dying if dying_ok => return Some(self.book(id, remembered)),
                super::remembered::Memory::Invalid => self.forget_station(id),
                _ => {}
            }
        }
        if let Some(ticket) = self.docks.get(id).copied() {
            if units
                .get(ticket.station)
                .and_then(|s| rate(db, s, miner, cargo, fallback))
                .is_some()
            {
                return Some(ticket);
            }
            self.docks.remove(id);
        }
        let speed = miner.stats.max_speed.max(Fixed::ONE);
        let radius = db.unit(miner.def).map_or(Fixed::ZERO, |d| d.radius);
        let station = units
            .iter()
            .filter(|s| rate(db, s, miner, cargo, fallback).is_some())
            .min_by_key(|s| {
                let radius_station = db.unit(s.def).map_or(Fixed::ZERO, |d| d.radius);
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
                let cost = (dist(miner.pos, s.pos) - radius_station - radius) / speed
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
        self.docks
            .iter()
            .filter(|&(id, ticket)| {
                self.miners
                    .get(id)
                    .is_some_and(|m| m.phase == Phase::Unloading)
                    && units.contains(id)
                    && units.contains(ticket.station)
            })
            .map(|(_, ticket)| ticket.station)
            .collect()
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
        self.docks
            .iter()
            .map(|(id, ticket)| (id, ticket.station, ticket.joined))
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
