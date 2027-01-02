//! The dying phase (issue #1100, `Features::dying_phase`, on in every original game).
//!
//! A craft or station whose hull reaches zero from hits (weapons, the nebula, a script's
//! damage) or whose self-destruct countdown runs out is not removed at once. It enters a dying phase and is removed, with
//! [`SimEvent::Destroyed`], on the tick the phase ends. Rules and grades:
//!
//! - Length: [`DYING_STANDING_TICKS`] for ordinary stationary craft and [`DYING_MOVING_TICKS`]
//!   for craft moving faster than [`DYING_MOVING_SPEED`] or marked `isHero`. Removal comes
//!   [`DYING_LATE_TICKS`] later (measured, repeated). Craft and stations share the rule
//!   (read from the executable, static).
//! - Roots (`Fo4`) keeps the routine with its own lengths, [`ROOTS_DYING_STANDING_TICKS`] and
//!   [`ROOTS_DYING_MOVING_TICKS`] (the hero length is the stock one), and in the moving branch
//!   takes the moving length only for a class whose `southBuffer` is not zero, else the standing
//!   one (`UnitDef::drifts_when_dying`). The speed test comes first, so a fast hero takes the
//!   moving branch's length (read from the executable, static; not measured).
//! - Each further hit that lands during the phase does no damage (the hull is at zero, so
//!   `damage::apply` sends it with a zero split) and takes [`DYING_HIT_STEP_TICKS`] off what
//!   is left; a hit with less than that left removes the unit on the next tick (measured,
//!   repeated). Outside Native only a hit that would do damage counts
//!   ([`Sim::hits_on_dying`]). A hit that lands on the tick the hull reaches zero does not shorten the phase
//!   (read from the executable, static; not measured).
//! - The unit is flagged `DYING` at once and [`SimEvent::Dying`] is sent with the first lethal
//!   hitter; `Destroyed` at removal names the same one.
//! - Its orders end and it takes no new ones (read from the executable, static); its attack
//!   ends, it fires nothing (read from the executable, static), and its beams in flight are lost
//!   (measured, repeated; `weapons::beam_holds`). No shooter picks it as a new target and an
//!   attack ordered on it ends (measured once: no new shot at it); shots and beams already on
//!   their way still land (measured, repeated).
//! - It drifts on its heading without thrust or turning, its speed decaying by
//!   [`crate::kinematics::DRIFT_DECAY`] (measured, repeated: a fit to a roughly exponential
//!   decay): the drift, `kinematics::drift`, that a craft coasting with its engines off follows
//!   too. A craft killed at warp starts from its warp speed: nothing at the start of the phase
//!   touches its velocity (Armada II family, read from the executable, static; the decay is
//!   measured at impulse speeds only). It neither turns nor burns meanwhile: the death sparks are all the
//!   phase shows (Armada II family, read from the executable, static).
//! - Other craft do not collide with it (measured, repeated); see `avoid::separate_units`.
//! - It is not selectable in the view (a selected craft is deselected at hull zero: measured,
//!   once).
//! - Victory and elimination are counted at removal (read from the executable, static).
//! - A scripted kill (`Edit::Kill`) or removal (`Edit::Remove`) removes at once, also during the
//!   phase (read from the executable, static; seen on the bench).
//!
//! INTERIM (not settled; STA64's behaviour of today, where the phase changes nothing):
//! - a unit set to zero hull by a script (`Edit::Hull`) and a craft finishing
//!   decommission still leave without a combat death phase;
//! - a dying unit stays a solid for craft when it is a station, and is still pushed out of
//!   solids itself;
//! - the speed is read at hull zero; it is the speed along the craft's whole path, height included;
//! - every `Hit` on a dying unit counts as a hit, whatever its weapon;
//! - a dying yard's build queue holds (as in stasis) until removal.

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Tick};

use super::rules::{DyingDrift, OrdersWithoutController};
use crate::command::Order;
use crate::event::SimEvent;
use crate::view::UnitFlags;
use crate::world::{Entities, EntityKind, Fnv, Table};
use crate::Sim;

