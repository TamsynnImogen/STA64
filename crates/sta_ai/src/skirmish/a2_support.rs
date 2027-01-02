//! Three jobs the Armada II family engine gives a computer player outside its strategic
//! planner (#2050; read from the executables and hooks, static: stock Armada II, Fleet
//! Operations 3.x and 4.0 and Roots run the same code, and no FleetOpsHook patches it).
//!
//! - **Idle scouts.** Outside missions, a craft whose ODF sets `scout` draws once whether it
//!   is a scout: one in the AIP's `patrol_one_in_n`, two without a plan. A scout that is idle (a
//!   new one stands at its yard's rally point by then) is given the scout order and taken out of
//!   the planner for good (the engine sets its special-forces flag together with the bit
//!   that keeps it in the AIP's build totals, so it still counts as built). The others play as
//!   usual. The seat's scouts on the scout order (these and the explore fleets') roam the map at
//!   the plan's `scoutRandomlyRatio` (`sta_sim::orders::a2_scout`), which the seat sends whenever
//!   the plan in force changes it.
//! - **Colonising.** Each idle colony ship is sent to a planet nobody holds, and outside missions, if it can
//!   cleanse, to another side's ([`SkirmishController::idle_colony_ships`]).
//! - **Resource recycling.** Every simulation step, each finished shipyard or starbase whose
//!   ODF has the `RECYCLER` command flag and a positive `recycleExchangeRate` changes one lot
//!   of 100 when the stock is lopsided: metal into dilithium when metal is above 1200 and
//!   dilithium is below 100 or under a fifth of the metal, else the same the other way round.
//!   A lot costs 100 divided by the rate; a yard that cannot pay changes nothing. Special-forces
//!   yards do not recycle.
//!
//! Armada I has neither rule in this form (it has no `RECYCLER`, and its idle scout rule
//! differs); the A1 planner's exploration goals stay in `a1_support`.

use sta_content::Profile;
use sta_core::{EntityId, Fixed};
use sta_sim::command::{Command, CommandKind, Order, ScoutPlan, TradeResource};
use sta_sim::colony;
use sta_sim::context::ColonyShipLacks;
use sta_sim::view::Relation;
use sta_sim::view::{PlayerView, UnitFlags, WorldView};
use sta_sim::world::EntityKind;

use super::{BTreeSet, Own, OrderKey, SkirmishController, dist, finished};

/// Stock above which a resource is worth changing (read from the executable, static).
const RECYCLE_PLENTY: i32 = 1200;
/// Stock below which a resource is short whatever the other holds.
const RECYCLE_SHORT: i32 = 100;
/// The plentiful resource is changed while it is more than this many times the other.
const RECYCLE_RATIO: i32 = 5;
/// What one change gives.
const RECYCLE_LOT: i32 = 100;
/// How much further away a planet of another side counts for a colony ship (read from the executable, static).
const FOREIGN_PLANET: i32 = 50_000;
/// The stock slots of [`PlayerView::resources`].
const DILITHIUM: usize = 0;
const METAL: usize = 2;

/// Whether `plenty` should be changed into `short` (the engine's `NeedResourceExchange`).
fn needs_exchange(plenty: Fixed, short: Fixed) -> bool {
    plenty > Fixed::from_int(RECYCLE_PLENTY)
        && (short < Fixed::from_int(RECYCLE_SHORT) || plenty > short * Fixed::from_int(RECYCLE_RATIO))
}

impl SkirmishController {
    fn a2_family(&self) -> bool {
        self.cfg.content.profile() != Profile::Sta1Classic
    }

    /// Send the scouting plan when it differs from the last one sent (a value outside 0 to 1
    /// acts as its nearer end: the engine compares a draw in that range with it).
    fn send_scout_plan(&mut self, out: &mut Vec<Command>, plan: ScoutPlan) {
        if self.scout_plan_sent == Some(plan) {
            return;
        }
        self.scout_plan_sent = Some(plan);
        let seq = self.seq;
        self.seq += 1;
        out.push(Command { player: self.cfg.player, seq, kind: CommandKind::ScoutPlan(plan) });
    }

