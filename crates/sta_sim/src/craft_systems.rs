//! The raw craft-system fields the Roots loader writes (`craft.systems.*`, #2028 batch S1).
//!
//! Rule (read from the loader source and the executable, static; the Armada II family engines
//! alike): a system has two flags, online and permanently disabled, and a maximum. The loader's
//! `active` and `permanentDisable` write the flags raw, `maxHitpoints` the maximum. Every step the
//! engine puts an offline system back online unless it is permanently disabled, a timed disable
//! still runs, its hit points are below its maximum or the maximum is zero. So `active = false` on
//! a whole system lasts one step, and `permanentDisable = true` alone takes nothing offline. The
//! health the loader reads is hit points over that maximum.
//!
//! STA64 keeps the switches as before (the engine and weapon switch bits, the system switch
//! bits) and, per craft, which systems a script took offline that the rule brings back, the
//! permanent flags and the maxima a script wrote. A raw write has none of the side effects the
//! STA64 handlers of the Armada II `Disable*` calls add (an engine stop, emptied shields); the
//! engine's own permanent-disable routine has none either (read from the executable, static).
//! Only that flag reads as permanently disabled: an Armada II `Disable*` call sets it (the call
//! is the engine's permanent-disable routine), a special weapon's timed disable and a hit that
//! destroys a system do not (read from the executable, static). `active = true` is raw too: it
//! switches on even a system a hit destroyed, which then stays on at zero hit points until a hit
//! takes it out again.
//!
//! The maximum is the one the engine's repairs mend to: a system goes up to the written maximum, above its
//! class's points or short of them, and counts as whole there (read from the executable, static). STA64 counts
//! a system's damage from the class's points, so one mended past them has damage below zero
//! ([`Sim::whole_at`]). A system whose class gives it no points gets them from repairs up to a written
//! maximum and then comes online, as any system below its maximum does.
//!
//! Saved, and hashed once any row exists.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed};

use crate::combat::damage::SubsystemRow;
use crate::combat::system_rules::SystemSwitch;
use crate::command::{Subsystem, SystemField};
use crate::system_holds::SYSTEMS;
use crate::view::UnitFlags;
use crate::world::{Entities, EntityKind, Fnv};
use crate::Sim;

/// One craft's script-written system fields; the default row is never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) struct Row {
    /// Bit `n`: system `n` was taken offline by `active = false` and comes back when it may.
    pub returning: u8,
    /// Bit `n`: system `n` is permanently disabled.
    pub permanent: u8,
    /// System `n`'s maximum for this craft, in whole points, once written.
    pub max: [Option<i32>; 5],
}

/// Every craft's rows, ascending id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CraftSystems(BTreeMap<EntityId, Row>);

/// What scripts read of one craft's systems ([`crate::script_reads::ScriptReadsView::systems`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemRow {
    pub id: EntityId,
    /// Bit `n`: system `n` carries the permanent-disable flag.
    pub permanent: u8,
    /// System `n`'s maximum written for this craft.
    pub max: [Option<i32>; 5],
}

impl CraftSystems {
    /// The craft with a row, ascending.
    pub(crate) fn ids(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.0.keys().copied()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn edit(&mut self, id: EntityId, f: impl FnOnce(&mut Row)) {
        let mut row = self.0.remove(&id).unwrap_or_default();
        f(&mut row);
        if row != Row::default() {
            self.0.insert(id, row);
        }
    }

    pub(crate) fn get(&self, id: EntityId) -> Row {
        self.0.get(&id).copied().unwrap_or_default()
    }

    /// A captured vessel retains script disable latches and overrides.
    pub(crate) fn transfer(&mut self, old: EntityId, new: EntityId) {
        if let Some(row) = self.0.remove(&old) {
            self.0.insert(new, row);
        }
    }

    pub(crate) fn forget(&mut self, id: EntityId) {
        self.0.remove(&id);
    }

    pub(crate) fn rows(&self) -> Vec<(EntityId, Row)> {
        let CraftSystems(rows) = self;
        rows.iter().map(|(&id, &r)| (id, r)).collect()
    }

    /// Rows out of order, of anything but a live craft or station, or default are refused.
    pub(crate) fn restore(rows: Vec<(EntityId, Row)>, units: &Entities) -> Option<Self> {
        let vessel = |id: EntityId| units.get(id).is_some_and(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station));
        if rows.windows(2).any(|w| w[0].0 >= w[1].0) || rows.iter().any(|&(id, r)| !vessel(id) || r == Row::default() || (r.returning | r.permanent) & !0b1_1111 != 0) {
            return None;
        }
        Some(Self(rows.into_iter().collect()))
    }

