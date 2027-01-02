//! Damage (SIM-05): applies the `Hit`s the weapons emitted this tick.
//!
//! - Shields take a hit first: the facing it struck with directional shields,
//!   the single pool otherwise. What the shield cannot absorb goes to the hull.
//! - [`apply`] rewrites each `Hit` in place so `shield` and `hull` are the
//!   damage each really took (weapons emit the raw damage as `hull`), and
//!   follows it with `ShieldsDown { facing }` when that hit emptied a pool.
//! - A hull at zero destroys the entity at the end of the tick's hits. The
//!   killer is the `by` of the first lethal `Hit`; kills are returned in that
//!   order, for `Sim::despawn` (`Destroyed`, removal). Later hits that tick on
//!   a unit already dead do no damage.
//! - [`recharge`] gives each unheld pool its definition's `recharge` per tick
//!   (capped at `max`), before the tick's hits. Stock A2 holds an emptied pool
//!   for `shieldDelay` after the last hit while empty (measured).
//!
//! - Planets with a population row (SIM-30): the hull damage of a hit becomes
//!   population loss (`0.1 x damage`) and the hull is untouched, hit by hit.
//!
//! - Crew (SIM-39, `Features::crew_loss_on_hit`): the engine's casualty model
//!   (damage variance, shield protection, one location roll per hit, system
//!   hit points, crew loss, life-support drain, derelict latch) is
//!   [`super::casualty`]; without the feature a hit is shields, then hull.
//!
//! - Mission edits (SIM-55): [`Sim::edit_shield_percent`] and
//!   [`Sim::edit_max_shields`] write the shield pools, [`Subsystems`] keeps the
//!   switches and damage points of the shield generator, life support and
//!   sensors (the engines and weapons switches stay unit flags), and damage
//!   points of all five systems.
//!
//! Shields, hull and crew live on the entity, so snapshots and the digest
//! already cover them; [`Subsystems`] is the one state of its own.
//!
//! A switched-off or destroyed shield generator stops the recharge; in STA64's own profile it
//! also drops the pools (UI-47), while the Armada II family keeps them absorbing (read from the
//! executables, static). The Armada II family also regenerates hulls passively ([`recharge`]).
//! Armada I's hull recharge also reads generator damage (SIM-68).
//! Other subsystem combat consequences remain incomplete; recording a switch alone does not
//! establish parity for destroyed generators, life support or sensors.
//! Systems damage from hits (weapons or engines offline below a hull
//! threshold) is not modelled either.

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, PlayerId, Tick, TICK_HZ};

use super::rules::{CannotDieRules, an_unplaced_hit_drains_every_sector, generator_off_empties_shields};
use super::system_rules::{Regeneration, ScriptSystemDamage, the_first_mended_point_revives};
use crate::command::Subsystem;
use crate::event::SimEvent;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind, Fnv, Table};
use crate::Sim;

/// Empty shield pools held until an absolute tick (exclusive), by unit and facing.
/// A zero entry has no hold; inactive rows are removed before hashing or saving.
#[derive(Debug, Clone, Default)]
pub(crate) struct ZeroShieldHolds {
    rows: Table<[Tick; 4]>,
}

impl ZeroShieldHolds {
    pub(crate) fn is_empty(&self) -> bool { self.rows.is_empty() }
    pub(crate) fn remove(&mut self, id: EntityId) { self.rows.remove(id); }
    pub(crate) fn until(&self, id: EntityId, pool: usize) -> Tick {
        self.rows.get(id).map_or(0, |r| r[pool])
    }
    pub(crate) fn hold(&mut self, id: EntityId, pool: usize, until: Tick) {
        let mut row = self.rows.get(id).copied().unwrap_or([0; 4]);
        row[pool] = row[pool].max(until);
        self.rows.insert(id, row);
    }
    /// Sets a pool's end tick, earlier or later; an end at or before now is no hold.
    pub(crate) fn set(&mut self, id: EntityId, pool: usize, until: Tick) {
        let mut row = self.rows.get(id).copied().unwrap_or([0; 4]);
        row[pool] = until;
        if row == [0; 4] { self.rows.remove(id); } else { self.rows.insert(id, row); }
    }
    pub(crate) fn clear_pool(&mut self, id: EntityId, pool: usize) {
        let Some(mut row) = self.rows.get(id).copied() else { return };
        row[pool] = 0;
        if row == [0; 4] { self.rows.remove(id); } else { self.rows.insert(id, row); }
    }
    pub(crate) fn to_rows(&self) -> Vec<(EntityId, [Tick; 4])> {
        let ZeroShieldHolds { rows } = self;
        rows.iter().map(|(id, r)| (id, *r)).collect()
    }
    pub(crate) fn from_rows(rows: Vec<(EntityId, [Tick; 4])>, tick: Tick, units: &Entities, db: Option<&ContentDb>) -> Option<Self> {
        let valid = rows.iter().all(|(id, row)| {
            let Some(u) = units.get(*id) else { return false };
            let Some(def) = db.and_then(|db| db.unit(u.def)) else { return false };
            let enabled = db.is_some_and(|db| db.unit_features(def).shield_zero_hold);
            let pools = if u.shields.directional { 4 } else { 1 };
            // The step increments its tick after damage. A one-tick hold can
            // therefore have `until == tick` in a valid end-of-step snapshot.
            enabled && matches!(u.kind, EntityKind::Craft | EntityKind::Station) && row[..pools].iter().any(|&t| t >= tick && t != 0)
                && row[..pools].iter().all(|&t| t == 0 || t >= tick)
                && row[pools..].iter().all(|&t| t == 0)
        });
        valid.then(|| Table::from_rows(rows)).flatten().map(|rows| Self { rows })
    }
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("shield-zero-holds-v1");
        h.u64(self.rows.len() as u64);
        for (id, row) in self.rows.iter() {
            h.u64(id.0 as u64);
            for until in row { h.u64(*until); }
        }
    }
}

/// Spend one authored recharge budget across depleted, unheld sectors.
/// Redistribute a nearly full sector's surplus. Each pass exhausts the
/// budget or fills at least one pool, so this takes at most four passes.
fn recharge_facings(now: &mut [Fixed; 4], caps: [Fixed; 4], held: [bool; 4], rate: Fixed) {
    let mut left = rate.to_bits();
    while left > 0 {
        let mut count = (0..4).filter(|&i| !held[i] && now[i] < caps[i]).count() as i64;
        if count == 0 { break; }
        let mut budget = left;
        for i in 0..4 {
            if held[i] || now[i] >= caps[i] { continue; }
            let share = budget / count;
            let gain = share.min((caps[i] - now[i]).to_bits());
            now[i] = now[i] + Fixed::from_bits(gain);
            left -= gain;
            budget -= share;
            count -= 1;
        }
    }
}

#[test]
fn authored_recharge_shares_the_budget_and_redistributes_surplus() {
    let caps = [10, 0, 10, 10].map(Fixed::from_int);
    let mut now = [9, 0, 1, 1].map(Fixed::from_int);
    recharge_facings(&mut now, caps, [false; 4], Fixed::from_int(9));
    assert_eq!(now, [10, 0, 5, 5].map(Fixed::from_int));
    recharge_facings(&mut now, caps, [false, false, true, false], Fixed::from_int(12));
    assert_eq!(now, [10, 0, 5, 10].map(Fixed::from_int));
}

