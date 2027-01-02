//! Start helpers and effects (SIM-28): the lifecycle of the hidden objects a
//! race's `standardUnits` place and of what they spawn.
//!
//! Rules, read from the typed content (`sta_content::lifecycle`; ODF keys
//! `autoExpireTime`, `lifeTimer`, `replacementInstant*`, `replacementMode`,
//! `replacement<i>class<j>`, `requiredOfficers`). Hidden-only expiry and
//! player/derelict replacement behavior is retained; visible AI instant
//! replacement is read from the original hook (static, not measured in game):
//!
//! - **Expiry.** A hidden object with `autoExpireTime` (else `lifeTimer`) removes
//!   itself that many seconds after it appears. Under Fo4 (Roots) a visible
//!   object of class `latinum` with `lifeTimer` does too (Roots' engine change;
//!   read from the executable, static). An ion storm no weapon made goes at the end of its life
//!   (`specials::storms`).
//!   Authored ReplaceWeapon ODFs use the shared replacement runtime. This
//!   scheduler also retains the original startup behavior for synthetic rules
//!   which do not supply the native options.
//!
//! - **Legacy instant replacement.** A hardpoint weapon of class `replaceweapon` with
//!   `replacementInstantPlayer` / `AI` / `Derelict` set for the owner's kind
//!   fires `replacementInstantDelay` seconds after a hidden object appears;
//!   a visible object fires only for an AI owner with `replacementInstantAI`.
//!   Every such weapon is scheduled in hardpoint order; once one has spawned the
//!   source is gone and the rest find nothing; with equal ticks expiry runs
//!   first).
//!   Entries whose `replacement<i>condition` is absent or names the source
//!   ODF are candidates: mode 0 spawns the chosen class of every candidate,
//!   mode 2 of the first. An entry's class is drawn by `randomweight` from the
//!   sim generator, else its first class. Replacements appear at the source's
//!   position plus `replacement<i>Class<j>Position` (world axes), with its
//!   owner and heading, and run their own lifecycles. The source is removed
//!   when something was spawned. Weapons with `requiredOfficers` (the
//!   unit-cap pods) are **not run**: removing `<race>_effectsS` would drop a
//!   tech-tree requirement of the race's starbase, and what the original does
//!   is not measured; they are listed as unsupported.
//! - **Given weapons.** A replacement weapon a hit gives for a while (`extraWeapon`) runs the same timers from
//!   the hit on, and loses them with the gift ([`Sim::schedule_granted_replacement`]).
//! - **Roots' production hold.** A replacement weapon whose `requiredCrew` low byte is set does
//!   nothing while its owner has anything queued ([`Sim::queue_holds_replacement`]): its first
//!   row, once due, waits for the first tick the queue is empty; its cycle rows are put off by
//!   every held tick.
//! - Ending a lifecycle (expiry, replacement) is not a death: no
//!   `SimEvent::Destroyed`.
//! - An owner is a *player* (human, remote, idle seat), *AI* (`Control::Ai`) or
//!   *derelict* (no owner).
//!
//! State: the pending rows, in the digest and snapshot once any exist.

use sta_content::lifecycle::{Owner, ReplaceDef};
use sta_content::{ContentDb, Warning};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Tick, Vec3};

use crate::replacement::{GRANTED_SLOTS, granted_slot};
use crate::world::{Fnv, NEUTRAL};
use crate::Sim;

/// What a row does when due.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Act {
    Expire,
    /// Fire the replacement weapon in this slot, a hardpoint or a given weapon's
    /// (`replacement::granted_slot`): its first, delayed activation.
    Replace(usize),
    /// Fire it again: a later turn of its `replacementInstantCycle`. Kept apart from the first
    /// activation because Roots' production hold (see [`Sim::step_replacement_holds`]) stops the
    /// cycle's timer but lets the first delay run.
    ReplaceCycle(usize),
}

impl Act {
    /// The row's code in the digest and the snapshot: 0 for expiry, `1 + slot` for a
    /// replacement, first or cycle alike (the snapshot row's flag tells them apart).
    fn code(self) -> u32 {
        match self {
            Act::Expire => 0,
            Act::Replace(i) | Act::ReplaceCycle(i) => u32::try_from(1 + i).expect("content keys are few"),
        }
    }
}

/// A pending lifecycle step. For a replacement weapon under the Fleet Operations hooks' instant
/// rules, `at` stands for the time its timer has left: each tick in which the timer does not run
/// puts it off by one (`put_off_idle_instant_timers`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Row {
    pub at: Tick,
    pub id: EntityId,
    pub act: Act,
}

/// Pending steps, ascending.
#[derive(Debug, Clone, Default)]
pub(crate) struct StartEffects {
    rows: Vec<Row>,
}

/// A snapshot row: `(tick, entity, act, cycle)`, with `act` 0 for expiry and
/// `1 + slot` for a replacement, and `cycle` set for a replacement's cycle row
/// ([`Act::ReplaceCycle`]) only.
pub(crate) type Rows = Vec<(u64, u32, u32, bool)>;

impl StartEffects {
    fn add(&mut self, row: Row) {
        let at = self.rows.binary_search(&row).unwrap_or_else(|i| i);
        self.rows.insert(at, row);
    }

    fn expire(&mut self, id: EntityId, at: Tick) {
        self.add(Row { at, id, act: Act::Expire });
    }

    /// Move the pending expiry of `id` to `at`; false when it has none.
    pub(crate) fn move_expiry(&mut self, id: EntityId, at: Tick) -> bool {
        if !self.rows.iter().any(|r| r.id == id && r.act == Act::Expire) {
            return false;
        }
        self.drop_expiry(id);
        self.expire(id, at);
        true
    }

    /// Drop the pending expiry of `id`, keeping its replacement rows: for an object whose life
    /// something else times.
    pub(crate) fn drop_expiry(&mut self, id: EntityId) {
        self.rows.retain(|r| r.id != id || r.act != Act::Expire);
    }

