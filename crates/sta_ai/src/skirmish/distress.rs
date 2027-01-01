//! The Armada II family computer player's distress calls (read from the executable, static; the
//! Fleet Operations hooks (3.x, 4) and Roots change only which ships answer, as noted below).
//!
//! # Who calls
//!
//! An own craft or station of a computer seat that an enemy hits calls for help, while the seat's
//! strategy is switched off too. Only a normal or hard seat calls (a mission's own computer seats
//! count as normal; an easy skirmish seat never calls). A call from a spot within a block of three
//! by three distress cells (each [`CELL_SIZE`] wide) around a call made less than the cooldown ago
//! is dropped: [`SKIRMISH_COOLDOWN`] in a skirmish, [`MISSION_COOLDOWN`] in a mission. A call from
//! off the map is dropped as well.
//!
//! # Who answers
//!
//! A station's call makes its seat run its map and planning pass, matching included, on the next
//! AI step. Then every own craft that takes an attack order (armed, with the COMBAT type bit) and is
//! neither a freighter nor a construction ship, within a square of twice the cell width
//! around the caller (or the range a mission script set), answers with an attack on the attacker,
//! unless it is special forces (to the script or the planner: idle scouts, strike-force ships,
//! ships an all-out attack sent), already has a target (an attack order of the seat on a live
//! unit, or a shot within [`ENGAGED_WINDOW`]), is on its way to
//! repair, or (Fleet Operations hooks) is warping. By the kind of goal the ship was last carried
//! out for ([`super::goals::Goals::tag`]): none, defend and resource always answer; in a skirmish
//! every kind does; in a mission escort and explore never do, and attack and attack-base answer
//! only on a hard seat, for a caller of the same kind within half the range (so never for a
//! mission's own seats).
//!
//! Unless the caller is scouting, every strike force of the seat that has no task then heads for
//! the caller's position (outside missions; missions have no strike forces).
//!
//! Outside missions a caller that is transporting stops its transport, also when a call near it a
//! moment ago keeps its own from going out.
//!
//! In a skirmish a normal or hard seat's craft that has lost its crew calls its strike forces to
//! itself the same way, under the skirmish cooldown, with no other answer.

use super::{BTreeMap, Fixed, Order, OrderKey, SimEvent, SkirmishController, Tick, Vec3, WorldView, takes_attacks};
use super::plan::GoalKind;
use super::posture::Difficulty;
use super::rules::{Planner, flags_its_special_forces, has_the_hooks_planner_changes};
use super::strategic_map::AI_STEP_TICKS;
use sta_core::{EntityId, TICK_HZ};
use sta_sim::command::{Command, CommandKind};
use sta_sim::view::{Relation, UnitFlags, UnitView};
use sta_sim::world::EntityKind;

/// Width of a distress cell, and half the default answer range (an engine constant; read from
/// the executable, static).
pub const CELL_SIZE: i64 = 1000;
/// Calls near an earlier one wait this long in a skirmish (an engine constant; read from the
/// executable, static).
pub const SKIRMISH_COOLDOWN: Tick = 10 * TICK_HZ as Tick;
/// ... and this long in a mission (an engine constant; read from the executable, static).
pub const MISSION_COOLDOWN: Tick = 30 * TICK_HZ as Tick;
/// A unit that fired this recently has a target and does not answer (STA64's stand-in for the
/// engines' current-target test, which the view does not show; interim).
pub const ENGAGED_WINDOW: Tick = 5 * TICK_HZ as Tick;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Distress {
    range: Fixed,
    bounds: (Vec3, Vec3),
    /// The distress layer: when each cell last took a call.
    last_call: BTreeMap<(i64, i64), Tick>,
}

impl Distress {
    fn new(bounds: (Vec3, Vec3)) -> Self {
        Self { range: Fixed::from_int(2 * CELL_SIZE as i32), bounds, last_call: BTreeMap::new() }
    }

    /// The distress cell of `at`, `(column, row)` with rows from the largest z, and the grid's
    /// size; `None` off the grid.
    fn cell(&self, at: Vec3) -> Option<((i64, i64), (i64, i64))> {
        let whole = |v: Fixed| v.to_bits() / (1_i64 << 32);
        let (lo, hi) = self.bounds;
        let x = (whole(at.x) - whole(lo.x)) / CELL_SIZE;
        let z = (whole(hi.z) - whole(at.z)) / CELL_SIZE;
        let cols = (whole(hi.x) - whole(lo.x) + CELL_SIZE - 1) / CELL_SIZE;
        let rows = (whole(hi.z) - whole(lo.z) + CELL_SIZE - 1) / CELL_SIZE;
        ((0..cols).contains(&x) && (0..rows).contains(&z)).then_some(((x, z), (cols, rows)))
    }

