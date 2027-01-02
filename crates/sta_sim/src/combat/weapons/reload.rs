//! Reload times: a weapon's first wait, the wait after a shot, the cannon's numbered cycle and the crew's factor.

use super::*;

/// A draw from the sim's RNG in [0, 1).
pub(in crate::combat) fn draw(rng: &mut Rng) -> Fixed {
    Fixed::from_bits((rng.next_u64() >> 32) as i64)
}

/// Whole ticks of `refire` ticks scaled by `factor`.
pub(super) fn scaled(refire: u64, factor: Fixed) -> u64 {
    let t = Fixed::from_int(refire.min(i32::MAX as u64) as i32) * factor;
    (t.to_bits() >> 32).max(0) as u64
}

/// Ticks of initial reload (SIM-35). `initialShotDelayModifier` m: absent
/// reads as -1 (the engine's default; stock has no such key), 0 -> none,
/// m > 0 -> `shotDelay` x m, m < 0 -> U[0, -m) x `shotDelay`. Evidence: a
/// special launcher measured on stock and Roots; for regular weapons the
/// rule is read from the engine's code only (not measured).
fn initial_reload(w: &sta_content::WeaponDef, rng: &mut Rng) -> u64 {
    if w.refire == 0 {
        return 0;
    }
    let m = w.initial_shot_delay_modifier.unwrap_or(-Fixed::ONE);
    if m == Fixed::ZERO {
        0
    } else if m > Fixed::ZERO {
        scaled(w.refire, m)
    } else {
        scaled(w.refire, draw(rng) * -m)
    }
}

/// Whether a weapon keeps a shot timer from the moment it is made.
fn keeps_shot_timer(db: &ContentDb, w: &sta_content::WeaponDef) -> bool {
    // A probe launcher keeps its shot timer whatever the timing switch says: it fires only on it.
    w.kind != WeaponKind::PointDefence && (db.weapon_features(w).weapon_shot_timing || probes::fires_by_itself(w))
}

/// Ticks a weapon made now waits before its first shot.
pub(crate) fn first_reload(db: &ContentDb, w: &sta_content::WeaponDef, rng: &mut Rng) -> u64 {
    if !keeps_shot_timer(db, w) {
        return 0;
    }
    // The first shot comes from `shotDelay`, never from the numbered cycle (measured in Roots on
    // effect objects; the other hooks static); Native starts its cycle at the first delay.
    match fleet_ops_cycle(db, w).filter(|_| crate::specials::rules::weapon_start(db.profile()).cycle_times_first_shot) {
        Some(cycle) => cycle.delays[0],
        None => initial_reload(w, rng),
    }
}

/// Ticks until the weapon may shoot again: `shotDelay` and, under
/// `weapon_shot_timing`, 0 to 5 % jitter from the sim's RNG unless the
/// weapon sets `ignoreShotDelayEffects`. Apply the supplied multipliers before
/// rounding to whole ticks.
pub(crate) fn shot_reload(timing: bool, w: &sta_content::WeaponDef, factor: Fixed, rng: &mut Rng) -> u64 {
    reload_delay(w.refire, timing && !w.ignore_shot_delay_effects, factor, rng)
}

pub(crate) fn reload_delay(delay: u64, jitter: bool, factor: Fixed, rng: &mut Rng) -> u64 {
    if jitter && delay > 0 {
        let jitter = draw(rng) * Fixed::from_int(5) / Fixed::from_int(100);
        scaled(delay, factor * (Fixed::ONE + jitter)).max(1)
    } else if factor != Fixed::ONE {
        scaled(delay, factor).max(1)
    } else {
        delay.max(1)
    }
}

/// A mount of a cannon that banks shots ([`sta_content::def::ShotBank`]). The bank itself is how far the mount's
/// ready tick lies in the past.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BankMount {
    /// The target the weapon was last set on; the bank stands while it exists.
    pub(in crate::combat) target: EntityId,
    /// No shot before this tick (`minimumShotInterval` after the last one).
    pub(in crate::combat) not_before: u64,
}