    /// Nothing is hashed while empty.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("craft-systems-v1");
        for (&id, r) in &self.0 {
            h.u64(u64::from(id.0));
            h.u64(u64::from(r.returning) | u64::from(r.permanent) << 8);
            for max in r.max {
                h.u64(max.map_or(0, |m| (i64::from(m) as u64) << 1 | 1));
            }
        }
    }
}

/// Whether a script made the craft or station `id` one that cannot die.
fn cannot_die(units: &crate::world::Entities, id: EntityId) -> bool {
    units.get(id).is_some_and(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station) && u.flags.contains(UnitFlags::IMMORTAL))
}

impl Sim {
    pub(crate) fn system_switched_off(&self, id: EntityId, n: usize) -> bool {
        let Some(u) = self.units.get(id) else { return false };
        match SYSTEMS[n] {
            Subsystem::Engines => u.flags.contains(UnitFlags::ENGINES_OFF),
            Subsystem::Weapons => u.flags.contains(UnitFlags::WEAPONS_OFF),
            _ => self.subsystems.get(id).is_some_and(|r| r.off & (1 << n) != 0),
        }
    }

    /// The switch alone, raw: no engine stop, no emptied shields.
    pub(crate) fn set_system_switch(&mut self, id: EntityId, n: usize, off: bool) {
        match SYSTEMS[n] {
            Subsystem::Engines => { self.set_flag(id, UnitFlags::ENGINES_OFF, off); }
            Subsystem::Weapons => { self.set_flag(id, UnitFlags::WEAPONS_OFF, off); }
            _ => self.subsystems.edit(id, |r| r.off = if off { r.off | 1 << n } else { r.off & !(1 << n) }),
        }
    }

