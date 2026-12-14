//! Whether a shot hits, and what a hit does to this target (SIM-73).
//!
//! The stock Armada II profile enables these rules based on static reads of
//! the executable (`weapon_hit_roll`, `weapon_target_damage`).
//!
//! **Hit roll.** A shot at a craft that can move hits when a uniform draw in
//! `0..1` is at most
//!
//! ```text
//! hitChance(target) + s * impulseToHitModifier + (1 - s) * stopToHitModifier
//!                   + t * toHitImpulseModifier + (1 - t) * toHitStopModifier
//! ```
//!
//! where `hitChance(target)` is the `hitChance` row for the target's ODF, else
//! the key's own value, else 1; `s` and `t` are the shooter's and the target's
//! speed as a fraction of their top speed, capped at 1. A shooter or target
//! with no top speed contributes neither of its two terms. A target that
//! cannot move is always hit (our reading of the original's "always hit"
//! test, which checks two flags we have not identified). A sensor-interference
//! aura on the target lowers the chance by its fraction.
//!
//! **Roots** (`hitChanceMod` on the weapon, absent 0): Roots' executable keeps
//! this roll with three changes. With mode 1 or 2 a craft or station that
//! cannot move is rolled as a stopped target; with mode 2 or more the sensor
//! interference does not apply; and a chance of one or more hits without a
//! draw. Not reproduced: with a mode below 2 the original also adds the
//! shooter's weapon-enhancer amount when it is negative.
//!
//! **Damage.** A hit does the ordnance's `damageBase` row for the target's
//! ODF when it has one, else the plain value.
//!
//! **Damage variance.** Under the same switch, where a hit's damage varies
//! (the casualty model), the spread is the ordnance's `damageVariance` row
//! for the target's ODF when it has one, else the plain value.
//!
//! **Firing from a cloak** (`weapon_cloak_fire`). A fully
//! cloaked craft fires only weapons with `cloakEnable` set. The original
//! also lets a cloaked craft fire with a further unit flag and energy we
//! have not identified; not reproduced.
//!
//! **Not sim rules.** `ignoreShield` only decides whether an ordnance stops
//! at the shield bubble (with a shield-hit effect) or flies on to the hull;
//! the damage it does is the same either way (read from the executable,
//! static), so it belongs to the renderer. `needTarget` and `warpEnable`
//! belong to targeted specials and warp, which the sim does not have yet.
//!
//! **Target masks** (`weapon_target_masks`). A weapon
//! with `targetLocation` set is not limited. Otherwise:
//!
//! - a shooter without `canAttackPlanets` does not fire at a planet, and one
//!   with `canOnlyAttackPlanets` fires at nothing else;
//! - at an enemy: a station needs `targetEnemyBuildings` (default on), any
//!   enemy needs `targetEnemyCraft` (default on), and `targetEnemyPlanetsOnly`
//!   limits the weapon to planets;
//! - at an ally: a station needs `targetAlliedBuildings` and any ally needs
//!   `targetAlliedCraft` (both default off);
//! - a neutral target is not limited by the masks.
//!
//! "Station" is the sim's station kind, standing in for the original's
//! building flag of the target's class (our reading). The original also
//! refuses an allied target carrying one further flag we have not identified,
//! and then asks the ordnance class; neither is reproduced.
//!
//! A table row names a unit ODF, with or without `.odf`, in any case.

use sta_content::{ContentDb, Lookup, WeaponDef};
use sta_core::Fixed;

use crate::world::{Entity, EntityKind};

/// The row of `table` for the unit ODF `odf`, if any. The last matching row
/// wins, as a later row replaces an earlier one of the same name.
pub(super) fn row(table: &Lookup, odf: &str) -> Option<Fixed> {
    let want = odf.trim_end_matches(".odf");
    table
        .iter()
        .filter(|(name, _)| name.strip_suffix(".odf").unwrap_or(name).eq_ignore_ascii_case(want))
        .map(|(_, v)| v)
        .last()
}

/// Speed as a fraction of top speed, capped at 1; `None` for a unit with no top speed.
fn speed_fraction(u: &Entity) -> Option<Fixed> {
    let top = u.stats.max_speed;
    (top > Fixed::ZERO).then(|| (u.speed.abs() / top).min(Fixed::ONE))
}

/// Roots' `hitChanceMod` of `weapon`, or `None` outside the Roots profile.
fn roots_mode(db: &ContentDb, weapon: &WeaponDef) -> Option<i32> {
    (db.profile() == sta_content::Profile::Fo4).then_some(weapon.base.hit_chance_mode)
}

