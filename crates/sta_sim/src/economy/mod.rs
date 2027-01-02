//! Resources and mining (SIM-07): player stock, resource nodes and freighters
//! that loop between a node and a compatible friendly transfer station.
//!
//! - Resource ids are the content ones: 0 dilithium, 1 latinum, 2 metal,
//!   3 biomatter ([`RESOURCES`]). A player's stock is per id, in the view
//!   ([`PlayerView::resources`](crate::view::PlayerView)).
//! - `Order::Mine { units, node }` sends freighters (`UnitDef::mines`: class `freighter` or an
//!   ODF with `miner 1`, unless it says `miner 0`) to a [`EntityKind::Resource`] entity. A freighter
//!   cycles `ToNode -> Mining -> ToDock -> Unloading`: it fills its hold at
//!   its mining rate per second, carries it to
//!   a finished transfer station that handles its cargo. It waits in that
//!   station's arrival queue, then unloads at the station's per-resource rate.
//!   [`SimEvent::Delivered`] marks the end of the unload.
//!   Mining rate: in the Armada II family the node's `miningRate` (absent: 10) times the
//!   freighter's race `miningRateModifier` (absent: 1); the freighter class reads no rate of its
//!   own (read from the executable, static). Native: the freighter's own `miningRate`, else 15.
//!   Armada I has no rate: each shot of the mining beam moves the ordnance's `damageBase`, no more than the
//!   moon holds and the hold takes (read from the executable, static).
//!   Hold size: in the Armada II family `max<slot>` per resource, where zero or absent means the
//!   freighter cannot carry that resource (`UnitDef::holds`; read from the executable, static).
//!   Armada I and Native: ODF `maxdilithium` (Armada I: `maxScrap`, its default applied by
//!   content), else 150.
//!   A station's `<slot>ConversionRate` (Armada II family) banks the unloaded amount as biomatter;
//!   the latinum cargo rules and destroyed-unit costs are in [`freight_rules`].
//! - A `Move` (not queued) or `Stop` ends mining, but a loaded freighter keeps
//!   its cargo while idle. A later Mine order delivers that cargo first.
//! - A node's own resource comes from its class (`latinum`) or its
//!   ODF `resource` key, which content resolves to a slot when it loads: the
//!   `amt<slot>` of the resource ODF (Fleet Operations 4.0's tritanium moon
//!   holds `amtlatinum`, so it fills the slot the game calls Tritanium), else
//!   the game's word for the slot in the text, else dilithium. A node begins
//!   with its authored `amt<slot>` of it, or [`RICHNESS`] when it has no amount.
//!   It also gives every other slot its resource ODF has an `amt<slot>` above zero for,
//!   each from a pool of its own (`sta_content::resources::node_slots`). A freighter keeps
//!   the resource it carries while the node has it, else takes the first slot in id order that
//!   it can carry and the node still has (the order is the engine's, read from the executable,
//!   static; in the Armada II family a freighter with `resourcesCanHandle` carries only what that names).
//!   Typed Background planets reject mining; typed Producer planets need an
//!   explicit resource slot.
//! - A freighter whose ODF has a mining beam (ordnance class `minebm`) works once the gap
//!   between its class radius and the node's is under the beam's `range - 15`, then circles the node while it mines: it steers
//!   at the point 30 degrees ahead on the circle of radius `range` (the original's
//!   `ANCHOR_PURSUIT_POINT_ANGLE`, read from the executable, static), on its own height layer
//!   (`id & 15`); the harvest numbers are unchanged. Any other freighter, and a station, count as
//!   there within 150 units of the centre; the freighter
//!   stops and works that same tick, so a trip with no travel takes exactly
//!   `capacity / rate + capacity / unload` ticks.
//! - Passive income from `resourceweapon` hardpoints is in [`passive`] (SIM-24).
//! - Not yet: mining stations (`mining` class) producing by themselves.
//! - Persistent state (stock, nodes, miners) is [`Economy`]; the snapshot
//!   (`to_rec`/`from_rec`) must include it. It is in the digest once any
//!   exists.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use sta_content::{ContentDb, Profile};
use crate::repair::dock::DockMotion;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Vec3, TICK_HZ};

use self::rules::{FreighterRules, FreighterWork, MiningYield, StoreLimit};
use crate::command::{Edit, TeamOp};
use crate::event::SimEvent;
use crate::world::{Entities, EntityKind, Fnv, Table};

/// Resource ids: dilithium, latinum, metal, biomatter.
pub const RESOURCES: usize = 4;

mod ai_priority;
pub use ai_priority::{WantedResource, base_resource};
mod beam_window;
pub(crate) use beam_window::{BeamRow, mining_difficulty, mining_difficulty_of};
pub(crate) use ai_priority::PlanRows;
pub(crate) mod dock;
mod freight_rules;
mod node_choice;
pub(crate) use node_choice::{ChoiceWorld, ThreatGrid, picks_in_step, sat_add, threat_value, threatening};
mod orbital;
mod passive;
mod crew;
mod personnel;
mod remembered;
mod rules;
#[cfg(test)]
mod rules_tests;
pub(crate) use remembered::{carried_slot, is_drop_off_target, offers_drop_off};
pub mod recycle;
#[cfg(test)]
mod recycle_tests;
mod script_world;
pub(crate) mod seat;
mod ships;
pub(crate) use ships::ShipAttackRow;
pub(crate) mod trade;
pub mod view;

/// What a fresh node holds.
pub const RICHNESS: i32 = 1_000_000;

const DEFAULT_CAPACITY: i32 = 150;
const DEFAULT_RATE: i32 = 15;

fn reach() -> Fixed {
    Fixed::from_int(150)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    ToNode,
    Mining,
    ToDock,
    Unloading,
    Idle,
}

