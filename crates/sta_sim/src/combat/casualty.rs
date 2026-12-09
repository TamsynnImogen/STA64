//! Crew casualties as the original computes them (SIM-39).
//!
//! Only for weapons whose resolved features have `crew_loss_on_hit` (stock
//! Armada II rules, every Armada II family profile). Evidence grades: **S** read
//! from the executable (static), **M** measured on stock Armada II, **D** read
//! from data, **N** not measured. The Armada II routines are the same code in
//! every Armada II family executable (S), and `FleetOpsHook.dll` (FO 3.2.7,
//! Roots, FO 4.0, Classic inside Roots) patches nothing on this path (S), so
//! the profiles differ only by the data keys read here: FO and Roots data
//! carry no `shieldProtection` and set `SHIELD_DAMAGE_PROTECTION` to 1, so no
//! damage bleeds through the shields and the shield crew law never fires (D);
//! `hullCrewModifier` is 0 on almost all their ordnance, but a crew-location
//! roll still kills `min(H, 1)` crew, and system hit points, system-death crew
//! loss, `damageVariance` and the life-support drain act as in every profile.
//! Not run: that Classic inside Roots hits like stock (N). Armada I's single
//! health pool uses its own bounded hit path below.
//!
//! One hit, in the order the engine does it (S, with M where noted):
//!
//! 1. `D = damageBase +- damageVariance` (uniform; one draw from the sim's
//!    stream when the ordnance has a variance).
//! 2. `abs = shieldProtection` (unit key, else `SHIELD_DAMAGE_PROTECTION`,
//!    else 1), adjusted by the team shield absorption upgrade
//!    (`abs = 1 - (1 - p) / upgrade`). `S = D x abs` is the shield
//!    part, `H = D - S` bleeds through to the location roll (M: 20 percent).
//! 3. Shield crew law, only while the struck pool holds shields, the ordnance
//!    has `damageThreshold > 0` and `abs < 1`, with `e = S - threshold > 0`:
//!    `loss = shieldCrewModifier x crew x e / 100 + min(e, 1)` on the unit's
//!    **current** crew, or with `saneCrewLossMethod` and crew above 100
//!    `shieldCrewModifier x e + min(e, 1)`; capped at `e` (M, both branches).
//! 4. Shields lose `S`; what they could not hold is added to `H` (M).
//! 5. `H` goes to one rolled location (S): hull, crew or one of five systems.
//!    Hull: damage. Crew: `hullCrewModifier x crew x H / 100 + min(H, 1)` and
//!    no hull damage (M). A system: its hit points fall by `H` and the hull
//!    takes nothing until it dies; on death the overflow goes to the hull and
//!    the crew loses `<system>CrewLoss x crew / 100 + 1` (M).
//!
//! Location roll (S for the order, weights from the unit's `*HitPercent`):
//! engines, life support, weapons, shield generator, sensors, crew, else hull.
//! A dead or switched-off system, and crew on a unit with no crew pool, weighs
//! 0 and its weight is spread over the live ones in proportion (the engine
//! renormalises to 100; the exact spreading rule was not re-checked). A unit
//! with no `*HitPercent` at all has only hull weight and draws nothing. A
//! system with no `*HitPoints` is not a target. The roll is a uniform value in
//! 0 to 99.99 (the engine's resolution is not measured).
//!
//! Known deviation: with `cfgFACING_WEIGHT` above 0 the engine takes 20
//! percent of the location weight from the distance of the hit point to each
//! system's `*TargetHardpoints` (S). The sim has no hardpoint positions of the
//! target and hits carry the struck point only as `at`, so the blend is
//! omitted: the weights are the ODF percentages alone. The keys are read and
//! digested (`CfgRules`).
//!
//! The model is on per weapon (`apply`) and per unit (`step`) by the same
//! feature bit; per-definition overrides that disagree are not supported.
//! Systems killed in combat stay off until the unit is derelict-and-recrewed
//! (a bench `Heal` mends the points, not the switches).
//!
//! Per tick, while life support is switched off or dead: `lifeSupportLoss x
//! team modifier x crew x dt / 100 + dt` crew, when the adjusted rate is
//! positive. The flat loss of one per second is independent of research.
//!
//! Derelict latch (S): after every crew change a unit with max crew above 0
//! and crew under 1 either gains 10 (flagged immortal by script and not
//! `ButItCanBeDerelicted`) or latches: crew 0, every system off, shields 0,
//! and no further crew loss. Crew at 1 or more clears the latch. Timed
//! takeover (destroyed) and the derelict owner/boarding rules are not here.
//! Armada I runs the same latch on a crew write and on a boarding loss (its
//! `CheckDerelict`, S; M on the original), with its single health pool emptied
//! in place of the shields ([`a1_empty_health`]).