    /// Whether a call from `at` at `clock` goes out: its cell took none within `cooldown`. A call
    /// that goes out is written into the block of three by three cells around it.
    fn receive(&mut self, at: Vec3, clock: Tick, cooldown: Tick) -> bool {
        // Off the grid the engines read the current time back: never a call.
        let Some(((x, z), (cols, rows))) = self.cell(at) else { return false };
        if self.last_call.get(&(x, z)).is_some_and(|&before| clock.saturating_sub(before) <= cooldown) {
            return false;
        }
        for dz in -1..=1 {
            for dx in -1..=1 {
                let cell = (x + dx, z + dz);
                if (0..cols).contains(&cell.0) && (0..rows).contains(&cell.1) {
                    self.last_call.insert(cell, clock);
                }
            }
        }
        true
    }
}

fn combat_ready(unit: &UnitView) -> bool {
    let blocked = UnitFlags::DYING | UnitFlags::BUILDING | UnitFlags::DOCKED;
    unit.flags.0 & blocked.0 == 0
        && unit.hull[0] > Fixed::ZERO
        && !unit.crew.is_some_and(|[crew, capacity]| crew < Fixed::ONE && capacity > Fixed::ZERO)
}

/// Whether a craft of class `def` answers calls at all.
fn helps(db: &sta_content::ContentDb, def: &sta_content::UnitDef) -> bool {
    EntityKind::of_def(def) == EntityKind::Craft
        && !def.is_starbase
        && !def.mines()
        && def.class.0 != "constructionrig"
        && takes_attacks(db, def)
}

/// Whether a ship carried out for `tag` answers a call (`mission`: the game is a mission; `hard`:
/// a hard seat; `same`: the caller carries the same kind and stands within half the range).
fn answers(tag: Option<GoalKind>, mission: bool, hard: bool, same: bool) -> bool {
    match tag {
        None | Some(GoalKind::Defend | GoalKind::Resource) => true,
        Some(GoalKind::AttackBase | GoalKind::Attack) => !mission || (hard && same),
        Some(GoalKind::Escort | GoalKind::Explore) => !mission,
    }
}

impl SkirmishController {
    /// A mission seat's distress calls (Armada II family; a mission's seats count as normal).
    pub(crate) fn enable_campaign_distress(&mut self) {
        if Planner::of(self.cfg.content.profile()) == Planner::Strategic {
            self.distress = self.cfg.map.as_ref().map(|map| Distress::new(map.bounds));
        }
    }

    /// A skirmish seat's distress calls: normal and hard seats of the Armada II family.
    pub(super) fn enable_skirmish_distress(&mut self) {
        if self.difficulty != Difficulty::Easy {
            self.enable_campaign_distress();
        }
    }

    pub(crate) fn set_distress_range(&mut self, range: Fixed) {
        if let Some(distress) = &mut self.distress {
            distress.range = if range > Fixed::ZERO { range } else { Fixed::from_int(2 * CELL_SIZE as i32) };
        }
    }

    /// Whether a forced pass falls on `clock` (an AI step after a station's call).
    pub(super) fn forced_now(&self, clock: Tick) -> bool {
        self.forced_pass && clock.is_multiple_of(AI_STEP_TICKS)
    }

    /// The end of the seat's work on `clock`: an AI step consumes a forced pass.
    pub(crate) fn end_ai_step(&mut self, clock: Tick) {
        if clock.is_multiple_of(AI_STEP_TICKS) {
            self.forced_pass = false;
        }
    }

    /// Whether the planner keeps `ship` to itself (special forces to it): an idle scout, a
    /// strike-force ship, or one an all-out attack sent.
    fn planner_special_forces(&self, ship: EntityId) -> bool {
        self.scout_draws.get(&ship) == Some(&true)
            || self.posture.sent_all_out(ship)
            || self.fleets.as_ref().is_some_and(|f| f.in_strike_force(ship))
    }

    /// Whether `ship`, special forces, still counts in the seat's build totals: the engines keep the
    /// drawn scouts and the strike-force ships in them, and leave out the ships of an all-out attack
    /// and those a mission flags (read from the executable, static).
    pub(super) fn reserved_ship_counts(&self, ship: EntityId) -> bool {
        self.scout_draws.get(&ship) == Some(&true) || self.fleets.as_ref().is_some_and(|f| f.in_strike_force(ship))
    }

    /// Have the simulation flag `ship` special forces, as the engines do with a ship the seat takes
    /// out of its planner (Armada II family; read from the executable, static).
    pub(super) fn reserve(&mut self, view: &WorldView, ship: EntityId, out: &mut Vec<Command>) {
        if !flags_its_special_forces(self.cfg.content.profile()) || view.is_special_forces(ship) {
            return;
        }
        let seq = self.seq;
        self.seq += 1;
        out.push(Command { player: self.cfg.player, seq, kind: CommandKind::Reserve(ship) });
    }