/// The chance, before the draw, that `weapon` fired by `shooter` hits `target`.
/// `None`: the target is always hit and no draw is made.
pub fn hit_chance(db: &ContentDb, weapon: &WeaponDef, shooter: &Entity, target: &Entity) -> Option<Fixed> {
    // Roots: with `hitChanceMod` 1 or 2 a craft or station that cannot move is rolled, as a
    // stopped target, instead of always hit (read from the executable, static).
    let rolls_still = roots_mode(db, weapon).is_some_and(|mode| mode == 1 || mode == 2)
        && matches!(target.kind, EntityKind::Craft | EntityKind::Station);
    let t = match speed_fraction(target) {
        Some(t) => t,
        None if rolls_still => Fixed::ZERO,
        None => return None,
    };
    let base = &weapon.base;
    let target_odf = db.unit(target.def).map_or("", |d| d.odf.as_str());
    let mut chance = base.hit_chance.as_ref().map_or(Fixed::ONE, |l| row(l, target_odf).unwrap_or(l.base));
    let term = |m: Option<Fixed>, share: Fixed| m.unwrap_or(Fixed::ZERO) * share;
    if let Some(s) = speed_fraction(shooter) {
        chance = chance + term(base.to_hit.impulse_to_hit, s) + term(base.to_hit.stop_to_hit, Fixed::ONE - s);
    }
    chance = chance + term(base.to_hit.to_hit_impulse, t) + term(base.to_hit.to_hit_stop, Fixed::ONE - t);
    Some(chance)
}

/// Does the shot hit? Draws once from `draw` only when the target can be missed.
pub fn will_hit(db: &ContentDb, weapon: &WeaponDef, shooter: &Entity, target: &Entity, draw: impl FnOnce() -> Fixed) -> bool {
    !misses(db, weapon, hit_chance(db, weapon, shooter, target), Fixed::ZERO, draw)
}

/// Does a shot with `chance` (`None`: always hits) miss, when the target's sensors are scrambled by
/// `scrambled`? The scrambler lowers the chance. Roots: a weapon with `hitChanceMod` 2 or more ignores
/// the scrambler, and a chance of one or more hits without a draw (read from the executable,
/// static). Elsewhere the draw is made whenever the target can be missed.
pub(super) fn misses(db: &ContentDb, weapon: &WeaponDef, chance: Option<Fixed>, scrambled: Fixed, draw: impl FnOnce() -> Fixed) -> bool {
    let Some(chance) = chance else { return false };
    let mode = roots_mode(db, weapon);
    let chance = if mode.is_some_and(|mode| mode >= 2) { chance } else { chance - scrambled };
    if mode.is_some() && chance >= Fixed::ONE {
        return false;
    }
    draw() > chance
}

/// What a hit of `weapon` does to `target` before shields: its `damageBase`
/// row for the target's ODF, else the plain value.
pub fn damage_for(db: &ContentDb, weapon: &WeaponDef, target: &Entity) -> Fixed {
    let target_odf = db.unit(target.def).map_or("", |d| d.odf.as_str());
    weapon.base.damage_base.as_ref().and_then(|l| row(l, target_odf)).unwrap_or(weapon.damage)
}

/// The spread of a hit of `weapon` on `target`: its `damageVariance` row
/// for the target's ODF, else the plain value.
pub fn variance_for(db: &ContentDb, weapon: &WeaponDef, target: &Entity) -> Fixed {
    let target_odf = db.unit(target.def).map_or("", |d| d.odf.as_str());
    weapon.base.damage_variance.as_ref().and_then(|l| row(l, target_odf)).unwrap_or(weapon.damage_variance)
}

/// May `weapon` be fired by a fully cloaked craft (`cloakEnable`)?
pub fn fires_from_cloak(weapon: &WeaponDef) -> bool {
    weapon.base.cloak_enable == Some(true)
}

/// How the shooter stands to a target, for [`can_target`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stance {
    Enemy,
    Ally,
    Neutral,
}

/// May `weapon` on `shooter` be fired at `target` (the target masks)?
pub fn can_target(db: &ContentDb, weapon: &WeaponDef, shooter: &Entity, target: &Entity, stance: Stance) -> bool {
    let m = &weapon.base.targets;
    if m.location == Some(true) {
        return true;
    }
    let planet = db.unit(target.def).is_some_and(|d| matches!(d.class.0.as_str(), "planet" | "planet_obj"));
    let stats = db.unit(shooter.def).map(|d| &d.stats);
    if planet && stats.and_then(|s| s.can_attack_planets) != Some(true) {
        return false;
    }
    if !planet && stats.and_then(|s| s.can_only_attack_planets) == Some(true) {
        return false;
    }
    let building = target.kind == EntityKind::Station;
    match stance {
        Stance::Enemy => {
            !(building && m.enemy_buildings == Some(false))
                && m.enemy_craft != Some(false)
                && !(m.enemy_planets_only == Some(true) && !planet)
        }
        Stance::Ally => !(building && m.allied_buildings != Some(true)) && m.allied_craft == Some(true),
        Stance::Neutral => true,
    }
}