/// Recharge every unit's shields by its definition's rate. A station under construction has none yet: the
/// originals make the building when it is finished (read from the executables, static).
#[allow(clippy::too_many_arguments)] // separate system state borrowed by the tick
pub(crate) fn recharge(units: &mut Entities, db: &ContentDb, switches: &crate::switches::SwitchTable, subsystems: &Subsystems, transports: &mut super::boarding::Transports, holds: &mut ZeroShieldHolds, tick: Tick, specials: &crate::specials::Specials, returns: &crate::nebula::NebulaShields) {
    for u in units.iter_mut().filter(|u| !u.is_unfinished()) {
        let pools = if u.shields.directional { 4 } else { 1 };
        let mut held = [false; 4];
        #[allow(clippy::needless_range_loop)] // `pool` addresses the parallel per-pool arrays
        for pool in 0..pools {
            let until = holds.until(u.id, pool);
            if until > tick && u.shields.now[pool] == Fixed::ZERO {
                held[pool] = true;
            } else if until != 0 {
                holds.clear_pool(u.id, pool);
            }
        }
        let hull_too = Regeneration::of(db.profile()) == Regeneration::HullAndShields;
        if hull_too && (held.contains(&true) || transports.shields_held(u.id))
            && (returns.generator_off(u.id) || !shield_delay_counts(u, db, switches, subsystems, specials, tick)) {
            // The wait is a countdown that stands still while the shields cannot regenerate: an
            // end tick pushed on by one for every such tick.
            for pool in (0..pools).filter(|&p| held[p]) {
                holds.hold(u.id, pool, holds.until(u.id, pool).saturating_add(1));
            }
            transports.pause_target_hold(u.id);
        }
        if hull_too && !specials.update_skipped(db.profile(), u.id, tick) {
            regenerate_hull(u, db, switches, subsystems);
        }
        if specials.stasis(u.id, tick) || specials.shields_held(u.id, tick) {
            continue;
        }
        let generator_off = subsystems.get(u.id).is_some_and(|r| r.off & (1 << system(Subsystem::Shields)) != 0);
        if hull_too {
            let generator = system(Subsystem::Shields);
            let def = db.unit(u.def);
            let hp = def.map_or(Fixed::ZERO, |d| d.system_hit_points[generator]);
            let destroyed = hp > Fixed::ZERO && subsystems.get(u.id).is_some_and(|r| r.damage[generator] >= hp.to_bits());
            let absent = def.is_some_and(|d| d.shield_generator_absent);
            if !u.shields.armour && (generator_off || absent || destroyed) {
                continue;
            }
        } else if !u.shields.armour && generator_off {
            // STA64's own profile holds disabled shields at zero, even after loading an older
            // snapshot which stored the off bit alongside charged pools, or when a script tried
            // to refill a disabled generator.
            if generator_off_empties_shields(db.profile()) {
                u.shields.now.fill(Fixed::ZERO);
            }
            continue;
        }
        // `CraftCanRepair(false)` (SIM-58) stops the shields coming back too.
        if u.hull[0] <= Fixed::ZERO || switches.no_repair(u.id) || subsystems.get(u.id).is_some_and(|r| r.derelict) || transports.shields_held(u.id) || returns.held(u.id) {
            continue;
        }
        let Some(def) = db.unit(u.def) else { continue };
        let rate = def.shields.recharge;
        let caps = u.shields.caps();
        if rate <= Fixed::ZERO {
            continue;
        }
        // SIM-68, Armada I (`a1_compat`): the only pool is `maxHealth`, held in the hull. It
        // regenerates at `shieldRate` per second with no delay above zero and waits out the
        // empty-pool hold (both measured on the original), only with the shield generator switched
        // on and not destroyed (read from the executable, static). Native hulls never regenerate;
        // the Armada II family's own hull regeneration is [`regenerate_hull`].
        if db.unit_features(def).a1_compat {
            let row = subsystems.get(u.id).unwrap_or_default();
            let gen_hp = def.system_hit_points[system(Subsystem::Shields)];
            let generator_dead = gen_hp > Fixed::ZERO && row.damage[system(Subsystem::Shields)] >= gen_hp.to_bits();
            let emptied = held[0] && u.hull[0] == super::casualty::A1_HEALTH_ZERO;
            if row.off & (1 << system(Subsystem::Shields)) == 0 && !generator_dead && !emptied && u.hull[0] < u.hull[1] {
                // Guarded so a very large maximum cannot wrap.
                u.hull[0] = if u.hull[1] - u.hull[0] <= rate { u.hull[1] } else { u.hull[0] + rate };
            }
        }
        if u.shields.facing_template.is_some() {
            recharge_facings(&mut u.shields.now, caps, held, rate);
            continue;
        }
        #[allow(clippy::needless_range_loop)] // `pool` addresses the parallel per-pool arrays
        for pool in 0..pools {
            let now = &mut u.shields.now[pool];
            let max = caps[pool];
            if !held[pool] && *now < max {
                *now = (*now + rate).min(max);
            }
        }
    }
}

/// Whether the Armada II family counts a craft's `shieldDelay` wait down this tick (read from the executables,
/// static; every Fleet Operations engine keeps the routine): only where its shields could regenerate, so with
/// the shield generator on, not destroyed and present, the craft not derelict and allowed to repair, its
/// `shieldRate` above zero and its shields below their maximum. The same wait stands behind the empty-pool hold,
/// the return after a shield-disabling nebula or a stock cloak, and a transporter's pulse. A craft in stasis or
/// with its shields held by a special counts as having its generator off (inferred: STA64 switches the
/// regeneration off for both, the routine has no gate of its own for them).
pub(crate) fn shield_delay_counts(u: &Entity, db: &ContentDb, switches: &crate::switches::SwitchTable, subsystems: &Subsystems, specials: &crate::specials::Specials, tick: Tick) -> bool {
    let Some(def) = db.unit(u.def) else { return false };
    let row = subsystems.get(u.id).unwrap_or_default();
    let generator = system(Subsystem::Shields);
    let hp = def.system_hit_points[generator];
    let destroyed = hp > Fixed::ZERO && row.damage[generator] >= hp.to_bits();
    let generator_on = row.off & (1 << generator) == 0 && !destroyed && !def.shield_generator_absent
        && !specials.stasis(u.id, tick) && !specials.shields_held(u.id, tick);
    let below = u.shields.now.iter().zip(u.shields.caps()).take(if u.shields.directional { 4 } else { 1 }).any(|(now, max)| *now < max);
    generator_on && !row.derelict && !switches.no_repair(u.id) && def.shields.recharge > Fixed::ZERO && below
}

/// A class without `healthRate` regenerates hull at this share of its own `shieldRate`, at yards
/// and passively (read from the executables, static; measured on stock Armada II).
pub(crate) const DEFAULT_HEALTH_RATE_SHARE: Fixed = Fixed::from_bits(858_993_459);

