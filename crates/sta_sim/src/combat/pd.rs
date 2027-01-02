//! Point-defence cycles (SIM-06): PD hardpoints shoot down homing shots.
//!
//! Active only when `Features::point_defense_cycles` is on; otherwise PD
//! weapons stay idle, as before.
//!
//! - Each PD hardpoint runs one cycle when its weapon is ready: it removes
//!   the nearest in-flight shot that is homing on the hardpoint's own unit,
//!   comes from a hostile team (or an unknown shooter) and is inside the
//!   weapon's range. One shot per cycle; the mount is then busy for the
//!   weapon's `refire` ticks (at least one). A cycle with nothing to shoot
//!   costs nothing: the mount stays ready.
//! - A salvo bigger than the cycles that fit in the shots' time inside the
//!   range gets through: the rest hit as usual.
//! - Runs at the start of the weapons step, before shots move, so a shot is
//!   judged at the position it had at the end of the last tick. Units go in
//!   ascending id, hardpoints in definition order.
//! - Each cycle emits `Fired` (weapon = the PD weapon, target = the point
//!   the shot was at). There is no intercept event in S4 (see PR).
//! - The PD weapon's `damage` is unused: an intercept always kills.
//!
//! Energy model (SIM-34, `Features::pd_energy`; implements D5, D9). The PD
//! weapon is a toggled special (`Order::Special` on its slot). It starts off.
//! While on it drains `specialEnergyCost` per second from the unit's special
//! energy pool, with nothing to shoot as well (measured on stock A2 and
//! Roots), and switches itself off when the pool reaches 0. Recharge keeps
//! running alongside (`specials.rs`).
//! - Stock rate model: every shot in range that is aimed at the unit or an ally
//!   is taken, on the tick the pool empties too; `shotDelay` is ignored (measured
//!   on stock Armada II; Armada I: read from the executable, static). Native
//!   follows (ours).
//! - `Features::pd_debt_timer` (Roots; measured, creation of the rule also read
//!   from the engine's code): one timer per weapon instance, in ticks. It falls
//!   by one per tick while the weapon is on, is never clamped at 0, is not
//!   reset by toggling, and the weapon fires while it is <= 0; each shot adds
//!   `shotDelay` x (1 + U[0, 0.05]) from the sim's RNG. Switching on needs
//!   energy >= `specialEnergyCost`. Stock also checks the full authored cost
//!   (read from the stock and Roots executables, static).
//! - The ordnance-defence class of the Fleet Operations hooks (3.x, 4 and Roots), a class of its own beside the
//!   laser the debt timer was measured on, scans allied targets' incoming
//!   projectiles, applies the ordnance-name `validTargets` and `hitChance`
//!   lookups, and skips beneficial shots and shots it already missed. Under
//!   Roots it takes the artillery rounds of other sides too, wherever they are aimed, and
//!   a timer holds it for `shotDelay` after each attempt; the 3.x and Evolution classes, alike, have neither. The
//!   eligibility and scan rules were read statically. Shot ID order stands in
//!   for native grid order. The Jan_B variant keeps its existing cooldown.
//! - A unit whose weapons are muted (`WEAPONS_OFF`) neither drains nor fires,
//!   and a PD weapon that is on stays on and its timer stands still. Not
//!   measured; chosen so a mute is not an energy sink. Armada II family: point
//!   defence does not read the cloak's own weapon hold
//!   (`Specials::point_defence_under_cloak`): the Fleet Operations ordnance
//!   defence keeps firing from a full cloak (measured on Roots), and a toggled
//!   point defence is switched off when the engage starts and follows its
//!   switch; destroyed or switched-off weapons and derelicts keep it silent.
//! - The switch is `Order::Special` on the weapon's slot
//!   ([`crate::specials::point_defence_slot`]); every change, including the
//!   auto-off, raises `SimEvent::PointDefenceChanged`. An order switches the
//!   weapon on; it switches it off only when the weapon's `toggle` is set
//!   (`WeaponDef::toggle`, off unless the ODF chain sets it; every game, read
//!   from the executables, static). Shipped point defence sets it in every game
//!   but the Roots base game, whose point defence stays on until its energy runs
//!   out. PD stood off until switched on in the stock A2 and Roots + Classic
//!   bench runs (measured).
//! - Snapshot: the rows stay `Vec<u64>`. Rows of units with energy-model
//!   state start with `u64::MAX` and carry `[ready, on, timer bits]` per
//!   hardpoint; other rows are unchanged, so old snapshots load.

