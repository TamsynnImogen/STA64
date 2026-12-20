//! The probe torpedo (`probetorpedo` ordnance), Armada II family (read from the executables, static;
//! the Fleet Operations hooks leave it alone).
//!
//! A non-special area launcher whose ordnance is a probe fires one probe at each craft it hits, from
//! the launcher ([`crate::combat::weapons::Weapons`]; `sta_content::ProbeDef`). The probe flies at the
//! ordnance's `shotSpeed`, turning toward its target craft while that lives, and stops for good once
//! within a step of the point it was fired at: where the target was when it fired, so a probe after a
//! craft that moved off may never stop. It scans `rangeScan` around where it is, from launch on, for its
//! owner's team as a craft's sensors do (live sight and explored ground alike), until its `lifeSpan`
//! from launch runs out; without one it lasts for ever. It does no damage, never collides and nothing
//! can target it. In Roots its scanner also sees cloaked craft when the ordnance sets `detectCloak`.
//!
//! The live probes are sim state: hashed, and saved as a record of their own.

use serde::{Deserialize, Serialize};
use sta_content::ContentDb;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use crate::world::{Entities, Fnv};

/// One probe in the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Probe {
    /// Its owner: the launcher's owner when it fired.
    pub(crate) owner: PlayerId,
    /// The launcher weapon, whose [`sta_content::ProbeDef`] and `shotSpeed` the probe follows.
    pub(crate) weapon: ContentKey,
    pub(crate) at: Vec3,
    /// The point it was fired at, where it stops.
    pub(crate) goal: Vec3,
    /// The craft it turns toward; [`EntityId::NONE`] for a point.
    pub(crate) target: EntityId,
    /// It has reached its point and moves no more.
    pub(crate) stopped: bool,
    /// The tick it is gone on; `Tick::MAX` for none.
    pub(crate) expires: Tick,
}

/// What the sensor pass needs of a live probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Eye {
    pub(crate) owner: PlayerId,
    pub(crate) pos: Vec3,
    pub(crate) range: Fixed,
    pub(crate) sees_cloaked: bool,
}

impl super::Specials {
    /// The live probes, in launch order.
    #[cfg(test)]
    pub(crate) fn probes(&self) -> &[Probe] {
        &self.probes
    }

    /// A probe of `owner` fired by `weapon` from `at` at `goal` (and at `target`, a craft, or
    /// [`EntityId::NONE`]); nothing for a weapon that fires no probe.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn launch_probe(&mut self, db: &ContentDb, now: Tick, owner: PlayerId, weapon: ContentKey, at: Vec3, goal: Vec3, target: EntityId) {
        let Some(probe) = db.weapon(weapon).and_then(|w| w.probe) else { return };
        let expires = probe.life.map_or(Tick::MAX, |life| now.saturating_add(life));
        self.probes.push(Probe { owner, weapon, at, goal, target, stopped: false, expires });
    }

    /// One tick of the probes: the expired ones go, the others fly on.
    pub(crate) fn step_probes(&mut self, db: &ContentDb, units: &Entities, now: Tick) {
        self.probes.retain_mut(|p| {
            if now >= p.expires {
                return false;
            }
            if p.stopped {
                return true;
            }
            let step = db.weapon(p.weapon).map_or(Fixed::ZERO, |w| w.shot_speed) / Fixed::from_int(TICK_HZ as i32);
            if length(sub(p.goal, p.at)) <= step {
                p.at = p.goal;
                p.stopped = true;
                return true;
            }
            let aim = units.get(p.target).filter(|t| t.hull[0] > Fixed::ZERO).map_or(p.goal, |t| t.pos);
            let d = sub(aim, p.at);
            let distance = length(d);
            if distance > Fixed::ZERO && step > Fixed::ZERO {
                let f = step / distance;
                p.at = Vec3 { x: p.at.x + d.x * f, y: p.at.y + d.y * f, z: p.at.z + d.z * f };
            }
            true
        });
    }

    /// The probes' scanners, in launch order.
    pub(crate) fn probe_eyes(&self, db: Option<&ContentDb>) -> Vec<Eye> {
        let Some(db) = db else { return Vec::new() };
        self.probes
            .iter()
            .filter_map(|p| {
                let probe = db.weapon(p.weapon)?.probe?;
                (probe.scan > Fixed::ZERO).then_some(Eye { owner: p.owner, pos: p.at, range: probe.scan, sees_cloaked: probe.sees_cloaked })
            })
            .collect()
    }

    pub(crate) fn hash_probes(&self, h: &mut Fnv) {
        if self.probes.is_empty() {
            return;
        }
        h.str("probes-v1");
        h.u64(self.probes.len() as u64);
        for p in &self.probes {
            h.u64(p.owner.0 as u64);
            h.u64(p.weapon.0 as u64);
            for v in [p.at.x, p.at.y, p.at.z, p.goal.x, p.goal.y, p.goal.z] {
                h.fixed(v);
            }
            h.u64(p.target.0 as u64);
            h.u64(u64::from(p.stopped));
            h.u64(p.expires);
        }
    }

    /// The live probes for the snapshot, in launch order.
    pub(crate) fn probe_rows(&self) -> Vec<Probe> {
        self.probes.clone()
    }

    /// Restore [`Self::probe_rows`]: `None` for a probe whose weapon fires none.
    pub(crate) fn restore_probes(&mut self, rows: Vec<Probe>, db: Option<&ContentDb>) -> Option<()> {
        if !rows.is_empty() && !db.is_some_and(|db| rows.iter().all(|p| db.weapon(p.weapon).is_some_and(|w| w.probe.is_some()))) {
            return None;
        }
        self.probes = rows;
        Some(())
    }
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x - b.x, y: a.y - b.y, z: a.z - b.z }
}

fn length(v: Vec3) -> Fixed {
    (v.x * v.x + v.y * v.y + v.z * v.z).sqrt()
}
