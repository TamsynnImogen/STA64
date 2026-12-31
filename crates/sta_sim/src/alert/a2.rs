//! The computer player's red-alert pursuit in the craft controller's idle routine (Armada II
//! family: stock Armada II, Fleet Operations 3.x and 4.0, Roots; `aiName`, #2400).
//!
//! Rules (read from the executables, static; not measured):
//!
//! - The craft controller's idle routine (the colony ship, cargo ship, missile, salvage, fighter
//!   and repair ship controllers run it too, [`crate::controller::IdleRoutine::assists`]) runs a
//!   branch of its own for a unit of a computer seat (a computer player's seat; in a scripted
//!   mission also an idle seat, which stands in for the mission's own computer sides, see
//!   `Sim::a2_computer_seat`) before the idle assist. It runs per craft inside the
//!   engine's craft update, not in the computer player's planner, so it lives here.
//! - Gate: the unit is idle (no order STA64 keeps, not queued or docked at a yard for repair: the
//!   routine runs only in the stop state), at red alert, its class may attack
//!   (`canAttack`, default 1) and it is not one half of a running Galaxy integration (the
//!   engine skips a craft whose own fleet is a fusing fleet). Stock Armada II and the 3.x and 4.0
//!   hooks also skip a cloaked craft; Roots' engine dropped that test, so there a cloaked craft
//!   pursues too. There is no special-forces test and no movement-autonomy test.
//! - Before the branch, the routine sends a computer seat's miners and colony ships about their
//!   own work and ends, so those never pursue. Outside missions (STA64: the seat sent a scouting
//!   plan) a craft whose class sets `scout` first takes part in the computer player's scout draw
//!   (`sta_ai`): a drawn scout is sent scouting (and is then not idle here); one that drew no
//!   scouting ends the routine in stock Armada II and the 3.x and 4.0 hooks, so there a
//!   scout-flagged craft never pursues outside missions. Roots' engine sends the craft that drew
//!   no scouting on into the pursuit.
//! - Effect: when the unit's own idle target pick (the best-scoring enemy within its scan
//!   radius, as its weapons pick, `weapons::pick`) holds a target, the unit takes an attack order
//!   (the engine's attack without a target, which attacks what the pick holds); otherwise, when
//!   an enemy hit it within the last second (strict) and the unit that hit it last is a live
//!   enemy, it takes an attack order on that unit. Else nothing, and the idle assist follows.
//!
//! Under Roots, whose assist attacks only at high movement autonomy, this branch is a computer
//! craft's only answer to an attacker at medium or low autonomy.
//!
//! Not modelled: the engine also skips a craft disguised by a hologram generator (an emitter's
//! disguise lets it pursue; STA64's assist does not model it either), and a craft in a bio-pulse
//! fleet (STA64 keeps no such fleet). A drawn Roots scout that is idle for the ticks before its
//! seat's scout order arrives may pursue in STA64. The engine's routine also
//! needs the craft on the map's ground plan.

use sta_content::ContentDb;
use sta_core::{EntityId, TICK_HZ};

use super::rules::ComputerAtRed;
use crate::Sim;
use crate::combat::target_lists::TargetLists;
use crate::combat::targeting::{Derelicts, best, candidate, in_scan_reach, scan_radius, unit_may_pick};
use crate::command::AlertState;
use crate::view::UnitFlags;

