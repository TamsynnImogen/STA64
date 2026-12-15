//! Shields after leaving a shield-disabling nebula (SIM-75, slice 2).
//!
//! Armada II family (static, #1775): one second disabled, then a fully
//! repaired generator, then the craft's shieldDelay. A `shieldDelay` of zero
//! skips the second off: the shields are back on the first tick outside
//! (measured on stock Armada II 1.1, with zero, short, default and long delays;
//! a positive delay waits about one second longer than itself). The four-second fallback
//! for missing data and Native is the earlier stock single-run estimate.
//! Return to the entry value followed by recharge is measured on stock
//! Armada II 1.1 (five partial-shield samples over two classes).
//! The record is taken on the first
//! tick the shields are switched off and kept: not overwritten while the craft
//! stays inside or comes back during the delay.
//! - While a craft (or station, which never leaves) is inside a kind with `disableShields`, its shields are held
//!   at 0 (slice 1) and the value it had on entering is remembered.
//! - After it is out of every such kind, the shields stay at 0 for
//!   the return interval, then return in one step to the remembered value (not a
//!   recharge from 0).
//!
//! Edge cases, all **not measured**; the simplest reading of the above:
//! - Back inside during the delay: the remembered value is kept, the delay
//!   starts over at the next leaving.
//! - Entering with the shields already at 0: that 0 is the remembered value,
//!   so nothing comes back (the normal recharge goes on).
//! - Native still drops the record if the generator is off when the delay
//!   ends. Derelicts cannot receive the restored shields.
//! - Destroyed or removed during the delay: the state goes with it. A change of
//!   owner or a capture does not touch it.
//! - Two overlapping kinds with `disableShields`: it is "out" when out of both.
//! - A maximum that fell meanwhile caps the restored value at it.
//! - Armada I (`Sta1Classic`): its single pool (held in the hull) is recorded on entry, held at
//!   zero inside and given back in one step on the first tick outside, with no wait whatever
//!   `shieldDelay` is and no recharge from zero (measured on the original, bench batch 5; read
//!   from the executable, static). A derelict gets nothing back. Its stock cloak holds the pool
//!   the same way ([`Sim::a1_cloak_pools`]); the pool comes back once neither holds it.
//! - The Armada II family's stock cloak holds and returns the shields through the same rows
//!   ([`Sim::a2_cloak_shields`]).
//!
//! The state is in the digest and the snapshot (format 39) once any exists.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, TICK_HZ, Tick};

use crate::command::Subsystem;
use crate::world::Fnv;
use crate::Sim;

/// Total fallback wait after leaving, in ticks. Measured on
/// stock Armada II 1.1 (single runs, two classes); interim, not a data key.
pub const RETURN_DELAY: Tick = 4 * TICK_HZ as Tick;

/// One craft's remembered shields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Row {
    /// The four pools as they were on entering.
    pub entry: [Fixed; 4],
    /// First tick outside, shifted forward by ticks waiting on the generator. None inside.
    pub left: Option<Tick>,
}

/// Craft whose shields a nebula took and has yet to give back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NebulaShields {
    rows: BTreeMap<EntityId, Row>,
}

/// The snapshot form of [`NebulaShields`] (format 39).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NebulaShieldsRec {
    pub version: u8,
    /// `(craft, pool bits x4, left + 1 or 0)`, ascending craft.
    pub rows: Vec<(EntityId, [i64; 4], Tick)>,
}

impl NebulaShields {
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(crate) fn remove_entity(&mut self, id: EntityId) {
        self.rows.remove(&id);
    }

    /// The craft is inside a shield-disabling kind this tick, its pools as they are now.
    pub(crate) fn inside(&mut self, id: EntityId, now: [Fixed; 4]) {
        let row = self.rows.entry(id).or_insert(Row { entry: now, left: None });
        row.left = None;
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.rows.is_empty() {
            return;
        }
        h.str("nebula-shields-v1");
        h.u64(self.rows.len() as u64);
        for (id, r) in &self.rows {
            h.u64(u64::from(id.0));
            for p in r.entry {
                h.u64(p.to_bits() as u64);
            }
            h.u64(r.left.map_or(0, |t| t + 1));
        }
    }

