//! Shields that something took down and that come back later: a shield-disabling nebula (SIM-75), a cloak and a
//! transporter's pulse.
//!
//! Every game but Armada I runs the Armada II family's rule (read from the executables, static, the same routines in
//! every Fleet Operations engine and Roots; STA64's own profile follows it). In the original's order, once a tick
//! ([`Sim::step_shield_returns`]), before the tick's own causes ([`Sim::take_shields_down`]):
//! 1. The return: once the countdown is over the recorded points are back in one step, whatever the generator does. A
//!    derelict waits until it is crewed again.
//! 2. The disable timer: a cause sets it to [`OFF_TIME`], also while the shields are down already. When it is over and
//!    the generator has its full hit points, the generator is on again. Later damage alone does not turn it off.
//! 3. The countdown: it runs only while the shields could regenerate
//!    ([`crate::combat::damage::shield_delay_counts`]), so not before the generator is on.
//!
//! The first cause records the points and starts the countdown at the craft's `shieldDelay`; later ones change neither.
//! What starts it again is a hit on empty shields and an enemy's boarding pulse, both at `shieldDelay`, and a yard's
//! repair runs it at its own pace: it is the craft's one shield countdown. A `shieldDelay` of zero returns the points on
//! the next tick, while the timer still runs (measured on stock Armada II 1.1, as are the wait of a second and
//! `shieldDelay` after a nebula and after a single pulse, and the return to the recorded points).
//!
//! A pulse every second meets the timer just as it ends, so the countdown runs one tick per pulse and a long transfer's
//! shields return sooner after the last one (measured: one engine step per pulse).
//!
//! A Fleet Operations cloak that drops the shields starts the countdown at its own `decloakShieldDelay` and has the
//! generator off for a single step at a time ([`Sim::fleet_cloak_shields`]). So the countdown runs under the cloak: at its end the
//! points are back for one step, with that step's recharge, and the cloak records them again with a new countdown. After
//! the cloak only the rest of the current countdown is left (read from the hooks, static; measured in Roots). With a
//! delay of zero this happens on every tick, so the recorded points recharge under the cloak.
//!
//! Not measured: a maximum that fell meanwhile caps the returned points. A destroyed craft takes its record along; a
//! change of owner keeps it.
//!
//! Armada I (`Sta1Classic`): its single pool (held in the hull) is recorded on entry, held at zero inside and given back
//! in one step on the first tick outside, with no wait whatever `shieldDelay` is and no recharge from zero (measured on
//! the original, bench batch 5; read from the executable, static). A derelict gets nothing back. Its stock cloak holds
//! the pool the same way ([`Sim::a1_cloak_pools`]); the pool comes back once neither holds it.
//!
//! The state is in the digest and the snapshot once any exists.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, TICK_HZ, Tick};

use crate::combat::boarding::{TransportRules, shield_delay};
use crate::combat::rules::ShieldReturn;
use crate::command::Subsystem;
use crate::world::Fnv;
use crate::Sim;

/// The generator's off-time from the last tick of a nebula, a stock cloak or a pulse (read from the executable, static:
/// the disable timer is raised to at least one second).
pub(crate) const OFF_TIME: Tick = TICK_HZ as Tick;

/// The same for a Fleet Operations cloak: the step it runs in (read from the hooks, static; measured in Roots).
const CLOAK_OFF_TIME: Tick = 1;

/// One craft whose shield generator a cause disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Row {
    /// The four pools as they were before the first cause. `None`: they are back, the generator is not yet.
    points: Option<[Fixed; 4]>,
    /// Ticks the countdown to the return still has to run.
    wait: Tick,
    /// The last tick the disable timer runs.
    off_until: Tick,
    /// The generator has not come back since the last cause.
    offline: bool,
}

/// Craft whose shields something took down and has yet to give back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NebulaShields {
    rows: BTreeMap<EntityId, Row>,
}

/// `(craft, pool bits x4, countdown, last tick of the disable timer, generator off)`.
pub type ShieldReturnRow = (EntityId, Option<[i64; 4]>, Tick, Tick, bool);

/// The snapshot form of [`NebulaShields`], ascending craft.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NebulaShieldsRec {
    pub version: u8,
    pub rows: Vec<ShieldReturnRow>,
}

impl NebulaShields {
    /// Version 1 had other rows; without any it is the same record.
    const VERSION: u8 = 2;

    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(crate) fn remove_entity(&mut self, id: EntityId) {
        self.rows.remove(&id);
    }

    /// A cause disables the generator of `id` until `off_until`. Points already on record and their countdown stand;
    /// else `now` is recorded, to return after `wait`: true then.
    pub(crate) fn down(&mut self, id: EntityId, now: [Fixed; 4], wait: Tick, off_until: Tick) -> bool {
        let row = self.rows.entry(id).or_insert(Row { points: None, wait: 0, off_until, offline: true });
        (row.off_until, row.offline) = (row.off_until.max(off_until), true);
        let first = row.points.is_none();
        if first {
            (row.points, row.wait) = (Some(now), wait);
        }
        first
    }

