//! Automatic target choice and assist (SIM-36). Implements D5, D9.
//!
//! **Target choice** (`target_score`). A craft picks one target for all its
//! regular weapons: its attack order's, else the visible enemy within its
//! longest regular weapon range with the highest score; each weapon then
//! fires at that one target when it is in that weapon's range and arc.
//! The score is `attackPower / current shields` (`attackPower` alone below one
//! point of shields) in stock Armada II; the Fleet Operations hooks (Fo3,
//! FleetOps4, Fo4) patch it to `attackPower / (current hull + current
//! shields)` with no low-shield case. In every profile the best slot starts at
//! -1 and a candidate must score strictly higher, so a score of -1 or less is
//! never picked (read from the executable and the three hooks, static).
//! Read from the executable (stock A2 and the Roots engine, the same code,
//! static); measured on stock and Roots + STA2 Classic with
//! candidates differing in class, shields-hull and distance: a Galaxy and a
//! Defiant side by side, the Defiant (lower shields, same `attackPower`) is
//! chosen. Equal scores fall to the engine's spatial-grid walk, which depends on
//! map position: STA64 takes the nearer, then the lower id (not measured as a
//! rule; the measured picks between equal candidates moved with the scene's
//! position). In the Armada II family the candidates are the enemies within the
//! scan radius, `rangeScan` or the longest regular weapon range if that is
//! longer, by the 3D centre distance, and the best one is kept even out of
//! weapon range: a better target just out of reach holds an idle or moving
//! craft's fire while a worse one sits in reach (read from the executable,
//! stock and the Roots engine alike, static; not measured). An idle craft
//! turns to that target where it stands (`movement::idle_facing`), a
//! computer's at red attacks it (`alert::a2`). A planet in the way does not count in the
//! choice, only for the shot, so an enemy behind one holds the fire as well (the same grade). Armada I and Native pick within
//! weapon reach on the map plane.
//!
//! **Assist** (`idle_assist`). An idle craft with regular weapons, finding
//! within its sensor range (`rangeScan`) itself or an ally hit in the last
//! second, attacks that ally's last attacker; under `assist_on_ally_fire`
//! (stock) one that fired in the last second also draws it in, onto its own
//! best target in scan range. The craft itself counts as one of the allies
//! (as the engine reads it): an idle craft that fired takes an attack order on
//! its best target and closes in. The attack is an
//! ordinary attack order, so the approach rules apply (stock: `combatSpeed`).
//! Read from the executable (stock, static); measured on stock at every movement
//! autonomy (helper 600 from an attacked ally assists, 1500 does not) and on
//! Roots + STA2 Classic, where only high movement autonomy assists
//! (`assist_high_autonomy_only`) and a firing ally draws no one in (the Roots
//! engine's patch of the idle state, read statically). That also explains the
//! measured idle picks: a stock craft that is shot at turns on its attacker,
//! a Roots one at medium autonomy keeps its best-scoring target. Alert status (LUA-32, `alert`): a green or special-forces craft never assists (yellow assists as red does). Not modelled: the
//! leash of the idle craft's hold point and the attack pattern it flies inside it.
//!
//! The memory of who was hit by whom and who fired is kept for one second.

use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ};

use super::damage::Subsystems;
use super::rules::{self, ScoreAgainst, TargetChoice};
use crate::event::SimEvent;
use crate::relations::Side;
use crate::view::UnitFlags;
use crate::watchdog::OwnPick;
use crate::world::{Entity, EntityKind, Fnv, Table};
use crate::Sim;

/// How long a hit or a shot counts for an assist: one second (read from
/// the executable, static).
fn window() -> u64 {
    TICK_HZ as u64
}

/// The last hit taken (tick, attacker) and the last shot fired (tick), per
/// entity, for at most [`window`] ticks.
#[derive(Debug, Clone, Default)]
pub struct Engagement {
    hit: Table<(u64, EntityId)>,
    fired: Table<u64>,
}