use sta_content::{ContentDb, WeaponKind};
use sta_core::{EntityId, Fixed, TICK_HZ};

use super::rules::OrdnanceDefence;
use super::weapons::{CannonProgress, Shot, draw, flat};
use crate::Rng;
use crate::event::{SimEvent, Target};
use crate::specials::Specials;
use crate::world::{Entities, Fnv, Table};

type Progress = std::collections::BTreeMap<(EntityId, u8), CannonProgress>;

/// Borrow the shared, snapshotted weapon state. Do not create a row until
/// the mount actually fires. The ordinary PD cooldown and debt rules still
/// apply to mounts without an extension policy, including unmodified stock lasers.
struct Cycle<'a> {
    tick: u64,
    key: (EntityId, u8),
    def: &'a sta_content::def::CannonCycleDef,
    progress: &'a mut Progress,
}

impl Cycle<'_> {
    fn fired(&mut self, mount: &mut Mount) {
        let progress = self.progress.entry(self.key).or_default();
        let delay = progress.next_delay(self.tick, self.def);
        mount.ready = self.tick.saturating_add(delay);
        progress.reset_at = (self.def.ready_idle_reset > 0)
            .then(|| mount.ready.saturating_add(self.def.ready_idle_reset));
    }
}

/// One PD hardpoint: the first tick it may cycle again (legacy model), and
/// the energy model's switch and timer.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Mount {
    ready: u64,
    on: bool,
    /// Ticks; negative is debt (Roots model).
    timer: Fixed,
    missed: Vec<u32>,
}

impl Mount {
    fn modelled(&self) -> bool {
        self.on || self.timer != Fixed::ZERO
    }

    fn read_model(words: &[u64]) -> Option<Self> {
        let &[ready, on, timer] = words else { return None };
        let on = match on {
            0 => false,
            1 => true,
            _ => return None,
        };
        Some(Self { ready, on, timer: Fixed::from_bits(timer as i64), missed: Vec::new() })
    }
}

/// Per-unit PD hardpoints.
#[derive(Debug, Clone, Default)]
pub(crate) struct Pd {
    ready: Table<Vec<Mount>>,
}

const MARK: u64 = u64::MAX;
const WITH_MISSES: u64 = u64::MAX - 1;

/// [`Pd`] as the snapshot stores it (rows ascending by unit id).
pub(crate) type PdRec = Vec<(EntityId, Vec<u64>)>;

impl Pd {
    pub(crate) fn to_rec(&self) -> PdRec {
        let Pd { ready } = self;
        ready
            .iter()
            .map(|(id, ms)| {
                let row = if ms.iter().any(|mount| !mount.missed.is_empty()) {
                    let mut row = vec![WITH_MISSES];
                    for Mount { ready, on, timer, missed } in ms {
                        row.extend([*ready, u64::from(*on), timer.to_bits() as u64, missed.len() as u64]);
                        row.extend(missed.iter().copied().map(u64::from));
                    }
                    row
                } else if ms.iter().any(Mount::modelled) {
                    let mut row = vec![MARK];
                    for m in ms {
                        row.extend([m.ready, m.on as u64, m.timer.to_bits() as u64]);
                    }
                    row
                } else {
                    ms.iter().map(|m| m.ready).collect()
                };
                (id, row)
            })
            .collect()
    }

