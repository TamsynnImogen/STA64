//! Context orders: what a player's right-click on a unit means for the
//! selection (UI-14). The client's input (`sta64_ui::input`) and the bench's
//! `rclick` both ask [`context_order`], so the rule lives once, here.
//!
//! The rule is the originals' group vote (stock Armada II 1.1 and Fleet
//! Operations: Roots, which runs the same code; read from the executable and
//! measured on the bench with a player's right-click on mixed selections):
//!
//! - Every selected unit votes the order it would take on the target: a
//!   miner on a resource it can mine votes Mine, an armed unit on an enemy
//!   votes Attack (mining and tractor beams do not count), anything else
//!   votes nothing.
//! - The vote with the highest priority wins (Attack over Mine), and that one
//!   order goes to the whole selection. Units that cannot carry it out keep
//!   what they were doing: the sim's `Order::Mine` only takes miners and
//!   `Order::Attack` only armed units. Nobody is turned into a Move.
//! - When nobody votes, the right-click is a plain move to the point
//!   (`None` here): warships on a moon, unarmed units on an enemy.
//!
//! A right-click on a wormhole gate (class `wormhole_obj`) gives the mobile units a move onto the gate's
//! centre, which the sim takes as a go-through (`wormholes`): the originals give a gate its own action
//! (read from the executable, static), STA64 needs no new order for it. A right-click on a sensor array marked
//! `isTranswarpGate` while its transwarp gate is open is the same move onto the gate's near end.
//! Roots offers the gate's own action (its cursor) only to a craft its entry check lets through
//! ([`gate_action_on_offer`]); a refused craft falls back to the plain action, which the engine
//! still turns into a move onto the gate (read from the executable, static; the fallback's order
//! inferred), so the order stays the same move.
//!
//! Stationary builders rally instead (STA64's rally order; the originals give
//! a yard's rally point through its own button).
//!
//! Resources are known by what the content says they are (the sim's own
//! [`EntityKind`] rule on class), whoever owns them; miners by the same test
//! the sim uses, including authored resource restrictions. In the Armada II
//! family a miner also votes Mine on an own, finished, live transfer station that
//! takes its carried resource at a rate above zero (an empty freighter counts the
//! last resource it carried, else its class's first hold): the freighter remembers that station as its drop-off
//! (`economy::remembered`; read from the executable, static). The originals'
//! transport vote remains unmodelled. A colony ship votes Colonize (priority 5) on a colonizable planet it may take: the
//! order the HUD's armed Colonize command gives (the originals' vote, read from the executable, static).
//!
//! Repair-other (SIM-41): a repair ship votes Repair on a damaged ship (hull short) of its own
//! player or a confirmed ally, giving `Order::Repair` with the ship as target; the sim takes
//! only the repair ships (a ship short only of a system is judged by the sim, not voted on).
//! A damaged mobile ship also votes Repair when aimed at a friendly repair yard.

use sta_content::ContentDb;
use sta_core::{EntityId, Fixed};

use crate::combat::system_rules::SystemSwitch;
use crate::repair::service::CREW_SLACK;
use crate::command::{Order, Target, TradeAction};
use crate::repair::rules::{YardOwner, YardRules};
use crate::view::{Relation, UnitFlags, WorldView};
use crate::world::EntityKind;
use crate::PlayerId;

/// A resource node: a moon, asteroid or latinum field, by its definition.
fn mining_node<'a>(db: &'a ContentDb, view: &WorldView, id: EntityId) -> Option<&'a sta_content::UnitDef> {
    view.unit(id).and_then(|u| db.unit(u.def))
        .filter(|d| EntityKind::mineable_def(d) && !d.fleet_policy.ignore_interface)
}