/// [`Engagement`] as the snapshot stores it.
pub(crate) type EngagementRec = (Vec<(EntityId, (u64, EntityId))>, Vec<(EntityId, u64)>);

impl Engagement {
    pub(crate) fn is_empty(&self) -> bool {
        self.hit.is_empty() && self.fired.is_empty()
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.hit.remove(id);
        self.fired.remove(id);
    }

    /// Note this tick's hits and shots; forget what is older than the window. A hit its target does not
    /// register ([`SimEvent::registered_hit`]) is not noted.
    pub(crate) fn record(&mut self, db: Option<&ContentDb>, tick: u64, events: &[SimEvent]) {
        for e in events {
            if let Some((target, by)) = e.registered_hit(db).filter(|(target, by)| target != by) {
                self.hit.insert(target, (tick, by));
            }
            if let SimEvent::Fired { shooter, .. } = *e {
                self.fired.insert(shooter, tick);
            }
        }
        let old = |t: u64| tick >= t.saturating_add(window());
        let stale: Vec<EntityId> = self.hit.iter().filter(|(_, h)| old(h.0)).map(|(id, _)| id).collect();
        for id in stale {
            self.hit.remove(id);
        }
        let stale: Vec<EntityId> = self.fired.iter().filter(|(_, t)| old(**t)).map(|(id, _)| id).collect();
        for id in stale {
            self.fired.remove(id);
        }
    }

    /// Note a hit of `by` on `target` at `tick` that raises no event: a beam held on it.
    pub(crate) fn note_hit(&mut self, target: EntityId, tick: u64, by: EntityId) {
        self.hit.insert(target, (tick, by));
    }

    /// The last hit `id` took within the window: `(tick, attacker)`.
    pub(crate) fn hit_of(&self, id: EntityId) -> Option<(u64, EntityId)> {
        self.hit.get(id).copied()
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("engagement-v1");
        h.u64(self.hit.len() as u64);
        for (id, (t, by)) in self.hit.iter() {
            h.u64(id.0 as u64);
            h.u64(*t);
            h.u64(by.0 as u64);
        }
        h.u64(self.fired.len() as u64);
        for (id, t) in self.fired.iter() {
            h.u64(id.0 as u64);
            h.u64(*t);
        }
    }

    pub(crate) fn to_rec(&self) -> EngagementRec {
        let Engagement { hit, fired } = self;
        (hit.iter().map(|(id, h)| (id, *h)).collect(), fired.iter().map(|(id, t)| (id, *t)).collect())
    }

    /// `None` when rows do not ascend, a tick is after `now`, or a row's
    /// entity is not `exists`.
    pub(crate) fn from_rec(r: EngagementRec, now: u64, exists: impl Fn(EntityId) -> bool) -> Option<Engagement> {
        if r.0.iter().any(|(id, (t, _))| *t > now || !exists(*id)) || r.1.iter().any(|(id, t)| *t > now || !exists(*id)) {
            return None;
        }
        Some(Engagement { hit: Table::from_rows(r.0)?, fired: Table::from_rows(r.1)? })
    }
}

/// `attackPower` when no ODF in the chain sets it: 0.5, the engine's base
/// class default (read from the executable, static).
fn default_attack_power() -> Fixed {
    Fixed::ONE / Fixed::from_int(2)
}

/// The score a candidate must beat to be picked: the engine's best slot starts at -1 and a
/// score must be strictly higher, so -1 or less is never picked (read from the executable,
/// stock and the Roots engine alike, static).
fn score_floor() -> Fixed {
    -Fixed::ONE
}