impl Phase {
    fn code(self) -> u8 {
        self as u8
    }
    fn announced(self) -> crate::event::MinerPhase {
        use crate::event::MinerPhase;
        match self {
            Phase::ToNode => MinerPhase::ToNode,
            Phase::Mining => MinerPhase::Mining,
            Phase::ToDock => MinerPhase::ToDock,
            Phase::Unloading => MinerPhase::Unloading,
            Phase::Idle => MinerPhase::Idle,
        }
    }
    fn from_code(c: u8) -> Phase {
        match c {
            1 => Phase::Mining,
            2 => Phase::ToDock,
            3 => Phase::Unloading,
            4 => Phase::Idle,
            _ => Phase::ToNode,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Miner {
    node: EntityId,
    res: u8,
    cargo: Fixed,
    /// Delivered so far on this unloading, for the event.
    unloaded: Fixed,
    phase: Phase,
}

/// Mining numbers of one freighter, from its definition.
#[derive(Debug, Clone, Copy)]
struct Cfg {
    /// The hold shown before it carries anything: Armada II family, the first slot it can
    /// carry (`holds`); otherwise its dilithium hold.
    capacity: Fixed,
    /// Per tick, Armada I and Native only (Native's `miningRate`, else 15): the Armada II family
    /// mines at the node's rate.
    rate: Fixed,
    unload: Fixed,
}

/// A node's `miningRate` when its resource ODF has none (the engine's default, read from the
/// executable, static).
const NODE_DEFAULT_RATE: i32 = 10;

/// Whether an empty freighter of `def` whose last resource was `res` keeps an idle record for it
/// ([`Economy::end_empty`]).
fn keeps_carried(db: &ContentDb, def: ContentKey, res: u8) -> bool {
    FreighterRules::of(db.profile()).work == FreighterWork::RunByFreighter && res != script_world::default_slot(db, def)
}

/// Whether an empty idle record keeps its node: the Armada II family, while the node is a live
/// resource node ([`Economy::cancel_keeping_node`]).
fn keeps_node(db: &ContentDb, units: &Entities, m: &Miner) -> bool {
    FreighterRules::of(db.profile()).work == FreighterWork::RunByFreighter
        && m.node != EntityId::NONE
        && units.get(m.node).is_some_and(|n| n.kind == EntityKind::Resource
            && !n.flags.contains(crate::view::UnitFlags::DYING)
            && db.unit(n.def).is_none_or(EntityKind::mineable_def))
}

fn per_tick(per_second: Fixed) -> Fixed {
    per_second / Fixed::from_int(TICK_HZ as i32)
}

fn cfg_of(db: &ContentDb, def: ContentKey) -> Option<Cfg> {
    let d = db.unit(def)?;
    if !d.mines() {
        return None;
    }
    // Zero means the definition does not say: the defaults apply.
    let or = |v: Fixed, default: i32| if v > Fixed::ZERO { v } else { Fixed::from_int(default) };
    let capacity = match d.holds {
        Some(holds) => holds.into_iter().find(|h| *h > Fixed::ZERO).unwrap_or(Fixed::ZERO),
        None => or(d.max_dilithium, DEFAULT_CAPACITY),
    };
    Some(Cfg {
        capacity,
        rate: per_tick(or(d.mining_rate, DEFAULT_RATE)),
        unload: per_tick(or(d.transfer_rate, DEFAULT_RATE)),
    })
}

/// Resource id a node gives.
fn node_resource(db: &ContentDb, def: ContentKey) -> u8 {
    db.unit(def).map_or(0, |d| sta_content::resources::def_node_slot(d) as u8)
}

/// What a fresh node holds of its own resource. The Armada II family reads `amt<slot>` from the
/// node's resource definition. A node marked infinite never falls.
fn start_amount(db: &ContentDb, def: ContentKey) -> Fixed {
    db.unit(def)
        .and_then(|d| d.node_income)
        .and_then(|n| n.amounts[usize::from(node_resource(db, def)).min(RESOURCES - 1)])
        .unwrap_or(Fixed::from_int(RICHNESS))
}

/// What a fresh node holds of `res`: its own resource as [`start_amount`], any other its
/// `amt<slot>` (absent: none).
fn start_amount_of(db: &ContentDb, def: ContentKey, res: u8) -> Fixed {
    if res == node_resource(db, def) {
        return start_amount(db, def);
    }
    db.unit(def)
        .and_then(|d| d.node_income)
        .and_then(|n| n.amounts.get(usize::from(res)).copied().flatten())
        .unwrap_or(Fixed::ZERO)
}

/// The first slot the node `node_def` gives that a freighter of `miner` can carry, whatever is
/// left of it.
fn carriable_slot(db: &ContentDb, miner: &sta_content::UnitDef, node_def: ContentKey) -> Option<u8> {
    let offered = db.unit(node_def).map_or([true, false, false, false], sta_content::resources::node_slots);
    (0..RESOURCES as u8).find(|&r| offered[usize::from(r)] && miner.can_mine_resource(usize::from(r)))
}

/// Per tick, what one live mining shot of a freighter of `def` takes from the node `node` before the
/// trickle and the limits: Armada II family, the node's `miningRate` (absent: 10) times the
/// freighter's race `miningRateModifier` (`modifier`; absent: 1) times the campaign difficulty
/// factor of its owner (`difficulty`; [`beam_window`]); otherwise the freighter's own rate (Native)
/// or 15 (an Armada I freighter without a mining beam; one with a beam does not use it).
fn mining_rate(mining: MiningYield, db: &ContentDb, cfg: &Cfg, node: ContentKey, modifier: Option<Fixed>, difficulty: Option<Fixed>) -> Fixed {
    match mining {
        MiningYield::FreighterRateEveryTick | MiningYield::LumpPerBeamShot => cfg.rate,
        MiningYield::NodeRatePerBeamShot => {
            per_tick(orbital::product(node_rate(db, node), difficulty.unwrap_or(Fixed::ONE), modifier.unwrap_or(Fixed::ONE)))
        }
    }
}

/// The node's `miningRate` per second (absent: the engine's default, read from the executable,
/// static, in every Armada II family profile).
fn node_rate(db: &ContentDb, node: ContentKey) -> Fixed {
    db.unit(node).and_then(|d| d.node_income).and_then(|n| n.mining_rate).unwrap_or(Fixed::from_int(NODE_DEFAULT_RATE))
}

/// `(trickleAmount, trickleMiningRateFraction)` of the node `def`: the floor at or below which
/// the node holds and the share of its rate it yields there.
///
/// Armada II family: every node kind with a `trickleAmount` (zero included) trickles; the content
/// reader has resolved an absent fraction to the engine's absolute yield, and a rate of zero
/// leaves none, so the node yields nothing there (read from the executable, static, #1786).
/// Native keeps the planet rule with both keys and a positive floor, and no trickle on an
/// `infinite` node.
fn node_trickle(db: &ContentDb, def: ContentKey, infinite: bool) -> Option<(Fixed, Fixed)> {
    let d = db.unit(def)?;
    let n = d.node_income?;
    match MiningYield::of(db.profile()) {
        MiningYield::NodeRatePerBeamShot => Some((n.trickle_amount?, n.trickle_fraction.unwrap_or(Fixed::ZERO))),
        MiningYield::FreighterRateEveryTick | MiningYield::LumpPerBeamShot => {
            let (floor, fraction) = (n.trickle_amount?, n.trickle_fraction?);
            (d.class.0 == "planet" && floor > Fixed::ZERO && !infinite).then_some((floor, fraction))
        }
    }
}

/// One mining step on a node holding `left` at `rate` (per tick), `limit` the most the miner can
/// take: `(yield, what the node holds afterwards)`, `None` for an unchanged node.
///
/// The engine's order (read from the executable, static, #1786): at or below the trickle floor
/// the node is set to the floor (an amount authored below it is raised to it) and yields the
/// trickle share of the rate, not limited by what is left (an infinite node takes this branch
/// too); otherwise an infinite node yields the rate without depleting; otherwise the yield is
/// limited by what is left and taken off the node.
fn mine_step(trickle: Option<(Fixed, Fixed)>, infinite: bool, left: Fixed, rate: Fixed, limit: Fixed) -> (Fixed, Option<Fixed>) {
    if let Some((floor, fraction)) = trickle.filter(|(floor, _)| left <= *floor) {
        return ((rate * fraction).min(limit), (left != floor).then_some(floor));
    }
    if infinite {
        return (rate.min(limit), None);
    }
    let take = rate.min(limit).min(left);
    // Taking the node below its floor leaves it at the floor.
    let floor = trickle.map_or(Fixed::ZERO, |(floor, _)| floor);
    (take, Some((left - take).max(floor)))
}

/// Whether a load fills a hold: at or above it, unless both are empty (a hold of zero for a
/// resource is no full hold while nothing is aboard).
fn full(capacity: Fixed, cargo: Fixed) -> bool {
    (capacity > Fixed::ZERO || cargo > Fixed::ZERO) && cargo >= capacity
}

/// Whether the node's data says it never depletes (`infinite`).
fn is_infinite(db: &ContentDb, def: ContentKey) -> bool {
    // Read from every game's executable or hook, static; Native ours.
    let moon_header_counts = match db.profile() {
        Profile::Sta1Classic => true,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native => false,
    };
    db.unit(def).is_some_and(|d| {
        moon_header_counts && d.a1_infinite_moon
            || d.node_income.and_then(|n| n.infinite) == Some(true)
    })
}

/// RTS_CFG `ANCHOR_PURSUIT_POINT_ANGLE` (pi/6 in every install): the pursuit point on the orbit is
/// this far ahead of the freighter. cos and sin of it.
const PURSUIT_COS: Fixed = Fixed::from_bits(3_719_550_787);
const PURSUIT_SIN: Fixed = Fixed::from_bits(2_147_483_648);
/// How far beyond the miner's `tooCloseToTurn` the pursuit point must lie. Inside that distance the
/// smooth movement model stops a slow craft and stops it turning, so a miner whose own
/// `tooCloseToTurn` exceeds its distance to the 30 degree point (Fleet Operations 4.0: 120 against a
/// 150 beam) would park with the beam on.
const PURSUIT_MARGIN: i32 = 10;
/// Height layer constants: 7.5, 2/15, k 5/6 (moons, planets) and 1/2 (latinum nebula).
const LAYER_MID: Fixed = Fixed::from_bits(32_212_254_720);
const LAYER_STEP: Fixed = Fixed::from_bits(572_662_306);
const K_MOON: Fixed = Fixed::from_bits(3_579_139_413);
const K_NEBULA: Fixed = Fixed::from_bits(2_147_483_648);
/// How far inside the weapon range a freighter starts working (the original's `approachRange - 15`).
const APPROACH_SLACK: i32 = 15;
/// A queued freighter orbits 30 units outside the working circle (Armada II, static).
const MINER_WAIT_GAP: i32 = 30;
/// A freighter that waits on that circle stays with it until it is this many times as far from the node as where it took
/// to the circle. Else one that flies round a station on its way along the circle leaves that distance, turns back at the
/// node, comes near again and so loops beside the station (STA64's own rule; ships of the original slide over stations).
const WAIT_LEAVE: Fixed = Fixed::from_bits(5_368_709_120); // 1.25
/// Distance from a station's origin at which a beam-armed freighter starts to unload: the last
/// short stretch is the dock approach. The dock node itself (`dockingHardpoint`) is not read yet;
/// a fallback, not measured.
const DOCK_ARRIVE: i32 = 40;
/// A loaded freighter on a moon keeps circling while it is within this many ranges of the node.
const ORBIT_BAND: Fixed = Fixed::from_bits(6_442_450_944); // 1.5

/// Range of the weapon a freighter of `def` mines `res` with: the weapon
/// `sta_content::weapon::mining_hardpoint` picks, the one the renderer draws. The engine goes by
/// the resource the freighter mines, not by the node's own (Armada II family; read from the
/// executable, static).
pub fn mining_range(db: &ContentDb, def: ContentKey, res: u8) -> Option<Fixed> {
    let unit = db.unit(def)?;
    let w = db.weapon(unit.hardpoints.get(sta_content::weapon::mining_hardpoint(db, unit, res.into())?)?.weapon.key)?;
    (w.range > Fixed::ZERO).then_some(w.range)
}

/// Distance from the node's centre at which a freighter that mines `res` starts to work: the gap between the two
/// class radii ([`sta_content::UnitDef::class_radius`]; read from the executable, static) under
/// `range - 15` when it has a mining beam, else 150 from the centre.
fn work_distance(db: &ContentDb, miner: ContentKey, node: ContentKey, res: u8) -> Fixed {
    match mining_range(db, miner, res) {
        Some(r) => {
            let radius = |def| db.unit(def).map_or(Fixed::ZERO, sta_content::UnitDef::class_radius);
            let radii = radius(miner) + radius(node);
            (r - Fixed::from_int(APPROACH_SLACK) + radii).max(Fixed::ONE)
        }
        None => reach(),
    }
}

/// The point ahead of `pos` by the angle of `(cos, sin)` on the circle of `range` round `node`, at the height of `pos`.
fn point_ahead(pos: Vec3, node: Vec3, range: Fixed, (c, s): (Fixed, Fixed)) -> Option<Vec3> {
    let (dx, dz) = (pos.x - node.x, pos.z - node.z);
    let len = (dx * dx + dz * dz).sqrt();
    if len < Fixed::ONE {
        return None;
    }
    let k = range / len;
    Some(Vec3 { x: node.x + (dx * c + dz * s) * k, y: pos.y, z: node.z + (dz * c - dx * s) * k })
}

/// The point a miner on the circle flies to, in XZ (see [`orbit_point`]).
fn pursuit_point(db: &ContentDb, miner: ContentKey, pos: Vec3, node: Vec3, range: Fixed) -> Option<Vec3> {
    let point = point_ahead(pos, node, range, (PURSUIT_COS, PURSUIT_SIN))?;
    // Closer to the miner than its `tooCloseToTurn` (+ margin) the smooth model stops a slow craft and
    // stops it turning: push the point outward along the miner -> point line until it is that far off.
    let need = db.unit(miner).map_or(Fixed::ZERO, |d| d.movement.too_close_to_turn) + Fixed::from_int(PURSUIT_MARGIN);
    let (px, pz) = (point.x - pos.x, point.z - pos.z);
    let away = (px * px + pz * pz).sqrt();
    if away > Fixed::ZERO && away < need {
        let f = need / away;
        return Some(Vec3 { x: pos.x + px * f, z: pos.z + pz * f, ..point });
    }
    Some(point)
}

/// Where a mining freighter heads while it works: a point on the circle of the weapon's range
/// round the resource, `ANCHOR_PURSUIT_POINT_ANGLE` ahead of it (clockwise seen from above), on the
/// freighter's own height layer (`handle & 15` by the node's class radius; `k` 5/6, a latinum nebula 1/2). Read from the
/// executable, static; the on-screen direction and speed are not measured.
///
/// Exception: when that point is closer to the miner than its ODF `tooCloseToTurn` plus
/// [`PURSUIT_MARGIN`], it is pushed outward along the miner-to-point line to that distance. A
/// miner whose `tooCloseToTurn` plus the margin is no more than the distance to the point (about
/// half the weapon's range on the circle) never meets it and keeps the point bit for bit. The
/// push-out is STA64's adaptation to the movement model, not measured.
fn orbit_point(db: &ContentDb, id: EntityId, miner: ContentKey, pos: Vec3, node_def: ContentKey, node: Vec3, range: Fixed) -> Option<Vec3> {
    let point = pursuit_point(db, miner, pos, node, range)?;
    let nd = db.unit(node_def);
    let radius = nd.map_or(Fixed::ZERO, sta_content::UnitDef::class_radius);
    let kk = if nd.is_some_and(|d| d.class.0 == "latinum") { K_NEBULA } else { K_MOON };
    let layer = Fixed::from_int((id.0 & 15) as i32) - LAYER_MID;
    let y = node.y + layer * LAYER_STEP * radius * kk;
    Some(Vec3 { y, ..point })
}

/// Whether something solid (`covers`: a station, rocks, another planet) stands on the circle a loaded freighter flies
/// round its node (`range`) from `pos` until `to` lies on the outer side. STA64's own rule: ships of the original slide
/// over stations, here the freighter would stop at this one and never leave the node.
fn circle_blocked(db: &ContentDb, covers: impl Fn(Vec3) -> bool, miner: ContentKey, node: Vec3, range: Fixed, mut pos: Vec3, to: Vec3) -> bool {
    /// One turn in steps of ten degrees, so that nothing solid lies between two of them. cos and sin of that.
    const STEPS: usize = 36;
    const STEP: (Fixed, Fixed) = (Fixed::from_bits(4_229_717_092), Fixed::from_bits(745_813_244));
    let covered = |p: Option<Vec3>| p.is_some_and(&covers);
    for _ in 0..STEPS {
        let Some(next) = point_ahead(pos, node, range, STEP) else { return false };
        if covered(Some(next)) || covered(pursuit_point(db, miner, pos, node, range)) {
            return true;
        }
        if outward(node, next, to) {
            return false;
        }
        pos = next;
    }
    false
}

/// Whether `to` lies on the outer side of the circle round `node` for a craft at `pos`.
fn outward(node: Vec3, pos: Vec3, to: Vec3) -> bool {
    (to.x - pos.x) * (pos.x - node.x) + (to.z - pos.z) * (pos.z - node.z) > Fixed::ZERO
}

fn dist(a: Vec3, b: Vec3) -> Fixed {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
}

/// Stock, nodes and freighters.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Economy {
    /// Ascending player id.
    stock: Vec<(PlayerId, [Fixed; RESOURCES])>,
    // Independent producer accounts. Mining and trading address only stock.
    pub(crate) extra: BTreeMap<PlayerId, [Fixed; 4]>,
    pub(crate) extra_free: bool,
    personnel: Vec<(PlayerId, Option<Fixed>, Option<Fixed>)>,
    /// What each seat's race changes about the team (SIM-54); derived from the
    /// seat race and the content by `Sim::refresh_seat_rules`, so neither
    /// hashed nor saved. Ascending player id, identity rules left out.
    seat: Vec<(PlayerId, sta_content::SeatRaceRule)>,
    /// Script adjustments of the team pool (SIM-54), `(player, crew capacity
    /// offset, officer count offset)`; saved and hashed once any exists.
    adjust: Vec<(PlayerId, Fixed, Fixed)>,
    /// What is left of its own resource in each node that has been mined.
    nodes: Table<Fixed>,
    /// What is left of each other resource a node gives (`sta_content::resources::node_slots`),
    /// once mined: `((node, resource), amount)` ascending. Saved, and hashed once any row exists.
    pools: BTreeMap<(EntityId, u8), Fixed>,
    miners: Table<Miner>,
    /// The seats that have seen each resource node, one bit per player id (Armada II family: a
    /// freighter of a seat no computer player runs picks only nodes its team has seen). Ascending
    /// id; saved, and hashed once any row exists.
    seen: BTreeMap<EntityId, u64>,
    /// Nodes whose "never depletes" flag a mission wrote (`Edit::NodeInfinite`), in place of
    /// their data's `infinite`; ascending id. Saved, and hashed once any row exists.
    infinite: BTreeMap<EntityId, bool>,
    docks: Table<dock::Ticket>,
    /// The drop-off station each freighter remembers from a Mine order aimed at it
    /// ([`remembered`]), ascending freighter id. Saved, and hashed once any row exists.
    remembered: BTreeMap<EntityId, EntityId>,
    /// The converted Mine attacks ([`ships::ShipAttacks`]).
    ship_attacks: ships::ShipAttacks,
    /// Each computer player's build plan for its freighters' node choice ([`ai_priority`]),
    /// ascending seat. Saved, and hashed once any exists.
    plans: BTreeMap<PlayerId, crate::command::ResourcePlan>,
    traders: Table<trade::Merchant>,
    /// The key of the goods each freighter took aboard, for mission scripts (`script_fields`).
    hauled: BTreeMap<EntityId, String>,
    /// The trade visits that ended in the last step, `(station, trader)`: what a mission script
    /// reads as the station's Exit state ([`trade`]). Saved, and hashed while there are any.
    trade_exits: Vec<(EntityId, EntityId)>,
    /// Latinum each team's cargo ships unloaded at each team's stations, `((from, to), amount)`
    /// ascending (#1445, `GetLatinumTraded`); saved, and hashed once any row exists.
    latinum_traded: Vec<((PlayerId, PlayerId), Fixed)>,
    /// Dilithium and metal each team's cargo ships unloaded at each team's stations in the Armada II
    /// family, `((from, to), [dilithium, metal])` ascending: the stock trade panel and the Roots
    /// loader's `getAmountTraded`. Latinum has its own legacy record.
    other_traded: Vec<((PlayerId, PlayerId), [Fixed; 2])>,
    /// Crew the same way (`getAmountTraded` only), `((from, to), amount)` ascending; saved, and
    /// hashed once any row exists.
    crew_traded: Vec<((PlayerId, PlayerId), Fixed)>,
    trade_display_to: Option<PlayerId>,
    /// Armada I per-team dilithium limits loaded from a campaign map.
    a1_dilithium_caps: Vec<(PlayerId, Fixed)>,
    /// Each Armada II family freighter's mining weapon: its next shot and its live shots
    /// ([`beam_window`]), ascending id. Saved, and hashed once any exists.
    beams: BTreeMap<EntityId, beam_window::BeamClock>,
    /// The single-player campaign's difficulty factor on each human seat's mining
    /// ([`beam_window::mining_difficulty`]), ascending seat. Saved, and hashed once any exists.
    mining_difficulty: Vec<(PlayerId, Fixed)>,
    /// The computer seats' build-cost handicaps ([`crate::ai_handicap`]), ascending seat. Saved,
    /// and hashed once any exists.
    ai_cost: crate::ai_handicap::Rows,
    /// The match's unit cost modifier ([`crate::ai_handicap::unit_cost`]), `f32` bits; `None` for
    /// one. Saved, and hashed when set.
    unit_cost: Option<u32>,
    /// Miners whose work was ended or redirected by an order since the last step: announced
    /// there. Waits over the ticks of a script pause, so saved (`snapshot::NextTickRec`); not hashed.
    pub(crate) announce: Vec<EntityId>,
}

/// Plain form of [`Economy`] for snapshots (bits of every [`Fixed`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EconomyRec {
    pub stock: Vec<(u8, [i64; RESOURCES])>,
    pub nodes: Vec<(u32, i64)>,
    /// `(id, node, resource, cargo, unloaded, phase)`.
    pub miners: Vec<(u32, u32, u8, i64, i64, u8)>,
}

impl crate::Sim {
    /// `Edit::NodeAmount` (the Roots loader's `resources` on a node writes the node's raw amount):
    /// what is left of `slot` in the node becomes `amount`, kept within 0..1e9 (STA64's bounds).
    /// False for anything but a live resource node and a slot outside the stock.
    pub(crate) fn edit_node_amount(&mut self, id: EntityId, slot: u8, amount: Fixed) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let Some(node) = self.units.get(id).filter(|u| !u.flags.contains(crate::view::UnitFlags::DYING) && db.unit(u.def).is_some_and(EntityKind::mineable_def)) else {
            return false;
        };
        if usize::from(slot) >= RESOURCES {
            return false;
        }
        let def = node.def;
        self.economy.set_left(&db, id, def, slot, amount.max(Fixed::ZERO).min(Fixed::from_int(1_000_000_000)));
        true
    }