    /// The objects with a pending expiry and the tick of it.
    pub(crate) fn expiries(&self) -> impl Iterator<Item = (EntityId, Tick)> + '_ {
        self.rows.iter().filter(|r| r.act == Act::Expire).map(|r| (r.id, r.at))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("start-effects-v1");
        h.u64(self.rows.len() as u64);
        for r in &self.rows {
            h.u64(r.at);
            h.u64(r.id.0 as u64);
            h.u64(u64::from(r.act.code()));
            // A cycle row adds a marker, so rows without one digest as before.
            if matches!(r.act, Act::ReplaceCycle(_)) {
                h.str("cycle");
            }
        }
    }

    pub(crate) fn to_rec(&self) -> Rows {
        let StartEffects { rows } = self;
        rows
            .iter()
            .map(|&Row { at, id, act }| (at, id.0, act.code(), matches!(act, Act::ReplaceCycle(_))))
            .collect()
    }

    /// `None` when the rows are out of order or name an entity that is gone.
    pub(crate) fn from_rec(rows: Rows, exists: impl Fn(EntityId) -> bool) -> Option<StartEffects> {
        let mut out = Vec::with_capacity(rows.len());
        for (at, id, act, cycle) in rows {
            let id = EntityId(id);
            let act = match (act, cycle) {
                (0, false) => Act::Expire,
                (n, cycle) if (1..=256).contains(&n) || n as usize > GRANTED_SLOTS => {
                    let slot = (n - 1) as usize;
                    if cycle { Act::ReplaceCycle(slot) } else { Act::Replace(slot) }
                }
                _ => return None,
            };
            if !exists(id) {
                return None;
            }
            out.push(Row { at, id, act });
        }
        out.windows(2).all(|w| w[0] < w[1]).then_some(StartEffects { rows: out })
    }

    /// The pending rows of `id`, as `(tick, act)`.
    #[cfg(test)]
    pub(crate) fn rows_of(&self, id: EntityId) -> Vec<(Tick, Act)> {
        self.rows.iter().filter(|r| r.id == id).map(|r| (r.at, r.act)).collect()
    }

    /// Drop the rows of a removed entity.
    pub(crate) fn remove(&mut self, id: EntityId) {
        self.rows.retain(|r| r.id != id);
    }

    /// Drop the rows of the weapon in `slot` of `id`.
    pub(crate) fn drop_slot(&mut self, id: EntityId, slot: usize) {
        self.rows.retain(|r| r.id != id || !matches!(r.act, Act::Replace(s) | Act::ReplaceCycle(s) if s == slot));
    }

    /// Puts off by one tick each cycle row `held` names: the timer of a weapon Roots' production
    /// hold stops.
    pub(crate) fn hold_cycles(&mut self, held: impl Fn(EntityId, usize) -> bool) {
        let mut moved = false;
        for row in &mut self.rows {
            if let Act::ReplaceCycle(hp) = row.act && held(row.id, hp) {
                row.at = row.at.saturating_add(1);
                moved = true;
            }
        }
        if moved {
            self.rows.sort_unstable();
        }
    }

    fn take_due(&mut self, tick: Tick) -> Vec<Row> {
        let n = self.rows.partition_point(|r| r.at <= tick);
        self.rows.drain(..n).collect()
    }
}

impl Sim {
    fn owner_kind(&self, owner: PlayerId) -> Owner {
        if owner == NEUTRAL {
            Owner::Derelict
        } else if self.ai_seats.binary_search(&owner).is_ok() {
            Owner::Ai
        } else {
            Owner::Player
        }
    }

    /// Schedule the lifecycle of a new object, whatever made it: the engine makes an object's weapons with the
    /// object (read from the hooks, static). A welded station's starts when its weld ends.
    pub(crate) fn register_lifecycle(&mut self, id: EntityId) {
        let Some(db) = self.content.clone() else { return };
        let Some(u) = self.units.get(id) else { return };
        let Some(def) = db.unit(u.def) else { return };
        if crate::combat::a1_area_cannon::is_area_hazard(&db, def) {
            self.start_effects.expire(id, self.clock.saturating_add(def.life.unwrap_or(1).max(1)));
        } else if let Some(life) = crate::specials::placed_storm_life(&db, def) {
            self.start_effects.expire(id, self.clock.saturating_add(life));
        } else if expires_by_class(&db, def) {
            // The ball's update counts down before it tests, so it goes in its `life`-th update
            // (a row due at `clock` runs in the next step); one without a positive `lifeTimer`
            // in its first.
            self.start_effects.expire(id, self.clock.saturating_add(def.life.unwrap_or(1).max(1) - 1));
        } else if let Some(expiry) = def.nebula_effects.and_then(|n| n.expiry) {
            // A nebula unit (a script's or a special weapon's) runs out as a map nebula does
            // (`regions`): it goes at the end of its `expiry`-th update, after that update's effects,
            // so the row is due at the start of the next one.
            self.start_effects.expire(id, self.clock.saturating_add(expiry));
        } else if (def.auto_expire || roots_latinum(&db, def) || def.hidden && is_u_ball(def)) && let Some(life) = def.life {
            self.start_effects.expire(id, self.clock + life);
        }
        for (i, hp) in def.hardpoints.iter().enumerate().take(256) {
            self.schedule_replacement(&db, id, i, hp.weapon.key);
        }
        self.close_overlapped_storms(&db, id);
    }

    /// The utritium balls their class's `lifeTimer` expires and the updates each has left, in no order. A ball a
    /// special weapon made is timed by its effect and is not among them.
    pub(crate) fn balls_timed_by_class(&self, db: &ContentDb) -> Vec<(EntityId, Tick)> {
        self.start_effects.rows.iter()
            .filter(|r| r.act == Act::Expire && self.expires_as_ball(db, r.id))
            // A row due at `clock` runs in the next step, the ball's last update.
            .map(|r| (r.id, (r.at + 1).saturating_sub(self.clock)))
            .collect()
    }

    /// A script writes the seconds counter of such a ball: it goes in its `updates`-th update from now, in the
    /// next one at or below zero. False for anything else.
    pub(crate) fn time_ball(&mut self, db: &ContentDb, id: EntityId, updates: i64) -> bool {
        let wait = Tick::try_from(updates.max(1) - 1).unwrap_or(0);
        self.expires_as_ball(db, id) && self.start_effects.move_expiry(id, self.clock.saturating_add(wait))
    }

    fn expires_as_ball(&self, db: &ContentDb, id: EntityId) -> bool {
        self.units.get(id).and_then(|u| db.unit(u.def)).is_some_and(|def| expires_by_class(db, def))
    }

    /// Starts the timers of a `replaceweapon` that `id` is given for a while. It is built like any other weapon (read
    /// from the hooks, static).
    pub(crate) fn schedule_granted_replacement(&mut self, db: &ContentDb, id: EntityId, weapon: ContentKey) {
        self.forget_granted_replacement(id, weapon);
        self.seed_granted_replacement(db, id, weapon);
        self.schedule_replacement(db, id, granted_slot(weapon), weapon);
    }

