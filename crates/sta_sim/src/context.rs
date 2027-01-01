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
//! The Armada II family offers the gate's own action (its cursor) only to a craft the gate's entry check lets
//! through ([`gate_action_on_offer`]); a refused craft falls back to the plain action, which the engine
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
//! An action can also be refused: the cursor says so and the click gives no order. In the Armada II family that is
//! a planet none of a selection of colony ships may take ([`colonize_refused`]) and a move of craft that all have
//! their engines out ([`move_refused`]).
//!
//! Repair-other (SIM-41): a repair ship votes Repair on a damaged ship (hull short) of its own
//! player or a confirmed ally, giving `Order::Repair` with the ship as target; the sim takes
//! only the repair ships (a ship short only of a system is judged by the sim, not voted on).
//! A damaged mobile ship also votes Repair when aimed at a friendly repair yard.

use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed};

use crate::combat::system_rules::SystemSwitch;
use crate::command::{Order, Target, TradeAction};
use crate::repair::rules::{RepairShipRules, YardOwner, YardRules};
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

/// What a colony ship that could go lacks to start on any planet, for whoever plans its orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColonyShipLacks {
    /// Its special energy is not full yet: it fills by itself.
    Energy,
    /// Its crew is at or under the red mark, where colonising leaves it: only a yard or a station brings it back.
    Crew,
}

/// What keeps the colony ship `id` from taking an order to any planet ([`may_colonize`] asks the same of a beam
/// ship); `None` for one that may start, for a pod ship and for a unit that is no colony ship.
pub fn colony_ship_lacks(db: &ContentDb, view: &WorldView, id: EntityId) -> Option<ColonyShipLacks> {
    let u = view.unit(id)?;
    let d = db.unit(u.def).filter(|d| crate::colony::can_cleanse(db, d))?;
    let race = unit_race(view, id).unwrap_or(&d.race);
    if !crate::colony::beam_ship_ready(db, race, u.crew, None) {
        Some(ColonyShipLacks::Crew)
    } else if !crate::colony::beam_ship_ready(db, race, u.crew, u.energy) {
        Some(ColonyShipLacks::Energy)
    } else {
        None
    }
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
        && !under_construction(t)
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
        Order::Repair { units, yard: Some(t) } => {
            let craft = db.and_then(|db| view.unit(*t).and_then(|u| db.unit(u.def))).is_some_and(|d| EntityKind::of_def(d) == EntityKind::Craft);
            keep(units, &|db, id| {
                (craft || repair_ship_target(db, view, *t) && looks_damaged(db, view, *t)) && is_repair_ship(db, view, id)
                    || !craft && docks_for_repairs(view, id)
            })
        }
        Order::Move { units, .. } => units.clone(),
        _ => Vec::new(),
    }
}

fn is_repair_ship(db: &ContentDb, view: &WorldView, id: EntityId) -> bool {
    view.unit(id).and_then(|u| db.unit(u.def)).is_some_and(|d| d.class.0.eq_ignore_ascii_case("repairship"))
}

/// Whether `target` is a craft, or by game a finished station, whose class a repair ship may repair (`repairs_stations`
/// in [`RepairShipRules`]). Whose it is and what it needs is not asked.
pub fn repair_ship_target(db: &ContentDb, view: &WorldView, target: EntityId) -> bool {
    view.unit(target).is_some_and(|t| {
        t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING)
            && db.unit(t.def).is_some_and(|def| def.repair.can_repairship_repair != Some(false) && match EntityKind::of_def(def) {
                EntityKind::Craft => true,
                EntityKind::Station => RepairShipRules::of(db.profile()).repairs_stations && t.progress.is_none_or(|p| p >= Fixed::ONE),
                _ => false,
            })
    })
}

/// Hull or a system short, which is what every repair ship restores.
pub fn looks_damaged(db: &ContentDb, view: &WorldView, id: EntityId) -> bool {
    // A system a script disabled for good is never mended where that is a flag of its own.
    let flagged = SystemSwitch::of(db.profile()) == SystemSwitch::OnlineAndPermanent;
    let written = view.script_reads.systems(id);
    let lost = written.filter(|_| flagged).map_or(0, |row| row.permanent);
    // The maximum a script wrote for this craft is the one its repair ends at.
    let max = |n: usize, class: Fixed| written.and_then(|row| row.max[n]).map_or(class, Fixed::from_int);
    view.unit(id).is_some_and(|u| u.hull[0] < u.hull[1])
        || view.appearance.systems(id).is_some_and(|systems| {
            systems.iter().enumerate().any(|(n, s)| s.is_some_and(|s| s.health[0] < max(n, s.health[1])) && lost & (1 << n) == 0)
        })
}

