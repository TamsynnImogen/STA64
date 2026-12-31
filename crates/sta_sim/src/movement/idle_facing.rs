//! An idle craft turns to the enemy it holds in its own pick
//! ([`an_idle_craft_turns_to_its_pick`]; read from the executable, static).
//!
//! The pick is the one its idle fire holds: the best-scoring enemy within the scan radius, kept out of weapon
//! reach too (`combat::targeting`). The craft only turns. It takes no order, sets no course and stays idle, so any
//! order of its player replaces the turning at once, and a craft on hold fire (green) holds its heading as well.
//!
//! Left as they are:
//! - a craft that still moves: one under way keeps its course while it fires (measured), so the turn waits until
//!   it stands;
//! - a member of a group that is still under way: its followers' places turn with the leader's heading, so a
//!   turning leader would swing the formation round (STA64's own reason);
//! - a craft with an artillery weapon, one whose class holds its heading (`turnToFire = 0`) and one fully under a
//!   Fleet Operations cloak, as when they stand and shoot (read from the executable and the hooks, static).
//!
//! Not modelled: the leash of the hold point and the attack pattern flown inside it
//! (`docs/todo/odf-attackpower-scan.md`).

use sta_content::ContentDb;
use sta_core::{EntityId, Fixed};

use super::rules::an_idle_craft_turns_to_its_pick;
use crate::kinematics::Plan;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind};
use crate::Sim;

impl Sim {
    /// The plans of the idle craft that turn to their picks this tick, ascending by craft.
    pub(crate) fn idle_face_plans(&mut self) -> Vec<(EntityId, Plan)> {
        let Some(db) = self.content.clone().filter(|db| an_idle_craft_turns_to_its_pick(db.profile())) else { return Vec::new() };
        let idle: Vec<EntityId> = self.units.iter().filter(|u| self.may_turn_to_a_pick(&db, u)).map(|u| u.id).collect();
        self.idle_picks(&db, idle)
            .into_iter()
            .filter_map(|(id, enemy)| Some((id, Plan { face: Some(self.units.get(enemy)?.pos), ..Default::default() })))
            .collect()
    }

    /// Whether `u` stands idle and is free to turn (see the module notes).
    fn may_turn_to_a_pick(&self, db: &ContentDb, u: &Entity) -> bool {
        u.kind == EntityKind::Craft
            && u.target.is_none()
            && u.mobile()
            // It stands: a craft that still runs out of its last move would be carried off its goal by the turn.
            && u.speed == Fixed::ZERO
            && !u.is_unfinished()
            && !u.flags.contains(UnitFlags::DYING)
            && u.owner.is_player()
            && !self.assist_gate(u.id)
            && self.has_no_order(db, u)
            && self.groups.of_entity(u.id).is_none()
            && !self.specials.fleet_fully_cloaked(db, u)
            && db.unit(u.def).is_some_and(|def| {
                crate::controller::idle_routine(db, def).assists()
                    && !def.miner
                    && !def.fleet_policy.hold_heading
                    && !def.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key)).any(crate::combat::weapons::regular_artillery)
            })
    }

    /// Whether the standing craft `u` carries out nothing at all: no order, no job, no way it still leaves.
    fn has_no_order(&self, db: &ContentDb, u: &Entity) -> bool {
        !self.has_own_job(u.id)
            && !self.scripted.a1_special_pending(u.id)
            && self.fighter_carrier(db, u).is_none()
            && !self.runs_missile_controller(db, u.id)
            && self.movement.course(u.id).is_none_or(|course| course.waypoints.is_empty())
            && self.approach_warp.phase(u.id).is_none()
            && self.transports.target_of(u.id).is_none()
            && self.repairs.yard_of(u.id).is_none()
            && self.repairs.beam_of(u.id).is_none()
            && !self.production.is_turning(db, &self.units, u.id)
            && !self.specials.a2.federation.fusing(u.id)
    }
}