    fn schedule_replacement(&mut self, db: &ContentDb, id: EntityId, slot: usize, weapon: ContentKey) {
        let Some(r) = db.weapon(weapon).and_then(|w| w.replace.as_ref()) else { return };
        let Some((kind, hidden)) = self.units.get(id).and_then(|u| Some((self.owner_kind(u.owner), db.unit(u.def)?.hidden))) else { return };
        if db.profile().has_fo_hook() && r.options != Default::default() {
            // The hooks test the instant triggers every tick against the current owner, so a
            // weapon with any of them waits whoever owns it now (`instant_trigger`).
            if !r.instant.iter().any(|&on| on) {
                return;
            }
            self.start_effects.add(Row { at: self.clock + r.delay, id, act: Act::Replace(slot) });
            // The 4.x and Roots hooks build the cycle timer with the weapon, at the full
            // cycle; it runs only once the first activation is done, except during a Roots
            // energy wait (read from the hooks, static).
            if cycle_from_spawn(db.profile()) && r.options.cycle > 0 {
                self.start_effects.add(Row { at: self.clock + r.options.cycle, id, act: Act::ReplaceCycle(slot) });
            }
        } else if r.fires_for(kind) && (r.options != Default::default()
            || (r.required_officers.is_none() && (hidden || kind == Owner::Ai)))
        {
            self.start_effects.add(Row { at: self.clock + r.delay, id, act: Act::Replace(slot) });
        }
    }

    /// Whether the instant activation of the replacement weapon at `hardpoint` of `id` may run
    /// this tick, as the Fleet Operations hooks test it every tick (read from the hooks, static):
    /// - `replacementInstantDerelict`: the owner has no team;
    /// - `replacementInstantPlayer`: a team no computer runs; `replacementInstantAI`: a team a
    ///   computer runs; both stay off while the owner is a crewless derelict craft;
    /// - Roots only: the owner's special energy less the weapon's `specialEnergyCost` must not be
    ///   negative, unless `warpInSpeed` is zero ([`Trigger::EnergyShort`]).
    ///
    /// A dying source runs nothing.
    pub(crate) fn instant_trigger(&self, db: &ContentDb, id: EntityId, hardpoint: usize) -> Trigger {
        let Some(unit) = self.units.get(id).filter(|u| !u.flags.contains(crate::view::UnitFlags::DYING)) else { return Trigger::Off };
        let Some(weapon) = self.replacement_weapon(db, id, hardpoint) else { return Trigger::Off };
        let Some(rule) = weapon.replace.as_ref() else { return Trigger::Off };
        let kind = self.owner_kind(unit.owner);
        if !rule.fires_for(kind) {
            return Trigger::Off;
        }
        if kind != Owner::Derelict && unit.kind == crate::world::EntityKind::Craft && self.is_derelict(id) == Some(true) {
            return Trigger::Off;
        }
        if db.profile() == sta_content::Profile::Fo4 && rule.options.warp_speed != Fixed::ZERO
            && self.replacement_energy_after(db, id, weapon) < Fixed::ZERO
        {
            return Trigger::EnergyShort;
        }
        Trigger::On
    }

    /// Each tick, before the due rows run: the instant replacement timers that do not run this
    /// tick are put off by it (`instant_trigger`). The first delay (`replacementInstantDelay`)
    /// runs only while the trigger holds; the cycle (`replacementInstantCycle`) too, and in the
    /// 4.x and Roots hooks only once the first activation is done, though a Roots energy wait
    /// runs it (read from the hooks, static). Roots' production hold has its own timers
    /// ([`Sim::step_replacement_holds`]).
    fn put_off_idle_instant_timers(&mut self, db: &ContentDb) {
        if !db.profile().has_fo_hook() {
            return;
        }
        let mut first_pending: Vec<(EntityId, usize)> = self.start_effects.rows.iter()
            .filter_map(|r| if let Act::Replace(hp) = r.act { Some((r.id, hp)) } else { None }).collect();
        first_pending.sort_unstable();
        let paused = self.specials.skipped_updates(db.profile(), self.clock);
        let off: Vec<bool> = self.start_effects.rows.iter().map(|r| {
            // Put off already.
            if paused.binary_search(&r.id).is_ok() { return false }
            let (Act::Replace(hp) | Act::ReplaceCycle(hp)) = r.act else { return false };
            if !self.hook_instant_rule(db, r.id, hp) || self.queue_holds_replacement(db, r.id, hp) {
                return false;
            }
            match (self.instant_trigger(db, r.id, hp), r.act) {
                (Trigger::Off, _) | (Trigger::EnergyShort, Act::Replace(_)) => true,
                (Trigger::EnergyShort, _) => false,
                (Trigger::On, Act::Replace(_)) => false,
                (Trigger::On, _) => cycle_from_spawn(db.profile()) && first_pending.binary_search(&(r.id, hp)).is_ok(),
            }
        }).collect();
        if off.iter().any(|&o| o) {
            for (row, off) in self.start_effects.rows.iter_mut().zip(off) {
                if off {
                    row.at = row.at.saturating_add(1);
                }
            }
            self.start_effects.rows.sort_unstable();
        }
    }

    /// The replacement weapons of a paused craft stand still like its others ([`Sim::hold_weapon_waits`]): their rows
    /// are put off by the tick.
    fn hold_paused_replacements(&mut self, profile: sta_content::Profile) {
        let paused = self.specials.skipped_updates(profile, self.clock);
        if paused.is_empty() {
            return;
        }
        for row in &mut self.start_effects.rows {
            if row.act != Act::Expire && paused.binary_search(&row.id).is_ok() {
                row.at = row.at.max(self.clock).saturating_add(1);
            }
        }
        self.start_effects.rows.sort_unstable();
    }

    /// Whether the replacement weapon at `hardpoint` of `id` runs under the hooks' instant rules
    /// (the Fleet Operations profiles, with the weapon's own options).
    fn hook_instant_rule(&self, db: &ContentDb, id: EntityId, hardpoint: usize) -> bool {
        db.profile().has_fo_hook() && self.replacement_weapon(db, id, hardpoint)
            .and_then(|w| w.replace.as_ref())
            .is_some_and(|r| r.options != Default::default())
    }

    /// Earlier snapshots did not track the age of a visible Utritium Ball.
    /// Start its authored lifetime at the restored clock when no timer exists.
    pub(crate) fn restore_area_hazard_lifetimes(&mut self) {
        let Some(db) = self.content.as_deref().filter(|db| db.profile() == sta_content::Profile::Sta1Classic) else { return };
        for unit in self.units.iter() {
            let Some(def) = db.unit(unit.def).filter(|def| crate::combat::a1_area_cannon::is_area_hazard(db, def)) else { continue };
            if !self.start_effects.rows.iter().any(|row| row.id == unit.id && row.act == Act::Expire) {
                self.start_effects.expire(unit.id, self.clock.saturating_add(def.life.unwrap_or(1).max(1)));
            }
        }
    }

