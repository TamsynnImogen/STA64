//! Native combat utility for the stock special weapon classes.

use sta_content::{A1SpecialKind, A2Effect, A2Target, ContentDb, Profile, WeaponDef};
use sta_content::stock_special::{FieldKind, StockSpecial};
use sta_core::{Fixed, TICK_HZ, Vec3};

use crate::command::{Subsystem, Target};
use crate::relations::Diplomacy;
use crate::specials::{a1, a2};
use crate::view::{Relation, UnitFlags};
use crate::world::{Entity, EntityKind};
use crate::Sim;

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

/// The growing-field cannon's location score: it needs at least this many assessed enemies (read from the
/// executable, static).
const CROWD_FIELD_MIN_ENEMIES: usize = 3;

/// The growing-field cannon's location score per point of the assessed enemies' summed `attackPower` (read
/// from the executable, static).
const CROWD_FIELD_POWER_WEIGHT: f64 = 0.1;

/// Armada II family: the computer's special-weapon choice scores a point-target weapon with
/// `AItargetLocation` set without a unit target and fires it at a position (read from the
/// executable, static; no hook or Roots change). The weapon itself first asks that the nearest
/// assessed enemy, surface to surface, is within its `range`, unless it targets allied craft. Then
/// its effect scores the situation; the effects that score such a shot set the position to the
/// mean position of the assessed enemies. Effects without a location score here are never chosen
/// this way: one other point effect's is zero in the original; the others are not traced (TODO).
fn location_utility(db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, effect: A2Effect) -> Option<(Fixed, Target)> {
    if !db.profile().is_armada2() || weapon.base.targets.ai_location != Some(true) || combat.enemies.is_empty() {
        return None;
    }
    if weapon.base.targets.allied_craft != Some(true) {
        let [_, _, closest] = combat.enemy_candidates(db);
        let own_radius = db.unit(combat.caster.def).map_or(Fixed::ZERO, |def| def.radius);
        let surface = closest.map(|enemy| {
            distance(combat.caster.pos, enemy.pos) - own_radius - db.unit(enemy.def).map_or(Fixed::ZERO, |def| def.radius)
        });
        if surface.is_none_or(|surface| surface > weapon.range) {
            return None;
        }
    }
    let score = match effect {
        // INTERIM: the original adds a random draw below a quarter to this score; STA64 leaves it out.
        A2Effect::Stock(StockSpecial::Field { kind: FieldKind::Ultritium, .. }) if combat.enemies.len() >= CROWD_FIELD_MIN_ENEMIES => {
            combat.enemies.iter().fold(Fixed::ZERO, |sum, unit| sum + attack_power(db, unit)) * Fixed::from_f64(CROWD_FIELD_POWER_WEIGHT)
        }
        _ => return None,
    };
    Some((score, Target::Point(enemy_centre(&combat.enemies))))
}