/// Whether `id` mines: any node when `node` is `None`, else one of the resources that node gives.
fn can_mine(db: &ContentDb, view: &WorldView, id: EntityId, node: Option<&sta_content::UnitDef>) -> bool {
    view.unit(id).and_then(|u| db.unit(u.def)).is_some_and(|d| {
        node.map_or_else(|| d.mines(), |node| d.can_mine_node(node))
    })
}

/// Whether `id` takes a Mine order on the station `target` as its drop-off.
fn drops_off_at(db: &ContentDb, view: &WorldView, id: EntityId, target: EntityId) -> bool {
    let (Some(u), Some(t)) = (view.unit(id), view.unit(target)) else { return false };
    let held = view.mission_cargo.hold(id).and_then(|h| h.carried);
    crate::economy::offers_drop_off(db, u, t, crate::economy::carried_slot(db, u.def, held))
}

/// A mobile colony ship, as the HUD's armed Colonize command takes it.
fn is_colonist(db: &ContentDb, d: &sta_content::UnitDef) -> bool {
    d.movement.max_speed > Fixed::ZERO && crate::colony::is_colony_ship(db, d)
}

/// The sim's `Order::Colonize` gate on the planet, read from the view: alive and colonizable.
fn colonizable_planet(db: &ContentDb, view: &WorldView, planet: EntityId) -> bool {
    view.unit(planet).is_some_and(|p| {
        !p.flags.contains(UnitFlags::DYING)
            && p.hull[0] > Fixed::ZERO
            && db.unit(p.def).is_some_and(|d| crate::colony::is_colonizable_planet(db, d))
    })
}

/// The sim's `Order::Colonize` gate on the ship: the planet is unowned, its own or (a beam ship) a foreign one, no
/// colonizer there bars it, and a beam ship is crewed and charged ([`crate::colony::beam_ship_ready`]). A derelict (a
/// crew under one) or a ship that is landing takes no such order.
pub fn may_colonize(db: &ContentDb, view: &WorldView, id: EntityId, planet: EntityId) -> bool {
    let (Some(u), Some(p)) = (view.unit(id), view.unit(planet)) else { return false };
    db.unit(u.def).is_some_and(|d| {
        let beams = crate::colony::can_cleanse(db, d);
        let colonizer = view.colonies.iter().find(|c| c.id == planet).and_then(|c| c.colonizer);
        is_colonist(db, d)
            && !u.crew.is_some_and(|[now, max]| max > Fixed::ZERO && now < Fixed::ONE)
            && view.appearance.landing_scale(id).is_none()
            && (p.owner == crate::world::NEUTRAL || p.owner == u.owner || beams)
            && colonizer.is_none_or(|c| view.unit(c).is_some_and(|c| !crate::colony::colonizer_bars(beams, u.owner, c.owner)))
            && (!beams || crate::colony::beam_ship_ready(db, unit_race(view, id).unwrap_or(&d.race), u.crew, u.energy))
    })
}

/// The race a captured or scripted unit changed to.
fn unit_race(view: &WorldView, id: EntityId) -> Option<&str> {
    let races = &view.attrs.races;
    races.binary_search_by_key(&id, |row| row.0).ok().map(|i| races[i].1.as_str())
}

/// A freighter whose `weaponIndexForShips` names a weapon mines an enemy craft or station by
/// attacking it with that weapon (Armada II engine; see [`crate::economy`]'s ships module).
pub fn mines_ships(db: &ContentDb, view: &WorldView, id: EntityId, target: EntityId) -> bool {
    let (Some(u), Some(t)) = (view.unit(id), view.unit(target)) else { return false };
    id != target
        && !t.flags.contains(UnitFlags::DYING)
        && t.hull[0] > Fixed::ZERO
        && db.unit(t.def).is_some_and(|d| matches!(EntityKind::of_def(d), EntityKind::Craft | EntityKind::Station))
        && db.unit(u.def).is_some_and(|d| d.weapon_for_ships.is_some())
        && is_enemy(view, u.owner, clicked_owner(Some(db), view, t))
}

