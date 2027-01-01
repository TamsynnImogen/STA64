//! Whether a shot hits, and what a hit does to this target (SIM-73).
//!
//! The stock Armada II profile enables these rules based on static reads of
//! the executable (`weapon_hit_roll`, `weapon_target_damage`).
//!
//! **Hit roll.** A shot hits when a uniform draw in `0..1` is at most
//!
//! ```text
//! hitChance(target) + s * impulseToHitModifier + (1 - s) * stopToHitModifier
//!                   + t * toHitImpulseModifier + (1 - t) * toHitStopModifier
//! ```
//!
//! where `hitChance(target)` is the `hitChance` row for the target's ODF, else
//! the key's own value, else 1; `s` and `t` are the shooter's and the target's
//! speed as a fraction of their top speed, capped at 1 (in the Armada II family the
//! top speed is `combatSpeed` times the team's engine upgrade). A sensor-interference
//! aura on the target lowers the chance by its fraction.
//!
//! Before the roll, in this order, a target is always hit, with no draw, when it
//! is not a craft or station, when its engines are offline (no engine system,
//! engines destroyed, switched off by a script or held by a timed disable), or
//! when it is a derelict (read from the executable, static; the same routine in
//! stock Armada II, Fleet Operations 3 and 4).
//!
//! **No movement control.** The engines divide a craft's speed by its movement control's
//! combat speed with no guard. A craft the engines give no control (no physics file, or no
//! positive `combatSpeed`, [`sta_content::UnitDef::movement_control`]) never moves, so its share
//! is zero over zero: a quiet NaN, which makes the chance NaN, and the final comparison counts
//! an unordered result as a hit. So such a shooter always hits, and such a target is always
//! hit (read from the executables and the Fleet Operations hooks, static: nothing in them
//! unmasks the floating-point invalid-operation exception). A craft with a control and no
//! speed, however small its combat speed, has a share of zero and takes the full stop terms.
//! Outside the Armada II family a shooter or target with no top speed contributes neither of
//! its two terms, and such a target is always hit.
//!
//! **Roots** (`hitChanceMod` on the weapon, absent 0): Roots' executable keeps
//! this roll with these changes (read from the executable, static). A derelict is
//! checked first and always hit in every mode; with mode 1 or 2 a target whose
//! engines are offline is rolled instead of always hit, and a target with no
//! movement control is rolled as a stopped target. A shooter with no movement
//! control always hits in every mode. With a mode below 2 a negative
//! `rangeFactor` of the shooter's weapon enhancer raises the chance by its
//! magnitude; with mode 2 or more neither that nor the sensor interference
//! applies. A chance of one or more hits without a draw.
//!
//! **Damage.** A hit does the ordnance's `damageBase` row for the target's
//! ODF when it has one, else the plain value.
//!
//! **Damage variance.** Under the same switch, where a hit's damage varies
//! (the casualty model), the spread is the ordnance's `damageVariance` row
//! for the target's ODF when it has one, else the plain value.
//!
//! **Firing from a cloak** (`weapon_cloak_fire`, off in every profile). A fully
//! cloaked craft fires only weapons with `cloakEnable` set. No original asks
//! the key for ordinary weapons: a full cloak holds them all, and a cloak
//! enhancer lets them all fire (Armada II family; read from the executables,
//! static).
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
//! - a neutral target is not limited by the masks, nor is the target of an attack order by the ally's.
//!
//! "Station" is the sim's station kind, standing in for the original's
//! building flag of the target's class (our reading). The original also
//! refuses an allied target carrying one further flag we have not identified,
//! and then asks the ordnance class; neither is reproduced.
//!
//! A table row names a unit ODF, with or without `.odf`, in any case.

use sta_content::{ContentDb, Lookup, WeaponDef};
use sta_core::{Fixed, Tick};

use super::rules::{HitRollRules, SpeedShare};
use crate::Rng;
use crate::relations::Diplomacy;
use crate::specials::Specials;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind};

/// The row of `table` for the unit ODF `odf`, if any ([`Lookup::row`]).
pub(super) fn row(table: &Lookup, odf: &str) -> Option<Fixed> {
    table.row(odf)
}

/// Speed as a fraction of top speed, capped at 1. Of the combat speed: with the team's engine
/// upgrade (the engines' movement control value; read from the executable, static); `None` for a
/// craft or station the engines give no movement control and that stands still (the engines' zero
/// over zero, see the module notes); a unit with a control and no combat speed in the simulation's
/// resolution has a share of zero, or one while it moves anyway. Of the impulse speed: `None` for a
/// unit with no top speed.
fn speed_fraction(measure: SpeedShare, db: &ContentDb, u: &Entity) -> Option<Fixed> {
    let speed = u.speed.abs();
    if measure == SpeedShare::OfImpulse {
        let top = u.stats.max_speed;
        return (top > Fixed::ZERO).then(|| (speed / top).min(Fixed::ONE));
    }
    let top = u.stats.combat_speed;
    let control = db.unit(u.def).is_none_or(|d| d.movement_control);
    if !control && speed == Fixed::ZERO {
        return None;
    }
    Some(match (control && top > Fixed::ZERO, speed > Fixed::ZERO) {
        (true, _) => (speed / top).min(Fixed::ONE),
        // A positive speed over a zero divisor: past the cap.
        (false, true) => Fixed::ONE,
        (false, false) => Fixed::ZERO,
    })
}

