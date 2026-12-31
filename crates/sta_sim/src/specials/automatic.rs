//! Stock tactical special weapon selection. The executables arbitrate one cast
//! per computer team, using a five-second interval modified by difficulty: in a single-player
//! campaign mission every team's by the mission's level, else each computer team's by its own.
//! A team switch or `alwaysUseSpecialWeapons` allows a craft to bypass that
//! wait. Armada II also bypasses it for a human team. Evidence is static.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::{A2Target, AiDifficulty, CfgRules, ContentDb, Difficulty, Profile, UnitDef};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use crate::combat::targeting::{self, Derelicts};
use crate::command::{AlertState, SpecialWeaponPolicy, Target};
use crate::orders::Job;
use crate::relations::Diplomacy;
use crate::setup::GameSetup;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind, Fnv, NEUTRAL};
use crate::Sim;

use super::SpecialKind;

mod rules;
mod utility;
use utility::{Situation, UNBOUNDED_SCORE, distance, hull_ratio};

/// Stock Armada II: the station class whose idle update runs the computer's special-weapon
/// choice; an idle station of any other class does not (read from the executable, static). The
/// Fleet Operations hooks remove the class test.
const STOCK_IDLE_CASTING_STATION: &str = "sensor";

/// Fleet Operations 3.x, 4.0 and Roots: a special of these weapon classes that is switched on
/// does not count as a special in use, as the craft's cloak does in every Armada II game (read
/// from the hooks, static).
const HOOK_NOT_IN_USE_CLASSES: [&str; 4] = ["replaceweapon", "utilityweapon", "resourceweapon", "cloakingdevicecontrol"];

/// Whether a special of the Armada II family that is on stops the computer from choosing another for its craft
/// ([`Sim::special_in_use`]).
fn counts_as_in_use(db: &ContentDb, kind: SpecialKind, weapon: &sta_content::WeaponDef) -> bool {
    kind != SpecialKind::Cloak
        && (kind != SpecialKind::PointDefence || weapon.base.special == Some(true))
        && !(db.profile().has_fo_hook() && weapon.launcher_in(&HOOK_NOT_IN_USE_CLASSES))
}

