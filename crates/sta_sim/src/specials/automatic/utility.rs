//! Native combat utility for the stock special weapon classes.

use sta_content::{A1SpecialKind, A2Effect, A2Target, ContentDb, Profile, WeaponDef};
use sta_content::stock_special::{Aura, Beam, FieldKind, StockSpecial};
use sta_core::{Fixed, TICK_HZ, Vec3};

use crate::combat::weapons::sphere_gap;
use crate::command::{Subsystem, Target};
use crate::relations::Diplomacy;
use crate::specials::rules::untargeted_special_asks_reach;
use crate::specials::{a1, a2};
use crate::view::{Relation, UnitFlags};
use crate::world::{Entity, EntityKind};
use crate::Sim;

use super::rules::{
    POINT_DEFENCE_ALLIES, PointDefenceScore, enemy_special_asks_centre_reach, free_ordnance_defence_always_on, point_defence_score,
    scores_damage_specials,
};

pub(super) fn distance(a: Vec3, b: Vec3) -> Fixed {
    let squared = [(a.x, b.x), (a.y, b.y), (a.z, b.z)].into_iter()
        .map(|(a, b)| u128::from(a.to_bits().abs_diff(b.to_bits())).pow(2))
        .fold(0, u128::saturating_add);
    Fixed::from_bits(i64::try_from(squared.isqrt()).unwrap_or(i64::MAX))
}

pub(super) fn hull_ratio(unit: &Entity) -> Fixed {
    unit.hull[0] / unit.hull[1]
}

fn shield_ratio(unit: &Entity, armada_one: bool) -> Fixed {
    if armada_one { hull_ratio(unit) } else { unit.shields.now[0] / unit.shields.max }
}

fn shield_points(unit: &Entity, armada_one: bool) -> (Fixed, Fixed) {
    if armada_one { (unit.hull[0], unit.hull[1]) } else { (unit.shields.now[0], unit.shields.max) }
}

fn intrinsic_value(db: &ContentDb, unit: &Entity) -> Fixed {
    db.unit(unit.def).and_then(|def| def.stats.intrinsic_value).unwrap_or(Fixed::from_f64(0.5))
}

fn attack_power(db: &ContentDb, unit: &Entity) -> Fixed {
    db.unit(unit.def).and_then(|def| def.attack_power).unwrap_or(Fixed::from_f64(0.5))
}

fn summed_power(db: &ContentDb, units: &[&Entity]) -> Fixed {
    units.iter().fold(Fixed::ZERO, |sum, unit| sum + attack_power(db, unit))
}

/// The shield fraction, zero for a class without shields.
fn shield_fraction(unit: &Entity) -> Fixed {
    if unit.shields.max > Fixed::ZERO { shield_ratio(unit, false) } else { Fixed::ZERO }
}

/// Armada II family: whether the launcher's own class scores `effect`. Every other launcher first asks for its
/// `range` ([`untargeted_special_asks_reach`], [`enemy_special_asks_centre_reach`]); these do not (read from the
/// executable, static).
fn scores_by_its_launcher(effect: A2Effect) -> bool {
    matches!(effect, A2Effect::Regeneration(_) | A2Effect::SelfDestruct(_)
        | A2Effect::Stock(StockSpecial::QuantumSingularity { .. } | StockSpecial::Aura { .. } | StockSpecial::Drones { .. }
            | StockSpecial::ShareTechnology))
}

/// The growing-field cannon's location score: it needs at least this many assessed enemies (read from the
/// executable, static).
const GROWING_FIELD_MIN_ENEMIES: usize = 3;

/// The growing-field cannon's score per point of the assessed enemies' summed `attackPower`: 0.1 in stock
/// Armada II, Fleet Operations 3.x and 4.0 (read from the executables, static), 0.2 in Roots (read from the
/// Roots executable, static).
fn growing_field_power_weight(profile: Profile) -> Fixed {
    if profile == Profile::Fo4 { Fixed::from_f64(0.2) } else { Fixed::from_f64(0.1) }
}

/// The hologram emitter needs at least this many assessed enemies (read from the executables, static; every
/// Armada II family game).
const HOLOGRAM_MIN_ENEMIES: usize = 3;
/// The hologram emitter's score per point of the assessed enemies' summed `attackPower` (read from the executables,
/// static; every Armada II family game, Roots too).
const HOLOGRAM_POWER_WEIGHT: f64 = 0.1;

/// The micro drain's score reaches its cap of 1 at this many assessed enemies (read from the executables, static;
/// every Armada II family game).
const MICRO_DRAIN_FULL_ENEMIES: i32 = 4;

/// The repulsion wave's score per unit of the assessed enemies' to the allies' summed shields (read from
/// the executable, static; every Armada II family game).
const REPULSION_WAVE_SHIELD_WEIGHT: f64 = 0.5;

/// The nebula flux's score when an enemy within its launcher's reach sits in a nebula (read from the
/// executable, static; every Armada II family game).
const NEBULA_FLUX_SCORE: Fixed = Fixed::ONE;

/// The temporal weapon's location score needs the assessed enemies' summed `attackPower` above this (read
/// from the executable, static; every Armada II family game).
const TEMPORAL_MIN_ENEMY_POWER: f64 = 1.5;
/// The temporal weapon scores [`TEMPORAL_DESPERATE_SCORE`] when the caster's hull or crew fraction is
/// below this (read from the executable, static; every Armada II family game).
const TEMPORAL_DESPERATE_FRACTION: f64 = 0.25;
/// See [`TEMPORAL_DESPERATE_FRACTION`].
const TEMPORAL_DESPERATE_SCORE: f64 = 3.0;
/// The temporal weapon's second branch needs a threat peak of at least this (read from the executables,
/// static; every Armada II family game).
const MIN_THREAT_PEAK: i32 = 1500;
/// The second branch scores the threat peak times 0.0005, here as a division (read from the executables,
/// static; every Armada II family game).
const THREAT_PEAK_DIVISOR: i32 = 2000;

/// The ion storm's score at a craft needs at least this many assessed enemies (read from the executable, static;
/// every Armada II family game).
const ION_STORM_MIN_ENEMIES: usize = 3;

/// The shield-sharing technology weapon's score at any target it can use (read from the executable, static; every
/// Armada II family game).
const SHARE_TECHNOLOGY_SCORE: f64 = 0.5;