/// The Armada II family's passive hull regeneration (read from the executables, static; measured
/// on stock Armada II): every tick a live craft or station that is not exploding, not derelict
/// and allowed to repair gains `healthRate` (absent: [`DEFAULT_HEALTH_RATE_SHARE`] of its
/// `shieldRate`) per second, up to its maximum; no combat gate and no wait after a hit.
fn regenerate_hull(u: &mut Entity, db: &ContentDb, switches: &crate::switches::SwitchTable, subsystems: &Subsystems) {
    if !matches!(u.kind, EntityKind::Craft | EntityKind::Station)
        || u.hull[0] <= Fixed::ZERO
        || u.hull[0] >= u.hull[1]
        || u.flags.contains(UnitFlags::DYING)
        || switches.no_repair(u.id)
        || subsystems.get(u.id).is_some_and(|r| r.derelict)
    {
        return;
    }
    let Some(def) = db.unit(u.def) else { return };
    let per_second = def.stats.health_rate.unwrap_or_else(|| {
        let shield_rate = def.shields.recharge * Fixed::from_int(TICK_HZ as i32);
        Fixed::from_bits(((i128::from(shield_rate.to_bits()) * i128::from(DEFAULT_HEALTH_RATE_SHARE.to_bits())) >> 32).clamp(0, i128::from(i64::MAX)) as i64)
    });
    if per_second <= Fixed::ZERO {
        return;
    }
    let gain = per_second / Fixed::from_int(TICK_HZ as i32);
    // Guarded so a very large maximum cannot wrap.
    u.hull[0] = if u.hull[1] - u.hull[0] <= gain { u.hull[1] } else { u.hull[0] + gain };
}

#[derive(Clone, Copy)]
pub(crate) enum ImpactRule {
    /// Internal hatch damage has no weapon channels, hit location or subsystem.
    Infestation { bypass: bool },
    Variance(Fixed),
    A1Beam(super::casualty::A1Location),
    /// An Armada II family shot's hit location, rolled when it was made, with its variance
    /// multiplier.
    Aimed(Fixed, sta_content::target_hardpoints::AimLocation),
    /// A shockwave blast's frame: its damage is already varied, and it carries the shockwave's
    /// own crew law; the location is rolled when it lands (read from the executables, static).
    /// The second field is who is credited when the frame kills: the ring's damage source, which
    /// need not be the hit's `by` (`Sim::blast_credit`).
    /// Drones hurt the same way, with a location of their own that is not rolled: the third field.
    Blast(sta_content::OrdnanceCrewLoss, Option<EntityId>, Option<sta_content::target_hardpoints::AimLocation>),
}

impl ImpactRule {
    pub(super) fn variance_multiplier(self) -> Fixed {
        match self {
            Self::Variance(multiplier) | Self::Aimed(multiplier, _) => multiplier,
            Self::A1Beam(_) | Self::Blast(..) | Self::Infestation { .. } => Fixed::ONE,
        }
    }

    /// The shockwave's crew law of a blast hit.
    pub(super) fn blast(self) -> Option<sta_content::OrdnanceCrewLoss> {
        match self {
            Self::Blast(law, ..) => Some(law),
            _ => None,
        }
    }

    /// The rule for a hit with variance `multiplier` and the location `aim` rolled at fire;
    /// `None` when neither changes anything.
    pub(super) fn for_hit(multiplier: Fixed, aim: Option<sta_content::target_hardpoints::AimLocation>) -> Option<Self> {
        match aim {
            Some(location) => Some(Self::Aimed(multiplier, location)),
            None => (multiplier != Fixed::ONE).then_some(Self::Variance(multiplier)),
        }
    }

    /// The hit location its shot rolled when it was made.
    pub(crate) fn location(self) -> Option<sta_content::target_hardpoints::AimLocation> {
        match self {
            Self::Aimed(_, location) => Some(location),
            Self::Blast(_, _, location) => location,
            _ => None,
        }
    }
}

fn sum(pools: [Fixed; 4]) -> Fixed {
    pools.into_iter().fold(Fixed::ZERO, |a, b| a + b)
}

/// The sectors' charges after their `left` is all that is left of them: every sector keeps the same share of its own.
fn shares(sectors: [Fixed; 4], left: Fixed) -> [Fixed; 4] {
    let (left, whole) = (i128::from(left.to_bits()), i128::from(sum(sectors).to_bits()));
    if whole <= 0 || left >= whole {
        return sectors;
    }
    sectors.map(|now| Fixed::from_bits((i128::from(now.to_bits()) * left / whole) as i64))
}

/// The native extension scales the resolved hit before shield absorption,
/// then converts any remaining hull or system damage to the hull scale.
/// A shields-only hit ([`sta_content::def::UniOrdnanceDef::shields_only`]) has a hull scale of zero.
#[derive(Clone, Copy)]
pub(super) struct DamageChannels {
    incoming: Fixed,
    hull: Fixed,
    basis: Fixed,
}

impl DamageChannels {
    fn resolve(weapon: &sta_content::WeaponDef, target: &sta_content::UnitDef, shields_up: bool) -> Option<Self> {
        if weapon.uni_ordnance.as_deref().is_some_and(|rule| rule.shields_only()) {
            return Some(Self { incoming: Fixed::ONE, hull: Fixed::ZERO, basis: Fixed::ONE });
        }
        let policy = weapon.damage_controls.as_deref()?;
        let scale = |lookup: &sta_content::Lookup| {
            super::hit_roll::row(lookup, &target.odf).unwrap_or(lookup.base).max(Fixed::ZERO)
        };
        let hull = if policy.can_damage_hull { scale(&policy.hull) } else { Fixed::ZERO };
        Some(if shields_up {
            let shield = if policy.can_damage_shields { scale(&policy.shield) } else { Fixed::ZERO };
            Self { incoming: shield, hull, basis: if shield > Fixed::ZERO { shield } else { Fixed::ONE } }
        } else {
            Self { incoming: hull, hull: Fixed::ONE, basis: Fixed::ONE }
        })
    }

    pub(super) fn incoming(self, damage: Fixed) -> Fixed {
        Self::scale_damage(damage, self.incoming, Fixed::ONE)
    }

    pub(super) fn hull(self, damage: Fixed) -> Fixed {
        Self::scale_damage(damage, self.hull, self.basis)
    }

    fn scale_damage(damage: Fixed, factor: Fixed, divisor: Fixed) -> Fixed {
        let bits = i128::from(damage.to_bits()) * i128::from(factor.to_bits()) / i128::from(divisor.to_bits());
        Fixed::from_bits(bits.clamp(0, i128::from(i64::MAX)) as i64)
    }
}

