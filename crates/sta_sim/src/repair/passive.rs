//! Armada I passive system repair (measured on the original, bench batch 5): a damaged or
//! destroyed system mends on its own, with no yard and no repair ship, every system of the
//! craft at once. A destroyed system comes back whole after its `<system>RepairTime` (the
//! whole system's time in Armada I, [`super::seconds_per_hit_point`]) times the race's
//! `repairStrength` times the race's crew-status factor (`repairYellow` at yellow crew,
//! `repairRed` at red), whatever its hit points ([`super::a2_modified_system_time`]). It is
//! switched back on when whole (`Sim::yard_repair_system`); only a system a hit destroyed is
//! (its latch, `SubsystemRow::destroyed`), so one a script switched off stays off.
//! Yard or repair-ship service adds to the passive repair (not measured).
//!
//! STA64's choices, not measured: the repair runs point by point at that rate, so a damaged
//! system that was not destroyed mends in its share of the time; the crew status is read each
//! tick; a system without a `RepairTime` takes one second a point; a derelict unit and one a
//! script holds with `CraftCanRepair(false)` do not repair, nor does a system a script's damage
//! emptied while leaving it switched on (as before: it counts as destroyed and stays so).
//! Whether the Armada II family's passive repair follows the same rule is not compared (issue
//! #1775); it stays off there.

use sta_content::{ContentDb, Profile};
use sta_core::{Fixed, TICK_HZ};

use super::{a2_modified_system_time, seconds_per_hit_point};
use crate::Sim;
use crate::view::UnitFlags;
use crate::world::EntityKind;

impl Sim {
    /// One tick of Armada I's passive system repair.
    pub(crate) fn step_passive_repair(&mut self, db: &ContentDb) {
        if db.profile() != Profile::Sta1Classic || self.subsystems.is_empty() {
            return;
        }
        for (id, row) in self.subsystems.to_rows() {
            if row.derelict || row.damage.iter().all(|d| *d <= 0) || self.switches.no_repair(id) {
                continue;
            }
            let Some(u) = self.units.get(id).filter(|u| {
                matches!(u.kind, EntityKind::Craft | EntityKind::Station)
                    && u.hull[0] > Fixed::ZERO
                    && !u.flags.contains(UnitFlags::DYING)
            }) else {
                continue;
            };
            let Some(def) = db.unit(u.def) else { continue };
            let flags = u.flags;
            let (factors, crew_fraction) = self.repair_factors(db, id);
            for n in 0..5 {
                let hp = def.system_hit_points[n];
                // A system at no hit points that is still switched on (a script's damage, which
                // does not switch it off) stays as it is: only what a hit destroyed and switched
                // off, or a damaged working system, mends.
                let on = match n {
                    0 => !flags.contains(UnitFlags::ENGINES_OFF),
                    1 => !flags.contains(UnitFlags::WEAPONS_OFF),
                    _ => row.off & (1 << n) == 0,
                };
                if hp <= Fixed::ZERO || row.damage[n] <= 0 || (on && row.damage[n] >= hp.to_bits()) {
                    continue;
                }
                let authored = def.repair.system_times[n].unwrap_or(hp);
                let healed = seconds_per_hit_point(authored, hp, db.profile())
                    .and_then(|t| a2_modified_system_time(t, crew_fraction, factors, None))
                    .filter(|t| *t > Fixed::ZERO)
                    .map_or(Fixed::from_bits(i64::MAX), |t| {
                        // One tick's share of a point: 1 / (seconds per point x ticks per second).
                        let ticks = i128::from(t.to_bits()) * i128::from(TICK_HZ);
                        Fixed::from_bits(((1i128 << 64) / ticks).clamp(1, i128::from(i64::MAX)) as i64)
                    });
                self.yard_repair_system(id, n, healed);
            }
        }
    }
}
