//! The spin a mission script (`SetAngularVelocity`) or a flux wave gives a craft that is not under power, about
//! all three axes.
//!
//! Rules (stock Armada II; read from the executable, static; the Fleet Operations hooks and Roots
//! leave them as they are): the call stores three rates in radians per second about the craft's
//! own axes: x the pitch, y the yaw, z the roll. A craft that is alive, crewed and has its engines
//! on steers, and its steering overwrites the rates every update: the call shows nothing there.
//! A craft with its engines off or without a crew (a derelict) turns by the rates for good,
//! without decay; nothing but its steering, once it has engines and a crew again, ends the spin.
//! A station never turns.
//!
//! STA64 keeps the yaw of an engines-off craft as its turn rate (`placement`, measured) and the
//! rest here. The three angles are turned each at its own rate, which is the engine's turn about
//! the craft's own axes as long as only one rate is set (`docs/DIFFERENCES.md`). Which way a
//! positive pitch and roll rate turn follows the yaw's measured sense and is not measured itself.
//! When the craft steers again the roll is gone at once, as the engine sets the bank every update,
//! and a craft with a pitch servo takes the pitch over and levels out by it.

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed};

use super::{attitude, dt, pi, rotate_by};
use crate::Sim;
use crate::command::MAX_SCRIPT_OMEGA;
use crate::view::UnitFlags;
use crate::world::{EntityKind, Fnv};

/// A craft's scripted spin: rates in radians per second, angles in radians within a turn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tumble {
    /// Nose up positive.
    pub pitch_rate: Fixed,
    /// The yaw of a derelict whose engines are on (an engines-off craft keeps its yaw as its turn
    /// rate); positive from +X toward +Z.
    pub yaw_rate: Fixed,
    /// Positive lifts the right wing.
    pub roll_rate: Fixed,
    pub pitch: Fixed,
    pub roll: Fixed,
}

impl Tumble {
    pub(crate) fn valid(self) -> bool {
        let cap = Fixed::from_int(MAX_SCRIPT_OMEGA);
        [self.pitch_rate, self.yaw_rate, self.roll_rate].iter().all(|r| r.abs() <= cap)
            && [self.pitch, self.roll].iter().all(|a| a.abs() <= pi())
            && self != Self::default()
    }

    pub(crate) fn hash_into(self, h: &mut Fnv) {
        h.str("tumble");
        for v in [self.pitch_rate, self.yaw_rate, self.roll_rate, self.pitch, self.roll] {
            h.fixed(v);
        }
    }
}

/// `angle` brought back within half a turn either way.
fn wrapped(angle: Fixed) -> Fixed {
    let two_pi = pi() * Fixed::from_int(2);
    if angle > pi() {
        angle - two_pi
    } else if angle <= -pi() {
        angle + two_pi
    } else {
        angle
    }
}

impl Sim {
    fn derelict(&self, id: EntityId) -> bool {
        self.subsystems.get(id).is_some_and(|r| r.derelict)
    }

    /// `Edit::Spin`: `rates` are pitch, yaw and roll. Accepted for whatever
    /// [`Sim::edit_angular_velocity`] accepts; stored for a craft not under power only.
    pub(crate) fn edit_spin(&mut self, id: EntityId, rates: [Fixed; 3]) -> bool {
        let cap = Fixed::from_int(MAX_SCRIPT_OMEGA);
        let [pitch_rate, yaw_rate, roll_rate] = rates.map(|r| r.max(-cap).min(cap));
        let derelict = self.derelict(id);
        let Some(u) = self.units.get_mut(id) else {
            return id.0 != 0 && id < self.units.next_id();
        };
        if u.kind != EntityKind::Craft {
            return true;
        }
        let engines_off = u.flags.contains(UnitFlags::ENGINES_OFF);
        if !engines_off && !derelict {
            return true;
        }
        if engines_off {
            u.omega = yaw_rate;
        }
        let was = u.tumble.unwrap_or_default();
        let now = Tumble { pitch_rate, yaw_rate: if engines_off { Fixed::ZERO } else { yaw_rate }, roll_rate, ..was };
        u.tumble = (now != Tumble::default()).then_some(now);
        true
    }

    /// Sets the craft `id`, whose engines just went off, tumbling at `rates` (pitch, yaw and roll), as a flux wave does
    /// with what it catches: the same three rates a script sets, and they end the same way. Its special hold stands the craft
    /// still, so the yaw is the tumble's own, as a derelict's.
    pub(crate) fn set_tumbling(&mut self, id: EntityId, rates: [Fixed; 3]) {
        let cap = Fixed::from_int(MAX_SCRIPT_OMEGA);
        let [pitch_rate, yaw_rate, roll_rate] = rates.map(|r| r.max(-cap).min(cap));
        let Some(u) = self.units.get_mut(id).filter(|u| u.kind == EntityKind::Craft) else { return };
        let was = u.tumble.unwrap_or_default();
        let now = Tumble { pitch_rate, yaw_rate, roll_rate, ..was };
        u.tumble = (now != Tumble::default()).then_some(now);
    }

    /// One tick of every scripted spin; a craft under power again leaves it.
    pub(crate) fn step_tumbles(&mut self) {
        let spinning: Vec<EntityId> = self.units.iter().filter(|u| u.tumble.is_some()).map(|u| u.id).collect();
        let profile = self.content.as_deref().map_or(sta_content::Profile::default(), |db| db.profile());
        for id in spinning {
            let derelict = self.derelict(id);
            let held = self.specials.engines_held(id, self.clock);
            let skipped = self.specials.update_skipped(profile, id, self.clock);
            let Some(u) = self.units.get_mut(id) else { continue };
            let Some(mut t) = u.tumble else { continue };
            if !u.flags.contains(UnitFlags::ENGINES_OFF) && !derelict && !held {
                u.tumble = None;
                if attitude::pitches(u) {
                    let mut a = u.attitude.unwrap_or_default();
                    a.pitch = wrapped(a.pitch + t.pitch);
                    u.attitude = Some(a);
                }
                continue;
            }
            if skipped {
                continue;
            }
            t.pitch = wrapped(t.pitch + t.pitch_rate * dt());
            t.roll = wrapped(t.roll + t.roll_rate * dt());
            u.heading = rotate_by(u.heading, t.yaw_rate * dt());
            u.tumble = Some(t);
        }
    }
}

#[cfg(test)]
#[path = "tumble_tests.rs"]
mod tests;