    /// A replacement takes over `points`, which return on its first step, and a disable timer.
    pub(crate) fn hand_over(&mut self, id: EntityId, points: Option<[Fixed; 4]>, off_until: Option<Tick>, now: Tick) {
        self.rows.insert(id, Row { points, wait: 0, off_until: off_until.unwrap_or(now), offline: off_until.is_some() });
    }

    /// The points remembered for the return.
    pub(crate) fn recorded(&self, id: EntityId) -> Option<[Fixed; 4]> {
        self.rows.get(&id).and_then(|r| r.points)
    }

    /// Whether the shields of `id` may not regenerate: they wait for their return, or the generator is off.
    pub(crate) fn held(&self, id: EntityId) -> bool {
        self.rows.get(&id).is_some_and(|r| r.points.is_some() || r.offline)
    }

    /// Whether the generator of `id` is off since a cause.
    pub(crate) fn generator_off(&self, id: EntityId) -> bool {
        self.rows.get(&id).is_some_and(|r| r.offline)
    }

    /// The craft whose generator is off since a cause, ascending.
    pub(crate) fn generators_off(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.rows.iter().filter(|(_, r)| r.offline).map(|(&id, _)| id)
    }

    /// Whether the disable timer of `id` still runs once step `step` has counted it down.
    pub(crate) fn timer_after(&self, id: EntityId, step: Tick) -> bool {
        self.rows.get(&id).is_some_and(|r| r.off_until > step)
    }

    /// Armada I records the pool `now` of `id`, unless it has: it takes no part in the generator's state.
    pub(crate) fn hold_pool(&mut self, id: EntityId, now: Fixed) {
        self.rows.entry(id).or_insert(Row { points: Some([now, Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]), wait: 0, off_until: 0, offline: false });
    }

    /// Whether Armada I holds the pool of `id` at zero ([`Self::hold_pool`]).
    pub(crate) fn pool_held(&self, id: EntityId) -> bool {
        self.rows.get(&id).is_some_and(|r| r.points.is_some() && r.off_until == 0)
    }

    /// The last tick the generator's disable timer runs.
    pub(crate) fn off_until(&self, id: EntityId) -> Option<Tick> {
        self.rows.get(&id).map(|r| r.off_until)
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.rows.is_empty() {
            return;
        }
        h.str("shield-returns");
        h.u64(self.rows.len() as u64);
        for (id, &Row { points, wait, off_until, offline }) in &self.rows {
            h.u64(u64::from(id.0));
            h.u64(u64::from(points.is_some()));
            for p in points.unwrap_or_default() {
                h.u64(p.to_bits() as u64);
            }
            h.u64(wait);
            h.u64(off_until);
            h.u64(u64::from(offline));
        }
    }

    pub(crate) fn to_rec(&self) -> NebulaShieldsRec {
        let NebulaShields { rows } = self;
        let row = |(&id, &Row { points, wait, off_until, offline }): (&EntityId, &Row)| (id, points.map(|p| p.map(Fixed::to_bits)), wait, off_until, offline);
        NebulaShieldsRec { version: Self::VERSION, rows: rows.iter().map(row).collect() }
    }

    /// Ascending craft that exist; pools in `0..=1_000_000_000` units; no timer longer than [`OFF_TIME`] after `tick`.
    pub(crate) fn from_rec(rec: NebulaShieldsRec, tick: Tick, exists: impl Fn(EntityId) -> bool) -> Option<NebulaShields> {
        const LIMIT: i64 = 1_000_000_000i64 << 32;
        if rec.version != Self::VERSION && !(rec.version == 1 && rec.rows.is_empty()) || !rec.rows.windows(2).all(|w| w[0].0 < w[1].0) {
            return None;
        }
        let ok = rec.rows.iter().all(|(id, points, _, off_until, _)| {
            exists(*id) && points.iter().flatten().all(|p| (0..=LIMIT).contains(p)) && *off_until <= tick.saturating_add(OFF_TIME)
        });
        let row = |(id, points, wait, off_until, offline): ShieldReturnRow| (id, Row { points: points.map(|p| p.map(Fixed::from_bits)), wait, off_until, offline });
        ok.then(|| NebulaShields { rows: rec.rows.into_iter().map(row).collect() })
    }
}

