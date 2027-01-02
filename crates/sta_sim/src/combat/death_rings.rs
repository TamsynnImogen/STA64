//! The shockwaves of death explosions and who a kill without a source is credited to, in the
//! Armada II family (read from the executables, static; the Fleet Operations hooks and Roots leave
//! these routines alone).
//!
//! - A craft or station that dies goes with its `fireball`. The first update after the fireball is
//!   older than its `shockwaveDelay`, its `shockwave` starts where the unit died, if the unit's class
//!   radius is above `shockwaveMinimum`; it hurts what it reaches as a self-destruct's ring does, out
//!   to the radius times `radiusFactor` ([`sta_content::DeathRing`]). It carries no damage source,
//!   whatever the blame keys say. A self-destruct, a latinum load and a mine array go with their
//!   `selfDestruct` explosion instead, whose ring is `specials::a2`'s.
//! - A unit remembers the last craft that hit it. A kill whose damage names no source is that
//!   craft's, and so is one by the ring of a `selfDestruct` explosion that sets `blameTheShooter`
//!   or is a shockwave itself, for the exploding craft's own last attacker.
//!
//! Armada I and Native keep their explosions as they are ([`super::rules::explosion_credit`]).

use serde::{Deserialize, Serialize};
use sta_content::ContentDb;
use sta_core::{ContentKey, EntityId, Fixed, TICK_HZ, Tick, Vec3};

use super::rules::explosion_credit;
use crate::Sim;
use crate::world::{Fnv, Table};

/// One death explosion's shockwave, waiting for its start or growing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ring {
    /// The class of the unit that died: its `fireball` holds the rule.
    def: ContentKey,
    at: Vec3,
    /// The game-clock tick of its first update.
    starts: Tick,
    reached: Fixed,
}

/// Death shockwaves, oldest first, and each unit's last attacker. Saved, and in the digest once either exists.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DeathRings {
    rings: Vec<Ring>,
    /// Rows of units, and of craft that are gone while their self-destruct ring still grows.
    attackers: Table<EntityId>,
}

/// The snapshot record: the rings and `(unit, last attacker)` ascending.
pub(crate) type Rec = (Vec<Ring>, Vec<(EntityId, EntityId)>);

impl DeathRings {
    pub(crate) fn is_empty(&self) -> bool {
        self.rings.is_empty() && self.attackers.is_empty()
    }

    pub(crate) fn last_attacker(&self, id: EntityId) -> Option<EntityId> {
        self.attackers.get(id).copied()
    }

    pub(crate) fn forget(&mut self, id: EntityId) {
        self.attackers.remove(id);
    }

    /// Craft `old` goes on as `new`: what it hit last is `new`'s.
    pub(crate) fn replace_attacker(&mut self, old: EntityId, new: EntityId) {
        for (_, by) in self.attackers.iter_mut().filter(|(_, by)| **by == old) {
            *by = new;
        }
    }

    pub(crate) fn rec(&self) -> Rec {
        let DeathRings { rings, attackers } = self;
        (rings.clone(), attackers.iter().map(|(id, by)| (id, *by)).collect())
    }

    /// `None` unless every ring's class has a death shockwave still short of its end and the attacker rows ascend
    /// and are of units, or craft whose ring still grows (`known`).
    pub(crate) fn from_rec((rings, attackers): Rec, db: Option<&ContentDb>, known: impl Fn(EntityId) -> bool) -> Option<Self> {
        let rings_ok = rings.iter().all(|ring| {
            db.and_then(|db| reach(db, ring.def)).is_some_and(|end| ring.reached >= Fixed::ZERO && ring.reached < end)
        });
        let attackers_ok = attackers.is_empty() || db.is_some_and(|db| explosion_credit(db.profile()).goes_by_blame);
        if !rings_ok || !attackers_ok || !attackers.iter().all(|(id, _)| known(*id)) {
            return None;
        }
        Some(DeathRings { rings, attackers: Table::from_rows(attackers)? })
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("death-rings-v1");
        h.u64(self.rings.len() as u64);
        for ring in &self.rings {
            h.u64(u64::from(ring.def.0));
            for part in [ring.at.x, ring.at.y, ring.at.z, ring.reached] {
                h.fixed(part);
            }
            h.u64(ring.starts);
        }
        h.u64(self.attackers.len() as u64);
        for (id, by) in self.attackers.iter() {
            h.u64(u64::from(id.0));
            h.u64(u64::from(by.0));
        }
    }
}