/// Apply the `Hit`s in `events[from..]`; returns `(killed, killer)` in the
/// order the lethal hits came. A hit on a station under construction does nothing, as the damage routine
/// of the originals' placeholder (read from the executables, static).
#[allow(clippy::too_many_arguments)] // separate system state borrowed by the tick
pub(crate) fn apply(
    units: &mut Entities,
    db: &ContentDb,
    events: &mut Vec<SimEvent>,
    from: usize,
    ctx: &mut super::casualty::Ctx,
    holds: &mut ZeroShieldHolds,
    tick: Tick,
    specials: &crate::specials::Specials,
    impact_rules: &[(usize, ImpactRule)],
) -> Vec<(EntityId, Option<EntityId>)> {
    let mut killed = Vec::new();
    let tail = events.split_off(from);
    for (index, e) in (from..).zip(tail) {
        let SimEvent::Hit {
            target,
            by,
            weapon,
            facing,
            hull: damage,
            at,
            ..
        } = e
        else {
            events.push(e);
            continue;
        };
        let (mut shield, mut hull, mut down, mut people) = (Fixed::ZERO, Fixed::ZERO, false, Fixed::ZERO);
        let rule = impact_rules.binary_search_by_key(&index, |row| row.0).ok().map(|i| impact_rules[i].1);
        let blast = rule.and_then(ImpactRule::blast);
        let placed = blast.is_none() && by != target && db.weapon(weapon).is_some() && units.get(by).is_some();
        if let Some(t) = units.get_mut(target).filter(|t| {
            t.hull[0] > Fixed::ZERO
                && !t.is_unfinished()
                && !t.flags.contains(crate::view::UnitFlags::DYING)
                && (damage > Fixed::ZERO || db.weapon(weapon).is_none_or(|w| !crate::specials::is_special(w)))
                && !specials.stasis(target, tick)
                && !specials.phased(db, t)
                && !specials.passes_ordnance(target)
                && !specials.invincible(Some(db), t, tick)
        }) {
            let damage = ctx.subsystems.difficulty_scaled(t.owner, t.kind, damage);
            let sectors = (!placed && t.shields.directional && t.shields.facing_template.is_some()
                && an_unplaced_hit_drains_every_sector(db.profile())).then_some(t.shields.now);
            let pool = if let Some(sectors) = sectors {
                // The whole charge stands in the first pool while the hit is worked out, then goes back in shares.
                t.shields.now = [sum(sectors), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO];
                0
            } else if t.shields.directional {
                usize::from(facing).min(3)
            } else {
                0
            };
            // SIM-39: the engine's casualty model for ordnance that has it.
            let def = db.unit(t.def);
            let weapon_def = db.weapon(weapon);
            // A blast hit takes the target's casualty model with the shockwave's crew law, not
            // the rule of the weapon that started the blast.
            let blast_model = def.zip(blast).filter(|(def, _)| db.unit_features(def).crew_loss_on_hit);
            let model = def.zip(weapon_def).filter(|(_, w)| blast.is_none() && db.weapon_features(w).crew_loss_on_hit);
            // A blast hit names no weapon, so no weapon's damage channels and no uni-ordnance shield
            // bypass reach it (read from the executables, static; the hooks leave the shockwave alone).
            let channels = weapon_def.zip(def).and_then(|(weapon, target)| {
                DamageChannels::resolve(weapon, target, t.shields.now[pool] > Fixed::ZERO)
            });
            let bypass = matches!(rule, Some(ImpactRule::Infestation { bypass: true })) || (!t.shields.armour && specials.shields_held(target, tick)) || weapon_def
                .and_then(|w| w.uni_ordnance.as_deref()).is_some_and(|rule| rule.hull_only());
            let floor = hull_floor(t, CannotDieRules::of(db.profile()));
            let multiplier = rule.map_or(Fixed::ONE, ImpactRule::variance_multiplier);
            let a1_damage = def.filter(|def| a1_health(t, def, db)
                && (model.is_some() || blast_model.is_some() || ctx.subsystems.get(target).is_some_and(|r| r.derelict)))
                .map(|def| super::casualty::armada_one_hit(t, def, model.map(|(_, w)| w), db, ctx, damage, rule));
            let wanted = match (a1_damage, model, blast_model) {
                (Some(_), _, _) => Fixed::ZERO,
                (None, _, Some((def, law))) => {
                    let saved = t.shields.now[pool];
                    if bypass { t.shields.now[pool] = Fixed::ZERO; }
                    let (s, h, d) = super::casualty::after_variance_at(t, def, db, ctx, pool, damage, law, rule.and_then(ImpactRule::location));
                    if bypass { t.shields.now[pool] = saved; }
                    (shield, down) = (s, d);
                    h
                }
                (None, Some((def, w)), None) => {
                    let saved = t.shields.now[pool];
                    if bypass { t.shields.now[pool] = Fixed::ZERO; }
                    let (s, h, d) = super::casualty::hit(t, def, w, db, ctx, pool, damage, multiplier, channels, rule.and_then(ImpactRule::location));
                    if bypass { t.shields.now[pool] = saved; }
                    (shield, down) = (s, d);
                    h
                }
                (None, None, None) => {
                    let damage = channels.map_or(damage, |rule| rule.incoming(damage));
                    if !bypass {
                        let held = t.shields.now[pool];
                        shield = damage.min(held);
                        t.shields.now[pool] = held - shield;
                        down = shield > Fixed::ZERO && t.shields.now[pool] == Fixed::ZERO;
                    }
                    let remainder = damage - shield;
                    channels.map_or(remainder, |rule| rule.hull(remainder))
                }
            };
            if let Some(sectors) = sectors {
                t.shields.now = shares(sectors, t.shields.now[0]);
            }
            let emptied = if sectors.is_some() { t.shields.now == [Fixed::ZERO; 4] } else { t.shields.now[pool] == Fixed::ZERO };
            #[allow(clippy::collapsible_if)] // the inner `if let` stays separate
            if damage > Fixed::ZERO && matches!(t.kind, EntityKind::Craft | EntityKind::Station) && t.shields.max > Fixed::ZERO && emptied {
                let shields_wait = match db.profile() {
                    // Measured in Armada II; the hooks and Roots read from the hooks and the executable, static.
                    Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
                    // Its hold is on its single health pool (below); a unit with shields there
                    // keeps regenerating them at once (not compared).
                    Profile::Sta1Classic => false,
                    // Ours; reached only where a mod switches `shield_zero_hold` on.
                    Profile::Native => true,
                };
                if let Some(def) = db.unit(t.def).filter(|def| shields_wait && db.unit_features(def).shield_zero_hold) {
                    // The emptying hit and every later hit at zero restart the timer.
                    let delay = super::boarding::shield_delay(db, def, super::boarding::TransportRules::of(db).target_shield_hold);
                    let until = tick.saturating_add(delay);
                    if until > tick {
                        let held = if sectors.is_some() { 0..4 } else { pool..pool + 1 };
                        for pool in held { holds.hold(target, pool, until); }
                    }
                }
            }
            if let Some(taken) = a1_damage {
                hull = taken;
            } else if ctx.colonies.has_row(target) {
                // SIM-30, a planet with a population row: damage that reaches the
                // hull costs `0.1 x damage` people and the hull stays, so every hit
                // of the tick counts in full (read from the executable, static).
                // The hit reports what the hull took: nothing; `PeopleLost` follows it with the people.
                people = ctx.colonies.lose_population(target, wanted.max(Fixed::ZERO));
                hull = Fixed::ZERO;
            } else {
                match db.unit(t.def).filter(|def| db.unit_features(def).a1_compat && ctx.subsystems.get(target).is_some_and(|r| r.derelict)) {
                    // #1555: an Armada I derelict dies by the critical location, not by its pool.
                    Some(def) => {
                        let (absorbed, critical) = super::casualty::a1_derelict_hit(t, def, db, ctx, wanted);
                        hull = absorbed;
                        if critical && floor == Fixed::ZERO {
                            t.hull[0] = Fixed::ZERO;
                        }
                    }
                    None => {
                        hull = lose_hull(t, wanted, CannotDieRules::of(db.profile()));
                    }
                }
            }
            // Armada I's single pool (held in the hull): a hit that leaves it empty, and every
            // later hit at empty, restarts the `shieldDelay` wait before it regenerates; a hit
            // that leaves it above zero causes no wait (measured on the original).
            if damage > Fixed::ZERO && t.hull[0] == super::casualty::A1_HEALTH_ZERO
                && let Some(def) = def.filter(|def| a1_health(t, def, db) && db.unit_features(def).shield_zero_hold)
            {
                let delay = def.transport.shield_delay.map_or(
                    super::boarding::TransportRules::of(db).target_shield_hold,
                    super::boarding::ticks,
                );
                let until = tick.saturating_add(delay);
                if until > tick { holds.hold(target, 0, until); }
            }
            if t.hull[0] <= Fixed::ZERO {
                let killer = match rule {
                    Some(ImpactRule::Blast(_, credit, _)) => credit,
                    // NONE explicitly suppresses attribution if the infector is gone.
                    Some(ImpactRule::Infestation { .. }) => Some(by),
                    // A hit by nobody (a storm no weapon made) names no source: the kill falls to the last attacker.
                    _ => (by != EntityId::NONE).then_some(by),
                };
                killed.push((target, killer));
            }
        }
        events.push(SimEvent::Hit {
            target,
            by,
            weapon,
            facing,
            shield,
            hull,
            at,
        });
        if people > Fixed::ZERO {
            events.push(SimEvent::PeopleLost { planet: target, by, people });
        }
        if down {
            events.push(SimEvent::ShieldsDown { id: target, facing });
        }
    }
    killed
}

