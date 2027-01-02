//! Computer players' craft cloak for the way (Armada II family).
//!
//! # The roll (read from the executables, static; the Fleet Operations hooks leave it alone)
//!
//! A craft of a computer seat rolls when it takes a move, at warp or not, to a point (or after a ship, between the
//! two bounding spheres) farther off than `RTS_CFG.h`
//! `cfg_MIN_MOVE_DISTANCE_FOR_CLOAK`, and whenever it takes a scout order. It does not roll while an enemy hit it
//! within the last second (Roots: three seconds). The chance is `EASY_`, `MEDIUM_` or `HARD_AI_CLOAK_PERCENT` by the
//! seat's level; then the craft engages its cloak as on any order: the research, the energy and the recloak wait
//! are asked. A seat without a level (`Sim::ai_levels`) never rolls. STA64 draws only for craft with a cloak, which
//! nobody can tell from outside.
//!
//! In a formation the leader rolls; a computer's craft that follows it cloaks while the leader's cloak is in any
//! state.
//!
//! Nothing lifts such a cloak at the end of the way. An attack order on a target does ([`Sim::decloak_attackers`]);
//! an attack without a target only in Roots.
//!
//! # Roots (read from its executable, static)
//!
//! A fully cloaked computer craft on a move, leading or following, decloaks while an enemy hits it or an ally in the
//! square of its scanner range, unless a cloak enhancer covers it. STA64's own: its followers do not cloak anew
//! meanwhile.

use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use super::cloak_rules::{ComputerCloak, computer_cloak};
use super::{CloakState, SpecialKind, specials_of};
use crate::Sim;
use crate::command::{MoveMode, Order};
use crate::orders::Job;

impl Sim {
    /// The craft that took the move `order` roll for their cloak. A queued leg is no new order in the originals.
    pub(crate) fn computer_cloaks_after_order(&mut self, order: &Order) {
        let (units, to, ship) = match order {
            Order::Move { units, to, queue: false, .. } | Order::MoveWarp { units, to, queue: false, .. } => (units, *to, None),
            Order::Follow { units, target, .. } => match self.units.get(*target) {
                Some(ship) => (units, ship.pos, Some(self.class_radius(ship.def))),
                None => return,
            },
            _ => return,
        };
        if self.ai_levels.is_empty() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let Some(rule) = computer_cloak(db.profile()) else { return };
        let reach = db.rules().cfg.min_move_distance_for_cloak();
        let to = if ship.is_some() { to } else { self.clamp_move_goal(to) };
        for &id in units {
            let goes = self.units.get(id).is_some_and(|u| match ship {
                // Its first point is set later in the tick.
                Some(radius) => matches!(self.scripted.job(id), Some(Job::Follow { .. })) && farther(u.pos, to, reach + radius + self.class_radius(u.def)),
                None => u.target.is_some() && farther(u.pos, to, reach),
            });
            if self.follows_a_leader(id) || !goes {
                continue;
            }
            self.roll_computer_cloak(&db, rule, id);
        }
    }

    /// A craft starts to scout: in the Armada II family a computer's rolls and a human's stays as it is, elsewhere
    /// every craft that can cloaks.
    pub(crate) fn cloak_for_scouting(&mut self, db: &ContentDb, owner: PlayerId, id: EntityId) {
        match computer_cloak(db.profile()) {
            Some(rule) => self.roll_computer_cloak(db, rule, id),
            None => {
                self.engage_cloak(db, owner, id);
            }
        }
    }

    fn roll_computer_cloak(&mut self, db: &ContentDb, rule: ComputerCloak, id: EntityId) {
        let Some(u) = self.units.get(id) else { return };
        let owner = u.owner;
        let Some(level) = self.ai_levels.iter().find(|l| l.0 == owner).map(|l| l.1).filter(|_| self.a2_computer_seat(owner)) else { return };
        let can = db.unit(u.def).is_some_and(|def| specials_of(db, def).any(|(kind, _)| kind == SpecialKind::Cloak));
        if !can || self.specials.cloak_state(id).is_some() || self.alerts.since_hit(id, self.clock).is_some_and(|age| age < rule.quiet) {
            return;
        }
        if self.random_unit() * Fixed::from_int(100) < db.rules().cfg.ai_cloak_percent(level) {
            self.engage_cloak(db, owner, id);
        }
    }