    /// `None` if the rows are not ascending by id or a row is malformed.
    pub(crate) fn from_rec(r: PdRec) -> Option<Pd> {
        let mut rows = Vec::with_capacity(r.len());
        for (id, row) in r {
            let ms = if row.first() == Some(&WITH_MISSES) {
                let mut body = &row[1..];
                let mut mounts = Vec::new();
                while !body.is_empty() {
                    let (model, rest) = body.split_at_checked(3)?;
                    let mut mount = Mount::read_model(model)?;
                    let (&count, rest) = rest.split_first()?;
                    let (misses, remaining) = rest.split_at_checked(usize::try_from(count).ok()?)?;
                    mount.missed = misses.iter().map(|&id| u32::try_from(id).ok()).collect::<Option<_>>()?;
                    if (!mount.on && !mount.missed.is_empty()) || !mount.missed.windows(2).all(|ids| ids[0] < ids[1]) {
                        return None;
                    }
                    mounts.push(mount);
                    body = remaining;
                }
                mounts
            } else if row.first() == Some(&MARK) {
                let body = &row[1..];
                if !body.len().is_multiple_of(3) {
                    return None;
                }
                body.chunks(3)
                    .map(Mount::read_model)
                    .collect::<Option<Vec<_>>>()?
            } else {
                row.into_iter().map(|ready| Mount { ready, ..Mount::default() }).collect()
            };
            rows.push((id, ms));
        }
        Some(Pd {
            ready: Table::from_rows(rows)?,
        })
    }

    pub(crate) fn is_on(&self, id: EntityId, i: usize) -> bool {
        self.ready.get(id).and_then(|r| r.get(i)).is_some_and(|m| m.on)
    }

    /// Entities with at least one active mount, in ascending id order.
    pub(crate) fn active_entities(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.ready.iter().filter(|(_, mounts)| mounts.iter().any(|m| m.on)).map(|(id, _)| id)
    }

    /// Switch the PD weapon at hardpoint `i` of `u` on or off (a toggle).
    /// True when the order took.
    pub(crate) fn toggle(
        &mut self,
        db: &ContentDb,
        specials: &Specials,
        id: EntityId,
        def: &sta_content::UnitDef,
        i: usize,
    ) -> bool {
        let Some(w) = db.weapon(def.hardpoints[i].weapon.key) else { return false };
        if !crate::specials::pd_enabled(db, w) {
            return false;
        }
        if self.ready.get(id).is_none() {
            self.ready.insert(id, vec![Mount::default(); def.hardpoints.len()]);
        }
        let on = self.ready.get(id).is_some_and(|r| r[i].on);
        // A weapon without `toggle` is not switched off by a repeated order: the order activates it
        // again, which changes nothing while it is on (every game; read from the executables, static).
        if on && !w.toggle {
            return false;
        }
        if !on && !crate::specials::point_defence_has_energy(db, w, specials.energy_of(id)) {
            return false;
        }
        if let Some(r) = self.ready.get_mut(id) {
            r[i].on = !on;
            r[i].missed.clear();
        }
        true
    }

    #[cfg(test)]
    pub(crate) fn reload(&self, id: EntityId, i: usize) -> Fixed {
        self.ready.get(id).and_then(|row| row.get(i)).map_or(Fixed::ZERO, |mount| mount.timer)
    }

    /// Adds `hold` ticks to what is left of the reload of the point defence at hardpoint `i` of `id` (a craft of
    /// `mounts` hardpoints); a debt is forgotten first.
    pub(crate) fn delay(&mut self, id: EntityId, mounts: usize, i: usize, hold: u64) {
        if self.ready.get(id).is_none() {
            self.ready.insert(id, vec![Mount::default(); mounts]);
        }
        if let Some(mount) = self.ready.get_mut(id).and_then(|row| row.get_mut(i)) {
            mount.timer = mount.timer.max(Fixed::ZERO) + Fixed::from_int(hold.min(i32::MAX as u64) as i32);
        }
    }

    /// The tick each hardpoint may cycle again, by its unit (the other model's timers run only while its unit's do).
    pub(super) fn waits(&mut self) -> impl Iterator<Item = (EntityId, &mut u64)> {
        self.ready.iter_mut().flat_map(|(id, mounts)| mounts.iter_mut().map(move |m| (id, &mut m.ready)))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.ready.is_empty()
    }

    /// Switch off every point-defence mount of `id` that is on, except the Fleet Operations
    /// ordnance defence, which is not a toggled weapon. Returns whether any went off.
    pub(crate) fn switch_off_toggled(&mut self, db: &ContentDb, id: EntityId, def: &sta_content::UnitDef) -> bool {
        self.switch_off(db, id, def, |w| !w.ordnance_defence)
    }