pub(crate) fn a1_health(unit: &Entity, def: &sta_content::UnitDef, db: &ContentDb) -> bool {
    let one_pool = match db.profile() {
        // Measured.
        Profile::Sta1Classic => true,
        // Shields and hull are two pools.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native => false,
    };
    one_pool && db.unit_features(def).a1_compat
        && unit.shields.max <= Fixed::ZERO
        && matches!(unit.kind, EntityKind::Craft | EntityKind::Station)
}

/// The class's `invincible` flag (Fleet Operations hooks and Native; the content loader reads it
/// nowhere else): the hooks copy it into the engine's per-object invincible state, which makes
/// damage allocation return at once (no shield, hull, system or crew damage) and the health
/// setter drop any decrease; the object stays a target (read from the hooks and the executable,
/// static).
pub(crate) fn invincible(db: Option<&ContentDb>, unit: &crate::world::Entity) -> bool {
    db.and_then(|db| db.unit(unit.def)).is_some_and(|def| def.fleet_policy.invincible)
}

/// The hull a craft that cannot die keeps: a tenth of its maximum or one point, by `rules`.
pub(crate) fn hull_floor(unit: &crate::world::Entity, rules: CannotDieRules) -> Fixed {
    if !unit.flags.contains(UnitFlags::IMMORTAL) {
        return Fixed::ZERO;
    }
    if rules.keeps_a_tenth_of_its_hull && matches!(unit.kind, EntityKind::Craft | EntityKind::Station) {
        return (unit.hull[1] / Fixed::from_int(10)).max(Fixed::from_bits(1));
    }
    Fixed::ONE
}

/// Takes `wanted` from the hull of `unit`, down to its [`hull_floor`], and returns what it lost. Where a craft that
/// cannot die keeps a tenth of its hull, the loss goes through the write that keeps it there: a craft already below the
/// tenth comes out of it with the tenth, and lost nothing (read from the executables, static).
pub(crate) fn lose_hull(unit: &mut crate::world::Entity, wanted: Fixed, rules: CannotDieRules) -> Fixed {
    let floor = hull_floor(unit, rules);
    if rules.keeps_a_tenth_of_its_hull && wanted > Fixed::ZERO && unit.hull[0] < floor {
        unit.hull[0] = floor;
        return Fixed::ZERO;
    }
    let lost = wanted.min((unit.hull[0] - floor).max(Fixed::ZERO));
    unit.hull[0] = unit.hull[0] - lost;
    lost
}

pub(super) fn protects_engines(unit: &crate::world::Entity, switches: &crate::switches::SwitchTable) -> bool {
    matches!(unit.kind, EntityKind::Craft | EntityKind::Station) && unit.flags.contains(UnitFlags::IMMORTAL) && !switches.get(unit.id).derelict_ok
}

/// The five systems, in the order of `UnitDef::system_hit_points`.
pub(crate) fn system(sub: Subsystem) -> usize {
    match sub {
        Subsystem::Engines => 0,
        Subsystem::Weapons => 1,
        Subsystem::Shields => 2,
        Subsystem::LifeSupport => 3,
        Subsystem::Sensors => 4,
    }
}

/// One unit's systems as the interface shows them, in [`UnitDef::system_hit_points`] order
/// (engines, weapons, shield generator, life support, sensors): the share of hit points left
/// (1 for a system without hit points) and whether it is switched on.
///
/// [`UnitDef::system_hit_points`]: sta_content::UnitDef::system_hit_points
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemView {
    pub entity: EntityId,
    pub health: [Fixed; 5],
    pub on: [bool; 5],
}

/// One unit's switched-off systems (bit `n` of `off` is system `n`, only the
/// shield generator, life support and sensors) and damage points per system,
/// as fixed-point bits. The other five bits of `off` hold Armada I's destroyed
/// latch ([`SubsystemRow::destroyed`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SubsystemRow {
    pub off: u8,
    /// The derelict latch (SIM-39): crew fell under 1.
    pub derelict: bool,
    pub damage: [i64; 5],
}

/// Bit of `SubsystemRow::off` holding system `n`'s destroyed latch: the bits the switches leave free.
const DESTROYED_BITS: [u8; 5] = [1 << 0, 1 << 1, 1 << 5, 1 << 6, 1 << 7];

impl SubsystemRow {
    /// Armada I: system `n` was destroyed by a hit and is not whole again yet. Its passive repair
    /// (and any other) switches it back on only then; a system a script switched off stays off.
    pub fn destroyed(&self, n: usize) -> bool {
        self.off & DESTROYED_BITS[n] != 0
    }

    pub(crate) fn set_destroyed(&mut self, n: usize, on: bool) {
        self.off = if on { self.off | DESTROYED_BITS[n] } else { self.off & !DESTROYED_BITS[n] };
    }

    /// The switch bits only, without the destroyed latch.
    pub(crate) fn switches(&self) -> u8 {
        self.off & 0b1_1100
    }
}