    /// Current phases that the client draws after loading a save. These are
    /// presentation data only. A resumed tick emits the same events as a live tick.
    pub fn active_mining_effects(&self) -> Vec<SimEvent> {
        let Some(db) = self.content() else {
            return Vec::new();
        };
        self.economy
            .miners
            .iter()
            .filter_map(|(id, miner)| {
                let dock = match miner.phase {
                    Phase::Mining => None,
                    Phase::Unloading => {
                        let ticket = self.economy.docks.get(id)?;
                        let station = self.units.get(ticket.station)?;
                        Some(dock::Berth::of(db, station).pos)
                    }
                    _ => return None,
                };
                Some(SimEvent::MinerPhase {
                    id,
                    phase: miner.phase.announced(),
                    node: miner.node,
                    dock,
                })
            })
            .collect()
    }
}

/// The hold of a freighter of `def` for `resource`: in the Armada II family exactly its
/// `max<slot>` (zero: it cannot carry it), otherwise its authored hold for that slot, else
/// `default`.
pub(super) fn capacity_for(db: &ContentDb, def: ContentKey, resource: u8, default: Fixed) -> Fixed {
    use sta_content::resources::{BIOMATTER, LATINUM, METAL};
    db.unit(def).and_then(|d| match d.holds {
        Some(holds) => Some(holds.get(usize::from(resource)).copied().unwrap_or(Fixed::ZERO)),
        None => match usize::from(resource) {
            LATINUM => d.max_latinum,
            METAL => d.max_metal,
            BIOMATTER => d.max_biomatter,
            _ => None,
        },
    }).unwrap_or(default)
}

/// [`Economy::store_cap`] of stock slot `slot`, for the simulation and for a reader of the view
/// ([`WorldView::store_cap`](crate::view::WorldView::store_cap)): `own_dilithium` answers the team's own dilithium
/// maximum where only dilithium has one.
pub(crate) fn store_cap_of(db: &ContentDb, slot: usize, own_dilithium: impl FnOnce() -> Option<Fixed>) -> Option<Fixed> {
    match StoreLimit::of(db.profile()) {
        StoreLimit::Unlimited => None,
        StoreLimit::DilithiumWaits if slot == sta_content::resources::DILITHIUM => own_dilithium(),
        StoreLimit::DilithiumWaits => None,
        StoreLimit::EveryResourceSpills => {
            db.rules().team_caps().of_slot(slot).map(|max| Fixed::from_int(max.clamp(0, 1_000_000_000) as i32))
        }
    }
}

impl Economy {
    /// What is left of `res` in the node `id` (definition `def`).
    fn left_of(&self, db: &ContentDb, id: EntityId, def: ContentKey, res: u8) -> Fixed {
        if res == node_resource(db, def) {
            self.nodes.get(id).copied().unwrap_or_else(|| start_amount(db, def))
        } else {
            self.pools.get(&(id, res)).copied().unwrap_or_else(|| start_amount_of(db, def, res))
        }
    }

    fn set_left(&mut self, db: &ContentDb, id: EntityId, def: ContentKey, res: u8, amount: Fixed) {
        if res == node_resource(db, def) {
            self.nodes.insert(id, amount);
        } else {
            self.pools.insert((id, res), amount);
        }
    }

    /// The resource a freighter of `miner` takes from the node `node`: the one it carries
    /// (`carried`) while the node still has it, else the first slot in id order that the node
    /// gives, the freighter can carry, `allow` lets through and the node still has (an infinite
    /// node always has its own). `None`: nothing for it there.
    fn preferred(&self, db: &ContentDb, miner: &sta_content::UnitDef, node: EntityId, node_def: ContentKey,
        carried: Option<u8>, allow: impl Fn(usize) -> bool,
    ) -> Option<u8> {
        let offered = db.unit(node_def).map_or([true, false, false, false], sta_content::resources::node_slots);
        let own = node_resource(db, node_def);
        let infinite = self.is_infinite(db, node, node_def);
        let has = |r: u8| {
            let slot = usize::from(r);
            offered.get(slot).copied().unwrap_or(false) && miner.can_mine_resource(slot) && allow(slot)
                && (infinite && r == own || self.left_of(db, node, node_def, r) > Fixed::ZERO)
        };
        carried.filter(|&r| has(r)).or_else(|| (0..RESOURCES as u8).find(|&r| has(r)))
    }