    pub(crate) fn to_rec(&self) -> NebulaShieldsRec {
        NebulaShieldsRec { version: 1, rows: self.rows.iter().map(|(id, r)| (*id, r.entry.map(Fixed::to_bits), r.left.map_or(0, |t| t + 1))).collect() }
    }

    /// Ascending craft that exist; pools in `0..=1_000_000_000` units; no leave tick after `tick`.
    pub(crate) fn from_rec(rec: NebulaShieldsRec, tick: Tick, exists: impl Fn(EntityId) -> bool) -> Option<NebulaShields> {
        const LIMIT: i64 = 1_000_000_000i64 << 32;
        if rec.version != 1 || !rec.rows.windows(2).all(|w| w[0].0 < w[1].0) {
            return None;
        }
        let ok = rec.rows.iter().all(|(id, pools, left)| exists(*id) && pools.iter().all(|p| (0..=LIMIT).contains(p)) && left.saturating_sub(1) <= tick);
        ok.then(|| NebulaShields {
            rows: rec.rows.into_iter().map(|(id, p, left)| (id, Row { entry: p.map(Fixed::from_bits), left: left.checked_sub(1) })).collect(),
        })
    }
}

impl Sim {
    /// Before the tick's recharge: remembers the shields of every craft inside a
    /// shield-disabling kind (the value on entry is the one before this tick's
    /// recharge). Returns those craft, ascending.
    pub(crate) fn nebula_shields_enter(&mut self, db: &ContentDb, inside: &super::Inside) -> Vec<EntityId> {
        let mut now = Vec::new();
        for (id, keys) in &inside.rows {
            if !keys.iter().filter_map(|k| super::effects(db, *k)).any(|e| e.disable_shields) {
                continue;
            }
            let Some(u) = self.units.get(*id).filter(|u| super::affected(u)) else { continue };
            now.push(*id);
            if db.profile() != Profile::Sta1Classic {
                self.nebula_shields.inside(*id, u.shields.now);
            } else if db.unit(u.def).is_some_and(|def| crate::combat::damage::a1_health(u, def, db)) {
                let pool = if u.hull[0] == crate::combat::casualty::A1_HEALTH_ZERO { Fixed::ZERO } else { u.hull[0] };
                self.nebula_shields.inside(*id, [pool, Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
            }
        }
        now
    }

    /// Armada I (measured on the original, bench batch 5): a craft under its stock cloak shows no
    /// health pool, and gets the value it had back in one step on the tick the decloak ends, with
    /// no recharge. The pool is recorded and held as a shield-disabling nebula holds it (the
    /// same rows), from the engage to the end of the decloak. The full cloak and its end are
    /// measured; the engage and decloak halves are read from the executable, static (not
    /// measured). Returns those craft, ascending.
    pub(crate) fn a1_cloak_pools(&mut self, db: &ContentDb) -> Vec<EntityId> {
        if db.profile() != Profile::Sta1Classic || self.specials.cloak_is_empty() {
            return Vec::new();
        }
        let ids: Vec<EntityId> = self.units.iter()
            .filter(|u| super::affected(u) && self.specials.cloak_state(u.id).is_some()
                && db.unit(u.def).is_some_and(|def| crate::combat::damage::a1_health(u, def, db)))
            .map(|u| u.id)
            .collect();
        for &id in &ids {
            let Some(u) = self.units.get_mut(id) else { continue };
            let pool = if u.hull[0] == crate::combat::casualty::A1_HEALTH_ZERO { Fixed::ZERO } else { u.hull[0] };
            self.nebula_shields.inside(id, [pool, Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
            u.hull[0] = crate::combat::casualty::A1_HEALTH_ZERO;
        }
        ids
    }

    /// The Armada II family's stock cloaking devices (read from the executables, static; the
    /// return wait measured on stock Armada II): the shields are recorded when the engage starts,
    /// held at zero without regeneration to the end of the decloak, and come back in one step at
    /// the recorded value after the generator's short off-time plus the craft's `shieldDelay`,
    /// as after a shield-disabling nebula (the same rows and wait, [`Sim::nebula_shields_tail`]).
    /// Roots does so only for a device whose `unsafeCloakDistance` is not zero; the Fleet
    /// Operations cloak keeps its own rule. Returns those craft, ascending.
    pub(crate) fn a2_cloak_shields(&mut self, db: &ContentDb) -> Vec<EntityId> {
        if !db.profile().is_armada2() || self.specials.cloak_is_empty() {
            return Vec::new();
        }
        let ids: Vec<EntityId> = self.units.iter()
            .filter(|u| super::affected(u) && self.specials.cloak_state(u.id).is_some())
            .filter(|u| db.unit(u.def)
                .and_then(|def| crate::specials::cloak_def(db, def))
                .is_some_and(|c| c.stock_class && db.weapon(c.weapon).is_some_and(|w| !w.cloak_keeps_shields)))
            .map(|u| u.id)
            .collect();
        for &id in &ids {
            let Some(u) = self.units.get_mut(id) else { continue };
            self.nebula_shields.inside(id, u.shields.now);
            u.shields.now = [Fixed::ZERO; 4];
        }
        ids
    }

    /// After the nebula effects of the tick: craft that are out of every
    /// shield-disabling kind (`inside` lists those still in, ascending) wait,
    /// then get their entry value back.
    pub(crate) fn nebula_shields_tail(&mut self, inside: &[EntityId]) {
        if self.nebula_shields.is_empty() {
            return;
        }
        let tick = self.clock;
        let ids: Vec<EntityId> = self.nebula_shields.rows.keys().copied().filter(|id| inside.binary_search(id).is_err()).collect();
        for id in ids {
            let Some(unit) = self.units.get(id).filter(|u| super::affected(u)) else {
                self.nebula_shields.remove_entity(id);
                continue;
            };
            if self.content.as_deref().is_some_and(|db| db.profile() == Profile::Sta1Classic) {
                let entry = self.nebula_shields.rows.get(&id).map_or(Fixed::ZERO, |r| r.entry[0]);
                self.nebula_shields.remove_entity(id);
                let derelict = self.subsystems.get(id).is_some_and(|r| r.derelict);
                if let Some(u) = self.units.get_mut(id).filter(|_| !derelict) && entry > u.hull[0] {
                    u.hull[0] = entry.min(u.hull[1]);
                }
                continue;
            }
            let db = self.content.as_deref().filter(|db| db.profile().is_armada2());
            let off = TICK_HZ as Tick;
            // A `shieldDelay` of zero returns the shields on the first tick outside, without the
            // second off (measured on stock Armada II 1.1, #1775).
            let delay = db.and_then(|db| db.unit(unit.def))
                .and_then(|def| def.transport.shield_delay)
                .map_or(RETURN_DELAY, |seconds| if seconds <= Fixed::ZERO { 0 } else { off.saturating_add(crate::combat::boarding::ticks(seconds)) });
            let (on, damage) = self.subsystem_state(id, Subsystem::Shields).unwrap_or_default();
            let Some(row) = self.nebula_shields.rows.get_mut(&id) else { continue };
            let left = *row.left.get_or_insert(tick);
            let entry = row.entry;
            let elapsed = tick.saturating_sub(left);
            // Keep the timer at the re-enable boundary until fully repaired.
            // Later damage alone does not turn a working generator off.
            let blocked = db.is_some() && elapsed >= off && (!on || (elapsed == off && damage > Fixed::ZERO));
            if blocked {
                row.left = Some(left + 1);
            }
            if blocked || elapsed < delay {
                if let Some(u) = self.units.get_mut(id) {
                    u.shields.now = [Fixed::ZERO; 4];
                }
                continue;
            }
            self.nebula_shields.remove_entity(id);
            let derelict = self.subsystems.get(id).is_some_and(|r| r.derelict);
            if let Some(u) = self.units.get_mut(id).filter(|_| on && !derelict) {
                let pools = if u.shields.directional { 4 } else { 1 };
                let caps = u.shields.caps();
                for ((now, was), cap) in u.shields.now[..pools].iter_mut().zip(entry).zip(caps) {
                    *now = was.min(cap);
                }
            }
        }
    }
}
