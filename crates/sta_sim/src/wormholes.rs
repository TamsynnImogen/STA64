//! Wormhole gates (`classLabel = "wormhole_obj"`): a craft sent onto a gate comes out of its
//! partner.
//!
//! Rules (read from the Armada I and Armada II executables, static; not measured on the
//! original):
//! - **Profiles.** The Armada I compatibility flag selects Armada I rules. The Armada II
//!   family (stock Armada II and every Fleet Operations engine) uses authored map partners and
//!   the animated queues of [`transit`]: the Fleet Operations engines keep the stock gate, queue
//!   and spline code byte for byte (read from the executables, static). Only temporary transwarp
//!   endpoints use STA64's ring exits.
//! - **Partners (Armada II family).** A gate uses the partner pointer saved in
//!   the map. With no pointers, exactly two labelled map gates pair in file
//!   order. A gate with an explicit null or destroyed partner cannot transport
//!   craft. A gate a script adds joins no pair; a quantum singularity's is its own partner
//!   ([`Sim::open_singularity`]).
//! - **Partners (Armada I).** Each gate names the gate a craft entering it comes out of, kept in
//!   [`links::WormholeLinks`] (#1480): a new gate pairs with the one left waiting (creation
//!   order), a map file's partners are written over that, one way, and a script's
//!   `LinkWormHoles(a, b)` makes `a` and `b` name each other while gates that named either keep
//!   naming it. A gate that names none sends a craft out of itself. Read from the executable,
//!   static, and measured on the original (pairing, links, one-way travel, removal, a gate with
//!   no partner).
//! - **Who goes through.** A craft flying its last leg onto the gate (its target within
//!   [`ON_GATE`] of the centre and no further legs queued: a move ordered onto the gate
//!   entity) enters it; craft passing by, or on an earlier leg of a longer course, do not.
//!   Any team, any craft. Asked before routing and avoidance replace the target with a detour.
//! - **A gate beyond the map's edge.** A craft's goal is kept inside the map, so an order onto a gate
//!   beside or beyond the edge ends up at the edge. That goal still stands for the gate where the gate
//!   takes this craft in from there ([`Sim::flies_into`]); for any other craft it is an ordinary point.
//!   STA64's own rule.
//! - **Escorts.** A follower (the guard order) whose leader goes into a gate takes the same gate, whatever
//!   the travel switch, and guards on from the far side ([`Sim::follow_into_wormholes`]). Armada I: read
//!   from the executable, static, and measured (#1481). Armada II family (read from the executables,
//!   static): the guard asks the gate's entry check first, and its order ends when that refuses it. A
//!   guard that is through before its ward waits there; the original remembers the gate it followed into
//!   and does not take it again. STA64's own: a guard ordered while its ward is in the queue already
//!   goes in too (the original's waits until the ward is out), and one whose ward turned away turns back.
//!   A fighter of the Fleet Operations hooks goes in once its carrier is in a gate's queue, without the
//!   entry check (read from the hooks of 4 and Roots, static). The 3.x hook asks it, which comes to the
//!   same: the gate has let in the carrier, of the same team.
//! - **Chases and routes.** Armada I also sends a craft through (#1481; read from the executable, static,
//!   and measured): an attacker whose target is carried through a gate takes it after the target
//!   when its team's travel switch is on, the target is more than [`CHASE_FAR`] away and the way
//!   through the pair is shorter than the straight line; a plain move of such a team goes through
//!   a pair when that way is shorter. Each resumes its follow, attack or move on the far side.
//!   INTERIM: the original asks its path planner (cells, edge costs) for the shorter way; STA64
//!   compares the two distances with the pair's hop costing nothing.
//! - **Groups.** An order onto a gate makes no group: each craft flies to the gate itself, as in
//!   the originals, whose command to a target object goes to every selected craft on its own (read
//!   from the executables, static; ADR 0011 G1). Only a command to a point goes through their
//!   formation code. A gate closed to their owner is an ordinary point. When the gate is lost on
//!   the way they get an ordinary move to its place (STA64's own rule).
//! - **Roots entry check.** Roots refuses every automatic way through a gate (a plain move routed
//!   through a pair, a guard after its ward; in the original also the gate cursor) to a
//!   craft whose class `percentNebulaWarn` is exactly +0.0 ([`roots_refuses_gate_routes`]); a move
//!   ordered onto the gate still takes it in. Roots also drops the stock test that refuses
//!   derelicts, which STA64's routing never asked. Read from the executable, static.
//! - **Freight (Roots).** A freighter on its way to its node or station, and a trade ship on its way to or
//!   from a station, goes through a pair when that way is shorter, whatever its team's travel switch; the
//!   entry check above still applies ([`Sim::freight_through_gates`]). Read from the executable, static;
//!   not read for the other engines' teams whose switch is on.
//! - **Transport.** Stock gates fly ships through entry and exit splines using the gate's
//!   animation, speed and stretch keys. Armada II uses its own spline geometry, keeps paired
//!   gates open while their queues are occupied, and picks a clear exit near the craft's heading.
//!   Read from the executables, static.
//!
//! Generated transwarp endpoints carry an explicit temporary pair. Ordinary
//! map gates and gate goers are still derived from entities and courses.

use std::collections::{BTreeMap, BTreeSet};

use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::view::UnitFlags;

pub(crate) mod links;
pub(crate) mod transit;

use transit::{GateAnim, GateParams, GateState, Pending, Phase, Post, Spline, StuffedCraft, Transit};

/// A move whose last point is this close to a gate centre is a move into the gate.
const ON_GATE: i32 = 5;
/// How far from the centre a temporary transwarp end takes a craft in, beyond its
/// `tooCloseToTurn` (the gate's reach; STA64's own choice, not measured). Ordinary gates use the
/// animated queues.
const GATE_REACH: i32 = 75;
/// An Armada I attacker plans a way to its target only when the target is farther than this, and
/// has moved more than [`CHASE_MOVED`] since the last plan (read from the executable, static).
const CHASE_FAR: i32 = 600;
const CHASE_MOVED: i32 = 500;

/// The least step, in units, between craft set down at one gate (STA64's own choice, not
/// measured); a craft's step is twice its body radius, not less than this. Used by the ring
/// exits of temporary transwarp ends and by a blocked exit spline's end point.
const MIN_SPACING: i32 = 30;
/// The largest ring step (STA64's own choice, not measured), so a set-down stays close to the gate.
const MAX_RING_STEP: i32 = 60;
/// How many candidate exit spots are tried per craft: the ring spots 1 to this (STA64's own
/// choice, not measured). With none free and inside the map, a craft does not travel through a temporary
/// transwarp end, and comes out of an ordinary gate all the same ([`Sim::crowded_exit_spot`]).
const EXIT_SPOTS: i32 = 64;

const WORMHOLE_CLASS: &str = "wormhole_obj";

/// Roots refuses automatic routes through a gate to a craft whose class `percentNebulaWarn` is
/// exactly +0.0 (the engine copies the class value onto the craft and its entry check tests the
/// copy's bits; read from the executable, static). The flag is set for Roots content only.
fn roots_refuses_gate_routes(def: &sta_content::UnitDef) -> bool {
    def.stats.gate_routes_refused
}

/// Whether freighters and trade ships plan their legs through gates.
fn freight_uses_gates(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        Profile::Fo4 => true, // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false, // ? (with the travel switch on)
        Profile::Sta1Classic => false, // ?
        Profile::Native => false, // ours
    }
}

fn flat_distance(a: Vec3, b: Vec3) -> Fixed {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
}

/// The exit spots round `centre`, eight directions to a ring, the nearest ring first.
fn ring_spots(centre: Vec3, step: Fixed) -> impl Iterator<Item = Vec3> {
    // Unit vectors of eight directions, in thousandths.
    const DIRS: [(i32, i32); 8] = [(1000, 0), (707, 707), (0, 1000), (-707, 707), (-1000, 0), (-707, -707), (0, -1000), (707, -707)];
    (0..EXIT_SPOTS).map(move |k| {
        let (ring, dir) = (Fixed::from_int(k / 8 + 1), DIRS[(k % 8) as usize]);
        Vec3 {
            x: centre.x + Fixed::from_int(dir.0) / Fixed::from_int(1000) * ring * step,
            y: centre.y,
            z: centre.z + Fixed::from_int(dir.1) / Fixed::from_int(1000) * ring * step,
        }
    })
}

/// True when `dest` lies within `ON_GATE` of `gate`, a gate's centre.
fn on_gate(gate: Vec3, dest: Vec3) -> bool {
    flat_distance(gate, dest) <= Fixed::from_int(ON_GATE)
}

/// A gate with a partner: its centre and the only player it lets in (`SetWormholeTeam`; `None`: everyone).
pub(crate) struct PairedGate {
    id: EntityId,
    centre: Vec3,
    owner: Option<sta_core::PlayerId>,
}

/// Whether a craft of `player` with the goal `dest` goes into one of `gates`. On a gate shut to it a goal is a point in
/// space like any other.
pub(crate) fn enters_gate_at(gates: &[PairedGate], dest: Vec3, player: sta_core::PlayerId) -> bool {
    gates.iter().any(|g| on_gate(g.centre, dest) && g.owner.is_none_or(|owner| owner == player))
}

