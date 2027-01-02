//! Armada II cargo routes and station exchanges. The station shares its
//! physical berth with regular freighters.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile, TradeStationDef};
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

use super::rules::scripts_work_with_cargo_ships;
use super::{Economy, dist, dock, per_tick, set_target};
use crate::attrs::Attrs;
use crate::command::{TradeAction, TradeResource};
use crate::view::{MissionCargoView, TradeDisplay, UnitFlags};
use crate::world::{Entities, Entity, Fnv, Table};
use crate::{Rng, Sim};

const LATINUM: u8 = 1;
pub(crate) const LOT: Fixed = Fixed::from_int(100);
pub(crate) const SALE_PRICE: Fixed = Fixed::from_int(70);
const BUY_PRICE: Fixed = Fixed::from_bits((1000i64 << 32) / 7);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Cargo {
    Goods {
        station: EntityId,
        origin: Vec3,
        value: Fixed,
    },
    Resource(TradeResource),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Hold {
    cargo: Cargo,
    amount: Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Route {
    Goods,
    Loading(TradeResource),
    Shipping(TradeResource),
    Visiting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    Unload,
    Load,
    Depart(Vec3),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Dock {
    station: EntityId,
    joined: Option<u64>,
    phase: Option<Phase>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Merchant {
    source: Option<EntityId>,
    destination: Option<EntityId>,
    route: Option<Route>,
    hold: Option<Hold>,
    dock: Option<Dock>,
}

pub(crate) type TradeRec = Vec<(EntityId, Merchant)>;

/// The latinum tally in a snapshot (#1445): `(from, to, amount bits)`, ascending.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LatinumTradedRec {
    pub version: u8,
    pub rows: Vec<(u8, u8, i64)>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct TradeDisplayRec {
    to: Option<PlayerId>,
    other: Vec<((PlayerId, PlayerId), [Fixed; 2])>,
}

fn can_show_trade_to(to: PlayerId) -> bool {
    to.is_player() && to != PlayerId(0)
}

fn operational(unit: &Entity) -> bool {
    unit.hull[0] > Fixed::ZERO
        && !unit.flags.contains(UnitFlags::DYING)
        && unit.progress.is_none_or(|p| p >= Fixed::ONE)
}

fn eligible(unit: &Entity) -> bool {
    unit.owner.is_player() && operational(unit)
}

#[derive(Clone, Copy)]
pub(crate) struct TradeRules<'a>(pub &'a ContentDb, pub &'a Attrs);

pub(crate) struct TradeStep<'a> {
    pub production: &'a crate::production::Production,
    pub bounds: Option<(Vec3, Vec3)>,
    pub ferengi: &'a crate::ferengi::Ferengi,
    pub tick: u64,
    /// The craft whose update is skipped this tick, ascending ([`crate::specials::Specials::update_skipped`]).
    pub paused: &'a [EntityId],
}

impl<'a> TradeRules<'a> {
    fn allows(self, unit: &Entity) -> bool {
        eligible(unit)
            && self
                .0
                .unit(unit.def)
                .is_some_and(|def| self.0.can_trade(self.1.race(unit.id).unwrap_or(&def.race)))
    }

    pub(crate) fn station(self, unit: &Entity) -> Option<&'a TradeStationDef> {
        if !self.allows(unit) {
            return None;
        }
        self.0.unit(unit.def)?.trade_station.as_ref()
    }
}

pub(super) fn capacity(db: &ContentDb, unit: &Entity) -> Option<Fixed> {
    let def = db.unit(unit.def)?;
    def.trade_cargo_capacity
}

fn sum(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(a.to_bits().saturating_add(b.to_bits()))
}

fn product(a: Fixed, b: Fixed) -> Fixed {
    let bits = (i128::from(a.to_bits()) * i128::from(b.to_bits())) >> 32;
    Fixed::from_bits(bits.clamp(0, i128::from(i64::MAX)) as i64)
}

fn spatial_distance(a: Vec3, b: Vec3) -> Fixed {
    let squared = [(a.x, b.x), (a.y, b.y), (a.z, b.z)]
        .into_iter()
        .map(|(a, b)| i128::from(a.to_bits()) - i128::from(b.to_bits()))
        .map(|delta| delta.unsigned_abs().saturating_pow(2))
        .fold(0u128, u128::saturating_add);
    Fixed::from_bits(squared.isqrt().min(i64::MAX as u128) as i64)
}

impl Merchant {
    pub(crate) fn has_route(&self) -> bool {
        self.route.is_some()
    }

    fn target(self) -> Option<EntityId> {
        match self.route? {
            Route::Goods => {
                let source = self.source?;
                let destination = self.destination?;
                if matches!(self.hold.map(|h| h.cargo), Some(Cargo::Goods { station, .. }) if station == source)
                {
                    Some(destination)
                } else {
                    Some(source)
                }
            }
            Route::Loading(_) => self.source,
            Route::Shipping(_) | Route::Visiting => self.destination,
        }
    }

    fn source(&mut self, station: EntityId) {
        self.source = Some(station);
        if self.destination == Some(station) {
            self.destination = None;
        }
    }

    fn destination(&mut self, station: EntityId) {
        self.destination = Some(station);
        if self.source == Some(station) {
            self.source = None;
        }
    }

    fn resume(&mut self) {
        if matches!(self.route, Some(Route::Loading(_))) {
            return;
        }
        if let Some(Hold {
            cargo: Cargo::Resource(resource),
            ..
        }) = self.hold
        {
            self.route = self.destination.map(|_| Route::Shipping(resource));
        } else {
            self.route = self.source.zip(self.destination).map(|_| Route::Goods);
        }
    }

    fn cargo_matches_route(self) -> bool {
        match (self.route, self.hold.map(|h| h.cargo)) {
            (None, _) | (Some(Route::Goods), None | Some(Cargo::Goods { .. })) => true,
            (Some(Route::Loading(_)), None) => true,
            (Some(Route::Visiting), Some(Cargo::Goods { .. })) => true,
            (Some(Route::Loading(res) | Route::Shipping(res)), Some(Cargo::Resource(held))) => {
                res == held
            }
            _ => false,
        }
    }

    fn stop(&mut self) {
        self.route = None;
        self.dock = None;
    }
}

impl Sim {
    /// Roots: a cargo ship leaving a gate's exit queue takes up the trade route it has set (read
    /// from the executable, static). False when it has none to take up.
    pub(crate) fn resume_trade_route(&mut self, id: EntityId) -> bool {
        let Some(mut trader) = self.economy.traders.get(id).copied() else { return false };
        trader.resume();
        if trader.route.is_none() {
            return false;
        }
        self.movement.clear(id);
        set_target(&mut self.units, id, None);
        trader.dock = None;
        self.economy.traders.insert(id, trader);
        true
    }

    /// `LoadCargoShip` fills the hold directly without debiting the team or issuing a move.
    pub(crate) fn load_script_trade_cargo(&mut self, id: EntityId, resource: TradeResource) -> bool {
        let Some(db) = self.content.as_deref().filter(|db| scripts_work_with_cargo_ships(db.profile())) else { return false };
        let Some(ship) = self.units.get(id).filter(|ship| operational(ship)
            && db.unit(ship.def).is_some_and(|def| def.class.0 == "cargo_ship")) else { return false };
        let Some(amount) = capacity(db, ship).filter(|&amount| amount > Fixed::ZERO) else { return false };
        let mut trade = self.economy.traders.get(id).copied().unwrap_or_default();
        trade.hold = Some(Hold { cargo: Cargo::Resource(resource), amount });
        match trade.route {
            Some(Route::Loading(_)) => trade.route = Some(Route::Loading(resource)),
            Some(Route::Shipping(_)) => trade.route = Some(Route::Shipping(resource)),
            Some(Route::Goods | Route::Visiting) => {
                trade.route = trade.destination.map(|_| Route::Shipping(resource));
                trade.dock = None;
            }
            None => {}
        }
        self.economy.traders.insert(id, trade);
        true
    }

    pub(crate) fn mission_cargo_view(&self) -> MissionCargoView {
        let Some(db) = self.content.as_deref() else { return MissionCargoView::default() };
        let cargo_ships = scripts_work_with_cargo_ships(db.profile());
        let script_rows = MissionCargoView {
            nodes: self.economy.node_amounts(db, &self.units),
            cargo_ships: self.economy.cargo_ship_rows(db, &self.units),
            colony_ships: self.colonies.ship_views(),
            ..Default::default()
        };
        if !cargo_ships && !db.features().a1_compat { return script_rows; }
        let mut view = MissionCargoView { holds: self.cargo_view(), ..script_rows };
        if cargo_ships {
            for row in &view.holds {
                let id = row.entity;
                let Some(unit) = self.units.get(id).filter(|unit| operational(unit)
                    && db.unit(unit.def).is_some_and(|def| def.class.0 == "cargo_ship")) else { continue };
                if unit.target.is_none() && self.scripted.job(id).is_none() && self.weapons.attack_of(id).is_none()
                    && !self.economy.trading(id) && self.repairs.yard_of(id).is_none()
                    && self.recycles.job_of(id).is_none() && !self.wormhole_transit.in_transit(id)
                {
                    view.stopped_cargo_ships.push(id);
                }
                if row.capacity > Fixed::ZERO && row.amount == row.capacity
                    && self.economy.traders.get(id).and_then(|trade| trade.hold).is_some_and(|hold| matches!(hold.cargo, Cargo::Resource(_)))
                {
                    view.full_resource_holds.push(id);
                }
            }
        }
        view
    }

    /// Armada II credits one lot and charges that lot divided by the yard's
    /// authored exchange rate (read from the executable, static).
    pub(crate) fn recycle_resources(&mut self, player: PlayerId, ids: &[EntityId], from: TradeResource) -> bool {
        let (from, to) = match from {
            TradeResource::Dilithium => (TradeResource::Dilithium, TradeResource::Metal),
            TradeResource::Metal => (TradeResource::Metal, TradeResource::Dilithium),
            _ => return false,
        };
        let Some(db) = self.content.as_deref() else { return false };
        let mut accepted = false;
        for id in ids.iter().copied().collect::<BTreeSet<_>>() {
            let Some(unit) = self.units.get(id).filter(|u| {
                eligible(u) && u.kind == crate::world::EntityKind::Station
                    && (!player.is_player() || player == u.owner)
            }) else { continue };
            let Some(rate) = db.unit(unit.def).and_then(|def| def.repair.recycle_exchange_rate) else { continue };
            if rate <= Fixed::ZERO { continue; }
            let bits = (i128::from(LOT.to_bits()) << 32) / i128::from(rate.to_bits());
            let Ok(bits) = i64::try_from(bits) else { continue };
            let cost = Fixed::from_bits(bits);
            let (from, to) = (from.stock_slot().expect("stock resource"), to.stock_slot().expect("stock resource"));
            if self.economy.spend(unit.owner, from, cost) {
                self.economy.credit_stock(Some(db), unit.owner, to, LOT);
                accepted = true;
            }
        }
        accepted
    }

    pub(crate) fn order_trade(
        &mut self,
        player: PlayerId,
        ids: &[EntityId],
        action: TradeAction,
    ) -> bool {
        let Some(db) = self.content.clone() else {
            return false;
        };
        let rules = TradeRules(&db, &self.attrs);
        let actors: Vec<_> = ids
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|&id| {
                self.units.get(id).is_some_and(|u| {
                    rules.allows(u)
                        && (!player.is_player() || u.owner == player)
                        && !self.production.is_welding(id)
                })
            })
            .collect();
        if let TradeAction::Buy(resource) | TradeAction::Sell(resource) = action {
            let Some(station) = actors
                .iter()
                .filter_map(|&id| self.units.get(id))
                .find(|u| rules.station(u).is_some())
            else {
                return false;
            };
            // One click trades one lot, even when several stations were selected.
            return self.economy.exchange(
                &db,
                station.owner,
                resource,
                matches!(action, TradeAction::Buy(_)),
            );
        }
        let endpoint = match action {
            TradeAction::Source(id) | TradeAction::Destination(id) | TradeAction::Auto(id)
            | TradeAction::LoadAt { station: id, .. } => {
                let Some(station) = self.units.get(id).filter(|u| rules.station(u).is_some())
                else {
                    return false;
                };
                Some(station.id)
            }
            _ => None,
        };

        let mut accepted = false;
        let mut redirected = Vec::new();
        for id in actors {
            let ship = self.units.get(id).expect("validated actor");
            if !ship.orderable()
                || capacity(&db, ship).is_none_or(|max| max <= Fixed::ZERO)
                || endpoint == Some(id)
            {
                continue;
            }
            let mut trader = self.economy.traders.get(id).copied().unwrap_or_default();
            let was_active = trader.route.is_some();
            let action = match action {
                TradeAction::Auto(station) => {
                    if matches!(trader.hold.map(|h| h.cargo), Some(Cargo::Resource(_))) {
                        TradeAction::Destination(station)
                    } else if trader.source.is_none() {
                        TradeAction::Source(station)
                    } else if trader.source == Some(station) && trader.destination.is_none() {
                        continue;
                    } else {
                        TradeAction::Destination(station)
                    }
                }
                explicit => explicit,
            };
            match action {
                TradeAction::Source(station) => {
                    trader.source(station);
                    trader.resume();
                }
                TradeAction::Destination(station) => {
                    trader.destination(station);
                    // An early destination stays set while the ship loads.
                    trader.resume();
                }
                TradeAction::Load(resource) => {
                    let source = trader
                        .source
                        .and_then(|id| self.units.get(id))
                        .filter(|u| rules.station(u).is_some())
                        .or_else(|| {
                            self.units
                                .iter()
                                .filter(|u| u.owner == ship.owner && rules.station(u).is_some())
                                .min_by_key(|u| (spatial_distance(ship.pos, u.pos), u.id))
                        });
                    let Some(source) = source else { continue };
                    match trader.hold {
                        Some(Hold {
                            cargo: Cargo::Resource(held),
                            ..
                        }) if resource != held => continue,
                        // Armada II starts a shipment by clearing its old goods.
                        Some(Hold {
                            cargo: Cargo::Goods { .. },
                            ..
                        }) => trader.hold = None,
                        _ => {}
                    }
                    trader.source(source.id);
                    trader.destination = None;
                    trader.route = Some(Route::Loading(resource));
                }
                TradeAction::LoadAt { station, resource } => {
                    // CargoShipProcess ignores a second load command until it
                    // finishes the active resource trip. A fresh command clears
                    // the previous cargo and uses the station supplied by the script.
                    if matches!(trader.route, Some(Route::Loading(_) | Route::Shipping(_))) {
                        accepted = true;
                        continue;
                    }
                    trader.hold = None;
                    trader.source(station);
                    trader.destination = None;
                    trader.route = Some(Route::Loading(resource));
                }
                _ => unreachable!("station action or context endpoint handled above"),
            }
            accepted = true;
            if trader.route.is_some() || was_active {
                redirected.push((id, trader));
            } else {
                self.economy.traders.insert(id, trader);
            }
        }
        let taken: Vec<_> = redirected.iter().map(|(id, _)| *id).collect();
        self.clear_scripted(player, &taken);
        self.weapons.stop_attack(&self.units, player, &taken);
        self.economy.cancel(self.content.as_deref(), &self.units, player, &taken);
        for (id, mut trader) in redirected {
            // The route replaces a yard trip and a recycling, like any order that sends the ship somewhere else.
            self.leave_yard_line(id);
            self.recycles.end(id);
            self.approach_warp.remove(id);
            self.watchdog.remove(id);
            self.movement.clear(id);
            set_target(&mut self.units, id, None);
            trader.dock = None;
            self.economy.traders.insert(id, trader);
        }
        accepted
    }
}

impl Economy {
    fn exchange(&mut self, db: &ContentDb, player: PlayerId, resource: TradeResource, buy: bool) -> bool {
        let slot = match resource {
            TradeResource::Dilithium => 0,
            TradeResource::Metal => 2,
            _ => return false,
        };
        let (debit, price, credit, amount) = if buy {
            (LATINUM, BUY_PRICE, slot, LOT)
        } else {
            (slot, LOT, LATINUM, SALE_PRICE)
        };
        if !self.spend(player, debit, price) {
            return false;
        }
        self.credit(db, player, credit, amount);
        true
    }

    fn credit(&mut self, db: &ContentDb, player: PlayerId, stock: u8, amount: Fixed) {
        if amount > Fixed::ZERO {
            self.credit_stock(Some(db), player, stock, amount);
        }
    }

    fn load_resource(&mut self, player: PlayerId, resource: TradeResource, amount: Fixed) -> Fixed {
        let Some(stock) = resource.stock_slot() else {
            return self.withdraw_crew(player, amount);
        };
        let Some(i) = self.stock.binary_search_by_key(&player, |r| r.0).ok() else {
            return Fixed::ZERO;
        };
        let slot = &mut self.stock[i].1[usize::from(stock)];
        let taken = amount.min((*slot).max(Fixed::ZERO));
        *slot = *slot - taken;
        taken
    }

    fn unload_resource(&mut self, db: &ContentDb, player: PlayerId, resource: TradeResource, amount: Fixed) {
        if let Some(stock) = resource.stock_slot() {
            self.credit(db, player, stock, amount);
        } else {
            let crew = sum(self.crew_of(player).unwrap_or_default(), amount);
            self.set_personnel(player, Some(crew), self.officer_base(player));
        }
    }

    fn pay_goods(
        &mut self,
        db: &ContentDb,
        ship: &Entity,
        station: &Entity,
        units: &Entities,
        cargo: Cargo,
        share: Fixed,
    ) {
        let Cargo::Goods {
            station: source,
            origin,
            value,
        } = cargo
        else {
            return;
        };
        if source == station.id {
            return;
        }
        // CargoShip::mGetCargoProfit uses pickup-to-dock distance, with
        // reductions for proximity and for two stations of the same owner.
        let distance = spatial_distance(origin, station.pos);
        let base = (i128::from(distance.to_bits()) + (5i128 << 32)) / (10i128 << 32);
        let mut profit = Fixed::from_int(base as i32);
        if distance < Fixed::from_int(1300) {
            profit = profit / Fixed::from_int(10);
        } else if distance < Fixed::from_int(3200) {
            profit = profit / Fixed::from_int(5);
        }
        if units
            .get(source)
            .is_some_and(|source| eligible(source) && source.owner == station.owner)
        {
            profit = profit / Fixed::from_int(10);
        }
        let profit = product(profit, value);
        let commission = product(profit, share).min(profit);
        if ship.owner.is_player() {
            self.credit(db, ship.owner, LATINUM, profit - commission);
        }
        self.credit(db, station.owner, LATINUM, commission);
    }

    pub(super) fn suspend_trade(&mut self, id: EntityId) {
        if let Some(trader) = self.traders.get_mut(id) {
            trader.stop();
        }
    }

    pub(super) fn trade_queue_ahead(
        &self,
        id: EntityId,
        ticket: dock::Ticket,
    ) -> impl Iterator<Item = EntityId> + '_ {
        self.traders.iter().filter_map(move |(other, trader)| {
            let dock = trader.dock?;
            let joined = dock.joined?;
            (other != id
                && dock.station == ticket.station
                && dock.phase.is_none()
                && ticket
                    .joined
                    .is_none_or(|ours| (joined, other) < (ours, id)))
            .then_some(other)
        })
    }

    pub(crate) fn trading(&self, id: EntityId) -> bool {
        self.traders.get(id).is_some_and(|trader| trader.route.is_some() || trader.dock.is_some())
    }

    /// The key of the goods in each freighter's hold, ascending id (see `script_fields`).
    pub(crate) fn hauled_rows(&self) -> Vec<(EntityId, String)> {
        self.hauled.iter().filter(|(id, _)| self.holds_goods(**id)).map(|(&id, key)| (id, key.clone())).collect()
    }

    fn holds_goods(&self, id: EntityId) -> bool {
        self.traders.get(id).and_then(|t| t.hold).is_some_and(|h| matches!(h.cargo, Cargo::Goods { .. }))
    }

    /// Goods keys of holds that are empty of goods, or of ships that are gone, go.
    pub(crate) fn retain_hauled(&mut self, units: &Entities) {
        if self.hauled.is_empty() {
            return;
        }
        let keep: Vec<EntityId> = self.hauled.keys().copied().filter(|&id| units.contains(id) && self.holds_goods(id)).collect();
        self.hauled.retain(|id, _| keep.contains(id));
    }

    pub(crate) fn restore_hauled(&mut self, rows: Vec<(EntityId, String)>) {
        self.hauled = rows.into_iter().collect();
    }

    /// Every cargo ship's route and hold, ascending id (mission scripts).
    pub(crate) fn cargo_ship_rows(&self, db: &ContentDb, units: &Entities) -> Vec<crate::view::CargoShipRow> {
        units.iter().filter(|u| db.unit(u.def).is_some_and(|d| d.class.0 == "cargo_ship")).map(|u| {
            let m = self.traders.get(u.id).copied().unwrap_or_default();
            crate::view::CargoShipRow {
                id: u.id,
                start: m.source,
                goal: m.destination,
                trading: m.route == Some(Route::Goods),
                next: match m.route {
                    Some(Route::Loading(r) | Route::Shipping(r)) => Some(r),
                    _ => None,
                },
                hold: m.hold.map(|h| crate::view::CargoHoldRow {
                    amount: h.amount,
                    resource: match h.cargo {
                        Cargo::Resource(r) => Some(r),
                        Cargo::Goods { .. } => None,
                    },
                    goods: match h.cargo {
                        Cargo::Goods { station, value, .. } => Some((station, value)),
                        Cargo::Resource(_) => None,
                    },
                }),
            }
        }).collect()
    }

    pub(crate) fn ferengi_visiting(&self, station: EntityId) -> bool {
        self.traders.iter().any(|(_, trader)| trader.route == Some(Route::Visiting) && trader.destination == Some(station))
    }

    /// Sends the unowned trader `id` to `station` with goods from `home`.
    pub(crate) fn dispatch_ferengi(&mut self, db: &ContentDb, units: &Entities, id: EntityId, station: EntityId, home: Vec3) -> bool {
        let Some(ship) = units.get(id) else { return false };
        let Some(amount) = capacity(db, ship).filter(|&amount| amount > Fixed::ZERO) else { return false };
        self.hauled.remove(&id);
        self.traders.insert(id, Merchant {
            destination: Some(station),
            route: Some(Route::Visiting),
            hold: Some(Hold {
                cargo: Cargo::Goods { station: id, origin: home, value: Fixed::ONE },
                amount,
            }),
            ..Merchant::default()
        });
        true
    }

    /// Whether `id` flies to its node or station, or trades: a leg whose target the economy sets every tick.
    pub(crate) fn on_freight_leg(&self, id: EntityId) -> bool {
        self.trading(id)
            || self.miners.get(id).is_some_and(|m| matches!(m.phase, super::Phase::ToNode | super::Phase::ToDock)) && !self.guiding_miner(id)
    }

    /// An unowned trader is back home, its hold empty.
    pub(crate) fn end_visit(&mut self, id: EntityId) {
        self.traders.remove(id);
    }

    /// Traders in a berth line for [`Economy::fill_berth_rows`]: `(station, waiting, joined, id)`.
    /// A visit that ended in the last step still counts as docked; from the next one the berth
    /// reads empty, although STA64 keeps it for the trader until that has flown clear.
    pub(super) fn trade_lines(&self) -> impl Iterator<Item = (EntityId, bool, u64, EntityId)> + '_ {
        let docked = self.traders.iter().filter_map(|(id, trader)| {
            let dock = trader.dock.filter(|dock| !matches!(dock.phase, Some(Phase::Depart(_))))?;
            Some((dock.station, dock.phase.is_none(), dock.joined?, id))
        });
        docked.chain(self.trade_exits.iter().map(|&(station, trader)| (station, false, 0, trader)))
    }

    /// The visits that ended in the last step, `(station, trader)`, for a snapshot.
    pub(crate) fn trade_exit_rows(&self) -> &[(EntityId, EntityId)] {
        &self.trade_exits
    }

    /// `None` unless each row names two units in the match, the traders ascending.
    pub(crate) fn restore_trade_exits(&mut self, rows: Vec<(EntityId, EntityId)>, units: &Entities) -> Option<()> {
        if rows.windows(2).any(|w| w[0].1 >= w[1].1)
            || !rows.iter().all(|&(station, trader)| units.contains(station) && units.contains(trader))
        {
            return None;
        }
        self.trade_exits = rows;
        Some(())
    }

    /// The trade parts of the mission rows: the phase of the trader holding a trade berth (the
    /// engine's docking state, read from the executable, static: 1 load, 2 unload, 3 for one
    /// update as the visit ends; 0 otherwise) and the Ferengi trader each station awaits, from
    /// its dispatch until its unloading is done.
    pub(super) fn fill_trade_rows(&self, units: &Entities, rows: &mut BTreeMap<EntityId, crate::view::ProducerRow>) {
        for (id, trader) in self.traders.iter() {
            if !units.contains(id) {
                continue;
            }
            if let Some(dock) = trader.dock.filter(|d| units.contains(d.station)) {
                let state = match dock.phase {
                    Some(Phase::Load) => 1,
                    Some(Phase::Unload) => 2,
                    Some(Phase::Depart(_)) | None => 0,
                };
                if state != 0 {
                    crate::view::ProducerRow::entry(rows, dock.station).docking_state = state;
                }
            }
            if let Some(station) = trader.destination.filter(|&s| trader.route == Some(Route::Visiting) && units.contains(s)) {
                crate::view::ProducerRow::entry(rows, station).ferengi.get_or_insert(id);
            }
        }
        for &(station, trader) in &self.trade_exits {
            if units.contains(station) && units.contains(trader) {
                crate::view::ProducerRow::entry(rows, station).docking_state = 3;
            }
        }
    }

    /// Traders that have arrived at their trade berth's line or hold the berth.
    pub(super) fn trade_queued(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.traders.iter().filter(|(_, trader)| trader.dock.is_some_and(|dock| dock.joined.is_some() || dock.phase.is_some())).map(|(id, _)| id)
    }

    /// Only the ship's current dock stops being an obstacle while approaching.
    pub(crate) fn trade_dock_of(&self, id: EntityId) -> Option<EntityId> {
        self.traders.get(id)?.dock.map(|dock| dock.station)
    }

    /// Each trader that loads or unloads at its berth, with the station.
    pub(super) fn loading_traders(&self) -> impl Iterator<Item = (EntityId, EntityId)> + '_ {
        self.traders.iter().filter_map(|(id, trader)| {
            let dock = trader.dock?;
            matches!(dock.phase, Some(Phase::Unload | Phase::Load)).then_some((id, dock.station))
        })
    }

    pub(super) fn trade_berths(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.traders.iter().filter_map(|(_, trader)| {
            let dock = trader.dock?;
            dock.phase.map(|_| dock.station)
        })
    }

    pub(crate) fn step_trade(
        &mut self,
        units: &mut Entities,
        rules: TradeRules<'_>,
        step: TradeStep<'_>,
        rng: &mut Rng,
    ) {
        self.trade_exits.clear();
        if self.traders.is_empty() {
            return;
        }
        let mut occupied = self.docked_stations(units);
        occupied.extend(self.trade_berths());
        let ids: Vec<_> = self
            .traders
            .iter()
            .filter(|(id, _)| step.paused.binary_search(id).is_err())
            .filter(|(_, t)| t.route.is_some() || matches!(t.dock.and_then(|d| d.phase), Some(Phase::Depart(_))))
            .map(|(id, _)| id)
            .collect();
        for id in ids {
            let mut trader = *self.traders.get(id).expect("existing trade row");
            self.step_merchant(units, rules, rng, (&step, id), &mut trader, &mut occupied);
            self.traders.insert(id, trader);
        }
    }

    fn step_merchant(
        &mut self,
        units: &mut Entities,
        rules: TradeRules<'_>,
        rng: &mut Rng,
        (step, id): (&TradeStep<'_>, EntityId),
        trader: &mut Merchant,
        occupied: &mut BTreeSet<EntityId>,
    ) {
        let tick = step.tick;
        let target = trader
            .dock
            .filter(|d| d.phase.is_some())
            .map(|d| d.station)
            .or_else(|| trader.target());
        let db = rules.0;
        let Some(ship) = units.get(id) else { return };
        let Some(max) = capacity(db, ship).filter(|&c| c > Fixed::ZERO && (rules.allows(ship)
            || (operational(ship) && crate::ferengi::has_role(db, ship, sta_content::def::FerengiRole::Trader))))
        else {
            trader.stop();
            set_target(units, id, None);
            return;
        };
        let Some((station, def)) = target.and_then(|id| {
            let station = units.get(id)?;
            Some((station, rules.station(station)?))
        }) else {
            trader.stop();
            set_target(units, id, None);
            return;
        };

        let berth = dock::Berth::of(db, station);
        let mut dock = trader
            .dock
            .filter(|d| d.station == station.id)
            .unwrap_or(Dock {
                station: station.id,
                joined: None,
                phase: None,
            });
        if let Some(Phase::Depart(goal)) = dock.phase {
            // The flight can end short of its goal, which rocks may cover (`Sim::steer_around`, the planner, the
            // stuck-order watch): the ship then has no target left. A new order or a capture ends the departure itself;
            // a ship that lost its engines has no target either, and flies on once they work again.
            let flying = ship.target.is_some() || !ship.mobile();
            // An unowned trader flies home, far off: clear of the station it frees the berth and flies on.
            let radius = |unit: &Entity| db.unit(unit.def).map_or(Fixed::ZERO, |d| d.radius);
            if crate::ferengi::has_role(db, ship, sta_content::def::FerengiRole::Trader)
                && dist(ship.pos, station.pos) > radius(station) + radius(ship)
            {
                trader.dock = None;
                return;
            }
            if flying && dist(ship.pos, goal) > dock::arrival(db, ship.def, berth.authored) {
                set_target(units, id, Some(goal));
                return;
            }
            trader.dock = None;
            set_target(units, id, None);
            return;
        }
        if dock.phase.is_none() {
            let turn = super::dock::Ticket {
                station: station.id,
                joined: dock.joined.or(Some(tick)),
                motion: None,
            };
            let ahead = self
                .trade_queue_ahead(id, turn)
                .chain(self.queue_ahead(id, turn))
                .filter_map(|other| units.get(other))
                .map(|other| super::dock::span(db, other.def, berth.authored))
                .fold(Fixed::ZERO, sum);
            let arrival = dock::arrival(db, ship.def, berth.authored);
            let berth_range = if berth.authored {
                arrival
            } else {
                arrival + berth.extent
            };
            let open = !occupied.contains(&station.id) && ahead == Fixed::ZERO;
            let queue_span = dock::span(db, ship.def, berth.authored);
            let waiting = berth.waiting_point(sum(ahead, queue_span));
            let goal = if open { berth.pos } else { waiting };
            // A place in the line under another station: touching that station is having arrived, as for freighters.
            let covered = !open && crate::avoid::stopped_at_station_over(db, units, ship, goal, station.id, arrival);
            if dock.joined.is_none()
                && (dist(ship.pos, berth.pos) <= berth.extent + queue_span * Fixed::from_int(2)
                    || dist(ship.pos, waiting) <= arrival
                    || covered)
            {
                dock.joined = Some(tick);
            }
            if !open || dist(ship.pos, berth.pos) > berth_range {
                trader.dock = Some(dock);
                set_target(units, id, (!covered && dist(ship.pos, goal) > arrival).then_some(goal));
                return;
            }
            occupied.insert(station.id);
            dock.joined.get_or_insert(tick);
            dock.phase = Some(match trader.route {
                Some(Route::Shipping(_) | Route::Visiting) => Phase::Unload,
                Some(Route::Goods) if trader.hold.is_some() => Phase::Unload,
                _ => Phase::Load,
            });
        }

        let rate = per_tick(def.transfer_rate).max(Fixed::from_bits(1));
        let route = trader.route.expect("active merchant");
        let station_pos = station.pos;
        let station_id = station.id;
        let owner = station.owner;
        let ship_owner = ship.owner;
        match dock.phase.expect("docked merchant") {
            Phase::Depart(_) => unreachable!("departure handled above"),
            Phase::Unload => {
                if let Some(hold) = &mut trader.hold {
                    let amount = hold.amount.min(rate);
                    hold.amount = hold.amount - amount;
                    match hold.cargo {
                        Cargo::Goods { .. } if hold.amount == Fixed::ZERO => {
                            self.pay_goods(db, ship, station, units, hold.cargo, def.profit_share);
                        }
                        Cargo::Resource(resource) => {
                            self.unload_resource(db, owner, resource, amount);
                            if resource == TradeResource::Latinum {
                                self.register_latinum_trade(ship_owner, owner, amount);
                            } else {
                                let counts_every_resource = match db.profile() {
                                    Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S
                                    Profile::Sta1Classic | Profile::Native => false, // ours; Armada I has no trade
                                };
                                if counts_every_resource {
                                    self.register_other_trade(ship_owner, owner, resource, amount);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if trader.hold.is_none_or(|h| h.amount == Fixed::ZERO) {
                    trader.hold = None;
                    if route == Route::Goods {
                        dock.phase = Some(Phase::Load);
                    } else {
                        trader.stop();
                        dock.phase = None;
                    }
                }
            }
            Phase::Load => match route {
                Route::Goods => {
                    let mut hold = trader.hold.unwrap_or_else(|| {
                        let good = (!def.goods.is_empty()).then(|| &def.goods[(rng.next_u64() % def.goods.len() as u64) as usize]);
                        match good.filter(|_| crate::script_fields::keeps_goods_keys(db.profile())) {
                            Some(good) => self.hauled.insert(id, good.key.clone()),
                            None => self.hauled.remove(&id),
                        };
                        let value = good.map_or(Fixed::ONE, |g| g.value);
                        Hold {
                            cargo: Cargo::Goods {
                                station: station_id,
                                origin: station_pos,
                                value,
                            },
                            amount: Fixed::ZERO,
                        }
                    });
                    hold.amount = sum(hold.amount, rate).min(max);
                    trader.hold = Some(hold);
                    if hold.amount == max {
                        dock.phase = None;
                    }
                }
                Route::Loading(resource) => {
                    let held = trader.hold.map_or(Fixed::ZERO, |h| h.amount);
                    let wanted = (max - held).min(rate);
                    let taken = self.load_resource(ship_owner, resource, wanted);
                    let amount = held + taken;
                    trader.hold = (amount > Fixed::ZERO).then_some(Hold {
                        cargo: Cargo::Resource(resource),
                        amount,
                    });
                    if amount == max || taken < wanted {
                        trader.route = if amount > Fixed::ZERO && trader.destination.is_some() {
                            Some(Route::Shipping(resource))
                        } else {
                            None
                        };
                        dock.phase = None;
                    }
                }
                Route::Shipping(_) | Route::Visiting => trader.stop(),
            },
        }
        // The original output queue sends resource cargo to the station's
        // rally point and lets commercial traders proceed directly (static).
        if dock.phase.is_none() {
            self.trade_exits.push((station_id, id));
            let goal = match route {
                Route::Loading(_) | Route::Shipping(_) => {
                    step.production.trade_rally(db, units, station, berth.heading, step.bounds)
                }
                Route::Visiting => step.ferengi.home_of(id),
                Route::Goods => None,
            };
            dock.phase = goal.filter(|&goal| dist(berth.pos, goal) > dock::arrival(db, ship.def, berth.authored))
                .map(Phase::Depart);
        }
        trader.dock = dock.phase.map(|_| dock);
        if let Some(ship) = units.get_mut(id) {
            ship.target = match dock.phase {
                Some(Phase::Depart(goal)) => Some(goal),
                _ => None,
            };
            ship.speed = Fixed::ZERO;
            ship.omega = Fixed::ZERO;
            if berth.authored {
                ship.pos = berth.pos;
                ship.heading = berth.heading;
            }
        }
    }

    pub(crate) fn remove_trade_entity(&mut self, units: &mut Entities, entity: EntityId) {
        if units.contains(entity) {
            // Capture cancels the route. The new owner takes the physical hold.
            if let Some(trader) = self.traders.get_mut(entity) {
                trader.stop();
                trader.source = None;
                trader.destination = None;
            }
        } else {
            self.traders.remove(entity);
            self.trade_exits.retain(|&(station, trader)| station != entity && trader != entity);
        }
        for (id, trader) in self.traders.iter_mut() {
            let mut changed = false;
            if trader.source == Some(entity) {
                trader.source = None;
                changed = true;
            }
            if trader.destination == Some(entity) {
                trader.destination = None;
                changed = true;
            }
            if changed && (trader.route.is_some() || trader.dock.is_some()) {
                trader.stop();
                set_target(units, id, None);
            }
        }
    }

    pub(crate) fn trade_rows(&self) -> TradeRec {
        self.traders
            .iter()
            .map(|(id, trader)| (id, *trader))
            .collect()
    }

    pub(crate) fn restore_trade(
        &mut self,
        rows: TradeRec,
        units: &Entities,
        db: Option<&ContentDb>,
        tick: u64,
    ) -> Option<()> {
        let mut occupied = self.docked_stations(units);
        for &(id, trader) in &rows {
            let db = db?;
            let max = capacity(db, units.get(id)?)?;
            let valid_station = |station| {
                id != station
                    && units
                        .get(station)
                        .and_then(|u| db.unit(u.def))
                        .is_some_and(|d| d.trade_station.is_some())
            };
            if trader.source.is_some_and(|s| !valid_station(s))
                || trader
                    .destination
                    .is_some_and(|s| !valid_station(s) || trader.source == Some(s))
                || trader
                    .hold
                    .is_some_and(|h| h.amount <= Fixed::ZERO || h.amount > max)
                || trader.route == Some(Route::Visiting)
                    && units.get(id).is_none_or(|ship| !crate::ferengi::has_role(db, ship, sta_content::def::FerengiRole::Trader))
                || !trader.cargo_matches_route()
                || trader.route.is_some() && trader.target().is_none()
                || trader.dock.is_some_and(|d| {
                    (trader.route.is_none() && !matches!(d.phase, Some(Phase::Depart(_))))
                        || !valid_station(d.station)
                        || (Some(d.station) != trader.source
                            && Some(d.station) != trader.destination)
                        || d.joined.is_some_and(|joined| joined > tick)
                        || d.phase.is_some() && (d.joined.is_none() || !occupied.insert(d.station))
                })
            {
                return None;
            }
        }
        self.traders = Table::from_rows(rows)?;
        Some(())
    }

    /// Latinum a ship of `from` unloaded at a station of `to` (#1445): what `GetLatinumTraded(from, to)`
    /// reads. Rule (read from the Armada II executable, static): a cargo ship unloading a resource
    /// at a station adds the amount to its own team's tally toward the station's team, whatever
    /// the two teams are, once the amount is above zero; nothing ever lowers it.
    fn register_latinum_trade(&mut self, from: PlayerId, to: PlayerId, amount: Fixed) {
        if amount <= Fixed::ZERO {
            return;
        }
        match self.latinum_traded.binary_search_by_key(&(from, to), |r| r.0) {
            Ok(i) => self.latinum_traded[i].1 = sum(self.latinum_traded[i].1, amount),
            Err(i) => self.latinum_traded.insert(i, ((from, to), amount)),
        }
    }

    /// Cargo-ship unloading also credits dilithium, metal and crew to the sender's tally toward
    /// the station's team, in every Armada II family game (read from the executables, static: the
    /// Fleet Operations hooks and Roots neither patch nor call around it). The stock trade panel
    /// draws dilithium and metal; the Roots loader's `getAmountTraded` reads all three. Profits
    /// from selling goods add nothing.
    fn register_other_trade(&mut self, from: PlayerId, to: PlayerId, resource: TradeResource, amount: Fixed) {
        if !from.is_player() || !to.is_player() || amount <= Fixed::ZERO {
            return;
        }
        let key = (from, to);
        let slot = match resource {
            TradeResource::Dilithium => 0,
            TradeResource::Metal => 1,
            TradeResource::Crew => {
                match self.crew_traded.binary_search_by_key(&key, |r| r.0) {
                    Ok(i) => self.crew_traded[i].1 = sum(self.crew_traded[i].1, amount),
                    Err(i) => self.crew_traded.insert(i, (key, amount)),
                }
                return;
            }
            TradeResource::Latinum => return,
        };
        match self.other_traded.binary_search_by_key(&key, |r| r.0) {
            Ok(i) => {
                let total = &mut self.other_traded[i].1[slot];
                *total = sum(*total, amount);
            }
            Err(i) => {
                let mut totals = [Fixed::ZERO; 2];
                totals[slot] = amount;
                self.other_traded.insert(i, (key, totals));
            }
        }
    }

    pub(crate) fn show_trades_to(&mut self, to: Option<PlayerId>) {
        self.trade_display_to = to.filter(|&to| can_show_trade_to(to));
    }

    pub(crate) fn trade_display(&self) -> Option<TradeDisplay> {
        let to = self.trade_display_to?;
        let sent = std::array::from_fn(|i| {
            let key = (PlayerId(i as u8), to);
            let [dilithium, metal] = self.other_traded.binary_search_by_key(&key, |r| r.0)
                .map_or([Fixed::ZERO; 2], |i| self.other_traded[i].1);
            let latinum = self.latinum_traded.binary_search_by_key(&key, |r| r.0)
                .map_or(Fixed::ZERO, |i| self.latinum_traded[i].1);
            [dilithium, latinum, metal]
        });
        Some(TradeDisplay { to, sent })
    }

    pub(crate) fn trade_display_rec(&self) -> TradeDisplayRec {
        TradeDisplayRec { to: self.trade_display_to, other: self.other_traded.clone() }
    }

    /// `stock_a2` and `armada2`: the content's profile is stock Armada II, of the Armada II family.
    pub(crate) fn restore_trade_display(&mut self, rec: TradeDisplayRec, stock_a2: bool, armada2: bool) -> Option<()> {
        if !stock_a2 && rec.to.is_some() || !armada2 && !rec.other.is_empty()
            || rec.to.is_some_and(|to| !can_show_trade_to(to))
            || rec.other.windows(2).any(|w| w[0].0 >= w[1].0)
            || rec.other.iter().any(|&((from, to), totals)| {
                !from.is_player() || !to.is_player() || totals == [Fixed::ZERO; 2]
                    || totals.iter().any(|&v| v < Fixed::ZERO)
            })
        {
            return None;
        }
        self.trade_display_to = rec.to;
        self.other_traded = rec.other;
        Some(())
    }

    /// The dilithium, metal and crew tallies, `(from, to, [crew, dilithium, metal])` ascending.
    pub(crate) fn other_traded_rows(&self) -> Vec<crate::script_reads::TradedRow> {
        let mut rows: std::collections::BTreeMap<(PlayerId, PlayerId), [Fixed; 3]> = std::collections::BTreeMap::new();
        for &(key, [dilithium, metal]) in &self.other_traded {
            let row = rows.entry(key).or_default();
            (row[1], row[2]) = (dilithium, metal);
        }
        for &(key, crew) in &self.crew_traded {
            rows.entry(key).or_default()[0] = crew;
        }
        rows.into_iter().map(|((from, to), amounts)| crate::script_reads::TradedRow { from, to, amounts }).collect()
    }

    /// The crew tally record, `(from, to, amount)` ascending.
    pub(crate) fn crew_traded_rows(&self) -> Vec<(PlayerId, PlayerId, Fixed)> {
        self.crew_traded.iter().map(|&((f, t), a)| (f, t, a)).collect()
    }

    /// Restore [`Self::crew_traded_rows`]; `None` for rows out of order, of a seat that is not a
    /// player, not above zero, or outside the Armada II family.
    pub(crate) fn restore_crew_traded(&mut self, rows: Vec<(PlayerId, PlayerId, Fixed)>, armada2: bool) -> Option<()> {
        if !armada2 && !rows.is_empty()
            || rows.windows(2).any(|w| (w[0].0, w[0].1) >= (w[1].0, w[1].1))
            || rows.iter().any(|&(f, t, a)| !f.is_player() || !t.is_player() || a <= Fixed::ZERO)
        {
            return None;
        }
        self.crew_traded = rows.into_iter().map(|(f, t, a)| ((f, t), a)).collect();
        Some(())
    }

    /// The latinum tally, `(from, to, amount)` ascending (#1445).
    pub(crate) fn latinum_traded_rows(&self) -> Vec<(PlayerId, PlayerId, Fixed)> {
        self.latinum_traded.iter().map(|&((f, t), a)| (f, t, a)).collect()
    }

    pub(crate) fn latinum_traded_rec(&self) -> LatinumTradedRec {
        LatinumTradedRec { version: 1, rows: self.latinum_traded.iter().map(|&((f, t), a)| (f.0, t.0, a.to_bits())).collect() }
    }

    /// Why a tally record is refused: an unknown version, rows not strictly ascending, an amount
    /// not above zero.
    pub(crate) fn restore_latinum_traded(&mut self, rec: LatinumTradedRec) -> Result<(), &'static str> {
        if rec.version != 1 {
            return Err("unknown latinum trade record version");
        }
        let rows: Vec<((PlayerId, PlayerId), Fixed)> = rec.rows.iter().map(|&(f, t, a)| ((PlayerId(f), PlayerId(t)), Fixed::from_bits(a))).collect();
        if rows.windows(2).any(|w| w[0].0 >= w[1].0) || rows.iter().any(|r| r.1 <= Fixed::ZERO) {
            return Err("latinum trade rows out of order or not positive");
        }
        self.latinum_traded = rows;
        Ok(())
    }

    pub(super) fn hash_trade(&self, hash: &mut Fnv) {
        if !self.other_traded.is_empty() || self.trade_display_to.is_some() {
            hash.u64(0x7472_6164_655f_6875);
            hash.u64(self.trade_display_to.map_or(0, |to| u64::from(to.0) + 1));
            hash.u64(self.other_traded.len() as u64);
            for &((from, to), [dilithium, metal]) in &self.other_traded {
                hash.u64(u64::from(from.0));
                hash.u64(u64::from(to.0));
                hash.fixed(dilithium);
                hash.fixed(metal);
            }
        }
        if !self.crew_traded.is_empty() {
            hash.str("crew-traded-v1");
            hash.u64(self.crew_traded.len() as u64);
            for &((f, t), a) in &self.crew_traded {
                hash.u64(u64::from(f.0));
                hash.u64(u64::from(t.0));
                hash.fixed(a);
            }
        }
        if !self.latinum_traded.is_empty() {
            hash.u64(0x6c61_745f_7472_6164);
            hash.u64(self.latinum_traded.len() as u64);
            for &((f, t), a) in &self.latinum_traded {
                hash.u64(u64::from(f.0));
                hash.u64(u64::from(t.0));
                hash.fixed(a);
            }
        }
        if !self.trade_exits.is_empty() {
            hash.str("trade-exits-v1");
            hash.u64(self.trade_exits.len() as u64);
            for &(station, trader) in &self.trade_exits {
                hash.u64(u64::from(station.0));
                hash.u64(u64::from(trader.0));
            }
        }
        if self.traders.is_empty() {
            return;
        }
        hash.u64(0x7472_6164_655f_7631);
        // Same canonical rows as the snapshot. Each byte affects lockstep.
        let bytes = postcard::to_allocvec(&self.trade_rows()).expect("trade rows serialize");
        for byte in bytes {
            hash.u64(u64::from(byte));
        }
    }

    pub(super) fn trade_cargo(
        &self,
        db: &ContentDb,
        unit: &Entity,
    ) -> Option<super::view::CargoView> {
        let capacity = capacity(db, unit)?;
        let hold = self.traders.get(unit.id).and_then(|t| t.hold);
        let resource = hold.and_then(|h| match h.cargo {
            Cargo::Resource(resource) => resource.stock_slot(),
            Cargo::Goods { .. } => None,
        });
        Some(super::view::CargoView {
            entity: unit.id,
            capacity,
            amount: hold.map_or(Fixed::ZERO, |h| h.amount),
            resource,
            // A craft that both trades and mines: its mining record's resource when the trade
            // hold names none.
            carried: resource.or_else(|| self.miners.get(unit.id).map(|m| m.res)),
            crew: hold.is_some_and(|h| h.cargo == Cargo::Resource(TradeResource::Crew)),
        })
    }
}

#[cfg(test)]
#[path = "trade_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "berth_rows_tests.rs"]
mod berth_rows_tests;