/// Client-side yard admission (`access` in [`YardRules`]). The sim rechecks ownership, completion and
/// need when the order arrives.
pub fn repair_yard_for(db: &ContentDb, view: &WorldView, player: PlayerId, target: EntityId) -> bool {
    view.unit(target).is_some_and(|yard| {
        let Some(def) = db.unit(yard.def) else { return false };
        let offered = YardRules::of(db.profile()).access.allows(YardOwner {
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

/// What the sim asks before it takes a ship to a yard ([`WorldView::yard_takes`]), and not one that is building. STA64's
/// own: Armada II offers no repair by a click on a yard (read from the executable, static; Armada I not read).
fn docks_for_repairs(view: &WorldView, id: EntityId) -> bool {
    view.yard_takes.binary_search(&id).is_ok() && view.unit(id).is_some_and(|u| !u.flags.contains(UnitFlags::BUILDING))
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

/// Whether a click offers `me` trade with a station of `owner`. The trade itself asks for no relation: a route goes on
/// whatever becomes of it.
pub fn offers_trade_with(db: &ContentDb, view: &WorldView, me: PlayerId, owner: PlayerId) -> bool {
    match db.profile() {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => is_friend(view, me, owner), // S
        Profile::Sta1Classic | Profile::Native => true, // ours; Armada I has no trade
    }
}

/// Whether `t` is still being built: no attack takes it, armed or by click, until it is finished (read from the
/// executables, static).
pub fn under_construction(t: &crate::view::UnitView) -> bool {
    t.progress.is_some_and(|p| p < Fixed::ONE)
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

/// Whether a right-click on `gate` offers `own` the gate's own action rather than the plain one:
/// some mobile unit of `own` passes the gate's entry check. In the Armada II family the gate has a
/// partner that stands on the map and is open to the craft's team; in Roots a class whose
/// `percentNebulaWarn` is exactly +0.0 fails it too (the flag is set for Roots content only). Read
/// from the executable, static. INTERIM: a mixed selection counts as one vote per unit, as the other
/// votes do; which craft the original asks is not established.
pub fn gate_action_on_offer(db: Option<&ContentDb>, view: &WorldView, own: &[EntityId], gate: EntityId) -> bool {
    let Some(db) = db else { return true };
    let row = view.script_reads.gates.binary_search_by_key(&gate, |row| row.id).ok().map(|i| view.script_reads.gates[i]);
    let row = row.filter(|_| gate_asks_for_its_exit(db.profile()));
    if row.is_some_and(|row| !row.exit) {
        return false;
    }
    own.iter()
        .filter_map(|&id| view.unit(id).and_then(|u| Some((u.owner, db.unit(u.def)?))))
        .filter(|(owner, d)| d.movement.max_speed > Fixed::ZERO && row.and_then(|row| row.owner).is_none_or(|team| team == *owner))
        .any(|(_, d)| !d.stats.gate_routes_refused)
}

/// Whether a click on a gate asks where the gate leads and whom it lets in before it offers the gate's own action.
fn gate_asks_for_its_exit(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // Read from the executables, static.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // A gate with no partner sends a craft out of itself (measured), and it asks for no owner.
        Profile::Sta1Classic => false,
        // Its gates carry nothing.
        Profile::Native => false,
    }
}

/// The near end of the transwarp gate a sensor array (`isTranswarpGate`) holds open: a click on the array is a click
/// on that gate.
pub fn transwarp_entry<'a>(db: &ContentDb, view: &'a WorldView, array: EntityId) -> Option<&'a crate::view::UnitView> {
    view.unit(array).and_then(|u| db.unit(u.def)).filter(|d| d.class.0 == "sensor" && d.is_transwarp_gate)?;
    let entries = &view.a1_specials.transwarp_entries;
    let i = entries.binary_search_by_key(&array, |row| row.0).ok()?;
    view.unit(entries[i].1).filter(|u| !u.flags.contains(UnitFlags::DYING))
}

/// Whether the armed Move command over a sensor array that holds a transwarp gate open goes into the gate, as the
/// plain right-click does.
pub fn armed_move_takes_transwarp_gate(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // Read from the executables, static.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Not read for the armed command.
        Profile::Sta1Classic => false,
        // Ours: a point.
        Profile::Native => false,
    }
}

/// Whether the engine refuses an action no selected unit can carry out (the cursor's refused form, no order) where
/// STA64 otherwise falls back to a plain move.
fn refuses_impossible_clicks(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // Read from the executables, static.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // It has no refused form of these two actions as far as it is read.
        Profile::Sta1Classic => false,
        // Ours: the order is kept until it can be carried out.
        Profile::Native => false,
    }
}

/// Whether a move of `units` is refused: every one of them has its engines out. One that can fly is enough for the
/// order, which then goes to all.
pub fn move_refused(db: Option<&ContentDb>, view: &WorldView, units: &[EntityId]) -> bool {
    db.is_some_and(|db| refuses_impossible_clicks(db.profile()))
        && !units.is_empty()
        && units.iter().all(|&id| view.unit(id).is_some_and(|u| u.flags.contains(UnitFlags::ENGINES_OFF)))
}

/// Whether a right-click of `own` on the planet `target` is a refused Colonize: every unit is a colony ship and none
/// may take it. Another craft among them has no action on the planet, and the click is the plain move.
pub fn colonize_refused(db: Option<&ContentDb>, view: &WorldView, own: &[EntityId], target: EntityId) -> bool {
    let Some(db) = db.filter(|db| refuses_impossible_clicks(db.profile())) else { return false };
    let Some((planet, def)) = view.unit(target).and_then(|u| Some((u, db.unit(u.def)?))) else { return false };
    def.class.0 == "planet"
        && !planet.flags.contains(UnitFlags::DYING)
        && !own.is_empty()
        && own.iter().all(|&id| view.unit(id).and_then(|u| db.unit(u.def)).is_some_and(|d| is_colonist(db, d)))
        && !(colonizable_planet(db, view, target) && own.iter().any(|&id| may_colonize(db, view, id, target)))
}

/// Whether `id` has no attack action on `target`, armed or by click: Roots gives none on a latinum field to a craft
/// with a regular weapon that fires at a place (`targetLocation`), which then takes the place instead.
pub fn attack_takes_the_place(db: &ContentDb, view: &WorldView, id: EntityId, target: EntityId) -> bool {
    use sta_content::Profile;
    let excepted = match db.profile() {
        // Read from the executable, static.
        Profile::Fo4 => true,
        // The engines have no such test (read from the executables, static).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false,
        // It has no latinum field.
        Profile::Sta1Classic => false,
        // Ours: a unit is attacked as a unit.
        Profile::Native => false,
    };
    let def = |id| view.unit(id).and_then(|u| db.unit(u.def));
    excepted
        && def(target).is_some_and(|d| d.class.0 == "latinum")
        && def(id).is_some_and(|d| d.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key))
            .any(|w| w.base.special != Some(true) && w.base.targets.location == Some(true)))
}