/// Phase length of a unit at rest or slow at hull zero (measured, repeated).
pub const DYING_STANDING_TICKS: Tick = 3 * TICK_HZ as Tick;
/// Phase length of a unit faster than [`DYING_MOVING_SPEED`] at hull zero (measured, repeated).
pub const DYING_MOVING_TICKS: Tick = 5 * TICK_HZ as Tick;
/// Removal comes this many ticks after the phase length: the game time of the late stretch the bench
/// counted at its finer tick (measured, repeated).
pub const DYING_LATE_TICKS: Tick = 2;
/// What each further hit takes off the phase (measured, repeated).
pub const DYING_HIT_STEP_TICKS: Tick = TICK_HZ as Tick / 2;
/// A unit faster than this, in units per second, takes the long phase (read from the
/// executable, static; both sides of it measured).
pub const DYING_MOVING_SPEED: Fixed = Fixed::ONE;
/// Phase length of a hero class at rest or slow, the same in every Armada II family engine,
/// Roots included (read from the executables, static); stock's equals its moving length.
pub const DYING_HERO_TICKS: Tick = 5 * TICK_HZ as Tick;
/// Roots' standing length: two and a half seconds (read from the executable, static).
pub const ROOTS_DYING_STANDING_TICKS: Tick = 5 * TICK_HZ as Tick / 2;
/// Roots' moving length: four seconds (read from the executable, static).
pub const ROOTS_DYING_MOVING_TICKS: Tick = 4 * TICK_HZ as Tick;

/// One unit in its dying phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Row {
    /// The tick it is removed on (at the start of that tick's step).
    pub(crate) ends: Tick,
    /// The first lethal hitter, named again by `Destroyed`.
    pub(crate) by: Option<EntityId>,
}

/// The units in their dying phase, by id. Saved, and hashed once any exists.
#[derive(Debug, Clone, Default)]
pub(crate) struct Dying {
    rows: Table<Row>,
}

impl Dying {
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(crate) fn contains(&self, id: EntityId) -> bool {
        self.rows.get(id).is_some()
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.rows.remove(id);
    }

    /// Is a unit dying by `id`?
    pub(crate) fn killed_by(&self, id: EntityId) -> bool {
        self.rows.iter().any(|(_, row)| row.by == Some(id))
    }

    pub(crate) fn replace_attacker(&mut self, old: EntityId, new: EntityId) {
        for (_, row) in self.rows.iter_mut() {
            if row.by == Some(old) {
                row.by = Some(new);
            }
        }
    }

    /// The tick `id` is removed on, while it is dying.
    pub(crate) fn ends(&self, id: EntityId) -> Option<Tick> {
        self.rows.get(id).map(|r| r.ends)
    }

    pub(crate) fn to_rows(&self) -> Vec<(EntityId, Row)> {
        let Dying { rows } = self;
        rows.iter().map(|(id, r)| (id, *r)).collect()
    }

    /// The rows a snapshot taken at the end of a step holds (`tick` is the next tick):
    /// ascending, each of a craft or station flagged `DYING`, none ended before `tick`.
    /// `None` otherwise. (Its hull is not tested: a bench `Heal` may refill a dying unit.)
    pub(crate) fn from_rows(rows: Vec<(EntityId, Row)>, tick: Tick, units: &Entities) -> Option<Dying> {
        let valid = rows.iter().all(|(id, r)| {
            r.ends >= tick
                && units.get(*id).is_some_and(|u| {
                    matches!(u.kind, EntityKind::Craft | EntityKind::Station) && u.flags.contains(UnitFlags::DYING)
                })
        });
        valid.then(|| Table::from_rows(rows)).flatten().map(|rows| Dying { rows })
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("dying-v1");
        h.u64(self.rows.len() as u64);
        for (id, r) in self.rows.iter() {
            h.u64(id.0 as u64);
            h.u64(r.ends);
            h.u64(r.by.map_or(0, |b| u64::from(b.0) + 1));
        }
    }
}

/// Phase length plus the late ticks, by the unit's speed at hull zero.
pub(crate) fn phase_ticks(speed: Fixed) -> Tick {
    let length = if speed.abs() > DYING_MOVING_SPEED { DYING_MOVING_TICKS } else { DYING_STANDING_TICKS };
    length + DYING_LATE_TICKS
}

/// Roots' phase length plus the late ticks: the speed test first; past it the moving length only
/// when the class drifts ([`sta_content::UnitDef::drifts_when_dying`]), else the standing one;
/// below it the hero length for a hero, else the standing one (read from the executable, static).
pub(crate) fn roots_phase_ticks(speed: Fixed, def: &sta_content::UnitDef) -> Tick {
    let length = if speed.abs() > DYING_MOVING_SPEED {
        if def.drifts_when_dying() { ROOTS_DYING_MOVING_TICKS } else { ROOTS_DYING_STANDING_TICKS }
    } else if def.stats.is_hero == Some(true) {
        DYING_HERO_TICKS
    } else {
        ROOTS_DYING_STANDING_TICKS
    };
    length + DYING_LATE_TICKS
}