    /// Whether `id` flies in a formation behind another craft.
    fn follows_a_leader(&self, id: EntityId) -> bool {
        self.groups.of_entity(id).is_some_and(|g| g.mode == MoveMode::Formation && g.leader != id)
    }

    /// Each tick: followers cloak with their leader, and in Roots cloaked craft on a move show themselves where
    /// their side is under attack. `enhanced` (ascending): the craft a cloak enhancer covers.
    pub(crate) fn step_computer_cloaks(&mut self, db: &ContentDb, enhanced: &[EntityId]) {
        if self.specials.cloak.is_empty() {
            return;
        }
        let Some(rule) = computer_cloak(db.profile()) else { return };
        let mut follow: Vec<EntityId> = Vec::new();
        for g in self.groups.iter() {
            if g.mode == MoveMode::Formation && self.specials.cloak_state(g.leader).is_some() {
                follow.extend(g.members.iter().map(|m| m.entity).filter(|&id| {
                    id != g.leader
                        && self.specials.cloak_state(id).is_none()
                        && self.units.get(id).is_some_and(|u| self.a2_computer_seat(u.owner))
                        && self.on_a_move(id)
                }));
            }
        }
        if rule.shows_itself_for_allies {
            follow.retain(|&id| !self.side_under_attack(db, id));
            let shown: Vec<EntityId> = self.specials.cloak.iter()
                .filter(|(id, state)| **state == CloakState::Cloaked && enhanced.binary_search(id).is_err())
                .map(|(id, _)| id)
                .filter(|&id| {
                    self.units.get(id).is_some_and(|u| self.a2_computer_seat(u.owner))
                        && self.on_a_move(id)
                        && !self.fights_from_cloak(db, id)
                        && self.side_under_attack(db, id)
                })
                .collect();
            if !shown.is_empty() {
                self.specials.order_cloak(db, &self.units, PlayerId::SCRIPT, &shown, false);
            }
        }
        for id in follow {
            if let Some(owner) = self.units.get(id).map(|u| u.owner) {
                self.engage_cloak(db, owner, id);
            }
        }
    }

    /// Whether `id` flies a move order: under way, with no enemy to attack and no job but a warp, a patrol or the way after a ship.
    fn on_a_move(&self, id: EntityId) -> bool {
        self.units.get(id).is_some_and(|u| u.target.is_some())
            && self.weapons.attack_of(id).is_none()
            && matches!(self.scripted.job(id), None | Some(Job::Warp | Job::Patrol { .. } | Job::Follow { .. }))
    }

    /// Whether an enemy hit `id`, or a craft of its side in the square of its scanner range, within the last second.
    fn side_under_attack(&self, db: &ContentDb, id: EntityId) -> bool {
        let Some(u) = self.units.get(id) else { return false };
        let reach = crate::sensors::range_override(u, Some(db), &self.subsystems, &self.specials, self.clock)
            .unwrap_or_else(|| crate::sensors::range(u, Some(db)));
        let dip = self.diplomacy();
        self.alerts.hits().into_iter().any(|(hit, _)| {
            self.alerts.since_hit(hit, self.clock).is_some_and(|age| age < u64::from(TICK_HZ))
                && self.units.get(hit).is_some_and(|a| {
                    (a.owner == u.owner || dip.confirmed_ally(u.owner, a.owner))
                        && (a.pos.x - u.pos.x).abs() <= reach
                        && (a.pos.z - u.pos.z).abs() <= reach
                })
        })
    }
}

/// Whether `a` is farther than `reach` from `b`, in space.
fn farther(a: Vec3, b: Vec3, reach: Fixed) -> bool {
    let d = |p: Fixed, q: Fixed| {
        let d = i128::from(p.to_bits()) - i128::from(q.to_bits());
        d * d
    };
    let r = i128::from(reach.max(Fixed::ZERO).to_bits());
    d(a.x, b.x) + d(a.y, b.y) + d(a.z, b.z) > r * r
}