use sta_content::{ContentDb, UnitDef, WeaponDef};
use sta_core::{EntityId, Fixed, TICK_HZ};

use super::damage::{SubsystemRow, Subsystems};
use crate::switches::SwitchTable;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity};
use crate::Rng;

/// What a hit may change besides the entities.
pub(crate) struct Ctx<'a> {
    pub upgrades: &'a crate::ship_upgrades::ShipUpgrades,
    pub subsystems: &'a mut Subsystems,
    pub rng: &'a mut Rng,
    pub switches: &'a SwitchTable,
    /// Planet population rows (SIM-30): a hit's hull damage on one costs people.
    pub colonies: &'a mut crate::colony::Colonies,
}

/// System indices follow `UnitDef::system_hit_points`.
const ENGINES: usize = 0;
const WEAPONS: usize = 1;
const SHIELDS: usize = 2;
const LIFE_SUPPORT: usize = 3;
/// The engine's roll order: engines, life support, weapons, shield generator, sensors.
const ROLL_ORDER: [usize; 5] = [ENGINES, LIFE_SUPPORT, WEAPONS, 2, 4];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Spot {
    System(usize),
    Crew,
    Hull,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum A1Location {
    System(usize),
    Hull,
    Critical,
}

/// Saturating `a x b` for non-negative quantities.
pub(super) fn mul(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(((i128::from(a.to_bits()) * i128::from(b.to_bits())) >> 32).clamp(0, i128::from(i64::MAX)) as i64)
}

/// `rate x base / 100`.
fn percent_of(rate: Fixed, base: Fixed) -> Fixed {
    Fixed::from_bits(mul(rate, base).to_bits() / 100)
}

fn system_dead(def: &UnitDef, row: &SubsystemRow, n: usize) -> bool {
    let hp = def.system_hit_points[n];
    hp > Fixed::ZERO && row.damage[n] >= hp.to_bits()
}

pub(super) fn system_off(t: &Entity, row: &SubsystemRow, n: usize) -> bool {
    match n {
        ENGINES => t.flags.contains(UnitFlags::ENGINES_OFF),
        WEAPONS => t.flags.contains(UnitFlags::WEAPONS_OFF),
        _ => row.off & (1 << n) != 0,
    }
}

pub(super) fn switch_system(t: &mut Entity, row: &mut SubsystemRow, n: usize, on: bool) {
    match n {
        ENGINES => t.flags = t.flags.with(UnitFlags::ENGINES_OFF, !on),
        WEAPONS => t.flags = t.flags.with(UnitFlags::WEAPONS_OFF, !on),
        _ if on => row.off &= !(1 << n),
        _ => row.off |= 1 << n,
    }
}

fn set_off(t: &mut Entity, ctx: &mut Ctx, n: usize) {
    ctx.subsystems.edit(t.id, |row| switch_system(t, row, n, false));
}

/// `D +- variance`, uniform, never below 0. No draw without a variance.
pub(super) fn varied(damage: Fixed, variance: Fixed, rng: &mut Rng) -> Fixed {
    if variance <= Fixed::ZERO {
        return damage;
    }
    let r = (rng.next_u64() % 2001) as i64 - 1000;
    let frac = Fixed::from_bits((r << 32) / 1000);
    (damage + variance * frac).max(Fixed::ZERO)
}

/// Where the part of a hit that reached the hull goes.
fn locate(t: &Entity, def: &UnitDef, row: &SubsystemRow, rng: &mut Rng) -> Spot {
    let k = &def.casualty;
    let has_crew = t.crew.is_some_and(|[_, max]| max > Fixed::ZERO) && !row.derelict;
    let mut w = [Fixed::ZERO; 6];
    let (mut total, mut freed) = (Fixed::ZERO, Fixed::ZERO);
    #[allow(clippy::needless_range_loop)] // `n` also indexes the definition and the row
    for n in 0..5 {
        total = total + k.system_hit_percent[n];
        let usable = def.system_hit_points[n] > Fixed::ZERO && !system_dead(def, row, n) && !system_off(t, row, n);
        if usable {
            w[n] = k.system_hit_percent[n];
        } else {
            freed = freed + k.system_hit_percent[n];
        }
    }
    total = total + k.crew_hit_percent;
    if has_crew {
        w[5] = k.crew_hit_percent;
    } else {
        freed = freed + k.crew_hit_percent;
    }
    let hull = k.hull_hit_percent.unwrap_or_else(|| (Fixed::from_int(100) - total).max(Fixed::ZERO));
    let live = total - freed + hull;
    if total - freed <= Fixed::ZERO {
        return Spot::Hull;
    }
    // Always scaled so the live weights and the hull make 100 (the roll is over 0..100).
    if live > Fixed::ZERO && live != Fixed::from_int(100) {
        let factor = Fixed::from_int(100) / live;
        for x in &mut w {
            *x = mul(*x, factor);
        }
    }
    let r = Fixed::from_bits((((rng.next_u64() % 10_000) as i64) << 32) / 100);
    let mut cum = Fixed::ZERO;
    for n in ROLL_ORDER {
        cum = cum + w[n];
        if r < cum {
            return Spot::System(n);
        }
    }
    cum = cum + w[5];
    if r < cum { Spot::Crew } else { Spot::Hull }
}

/// Armada I rolls over the authored system and hull shares. The remaining
/// share is critical. A destroyed system's share moves to surviving systems,
/// or to the critical location when no system is able to take it (static).
pub(super) fn a1_locate(t: &Entity, def: &UnitDef, subsystems: &super::damage::Subsystems, rng: &mut Rng) -> A1Location {
    let row = subsystems.get(t.id).unwrap_or_default();
    let disabled = subsystems.a1_recovery(t.id).damage_disabled;
    let live = |n| def.system_hit_points[n] > Fixed::ZERO && !system_dead(def, &row, n) && disabled & (1 << n) == 0;
    let can_share = |n| live(n) && !row.derelict && !system_off(t, &row, n);
    let recipients = ROLL_ORDER.iter().filter(|&&n| can_share(n)).count();
    let freed = ROLL_ORDER.iter().filter(|&&n| !live(n))
        .fold(Fixed::ZERO, |sum, &n| sum + def.casualty.system_hit_percent[n]);
    let extra = freed / Fixed::from_int(recipients as i32);
    let mut roll = Fixed::from_int((rng.next_u64() % 100) as i32);
    for n in ROLL_ORDER.into_iter().filter(|&n| live(n)) {
        roll = roll - def.casualty.system_hit_percent[n];
        if can_share(n) {
            roll = roll - extra;
        }
        if roll < Fixed::ZERO {
            return A1Location::System(n);
        }
    }
    if roll < def.casualty.hull_hit_percent.unwrap_or(Fixed::ZERO) {
        A1Location::Hull
    } else {
        A1Location::Critical
    }
}

/// A whole-point Armada I system hit. When it destroys the subsystem,
/// the system is disabled and its authored crew casualties apply.
fn armada_one_system_hit(t: &mut Entity, def: &UnitDef, db: &ContentDb, ctx: &mut Ctx, n: usize, damage: Fixed) -> bool {
    let h = Fixed::from_int((damage.to_bits() >> 32).min(i64::from(i32::MAX)) as i32);
    let hp = def.system_hit_points[n];
    if h <= Fixed::ZERO {
        return false;
    }
    let old = ctx.subsystems.get(t.id).unwrap_or_default();
    let next = (Fixed::from_bits(old.damage[n]) + h).min(hp);
    ctx.subsystems.edit(t.id, |r| r.damage[n] = next.to_bits());
    if next >= hp {
        // Scripted destruction can switch off a zero-HP system. It has
        // no points to repair, so only real damage starts a recovery timer.
        if hp > Fixed::ZERO && super::damage::a1_health(t, def, db) {
            let mut progress = ctx.subsystems.a1_recovery(t.id);
            progress.remaining[n] = Fixed::ONE;
            if !system_off(t, &old, n) {
                progress.damage_disabled |= 1 << n;
            }
            ctx.subsystems.set_a1_recovery(t.id, progress);
        }
        set_off(t, ctx, n);
        let crew = t.crew.map_or(Fixed::ZERO, |crew| crew[0]);
        kill_crew(t, ctx, percent_of(def.casualty.system_crew_loss[n], crew) + Fixed::ONE)
    } else {
        false
    }
}

impl crate::Sim {
    /// Armada I DLL mission calls hit a specified location for 100,000
    /// damage with the shield-bypass flag. Critical hits and engine damage
    /// honor CraftCannotDie (read from the executable, static).
    pub(crate) fn a1_script_destroy(&mut self, id: sta_core::EntityId, system: Option<crate::command::Subsystem>) -> bool {
        use crate::command::Subsystem;
        let Some(db) = self.content.as_deref().filter(|db| db.profile() == sta_content::Profile::Sta1Classic) else { return false };
        let Some(unit) = self.units.get_mut(id).filter(|unit| {
            matches!(unit.kind, crate::world::EntityKind::Craft | crate::world::EntityKind::Station)
                && !unit.flags.contains(UnitFlags::DYING)
        }) else { return true };
        if unit.flags.contains(UnitFlags::IMMORTAL) && matches!(system, None | Some(Subsystem::Engines)) {
            return true;
        }
        let Some(system) = system else {
            return self.kill_by_damage(id);
        };
        let Some(def) = db.unit(unit.def) else { return false };
        let latched = armada_one_system_hit(unit, def, db, &mut Ctx {
            upgrades: &Default::default(),
            subsystems: &mut self.subsystems,
            rng: &mut self.rng,
            switches: &self.switches,
            colonies: &mut self.colonies,
        }, super::damage::system(system), Fixed::from_int(100_000));
        if latched {
            a1_empty_health(unit);
            self.a1_drop_attacks_on(id);
        }
        true
    }
}

/// `KillCrew`: ignored on a derelict and on a unit with no crew capacity;
/// then the derelict check.
/// True when this loss latched the unit derelict.
pub(crate) fn kill_crew(t: &mut Entity, ctx: &mut Ctx, loss: Fixed) -> bool {
    let Some([now, max]) = t.crew else { return false };
    if max <= Fixed::ZERO || loss <= Fixed::ZERO || ctx.subsystems.get(t.id).is_some_and(|r| r.derelict) {
        return false;
    }
    t.crew = Some([now - loss, max]);
    check_derelict(t, ctx)
}

/// `CheckDerelict`: crew under 1 with a crew capacity latches the unit
/// derelict (or, when script-immortal and not derelictable, gives 10 crew).
/// True when the unit was not derelict before.
pub(crate) fn check_derelict(t: &mut Entity, ctx: &mut Ctx) -> bool {
    let Some([now, max]) = t.crew else { return false };
    if max <= Fixed::ZERO || now >= Fixed::ONE {
        return false;
    }
    if t.flags.contains(UnitFlags::IMMORTAL) && !ctx.switches.get(t.id).derelict_ok {
        t.crew = Some([(now.max(Fixed::ZERO) + Fixed::from_int(10)).min(max), max]);
        return false;
    }
    let was = ctx.subsystems.get(t.id).is_some_and(|r| r.derelict);
    t.crew = Some([Fixed::ZERO, max]);
    t.shields.now = [Fixed::ZERO; 4];
    t.flags = t.flags.with(UnitFlags::ENGINES_OFF, true).with(UnitFlags::WEAPONS_OFF, true);
    ctx.subsystems.edit(t.id, |r| {
        r.derelict = true;
        r.off |= 0b1_1100;
    });
    !was
}

/// Health 0 on Armada I's single pool (`a1_compat`, held in the hull). The original keeps a
/// derelict at health 0 alive until a hit rolls the critical location ([`a1_derelict_hit`]).
/// The sim's alive test is a hull above 0, so the smallest positive value stands for 0.
pub(crate) const A1_HEALTH_ZERO: Fixed = Fixed::from_bits(1);

/// Armada I: latching a unit derelict empties its health pool, as it empties the shields of an
/// Armada II unit (measured: health 0 at the latch, whatever it was; no regeneration while
/// derelict; re-crewed, the health regenerates from where it is).
pub(crate) fn a1_empty_health(t: &mut Entity) {
    if t.hull[0] > Fixed::ZERO {
        t.hull[0] = A1_HEALTH_ZERO;
    }
}

/// One hit on an Armada I derelict (read from the executable, static; measured on the original
/// through its own roll and damage routines on a mission's derelict stations and ships: only
/// the critical location destroys, and a destroyed system's share goes to it).
/// The health pool takes `SHIELD_DAMAGE_PROTECTION` of the hit while it holds
/// anything, and never kills. The rest goes to one rolled location: a d100 against the
/// systems' `*HitPercent` and `hullHitPercent`; what they leave of 100 is the critical
/// location, which destroys the unit. A destroyed system's share is left to the critical
/// location (no system of a derelict is on to take it over). The hull location costs crew,
/// of which a derelict has none. Systems and the critical location take whole points.
///
/// Returns what the pool lost and whether the hit destroys the unit.
pub(crate) fn a1_derelict_hit(t: &mut Entity, def: &UnitDef, db: &ContentDb, ctx: &mut Ctx, damage: Fixed) -> (Fixed, bool) {
    let protection = db.rules().cfg.shield_damage_protection.unwrap_or(Fixed::ONE).max(Fixed::ZERO).min(Fixed::ONE);
    let absorbed = mul(damage, protection).min((t.hull[0] - A1_HEALTH_ZERO).max(Fixed::ZERO));
    t.hull[0] = t.hull[0] - absorbed;
    let through = damage - absorbed;
    if through <= Fixed::ZERO {
        return (absorbed, false);
    }
    let k = &def.casualty;
    let r = Fixed::from_int((ctx.rng.next_u64() % 100) as i32);
    let points = Fixed::from_int((through.to_bits() >> 32) as i32);
    let row = ctx.subsystems.get(t.id).unwrap_or_default();
    let mut cum = Fixed::ZERO;
    for n in ROLL_ORDER {
        if system_dead(def, &row, n) {
            continue;
        }
        cum = cum + k.system_hit_percent[n];
        if r < cum {
            let hp = def.system_hit_points[n];
            if hp > Fixed::ZERO && points > Fixed::ZERO {
                ctx.subsystems.edit(t.id, |row| row.damage[n] = row.damage[n].saturating_add(points.to_bits()).min(hp.to_bits()));
            }
            return (absorbed, false);
        }
    }
    cum = cum + k.hull_hit_percent.unwrap_or(Fixed::ZERO);
    (absorbed, r >= cum && points > Fixed::ZERO)
}

/// Crew back to 1 or more clears the latch and switches the systems on again,
/// except those that are dead.
pub(crate) fn clear_derelict(t: &mut Entity, def: &UnitDef, ctx: &mut Ctx) {
    let row = ctx.subsystems.get(t.id).unwrap_or_default();
    let damaged_off = ctx.subsystems.a1_recovery(t.id).damage_disabled;
    let dead = |n| system_dead(def, &row, n) || damaged_off & (1 << n) != 0;
    t.flags = t.flags.with(UnitFlags::ENGINES_OFF, dead(ENGINES)).with(UnitFlags::WEAPONS_OFF, dead(WEAPONS));
    ctx.subsystems.edit(t.id, |r| {
        r.derelict = false;
        r.off = (2..5).filter(|n| dead(*n)).fold(0, |bits, n| bits | 1 << n);
    });
}

/// One hit under the casualty model; returns the shield and hull damage it
/// really did and whether it emptied the pool.
#[allow(clippy::too_many_arguments)]
pub(super) fn hit(t: &mut Entity, def: &UnitDef, w: &WeaponDef, db: &ContentDb, ctx: &mut Ctx, pool: usize, damage: Fixed, variance_multiplier: Fixed, channels: Option<super::damage::DamageChannels>) -> (Fixed, Fixed, bool) {
    // SIM-73 `weapon_target_damage`: the target's own variance row.
    let variance = if db.weapon_features(w).weapon_target_damage { super::hit_roll::variance_for(db, w, t) } else { w.damage_variance };
    let d = varied(damage, variance * variance_multiplier, ctx.rng);
    resolve_after_variance(t, def, db, ctx, pool, d, w.crew_loss.unwrap_or_default(), channels)
}

/// Armada I allocates the shield-protected part to its one health pool and
/// rolls one location for the remainder. System and critical hits carry the
/// fractional damage to the next such hit. Only a critical location can kill
/// a craft or station (read from the executable, static).
pub(crate) fn armada_one_hit(
    t: &mut Entity, def: &UnitDef, weapon: Option<&WeaponDef>, db: &ContentDb, ctx: &mut Ctx,
    raw_damage: Fixed, rule: Option<super::damage::ImpactRule>,
) -> Fixed {
    use super::damage::ImpactRule;

    let damage = if matches!(rule, Some(ImpactRule::A1Beam(_))) {
        raw_damage
    } else {
        let variance = weapon.map_or(Fixed::ZERO, |w| w.damage_variance);
        let multiplier = rule.map_or(Fixed::ONE, ImpactRule::variance_multiplier);
        varied(raw_damage, variance * multiplier, ctx.rng)
    };
    if damage <= Fixed::ZERO {
        return Fixed::ZERO;
    }
    let location = match rule {
        Some(ImpactRule::A1Beam(location)) => location,
        _ => a1_locate(t, def, ctx.subsystems, ctx.rng),
    };
    let law = weapon.and_then(|w| w.crew_loss).unwrap_or_default();
    let protection = db.rules().cfg.shield_damage_protection.unwrap_or(Fixed::ONE).clamp(Fixed::ZERO, Fixed::ONE);
    let shield_damage = if weapon.is_some_and(|w| w.base.ignore_shield == Some(true)) {
        Fixed::ZERO
    } else {
        mul(damage, protection)
    };
    let health_before = t.hull[0];
    if health_before > A1_HEALTH_ZERO && law.threshold > Fixed::ZERO && shield_damage > law.threshold {
        let excess = shield_damage - law.threshold;
        let crew = t.crew.map_or(Fixed::ZERO, |crew| crew[0]);
        if kill_crew(t, ctx, percent_of(mul(law.shield, crew), excess) + excess.min(Fixed::ONE)) {
            a1_empty_health(t);
        }
    }
    let health = if t.hull[0] == A1_HEALTH_ZERO { Fixed::ZERO } else { t.hull[0] };
    let absorbed = shield_damage.min(health);
    t.hull[0] = (t.hull[0] - absorbed).max(A1_HEALTH_ZERO);
    let residual = damage - absorbed;
    let critical = match location {
        A1Location::Hull => {
            let crew = t.crew.map_or(Fixed::ZERO, |crew| crew[0]);
            if kill_crew(t, ctx, percent_of(mul(law.hull, crew), residual) + residual.min(Fixed::ONE)) {
                a1_empty_health(t);
            }
            false
        }
        A1Location::System(n) => {
            let points = ctx.subsystems.a1_whole_damage(t.id, residual);
            let protected = n == ENGINES && t.flags.contains(UnitFlags::IMMORTAL);
            if points > Fixed::ZERO && !protected && armada_one_system_hit(t, def, db, ctx, n, points) {
                a1_empty_health(t);
            }
            false
        }
        A1Location::Critical => ctx.subsystems.a1_whole_damage(t.id, residual) > Fixed::ZERO,
    };
    if critical && !t.flags.contains(UnitFlags::IMMORTAL) {
        t.hull[0] = Fixed::ZERO;
    }
    health_before - t.hull[0]
}

fn drain_life_support(t: &mut Entity, def: &UnitDef, ctx: &mut Ctx, now: Fixed, dt: Fixed, profile: sta_content::Profile) {
    let rate = def.casualty.life_support_loss * ctx.upgrades.multiplier(t.owner, crate::ship_upgrades::Effect::LifeSupport);
    if rate > Fixed::ZERO || profile == sta_content::Profile::Native {
        let loss = percent_of(mul(rate, dt), now) + dt.min(Fixed::ONE);
        if kill_crew(t, ctx, loss) && profile == sta_content::Profile::Sta1Classic && t.shields.max == Fixed::ZERO {
            a1_empty_health(t);
        }
    }
}

/// [`hit`] after the variance draw: `d` damage with the crew law `lc`. Nebula
/// damage (SIM-75) enters here with the nebula's own crew-law keys.
pub(crate) fn after_variance(t: &mut Entity, def: &UnitDef, db: &ContentDb, ctx: &mut Ctx, pool: usize, d: Fixed, lc: sta_content::OrdnanceCrewLoss) -> (Fixed, Fixed, bool) {
    resolve_after_variance(t, def, db, ctx, pool, d, lc, None)
}

#[allow(clippy::too_many_arguments, reason = "weapons and hazards share casualty resolution but supply distinct impact rules")]
fn resolve_after_variance(t: &mut Entity, def: &UnitDef, db: &ContentDb, ctx: &mut Ctx, pool: usize, d: Fixed, lc: sta_content::OrdnanceCrewLoss, channels: Option<super::damage::DamageChannels>) -> (Fixed, Fixed, bool) {
    let d = channels.map_or(d, |rule| rule.incoming(d));
    let k = &def.casualty;
    let protection = k.shield_protection.or(db.rules().cfg.shield_damage_protection).unwrap_or(Fixed::ONE).max(Fixed::ZERO).min(Fixed::ONE);
    let absorption = ctx.upgrades.multiplier(t.owner, crate::ship_upgrades::Effect::ShieldAbsorption);
    let protection = if absorption == Fixed::ZERO && protection < Fixed::ONE {
        Fixed::ZERO
    } else {
        (Fixed::ONE - (Fixed::ONE - protection) / absorption).max(Fixed::ZERO)
    };
    let s_part = mul(d, protection);
    let mut h = d - s_part;
    let held = t.shields.now[pool];
    if held > Fixed::ZERO && lc.threshold > Fixed::ZERO && protection < Fixed::ONE {
        let e = s_part - lc.threshold;
        if e > Fixed::ZERO {
            let crew = t.crew.map_or(Fixed::ZERO, |c| c[0]);
            let by_points = def.sane_crew_loss && crew > Fixed::from_int(100);
            let law = if by_points { mul(lc.shield, e) } else { percent_of(mul(lc.shield, crew), e) };
            kill_crew(t, ctx, (law + e.min(Fixed::ONE)).min(e));
        }
    }
    // Re-read: the crew law may have latched the unit derelict and zeroed them.
    let held = t.shields.now[pool];
    let taken = s_part.min(held);
    t.shields.now[pool] = held - taken;
    h = h + (s_part - taken);
    h = channels.map_or(h, |rule| rule.hull(h));
    let down = taken > Fixed::ZERO && t.shields.now[pool] == Fixed::ZERO;
    let mut hull = Fixed::ZERO;
    if h > Fixed::ZERO {
        let row = ctx.subsystems.get(t.id).unwrap_or_default();
        let crew = t.crew.map_or(Fixed::ZERO, |c| c[0]);
        match locate(t, def, &row, ctx.rng) {
            Spot::Hull => hull = h,
            Spot::Crew => {
                kill_crew(t, ctx, percent_of(mul(lc.hull, crew), h) + h.min(Fixed::ONE));
            }
            Spot::System(ENGINES) if db.profile() == sta_content::Profile::Sta2Classic
                && super::damage::protects_engines(t, ctx.switches) => {}
            Spot::System(n) => {
                let hp = def.system_hit_points[n];
                let now = Fixed::from_bits(row.damage[n]) + h;
                if now < hp {
                    ctx.subsystems.edit(t.id, |r| r.damage[n] = now.to_bits());
                } else {
                    ctx.subsystems.edit(t.id, |r| r.damage[n] = hp.to_bits());
                    set_off(t, ctx, n);
                    hull = now - hp;
                    kill_crew(t, ctx, percent_of(k.system_crew_loss[n], crew) + Fixed::ONE);
                }
            }
        }
    }
    (taken, hull, down)
}

/// Armada I performs onboard system repair before its life-support drain.
pub(crate) fn step_a1_recovery(units: &mut Entities, db: &ContentDb, subsystems: &mut super::damage::Subsystems, specials: &crate::specials::Specials, tick: sta_core::Tick) {
    if db.profile() != sta_content::Profile::Sta1Classic {
        return;
    }
    for (id, row) in subsystems.to_rows() {
        if !row.damage.iter().any(|&damage| damage > 0) {
            continue;
        }
        let Some(t) = units.get_mut(id).filter(|u| u.hull[0] > Fixed::ZERO) else { continue };
        let Some(def) = db.unit(t.def).filter(|d| super::damage::a1_health(t, d, db)) else { continue };
        let holds = if specials.stasis(id, tick) {
            0b1_1111
        } else {
            (u8::from(specials.engines_held(id, tick)) << ENGINES)
                | (u8::from(specials.shields_held(id, tick)) << SHIELDS)
        };
        super::a1_recovery::step(t, def, db, subsystems, row, holds);
    }
}

/// Once per tick: the life-support drain and the derelict latch's upkeep.
pub(crate) fn step(units: &mut Entities, db: &ContentDb, ctx: &mut Ctx) {
    let dt = Fixed::ONE / Fixed::from_int(TICK_HZ as i32);
    let ids: Vec<(EntityId, SubsystemRow)> = ctx.subsystems.to_rows();
    for (id, row) in ids {
        let Some(t) = units.get_mut(id).filter(|t| t.hull[0] > Fixed::ZERO) else { continue };
        let Some(def) = db.unit(t.def).filter(|d| db.unit_features(d).crew_loss_on_hit) else { continue };
        let Some([now, max]) = t.crew else { continue };
        if row.derelict {
            t.shields.now = [Fixed::ZERO; 4];
            if max > Fixed::ZERO && now >= Fixed::ONE {
                clear_derelict(t, def, ctx);
            }
        } else if system_off(t, &row, LIFE_SUPPORT) || system_dead(def, &row, LIFE_SUPPORT) {
            drain_life_support(t, def, ctx, now, dt, db.profile());
        }
    }
}

/// SIM-75: the same drain for units whose life support a nebula switches off
/// this tick (`ids` ascending), unless [`step`] already drained them.
pub(crate) fn nebula_life_support(units: &mut Entities, db: &ContentDb, ctx: &mut Ctx, ids: &[EntityId]) {
    let dt = Fixed::ONE / Fixed::from_int(TICK_HZ as i32);
    for &id in ids {
        let Some(t) = units.get_mut(id).filter(|t| t.hull[0] > Fixed::ZERO) else { continue };
        let Some(def) = db.unit(t.def).filter(|d| db.unit_features(d).crew_loss_on_hit) else { continue };
        let Some([now, _]) = t.crew else { continue };
        let row = ctx.subsystems.get(id).unwrap_or_default();
        if row.derelict || system_off(t, &row, LIFE_SUPPORT) || system_dead(def, &row, LIFE_SUPPORT) {
            continue;
        }
        drain_life_support(t, def, ctx, now, dt, db.profile());
    }
}