/// CannonImp and numbered point defence state. The idle timer starts when the
/// reload reaches zero (read from the executable, static).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CannonProgress {
    pub(super) next: u32,
    pub(crate) reset_at: Option<u64>,
}

impl CannonProgress {
    /// Is this a place in the numbered delay cycle of `weapon`?
    pub(crate) fn fits(&self, db: &ContentDb, weapon: &sta_content::WeaponDef) -> bool {
        fleet_ops_cycle(db, weapon).is_some_and(|cycle| (self.next as usize) < cycle.delays.len()
            && self.reset_at.is_some() == (cycle.ready_idle_reset > 0))
    }

    /// The numbered delay the last shot took (a cannon that has not fired has no progress). Where the cycle repeats
    /// from a later delay, its first pass up to there is taken for a later one: the place alone does not tell them
    /// apart.
    fn last_delay(&self, cycle: &sta_content::def::CannonCycleDef) -> u64 {
        let next = self.next as usize;
        let last = if next == cycle.repeat_at { cycle.delays.len() } else { next }.saturating_sub(1);
        cycle.delays[last]
    }

    pub(super) fn shot(&mut self, tick: u64, cycle: &sta_content::def::CannonCycleDef, jitter: bool, factor: Fixed, rng: &mut Rng) -> u64 {
        reload_delay(self.next_delay(tick, cycle), jitter, factor, rng)
    }

    /// Only call for a committed shot. Each weapon class applies its own
    /// timer policy to the returned base delay.
    pub(crate) fn next_delay(&mut self, tick: u64, cycle: &sta_content::def::CannonCycleDef) -> u64 {
        if self.reset_at.is_some_and(|reset| tick >= reset) {
            self.next = 0;
        }
        let index = self.next as usize;
        let delay = cycle.delays[index];
        self.next = u32::try_from(if index + 1 < cycle.delays.len() { index + 1 } else { cycle.repeat_at }).expect("ODF index");
        delay
    }
}

/// One mounted weapon that waits before its next shot ([`crate::Sim::weapon_waits`]). Worked out from the weapon
/// timers for the picture on screen; nothing in the sim reads it and nothing of it is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeaponWait {
    pub unit: EntityId,
    /// The weapon's hardpoint.
    pub mount: u8,
    /// Ticks until it may fire again.
    pub left: Tick,
    /// The ticks the Fleet Operations hooks measure `left` against: the class's `shotDelay`, which a slowed reload can
    /// exceed; for their own cannon class the wait its last shot set, never less than `left` (read from the hooks, static).
    pub whole: Tick,
}

/// The hooks' own cannon class, which keeps the wait its last shot set (lookup name; read from the hooks, static).
const WAIT_KEEPING_CLASS: &str = "cannonimp";

#[cfg(test)]
#[test]
fn cannon_cycle_uses_indexed_reloads_and_resets_after_ready_idle_time() {
    let cycle = sta_content::def::CannonCycleDef { delays: vec![3, 6, 9], repeat_at: 1, ready_idle_reset: 8 };
    let mut progress = CannonProgress::default();
    let mut rng = Rng::new(1);
    for (tick, delay) in [(0, 3), (3, 6), (9, 9), (18, 6), (31, 3)] {
        assert_eq!(progress.shot(tick, &cycle, false, Fixed::ONE, &mut rng), delay);
        progress.reset_at = Some(tick + delay + cycle.ready_idle_reset - 1);
    }
}

/// The numbered `shotDelay#` cycle `weapon` reloads by, if it has one that runs.
pub(super) fn fleet_ops_cycle<'a>(db: &ContentDb, weapon: &'a sta_content::WeaponDef) -> Option<&'a sta_content::def::CannonCycleDef> {
    weapon.cannon_cycle.as_ref().filter(|cycle| {
        let supported = if weapon.kind == WeaponKind::PointDefence {
            db.weapon_features(weapon).point_defense_cycles
        } else {
            sta_content::weapon::cannons_run_their_delays(db.profile())
        };
        supported && cycle.repeat_at < cycle.delays.len()
    })
}