/// Below this shield fraction a craft lets its drones go whatever the target (read from the executable, static;
/// every Armada II family game).
const DRONES_WEAK_SHIELDS: f64 = 0.25;

/// A ranged object affector is switched on only with at least this share of the special energy (read from the
/// executable, static; every Armada II family game).
const AFFECTOR_MIN_ENERGY: f64 = 0.3;
/// The cloak enhancer's score per cloaked allied craft in its range that no enhancer reaches yet, at most 1 (read from
/// the executable, static; every Armada II family game).
const CLOAK_ENHANCER_PER_CRAFT: f64 = 0.3;
/// The sensor scrambler has no score with the nearest enemy farther away than this (read from the executable, static;
/// every Armada II family game).
const SCRAMBLER_NEAREST_ENEMY: i32 = 850;

/// A craft blows itself up only below this hull fraction and this crew fraction (read from the executable, static;
/// every Armada II family game).
const SELF_DESTRUCT_HULL: f64 = 0.05;
/// See [`SELF_DESTRUCT_HULL`].
const SELF_DESTRUCT_CREW: f64 = 0.1;

/// Stands in for the float infinity of a score divided by zero (the original's x87 gives `+inf`, which
/// beats every other score); finite so that the team multipliers cannot overflow it. A multiplied score is capped
/// here again, so two unbounded ones stay equal, as two infinities do.
pub(super) const UNBOUNDED_SCORE: Fixed = Fixed::from_int(1 << 24);

/// `a / b` for a score: [`UNBOUNDED_SCORE`] when `b` is zero and `a` is not, `None` for `0 / 0` (a NaN in
/// the original, which never compares higher), otherwise the quotient capped at [`UNBOUNDED_SCORE`].
fn score_ratio(a: Fixed, b: Fixed) -> Option<Fixed> {
    if b <= Fixed::ZERO {
        return (a > Fixed::ZERO).then_some(UNBOUNDED_SCORE);
    }
    let q = (i128::from(a.to_bits()) << 32) / i128::from(b.to_bits());
    Some(Fixed::from_bits(q.clamp(0, i128::from(UNBOUNDED_SCORE.to_bits())) as i64))
}

/// The holding beam's gate on the caster's special energy, as a fraction of its maximum (read from the
/// executable and the Fleet Operations 4.0 and Roots hook, static).
const HOLDING_BEAM_MIN_ENERGY: f64 = 0.2;
/// Stock Armada II and Fleet Operations 3.x: the holding beam scores `shields x (this - target crew
/// fraction) x intrinsicValue` (read from the executable, static).
const HOLDING_BEAM_CREW_OFFSET: f64 = 1.1;
/// Fleet Operations 4.0 and Roots: the hook's holding beam gives up on a target at or below this hull
/// fraction (read from the hook, static).
const HOLDING_BEAM_MIN_HULL: f64 = 0.01;
/// Fleet Operations 4.0 and Roots: the boarding rate (`boardingSize` per `boardingInterval` second) is
/// scaled by this before it is divided by the target's crew (read from the hook, static).
const HOLDING_BEAM_BOARDING_SCALE: i32 = 20;
/// Fleet Operations 4.0: a caster no computer player controls scores a boarding holding beam at this
/// (read from the hook, static). Roots scores it 0 there.
const HOLDING_BEAM_HUMAN_SCORE: f64 = 0.75;

/// The craft's crew as `[now, max]`, `None` for a crewless class.
fn crew(unit: &Entity) -> Option<[Fixed; 2]> {
    unit.crew.filter(|crew| crew[1] > Fixed::ZERO)
}

/// The crew fraction the stock holding beam reads: 1 for a crewless class, otherwise capped at 1.
fn crew_fraction(unit: &Entity) -> Fixed {
    crew(unit).map_or(Fixed::ONE, |[now, max]| (now / max).min(Fixed::ONE))
}
/// Armada II family: the score of the effects that weigh the assessed situation rather than one unit
/// (read from the executable, static), `None` for every other effect or where the score is zero.
/// - The growing-field cannon: at least [`GROWING_FIELD_MIN_ENEMIES`] enemies, then their summed
///   `attackPower` times [`growing_field_power_weight`], plus a random part ([`growing_field_draw`]).
/// - The repulsion wave: none while the allies outnumber the enemies, otherwise the enemies' summed
///   shield points over the allies' times [`REPULSION_WAVE_SHIELD_WEIGHT`] (no allied shields: the
///   highest score).
/// - The hologram emitter: at least [`HOLOGRAM_MIN_ENEMIES`] enemies, then their summed `attackPower` times
///   [`HOLOGRAM_POWER_WEIGHT`], plus a random part ([`hologram_draw`]).
/// - The micro drain: [`micro_drain_score`].
///
/// The transient rift scores zero in every game, so the computer never opens one (read from the executables, static).
fn area_score(db: &ContentDb, combat: &Situation<'_>, effect: A2Effect, rng: &mut crate::Rng) -> Option<Fixed> {
    let shields = |units: &[&Entity]| units.iter().fold(Fixed::ZERO, |sum, unit| sum + shield_points(unit, false).0);
    let power = || combat.enemies.iter().fold(Fixed::ZERO, |sum, unit| sum + attack_power(db, unit));
    let score = match effect {
        A2Effect::Stock(StockSpecial::HoloEmitter) => {
            if combat.enemies.len() < HOLOGRAM_MIN_ENEMIES {
                return None;
            }
            power() * Fixed::from_f64(HOLOGRAM_POWER_WEIGHT) + hologram_draw(rng)
        }
        A2Effect::MicroDrain { .. } => micro_drain_score(combat),
        A2Effect::Stock(StockSpecial::Field { kind: FieldKind::Ultritium, .. }) => {
            if combat.enemies.len() < GROWING_FIELD_MIN_ENEMIES {
                return None;
            }
            power() * growing_field_power_weight(db.profile()) + growing_field_draw(rng)
        }
        A2Effect::Stock(StockSpecial::Repulsion { cone_cos: Some(_), .. }) => {
            if combat.allies.len() > combat.enemies.len() {
                return None;
            }
            score_ratio(shields(&combat.enemies), shields(&combat.allies))? * Fixed::from_f64(REPULSION_WAVE_SHIELD_WEIGHT)
        }
        _ => return None,
    };
    (score > Fixed::ZERO).then_some(score)
}