/// `hitChanceMod` of `weapon`, or `None` where the key does not count.
fn hit_chance_mod(rules: &HitRollRules, weapon: &WeaponDef) -> Option<i32> {
    rules.reads_hit_chance_mod.then_some(weapon.base.hit_chance_mode)
}

/// What the hit roll needs to know of the target beyond its entity, resolved by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetState {
    /// Its engines are online: it has an engine system that is not destroyed, switched off or
    /// held by a timed disable.
    pub engines_online: bool,
    /// It is a derelict.
    pub derelict: bool,
}

impl Default for TargetState {
    fn default() -> Self {
        TargetState { engines_online: true, derelict: false }
    }
}

/// The chance, before the draw, that `weapon` fired by `shooter` hits `target`.
/// `None`: the target is always hit and no draw is made.
pub fn hit_chance(db: &ContentDb, weapon: &WeaponDef, shooter: &Entity, target: &Entity, state: TargetState) -> Option<Fixed> {
    chance_by(HitRollRules::of(db.profile()), db, weapon, shooter, target, state)
}

/// [`hit_chance`] under `rules`.
pub(super) fn chance_by(rules: &HitRollRules, db: &ContentDb, weapon: &WeaponDef, shooter: &Entity, target: &Entity, state: TargetState) -> Option<Fixed> {
    // The sure hits, in the original's order (read from the executable, static): a target that is
    // not a craft; Roots: a derelict, then engines offline unless `hitChanceMod` is 1 or 2;
    // elsewhere: engines offline, then a derelict.
    if !matches!(target.kind, EntityKind::Craft | EntityKind::Station) {
        return None;
    }
    let mode = hit_chance_mod(rules, weapon);
    let rolls_offline = mode.is_some_and(|mode| mode == 1 || mode == 2);
    if state.derelict || (!state.engines_online && !rolls_offline) {
        return None;
    }
    // Roots: with `hitChanceMod` 1 or 2 a target with no movement control is rolled, as a
    // stopped target, instead of always hit (read from the executable, static).
    let t = match speed_fraction(rules.speed, db, target) {
        Some(t) => t,
        None if rolls_offline => Fixed::ZERO,
        None => return None,
    };
    let base = &weapon.base;
    let target_odf = db.unit(target.def).map_or("", |d| d.odf.as_str());
    let mut chance = base.hit_chance.as_ref().map_or(Fixed::ONE, |l| row(l, target_odf).unwrap_or(l.base));
    let term = |m: Option<Fixed>, share: Fixed| m.unwrap_or(Fixed::ZERO) * share;
    let craft_shooter = matches!(shooter.kind, EntityKind::Craft | EntityKind::Station);
    let shooters_share = match (rules.speed, speed_fraction(rules.speed, db, shooter)) {
        (SpeedShare::OfImpulse, share) => share,
        // The engines give a shooter that is not a craft no terms (read from the executable, static).
        (SpeedShare::OfCombatSpeed, _) if !craft_shooter => None,
        // A shooter with no movement control always hits (see the module notes).
        (SpeedShare::OfCombatSpeed, None) => return None,
        (SpeedShare::OfCombatSpeed, share) => share,
    };
    if let Some(s) = shooters_share {
        chance = chance + term(base.to_hit.impulse_to_hit, s) + term(base.to_hit.stop_to_hit, Fixed::ONE - s);
    }
    chance = chance + term(base.to_hit.to_hit_impulse, t) + term(base.to_hit.to_hit_stop, Fixed::ONE - t);
    Some(chance)
}

/// Does the shot hit? Draws once from `draw` only when the target can be missed. The target's
/// engines are online and it is not a derelict; no scrambler, no weapon enhancer.
pub fn will_hit(db: &ContentDb, weapon: &WeaponDef, shooter: &Entity, target: &Entity, draw: impl FnOnce() -> Fixed) -> bool {
    let chance = hit_chance(db, weapon, shooter, target, TargetState::default());
    !misses(db, weapon, chance, Fixed::ZERO, Fixed::ONE, draw)
}