/// Whether the unit's race may trade: its current race, not its class's, as the sim's trade rules
/// ask it (read from the executable, static). A captured or scripted unit may have changed race.
pub fn may_trade(db: &ContentDb, view: &WorldView, id: EntityId) -> bool {
    let current = unit_race(view, id);
    view.unit(id).and_then(|u| db.unit(u.def)).is_some_and(|d| db.can_trade(current.unwrap_or(&d.race)))
}

fn is_cargo_ship(db: &ContentDb, view: &WorldView, id: EntityId) -> bool {
    may_trade(db, view, id)
        && view.unit(id).and_then(|u| db.unit(u.def)).is_some_and(|d| d.trade_cargo_capacity.is_some_and(|v| v > Fixed::ZERO))
}

/// Armed for the vote, as the sim's `Order::Attack` takes it
/// ([`can_attack`](crate::combat::weapons::can_attack), or a `missileDetonator` outside Armada I).
fn is_armed(db: &ContentDb, view: &WorldView, id: EntityId) -> bool {
    view.unit(id).and_then(|u| db.unit(u.def)).is_some_and(|d| crate::orders::missile_detonator::can_order_attack(db, d))
}

/// The units of `order` that carry it out (the sim drops it for the rest):
/// the miners of a Mine, the armed units of an Attack, everyone otherwise.
/// For the client's destination lines and acknowledgements.
pub fn takers(db: Option<&ContentDb>, view: &WorldView, order: &Order) -> Vec<EntityId> {
    let keep = |ids: &[EntityId], f: &dyn Fn(&ContentDb, EntityId) -> bool| match db {
        Some(db) => ids.iter().copied().filter(|&id| f(db, id)).collect(),
        None => ids.to_vec(),
    };
    match order {
        Order::Mine { units, node } => {
            let is_node = db.is_some_and(|db| mining_node(db, view, *node).is_some());
            if db.is_some() && *node != EntityId::NONE && !is_node {
                return keep(units, &|db, id| mines_ships(db, view, id, *node) || drops_off_at(db, view, id, *node));
            }
            keep(units, &|db, id| can_mine(db, view, id, mining_node(db, view, *node)))
        }
        Order::Colonize { units, .. } => keep(units, &|db, id| view.unit(id).and_then(|u| db.unit(u.def)).is_some_and(|d| is_colonist(db, d))),
        Order::Trade { units, .. } => keep(units, &|db, id| is_cargo_ship(db, view, id)),
        Order::Attack { units, .. } => keep(units, &|db, id| is_armed(db, view, id)),
        Order::Rally { builders, .. } => builders.clone(),
        Order::Repair { units, yard: Some(t) } if db.is_some_and(|db| view.unit(*t).and_then(|u| db.unit(u.def)).is_some_and(|d| EntityKind::of_def(d) == EntityKind::Craft)) => {
            keep(units, &|db, id| is_repair_ship(db, view, id))
        }
        Order::Repair { units, yard: Some(_) } => keep(units, &|db, id| can_dock_for_repairs(db, view, id) && needs_visible_repairs(db, view, id)),
        Order::Move { units, .. } => units.clone(),
        _ => Vec::new(),
    }
}

fn is_repair_ship(db: &ContentDb, view: &WorldView, id: EntityId) -> bool {
    view.unit(id).and_then(|u| db.unit(u.def)).is_some_and(|d| d.class.0.eq_ignore_ascii_case("repairship"))
}