impl Sim {
    /// The Armada II family's repair at a yard or by a repair ship's beam runs the craft's shield countdown `advance`
    /// ticks at once ([`crate::repair::service::SHIELD_REPAIR_PACE`] times the repair's rate; read from the executables, static,
    /// every Fleet Operations engine alike), with no generator, derelict or repair gate, and regenerates only with what is left after the wait
    /// ends. The wait is the craft's one countdown: the empty-pool hold, an enemy's boarding pulse and the wait of
    /// recorded points for their return. Returns the ticks of regeneration left over (zero while a return is
    /// due: the recorded value comes back instead). STA64 counts in whole ticks: a part tick still to wait is a tick.
    pub(crate) fn dock_shield_countdown(&mut self, id: EntityId, advance: Fixed) -> Fixed {
        let tick = self.clock;
        self.restart_shield_return(id, tick);
        let Some(unit) = self.units.get(id) else { return Fixed::ZERO };
        let pools = if unit.shields.directional { 4 } else { 1 };
        let returning = self.nebula_shields.rows.get_mut(&id).filter(|r| r.points.is_some());
        let wait = match &returning {
            Some(row) => row.wait,
            None => (0..pools).map(|p| self.zero_shield_holds.until(id, p)).chain(self.transports.target_hold(id)).max().unwrap_or(0).saturating_sub(tick),
        };
        let left_over = advance - Fixed::from_int(wait.min(i32::MAX as Tick) as i32);
        let rest = if left_over >= Fixed::ZERO { 0 } else {
            // The part tick still to wait counts as a whole one.
            let bits = (-left_over).to_bits();
            ((bits + (1 << 32) - 1) >> 32) as Tick
        };
        if let Some(row) = returning {
            row.wait = rest;
            return Fixed::ZERO;
        }
        for pool in 0..pools {
            if self.zero_shield_holds.until(id, pool) > tick {
                if rest == 0 { self.zero_shield_holds.clear_pool(id, pool) } else { self.zero_shield_holds.set(id, pool, tick + rest) }
            }
        }
        if let Some(until) = self.transports.holds.get_mut(&id) {
            *until = tick + rest;
        }
        left_over.max(Fixed::ZERO)
    }

    /// A nebula, a stock cloak or a pulse takes the shields of `id` down on this tick, to return after the class's
    /// `shieldDelay`.
    pub(crate) fn take_shields_down(&mut self, db: &ContentDb, id: EntityId) {
        let default = TransportRules::of(db).target_shield_hold;
        let Some(u) = self.units.get(id) else { return };
        let wait = db.unit(u.def).map_or(default, |def| shield_delay(db, def, default));
        self.record_shields(id, wait, OFF_TIME);
    }

    /// A cause empties the shields of `id` on this tick and disables their generator for `off_time`. The points are
    /// recorded, to return after `wait`, unless some are already.
    fn record_shields(&mut self, id: EntityId, wait: Tick, off_time: Tick) {
        let Some(u) = self.units.get_mut(id) else { return };
        let now = std::mem::replace(&mut u.shields.now, [Fixed::ZERO; 4]);
        if self.nebula_shields.down(id, now, wait, self.clock + off_time) {
            // The record starts the countdown anew: what a hit or a boarding pulse left of it is gone.
            (0..4).for_each(|pool| self.zero_shield_holds.clear_pool(id, pool));
            self.transports.holds.remove(&id);
        }
    }

    /// A hit on empty shields or an enemy's boarding pulse since the last tick started the countdown of recorded points
    /// again: their holds, which only wait for the regeneration, become it. `counted` is the last tick the countdown has
    /// behind it.
    fn restart_shield_return(&mut self, id: EntityId, counted: Tick) {
        let Some(row) = self.nebula_shields.rows.get_mut(&id).filter(|r| r.points.is_some()) else { return };
        let hold = (0..4).map(|pool| self.zero_shield_holds.until(id, pool)).chain(self.transports.target_hold(id)).max().unwrap_or(0);
        if hold > 0 {
            row.wait = hold.saturating_sub(counted);
        }
        (0..4).for_each(|pool| self.zero_shield_holds.clear_pool(id, pool));
        self.transports.holds.remove(&id);
    }