impl Sim {
    /// A new entity: an Armada I gate (`wormhole_obj`) joins the links, pairing in creation order.
    pub(crate) fn wormhole_made(&mut self, id: EntityId) {
        let Some(db) = self.content.as_deref().filter(|db| db.features().a1_compat) else { return };
        if self.units.get(id).and_then(|e| db.unit(e.def)).is_some_and(|d| d.class.0 == WORMHOLE_CLASS) {
            self.wormhole_links.made(id);
        }
    }

    /// The map's partners (`MapDef::wormhole_links`) over the creation-order pairing; `placed` is
    /// the entity each map object became.
    pub(crate) fn link_map_wormholes(&mut self, links: &[sta_content::WormholeLink], placed: &[Option<EntityId>]) {
        if links.is_empty() { return; }
        let Some(db) = self.content.as_deref() else { return };
        let family = db.profile().is_armada2();
        let units = &self.units;
        let at = |i: u32| placed.get(i as usize).copied().flatten().filter(|&id| {
            units.get(id).and_then(|u| db.unit(u.def)).is_some_and(|d| d.class.0 == WORMHOLE_CLASS)
        });
        if family {
            for id in links.iter().flat_map(|l| [Some(l.gate), l.partner]).flatten().filter_map(at) {
                self.wormhole_links.track(id);
            }
        }
        for l in links {
            let Some(gate) = at(l.gate) else { continue };
            let partner = match l.partner {
                Some(p) => match at(p) {
                    Some(p) => Some(p),
                    None => continue,
                },
                None => None,
            };
            self.wormhole_links.set_partner(gate, partner);
        }
    }

    /// `Edit::Wormhole`: scripted links also accept authored or spawned Armada II gates.
    pub(crate) fn edit_wormhole(&mut self, e: crate::command::WormholeEdit) -> bool {
        use crate::command::WormholeEdit;
        let a1 = self.content.as_deref().is_some_and(|db| db.features().a1_compat);
        match e {
            WormholeEdit::Link(a, b) if a1 => self.wormhole_links.link(a, b),
            WormholeEdit::Link(a, b) => self.relink_a2_wormholes(a, b),
            WormholeEdit::Team(gate, team) => {
                if !a1 {
                    if !self.is_live_a2_gate(gate) { return false; }
                    self.seed_a2_gate_links();
                    self.wormhole_links.track(gate);
                }
                let set = self.wormhole_links.set_owner(gate, team);
                // Those on their way to it whom it no longer lets in.
                if let Some(at) = self.units.get(gate).map(|g| g.pos) {
                    self.spread_at_lost_gate(at, &[]);
                }
                set
            }
            WormholeEdit::Travel(team, on) => {
                self.wormhole_links.set_travel(team, on);
                true
            }
            WormholeEdit::DeleteOnTransport(gate, on) => {
                if !self.is_live_a2_gate(gate) { return false; }
                self.wormhole_links.set_delete_on_transport(gate, on);
                true
            }
            WormholeEdit::ExpireOnClose(gate) => {
                if !self.is_live_a2_gate(gate) { return false; }
                self.wormhole_links.set_expire_on_close(gate);
                true
            }
            WormholeEdit::Stuff(gate, craft) => self.stuff_a2_wormhole(gate, craft),
        }
    }

    fn stuff_a2_wormhole(&mut self, gate: EntityId, craft: EntityId) -> bool {
        use crate::command::{Command, CommandKind, Order};
        if !self.is_live_a2_gate(gate) || self.wormhole_transit.in_transit(craft) { return false; }
        if !self.units.get(craft).is_some_and(|u| u.kind == crate::world::EntityKind::Craft && !u.flags.contains(UnitFlags::DYING)) {
            return false;
        }
        self.apply(&Command { player: sta_core::PlayerId::SCRIPT, seq: 0, kind: CommandKind::Order(Order::Stop { units: vec![craft] }) });
        self.stuff(gate, craft)
    }

    /// A quantum singularity's gate (read from the executable, static; the Armada II family): its own partner, open to
    /// craft of no team only, with `craft` inside it on its way out. It closes behind the craft and goes then if its
    /// class says so (`expireOnClose`), as every gate does.
    pub(crate) fn open_singularity(&mut self, gate: EntityId, craft: EntityId) {
        self.seed_a2_gate_links();
        self.wormhole_links.track(gate);
        self.wormhole_links.set_partner(gate, Some(gate));
        self.wormhole_links.set_owner(gate, Some(crate::world::NEUTRAL));
        self.stuff(gate, craft);
    }

    /// Takes `craft` off the map until `gate` is open and lets it out.
    fn stuff(&mut self, gate: EntityId, craft: EntityId) -> bool {
        let Some(ship) = self.units.get_mut(craft) else { return false };
        let origin = ship.pos;
        let off_map = Fixed::from_int(-10000);
        ship.pos = Vec3 { x: off_map, y: Fixed::ZERO, z: off_map };
        ship.target = None;
        ship.speed = Fixed::ZERO;
        ship.omega = Fixed::ZERO;
        self.wormhole_transit.stuffed.push(StuffedCraft { gate, craft, origin });
        true
    }

    pub(crate) fn is_a2_gate(&self, id: EntityId) -> bool {
        self.content.as_deref().is_some_and(|db| {
            db.profile().is_armada2() && !db.features().a1_compat
                && self.units.get(id).and_then(|unit| db.unit(unit.def)).is_some_and(|def| def.class.0 == WORMHOLE_CLASS)
        })
    }

    fn is_live_a2_gate(&self, id: EntityId) -> bool {
        self.is_a2_gate(id) && self.units.get(id).is_some_and(|u| !u.flags.contains(UnitFlags::DYING))
    }

    fn relink_a2_wormholes(&mut self, a: EntityId, b: EntityId) -> bool {
        if !self.is_live_a2_gate(a) || !self.is_live_a2_gate(b) { return false; }
        self.seed_a2_gate_links();
        self.wormhole_links.track(a);
        self.wormhole_links.track(b);
        let linked = self.wormhole_links.relink_a2(a, b);
        self.forget_emptied_queues(&[a, b]);
        linked
    }

    /// Which end of a pair lost its last craft says nothing about the next pair: drop the notes of the gates of a
    /// broken pair and of `relinked`. The pair's own notes go as it closes.
    fn forget_emptied_queues(&mut self, relinked: &[EntityId]) {
        if self.wormhole_transit.emptied.is_empty() {
            return;
        }
        let pairs = self.gate_pairs();
        self.wormhole_transit.emptied.retain(|gate, _| !relinked.contains(gate) && pairs.iter().any(|&(a, b)| a == *gate || b == *gate));
    }

    fn seed_a2_gate_links(&mut self) {
        if self.wormhole_links.gates().next().is_none() {
            // Keep the pair inferred from a legacy map before inserting explicit links.
            // Temporary transwarp gates keep their own lifecycle.
            let temporary: BTreeSet<_> = self.specials.a2.federation.gate_ends().collect();
            for (gate, partner) in self.gate_pairs().into_iter().filter(|(gate, partner)| {
                gate != partner && !temporary.contains(gate) && !temporary.contains(partner)
            }) {
                self.wormhole_links.track(gate);
                self.wormhole_links.track(partner);
                self.wormhole_links.set_partner(gate, Some(partner));
            }
        }
    }