/// Client-side yard admission (`offered_access` in [`YardRules`]). The sim rechecks ownership, completion and
/// need when the order arrives.
pub fn repair_yard_for(db: &ContentDb, view: &WorldView, player: PlayerId, target: EntityId) -> bool {
    view.unit(target).is_some_and(|yard| {
        let Some(def) = db.unit(yard.def) else { return false };
        let offered = YardRules::of(db.profile()).offered_access.allows(YardOwner {
            own: yard.owner == player,
            team_mate: matches!((view.player(player), view.player(yard.owner)), (Some(a), Some(b)) if a.team == b.team),
            confirmed_ally: is_friend(view, player, yard.owner) && is_friend(view, yard.owner, player),
            upgrade_opens: view.allied_repair_yards.binary_search(&target).is_ok()
                || (def.repair.allied_upgrade.is_some() && view.ai_seats.contains(&yard.owner)),
        });
        offered && yard.hull[0] > Fixed::ZERO && !yard.flags.contains(UnitFlags::DYING)
            && yard.progress.is_none_or(|p| p >= Fixed::ONE)
            && EntityKind::of_def(def) == EntityKind::Station && def.is_repair_facility(db.profile())
    })
}

fn can_dock_for_repairs(db: &ContentDb, view: &WorldView, id: EntityId) -> bool {
    view.unit(id).is_some_and(|ship| {
        !ship.flags.contains(UnitFlags::DYING) && !ship.flags.contains(UnitFlags::BUILDING) && !ship.flags.contains(UnitFlags::ENGINES_OFF)
            && db.unit(ship.def).is_some_and(|def| EntityKind::of_def(def) == EntityKind::Craft
                && def.movement.max_speed > Fixed::ZERO && def.repair.can_shipyard_repair != Some(false))
    })
}

/// What the sim asks before it takes a ship to a yard (`Sim::needs_repair`), as far as the view shows it (the cases left
/// are in `docs/todo/fix-absent-systems-read-as-off.md`). STA64's own: Armada II offers no repair by a click on a yard
/// (read from the executable, static; Armada I not read).
fn needs_visible_repairs(db: &ContentDb, view: &WorldView, id: EntityId) -> bool {
    // A system a script disabled for good is never mended where that is a flag of its own.
    let flagged = SystemSwitch::of(db.profile()) == SystemSwitch::OnlineAndPermanent;
    let lost = view.script_reads.systems(id).filter(|_| flagged).map_or(0, |row| row.permanent);
    let damaged = view.appearance.systems(id).is_some_and(|systems| {
        systems.iter().enumerate().any(|(n, s)| s.is_some_and(|s| s.health[0] < s.health[1]) && lost & (1 << n) == 0)
    });
    view.unit(id).is_some_and(|ship| {
        ship.hull[0] < ship.hull[1]
            || ship.shields.iter().any(|[now, max]| now < max)
            || damaged
            || ship.crew.is_some_and(|[now, max]| {
                max - now >= CREW_SLACK && view.player(ship.owner).and_then(|p| p.crew).is_some_and(|pool| pool >= CREW_SLACK)
            })
    })
}

/// The clicking player or a confirmed ally of theirs (a stated Ally relation, else the same team).
pub fn is_friend(view: &WorldView, me: PlayerId, owner: PlayerId) -> bool {
    if owner == me {
        return true;
    }
    if !owner.is_player() {
        return false;
    }
    if let Some(relation) = view.player(me).and_then(|p| p.relations.iter().find(|(id, _)| *id == owner).map(|(_, r)| *r)) {
        return relation == Relation::Ally;
    }
    matches!((view.player(me), view.player(owner)), (Some(a), Some(b)) if a.team == b.team)
}

/// Whether `me` holds `owner` for an enemy (a stated relation, else another team).
pub fn is_enemy(view: &WorldView, me: PlayerId, owner: PlayerId) -> bool {
    if owner == me || !owner.is_player() {
        return false;
    }
    if let Some(relation) = view.player(me).and_then(|p| p.relations.iter().find(|(id, _)| *id == owner).map(|(_, r)| *r)) {
        return relation == Relation::Enemy;
    }
    match (view.player(me), view.player(owner)) {
        (Some(a), Some(b)) => a.team != b.team,
        _ => true, // Legacy/minimal views may omit player metadata.
    }
}