/// The units that have a switched-off or damaged system (SIM-55); a unit with
/// neither has no row. In the digest and the snapshot once any exists.
#[derive(Debug, Clone, Default)]
pub struct Subsystems {
    rows: Table<SubsystemRow>,
    a1_remainders: Table<Fixed>,
    /// The units that became derelicts since [`Self::take_lost_crews`]. Emptied after the setup, after every order
    /// and at the end of the tick, so it is not saved.
    lost_crews: Vec<EntityId>,
    /// The campaign level's factor on the damage each human seat's units take ([`super::difficulty`]). Here because
    /// every way damage reaches a unit already has this table.
    pub(super) difficulty: super::difficulty::Rows,
}

impl Subsystems {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.a1_remainders.is_empty() && self.difficulty.is_empty()
    }

    pub fn get(&self, id: EntityId) -> Option<SubsystemRow> {
        self.rows.get(id).copied()
    }

    pub(crate) fn edit(&mut self, id: EntityId, f: impl FnOnce(&mut SubsystemRow)) {
        let mut row = self.get(id).unwrap_or_default();
        f(&mut row);
        if row == SubsystemRow::default() {
            self.rows.remove(id);
        } else {
            self.rows.insert(id, row);
        }
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.rows.remove(id);
        self.a1_remainders.remove(id);
    }

    pub(super) fn a1_whole_damage(&mut self, id: EntityId, damage: Fixed) -> Fixed {
        let previous = self.a1_remainders.get(id).copied().unwrap_or(Fixed::ZERO);
        let bits = previous.to_bits().saturating_add(damage.to_bits());
        let remainder = bits % Fixed::ONE.to_bits();
        if remainder == 0 {
            self.a1_remainders.remove(id);
        } else {
            self.a1_remainders.insert(id, Fixed::from_bits(remainder));
        }
        Fixed::from_bits(bits - remainder)
    }

    #[cfg(test)]
    pub(crate) fn set_off_for_test(&mut self, id: EntityId) {
        self.edit(id, |r| r.off |= 0b100);
    }

    #[cfg(test)]
    pub(crate) fn set_destroyed_for_test(&mut self, id: EntityId, n: usize) {
        self.edit(id, |r| r.set_destroyed(n, true));
    }

    pub(super) fn note_lost_crew(&mut self, id: EntityId) {
        self.lost_crews.push(id);
    }

    pub(super) fn take_lost_crews(&mut self) -> Vec<EntityId> {
        std::mem::take(&mut self.lost_crews)
    }

    /// Give `id` the destroyed latches of `from` (a copy of a unit).
    pub(crate) fn copy_destroyed(&mut self, id: EntityId, from: SubsystemRow) {
        let latches = from.off & !from.switches();
        if latches != 0 {
            self.edit(id, |r| r.off |= latches);
        }
    }

    /// Mend the damage points (a bench `Heal`) and drop the destroyed latches; the switches stay as set.
    pub(crate) fn repair(&mut self, id: EntityId) {
        self.edit(id, |r| {
            r.damage = [0; 5];
            r.off = r.switches();
        });
    }

    pub(crate) fn to_rows(&self) -> Vec<(EntityId, SubsystemRow)> {
        let Subsystems {
            rows,
            a1_remainders: _, // `a1_remainder_rows`
            lost_crews: _,    // empty between ticks
            difficulty: _,    // `difficulty_rows`
        } = self;
        rows.iter().map(|(id, r)| (id, *r)).collect()
    }

    /// `None` for rows out of order, with unknown switch bits or damage below zero on a system without a maximum a script
    /// wrote (`own_maximum`): only such a one is mended past its class's points.
    pub(crate) fn from_rows(rows: Vec<(EntityId, SubsystemRow)>, own_maximum: impl Fn(EntityId, usize) -> bool) -> Option<Subsystems> {
        // Every bit of `off` is a switch (2 to 4) or a destroyed latch (the others), and a latch
        // is set only while its system has damage left to mend.
        let valid = rows.iter().all(|(id, r)| {
            *r != SubsystemRow::default()
                && (0..5).all(|n| own_maximum(*id, n) || r.damage[n] >= 0 && (!r.destroyed(n) || r.damage[n] > 0))
        });
        valid.then(|| Table::from_rows(rows)).flatten().map(|rows| Self { rows, ..Self::default() })
    }

    pub(crate) fn a1_remainder_rows(&self) -> Vec<(EntityId, Fixed)> {
        self.a1_remainders.iter().map(|(id, value)| (id, *value)).collect()
    }

    pub(crate) fn restore_a1_remainders(&mut self, rows: Vec<(EntityId, Fixed)>, units: &Entities, db: Option<&ContentDb>) -> Option<()> {
        if !rows.iter().all(|(id, amount)| {
            *amount > Fixed::ZERO && *amount < Fixed::ONE
                && db.zip(units.get(*id)).is_some_and(|(db, unit)| db.unit(unit.def).is_some_and(|def| a1_health(unit, def, db)))
        }) {
            return None;
        }
        self.a1_remainders = Table::from_rows(rows)?;
        Some(())
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if !self.rows.is_empty() {
            h.str("subsystems-v1");
            h.u64(self.rows.len() as u64);
            for (id, row) in self.rows.iter() {
                h.u64(id.0 as u64);
                h.u64(u64::from(row.off) | u64::from(row.derelict) << 8);
                for d in row.damage {
                    h.u64(d as u64);
                }
            }
        }
        if !self.a1_remainders.is_empty() {
            h.str("armada-one-damage-remainders-v1");
            h.u64(self.a1_remainders.len() as u64);
            for (id, amount) in self.a1_remainders.iter() {
                h.u64(id.0 as u64);
                h.fixed(*amount);
            }
        }
        self.hash_difficulty(h);
    }
}