    /// Live gates in id order, each with its partner, as `(gate, partner)`: Armada I gates by
    /// their links (an unpaired gate is its own partner). Armada II uses map
    /// links when present and the two-gate fallback otherwise.
    pub(crate) fn gate_pairs(&self) -> Vec<(EntityId, EntityId)> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        let a1 = db.features().a1_compat;
        let family = db.profile().is_armada2();
        if !a1 && !family {
            return Vec::new();
        }
        let temporary = &self.specials.a2.federation;
        let mut pairs: Vec<_> = temporary.gate_pairs(self.clock).collect();
        let live = |id: EntityId| self.units.get(id).is_some_and(|e| !e.flags.contains(UnitFlags::DYING));
        let with_delete_exits = |mut pairs: Vec<(EntityId, EntityId)>| {
            // An explicitly approached entrance can consume a craft even without a partner.
            for gate in self.wormhole_links.delete_gates().filter(|&gate| live(gate)) {
                if !pairs.iter().any(|&(from, _)| from == gate) { pairs.push((gate, gate)); }
            }
            pairs.sort_unstable();
            pairs
        };
        if a1 {
            // A gate with no live partner sends a craft out of itself (measured on the original).
            pairs.extend(self.wormhole_links.gates().filter(|&(gate, _)| live(gate)).map(|(gate, g)| (gate, g.partner.filter(|&p| live(p)).unwrap_or(gate))));
            pairs.sort_unstable();
            return pairs;
        }
        if self.wormhole_links.gates().next().is_some() {
            pairs.extend(self.wormhole_links.gates().filter_map(|(gate, row)| {
                let partner = row.partner?;
                (live(gate) && live(partner)).then_some((gate, partner))
            }));
            return with_delete_exits(pairs);
        }
        let gates: Vec<EntityId> = self
            .units
            .iter()
            .filter(|e| !e.flags.contains(UnitFlags::DYING) && db.unit(e.def).is_some_and(|d| d.class.0.eq_ignore_ascii_case(WORMHOLE_CLASS)))
            // The Armada II family pairs only the gates the map made, taken here as the labelled
            // entities: a script's gate has no label of its own unless its class sets one (see
            // docs/todo/odf-roots-ui-command-keys.md); a map gate with no label is not counted
            // (none of the stock, Roots and mod maps has one).
            .filter(|e| self.labels.get(e.id).is_some() && !temporary.gate_ends().any(|id| id == e.id))
            .map(|e| e.id)
            .collect();
        // Armada II family: exactly two map gates are a pair; any other number is not paired
        // until LUA-33 carries the partner pointers.
        if gates.len() != 2 {
            return with_delete_exits(pairs);
        }
        pairs.extend([(gates[0], gates[1]), (gates[1], gates[0])]);
        with_delete_exits(pairs)
    }

    /// True when `dest` lies within `ON_GATE` of any paired wormhole gate.
    pub(crate) fn is_gate_destination(&self, dest: Vec3) -> bool {
        self.paired_gates().iter().any(|g| on_gate(g.centre, dest))
    }

    /// The paired gates, for [`enters_gate_at`].
    pub(crate) fn paired_gates(&self) -> Vec<PairedGate> {
        let a1 = self.content.as_deref().is_some_and(|db| db.features().a1_compat);
        let gates = self.gate_pairs().into_iter();
        gates
            .filter_map(|(gate, _)| {
                // Armada I asks for no owner.
                let owner = self.wormhole_links.owner(gate).filter(|_| !a1);
                self.units.get(gate).map(|g| PairedGate { id: gate, centre: g.pos, owner })
            })
            .collect()
    }

    /// Where the goal of `u` ends up when it is sent to `gate`, a gate's centre: there, or at the edge of the
    /// map volume the craft is kept in (`constrain_targets`).
    fn gate_goal(&self, u: &crate::world::Entity, gate: Vec3) -> Vec3 {
        self.confinement.active_volume(u).map_or(gate, |volume| volume.check(gate, true).position)
    }

    /// How far from its centre the gate `g` takes `u` into its queue.
    fn entry_reach(&self, g: &crate::world::Entity, u: &crate::world::Entity, a2: bool) -> Fixed {
        let reach = if a2 { (self.class_radius(g.def) + self.class_radius(u.def)) * Fixed::from_int(2) } else { Fixed::from_int(transit::ENTRY_OUT) };
        u.stats.too_close_to_turn + reach
    }

    /// Whether `gate` can take `u` in from where its goal ends up ([`Self::gate_goal`]).
    fn gate_in_reach(&self, u: &crate::world::Entity, gate: EntityId) -> bool {
        self.units.get(gate).is_some_and(|g| {
            let off = flat_distance(self.gate_goal(u, g.pos), g.pos);
            off == Fixed::ZERO || off + crate::kinematics::arrive_distance() <= self.entry_reach(g, u, self.a2_gate_transit())
        })
    }

    /// Whether `goal`, a goal of `u`, stands for the gate `gate` at `centre` (module notes, "A gate beyond the
    /// map's edge").
    fn flies_into(&self, u: &crate::world::Entity, gate: EntityId, centre: Vec3, goal: Vec3) -> bool {
        on_gate(centre, goal) || on_gate(self.gate_goal(u, centre), goal) && self.gate_in_reach(u, gate)
    }

    /// Whether `u` with the goal `goal` is bound for one of `gates` that lets it in: as [`enters_gate_at`], for a goal
    /// the map's edge may have moved.
    pub(crate) fn bound_for_gate(&self, gates: &[PairedGate], u: &crate::world::Entity, goal: Vec3) -> bool {
        gates.iter().any(|g| g.owner.is_none_or(|owner| owner == u.owner) && self.flies_into(u, g.id, g.centre, goal))
    }

    /// Whether one of `gates` at `dest` can take `u` in from the map: a gate on it always, one beyond its edge only a
    /// craft it reaches at the edge.
    pub(crate) fn gate_takes_from_the_map(&self, gates: &[PairedGate], u: &crate::world::Entity, dest: Vec3) -> bool {
        gates.iter().any(|g| on_gate(g.centre, dest) && self.gate_in_reach(u, g.id))
    }

    /// Whether `gate` lets craft of `owner` in: in the Armada II family one that has a team
    /// (`SetWormholeTeam`) takes only that team's.
    pub(crate) fn gate_lets_in(&self, gate: EntityId, owner: sta_core::PlayerId) -> bool {
        self.content.as_deref().is_some_and(|db| db.features().a1_compat) || self.wormhole_links.owner_allows(gate, owner)
    }

    /// Craft flying their last leg onto a paired gate: `(craft, gate, partner)`. Asked before
    /// the tick's routing and movement, while the target is still the ordered one.
    pub(crate) fn wormhole_goers(&self, pairs: &[(EntityId, EntityId)]) -> Vec<(EntityId, EntityId, EntityId)> {
        if pairs.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for e in self.units.iter() {
            if e.kind != crate::world::EntityKind::Craft || e.flags.contains(UnitFlags::DYING) {
                continue;
            }
            if self.movement.course(e.id).is_some_and(|c| !c.waypoints.is_empty()) || self.wormhole_transit.in_transit(e.id) {
                continue;
            }
            // Its circles, or its place beside the ship it follows, may lead past a gate.
            if self.circled_carrier(e.id).is_some() || matches!(self.scripted.job(e.id), Some(crate::orders::Job::Follow { .. })) {
                continue;
            }
            let Some(goal) = e.target else { continue };
            for &(gate, partner) in pairs {
                if self.units.get(gate).is_some_and(|g| self.flies_into(e, gate, g.pos, goal))
                    && self.gate_lets_in(gate, e.owner)
                {
                    out.push((e.id, gate, partner));
                    break;
                }
            }
        }
        out
    }

    /// The Armada II family's gate transit (stock Armada II and every Fleet Operations engine:
    /// the gate, queue and spline routines are byte-identical; read from the executables, static).
    pub(crate) fn a2_gate_transit(&self) -> bool {
        self.content.as_deref().is_some_and(|db| db.profile().is_armada2() && !db.features().a1_compat)
    }

    /// Move craft along stock gate splines; temporary transwarp ends keep their ring exit.
    pub(crate) fn step_wormholes(&mut self, goers: &[(EntityId, EntityId, EntityId)], pairs: &[(EntityId, EntityId)]) {
        if self.content.as_deref().is_some_and(|db| db.features().a1_compat) {
            self.join_wormholes(goers, goers, false);
            self.step_transits(goers, pairs, false);
            self.step_gates();
            return;
        }
        if !self.a2_gate_transit() || (pairs.is_empty() && self.wormhole_transit.is_empty()) {
            return;
        }
        let special: BTreeSet<_> = self.wormhole_links.expiring_gates().chain(self.wormhole_transit.stuffed.iter().map(|row| row.gate)).collect();
        let temporary: BTreeSet<_> = self.specials.a2.federation.gate_ends().collect();
        let scripted: BTreeSet<_> = pairs.iter().filter(|(gate, partner)| special.contains(gate) || special.contains(partner))
            .flat_map(|&(gate, partner)| [gate, partner]).collect();
        let normal = |gate: EntityId| !temporary.contains(&gate) || scripted.contains(&gate);
        let (stock, transwarp): (Vec<_>, Vec<_>) = goers.iter().copied().partition(|&(_, gate, _)| normal(gate));
        self.join_wormholes(&stock, goers, true);
        self.step_stock_a2_gates(pairs.iter().copied().filter(|&(gate, _)| normal(gate)));
        self.step_transits(goers, pairs, true);
        self.step_stuffed_craft(pairs);
        self.step_ring_exits(&transwarp, goers);
    }

    /// `through`: the goers of the temporary gates; `goers`: all of the tick.
    fn step_ring_exits(&mut self, through: &[(EntityId, EntityId, EntityId)], goers: &[(EntityId, EntityId, EntityId)]) {
        let reach = Fixed::from_int(GATE_REACH);
        for &(id, gate, partner) in through {
            let (Some(g), Some(p)) = (self.units.get(gate), self.units.get(partner)) else { continue };
            let (gate_pos, exit) = (g.pos, p.pos);
            let Some(u) = self.units.get(id) else { continue };
            if u.flags.contains(UnitFlags::DYING) || flat_distance(u.pos, gate_pos) > u.stats.too_close_to_turn + reach {
                continue;
            }
            if self.wormhole_links.deletes_on_transport(gate) {
                self.despawn_removed(id);
                continue;
            }
            let Some(to) = self.free_exit_spot(id, exit, None) else { continue };
            if let Some(u) = self.units.get_mut(id) {
                u.pos = to;
                u.target = None;
                u.speed = Fixed::ZERO;
                u.omega = Fixed::ZERO;
            }
            self.movement.clear_waypoints(id);
            let post = self.wormhole_transit.pending.remove(&id).filter(|p| p.gate == gate).and_then(|p| p.post);
            self.note_ahead(id, gate, post, goers);
            if let Some(post) = post
                && let Some(owner) = self.units.get(id).map(|ship| ship.owner)
            {
                self.resume_wormhole_order(id, owner, post);
            }
        }
    }

    /// `id`, carrying `post`, went through `gate`: noted when it is an escort whose leader is still bound for that gate.
    fn note_ahead(&mut self, id: EntityId, gate: EntityId, post: Option<Post>, goers: &[(EntityId, EntityId, EntityId)]) {
        let leader = match post {
            Some(Post::Follow(ward)) => Some(ward),
            Some(_) => None,
            // A guard told again while in the queue has its order already.
            None => match self.scripted.job(id) {
                Some(crate::orders::Job::Guard { ward, .. }) => Some(*ward),
                _ => self.fleet_ops4.carrier_of(id),
            },
        };
        if leader.is_some_and(|leader| self.gate_ahead_of(self.current_ward(leader), goers) == Some(gate)) {
            self.wormhole_transit.ahead.insert(id, gate);
        }
    }

    /// The transit keys of `gate`'s definition.
    fn gate_params(&self, gate: EntityId) -> GateParams {
        GateParams::of(
            self.content.as_deref().and_then(|db| self.units.get(gate).and_then(|g| db.unit(g.def))),
        )
    }

    /// `gate`'s centre for a craft flying at `plane`: under the plane by the gate's depth, and by
    /// half the combat area's height for a gate that hangs below it (the craft plane is the
    /// area's middle).
    fn gate_centre(&self, gate: EntityId, plane: Fixed) -> Option<Vec3> {
        let g = self.units.get(gate)?;
        let params = self.gate_params(gate);
        let area = self.content.as_deref().map(|db| db.rules().a1_combat_area()).unwrap_or_default();
        let under = if params.below_area { (area.ceiling - area.floor) / Fixed::from_int(2) } else { Fixed::ZERO };
        Some(Vec3 { x: g.pos.x, y: plane - under - params.depth, z: g.pos.z })
    }

    /// Whether `id` turns in yaw only along a wormhole spline (`borgPhysics`).
    pub(super) fn stays_level(&self, id: EntityId) -> bool {
        self.units.get(id).and_then(|u| self.content.as_deref()?.unit(u.def)).is_some_and(|d| d.a1_borg.is_some())
    }

    /// Goers within their arrival tolerance of the entry point join its queue.
    /// A craft that stops flying toward its gate drops the carried order. `all`: every goer of the tick, also those
    /// of the temporary gates, which have no queue: a craft sent to one keeps what it carries until its ring exit.
    fn join_wormholes(&mut self, goers: &[(EntityId, EntityId, EntityId)], all: &[(EntityId, EntityId, EntityId)], a2: bool) {
        for &(id, gate, _) in goers {
            let Some(g) = self.units.get(gate) else { continue };
            let Some(u) = self.units.get(id) else { continue };
            let radii = self.class_radius(g.def) + self.class_radius(u.def);
            if u.flags.contains(UnitFlags::DYING) || (a2 && !u.mobile())
                || flat_distance(u.pos, g.pos) > self.entry_reach(g, u, a2)
            {
                continue;
            }
            let (from, heading, plane) = (u.pos, u.heading, u.pos.y);
            let centre = if a2 { g.pos } else { self.gate_centre(gate, plane).expect("live gate") };
            let post = self.wormhole_transit.pending.remove(&id).filter(|p| p.gate == gate).and_then(|p| p.post);
            let spline = if a2 { Spline::a2_entry(from, heading, centre, radii) } else { Spline::entry(from, heading, centre) };
            self.wormhole_transit.transits.insert(id, Transit { gate, phase: Phase::Entering, t: Fixed::ZERO, spline, centre, heading, plane, post });
            if let Some(u) = self.units.get_mut(id) {
                u.target = None;
                u.speed = Fixed::ZERO;
                u.omega = Fixed::ZERO;
            }
            self.movement.clear_waypoints(id);
            if a2 {
                self.approach_warp.remove(id);
            }
        }
        if self.wormhole_transit.pending.is_empty() { return; }
        let flying: Vec<(EntityId, EntityId)> = all.iter().map(|&(id, gate, _)| (id, gate)).collect();
        let mut lost = Vec::new();
        self.wormhole_transit.pending.retain(|&id, p| {
            let flies = flying.contains(&(id, p.gate));
            if !flies && a2 && let Some(post @ (Post::Follow(_) | Post::Go(_))) = p.post {
                lost.push((id, post));
            }
            flies
        });
        for (id, post) in lost {
            self.resume_escort(id, post);
        }
    }

    /// The guard or follower `id` does not go through the gate it was sent to: it guards or follows on from where it
    /// is, or stops when its ward is gone.
    fn resume_escort(&mut self, id: EntityId, post: Post) {
        self.wormhole_transit.pending.remove(&id);
        let Some(owner) = self.units.get(id).map(|u| u.owner) else { return };
        self.set_target(id, None);
        let post = match post {
            Post::Follow(ward) => Post::Follow(self.current_ward(ward)),
            other => other,
        };
        self.resume_wormhole_order(id, owner, post);
    }

    /// Guards and followers sent to a gate that leads nowhere any more or does not let them in go on from there (Armada II family). One the
    /// gate shuts out ends its order by the entry check when its ward still goes there.
    fn resume_escorts_of_lost_gates(&mut self) {
        if !self.a2_gate_transit() || self.wormhole_transit.pending.is_empty() {
            return;
        }
        let pairs = self.gate_pairs();
        let lost: Vec<(EntityId, Post)> = self.wormhole_transit.pending.iter().filter_map(|(&id, p)| {
            let post = p.post.filter(|post| matches!(post, Post::Follow(_) | Post::Go(_)))?;
            let open = pairs.iter().any(|pair| pair.0 == p.gate) && self.units.get(id).is_some_and(|u| self.gate_lets_in(p.gate, u.owner));
            (!open).then_some((id, post))
        }).collect();
        for (id, post) in lost {
            self.resume_escort(id, post);
        }
    }

    /// Advance every craft in a queue along its spline; transport at the end of the
    /// entry spline, the carried order resumed at the end of the exit spline.
    fn step_transits(&mut self, goers: &[(EntityId, EntityId, EntityId)], pairs: &[(EntityId, EntityId)], a2: bool) {
        if self.wormhole_transit.transits.is_empty() {
            return;
        }
        let partner_of = |gate: EntityId| pairs.iter().find(|p| p.0 == gate).map(|p| p.1);
        let ids: Vec<EntityId> = self.wormhole_transit.transits.keys().copied().collect();
        let mut carried = Vec::new();
        let mut released = Vec::new();
        let mut escorts = Vec::new();
        for id in ids {
            let Some(mut tr) = self.wormhole_transit.transits.get(&id).copied() else { continue };
            let Some(u) = self.units.get(id).filter(|u| !u.flags.contains(UnitFlags::DYING)) else {
                self.wormhole_transit.transits.remove(&id);
                continue;
            };
            let (pos, top) = (u.pos, u.stats.max_speed);
            // If its gate disappeared, release the ship and put it back at flight height.
            let partner = if tr.phase == Phase::Entering { partner_of(tr.gate) } else {
                self.units.get(tr.gate).filter(|g| !g.flags.contains(UnitFlags::DYING)).map(|g| g.id)
            };
            let Some(partner) = partner else {
                self.wormhole_transit.transits.remove(&id);
                if let Some(u) = self.units.get_mut(id) {
                    u.pos.y = tr.plane;
                }
                match tr.post {
                    Some(post @ (Post::Follow(_) | Post::Go(_))) if a2 => escorts.push((id, post)),
                    _ => released.push((id, tr.centre)),
                }
                continue;
            };
            let params = self.gate_params(tr.gate);
            let speed = top * params.speed_factor(transit::distance(pos, tr.centre));
            let along = transit::length(tr.spline.tangent(tr.t)).max(Fixed::ONE);
            let hz = Fixed::from_int(sta_core::TICK_HZ as i32);
            let progress = speed / hz / along;
            let progress = if a2 && progress == Fixed::ZERO { (Fixed::ONE / Fixed::from_int(5)) / hz } else { progress };
            tr.t = tr.t + progress;
            let mut done = None;
            let (to, facing) = if tr.t < Fixed::ONE {
                let tangent = tr.spline.tangent(tr.t);
                let facing = if tangent.x == Fixed::ZERO && tangent.z == Fixed::ZERO { None } else { Some(crate::world::unit_heading((tangent.x, tangent.z))) };
                (tr.spline.at(tr.t), facing)
            } else if tr.phase == Phase::Entering {
                if a2 && self.wormhole_links.deletes_on_transport(tr.gate) {
                    self.wormhole_transit.emptied.insert(tr.gate, self.tick);
                    self.despawn_removed(id);
                    continue;
                }
                // Transport: at the partner's centre in one tick, into its exit queue.
                let front = tr.spline.arrival_front(self.stays_level(id));
                let heading = if front.x == Fixed::ZERO && front.z == Fixed::ZERO { tr.heading } else { crate::world::unit_heading((front.x, front.z)) };
                let (centre, spline, heading) = if a2 {
                    let Some(exit) = self.stock_a2_exit(id, partner, tr.plane, heading) else { continue };
                    exit
                } else {
                    let Some(centre) = self.gate_centre(partner, tr.plane) else { continue };
                    carried.push((id, tr.gate, partner));
                    (centre, Spline::exit(centre, front, tr.plane), heading)
                };
                self.events.push(crate::SimEvent::WormholeTransported { craft: id, from: tr.gate, to: partner });
                if a2 {
                    self.note_ahead(id, tr.gate, tr.post, goers);
                }
                tr = Transit { gate: partner, phase: Phase::Exiting, t: Fixed::ZERO, spline, centre, heading, ..tr };
                (centre, None)
            } else {
                done = Some(tr.post);
                (tr.spline.p1, Some(tr.heading))
            };
            if done.is_some() {
                self.wormhole_transit.transits.remove(&id);
                if a2 {
                    self.wormhole_transit.emptied.insert(tr.gate, self.tick);
                }
            } else {
                self.wormhole_transit.transits.insert(id, tr);
            }
            let Some(u) = self.units.get_mut(id) else { continue };
            u.pos = to;
            if let Some(h) = facing {
                u.heading = h;
            }
            u.speed = Fixed::ZERO;
            u.omega = Fixed::ZERO;
            let (owner, idle) = (u.owner, u.target.is_none());
            if let Some(Some(post)) = done
                && idle
            {
                self.leave_exit_queue(id, owner, post);
            }
        }
        for (id, post) in escorts {
            self.resume_escort(id, post);
        }
        while let Some(&(_, at)) = released.first() {
            let (here, elsewhere): (Vec<_>, Vec<_>) = released.into_iter().partition(|r| flat_distance(r.1, at) == Fixed::ZERO);
            self.spread_at_lost_gate(at, &here.iter().map(|r| r.0).collect::<Vec<_>>());
            released = elsewhere;
        }
        for (craft, gate, partner) in carried {
            self.chase_through(craft, gate, partner);
        }
    }

    /// The gate at `at` is gone, leads nowhere any more or has a new team. The craft it let go (`released`, idle)
    /// and all others on their way to it have one and the same goal: per owner they are planned
    /// again as one ordinary move to that point, so that no two stop in one spot (STA64's own
    /// rule). One craft alone keeps what it has, and so do those the gate still lets in. A craft on a warp move
    /// stays on it.
    fn spread_at_lost_gate(&mut self, at: Vec3, released: &[EntityId]) {
        // First, for they go to no place at the gate.
        self.resume_escorts_of_lost_gates();
        let mut parties: BTreeMap<sta_core::PlayerId, (Vec3, Vec<EntityId>)> = BTreeMap::new();
        for u in self.units.iter() {
            let goal = match u.target {
                None if released.contains(&u.id) => Vec3 { y: u.pos.y, ..at },
                Some(goal)
                    if u.kind == crate::world::EntityKind::Craft
                        && !u.flags.contains(UnitFlags::DYING)
                        && (self.on_plain_move(u) || self.scripted.is_warp(u.id))
                        && (on_gate(at, goal) || on_gate(self.gate_goal(u, at), goal)) => goal,
                _ => continue,
            };
            parties.entry(u.owner).or_insert_with(|| (goal, Vec::new())).1.push(u.id);
        }
        let gates = self.paired_gates();
        for (owner, (to, ids)) in parties {
            let still_enters = enters_gate_at(&gates, to, owner) || self.units.get(ids[0]).is_some_and(|u| self.bound_for_gate(&gates, u, to));
            if ids.len() > 1 && !still_enters {
                self.replan_group(&ids, to);
            }
        }
    }

    /// What a craft that carried an order through does as it leaves the exit queue: it resumes
    /// that order (every engine). Roots sends a cargo ship back to its trade route instead (read
    /// from the executable, static); with no route set it stays idle.
    fn leave_exit_queue(&mut self, ship: EntityId, owner: sta_core::PlayerId, post: Post) {
        let roots_cargo = self.content.as_deref().is_some_and(|db| {
            db.profile() == sta_content::Profile::Fo4
                && self.units.get(ship).and_then(|u| db.unit(u.def)).is_some_and(|d| d.class.0 == "cargo_ship")
        });
        if roots_cargo {
            self.resume_trade_route(ship);
            return;
        }
        self.resume_wormhole_order(ship, owner, post);
    }

    fn resume_wormhole_order(&mut self, ship: EntityId, owner: sta_core::PlayerId, post: Post) {
        use crate::command::{Command, CommandKind, Order};
        let order = match post {
            Post::Follow(ward) => Order::Guard { units: vec![ship], ward },
            Post::Attack(target) => Order::Attack { units: vec![ship], target },
            Post::Move(to) => Order::move_to(vec![ship], to, false),
            Post::Go(target) => {
                self.follow_on(ship, target);
                return;
            }
        };
        self.apply_command(&Command { player: owner, seq: 0, kind: CommandKind::Order(order) });
    }

    /// Armada I: open a closed gate whose entry queue has a craft, close an open one when both
    /// ends' queues are empty (each with its partner), and move every opening or closing scale.
    fn step_gates(&mut self) {
        let pairs: Vec<(EntityId, EntityId)> = self.wormhole_links.gates().filter(|&(g, _)| self.units.contains(g)).map(|(g, l)| (g, l.partner.filter(|&p| self.units.contains(p)).unwrap_or(g))).collect();
        if pairs.is_empty() {
            return;
        }
        let queued = |gate: EntityId, phase: Option<Phase>| self.wormhole_transit.transits.values().any(|t| t.gate == gate && phase.is_none_or(|p| t.phase == p));
        let entering: Vec<bool> = pairs.iter().map(|&(g, _)| queued(g, Some(Phase::Entering))).collect();
        let busy = |gate: EntityId| queued(gate, None);
        let busy: Vec<(bool, bool)> = pairs.iter().map(|&(g, p)| (busy(g), busy(p))).collect();
        let params: Vec<GateParams> = pairs.iter().map(|&(g, _)| self.gate_params(g)).collect();
        for (&(g, _), p) in pairs.iter().zip(&params) {
            self.wormhole_transit.gates.entry(g).or_insert(GateAnim { state: GateState::Closed, scale: p.closed });
        }
        for (i, &(g, p)) in pairs.iter().enumerate() {
            let state = self.wormhole_transit.gates[&g].state;
            let next = match state {
                GateState::Closed if entering[i] => Some(GateState::Opening),
                GateState::Open if !busy[i].0 && !busy[i].1 => Some(GateState::Closing),
                _ => None,
            };
            let Some(next) = next else { continue };
            for end in [g, p] {
                if let Some(a) = self.wormhole_transit.gates.get_mut(&end) {
                    a.state = next;
                }
            }
            self.events.push(if next == GateState::Opening { crate::SimEvent::WormholeOpening { gate: g } } else { crate::SimEvent::WormholeClosing { gate: g } });
        }
        self.advance_gate_scales(pairs.iter().zip(&params).map(|(&(g, _), &p)| (g, p)));
    }

    /// For Armada II, an arriving craft can keep a destination open even when
    /// the destination's authored link points elsewhere or is empty.
    fn step_stock_a2_gates(&mut self, pairs: impl Iterator<Item = (EntityId, EntityId)>) {
        let occupied: BTreeSet<_> = self.wormhole_transit.transits.values().map(|t| t.gate)
            .chain(self.wormhole_transit.stuffed.iter().map(|row| row.gate)).collect();
        let mut open = occupied.clone();
        let mut gates: BTreeMap<_, _> = self.wormhole_transit.gates.keys()
            .filter(|&&gate| self.units.contains(gate))
            .map(|&gate| (gate, self.gate_params(gate))).collect();
        for row in &self.wormhole_transit.stuffed {
            gates.entry(row.gate).or_insert_with(|| self.gate_params(row.gate));
        }
        let mut partners = BTreeMap::new();
        for (gate, partner) in pairs {
            partners.insert(gate, partner);
            partners.insert(partner, gate);
            gates.entry(gate).or_insert_with(|| self.gate_params(gate));
            gates.entry(partner).or_insert_with(|| self.gate_params(partner));
            if occupied.contains(&gate) || occupied.contains(&partner) {
                open.extend([gate, partner]);
            }
        }
        // Gates with a craft going in: in the entry queue, or stuffed into the gate by a script.
        let entering: BTreeSet<_> = self.wormhole_transit.transits.values().filter(|t| t.phase == Phase::Entering).map(|t| t.gate)
            .chain(self.wormhole_transit.stuffed.iter().map(|row| row.gate)).collect();
        let mut switched = BTreeMap::new();
        for (&gate, params) in &gates {
            let anim = self.wormhole_transit.gates.entry(gate).or_insert(GateAnim { state: GateState::Closed, scale: params.closed });
            let busy = open.contains(&gate);
            match anim.state {
                GateState::Closed if busy => anim.state = GateState::Opening,
                GateState::Open if !busy => anim.state = GateState::Closing,
                _ => continue,
            }
            switched.insert(gate, anim.state);
        }
        // The original switches the partner by writing its state, so only the gate whose own step
        // changed the pair sounds (read from the executable, static). A closed gate opens only for
        // its own entry queue, so the gate the craft goes into sounds `openSound`. An open pair
        // closes on the first check that sees all four queues empty, and a craft leaves a queue
        // only in its gate's own step, after that gate's check: the end whose queue did not hold
        // the last craft sounds `closeSound` (on an ordinary trip the entry gate; for a stuffed
        // craft the stuffed gate's partner). When both ends qualify or neither does (two entries on
        // one tick, the last craft dying), the original's update order decides: it steps the newest
        // object first, so the later-created gate sounds (read from the executable, static); STA64's
        // ids grow with creation, so the higher id.
        for (&gate, &state) in &switched {
            let partner = partners.get(&gate).copied().filter(|p| *p != gate && switched.get(p) == Some(&state));
            let sounds = partner.is_none_or(|partner| {
                let emptied = |end: EntityId| self.wormhole_transit.emptied.get(&end).copied();
                let qualifies = |end: EntityId, other: EntityId| match state {
                    GateState::Opening => entering.contains(&end),
                    _ => emptied(other).is_some_and(|last| emptied(end).is_none_or(|mine| mine < last)),
                };
                let (mine, theirs) = (qualifies(gate, partner), qualifies(partner, gate));
                if mine == theirs { gate > partner } else { mine }
            });
            if sounds {
                self.events.push(if state == GateState::Opening {
                    crate::SimEvent::WormholeOpening { gate }
                } else {
                    crate::SimEvent::WormholeClosing { gate }
                });
            }
        }
        for (gate, _) in switched.into_iter().filter(|&(_, state)| state == GateState::Closing) {
            self.wormhole_transit.emptied.remove(&gate);
        }
        self.advance_gate_scales(gates);
    }

    fn step_stuffed_craft(&mut self, pairs: &[(EntityId, EntityId)]) {
        if self.wormhole_transit.stuffed.is_empty() { return; }
        let mut busy: BTreeSet<_> = self.wormhole_transit.transits.values().map(|t| t.gate).collect();
        let mut waiting = Vec::new();
        for row in std::mem::take(&mut self.wormhole_transit.stuffed) {
            let Some(ship) = self.units.get(row.craft).filter(|u| !u.flags.contains(UnitFlags::DYING)) else { continue };
            let empty = !pairs.iter().any(|&(a, b)| a == row.gate && busy.contains(&b))
                && busy.insert(row.gate);
            let open = self.wormhole_transit.gates.get(&row.gate).is_some_and(|gate| gate.state == GateState::Open);
            let plane = row.origin.y;
            let exit = (empty && open).then(|| self.stock_a2_exit(row.craft, row.gate, plane, ship.heading)).flatten();
            let Some((centre, spline, heading)) = exit else {
                waiting.push(row);
                continue;
            };
            let unit = self.units.get_mut(row.craft).expect("live craft");
            unit.pos = centre;
            self.wormhole_transit.transits.insert(row.craft, Transit {
                gate: row.gate, phase: Phase::Exiting, t: Fixed::ZERO, spline, centre, heading, plane, post: None,
            });
        }
        self.wormhole_transit.stuffed = waiting;
    }

    fn advance_gate_scales(&mut self, gates: impl IntoIterator<Item = (EntityId, GateParams)>) {
        let mut expired = Vec::new();
        for (gate, p) in gates {
            let Some(a) = self.wormhole_transit.gates.get_mut(&gate) else { continue };
            // Rounded up so the scale arrives within AnimationTime.
            let step = |closed| (p.open - closed).abs() / p.animation_ticks + Fixed::from_bits(1);
            let toward = |from: Fixed, to: Fixed, by: Fixed| if from < to { (from + by).min(to) } else { (from - by).max(to) };
            match a.state {
                GateState::Opening => {
                    a.scale = toward(a.scale, p.open, step(p.closed));
                    if a.scale == p.open {
                        a.state = GateState::Open;
                    }
                }
                GateState::Closing => {
                    let expires = p.expire_on_close || self.wormhole_links.expires_on_close(gate);
                    let closed = if expires { Fixed::ZERO } else { p.closed };
                    a.scale = toward(a.scale, closed, step(closed));
                    if a.scale == closed {
                        a.state = GateState::Closed;
                        if expires { expired.push(gate); }
                    }
                }
                GateState::Open | GateState::Closed => {}
            }
        }
        for gate in expired {
            self.despawn_removed(gate);
        }
    }

    /// Armada II exits start in the partner's mouth and end at a clear point
    /// near the arrival heading. Reserve ends for ships already going out.
    fn stock_a2_exit(&self, id: EntityId, partner: EntityId, plane: Fixed, heading: (Fixed, Fixed)) -> Option<(Vec3, Spline, (Fixed, Fixed))> {
        let centre = self.units.get(partner)?.pos;
        let gate = self.class_radius(self.units.get(partner)?.def);
        let own = self.class_radius(self.units.get(id)?.def);
        // The larger of the gate's `ScaleEffectRange` and its class radius, plus the craft's (read from the
        // executable, static).
        let tangent = self.gate_params(partner).scale_range.max(gate) + own;
        let dist = tangent * Fixed::from_int(2);
        let on_plane = Vec3 { y: plane, ..centre };
        let ahead = Vec3 { x: centre.x + heading.0 * dist, z: centre.z + heading.1 * dist, ..on_plane };
        let to = self.free_exit_spot(id, on_plane, Some(ahead)).unwrap_or_else(|| self.crowded_exit_spot(id, on_plane, heading, dist));
        let heading = crate::world::unit_heading((to.x - centre.x, to.z - centre.z));
        Some((centre, Spline::a2_exit(centre, to, heading, tangent, gate + own), heading))
    }

    /// Send `id` through `gate`, carrying `post` (its order replaced by a move onto the gate's centre).
    fn go_through(&mut self, id: EntityId, gate: EntityId, post: Option<Post>) {
        let Some(owner) = self.units.get(id).map(|u| u.owner) else { return };
        let Some(g) = self.units.get(gate).map(|g| g.pos) else { return };
        self.weapons.stop_attack(&self.units, owner, &[id]);
        self.clear_scripted(owner, &[id]);
        self.leave_group(id);
        self.movement.clear_waypoints(id);
        if let Some(u) = self.units.get_mut(id) {
            u.target = Some(Vec3 { x: g.x, y: u.pos.y, z: g.z });
        }
        self.wormhole_transit.pending.insert(id, Pending { gate, post });
    }

    /// The gate `leader` is bound for: ordered into it, sent to it or in its entry queue. `goers`: the tick's
    /// ([`Self::wormhole_goers`]).
    ///
    /// In the Armada II family a leader whose engines are down is bound for no gate unless it is in the queue already:
    /// the queue takes no such craft ([`Self::join_wormholes`]), so its escorts would go through and wait beyond the
    /// gate for good. Armada I's queue takes it.
    fn gate_ahead_of(&self, leader: EntityId, goers: &[(EntityId, EntityId, EntityId)]) -> Option<EntityId> {
        if let Some(queued) = self.wormhole_transit.transits.get(&leader).filter(|tr| tr.phase == Phase::Entering) {
            return Some(queued.gate);
        }
        if self.a2_gate_transit() && self.units.get(leader).is_some_and(|u| !u.mobile()) {
            return None;
        }
        self.wormhole_transit.going_into(leader).or_else(|| goers.iter().find(|g| g.0 == leader).map(|g| g.1))
    }

    /// The Armada II family's entry check for a craft no order sends onto `gate` itself: its engines run, the gate takes
    /// its team, and in Roots its class is not refused.
    fn passes_entry_check(&self, db: &sta_content::ContentDb, u: &crate::world::Entity, gate: EntityId) -> bool {
        u.mobile() && !db.unit(u.def).is_some_and(roots_refuses_gate_routes) && self.gate_lets_in(gate, u.owner)
    }

    /// Guards whose ward goes into a gate, and fighters whose carrier is in its queue, take the same gate (module
    /// notes, "Escorts"). Asked before the tick's goers.
    pub(crate) fn follow_into_wormholes(&mut self, pairs: &[(EntityId, EntityId)]) {
        if pairs.is_empty() {
            self.wormhole_transit.ahead.clear();
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let a1 = db.features().a1_compat;
        let guards = self.scripted.guards();
        let fighters = self.fleet_ops4.carriers();
        if guards.is_empty() && fighters.is_empty() && self.wormhole_transit.pending.is_empty() && self.wormhole_transit.ahead.is_empty() {
            return;
        }
        let goers = self.wormhole_goers(pairs);
        if !a1 {
            self.turn_back_from_gates(pairs, &goers);
        }
        let temporary: BTreeSet<EntityId> = self.specials.a2.federation.gate_ends().collect();
        let mut through = Vec::new();
        let mut refused = Vec::new();
        for &(id, ward) in &guards {
            let Some(gate) = self.gate_ahead_of(ward, &goers) else { continue };
            if self.wormhole_transit.in_transit(id) || self.wormhole_transit.ahead.get(&id) == Some(&gate) {
                continue;
            }
            let Some(u) = self.units.get(id) else { continue };
            if a1 || self.passes_entry_check(&db, u, gate) {
                if self.gate_in_reach(u, gate) {
                    through.push((id, gate, Some(Post::Follow(ward))));
                }
            } else {
                refused.push(id);
            }
        }
        for &(id, carrier) in &fighters {
            // A temporary gate has no queue: there the fighter goes as soon as its carrier is on its way to it.
            let queued = self.wormhole_transit.transits.get(&carrier).filter(|tr| tr.phase == Phase::Entering).map(|tr| tr.gate);
            let Some(gate) = queued.or_else(|| self.gate_ahead_of(carrier, &goers).filter(|gate| temporary.contains(gate))) else { continue };
            let on_its_way = self.wormhole_transit.pending.contains_key(&id) || self.wormhole_transit.in_transit(id) || self.wormhole_transit.ahead.get(&id) == Some(&gate);
            if !on_its_way && self.units.get(id).is_some_and(|u| u.mobile() && self.gate_in_reach(u, gate)) {
                through.push((id, gate, None));
            }
        }
        // Whom each escort that is through already waits for.
        let mut ahead = std::mem::take(&mut self.wormhole_transit.ahead);
        ahead.retain(|&id, gate| {
            let carried = self.wormhole_transit.transits.get(&id).and_then(|tr| tr.post);
            let leader = match carried {
                Some(Post::Follow(ward)) => Some(ward),
                _ => guards.iter().chain(&fighters).find(|row| row.0 == id).map(|row| row.1),
            };
            leader.is_some_and(|leader| self.gate_ahead_of(leader, &goers) == Some(*gate))
        });
        self.wormhole_transit.ahead = ahead;
        for id in refused {
            self.stop_order(id);
        }
        for (id, gate, post) in through {
            self.go_through(id, gate, post);
        }
    }

    /// Escorts on their way into a gate whose leader no longer goes there turn back to it, unless the leader is
    /// through: nearer to the far gate than to this one. STA64's own; the original's fly on into the gate.
    fn turn_back_from_gates(&mut self, pairs: &[(EntityId, EntityId)], goers: &[(EntityId, EntityId, EntityId)]) {
        let back: Vec<(EntityId, Option<Post>)> = self.wormhole_transit.pending.iter().filter_map(|(&id, pending)| {
            let ward = match pending.post {
                Some(Post::Follow(ward)) => self.current_ward(ward),
                // Only when the ship is at this end of the pair again is the way through the longer one.
                Some(Post::Go(ship)) => {
                    let far = pairs.iter().find(|p| p.0 == pending.gate).and_then(|p| self.units.get(p.1));
                    let (ship, far, near) = (self.units.get(ship)?, far?, self.units.get(pending.gate)?);
                    return (flat_distance(ship.pos, near.pos) < flat_distance(ship.pos, far.pos)).then_some((id, pending.post));
                }
                Some(_) => return None,
                // Only fighters are sent without an order to go on with.
                None => self.fleet_ops4.carrier_of(id).unwrap_or(EntityId::NONE),
            };
            let turned = self.units.get(ward).is_none_or(|w| {
                let far = pairs.iter().find(|p| p.0 == pending.gate).and_then(|p| self.units.get(p.1));
                let through = far.zip(self.units.get(pending.gate)).is_some_and(|(far, near)| flat_distance(w.pos, far.pos) < flat_distance(w.pos, near.pos));
                self.gate_ahead_of(ward, goers) != Some(pending.gate) && !through
            });
            turned.then_some((id, pending.post.map(|_| Post::Follow(ward))))
        }).collect();
        for (id, post) in back {
            match post {
                Some(post) => self.resume_escort(id, post),
                None => {
                    self.wormhole_transit.pending.remove(&id);
                    self.set_target(id, None);
                }
            }
        }
    }

    /// The pair `(gate, partner)` whose way from `from` to `to` (hop costing nothing) is the
    /// shortest, when shorter than the straight line.
    fn shorter_through(&self, from: Vec3, to: Vec3, permits_entry: impl Fn(EntityId) -> bool) -> Option<(EntityId, EntityId)> {
        let straight = flat_distance(from, to);
        self.gate_pairs()
            .into_iter()
            .filter(|&(g, p)| g != p && permits_entry(g))
            .filter_map(|(g, p)| Some(((g, p), flat_distance(from, self.units.get(g)?.pos) + flat_distance(self.units.get(p)?.pos, to))))
            .filter(|&(_, via)| via < straight)
            .min_by_key(|&(pair, via)| (via, pair))
            .map(|(pair, _)| pair)
    }

    /// After the economy has set the tick's targets: a leg that is shorter through a pair of gates goes to the gate
    /// (module notes, "Freight"). Nothing is carried through: the economy sends the craft on from the far side.
    pub(crate) fn freight_through_gates(&mut self) {
        let Some(db) = self.content.clone().filter(|db| freight_uses_gates(db.profile())) else { return };
        if self.gate_pairs().is_empty() {
            return;
        }
        let legs: Vec<(EntityId, EntityId)> = self.units.iter().filter_map(|u| {
            let goal = u.target.filter(|_| u.mobile() && !self.wormhole_transit.in_transit(u.id)
                && (self.economy.on_freight_leg(u.id) || self.ferengi.flies_home(u.id)))?;
            if db.unit(u.def).is_none_or(roots_refuses_gate_routes) {
                return None;
            }
            let (gate, _) = self.shorter_through(u.pos, goal, |gate| self.gate_in_reach(u, gate) && self.gate_lets_in(gate, u.owner))?;
            Some((u.id, gate))
        }).collect();
        for (id, gate) in legs {
            let Some(at) = self.units.get(gate).map(|g| g.pos) else { continue };
            if let Some(u) = self.units.get_mut(id) {
                u.target = Some(Vec3 { y: u.pos.y, ..at });
            }
        }
    }

    /// The gate through which the way of `u`, which follows the ship at `to`, is shorter, where its team may route
    /// through gates: the original plans the way to an object as it plans one to a point (read from the executable,
    /// static).
    pub(crate) fn gate_on_the_way(&self, db: &sta_content::ContentDb, u: &crate::world::Entity, to: Vec3) -> Option<EntityId> {
        if !self.may_route_through(u.owner) || self.is_gate_destination(to) {
            return None;
        }
        self.shorter_through(u.pos, to, |gate| self.gate_in_reach(u, gate) && self.passes_entry_check(db, u, gate)).map(|pair| pair.0)
    }

    /// The follower `id` goes after `ship` through `gate`.
    pub(crate) fn follow_through(&mut self, id: EntityId, ship: EntityId, gate: EntityId) {
        self.go_through(id, gate, Some(Post::Go(ship)));
    }

    /// Whether `team`'s travel switch lets its craft plan a way through gates.
    fn may_route_through(&self, team: sta_core::PlayerId) -> bool {
        self.wormhole_links.travel_on(team)
    }

    /// Armada I: `craft` came out of `partner` after entering `gate`. Its attackers whose team may
    /// route through gates, far from it and with the way through shorter, go through after it.
    fn chase_through(&mut self, craft: EntityId, gate: EntityId, partner: EntityId) {
        let (Some(target), Some(g), Some(p)) = (self.units.get(craft).map(|u| u.pos), self.units.get(gate).map(|u| u.pos), self.units.get(partner).map(|u| u.pos)) else { return };
        if flat_distance(g, p) <= Fixed::from_int(CHASE_MOVED) {
            return;
        }
        for id in self.weapons.attackers_of(craft) {
            let Some(a) = self.units.get(id).filter(|a| a.kind == crate::world::EntityKind::Craft) else { continue };
            if !self.may_route_through(a.owner) || self.wormhole_transit.in_transit(id) || flat_distance(a.pos, target) <= Fixed::from_int(CHASE_FAR) {
                continue;
            }
            if self.shorter_through(a.pos, target, |_| true).is_some_and(|pair| pair == (gate, partner)) {
                self.go_through(id, gate, Some(Post::Attack(craft)));
            }
        }
    }

    /// After an accepted order: the ordered craft drop the order they carried through a gate;
    /// a plain move of a team that may route through gates goes through a pair when
    /// that way is shorter.
    pub(crate) fn wormholes_after_order(&mut self, player: sta_core::PlayerId, order: &crate::command::Order) {
        use crate::command::Order;
        if self.wormhole_transit.is_empty() && self.wormhole_links.is_empty() {
            return;
        }
        let units: &[EntityId] = match order {
            Order::Move { units, .. }
            | Order::MoveWarp { units, .. }
            | Order::Stop { units }
            | Order::StandDown { units }
            | Order::StopKeepingQueue { units }
            | Order::Attack { units, .. }
            | Order::TacticalAttack { units, .. }
            | Order::Mine { units, .. }
            | Order::Patrol { units, .. }
            | Order::SearchAndDestroy { units }
            | Order::Scout { units }
            | Order::AttackAny { units }
            | Order::AttackPoint { units, .. }
            | Order::TacticalAttackPoint { units, .. }
            | Order::Follow { units, .. }
            | Order::Guard { units, .. }
            | Order::Colonize { units, .. }
            | Order::Transport { units, .. }
            | Order::Repair { units, .. }
            | Order::Decommission { units, .. }
            | Order::Trade { units, .. } => units,
            Order::Build { builder, .. } | Order::BuildFacing { builder, .. } | Order::Refit { source: builder, .. } => std::slice::from_ref(builder),
            _ => return,
        };
        let ordered: Vec<EntityId> = units.iter().copied().filter(|&id| self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player)).collect();
        for &id in &ordered {
            self.wormhole_transit.drop_post(id);
        }
        let Order::Move { to, queue: false, .. } = order else { return };
        let Some(db) = self.content.clone() else { return };
        let a1 = db.features().a1_compat;
        if (!a1 && !db.profile().is_armada2()) || self.is_gate_destination(*to) {
            return;
        }
        for id in ordered {
            let Some(u) = self.units.get(id).filter(|u| u.kind == crate::world::EntityKind::Craft && u.target.is_some()) else { continue };
            if !self.may_route_through(u.owner) || self.wormhole_transit.in_transit(id) {
                continue;
            }
            let can_enter = |gate| self.gate_in_reach(u, gate) && (a1 || self.passes_entry_check(&db, u, gate));
            if let Some((gate, _)) = self.shorter_through(u.pos, *to, can_enter) {
                self.go_through(id, gate, Some(Post::Move(*to)));
            }
        }
    }

    /// Whether `def` is a wormhole gate's class.
    pub(crate) fn is_gate_class(&self, def: sta_core::ContentKey) -> bool {
        self.content.as_deref().and_then(|db| db.unit(def)).is_some_and(|d| d.class.0.eq_ignore_ascii_case(WORMHOLE_CLASS))
    }

    /// `id` has been removed; `gate`: where it stood, when it was a gate.
    pub(crate) fn remove_wormhole_actor(&mut self, id: EntityId, gate: Option<Vec3>) {
        self.wormhole_transit.removed(id);
        self.wormhole_transit.stuffed.retain(|row| {
            if row.craft == id { return false; }
            if row.gate != id { return true; }
            if let Some(ship) = self.units.get_mut(row.craft) {
                ship.pos = row.origin;
            }
            false
        });
        let a2 = self.a2_gate_transit();
        let mut escorts = Vec::new();
        self.wormhole_transit.pending.retain(|&ship, pending| {
            if pending.gate != id { return true; }
            if a2 && let Some(post @ (Post::Follow(_) | Post::Go(_))) = pending.post {
                escorts.push((ship, post));
            }
            false
        });
        if gate.is_some() {
            self.forget_emptied_queues(&[]);
        }
        let mut released = Vec::new();
        self.wormhole_transit.transits.retain(|&ship, tr| {
            if tr.gate != id { return true; }
            if let Some(u) = self.units.get_mut(ship) {
                u.pos.y = tr.plane;
            }
            match tr.post {
                Some(post @ (Post::Follow(_) | Post::Go(_))) if a2 => escorts.push((ship, post)),
                _ => released.push(ship),
            }
            false
        });
        for (ship, post) in escorts {
            self.resume_escort(ship, post);
        }
        if let Some(at) = gate {
            self.spread_at_lost_gate(at, &released);
            // The gates left without a partner by it.
            let ends: Vec<Vec3> = self
                .units
                .iter()
                .filter(|u| self.is_gate_class(u.def) && !self.is_gate_destination(u.pos))
                .map(|u| u.pos)
                .collect();
            for at in ends {
                self.spread_at_lost_gate(at, &[]);
            }
        }
    }

    /// Stock gate scales and craft in a queue, for the view.
    pub(crate) fn wormhole_view(&self) -> (Vec<crate::view::GateRow>, Vec<crate::view::TransitRow>) {
        if self.wormhole_transit.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let gates = self.wormhole_transit.gates.iter().map(|(&id, a)| crate::view::GateRow { id, state: a.state, scale: a.scale }).collect();
        let transits = self
            .wormhole_transit
            .transits
            .iter()
            .filter_map(|(&id, t)| {
                let u = self.units.get(id)?;
                let tangent = t.spline.tangent(t.t.min(Fixed::ONE));
                let len = transit::length(tangent);
                let pitch = if len == Fixed::ZERO || self.stays_level(id) { Fixed::ZERO } else { tangent.y / len };
                let stretch = self.gate_params(t.gate).stretch(transit::distance(u.pos, t.centre));
                Some(crate::view::TransitRow { id, gate: t.gate, phase: t.phase, stretch, pitch })
            })
            .collect();
        (gates, transits)
    }

    /// Where a craft comes out when every spot round the partner is taken: at the point it wanted, `dist` ahead of the
    /// gate and on the map (read from the executable, static), so none waits in a gate for ever. Behind the gate when the
    /// gate stands on the map's edge: STA64's own choice. So is this: with another craft on that very point it takes the
    /// ring spot furthest from every craft. Two on one point are pushed up and down only and would stay there.
    fn crowded_exit_spot(&self, id: EntityId, centre: Vec3, heading: (Fixed, Fixed), dist: Fixed) -> Vec3 {
        let on_map = |dist: Fixed| {
            let (x, z) = (centre.x + heading.0 * dist, centre.z + heading.1 * dist);
            let (x, z) = self.bounds.map_or((x, z), |(lo, hi)| (x.clamp(lo.x, hi.x), z.clamp(lo.z, hi.z)));
            Vec3 { x, z, ..centre }
        };
        let ahead = on_map(dist);
        let wanted = if flat_distance(ahead, centre) > Fixed::ONE { ahead } else { on_map(-dist) };
        let room = |p: Vec3| {
            let craft = self.units.iter().filter(|o| o.id != id && o.kind == crate::world::EntityKind::Craft && !o.flags.contains(UnitFlags::DYING) && !self.never_seen(o));
            craft.map(|o| {
                let end = self.wormhole_transit.transits.get(&o.id).filter(|tr| tr.phase == Phase::Exiting).map_or(o.pos, |tr| tr.spline.p1);
                flat_distance(end, p).min(flat_distance(o.pos, p))
            }).min().unwrap_or(Fixed::from_bits(i64::MAX))
        };
        if room(wanted) >= Fixed::from_int(MIN_SPACING) {
            return wanted;
        }
        let spots = ring_spots(centre, self.ring_step(id)).filter(|&p| self.on_map(p));
        spots.map(|p| (room(p), p)).reduce(|best, next| if next.0 > best.0 { next } else { best }).map_or(wanted, |(_, p)| p)
    }

    /// The distance between two rings of exit spots for a craft.
    fn ring_step(&self, id: EntityId) -> Fixed {
        let radius = self.units.get(id).map_or(Fixed::ZERO, |u| self.body_radius(u.def));
        (radius * Fixed::from_int(2)).max(Fixed::from_int(MIN_SPACING)).min(Fixed::from_int(MAX_RING_STEP))
    }

    pub(crate) fn on_map(&self, p: Vec3) -> bool {
        self.bounds.is_none_or(|(lo, hi)| p.x >= lo.x && p.x <= hi.x && p.z >= lo.z && p.z <= hi.z)
    }

    /// Whether `o` is of a class nobody ever sees (`hidden`): it takes no room at an exit.
    fn never_seen(&self, o: &crate::world::Entity) -> bool {
        self.content.as_ref().and_then(|db| db.unit(o.def)).is_some_and(crate::world::EntityKind::hidden)
    }

    /// Pick a free endpoint for a stock exit spline or a ring exit.
    /// When the preferred point is blocked, try eight directions per ring.
    fn free_exit_spot(&self, id: EntityId, centre: Vec3, preferred: Option<Vec3>) -> Option<Vec3> {
        let radius = self.units.get(id).map_or(Fixed::ZERO, |u| self.body_radius(u.def));
        let step = self.ring_step(id);
        let free = |p| {
            use crate::world::EntityKind;
            self.on_map(p) && !self.units.iter().any(|o| {
                if o.id == id || o.flags.contains(UnitFlags::DYING) || self.never_seen(o) { return false; }
                if preferred.is_none() {
                    return o.kind == EntityKind::Craft && flat_distance(o.pos, p) < step;
                }
                let gap = radius + self.body_radius(o.def);
                match o.kind {
                    EntityKind::Craft => {
                        let gap = gap.max(Fixed::from_int(MIN_SPACING));
                        flat_distance(o.pos, p) < gap
                            || self.wormhole_transit.transits.get(&o.id).is_some_and(|tr| {
                                tr.phase == Phase::Exiting && flat_distance(tr.spline.p1, p) < gap
                            })
                    }
                    EntityKind::Station => flat_distance(o.pos, p) < gap,
                    _ => false,
                }
            })
        };
        if let Some(ahead) = preferred.filter(|&p| flat_distance(p, centre) > Fixed::ZERO && free(p)) {
            return Some(ahead);
        }
        ring_spots(centre, step).find(|&p| free(p))
    }
}

#[cfg(test)]
#[path = "wormholes_tests.rs"]
mod tests;