    /// Switch off every point-defence mount of `id` that is on and sets `overrideSubSystem`, the
    /// ordnance defence included (`specials::weapon_hold`). Returns whether any went off.
    pub(crate) fn switch_off_override(&mut self, db: &ContentDb, id: EntityId, def: &sta_content::UnitDef) -> bool {
        self.switch_off(db, id, def, crate::specials::weapon_hold::overrides)
    }

    fn switch_off(&mut self, db: &ContentDb, id: EntityId, def: &sta_content::UnitDef, which: impl Fn(&sta_content::WeaponDef) -> bool) -> bool {
        let Some(mounts) = self.ready.get_mut(id) else { return false };
        let mut any = false;
        for (m, hp) in mounts.iter_mut().zip(&def.hardpoints) {
            if m.on && db.weapon(hp.weapon.key).is_some_and(&which) {
                m.on = false;
                m.missed.clear();
                any = true;
            }
        }
        any
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.u64(self.ready.len() as u64);
        for (id, rs) in self.ready.iter() {
            h.u64(id.0 as u64);
            for m in rs {
                h.u64(m.ready);
                if m.modelled() {
                    h.u64(m.on as u64);
                    h.fixed(m.timer);
                }
                if !m.missed.is_empty() {
                    h.u64(WITH_MISSES);
                    h.u64(m.missed.len() as u64);
                    for &shot in &m.missed {
                        h.u64(u64::from(shot));
                    }
                }
            }
        }
    }