    /// Run what is due this tick.
    pub(crate) fn step_start_effects(&mut self) {
        if self.start_effects.is_empty() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        self.hold_paused_replacements(db.profile());
        self.put_off_idle_instant_timers(&db);
        let due = self.start_effects.take_due(self.clock);
        // A 4.x cycle row due on the tick the first activation runs, or before it, waits for the
        // tick after (the hooks test the cycle only once the first activation is done).
        let mut first: Vec<(EntityId, usize)> = due.iter().chain(&self.start_effects.rows)
            .filter_map(|r| if let Act::Replace(hp) = r.act { Some((r.id, hp)) } else { None }).collect();
        first.sort_unstable();
        for row in due {
            match row.act {
                Act::Expire => {
                    self.retire(row.id);
                }
                Act::Replace(hp) if self.queue_holds_replacement(&db, row.id, hp) => {
                    // Roots' production hold: a first delay that runs out during the hold (a
                    // zero one on the first held tick) marks the first activation done without
                    // firing it, so the weapon goes off only at the end of its cycle, counted
                    // from the release (the cycle row from the spawn, stopped by the hold), and
                    // never without a cycle (read from the hook, static).
                    if !self.hook_instant_rule(&db, row.id, hp) {
                        self.start_effects.add(Row { at: self.clock.saturating_add(1), ..row });
                    }
                }
                Act::ReplaceCycle(hp) if self.queue_holds_replacement(&db, row.id, hp) => {
                    // The hold stops the cycle timer (`step_replacement_holds`), so a due cycle
                    // waits for the release.
                    self.start_effects.add(Row { at: self.clock.saturating_add(1), ..row });
                }
                Act::ReplaceCycle(hp) if cycle_from_spawn(db.profile()) && first.binary_search(&(row.id, hp)).is_ok()
                    && self.hook_instant_rule(&db, row.id, hp) =>
                {
                    self.start_effects.add(Row { at: self.clock.saturating_add(1), ..row });
                }
                Act::Replace(hp) | Act::ReplaceCycle(hp) => self.fire_replacement(&db, row, hp),
            }
        }
    }

    fn fire_replacement(&mut self, db: &ContentDb, row: Row, hardpoint: usize) {
        let id = row.id;
        let Some(source) = self.units.get(id) else { return };
        let Some(def) = db.unit(source.def) else { return };
        let Some(weapon) = self.replacement_weapon(db, id, hardpoint) else { return };
        let Some(r) = weapon.replace.as_ref() else { return };
        if r.options != Default::default() {
            if db.profile().has_fo_hook() {
                match self.instant_trigger(db, id, hardpoint) {
                    // An owner that changed since the timers were put off this tick: the timer
                    // stays due and waits for the trigger (`put_off_idle_instant_timers`).
                    // A Roots energy wait: the due timer stays due and fires once the energy is there.
                    Trigger::Off | Trigger::EnergyShort => {
                        self.start_effects.add(Row { at: self.clock.saturating_add(1), ..row });
                        return;
                    }
                    Trigger::On => {}
                }
            } else if !r.fires_for(self.owner_kind(source.owner)) {
                return;
            }
            let fired = self.execute_replacement(db, id, hardpoint, weapon, crate::command::Target::None, false);
            if cycle_from_spawn(db.profile()) {
                // The cycle row from the spawn runs on; a cycle activation starts the next cycle.
                if matches!(row.act, Act::ReplaceCycle(_)) && r.options.cycle > 0 && self.units.contains(id) {
                    self.start_effects.add(Row { at: self.clock.saturating_add(r.options.cycle), id, act: Act::ReplaceCycle(hardpoint) });
                }
                return;
            }
            // The 3.x hook gates the instant activation by `replacementInstantCycle` only with
            // `replacementKeepOwner`; without it the weapon tries again every tick until a slot is
            // admitted (read from the hook, static). The 4.x and Roots hooks wait a cycle.
            // A slot that never becomes admissible keeps one row per tick, as the hook tries each tick.
            if !fired && db.profile() == sta_content::Profile::Fo3 && !r.options.keep_owner && self.units.contains(id) {
                self.start_effects.add(Row { at: self.clock.saturating_add(1), id, act: Act::ReplaceCycle(hardpoint) });
                return;
            }
            if r.options.cycle > 0 && self.units.contains(id) {
                self.start_effects.add(Row { at: self.clock.saturating_add(r.options.cycle), id, act: Act::ReplaceCycle(hardpoint) });
            }
            return;
        }
        // A visible delayed source may have changed owner since registration.
        // Its AI-only admission must still hold at fire time.
        if !def.hidden && (self.owner_kind(source.owner) != Owner::Ai || !r.fires_for(Owner::Ai) || r.required_officers.is_some()) {
            return;
        }
        let (owner, pos, heading, source_odf) = (source.owner, source.pos, source.heading, def.odf.clone());
        let picks = self.pick_replacements(r, &source_odf);
        let mut spawned = false;
        for (odf, offset) in picks {
            let Some(key) = db.key(&odf).filter(|&k| db.unit(k).is_some()) else { continue };
            let at = Vec3 { x: pos.x + offset[0], y: pos.y + offset[1], z: pos.z + offset[2] };
            spawned |= self.spawn_def(key, owner, at, heading).is_some();
        }
        if spawned {
            self.retire(id);
        }
    }

    /// The classes a replacement weapon produces now, with their offsets.
    fn pick_replacements(&mut self, r: &ReplaceDef, source_odf: &str) -> Vec<(String, [Fixed; 3])> {
        let candidates = r.entries.iter().filter(|e| e.condition.as_deref().is_none_or(|c| c.eq_ignore_ascii_case(source_odf)));
        let chosen: Vec<_> = match r.mode {
            0 => candidates.collect(),
            2 => candidates.take(1).collect(),
            _ => Vec::new(),
        };
        let mut out = Vec::new();
        for entry in chosen {
            let total: u64 = entry.classes.iter().map(|c| c.weight.max(0) as u64).sum();
            let class = if total > 0 {
                let mut roll = self.rng.next_u64() % total;
                entry.classes.iter().filter(|c| c.weight > 0).find(|c| {
                    if roll < c.weight.max(0) as u64 {
                        true
                    } else {
                        roll -= c.weight.max(0) as u64;
                        false
                    }
                })
            } else {
                entry.classes.first()
            };
            out.extend(class.map(|c| (c.odf.clone(), c.offset)));
        }
        out
    }
}

/// Whether an instant replacement may run this tick ([`Sim::instant_trigger`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trigger {
    Off,
    /// Roots: the trigger holds but the owner lacks the weapon's special energy; the first
    /// delay stands still, the cycle runs on and nothing fires.
    EnergyShort,
    On,
}

