//! Point defence (AI-04) under STA64's own rules: the skirmish AI switches a ship's or station's PD weapon on once
//! an enemy hits it. In the other games the sim itself makes this choice with those of the other specials
//! (`sta_sim`'s `specials::automatic`), so nothing is ordered here.
//!
//! The rule follows the originals' in what a hit is ([`SimEvent::enemy_hit`], in the last [`RECENT`] ticks) and in
//! that the computer never switches point defence off again: only empty energy does. The allies the originals ask
//! for are left out, our own choice. The pool must hold twice the weapon's cost, so that an emptied one does not
//! make it flap.
//!
//! The AI reads the unit's own energy from the view and learns the switch from `SimEvent::PointDefenceChanged`; it
//! sends `Order::Special` with [`sta_sim::specials::point_defence_slot`] (the unit's first PD weapon).
//!
//! Limits, known: a controller built mid-game (snapshot load, replay seek) or handed a unit whose PD is already on
//! assumes it is off, and a script that toggles PD behind its back is not seen. The policy does not tell beam
//! attacks (which PD cannot stop) from ordnance.

use sta_content::Profile;
use sta_core::{EntityId, Fixed, TICK_HZ, Tick};
use sta_sim::command::{Command, Order, Target};
use sta_sim::specials::point_defence_slot;
use sta_sim::view::WorldView;
use sta_sim::SimEvent;

use super::SkirmishController;
use super::fleets::enemies;

/// How long a hit counts: one second, as in the originals.
const RECENT: Tick = TICK_HZ as Tick;

/// Whether this controller switches point defence on; else the sim chooses it.
fn orders_point_defence(profile: Profile) -> bool {
    match profile {
        // Ours: the sim's choice of specials does not run here.
        Profile::Native => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
    }
}

impl SkirmishController {
    /// Note the hits and switches among the events of the tick `view` closes.
    pub(super) fn note_attacks(&mut self, view: &WorldView, events: &[SimEvent]) {
        if !orders_point_defence(self.cfg.content.profile()) {
            return;
        }
        let tick = view.tick;
        self.pd_attacked.retain(|_, (t, _)| tick.saturating_sub(*t) < RECENT);
        for event in events {
            match *event {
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

    /// Switch PD on for own units that have it and were hit.
    pub(super) fn point_defence(&mut self, view: &WorldView, out: &mut Vec<Command>) {
        let db = std::sync::Arc::clone(&self.cfg.content);
        if !orders_point_defence(db.profile()) {
            return;
        }
        let seat = self.cfg.player;
        let tick = view.tick;
        let mut live: Vec<EntityId> = Vec::new();
        for u in view.units.iter().filter(|u| u.owner == seat) {
            live.push(u.id);
            // A special-forces craft gets no automatic special-weapon use (LUA-28).
            if view.is_special_forces(u.id) || self.pd_on.contains(&u.id) || !self.pd_attacked.contains_key(&u.id) {
                continue;
            }
            let Some(def) = db.unit(u.def) else { continue };
            let Some(slot) = point_defence_slot(&db, def) else { continue };
            let Some((_, w)) = sta_sim::specials::specials_of(&db, def).nth(usize::from(slot)) else { continue };
            if w.a1_special.is_some() && !sta_sim::specials::a1_special_ready(view, &db, u.id, slot) {
                continue;
            }
            let cost = w.energy_cost;
            if u.energy.is_some_and(|[now, _]| now >= cost + cost && now > Fixed::ZERO) {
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