/// `a / b` without wrapping: clamped to the representable range, and a division by zero
/// signed by `a` (the engine's floats give an infinity). `0 / 0` (a NaN in the engine, which
/// never compares higher) gives the lowest value, below the floor.
fn saturating_div(a: Fixed, b: Fixed) -> Fixed {
    if b == Fixed::ZERO {
        return Fixed::from_bits(if a > Fixed::ZERO { i64::MAX } else { i64::MIN });
    }
    let q = (i128::from(a.to_bits()) << 32) / i128::from(b.to_bits());
    Fixed::from_bits(q.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

/// The engine's score of an enemy. Stock Armada II: `attackPower / current shields`, or
/// `attackPower` below one point of shields. The Fleet Operations hooks (Fo3, FleetOps4,
/// Fo4) replace the division with `attackPower / (current hull + current shields)` and drop
/// the low-shield case (read from the three hooks' patch of the score, static).
pub(crate) fn score(db: &ContentDb, t: &Entity) -> Fixed {
    let power = db.unit(t.def).and_then(|d| d.attack_power).unwrap_or_else(default_attack_power);
    let shields = t.shields.now.iter().fold(Fixed::ZERO, |a, s| a + *s);
    match TargetChoice::of(db.profile()).score {
        ScoreAgainst::HullAndShields => saturating_div(power, t.hull[0] + shields),
        ScoreAgainst::Shields if shields >= Fixed::ONE => saturating_div(power, shields),
        ScoreAgainst::Shields => power,
    }
}

/// The best target of `u` among `candidates` within `reach` (centre
/// distance, [`scan_distance`]): highest score (above [`score_floor`] in the Armada II family),
/// then nearer, then lower id.
/// `fire`: `reach` is a weapon reach, tested as the weapons do
/// ([`super::weapons::in_fire_reach`]); otherwise a scan distance, centre to centre.
pub(crate) fn best<'a>(db: &ContentDb, u: &Entity, reach: Fixed, fire: bool, candidates: impl Iterator<Item = &'a Entity>) -> Option<&'a Entity> {
    let floor = TargetChoice::of(db.profile()).has_a_score_floor;
    let mut out: Option<(Fixed, Fixed, &Entity)> = None;
    for t in candidates {
        if !(if fire { super::weapons::in_fire_reach(db, u, t, reach) } else { in_scan_reach(db, u, t, reach) }) {
            continue;
        }
        let d = scan_distance(db, u, t);
        let s = score(db, t);
        if floor && s <= score_floor() {
            continue;
        }
        let better = match out {
            None => true,
            Some((bs, bd, _)) => s > bs || (s == bs && d < bd),
        };
        if better {
            out = Some((s, d, t));
        }
    }
    out.map(|o| o.2)
}

/// The nearest of `candidates` within scan distance `reach` (centre to centre), then the lower
/// id: in the Armada II family an attack without a commanded target falls back to it when no
/// candidate beats the [`score_floor`]. Nearest is from surface to surface: the 3D centre
/// distance less both class radii, so a large craft can be nearer than a small one whose
/// centre is closer (read from the executable, stock and the Roots engine alike, static).
pub(crate) fn nearest<'a>(db: &ContentDb, u: &Entity, reach: Fixed, candidates: impl Iterator<Item = &'a Entity>) -> Option<&'a Entity> {
    candidates
        .filter(|t| in_scan_reach(db, u, t, reach))
        .map(|t| (super::weapons::sphere_gap(db, u, t), t))
        .min_by_key(|(d, t)| (*d, t.id))
        .map(|(_, t)| t)
}

/// The centre distance from `u` to `t` that [`best`] and [`nearest`] test a scan reach against.
/// Armada II family: in 3D, as the engine takes its target candidates (read from the executable,
/// stock and the Roots engine alike, static). Armada I (paused) and Native: on the map plane.
pub(crate) fn scan_distance(db: &ContentDb, u: &Entity, t: &Entity) -> Fixed {
    squared_scan_distance(db, u, t).sqrt()
}

/// Exactly [`scan_distance`]` <= reach`, without the square root.
pub(crate) fn in_scan_reach(db: &ContentDb, u: &Entity, t: &Entity, reach: Fixed) -> bool {
    let Ok(r) = u128::try_from(reach.to_bits()) else { return false };
    let squared = squared_scan_distance(db, u, t).to_bits().max(0).unsigned_abs();
    // The root is rounded down, so it is at most `r` exactly when its square is below that of `r + 1`.
    (u128::from(squared) << 32) < (r + 1) * (r + 1)
}