/// Whether the armed Attack command of `units` on `target` is an attack at the place under the pointer: some of them
/// are armed and none has an attack action on the target itself.
pub fn armed_attack_takes_the_place(db: &ContentDb, view: &WorldView, units: &[EntityId], target: EntityId) -> bool {
    let mut armed = units.iter().filter(|&&id| is_armed(db, view, id)).peekable();
    armed.peek().is_some() && armed.all(|&id| attack_takes_the_place(db, view, id, target))
}

/// The owner a click on `t` is judged by: the real one, or in the Armada II family the one it shows.
pub fn clicked_owner(db: Option<&ContentDb>, view: &WorldView, t: &crate::view::UnitView) -> PlayerId {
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
    let t = db.and_then(|db| transwarp_entry(db, view, target)).unwrap_or(t);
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
    let enemy = !under_construction(t) && is_enemy(view, me, clicked_owner(db, view, t));
    let Some(db) = db else {
        // No content to vote with: an enemy is attacked, as before content.
        return enemy.then(|| Order::Attack { units: own.to_vec(), target });
    };
    let trade_station = t.owner.is_player()
        && t.progress.is_none_or(|p| p >= Fixed::ONE)
        && offers_trade_with(db, view, me, t.owner)
        && may_trade(db, view, t.id)
        && db.unit(t.def).is_some_and(|d| d.trade_station.is_some());
    let resource = mining_node(db, view, target);
    let colonizable = colonizable_planet(db, view, target);
    let repair_yard = repair_yard_for(db, view, me, target);
    let damaged_friend = is_friend(view, me, t.owner) && looks_damaged(db, view, target) && repair_ship_target(db, view, target);
    let vote = own
        .iter()
        .filter_map(|&id| {
            if resource.is_some() && can_mine(db, view, id, resource)
                || resource.is_none() && (mines_ships(db, view, id, target) || drops_off_at(db, view, id, target)) {
                Some(Vote::Mine)
            } else if colonizable && may_colonize(db, view, id, target) {
                Some(Vote::Colonize)
            } else if enemy && id != target && is_armed(db, view, id) && !attack_takes_the_place(db, view, id, target) {
                Some(Vote::Attack)
            } else if (repair_yard && docks_for_repairs(view, id))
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