impl Sim {
    /// A live craft or station, which is what has shields and systems.
    fn live_ship(&self, id: EntityId) -> bool {
        self.units.get(id).is_some_and(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station) && u.hull[0] > Fixed::ZERO)
    }

    /// The units a script's shield writes reach (fraction and maximum): any ship, station, prop
    /// or resource, with or without hull left; never a shot. Both stock setters accept any object
    /// of the engine's craft class (ships, planets, hidden helpers) that is not flagged as
    /// removed, with no hull or kind check (read from the executable, static).
    fn shield_script_target(&self, id: EntityId) -> bool {
        self.units.get(id).is_some_and(|u| !matches!(u.kind, EntityKind::Projectile))
    }

    /// `SetShieldPercent`: every pool in use to `fraction` of the maximum.
    /// Rule read from the executable (static): current = max x fraction. For a
    /// directional unit every facing gets it (not measured).
    pub(crate) fn edit_shield_percent(&mut self, id: EntityId, fraction: Fixed) -> bool {
        if !self.shield_script_target(id) {
            return false;
        }
        let u = self.units.get_mut(id).expect("shield target");
        u.shields.set_fraction(fraction.clamp(Fixed::ZERO, Fixed::ONE));
        true
    }

    /// `SetMaxShields`: the maximum and every pool in use to `max` (read from
    /// the executable, static; negative reads as 0).
    pub(crate) fn edit_max_shields(&mut self, id: EntityId, max: Fixed) -> bool {
        if !self.shield_script_target(id) {
            return false;
        }
        let u = self.units.get_mut(id).expect("shield target");
        let max = max.max(Fixed::ZERO).min(Fixed::from_int(1_000_000_000));
        u.shields.max = max;
        u.shields.set_fraction(Fixed::ONE);
        true
    }

    /// `Disable<System>` for the systems that are not unit flags.
    pub(crate) fn edit_subsystem_switch(&mut self, id: EntityId, sub: Subsystem, on: bool) -> bool {
        match sub {
            Subsystem::Engines => self.apply_edit(PlayerId::SCRIPT, &crate::command::Edit::Engines(id, on)),
            Subsystem::Weapons => self.apply_edit(PlayerId::SCRIPT, &crate::command::Edit::Weapons(id, on)),
            _ => {
                let n = system(sub);
                if !self.live_ship(id) {
                    return false;
                }
                if on && self.a2_enable_clears_flag(id, sub) {
                    return true;
                }
                self.subsystems.edit(id, |r| {
                    r.off = if on { r.off & !(1 << n) } else { r.off | (1 << n) };
                });
                self.note_a2_disable(id, sub, on);
                let empties = self.content.as_deref().is_none_or(|db| generator_off_empties_shields(db.profile()));
                if sub == Subsystem::Shields && !on && empties {
                    let shields = &mut self.units.get_mut(id).expect("live ship").shields;
                    if !shields.armour {
                        shields.now.fill(Fixed::ZERO);
                    }
                }
                true
            }
        }
    }

    /// `Damage<System>`: add `points` (negative repairs), clamped to 0..the
    /// system's hit points. A unit whose ODF has none for it rejects.
    pub(crate) fn edit_subsystem_damage(&mut self, id: EntityId, sub: Subsystem, points: Fixed) -> bool {
        let n = system(sub);
        if !self.live_ship(id) {
            return false;
        }
        let ship = self.units.get(id).expect("live ship");
        let Some(db) = self.content.as_deref() else { return false };
        let Some(def) = db.unit(ship.def) else { return false };
        // `ScriptSystemDamage::AsAHit`: the craft's damage routine first returns for a phased craft, so
        // a phase-cloaked craft takes neither the system's damage nor the rest on its hull (read
        // from the executable, static).
        let as_a_hit = ScriptSystemDamage::of(db.profile()) == ScriptSystemDamage::AsAHit;
        if as_a_hit && self.specials.phased(db, ship) {
            return true;
        }
        // It returns as early for a craft with the per-object invincible flag (the Roots
        // `invincible` field or the class's flag), not for `CraftCannotDie` (read from the
        // executable, static).
        if as_a_hit && self.specials.invincible(Some(db), ship, self.clock) {
            return true;
        }
        if CannotDieRules::of(db.profile()).engines_take_no_damage && sub == Subsystem::Engines && protects_engines(ship, &self.switches) {
            return true;
        }
        let hp = def.system_hit_points[n];
        if hp <= Fixed::ZERO {
            return false;
        }
        let latched = self.subsystems.get(id).is_some_and(|r| r.destroyed(n));
        // A script's write is raw: it mends a permanently disabled system without switching it on, and so one whose
        // written maximum is zero.
        if (latched || !the_first_mended_point_revives(db.profile())) && points < Fixed::ZERO && !self.permanently_disabled(id, n)
            && self.whole_at(id, n).is_some()
        {
            // Where a system comes back only when it is whole, mended points work as any repair: they bring it back
            // then, and clear its latch.
            self.yard_repair_system(id, n, Fixed::from_bits(points.to_bits().saturating_neg()));
            return true;
        }
        let before = self.subsystems.get(id).map_or(0, |r| r.damage[n]);
        // A maximum a script wrote: above the class's points it lets the system have more of them.
        let whole = self.whole_at(id, n).unwrap_or(0);
        self.subsystems.edit(id, |r| {
            let now = Fixed::from_bits(r.damage[n]);
            r.damage[n] = (now.to_bits().saturating_add(points.to_bits())).clamp(whole.min(0), hp.to_bits());
        });
        // `ScriptSystemDamage::AsAHit`: a raw write that leaves a destroyed system whole (it was held by
        // the permanent-disable flag) drops the latch; like any whole system switched off, it comes
        // back on once the flag is cleared (read from the executable, static).
        if latched && as_a_hit && self.subsystems.get(id).is_some_and(|r| r.damage[n] <= whole) {
            self.subsystems.edit(id, |r| r.set_destroyed(n, false));
            self.mark_returning(id, n);
        }
        // The same: points that leave the system at zero hit points take it out as a
        // hit does, and the points beyond its hit points go on to the hull, past the shields, as a
        // script's hull damage (read from the executable, static). Elsewhere it stays on and the
        // rest is dropped.
        if points > Fixed::ZERO && as_a_hit && self.subsystems.get(id).is_some_and(|r| r.damage[n] >= hp.to_bits()) {
            self.a2_script_system_down(id, n);
            let overflow = Fixed::from_bits(before.saturating_add(points.to_bits()).saturating_sub(hp.to_bits()));
            if overflow > Fixed::ZERO {
                self.apply_edit(PlayerId::SCRIPT, &crate::command::Edit::Damage(id, overflow));
            }
        }
        true
    }

    /// Switch system `n` (in [`system`] order) on or off: the unit flag for engines and weapons,
    /// the row's off bit for the others.
    fn set_system_on(&mut self, id: EntityId, n: usize, on: bool) {
        match n {
            0 | 1 => {
                if let Some(u) = self.units.get_mut(id) {
                    let flag = if n == 0 { UnitFlags::ENGINES_OFF } else { UnitFlags::WEAPONS_OFF };
                    u.flags = u.flags.with(flag, !on);
                }
            }
            _ => self.subsystems.edit(id, |r| r.off = if on { r.off & !(1 << n) } else { r.off | (1 << n) }),
        }
    }

    /// SIM-40: a yard takes `healed` damage points off system `n`. A system a hit destroyed
    /// ([`SubsystemRow::destroyed`], Armada I and the Armada II family) is switched back on when
    /// its last damage point is mended, as the originals re-enable a repaired system at full hit
    /// points (Armada I measured, the Armada II family read from the executables, static). One that is off
    /// for another reason stays off in Armada I; in the Armada II family it comes back on the next step
    /// once it is whole, unless a timer or a script holds it ([`Sim::step_craft_systems`]; read from the
    /// executable, static). In STA64's own profile a dead system is switched back on with its first
    /// mended point. A derelict unit stays off. A system with the permanent-disable flag (Roots) is
    /// neither mended nor switched on: every repair of the Armada II family skips it (read from
    /// the executable, static). A system is whole at its maximum, the class's or the one a script
    /// wrote ([`Sim::whole_at`]), and no repair takes it further.
    pub(crate) fn yard_repair_system(&mut self, id: EntityId, n: usize, healed: Fixed) {
        if self.permanently_disabled(id, n) {
            return;
        }
        let Some((hp, first_point_revives)) = self.content.as_deref().and_then(|db| Some((db.unit(self.units.get(id)?.def)?.system_hit_points[n], the_first_mended_point_revives(db.profile())))) else {
            return;
        };
        let Some(whole) = self.whole_at(id, n) else { return };
        let before = self.subsystems.get(id).unwrap_or_default();
        let dead_before = hp > Fixed::ZERO && before.damage[n] >= hp.to_bits();
        // One a script left above its maximum keeps what it has.
        let mended = before.damage[n].saturating_sub(healed.to_bits().max(0)).max(whole.min(before.damage[n]));
        self.subsystems.edit(id, |r| r.damage[n] = mended);
        let after = self.subsystems.get(id).unwrap_or_default();
        let is_whole = mended <= whole;
        let back = if !first_point_revives || before.destroyed(n) { before.destroyed(n) && is_whole } else { dead_before && mended < hp.to_bits() };
        if is_whole && after.destroyed(n) {
            self.subsystems.edit(id, |r| r.set_destroyed(n, false));
        }
        if after.derelict {
            return;
        }
        if back {
            self.set_system_on(id, n, true);
        } else if before.damage[n] > whole && is_whole && self.systems_have_two_flags() {
            self.mark_returning(id, n);
        }
    }

    /// Whether the system is switched on (by `Disable<System>`), and its damage
    /// points. Engines and weapons answer from the unit flags.
    pub fn subsystem_state(&self, id: EntityId, sub: Subsystem) -> Option<(bool, Fixed)> {
        let n = system(sub);
        let u = self.units.get(id)?;
        let row = self.subsystems.get(id).unwrap_or_default();
        let on = match sub {
            Subsystem::Engines => !u.flags.contains(UnitFlags::ENGINES_OFF),
            Subsystem::Weapons => !u.flags.contains(UnitFlags::WEAPONS_OFF),
            _ => row.off & (1 << n) == 0,
        };
        let held = self.system_holds().offline(id, sub);
        Some((on && !held && !self.specials.stasis(id, self.clock), Fixed::from_bits(row.damage[n])))
    }

    /// Read-only state of the five systems of every unit with damaged or switched-off systems
    /// (UI-48: the info panel's system icons). Units not listed have every system whole and on.
    pub fn system_view(&self) -> Vec<SystemView> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        let mut ids: Vec<EntityId> = self.subsystems.to_rows().into_iter().map(|(id, _)| id).collect();
        ids.extend(self.units.iter().filter(|u| u.flags.contains(UnitFlags::ENGINES_OFF) || u.flags.contains(UnitFlags::WEAPONS_OFF)).map(|u| u.id));
        ids.extend(self.specials.a1.disabled_units());
        ids.extend(self.specials.a2_disabled_units());
        ids.extend(self.nebula_shields.generators_off());
        ids.extend(self.craft_systems.ids());
        ids.sort();
        ids.dedup();
        ids.into_iter()
            .filter_map(|id| {
                db.unit(self.units.get(id)?.def)?;
                let mut out = SystemView { entity: id, health: [Fixed::ONE; 5], on: [true; 5] };
                for (n, sub) in [Subsystem::Engines, Subsystem::Weapons, Subsystem::Shields, Subsystem::LifeSupport, Subsystem::Sensors].into_iter().enumerate() {
                    let (on, _) = self.subsystem_state(id, sub)?;
                    out.on[n] = on;
                    // Of the craft's own maximum, where a script wrote one.
                    if let Some([now, max, _]) = self.system_points(id, n)
                        && max > Fixed::ZERO
                    {
                        out.health[n] = (now / max).min(Fixed::ONE);
                    }
                }
                Some(out)
            })
            .collect()
    }

    /// The systems disabled for good, by a switch or for a time, per unit, for the mission queries
    /// `<System>Disabled` (bit `n` in [`system`] order), ascending id; units with none are not
    /// listed. The original keeps a held-off flag and a disable timer apart from the online flag
    /// (read from the executable, static); here the flag is [`Sim::permanently_disabled`], whatever
    /// else is true of the system, a switch is the off bit of a system that is not destroyed, and a timer is
    /// [`crate::system_holds::SystemHolds::timed`]. Derived each tick: not saved or digested.
    pub(crate) fn held_system_rows(&self) -> Vec<(EntityId, u8)> {
        let mut ids: Vec<EntityId> = self.subsystems.to_rows().into_iter().map(|(id, _)| id).collect();
        ids.extend(self.units.iter().filter(|u| u.flags.contains(UnitFlags::ENGINES_OFF) || u.flags.contains(UnitFlags::WEAPONS_OFF)).map(|u| u.id));
        ids.extend(self.specials.a1.disabled_units());
        ids.extend(self.specials.a2_disabled_units());
        ids.extend(self.nebula_shields.generators_off());
        ids.extend(self.craft_systems.ids());
        ids.sort();
        ids.dedup();
        ids.into_iter()
            .filter_map(|id| {
                let u = self.units.get(id)?;
                let def = self.content.as_deref().and_then(|db| db.unit(u.def));
                let row = self.subsystems.get(id).unwrap_or_default();
                let mut bits = 0u8;
                for sub in [Subsystem::Engines, Subsystem::Weapons, Subsystem::Shields, Subsystem::LifeSupport, Subsystem::Sensors] {
                    let n = system(sub);
                    let switched = match sub {
                        Subsystem::Engines => u.flags.contains(UnitFlags::ENGINES_OFF),
                        Subsystem::Weapons => u.flags.contains(UnitFlags::WEAPONS_OFF),
                        _ => row.off & (1 << n) != 0,
                    };
                    let hp = def.map_or(Fixed::ZERO, |d| d.system_hit_points[n]);
                    // Armada I mends a destroyed system passively and switches it on only when
                    // whole: until then it is still destroyed, not switched off.
                    let destroyed = hp > Fixed::ZERO && (row.damage[n] >= hp.to_bits() || row.destroyed(n));
                    // Asked after a step: the clock already stands at the next one.
                    let timed = self.system_holds().timed(id, sub, self.clock.saturating_sub(1));
                    // `SystemSwitch::OnlineAndPermanent` reads the permanent-disable flag or a timed disable: a
                    // system switched off that the next update brings back (flag cleared, or a
                    // script's raw `active = false`) is not disabled (read from the executable,
                    // static).
                    let returning = self.systems_have_two_flags() && self.craft_systems.get(id).returning & (1 << n) != 0;
                    // Nor is one that is off because the class has none. The flag alone is enough.
                    if (switched && !destroyed && !returning && !self.system_absent(id, n)) || timed || self.permanently_disabled(id, n) {
                        bits |= 1 << n;
                    }
                }
                (bits != 0).then_some((id, bits))
            })
            .collect()
    }

    /// The derelict latch of a live unit (SIM-39): `None` for a unit that is not in the world.
    pub fn is_derelict(&self, id: EntityId) -> Option<bool> {
        self.units.get(id).map(|_| self.subsystems.get(id).is_some_and(|r| r.derelict))
    }
}