fn squared_scan_distance(db: &ContentDb, u: &Entity, t: &Entity) -> Fixed {
    if TargetChoice::of(db.profile()).scans_in_space {
        squared_distance_3d(u.pos, t.pos)
    } else {
        let (dx, dz) = (t.pos.x - u.pos.x, t.pos.z - u.pos.z);
        dx * dx + dz * dz
    }
}

/// The scan radius of an idle or moving craft's automatic fire target in the Armada II family:
/// `rangeScan`, or the longest regular weapon range `reach` when that is longer (read from the
/// executable, stock and the Roots engine alike, static). STA64 models no sensor upgrade, so
/// `rangeScan` is the ODF value.
pub(crate) fn scan_radius(def: &sta_content::UnitDef, reach: Fixed) -> Fixed {
    def.sensor.max(reach)
}

/// The square of the 3D distance, never negative: taken in a wide integer so far points cannot wrap.
fn squared_distance_3d(a: sta_core::Vec3, b: sta_core::Vec3) -> Fixed {
    Fixed::from_bits((super::weapons::squared_3d(a, b) >> 32).min(i128::from(i64::MAX)) as i64)
}

/// Which derelicts a unit's own target picks leave alone ([`rules::derelict_picks`]).
#[derive(Clone, Copy)]
pub(crate) struct Derelicts<'a> {
    rows: &'a Subsystems,
    attrs: &'a crate::attrs::Attrs,
    ai: &'a [PlayerId],
    idle: &'a [PlayerId],
    searching: bool,
}

impl<'a> Derelicts<'a> {
    /// From the sim's fields, so a caller may hold other fields mutably.
    pub(crate) fn of(rows: &'a Subsystems, attrs: &'a crate::attrs::Attrs, ai: &'a [PlayerId], idle: &'a [PlayerId]) -> Self {
        Derelicts { rows, attrs, ai, idle, searching: false }
    }

    /// The same for a unit on search and destroy.
    pub(crate) fn searching(self) -> Self {
        Derelicts { searching: true, ..self }
    }

    /// Whether `picker` leaves `target` alone. The computer's side is the set-up's: only Armada I tells it from a
    /// human's here, and it has no team flag for a script to switch (`ai_team`).
    pub(crate) fn spares(&self, db: &ContentDb, picker: &Entity, target: EntityId) -> bool {
        if !self.rows.get(target).is_some_and(|r| r.derelict) {
            return false;
        }
        let rule = rules::derelict_picks(db.profile());
        let computer = self.ai.contains(&picker.owner) || self.idle.contains(&picker.owner);
        (if computer { rule.computers_leave } else { rule.humans_leave }) && !self.exempt(db, picker, &rule)
    }

    /// Whether the rule lets `picker` take a derelict whoever owns it: on search and destroy, or by its race.
    fn exempt(&self, db: &ContentDb, picker: &Entity, rule: &rules::DerelictPicks) -> bool {
        let race = self.attrs.race(picker.id).or_else(|| db.unit(picker.def).map(|d| d.race.as_str()));
        self.searching && rule.searching_takes
            || rule.race_takes.is_some_and(|takes| race.is_some_and(|race| race.trim().eq_ignore_ascii_case(takes)))
    }
}

/// Can `t` be picked automatically by craft `u`: [`visible_enemy`] whose class does not set `invalidAsTarget`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn candidate(
    db: &ContentDb,
    u: &Entity,
    t: &Entity,
    dip: crate::relations::Diplomacy<'_>,
    perception: &Table<PlayerId>,
    seen: Option<&[EntityId]>,
    switches: Option<&crate::switches::SwitchTable>,
    derelicts: Derelicts<'_>,
) -> bool {
    visible_enemy(db, u, t, dip, perception, seen, switches, derelicts) && !db.unit(t.def).is_some_and(|d| d.invalid_as_target)
}

