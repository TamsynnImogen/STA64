//! `replacementMaintainOrders`: the one order a replacement hands on.
//!
//! The Fleet Operations hooks keep, with each such weapon, a record of the order its owner is
//! carrying out, refreshed every tick, and give it to each new craft unless it is none or a stop
//! (read from the hooks, static). A finished order leaves nothing to hand on; a running move and a
//! trip to the yard go on (measured, Roots).
//!
//! While the owner carries out something the hook does not record, its last record stays: a craft
//! that was flying somewhere and is then told to use a special weapon hands on the flight. What is
//! recorded differs per game ([`CarryRules`]). A move is recorded with the last point of its course,
//! in every hook: queued waypoints are points of one move, so the new craft flies straight to the
//! last. A route through a wormhole gate is the flight to the gate.
//!
//! The engine's follow order is what the ships behind the leader of a formation move carry out. The
//! hooks of 4.0 and Roots hand it on without its hold-station flag, and without that flag the engine
//! turns it into a plain move along the leader's course at once (read from the executable and the
//! hooks, static; the turn into a move is measured, Roots).
//!
//! Records are saved in a record appended in the development format, and hashed once any exists.

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, PlayerId, Vec3};

use crate::Sim;
use crate::command::{Command, CommandKind, MoveMode, Order};
use crate::orders::Job;
use crate::world::{Entities, Entity, EntityKind, Fnv, Table};

/// How a game's hook records the order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CarryRules {
    /// The whole order is kept, with the yard or resource it names and its warp. Otherwise a trip to
    /// a yard and mining lose their target, so the new craft picks its own, and a warp move is
    /// handed on as a plain move.
    whole_order: bool,
    /// The owner's transport starts again on the new craft.
    restarts_transport: bool,
}

/// The rules of `profile`; `None` without a hook. Read from the hooks, static.
fn carry_rules(profile: Profile) -> Option<CarryRules> {
    match profile {
        Profile::Fo3 => Some(CarryRules { whole_order: true, restarts_transport: false }),
        Profile::FleetOps4 | Profile::Fo4 => Some(CarryRules { whole_order: false, restarts_transport: true }),
        // Native keeps a rule of its own (`Sim::execute_replacement`).
        Profile::Native | Profile::Sta2Classic | Profile::Sta1Classic => None,
    }
}

/// A recorded order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CarriedOrder {
    Move(Vec3),
    Warp(Vec3),
    /// To this far point, from where the new craft stands.
    Patrol(Vec3),
    Attack(EntityId),
    AttackPoint(Vec3),
    Guard(EntityId),
    SearchAndDestroy,
    Scout,
    Mine(Option<EntityId>),
    Repair { yard: Option<EntityId>, priority: bool },
    Decommission(Option<EntityId>),
    /// After a ship: a script's go command.
    Follow { target: EntityId, warp: bool },
}

impl CarriedOrder {
    fn target(self) -> Option<EntityId> {
        match self {
            Self::Attack(id) | Self::Guard(id) | Self::Follow { target: id, .. } => Some(id),
            Self::Mine(id) | Self::Repair { yard: id, .. } | Self::Decommission(id) => id,
            Self::Move(_) | Self::Warp(_) | Self::Patrol(_) | Self::AttackPoint(_) | Self::SearchAndDestroy | Self::Scout => None,
        }
    }

    /// The order for `unit`, which stands at `from`.
    fn order(self, unit: EntityId, from: Vec3) -> Order {
        let units = vec![unit];
        match self {
            Self::Move(to) => Order::move_to(units, to, false),
            Self::Warp(to) => Order::MoveWarp { units, to, queue: false, mode: None },
            Self::Patrol(to) => Order::Patrol { units, points: vec![from, to] },
            Self::Attack(target) => Order::Attack { units, target },
            Self::AttackPoint(at) => Order::AttackPoint { units, at },
            Self::Guard(ward) => Order::Guard { units, ward },
            Self::Follow { target, warp } => Order::Follow { units, target, warp },
            Self::SearchAndDestroy => Order::SearchAndDestroy { units },
            Self::Scout => Order::Scout { units },
            Self::Mine(node) => Order::Mine { units, node: node.unwrap_or(EntityId::NONE) },
            Self::Repair { yard, priority: false } => Order::Repair { units, yard },
            Self::Repair { yard, priority: true } => Order::PriorityRepair { units, yard },
            Self::Decommission(yard) => Order::Decommission { units, yard },
        }
    }
}

