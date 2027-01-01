//! Scripted order variants (SIM-56): `Patrol`, `SearchAndDestroy`, `Scout`,
//! `AI_Attack` without a target and at a point, and the warp move
//! (`Goto(.., warp)`). Implements D5, D9.
//!
//! Each order is a row per craft ([`Job`]); a new move, stop, attack, build or
//! mine order, or any scripted order, replaces it. Rules read from
//! Armada2.exe 1.1 (static; measured where a rule says so):
//!
//! - **Patrol.** A path with type 2 loops: the craft starts at the path's first
//!   point (not the nearest), flies each leg at impulse speed and from the last
//!   point goes back to the first, for ever. There is no ping-pong. It fires at
//!   the best enemy in range on the way and never turns aside for one (the
//!   script's `Patrol` issues GO; only the player's PATROL command halts at red
//!   alert). Being attacked does not interrupt it and an idle-assist order is
//!   not taken (assist is part of the idle state). Each leg is a new move
//!   target, so the stuck-order watch (`watchdog`) restarts its row per leg; a
//!   leg the watch ends ends the patrol (STA64's own safety net).
//!   The player's PATROL command is this order, one per craft, looping between
//!   where the craft was ordered and the point picked. On Armada I that is the
//!   whole rule (#1474; measured on the original): no halt and no pursuit at any
//!   alert level; at green no fire and no flight, at yellow fire at attackers
//!   only, at red at any enemy in reach. The Armada II halt at red alert is not
//!   modelled.
//! - **Search and destroy.** Red alert; fight the best enemy (`targeting`) the
//!   craft's sensors show within `max(scan range, weapon range)`, closing in
//!   by the attack approach; with none, fly to a random point of the map, a new
//!   one on arrival or when the leg is ended. Never ends. Engine detail not
//!   followed: it re-chooses every two seconds (STA64 keeps a target until it
//!   dies or leaves that radius) and warps only while the target warps.
//! - **Scout.** Never fires, cloaks if it can (in the Armada II family only a computer's
//!   craft, by chance: `specials::computer_cloak`). Goes to random places near its
//!   start point in a radius of 500 that it has not been to; none left: the
//!   radius grows by 500 up to the map's diagonal, then any point of the map.
//!   Never ends. The engine's explored-tile map is approximated by 500-unit
//!   cells (the tile size was not read) and its warp at high autonomy is not
//!   modelled. In the Armada II family a computer player's scouts roam the map
//!   outside missions instead, a scout not at red alert flees when hit or from an armed
//!   enemy, and a person's stays out of harmful nebulae ([`a2_scout`]). Armada I uses the nearest reachable unexplored cell
//!   from its owner's strategic grid and expands the search around the order's origin.
//! - **Attack without a target** (`AttackAny`): take the best enemy in sensor
//!   range, approach and fight it, take the next after it dies, and stop when
//!   none is seen. Not an attack-move. In the Armada II family an attack whose target dies, loses
//!   its crew or changes sides goes on as one (`Sim::lose_targets`); at green alert it ends, at
//!   yellow the craft closes in but fires only as its opportunity fire does (measured in Roots). Low autonomy's end state (the engine
//!   probably holds) is not measured; every autonomy stops here.
//! - **Attack at a point** (`AttackPoint`; also the player's armed Attack on open
//!   space, #1151): fly to within weapon range minus 50 of the point at combat
//!   speed (stock), firing nothing, then stop; idle, the craft then fires at
//!   what is in range. Measured on stock Armada II (it stopped at the distance an
//!   attack on a unit stops at, and only then fired at an enemy it had passed
//!   within range). A
//!   craft that cannot attack drops the order. A stock artillery mount
//!   continues to fire at a visible point while the order is active (static).
//! - **Armada I point attacks.** Both orders can fire on enemies within range
//!   during approach. The direct order stops at regular weapon range, less an
//!   approach buffer measured from the craft's surface. The AI order can use
//!   special weapon range and searches for enemies at arrival. Both approach
//!   at impulse once inside the corresponding weapon range (static).
//! - **Warp move.** `GO_WARP` asks for warp when the goal is more than 800
//!   (`cfgTOO_CLOSE_TO_WARP`) away and then is a plain move; STA64 warps like an
//!   attack approach does (aligned, above 0.9 of impulse speed, out at the
//!   engine's lead distance). Whether the engine's extra team gate lets it
//!   warp is not established.
//! - **Plain move on Armada I (SIM-64).** A physics ODF with `tooCloseForWarp`
//!   (and `headingCloseEnoughForWarp`, degrees) makes every plain move a warp
//!   move: warp while the goal is farther than `tooCloseForWarp` and the craft
//!   faces it (STA64 keeps the tight 0.99 heading gate; the band is read but
//!   not used, since its warp does not steer), impulse otherwise; no speed gate,
//!   no player modifier. Read from the executable (Armada.exe 1.2), static; the
//!   drop-out uses the lead above (the engine stops at `tooCloseToTurn` and
//!   coasts: not measured). A unit without the key never warps on a plain move.
//!
//! State is in snapshots (format 21; the guard order, appended to the job rows, from format 33) and in the digest once any exists.

pub(crate) mod a1_scout;
pub(crate) mod a2_scout;
mod rules;
#[cfg(test)]
mod a2_scout_tests;
mod flow;
#[cfg(test)]
mod flow_tests;
pub(crate) mod a1_special_attack;
mod special_press;
pub(crate) mod missile_detonator;
pub use a1_scout::A1Scout;
pub use a2_scout::ScoutWatch;
use a1_special_attack::SpecialAttack;
mod follow;
pub(crate) use follow::{Go, Toward};
#[cfg(test)]
mod follow_tests;
mod guard;
pub use guard::{can_guard, takes_any_ward};
#[cfg(test)]
mod guard_tests;
#[cfg(test)]
mod guard_a2_tests;
#[cfg(test)]
mod guard_swap_tests;
#[cfg(test)]
mod warp_gate_tests;
#[cfg(test)]
mod warp_switch_tests;
#[cfg(test)]
mod warp_option_tests;

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

use crate::combat::rules::{TargetChoice, WithoutABest};
use crate::combat::targeting;
use crate::command::Order;
use crate::kinematics::Plan;
use crate::movement::approach;
use crate::world::{Entity, EntityKind, Fnv, Table};
use crate::Sim;

/// Where a warp move asks for warp: strictly farther than this from the point it flies to,
/// centre to point. The rules file's `cfgTOO_CLOSE_TO_WARP` (`Rules::approach`, #1102; read
/// from the executable, static), or its INTERIM default without content or without the key.
/// INTERIM too: the original tests it once, when the order is handled; STA64 tests it at
/// every attempt to enter warp.
fn too_close_to_warp(sim: &Sim) -> Fixed {
    sim.content.as_deref().map_or(sta_content::ApproachRules::DEFAULT_TOO_CLOSE_TO_WARP, |db| db.rules().approach().too_close_to_warp)
}