/// The random part of the growing-field cannon's score: from zero to a quarter inclusive, in 100,000
/// equal steps, drawn anew each time a weapon ready to fire is scored, once per unit candidate where it
/// has any (read from the executables, static; every Armada II family game).
pub(super) fn growing_field_draw(rng: &mut crate::Rng) -> Fixed {
    score_draw(rng, 4)
}

/// The random part of the hologram emitter's score: from zero to a half inclusive, drawn as [`growing_field_draw`]
/// is.
pub(super) fn hologram_draw(rng: &mut crate::Rng) -> Fixed {
    score_draw(rng, 2)
}

/// A draw from zero to `1 / part` inclusive, in 100,000 equal steps.
fn score_draw(rng: &mut crate::Rng, part: i32) -> Fixed {
    const STEPS: u64 = 100_000;
    Fixed::from_int((rng.next_u64() % (STEPS + 1)) as i32) / Fixed::from_int(part * STEPS as i32)
}

/// The micro drain's score: the assessed enemies over [`MICRO_DRAIN_FULL_ENEMIES`], at most 1.
fn micro_drain_score(combat: &Situation<'_>) -> Fixed {
    (Fixed::from_int(combat.enemies.len() as i32) / Fixed::from_int(MICRO_DRAIN_FULL_ENEMIES)).min(Fixed::ONE)
}

/// The score of a special that only does damage: its base damage per point of special energy a shot costs,
/// whatever its target. A shot that costs nothing beats every other special ([`score_ratio`]); one without
/// damage, or one that gives energy, has no score.
fn damage_per_energy(weapon: &WeaponDef) -> Option<Fixed> {
    // Fleet Operations populates status_match for every parsed launcher, including its
    // inherited button place. A nonpositive place denotes a placeholder (#2674).
    let placement = &weapon.status_match;
    if !placement.weapon_type.is_empty() && placement.button_slot <= 0 {
        return None;
    }
    if weapon.energy_cost < Fixed::ZERO {
        return None;
    }
    score_ratio(weapon.damage, weapon.energy_cost).filter(|score| *score > Fixed::ZERO)
}

/// The mean position of `units` (not empty).
fn enemy_centre(units: &[&Entity]) -> Vec3 {
    let n = Fixed::from_int(units.len() as i32);
    let sum = units.iter().fold((Fixed::ZERO, Fixed::ZERO, Fixed::ZERO), |(x, y, z), unit| {
        (x + unit.pos.x, y + unit.pos.y, z + unit.pos.z)
    });
    Vec3 { x: sum.0 / n, y: sum.1 / n, z: sum.2 / n }
}

/// Armada II family: a location special needs an assessed enemy, and one in reach ([`nearest_in_reach`]).
fn location_in_reach(db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, closest: Option<&Entity>) -> bool {
    !combat.enemies.is_empty() && nearest_in_reach(db, combat, weapon, closest)
}

/// Armada II family: a special scored without a unit target first asks that the nearest assessed enemy, surface to
/// surface, is within the weapon's `range`, unless the weapon targets allied craft (read from the executable, static).
fn nearest_in_reach(db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, closest: Option<&Entity>) -> bool {
    if weapon.base.targets.allied_craft == Some(true) {
        return true;
    }
    closest.is_some_and(|enemy| sphere_gap(db, combat.caster, enemy) <= weapon.range)
}

pub(super) struct Situation<'a> {
    pub(super) caster: &'a Entity,
    pub(super) enemies: Vec<&'a Entity>,
    pub(super) allies: Vec<&'a Entity>,
    pub(super) scan: Fixed,
}

impl<'a> Situation<'a> {
    fn enemies_in(&self, range: Fixed) -> impl Iterator<Item = &Entity> {
        self.enemies.iter().copied().filter(move |target| distance(self.caster.pos, target.pos) <= range)
    }

    fn ally_support(&self, range: Fixed) -> impl Iterator<Item = &Entity> {
        std::iter::once(self.caster).chain(self.allies.iter().copied())
            .filter(move |target| distance(self.caster.pos, target.pos) <= range)
    }

    /// The threatening, the shielded and the nearest enemy, in that order, among the enemies `keep`
    /// lets through. [`Sim::enemy_picks`] leaves out derelicts as well.
    pub(super) fn enemy_candidates_where(&self, db: &ContentDb, keep: impl Fn(&Entity) -> bool) -> [Option<&'a Entity>; 3] {
        use std::cmp::Reverse;
        let armada_one = db.profile() == Profile::Sta1Classic;
        let enemies = self.enemies.iter().copied()
            .filter(|enemy| armada_one || distance(self.caster.pos, enemy.pos) <= self.scan)
            .filter(|enemy| keep(enemy));
        // The Armada II family takes the engine's threat score of an enemy, which the Fleet Operations
        // hooks and Roots change (`combat::targeting::score`; read from the executable and the hooks,
        // static).
        let threat = enemies.clone().max_by_key(|enemy| {
            let value = if armada_one {
                intrinsic_value(db, enemy) / shield_points(enemy, true).0.max(Fixed::ONE)
            } else {
                crate::combat::targeting::score(db, enemy)
            };
            (value, Reverse(enemy.id))
        });
        let shielded = enemies.clone().max_by_key(|enemy| (shield_points(enemy, armada_one).0, Reverse(enemy.id)));
        let closest = enemies.min_by_key(|enemy| (sphere_gap(db, self.caster, enemy), enemy.id));
        [threat, shielded, closest]
    }

    /// The ally with the lowest shield fraction, then the one with the most shield points. Roots takes
    /// the first only among the allies that are not cloaked and have shields (read from the Roots
    /// executable, static).
    fn ally_candidates(&self, profile: Profile) -> [Option<&'a Entity>; 2] {
        let armada_one = profile == Profile::Sta1Classic;
        let weakest = self.allies.iter().copied()
            .filter(|ally| profile != Profile::Fo4
                || !ally.flags.contains(UnitFlags::CLOAKED) && ally.shields.max > Fixed::ZERO)
            .min_by_key(|ally| (shield_ratio(ally, armada_one), ally.id));
        let strongest = self.allies.iter().copied().max_by_key(|ally| {
            (shield_points(ally, armada_one).0, std::cmp::Reverse(ally.id))
        });
        [weakest, strongest]
    }
}