/// The whole selected group must consist of finished, own, stationary
/// builders. Mobile producers and construction rigs keep their right-click
/// Move behavior and producers can set rally points with the Rally command.
pub fn rally_builders(db: Option<&ContentDb>, view: &WorldView, me: PlayerId, own: &[EntityId]) -> bool {
    let Some(db) = db else { return false };
    !own.is_empty() && own.iter().all(|&id| {
        view.unit(id).is_some_and(|u| {
            u.owner == me
                && !u.flags.contains(UnitFlags::DYING)
                && u.progress.is_none_or(|p| p >= Fixed::ONE)
                && db.unit(u.def).is_some_and(|d| {
                    !d.build.list.is_empty()
                        && !EntityKind::orderable_def(d)
                        && (EntityKind::producer_def(d)
                            || (d.movement.max_speed == Fixed::ZERO
                                && matches!(EntityKind::of_def(d), EntityKind::Station | EntityKind::Craft)))
                })
        })
    })
}

/// Whether a right-click on a gate offers `own` the gate's own action rather than the plain one:
/// some mobile unit of `own` passes the Roots entry check (a class whose `percentNebulaWarn` is
/// exactly +0.0 fails it; the flag is set for Roots content only). Read from the executable,
/// static. INTERIM: a mixed selection counts as one vote per unit, as the other votes do; which
/// craft the original asks is not established.
pub fn gate_action_on_offer(db: Option<&ContentDb>, view: &WorldView, own: &[EntityId]) -> bool {
    let Some(db) = db else { return true };
    own.iter()
        .filter_map(|&id| view.unit(id).and_then(|u| db.unit(u.def)))
        .filter(|d| d.movement.max_speed > Fixed::ZERO)
        .any(|d| !d.stats.gate_routes_refused)
}

/// The owner a click on `t` is judged by: the real one, or in the Armada II family the one it shows.
fn clicked_owner(db: Option<&ContentDb>, view: &WorldView, t: &crate::view::UnitView) -> PlayerId {
    if db.is_some_and(|db| click_asks_the_shown_owner(db.profile())) { view.perceived_owner(t.id).unwrap_or(t.owner) } else { t.owner }
}

