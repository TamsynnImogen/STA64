//! Passive system repair: a damaged or destroyed system mends on its own, with no yard and no
//! repair ship, every system of the craft at once, at its modified repair time
//! ([`super::a2_modified_system_time`]: the time times the race's `repairStrength` times the
//! race's crew-status factor, `repairYellow` at yellow crew, `repairRed` at red).
//!
//! - **[`PassiveRepair::HeedsEffects`]** (the Armada II family; read from the executables, static,
//!   the Fleet Operations hooks do not patch it): every tick, while the craft is alive, not
//!   exploding, not derelict and allowed to repair, each system below its maximum
//!   (the class's, or the one a script wrote for the craft) gains the tick length over its modified time per hit point, unless a timed switch-off is still running or a
//!   script switched it off. Destroyed systems (`SubsystemRow::destroyed`) mend too and come
//!   back on once whole (`Sim::yard_repair_system`).
//! - **[`PassiveRepair::IgnoresEffects`]** (Armada I; measured on the original, bench batch 5): `<system>RepairTime` is the time for
//!   the whole system ([`super::seconds_per_hit_point`]), so a destroyed system comes back whole
//!   after the modified time whatever its hit points; a system a script switched off mends but
//!   stays off. STA64's choices there, not measured: the repair runs point by point at that rate,
//!   so a damaged system that was not destroyed mends in its share of the time; the crew status
//!   is read each tick.
//!
//! Both: a system whose ODF leaves `<system>RepairTime` out takes
//! [`ABSENT_SECONDS_PER_POINT`] a point (at yards and repair ships it is
//! `untimed_systems_whole_at_once` in [`SystemRules`]).

use sta_content::{ContentDb, Profile, UnitDef};
use sta_core::{EntityId, Fixed, TICK_HZ};

use super::rules::{PassiveRepair, SystemRules};
use super::{RepairTimeFactors, a2_modified_system_time, seconds_per_hit_point};
use crate::Sim;
use crate::system_holds::SYSTEMS;
use crate::view::UnitFlags;
use crate::world::EntityKind;

/// Seconds a hit point of a system whose ODF leaves `<system>RepairTime` out (read from the
/// executables, static: the craft class default, every original game).
pub(crate) const ABSENT_SECONDS_PER_POINT: Fixed = Fixed::ONE;

/// System `n`'s modified seconds per hit point, `None` for an instant repair (an authored time
/// of zero or less, or no key at a yard or repair ship where the game then repairs at once). A time too large for the fixed-point
/// range is the slowest repair, never an instant one. `service`: a yard's or repair ship's repair.
/// `hyper`: the repair factor of the craft's timed hyper effect that divides the time (see
/// [`Sim::hyper_repair_factor`]).
pub(crate) fn modified_seconds_per_point(def: &UnitDef, n: usize, profile: Profile, factors: RepairTimeFactors, crew_fraction: Fixed, service: bool, hyper: Option<Fixed>) -> Option<Fixed> {
    let hp = def.system_hit_points[n];
    let per_point = match def.repair.system_times[n] {
        Some(authored) => seconds_per_hit_point(authored, hp, profile),
        None if service && SystemRules::of(profile).untimed_systems_whole_at_once => return None,
        None => Some(ABSENT_SECONDS_PER_POINT),
    };
    let slowest = Fixed::from_bits(i64::MAX);
    let Some(per_point) = per_point else { return Some(slowest) };
    if per_point <= Fixed::ZERO {
        return None;
    }
    match a2_modified_system_time(per_point, crew_fraction, factors, hyper) {
        Some(t) if t > Fixed::ZERO => Some(t),
        Some(_) => None,
        None => Some(slowest),
    }
}

/// The points `seconds` of repair mend at `per_point` seconds a point (`None`: all of them).
pub(crate) fn points_mended(seconds: Fixed, per_point: Option<Fixed>) -> Fixed {
    per_point.map_or(Fixed::from_bits(i64::MAX), |t| {
        Fixed::from_bits(((i128::from(seconds.to_bits()) << 32) / i128::from(t.to_bits())).clamp(0, i128::from(i64::MAX)) as i64)
    })
}