#[cfg(test)]
#[test]
fn cannon_cycle_runs_under_every_fleet_operations_hook() {
    use sta_content::Profile;
    let mut gun = sta_content::WeaponDef::new("gun", "cannonimp", WeaponKind::Projectile);
    gun.cannon_cycle = Some(sta_content::def::CannonCycleDef { delays: vec![3, 6], repeat_at: 0, ready_idle_reset: 0 });
    for profile in Profile::ALL {
        let db = ContentDb::builder().profile(profile).weapon(gun.clone()).build().unwrap();
        let weapon = db.weapons().next().unwrap();
        assert_eq!(fleet_ops_cycle(&db, weapon).is_some(), !matches!(profile, Profile::Sta1Classic | Profile::Sta2Classic), "{profile:?}");
    }
}

impl WeaponWait {
    /// The wait of `weapon`, whose last wait was set from `delay` and the crew's `factor`; `None` once it is over.
    pub(crate) fn of(unit: EntityId, mount: usize, weapon: &sta_content::WeaponDef, left: Tick, delay: Tick, factor: Fixed) -> Option<WeaponWait> {
        let mount = u8::try_from(mount).ok()?;
        let whole = if weapon.launcher_in(&[WAIT_KEEPING_CLASS]) { scaled(delay, factor).max(left) } else { weapon.refire };
        (left > 0).then_some(WeaponWait { unit, mount, left, whole })
    }
}

impl Weapons {
    pub(crate) fn set_crew_delay(&mut self, mut rows: Vec<(EntityId, Fixed)>) {
        rows.sort_by_key(|r| r.0);
        rows.dedup_by_key(|r| r.0);
        self.crew_delay = rows;
    }

    /// Has `id` its shot timers yet?
    pub(in crate::combat) fn has_mounts(&self, id: EntityId) -> bool {
        self.mounts.get(id).is_some()
    }

    /// Every wait of a mount, by its unit: its reload, the idle time that starts its delay cycle anew, and its point
    /// defence's. The tick each ends.
    pub(crate) fn waits(&mut self) -> impl Iterator<Item = (EntityId, &mut u64)> {
        let reloads = self.mounts.iter_mut().flat_map(|(id, mounts)| mounts.iter_mut().map(move |m| (id, &mut m.ready)));
        let cycles = self.cannon_cycles.iter_mut().filter_map(|(&(id, _), cycle)| Some((id, cycle.reset_at.as_mut()?)));
        let gaps = self.banks.iter_mut().map(|(&(id, _), bank)| (id, &mut bank.not_before));
        reloads.chain(cycles).chain(gaps).chain(self.pd.waits())
    }

    /// The weapons that wait before their next shot, by unit and hardpoint ([`WeaponWait`]).
    pub(crate) fn wait_rows(&self, tick: u64, db: &ContentDb, units: &Entities) -> Vec<WeaponWait> {
        let mut rows = Vec::new();
        for (id, mounts) in self.mounts.iter() {
            let Some(def) = units.get(id).and_then(|unit| db.unit(unit.def)) else { continue };
            for (i, (mount, hardpoint)) in mounts.iter().zip(&def.hardpoints).enumerate() {
                let (Ok(index), Some(w)) = (u8::try_from(i), db.weapon(hardpoint.weapon.key)) else { continue };
                let left = mount.ready.saturating_sub(tick);
                if left == 0 {
                    continue;
                }
                let delay = fleet_ops_cycle(db, w).map_or(w.refire, |cycle| {
                    self.cannon_cycles.get(&(id, index)).map_or(cycle.delays[0], |progress| progress.last_delay(cycle))
                });
                rows.extend(WeaponWait::of(id, i, w, left, delay, self.crew_factor(db, w, id)));
            }
        }
        rows
    }