/// How long a unit of definition `def` that was at `speed` at hull zero takes to die in `profile`, the late ticks
/// ([`DYING_LATE_TICKS`]) included. Hits while it dies shorten it.
pub fn phase_length(profile: Profile, speed: Fixed, def: &sta_content::UnitDef) -> Tick {
    match profile {
        // Read from the executable, static; not measured.
        Profile::Fo4 => roots_phase_ticks(speed, def),
        // Measured in both games, the hero's long phase read from the executables, static; the Fleet
        // Operations hooks keep the routine (static).
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => {
            if def.stats.is_hero == Some(true) { DYING_HERO_TICKS + DYING_LATE_TICKS } else { phase_ticks(speed) }
        }
        // Ours: a hero has no phase of its own.
        Profile::Native => phase_ticks(speed),
    }
}

/// What an order becomes once the dying units it names are taken out.
pub(crate) enum Living {
    /// It names no dying unit.
    All,
    /// It names some: this is the order without them.
    Some(Order),
    /// It names only dying units: refused.
    None,
}

/// The units an order is given to.
enum Actors<'a> {
    None,
    List(&'a mut Vec<EntityId>),
    One(EntityId),
}

fn actors(order: &mut Order) -> Actors<'_> {
    use Order::*;
    match order {
        Move { units, .. }
        | Stop { units }
        | StopKeepingQueue { units }
        | Attack { units, .. }
        | TacticalAttack { units, .. }
        | Formation { units, .. }
        | Special { units, .. }
        | SpecialPressed { units, .. }
        | Cloak { units, .. }
        | Mine { units, .. }
        | Autonomy { units, .. }
        | Patrol { units, .. }
        | SearchAndDestroy { units }
        | Scout { units }
        | AttackAny { units }
        | AttackPoint { units, .. }
        | TacticalAttackPoint { units, .. }
        | MoveWarp { units, .. }
        | Repair { units, .. }
        | PriorityRepair { units, .. }
        | AttackMode { units, .. }
        | RecycleResources { units, .. }
        | StandDown { units }
        | Colonize { units, .. }
        | Transport { units, .. }
        | Recrew { units, .. }
        | Guard { units, .. }
        | Follow { units, .. }
        | Decommission { units, .. }
        | Alert { units, .. }
        | StopTransport { units }
        | GiftUnits { units, .. }
        | Trade { units, .. } => Actors::List(units),
        TransportHero { source, .. } => Actors::One(*source),
        A1SpecialAttack { caster, .. } => Actors::One(*caster),
        GiftResource { .. } | SetDiplomacy { .. } | SetAlliedVictory(_) => Actors::None,
        Rally { builders, .. } => Actors::List(builders),
        Refit { source: builder, .. } | Build { builder, .. } | BuildFacing { builder, .. } | CancelBuild { builder, .. } => Actors::One(*builder),
    }
}

impl Order {
    /// The units it is given to, for an order given to a list of units.
    pub fn unit_list_mut(&mut self) -> Option<&mut Vec<EntityId>> {
        match actors(self) {
            Actors::List(units) => Some(units),
            Actors::None | Actors::One(_) => None,
        }
    }
}

/// Whether a hit that can do no damage (zero damage, or a target that is phase cloaked or invincible)
/// still shortens a dying unit's phase.
fn harmless_hits_shorten(profile: sta_content::Profile) -> bool {
    use sta_content::Profile::*;
    match profile {
        // The damage routine returns before its dying branch (read from the executables, static; the
        // hooks leave the routine unchanged).
        Sta1Classic | Sta2Classic | Fo3 | FleetOps4 | Fo4 => false,
        // Ours: STA64's earlier rule.
        Native => true,
    }
}

impl Sim {
    /// Whether `id` is in its dying phase.
    pub fn is_dying(&self, id: EntityId) -> bool {
        self.dying.contains(id)
    }

    /// The game-clock tick (`Sim::clock`, not the step count) `id` is removed on, while it is dying.
    pub fn dying_ends(&self, id: EntityId) -> Option<Tick> {
        self.dying.ends(id)
    }

