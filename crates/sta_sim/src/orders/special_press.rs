//! What pressing a special's button does to the craft's other orders (Armada II family; read from
//! the executable, static; no Fleet Operations hook changes it).
//!
//! The press is a command to every craft that may use the weapon, whether or not it can fire it
//! now, and also to those whose weapon the press leaves as it is (off in a press that switches
//! others off, on in one that switches others on). Before anything fires, each such craft
//!
//! - forgets the target it was ordered to attack: its attack goes on without one
//!   ([`super::Job::AttackAny`]). So does an attack at a point, and a special order still waiting
//!   for its target. Any other task stays. In Roots the press of a cloak ends an attack the craft
//!   took up itself ([`cloak_rules::a_cloak_press_ends_an_own_attack`]; measured);
//! - drops its warp, unless the weapon sets `warpEnable`. A move goes on at impulse speed: the
//!   engine asks for warp only when the move is ordered.
//!
//! A press without a target starts no order of its own, so `switchToAttack` and `needTarget`
//! ([`super::flow`]) have no part in it. One with a target replaces the craft's orders.
//!
//! A computer player fires its specials directly, without this command.

use sta_content::{A2Effect, ContentDb};
use sta_core::{EntityId, Fixed, PlayerId};

use super::Job;
use crate::specials::{cloak_rules, CloakState, SpecialKind};
use crate::world::EntityKind;
use crate::Sim;

impl Sim {
    /// [`crate::command::Order::SpecialPressed`]: the press of a special's button reached `units`,
    /// whose weapon in `slot` it leaves as it is. True when it changed what one of them does.
    pub(crate) fn apply_special_pressed(&mut self, player: PlayerId, units: &[EntityId], slot: u8) -> bool {
        let Some(db) = self.content.clone().filter(|db| crate::specials::a_special_press_is_a_command(db.profile())) else { return false };
        let mut units = units.to_vec();
        units.sort_unstable();
        units.dedup();
        let mut changed = false;
        for id in units {
            if self.takes_special_press(&db, player, id, slot) {
                changed |= self.drop_waiting_special(player, id);
                changed |= self.press_special(&db, player, id, slot, true);
            }
        }
        changed
    }

    /// The press of the special in `slot` without a target, on the orders of `id` (see the module
    /// docs). `taken`: the craft took the order, else it is asked whether it may use the weapon.
    /// True when an order changed.
    pub(crate) fn press_special(&mut self, db: &ContentDb, player: PlayerId, id: EntityId, slot: u8, taken: bool) -> bool {
        if !self.commands_specials(db, player, id) || !taken && !self.takes_special_press(db, player, id, slot) {
            return false;
        }
        let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { return false };
        let Some((_, kind, w)) = crate::specials::with_assimilated(db, def, self.specials.assimilated(id)).nth(usize::from(slot)) else { return false };
        // The self-destruct has a command of its own.
        if matches!(w.a2_special.map(|s| s.effect), Some(A2Effect::SelfDestruct(_))) {
            return false;
        }
        let warp = w.base.warp_enable != Some(true) && self.go_on_at_impulse(id);
        if kind == SpecialKind::Cloak && cloak_rules::a_cloak_press_ends_an_own_attack(db.profile()) && self.own_pick(id).is_some()
            && matches!(self.specials.cloak_state(id), Some(CloakState::Engaging(_) | CloakState::Cloaked))
        {
            self.end_attacks(&[id]);
            return true;
        }
        self.forget_ordered_target(id) | warp
    }

    /// Whether an order of `player` for a special of `id` is the engine's command: a computer
    /// player fires its specials directly.
    fn commands_specials(&self, db: &ContentDb, player: PlayerId, id: EntityId) -> bool {
        crate::specials::a_special_press_is_a_command(db.profile())
            && !self.ai_seats.contains(&player)
            && self.units.get(id).is_some_and(|u| (!player.is_player() || u.owner == player) && u.hull[0] > Fixed::ZERO && !u.is_unfinished())
    }

    /// Whether the press reaches `id`: it may use the weapon, ready or not
    /// ([`crate::specials::a2_special_takes_order`] is the view's test).
    fn takes_special_press(&self, db: &ContentDb, player: PlayerId, id: EntityId, slot: u8) -> bool {
        if !self.commands_specials(db, player, id) || self.specials.stasis(id, self.clock) || self.specials.is_gemini(id) {
            return false;
        }
        let Some(unit) = self.units.get(id) else { return false };
        let Some(def) = db.unit(unit.def) else { return false };
        let Some((_, kind, w)) = crate::specials::with_assimilated(db, def, self.specials.assimilated(id)).nth(usize::from(slot)) else { return false };
        kind == SpecialKind::Cloak && self.specials.cloak_state(id).is_some()
            || self.specials.assimilated(id).any(|key| key == w.key)
            || crate::specials::a1::researched_in_world(db, &self.units, self.diplomacy(), unit, w)
    }

    /// A press without a target ends a special order that still waits for its target; what is left
    /// is an attack without one. True when there was such an order.
    pub(crate) fn drop_waiting_special(&mut self, player: PlayerId, id: EntityId) -> bool {
        let Some(db) = self.content.clone() else { return false };
        if !db.features().special_order_approach || !self.commands_specials(&db, player, id) || !self.scripted.a1_special_pending(id) {
            return false;
        }
        self.scripted.drop_special_attack(id);
        self.set_target(id, None);
        if self.attack_goes_on(id) {
            self.scripted.attack_on_without_a_target(id);
        }
        true
    }

    /// End the warp of `id` and nothing else: a warp move goes on at impulse speed. True when it
    /// had one.
    pub(crate) fn go_on_at_impulse(&mut self, id: EntityId) -> bool {
        let ordered = matches!(self.scripted.job(id), Some(Job::Warp));
        if ordered {
            self.scripted.warp_no_more(id);
        }
        let ordered = ordered || self.follow_at_impulse(id);
        let warping = self.approach_warp.contains(id);
        let fast = self.units.get(id).is_some_and(|u| u.mobile() && u.speed > u.stats.max_speed);
        self.approach_warp.stop(id, fast);
        ordered || warping
    }

    /// The attack `id` was ordered to make goes on without its target. An attack that cannot go on
    /// so ([`Sim::attack_goes_on`]) keeps the target (STA64's choice, not measured). A station
    /// picks what it shoots at by itself.
    pub(crate) fn forget_ordered_target(&mut self, id: EntityId) -> bool {
        let Some(kind) = self.units.get(id).map(|u| u.kind) else { return false };
        match self.scripted.job(id) {
            None if self.weapons.attack_of(id).is_some() && (kind == EntityKind::Station || self.attack_goes_on(id)) => {
                self.lose_targets(&[id]);
                true
            }
            Some(Job::AttackPoint { .. }) if self.attack_goes_on(id) => {
                self.scripted.remove(id);
                self.set_target(id, None);
                self.scripted.attack_on_without_a_target(id);
                true
            }
            _ => false,
        }
    }
}
