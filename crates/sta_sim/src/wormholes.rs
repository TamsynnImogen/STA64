//! Wormhole gates (`classLabel = "wormhole_obj"`): a craft sent onto a gate comes out of its
//! partner (LUA-17 for Armada I; the stateless interim step for the Armada II family).
//!
//! Rules (read from the Armada I and Armada II executables, static; not measured on the
//! original):
//! - **Who has it.** Armada I (`a1_compat`): as before, unchanged. The Armada II family (the Fo4,
//!   Fo3 and Sta2Classic profiles: stock Armada II, STA2 Classic, Fleet Operations 3.x, and 4.0
//!   with Roots): the rule below. Native and any other profile: no gate moves anything, as before.
//! - **Partners (Armada II family).** A gate uses the partner pointer saved in
//!   the map. With no pointers, exactly two labelled map gates pair in file
//!   order. A gate with an explicit null or destroyed partner cannot transport
//!   craft. A gate a script adds joins no pair.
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
//!   Armada I also sends a craft through (#1481; read from the executable, static, and measured):
//!   a follower (the guard order) whose leader goes into a gate takes the same gate, whatever the
//!   travel switch; an attacker whose target is carried through a gate takes it after the target
//!   when its team's travel switch is on, the target is more than [`CHASE_FAR`] away and the way
//!   through the pair is shorter than the straight line; a plain move of such a team goes through
//!   a pair when that way is shorter. Each resumes its follow, attack or move on the far side.
//!   INTERIM: the original asks its path planner (cells, edge costs) for the shorter way; STA64
//!   compares the two distances with the pair's hop costing nothing.
//! - **Transport.** Armada I flies the craft through the gate ([`transit`]: the gates open and
//!   close, an entry spline down into the gate, an exit spline up out of its partner, ending
//!   [`transit::ENTRY_OUT`] ahead along the craft's own heading). The Armada II family moves it,
//!   once within its `tooCloseToTurn` plus [`GATE_REACH`] of the centre, at once to its
//!   partner at rest with no course: beside the partner's centre, on the
//!   first free ring spot (the original's transport puts it at the centre, then its exit queue
//!   carries it out; read from the executable, static; the spline is not modelled). Never on the
//!   exact centre: a craft parked there would make every later move onto that craft a move onto
//!   the gate. Never outside the map bounds. When no spot qualifies the craft does not travel and
//!   keeps its move, so it may come to rest on the gate's centre (rare).
//!   The Armada II family's gate opening and closing is presentation and not modelled;
//!   `DisableTimer` is never armed in either game.
//!
//! Generated transwarp endpoints carry an explicit temporary pair. Ordinary
//! map gates and gate goers are still derived from entities and courses.

use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::view::UnitFlags;

pub(crate) mod links;
pub(crate) mod transit;

use transit::{GateAnim, GateParams, GateState, Pending, Phase, Post, Spline, Transit};

/// A move whose last point is this close to a gate centre is a move into the gate.
const ON_GATE: i32 = 5;
/// How far from the centre the Armada II family takes a craft in, beyond its `tooCloseToTurn`
/// (the gate's reach; not measured).
const GATE_REACH: i32 = 75;
/// An Armada I attacker plans a way to its target only when the target is farther than this, and
/// has moved more than [`CHASE_MOVED`] since the last plan (read from the executable, static).
const CHASE_FAR: i32 = 600;
const CHASE_MOVED: i32 = 500;

/// The least step, in units, between craft set down at one gate (STA64's own choice, not
/// measured); a craft's step is twice its body radius, not less than this.
const MIN_SPACING: i32 = 30;
/// The largest ring step (STA64's own choice, not measured), so a set-down stays close to the gate.
const MAX_RING_STEP: i32 = 60;
/// How many candidate exit spots are tried per craft: the ring spots 1 to this (STA64's own
/// choice, not measured). With none free and inside the map, the craft does not travel.
const EXIT_SPOTS: i32 = 64;

const WORMHOLE_CLASS: &str = "wormhole_obj";