    /// Every resource node's amounts by stock slot, ascending id (mission scripts).
    pub fn node_amounts(&self, db: &ContentDb, units: &Entities) -> Vec<(EntityId, [Fixed; RESOURCES])> {
        view::node_amounts(self, db, units)
    }

    /// Store a validated paused-editor resource amount.
    pub(crate) fn edit_node_amount(&mut self, id: EntityId, amount: Fixed) {
        self.nodes.insert(id, amount);
    }

    /// Live cargo rows for mining craft, including eligible idle craft with an
    /// empty hold. This reads the same miner records and capacity rule as mining.
    /// Every resource node's amount left (UI-48), ascending id.
    pub fn node_view(&self, db: &ContentDb, units: &Entities) -> Vec<view::NodeView> {
        view::node_rows(self, db, units)
    }

    pub fn cargo_view(&self, db: &ContentDb, units: &Entities) -> Vec<view::CargoView> {
        view::rows(self, db, units)
    }

    pub fn is_empty(&self) -> bool {
        self.extra.is_empty() && self.stock.is_empty() && self.nodes.is_empty() && self.pools.is_empty() && self.miners.is_empty() && self.personnel.is_empty() && self.adjust.is_empty() && self.traders.is_empty() && self.latinum_traded.is_empty() && self.other_traded.is_empty() && self.trade_display_to.is_none() && self.a1_dilithium_caps.is_empty() && self.infinite.is_empty() && self.remembered.is_empty() && self.ship_attacks.is_empty() && self.plans.is_empty() && self.beams.is_empty() && self.mining_difficulty.is_empty() && self.ai_cost.is_empty() && self.unit_cost.is_none()
    }

    /// A player's stock per resource id; empty until they have any.
    pub fn stock_of(&self, p: PlayerId) -> Vec<Fixed> {
        self.stock
            .iter()
            .find(|s| s.0 == p)
            .map(|s| s.1.to_vec())
            .unwrap_or_default()
    }

    /// All material balances accessible to a producer, in cost-vector order.
    pub(crate) fn build_funds(&self, player: PlayerId) -> Vec<Fixed> {
        let mut funds = self.stock_of(player);
        if let Some(extra) = self.extra.get(&player) {
            funds.resize(RESOURCES, Fixed::ZERO);
            funds.extend(extra);
        }
        funds
    }

    pub(crate) fn refund_material(&mut self, db: &ContentDb, player: PlayerId, slot: usize, amount: Fixed) {
        if slot < RESOURCES {
            self.credit_stock(Some(db), player, slot as u8, amount);
        } else if let Some(balance) = self.extra.get_mut(&player).and_then(|row| row.get_mut(slot - RESOURCES)) {
            *balance = Fixed::from_bits(balance.to_bits().saturating_add(amount.to_bits())).min(Fixed::from_int(i32::MAX));
        }
    }

    /// Whether `id` has an active mining order.
    pub fn is_mining(&self, id: EntityId) -> bool {
        self.miners.get(id).is_some_and(|m| m.phase != Phase::Idle)
    }

    /// The resource `id` mines, [`EntityId::NONE`] while it has none yet; `None` when it does not mine.
    pub(crate) fn mining_node(&self, id: EntityId) -> Option<EntityId> {
        self.miners.get(id).filter(|m| m.phase != Phase::Idle).map(|m| m.node)
    }

    /// Whether `id` flies a trade route.
    pub(crate) fn is_trading(&self, id: EntityId) -> bool {
        self.traders.get(id).is_some_and(|trader| trader.has_route())
    }

    /// What `id` carries, including while idle.
    pub fn cargo(&self, id: EntityId) -> Option<Fixed> {
        self.miners.get(id).map(|m| m.cargo)
    }

    /// The resource-extraction beam fills the Collector's normal hold.
    /// The existing mining unload path converts the delivered biomatter.
    pub(crate) fn collect_extracted(&mut self, db: &ContentDb, source: &crate::world::Entity,
        target: &crate::world::Entity, amount: Fixed,
    ) -> Fixed {
        let Some(cfg) = cfg_of(db, source.def) else { return Fixed::ZERO };
        let resource = sta_content::resources::BIOMATTER as u8;
        let mut row = self.miners.get(source.id).copied().unwrap_or(Miner {
            node: target.id, res: resource, cargo: Fixed::ZERO, unloaded: Fixed::ZERO, phase: Phase::Idle,
        });
        let capacity = capacity_for(db, source.def, resource, cfg.capacity);
        if amount <= Fixed::ZERO || row.phase != Phase::Idle || row.cargo >= capacity
            || row.cargo > Fixed::ZERO && row.res != resource {
            return Fixed::ZERO;
        }
        row.node = target.id;
        row.res = resource;
        let taken = amount.min(capacity - row.cargo);
        row.cargo = row.cargo + taken;
        if row.cargo >= capacity {
            row.phase = Phase::ToDock;
        }
        self.miners.insert(source.id, row);
        taken
    }

    fn slot(&mut self, p: PlayerId) -> &mut [Fixed; RESOURCES] {
        let i = match self.stock.binary_search_by_key(&p, |s| s.0) {
            Ok(i) => i,
            Err(i) => {
                self.stock.insert(i, (p, [Fixed::ZERO; RESOURCES]));
                i
            }
        };
        &mut self.stock[i].1
    }

    /// `Edit::Cargo`; `None` when `e` is another edit.
    pub(crate) fn apply_edit(&mut self, from: PlayerId, e: &Edit) -> Option<bool> {
        let Edit::Cargo(p, res, amount) = *e else {
            return None;
        };
        if from != PlayerId::SCRIPT && from != PlayerId::BENCH { return Some(false); }
        if let Some(slot) = usize::from(res).checked_sub(RESOURCES) {
            if let Some(balance) = self.extra.get_mut(&p).and_then(|row| row.get_mut(slot))
                && amount >= Fixed::ZERO && amount.to_bits() % Fixed::ONE.to_bits() == 0 {
                *balance = amount;
                return Some(true);
            }
            return Some(false);
        }
        self.slot(p)[res as usize] = amount;
        Some(true)
    }

    /// Set a player's whole stock (a game's starting resources).
    pub(crate) fn set_stock(&mut self, p: PlayerId, stock: [Fixed; RESOURCES]) {
        *self.slot(p) = stock;
    }

    fn stock_amount(&self, player: PlayerId, resource: u8) -> Fixed {
        self.stock.binary_search_by_key(&player, |row| row.0).ok()
            .map_or(Fixed::ZERO, |i| self.stock[i].1[usize::from(resource)])
    }

    pub(crate) fn a1_dilithium_cap(&self, db: &ContentDb, player: PlayerId) -> Option<Fixed> {
        if StoreLimit::of(db.profile()) != StoreLimit::DilithiumWaits { return None; }
        self.a1_dilithium_caps.binary_search_by_key(&player, |row| row.0).ok()
            .map(|i| self.a1_dilithium_caps[i].1)
            .or_else(|| db.rules().legacy_start().max_dilithium.map(|max| Fixed::from_int(max as i32)))
    }

    pub(crate) fn a1_dilithium_edit(&mut self, db: &ContentDb, player: PlayerId, op: TeamOp, value: Fixed) -> bool {
        if op == TeamOp::DilithiumCapacityA1 {
            if !(Fixed::ZERO..=Fixed::from_int(1_000_000_000)).contains(&value) { return false; }
            match self.a1_dilithium_caps.binary_search_by_key(&player, |row| row.0) {
                Ok(i) => self.a1_dilithium_caps[i].1 = value,
                Err(i) => self.a1_dilithium_caps.insert(i, (player, value)),
            }
            return true;
        }
        let cap = self.a1_dilithium_cap(db, player);
        let stock = &mut self.slot(player)[sta_content::resources::DILITHIUM];
        *stock = crate::team_pool::dilithium_after(*stock, value, cap, op == TeamOp::DilithiumAddA1);
        true
    }

    /// The most of `resource` the team of `player` can have ([`StoreLimit`]). `None`: no maximum, also (interim, ours)
    /// for a resource whose entry the header leaves out.
    pub(crate) fn store_cap(&self, db: &ContentDb, player: PlayerId, resource: u8) -> Option<Fixed> {
        store_cap_of(db, usize::from(resource), || self.a1_dilithium_cap(db, player))
    }

    /// `stock` cut to the maxima of the team of `player` ([`Self::store_cap`]).
    pub(crate) fn within_store(&self, db: &ContentDb, player: PlayerId, mut stock: [Fixed; RESOURCES]) -> [Fixed; RESOURCES] {
        for (resource, amount) in stock.iter_mut().enumerate() {
            if let Some(cap) = self.store_cap(db, player, resource as u8) {
                *amount = (*amount).min(cap);
            }
        }
        stock
    }

    /// Give `amount` of `resource` to the team of `player`, up to its maximum. Every income, refund and gift comes
    /// through here or [`Self::within_store`].
    pub(crate) fn credit_stock(&mut self, db: Option<&ContentDb>, player: PlayerId, resource: u8, amount: Fixed) {
        let cap = db.and_then(|db| self.store_cap(db, player, resource));
        let stock = &mut self.slot(player)[usize::from(resource)];
        *stock = crate::team_pool::dilithium_after(*stock, amount, cap, true);
    }

    /// What the freighter `m` of `def` just mined: into its hold, or straight to its owner when its mining beam
    /// credits the team.
    fn credit_or_load(&mut self, db: &ContentDb, owner: PlayerId, def: ContentKey, m: &mut Miner, mined: Fixed) {
        // The resource actually selected from the node's pools decides the beam.
        let beam = db.unit(def).and_then(|unit| {
            let i = sta_content::weapon::mining_hardpoint(db, unit, usize::from(m.res))?;
            db.weapon(unit.hardpoints[i].weapon.key)
        });
        if beam.is_some_and(|beam| db.direct_mining_credit(beam)) {
            self.credit_stock(Some(db), owner, m.res, mined);
        } else {
            m.cargo = m.cargo + mined;
        }
    }

    /// What the live mining shots of the freighter `id` bring in on a tick on which it does not work its node
    /// itself: a beam already in flight mines for the rest of its `lifeSpan` whatever its freighter does (read
    /// from the Armada II and Roots executables, static; FO3/FO4 derived), also while the freighter is paused.
    fn mine_with_flying_shots(&mut self, db: &ContentDb, attrs: &crate::attrs::Attrs, units: &Entities, id: EntityId, m: &mut Miner, tick: u64) {
        let mining = MiningYield::of(db.profile());
        if mining != MiningYield::NodeRatePerBeamShot {
            return;
        }
        let shots = self.live_beam_shots(id, m.res, tick);
        let (Some((def, owner)), Some(node_def)) = (units.get(id).map(|u| (u.def, u.owner)), units.get(m.node).map(|n| n.def)) else { return };
        let Some(cfg) = cfg_of(db, def).filter(|_| shots > 0) else { return };
        let capacity = capacity_for(db, def, m.res, cfg.capacity);
        let left = self.left_of(db, m.node, node_def, m.res);
        let infinite = self.is_infinite(db, m.node, node_def);
        let race = attrs.race(id).or_else(|| db.unit(def).map(|d| d.race.as_str())).unwrap_or("");
        let rate = mining_rate(mining, db, &cfg, node_def, db.rules().race_mining_rate_modifier(race), self.difficulty_factor(owner))
            * Fixed::from_int(shots as i32);
        let room = (capacity - m.cargo).max(Fixed::ZERO);
        let (take, rest) = mine_step(node_trickle(db, node_def, infinite), infinite, left, rate, room);
        self.credit_or_load(db, owner, def, m, take);
        if let Some(rest) = rest {
            self.set_left(db, m.node, node_def, m.res, rest);
        }
    }