    /// One tick of point defence: remove the shots the ready PD mounts take.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step(
        &mut self,
        tick: u64,
        units: &Entities,
        db: &ContentDb,
        teams: crate::relations::Diplomacy<'_>,
        shots: &mut Vec<Shot>,
        specials: &mut Specials,
        subsystems: &super::damage::Subsystems,
        ammunition: &mut super::ammunition::Ammunition,
        progress: &mut Progress,
        bounds: Option<(sta_core::Vec3, sta_core::Vec3)>,
        rng: &mut Rng,
        events: &mut Vec<SimEvent>,
    ) {
        let gone: Vec<EntityId> = self
            .ready
            .iter()
            .filter(|(id, _)| units.get(*id).is_none_or(|u| u.hull[1] <= Fixed::ZERO))
            .map(|(id, _)| id)
            .collect();
        for id in gone {
            self.ready.remove(id);
        }
        for u in units.iter() {
            if u.hull[1] <= Fixed::ZERO
                || u.is_unfinished()
                || specials.stasis(u.id, tick)
            {
                continue;
            }
            // Weapons down but by the unit's own cloak: only a mount with `overrideSubSystem` works.
            let down = u.flags.contains(crate::view::UnitFlags::WEAPONS_OFF) && !specials.point_defence_under_cloak(db, u, subsystems)
                || specials.a2_held(u.id, crate::command::Subsystem::Weapons, tick);
            let Some(def) = db.unit(u.def) else { continue };
            for (i, hp) in def.hardpoints.iter().enumerate() {
                let Some(w) = db.weapon(hp.weapon.key) else {
                    continue;
                };
                if w.kind != WeaponKind::PointDefence || down && !crate::specials::weapon_hold::overrides(w) {
                    continue;
                }
                // Under the cloak's own hold (`Specials::point_defence_under_cloak`) the ordnance
                // defence fires and a toggled point defence follows its switch; a mount STA64 does
                // not model as toggled stays held with the other weapons.
                if !down && u.flags.contains(crate::view::UnitFlags::WEAPONS_OFF) && !(w.ordnance_defence || crate::specials::pd_enabled(db, w)) {
                    continue;
                }
                let feats = db.weapon_features(w);
                // The loader's mark names the laser class (Armada II family: with `special = 1`). It says that the weapon
                // runs on energy, not whose rules it follows.
                let laser = w.a1_special.is_some_and(|s| s.kind == sta_content::A1SpecialKind::PointDefense);
                if !feats.point_defense_cycles && !laser {
                    continue;
                }
                let cycle = w.cannon_cycle.as_ref().filter(|def| def.repeat_at < def.delays.len())
                    .map(|def| Cycle { tick, key: (u.id, i as u8), def, progress: &mut *progress });
                let arc = super::weapons::ArcGate::for_mount(db, w, None);
                // Armada I takes a shot only where one of the weapon's nodes reaches it; with none it drains
                // energy and shoots nothing (`fire_node`).
                let nodes_reach = super::fire_node::nodes_ask_the_reach(db, def);
                let node_at = |at| if nodes_reach { super::fire_node::choose_for_point(db, def, i, u, at, w.range).and_then(super::fire_node::Muzzle::index) } else { None };
                let reaches = |at| if nodes_reach { node_at(at).is_some() } else { flat(u.pos, at).1 <= w.range && arc.allows(u, at) };
                if w.ordnance_defence && feats.pd_energy && OrdnanceDefence::of(db.profile()) != OrdnanceDefence::AsPointDefence {
                    if let Some(mounts) = self.ready.get_mut(u.id) {
                        Self::fleet_ops_scan(&mut mounts[i], cycle, i as u8, w, u, db, units, teams, shots, specials, arc, (tick, bounds.map_or(sta_core::Vec3::ZERO, |(min, _)| min)),
                            |weapon| ammunition.spend(u, def, weapon.ammunition_cost), rng, events);
                    }
                    continue;
                }
                if feats.pd_energy || laser {
                    self.energy_cycle(
                        u.id, i, w, cycle, feats.pd_debt_timer, u, units, teams, shots, specials, Reach { at: &reaches, node: &node_at }, || ammunition.spend(u, def, w.ammunition_cost), rng, events,
                    );
                    continue;
                }
                if self.ready.get(u.id).is_some_and(|r| r[i].ready > tick) {
                    continue;
                }
                // Nearest hostile shot homing on this unit, inside range;
                // the list is ascending by shot id, so ties go to the lowest.
                let mut best: Option<(Fixed, usize)> = None;
                for (k, s) in shots.iter().enumerate() {
                    if s.target != u.id {
                        continue;
                    }
                    let friendly = units
                        .get(s.shooter)
                        .is_some_and(|sh| teams.is_seat(sh.owner) && teams.confirmed_ally(sh.owner, u.owner));
                    let d = flat(u.pos, s.pos).1;
                    if friendly || !reaches(s.pos) || best.is_some_and(|(bd, _)| d >= bd) {
                        continue;
                    }
                    best = Some((d, k));
                }
                let Some((_, k)) = best else { continue };
                if !ammunition.spend(u, def, w.ammunition_cost) { continue; }
                let s = shots.remove(k);
                if self.ready.get(u.id).is_none() {
                    self.ready.insert(u.id, vec![Mount::default(); def.hardpoints.len()]);
                }
                if let Some(r) = self.ready.get_mut(u.id) {
                    if let Some(mut cycle) = cycle {
                        cycle.fired(&mut r[i]);
                    } else {
                        r[i].ready = tick + w.refire.max(1);
                    }
                }
                events.push(SimEvent::Fired {
                    shooter: u.id,
                    weapon: w.key,
                    hardpoint: i as u8,
                    target: Target::Point(s.pos),
                });
                events.extend(SimEvent::node_of_a_shot_at_a_point(u.id, w.key, i as u8, node_at(s.pos)));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fleet_ops_scan(
        mount: &mut Mount,
        mut cycle: Option<Cycle<'_>>,
        hardpoint: u8,
        weapon: &sta_content::WeaponDef,
        unit: &crate::world::Entity,
        db: &ContentDb,
        units: &Entities,
        teams: crate::relations::Diplomacy<'_>,
        shots: &mut Vec<Shot>,
        specials: &mut Specials,
        arc: super::weapons::ArcGate,
        (tick, corner): (u64, sta_core::Vec3),
        mut spend: impl FnMut(&sta_content::WeaponDef) -> bool,
        rng: &mut Rng,
        events: &mut Vec<SimEvent>,
    ) {
        if !mount.on {
            return;
        }
        let timed = OrdnanceDefence::of(db.profile()) == OrdnanceDefence::OwnScanWithATimer && cycle.is_none();
        let shot_delay = Fixed::from_int(weapon.refire.min(i32::MAX as u64) as i32);
        if timed {
            mount.timer = (mount.timer - Fixed::ONE).max(Fixed::ZERO);
        }
        let empty = drain_energy(unit.id, weapon.energy_cost, specials);
        let roots = crate::specials::follows_artillery(db.profile());
        // What it may take, with what each kind of ordnance is asked: a torpedo flies at an ally of both sides'
        // word; an artillery round has no target, and the owner's own word on its firer decides (read from the
        // hooks, static).
        let mut incoming: Vec<(u32, sta_content::ContentKey, sta_core::Vec3, bool)> = shots.iter().map(|shot| {
            let guarded = units.get(shot.target).is_some_and(|target| teams.confirmed_ally(unit.owner, target.owner));
            (shot.id, shot.weapon, shot.pos, guarded)
        }).collect();
        if roots {
            incoming.extend(specials.a2.artillery(db, tick).map(|round| {
                (round.id, round.weapon, round.pos, teams.view(unit.owner, round.owner) != crate::view::Relation::Ally)
            }));
        }
        mount.missed.retain(|id| incoming.iter().any(|row| row.0 == *id));
        if roots {
            incoming.sort_by_key(|&(id, _, pos, _)| (scan_cell(pos.z - corner.z), scan_cell(pos.x - corner.x), id));
        }
        let mut downed = Vec::new();
        for (id, key, pos, guarded) in incoming {
            if cycle.as_ref().is_some_and(|c| c.tick < mount.ready) || timed && mount.timer > Fixed::ZERO { break; }
            let Some(projectile) = db.weapon(key) else { continue };
            if !guarded
                || projectile.base.beneficial == Some(true)
                || (pos.x - unit.pos.x).abs() > weapon.range
                || (pos.z - unit.pos.z).abs() > weapon.range || !arc.allows(unit, pos)
            {
                continue;
            }
            let ordnance = projectile.ordnance_name.as_deref().unwrap_or(&projectile.odf);
            if weapon.valid_targets.as_ref().is_some_and(|lookup| {
                super::hit_roll::row(lookup, ordnance).unwrap_or(lookup.base) != Fixed::ONE
            }) {
                continue;
            }
            let Err(index) = mount.missed.binary_search(&id) else { continue };
            if !spend(weapon) { continue; }
            let chance = weapon.base.hit_chance.as_ref().map_or(Fixed::ONE, |lookup| {
                super::hit_roll::row(lookup, ordnance).unwrap_or(lookup.base)
            });
            // A fired attempt can miss. Skipped candidates and failed
            // ammunition debits never reach this point.
            if let Some(cycle) = &mut cycle { cycle.fired(mount); }
            if timed { mount.timer = shot_delay; }
            if draw(rng) > chance {
                mount.missed.insert(index, id);
                events.push(SimEvent::WeaponFireSound { shooter: unit.id, weapon: weapon.key });
                continue;
            }
            events.push(SimEvent::Fired {
                shooter: unit.id,
                weapon: weapon.key,
                hardpoint,
                target: Target::Point(pos),
            });
            downed.push(id);
        }
        shots.retain(|shot| !downed.contains(&shot.id));
        for id in downed {
            specials.a2.intercept_artillery(db, id);
        }
        if empty {
            mount.on = false;
            mount.missed.clear();
            events.push(SimEvent::PointDefenceChanged { id: unit.id, on: false });
        }
    }

    /// Nearest hostile shot in range that is aimed at the unit or at a confirmed ally of it.
    fn nearest(
        u: &crate::world::Entity,
        units: &Entities,
        teams: crate::relations::Diplomacy<'_>,
        shots: &[Shot],
        reaches: &dyn Fn(sta_core::Vec3) -> bool,
    ) -> Option<usize> {
        let mut best: Option<(Fixed, usize)> = None;
        for (k, s) in shots.iter().enumerate() {
            if s.target != u.id
                && !units.get(s.target).is_some_and(|target| teams.confirmed_ally(u.owner, target.owner))
            {
                continue;
            }
            let friendly = units
                .get(s.shooter)
                .is_some_and(|sh| teams.is_seat(sh.owner) && teams.confirmed_ally(sh.owner, u.owner));
            let d = flat(u.pos, s.pos).1;
            if friendly || !reaches(s.pos) || best.is_some_and(|(bd, _)| d >= bd) {
                continue;
            }
            best = Some((d, k));
        }
        best.map(|b| b.1)
    }

    /// One tick of one PD hardpoint under the energy model.
    #[allow(clippy::too_many_arguments)]
    fn energy_cycle(
        &mut self,
        id: EntityId,
        i: usize,
        w: &sta_content::WeaponDef,
        mut cycle: Option<Cycle<'_>>,
        debt: bool,
        u: &crate::world::Entity,
        units: &Entities,
        teams: crate::relations::Diplomacy<'_>,
        shots: &mut Vec<Shot>,
        specials: &mut Specials,
        reach: Reach<'_>,
        mut spend: impl FnMut() -> bool,
        rng: &mut Rng,
        events: &mut Vec<SimEvent>,
    ) {
        let Some(m) = self.ready.get_mut(id).map(|r| &mut r[i]) else { return };
        if !m.on {
            return;
        }
        // Energy first: the drain is per second whether or not there is
        // anything to shoot.
        let empty = drain_energy(id, w.energy_cost, specials);
        if cycle.is_none() && w.ordnance_defence {
            m.timer = (m.timer - Fixed::ONE).max(Fixed::ZERO);
        } else if cycle.is_none() && debt {
            m.timer = m.timer - Fixed::ONE;
        }
        let fixed_reload = w.ordnance_defence;
        let shot_delay = Fixed::from_int(w.refire.min(i32::MAX as u64) as i32);
        while cycle.as_ref().map_or_else(
            || !(debt || fixed_reload) || m.timer <= Fixed::ZERO,
            |c| c.tick >= m.ready,
        ) {
            let Some(k) = Self::nearest(u, units, teams, shots, reach.at) else { break };
            if !spend() { break; }
            let s = shots.remove(k);
            if let Some(cycle) = &mut cycle {
                cycle.fired(m);
            } else if fixed_reload {
                m.timer = shot_delay;
            } else if debt {
                // + 0 to 5 % jitter from the sim's RNG.
                m.timer = m.timer + shot_delay * (Fixed::ONE + draw(rng) * Fixed::from_int(5) / Fixed::from_int(100));
            }
            events.push(SimEvent::Fired {
                shooter: id,
                weapon: w.key,
                hardpoint: i as u8,
                target: Target::Point(s.pos),
            });
            events.extend(SimEvent::node_of_a_shot_at_a_point(id, w.key, i as u8, (reach.node)(s.pos)));
        }
        if empty {
            m.on = false;
            events.push(SimEvent::PointDefenceChanged { id, on: false });
        }
    }
}

/// What one point defence reaches from where its unit stands.
#[derive(Clone, Copy)]
struct Reach<'a> {
    /// Whether it reaches a shot at that place.
    at: &'a dyn Fn(sta_core::Vec3) -> bool,
    /// The listed node it fires from at that place, where the nodes ask the reach.
    node: &'a dyn Fn(sta_core::Vec3) -> Option<u16>,
}

/// The row or column of the search grid `offset` from the map's corner lies in: cells of 200 units, taken row by row,
/// the oldest ordnance of a cell first (read from the executable, static).
fn scan_cell(offset: Fixed) -> i64 {
    offset.to_bits().div_euclid(Fixed::from_int(200).to_bits()).max(0)
}

fn drain_energy(id: EntityId, cost: Fixed, specials: &mut Specials) -> bool {
    let Some(energy) = specials.energy_mut(id) else { return cost > Fixed::ZERO };
    *energy = (*energy - cost / Fixed::from_int(TICK_HZ as i32)).max(Fixed::ZERO);
    *energy == Fixed::ZERO
}

#[cfg(test)]
#[test]
fn fleet_ops_pd_keeps_misses_and_ignores_beneficial_and_unlisted_shots() {
    // The 3.x and Evolution class takes every shot it may at once; Roots' waits `shotDelay` after the attempt it missed.
    fleet_ops_pd_scan(sta_content::Profile::Fo3, &[&[1, 2, 4], &[1, 2, 4]]);
    fleet_ops_pd_scan(sta_content::Profile::FleetOps4, &[&[1, 2, 4], &[1, 2, 4]]);
    fleet_ops_pd_scan(sta_content::Profile::Fo4, &[&[1, 2, 3, 4], &[1, 2, 3, 4], &[1, 2, 4], &[1, 2, 4]]);
}

/// Shots left after each scan of a point defence with a delay of two ticks.
#[cfg(test)]
fn fleet_ops_pd_scan(profile: sta_content::Profile, left: &[&[u32]]) {
    use std::sync::Arc;
    use sta_content::{Lookup, UnitDef, WeaponDef};
    use sta_core::{PlayerId, Vec3};

    let mut intercept = WeaponDef::new("defence", "ordnancedefenseweapon", WeaponKind::PointDefence);
    intercept.range = Fixed::from_int(30);
    intercept.refire = 2;
    intercept.valid_targets = Some(Lookup {
        base: Fixed::ONE,
        rows: vec![(Arc::from("ignored"), Fixed::ZERO)].into(),
    });
    intercept.base.hit_chance = Some(Lookup {
        base: Fixed::ONE,
        rows: vec![(Arc::from("miss"), -Fixed::ONE)].into(),
    });
    let mut beneficial = WeaponDef::new("helpful", "torpedo", WeaponKind::Projectile);
    beneficial.base.beneficial = Some(true);
    let mut craft = UnitDef::new("defender", "craft");
    craft.hull = Fixed::from_int(100);
    let db = Arc::new(ContentDb::builder().profile(profile).unit(craft)
        .weapon(intercept)
        .weapon(beneficial)
        .weapon(WeaponDef::new("hit", "torpedo", WeaponKind::Projectile))
        .weapon(WeaponDef::new("miss", "torpedo", WeaponKind::Projectile))
        .weapon(WeaponDef::new("ignored", "torpedo", WeaponKind::Projectile))
        .build().unwrap());
    let mut sim = crate::Sim::from_setup(&crate::setup::GameSetup {
        seed: 7,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: Vec::new(),
        options: Default::default(),
    });
    let id = sim.spawn_def(db.key("defender").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let unit = sim.units.get(id).unwrap();
    let weapon = db.weapon(db.key("defence").unwrap()).unwrap();
    let mut shots: Vec<_> = ["miss", "helpful", "hit", "ignored"].iter().enumerate().map(|(i, name)| Shot {
        id: (i + 1) as u32,
        shooter: id,
        target: id,
        weapon: db.key(name).unwrap(),
        pos: unit.pos,
        step: Fixed::ONE,
        damage: Fixed::ONE,
        flight: None,
        location: None,
        aim_node: None,
    }).collect();
    let mut pd = Pd::default();
    pd.ready.insert(id, vec![Mount { on: true, ..Default::default() }]);
    let mut events = Vec::new();
    let scan = |pd: &mut Pd, shots: &mut Vec<Shot>, events: &mut Vec<SimEvent>| {
        Pd::fleet_ops_scan(&mut pd.ready.get_mut(id).unwrap()[0], None, 0, weapon, unit, &db, &sim.units,
            crate::relations::Diplomacy::plain(&[]), shots, &mut Specials::default(), Default::default(), (0, Vec3::ZERO), |_| true, &mut Rng::new(7), events);
    };
    for (step, want) in left.iter().enumerate() {
        scan(&mut pd, &mut shots, &mut events);
        assert_eq!(shots.iter().map(|shot| shot.id).collect::<Vec<_>>(), *want, "{profile:?} scan {step}");
        let restored = Pd::from_rec(pd.to_rec()).unwrap();
        assert_eq!(restored.to_rec(), pd.to_rec());
        pd = restored;
    }
    assert!(matches!(events.as_slice(), [SimEvent::WeaponFireSound { .. }, SimEvent::Fired { .. }]), "{profile:?}: the miss is not tried again");
}

#[test]
fn ready_idle_starts_after_reload_and_each_mount_has_its_own_cycle() {
    let mut progress = Progress::new();
    let def = sta_content::def::CannonCycleDef { delays: vec![3, 7], repeat_at: 1, ready_idle_reset: 5 };
    let mut fire = |tick, slot| {
        let mut mount = Mount::default();
        Cycle { tick, key: (EntityId(1), slot), def: &def, progress: &mut progress }.fired(&mut mount);
        mount.ready
    };
    assert_eq!(fire(1, 0), 4);
    assert_eq!(fire(4, 0), 11);
    assert_eq!(fire(4, 1), 7);
    assert_eq!(fire(15, 0), 22); // four ticks idle, still repeating
    assert_eq!(fire(27, 0), 30); // five ticks idle, back to slot zero
}