const DEFAULT_INTERVAL: Fixed = Fixed::from_int(5);
const DEFAULT_READY: Tick = 5 * TICK_HZ as Tick;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Cast {
    caster: EntityId,
    slot: u8,
    weapon: ContentKey,
    target: Target,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Timing {
    Normal,
    Easy,
    Hard,
}

impl Timing {
    /// The entry a campaign mission on `level` takes for every team.
    fn of_campaign(level: Difficulty) -> Self {
        match level {
            Difficulty::Easy => Self::Easy,
            Difficulty::Normal => Self::Normal,
            Difficulty::Hard | Difficulty::Hardcore => Self::Hard,
        }
    }

    /// The entry a computer team of `level` takes; a team without one takes the normal entry.
    fn of_computer(level: Option<AiDifficulty>) -> Self {
        match level {
            Some(AiDifficulty::Easy) => Self::Easy,
            Some(AiDifficulty::Hard) => Self::Hard,
            Some(AiDifficulty::Medium) | None => Self::Normal,
        }
    }

    /// The wait of `seconds` with this entry's `*_SPECIAL_WEAPON_FIRE_MODIFIER`.
    fn ticks(self, seconds: Fixed, cfg: &CfgRules) -> Tick {
        let modifier = cfg.special_weapon_fire_modifier(match self {
            Self::Normal => Difficulty::Normal,
            Self::Easy => Difficulty::Easy,
            Self::Hard => Difficulty::Hard,
        });
        let scaled = crate::combat::difficulty::scaled(seconds, modifier);
        let bits = u128::from(scaled.to_bits().max(0) as u64);
        ((bits * u128::from(TICK_HZ)) >> 32) as Tick
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Team {
    interval: Fixed,
    timing: Timing,
    multiple: bool,
    ready_after: Tick,
    queued: Option<Cast>,
}

impl Default for Team {
    fn default() -> Self {
        Self { interval: DEFAULT_INTERVAL, timing: Timing::Normal, multiple: false, ready_after: DEFAULT_READY, queued: None }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Teams(BTreeMap<PlayerId, Team>);

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Record(Vec<(PlayerId, Team)>);

/// Armada I and the whole Armada II family: the Fleet Operations hooks and Roots leave the
/// computer's special-weapon choice as stock Armada II has it (read from the executables and the
/// hooks, static). Native has no such rule.
fn supported(db: &ContentDb) -> bool {
    db.profile().is_original_game()
}

fn valid_seat(seat: PlayerId) -> bool {
    seat.is_player() || seat == NEUTRAL
}

impl Teams {
    pub(crate) fn from_setup(setup: &GameSetup) -> Self {
        let mut teams = Self::default();
        if supported(&setup.content) {
            let cfg = &setup.content.rules().cfg;
            let campaign = setup.options.campaign_difficulty.filter(|_| !setup.networked());
            for player in &setup.players {
                let timing = campaign.map_or_else(|| {
                    let name = crate::ai_handicap::ai_name(&player.control);
                    Timing::of_computer(crate::ai_handicap::level_of(&setup.map.start_levels, player.id, name))
                }, Timing::of_campaign);
                teams.edit(player.id, |team| (team.timing, team.ready_after) = (timing, timing.ticks(DEFAULT_INTERVAL, cfg)));
            }
        }
        teams
    }

    fn get(&self, seat: PlayerId) -> Team {
        self.0.get(&seat).copied().unwrap_or_default()
    }

    fn edit(&mut self, seat: PlayerId, edit: impl FnOnce(&mut Team)) {
        let mut team = self.get(seat);
        edit(&mut team);
        if team == Team::default() {
            self.0.remove(&seat);
        } else {
            self.0.insert(seat, team);
        }
    }

    /// `id`'s special in slot `gone` has left: a queued cast of a later one moves along. One of the
    /// special itself finds another weapon there and is dropped.
    pub(super) fn vacate_slot(&mut self, id: EntityId, gone: u8) {
        for cast in self.0.values_mut().filter_map(|team| team.queued.as_mut()).filter(|cast| cast.caster == id) {
            cast.slot = super::a2::slot_without(cast.slot, gone).unwrap_or(cast.slot);
        }
    }

    pub(crate) fn forget(&mut self, id: EntityId) {
        self.0.retain(|_, team| {
            if team.queued.is_some_and(|cast| cast.caster == id) {
                team.queued = None;
            }
            *team != Team::default()
        });
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn to_record(&self) -> Record {
        let Teams(teams) = self;
        Record(teams.iter().map(|(&seat, &team)| (seat, team)).collect())
    }

    pub(crate) fn from_record(record: Record, db: Option<&ContentDb>) -> Option<Self> {
        let Record(rows) = record;
        if rows.is_empty() {
            return Some(Self::default());
        }
        let db = db.filter(|db| supported(db))?;
        if rows.windows(2).any(|pair| pair[0].0 >= pair[1].0)
            || rows.iter().any(|&(seat, team)| !valid_seat(seat) || team == Team::default()
                || team.queued.is_some_and(|cast| cast.caster == EntityId::NONE || db.weapon(cast.weapon).is_none()))
        {
            return None;
        }
        Some(Self(rows.into_iter().collect()))
    }

    pub(crate) fn hash_into(&self, hash: &mut Fnv) {
        if self.0.is_empty() {
            return;
        }
        hash.str("automatic-special-weapons-v1");
        hash.u64(self.0.len() as u64);
        for (&id, team) in &self.0 {
            hash.u64(u64::from(id.0));
            hash.fixed(team.interval);
            hash.u64(team.timing as u64);
            hash.u64(u64::from(team.multiple));
            hash.u64(team.ready_after);
            if let Some(cast) = team.queued {
                hash.u64(1);
                hash.u64(u64::from(cast.caster.0));
                hash.u64(u64::from(cast.slot));
                hash.u64(u64::from(cast.weapon.0));
                match cast.target {
                    Target::None => hash.u64(0),
                    Target::Entity(id) => {
                        hash.u64(1);
                        hash.u64(u64::from(id.0));
                    }
                    Target::Point(at) => {
                        hash.u64(2);
                        for axis in [at.x, at.y, at.z] {
                            hash.fixed(axis);
                        }
                    }
                }
            } else {
                hash.u64(0);
            }
        }
    }
}

impl Sim {
    pub(crate) fn edit_special_weapon_policy(&mut self, seat: PlayerId, policy: SpecialWeaponPolicy) -> bool {
        if !valid_seat(seat) || !self.content.as_deref().is_some_and(supported) {
            return false;
        }
        self.automatic_specials.edit(seat, |team| match policy {
            SpecialWeaponPolicy::Interval(interval) => team.interval = interval,
            SpecialWeaponPolicy::AllowMultiple(multiple) => team.multiple = multiple,
        });
        true
    }

    /// Whether the craft runs the engines' attack routine: an attack on a unit, at a point, or without a target.
    /// The enemy a craft on another task has taken does not make it one: that task's own routine goes on.
    fn runs_attack_routine(&self, id: EntityId) -> bool {
        match self.scripted.job(id) {
            None | Some(Job::TacticalAttack) => self.weapons.attack_of(id).is_some(),
            Some(Job::AttackAny | Job::AttackPoint { .. } | Job::TacticalAttackPoint { .. }) => true,
            Some(Job::SearchAndDestroy | Job::Guard { .. } | Job::Patrol { .. } | Job::Scout { .. } | Job::A1Scout(_)
                | Job::Warp | Job::StandDown) => false,
        }
    }

    /// Whether an attack of `id` on a unit or at a point is under way.
    fn attacks(&self, id: EntityId) -> bool {
        self.weapons.attack_of(id).is_some() || matches!(self.scripted.job(id), Some(Job::AttackPoint { .. }))
    }

    fn eligible_automatic_caster(&self, db: &ContentDb, unit: &Entity, def: &UnitDef) -> bool {
        // The Armada II family's computer player chooses specials under a cloak too, through the
        // craft's ability to fire, which lets only `cloakEnable` weapons through in every cloak
        // state ([`Sim::ready_automatic_a2`]); Armada I keeps every cloaked craft out.
        let cloak_gate = db.profile().is_armada2();
        let held = unit.flags.contains(UnitFlags::WEAPONS_OFF)
            && !(cloak_gate && self.specials.cloak_only_weapon_hold(db, unit.id, def, &self.subsystems));
        let cloaked = !cloak_gate && unit.flags.contains(UnitFlags::CLOAKED);
        // #2400: a hidden helper pod that names a controller runs it like a craft (`controller`).
        let runs = matches!(unit.kind, EntityKind::Craft | EntityKind::Station) || crate::controller::pod_runs_controller(db, def);
        if !runs || unit.hull[0] <= Fixed::ZERO
            || unit.is_unfinished() || unit.flags.contains(UnitFlags::DYING) || held || cloaked
            || self.specials.stasis(unit.id, self.clock) || self.wormhole_transit.is_stuffed(unit.id)
            || self.scripted.a1_special_pending(unit.id)
            || self.alerts.state(unit.id) == AlertState::Green
            // #2400: no automatic cast from a unit without a behaviour controller, or one whose
            // controller never fights (`controller`).
            || !crate::controller::fights_on_its_own(db, def)
        {
            return false;
        }
        let job = self.scripted.job(unit.id);
        if db.profile() == Profile::Sta1Classic {
            if matches!(job, Some(Job::AttackAny)) {
                return true;
            }
            return self.computer_seat(unit.owner) && !self.switches.get(unit.id).special_forces
                && !matches!(job, Some(Job::AttackPoint { .. } | Job::TacticalAttackPoint { .. } | Job::StandDown | Job::Scout { .. } | Job::A1Scout(_)));
        }
        if matches!(job, Some(Job::StandDown | Job::Scout { .. } | Job::A1Scout(_))) {
            return false;
        }
        // The starbase controller's idle routine goes straight to the choice for a computer player's station: it asks
        // neither the station's autonomy, with its half-energy test, nor whether it is special forces (read from the
        // executables and the hooks, static: stock Armada II, Fleet Operations 3 and 4, Roots). Which stations it lets
        // choose is [`Sim::idle_station_casts`]. A station with an attack under way runs the attack routine and its
        // tests below, and so does every station of a human player.
        if crate::controller::idle_routine(db, def) == crate::controller::IdleRoutine::Starbase
            && self.computer_seat(unit.owner) && !self.attacks(unit.id)
        {
            return true;
        }
        // The attack routine casts whether or not the craft is special forces; the move, follow,
        // guard, hunt and idle routines of a craft ask for one that is not (read from the executable, static).
        if self.switches.get(unit.id).special_forces && !self.runs_attack_routine(unit.id) {
            return false;
        }
        let max = self.specials.max_energy(unit.id, def);
        let energy = self.specials.energy_of(unit.id).unwrap_or(max);
        match self.autonomy.levels(unit.id)[1] {
            2 => true,
            1 => energy * Fixed::from_int(2) > max,
            _ => false,
        }
    }

    /// Armada II family: whether `unit` has a special switched on or running that stops the
    /// computer's special-weapon choice for it this update. Any special counts, a reflect weapon and
    /// a `special` point defence too, but not the craft's cloak (read from the executable, static); the Fleet Operations hooks and Roots also pass
    /// over [`HOOK_NOT_IN_USE_CLASSES`] (read from the hooks, static).
    pub(crate) fn special_in_use(&self, db: &ContentDb, unit: &Entity, def: &UnitDef) -> bool {
        self.specials.a1.reflector_of(unit.id).is_some() || self.point_defence_in_use(db, unit, def) || self.specials.a2.active_slots(self.clock).filter(|&(id, _)| id == unit.id).any(|(_, slot)| {
            super::with_assimilated(db, def, self.specials.assimilated(unit.id)).nth(usize::from(slot))
                .is_some_and(|(_, kind, weapon)| counts_as_in_use(db, kind, weapon))
        })
    }

    /// Whether `unit` has a point defence switched on that stops the computer's special-weapon choice for it: so the
    /// choice switches one on and never off again, only empty energy does (Armada I and the Armada II family: read
    /// from the executables, static).
    fn point_defence_in_use(&self, db: &ContentDb, unit: &Entity, def: &UnitDef) -> bool {
        super::specials_indexed(db, def)
            .any(|(mount, kind, weapon)| self.weapons.pd_is_on(unit.id, mount) && counts_as_in_use(db, kind, weapon))
    }

    /// Armada II family: whether `unit`, at high special weapon autonomy, is still too far from the end of its course to
    /// choose a special: a craft on a move or a guard chooses only within [`rules::CHOICE_NEAR_GOAL`] of it, one that
    /// stands or hunts always does, and its specials ask for their own reach (read from the executable, static, the
    /// same in every game of the family; measured in stock Armada II for moves and guards, in Roots for a craft that
    /// stands).
    fn far_from_goal(&self, unit: &Entity) -> bool {
        if matches!(self.scripted.job(unit.id), Some(Job::SearchAndDestroy | Job::AttackAny)) {
            return false;
        }
        self.end_of_way(unit).is_some_and(|goal| distance(unit.pos, goal) >= Fixed::from_int(rules::CHOICE_NEAR_GOAL))
    }

    /// The last point of the way `unit` is on: on a patrol the last point of its whole path, whichever leg it flies, as
    /// the original has it (read from the executable, static). A formation's follower aims at its slot by its leader
    /// all the way; in the original it has a path of its own, so here it takes its leader's end shifted by its slot.
    fn end_of_way(&self, unit: &Entity) -> Option<Vec3> {
        if let Some(Job::Patrol { points, .. }) = self.scripted.job(unit.id) {
            return points.last().copied();
        }
        let own = |unit: &Entity| self.movement.course(unit.id).and_then(|course| course.waypoints.last().copied());
        let led = || {
            let group = self.groups.of_entity(unit.id).filter(|group| group.leader != unit.id)?;
            let leader = self.units.get(group.leader)?;
            let (end, offset) = (own(leader).or(leader.target)?, group.offset_from_leader(unit.id)?);
            let slot = crate::group::rotate_offset(offset, leader.heading);
            Some(Vec3 { x: end.x + slot.x, y: end.y + slot.y, z: end.z + slot.z })
        };
        own(unit).or_else(led).or(unit.target)
    }

    /// Armada II family: whether a unit running the starbase controller's idle routine (a station
    /// by default; `controller::idle_routine`) with no attack under way runs the computer's
    /// special-weapon choice. Only a computer player's stations do, in every game; stock Armada II
    /// lets only [`STOCK_IDLE_CASTING_STATION`] through, the Fleet Operations hooks and Roots every
    /// station (read from the executable and the hooks, static).
    fn idle_station_casts(&self, db: &ContentDb, unit: &Entity, def: &UnitDef) -> bool {
        self.computer_seat(unit.owner)
            && (db.profile().has_fo_hook() || def.class.0 == STOCK_IDLE_CASTING_STATION)
    }

    /// A cease-fire holds the computer's special-weapon casts, unless the weapon sets
    /// `overrideCeaseFire` (Fleet Operations 3.x, 4.0 and Roots, read from the hooks, static).
    /// Only the hook games have a cease-fire in STA64 ([`Sim::fleet_cease_fire`]).
    fn cease_fire_holds(&self, weapon: &sta_content::WeaponDef) -> bool {
        self.fleet_cease_fire() && !weapon.fleet_policy.override_cease_fire
    }

    fn select_automatic_special(&self, db: &ContentDb, def: &UnitDef, combat: &Situation<'_>, dip: Diplomacy<'_>, rng: &mut crate::Rng) -> Option<(Fixed, Cast)> {
        let caster = combat.caster;
        // Armada I asks every special too (read from the executable, static); STA64 asks its point defence only.
        let in_use = if db.profile().is_armada2() { self.special_in_use(db, caster, def) } else { self.point_defence_in_use(db, caster, def) };
        if in_use {
            return None;
        }
        let mut best = None;
        let slots = super::with_assimilated(db, def, self.specials.assimilated(caster.id));
        for (slot, (_, kind, weapon)) in (0..=u8::MAX).zip(slots) {
            let choice = if self.cease_fire_holds(weapon) {
                None
            } else if kind == SpecialKind::PointDefence {
                self.ready_point_defence(db, caster, def, weapon, slot)
                    .then(|| self.point_defence_utility(db, combat, weapon, rng)).flatten()
                    .map(|score| (score, Target::None))
            } else if let Some(data) = weapon.a2_special {
                // Ready first: the original scores, and draws for, only a weapon it could fire.
                self.ready_automatic_a2(db, caster, def, weapon, slot)
                    .then(|| self.automatic_a2_utility(db, combat, weapon, data, dip, rng)).flatten()
            } else if let Some(data) = weapon.a1_special {
                self.automatic_a1_utility(db, combat, weapon, data)
                    .filter(|_| self.ready_automatic_a1(db, caster, def, weapon, data, slot))
            } else {
                None
            };
            if let Some((score, target)) = choice.filter(|(score, _)| *score > Fixed::ZERO)
                && best.as_ref().is_none_or(|(previous, _)| score > *previous)
            {
                best = Some((score, Cast { caster: caster.id, slot, weapon: weapon.key, target }));
            }
        }
        best
    }

    /// Whether the choice may switch the point defence `weapon` in `slot` on: a `special` one that its craft could use.
    fn ready_point_defence(&self, db: &ContentDb, caster: &Entity, def: &UnitDef, weapon: &sta_content::WeaponDef, slot: u8) -> bool {
        weapon.base.special == Some(true)
            && weapon.a1_special.map_or_else(
                || self.ready_automatic_a2(db, caster, def, weapon, slot),
                |data| self.ready_automatic_a1(db, caster, def, weapon, data, slot),
            )
    }

    fn consume_automatic(&mut self, db: &ContentDb, owner: PlayerId, cast: Cast) {
        let Some(unit) = self.units.get(cast.caster).filter(|unit| unit.owner == owner) else { return };
        let Some(def) = db.unit(unit.def) else { return };
        let mount = super::with_assimilated(db, def, self.specials.assimilated(cast.caster)).nth(usize::from(cast.slot));
        let Some((mount, kind, weapon)) = mount.filter(|(_, _, weapon)| weapon.key == cast.weapon) else { return };
        if kind == SpecialKind::PointDefence {
            // The order is a switch: one switched on since the choice stays on.
            if !self.weapons.pd_is_on(cast.caster, mount) && self.ready_point_defence(db, unit, def, weapon, cast.slot)
                && !self.cease_fire_holds(weapon)
            {
                self.weapons.order_special(
                    self.clock, db, &self.units, &mut self.specials, &mut self.rng, &mut self.events, owner, &[cast.caster], cast.slot,
                );
            }
            return;
        }
        let ready = if let Some(data) = weapon.a1_special {
            self.ready_automatic_a1(db, unit, def, weapon, data, cast.slot)
        } else {
            self.ready_automatic_a2(db, unit, def, weapon, cast.slot)
        };
        if ready && !self.cease_fire_holds(weapon) {
            // A point weapon aimed at a unit is cast at the unit's place, and its shot follows the unit.
            let (target, followed) = match cast.target {
                Target::Entity(id) if weapon.a2_special.is_some_and(|rule| rule.target == A2Target::Point) => {
                    let Some(at) = self.units.get(id).filter(|unit| unit.hull[0] > Fixed::ZERO).map(|unit| unit.pos) else { return };
                    (Target::Point(at), Some(id))
                }
                target => (target, None),
            };
            let before = self.specials.a2.shots_flying();
            // An automatic cast of the Armada II family fires at its point with no distance test.
            let reach = if db.profile().is_armada2() { super::a1::Reach::Any } else { super::a1::Reach::Range };
            let _ = self.order_a2_special(db, owner, cast.caster, cast.slot, target)
                .or_else(|| self.order_a1_special_within(db, owner, cast.caster, cast.slot, target, reach));
            if let Some(unit) = followed {
                self.specials.a2.follow_from(before, unit);
            }
        }
    }

    pub(crate) fn step_automatic_specials(&mut self, db: &ContentDb, hidden: &[EntityId], held: &[EntityId]) {
        if !supported(db) || self.players.is_empty() {
            return;
        }
        let commanded: std::collections::BTreeSet<_> = self.events.iter().filter_map(|event| match event {
            crate::SimEvent::Fired { shooter, weapon, .. } if db.weapon(*weapon).is_some_and(super::is_special) => Some(*shooter),
            _ => None,
        }).collect();
        let can_scan = |unit: &Entity, def: &UnitDef, sim: &Sim| {
            sim.eligible_automatic_caster(db, unit, def) && held.binary_search(&unit.id).is_err()
                && !commanded.contains(&unit.id)
        };
        let pending: Vec<_> = self.automatic_specials.0.iter()
            .filter_map(|(&owner, row)| row.queued.map(|cast| (owner, cast)))
            .collect();
        for (owner, cast) in pending {
            let ready = !self.automatic_specials.get(owner).multiple
                && self.units.get(cast.caster).filter(|unit| unit.owner == owner)
                    .and_then(|unit| db.unit(unit.def).map(|def| can_scan(unit, def, self))).unwrap_or(false);
            let clock = self.clock;
            self.automatic_specials.edit(owner, |row| {
                row.queued = None;
                if ready {
                    row.ready_after = clock.saturating_add(row.timing.ticks(row.interval, &db.rules().cfg));
                }
            });
            if ready {
                self.consume_automatic(db, owner, cast);
            }
        }
        let armada_two = db.profile().is_armada2();
        let immediate = |sim: &Sim, unit: &Entity, def: &UnitDef, team: Team| {
            team.multiple || def.stats.always_use_special_weapons == Some(true) || armada_two && !sim.computer_seat(unit.owner)
        };
        let casters: Vec<_> = self.units.iter().filter_map(|unit| {
            let def = db.unit(unit.def)?;
            let team = self.automatic_specials.get(unit.owner);
            if !valid_seat(unit.owner) || (self.clock <= team.ready_after && !immediate(self, unit, def, team))
                || !can_scan(unit, def, self)
            {
                return None;
            }
            let weapon = super::with_assimilated(db, def, self.specials.assimilated(unit.id))
                .any(|(_, kind, weapon)| kind == SpecialKind::PointDefence || weapon.a1_special.is_some() || weapon.a2_special.is_some());
            weapon.then_some((unit.id, immediate(self, unit, def, team)))
        }).collect();
        if casters.is_empty() {
            return;
        }
        // A craft made this tick has no weapon timers yet: its specials would look ready.
        for &(id, _) in &casters {
            self.make_first_waits(db, id);
        }
        let dip = Diplomacy::new(&self.players, &self.relations);
        let sight = crate::sensors::compute_memo(
            &mut self.nav.sight, &self.units, Some(db), dip, &self.specials, &self.subsystems, self.clock, self.bounds,
        ).shared;
        let mut scheduled = BTreeMap::<PlayerId, (Fixed, Cast)>::new();
        let mut bypassed = Vec::new();
        let mut rng = self.rng.clone();
        for (id, bypass) in casters {
            let Some(caster) = self.units.get(id) else { continue };
            let Some(def) = db.unit(caster.def) else { continue };
            // Armada II assesses the larger of its scan and regular weapon
            // ranges (static executable).
            let scan = if armada_two {
                def.sensor.max(crate::movement::approach::attack_range(db, def).unwrap_or(Fixed::ZERO))
            } else {
                Fixed::from_int(750)
            };
            let attacking = self.attacks(id);
            // The idle-station rule is the starbase controller's idle routine, whatever the class
            // label (#2400, `controller`).
            let starbase = crate::controller::idle_routine(db, def) == crate::controller::IdleRoutine::Starbase;
            if armada_two && starbase && !attacking && !self.idle_station_casts(db, caster, def) {
                continue;
            }
            let seen = sight.iter().find(|(owner, _)| *owner == caster.owner).map_or(&[][..], |(_, ids)| ids.as_slice());
            let nearby = self.units.iter().filter(|target| {
                target.id != id && target.hull[0] > Fixed::ZERO && matches!(target.kind, EntityKind::Craft | EntityKind::Station)
                    && !target.flags.contains(UnitFlags::DYING) && !target.is_unfinished()
                    && hidden.binary_search(&target.id).is_err() && !self.wormhole_transit.is_stuffed(target.id)
                    && (caster.pos.x - target.pos.x).abs() <= scan && (caster.pos.z - target.pos.z).abs() <= scan
            });
            let arms = Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
            // The Armada II family counts derelicts in the situation and leaves them out of the target choice
            // (`utility`; read from the executable, static).
            let arms = if armada_two { arms.searching() } else { arms };
            let enemies: Vec<_> = nearby.clone().filter(|target| {
                (armada_two || distance(caster.pos, target.pos) < scan)
                    && targeting::candidate(db, caster, target, dip, &self.perception, Some(seen), Some(&self.switches), arms)
            }).collect();
            if !armada_two && enemies.is_empty() {
                continue;
            }
            if armada_two && self.autonomy.levels(id)[1] == 2 && !attacking && self.far_from_goal(caster) {
                continue;
            }
            let allies = nearby.filter(|target| dip.view(caster.owner, target.owner) == crate::view::Relation::Ally
                && (armada_two || distance(caster.pos, target.pos) < scan)).collect();
            let situation = Situation { caster, enemies, allies, scan };
            let Some((mut score, cast)) = self.select_automatic_special(db, def, &situation, dip, &mut rng) else { continue };
            if bypass {
                bypassed.push((caster.owner, cast));
            } else {
                if armada_two {
                    if hull_ratio(caster) < Fixed::from_f64(0.2) {
                        score = score * Fixed::from_f64(1.5);
                    }
                    if attacking && self.scripted.job(id).is_none() && !matches!(cast.target, Target::Point(_)) {
                        score = score * Fixed::from_f64(1.2);
                    }
                    score = score.min(UNBOUNDED_SCORE);
                }
                if scheduled.get(&caster.owner).is_none_or(|(old_score, _)| score > *old_score) {
                    scheduled.insert(caster.owner, (score, cast));
                }
            }
        }
        self.rng = rng;
        for (owner, (_, cast)) in scheduled {
            self.automatic_specials.edit(owner, |row| row.queued = Some(cast));
        }
        for (owner, cast) in bypassed {
            self.consume_automatic(db, owner, cast);
        }
    }
}

#[cfg(test)]
mod tests;