    /// Dying units, ships awaiting priority repair, ships stuffed in a gate, colony ships
    /// descending to the planet they settled (read from the executable, static) and, in a classic
    /// profile, units without a behaviour controller take no new orders.
    ///
    /// No controller ([`sta_content::UnitDef::orders_refused`]): the classic engines store the
    /// order on the object, but only its controller carries orders out, so an object whose
    /// `aiName` attached none never acts on one, whoever gave it (read from the executables,
    /// static). Setting orders (alert, autonomy, attack mode, recrew, decommission, cloak from
    /// the palette) are carried out by the controller too and are refused with the rest. The
    /// Armada II family's mine controller never takes its orders either (`controller`). A stored
    /// order nothing ever acts on is not kept: no query reads it (the command queries read the
    /// current command, which only the controller sets). Gifts change the owner, not the unit's
    /// orders, and production orders are left as they were (their route through the controller
    /// is not traced). What each game does with such an object: [`OrdersWithoutController`].
    pub(crate) fn order_for_the_living(&self, order: &Order, by_script: bool) -> Living {
        let db = self.content.as_deref();
        let refuses = match db.map_or(OrdersWithoutController::Taken, |db| OrdersWithoutController::of(db.profile())) {
            OrdersWithoutController::Taken => false,
            OrdersWithoutController::Refused => true,
            OrdersWithoutController::OnlyAScriptsCloak => !(by_script && matches!(order, Order::Cloak { .. })),
        };
        let controlled = refuses
            && !matches!(order, Order::GiftUnits { .. } | Order::Build { .. } | Order::BuildFacing { .. }
                | Order::CancelBuild { .. } | Order::Rally { .. });
        if !controlled && self.dying.is_empty() && !self.repairs.has_priority() && self.wormhole_transit.stuffed.is_empty() && !self.colonies.any_landing() {
            return Living::All;
        }
        let no_controller = |id| controlled && db.is_some_and(|db| {
            self.units.get(id).and_then(|u| db.unit(u.def)).is_some_and(|def| crate::controller::refuses_orders(db, def))
        });
        let cancel_repair = matches!(order, Order::Stop { .. } | Order::StopKeepingQueue { .. })
            && db.is_some_and(|db| crate::repair::rules::stop_ends_a_priority_repair(db.profile()));
        let busy = |id| self.dying.contains(id) || self.wormhole_transit.is_stuffed(id) || self.colonies.is_landing(id)
            || (!cancel_repair && self.repairs.is_priority(id)) || no_controller(id);
        let mut order = order.clone();
        match actors(&mut order) {
            Actors::None => Living::All,
            Actors::One(id) if busy(id) => Living::None,
            Actors::One(_) => Living::All,
            Actors::List(units) => {
                let before = units.len();
                units.retain(|id| !busy(*id));
                if units.len() == before {
                    Living::All
                } else if units.is_empty() {
                    Living::None
                } else {
                    Living::Some(order)
                }
            }
        }
    }

    /// Start the dying phase of those `killed` (unit, first lethal hitter; in kill order) whose
    /// definition has `dying_phase`, and return the others, which are removed at once.
    pub(crate) fn start_dying(&mut self, db: &ContentDb, killed: Vec<(EntityId, Option<EntityId>)>) -> Vec<(EntityId, Option<EntityId>)> {
        let mut now = Vec::new();
        for (id, by) in killed {
            let Some(u) = self.units.get(id) else {
                now.push((id, by));
                continue;
            };
            if self.dying.contains(id) {
                continue;
            }
            let Some(def) = db.unit(u.def).filter(|d| db.unit_features(d).dying_phase
                && matches!(u.kind, EntityKind::Craft | EntityKind::Station)) else {
                now.push((id, by));
                continue;
            };
            let ends = self.clock.saturating_add(phase_length(db.profile(), u.speed, def));
            self.dying.rows.insert(id, Row { ends, by });
            let u = self.units.get_mut(id).expect("present");
            u.flags = u.flags.with(UnitFlags::DYING, true);
            self.weapons.ammunition.forget_markers(id);
            u.target = None;
            u.omega = Fixed::ZERO;
            match DyingDrift::of(db.profile()) {
                DyingDrift::KeepsSpeed | DyingDrift::Decays => {}
                DyingDrift::CutAndDecays => u.speed = u.speed.min(u.stats.max_speed),
            }
            // Its orders end: attack, scripted job, course, mining and the stuck-order watch.
            self.weapons.stop_attack(&self.units, PlayerId::SCRIPT, &[id]);
            self.scripted.remove(id);
            self.movement.clear(id);
            self.approach_warp.remove(id);
            self.watchdog.remove(id);
            self.economy.cancel(self.content.as_deref(), &self.units, PlayerId::SCRIPT, &[id]);
            // Fleet Operations `destroyed*Cost`: charged in the destroy step at the dying start,
            // once (read from the hooks, static).
            self.charge_destroyed_cost(id);
            self.revoke_officer_cap_bonus(id);
            self.events.push(SimEvent::Dying { id, by });
        }
        now
    }