/// Is `t`, for craft `u`, an enemy in its owner's own
/// view of the target's perceived owner (SIM-63), alive, not cloaked to it, targetable, and seen.
/// The class's `invalidAsTarget` is left to the caller.
#[allow(clippy::too_many_arguments)]
pub(super) fn visible_enemy(
    db: &ContentDb,
    u: &Entity,
    t: &Entity,
    dip: crate::relations::Diplomacy<'_>,
    perception: &Table<PlayerId>,
    seen: Option<&[EntityId]>,
    // `Some` for an automatic pick: units the mission disallowed as a target
    // for this seat (SIM-58 `AllowAsTarget`) are not candidates. `None` for
    // answering an attacker, which the engine does not filter.
    switches: Option<&crate::switches::SwitchTable>,
    derelicts: Derelicts<'_>,
) -> bool {
    owner_may_pick(db, u.owner, t, dip, perception, seen, switches) && unit_may_pick(db, u, t, dip, perception, derelicts)
}

/// The part of [`visible_enemy`] that depends on the picking unit's owner alone, so it holds for all units of `owner`
/// (`target_lists`).
pub(crate) fn owner_may_pick(
    db: &ContentDb,
    owner: PlayerId,
    t: &Entity,
    dip: crate::relations::Diplomacy<'_>,
    perception: &Table<PlayerId>,
    seen: Option<&[EntityId]>,
    switches: Option<&crate::switches::SwitchTable>,
) -> bool {
    // Every test is a pure read, so the order only sets the cost: the unit's own fields first,
    // then the perception and relation lookups.
    t.hull[1] > Fixed::ZERO
        && !t.flags.contains(UnitFlags::DYING)
        && dip.owners_may_be_enemies(owner, perception.get(t.id).copied().unwrap_or(t.owner))
        && !(seen.is_none() && t.flags.contains(UnitFlags::CLOAKED) && !dip.confirmed_ally(t.owner, owner))
        && seen.is_none_or(|ids| ids.binary_search(&t.id).is_ok())
        && !db.unit(t.def).is_some_and(|d| d.fleet_policy.ignored_target)
        && !switches.is_some_and(|s| s.blocked_for(t.id, owner))
}

/// The rest of [`visible_enemy`]: what depends on the picking unit itself.
pub(crate) fn unit_may_pick(
    db: &ContentDb,
    u: &Entity,
    t: &Entity,
    dip: crate::relations::Diplomacy<'_>,
    perception: &Table<PlayerId>,
    derelicts: Derelicts<'_>,
) -> bool {
    t.id != u.id
        && (dip.owners_decide_enemies() || dip.units_enemy(Side::of(u, u.owner), Side::of(t, perception.get(t.id).copied().unwrap_or(t.owner))))
        && !derelicts.spares(db, u, t.id)
}

impl Sim {
    /// The attacks on units that lost their crew since the last call ([`rules::a_lost_crew_ends_a_humans_attack`]).
    /// A human's let go of it ([`Self::lose_targets`]). One that goes on has lost the target it was ordered or picked
    /// for too: a craft's becomes an attack without a target, which goes for a living enemy in reach and else stays on
    /// the derelict ([`Self::keeps_derelict`]); a station, which has no scripted orders, does the same in
    /// [`Self::stations_leave_derelicts`]. Called after every order and at the end of the tick, so an order given on a unit
    /// that is a derelict already stands.
    pub(crate) fn end_attacks_on_lost_crews(&mut self) {
        let lost = self.subsystems.take_lost_crews();
        if lost.is_empty() {
            return;
        }
        let Some(db) = self.content.clone().filter(|db| rules::a_lost_crew_ends_a_humans_attack(db.profile())) else { return };
        let rule = rules::derelict_picks(db.profile());
        let derelicts = Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
        let (go_on, ended): (Vec<_>, Vec<_>) = lost.into_iter().flat_map(|target| self.weapons.attackers_of(target)).partition(|&id| {
            self.units.get(id).is_some_and(|unit| {
                let searches = matches!(self.scripted.job(id), Some(crate::orders::Job::SearchAndDestroy));
                let derelicts = if searches { derelicts.searching() } else { derelicts };
                self.a2_computer_seat(unit.owner) || derelicts.exempt(&db, unit, &rule)
            })
        });
        self.lose_targets(&ended);
        for id in go_on {
            if self.units.get(id).is_some_and(|unit| unit.kind == EntityKind::Craft) {
                self.scripted.attack_on_without_a_target(id);
            }
        }
    }