/// Does a shot with `chance` (`None`: always hits) miss, when the target's sensors are scrambled by
/// `scrambled` and the shooter's weapon enhancer has the range factor `enhancer` (1 without one)?
/// The scrambler lowers the chance. Roots (read from the executable, static): a weapon with
/// `hitChanceMod` below 2 also takes a negative `enhancer` off the chance, raising it; one with 2 or
/// more ignores both; and a chance of one or more hits without a draw. Elsewhere the draw is made
/// whenever the target can be missed and the enhancer does not count.
pub(super) fn misses(db: &ContentDb, weapon: &WeaponDef, chance: Option<Fixed>, scrambled: Fixed, enhancer: Fixed, draw: impl FnOnce() -> Fixed) -> bool {
    let Some(chance) = chance else { return false };
    let mode = hit_chance_mod(HitRollRules::of(db.profile()), weapon);
    let chance = match mode {
        Some(mode) if mode >= 2 => chance,
        Some(_) if enhancer < Fixed::ZERO => chance - scrambled - enhancer,
        _ => chance - scrambled,
    };
    if mode.is_some() && chance >= Fixed::ONE {
        return false;
    }
    draw() > chance
}

/// Does this special weapon's shot at an object ask the hit roll? The weapon's common update asks it, which only some
/// classes run and have a miss for ([`HitRollRules::special_launchers`]); toggled weapons, area launchers, mine layers and
/// the other special classes have an update of their own. No test for whose craft the target is: a beam that helps an
/// own craft can miss it too (read from the executables, static).
pub(crate) fn special_rolls(db: &ContentDb, weapon: &WeaponDef) -> bool {
    !weapon.area_launcher && weapon.launcher_in(HitRollRules::of(db.profile()).special_launchers)
}

/// Whether a shot of `weapon` that missed its hit roll still leaves the ship, as ordnance without a target that flies
/// past and does nothing. Armada II family: only the cannon and launcher classes (and the hooks' own cannon) have a
/// miss of their own; every other weapon class pays, sounds and reloads and fires nothing (read from the executables
/// and hooks, static). They are the classes whose special shot asks the roll ([`special_rolls`]). Armada I and
/// STA64's own content: not established, no class is named.
pub fn miss_leaves_the_ship(db: &ContentDb, weapon: &WeaponDef) -> bool {
    weapon.launcher_in(HitRollRules::of(db.profile()).special_launchers)
}

/// The hit roll of a shot of `weapon` by `shooter` at `target`: true when it misses. `enhancer`: the range factor of
/// the shooter's weapon enhancer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn shot_misses(db: &ContentDb, specials: &Specials, units: &Entities, teams: Diplomacy<'_>,
    subsystems: &super::damage::Subsystems, tick: Tick, shooter: &Entity, weapon: &WeaponDef, target: &Entity, enhancer: Fixed,
    rng: &mut Rng) -> bool {
    use sta_content::stock_special::Aura;
    // Of several scramblers one counts, whatever the strength of the others: a craft keeps the effect it has and a
    // further scrambler only renews its time (Armada II family, read from the executables, static). STA64 takes the one
    // switched on first; the original the one that reached the craft first, and its value for as long as any reaches it.
    let interference = specials.auras(db, units, tick, target, teams)
        .find_map(|aura| match aura { Aura::Sensors { fraction } => Some(fraction), _ => None })
        .unwrap_or(Fixed::ZERO);
    let chance = if db.weapon_features(weapon).weapon_hit_roll {
        // `engines_held` also counts Armada I's stasis hold, which the Armada II family
        // gets only from a special whose ordnance has Armada I's stasis class; whether
        // the original clears the engines flag there is not traced (todo).
        let state = TargetState {
            engines_online: !target.flags.contains(UnitFlags::ENGINES_OFF) && !specials.engines_held(target.id, tick),
            derelict: subsystems.get(target.id).is_some_and(|r| r.derelict),
        };
        hit_chance(db, weapon, shooter, target, state)
    } else {
        (interference > Fixed::ZERO && target.stats.max_speed > Fixed::ZERO).then_some(Fixed::ONE)
    };
    misses(db, weapon, chance, interference, enhancer, || super::weapons::draw(rng))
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

/// Whether `weapon`'s `validTargets` lets it shoot `target`: the entry of the target's own class, else the
/// base value, must be exactly one. The Fleet Operations hooks (3.x, 4 and Roots alike) ask this for every weapon
/// class in the engine's fire test, before reach, arc and line of fire and besides the target masks: the shot of
/// a regular weapon, an ordered special and the computer's pick of a special go through it. The cursor and the
/// acceptance of an order do not, nor do shots at a point and the units a blast or a wave reaches. An area
/// launcher (`areacannon`, `areamissile`) asks it of each unit its own search finds (the missile measured in
/// Roots; the rest read from the hooks and the executable, static). Only those profiles' content carries the table.
pub(crate) fn valid_target(db: &ContentDb, weapon: &WeaponDef, target: &Entity) -> bool {
    weapon.valid_targets.as_ref().is_none_or(|table| {
        let odf = db.unit(target.def).map_or("", |d| d.odf.as_str());
        row(table, odf).unwrap_or(table.base) == Fixed::ONE
    })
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