/// Whether a click asks the owner a unit shows (a disguise, a hologram) when it decides on an attack
/// or on mining a ship, instead of the real one. Nothing asks who owns it first: the player's own ship
/// and an ally's are attacked too while they show an enemy.
fn click_asks_the_shown_owner(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // Read from the executable, static; the Fleet Operations hooks and Roots keep the test.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Not established.
        Profile::Sta1Classic => false,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

/// What the armed Attack command takes, apart from an enemy and an own unit.
pub fn armed_attack_takes_any_owner(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // Every relation, so the command tells nothing about a disguise (read from the executable,
        // static; the Fleet Operations hooks and Roots keep the test).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Not established.
        Profile::Sta1Classic => false,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

/// The armed Attack command refuses `target`: a planet none of `units` may attack (`canAttackPlanets`;
/// read from the executable, static).
pub fn attack_refuses_planet(db: &ContentDb, view: &WorldView, units: &[EntityId], target: EntityId) -> bool {
    let def = |id| view.unit(id).and_then(|u| db.unit(u.def));
    def(target).is_some_and(|d| matches!(d.class.0.as_str(), "planet" | "planet_obj"))
        && !units.iter().any(|&id| def(id).is_some_and(|d| d.stats.can_attack_planets == Some(true)))
}

/// One unit's vote, with the originals' priority (higher wins; their table
/// also ranks colonise 5, repair-other 6 and special attack 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Vote {
    Trade = 3,
    Mine = 4,
    Colonize = 5,
    Repair = 6,
    Attack = 7,
}

/// The order a right-click on `target` gives `own`, or `None` for a plain
/// move. `me` is the clicking player.
pub fn context_order(db: Option<&ContentDb>, view: &WorldView, me: PlayerId, own: &[EntityId], target: EntityId) -> Option<Order> {
    let t = view.unit(target)?;
    if t.flags.contains(UnitFlags::DYING) {
        return None;
    }
    if rally_builders(db, view, me, own) {
        return Some(Order::Rally { builders: own.to_vec(), at: Target::Entity(target) });
    }
    // A transwarp gate: a sensor array whose class has `isTranswarpGate` and whose generator holds a gate open
    // answers like the gate's near end (read from the executable, static: the right-click action of a craft on a
    // sensor array asks it for its transwarp wormhole and takes the wormhole action when it has one, before any
    // test of whose array it is; Armada I and the Armada II family alike).
    let entry = db.filter(|db| db.unit(t.def).is_some_and(|d| d.class.0 == "sensor" && d.is_transwarp_gate)).and_then(|_| {
        let entries = &view.a1_specials.transwarp_entries;
        let i = entries.binary_search_by_key(&target, |row| row.0).ok()?;
        view.unit(entries[i].1).filter(|u| !u.flags.contains(UnitFlags::DYING))
    });
    let t = entry.unwrap_or(t);
    if let Some(db) = db
        && db.unit(t.def).is_some_and(|d| d.class.0.eq_ignore_ascii_case("wormhole_obj"))
    {
        let movers: Vec<EntityId> = own
            .iter()
            .copied()
            .filter(|&id| view.unit(id).and_then(|u| db.unit(u.def)).is_some_and(|d| d.movement.max_speed > Fixed::ZERO))
            .collect();
        return (!movers.is_empty()).then_some(Order::Move { units: movers, to: t.pos, queue: false, mode: None });
    }
    let enemy = is_enemy(view, me, clicked_owner(db, view, t));
    let Some(db) = db else {
        // No content to vote with: an enemy is attacked, as before content.
        return enemy.then(|| Order::Attack { units: own.to_vec(), target });
    };
    let trade_station = t.owner.is_player()
        && t.progress.is_none_or(|p| p >= Fixed::ONE)
        && may_trade(db, view, t.id)
        && db.unit(t.def).is_some_and(|d| d.trade_station.is_some());
    let resource = mining_node(db, view, target);
    let colonizable = colonizable_planet(db, view, target);
    let repair_yard = repair_yard_for(db, view, me, target);
    let damaged_friend = is_friend(view, me, t.owner)
        && t.hull[0] < t.hull[1]
        && db.unit(t.def).is_some_and(|d| EntityKind::of_def(d) == EntityKind::Craft);
    let vote = own
        .iter()
        .filter_map(|&id| {
            if resource.is_some() && can_mine(db, view, id, resource)
                || resource.is_none() && (mines_ships(db, view, id, target) || drops_off_at(db, view, id, target)) {
                Some(Vote::Mine)
            } else if colonizable && may_colonize(db, view, id, target) {
                Some(Vote::Colonize)
            } else if enemy && id != target && is_armed(db, view, id) {
                Some(Vote::Attack)
            } else if (repair_yard && can_dock_for_repairs(db, view, id) && needs_visible_repairs(db, view, id))
                || (damaged_friend && id != target && is_repair_ship(db, view, id)) {
                Some(Vote::Repair)
            } else if trade_station && id != target && is_cargo_ship(db, view, id) {
                Some(Vote::Trade)
            } else {
                None
            }
        })
        .max()?;
    Some(match vote {
        Vote::Trade => Order::Trade { units: own.to_vec(), action: TradeAction::Auto(target) },
        Vote::Mine => Order::Mine { units: own.to_vec(), node: target },
        Vote::Colonize => Order::Colonize { units: own.to_vec(), planet: target },
        Vote::Attack => Order::Attack { units: own.to_vec(), target },
        Vote::Repair => Order::Repair { units: own.to_vec(), yard: Some(target) },
    })
}

#[cfg(test)]
#[path = "context_tests.rs"]
mod tests;