impl Sim {
    pub(super) fn recently_attacked_for_special(&self, unit: &Entity) -> bool {
        self.alerts.since_hit(unit.id, self.clock).is_some_and(|ticks| ticks < u64::from(TICK_HZ))
    }

    /// The score of switching the point defence `weapon` of the caster on ([`point_defence_score`]).
    ///
    /// The Fleet Operations hooks' ordnance defence has a score of its own, which asks for a target (read from the
    /// hooks, static). Such a weapon needs none, so the computer does not switch it on, but for one that costs nothing
    /// in Roots ([`free_ordnance_defence_always_on`]); one that needs a target is not modelled.
    pub(super) fn point_defence_utility(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, rng: &mut crate::Rng) -> Option<Fixed> {
        if weapon.ordnance_defence {
            return (weapon.energy_cost == Fixed::ZERO && free_ordnance_defence_always_on(db.profile())).then_some(Fixed::ONE);
        }
        if combat.allies.len() < POINT_DEFENCE_ALLIES {
            return None;
        }
        let hit = self.recently_attacked_for_special(combat.caster);
        match point_defence_score(db.profile()) {
            PointDefenceScore::NotChosen => None,
            PointDefenceScore::HitOrEnemyPower if hit => Some(Fixed::from_f64(0.75)),
            PointDefenceScore::HitOrEnemyPower => {
                Some(combat.enemies.iter().fold(Fixed::ZERO, |sum, enemy| sum + attack_power(db, enemy)) / Fixed::from_int(2))
            }
            PointDefenceScore::DrawnAfterHit => hit.then(|| Fixed::from_f64(0.5) + score_draw(rng, 2)),
        }
    }