/// The 4.x and Roots hooks build the `replacementInstantCycle` timer with the weapon and test it
/// only after the first instant activation; the 3.x hook starts it at that activation (read
/// from the hooks, static).
fn cycle_from_spawn(profile: sta_content::Profile) -> bool {
    profile.is_fleet_ops4_family()
}

/// Roots: a `latinum` object (latinum nebula, debris field) counts its `lifeTimer` down and is
/// removed when it runs out (read from the executable, static). The other engines give the class
/// no countdown.
fn is_u_ball(def: &sta_content::UnitDef) -> bool {
    def.class.0.eq_ignore_ascii_case(sta_content::lifecycle::U_BALL_CLASS)
}

/// The Armada II family (and Native) expire every utritium ball by its timer, hidden or visible,
/// counted in game time, and one with `lifeTimer` 0 or absent on its first update: the ball's own
/// update counts the class `lifeTimer` down and expires it at zero (read from the executable,
/// static; the hooks leave it unchanged). Armada I keeps its hidden-only rule here (not measured).
fn expires_by_class(db: &ContentDb, def: &sta_content::UnitDef) -> bool {
    (db.profile().is_armada2() || db.profile() == sta_content::Profile::Native) && is_u_ball(def)
}

fn roots_latinum(db: &ContentDb, def: &sta_content::UnitDef) -> bool {
    db.profile() == sta_content::Profile::Fo4 && def.class.0.eq_ignore_ascii_case("latinum")
}