/// Armada I's tactical approach includes the special weapon group (static executable).
pub(crate) fn a1_attack_range(db: &sta_content::ContentDb, def: &sta_content::UnitDef, tactical: bool) -> Fixed {
    let regular = approach::attack_range(db, def).unwrap_or(Fixed::ZERO);
    if !tactical {
        return regular;
    }
    let special = def.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key))
        .filter(|weapon| weapon.base.special == Some(true) || crate::specials::is_special(weapon))
        .map(|weapon| weapon.range).max().unwrap_or(Fixed::ZERO);
    regular.max(special)
}

fn a1_tactical_point_reached(db: &sta_content::ContentDb, unit: &Entity, at: Vec3) -> bool {
    let Some(def) = db.unit(unit.def) else { return true };
    a1_point_distance(unit.pos, at, def.radius) <= a1_attack_range(db, def, true) - Fixed::from_int(50)
}

fn a1_point_distance(from: Vec3, at: Vec3, radius: Fixed) -> Fixed {
    use crate::combat::ordnance_motion::{difference, length};
    length(difference(at, from)) - radius
}

/// Scout cells and radius step.
const CELL: i32 = 500;

/// One craft's scripted order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Job {
    /// `leg`: the index of the point it is flying to; the one after it is
    /// queued, so the course never ends at the craft's own position. `by_script`: a mission script
    /// gave it, which the original flies as a move along a looped path (`replacement::orders`).
    Patrol { points: Vec<Vec3>, leg: usize, by_script: bool },
    SearchAndDestroy,
    /// `watch`: the Armada II family's roaming and flight ([`a2_scout`]).
    Scout { start: Vec3, radius: Fixed, dest: Option<Vec3>, explored: Vec<(i32, i32)>, cloaked: bool, watch: ScoutWatch },
    AttackAny,
    AttackPoint { at: Vec3 },
    Warp,
    /// Appended (LUA-39): see [`guard`](self::guard). `offset`: the station offset taken when
    /// the order is given (Armada II family; read in the ward's facing frame every tick).
    Guard { ward: EntityId, offset: Vec3 },
    /// Armada I Stand Down, until another task replaces it.
    StandDown,
    TacticalAttackPoint { at: Vec3 },
    /// The entity target is carried by the normal weapons attack row.
    TacticalAttack,
    A1Scout(A1Scout),
    /// Appended: see [`follow`](self::follow). `offset`: its place beside the ship. `warp`: it may warp on its way there.
    /// `rest`: where the ship was when the follower could get no nearer; it waits until the ship has moved from there.
    Follow { target: EntityId, offset: Vec3, warp: bool, rest: Option<Vec3> },
}

/// Active process modes queried by mission scripts (Armada I and II).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum A1OrderMode {
    Stop,
    Attack,
    TacticalAttack,
    SpecialAttack,
    Other,
}

impl Sim {
    /// Every profile: the Armada II mode queries (`InStopMode`, `InAttackMode`,
    /// `OutOfSpecialAttackMode`, `GetCurrentCommand`) read the same process state. An Armada II
    /// family unit without a behaviour controller, or with the mine controller, has no craft
    /// process and so no mode: it is in neither stop nor attack mode, nor out of special attack
    /// (read from the executable, static; #2400).
    pub(crate) fn a1_order_modes(&self) -> Vec<(EntityId, A1OrderMode)> {
        self.units.iter().filter_map(|unit| {
            let id = unit.id;
            if !matches!(unit.kind, EntityKind::Craft | EntityKind::Station) || unit.hull[0] <= Fixed::ZERO
                || unit.flags.contains(crate::view::UnitFlags::DYING) || !self.takes_up_commands(id)
            {
                return None;
            }
            if self.scripted.special_attacks.get(id).is_some() {
                return Some((id, A1OrderMode::SpecialAttack));
            }
            let mode = match self.scripted.job(id) {
                Some(Job::TacticalAttack | Job::TacticalAttackPoint { .. } | Job::AttackAny) => A1OrderMode::TacticalAttack,
                Some(Job::AttackPoint { .. }) => A1OrderMode::Attack,
                _ if self.weapons.attack_of(id).is_some() => A1OrderMode::Attack,
                None if unit.target.is_none() && self.movement.course(id).is_none()
                    && !self.economy.is_mining(id) && self.transports.target_of(id).is_none()
                    && !self.production.is_deploying(id) && !self.production.is_welding(id)
                    && !self.repairs.guided(id) && self.repairs.beam_of(id).is_none()
                    && !self.wormhole_transit.in_transit(id) => A1OrderMode::Stop,
                _ => A1OrderMode::Other,
            };
            Some((id, mode))
        }).collect()
    }
}

/// Every craft's scripted order, ascending id.
#[derive(Debug, Clone, Default)]
pub struct Scripted {
    rows: Table<Job>,
    /// The moves made to an object that stands still ([`follow`](self::follow)).
    toward: Table<Toward>,
    special_attacks: Table<SpecialAttack>,
    /// This tick's Armada II family guard decisions, made by [`Sim::step_scripted`] and read
    /// by the weapons and the kinematics later in the same tick; not state of its own (never
    /// saved or hashed, emptied at the start of every scripted step).
    pub(crate) guard_tick: guard::GuardTick,
}