    /// The threatening, the shielded and the nearest enemy among those `keep` lets through. In the Armada II
    /// family no slot holds a derelict, unless the caster is on search and destroy or of the exempt race.
    fn enemy_picks<'a>(&self, db: &ContentDb, combat: &Situation<'a>, keep: impl Fn(&Entity) -> bool) -> [Option<&'a Entity>; 3] {
        let caster = combat.caster;
        let derelicts = crate::combat::targeting::Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
        let derelicts = if matches!(self.scripted.job(caster.id), Some(crate::orders::Job::SearchAndDestroy)) { derelicts.searching() } else { derelicts };
        let asked = crate::combat::rules::derelict_picks(db.profile()).specials_leave;
        combat.enemy_candidates_where(db, |enemy| keep(enemy) && !(asked && derelicts.spares(db, caster, enemy.id)))
    }

    /// [`Self::enemy_picks`] among the enemies not marked invalid for the caster's team, where the original measures
    /// the nearest enemy's distance (read from the executable, static).
    fn unmarked_picks<'a>(&self, db: &ContentDb, combat: &Situation<'a>) -> [Option<&'a Entity>; 3] {
        self.enemy_picks(db, combat, |enemy| !self.invalid_targets.marked(enemy.id, combat.caster.owner))
    }

    /// Whether the automatic choice may score `weapon`, which needs no target ([`untargeted_special_asks_reach`]).
    fn untargeted_in_reach(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef) -> bool {
        !untargeted_special_asks_reach(db.profile())
            || matches!(weapon.a2_special.map(|rule| rule.effect), Some(effect) if scores_by_its_launcher(effect))
            || nearest_in_reach(db, combat, weapon, self.unmarked_picks(db, combat)[2])
    }

    fn special_energy(&self, db: &ContentDb, unit: &Entity) -> (Fixed, Fixed) {
        let max = db.unit(unit.def).map_or(Fixed::ZERO, |def| self.specials.max_energy(unit.id, def));
        (self.specials.energy_of(unit.id).unwrap_or(max), max)
    }

    pub(super) fn automatic_a1_utility(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, data: sta_content::A1SpecialDef) -> Option<(Fixed, Target)> {
        use A1SpecialKind::*;
        let armada_one = db.profile() == Profile::Sta1Classic;
        let enemy_count = || Fixed::from_int(combat.enemies_in(weapon.range).count() as i32);
        match data.kind {
            Mines if !self.untargeted_in_reach(db, combat, weapon) => None,
            Mines if armada_one => Some((Fixed::ONE / Fixed::from_int(2), Target::None)),
            Mines if combat.allies.len() < combat.enemies.len() => Some((Fixed::ONE, Target::None)),
            Mines => Some(((enemy_count() / Fixed::from_int(4)).min(Fixed::ONE), Target::None)),
            ChainPulsar => {
                let count = combat.enemies_in(weapon.range).count();
                let n = Fixed::from_int(count as i32);
                (count >= 3).then_some(((weapon.damage + (n + Fixed::ONE) * data.bonus_damage / Fixed::from_int(2)) * n, Target::None))
            }
            EngineOverload if enemy_count() >= Fixed::from_int(2) => Some((enemy_count(), Target::None)),
            ShieldDisruptor => {
                let n = enemy_count();
                let shields = combat.enemies_in(weapon.range).fold(Fixed::ZERO, |total, target| total + shield_points(target, armada_one).0);
                (n >= Fixed::from_int(2) || shields >= Fixed::from_int(3000)).then_some((shields / Fixed::from_int(8000), Target::None))
            }
            EngineeringTeam => {
                combat.ally_support(weapon.range).filter(|target| {
                    a1::target_allowed(weapon, data.kind, target.kind == EntityKind::Craft, Relation::Ally)
                        && crate::combat::hit_roll::valid_target(db, weapon, target)
                        && target.hull[0] >= Fixed::from_int(100) && shield_ratio(target, armada_one) < data.shields_returned
                }).map(|target| (data.shields_returned - shield_ratio(target, armada_one), Target::Entity(target.id))).max_by_key(|(score, target)| {
                    let Target::Entity(id) = target else { unreachable!() };
                    (*score, std::cmp::Reverse(*id))
                })
            }
            // Armada II family: a temporal weapon with `AItargetLocation` has its own location score;
            // without the key the computer does not cast it (`temporal_location_utility`).
            Stasis if db.profile().is_armada2() && weapon.base.targets.ai_location == Some(true) => {
                self.temporal_location_utility(db, combat, weapon)
            }
            Reflector if self.recently_attacked_for_special(combat.caster) => {
                let (energy, max) = self.special_energy(db, combat.caster);
                (energy / max >= Fixed::from_f64(0.3)).then_some((Fixed::ONE, Target::None))
            }
            _ => None,
        }
    }

    pub(super) fn automatic_a2_utility(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, rule: sta_content::A2SpecialDef, dip: Diplomacy<'_>, rng: &mut crate::Rng) -> Option<(Fixed, Target)> {
        let armada_one = db.profile() == Profile::Sta1Classic;
        let armada_two = db.profile().is_armada2();
        let caster = combat.caster;
        let (energy, _) = self.special_energy(db, caster);
        if rule.target == A2Target::Immediate {
            if !self.untargeted_in_reach(db, combat, weapon) {
                return None;
            }
            return self.immediate_utility(db, combat, weapon, rule.effect, energy, rng).map(|score| (score, Target::None));
        }
        // Armada II family: a weapon that needs a target and sets `AItargetLocation` is scored only
        // without a unit target and fired at the position its effect's score gives; its unit picks are
        // never tried (read from the executable, static; no hook or Roots change). A unit-target weapon
        // (`targetLocation` clear) with the key is therefore never cast: the original scores it without
        // a unit and its shot at a position creates nothing, or it reads the missing unit.
        if armada_two && weapon.base.targets.ai_location == Some(true) {
            return match rule.target {
                A2Target::Point => self.location_utility(db, combat, weapon, rule.effect, rng),
                _ => None,
            };
        }
        if !matches!(rule.target, A2Target::Entity | A2Target::Point) || !armada_two && rule.target == A2Target::Point {
            return None;
        }
        // The Armada II family picks allies for a weapon with `targetAlliedCraft`, otherwise enemies
        // when `targetEnemyCraft` is not cleared, whatever the effect (read from the executable,
        // static). Armada I goes by the effect.
        let ally = if armada_one {
            matches!(rule.effect, A2Effect::ShieldProjector(_) | A2Effect::Remodulate)
        } else {
            weapon.base.targets.allied_craft == Some(true)
        };
        let choices = if ally {
            let [weakest, strongest] = combat.ally_candidates(db.profile());
            [weakest, strongest, None]
        } else if armada_one || weapon.base.targets.enemy_craft != Some(false) {
            // Armada II family: the enemy picks pass over a target marked invalid for the caster's
            // team; a weapon with `ignoreValidAsTarget` picks among all enemies (read from the
            // executable, static; `combat::invalid_target`).
            let ignores = weapon.base.ignore_valid_as_target == Some(true);
            self.enemy_picks(db, combat, |enemy| ignores || !self.invalid_targets.marked(enemy.id, caster.owner))
        } else {
            return None;
        };
        // The Armada II family keeps the first candidate on equal scores (threatening, shielded,
        // nearest enemy; weakest, strongest ally): a later one must score strictly higher (read from
        // the executable, static). Armada I (not measured) keeps STA64's lowest id.
        let mut best: Option<(Fixed, &Entity)> = None;
        for target in choices.into_iter().flatten()
            .filter(|target| ally || scores_by_its_launcher(rule.effect) || !enemy_special_asks_centre_reach(db.profile())
                || distance(caster.pos, target.pos) <= weapon.range)
            .filter(|target| a2::target_in_reach(db, weapon, rule, caster, target, dip, weapon.range)
                && crate::combat::hit_roll::valid_target(db, weapon, target))
        {
            if let Some(score) = self.unit_utility(db, combat, weapon, rule, target, rng)
                && best.is_none_or(|(previous, kept)| score > previous
                    || armada_one && score == previous && target.id < kept.id)
            {
                best = Some((score, target));
            }
        }
        // Armada II family: a point weapon without `AItargetLocation` is cast at the picked unit too, and its shot
        // follows the unit (read from the executable, static; `Sim::consume_automatic`).
        best.map(|(score, target)| (score, Target::Entity(target.id)))
    }

    /// The score of casting `weapon` at the unit `target`, `None` where its effect has no such score.
    fn unit_utility(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, rule: sta_content::A2SpecialDef, target: &Entity, rng: &mut crate::Rng) -> Option<Fixed> {
        let armada_one = db.profile() == Profile::Sta1Classic;
        let caster = combat.caster;
        let (energy, max_energy) = self.special_energy(db, caster);
        let score = match rule.effect {
            A2Effect::Polaron => {
                let value = if armada_one { intrinsic_value(db, target) } else { attack_power(db, target) };
                let score = value / Fixed::from_int(2)
                    + shield_ratio(target, armada_one) / Fixed::from_int(4);
                let near_well = self.subsystem_state(target.id, Subsystem::Engines).is_some_and(|(on, _)| on)
                    && self.units.iter().any(|unit| unit.kind == EntityKind::Prop
                        && db.unit(unit.def).is_some_and(|def| def.class.0 == "blackhole_obj")
                        && distance(target.pos, unit.pos) <= Fixed::from_int(400));
                if near_well { score * Fixed::from_int(2) } else { score }
            }
            A2Effect::Plasma | A2Effect::PlasmaOverload { .. } => shield_ratio(target, armada_one).max(hull_ratio(target)),
            A2Effect::AutoAssimilator { .. } if !armada_one
                && target.crew.is_some_and(|crew| crew[1] >= Fixed::ONE)
                && !db.unit(target.def).is_some_and(|def| def.stats.is_hero == Some(true))
                && self.is_derelict(target.id) != Some(true) => Fixed::from_f64(0.5),
            // Every Armada II family game: the target's `intrinsicValue` when its shields are at half
            // or below and it was hit within the last second (read from the executables, static).
            A2Effect::Remodulate if !armada_one && shield_ratio(target, false) <= Fixed::from_f64(0.5)
                && self.recently_attacked_for_special(target) => intrinsic_value(db, target),
            // Every Armada II family game: the target's `intrinsicValue` when it carries a weapon the
            // caster could take (read from the executables, static).
            A2Effect::Stock(StockSpecial::Beam { effect: Beam::TechAssimilation { .. }, .. }) if !armada_one => {
                self.assimilable_weapon(db, caster, target)?;
                intrinsic_value(db, target)
            }
            // Where nothing would be shared the original scores it too; its rule for that is another one
            // (`Sim::shares_technology`).
            A2Effect::Stock(StockSpecial::ShareTechnology) if !armada_one => {
                self.shares_technology(db, caster.owner, target.id).then(|| Fixed::from_f64(SHARE_TECHNOLOGY_SCORE))?
            }
            // At a station always; at a craft amid enough enemies, by the target's and the enemies' summed
            // `attackPower` over twice the allies', less a half, plus a draw from zero to a half.
            A2Effect::Stock(StockSpecial::Field { kind: FieldKind::IonStorm, .. }) if !armada_one => {
                if target.kind == EntityKind::Station {
                    Fixed::ONE
                } else if combat.enemies.len() < ION_STORM_MIN_ENEMIES {
                    return None;
                } else {
                    let power = attack_power(db, target) + summed_power(db, &combat.enemies);
                    let share = score_ratio(power, summed_power(db, &combat.allies) * Fixed::from_int(2))?;
                    share - Fixed::from_f64(0.5) + score_draw(rng, 2)
                }
            }
            // The enemies' summed `attackPower` over the allies', times the target's shield fraction, at most 1.
            A2Effect::Stock(StockSpecial::Drones { .. }) if !armada_one => {
                if db.unit(target.def).is_some_and(|def| def.stats.is_hero == Some(true)) {
                    return None;
                }
                if shield_fraction(caster) < Fixed::from_f64(DRONES_WEAK_SHIELDS) {
                    Fixed::ONE
                } else {
                    let share = score_ratio(summed_power(db, &combat.enemies), summed_power(db, &combat.allies))?;
                    (share * shield_fraction(target)).min(Fixed::ONE)
                }
            }
            A2Effect::HoldingBeam { interval, party, .. } if !armada_one => {
                self.holding_beam_utility(db, weapon, caster, target, (energy, max_energy), interval, party)?
            }
            A2Effect::ShieldInversion(_) if energy / max_energy >= Fixed::from_f64(0.3)
                && shield_points(target, armada_one).0 >= shield_points(caster, armada_one).1 / Fixed::from_int(10) =>
            {
                shield_ratio(target, armada_one) * Fixed::from_int(2)
            }
            A2Effect::ShieldProjector(_) if energy >= Fixed::from_int(100)
                && (armada_one || target.kind == EntityKind::Craft && !target.flags.contains(UnitFlags::CLOAKED)) =>
            {
                let (now, max) = shield_points(target, armada_one);
                if max - now < Fixed::from_int(100) {
                    return None;
                }
                if shield_ratio(target, armada_one) < Fixed::from_f64(0.25) {
                    Fixed::from_f64(1.2)
                } else {
                    Fixed::ONE
                }
            }
            A2Effect::Damage if scores_damage_specials(db.profile()) => damage_per_energy(weapon)?,
            // Armada II family: these effects score the situation and not the unit (read from the
            // executable, static).
            effect if !armada_one => area_score(db, combat, effect, rng)?,
            _ => return None,
        };
        Some(score)
    }

    /// Armada II family: the score of switching a ranged object affector on (read from the executable, static; no
    /// hook changes it). It asks for [`AFFECTOR_MIN_ENERGY`], then:
    /// - The cloak enhancer: with an enemy about, [`CLOAK_ENHANCER_PER_CRAFT`] for each cloaked allied craft in its
    ///   range, itself counted, that no enhancer reaches; none once one is reached.
    /// - The weapon enhancer and the sensor scrambler: with an ally about, twice the enemies' summed `attackPower`
    ///   over the allies', at most 1; the scrambler with an enemy within [`SCRAMBLER_NEAREST_ENEMY`].
    fn affector_utility(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, aura: Aura) -> Option<Fixed> {
        let (energy, max) = self.special_energy(db, combat.caster);
        if max <= Fixed::ZERO || energy / max < Fixed::from_f64(AFFECTOR_MIN_ENERGY) {
            return None;
        }
        let by_power = || score_ratio(summed_power(db, &combat.enemies) * Fixed::from_int(2), summed_power(db, &combat.allies))
            .map(|score| score.min(Fixed::ONE));
        match aura {
            Aura::Cloak => {
                if combat.enemies.is_empty() {
                    return None;
                }
                let at = combat.caster.pos;
                let dip = Diplomacy::new(&self.players, &self.relations);
                let mut cloaked = 0;
                for craft in std::iter::once(combat.caster).chain(combat.allies.iter().copied()).filter(|craft| {
                    craft.flags.contains(UnitFlags::CLOAKED)
                        && (craft.pos.x - at.x).abs() <= weapon.range && (craft.pos.z - at.z).abs() <= weapon.range
                }) {
                    if self.specials.enhanced_by_cloak_aura(db, &self.units, self.clock, dip, craft) {
                        return None;
                    }
                    cloaked += 1;
                }
                Some((Fixed::from_f64(CLOAK_ENHANCER_PER_CRAFT) * Fixed::from_int(cloaked)).min(Fixed::ONE))
            }
            Aura::Weapons { .. } if !combat.allies.is_empty() => by_power(),
            Aura::Sensors { .. } if !combat.allies.is_empty() => {
                let nearest = self.unmarked_picks(db, combat)[2]?;
                (sphere_gap(db, combat.caster, nearest) <= Fixed::from_int(SCRAMBLER_NEAREST_ENEMY)).then(by_power)?
            }
            _ => None,
        }
    }

    /// The holding beam's score of `target`. Stock Armada II and Fleet Operations 3.x weigh the target's
    /// shields, crew and `intrinsicValue` (read from the executables, static); Fleet Operations 4.0 and
    /// Roots replace the score with one of the boarding party against the target's crew (read from the
    /// hook, static).
    #[allow(clippy::too_many_arguments)]
    fn holding_beam_utility(
        &self, db: &ContentDb, weapon: &WeaponDef, caster: &Entity, target: &Entity, (energy, max_energy): (Fixed, Fixed),
        interval: sta_core::Tick, party: Fixed,
    ) -> Option<Fixed> {
        if db.unit(target.def).is_some_and(|def| def.stats.is_hero == Some(true)) {
            return None;
        }
        let energy_fraction = if max_energy > Fixed::ZERO { energy / max_energy } else { Fixed::ZERO };
        let min_energy = Fixed::from_f64(HOLDING_BEAM_MIN_ENERGY);
        let red = crate::combat::boarding::crew_red_status(db, self.unit_race(caster.id).unwrap_or(""));
        if !db.profile().is_fleet_ops4_family() {
            if energy_fraction < min_energy {
                return None;
            }
            crew(target)?;
            if crew_fraction(caster) < red {
                return None;
            }
            let crew_term = Fixed::from_f64(HOLDING_BEAM_CREW_OFFSET) - crew_fraction(target);
            return Some(shield_ratio(target, false) * crew_term * intrinsic_value(db, target));
        }
        if weapon.energy_cost != Fixed::ZERO && energy_fraction <= min_energy {
            return None;
        }
        if party <= Fixed::ZERO {
            return Some(Fixed::ONE);
        }
        if hull_ratio(target) <= Fixed::from_f64(HOLDING_BEAM_MIN_HULL) {
            return None;
        }
        let [target_crew, _] = crew(target)?;
        // A crewless caster divides zero by zero in the hook, and the test fails.
        let [now, max] = crew(caster)?;
        let crew_ok = match self.unit_race(caster.id).filter(|race| !race.is_empty()) {
            Some(_) => now / max > red,
            None => now == max,
        };
        if !crew_ok {
            return None;
        }
        if !self.computer_seat(caster.owner) {
            // Roots stores the low byte of a team test's register instead of the constant: zero for the
            // first four seats, a tiny positive value after them. STA64 takes zero (no cast) for every seat.
            return (db.profile() == Profile::FleetOps4).then(|| Fixed::from_f64(HOLDING_BEAM_HUMAN_SCORE));
        }
        let rate = party * Fixed::from_int(TICK_HZ as i32 * HOLDING_BEAM_BOARDING_SCALE);
        let per_crew = Fixed::from_int(i32::try_from(interval.max(1)).unwrap_or(i32::MAX)) * target_crew;
        Some(score_ratio(rate, per_crew).unwrap_or(Fixed::ONE).min(Fixed::ONE))
    }

    /// Armada II family: the computer's score of a point weapon with `AItargetLocation` and the position
    /// it fires at (read from the executable, static). The weapon first asks that the nearest assessed
    /// enemy, surface to surface, is within its `range`, unless it targets allied craft. Effects without
    /// a location score here are never chosen this way (the original fires them at a position left from
    /// an earlier score).
    fn location_utility(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, effect: A2Effect, rng: &mut crate::Rng) -> Option<(Fixed, Target)> {
        if !location_in_reach(db, combat, weapon, self.unmarked_picks(db, combat)[2]) {
            return None;
        }
        if let A2Effect::Stock(StockSpecial::NebulaFlux { .. }) = effect {
            // The first enemy within a square of the launcher's `range` around the caster that sits in a
            // nebula of any kind; the position is that enemy's. INTERIM: the original searches its
            // spatial grid for every enemy object in that square; STA64 takes the assessed enemies in
            // their id order.
            let caster = combat.caster.pos;
            return combat.enemies.iter()
                .find(|enemy| (enemy.pos.x - caster.x).abs() <= weapon.range && (enemy.pos.z - caster.z).abs() <= weapon.range
                    && self.in_nebula_at(enemy.pos))
                .map(|enemy| (NEBULA_FLUX_SCORE, Target::Point(enemy.pos)));
        }
        // These fire at the mean position of the assessed enemies.
        area_score(db, combat, effect, rng).map(|score| (score, Target::Point(enemy_centre(&combat.enemies))))
    }

    /// Armada II family: the computer's score of a temporal (stasis) weapon with `AItargetLocation` and the
    /// position it fires at (read from the executable, static; no hook or Roots change). It needs the same
    /// reach as [`Self::location_utility`]. Its first branch: while the caster was hit within the last
    /// second, a shielded enemy pick exists and the assessed enemies' summed `attackPower` is above
    /// [`TEMPORAL_MIN_ENEMY_POWER`], it scores [`TEMPORAL_DESPERATE_SCORE`] when the caster's hull or crew
    /// fraction is below [`TEMPORAL_DESPERATE_FRACTION`], otherwise `2 x (power - minimum) / power`, at
    /// the mean position of the assessed enemies, also when that position lies beyond the weapon's
    /// `range` (the original fires at the point with no distance test; [`crate::specials::a1::Reach::Any`]).
    /// Otherwise the second branch: the peak of the owner's threat map ([`crate::threat_peak`]) scores
    /// `threat /` [`THREAT_PEAK_DIVISOR`] once it is at least [`MIN_THREAT_PEAK`], and the weapon is cast
    /// there, at the map's middle height.
    fn temporal_location_utility(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef) -> Option<(Fixed, Target)> {
        if !location_in_reach(db, combat, weapon, self.unmarked_picks(db, combat)[2]) {
            return None;
        }
        let caster = combat.caster;
        let power = combat.enemies.iter().fold(Fixed::ZERO, |sum, unit| sum + attack_power(db, unit));
        let minimum = Fixed::from_f64(TEMPORAL_MIN_ENEMY_POWER);
        let [_, shielded, _] = self.unmarked_picks(db, combat);
        if !self.recently_attacked_for_special(caster) || shielded.is_none() || power <= minimum {
            let peak = self.threat_peaks.of(caster.owner).filter(|peak| peak.threat >= Fixed::from_int(MIN_THREAT_PEAK))?;
            return Some((peak.threat / Fixed::from_int(THREAT_PEAK_DIVISOR), Target::Point(self.threat_peak_point(peak))));
        }
        let desperate = Fixed::from_f64(TEMPORAL_DESPERATE_FRACTION);
        let score = if hull_ratio(caster) < desperate || crew_fraction(caster) < desperate {
            Fixed::from_f64(TEMPORAL_DESPERATE_SCORE)
        } else {
            Fixed::from_int(2) * (power - minimum) / power
        };
        Some((score, Target::Point(enemy_centre(&combat.enemies))))
    }

    fn immediate_utility(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, effect: A2Effect, energy: Fixed, rng: &mut crate::Rng) -> Option<Fixed> {
        let armada_one = db.profile() == Profile::Sta1Classic;
        let n = Fixed::from_int(combat.enemies.len() as i32);
        let enemy_power = || combat.enemies.iter().fold(Fixed::ZERO, |score, unit| score + attack_power(db, unit));
        let allied_power = || combat.allies.iter().fold(Fixed::ZERO, |score, unit| score + attack_power(db, unit));
        let score = match effect {
            A2Effect::Regeneration(_) if energy >= Fixed::from_int(100)
                && self.recently_attacked_for_special(combat.caster)
                && shield_ratio(combat.caster, armada_one) <= Fixed::from_f64(0.5) => Fixed::ONE,
            A2Effect::MicroDrain { .. } => micro_drain_score(combat),
            A2Effect::Stock(StockSpecial::HoloEmitter) if !armada_one => area_score(db, combat, effect, rng)?,
            A2Effect::Stock(StockSpecial::Aura { effect, .. }) if !armada_one => self.affector_utility(db, combat, weapon, effect)?,
            // Outnumbered, with an enemy to pick: a quarter of the enemies' summed `attackPower` over the allies',
            // plus a draw from zero to a quarter, at most 1 (read from the executable, static).
            A2Effect::Stock(StockSpecial::QuantumSingularity { .. }) if !armada_one
                && combat.enemies.len() > combat.allies.len() && self.unmarked_picks(db, combat)[2].is_some() =>
            {
                let share = score_ratio(enemy_power(), allied_power())?;
                (share / Fixed::from_int(4) + score_draw(rng, 4)).min(Fixed::ONE)
            }
            // A wreck in all but name, outnumbered: a quarter of the enemies over the allies and itself (read from
            // the executable, static).
            A2Effect::SelfDestruct(_) if !armada_one
                && hull_ratio(combat.caster) < Fixed::from_f64(SELF_DESTRUCT_HULL)
                && crew_fraction(combat.caster) < Fixed::from_f64(SELF_DESTRUCT_CREW)
                && combat.allies.len() < combat.enemies.len()
                && db.unit(combat.caster.def).is_some_and(|def| def.stats.is_hero != Some(true))
                && (self.is_derelict(combat.caster.id) == Some(true)
                    || self.subsystem_state(combat.caster.id, Subsystem::Engines).is_some_and(|(on, _)| !on)) =>
            {
                n / Fixed::from_int(4) / Fixed::from_int(combat.allies.len() as i32 + 1)
            }
            // Roots: a shield remodulation that needs no target scores the caster itself, as the
            // targeted one scores its target (read from the Roots executable, static). The other games
            // would score a missing unit; STA64 never casts it there.
            A2Effect::Remodulate if db.profile() == Profile::Fo4
                && shield_ratio(combat.caster, false) <= Fixed::from_f64(0.5)
                && self.recently_attacked_for_special(combat.caster) => intrinsic_value(db, combat.caster),
            A2Effect::DeathChant { .. } if !armada_one && combat.allies.len() >= 4
                && combat.ally_candidates(db.profile()).into_iter().flatten().all(|ally| {
                    self.specials.a2_chant(db, ally.id, self.clock).is_none()
                }) => enemy_power() / Fixed::from_int(4),
            A2Effect::Stock(StockSpecial::Singularity { .. }) if !armada_one
                && combat.allies.is_empty() && enemy_power() >= allied_power() => {
                let own = shield_points(combat.caster, false).0;
                let enemies = combat.enemies.iter().fold(Fixed::ZERO, |sum, unit| sum + shield_points(unit, false).0);
                if enemies < own {
                    return None;
                }
                enemies / own.max(Fixed::ONE) / Fixed::from_int(2)
            }
            A2Effect::Stock(StockSpecial::GravityMine { .. }) if !armada_one => {
                if enemy_power() <= allied_power() {
                    Fixed::from_f64(0.1)
                } else {
                    if self.unmarked_picks(db, combat)[1].is_some_and(|enemy| {
                        self.is_derelict(enemy.id) == Some(true) || db.unit(enemy.def).is_some_and(|def| def.is_starbase)
                    }) {
                        return None;
                    }
                    if n < Fixed::from_int(3) { n * Fixed::from_f64(0.33) } else { Fixed::ONE }
                }
            }
            A2Effect::Stock(StockSpecial::Insanity) if !armada_one
                && combat.enemies.len() > combat.allies.len()
                && std::iter::once(combat.caster).chain(combat.allies.iter().copied()).all(|ally| {
                    !self.specials.stock_override_from(ally.id, weapon.key, self.clock)
                }) => Fixed::ONE,
            A2Effect::Myotron | A2Effect::SensorJammer => {
                let system = if effect == A2Effect::Myotron { Subsystem::Weapons } else { Subsystem::Sensors };
                let mut total = Fixed::ZERO;
                let mut matches = Fixed::ZERO;
                for (rank, target) in self.unmarked_picks(db, combat).into_iter().enumerate() {
                    let Some(target) = target else { continue };
                    let working = self.subsystem_state(target.id, system).is_some_and(|(on, _)| on)
                        && !self.subsystems.get(target.id).is_some_and(|row| row.derelict);
                    total = total + Fixed::ONE;
                    // The native helper tests the first ranked target for an
                    // operational system and the other two for a disabled one.
                    if working == (rank == 0) {
                        matches = matches + Fixed::ONE;
                    }
                }
                if total == Fixed::ZERO {
                    return None;
                }
                matches / total * n / Fixed::from_int(5)
            }
            A2Effect::RestoreShields(_) | A2Effect::RestoreEnergy(_) if !combat.allies.is_empty() && n > Fixed::ZERO => {
                let (now, max) = combat.ally_support(weapon.range).fold((Fixed::ZERO, Fixed::ZERO), |(now, max), ally| {
                    let (one, limit) = if matches!(effect, A2Effect::RestoreEnergy(_)) {
                        self.special_energy(db, ally)
                    } else {
                        shield_points(ally, armada_one)
                    };
                    (now + one, max + limit)
                });
                if max <= Fixed::ZERO {
                    return None;
                }
                Fixed::ONE - now / max
            }
            _ => return None,
        };
        Some(score)
    }
}