impl Sim {
    /// One tick of passive system repair.
    pub(crate) fn step_passive_repair(&mut self, db: &ContentDb) {
        let profile = db.profile();
        let passive = SystemRules::of(profile).passive;
        // A craft whose maximum a script wrote may have points to gain with nothing damaged.
        let raised = self.craft_systems.rows().into_iter().filter(|(_, row)| row.max.iter().any(Option::is_some));
        let mut ids: Vec<EntityId> = raised.map(|(id, _)| id).collect();
        ids.extend(self.subsystems.to_rows().into_iter().map(|(id, _)| id));
        if passive == PassiveRepair::Never || ids.is_empty() {
            return;
        }
        ids.sort_unstable();
        ids.dedup();
        let tick = Fixed::ONE / Fixed::from_int(TICK_HZ as i32);
        for id in ids {
            let row = self.subsystems.get(id).unwrap_or_default();
            if row.derelict || (0..5).all(|n| !self.unmended(id, n, &row)) || self.switches.no_repair(id)
                || self.specials.update_skipped(profile, id, self.clock)
            {
                continue;
            }
            let Some(u) = self.units.get(id).filter(|u| {
                matches!(u.kind, EntityKind::Craft | EntityKind::Station)
                    && u.hull[0] > Fixed::ZERO
                    && !u.is_unfinished()
                    && !u.flags.contains(UnitFlags::DYING)
            }) else {
                continue;
            };
            let Some(def) = db.unit(u.def) else { continue };
            let flags = u.flags;
            let (factors, crew_fraction) = self.repair_factors(db, id);
            // The timed hyper effect divides the modified time in passive repair too (read from
            // the executable, static: one routine serves all three repair paths).
            let hyper = if passive == PassiveRepair::HeedsEffects { self.hyper_repair_factor(db, id) } else { None };
            for (n, sub) in SYSTEMS.into_iter().enumerate() {
                let hp = def.system_hit_points[n];
                let on = match n {
                    0 => !flags.contains(UnitFlags::ENGINES_OFF),
                    1 => !flags.contains(UnitFlags::WEAPONS_OFF),
                    _ => row.off & (1 << n) == 0,
                };
                if hp <= Fixed::ZERO || !self.unmended(id, n, &row) {
                    continue;
                }
                let held = match passive {
                    PassiveRepair::Never => true,
                    // Only what a hit destroyed and switched off, or a damaged working system, mends.
                    PassiveRepair::IgnoresEffects => on && row.damage[n] >= hp.to_bits(),
                    // The permanent-disable flag (an Armada II `Disable*` call; elsewhere a switch-off
                    // without the destroyed latch that a script's `active = false` did not make) or a
                    // running timed switch-off holds it. A system a script switched on at zero hit
                    // points mends: the repair looks only at the hit points, not at the switch. The
                    // original mends right after the timers' count, so this is the next step's repair.
                    PassiveRepair::HeedsEffects => {
                        let returning = self.craft_systems.get(id).returning & (1 << n) != 0;
                        (!on && !row.destroyed(n) && !returning) || self.permanently_disabled(id, n) || self.system_holds().timed(id, sub, self.clock + 1)
                    }
                };
                if held {
                    continue;
                }
                let per_point = modified_seconds_per_point(def, n, profile, factors, crew_fraction, false, hyper);
                self.yard_repair_system(id, n, points_mended(tick, per_point));
            }
        }
    }

    /// The repair factor of the timed hyper effect on `id` (its second value), the divisor of
    /// the modified repair time (read from the executable, static; no upgrade or research term
    /// enters). A factor of zero or less is ignored: STA64's own guard, the original divides
    /// without one.
    pub(crate) fn hyper_repair_factor(&self, db: &ContentDb, id: EntityId) -> Option<Fixed> {
        match self.specials.a2_chant(db, id, self.clock) {
            Some(sta_content::A2Effect::DeathChant { repair, .. }) if repair > Fixed::ZERO => Some(repair),
            _ => None,
        }
    }

    /// Whether system `n` of `id` is not mended by a yard, a repair ship or a nebula now, because its disable timer
    /// runs (the Armada II family; read from the executables, static). The timer as the last step left it: whether the
    /// other object acts before the craft's own count or after it, a Fleet Operations cloak's timer runs then.
    pub(crate) fn repair_waits(&self, db: &ContentDb, id: EntityId, n: usize) -> bool {
        SystemRules::of(db.profile()).passive == PassiveRepair::HeedsEffects && self.system_holds().timed(id, SYSTEMS[n], self.clock.saturating_sub(1))
    }
}