impl Scripted {
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.toward.is_empty() && self.special_attacks.is_empty()
    }
    pub(crate) fn remove(&mut self, id: EntityId) {
        self.rows.remove(id);
        self.toward.remove(id);
        self.special_attacks.remove(id);
    }
    pub(crate) fn replace_actor(&mut self, old: EntityId, new: EntityId) {
        if let Some(job) = self.rows.remove(old) {
            self.rows.insert(new, job);
        }
        if let Some(toward) = self.toward.remove(old) {
            self.toward.insert(new, toward);
        }
        if let Some(process) = self.special_attacks.remove(old) {
            self.special_attacks.insert(new, process);
        }
        for (_, job) in self.rows.iter_mut() {
            if let Job::Guard { ward, .. } = job && *ward == old {
                *ward = new;
            }
        }
        for (_, process) in self.special_attacks.iter_mut() {
            process.replace_target(old, new);
        }
    }
    /// Whoever goes to or follows `old` goes on with `new`, which takes its place.
    pub(crate) fn replace_goal(&mut self, old: EntityId, new: EntityId) {
        for (_, job) in self.rows.iter_mut() {
            if let Job::Follow { target, .. } = job && *target == old {
                *target = new;
            }
        }
        for (_, toward) in self.toward.iter_mut() {
            if toward.object == old {
                toward.object = new;
            }
        }
    }
    /// The guard `id` goes on with another ward, at the offset it has.
    fn set_ward(&mut self, id: EntityId, next: EntityId) {
        if let Some(Job::Guard { ward, .. }) = self.rows.get_mut(id) {
            *ward = next;
        }
    }
    pub fn job(&self, id: EntityId) -> Option<&Job> {
        self.rows.get(id)
    }
    pub(crate) fn is_warp(&self, id: EntityId) -> bool {
        !self.a1_special_detouring(id) && matches!(self.rows.get(id), Some(Job::Warp | Job::Follow { warp: true, .. }))
    }
    /// The warp move `id` goes on as an ordinary one.
    fn warp_no_more(&mut self, id: EntityId) {
        self.rows.remove(id);
    }
    pub(crate) fn stand_down(&mut self, id: EntityId) {
        self.rows.insert(id, Job::StandDown);
    }
    /// The attack of the craft `id` lost the target it was given for and goes on as one without a target. A craft
    /// under another task keeps that. Only craft have rows here: a snapshot refuses any other.
    pub(crate) fn attack_on_without_a_target(&mut self, id: EntityId) {
        if self.rows.get(id).is_none() {
            self.rows.insert(id, Job::AttackAny);
        }
    }
    /// The craft that attack without a target, ascending.
    pub(crate) fn attacking_without_a_target(&self) -> Vec<EntityId> {
        self.rows.iter().filter_map(|(id, job)| matches!(job, Job::AttackAny).then_some(id)).collect()
    }
    pub(crate) fn tactical_attack(&mut self, ids: &[EntityId]) {
        for &id in ids {
            self.rows.insert(id, Job::TacticalAttack);
        }
    }
    /// Craft whose current task suppresses autonomous fire.
    pub(crate) fn holding_fire(&self) -> Vec<EntityId> {
        self.rows.iter().filter_map(|(id, job)| matches!(job, Job::Scout { .. } | Job::A1Scout(_) | Job::StandDown).then_some(id)).collect()
    }
    /// Direct point attacks supply the position separately from entity targets.
    pub(crate) fn attack_points(&self) -> Vec<(EntityId, Vec3)> {
        self.rows.iter().filter_map(|(id, job)| match job {
            Job::AttackPoint { at } => Some((id, *at)),
            _ => None,
        }).collect()
    }
    /// Every guard with its ward, ascending guard id.
    pub(crate) fn guards(&self) -> Vec<(EntityId, EntityId)> {
        self.rows.iter().filter_map(|(id, j)| match j {
            Job::Guard { ward, .. } => Some((id, *ward)),
            _ => None,
        }).collect()
    }
    pub(crate) fn to_rows(&self) -> Vec<(EntityId, Job)> {
        let Scripted {
            rows,
            toward: _,          // `toward_rows`
            special_attacks: _, // `a1_special_rows`
            guard_tick: _,      // made and read within one tick
        } = self;
        rows.iter().map(|(id, j)| (id, j.clone())).collect()
    }
    pub(crate) fn from_rows(rows: Vec<(EntityId, Job)>) -> Option<Scripted> {
        // A scout's explored cells ascend and its radius is a sane size (a
        // forged huge one would stall the destination search).
        let near = |at: &Vec3| [at.x, at.y, at.z].iter().all(|c| c.abs() <= Fixed::from_int(1_000_000));
        let sane = |j: &Job| match j {
            Job::Scout { radius, explored, .. } => {
                *radius > Fixed::ZERO && *radius <= Fixed::from_int(1_000_000) && explored.windows(2).all(|w| w[0] < w[1])
            }
            Job::A1Scout(job) => job.valid(),
            // A forged far one would overflow the station's place.
            Job::Guard { offset, .. } => near(offset),
            Job::Follow { offset, rest, .. } => near(offset) && rest.as_ref().is_none_or(near),
            _ => true,
        };
        if !rows.iter().all(|(_, j)| sane(j)) {
            return None;
        }
        Some(Scripted { rows: Table::from_rows(rows)?, toward: Table::default(), special_attacks: Table::default(), guard_tick: guard::GuardTick::default() })
    }
    pub(crate) fn toward_rows(&self) -> Vec<(EntityId, Toward)> {
        self.toward.iter().map(|(id, t)| (id, *t)).collect()
    }
    /// The objects of moves, from a snapshot; `None` unless ascending.
    pub(crate) fn restore_toward(&mut self, rows: Vec<(EntityId, Toward)>) -> Option<()> {
        self.toward = Table::from_rows(rows)?;
        Some(())
    }
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("scripted-orders-v1");
        h.u64(self.rows.len() as u64);
        let v3 = |h: &mut Fnv, p: &Vec3| {
            for f in [p.x, p.y, p.z] {
                h.fixed(f);
            }
        };
        for (id, j) in self.rows.iter() {
            h.u64(id.0 as u64);
            match j {
                Job::Patrol { points, leg, by_script } => {
                    h.u64(1);
                    if *by_script {
                        h.str("by-script");
                    }
                    h.u64(*leg as u64);
                    h.u64(points.len() as u64);
                    points.iter().for_each(|p| v3(h, p));
                }
                Job::SearchAndDestroy => h.u64(2),
                Job::Scout { start, radius, dest, explored, cloaked, watch } => {
                    h.u64(3);
                    v3(h, start);
                    h.fixed(*radius);
                    match dest {
                        Some(d) => {
                            h.u64(1);
                            v3(h, d);
                        }
                        None => h.u64(0),
                    }
                    h.u64(explored.len() as u64);
                    for (a, b) in explored {
                        h.u64(*a as u32 as u64);
                        h.u64(*b as u32 as u64);
                    }
                    h.u64(u64::from(*cloaked));
                    watch.hash_into(h);
                }
                Job::AttackAny => h.u64(4),
                Job::AttackPoint { at } => {
                    h.u64(5);
                    v3(h, at);
                }
                Job::TacticalAttackPoint { at } => {
                    h.u64(9);
                    v3(h, at);
                }
                Job::TacticalAttack => h.u64(10),
                Job::A1Scout(job) => {
                    h.u64(11);
                    job.hash_into(h);
                }
                Job::Warp => h.u64(6),
                Job::StandDown => h.u64(8),
                Job::Guard { ward, offset } => {
                    h.u64(7);
                    h.u64(ward.0 as u64);
                    v3(h, offset);
                }
                Job::Follow { target, offset, warp, rest } => {
                    h.u64(12);
                    h.u64(target.0 as u64);
                    v3(h, offset);
                    h.u64(u64::from(*warp));
                    h.u64(u64::from(rest.is_some()));
                    if let Some(at) = rest {
                        v3(h, at);
                    }
                }
            }
        }
        if !self.toward.is_empty() {
            h.str("moves-to-objects");
            h.u64(self.toward.len() as u64);
            for (id, Toward { object, at }) in self.toward.iter() {
                h.u64(u64::from(id.0));
                h.u64(u64::from(object.0));
                v3(h, at);
            }
        }
        if !self.special_attacks.is_empty() {
            h.str("a1-special-attacks-v1");
            h.u64(self.special_attacks.len() as u64);
            for (id, process) in self.special_attacks.iter() {
                h.u64(u64::from(id.0));
                process.hash_into(h, v3);
            }
        }
    }
}