    /// Draw the scouts among `own` and send the idle ones scouting. Returns the scouts: the
    /// caller keeps them out of every other job but the build totals.
    pub(super) fn idle_scouts(&mut self, view: &WorldView, own: &[Own], out: &mut Vec<Command>) -> BTreeSet<EntityId> {
        let mut scouts = BTreeSet::new();
        // Only outside missions (the engine asks the game type), and not in Armada I.
        if !self.instant_action || !self.a2_family() {
            return scouts;
        }
        self.send_scout_plan(out, ScoutPlan { roam: self.cfg.params.plan.values().scout_randomly_ratio.clamp(Fixed::ZERO, Fixed::ONE) });
        let db = std::sync::Arc::clone(&self.cfg.content);
        let one_in = u64::from(self.cfg.params.scout_one_in.max(1));
        for unit in own.iter().filter(|unit| unit.finished) {
            let Some(def) = db.unit(unit.def) else { continue };
            if EntityKind::of_def(def) != EntityKind::Craft || def.raw.bool("scout") != Some(true) {
                continue;
            }
            let scout = match self.scout_draws.get(&unit.id) {
                Some(&drawn) => drawn,
                None => {
                    let drawn = self.next_u64().is_multiple_of(one_in);
                    self.scout_draws.insert(unit.id, drawn);
                    drawn
                }
            };
            if scout {
                scouts.insert(unit.id);
                // A computer player's scout gets its scouting order only once it is idle, which for a new ship is after it has
                // left its yard and reached the rally point; its first point is where it then stands (Armada II family; read
                // from the executables, static).
                if view.is_busy(unit.id) {
                    continue;
                }
                self.reserve(view, unit.id, out);
                if self.orders.get(&unit.id) != Some(&OrderKey::Scout) {
                    let units = vec![unit.id];
                    self.issue(view.tick, out, units.clone(), Order::Scout { units }, Some(OrderKey::Scout), None);
                }
            }
        }
        scouts
    }