    /// A script's lethal damage (`Edit::Damage`): the dying phase under the switch, else
    /// removal at once. False when nothing happened.
    pub(crate) fn kill_by_damage(&mut self, id: EntityId) -> bool {
        let Some(db) = self.content.clone() else { return self.despawn(id, None) };
        let now = self.start_dying(&db, vec![(id, None)]);
        match now.first() {
            Some(&(id, by)) => self.despawn(id, by),
            None => true,
        }
    }

    /// The units already dying that the hits in `self.events[from..]` land on, one entry per hit that
    /// counts against the phase. Call before `damage::apply`, while each hit still carries its raw
    /// damage.
    pub(crate) fn hits_on_dying(&self, db: &ContentDb, from: usize) -> Vec<EntityId> {
        if self.dying.is_empty() {
            return Vec::new();
        }
        let harmless_counts = harmless_hits_shorten(db.profile());
        self.events[from..].iter().filter_map(|e| match *e {
            SimEvent::Hit { target, hull, .. } if self.dying.contains(target) => {
                let hurts = || hull > Fixed::ZERO && self.units.get(target).is_some_and(|t| {
                    !self.specials.phased(db, t) && !self.specials.invincible(Some(db), t, self.clock)
                });
                (harmless_counts || hurts()).then_some(target)
            }
            _ => None,
        }).collect()
    }

    /// Each entry of `hits` ([`Sim::hits_on_dying`]) takes [`DYING_HIT_STEP_TICKS`] off its unit's
    /// phase, never past the next tick. Call before this tick's kills start their phases.
    pub(crate) fn shorten_dying(&mut self, hits: &[EntityId]) {
        let next = self.clock + 1;
        for &id in hits {
            if let Some(r) = self.dying.rows.get_mut(id) {
                r.ends = r.ends.saturating_sub(DYING_HIT_STEP_TICKS).max(next);
            }
        }
    }

    /// Remove the units whose phase ends on this tick, ascending id, with `Destroyed` naming
    /// their killer; returns their owners for the elimination check.
    pub(crate) fn remove_dead(&mut self) -> Vec<PlayerId> {
        if self.dying.is_empty() {
            return Vec::new();
        }
        // A paused craft stays in its dying phase.
        for id in self.paused_updates() {
            if let Some(row) = self.dying.rows.get_mut(id) {
                row.ends = row.ends.saturating_add(1);
            }
        }
        let due: Vec<(EntityId, Option<EntityId>)> =
            self.dying.rows.iter().filter(|(_, r)| r.ends <= self.clock).map(|(id, r)| (id, r.by)).collect();
        let mut owners = Vec::new();
        for (id, by) in due {
            owners.extend(self.units.get(id).map(|u| u.owner));
            self.despawn(id, by);
        }
        owners
    }

    /// Move each dying craft at its decaying speed, without turning.
    pub(crate) fn drift_dying(&mut self) {
        if self.dying.is_empty() {
            return;
        }
        let obstacles = if self.confinement.is_active() { self.obstacles() } else { Vec::new() };
        let drift = self.content.as_deref().map_or(DyingDrift::CutAndDecays, |db| DyingDrift::of(db.profile()));
        let paused = self.paused_updates();
        let ids: Vec<EntityId> = self.dying.rows.iter().map(|(id, _)| id).filter(|id| paused.binary_search(id).is_err()).collect();
        for id in ids {
            let radius = self.units.get(id).map_or(Fixed::ZERO, |u| self.full_radius(u.def) * Fixed::from_int(3) / Fixed::from_int(4));
            let dock = self.economy.collision_dock_of(id);
            let Some(u) = self.units.get_mut(id).filter(|u| u.kind == EntityKind::Craft || u.mobile_station) else { continue };
            let previous = u.pos;
            u.omega = Fixed::ZERO;
            match drift {
                DyingDrift::KeepsSpeed => self.black_hole_drift.coast_a1(u),
                DyingDrift::Decays | DyingDrift::CutAndDecays => crate::kinematics::drift(u),
            }
            if self.confinement.is_active() && u.pos != previous {
                crate::avoid::constrain_position(&mut self.confinement, u, previous, radius, &obstacles, dock);
            }
        }
    }
}