/// How far the death shockwave of class `def` goes; `None` when it has none.
fn reach(db: &ContentDb, def: ContentKey) -> Option<Fixed> {
    let unit = db.unit(def)?;
    let ring = db.death_ring(unit)?;
    let radius = unit.class_radius();
    let end = radius * ring.blast.radius_factor;
    (radius > ring.minimum && end > Fixed::ZERO).then_some(end)
}

impl Sim {
    /// Unit `id` goes with its `fireball` now: its shockwave, if it has one.
    pub(crate) fn queue_death_ring(&mut self, id: EntityId) {
        let Some(db) = self.content.as_deref() else { return };
        let Some(unit) = self.units.get(id) else { return };
        if reach(db, unit.def).is_none() {
            return;
        }
        let Some(ring) = db.unit(unit.def).and_then(|def| db.death_ring(def)) else { return };
        // The first update whose age is past the delay, not at it.
        let wait = ((ring.delay * Fixed::from_int(TICK_HZ as i32)).to_bits() >> 32) as Tick;
        self.death_rings.rings.push(Ring { def: unit.def, at: unit.pos, starts: self.clock + 1 + wait, reached: Fixed::ZERO });
    }

    /// The death shockwaves' updates of this tick.
    pub(crate) fn step_death_rings(&mut self, db: &ContentDb) {
        for mut ring in std::mem::take(&mut self.death_rings.rings) {
            if ring.starts > self.clock {
                self.death_rings.rings.push(ring);
                continue;
            }
            let rule = db.unit(ring.def).and_then(|def| db.death_ring(def));
            let (Some(rule), Some(end)) = (rule, reach(db, ring.def)) else { continue };
            ring.reached = self.grow_ring(db, &rule.blast, crate::specials::Wave { at: ring.at, reached: ring.reached, end, by: EntityId::NONE, credit: None });
            if ring.reached < end {
                self.death_rings.rings.push(ring);
            }
        }
    }

    /// Note who hit each unit last in `events[from..]`: friend or foe, but only a hit its target registers.
    pub(crate) fn record_last_attackers(&mut self, from: usize) {
        let Some(db) = self.content.as_deref().filter(|db| explosion_credit(db.profile()).goes_by_blame) else { return };
        for event in &self.events[from..] {
            if let Some((target, by)) = event.registered_hit(Some(db)).filter(|(target, by)| target != by && self.units.contains(*target)) {
                self.death_rings.attackers.insert(target, by);
            }
        }
    }

    /// Note `by` as the last attacker of `target` for a hit that raises no event: a beam held on it.
    pub(crate) fn note_last_attacker(&mut self, db: &ContentDb, target: EntityId, by: EntityId) {
        if explosion_credit(db.profile()).goes_by_blame {
            self.death_rings.attackers.insert(target, by);
        }
    }

    /// The units `killed` with their killers: one whose damage names no source falls to its last attacker.
    pub(crate) fn credit_last_attackers(&self, killed: &mut [(EntityId, Option<EntityId>)]) {
        for (id, by) in killed {
            *by = match *by {
                Some(EntityId::NONE) => None,
                Some(source) => Some(source),
                None => self.death_rings.last_attacker(*id),
            };
        }
    }
}

#[cfg(test)]
#[path = "death_rings_tests.rs"]
mod tests;