    /// The other resource pools of nodes, `(node, resource, amount bits)` ascending, for the snapshot.
    pub(crate) fn pool_rows(&self) -> Vec<(u32, u8, i64)> {
        self.pools.iter().map(|(&(id, res), &left)| (id.0, res, left.to_bits())).collect()
    }

    /// Restore [`Economy::pool_rows`]; `false` when the rows are out of order, name no stock
    /// slot, hold a negative amount, or name no living node or the node's own resource (kept in
    /// the node table).
    pub(crate) fn restore_pool_rows(&mut self, rows: &[(u32, u8, i64)], units: &Entities, db: Option<&ContentDb>) -> bool {
        let own = |id: u32| units.get(EntityId(id)).filter(|n| n.kind == EntityKind::Resource)
            .map(|n| db.map_or(0, |db| node_resource(db, n.def)));
        if rows.windows(2).any(|w| (w[0].0, w[0].1) >= (w[1].0, w[1].1))
            || rows.iter().any(|&(id, res, bits)| usize::from(res) >= RESOURCES || bits < 0 || own(id).is_none_or(|o| o == res))
        {
            return false;
        }
        self.pools = rows.iter().map(|&(id, res, bits)| ((EntityId(id), res), Fixed::from_bits(bits))).collect();
        true
    }

    pub(crate) fn a1_dilithium_caps(&self) -> &[(PlayerId, Fixed)] {
        &self.a1_dilithium_caps
    }

    pub(crate) fn restore_a1_dilithium_caps(&mut self, rows: Vec<(PlayerId, Fixed)>, players: &[(PlayerId, sta_core::TeamId)], db: Option<&ContentDb>) -> bool {
        if rows.is_empty() { return true; }
        if !db.is_some_and(|db| StoreLimit::of(db.profile()) == StoreLimit::DilithiumWaits)
            || rows.windows(2).any(|w| w[0].0 >= w[1].0)
            || rows.iter().any(|&(p, v)| !(Fixed::ZERO..=Fixed::from_int(1_000_000_000)).contains(&v)
                || !players.iter().any(|&(player, _)| player == p))
        {
            return false;
        }
        self.a1_dilithium_caps = rows;
        true
    }

    /// Take `amount` of `res` from `p` if there is that much (SIM-08 builds).
    pub fn spend(&mut self, p: PlayerId, res: u8, amount: Fixed) -> bool {
        if let Some(slot) = usize::from(res).checked_sub(RESOURCES) {
            let Some(balance) = self.extra.get_mut(&p).and_then(|row| row.get_mut(slot)) else { return false };
            if amount < Fixed::ZERO || amount > *balance { return false; }
            *balance = *balance - amount;
            return true;
        }
        if self
                .stock_of(p)
                .get(res as usize)
                .is_none_or(|&s| s < amount)
        {
            return false;
        }
        let s = &mut self.slot(p)[res as usize];
        *s = *s - amount;
        true
    }

    /// An `Order::Mine`: the freighters among `ids` (own units for players)
    /// head for `node`. `false`: none could.
    pub(crate) fn order_mine(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        player: PlayerId,
        ids: &[EntityId],
        node: EntityId,
    ) -> Vec<EntityId> {
        let explicit = if node == EntityId::NONE {
            // A Mine order without a node forgets any remembered station ([`remembered`]).
            for id in ids {
                if units.get(*id).is_some_and(|u| !player.is_player() || u.owner == player) {
                    self.forget_station(*id);
                }
            }
            None
        } else {
            let Some(n) = units.get(node).filter(|n| n.kind == EntityKind::Resource
                && db.unit(n.def).is_none_or(EntityKind::mineable_def)) else {
                return Vec::new();
            };
            Some((node, n.def))
        };
        let mut ids: Vec<EntityId> = ids
            .iter()
            .copied()
            .filter(|&id| {
                units.get(id).is_some_and(|u| {
                    u.kind == EntityKind::Craft
                        && (!player.is_player() || u.owner == player)
                        && cfg_of(db, u.def).is_some()
                })
            })
            .collect();
        ids.sort();
        ids.dedup();
        ids.retain(|&id| {
            let Some(u) = units.get(id) else { return false };
            let Some(def) = db.unit(u.def) else { return false };
            let (node, res) = if let Some((node, node_def)) = explicit {
                // A node with nothing left for it still takes the order (the freighter goes and
                // waits there) when it gives a resource the freighter can carry.
                let Some(res) = self.preferred(db, def, node, node_def, None, |_| true)
                    .or_else(|| carriable_slot(db, def, node_def)) else {
                    return false;
                };
                (node, res)
            } else if node_choice::picks_in_step(db) {
                // The node and the dock are cleared; the freighter's mining step picks one once
                // its hold is empty (`node_choice`).
                let res = self.miners.get(id).map_or_else(|| script_world::default_slot(db, u.def), |m| m.res);
                (EntityId::NONE, res)
            } else {
                let Some((target, res)) = self.nearest_mining_node(db, units, def, u.pos, |n, _| {
                    !player.is_player() || db.unit(n.def).is_none_or(|d| !d.fleet_policy.ignore_interface)
                }) else {
                    return false;
                };
                (target.id, res)
            };
            let old = self.miners.get(id).copied();
            let cargo = old.map_or(Fixed::ZERO, |m| m.cargo);
            // Without a node, the Armada II family unloads first only where a station takes the
            // cargo, and Roots not at all (`node_choice`): otherwise the step picks a node at once.
            let picks_at_once = node == EntityId::NONE
                && node_choice::picks_in_step(db)
                && (FreighterRules::of(db.profile()).keeps_load_without_node
                    || !old.is_some_and(|m| {
                        let fallback = cfg_of(db, u.def).map_or(Fixed::ZERO, |cfg| cfg.unload);
                        // Its mining step asks again, with the closed stations.
                        self.has_drop_off(db, units, id, m.res, dock::DropOffs { fallback, closed: &[] })
                    }));
            let phase = if cargo > Fixed::ZERO && !picks_at_once {
                Phase::ToDock
            } else {
                Phase::ToNode
            };
            if old.is_some_and(|m| m.phase != phase) {
                self.announce.push(id);
            }
            self.docks.remove(id);
            self.miners.insert(
                id,
                Miner {
                    node,
                    res: if cargo > Fixed::ZERO { old.unwrap().res } else { res },
                    cargo,
                    unloaded: Fixed::ZERO,
                    phase,
                },
            );
            true
        });
        ids
    }

    /// A script's Mine order aimed at a live object that is no node, no transfer station and no
    /// ships-weapon target (Armada II family): the engine sets the Mine command and leaves the
    /// freighter's node and remembered station as they were; only a Mine without a target or a
    /// stop clears them (read from the executables, static). A freighter whose node is still
    /// there goes on with it untouched (its phase, load and berth stay: the engine changes only
    /// the command); an idle one heads for it again; one without a node mines on without one,
    /// keeping its station.
    pub(crate) fn order_mine_keeping(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        player: PlayerId,
        ids: &[EntityId],
    ) -> Vec<EntityId> {
        let mut takers = Vec::new();
        for &id in ids {
            let working = self.miners.get(id).filter(|m| m.phase != Phase::Idle && m.node != EntityId::NONE
                && units.get(m.node).is_some_and(|n| n.kind == EntityKind::Resource
                    && db.unit(n.def).is_none_or(EntityKind::mineable_def)));
            if working.is_some() && units.get(id).is_some_and(|u| !player.is_player() || u.owner == player) {
                takers.push(id);
                continue;
            }
            let node = self.miners.get(id).map_or(EntityId::NONE, |m| m.node);
            let station = self.remembered_of(id);
            let mut took = if node == EntityId::NONE { Vec::new() } else { self.order_mine(db, units, player, &[id], node) };
            if took.is_empty() {
                took = self.order_mine(db, units, player, &[id], EntityId::NONE);
            }
            if let Some(station) = station.filter(|_| !took.is_empty()) {
                self.remembered.insert(id, station);
            }
            takers.extend(took);
        }
        takers
    }