impl Sim {
    /// Computer seats' idle craft at red take up the pursuit (see the module docs). Runs before
    /// the idle assist, as in the engine's idle routine.
    pub(crate) fn step_computer_pursuit(&mut self) {
        let Some(db) = self.content.clone() else { return };
        let cloaked_and_scouts_too = match ComputerAtRed::of(db.profile()) {
            ComputerAtRed::Nothing | ComputerAtRed::Engages => return,
            ComputerAtRed::Pursues => false,
            ComputerAtRed::PursuesCloakedToo => true,
        };
        if !self.players.iter().any(|&(p, _)| self.a2_computer_seat(p)) {
            return;
        }
        let stock_gates = self.a2_gate_transit();
        let ready: Vec<EntityId> = self
            .units
            .iter()
            .filter(|u| {
                self.a2_computer_seat(u.owner)
                    && !u.is_unfinished()
                    && !u.flags.contains(UnitFlags::DYING)
                    && (cloaked_and_scouts_too || !u.flags.contains(UnitFlags::CLOAKED))
                    && self.alerts.state(u.id) == AlertState::Red
                    && u.target.is_none()
                    && self.weapons.attack_of(u.id).is_none()
                    && self.scripted.job(u.id).is_none()
                    && self.fighter_carrier(&db, u).is_none()
                    && !self.scripted.a1_special_pending(u.id)
                    && self.movement.course(u.id).is_none_or(|c| c.waypoints.is_empty())
                    && !self.production.is_deploying(u.id)
                    && !self.production.is_welding(u.id)
                    && !self.production.is_turning(&db, &self.units, u.id)
                    && !self.economy.is_mining(u.id)
                    && (!stock_gates || !self.wormhole_transit.in_transit(u.id))
                    && !self.specials.a2.federation.fusing(u.id)
                    // A craft queued or docked at a yard for repair is not in the stop state.
                    && self.repairs.yard_of(u.id).is_none()
            })
            .filter(|u| {
                db.unit(u.def).is_some_and(|def| {
                    crate::controller::idle_routine(&db, def).assists()
                        && crate::movement::approach::class_may_attack(def)
                        && crate::combat::weapons::armed(&db, def)
                        && !def.mines()
                        && !crate::colony::is_colony_ship(&db, def)
                        && (cloaked_and_scouts_too || !def.scout || self.scout_plans.roam(u.owner).is_none())
                })
            })
            .map(|u| u.id)
            .collect();
        if ready.is_empty() {
            return;
        }
        let picks = self.idle_picks(&db, ready.clone());
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations).with_unlike(&self.enemy_of_all);
        let derelicts = Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
        // Whom each attacks, and whether that answers an attacker.
        let mut orders: Vec<(EntityId, EntityId, bool)> = Vec::new();
        for id in ready {
            let Some(u) = self.units.get(id) else { continue };
            let pick = picks.binary_search_by_key(&id, |row| row.0).ok().map(|i| picks[i].1);
            // Else the last attacker, when an enemy hit the unit within the last second.
            let answer = || {
                let hit = self.alerts.since_hit(u.id, self.clock).is_some_and(|age| age < u64::from(TICK_HZ));
                let (_, by) = self.engagement.hit_of(u.id).filter(|_| hit)?;
                self.units.get(by).filter(|t| candidate(&db, u, t, dip, &self.perception, None, None, derelicts) && !self.nebula_hides(&db, u, t) && !self.watchdog.given_up(u.id, t.id)).map(|t| t.id)
            };
            if let Some(t) = pick {
                orders.push((u.id, t, false));
            } else if let Some(t) = answer() {
                orders.push((u.id, t, true));
            }
        }
        for (u, t, answers) in orders {
            if answers {
                self.answer_attacker(u, t);
            } else {
                self.attack_own_pick(u, t);
            }
        }
    }

    /// The target each of `ids` (ascending) holds in its idle pick, for those that hold one: the
    /// weapons' choice at red (`weapons::pick`), the best-scoring enemy within the scan radius, kept
    /// even out of reach. An unarmed craft picks none.
    pub(crate) fn idle_picks(&mut self, db: &ContentDb, ids: Vec<EntityId>) -> Vec<(EntityId, EntityId)> {
        if ids.is_empty() {
            return Vec::new();
        }
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations).with_unlike(&self.enemy_of_all);
        let derelicts = Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
        let visibility = crate::sensors::compute_memo(&mut self.nav.sight, &self.units, Some(db), dip, &self.specials, &self.subsystems, self.clock, self.bounds).shared;
        let mut lists = TargetLists::new(db, &self.units, dip, &self.perception, &self.switches);
        let pick = |id: EntityId| {
            let u = self.units.get(id)?;
            let def = db.unit(u.def).filter(|def| crate::combat::weapons::armed(db, def))?;
            let seen = visibility.iter().find(|(p, _)| *p == u.owner).map(|(_, ids)| ids.as_slice());
            let reach = scan_radius(def, crate::movement::approach::attack_range(db, def).unwrap_or(def.sensor));
            // With the owner's list: `targeting::candidate`.
            let enemies = lists.enemies(u.owner, seen).iter().copied().filter(|t| {
                in_scan_reach(db, u, t, reach)
                    && unit_may_pick(db, u, t, dip, &self.perception, derelicts)
                    && !db.unit(t.def).is_some_and(|d| d.invalid_as_target)
                    && !self.weapons.screened(u.id, t.id)
                    && !self.marked_for(u, t)
                    && !self.watchdog.given_up(u.id, t.id)
            });
            best(db, u, reach, false, enemies).map(|t| (id, t.id))
        };
        ids.into_iter().filter_map(pick).collect()
    }
}

#[cfg(test)]
#[path = "a2_tests.rs"]
mod tests;