fn flat_distance(a: Vec3, b: Vec3) -> Fixed {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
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

    /// `Edit::Wormhole`: false for an entity that is not an Armada I gate.
    pub(crate) fn edit_wormhole(&mut self, e: crate::command::WormholeEdit) -> bool {
        use crate::command::WormholeEdit;
        let a1 = self.content.as_deref().is_some_and(|db| db.features().a1_compat);
        match e {
            WormholeEdit::Link(a, b) => a1 && self.wormhole_links.link(a, b),
            WormholeEdit::Team(gate, team) => a1 && self.wormhole_links.set_owner(gate, team),
            WormholeEdit::Travel(team, on) => {
                self.wormhole_links.set_travel(team, on);
                true
            }
        }
    }

    /// Live gates in id order, each with its partner, as `(gate, partner)`: Armada I gates by
    /// their links (an unpaired gate is its own partner). Armada II uses map
    /// links when present and the two-gate fallback otherwise.
    fn gate_pairs(&self) -> Vec<(EntityId, EntityId)> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        let a1 = db.features().a1_compat;
        let family = db.profile().is_armada2();
        if !a1 && !family {
            return Vec::new();
        }
        let temporary = &self.specials.a2.federation;
        let mut pairs: Vec<_> = temporary.gate_pairs(self.clock).collect();
        let live = |id: EntityId| self.units.get(id).is_some_and(|e| !e.flags.contains(UnitFlags::DYING));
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
            pairs.sort_unstable();
            return pairs;
        }
        let gates: Vec<EntityId> = self
            .units
            .iter()
            .filter(|e| !e.flags.contains(UnitFlags::DYING) && db.unit(e.def).is_some_and(|d| d.class.0.eq_ignore_ascii_case(WORMHOLE_CLASS)))
            // The Armada II family pairs only the gates the map made, which are the labelled
            // entities (a script's gate has no sim label); a map gate with no label is not
            // counted (none of the stock, Roots and mod maps has one).
            .filter(|e| self.labels.get(e.id).is_some() && !temporary.gate_ends().any(|id| id == e.id))
            .map(|e| e.id)
            .collect();
        // Armada II family: exactly two map gates are a pair; any other number is not paired
        // until LUA-33 carries the partner pointers.
        if gates.len() != 2 {
            return pairs;
        }
        pairs.extend([(gates[0], gates[1]), (gates[1], gates[0])]);
        pairs.sort_unstable();
        pairs
    }

    /// True when `dest` lies within `ON_GATE` of any paired wormhole gate.
    pub(crate) fn is_gate_destination(&self, dest: Vec3) -> bool {
        let on_gate = Fixed::from_int(ON_GATE);
        self.gate_pairs()
            .into_iter()
            .any(|(gate, _)| self.units.get(gate).is_some_and(|g| flat_distance(g.pos, dest) <= on_gate))
    }

    /// Craft flying their last leg onto a paired gate: `(craft, gate, partner)`. Asked before
    /// the tick's routing and movement, while the target is still the ordered one.
    pub(crate) fn wormhole_goers(&self) -> Vec<(EntityId, EntityId, EntityId)> {
        let pairs = self.gate_pairs();
        if pairs.is_empty() {
            return Vec::new();
        }
        let on_gate = Fixed::from_int(ON_GATE);
        let mut out = Vec::new();
        for e in self.units.iter() {
            if e.kind != crate::world::EntityKind::Craft || e.flags.contains(UnitFlags::DYING) {
                continue;
            }
            if self.movement.course(e.id).is_some_and(|c| !c.waypoints.is_empty()) || self.wormhole_transit.in_transit(e.id) {
                continue;
            }
            let Some(goal) = e.target else { continue };
            for &(gate, partner) in &pairs {
                if self.units.get(gate).is_some_and(|g| flat_distance(g.pos, goal) <= on_gate) {
                    out.push((e.id, gate, partner));
                    break;
                }
            }
        }
        out
    }

    /// Move each goer that has reached its gate on: Armada I into the gate's entry queue, then
    /// along its splines; the Armada II family at once to the gate's partner.
    pub(crate) fn step_wormholes(&mut self, goers: &[(EntityId, EntityId, EntityId)]) {
        if self.content.as_deref().is_some_and(|db| db.features().a1_compat) {
            self.join_wormholes(goers);
            self.step_transits();
            self.step_gates();
            return;
        }
        let reach = Fixed::from_int(GATE_REACH);
        for &(id, gate, partner) in goers {
            let (Some(g), Some(p)) = (self.units.get(gate), self.units.get(partner)) else { continue };
            let (gate_pos, exit) = (g.pos, p.pos);
            let Some(u) = self.units.get(id) else { continue };
            if u.flags.contains(UnitFlags::DYING) || flat_distance(u.pos, gate_pos) > u.stats.too_close_to_turn + reach {
                continue;
            }
            let Some(to) = self.free_exit_spot(id, exit) else { continue };
            if let Some(u) = self.units.get_mut(id) {
                u.pos = to;
                u.target = None;
                u.speed = Fixed::ZERO;
                u.omega = Fixed::ZERO;
            }
            self.movement.clear_waypoints(id);
        }
    }

    /// The transit keys of `gate`'s definition.
    fn gate_params(&self, gate: EntityId) -> GateParams {
        GateParams::of(self.content.as_deref().and_then(|db| self.units.get(gate).and_then(|g| db.unit(g.def))))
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

    /// Armada I: goers within their `tooCloseToTurn` of the entry point join the gate's entry
    /// queue. A craft sent through that no longer flies onto its gate drops what it carried.
    fn join_wormholes(&mut self, goers: &[(EntityId, EntityId, EntityId)]) {
        let out = Fixed::from_int(transit::ENTRY_OUT);
        for &(id, gate, _) in goers {
            let Some(g) = self.units.get(gate) else { continue };
            let Some(u) = self.units.get(id) else { continue };
            if u.flags.contains(UnitFlags::DYING) || flat_distance(u.pos, g.pos) > u.stats.too_close_to_turn + out {
                continue;
            }
            let (from, heading, plane) = (u.pos, u.heading, u.pos.y);
            let Some(centre) = self.gate_centre(gate, plane) else { continue };
            let post = self.wormhole_transit.pending.remove(&id).filter(|p| p.gate == gate).and_then(|p| p.post);
            let spline = Spline::entry(from, heading, centre);
            self.wormhole_transit.transits.insert(id, Transit { gate, phase: Phase::Entering, t: Fixed::ZERO, spline, centre, heading, plane, post });
            if let Some(u) = self.units.get_mut(id) {
                u.target = None;
                u.speed = Fixed::ZERO;
                u.omega = Fixed::ZERO;
            }
            self.movement.clear_waypoints(id);
        }
        let flying: Vec<(EntityId, EntityId)> = goers.iter().map(|&(id, gate, _)| (id, gate)).collect();
        self.wormhole_transit.pending.retain(|&id, p| flying.contains(&(id, p.gate)));
    }

    /// Armada I: every craft in a queue one step along its spline; transport at the end of the
    /// entry spline, the carried order resumed at the end of the exit spline.
    fn step_transits(&mut self) {
        if self.wormhole_transit.transits.is_empty() {
            return;
        }
        let pairs = self.gate_pairs();
        let partner_of = |gate: EntityId| pairs.iter().find(|p| p.0 == gate).map(|p| p.1);
        let ids: Vec<EntityId> = self.wormhole_transit.transits.keys().copied().collect();
        let mut carried = Vec::new();
        for id in ids {
            let Some(mut tr) = self.wormhole_transit.transits.get(&id).copied() else { continue };
            let Some(u) = self.units.get(id).filter(|u| !u.flags.contains(UnitFlags::DYING)) else {
                self.wormhole_transit.transits.remove(&id);
                continue;
            };
            let (pos, top) = (u.pos, u.stats.max_speed);
            // An entry gate gone: the craft is left where it is, back on its plane (STA64's choice).
            let partner = if tr.phase == Phase::Entering { partner_of(tr.gate) } else { Some(tr.gate) };
            let Some(partner) = partner else {
                self.wormhole_transit.transits.remove(&id);
                if let Some(u) = self.units.get_mut(id) {
                    u.pos.y = tr.plane;
                }
                continue;
            };
            let params = self.gate_params(tr.gate);
            let speed = top * params.speed_factor(transit::distance(pos, tr.centre));
            let along = transit::length(tr.spline.tangent(tr.t)).max(Fixed::ONE);
            tr.t = tr.t + speed / Fixed::from_int(sta_core::TICK_HZ as i32) / along;
            let mut done = None;
            let (to, facing) = if tr.t < Fixed::ONE {
                let tangent = tr.spline.tangent(tr.t);
                let facing = if tangent.x == Fixed::ZERO && tangent.z == Fixed::ZERO { None } else { Some(crate::world::unit_heading((tangent.x, tangent.z))) };
                (tr.spline.at(tr.t), facing)
            } else if tr.phase == Phase::Entering {
                // Transport: at the partner's centre in one tick, into its exit queue.
                let Some(centre) = self.gate_centre(partner, tr.plane) else { continue };
                self.events.push(crate::SimEvent::WormholeTransported { craft: id, from: tr.gate, to: partner });
                carried.push((id, tr.gate, partner));
                let front = tr.spline.arrival_front(self.stays_level(id));
                let heading = if front.x == Fixed::ZERO && front.z == Fixed::ZERO { tr.heading } else { crate::world::unit_heading((front.x, front.z)) };
                tr = Transit { gate: partner, phase: Phase::Exiting, t: Fixed::ZERO, spline: Spline::exit(centre, front, tr.plane), centre, heading, ..tr };
                (centre, None)
            } else {
                done = Some(tr.post);
                (tr.spline.p1, Some(tr.heading))
            };
            if done.is_some() {
                self.wormhole_transit.transits.remove(&id);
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
                let order = match post {
                    Post::Follow(ward) => crate::command::Order::Guard { units: vec![id], ward },
                    Post::Attack(target) => crate::command::Order::Attack { units: vec![id], target },
                    Post::Move(to) => crate::command::Order::Move { units: vec![id], to, queue: false, mode: None },
                };
                self.apply_command(&crate::command::Command { player: owner, seq: 0, kind: crate::command::CommandKind::Order(order) });
            }
        }
        for (craft, gate, partner) in carried {
            self.chase_through(craft, gate, partner);
        }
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
        for (&(g, _), p) in pairs.iter().zip(&params) {
            let Some(a) = self.wormhole_transit.gates.get_mut(&g) else { continue };
            // Rounded up, so the scale arrives in `AnimationTime` and not a tick later.
            let step = (p.open - p.closed).abs() / p.animation_ticks + Fixed::from_bits(1);
            let toward = |from: Fixed, to: Fixed| if from < to { (from + step).min(to) } else { (from - step).max(to) };
            match a.state {
                GateState::Opening => {
                    a.scale = toward(a.scale, p.open);
                    if a.scale == p.open {
                        a.state = GateState::Open;
                    }
                }
                GateState::Closing => {
                    a.scale = toward(a.scale, p.closed);
                    if a.scale == p.closed {
                        a.state = GateState::Closed;
                    }
                }
                GateState::Open | GateState::Closed => {}
            }
        }
    }

    /// Armada I: send `id` through `gate`, carrying `post` (its order replaced by a move onto the
    /// gate's centre).
    fn go_through(&mut self, id: EntityId, gate: EntityId, post: Post) {
        let Some(owner) = self.units.get(id).map(|u| u.owner) else { return };
        let Some(g) = self.units.get(gate).map(|g| g.pos) else { return };
        self.weapons.stop_attack(&self.units, owner, &[id]);
        self.clear_scripted(owner, &[id]);
        self.leave_group(id);
        self.movement.clear_waypoints(id);
        if let Some(u) = self.units.get_mut(id) {
            u.target = Some(Vec3 { x: g.x, y: u.pos.y, z: g.z });
        }
        self.wormhole_transit.pending.insert(id, Pending { gate, post: Some(post) });
    }

    /// Armada I: followers (guards) whose leader goes into a gate take the same gate, whatever
    /// the travel switch. Asked before the tick's goers.
    pub(crate) fn follow_into_wormholes(&mut self) {
        if !self.content.as_deref().is_some_and(|db| db.features().a1_compat) || self.wormhole_links.is_empty() {
            return;
        }
        let guards = self.scripted.guards();
        if guards.is_empty() {
            return;
        }
        let goers = self.wormhole_goers();
        let leader_gate = |ward: EntityId| self.wormhole_transit.going_into(ward).or_else(|| goers.iter().find(|g| g.0 == ward).map(|g| g.1));
        let follow: Vec<(EntityId, EntityId, EntityId)> = guards.into_iter().filter_map(|(id, ward)| leader_gate(ward).map(|gate| (id, gate, ward))).collect();
        for (id, gate, ward) in follow {
            self.go_through(id, gate, Post::Follow(ward));
        }
    }

    /// The pair `(gate, partner)` whose way from `from` to `to` (hop costing nothing) is the
    /// shortest, when shorter than the straight line.
    fn shorter_through(&self, from: Vec3, to: Vec3) -> Option<(EntityId, EntityId)> {
        let straight = flat_distance(from, to);
        self.gate_pairs()
            .into_iter()
            .filter(|&(g, p)| g != p)
            .filter_map(|(g, p)| Some(((g, p), flat_distance(from, self.units.get(g)?.pos) + flat_distance(self.units.get(p)?.pos, to))))
            .filter(|&(_, via)| via < straight)
            .min_by_key(|&(pair, via)| (via, pair))
            .map(|(pair, _)| pair)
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
            if self.shorter_through(a.pos, target).is_some_and(|pair| pair == (gate, partner)) {
                self.go_through(id, gate, Post::Attack(craft));
            }
        }
    }

    /// After an accepted order: the ordered craft drop the order they carried through a gate;
    /// on Armada I a plain move of a team that may route through gates goes through a pair when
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
            | Order::Attack { units, .. }
            | Order::Mine { units, .. }
            | Order::Patrol { units, .. }
            | Order::SearchAndDestroy { units }
            | Order::Scout { units }
            | Order::AttackAny { units }
            | Order::AttackPoint { units, .. }
            | Order::Guard { units, .. }
            | Order::Colonize { units, .. }
            | Order::Transport { units, .. }
            | Order::Repair { units, .. }
            | Order::Decommission { units, .. }
            | Order::Trade { units, .. } => units,
            Order::Build { builder, .. } => std::slice::from_ref(builder),
            _ => return,
        };
        let ordered: Vec<EntityId> = units.iter().copied().filter(|&id| self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player)).collect();
        for &id in &ordered {
            self.wormhole_transit.drop_post(id);
        }
        let Order::Move { to, queue: false, .. } = order else { return };
        if !self.content.as_deref().is_some_and(|db| db.features().a1_compat) || self.is_gate_destination(*to) {
            return;
        }
        for id in ordered {
            let Some(u) = self.units.get(id).filter(|u| u.kind == crate::world::EntityKind::Craft && u.target.is_some()) else { continue };
            if !self.may_route_through(u.owner) || self.wormhole_transit.in_transit(id) {
                continue;
            }
            if let Some((gate, _)) = self.shorter_through(u.pos, *to) {
                self.go_through(id, gate, Post::Move(*to));
            }
        }
    }

    /// Armada I gate scales and craft in a queue, for the view.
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

    /// The nearest free spot beside `centre` for `id` to be set down, never `centre` itself: the
    /// first of eight directions per ring, rings one step apart (the original queues craft out one
    /// at a time; STA64 sets each down at once, so a craft that finds the mouth held stands beside
    /// it). Free is no other craft within the step and inside the map bounds. `None` when no
    /// candidate qualifies.
    fn free_exit_spot(&self, id: EntityId, centre: Vec3) -> Option<Vec3> {
        let radius2 = self.units.get(id).map_or(Fixed::ZERO, |u| self.body_radius(u.def) * Fixed::from_int(2));
        let step = radius2.max(Fixed::from_int(MIN_SPACING)).min(Fixed::from_int(MAX_RING_STEP));
        // Unit vectors of eight directions, in thousandths.
        const DIRS: [(i32, i32); 8] = [(1000, 0), (707, 707), (0, 1000), (-707, 707), (-1000, 0), (-707, -707), (0, -1000), (707, -707)];
        let inside = |p: Vec3| self.bounds.is_none_or(|(lo, hi)| p.x >= lo.x && p.x <= hi.x && p.z >= lo.z && p.z <= hi.z);
        let held = |p: Vec3| {
            self.units
                .iter()
                .any(|o| o.id != id && o.kind == crate::world::EntityKind::Craft && !o.flags.contains(UnitFlags::DYING) && flat_distance(o.pos, p) < step)
        };
        for k in 1..=EXIT_SPOTS {
            let (ring, dir) = (Fixed::from_int((k - 1) / 8 + 1), DIRS[((k - 1) % 8) as usize]);
            let p = Vec3 {
                x: centre.x + Fixed::from_int(dir.0) / Fixed::from_int(1000) * ring * step,
                y: centre.y,
                z: centre.z + Fixed::from_int(dir.1) / Fixed::from_int(1000) * ring * step,
            };
            if inside(p) && !held(p) {
                return Some(p);
            }
        }
        None
    }
}

#[cfg(test)]
#[path = "wormholes_tests.rs"]
mod tests;