    /// How many times as long the weapon `w` of `id` reloads for the state of its crew.
    pub(crate) fn crew_factor(&self, db: &ContentDb, w: &sta_content::WeaponDef, id: EntityId) -> Fixed {
        if !db.weapon_features(w).crew_weapon_delay || w.base.crew_affects_weapon_delay == Some(false) {
            return Fixed::ONE;
        }
        self.crew_delay.binary_search_by_key(&id, |r| r.0).map_or(Fixed::ONE, |i| self.crew_delay[i].1)
    }

    /// Is a projectile `id` fired still in flight?
    pub(crate) fn has_shot_by(&self, id: EntityId) -> bool {
        self.shots.iter().any(|s| s.shooter == id)
    }

    /// Make a unit's mounts with their initial reload when any of its weapons
    /// uses `weapon_shot_timing` and it has none yet.
    pub(crate) fn init_mounts(&mut self, tick: u64, db: &ContentDb, id: EntityId, def: &sta_content::UnitDef, rng: &mut Rng) {
        if self.mounts.get(id).is_some() {
            return;
        }
        let timed = |hp: &sta_content::Hardpoint| db.weapon(hp.weapon.key).filter(|w| keeps_shot_timer(db, w));
        if !def.hardpoints.iter().any(|hp| timed(hp).is_some()) {
            return;
        }
        let ready: Vec<Mount> = def
            .hardpoints
            .iter()
            .map(|hp| Mount { ready: tick.saturating_add(timed(hp).map_or(0, |w| first_reload(db, w, rng))) })
            .collect();
        self.first_waits.extend(ready.iter().enumerate().filter(|(_, m)| m.ready > tick).map(|(i, m)| (id, i, m.ready)));
        self.mounts.insert(id, ready);
    }

    /// The initial reloads of the mounts made since the last call, for the specials that keep their wait outside
    /// the mounts ([`crate::Sim::seed_first_waits`]).
    pub(crate) fn take_first_waits(&mut self) -> Vec<(EntityId, usize, u64)> {
        std::mem::take(&mut self.first_waits)
    }

    /// The ticks left on the timer of the point defence at hardpoint `index` of `id` (tests).
    #[cfg(test)]
    pub(crate) fn pd_reload(&self, id: EntityId, index: usize) -> Fixed {
        self.pd.reload(id, index)
    }

    pub(crate) fn delay_point_defence(&mut self, id: EntityId, mount_count: usize, index: usize, delay: u64) {
        self.pd.delay(id, mount_count, index, delay);
    }

    /// May the weapon at hardpoint `index` of `id` fire this tick?
    pub(in crate::combat) fn may_fire(&self, id: EntityId, index: usize, tick: u64) -> bool {
        self.mounts.get(id).and_then(|m| m.get(index)).is_none_or(|m| m.ready <= tick)
    }

    /// The weapon at hardpoint `index` of `id`, which has `count` of them, may fire again at tick `ready`.
    pub(in crate::combat) fn set_mount_ready(&mut self, id: EntityId, count: usize, index: usize, ready: u64) {
        if self.mounts.get(id).is_none() {
            self.mounts.insert(id, vec![Mount { ready: 0 }; count]);
        }
        if let Some(mount) = self.mounts.get_mut(id).and_then(|m| m.get_mut(index)) {
            mount.ready = ready;
        }
    }