    /// Every period, each idle colony ship of the seat is sent to colonise a planet, in every kind of game and
    /// whether the seat's strategy runs or not: the nearest, one of another side counting 50000 further away. The
    /// engine goes through the planets in the order they came into the world and lets a dangerous one (the strategic
    /// map holds a threat there) replace only another dangerous one, a safe one any that is further away. A beam ship
    /// that is not ready gets no order and takes no planet; one short of crew is sent to a yard.
    pub(crate) fn idle_colony_ships(&mut self, view: &WorldView, out: &mut Vec<Command>) {
        if !self.a2_family() || !view.tick.is_multiple_of(self.period) {
            return;
        }
        let (db, seat) = (std::sync::Arc::clone(&self.cfg.content), self.cfg.player);
        let Some(me) = view.player(seat) else { return };
        let mut taken: BTreeSet<EntityId> = view.colonies.iter().filter(|row| row.colonizer.is_some()).map(|row| row.id).collect();
        let (mut going, mut to_yard) = (Vec::new(), Vec::new());
        for ship in view.units.iter().filter(|unit| unit.owner == seat && finished(unit) && !unit.flags.contains(UnitFlags::DYING)) {
            let Some(def) = db.unit(ship.def).filter(|def| def.movement.max_speed > Fixed::ZERO && colony::is_colony_ship(&db, def)) else { continue };
            if view.is_special_forces(ship.id) || view.is_retreating(ship.id) || view.is_busy(ship.id) {
                continue;
            }
            // The order of a beam ship that is not crewed and charged would be refused, and the planet kept from the
            // seat's other ships. Colonising leaves the crew at the red mark, where no retreat takes the ship home
            // (it asks for less): the seat sends it to a yard, or it would stand where it is for good (STA64's own
            // rule; what the engine's computer player does with such a ship is not measured).
            match sta_sim::context::colony_ship_lacks(&db, view, ship.id) {
                Some(ColonyShipLacks::Crew) => {
                    if view.yard_takes.binary_search(&ship.id).is_ok() {
                        to_yard.push(ship.id);
                    }
                    continue;
                }
                Some(ColonyShipLacks::Energy) => continue,
                None => {}
            }
            let mut best: Option<(bool, Fixed, EntityId)> = None;
            for planet in &view.units {
                if planet.owner == seat || planet.flags.contains(UnitFlags::DYING) || taken.contains(&planet.id)
                    || !db.unit(planet.def).is_some_and(|def| colony::is_colonizable_planet(&db, def))
                {
                    continue;
                }
                let mut away = dist(ship.pos, planet.pos);
                // Anybody's but nobody's, as the order asks it: a planet the map gave to a seat that is not in the
                // match is no free one, and the order of a ship that cannot cleanse would be refused there every
                // period, the ship standing before the nearest planet for good.
                if planet.owner != sta_sim::world::NEUTRAL {
                    if !self.instant_action || !colony::can_cleanse(&db, def) || me.relations.contains(&(planet.owner, Relation::Ally)) {
                        continue;
                    }
                    away = away + Fixed::from_int(FOREIGN_PLANET);
                }
                let danger = self.strategic.as_ref().is_some_and(|map| map.threat_at(planet.pos) > Fixed::ONE);
                let (best_danger, best_away) = best.map_or((true, None), |(danger, away, _)| (danger, Some(away)));
                if (danger == best_danger || !danger) && best_away.is_none_or(|best| away < best) {
                    best = Some((danger, away, planet.id));
                }
            }
            if let Some((.., planet)) = best {
                // Two ships of one step do not go for the same planet: the order of the second would be refused.
                taken.insert(planet);
                going.push((ship.id, planet));
            }
        }
        for (ship, planet) in going {
            self.orders.remove(&ship);
            self.issue(view.tick, out, vec![ship], Order::Colonize { units: vec![ship], planet }, None, None);
        }
        for ship in to_yard {
            self.orders.remove(&ship);
            self.issue(view.tick, out, vec![ship], Order::Repair { units: vec![ship], yard: None }, None, None);
        }
    }

    /// The recycling of one planning period: as many steps as the period has ticks, each
    /// yard one change a step, against the stock as these orders leave it.
    pub(super) fn recycle_resources(&mut self, view: &WorldView, me: &PlayerView, out: &mut Vec<Command>) {
        if !self.a2_family() {
            return;
        }
        let db = std::sync::Arc::clone(&self.cfg.content);
        let seat = self.cfg.player;
        let yards: Vec<(EntityId, Fixed)> = view.units.iter()
            .filter(|unit| unit.owner == seat && finished(unit) && !unit.flags.contains(UnitFlags::DYING)
                && !view.is_special_forces(unit.id))
            .filter_map(|unit| {
                let def = db.unit(unit.def)?;
                let rate = def.repair.recycle_exchange_rate.filter(|rate| *rate > Fixed::ZERO)?;
                (EntityKind::of_def(def) == EntityKind::Station).then_some((unit.id, rate))
            })
            .collect();
        if yards.is_empty() {
            return;
        }
        let stock = |slot: usize| me.resources.get(slot).copied().unwrap_or(Fixed::ZERO);
        let mut stock = [stock(DILITHIUM), stock(METAL)];
        let lot = Fixed::from_int(RECYCLE_LOT);
        for _ in 0..self.period.max(1) {
            let mut changed = false;
            for &(yard, rate) in &yards {
                let [dilithium, metal] = stock;
                let (from, give, take) = if needs_exchange(metal, dilithium) {
                    (TradeResource::Metal, 1, 0)
                } else if needs_exchange(dilithium, metal) {
                    (TradeResource::Dilithium, 0, 1)
                } else {
                    continue;
                };
                let cost = lot / rate;
                if stock[give] < cost {
                    continue;
                }
                stock[give] = stock[give] - cost;
                stock[take] = stock[take] + lot;
                changed = true;
                self.issue(view.tick, out, vec![yard], Order::RecycleResources { units: vec![yard], from }, None, None);
            }
            if !changed {
                break;
            }
        }
    }
}