/// What of the lifecycle of the start entry `key` this sim does not run, one
/// note per weapon or class (naming its ODF key); empty when everything it
/// does is supported. Follows the classes its replacement weapons produce.
pub fn unsupported(db: &ContentDb, key: sta_core::ContentKey) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = vec![key];
    let mut queue = vec![key];
    while let Some(k) = queue.pop() {
        let Some(def) = db.unit(k) else { continue };
        for hp in &def.hardpoints {
            let Some(w) = db.weapon(hp.weapon.key) else { continue };
            match &w.replace {
                Some(r) => {
                    let native = r.options != Default::default();
                    let supported = if native { (0..=4).contains(&r.mode) } else { matches!(r.mode, 0 | 2) };
                    if !supported {
                        out.push(format!("{}: replacementMode {} is not simulated", w.odf, r.mode));
                    }
                    if let Some(n) = r.required_officers.filter(|_| !native) {
                        out.push(format!("{}: requiredOfficers {n} is unavailable for legacy startup rules", w.odf));
                    }
                    for class in r.entries.iter().flat_map(|e| &e.classes)
                        .filter(|c| !c.odf.is_empty() && (native || r.required_officers.is_none()))
                    {
                        match db.key(&class.odf).filter(|&c| db.unit(c).is_some()) {
                            Some(c) if !seen.contains(&c) => {
                                seen.push(c);
                                queue.push(c);
                            }
                            Some(_) => {}
                            None => out.push(format!("{}: replacement class {} is not a unit; not spawned", w.odf, class.odf)),
                        }
                    }
                }
                None if w.a1_area_cannon.is_some() && crate::combat::a1_area_cannon::is_area_hazard(db, def) => {}
                None if crate::combat::effect_objects::fires(db, def, w) => {}
                None if def.class.0 == "u_ball_obj" || def.hidden => {
                    out.push(format!("{}: {} weapon (class {}) is not simulated", def.odf, w.odf, w.class.0));
                }
                None => {}
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// [`unsupported`] as startup warnings for a race's entry. Only `hidden = 1`
/// entries (the helpers and effects whose lifecycle this is) are reported:
/// an ordinary ship's own weapons are not a start concern.
pub(crate) fn warnings(db: &ContentDb, race_file: &str, race: &str, odf: &str, key: sta_core::ContentKey) -> Vec<Warning> {
    if !db.unit(key).is_some_and(|d| d.hidden) {
        return Vec::new();
    }
    unsupported(db, key)
        .into_iter()
        .map(|note| Warning::new(race_file, format!("race {race}: standardUnits entry for {odf}.odf: {note}")))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::lifecycle::{ReplaceClass, ReplaceEntry};
    use sta_content::{ContentDb, DefRef, Hardpoint, UnitDef, WeaponDef, WeaponKind};
    use sta_core::TeamId;

    use super::*;
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use crate::WorldSource;

    fn pod(name: &str, life: Option<Tick>, weapons: &[&str]) -> UnitDef {
        let mut d = UnitDef::new(name, "pod");
        d.hidden = true;
        d.life = life;
        d.hull = Fixed::from_int(100);
        for (i, w) in weapons.iter().enumerate() {
            d.hardpoints.push(Hardpoint { weapon: DefRef::new(*w), node: format!("hp{i}"), arc: None });
        }
        d
    }

    fn class(odf: &str, weight: i32, x: i32) -> ReplaceClass {
        ReplaceClass { odf: odf.into(), weight, offset: [Fixed::from_int(x), Fixed::ZERO, Fixed::ZERO] }
    }

    fn replace(name: &str, instant: [bool; 3], delay: Tick, mode: i64, required: Option<i64>, entries: Vec<ReplaceEntry>) -> WeaponDef {
        let mut w = WeaponDef::new(name, "replaceweapon", WeaponKind::Beam);
        w.replace = Some(ReplaceDef { instant, delay, mode, required_officers: required, entries, options: Default::default() });
        w
    }

    fn entry(condition: Option<&str>, classes: Vec<ReplaceClass>) -> ReplaceEntry {
        ReplaceEntry { condition: condition.map(str::to_owned), classes }
    }

    /// A utritium ball (`u_ball_obj`), hidden or visible, with the lifetime its `lifeTimer` gives.
    fn ball(name: &str, life: Option<Tick>, hidden: bool) -> UnitDef {
        let mut d = UnitDef::new(name, sta_content::lifecycle::U_BALL_CLASS);
        d.hidden = hidden;
        d.life = life;
        d.hull = Fixed::from_int(100);
        d
    }

    /// A cycle row keeps its kind through the snapshot row; a cycle flag on an expiry is refused.
    #[test]
    fn cycle_rows_round_trip_and_bad_flags_are_refused() {
        let rows = StartEffects { rows: vec![
            Row { at: 5, id: EntityId(1), act: Act::Expire },
            Row { at: 6, id: EntityId(1), act: Act::Replace(2) },
            Row { at: 7, id: EntityId(1), act: Act::ReplaceCycle(2) },
        ] };
        let rec = rows.to_rec();
        assert_eq!(rec, [(5, 1, 0, false), (6, 1, 3, false), (7, 1, 3, true)]);
        let back = StartEffects::from_rec(rec, |_| true).expect("valid rows");
        assert_eq!(back.rows, rows.rows);
        assert!(StartEffects::from_rec(vec![(5, 1, 0, true)], |_| true).is_none(), "an expiry is never a cycle");
        assert!(StartEffects::from_rec(vec![(5, 1, 257, true)], |_| true).is_none(), "no such hardpoint");
        let (mut a, mut b) = (Fnv::new(), Fnv::new());
        StartEffects { rows: vec![Row { at: 6, id: EntityId(1), act: Act::Replace(2) }] }.hash_into(&mut a);
        StartEffects { rows: vec![Row { at: 6, id: EntityId(1), act: Act::ReplaceCycle(2) }] }.hash_into(&mut b);
        assert_ne!(a.0, b.0, "the digest tells them apart");
    }

    fn db() -> ContentDb {
        let mut plain = UnitDef::new("plain", "craft");
        plain.hull = Fixed::from_int(10);
        plain.life = Some(3); // not hidden: no lifecycle
        let mut visible = UnitDef::new("visible_start", "shipyard");
        visible.hull = Fixed::from_int(100);
        visible.life = Some(3); // visible expiry remains unsupported
        visible.hardpoints.push(Hardpoint { weapon: DefRef::new("visible_ai"), node: "root".into(), arc: None });
        let mut delayed = UnitDef::new("visible_delayed", "shipyard");
        delayed.hull = Fixed::from_int(100);
        delayed.hardpoints.push(Hardpoint { weapon: DefRef::new("visible_late"), node: "root".into(), arc: None });
        let mut other_owner = UnitDef::new("visible_other_owner", "shipyard");
        other_owner.hull = Fixed::from_int(100);
        other_owner.hardpoints.push(Hardpoint { weapon: DefRef::new("other_owner"), node: "root".into(), arc: None });
        let mut gated_visible = UnitDef::new("visible_gated", "shipyard");
        gated_visible.hull = Fixed::from_int(100);
        gated_visible.hardpoints.push(Hardpoint { weapon: DefRef::new("need_officers"), node: "root".into(), arc: None });
        let mut productive = UnitDef::new("productive_yard", "shipyard");
        productive.hull = Fixed::from_int(100);
        productive.build.list.push(DefRef::new("fresh_a"));
        ContentDb::builder()
            .unit(pod("src", None, &["to_ai", "to_player", "late"]))
            .unit(pod("fresh_ai", Some(30), &[]))
            .unit(pod("fresh_a", None, &[]))
            .unit(pod("fresh_b", None, &[]))
            .unit(ball("fleeting", Some(15), true))
            .unit(ball("glow", Some(21), false))
            .unit(ball("spark", None, false))
            .unit(pod("lingering", Some(15), &[]))
            .unit(pod("gated", None, &["need_officers"]))
            .unit(pod("unitcap", None, &[]))
            .unit(plain)
            .unit(visible)
            .unit(delayed)
            .unit(other_owner)
            .unit(gated_visible)
            .unit(productive)
            .weapon(replace("visible_ai", [false, true, false], 0, 2, None, vec![entry(None, vec![class("productive_yard", 0, 0)])]))
            .weapon(replace("visible_late", [false, true, false], 6, 2, None, vec![entry(None, vec![class("productive_yard", 0, 0)])]))
            .weapon(replace("other_owner", [true, false, true], 0, 2, None, vec![entry(None, vec![class("productive_yard", 0, 0)])]))
            .weapon(replace("to_ai", [false, true, false], 0, 2, None, vec![entry(Some("src"), vec![class("fresh_ai", 0, 0)])]))
            .weapon(replace(
                "to_player", [true, false, false], 6, 0, None,
                vec![entry(None, vec![class("fresh_a", 0, -50)]), entry(Some("other"), vec![class("fleeting", 0, 0)]), entry(Some("SRC"), vec![class("fresh_b", 0, 100)])],
            ))
            .weapon(replace("late", [true, true, true], 600, 0, None, vec![entry(None, vec![class("fleeting", 0, 0)])]))
            .weapon(replace("need_officers", [true, true, true], 30, 2, Some(299_999), vec![entry(Some("gated"), vec![class("unitcap", 0, 0)])]))
            .build()
            .unwrap()
    }

    fn game(players: &[(u8, Control)]) -> (Sim, Arc<ContentDb>) {
        let content = Arc::new(db());
        let setup = GameSetup {
            seed: 5,
            map: Arc::new(sta_content::fake::two_bases()),
            content: content.clone(),
            players: players.iter().map(|(i, c)| PlayerSetup { id: PlayerId(*i), team: TeamId(*i), race: "fx".into(), control: c.clone() }).collect(),
            options: GameOptions::default(),
        };
        (Sim::from_setup(&setup), content)
    }

    fn put(sim: &mut Sim, db: &ContentDb, odf: &str, owner: PlayerId) -> EntityId {
        sim.spawn_def(db.key(odf).unwrap(), owner, Vec3 { x: Fixed::from_int(1000), y: Fixed::ZERO, z: Fixed::from_int(2000) }, (Fixed::ZERO, Fixed::ONE)).unwrap()
    }

    fn names(sim: &Sim, db: &ContentDb) -> Vec<String> {
        let mut v: Vec<_> = sim.units.iter().map(|u| db.unit(u.def).unwrap().odf.clone()).collect();
        v.sort();
        v
    }

    /// The Armada II family expires a utritium ball by its timer whether it is hidden or visible,
    /// and one with `lifeTimer` 0 or absent on its first update (read from the executable, static).
    #[test]
    fn a_visible_u_ball_expires_by_its_life_timer() {
        let (mut sim, db) = game(&[(0, Control::Human)]);
        let glow = put(&mut sim, &db, "glow", PlayerId(0));
        // 0.7 seconds: 21 ticks.
        for _ in 0..20 {
            sim.step(&[]);
        }
        assert!(sim.unit(glow).is_some());
        let out = sim.step(&[]);
        assert!(sim.unit(glow).is_none(), "gone at tick 21");
        assert!(!out.events.iter().any(|e| matches!(e, crate::SimEvent::Destroyed { .. })), "expiry is not a death");
    }

    #[test]
    fn a_u_ball_without_life_timer_expires_at_once() {
        let (mut sim, db) = game(&[(0, Control::Human)]);
        let spark = put(&mut sim, &db, "spark", PlayerId(0));
        sim.step(&[]);
        assert!(sim.unit(spark).is_none(), "its first update expires it");
    }

    /// A ball no special weapon made (a map's or a script's) runs on the same counter: a script reads the seconds
    /// left, and a write sets them, at or below zero ending it in the next update (read from the executable, static).
    #[test]
    fn a_script_reads_and_writes_the_life_of_a_ball_no_weapon_made() {
        use crate::command::Edit;
        let (mut sim, db) = game(&[(0, Control::Human)]);
        let glow = put(&mut sim, &db, "glow", PlayerId(0));
        let other = put(&mut sim, &db, "glow", PlayerId(0));
        let left = |sim: &Sim, id| sim.view().mission_objects.field(id).map(|r| (r.kind, r.time_left, r.owner));
        let ball = |ticks: i32| Some((crate::mission_objects::FieldKind::UtritiumBall, Fixed::from_int(ticks) / Fixed::from_int(30), None));
        assert_eq!(left(&sim, glow), ball(21));
        sim.step(&[]);
        assert_eq!(left(&sim, glow), ball(20));
        // Two seconds from now, saved with the match.
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::FieldTimeLeft(glow, Fixed::from_int(2))));
        assert_eq!(left(&sim, glow), ball(60));
        let mut sim = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        for _ in 0..59 {
            sim.step(&[]);
        }
        assert!(sim.unit(other).is_none(), "the other one kept its class's time");
        assert_eq!(left(&sim, glow), ball(1));
        sim.step(&[]);
        assert!(sim.unit(glow).is_none(), "gone when the written time is up");
        let last = put(&mut sim, &db, "glow", PlayerId(0));
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::FieldTimeLeft(last, -Fixed::ONE)));
        sim.step(&[]);
        assert!(sim.unit(last).is_none(), "none left: gone in the next update");
        let ship = put(&mut sim, &db, "plain", PlayerId(0));
        assert!(!sim.apply_edit(PlayerId::SCRIPT, &Edit::FieldTimeLeft(ship, Fixed::ONE)), "no ball");
    }

    /// No engine reads `lifeTimer` on a pod or craft: only `autoExpireTime` under the hooks ends one
    /// (read from the executables and hooks, static).
    #[test]
    fn a_hidden_craft_with_only_life_timer_stays() {
        for profile in [sta_content::Profile::Native, sta_content::Profile::Sta1Classic, sta_content::Profile::Sta2Classic,
            sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4]
        {
            let content = Arc::new(ContentDb::builder().profile(profile).unit(pod("lingering", Some(15), &[])).build().unwrap());
            let setup = GameSetup {
                seed: 5,
                map: Arc::new(sta_content::fake::two_bases()),
                content: content.clone(),
                players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human }],
                options: GameOptions::default(),
            };
            let mut sim = Sim::from_setup(&setup);
            let id = put(&mut sim, &content, "lingering", PlayerId(0));
            for _ in 0..60 {
                sim.step(&[]);
            }
            assert!(sim.unit(id).is_some(), "{profile:?}");
        }
    }

    #[test]
    fn hidden_objects_expire_after_their_lifetime_and_others_do_not() {
        let (mut sim, db) = game(&[(0, Control::Human)]);
        put(&mut sim, &db, "fleeting", PlayerId(0));
        put(&mut sim, &db, "plain", PlayerId(0));
        put(&mut sim, &db, "lingering", PlayerId(0));
        // A hidden ball goes in its 15th update; a hidden pod with only a `lifeTimer` stays.
        for _ in 0..14 {
            sim.step(&[]);
        }
        assert_eq!(names(&sim, &db), ["fleeting", "lingering", "plain"]);
        let out = sim.step(&[]);
        assert_eq!(names(&sim, &db), ["lingering", "plain"]);
        assert!(!out.events.iter().any(|e| matches!(e, crate::SimEvent::Destroyed { .. })), "expiry is not a death");
    }

    #[test]
    fn a_latinum_object_expires_by_its_life_timer_in_roots_only() {
        let left = |profile: sta_content::Profile| {
            let mut debris = UnitDef::new("debris_fixture", "latinum");
            debris.life = Some(6);
            let content = Arc::new(ContentDb::builder().profile(profile).unit(debris).build().unwrap());
            let setup = GameSetup {
                seed: 5,
                map: Arc::new(sta_content::fake::two_bases()),
                content: content.clone(),
                players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human }],
                options: GameOptions::default(),
            };
            let mut sim = Sim::from_setup(&setup);
            let id = put(&mut sim, &content, "debris_fixture", NEUTRAL);
            let mut seen = Vec::new();
            for _ in 0..7 {
                let out = sim.step(&[]);
                assert!(!out.events.iter().any(|e| matches!(e, crate::SimEvent::Destroyed { .. })), "expiry is not a death");
                seen.push(sim.unit(id).is_some());
            }
            seen
        };
        assert_eq!(left(sta_content::Profile::Fo4), [true, true, true, true, true, true, false], "gone when its lifeTimer runs out");
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::FleetOps4, sta_content::Profile::Fo3] {
            assert!(left(profile).iter().all(|&here| here), "{profile:?} gives the class no countdown");
        }
    }

    #[test]
    fn visible_ai_opt_in_replaces_with_a_productive_yard_only_for_ai() {
        let (mut sim, db) = game(&[(0, Control::Human), (1, Control::Ai("x".into()))]);
        let ai = put(&mut sim, &db, "visible_start", PlayerId(1));
        let human = put(&mut sim, &db, "visible_start", PlayerId(0));
        let neutral = put(&mut sim, &db, "visible_start", NEUTRAL);
        let human_opt_in = put(&mut sim, &db, "visible_other_owner", PlayerId(0));
        let neutral_opt_in = put(&mut sim, &db, "visible_other_owner", NEUTRAL);
        let ai_without_opt_in = put(&mut sim, &db, "visible_other_owner", PlayerId(1));
        let gated = put(&mut sim, &db, "visible_gated", PlayerId(1));
        sim.step(&[]);
        assert!(sim.unit(ai).is_none());
        assert!(sim.unit(human).is_some());
        assert!(sim.unit(neutral).is_some());
        assert!(sim.unit(human_opt_in).is_some(), "visible human opt-in remains outside this rule");
        assert!(sim.unit(neutral_opt_in).is_some(), "visible derelict opt-in remains outside this rule");
        assert!(sim.unit(ai_without_opt_in).is_some(), "visible AI needs its own opt-in");
        assert!(sim.unit(gated).is_some(), "requiredOfficers still prevents instant replacement");
        let yard = sim.units.iter().find(|u| db.unit(u.def).is_some_and(|d| d.odf == "productive_yard")).unwrap();
        assert_eq!(yard.owner, PlayerId(1));
        assert!(!db.unit(yard.def).unwrap().build.list.is_empty());
        for _ in 0..4 { sim.step(&[]); }
        assert!(sim.unit(human).is_some(), "visible human expiry remains disabled");
    }

    #[test]
    fn delayed_visible_ai_replacement_survives_snapshot_with_equal_digests() {
        let (mut sim, db) = game(&[(0, Control::Human), (1, Control::Ai("x".into()))]);
        let source = put(&mut sim, &db, "visible_delayed", PlayerId(1));
        for _ in 0..2 { sim.step(&[]); }
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        assert_eq!(sim.digest(), restored.digest());
        for _ in 0..8 {
            sim.step(&[]);
            restored.step(&[]);
            assert_eq!(sim.digest(), restored.digest());
        }
        assert!(sim.unit(source).is_none());
        assert_eq!(names(&sim, &db), ["productive_yard"]);
        assert_eq!(names(&restored, &db), names(&sim, &db));
    }

    #[test]
    fn captured_visible_ai_source_does_not_fire_its_pending_replacement() {
        let (mut sim, db) = game(&[(0, Control::Human), (1, Control::Ai("x".into()))]);
        let source = put(&mut sim, &db, "visible_delayed", PlayerId(1));
        assert!(sim.apply_edit(PlayerId::SCRIPT, &crate::command::Edit::Team(source, PlayerId(0))));
        for _ in 0..8 { sim.step(&[]); }
        assert_eq!(sim.unit(source).unwrap().owner, PlayerId(0));
        assert_eq!(names(&sim, &db), ["visible_delayed"]);
        assert!(sim.start_effects.is_empty());
    }

    #[test]
    fn an_ai_seat_replaces_at_once_and_a_player_seat_at_its_delay_with_every_matching_entry() {
        let (mut sim, db) = game(&[(0, Control::Human), (1, Control::Ai("x".into()))]);
        put(&mut sim, &db, "src", PlayerId(1));
        sim.step(&[]);
        assert_eq!(names(&sim, &db), ["fresh_ai"]);
        assert_eq!(sim.units.iter().next().unwrap().owner, PlayerId(1));

        let src = put(&mut sim, &db, "src", PlayerId(0));
        let pos = sim.unit(src).unwrap().pos;
        for _ in 0..7 {
            sim.step(&[]);
        }
        // Entry 1's condition names another source; entries 0 and 2 apply (mode 0), case-blind.
        assert_eq!(names(&sim, &db), ["fresh_a", "fresh_ai", "fresh_b"].map(String::from));
        let at = |n: &str| sim.units.iter().find(|u| db.unit(u.def).unwrap().odf == n).unwrap().pos;
        assert_eq!(at("fresh_a").x, pos.x - Fixed::from_int(50));
        assert_eq!(at("fresh_b").x, pos.x + Fixed::from_int(100));
        assert_eq!(at("fresh_b").z, pos.z);
    }

    #[test]
    fn nothing_fires_for_an_owner_kind_the_weapon_does_not_name() {
        // `src` has an AI-only weapon first and a player one second: a player seat
        // sees only the second, a derelict seat only `late`.
        let (mut sim, db) = game(&[(0, Control::Human)]);
        let id = put(&mut sim, &db, "src", NEUTRAL);
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert!(sim.unit(id).is_some(), "no weapon of `src` is for a derelict before `late`");
    }

    #[test]
    fn officer_gated_replacements_are_not_run_and_are_listed() {
        let (mut sim, db) = game(&[(0, Control::Human)]);
        sim.economy.set_personnel(PlayerId(0), None, Some(Fixed::from_int(599_997)));
        let pod = put(&mut sim, &db, "gated", PlayerId(0));
        for _ in 0..40 {
            sim.step(&[]);
        }
        assert!(sim.unit(pod).is_some(), "the faction object stays");
        assert!(sim.start_effects.is_empty());
        assert_eq!(unsupported(&db, db.key("gated").unwrap()), ["need_officers: requiredOfficers 299999 is unavailable for legacy startup rules"]);
    }

    #[test]
    fn weights_draw_from_the_sim_generator_deterministically() {
        let pick = |seed: u64| {
            let mut sim = Sim::new(seed);
            let r = ReplaceDef { instant: [true; 3], delay: 0, mode: 2, required_officers: None, entries: vec![entry(None, vec![class("a", 35, 0), class("b", 35, 0), class("c", 25, 0)])], options: Default::default() };
            (0..64).map(|_| sim.pick_replacements(&r, "x")[0].0.clone()).collect::<Vec<_>>()
        };
        assert_eq!(pick(9), pick(9));
        let drawn = pick(9);
        assert!(["a", "b", "c"].iter().all(|n| drawn.iter().any(|d| d == n)), "{drawn:?}");
    }

    #[test]
    fn pending_rows_survive_snapshot_and_replay_state() {
        let (mut sim, db) = game(&[(0, Control::Human), (1, Control::Ai("x".into()))]);
        put(&mut sim, &db, "src", PlayerId(0));
        put(&mut sim, &db, "fleeting", PlayerId(1));
        assert!(!sim.start_effects.is_empty());
        let mut without = sim.clone();
        without.start_effects = Default::default();
        assert_ne!(sim.digest(), without.digest(), "pending rows are in the digest");
        for _ in 0..4 {
            sim.step(&[]);
        }
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        assert_eq!(restored.digest(), sim.digest());
        for _ in 0..20 {
            sim.step(&[]);
            restored.step(&[]);
            assert_eq!(restored.digest(), sim.digest());
        }
        assert_eq!(names(&restored, &db), names(&sim, &db));
    }

    #[test]
    fn unsupported_lists_what_is_not_run() {
        let mut ball = UnitDef::new("ball", "u_ball_obj");
        ball.hidden = true;
        ball.hardpoints.push(Hardpoint { weapon: DefRef::new("reveal"), node: "root".into(), arc: None });
        let mut head = pod("head", None, &["go", "bad_mode"]);
        head.hardpoints.push(Hardpoint { weapon: DefRef::new("go"), node: "root".into(), arc: None });
        let db = ContentDb::builder()
            .unit(ball)
            .unit(head)
            .weapon(WeaponDef::new("reveal", "cannonimp", WeaponKind::Beam))
            .weapon(replace("go", [true; 3], 0, 0, None, vec![entry(None, vec![class("ball", 0, 0), class("ghost", 0, 0)])]))
            .weapon(replace("bad_mode", [true; 3], 0, 1, None, vec![]))
            .build()
            .unwrap();
        let notes = unsupported(&db, db.key("head").unwrap());
        assert_eq!(
            notes,
            [
                "bad_mode: replacementMode 1 is not simulated",
                "ball: reveal weapon (class cannonimp) is not simulated",
                "go: replacement class ghost is not a unit; not spawned",
            ]
        );
        assert!(unsupported(&db, db.key("ball").unwrap()).len() == 1);
    }
}