    /// The cannon at hardpoint `index` of `id` keeps its bank on `tick`, up to `cap` ticks below zero, while the target
    /// it is set on exists: `target`, or without one the last it had, even out of reach. Else its timer stops at zero,
    /// as it did before its first target. `false`: the shot before is too recent.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::combat) fn keep_bank(&mut self, tick: u64, id: EntityId, count: usize, index: usize, target: Option<EntityId>, exists: &dyn Fn(EntityId) -> bool, cap: u64) -> bool {
        let key = (id, index as u8);
        let before = self.banks.get(&key).copied();
        let bank = match (target, before) {
            (Some(target), before) => BankMount { target, not_before: before.map_or(0, |bank| bank.not_before) },
            (None, Some(bank)) => bank,
            (None, None) => return true,
        };
        self.banks.insert(key, bank);
        let floor = if before.is_some() && exists(bank.target) { tick.saturating_sub(cap) } else { tick };
        if self.mounts.get(id).and_then(|m| m.get(index)).is_none_or(|m| m.ready < floor) {
            self.set_mount_ready(id, count, index, floor);
        }
        tick >= bank.not_before
    }

    /// The cannon at hardpoint `index` of `id` has fired after [`Weapons::keep_bank`]: the tick its next reload
    /// counts from (the banked one), and no shot for `gap` ticks. A cannon without a bank counts from `tick`.
    pub(in crate::combat) fn spend_banked_shot(&mut self, tick: u64, id: EntityId, index: usize, gap: u64) -> u64 {
        let Some(bank) = self.banks.get_mut(&(id, index as u8)) else { return tick };
        bank.not_before = tick.saturating_add(gap);
        self.mounts.get(id).and_then(|m| m.get(index)).map_or(tick, |m| m.ready.min(tick))
    }

    /// The weapon `w` at hardpoint `index` of the effect object `id` has fired: its next shot waits its `shotDelay`, or
    /// the next delay of its numbered cycle. Neither a crew nor an upgrade slows or speeds it.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::combat) fn reload_object_weapon(&mut self, tick: u64, db: &ContentDb, id: EntityId, count: usize, index: usize, w: &sta_content::WeaponDef, rng: &mut Rng) {
        let key = (id, index as u8);
        let cycle = fleet_ops_cycle(db, w);
        let reload = match cycle {
            Some(cycle) => self.cannon_cycles.entry(key).or_default().shot(tick, cycle, !w.ignore_shot_delay_effects, Fixed::ONE, rng),
            None => shot_reload(db.weapon_features(w).weapon_shot_timing, w, Fixed::ONE, rng),
        };
        let ready = tick.saturating_add(reload);
        self.set_mount_ready(id, count, index, ready);
        if let Some(cycle) = cycle && let Some(progress) = self.cannon_cycles.get_mut(&key) {
            progress.reset_at = (cycle.ready_idle_reset > 0).then(|| ready.saturating_add(cycle.ready_idle_reset - 1));
        }
    }

    /// The granted `weapon` of `id` is gone; a class that is granted is never built in as well.
    pub(crate) fn forget_granted(&mut self, id: EntityId, weapon: ContentKey) {
        self.shift_nodes.retain(|&(unit, _), &mut (last, _)| unit != id || last != weapon);
    }

    pub(crate) fn delay_mount(&mut self, tick: u64, id: EntityId, mount_count: usize, index: usize, delay: u64) {
        if index >= mount_count {
            return;
        }
        if self.mounts.get(id).is_none() {
            self.mounts.insert(id, vec![Mount { ready: 0 }; mount_count]);
        }
        if let Some(mount) = self.mounts.get_mut(id).and_then(|mounts| mounts.get_mut(index)) {
            mount.ready = mount.ready.max(tick).saturating_add(delay);
        }
    }

    /// Carries a hardpoint's shot timer to a new unit's hardpoint. A Fleet Operations cannon also
    /// passes the delay its timer counts down (the tick held here covers both), not its place in
    /// the delay cycle or its target list: the new cannon starts its cycle at the first delay
    /// (read from the hooks, static).
    /// An old hardpoint without a timer is ready, and passes that on over the new weapon's
    /// initial delay.
    pub(crate) fn copy_preserved_mount(&mut self, old: EntityId, new: EntityId, from: usize, to: usize, mount_count: usize) {
        let mount = self.mounts.get(old).and_then(|mounts| mounts.get(from)).copied().unwrap_or(Mount { ready: 0 });
        if self.mounts.get(new).is_none() {
            if mount.ready == 0 { return; }
            self.mounts.insert(new, vec![Mount { ready: 0 }; mount_count]);
        }
        if let Some(slot) = self.mounts.get_mut(new).and_then(|mounts| mounts.get_mut(to)) { *slot = mount; }
    }

    #[cfg(test)]
    pub(crate) fn mount_ready(&self, id: EntityId, index: usize) -> Option<u64> {
        self.mounts.get(id).and_then(|mounts| mounts.get(index)).map(|mount| mount.ready)
    }

    #[cfg(test)]
    pub(crate) fn set_cannon_progress(&mut self, id: EntityId, index: u8, next: u32) {
        self.cannon_cycles.insert((id, index), CannonProgress { next, reset_at: None });
        self.cannon_history.insert((id, index), vec![id]);
    }
}