/// The mean position of `units` (not empty).
fn enemy_centre(units: &[&Entity]) -> Vec3 {
    let n = Fixed::from_int(units.len() as i32);
    let sum = units.iter().fold((Fixed::ZERO, Fixed::ZERO, Fixed::ZERO), |(x, y, z), unit| {
        (x + unit.pos.x, y + unit.pos.y, z + unit.pos.z)
    });
    Vec3 { x: sum.0 / n, y: sum.1 / n, z: sum.2 / n }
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

    /// Native tactical selection tests the threatening, shielded and nearest enemy in that order.
    fn enemy_candidates(&self, db: &ContentDb) -> [Option<&'a Entity>; 3] {
        self.enemy_candidates_where(db, |_| true)
    }

    /// [`Self::enemy_candidates`] among the enemies `keep` lets through.
    fn enemy_candidates_where(&self, db: &ContentDb, keep: impl Fn(&Entity) -> bool) -> [Option<&'a Entity>; 3] {
        use std::cmp::Reverse;
        let armada_one = db.profile() == Profile::Sta1Classic;
        let enemies = self.enemies.iter().copied()
            .filter(|enemy| armada_one || distance(self.caster.pos, enemy.pos) <= self.scan)
            .filter(|enemy| keep(enemy));
        let threat = enemies.clone().max_by_key(|enemy| {
            let value = if armada_one { intrinsic_value(db, enemy) } else { attack_power(db, enemy) };
            (value / shield_points(enemy, armada_one).0.max(Fixed::ONE), Reverse(enemy.id))
        });
        let shielded = enemies.clone().max_by_key(|enemy| (shield_points(enemy, armada_one).0, Reverse(enemy.id)));
        let own_radius = db.unit(self.caster.def).map_or(Fixed::ZERO, |def| def.radius);
        let closest = enemies.min_by_key(|enemy| {
            let radius = db.unit(enemy.def).map_or(Fixed::ZERO, |def| def.radius);
            (distance(self.caster.pos, enemy.pos) - own_radius - radius, enemy.id)
        });
        [threat, shielded, closest]
    }

    fn ally_candidates(&self, armada_one: bool) -> [Option<&'a Entity>; 2] {
        let weakest = self.allies.iter().copied().min_by_key(|ally| (shield_ratio(ally, armada_one), ally.id));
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

    fn special_energy(&self, db: &ContentDb, unit: &Entity) -> (Fixed, Fixed) {
        let max = db.unit(unit.def).map_or(Fixed::ZERO, |def| self.specials.max_energy(unit.id, def));
        (self.specials.energy_of(unit.id).unwrap_or(max), max)
    }

    pub(super) fn automatic_a1_utility(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, data: sta_content::A1SpecialDef) -> Option<(Fixed, Target)> {
        use A1SpecialKind::*;
        let armada_one = db.profile() == Profile::Sta1Classic;
        let enemy_count = || Fixed::from_int(combat.enemies_in(weapon.range).count() as i32);
        match data.kind {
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
                        && target.hull[0] >= Fixed::from_int(100) && shield_ratio(target, armada_one) < data.shields_returned
                }).map(|target| (data.shields_returned - shield_ratio(target, armada_one), Target::Entity(target.id))).max_by_key(|(score, target)| {
                    let Target::Entity(id) = target else { unreachable!() };
                    (*score, std::cmp::Reverse(*id))
                })
            }
            Reflector if self.recently_attacked_for_special(combat.caster) => {
                let (energy, max) = self.special_energy(db, combat.caster);
                (energy / max >= Fixed::from_f64(0.3)).then_some((Fixed::ONE, Target::None))
            }
            _ => None,
        }
    }

    pub(super) fn automatic_a2_utility(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, rule: sta_content::A2SpecialDef, dip: Diplomacy<'_>) -> Option<(Fixed, Target)> {
        let armada_one = db.profile() == Profile::Sta1Classic;
        let caster = combat.caster;
        let (energy, max_energy) = self.special_energy(db, caster);
        if rule.target == A2Target::Immediate {
            return self.immediate_utility(db, combat, weapon, rule.effect, energy).map(|score| (score, Target::None));
        }
        if rule.target == A2Target::Point {
            return location_utility(db, combat, weapon, rule.effect);
        }
        if rule.target != A2Target::Entity {
            return None;
        }
        let ally = matches!(rule.effect, A2Effect::ShieldProjector(_) | A2Effect::Remodulate);
        let choices = if ally {
            let [weakest, strongest] = combat.ally_candidates(armada_one);
            [weakest, strongest, None]
        } else {
            // Armada II family: the enemy picks pass over a target marked invalid for the caster's
            // team; a weapon with `ignoreValidAsTarget` picks among all enemies (read from the
            // executable, static; `combat::invalid_target`).
            let ignores = weapon.base.ignore_valid_as_target == Some(true);
            combat.enemy_candidates_where(db, |enemy| ignores || !self.invalid_targets.marked(enemy.id, caster.owner))
        };
        choices.into_iter().flatten()
            .filter(|target| a2::target_in_reach(db, weapon, rule, caster, target, dip, weapon.range))
            .filter_map(|target| {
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
                    A2Effect::Remodulate if !armada_one && shield_ratio(target, false) <= Fixed::from_f64(0.5)
                        && self.recently_attacked_for_special(target) => intrinsic_value(db, target),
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
                    _ => return None,
                };
                Some((score, target.id))
            })
            .max_by_key(|(score, id)| (*score, std::cmp::Reverse(*id)))
            .map(|(score, id)| (score, Target::Entity(id)))
    }

    fn immediate_utility(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, effect: A2Effect, energy: Fixed) -> Option<Fixed> {
        let armada_one = db.profile() == Profile::Sta1Classic;
        let n = Fixed::from_int(combat.enemies.len() as i32);
        let enemy_power = || combat.enemies.iter().fold(Fixed::ZERO, |score, unit| score + attack_power(db, unit));
        let allied_power = || combat.allies.iter().fold(Fixed::ZERO, |score, unit| score + attack_power(db, unit));
        let score = match effect {
            A2Effect::Regeneration(_) if energy >= Fixed::from_int(100)
                && self.recently_attacked_for_special(combat.caster)
                && shield_ratio(combat.caster, armada_one) <= Fixed::from_f64(0.5) => Fixed::ONE,
            A2Effect::MicroDrain { .. } => (n / Fixed::from_int(4)).min(Fixed::ONE),
            A2Effect::DeathChant { .. } if !armada_one && combat.allies.len() >= 4
                && combat.ally_candidates(false).into_iter().flatten().all(|ally| {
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
                    if combat.enemy_candidates(db)[1].is_some_and(|enemy| {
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
                for (rank, target) in combat.enemy_candidates(db).into_iter().enumerate() {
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