    /// The calls of the tick `view` closes and their answers.
    pub(crate) fn answer_distress(&mut self, view: &WorldView, events: &[SimEvent], out: &mut Vec<Command>) {
        if self.distress.is_none() { return; }
        let seat = self.cfg.player;
        for event in events {
            if let SimEvent::Fired { shooter, .. } = *event
                && view.unit(shooter).is_some_and(|u| u.owner == seat)
            {
                self.engaged.insert(shooter, view.clock);
            }
        }
        self.engaged.retain(|_, at| view.clock.saturating_sub(*at) < ENGAGED_WINDOW);
        let Some(me) = view.player(seat).filter(|me| !me.eliminated) else { return; };
        let mission = !self.instant_action;
        let cooldown = if mission { MISSION_COOLDOWN } else { SKIRMISH_COOLDOWN };
        if !mission && view.clock.is_multiple_of(AI_STEP_TICKS) {
            self.derelict_calls(view);
        }
        if events.is_empty() { return; }
        let visible = view.visible_to(seat);
        let hooks = has_the_hooks_planner_changes(self.cfg.content.profile());
        let hard = self.difficulty == Difficulty::Hard;
        let mut stopped = Vec::new();
        for event in events {
            let Some((target, by)) = event.registered_hit(Some(&*self.cfg.content)) else { continue; };
            let (Some(struck), Some(attacker)) = (view.unit(target), view.unit(by)) else { continue; };
            // The engines ask the owner the attacker shows (read from the executable, static).
            let shown = view.perceived_owner(by).unwrap_or(attacker.owner);
            if struck.owner != seat || struck.flags.contains(UnitFlags::DYING) || !combat_ready(attacker)
                || !me.relations.contains(&(shown, Relation::Enemy))
                || !visible.iter().any(|unit| unit.id == by)
            {
                continue;
            }
            if !mission && view.transport_rows.iter().any(|(source, _)| *source == target) && !stopped.contains(&target) {
                stopped.push(target);
                self.issue(view.tick, out, vec![target], Order::StopTransport { units: vec![target] }, None, None);
            }
            let Some(distress) = &mut self.distress else { return; };
            if !distress.receive(struck.pos, view.clock, cooldown) { continue; }
            let range = distress.range;
            let db = &self.cfg.content;
            if db.unit(struck.def).is_some_and(|def| def.is_starbase) {
                self.forced_pass = true;
            }
            let caller_tag = self.goals.as_ref().and_then(|g| g.tag(target));
            let scouting = self.orders.get(&target) == Some(&OrderKey::Scout);
            // Within half the range: the squared distance below a quarter of the squared range.
            let wide = |v: Fixed| i128::from(v.to_bits());
            let quarter = wide(range) * wide(range) / 4;
            let units: Vec<_> = view.units.iter().filter(|unit| {
                let near = (unit.pos.x - struck.pos.x).abs() <= range && (unit.pos.z - struck.pos.z).abs() <= range;
                let tag = self.goals.as_ref().and_then(|g| g.tag(unit.id));
                let same = tag == caller_tag && {
                    let (dx, dz) = (wide(unit.pos.x) - wide(struck.pos.x), wide(unit.pos.z) - wide(struck.pos.z));
                    dx * dx + dz * dz < quarter
                };
                unit.owner == seat && near && combat_ready(unit)
                    && !unit.flags.contains(UnitFlags::ENGINES_OFF)
                    && db.unit(unit.def).is_some_and(|def| helps(db, def))
                    && !view.is_special_forces(unit.id)
                    && !self.planner_special_forces(unit.id)
                    && !view.is_retreating(unit.id)
                    && !(hooks && view.warp_rows.binary_search_by_key(&unit.id, |row| row.id).is_ok())
                    && !view.transport_rows.iter().any(|(source, _)| *source == unit.id)
                    && !self.engaged.contains_key(&unit.id)
                    && !self.orders.get(&unit.id).is_some_and(|order| match order {
                        OrderKey::Attack(t) => view.unit(*t).is_some_and(|t| !t.flags.contains(UnitFlags::DYING)),
                        _ => false,
                    })
                    && answers(tag, mission, hard, same)
            }).map(|unit| unit.id).collect();
            if !units.is_empty() {
                let order = Order::Attack { units: units.clone(), target: by };
                self.issue(view.tick, out, units, order, Some(OrderKey::Attack(by)), None);
            }
            if !scouting && let Some(fleets) = self.fleets.as_mut()
            {
                fleets.answer_call(struck.pos);
            }
        }
    }

    /// Skirmish: each own craft without crew calls the seat's strike forces to itself.
    fn derelict_calls(&mut self, view: &WorldView) {
        let seat = self.cfg.player;
        let db = std::sync::Arc::clone(&self.cfg.content);
        for &id in &view.target_tests.derelicts {
            let Some(unit) = view.unit(id).filter(|u| {
                u.owner == seat && !u.flags.contains(UnitFlags::DYING)
                    && db.unit(u.def).is_some_and(|def| EntityKind::of_def(def) == EntityKind::Craft)
            }) else { continue };
            let Some(distress) = &mut self.distress else { return };
            if distress.receive(unit.pos, view.clock, SKIRMISH_COOLDOWN)
                && let Some(fleets) = self.fleets.as_mut()
            {
                fleets.answer_call(unit.pos);
            }
        }
    }
}

#[cfg(test)]
#[path = "distress_tests.rs"]
mod tests;