    /// `Edit::CraftSystem`.
    pub(crate) fn edit_craft_system(&mut self, id: EntityId, sub: Subsystem, field: SystemField) -> bool {
        let live = self.units.get(id).is_some_and(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station) && !u.flags.contains(UnitFlags::DYING));
        if !live {
            return false;
        }
        let n = crate::combat::damage::system(sub);
        let bit = 1u8 << n;
        match field {
            SystemField::Active(on) => {
                // The Armada II family: raw, as the loader writes the flag, so a system a hit
                // destroyed goes back on at zero hit points and loses its latch (no repair is
                // waiting to switch it on). Elsewhere a destroyed system keeps its latch and stays
                // off until the repair that makes it whole.
                let latched = self.subsystems.get(id).is_some_and(|r| r.destroyed(n));
                if on && latched && self.systems_have_two_flags() {
                    self.subsystems.edit(id, |r| r.set_destroyed(n, false));
                }
                if !(on && latched) || self.systems_have_two_flags() {
                    self.set_system_switch(id, n, !on);
                }
                self.craft_systems.edit(id, |r| r.returning = if on { r.returning & !bit } else { r.returning | bit });
            }
            SystemField::PermanentDisable(on) => {
                // Cleared on a system that is off: the step rule may bring it back now.
                let off = self.system_switched_off(id, n);
                self.craft_systems.edit(id, |r| {
                    r.permanent = if on { r.permanent | bit } else { r.permanent & !bit };
                    if !on && off {
                        r.returning |= bit;
                    }
                });
            }
            SystemField::MaxHitpoints(max) => {
                // A system the class gives no points started offline; the engine's repairs mend it
                // to the written maximum and its step rule then brings it online.
                let absent = self.system_points(id, n).is_some_and(|[_, _, full]| full <= Fixed::ZERO);
                let returns = absent && max > 0 && self.system_switched_off(id, n);
                self.craft_systems.edit(id, |r| {
                    r.max[n] = Some(max);
                    if returns {
                        r.returning |= bit;
                    }
                });
            }
        }
        true
    }

    /// System `n`'s hit points, the maximum a script wrote (else the class's) and the class's
    /// full points: `[now, maximum, full]`. The class's points are the game's own (the content
    /// load applies each game's minimal system and bonus to `system_hit_points`, #2122).
    pub(crate) fn system_points(&self, id: EntityId, n: usize) -> Option<[Fixed; 3]> {
        let u = self.units.get(id)?;
        let def = self.content.as_deref()?.unit(u.def)?;
        let full = def.system_hit_points[n];
        let damage = Fixed::from_bits(self.subsystems.get(id).map_or(0, |r| r.damage[n]));
        let max = self.craft_systems.get(id).max[n].map_or(full, Fixed::from_int);
        Some([(full - damage).max(Fixed::ZERO), max, full])
    }

    /// The step rule: each system a script took offline comes back on unless it is permanently
    /// disabled, a timed disable runs, it is below its maximum or the maximum is zero. Run before
    /// the step's commands, so a system switched off by a command stays off for that step.
    pub(crate) fn step_craft_systems(&mut self) {
        if self.craft_systems.is_empty() {
            return;
        }
        for (id, row) in self.craft_systems.rows() {
            for n in (0..5).filter(|&n| row.returning & (1 << n) != 0 && row.permanent & (1 << n) == 0) {
                let timed = self.system_holds().timed(id, SYSTEMS[n], self.clock);
                let destroyed = self.subsystems.get(id).is_some_and(|r| r.destroyed(n));
                let Some([now, max, _]) = self.system_points(id, n) else { continue };
                if timed || destroyed || max <= Fixed::ZERO || now < max {
                    continue;
                }
                self.set_system_switch(id, n, false);
                self.craft_systems.edit(id, |r| r.returning &= !(1 << n));
            }
        }
    }

    /// A timed effect does not reach the engines of a craft that cannot die (the engine asks at every
    /// tick of the effect; read from the executable, static): what this tick's effects gave ends here.
    pub(crate) fn free_protected_engines(&mut self) {
        if !self.content.as_deref().is_some_and(|db| crate::combat::rules::CannotDieRules::of(db.profile()).engines_ignore_timed_effects) {
            return;
        }
        let units = &self.units;
        self.specials.free_engines(|id| cannot_die(units, id));
    }

    /// Whether timed effects pass over the engines of `id` ([`Sim::free_protected_engines`]).
    pub(crate) fn engines_spared(&self, id: EntityId) -> bool {
        self.content.as_deref().is_some_and(|db| crate::combat::rules::CannotDieRules::of(db.profile()).engines_ignore_timed_effects)
            && cannot_die(&self.units, id)
    }

    /// System `n` of `id` is off and comes back on under the step rule once it may.
    pub(crate) fn mark_returning(&mut self, id: EntityId, n: usize) {
        if self.system_switched_off(id, n) {
            self.craft_systems.edit(id, |r| r.returning |= 1 << n);
        }
    }

    /// Whether a yard or a repair ship has system `n` of `id` to mend: its `damage` leaves it below its maximum and the
    /// system does not carry the permanent-disable flag. A running disable timer only makes them wait (read from the
    /// executable, static).
    pub(crate) fn system_needs_repair(&self, id: EntityId, n: usize, damage: i64) -> bool {
        self.whole_at(id, n).is_some_and(|whole| damage > whole) && !self.permanently_disabled(id, n)
    }

    /// The damage, in the bits of a subsystem row, at which system `n` of `id` stands at its maximum and every repair
    /// ends: zero, but above it where a script wrote a maximum short of the class's points and below it where it
    /// wrote one past them. `None`: the maximum is zero or less, so there is nothing to mend.
    pub(crate) fn whole_at(&self, id: EntityId, n: usize) -> Option<i64> {
        let [_, max, full] = self.system_points(id, n)?;
        (max > Fixed::ZERO).then(|| full.to_bits().saturating_sub(max.to_bits()))
    }

    /// Whether a repair has anything to do on system `n` of `id`, whose subsystem row is `row`: it is below its
    /// maximum, or a hit destroyed it and a script then wrote the maximum down to what it has.
    pub(crate) fn unmended(&self, id: EntityId, n: usize, row: &SubsystemRow) -> bool {
        self.whole_at(id, n).is_some_and(|whole| row.damage[n] > whole || row.destroyed(n))
    }

    /// Whether system `n` of `id` carries the permanent-disable flag. Every repair of the Armada
    /// II family skips such a system and nothing switches it back on (read from the executable,
    /// static).
    pub(crate) fn permanently_disabled(&self, id: EntityId, n: usize) -> bool {
        self.systems_have_two_flags() && self.craft_systems.get(id).permanent & (1 << n) != 0
    }

    /// Whether a system has an online and a permanent-disable flag ([`SystemSwitch::OnlineAndPermanent`]).
    pub(crate) fn systems_have_two_flags(&self) -> bool {
        self.content.as_deref().is_some_and(|db| SystemSwitch::of(db.profile()) == SystemSwitch::OnlineAndPermanent)
    }

    /// An Armada II `Disable<System>(on)` call in the Armada II family: the engine's
    /// permanent-disable routine, so it sets or clears the same flag `permanentDisable` reads and
    /// the repairs honour (read from the executable, static). Other profiles keep no row.
    pub(crate) fn note_a2_disable(&mut self, id: EntityId, sub: Subsystem, on: bool) {
        if !self.systems_have_two_flags()
            || !self.units.get(id).is_some_and(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station))
        {
            return;
        }
        let bit = 1u8 << crate::combat::damage::system(sub);
        self.craft_systems.edit(id, |r| r.permanent = if on { r.permanent & !bit } else { r.permanent | bit });
    }

    /// An Armada II `Disable<System>(false)` call in the Armada II family: the engine's
    /// permanent-disable routine with the flag cleared, which only clears the flag. The system
    /// comes back at the next update under the step rule, when it is whole and no timed disable
    /// runs (read from the executable, static). True when the call is handled so; other profiles
    /// switch the system on at once. A system the class gives no hit points started offline
    /// ([`Sim::absent_systems_off`]) and stays off: the step rule never brings back a system
    /// whose maximum is zero, nor one whose maximum a script wrote as zero. Content built in code
    /// that gives a system no hit points without marking it absent models no such system and
    /// keeps the immediate switch.
    pub(crate) fn a2_enable_clears_flag(&mut self, id: EntityId, sub: Subsystem) -> bool {
        let n = crate::combat::damage::system(sub);
        if !self.systems_have_two_flags()
            || !self.units.get(id).is_some_and(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station) && !u.flags.contains(UnitFlags::DYING))
            || !self.system_points(id, n).is_some_and(|[_, _, full]| full > Fixed::ZERO || self.system_absent(id, n))
        {
            return false;
        }
        self.note_a2_disable(id, sub, true);
        self.mark_returning(id, n);
        true
    }

    /// A new craft or station of the Armada II family starts each system its class gives no hit
    /// points offline ([`sta_content::UnitDef::systems_absent`]): the engine's system set-up
    /// writes the system's online state as "hit points above zero" and every craft copies its
    /// class's systems (read from the executables, static). Nothing in the engine brings such a
    /// system back; a script's raw `active = true` still does.
    pub(crate) fn absent_systems_off(&mut self, id: EntityId) {
        if !self.systems_have_two_flags() {
            return;
        }
        let Some(u) = self.units.get(id).filter(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station)) else { return };
        let Some(absent) = self.content.as_deref().and_then(|db| db.unit(u.def)).map(|d| d.systems_absent) else { return };
        for n in (0..5).filter(|n| absent & (1 << n) != 0) {
            self.set_system_switch(id, n, true);
        }
    }

    /// Whether the class of `id` has no system `n` ([`sta_content::UnitDef::systems_absent`]).
    pub(crate) fn system_absent(&self, id: EntityId, n: usize) -> bool {
        self.units.get(id).and_then(|u| self.content.as_deref()?.unit(u.def)).is_some_and(|d| d.systems_absent & (1 << n) != 0)
    }

    /// What scripts read of each craft's systems, ascending id. The Armada II family: every craft
    /// with a row, the flag alone. Elsewhere also every craft with a system switched off, which
    /// reads as permanently disabled unless the step rule brings it back.
    pub(crate) fn craft_system_rows(&self) -> Vec<SystemRow> {
        if !self.systems_have_two_flags() {
            return self.craft_system_rows_elsewhere();
        }
        self.craft_systems.0.iter()
            .filter(|(id, _)| self.units.get(**id).is_some_and(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station)))
            .filter(|(_, row)| row.permanent != 0 || row.max.iter().any(Option::is_some))
            .map(|(&id, row)| SystemRow { id, permanent: row.permanent, max: row.max })
            .collect()
    }

    fn craft_system_rows_elsewhere(&self) -> Vec<SystemRow> {
        let mut ids: Vec<EntityId> = self.craft_systems.0.keys().copied().collect();
        ids.extend(self.units.iter().filter(|u| u.flags.contains(UnitFlags::ENGINES_OFF) || u.flags.contains(UnitFlags::WEAPONS_OFF)).map(|u| u.id));
        ids.extend(self.subsystems.to_rows().into_iter().filter(|(_, r)| r.switches() != 0).map(|(id, _)| id));
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .filter(|&id| self.units.get(id).is_some_and(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station)))
            .filter_map(|id| {
                let row = self.craft_systems.get(id);
                let switched = (0..5).filter(|&n| self.system_switched_off(id, n)).fold(0u8, |bits, n| bits | 1 << n);
                let permanent = row.permanent | (switched & !row.returning);
                (permanent != 0 || row.max.iter().any(Option::is_some)).then_some(SystemRow { id, permanent, max: row.max })
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "craft_systems_tests.rs"]
mod tests;