/// What a craft is doing, as its hook sees it.
enum Current {
    /// Something the hook records; `None`: nothing, or a finished order.
    Recorded(Option<CarriedOrder>),
    /// Something it does not record.
    Unrecorded,
}

/// The records of the craft that have an order to hand on, ascending.
#[derive(Debug, Clone, Default)]
pub(crate) struct OrderRecords {
    orders: Table<CarriedOrder>,
    /// Of craft given a queued move together with others, the last one's end: the craft's own slot
    /// there and the point that was ordered, which is what is handed on.
    queued: Table<[Vec3; 2]>,
}

/// The snapshot record: the orders and the queued moves' ends.
pub(crate) type SavedOrders = (Vec<(EntityId, CarriedOrder)>, Vec<(EntityId, [Vec3; 2])>);

impl OrderRecords {
    pub(crate) fn is_empty(&self) -> bool {
        self.orders.is_empty() && self.queued.is_empty()
    }

    /// Forget `id`'s records and every record naming `id`.
    pub(crate) fn remove(&mut self, id: EntityId) {
        self.orders.remove(id);
        self.queued.remove(id);
        let naming: Vec<EntityId> = self.orders.iter().filter(|(_, order)| order.target() == Some(id)).map(|(owner, _)| owner).collect();
        for owner in naming {
            self.orders.remove(owner);
        }
    }

    fn set(&mut self, id: EntityId, order: Option<CarriedOrder>) {
        match order {
            Some(order) => { self.orders.insert(id, order); }
            None => { self.orders.remove(id); }
        }
    }

    /// The ends of `id`'s last queued move, to be kept on a map edge they are moved to.
    pub(crate) fn queued_mut(&mut self, id: EntityId) -> Option<&mut [Vec3; 2]> {
        self.queued.get_mut(id)
    }

    #[cfg(test)]
    pub(crate) fn rows(&self) -> Vec<(EntityId, CarriedOrder)> {
        self.saved().0
    }

    pub(crate) fn saved(&self) -> SavedOrders {
        let OrderRecords { orders, queued } = self;
        (orders.iter().map(|(id, order)| (id, *order)).collect(), queued.iter().map(|(id, ends)| (id, *ends)).collect())
    }

    /// `None` unless ascending, for a game that records orders, and of and naming known units.
    pub(crate) fn from_saved((orders, queued): SavedOrders, units: &Entities, db: Option<&ContentDb>) -> Option<Self> {
        let good = orders.iter().all(|(id, order)| units.contains(*id) && order.target().is_none_or(|target| units.contains(target)))
            && queued.iter().all(|(id, _)| units.contains(*id));
        let none = orders.is_empty() && queued.is_empty();
        if !good || !none && !db.is_some_and(|db| carry_rules(db.profile()).is_some()) {
            return None;
        }
        Some(Self { orders: Table::from_rows(orders)?, queued: Table::from_rows(queued)? })
    }

    /// Hash the records, once any exists.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if !self.orders.is_empty() {
            h.str("carried-orders");
            h.u64(self.orders.len() as u64);
            for (id, order) in self.orders.iter() {
                h.u64(u64::from(id.0));
                h.bytes(&postcard::to_allocvec(order).expect("an order serialises"));
            }
        }
        if !self.queued.is_empty() {
            h.str("carried-queued-moves");
            h.u64(self.queued.len() as u64);
            for (id, ends) in self.queued.iter() {
                h.u64(u64::from(id.0));
                h.bytes(&postcard::to_allocvec(ends).expect("points serialise"));
            }
        }
    }
}