    /// The nearest node with something left that a freighter of `miner` can carry and that
    /// `eligible` lets through (with the slot), and the resource it would take there.
    fn nearest_mining_node<'a>(
        &self,
        db: &ContentDb,
        units: &'a Entities,
        miner: &sta_content::UnitDef,
        at: Vec3,
        eligible: impl Fn(&crate::world::Entity, usize) -> bool,
    ) -> Option<(&'a crate::world::Entity, u8)> {
        units.iter()
            .filter(|n| n.kind == EntityKind::Resource
                && !n.flags.contains(crate::view::UnitFlags::DYING)
                && db.unit(n.def).is_none_or(EntityKind::mineable_def))
            .filter_map(|n| self.preferred(db, miner, n.id, n.def, None, |slot| eligible(n, slot)).map(|r| (n, r)))
            .min_by_key(|(n, _)| (crate::group::dist_sq_xz(at, n.pos), n.id))
    }

    /// Send a newly built station's free freighter to its nearest usable node.
    /// This is an initial job only; subsequent player orders use `order_mine`.
    pub(crate) fn start_free_miner(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        station: EntityId,
        miner: EntityId,
    ) {
        let Some(s) = units.get(station) else { return };
        let Some(u) = units.get(miner).filter(|u| u.owner == s.owner) else { return };
        let Some(miner_def) = db.unit(u.def).filter(|d| d.mines()) else { return };
        let Some(def) = db.unit(s.def) else { return };
        let handles = def.station_mining.and_then(|m| m.can_handle)
            .unwrap_or([true, false, false, false]);
        let nearest = self.nearest_mining_node(db, units, miner_def, s.pos, |_, slot| {
            handles.get(slot).copied().unwrap_or(false)
        }).map(|(n, _)| n.id);
        if let Some(node) = nearest {
            self.order_mine(db, units, u.owner, &[miner], node);
        }
    }

    /// A move or stop suspends freight work while preserving any cargo.
    pub(crate) fn cancel(&mut self, db: Option<&ContentDb>, units: &Entities, player: PlayerId, ids: &[EntityId]) {
        self.cancel_with(db, units, player, ids, false);
    }

    /// A move, an attack or another order that is no stop and no Mine: work is suspended as by
    /// [`Self::cancel`], and in the Armada II family an empty freighter keeps its node as well.
    /// The engine keeps the node in a field of the freighter that only a Mine without a target,
    /// a Mine turned attack and a stop clear (read from the executables, static); a later Mine
    /// order on an object that is no node takes it up again ([`Self::order_mine_keeping`]), and
    /// a computer player's node count (`node_choice`) counts it as before.
    pub(crate) fn cancel_keeping_node(&mut self, db: Option<&ContentDb>, units: &Entities, player: PlayerId, ids: &[EntityId]) {
        self.cancel_with(db, units, player, ids, true);
    }

    /// Clears the node of the freighters `ids` (a Mine order turned attack, `ships`); an empty
    /// record that holds nothing else goes at its next step.
    pub(crate) fn drop_nodes(&mut self, ids: &[EntityId]) {
        for &id in ids {
            if let Some(m) = self.miners.get_mut(id) {
                m.node = EntityId::NONE;
            }
        }
    }

    fn cancel_with(&mut self, db: Option<&ContentDb>, units: &Entities, player: PlayerId, ids: &[EntityId], keep_node: bool) {
        for &id in ids {
            let Some(def) = units.get(id).filter(|u| !player.is_player() || u.owner == player).map(|u| u.def) else {
                continue;
            };
            self.suspend_trade(id);
            self.ship_attacks.remove(&id);
            if let Some(mut m) = self.miners.get(id).copied() {
                self.announce.push(id);
                self.docks.remove(id);
                let live_beam = self.has_live_beam(id);
                if m.cargo > Fixed::ZERO || live_beam || (keep_node && db.is_some_and(|db| keeps_node(db, units, &m))) {
                    m.phase = Phase::Idle;
                    m.unloaded = Fixed::ZERO;
                    self.miners.insert(id, m);
                } else {
                    self.end_empty(db, def, id, m.res);
                }
            }
        }
    }

    /// An empty freighter's work ends. The Armada II family keeps the resource it last carried:
    /// the engine holds it in a field of the freighter that no end of the work clears, set at
    /// creation to its class's first hold and changed only when it takes a node of another
    /// resource (read from the executables, static). STA64 keeps an idle record for it while it
    /// differs from that first hold; elsewhere the record goes.
    fn end_empty(&mut self, db: Option<&ContentDb>, def: ContentKey, id: EntityId, res: u8) {
        if db.is_some_and(|db| keeps_carried(db, def, res)) {
            self.miners.insert(id, Miner { node: EntityId::NONE, res, cargo: Fixed::ZERO, unloaded: Fixed::ZERO, phase: Phase::Idle });
        } else {
            self.miners.remove(id);
        }
    }

    /// For each free node that more than one freighter on its way (`ToNode`) is already close
    /// enough to work, the one that gets it, drawn from `rng` among them in ascending id.
    fn contested_arrivals(
        &self,
        units: &Entities,
        db: &ContentDb,
        ids: &[EntityId],
        working: &BTreeMap<EntityId, EntityId>,
        rng: &mut crate::Rng,
    ) -> BTreeMap<EntityId, EntityId> {
        let mut reach: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
        for &id in ids {
            let Some(m) = self.miners.get(id).filter(|m| m.phase == Phase::ToNode && !working.contains_key(&m.node)) else {
                continue;
            };
            let (Some(u), Some(n)) = (units.get(id), units.get(m.node)) else {
                continue;
            };
            if n.kind != EntityKind::Resource || !db.unit(n.def).is_none_or(EntityKind::mineable_def) {
                continue;
            }
            if dist(u.pos, n.pos) <= work_distance(db, u.def, n.def, m.res) {
                reach.entry(m.node).or_default().push(id);
            }
        }
        reach
            .into_iter()
            .filter(|(_, c)| c.len() > 1)
            .map(|(node, c)| (node, c[(rng.next_u64() % c.len() as u64) as usize]))
            .collect()
    }

    /// One tick of every freighter, ascending id. `attrs` gives a freighter's race where a script
    /// or a capture changed it (its race's `miningRateModifier`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step(
        &mut self,
        units: &mut Entities,
        db: &ContentDb,
        attrs: &crate::attrs::Attrs,
        tick: u64,
        confinement: &crate::boundary::state::Confinement,
        world: ChoiceWorld<'_>,
        rng: &mut crate::Rng,
        events: &mut Vec<SimEvent>,
    ) {
        let ids: Vec<EntityId> = self.miners.iter().map(|(id, _)| id).collect();
        self.tidy_beams(units, tick);
        // A derelict cannot advance its queue ticket. Release its claim before
        // computing occupancy so it cannot strand every later arrival. Retain
        // the cargo for salvage or recrewing. Engine damage alone is temporary.
        for &id in &ids {
            if world.subsystems.get(id).is_some_and(|row| row.derelict)
                && self.miners.get(id).is_some_and(|m| m.phase != Phase::Idle)
            {
                self.cancel(Some(db), units, PlayerId::SCRIPT, &[id]);
            }
        }
        // The Armada II family's own node choice (`node_choice`): what it reads that this step
        // does not change.
        let (freighter, mining) = (FreighterRules::of(db.profile()), MiningYield::of(db.profile()));
        let mut pick = (freighter.work == FreighterWork::RunByFreighter).then(|| node_choice::PickCtx::new(world));
        // An occupied berth stays reserved for this tick, even if its freighter
        // drains the last cargo before the next waiter is processed.
        let mut occupied = self.docked_stations(units);
        occupied.extend(self.trade_berths());
        // Orders that took a freighter off its work (a stop, a move, a new order) say so.
        for id in std::mem::take(&mut self.announce) {
            let (phase, node) = self.miners.get(id).map_or((Phase::Idle, id), |m| (m.phase, m.node));
            events.push(SimEvent::MinerPhase { id, phase: phase.announced(), node, dock: None });
        }
        // Mining is persisted, so it is the admission record across snapshots. Resolve old
        // snapshots with multiple miners on one node to the first incumbent deterministically.
        let mut working: BTreeMap<EntityId, EntityId> = BTreeMap::new();
        for &id in &ids {
            if let Some(m) = self.miners.get(id).filter(|m| m.phase == Phase::Mining) {
                working.entry(m.node).or_insert(id);
            }
        }
        // Freighters that reach a free node on the same tick: which of them works it is drawn
        // from the seeded stream, not left to entity order, which would always favour the seat
        // whose freighters were built first (#1645's soak: two mirrored seats, one always served
        // first). STA64's own rule; the original's tie order is not measured. One draw per
        // contested node, so an uncontested arrival changes nothing.
        let contested = self.contested_arrivals(units, db, &ids, &working, rng);
        // Keep claims for the whole tick, including when an incumbent fills its hold.
        // A later arrival can then never extract from the same node in this tick.
        for id in ids {
            let Some(mut m) = self.miners.get(id).copied() else {
                continue;
            };
            if world.paused.binary_search(&id).is_ok() {
                // Its own update stands still; the shots it fired before go on by themselves.
                self.mine_with_flying_shots(db, attrs, units, id, &mut m, tick);
                self.miners.insert(id, m);
                continue;
            }
            // The station does the unloading, in its own update; a freighter on its way out flies by itself.
            if m.phase == Phase::Unloading && self.docks.get(id).is_some_and(|t| t.motion != Some(DockMotion::Leaving) && world.paused.binary_search(&t.station).is_ok()) {
                continue;
            }
            let was = m.phase;
            let mut dock = None;
            let mut mined_this_tick = false;
            let Some((def, owner)) = units.get(id).map(|u| (u.def, u.owner)) else {
                self.miners.remove(id);
                self.docks.remove(id);
                continue;
            };
            let Some(cfg) = cfg_of(db, def) else {
                self.miners.remove(id);
                self.docks.remove(id);
                continue;
            };
            // The Armada II family runs its no-node step every tick on the way to a station too,
            // until the freighter joins the station's line (`remembered`): a station lost on the
            // way sends it to the nearest other one, or to a node when none is left.
            let heading_home = m.phase == Phase::ToDock
                && m.node == EntityId::NONE
                && self.docks.get(id).is_none_or(|t| t.joined.is_none());
            if let Some(ctx) = pick.as_mut()
                && (matches!(m.phase, Phase::ToNode | Phase::Mining) || heading_home)
                && (m.node == EntityId::NONE || !self.node_valid(db, units, ctx.orbited(db, units), m.node, m.res))
            {
                if m.node == EntityId::NONE && self.no_node_drop_off(db, units, id, &m, def, world.closed) {
                    // No node: the cargo is unloaded first, at the remembered station when it
                    // takes it (`remembered`).
                    m.phase = Phase::ToDock;
                } else {
                    let race = attrs.race(id).or_else(|| db.unit(def).map(|d| d.race.as_str())).unwrap_or("");
                    let picked = units.get(id).and_then(|u| self.choose_node(db, units, ctx, u, race, Some(m.res)));
                    if working.get(&m.node) == Some(&id) && picked.is_none_or(|(node, _)| node != m.node) {
                        working.remove(&m.node);
                    }
                    match picked {
                        Some((node, res)) if node == m.node && res == m.res => {}
                        Some((node, res)) => {
                            // Cargo aboard here: no station took it after a Mine order without a
                            // node (Roots does not look), or the node ran dry. Either way the
                            // freighter heads for the new node; it goes home only when full. The
                            // hold holds one resource: switching to the node's resource empties
                            // it, and the old cargo is lost (Armada II family, Roots alike; read
                            // from the executable, static).
                            if m.cargo > Fixed::ZERO && res != m.res {
                                m.cargo = Fixed::ZERO;
                                m.unloaded = Fixed::ZERO;
                            }
                            m.node = node;
                            m.res = res;
                            m.phase = Phase::ToNode;
                        }
                        None if m.cargo > Fixed::ZERO
                            && self.no_node_drop_off(db, units, id, &Miner { node: EntityId::NONE, ..m }, def, world.closed) =>
                        {
                            // Cargo aboard and a station that takes it (the remembered one, else
                            // the nearest; Roots only as its no-node step allows): it unloads
                            // there first.
                            m.node = EntityId::NONE;
                            m.phase = Phase::ToDock;
                        }
                        None => {
                            // Its Mine order stays: it waits where it is with any load and looks
                            // again next update.
                            set_target(units, id, None);
                            self.docks.remove(id);
                            if node_choice::mines_again(db, def, owner, world.computer_seats) {
                                self.forget_station(id);
                            }
                            if m.node != EntityId::NONE || m.phase != Phase::ToNode {
                                events.push(SimEvent::MinerPhase { id, phase: crate::event::MinerPhase::Idle, node: m.node, dock: None });
                            }
                            m.node = EntityId::NONE;
                            m.unloaded = Fixed::ZERO;
                            m.phase = Phase::ToNode;
                            self.miners.insert(id, m);
                            ctx.moved(db, units, id, EntityId::NONE);
                            continue;
                        }
                    }
                }
            }
            let stock_full = usize::from(m.res) == sta_content::resources::DILITHIUM
                && self.a1_dilithium_cap(db, owner).is_some_and(|cap| self.stock_amount(owner, m.res) >= cap);
            let node_def = units.get(m.node).map_or(def, |n| n.def);
            let node_pos = units.get(m.node).filter(|n| n.kind == EntityKind::Resource
                && db.unit(n.def).is_none_or(EntityKind::mineable_def)).map(|n| n.pos);
            if matches!(m.phase, Phase::ToNode | Phase::Mining) && node_pos.is_none() {
                if m.cargo == Fixed::ZERO {
                    set_target(units, id, None);
                    self.end_empty(Some(db), def, id, m.res);
                    if let Some(ctx) = pick.as_mut() {
                        ctx.moved(db, units, id, EntityId::NONE);
                    }
                    events.push(SimEvent::MinerPhase { id, phase: crate::event::MinerPhase::Idle, node: m.node, dock: None });
                    continue;
                }
                m.phase = Phase::ToDock;
            }
            // A transition that lands in reach acts the same tick.
            for _ in 0..4 {
                let Some(pos) = units.get(id).map(|u| u.pos) else {
                    break;
                };
                match m.phase {
                    Phase::Idle => break,
                    Phase::ToNode => {
                        let np = node_pos.unwrap();
                        let work = work_distance(db, def, node_def, m.res);
                        if working.contains_key(&m.node) || contested.get(&m.node).is_some_and(|&c| c != id) {
                            let range = mining_range(db, def, m.res);
                            let gap = Fixed::from_int(MINER_WAIT_GAP);
                            let wait_range = range.map(|r| r + gap);
                            let near = wait_range.map_or(work, |r| work.max(r) + gap);
                            // On its way to the node it flies at the node itself, on the circle at a point beside it.
                            let waits = units.get(id).and_then(|ship| ship.target)
                                .is_some_and(|to| (to.x, to.z) != (np.x, np.z) && dist(to, np) <= near);
                            if dist(pos, np) <= if waits { near * WAIT_LEAVE } else { near } {
                                let target = wait_range.and_then(|r| orbit_point(db, id, def, pos, node_def, np, r));
                                // Something solid over that point ends the flight beside it, where the others on the circle
                                // would always be nearer to the node than this one: it waits where it can start to
                                // work (STA64's own rule; ships of the original slide over stations).
                                if !target.is_some_and(|p| crate::avoid::solid_covers(db, world.solids, def, p, m.node)) {
                                    set_target(units, id, target);
                                } else if dist(pos, np) > work {
                                    steer(units, id, np);
                                } else {
                                    set_target(units, id, None);
                                }
                            } else {
                                steer(units, id, np);
                            }
                            break;
                        }
                        if dist(pos, np) <= work {
                            working.insert(m.node, id);
                            set_target(units, id, None);
                            m.phase = Phase::Mining;
                        } else {
                            steer(units, id, np);
                            break;
                        }
                    }
                    Phase::Mining => {
                        if working.get(&m.node) != Some(&id) {
                            m.phase = Phase::ToNode;
                            continue;
                        }
                        // An empty hold takes the resource the node offers it now.
                        if m.cargo == Fixed::ZERO
                            && let Some(miner) = db.unit(def)
                            && let Some(r) = self.preferred(db, miner, m.node, node_def, Some(m.res), |_| true)
                        {
                            m.res = r;
                        }
                        let capacity = capacity_for(db, def, m.res, cfg.capacity);
                        let left = self.left_of(db, m.node, node_def, m.res);
                        // A hold of zero for this resource is no full hold: the freighter waits. A
                        // load at or above the hold is (a script may write the load or its resource).
                        if full(capacity, m.cargo) || (left == Fixed::ZERO && m.cargo > Fixed::ZERO)
                        {
                            m.phase = Phase::ToDock;
                            break;
                        }
                        // Round the resource, for as long as the beam works.
                        if let (Some(range), Some(np)) = (mining_range(db, def, m.res), node_pos) {
                            set_target(units, id, orbit_point(db, id, def, pos, node_def, np, range));
                        }
                        // CON-51, #1786: the node's trickle floor, infinity and depletion.
                        let infinite = self.is_infinite(db, m.node, node_def);
                        let race = attrs.race(id).or_else(|| db.unit(def).map(|d| d.race.as_str())).unwrap_or("");
                        let mut rate = mining_rate(mining, db, &cfg, node_def, db.rules().race_mining_rate_modifier(race), self.difficulty_factor(owner));
                        // With a mining beam its shots decide (`beam_window`).
                        if let Some(beam) = self.beam_yield(db, def, id, m.res, rate, tick) {
                            rate = beam;
                        }
                        mined_this_tick = true;
                        let room = (capacity - m.cargo).max(Fixed::ZERO);
                        let (take, rest) = mine_step(node_trickle(db, node_def, infinite), infinite, left, rate, room);
                        self.credit_or_load(db, owner, def, &mut m, take);
                        if let Some(rest) = rest {
                            self.set_left(db, m.node, node_def, m.res, rest);
                        }
                        if full(capacity, m.cargo) {
                            m.phase = Phase::ToDock;
                        }
                        break;
                    }
                    Phase::ToDock => {
                        if stock_full {
                            self.docks.remove(id);
                            set_target(units, id, None);
                            break;
                        }
                        let dying_ok = freighter.keeps_load_without_node && m.node == EntityId::NONE;
                        let Some(mut ticket) = self.destination(db, units, id, m.res, dock::DropOffs { fallback: cfg.unload, closed: world.closed }, dying_ok) else {
                            // Retain a beamless freighter's last leg. A beam miner
                            // clears its old orbit point when there is no receiver.
                            if mining_range(db, def, m.res).is_some() {
                                set_target(units, id, None);
                            }
                            break;
                        };
                        let station = units.get(ticket.station).expect("selected transfer station");
                        let at = station.pos;
                        let berth = dock::Berth::of(db, station);
                        let arrive = dock::arrival(db, def, berth.authored);
                        let ahead = self.queue_ahead(id, ticket)
                            .chain(self.trade_queue_ahead(id, ticket))
                            .filter_map(|other| units.get(other))
                            .map(|other| dock::span(db, other.def, berth.authored))
                            .fold(Fixed::ZERO, |sum, width| sum + width);
                        let can_dock = ahead == Fixed::ZERO && !occupied.contains(&ticket.station);
                        let corridor = berth.corridor(db, def, station);
                        let target = if can_dock {
                            corridor.as_ref().map_or(berth.pos, |frame| frame.entry)
                        } else {
                            let back = ahead + dock::span(db, def, berth.authored);
                            corridor.as_ref().map_or_else(|| berth.waiting_point(back), |frame| frame.behind(back).entry)
                        };
                        let target = db.unit(def).filter(|_| corridor.is_some())
                            .map_or(target, |craft| crate::regions::entry_beside(crate::avoid::fields(world.solids), target, craft));
                        let target = units.get(id).and_then(|ship| confinement.active_volume(ship))
                            .map_or(target, |volume| volume.check(target, true).position);
                        // Circle the moon until the destination is on the outer side
                        // (executable, static). Guided ships steer to the entry or queue
                        // slot, which can be inside the orbit even with a distant station.
                        // Testing the centre instead can alternate orbit and approach
                        // every few ticks. Leave ordinary centre-based steering intact.
                        let peel = if corridor.is_some() { target } else { at };
                        if ticket.joined.is_none()
                            && let (Some(range), Some(np)) = (mining_range(db, def, m.res), node_pos)
                            && db.unit(node_def).is_none_or(|d| d.class.0 != "latinum")
                            && dist(pos, np) <= range * ORBIT_BAND
                            && dist(peel, np) > range * ORBIT_BAND
                            && !outward(np, pos, peel)
                            && !circle_blocked(db, |p| crate::avoid::solid_covers(db, world.solids, def, p, m.node), def, np, range, pos, peel)
                            && let Some(p) = orbit_point(db, id, def, pos, node_def, np, range)
                        {
                            set_target(units, id, Some(p));
                            break;
                        }
                        // A place in the line or a guided entry under another station: touching that station
                        // is having arrived. The guided last leg passes stations.
                        let covered = || (corridor.is_some() || !can_dock)
                            && units.get(id).is_some_and(|ship| crate::avoid::stopped_at_station_over(db, units, ship, target, ticket.station, arrive));
                        if ticket.motion.is_none() && dist(pos, target) > arrive && !covered() {
                            steer(units, id, target);
                            break;
                        }
                        if ticket.joined.is_none() {
                            ticket.joined = Some(tick);
                            self.docks.insert(id, ticket);
                        }
                        if !can_dock {
                            if let Some(ship) = units.get_mut(id) {
                                ship.target = None;
                                ship.speed = Fixed::ZERO;
                            }
                            break;
                        }
                        if let Some(frame) = corridor {
                            let ship = units.get_mut(id).expect("approaching freighter");
                            ship.target = None;
                            ship.omega = Fixed::ZERO;
                            if !ship.mobile() { break; }
                            let (start, heading, t) = match ticket.motion {
                                Some(DockMotion::Aligning { start, heading, t }) => (start, heading, t),
                                _ => (ship.pos, ship.heading, Fixed::ZERO),
                            };
                            let t = frame.approach(ship, start, heading, t);
                            if t < Fixed::ONE {
                                ticket.motion = Some(DockMotion::Aligning { start, heading, t });
                                self.docks.insert(id, ticket);
                                break;
                            }
                            ticket.motion = Some(DockMotion::Docked);
                            self.docks.insert(id, ticket);
                        }
                        occupied.insert(ticket.station);
                        dock = Some(berth.pos);
                        m.phase = Phase::Unloading;
                        // A computer player's freighter drops its node as it docks and picks
                        // again from here once empty (`node_choice`).
                        if pick.is_some() && world.computer_seats.contains(&owner) {
                            m.node = EntityId::NONE;
                        }
                    }
                    Phase::Unloading => {
                        // An empty hold keeps its collision exemption and reserves the
                        // berth until the craft clears the output plane.
                        let leaving = self.docks.get(id).is_some_and(|t| t.motion == Some(DockMotion::Leaving));
                        if leaving && let Some(station) = self.docks.get(id).and_then(|t| units.get(t.station))
                            && let Some(frame) = dock::Berth::of(db, station).corridor(db, def, station)
                            && let Some(ship) = units.get_mut(id)
                            && (!ship.mobile() || !frame.depart(ship)
                                && !crate::regions::hold_up(crate::avoid::fields(world.solids), ship.pos, db.unit(def).map_or(Fixed::ZERO, crate::avoid::body)))
                        {
                            break;
                        }
                        // Armada I releases the berth at capacity and leaves the remaining cargo aboard.
                        if stock_full && !leaving {
                            self.docks.remove(id);
                            if m.unloaded > Fixed::ZERO {
                                events.push(SimEvent::Delivered { player: owner, resource: m.res, amount: m.unloaded });
                                m.unloaded = Fixed::ZERO;
                            }
                            m.phase = Phase::ToDock;
                            set_target(units, id, None);
                            break;
                        }
                        if !leaving {
                            let transfer = self.docks.get(id).and_then(|ticket| units.get(ticket.station))
                                .filter(|station| world.subsystems.get(station.id).is_none_or(|row| !row.derelict))
                                .and_then(|station| {
                                    let rate = dock::rate(db, station, units.get(id)?, m.res, cfg.unload)?;
                                    Some((rate, dock::Berth::of(db, station), station.def))
                                });
                            let Some((rate, berth, station_def)) = transfer else {
                                self.docks.remove(id);
                                m.unloaded = Fixed::ZERO;
                                m.phase = Phase::ToDock;
                                continue;
                            };
                            if let Some(ship) = units.get_mut(id) {
                                ship.target = None;
                                if berth.authored {
                                    ship.pos = berth.pos;
                                    ship.heading = berth.heading;
                                    ship.speed = Fixed::ZERO;
                                    ship.omega = Fixed::ZERO;
                                }
                            }
                            let give = rate.min(m.cargo);
                            m.cargo = m.cargo - give;
                            m.unloaded = m.unloaded + give;
                            let (slot, banked) = Self::banked(db, station_def, m.res, give);
                            self.credit_stock(Some(db), owner, slot, banked);
                            if m.cargo == Fixed::ZERO {
                                events.push(SimEvent::Delivered {
                                    player: owner,
                                    resource: m.res,
                                    amount: m.unloaded,
                                });
                                m.unloaded = Fixed::ZERO;
                                if let Some(ticket) = self.docks.get_mut(id)
                                    && ticket.motion == Some(DockMotion::Docked)
                                {
                                    ticket.motion = Some(DockMotion::Leaving);
                                    break;
                                }
                            }
                        }
                        if m.cargo == Fixed::ZERO {
                            self.docks.remove(id);
                            dock = None;
                            // Empty with no node, it forgets its station at its next step; a
                            // computer player's freighter dropped its node on arrival
                            // (`remembered`).
                            if m.node == EntityId::NONE || (pick.is_some() && world.computer_seats.contains(&owner)) {
                                self.forget_station(id);
                            }
                            // The Armada II family keeps a node that is still worth mining, else
                            // picks one from the station (`node_choice`); with none it waits there
                            // and looks again every update.
                            if let Some(ctx) = pick.as_mut()
                                && (m.node == EntityId::NONE || !self.node_valid(db, units, ctx.orbited(db, units), m.node, m.res))
                            {
                                let race = attrs.race(id).or_else(|| db.unit(def).map(|d| d.race.as_str())).unwrap_or("");
                                match units.get(id).and_then(|u| self.choose_node(db, units, ctx, u, race, Some(m.res))) {
                                    Some((node, res)) => {
                                        m.node = node;
                                        m.res = res;
                                        m.phase = Phase::ToNode;
                                    }
                                    None => {
                                        if node_choice::mines_again(db, def, owner, world.computer_seats) {
                                            self.forget_station(id);
                                        }
                                        m.node = EntityId::NONE;
                                        m.phase = Phase::ToNode;
                                    }
                                }
                            } else if let Some(n) = units.get(m.node).filter(|n| n.kind == EntityKind::Resource
                                && db.unit(n.def).is_none_or(EntityKind::mineable_def)) {
                                // Nothing left for it there: it goes back and waits on a resource it can
                                // carry (or the node's own), never shuttling an empty hold.
                                m.res = db.unit(def).and_then(|miner| self.preferred(db, miner, n.id, n.def, None, |_| true)
                                    .or_else(|| carriable_slot(db, miner, n.def)))
                                    .unwrap_or_else(|| node_resource(db, n.def));
                                m.phase = Phase::ToNode;
                            } else {
                                m.phase = Phase::Idle;
                            }
                        }
                        break;
                    }
                }
            }
            // A shot in flight keeps mining after the freighter stops working the node (stop, move, or dock).
            if !mined_this_tick {
                self.mine_with_flying_shots(db, attrs, units, id, &mut m, tick);
            }
            if m.phase != was || dock.is_some() {
                // One that found no node after unloading waits.
                let waits = m.phase == Phase::ToNode && m.node == EntityId::NONE;
                let phase = if waits { crate::event::MinerPhase::Idle } else { m.phase.announced() };
                events.push(SimEvent::MinerPhase { id, phase, node: m.node, dock });
            }
            // An empty idle record goes, unless it holds the resource a script wrote (it has no
            // node), has a live mining beam finishing its `lifeSpan`, or, in the Armada II family,
            // holds the resource the freighter last carried ([`Economy::end_empty`]).
            // An empty idle record in that family also keeps its node while the node lives
            // ([`Economy::cancel_keeping_node`]).
            let empty_idle = m.phase == Phase::Idle && m.cargo == Fixed::ZERO;
            let live_beam = self.has_live_beam(id);
            let keeps_node = empty_idle && (live_beam || keeps_node(db, units, &m));
            let carried = keeps_carried(db, def, m.res);
            if empty_idle && carried && !keeps_node {
                m.node = EntityId::NONE;
            }
            let written = m.node == EntityId::NONE && m.res != script_world::default_slot(db, def);
            let kept = !(empty_idle && !keeps_node && !carried && !written);
            if kept {
                self.miners.insert(id, m);
            } else {
                self.miners.remove(id);
            }
            if let Some(ctx) = pick.as_mut() {
                ctx.moved(db, units, id, if kept { m.node } else { EntityId::NONE });
            }
        }
        // Rows of nodes that are gone go with them (the seen rows go in `record_seen`).
        let gone: Vec<EntityId> = self
            .nodes
            .iter()
            .map(|(id, _)| id)
            .filter(|&id| !units.contains(id))
            .collect();
        for id in gone {
            self.nodes.remove(id);
        }
        self.pools.retain(|(id, _), _| units.contains(*id));
        self.infinite.retain(|id, _| units.contains(*id));
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.u64(self.stock.len() as u64);
        for (p, s) in &self.stock {
            h.u64(p.0 as u64);
            for &f in s {
                h.fixed(f);
            }
        }
        if !self.extra.is_empty() {
            h.u64(0x58524553);
            h.u64(u64::from(self.extra_free));
            h.u64(self.extra.len() as u64);
            for (player, row) in &self.extra {
                h.u64(u64::from(player.0));
                for amount in row { h.fixed(*amount); }
            }
        }
        h.u64(self.nodes.len() as u64);
        for (id, left) in self.nodes.iter() {
            h.u64(id.0 as u64);
            h.fixed(*left);
        }
        if !self.pools.is_empty() {
            h.u64(0x6e6f_6465_706f_6f6c);
            h.u64(self.pools.len() as u64);
            for (&(id, res), &left) in &self.pools {
                h.u64(u64::from(id.0));
                h.u64(u64::from(res));
                h.fixed(left);
            }
        }
        if !self.seen.is_empty() {
            h.u64(0x6e6f_6465_7365_656e);
            h.u64(self.seen.len() as u64);
            for (&id, &bits) in &self.seen {
                h.u64(u64::from(id.0));
                h.u64(bits);
            }
        }
        if !self.infinite.is_empty() {
            h.u64(0x6e6f_6465_696e_6669);
            h.u64(self.infinite.len() as u64);
            for (&id, &on) in &self.infinite {
                h.u64(u64::from(id.0));
                h.u64(u64::from(on));
            }
        }
        h.u64(self.miners.len() as u64);
        for (id, m) in self.miners.iter() {
            h.u64(id.0 as u64);
            h.u64(m.node.0 as u64);
            h.u64(m.res as u64);
            h.fixed(m.cargo);
            h.fixed(m.unloaded);
            h.u64(m.phase.code() as u64);
        }
        if !self.docks.is_empty() {
            h.u64(self.docks.len() as u64);
            for (id, ticket) in self.docks.iter() {
                h.u64(u64::from(id.0));
                h.u64(u64::from(ticket.station.0));
                h.u64(ticket.joined.map_or(0, |tick| tick.saturating_add(1)));
                match ticket.motion {
                    Some(DockMotion::Aligning { start, heading, t }) => {
                        h.str("freight-in");
                        for value in [start.x, start.y, start.z, heading.0, heading.1, t] { h.fixed(value); }
                    }
                    Some(DockMotion::Docked) => h.str("freight-docked"),
                    Some(DockMotion::Leaving) => h.str("freight-out"),
                    Some(DockMotion::Launching { .. }) => unreachable!("production motion in mining ticket"),
                    None => {}
                }
            }
        }
        self.hash_remembered(h);
        self.hash_beams(h);
        self.hash_mining_difficulty(h);
        crate::ai_handicap::hash(&self.ai_cost, "ai-cost", h);
        if let Some(bits) = self.unit_cost {
            h.str("unit-cost");
            h.u64(u64::from(bits));
        }
        self.hash_ship_attacks(h);
        self.hash_plans(h);
        self.hash_personnel(h);
        self.hash_adjust(h);
        self.hash_trade(h);
        if !self.a1_dilithium_caps.is_empty() {
            h.u64(0x6131_6469_6c63_6170);
            h.u64(self.a1_dilithium_caps.len() as u64);
            for &(player, max) in &self.a1_dilithium_caps {
                h.u64(u64::from(player.0));
                h.fixed(max);
            }
        }
    }

    /// The state in plain form, for the snapshot.
    pub(crate) fn to_rec(&self) -> EconomyRec {
        let Economy {
            stock,
            nodes,
            miners,
            // Records of their own.
            extra: _,
            extra_free: _,
            personnel: _,
            adjust: _,
            pools: _,
            seen: _,
            infinite: _,
            docks: _,
            remembered: _,
            ship_attacks: _,
            plans: _,
            traders: _,
            hauled: _,
            trade_exits: _,
            latinum_traded: _,
            other_traded: _,
            crew_traded: _,
            trade_display_to: _,
            a1_dilithium_caps: _,
            beams: _,
            mining_difficulty: _,
            ai_cost: _,
            unit_cost: _,
            // `Sim::refresh_seat_rules` works it out from the races.
            seat: _,
            announce: _, // `snapshot::NextTickRec`
        } = self;
        EconomyRec {
            stock: stock
                .iter()
                .map(|(p, s)| (p.0, s.map(Fixed::to_bits)))
                .collect(),
            nodes: nodes
                .iter()
                .map(|(id, f)| (id.0, f.to_bits()))
                .collect(),
            miners: miners
                .iter()
                .map(|(id, &Miner { node, res, cargo, unloaded, phase })| {
                    (id.0, node.0, res, cargo.to_bits(), unloaded.to_bits(), phase.code())
                })
                .collect(),
        }
    }

    pub(crate) fn from_rec(r: &EconomyRec) -> Economy {
        let mut stock: Vec<_> = r.stock.iter().map(|&(p, s)| (PlayerId(p), s.map(Fixed::from_bits))).collect();
        stock.sort_by_key(|s| s.0);
        let mut e = Economy { stock, ..Economy::default() };
        for &(id, f) in &r.nodes {
            e.nodes.insert(EntityId(id), Fixed::from_bits(f));
        }
        for &(id, node, res, cargo, unloaded, phase) in &r.miners {
            e.miners.insert(
                EntityId(id),
                Miner {
                    node: EntityId(node),
                    res,
                    cargo: Fixed::from_bits(cargo),
                    unloaded: Fixed::from_bits(unloaded),
                    phase: Phase::from_code(phase),
                },
            );
        }
        e
    }
}

fn set_target(units: &mut Entities, id: EntityId, to: Option<Vec3>) {
    if let Some(u) = units.get_mut(id) {
        u.target = to;
    }
}

/// Head for `to`.
fn steer(units: &mut Entities, id: EntityId, to: Vec3) {
    set_target(units, id, Some(to));
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod orbit_tests;
#[cfg(test)]
mod node_tests;
#[cfg(test)]
mod node_choice_tests;
#[cfg(test)]
mod income_tests;
#[cfg(test)]
mod beam_window_tests;
#[cfg(test)]
mod mining_rate_tests;
#[cfg(test)]
mod freight_rules_tests;
#[cfg(test)]
mod script_world_tests;
#[cfg(test)]
mod remembered_tests;
#[cfg(test)]
mod mine_order_tests;
#[cfg(test)]
mod store_tests;