/// SIM-74 `crew_weapon_delay` (read from the stock Armada II executable, static; not
/// measured): a unit's reload multiplier from its crew status. At or below its race's
/// `crewYellowStatus` (engine default 0.5) a reload takes `weaponYellow` (3) times as long,
/// at or below `crewRedStatus` (0.25) `weaponRed` (9) times; above both, 1. The crew
/// status is crew over maximum, capped at 1. A unit without a crew maximum is never slowed.
pub(crate) fn crew_delay_factor(repair: sta_content::RaceRepair, crew: [Fixed; 2]) -> Fixed {
    let [now, max] = crew;
    if max <= Fixed::ZERO {
        return Fixed::ONE;
    }
    let fraction = Fixed::from_bits(((i128::from(now.to_bits().max(0)) << 32) / i128::from(max.to_bits())).min(1 << 32) as i64);
    let mut factor = Fixed::ONE;
    if fraction <= repair.crew_yellow_status.unwrap_or(Fixed::from_bits(1 << 31)) {
        factor = repair.weapon_yellow.unwrap_or(Fixed::from_int(3));
    }
    if fraction <= repair.crew_red_status.unwrap_or(Fixed::from_bits(1 << 30)) {
        factor = repair.weapon_red.unwrap_or(Fixed::from_int(9));
    }
    factor
}

impl crate::Sim {
    /// The units whose reloads [`crew_delay_factor`] slows, when any weapon has the switch.
    pub(crate) fn crew_weapon_delays(&self, db: &ContentDb) -> Vec<(EntityId, Fixed)> {
        if !db.features().crew_weapon_delay && !db.weapons().any(|w| db.weapon_features(w).crew_weapon_delay) {
            return Vec::new();
        }
        // Runs twice a tick over every crewed unit. A match has only a few races, and
        // `race_repair_of` allocates for each lookup, so each race's rules are looked up
        // once per call. The answer depends on the race string alone, so the memo is exact.
        let mut repairs: Vec<(&str, sta_content::RaceRepair)> = Vec::new();
        self.units
            .iter()
            .filter_map(|u| {
                let crew = u.crew?;
                let asks_the_crew_cost = match db.profile() {
                    // Only a class whose `crewCost` is not 0 is slowed (read from the executables, static).
                    Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
                    // Ours: the crew maximum alone.
                    Profile::Native => false,
                };
                if asks_the_crew_cost && db.unit(u.def).is_none_or(|d| d.crew == Fixed::ZERO) {
                    return None;
                }
                let race = self.unit_race(u.id).unwrap_or("");
                let repair = match repairs.iter().find(|(r, _)| *r == race) {
                    Some(&(_, repair)) => repair,
                    None => {
                        let repair = db.rules().race_repair_of(race).unwrap_or_default();
                        repairs.push((race, repair));
                        repair
                    }
                };
                let factor = crew_delay_factor(repair, crew);
                (factor != Fixed::ONE).then_some((u.id, factor))
            })
            .collect()
    }
}