/// Whether `unit` carries a weapon that hands its order on.
fn hands_on_orders(db: &ContentDb, unit: &Entity) -> bool {
    db.unit(unit.def).is_some_and(|def| def.hardpoints.iter().any(|hp| {
        db.weapon(hp.weapon.key).and_then(|weapon| weapon.replace.as_ref()).is_some_and(|rule| rule.options.maintain_orders)
    }))
}

/// What one replacement hands on ([`Sim::carried_orders`]).
pub(super) struct Carried {
    order: Option<CarriedOrder>,
    transport: Option<EntityId>,
}

impl Sim {
    /// Refresh the records of every craft with a `replacementMaintainOrders` weapon.
    pub(super) fn record_carried_orders(&mut self, db: &ContentDb) {
        let Some(rules) = carry_rules(db.profile()) else { return };
        let over: Vec<EntityId> = self.replacements.orders.queued.iter()
            .filter(|(id, [slot, _])| self.own_course_end(*id) != Some(*slot))
            .map(|(id, _)| id)
            .collect();
        for id in over {
            self.replacements.orders.queued.remove(id);
        }
        let owners: Vec<(EntityId, Current)> = self.units.iter()
            .filter(|unit| hands_on_orders(db, unit))
            .map(|unit| (unit.id, self.current_order(rules, unit)))
            .collect();
        for (id, current) in owners {
            if let Current::Recorded(order) = current {
                self.replacements.orders.set(id, order);
            }
        }
    }

    /// `id` was given a queued move to `ordered` with others, its own slot there being `slot`.
    pub(crate) fn record_queued_move(&mut self, id: EntityId, slot: Vec3, ordered: Vec3) {
        let records = self.content.as_deref().is_some_and(|db| {
            carry_rules(db.profile()).is_some() && self.units.get(id).is_some_and(|unit| hands_on_orders(db, unit))
        });
        if records {
            self.replacements.orders.queued.insert(id, [slot, ordered]);
        }
    }

    /// What `source` hands on now; `None` for a game without the rule.
    pub(super) fn carried_orders(&self, db: &ContentDb, source: &Entity) -> Option<Carried> {
        let rules = carry_rules(db.profile())?;
        let order = match self.current_order(rules, source) {
            Current::Recorded(order) => order,
            Current::Unrecorded => self.replacements.orders.orders.get(source.id).copied(),
        };
        let transport = self.transports.ordered_target_of(source.id).filter(|_| rules.restarts_transport);
        Some(Carried { order, transport })
    }