    /// The attacks of `ids` lost their target. Each ends, or goes on without one ([`Self::attack_goes_on`]).
    pub(crate) fn lose_targets(&mut self, ids: &[EntityId]) {
        self.end_attacks(ids);
        for &id in ids {
            if self.attack_goes_on(id) {
                self.scripted.attack_on_without_a_target(id);
            }
        }
    }

    /// Whether the attack of `id`, which has just lost its target, goes on without one
    /// ([`rules::an_attack_outlives_its_target`]); the next order step takes another enemy or ends it. Not one of a
    /// freighter or a missile, whose controllers have attacks of their own, nor of a craft with a queued course, which
    /// flies on (STA64's choice, not measured). A station needs none: it shoots from where it stands either way.
    pub(crate) fn attack_goes_on(&self, id: EntityId) -> bool {
        let Some(db) = self.content.as_deref().filter(|db| rules::an_attack_outlives_its_target(db.profile())) else { return false };
        self.units.get(id).filter(|u| u.kind == EntityKind::Craft).and_then(|u| db.unit(u.def)).is_some_and(|def| {
            !def.miner
                && crate::movement::approach::engages_alone(db, def)
                && !self.runs_missile_controller(db, id)
                && self.movement.course(id).is_none_or(|c| c.waypoints.is_empty())
        })
    }

