//! Point defence (AI-04): the skirmish AI switches a ship's or station's PD
//! weapon on while it is under attack and off again once it has been quiet.
//!
//! Evidence (implements D5, D9): the PD weapon is a toggled special
//! (`toggle = 1`, read from the data of Classic and FO 4.0). The original
//! engine's special-weapon autonomy scores the weapon class with a utility
//! that is zero unless an enemy hit the craft a moment ago, by the time that
//! `registerTargetHit = 0` leaves alone (Armada II family: read from the
//! executable, static; Armada I not read, same rule here). The AIP data has
//! no PD instruction.
//!
//! INTERIM (docs/todo/combat-registered-hits.md): the utility also asks for
//! more than two allies near, and a computer player's active special ends the
//! choice, so the original switches PD off only when the energy is empty
//! (Armada II family: read from the executable, static). Here a registered
//! enemy hit ([`SimEvent::enemy_hit`]) alone switches it on if the pool can
//! pay the weapon's cost, and [`QUIET`] ticks with neither such a hit nor an
//! enemy's shot at the unit switch it off.
//!
//! The AI reads the unit's own energy from the view and learns the switch
//! from `SimEvent::PointDefenceChanged`; it sends `Order::Special` with
//! [`sta_sim::specials::point_defence_slot`] (the unit's first PD weapon).
//!
//! Limits, known: the view does not carry the PD switch, so a controller
//! built mid-game (snapshot load, replay seek) or handed a unit whose PD is
//! already on assumes it is off, and a script that toggles PD behind its
//! back is not seen; a UI-31 seam field would fix this. The policy does not
//! tell beam attacks (which PD cannot stop) from ordnance, and it asks for
//! twice the weapon's cost in the pool before switching on again, so an
//! emptied pool does not make it flap.

use sta_core::{EntityId, Fixed, TICK_HZ, Tick};
use sta_sim::command::{Command, Order, Target};
use sta_sim::specials::point_defence_slot;
use sta_sim::view::WorldView;
use sta_sim::SimEvent;

use super::SkirmishController;
use super::fleets::enemies;

/// Ticks without an attack before PD is switched off: three seconds.
pub(super) const QUIET: Tick = 3 * TICK_HZ as Tick;

impl SkirmishController {
    /// Note the attacks among the events of the tick `view` closes. A registered hit by an enemy is one; an enemy's
    /// shot at a unit whose point defence is on renews it, so that a defence that stops every torpedo stays on.
    pub(super) fn note_attacks(&mut self, view: &WorldView, events: &[SimEvent]) {
        let tick = view.tick;
        self.pd_attacked.retain(|_, (t, _)| tick.saturating_sub(*t) < QUIET);
        for event in events {
            match *event {
                SimEvent::Fired { shooter, target: Target::Entity(t), .. } if self.pd_on.contains(&t) => {
                    if enemies(view, t, shooter) == Some(true) {
                        self.pd_attacked.insert(t, (tick, shooter));
                    }
                }
                SimEvent::PointDefenceChanged { id, on: true } => {
                    self.pd_on.insert(id);
                }
                SimEvent::PointDefenceChanged { id, on: false } => {
                    self.pd_on.remove(&id);
                }
                _ => {
                    if let Some((target, by)) = event.enemy_hit(Some(&*self.cfg.content), |target, by| enemies(view, target, by)) {
                        self.pd_attacked.insert(target, (tick, by));
                    }
                }
            }
        }
    }

    /// Toggle PD on own units that have it.
    pub(super) fn point_defence(&mut self, view: &WorldView, out: &mut Vec<Command>) {
        let db = std::sync::Arc::clone(&self.cfg.content);
        let seat = self.cfg.player;
        let tick = view.tick;
        let mut live: Vec<EntityId> = Vec::new();
        for u in view.units.iter().filter(|u| u.owner == seat) {
            live.push(u.id);
            // A special-forces craft gets no automatic special-weapon use (LUA-28).
            if view.is_special_forces(u.id) {
                continue;
            }
            let Some(def) = db.unit(u.def) else { continue };
            let Some(slot) = point_defence_slot(&db, def) else { continue };
            let Some((_, w)) = sta_sim::specials::specials_of(&db, def).nth(usize::from(slot)) else { continue };
            if w.a1_special.is_some() && !sta_sim::specials::a1_special_ready(view, &db, u.id, slot) {
                continue;
            }
            let cost = w.energy_cost;
            let attacked = self.pd_attacked.get(&u.id).is_some_and(|&(t, _)| tick.saturating_sub(t) < QUIET);
            let on = self.pd_on.contains(&u.id);
            let can_pay = u.energy.is_some_and(|[now, _]| now >= cost + cost && now > Fixed::ZERO);
            // A weapon without `toggle` is not switched off by an order (R6): sending one would be
            // refused on every think, so the AI leaves it on.
            let may_switch_on = || sta_sim::specials::computer_may_switch_on(view, &db, u.id, slot);
            if (attacked && !on && can_pay && may_switch_on()) || (!attacked && on && w.toggle) {
                let order = Order::Special { units: vec![u.id], slot, target: Target::None };
                // No units in the record: a refused toggle must not clear the
                // unit's move, attack or mining state (`absorb`).
                self.issue(tick, out, Vec::new(), order, None, None);
            }
        }
        // Forget what no longer exists.
        self.pd_attacked.retain(|id, _| live.binary_search(id).is_ok());
        self.pd_on.retain(|id| live.binary_search(id).is_ok());
    }
}

#[cfg(test)]
#[path = "pd_tests.rs"]
mod tests;