    /// The Armada II family's shield returns of the tick, before its causes and its recharge (see the module docs).
    pub(crate) fn step_shield_returns(&mut self, db: &ContentDb) {
        if self.nebula_shields.is_empty() || ShieldReturn::of(db.profile()) == ShieldReturn::HealthPoolAtOnce {
            return;
        }
        let tick = self.clock;
        for id in self.nebula_shields.rows.keys().copied().collect::<Vec<_>>() {
            self.restart_shield_return(id, tick.saturating_sub(1));
            let damaged = self.subsystem_state(id, Subsystem::Shields).is_some_and(|(_, damage)| damage > Fixed::ZERO);
            let stands_still = self.subsystems.get(id).is_some_and(|r| r.derelict) || self.specials.update_skipped(db.profile(), id, tick);
            let Some(unit) = self.units.get_mut(id).filter(|u| super::affected(u)) else {
                self.nebula_shields.remove_entity(id);
                continue;
            };
            let Some(row) = self.nebula_shields.rows.get_mut(&id) else { continue };
            if stands_still {
                row.off_until += Tick::from(row.off_until >= tick);
            } else {
                if row.wait == 0 && let Some(points) = row.points.take() {
                    let pools = if unit.shields.directional { 4 } else { 1 };
                    let caps = unit.shields.caps();
                    for ((now, was), cap) in unit.shields.now[..pools].iter_mut().zip(points).zip(caps) {
                        *now = was.min(cap);
                    }
                }
                row.offline &= tick < row.off_until || damaged;
            }
            if row.points.is_some() {
                unit.shields.now = [Fixed::ZERO; 4];
                let counts = !stands_still && !row.offline
                    && crate::combat::damage::shield_delay_counts(unit, db, &self.switches, &self.subsystems, &self.specials, tick);
                row.wait -= Tick::from(counts && row.wait > 0);
            } else if !row.offline && tick > row.off_until {
                self.nebula_shields.remove_entity(id);
            }
        }
    }

    /// Before the tick's recharge: remembers the shields of every craft inside a
    /// shield-disabling kind (the value on entry is the one before this tick's
    /// recharge). Returns those craft, ascending, for Armada I's return.
    pub(crate) fn nebula_shields_enter(&mut self, db: &ContentDb, inside: &super::Inside) -> Vec<EntityId> {
        let mut now = Vec::new();
        for (id, keys) in &inside.rows {
            if !keys.iter().filter_map(|k| super::effects(db, *k)).any(|e| e.disable_shields) {
                continue;
            }
            let Some(u) = self.units.get(*id).filter(|u| super::affected(u)) else { continue };
            now.push(*id);
            if ShieldReturn::of(db.profile()) != ShieldReturn::HealthPoolAtOnce {
                self.take_shields_down(db, *id);
            } else if db.unit(u.def).is_some_and(|def| crate::combat::damage::a1_health(u, def, db)) {
                let pool = if u.hull[0] == crate::combat::casualty::A1_HEALTH_ZERO { Fixed::ZERO } else { u.hull[0] };
                self.nebula_shields.hold_pool(*id, pool);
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
            self.nebula_shields.hold_pool(id, pool);
            u.hull[0] = crate::combat::casualty::A1_HEALTH_ZERO;
        }
        ids
    }

    /// The Armada II family's stock cloaking devices (read from the executables, static; the
    /// return wait measured on stock Armada II): the shields are recorded when the engage starts,
    /// held at zero without regeneration to the end of the decloak, and return as after a shield-disabling nebula.
    /// Roots does so only for a device whose `unsafeCloakDistance` is not zero.
    pub(crate) fn a2_cloak_shields(&mut self, db: &ContentDb) {
        if !db.profile().is_armada2() || self.specials.cloak_is_empty() {
            return;
        }
        let ids: Vec<EntityId> = self.units.iter()
            .filter(|u| super::affected(u) && self.specials.cloak_state(u.id).is_some())
            .filter(|u| db.unit(u.def)
                .and_then(|def| crate::specials::cloak_def(db, def))
                .is_some_and(|c| c.stock_class && db.weapon(c.weapon).is_some_and(|w| !w.cloak_keeps_shields)))
            .map(|u| u.id)
            .collect();
        for id in ids {
            self.take_shields_down(db, id);
        }
    }

    /// The Fleet Operations cloaks that drop the shields (see the module docs), after the tick's recharge.
    pub(crate) fn fleet_cloak_shields(&mut self, db: &ContentDb) {
        for (id, delay) in self.fleet_cloaks_without_shields(db) {
            self.record_shields(id, delay, CLOAK_OFF_TIME);
        }
    }

    /// Armada I, after the nebula effects of the tick: craft that are out of every shield-disabling kind and cloak
    /// (`inside` lists those still in, ascending) get their health pool back.
    pub(crate) fn a1_shield_returns(&mut self, db: &ContentDb, inside: &[EntityId]) {
        if self.nebula_shields.is_empty() || ShieldReturn::of(db.profile()) != ShieldReturn::HealthPoolAtOnce {
            return;
        }
        let ids: Vec<EntityId> = self.nebula_shields.rows.keys().copied().filter(|id| inside.binary_search(id).is_err()).collect();
        for id in ids {
            let pool = self.nebula_shields.recorded(id).map_or(Fixed::ZERO, |p| p[0]);
            self.nebula_shields.remove_entity(id);
            let derelict = self.subsystems.get(id).is_some_and(|r| r.derelict);
            if let Some(u) = self.units.get_mut(id).filter(|u| super::affected(u) && !derelict) && pool > u.hull[0] {
                u.hull[0] = pool.min(u.hull[1]);
            }
        }
    }
}
