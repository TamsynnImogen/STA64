//! Armada I's onboard subsystem repair. Authored repair time is for the whole
//! system. Repair restores discrete points and a damage-disabled system comes
//! back online only when it is full.

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, UnitDef};
use sta_core::{Fixed, TICK_HZ};

use super::casualty::{system_off, switch_system};
use super::damage::{SubsystemRow, Subsystems};
use crate::world::Entity;
use crate::view::UnitFlags;

/// Time remaining, measured in fractions of each system's current point
/// interval. This preserves progress when casualties change the repair rate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Recovery {
    pub remaining: [Fixed; 5],
    pub damage_disabled: u8,
}

impl Recovery {
    pub fn valid(self, row: SubsystemRow) -> bool {
        self != Self::default()
            && self.damage_disabled & !0b1_1111 == 0
            && self.remaining.iter().enumerate().all(|(n, time)| {
                *time >= Fixed::ZERO && *time <= Fixed::ONE
                    && (row.damage[n] > 0 || (*time == Fixed::ZERO && self.damage_disabled & (1 << n) == 0))
            })
    }
}

fn time_per_point(def: &UnitDef, db: &ContentDb, t: &Entity, system: usize) -> Fixed {
    let race = db.rules().race_repair_of(&def.race).unwrap_or_default();
    let fraction = t.crew.filter(|&[_, max]| max > Fixed::ZERO)
        .map_or(Fixed::ONE, |[crew, max]| crew / max);
    let crew_factor = if fraction <= race.crew_red_status.unwrap_or(Fixed::from_f64(0.25)) {
        race.red.unwrap_or(Fixed::from_int(4))
    } else if fraction <= race.crew_yellow_status.unwrap_or(Fixed::from_f64(0.5)) {
        race.yellow.unwrap_or(Fixed::from_int(2))
    } else {
        Fixed::ONE
    };
    let authored = def.repair.system_times[system].unwrap_or(Fixed::ONE);
    let strength = race.strength.unwrap_or(Fixed::ONE).max(Fixed::ZERO);
    super::casualty::mul(super::casualty::mul(authored / def.system_hit_points[system], crew_factor), strength)
}

/// Repair with a fixed-tick interval. Enough progress for several points
/// may accrue in a tick. Retain the overshoot so the timer does not drift.
fn restored(damage: i64, remaining: &mut Fixed, interval: Fixed) -> i64 {
    if interval <= Fixed::ZERO {
        *remaining = Fixed::ZERO;
        return 0;
    }
    let point = i128::from(Fixed::ONE.to_bits());
    let denominator = i128::from(interval.to_bits()) * i128::from(TICK_HZ);
    let spent = (point * point + denominator / 2) / denominator;
    let next = i128::from(remaining.to_bits()) - spent;
    if next > 0 {
        *remaining = Fixed::from_bits(next as i64);
        return damage;
    }
    let restored = (1 - next / point) * point;
    if restored >= i128::from(damage) {
        *remaining = Fixed::ZERO;
        0
    } else {
        *remaining = Fixed::from_bits((next + restored) as i64);
        damage - restored as i64
    }
}

pub(super) fn step(
    t: &mut Entity,
    def: &UnitDef,
    db: &ContentDb,
    subsystems: &mut Subsystems,
    mut row: SubsystemRow,
    holds: u8,
) {
    if row.derelict || t.flags.contains(UnitFlags::DYING) || t.is_unfinished() {
        return;
    }
    let mut progress = subsystems.a1_recovery(t.id);
    for n in 0..row.damage.len() {
        let bit = 1 << n;
        if row.damage[n] == 0 {
            progress.remaining[n] = Fixed::ZERO;
            progress.damage_disabled &= !bit;
            continue;
        }
        let damaged_off = progress.damage_disabled & bit != 0;
        if holds & bit != 0 || system_off(t, &row, n) && !damaged_off || def.system_hit_points[n] <= Fixed::ZERO {
            continue;
        }
        row.damage[n] = restored(row.damage[n], &mut progress.remaining[n], time_per_point(def, db, t, n));
        if row.damage[n] == 0 && damaged_off {
            switch_system(t, &mut row, n, true);
            progress.damage_disabled &= !bit;
        }
    }
    subsystems.edit(t.id, |r| *r = row);
    subsystems.set_a1_recovery(t.id, progress);
}