    /// A computer's station that attacks a derelict goes over to the best living enemy in reach, else the nearest,
    /// and stays on the derelict while there is none: a station's attack runs the craft's routine in the Armada II
    /// family (read from the executable, static).
    pub(crate) fn stations_leave_derelicts(&mut self) {
        let Some(db) = self.content.clone() else { return };
        let on_derelicts: Vec<EntityId> = self.units.iter()
            .filter(|u| u.kind == EntityKind::Station && self.weapons.attack_of(u.id).is_some_and(|t| self.keeps_derelict(&db, u, t)))
            .map(|u| u.id)
            .collect();
        if on_derelicts.is_empty() {
            return;
        }
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations).with_unlike(&self.enemy_of_all);
        let derelicts = Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
        let visibility = crate::sensors::compute_memo(&mut self.nav.sight, &self.units, Some(&db), dip, &self.specials, &self.subsystems, self.clock, self.bounds).shared;
        let mut picks: Vec<(EntityId, EntityId)> = Vec::new();
        for id in on_derelicts {
            let Some(u) = self.units.get(id) else { continue };
            let Some(def) = db.unit(u.def) else { continue };
            // The exempt race takes derelicts like any other target.
            if !self.weapons.attack_of(id).is_some_and(|t| derelicts.spares(&db, u, t)) {
                continue;
            }
            let reach = scan_radius(def, crate::movement::approach::attack_range(&db, def).unwrap_or(Fixed::ZERO));
            let seen = visibility.iter().find(|(p, _)| *p == u.owner).map_or(&[][..], |(_, ids)| ids.as_slice());
            let living: Vec<&Entity> = self.units.iter()
                .filter(|t| candidate(&db, u, t, dip, &self.perception, Some(seen), Some(&self.switches), derelicts) && !self.marked_for(u, t) && !self.nebula_hides(&db, u, t))
                .collect();
            if let Some(t) = best(&db, u, reach, false, living.iter().copied()).or_else(|| nearest(&db, u, reach, living.iter().copied())) {
                picks.push((id, t.id));
            }
        }
        for (id, target) in picks {
            self.weapons.set_attack(id, target);
        }
    }

    /// Whether `u`, attacking without a target, stays on `t` for want of a living enemy although it leaves
    /// derelicts alone in its picks: a computer's unit in the Armada II family (read from the executable, static).
    pub(crate) fn keeps_derelict(&self, db: &ContentDb, u: &Entity, t: EntityId) -> bool {
        rules::a_lost_crew_ends_a_humans_attack(db.profile())
            && self.a2_computer_seat(u.owner)
            && self.subsystems.get(t).is_some_and(|row| row.derelict)
    }

    /// Whether a hiding nebula keeps `t` from `u`'s own picks ([`rules::every_pick_asks_the_nebula`]).
    pub(crate) fn nebula_hides(&self, db: &ContentDb, u: &Entity, t: &Entity) -> bool {
        rules::every_pick_asks_the_nebula(db.profile()) && self.weapons.screened(u.id, t.id)
    }

    /// Idle crafts take up the fight near them (see the module docs). Runs
    /// before the attack approach.
    pub(crate) fn assist_idle(&mut self) {
        let Some(db) = self.content.clone() else { return };
        let f = db.features();
        if !f.idle_assist || self.engagement.is_empty() {
            return;
        }
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations).with_unlike(&self.enemy_of_all);
        let derelicts = Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
        let visibility = crate::sensors::compute_memo(&mut self.nav.sight, &self.units, Some(&db), dip, &self.specials, &self.subsystems, self.clock, self.bounds).shared;
        let mut orders: Vec<(EntityId, OwnPick)> = Vec::new();
        let stock_gates = self.a2_gate_transit();
        for u in self.units.iter() {
            let Some(def) = db.unit(u.def) else { continue };
            let Some(range) = crate::movement::approach::attack_range(&db, def) else { continue };
            if !crate::movement::approach::engages_alone(&db, def) {
                continue;
            }
            // #2400: the assist belongs to the craft controller's idle routine (`controller`).
            let idle = crate::controller::idle_routine(&db, def).assists()
                && self.scripted.job(u.id).is_none()
                && !self.scripted.a1_special_pending(u.id)
                // One that waits in its place of a formation is with its fusion or bio pulse, which an attack would take it from.
                && !self.specials.a2.in_formation(u.id)
                // The hook fighter's idle routine looks for no fight of its own (`fleet_ops4`).
                && self.fighter_carrier(&db, u).is_none()
                && (!stock_gates || !self.wormhole_transit.in_transit(u.id))
                && u.target.is_none()
                && self.weapons.attack_of(u.id).is_none()
                && self.movement.course(u.id).is_none_or(|c| c.waypoints.is_empty())
                && !self.production.is_deploying(u.id)
                && !self.production.is_welding(u.id)
                && !self.production.is_turning(&db, &self.units, u.id)
                && !self.economy.is_mining(u.id)
                && !u.flags.contains(UnitFlags::WEAPONS_OFF)
                && !self.specials.fights_on_orders_only(&db, u.id)
                // Not even when it was hit itself (measured in Roots with scripted hits).
                && !u.flags.contains(UnitFlags::CLOAKED)
                && !u.flags.contains(UnitFlags::DYING);
            if !idle || (f.assist_high_autonomy_only && self.autonomy.levels(u.id)[0] < 2) {
                continue;
            }
            if !dip.fights_for_itself(u) {
                continue;
            }
            // LUA-32: green, and a special-forces craft, never assist (read from the executable, static).
            if self.assist_gate(u.id) || self.switches.get(u.id).special_forces {
                continue;
            }
            let near = |a: &Entity| {
                let (dx, dz) = (a.pos.x - u.pos.x, a.pos.z - u.pos.z);
                (dx * dx + dz * dz).sqrt() <= def.sensor
            };
            let seen = visibility.iter().find(|(p, _)| *p == u.owner).map(|(_, ids)| ids.as_slice());
            let ally = |a: &Entity| dip.is_seat(a.owner) && dip.units_view(Side::of(u, u.owner), Side::of(a, a.owner)).1;
            let mut pick = None;
            for a in self.units.iter() {
                if !(a.id == u.id || (ally(a) && a.hull[1] > Fixed::ZERO && near(a))) {
                    continue;
                }
                if let Some((_, by)) = self.engagement.hit.get(a.id)
                    && let Some(t) = self.units.get(*by).filter(|t| candidate(&db, u, t, dip, &self.perception, seen, None, derelicts) && !self.nebula_hides(&db, u, t) && !self.watchdog.given_up(u.id, t.id))
                {
                    pick = Some(OwnPick { enemy: t.id, named: true });
                    break;
                }
                if f.assist_on_ally_fire && self.engagement.fired.get(a.id).is_some() {
                    let reach = def.sensor.max(range);
                    // The idle craft's own pick passes over a target marked invalid for its team
                    // (`invalid_target`; the engine's valid-target test).
                    pick = best(&db, u, reach, false, self.units.iter().filter(|t| candidate(&db, u, t, dip, &self.perception, seen, Some(&self.switches), derelicts) && !self.marked_for(u, t) && !self.nebula_hides(&db, u, t) && !self.watchdog.given_up(u.id, t.id))).map(|t| OwnPick { enemy: t.id, named: false });
                    if pick.is_some() {
                        break;
                    }
                }
            }
            if let Some(pick) = pick {
                orders.push((u.id, pick));
            }
        }
        for (u, pick) in orders {
            self.attack_own_pick(u, pick);
        }
    }

    /// The idle unit `id` attacks the enemy of `pick`, which it picked itself. A craft's such attack is watched where an
    /// attack without a target is (`watchdog`): the engine gives an idle craft the same order.
    pub(crate) fn attack_own_pick(&mut self, id: EntityId, pick: OwnPick) {
        self.weapons.set_attack(id, pick.enemy);
        let watched = self.content.as_deref().is_some_and(|db| rules::an_attack_outlives_its_target(db.profile()));
        if watched && self.units.get(id).is_some_and(|u| u.kind == EntityKind::Craft) {
            self.watchdog.picked(id, pick);
        }
        // An order that names its enemy clears its side's mark on that one for a volley (`invalid_target`), and the
        // craft keeps to it, marked or not (read from the executable, static).
        if pick.named {
            self.clear_invalid_mark_on_order(&[id], pick.enemy);
        }
    }

    /// An idle craft whose own pick is marked invalid for its side goes over to another enemy; while there is none it
    /// stays on the marked one and holds its fire. The engine's idle craft attacks without a target, picks again on
    /// every update and passes marked enemies over (read from the executable, static). An ordered attack, and the
    /// answer to an attacker, name their enemy and stay on it.
    pub(crate) fn own_picks_leave_marked_enemies(&mut self) {
        if self.invalid_targets.is_empty() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let held: Vec<EntityId> = self.watchdog.free_picks()
            .filter(|&(id, enemy)| self.weapons.attack_of(id) == Some(enemy) && !self.assist_gate(id))
            .filter(|&(id, enemy)| self.units.get(id).zip(self.units.get(enemy)).is_some_and(|(u, t)| {
                // A hook fighter fights whom its carrier fights (`fleet_ops4`).
                self.marked_for(u, t) && self.fighter_carrier(&db, u).is_none()
            }))
            .map(|(id, _)| id)
            .collect();
        for (id, enemy) in self.idle_picks(&db, held) {
            self.attack_own_pick(id, OwnPick { enemy, named: false });
        }
    }

    /// Whether this game reads who hit whom.
    pub(crate) fn keeps_engagement(&self) -> bool {
        self.content.as_deref().is_some_and(|db| db.features().idle_assist) || self.a1_keeps_attackers()
    }

    /// After the weapons stepped: note this tick's hits and shots (for the assist,
    /// and under Armada I for its computer seats' answer to an attacker).
    pub(crate) fn record_engagement(&mut self, from: usize) {
        if self.keeps_engagement() {
            let tick = self.clock;
            let events = std::mem::take(&mut self.events);
            self.engagement.record(self.content.as_deref(), tick, &events[from..]);
            self.events = events;
        }
    }
}