    /// The order `source` is carrying out, in STA64's order state.
    fn current_order(&self, rules: CarryRules, source: &Entity) -> Current {
        let id = source.id;
        let named = |target: EntityId| Some(target).filter(|&target| rules.whole_order && target != EntityId::NONE);
        let attacked = self.weapons.attack_of(id).filter(|&target| target != id);
        // No hook records a special weapon's order or the wait in a gate's queue.
        if self.scripted.a1_special_pending(id) || self.wormhole_transit.in_transit(id) {
            return Current::Unrecorded;
        }
        // The 3.x hook records these too; STA64 hands on the flight they started with there (#2300).
        if !rules.whole_order && (self.colonies.is_colonizing(id) || self.transports.ordered_target_of(id).is_some()
            || self.production.is_deploying(id) || self.production.is_welding(id)
            || self.repairs.beam_of(id).is_some() || self.economy.is_trading(id))
        {
            return Current::Unrecorded;
        }
        let order = match self.scripted.job(id) {
            Some(Job::Guard { ward, .. }) => Some(CarriedOrder::Guard(*ward)),
            Some(&Job::Follow { target, warp, .. }) => Some(CarriedOrder::Follow { target, warp: warp && rules.whole_order }),
            Some(Job::SearchAndDestroy) => Some(CarriedOrder::SearchAndDestroy),
            Some(Job::Scout { .. } | Job::A1Scout(_)) => Some(CarriedOrder::Scout),
            // The engine flies a script's patrol as a move along a looped path.
            Some(Job::Patrol { points, by_script, .. }) => {
                points.last().copied().map(if *by_script { CarriedOrder::Move } else { CarriedOrder::Patrol })
            }
            Some(Job::AttackPoint { at }) => Some(CarriedOrder::AttackPoint(*at)),
            Some(Job::Warp) if rules.whole_order => self.course_end(id).map(CarriedOrder::Warp),
            // An attack without a target is recorded once it has found one.
            Some(Job::AttackAny) if attacked.is_none() => return Current::Unrecorded,
            _ => if let Some(target) = attacked {
                Some(CarriedOrder::Attack(target))
            } else if let Some(node) = self.economy.mining_node(id) {
                Some(CarriedOrder::Mine(named(node)))
            } else if let Some(job) = self.recycles.job_of(id) {
                Some(CarriedOrder::Decommission(job.yard.and_then(named)))
            } else if let Some(yard) = self.repairs.yard_of(id) {
                Some(CarriedOrder::Repair { yard: named(yard), priority: self.repairs.is_priority(id) })
            } else if let Some(goal) = self.formation_goal(id) {
                goal.map(CarriedOrder::Move)
            } else {
                self.course_end(id).map(CarriedOrder::Move)
            },
        };
        // What a job names may have left the world since the last tick: then the order is over.
        Current::Recorded(order.filter(|order| order.target().is_none_or(|target| self.units.contains(target))))
    }

    /// Where `id` ends up: its last queued waypoint, else its target.
    fn own_course_end(&self, id: EntityId) -> Option<Vec3> {
        self.movement.course(id).and_then(|course| course.waypoints.last().copied()).or(self.units.get(id)?.target)
    }

    /// The point `id`'s course was ordered to: of a queued move given to several craft not `id`'s own
    /// slot there (measured in Roots).
    fn course_end(&self, id: EntityId) -> Option<Vec3> {
        let end = self.own_course_end(id)?;
        Some(self.replacements.orders.queued.get(id).filter(|[slot, _]| *slot == end).map_or(end, |[_, ordered]| *ordered))
    }

    /// For a craft in a formation move, the point the move was ordered to, while the leader is under
    /// way: neither the craft's slot nor the leader's (measured in Roots).
    fn formation_goal(&self, id: EntityId) -> Option<Option<Vec3>> {
        let group = self.groups.of_entity(id).filter(|group| group.mode == MoveMode::Formation)?;
        let queued = [id, group.leader].into_iter().find(|&id| self.movement.course(id).is_some_and(|course| !course.waypoints.is_empty()));
        let under_way = self.units.get(group.leader).is_some_and(|leader| leader.target.is_some());
        Some(match queued {
            Some(id) => self.course_end(id),
            None => under_way.then_some(group.destination),
        })
    }

    /// Give `new` what its source handed on.
    pub(super) fn carry_orders(&mut self, owner: PlayerId, new: EntityId, carried: &Carried) {
        let Some(unit) = self.units.get(new).filter(|unit| unit.kind == EntityKind::Craft) else { return };
        let order = carried.order.map(|order| order.order(new, unit.pos));
        let transport = carried.transport.map(|target| Order::Transport { units: vec![new], target, attack: false });
        for order in order.into_iter().chain(transport) {
            // An attack may be a transport attack on the new craft too.
            if self.apply_command(&Command { player: owner, seq: 0, kind: CommandKind::Order(order.clone()) }) {
                self.transports_after_order(owner, &order);
            }
        }
    }
}

#[cfg(test)]
#[path = "orders_tests.rs"]
mod tests;