fn flat(a: Vec3, b: Vec3) -> Fixed {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
}

impl Sim {
    /// Drop the scripted orders of `ids` (a new ordinary order replaces them).
    /// Only crafts `player` may order lose theirs (any, for scripts and the bench).
    pub(crate) fn clear_scripted(&mut self, player: PlayerId, ids: &[EntityId]) {
        let ramming = self.content.as_deref().is_some_and(|db| db.profile().has_fo_hook())
            && self.specials.has_fleet_ram();
        if self.scripted.is_empty() && !ramming && !self.watchdog.minds_orders() {
            return;
        }
        for &id in ids {
            if !self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player) {
                continue;
            }
            if ramming { self.specials.cancel_fleet_ram(id); }
            self.watchdog.ordered(id);
            self.scripted.special_attacks.remove(id);
            self.scripted.toward.remove(id);
            if matches!(self.scripted.rows.remove(id), Some(Job::Warp | Job::Follow { warp: true, .. })) {
                self.approach_warp.end(id);
            }
        }
    }

    /// The crafts `player` may give `units` a scripted order, ascending.
    fn scripted_takers(&self, player: PlayerId, units: &[EntityId]) -> Vec<EntityId> {
        let mut ids: Vec<EntityId> = units
            .iter()
            .copied()
            .filter(|&id| {
                !self.production.is_welding(id)
                    && self.unit(id).is_some_and(|u| u.orderable() && (!player.is_player() || u.owner == player) && u.hull[0] > Fixed::ZERO)
            })
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// Take a scripted order (see the module docs); false when no craft could.
    pub(crate) fn apply_scripted(&mut self, player: PlayerId, order: &Order) -> bool {
        let units = match order {
            Order::Patrol { units, .. }
            | Order::SearchAndDestroy { units }
            | Order::Scout { units }
            | Order::AttackAny { units }
            | Order::AttackPoint { units, .. }
            | Order::TacticalAttackPoint { units, .. }
            | Order::MoveWarp { units, .. }
            | Order::Guard { units, .. }
            | Order::Follow { units, .. } => units,
            _ => return false,
        };
        let ids = self.scripted_takers(player, units);
        let ids = match order {
            Order::Guard { ward, .. } => self.guard_takers(player, ids, self.current_ward(*ward)),
            Order::Follow { target, .. } => ids.into_iter().filter(|id| id != target && self.units.get(*id).is_some_and(|u| u.kind == EntityKind::Craft)).collect(),
            // An unarmed craft drops an attack at a point as it drops one on a unit, and keeps
            // what it was doing.
            Order::SearchAndDestroy { .. } => match self.content.clone() {
                // Refused from a craft without the COMBAT type bit (Armada II family).
                Some(db) => self.with_combat_bit(&db, &ids),
                None => ids,
            },
            Order::AttackPoint { .. } | Order::TacticalAttackPoint { .. } => match self.content.clone() {
                Some(db) => ids.into_iter().filter(|&id| crate::combat::weapons::takes_attack_order(&db, &self.units, player, id)).collect(),
                None => ids,
            },
            _ => ids,
        };
        if ids.is_empty() || matches!(order, Order::Patrol { points, .. } if points.is_empty()) {
            return false;
        }
        if let Order::MoveWarp { to, queue: true, .. } = order {
            self.append_warp_move(player, &ids, *to);
            return true;
        }
        // Like every order that replaces what a craft is doing.
        self.weapons.stop_attack(&self.units, player, &ids);
        self.economy.cancel_keeping_node(self.content.as_deref(), &self.units, player, &ids);
        if let Some(db) = self.content.clone() {
            self.production.cancel(&db, &self.units, &mut self.economy, player, &ids);
        }
        // A warp course replacement is evaluated against the ship's current
        // phase. An aligned extension keeps cruising; a turn starts warp-out.
        if matches!(order, Order::MoveWarp { .. }) {
            for &id in &ids {
                self.scripted.toward.remove(id);
            }
        } else {
            self.clear_scripted(player, &ids);
        }
        for &id in &ids {
            self.watchdog.remove(id);
            self.movement.clear_waypoints(id);
        }
        match order {
            Order::Patrol { points, .. } => {
                let points: Vec<Vec3> = points.iter().map(|&p| self.clamp_move_goal(p)).collect();
                if points.len() < 2 {
                    // A one-point path is a plain move there: the order has
                    // nothing to loop over.
                    let Some(&to) = points.first() else { return false };
                    for &id in &ids {
                        self.set_target(id, Some(to));
                    }
                } else {
                    for &id in &ids {
                        self.set_target(id, Some(points[0]));
                        self.movement.set_waypoints(id, vec![points[1]]);
                        self.scripted.rows.insert(id, Job::Patrol { points: points.clone(), leg: 0, by_script: self.script_order });
                    }
                }
            }
            Order::SearchAndDestroy { .. } => {
                for &id in &ids {
                    self.set_target(id, None);
                    self.scripted.rows.insert(id, Job::SearchAndDestroy);
                }
            }
            Order::Scout { .. } => {
                let native = self.a1_scout_supported();
                for &id in &ids {
                    let (start, owner) = self.unit(id).map_or((Vec3::ZERO, PlayerId::SCRIPT), |u| (u.pos, u.owner));
                    self.set_target(id, None);
                    // A roaming scout's first point is where it was given the order.
                    let dest = self.scout_roam(owner).map(|_| start);
                    let order = if native {
                        Job::A1Scout(A1Scout::new(start, self.clock))
                    } else {
                        Job::Scout { start, radius: Fixed::from_int(CELL), dest, explored: Vec::new(), cloaked: false, watch: ScoutWatch::default() }
                    };
                    self.scripted.rows.insert(id, order);
                }
            }
            Order::AttackAny { .. } => {
                for &id in &ids {
                    self.set_target(id, None);
                    self.scripted.rows.insert(id, Job::AttackAny);
                }
            }
            Order::AttackPoint { at, .. } | Order::TacticalAttackPoint { at, .. } => {
                let job = if matches!(order, Order::TacticalAttackPoint { .. }) {
                    Job::TacticalAttackPoint { at: *at }
                } else {
                    Job::AttackPoint { at: *at }
                };
                for &id in &ids {
                    self.set_target(id, Some(*at));
                    self.scripted.rows.insert(id, job.clone());
                }
            }
            // Not queued (the queued one was appended above): the course is replaced.
            Order::MoveWarp { to, mode, .. } => {
                let to = self.clamp_move_goal(*to);
                let mut warp_ids = ids.clone();
                warp_ids.sort();
                warp_ids.dedup();
                for &id in &warp_ids {
                    // Not under `warp_shape`: a craft at warp follows the new order at warp
                    // (measured), so nothing ends here.
                    if self.approach_warp.contains(id)
                        && let Some(unit) = self.units.get(id)
                        && !self.warp_shape_on(unit)
                    {
                        let (dx, dz) = (to.x - unit.pos.x, to.z - unit.pos.z);
                        let (hx, hz) = unit.heading;
                        // Small angles can still put a distant destination far
                        // off the current warp line. Brake at the course change.
                        if (hx * dz - hz * dx).abs() > crate::kinematics::arrive_distance() {
                            self.approach_warp.end(id);
                        }
                    }
                    self.scripted.rows.insert(id, Job::Warp);
                }
                let routes = self.plan_group_move(&warp_ids, to, false, *mode);
                for (id, pts) in routes {
                    let pts: Vec<Vec3> = pts.into_iter().map(|p| self.clamp_move_goal(p)).collect();
                    if let Some(&first) = pts.first() {
                        self.set_target(id, Some(first));
                        self.movement.set_waypoints(id, pts[1..].to_vec());
                    }
                }
            }
            Order::Guard { ward, .. } => {
                // STA64's own: with a ward that was already replaced, the offset is measured from the one in
                // its place. The original stores a zero offset then (read from the executable, static).
                let ward = self.current_ward(*ward);
                if player.is_player()
                    && self.content.as_deref().is_some_and(|db| crate::alert::rules::a_guard_order_sets_red(db.profile()))
                {
                    self.order_alert(player, &ids, crate::command::AlertState::Red);
                }
                for &id in &ids {
                    let offset = self.guard_offset(id, ward);
                    self.set_target(id, None);
                    self.scripted.rows.insert(id, Job::Guard { ward, offset });
                }
            }
            Order::Follow { target, warp, .. } => {
                for &id in &ids {
                    let offset = self.follow_offset(id, *target);
                    self.set_target(id, None);
                    self.scripted.rows.insert(id, Job::Follow { target: *target, offset, warp: *warp, rest: None });
                }
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn replace_job_for_queued_move(&mut self, player: PlayerId, ids: &[EntityId]) {
        if self.scripted.is_empty() { return; }
        let replaced: Vec<_> = ids.iter().copied()
            // An attack without a target ends with the enemy it is on, as an ordered one does before a queued move.
            .filter(|&id| matches!(self.scripted.job(id), Some(Job::Patrol { .. } | Job::StandDown | Job::Follow { .. })) || self.attacks_without_a_target(id))
            .collect();
        // A follower never gets to the end of its way: it leaves for the new point at once.
        for &id in &replaced {
            if matches!(self.scripted.job(id), Some(Job::Follow { .. })) && self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player) {
                self.set_target(id, None);
            }
        }
        self.clear_scripted(player, &replaced);
    }

    /// A queued warp move appends: STA64's own rule (#1173). In the original a new move
    /// order replaces the course for warp and plain moves alike (read from the executable,
    /// static; not measured; one profile only).
    ///
    /// It is appended as a queued plain move is (`move_group`): a craft that is flying or
    /// attacking keeps what it is doing and its earlier legs and gets `to` as its last leg;
    /// an idle craft starts for `to` at once. A queued move replaces Patrol and Stand Down, and an attack
    /// without a target becomes one on the enemy it is on.
    ///
    /// Warp is a property of the craft's whole course ([`Job::Warp`] ends when no leg is
    /// left), not of one leg: from this order on the craft warps on every leg that is far
    /// and aligned enough, the ones queued before it included. A craft that has another
    /// scripted order keeps it and flies the appended leg as a plain one.
    fn append_warp_move(&mut self, player: PlayerId, ids: &[EntityId], to: Vec3) {
        let to = self.clamp_move_goal(to);
        self.replace_job_for_queued_move(player, ids);
        for &id in ids {
            // As every re-issued order: the stuck-order watch starts afresh, so what it
            // counted on the legs before cannot end the order and drop the new leg.
            self.watchdog.remove(id);
            let idle = self.unit(id).is_some_and(|u| u.target.is_none()) && self.weapons.attack_of(id).is_none();
            if idle {
                self.set_target(id, Some(to));
                self.movement.clear_waypoints(id);
            } else {
                self.movement.push_waypoint(id, to);
            }
            if self.scripted.job(id).is_none() {
                self.scripted.rows.insert(id, Job::Warp);
            }
        }
    }

    /// A plain move of a craft whose physics ODF has `tooCloseForWarp`
    /// (Armada I; SIM-64) is flown like a warp move: past that distance the
    /// engine moves at warp, while the craft faces its goal. Crafts with a
    /// scripted order or an attack keep it; Armada II and Fleet Operations
    /// physics have no such key, so their plain moves never warp.
    pub(crate) fn auto_warp_moves(&mut self, player: PlayerId, ids: &[EntityId]) {
        // Armada I's model (SIM-66) has no warp phase: the throttle multiplier
        // is part of the plain move, so a craft the model flies has no job to
        // start. Decided per unit: one the model has no parameters for keeps it.
        let a1_on = self
            .content
            .as_deref()
            .is_some_and(|db| crate::kinematics::Model::for_content(db) == crate::kinematics::Model::A1);
        for &id in ids {
            let Some(u) = self.units.get(id) else { continue };
            if (player.is_player() && u.owner != player)
                || (a1_on
                    && self
                        .content
                        .as_deref()
                        .is_some_and(|db| crate::kinematics::a1::params(db, u.def).is_some()))
                || !u.orderable()
                || self.economy.is_mining(id)
                || self.production.is_deploying(id)
                || u.kind != EntityKind::Craft
                || u.stats.too_close_for_warp <= Fixed::ZERO
                // A warp leg above impulse, or the slower aligned leg of a warp
                // speed below it (LUA-31); equal or zero has no leg.
                || (u.stats.warp_speed <= u.stats.max_speed && crate::warp_override::slow_leg(u.stats.warp_speed, u.stats.max_speed).is_none())
                || u.stats.max_speed <= crate::speed_override::HELD_SPEED
                || self.scripted.job(id).is_some()
                || self.weapons.attack_of(id).is_some()
            {
                continue;
            }
            self.scripted.rows.insert(id, Job::Warp);
        }
    }

    pub(crate) fn random_unit(&mut self) -> Fixed {
        let r = self.rng.next_u64();
        Fixed::from_int(((r >> 40) & 0xFFFF) as i32) / Fixed::from_int(65536)
    }

    /// A random point of the map (the unit's height), or `None` with no map bounds.
    fn random_map_point(&mut self, y: Fixed) -> Option<Vec3> {
        let (lo, hi) = self.bounds?;
        let (a, b) = (self.random_unit(), self.random_unit());
        Some(Vec3 { x: lo.x + (hi.x - lo.x) * a, y, z: lo.z + (hi.z - lo.z) * b })
    }

    /// The scripted orders' per-tick work: choose targets and destinations,
    /// advance patrols, end the orders that are done. Runs before the attack
    /// approach, so an attack set here steers in the same tick.
    pub(crate) fn step_scripted(&mut self) {
        let native_scout = self.a1_scout_supported();
        if native_scout {
            self.mark_a1_exploration();
        }
        self.scripted.guard_tick = guard::GuardTick::default();
        if self.scripted.is_empty() {
            return;
        }
        let mut ids: Vec<EntityId> = self.scripted.rows.iter().filter_map(|(id, job)| (!matches!(job, Job::StandDown)).then_some(id)).collect();
        if !self.scripted.special_attacks.is_empty() {
            ids.extend(self.scripted.special_attacks.iter().map(|(id, _)| id));
            ids.sort_unstable();
            ids.dedup();
        }
        if ids.is_empty() && self.scripted.toward.is_empty() { return; }
        let Some(db) = self.content.clone() else { return };
        self.step_toward();
        let unplaced = self.settle_follow_places(&db);
        let armada_one = db.profile() == sta_content::Profile::Sta1Classic;
        let (players, rel, unlike) = (self.players.clone(), self.relations.clone(), self.enemy_of_all.clone());
        let dip = crate::relations::Diplomacy::new(&players, &rel).with_unlike(&unlike);
        let seats = !self.players.is_empty();
        let visibility = if seats { crate::sensors::compute_memo(&mut self.nav.sight, &self.units, Some(&db), dip, &self.specials, &self.subsystems, self.clock, self.bounds).shared } else { Vec::new() };
        for id in ids {
            let Some(u) = self.units.get(id) else {
                self.scripted.remove(id);
                continue;
            };
            if self.scripted.special_attacks.get(id).is_some() {
                self.step_a1_special_attack(&db, id);
                continue;
            }
            let Some(job) = self.scripted.rows.get(id).cloned() else { continue };
            let (pos, owner, has_target) = (u.pos, u.owner, u.target.is_some());
            let idle_course = self.movement.course(id).is_none_or(|c| c.waypoints.is_empty());
            match job {
                Job::StandDown => {}
                Job::Patrol { points, leg, by_script } => {
                    let n = points.len();
                    let attacking = self.weapons.attack_of(id).is_some();
                    if !has_target && idle_course && !attacking {
                        // Starting, or the leg was ended under it: fly the current point again.
                        self.set_target(id, Some(points[leg]));
                        self.movement.set_waypoints(id, vec![points[(leg + 1) % n]]);
                    } else if idle_course && has_target && !attacking {
                        // The queued point became the target: queue the one after it.
                        let leg = (leg + 1) % n;
                        self.movement.set_waypoints(id, vec![points[(leg + 1) % n]]);
                        self.scripted.rows.insert(id, Job::Patrol { points, leg, by_script });
                    }
                }
                Job::Warp => {
                    // Over when no leg is left (queued legs keep the warp move going).
                    if !has_target && idle_course {
                        self.scripted.remove(id);
                        self.approach_warp.end(id);
                    }
                }
                Job::TacticalAttackPoint { at } if has_target && !a1_tactical_point_reached(&db, u, at) => {}
                Job::AttackPoint { at } => {
                    let Some(def) = db.unit(u.def) else {
                        self.set_target(id, None);
                        self.scripted.remove(id);
                        continue;
                    };
                    // A direct ground attack approaches until a location mount can fire.
                    let artillery_range = def.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key))
                        .filter(|weapon| crate::combat::weapons::regular_artillery(weapon))
                        .map(|weapon| weapon.range).max();
                    let reach = artillery_range.or_else(|| approach::attack_range(&db, def)).unwrap_or(Fixed::ZERO);
                    let buffer = Fixed::from_int(50);
                    let reached = if armada_one && artillery_range.is_none() {
                        a1_point_distance(pos, at, def.radius) <= reach - buffer
                    } else {
                        flat(pos, at) <= (reach - buffer).max(Fixed::ZERO)
                    };
                    if reached || !has_target {
                        self.set_target(id, None);
                        // The native attack process keeps the firing task while a point is in artillery range.
                        if artillery_range.is_none() || !reached {
                            self.scripted.remove(id);
                        }
                    }
                }
                Job::TacticalAttack if self.weapons.attack_of(id).and_then(|target| self.units.get(target))
                    .is_some_and(|target| target.hull[1] > Fixed::ZERO && !target.flags.contains(crate::view::UnitFlags::DYING)) => {}
                Job::SearchAndDestroy | Job::AttackAny | Job::TacticalAttackPoint { .. } | Job::TacticalAttack => {
                    let Some(def) = db.unit(u.def) else { continue };
                    let reach = def.sensor.max(approach::attack_range(&db, def).unwrap_or(Fixed::ZERO));
                    if !dip.is_seat(owner) {
                        continue;
                    }
                    let seen = seats.then(|| visibility.iter().find(|(p, _)| *p == owner).map_or(&[][..], |(_, ids)| ids.as_slice()));
                    let derelicts = targeting::Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
                    let derelicts = if matches!(job, Job::SearchAndDestroy) { derelicts.searching() } else { derelicts };
                    // Armada II family: an attack without a target looks for none at green, and at yellow only
                    // for the best-scoring one (measured in Roots but for the score, which is static).
                    let level = if matches!(job, Job::AttackAny) && crate::combat::rules::an_attack_outlives_its_target(db.profile()) {
                        self.alerts.state(id)
                    } else {
                        crate::command::AlertState::Red
                    };
                    if level == crate::command::AlertState::Green {
                        self.weapons.stop_attack(&self.units, PlayerId::SCRIPT, &[id]);
                        self.set_target(id, None);
                        self.scripted.remove(id);
                        continue;
                    }
                    // A target marked invalid for the craft's team is no pick (`combat::invalid_target`).
                    let ok = |t: &Entity| targeting::candidate(&db, u, t, dip, &self.perception, seen, Some(&self.switches), derelicts) && !self.marked_for(u, t) && !self.nebula_hides(&db, u, t) && !self.watchdog.given_up(id, t.id);
                    // The current target is kept within the same scan reach the picks test (3D in the
                    // Armada II family, `targeting::scan_distance`).
                    let current = self.weapons.attack_of(id).and_then(|t| self.units.get(t)).filter(|t| ok(t) && targeting::scan_distance(&db, u, t) <= reach).map(|t| t.id);
                    // The best-scoring candidate, else in some games the nearest: a score at or
                    // below the floor is no best.
                    let goes_on = TargetChoice::of(db.profile()).without_a_best == WithoutABest::TakesTheNearestOrWaits;
                    let pick = current.or_else(|| {
                        targeting::best(&db, u, reach, false, self.units.iter().filter(|t| ok(t)))
                            .or_else(|| (goes_on && level == crate::command::AlertState::Red).then(|| targeting::nearest(&db, u, reach, self.units.iter().filter(|t| ok(t)))).flatten())
                            .map(|t| t.id)
                    }).or_else(|| {
                        // No living enemy: a computer's unit stays on the target that became a derelict.
                        self.weapons.attack_of(id).and_then(|t| self.units.get(t)).filter(|t| {
                            self.keeps_derelict(&db, u, t.id)
                                && targeting::candidate(&db, u, t, dip, &self.perception, seen, Some(&self.switches), derelicts.searching())
                                && !self.marked_for(u, t) && !self.nebula_hides(&db, u, t)
                                && targeting::scan_distance(&db, u, t) <= reach
                        }).map(|t| t.id)
                    });
                    // `WithoutABest::TakesTheNearestOrWaits`: an enemy in reach that is left out only because it is marked
                    // invalid for the craft's team keeps the attack without a target alive: the
                    // engine keeps the command and picks again every update, so the craft takes the
                    // enemy once the mark is gone (read from the executable, static). A search and
                    // destroy moves on instead (the hunt passes marked enemies over and roams).
                    let held_back = pick.is_none() && goes_on && !matches!(job, Job::SearchAndDestroy) && self.units.iter().any(|t| {
                        self.marked_for(u, t) && targeting::scan_distance(&db, u, t) <= reach
                            && targeting::candidate(&db, u, t, dip, &self.perception, seen, Some(&self.switches), derelicts)
                            && !self.nebula_hides(&db, u, t)
                    });
                    match pick {
                        None if held_back => {
                            self.weapons.stop_attack(&self.units, PlayerId::SCRIPT, &[id]);
                        }
                        Some(t) => {
                            if matches!(job, Job::TacticalAttackPoint { .. } | Job::TacticalAttack) {
                                self.scripted.rows.insert(id, Job::AttackAny);
                            }
                            self.weapons.set_attack(id, t);
                        }
                        None => {
                            self.weapons.stop_attack(&self.units, PlayerId::SCRIPT, &[id]);
                            if !matches!(job, Job::SearchAndDestroy) {
                                self.set_target(id, None);
                                self.scripted.remove(id);
                            } else if !has_target && let Some(p) = self.random_map_point(pos.y) {
                                self.set_target(id, Some(p));
                            }
                        }
                    }
                }
                Job::Guard { ward, offset } => {
                    let seen = seats.then(|| visibility.iter().find(|(p, _)| *p == owner).map_or(&[][..], |(_, ids)| ids.as_slice()));
                    self.step_guard(id, ward, offset, &db, dip, seen);
                }
                Job::Follow { target, .. } => self.step_follow(id, target, &unplaced, &db),
                Job::A1Scout(job) => {
                    let job = self.step_a1_scout(id, pos, owner, has_target, job);
                    self.scripted.rows.insert(id, Job::A1Scout(job));
                }
                Job::Scout { start, mut radius, dest, mut explored, cloaked, mut watch } => {
                    let seen = seats.then(|| visibility.iter().find(|(p, _)| *p == owner).map_or(&[][..], |(_, ids)| ids.as_slice()));
                    if !cloaked && let Some(db) = self.content.clone() {
                        self.cloak_for_scouting(&db, owner, id);
                    }
                    if let Some(chance) = self.scout_roam(owner) {
                        let mut dest = self.step_scout_roam(pos, chance, dest, &mut watch);
                        if let Some(away) = self.scout_flight(id, pos, owner, watch, seen) {
                            watch.fleeing = true;
                            dest = Some(away);
                        }
                        self.set_target(id, dest);
                        self.scripted.rows.insert(id, Job::Scout { start, radius, dest, explored, cloaked: true, watch });
                        continue;
                    }
                    watch.moved = None;
                    let size = i64::from(CELL) << 32;
                    let cell = |p: Vec3| (p.x.to_bits().div_euclid(size) as i32, p.z.to_bits().div_euclid(size) as i32);
                    let arrived = dest.is_some_and(|d| flat(pos, d) <= Fixed::from_int(100)) || (dest.is_some() && !has_target);
                    let mut dest = dest;
                    if arrived {
                        let c = cell(pos);
                        if let Err(i) = explored.binary_search(&c) {
                            explored.insert(i, c);
                        }
                        dest = None;
                        watch.fleeing = false;
                    }
                    if dest.is_none() {
                        let minds_nebulae = self.scouts_mind_nebulae(owner);
                        let cap = self.bounds.map_or(Fixed::from_int(CELL), |(lo, hi)| {
                            let (w, d) = (hi.x - lo.x, hi.z - lo.z);
                            (w * w + d * d).sqrt()
                        });
                        'search: loop {
                            for _ in 0..30 {
                                let (a, b) = (self.random_unit(), self.random_unit());
                                let two = Fixed::from_int(2);
                                let p = Vec3 { x: start.x + (a * two - Fixed::ONE) * radius, y: pos.y, z: start.z + (b * two - Fixed::ONE) * radius };
                                let inside = self.bounds.is_none_or(|(lo, hi)| p.x >= lo.x && p.x <= hi.x && p.z >= lo.z && p.z <= hi.z);
                                if inside && explored.binary_search(&cell(p)).is_err() && !(minds_nebulae && self.harmful_nebula_at(p)) {
                                    dest = Some(p);
                                    break 'search;
                                }
                            }
                            if radius >= cap {
                                for _ in 0..a2_scout::POINT_TRIES {
                                    dest = self.random_map_point(pos.y);
                                    if !(minds_nebulae && dest.is_some_and(|p| self.harmful_nebula_at(p))) {
                                        break;
                                    }
                                }
                                break;
                            }
                            radius = radius + Fixed::from_int(CELL);
                        }
                    }
                    if let Some(away) = self.scout_flight(id, pos, owner, watch, seen) {
                        watch.fleeing = true;
                        dest = Some(away);
                    }
                    self.set_target(id, dest);
                    self.scripted.rows.insert(id, Job::Scout { start, radius, dest, explored, cloaked: true, watch });
                }
            }
        }
    }

    /// Plans for craft flying to an attack point (ascending id). Armada I uses impulse once the
    /// point is within weapon range. The `attack_combat_speed` rule caps the whole approach at
    /// combat speed, as measured on stock Armada II for a point within the warp distance.
    pub(crate) fn attack_point_plans(&self) -> Vec<(EntityId, Plan)> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        let armada_one = db.profile() == sta_content::Profile::Sta1Classic;
        if self.scripted.is_empty() || !(armada_one || db.features().attack_combat_speed) {
            return Vec::new();
        }
        self.scripted
            .rows
            .iter()
            .filter_map(|(id, job)| {
                let (at, tactical) = match job {
                    Job::AttackPoint { at } => (*at, false),
                    Job::TacticalAttackPoint { at } if armada_one => (*at, true),
                    _ => return None,
                };
                let u = self.units.get(id)?;
                if u.kind != EntityKind::Craft || u.target.is_none() {
                    return None;
                }
                if armada_one {
                    let def = db.unit(u.def)?;
                    let range = a1_attack_range(db, def, tactical);
                    let impulse = a1_point_distance(u.pos, at, def.radius) <= range;
                    return impulse.then_some((id, Plan { a1_no_warp: true, ..Plan::default() }));
                }
                let combat = u.stats.combat_speed;
                (combat > Fixed::ZERO).then_some((id, Plan { cap: Some(combat), ..Plan::default() }))
            })
            .collect()
    }

    /// Plans for the warp moves of this tick (ascending id).
    /// `caps`: the nebula speed caps of this tick (ascending id).
    /// `routed`, `detoured`: the real targets the planner and the avoidance took out of the
    /// units this tick, as they return them for putting back.
    pub(crate) fn steer_warp_moves(
        &mut self,
        gravity: &crate::movement::gravity::GravityWells,
        caps: &[(EntityId, (Fixed, Fixed))],
        routed: &[(EntityId, Vec3)],
        detoured: &[(EntityId, Vec3)],
    ) -> Vec<(EntityId, Plan)> {
        let mut plans = Vec::new();
        if self.scripted.is_empty() {
            return plans;
        }
        let ids: Vec<EntityId> = self.scripted.rows.iter().filter(|(_, j)| matches!(j, Job::Warp | Job::Follow { warp: true, .. })).map(|(id, _)| id).collect();
        for id in ids {
            let Some(u) = self.units.get(id) else { continue };
            let Some(goal) = u.target.filter(|_| u.kind == EntityKind::Craft && u.mobile()) else {
                // A temporary navigation hold must still complete warp-out.
                self.approach_warp.stop(id, u.mobile() && u.speed > u.stats.max_speed);
                continue;
            };
            let (vi, vw) = (u.stats.max_speed, u.stats.warp_speed);
            let (to_aim, aligned) = approach::warp_leg(u, goal);
            // `warp_routing` (#1148): on a detour the target is the planner's aim point for this
            // tick. The distances that end a warp near its goal are measured to the real goal
            // (else the craft would leave warp before every aim point); the heading is still
            // tested against the aim, which is where the craft flies.
            let routing = crate::nav::warp_routing(self.content.as_deref(), u);
            let real = routing
                .then(|| routed.iter().chain(detoured).find(|(other, _)| *other == id).map(|(_, t)| *t))
                .flatten();
            let to_goal = real.map_or(to_aim, |t| approach::warp_leg(u, t).0);
            // A follower in formation steers at its place beside the leader's aim point, which on the leader's
            // way round something is only its next sight point: while the leader flies such a point at warp, the
            // follower's warp ends no earlier than its leader's would (STA64's own; groups stay together). Not
            // in a mission script's fleet, where each ship's warp ends by its own way left (ADR 0011 G13).
            let to_goal = routing
                .then(|| self.groups.of_entity(id).filter(|g| !g.script_fleet && self.is_formation_follower_following(id)))
                .flatten()
                .filter(|g| self.approach_warp.phase(g.leader).is_some_and(|phase| phase != approach::WARP_OUT))
                .and_then(|g| {
                    let leader = self.units.get(g.leader)?;
                    let (_, goal) = routed.iter().chain(detoured).find(|(other, _)| *other == g.leader)?;
                    Some(to_goal.max(approach::warp_leg(leader, *goal).0))
                })
                .unwrap_or(to_goal);
            // A craft in a group move flies its leader's route shifted by its slot, also once it has taken over
            // as leader: the points on the way are no goals, so its warp ends by the way left to its place at
            // the group's destination (STA64's own). What is queued after that place counts as before.
            let to_goal = match (self.movement.course(id), self.groups.of_entity(id)) {
                (Some(course), Some(g)) if routing && g.mode == crate::command::MoveMode::Group && !g.script_fleet => {
                    let mut from = real.unwrap_or(goal);
                    let mut rest = to_goal;
                    // The last of them that can be its place: with wide places a point on the way may lie as near
                    // the destination. None, where its place was moved off something: each point counts alone.
                    let mut to_place = None;
                    for next in course.waypoints.iter().map(Some).chain([None]) {
                        if g.has_its_place_at(id, from) {
                            to_place = Some(rest);
                        }
                        let Some(next) = next else { break };
                        rest = rest + crate::group::formation_move::flat_dist_xz(from, *next);
                        from = *next;
                    }
                    to_place.unwrap_or(to_goal)
                }
                _ => to_goal,
            };
            let phase = self.approach_warp.phase(id);
            let was = self.approach_warp.contains(id);
            let shape = self.warp_shape_on(u);
            // Armada I's physics ODFs set the distance and the heading band
            // (SIM-64); a unit without `tooCloseForWarp` takes Armada II's.
            let keyed = u.stats.too_close_for_warp > Fixed::ZERO;
            // The engine steers while it warps and so may start inside the
            // `headingCloseEnoughForWarp` band; STA64's warp flies straight, so the
            // tight gate stays for keyed units too (the band is read, not used).
            let too_close = if keyed { u.stats.too_close_for_warp } else { too_close_to_warp(self) };
            let radius = self.class_radius(u.def);
            // `warp_shape`: the heading is tested to enter warp, not to stay at it.
            let on_line = aligned || (shape && was);
            let can = self.warp_allowed() && vw > vi && vi > crate::speed_override::HELD_SPEED && on_line
                && to_goal >= approach::warp_lead(vw, vi, radius) && !gravity.suppresses(u.pos, radius) && self.warp_gates_pass(u, caps);
            // Armada II gates the start on 0.9 of impulse speed; Armada I's
            // throttle factor applies at once.
            let up_to_speed = keyed || approach::up_to_warp_speed(u);
            let still_braking = phase == Some(approach::WARP_OUT) && (u.speed > vi || self.approach_warp.ramp(id).is_some());
            let warp = if was { can } else { can && to_goal > too_close && up_to_speed && !still_braking };
            let mut plan = Plan { warp, ..Plan::default() };
            // LUA-31: a warp speed below impulse still sets the speed of the aligned
            // far leg (the throttle factor is the multiplier), no warp-in effect.
            if keyed && aligned && to_goal > too_close {
                plan.cap = crate::warp_override::slow_leg(vw, vi);
            }
            if shape {
                self.approach_warp.decide(id, warp);
            } else if warp {
                self.approach_warp.set_phase(id, approach::IN_WARP);
            } else if phase.is_some() && u.speed > vi {
                plan.warp_out = true;
                self.approach_warp.set_phase(id, approach::WARP_OUT);
            } else {
                self.approach_warp.remove(id);
            }
            plans.push((id, plan));
        }
        plans
    }
}

fn db_radius(sim: &Sim, u: &Entity) -> Fixed {
    sim.content.as_deref().and_then(|db| db.unit(u.def)).map_or(Fixed::ZERO, |d| d.radius)
}
