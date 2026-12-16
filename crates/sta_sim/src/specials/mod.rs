//! Special abilities and special energy (SIM-14), with Cloak the first.
//!
//! What content gives us (typed `UnitDef`/`WeaponDef` fields, read from the
//! ODF keys named here by the content loader; the sim reads no raw ODF, D9;
//! gaps listed below):
//! - Unit: `maxSpecialEnergy` and `specialEnergyRate` (per second;
//!   `special_energy_max`, `special_energy_rate`). A unit
//!   with `maxSpecialEnergy > 0` has an energy pool, full at its first tick
//!   unless set by `Edit::SetEnergy`, refilled at the rate within 0..max.
//!   Mission/bench energy edits apply before that tick's refill/cloak drain.
//! - A special is a hardpoint whose weapon's class label the [`SpecialKind`]
//!   dispatch knows (`cloakingdevice`, `cloakingdeviceimp`). Special weapons
//!   never fire as weapons (`weapons.rs` skips them). An `Order::Special`
//!   names a special by `slot`, counting the unit's specials in hardpoint
//!   order; `Order::Cloak` engages or disengages the unit's cloak directly.
//! - Cloak weapon keys: `effectTimer` (seconds to engage, and to disengage;
//!   absent: the engines' default for the cloak classes, in `sta_content`), `energyDrainRate` (per second while
//!   fully cloaked; the phase cloak and the Fleet Operations cloak only, a
//!   plain `cloakingdevice` never drains), `specialEnergyCost` (paid once when
//!   the engage is accepted; the order is rejected without it),
//!   `disableWeapons` (Fleet Operations cloak only, default 1: the unit cannot
//!   fire from engage to the end of disengage; with 0 it can). The stock
//!   devices always hold the weapons (interim: the stock fire gates are
//!   finer, see TODO.md). Firing never decloaks. `decloakOnHit` is ours, not
//!   in stock ODFs: 1 makes a hit decloak.
//!
//! Cloak states: engaging (still visible, timer), cloaked
//! (`UnitFlags::CLOAKED`, so `sensors.rs` hides it from every other team),
//! disengaging (visible again, weapons still off until the timer ends).
//! `SimEvent::CloakChanged { on: true }` comes when the unit becomes cloaked,
//! `{ on: false }` when it stops being so (the start of disengaging). Running
//! out of energy disengages. Special energy does not refill in any cloak
//! state. A toggle (`Order::Special`, the cloak button) is ignored while any
//! cloak engages or disengages (the Fleet Operations device, too, acts on a
//! trigger only while off or fully cloaked); a decloak order (`Order::Cloak`) is
//! ignored while engaging in Armada I and II and finishes the engage and
//! starts a full disengage in the Fleet Operations profiles (all read from
//! the executable, static). Cloaked units are not picked as targets by other
//! teams (`weapons.rs`).
//!
//! Weapons are blocked through `UnitFlags::WEAPONS_OFF`, which the bench's
//! `Weapons` edit also uses; this module clears it only if it set it.
//!
//! Fleet Operations 4 cloak control and shield holds use the shared timed effects.
//!
//! State is in the digest and the snapshot only once any exists, so sims with
//! no special-capable unit keep their digests.

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, UnitDef, WeaponDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Tick};

use crate::event::SimEvent;
use crate::view::UnitFlags;
use crate::world::{Entities, Fnv, Table};

pub(crate) mod a1;
mod a2;
mod a1_support;
pub(crate) mod automatic;
pub use a1::{EffectView, ScrambleView, SpecialView, StatusKind, StatusView, a1_special_active, a1_special_ready, a1_special_researched, a1_special_target_ok};
pub use a1::researched_in_view as a1_weapon_researched;
pub(crate) use a1::pd_enabled;
pub use a2::{a2_special_can_snap_to_entity, galaxy_separation_product, a2_special_ready, a2_special_researched, a2_special_target_ok};

/// The special abilities the sim knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SpecialKind {
    Cloak,
    /// A point-defence weapon, toggled like a special when
    /// `Features::pd_energy` is on (SIM-34; `combat/pd.rs` runs it).
    PointDefence,
    Replace,
    A1(sta_content::A1SpecialKind),
    A2(sta_content::A2Target),
}

impl SpecialKind {
    /// The ability a weapon definition stands for, if any.
    pub fn of(w: &WeaponDef) -> Option<SpecialKind> {
        match w.class.0.as_str() {
            "cloakingdevice" | "cloakingdeviceimp" | "phasecloakdevice" => Some(SpecialKind::Cloak),
            _ if w.replace.is_some() => Some(SpecialKind::Replace),
            _ if w.kind == sta_content::WeaponKind::PointDefence => Some(SpecialKind::PointDefence),
            _ if w.a2_special.is_some() => w.a2_special.map(|s| SpecialKind::A2(s.target)),
            _ => w.a1_special.map(|s| SpecialKind::A1(s.kind)),
        }
    }
}

/// Is this weapon a special rather than something that fires?
pub fn is_special(w: &WeaponDef) -> bool {
    SpecialKind::of(w).is_some()
}

/// A unit's special energy limits, from its ODF.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnergyDef {
    pub max: Fixed,
    /// Per tick.
    pub rate: Fixed,
}

pub fn energy_def(u: &UnitDef) -> Option<EnergyDef> {
    (u.special_energy_max > Fixed::ZERO).then(|| EnergyDef {
        max: u.special_energy_max,
        rate: per_tick(u.special_energy_rate),
    })
}

fn per_tick(per_second: Fixed) -> Fixed {
    per_second / Fixed::from_int(TICK_HZ as i32)
}

/// A unit's cloak, from its cloaking device's ODF.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CloakDef {
    /// Ticks to engage, and to disengage.
    pub ticks: Tick,
    /// Energy per tick while fully cloaked.
    pub drain: Fixed,
    pub cost: Fixed,
    pub disable_weapons: bool,
    pub decloak_on_hit: bool,
    pub phased: bool,
    /// The device's weapon, for the sounds of a state change.
    pub weapon: sta_core::ContentKey,
    /// A stock engine device (not the Fleet Operations hook's cloak).
    pub stock_class: bool,
    /// The Fleet Operations hook's cloak: a request short of energy stays pending, and a decloak
    /// starts the recloak timer.
    pub fleet: bool,
    /// Ticks after a decloak before the Fleet Operations cloak engages again: the weapon's
    /// `shotDelay` (read from the hook DLLs, static). 0 for the stock devices.
    pub recloak: Tick,
    /// The recloak wait is scaled by the unit's crew reload factor, as a shot's reload is
    /// (`crew_weapon_delay` and the device's `crewAffectsWeaponDelay`): the hook restarts the
    /// device's shot timer through the engine's own reset (read from the hook DLLs and the
    /// executable, static).
    pub recloak_crew: bool,
}

/// The unit's specials in hardpoint order.
pub fn specials_of<'a>(
    db: &'a ContentDb,
    u: &'a UnitDef,
) -> impl Iterator<Item = (SpecialKind, &'a WeaponDef)> {
    specials_indexed(db, u).map(|(_, k, w)| (k, w))
}

/// The unit's specials with their hardpoint index, in hardpoint order.
pub fn specials_indexed<'a>(
    db: &'a ContentDb,
    u: &'a UnitDef,
) -> impl Iterator<Item = (usize, SpecialKind, &'a WeaponDef)> {
    let supported = || u.hardpoints.iter().enumerate().filter_map(|(i, h)| {
        let w = db.weapon(h.weapon.key)?;
        let kind = SpecialKind::of(w)?;
        let enabled = kind != SpecialKind::PointDefence || pd_enabled(db, w);
        enabled.then_some((i, kind, w))
    });
    // Existing cloak and point-defence slot numbers are used by scripts and AI.
    supported().filter(|(_, kind, _)| *kind != SpecialKind::Replace)
        .chain(supported().filter(|(_, kind, _)| *kind == SpecialKind::Replace))
}

pub(crate) fn with_assimilated<'a, 'iter>(
    db: &'a ContentDb, u: &'a UnitDef, extra: impl Iterator<Item = sta_core::ContentKey> + 'iter,
) -> impl Iterator<Item = (usize, SpecialKind, &'a WeaponDef)> + 'iter where 'a: 'iter {
    specials_indexed(db, u).chain(extra.enumerate().filter_map(|(index, key)| {
        let weapon = db.weapon(key)?;
        Some((u.hardpoints.len() + index, SpecialKind::of(weapon)?, weapon))
    }))
}

/// The stock finale scripts a Mass Transwarp exit beyond the playable map.
pub(crate) fn authored_a1_gate_exit(db: &ContentDb, player: PlayerId, weapon: &WeaponDef) -> bool {
    db.profile() == sta_content::Profile::Sta1Classic && player == PlayerId::SCRIPT
        && weapon.a2_special.is_some_and(|special| special.effect == sta_content::A2Effect::TranswarpGate)
}

/// Specials in command-slot order, including technology installed on this craft.
pub fn specials_in_view<'a>(
    db: &'a ContentDb, u: &'a UnitDef, view: &'a crate::WorldView, id: EntityId,
) -> impl Iterator<Item = (SpecialKind, &'a WeaponDef)> + 'a {
    specials_indexed_in_view(db, u, view, id).map(|(_, kind, weapon)| (kind, weapon))
}

/// Specials paired with the firing-event hardpoint index.
pub fn specials_indexed_in_view<'a>(
    db: &'a ContentDb, u: &'a UnitDef, view: &'a crate::WorldView, id: EntityId,
) -> impl Iterator<Item = (usize, SpecialKind, &'a WeaponDef)> + 'a {
    with_assimilated(db, u, view.a1_specials.assimilated_for(id))
}

/// The `Order::Special` slot of the unit's point-defence weapon, when point
/// defence is a toggled special for it (`Features::pd_energy`). A HUD button
/// or a controller sends `Order::Special { slot, .. }` with it (SIM-37).
pub fn point_defence_slot(db: &ContentDb, u: &UnitDef) -> Option<u8> {
    specials_indexed(db, u).position(|(_, k, _)| k == SpecialKind::PointDefence).map(|n| n as u8)
}

/// Whether the pool holds enough energy to switch on a toggleable PD weapon.
/// Switching off does not require energy.
pub fn point_defence_has_energy(db: &ContentDb, weapon: &WeaponDef, energy: Option<Fixed>) -> bool {
    let a1 = weapon.a1_special.is_some_and(|s| s.kind == sta_content::A1SpecialKind::PointDefense);
    match energy {
        Some(energy) if db.weapon_features(weapon).pd_debt_timer || (db.profile().is_armada2() && !a1) => {
            energy >= weapon.energy_cost
        }
        Some(energy) => energy > Fixed::ZERO || weapon.energy_cost == Fixed::ZERO,
        None => weapon.energy_cost == Fixed::ZERO,
    }
}

pub fn cloak_def(db: &ContentDb, u: &UnitDef) -> Option<CloakDef> {
    let (_, w) = specials_of(db, u).find(|s| s.0 == SpecialKind::Cloak)?;
    Some(CloakDef {
        ticks: w.effect_ticks,
        drain: per_tick(w.energy_drain),
        cost: w.energy_cost,
        disable_weapons: w.disable_weapons,
        decloak_on_hit: w.decloak_on_hit,
        phased: w.class.0 == "phasecloakdevice" || w.fleet_cloak.is_some_and(|c| c.phase),
        weapon: w.key,
        stock_class: matches!(w.class.0.as_str(), "cloakingdevice" | "phasecloakdevice"),
        fleet: w.fleet_cloak.is_some(),
        recloak: if w.fleet_cloak.is_some() { w.refire } else { 0 },
        recloak_crew: db.weapon_features(w).crew_weapon_delay && w.base.crew_affects_weapon_delay != Some(false),
    })
}

/// Where a unit is in its cloak. No row: not cloaked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CloakState {
    /// Ticks left.
    Engaging(Tick),
    Cloaked,
    /// Ticks left.
    Disengaging(Tick),
}

/// Specials state of the whole sim.
#[derive(Debug, Clone, Default)]
pub struct Specials {
    /// Special energy of units that have a pool.
    energy: Table<Fixed>,
    /// Pool maximums a mission wrote (`Edit::MaxSpecialEnergy`); the definition's otherwise.
    max: Table<Fixed>,
    cloak: Table<CloakState>,
    /// Fleet Operations cloaks asked to engage with too little special energy: the request stays
    /// and engages once the pool holds the cost (the hooks keep the trigger; stock drops it).
    pending: Table<()>,
    /// Ticks left before a Fleet Operations cloak may engage again after a decloak.
    recloak: Table<Tick>,
    /// Units whose `WEAPONS_OFF` this module set.
    muted: Table<()>,
    /// State changes of a cloak not yet said as [`SimEvent::CloakStarted`]; flushed by the step
    /// that follows (never carried over a tick boundary, so neither hashed nor saved).
    started: Vec<(EntityId, bool, CloakDef)>,
    /// The crew reload factor of each slowed unit, ascending id (`Sim::crew_weapon_delays`). Set by
    /// the sim at the start of each tick; not state of its own (neither hashed nor saved).
    crew_delay: Vec<(EntityId, Fixed)>,
    pub(crate) a1: a1::State,
    pub(crate) a2: a2::State,
}

/// The Fleet Operations cloak's pending requests and recloak timers (snapshot format 122).
pub(crate) type FleetCloakRows = (Vec<EntityId>, Vec<(EntityId, Tick)>);

/// [`Specials`] as the snapshot stores it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SpecialsRec {
    pub energy: Vec<(EntityId, Fixed)>,
    pub cloak: Vec<(EntityId, CloakState)>,
    /// Saved as a section of its own after the craft names (snapshot format 122), so the record's
    /// layout stays that of the earlier formats.
    #[serde(skip)]
    pub pending: Vec<EntityId>,
    #[serde(skip)]
    pub recloak: Vec<(EntityId, Tick)>,
    pub muted: Vec<EntityId>,
    a1: a1::Record,
    a2: a2::State,
}

impl Specials {
    /// The craft's weapons system is destroyed or the craft is derelict.
    fn weapons_destroyed(id: EntityId, def: &sta_content::UnitDef, subsystems: &crate::combat::damage::Subsystems) -> bool {
        let index = crate::combat::damage::system(crate::command::Subsystem::Weapons);
        let health = def.system_hit_points[index];
        subsystems.get(id).is_some_and(|s| s.derelict || (health > Fixed::ZERO && s.damage[index] >= health.to_bits()))
    }

    pub(crate) fn a1_cloak_only_weapon_hold(&self, id: EntityId, def: &sta_content::UnitDef, subsystems: &crate::combat::damage::Subsystems) -> bool {
        self.muted.get(id).is_some() && !Self::weapons_destroyed(id, def, subsystems)
    }

    /// A script can switch the actual weapons system while a cloak is holding it (Armada I, and
    /// Roots, whose point defence fires under the cloak's hold but not with the weapons switched
    /// off): switching off drops the cloak's hold, so the weapons stay off after the cloak;
    /// switching on during a cloak that holds the weapons keeps them held. INTERIM for Roots:
    /// derived from the flag the cloak and the switch share there, not measured.
    pub(crate) fn edit_weapons_under_cloak(&mut self, db: &ContentDb, unit: &crate::Unit, enabled: bool) -> bool {
        let hold = enabled && self.cloak.get(unit.id).is_some()
            && self.effective_cloak(db, unit).is_some_and(|cloak| cloak.disable_weapons);
        if hold {
            self.muted.insert(unit.id, ());
        } else {
            self.muted.remove(unit.id);
        }
        !enabled || hold
    }

    pub fn is_empty(&self) -> bool {
        self.energy.is_empty() && self.max.is_empty() && self.cloak.is_empty() && self.pending.is_empty() && self.recloak.is_empty() && self.muted.is_empty() && self.a1.is_empty() && self.a2.is_empty()
    }

    pub fn energy_of(&self, id: EntityId) -> Option<Fixed> {
        self.energy.get(id).copied()
    }

    /// The unit's maximum special energy: the one a mission wrote, else its definition's.
    pub fn max_energy(&self, id: EntityId, def: &UnitDef) -> Fixed {
        self.max.get(id).copied().unwrap_or(def.special_energy_max)
    }

    /// The unit's pool limits: [`energy_def`] with the maximum a mission wrote.
    pub fn pool(&self, id: EntityId, def: &UnitDef) -> Option<EnergyDef> {
        energy_def(def).map(|e| EnergyDef { max: self.max_energy(id, def), ..e })
    }

    /// `Edit::MaxSpecialEnergy`: the unit's maximum, written raw as the loader does, within
    /// 0..1e9 (STA64's bounds). The energy is left as it is: the refill and the energy edits
    /// clamp to the new maximum. The pool is made (full, at the old maximum) if it was not yet.
    /// False for a unit with no pool.
    pub(crate) fn set_max_energy(&mut self, units: &Entities, db: &ContentDb, id: EntityId, to: Fixed) -> bool {
        let Some(def) = units.get(id).filter(|unit| unit.hull[0] > Fixed::ZERO).and_then(|unit| db.unit(unit.def)) else {
            return false;
        };
        let Some(pool) = self.pool(id, def) else { return false };
        let max = to.max(Fixed::ZERO).min(Fixed::from_int(1_000_000_000));
        if self.energy.get(id).is_none() {
            self.energy.insert(id, pool.max);
        }
        self.max.insert(id, max);
        true
    }

    /// The written maximums, ascending id, for the snapshot.
    pub(crate) fn max_rows(&self) -> Vec<(EntityId, Fixed)> {
        self.max.iter().map(|(i, m)| (i, *m)).collect()
    }

    /// Restore [`Specials::max_rows`]; `None` for rows out of order or a negative maximum.
    pub(crate) fn restore_max(&mut self, rows: Vec<(EntityId, Fixed)>) -> Option<()> {
        if rows.iter().any(|r| r.1 < Fixed::ZERO) {
            return None;
        }
        self.max = Table::from_rows(rows)?;
        Some(())
    }

    pub(crate) fn set_energy(&mut self, units: &Entities, db: &ContentDb, id: EntityId, to: Fixed) -> bool {
        let Some(def) = units
            .get(id)
            .filter(|unit| unit.hull[0] > Fixed::ZERO)
            .and_then(|unit| db.unit(unit.def))
            .and_then(|d| self.pool(id, d))
        else {
            return false;
        };
        self.energy.insert(id, to.max(Fixed::ZERO).min(def.max));
        true
    }

    /// The unit's special-energy pool, for the point-defence drain.
    pub(crate) fn energy_mut(&mut self, id: EntityId) -> Option<&mut Fixed> {
        self.energy.get_mut(id)
    }

    /// Make the unit's pool now if it has one and it has not been made yet
    /// (pools start full at the first step; an order may come first).
    pub(crate) fn ensure_pool(&mut self, id: EntityId, def: &UnitDef) {
        if self.energy.get(id).is_none()
            && let Some(e) = self.pool(id, def)
        {
            self.energy.insert(id, e.max);
        }
    }

    /// The renderer's cloak rows, ascending id.
    pub(crate) fn cloak_rows(&self, db: Option<&ContentDb>, units: &Entities) -> Vec<crate::view::CloakRow> {
        use crate::view::{CloakPhase, CloakRow};
        let Some(db) = db else { return Vec::new() };
        self.cloak
            .iter()
            .filter_map(|(id, state)| {
                let total = self.effective_cloak(db, units.get(id)?)?.ticks;
                let (phase, left) = match *state {
                    CloakState::Engaging(n) => (CloakPhase::Engaging, n),
                    CloakState::Cloaked => (CloakPhase::Cloaked, 0),
                    CloakState::Disengaging(n) => (CloakPhase::Disengaging, n),
                };
                Some(CloakRow { id, phase, left, total })
            })
            .collect()
    }

    /// No unit has a cloak state.
    pub(crate) fn cloak_is_empty(&self) -> bool {
        self.cloak.is_empty()
    }

    pub fn cloak_state(&self, id: EntityId) -> Option<CloakState> {
        self.cloak.get(id).copied()
    }

    pub(crate) fn phased(&self, db: &ContentDb, unit: &crate::world::Entity) -> bool {
        self.cloak_state(unit.id) == Some(CloakState::Cloaked)
            && self.effective_cloak(db, unit).is_some_and(|c| c.phased)
    }

    fn effective_cloak(&self, db: &ContentDb, unit: &crate::world::Entity) -> Option<CloakDef> {
        let mut def = cloak_def(db, db.unit(unit.def)?)?;
        if let Some(control) = self.fleet_cloak_control(db, unit.id) {
            def.phased = control.phase;
            def.disable_weapons = control.disable_weapons;
            def.drain = per_tick(control.drain);
        }
        Some(def)
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv, include_fleet_cloak: bool) {
        h.u64(self.energy.len() as u64);
        for (id, e) in self.energy.iter() {
            h.u64(id.0 as u64);
            h.fixed(*e);
        }
        h.u64(self.cloak.len() as u64);
        for (id, c) in self.cloak.iter() {
            h.u64(id.0 as u64);
            let (tag, n) = match *c {
                CloakState::Engaging(n) => (1, n),
                CloakState::Cloaked => (2, 0),
                CloakState::Disengaging(n) => (3, n),
            };
            h.u64(tag);
            h.u64(n);
        }
        // Before snapshot 122 even the two empty lengths were absent.
        if include_fleet_cloak || !self.pending.is_empty() || !self.recloak.is_empty() {
            h.u64(self.pending.len() as u64);
            for (id, _) in self.pending.iter() {
                h.u64(id.0 as u64);
            }
            h.u64(self.recloak.len() as u64);
            for (id, n) in self.recloak.iter() {
                h.u64(id.0 as u64);
                h.u64(*n);
            }
        }
        h.u64(self.muted.len() as u64);
        for (id, _) in self.muted.iter() {
            h.u64(id.0 as u64);
        }
        self.a1.hash_into(h);
        self.a2.hash_into(h);
        // Absent until a mission writes one, so digests without any stay as they were.
        if !self.max.is_empty() {
            h.u64(self.max.len() as u64);
            for (id, m) in self.max.iter() {
                h.u64(id.0 as u64);
                h.fixed(*m);
            }
        }
    }

    pub(crate) fn to_rec(&self) -> SpecialsRec {
        SpecialsRec {
            energy: self.energy.iter().map(|(i, e)| (i, *e)).collect(),
            cloak: self.cloak.iter().map(|(i, c)| (i, *c)).collect(),
            pending: self.pending.iter().map(|(i, _)| i).collect(),
            recloak: self.recloak.iter().map(|(i, n)| (i, *n)).collect(),
            muted: self.muted.iter().map(|(i, _)| i).collect(),
            a1: self.a1.to_rec(),
            a2: self.a2.clone(),
        }
    }

    /// `None` if rows are not ascending by id.
    pub(crate) fn from_rec(r: SpecialsRec) -> Option<Specials> {
        Some(Specials {
            energy: Table::from_rows(r.energy)?,
            cloak: Table::from_rows(r.cloak)?,
            pending: Table::from_rows(r.pending.into_iter().map(|i| (i, ())).collect())?,
            recloak: Table::from_rows(r.recloak)?,
            muted: Table::from_rows(r.muted.into_iter().map(|i| (i, ())).collect())?,
            max: Table::default(),
            started: Vec::new(),
            crew_delay: Vec::new(),
            a1: a1::State::from_rec(r.a1)?,
            a2: r.a2,
        })
    }

    /// An `Order::Cloak`: engage or disengage the listed units of `player`
    /// (any, for scripts and the bench). True when at least one took it.
    pub(crate) fn order_cloak(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        player: PlayerId,
        ids: &[EntityId],
        on: bool,
    ) -> bool {
        let mut any = false;
        for &id in ids {
            any |= self.cloak_one(db, units, player, id, Some(on));
        }
        any
    }

    /// An `Order::Special`: `slot` counts the unit's specials in hardpoint order.
    pub(crate) fn order_special(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        player: PlayerId,
        ids: &[EntityId],
        slot: u8,
    ) -> bool {
        let mut any = false;
        for &id in ids {
            let kind = units
                .get(id)
                .and_then(|u| db.unit(u.def))
                .and_then(|d| specials_of(db, d).nth(slot as usize))
                .map(|s| s.0);
            any |= match kind {
                Some(SpecialKind::Cloak) => self.cloak_one(db, units, player, id, None),
                // Toggled by `Weapons::order_special`, which routes it.
                Some(SpecialKind::PointDefence | SpecialKind::Replace | SpecialKind::A1(_) | SpecialKind::A2(_)) | None => false,
            };
        }
        any
    }

    /// `on`: `None` toggles.
    fn cloak_one(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        player: PlayerId,
        id: EntityId,
        on: Option<bool>,
    ) -> bool {
        let Some(u) = units
            .get(id)
            .filter(|u| (!player.is_player() || u.owner == player) && u.hull[0] > Fixed::ZERO)
        else {
            return false;
        };
        let Some(def) = self.effective_cloak(db, u) else {
            return false;
        };
        if self.energy.get(id).is_none() {
            // Pools start full; the first step would have made it.
            if let Some(e) = db.unit(u.def).and_then(|d| self.pool(id, d)) {
                self.energy.insert(id, e.max);
            }
        }
        let state = self.cloak.get(id).copied();
        let engage = on.unwrap_or(matches!(state, None | Some(CloakState::Disengaging(_))));
        if engage {
            if state.is_some() {
                return false;
            }
            // The Fleet Operations cloak drops a request while its recloak timer runs.
            if self.recloak.get(id).is_some() {
                return false;
            }
            self.try_engage(id, u.flags, def, def.fleet)
        } else {
            match state {
                Some(CloakState::Engaging(_)) if on == Some(false) && decloak_aborts_engage(db.profile()) => {
                    // The Fleet Operations hooks' decloak finishes the engage and decloaks at
                    // once, so the full disengage time runs (read from a hook DLL, static).
                    self.cloak.insert(id, CloakState::Disengaging(def.ticks));
                    self.started.push((id, false, def));
                    self.start_recloak(id, def);
                    true
                }
                Some(CloakState::Cloaked) => {
                    // The flag drops and the event comes with the next step.
                    self.cloak.insert(id, CloakState::Disengaging(def.ticks));
                    self.started.push((id, false, def));
                    self.start_recloak(id, def);
                    true
                }
                _ => false,
            }
        }
    }
}

impl Specials {
    /// Pay and start an engage. Too little energy: the Fleet Operations cloak (`keep`) keeps the
    /// request pending, the stock devices refuse it (read from the hook DLLs and the executable,
    /// static).
    fn try_engage(&mut self, id: EntityId, flags: UnitFlags, def: CloakDef, keep: bool) -> bool {
        let short = match self.energy.get(id) {
            Some(e) => *e < def.cost,
            None => def.cost > Fixed::ZERO,
        };
        if short {
            // A unit without a pool never gets the energy.
            let keep = keep && self.energy.get(id).is_some();
            if keep {
                self.pending.insert(id, ());
            }
            return keep;
        }
        self.pending.remove(id);
        if let Some(e) = self.energy.get_mut(id) {
            *e = *e - def.cost;
        }
        self.cloak.insert(id, CloakState::Engaging(def.ticks));
        self.started.push((id, true, def));
        if def.disable_weapons && !flags.contains(UnitFlags::WEAPONS_OFF) {
            self.muted.insert(id, ());
        }
        true
    }

    /// The immediate cloak of the mission interfaces. Rule (read from the executables, static;
    /// the same routine in Armada I, Armada II, both Fleet Operations engines and Roots): the
    /// device goes straight to fully cloaked from whatever state it is in (an engage is cut
    /// short, a disengage turned back). No ability check runs (research, energy, disabled
    /// weapons), no special energy is paid, no `effectTimer` runs, and neither the engage's sound
    /// and voice nor its alert change happen, so no [`SimEvent::CloakStarted`] is said; the unit
    /// is hidden from that tick on ([`SimEvent::CloakChanged`]) and holds its weapons as any
    /// cloaked unit does.
    fn immediate_cloak(&mut self, db: &ContentDb, units: &mut Entities, id: EntityId, events: &mut Vec<SimEvent>) -> bool {
        let Some(unit) = units.get(id) else { return false };
        let Some(def) = self.effective_cloak(db, unit) else { return false };
        let flags = unit.flags;
        if self.energy.get(id).is_none()
            && let Some(e) = db.unit(unit.def).and_then(|d| self.pool(id, d))
        {
            self.energy.insert(id, e.max);
        }
        self.pending.remove(id);
        self.cloak.insert(id, CloakState::Cloaked);
        if def.disable_weapons && !flags.contains(UnitFlags::WEAPONS_OFF) {
            self.muted.insert(id, ());
        }
        if !flags.contains(UnitFlags::CLOAKED) {
            set_flag(units, id, UnitFlags::CLOAKED, true);
            events.push(SimEvent::CloakChanged { id, on: true });
        }
        true
    }

    /// The Fleet Operations hook's script replacement: when both units have a cloaking device the
    /// new one takes the old one's device state (engage, cloaked, disengage or none; the recloak
    /// timer and a pending request too), overwriting whatever it engaged as it was built (read
    /// from the hook and the Roots executable, static). The hidden flag and held weapons follow.
    pub(crate) fn carry_cloak(&mut self, db: &ContentDb, units: &mut Entities, old: &crate::world::Entity, new: EntityId) {
        let Some(unit) = units.get(new) else { return };
        let (Some(_), Some(def)) = (self.effective_cloak(db, old), self.effective_cloak(db, unit)) else { return };
        let flags = unit.flags;
        let state = self.cloak.get(old.id).copied();
        match state {
            Some(state) => { self.cloak.insert(new, state); }
            None => { self.cloak.remove(new); }
        }
        self.started.retain(|s| s.0 != new);
        match self.recloak.get(old.id).copied() {
            Some(n) => { self.recloak.insert(new, n); }
            None => { self.recloak.remove(new); }
        }
        if self.pending.get(old.id).is_some() { self.pending.insert(new, ()); } else { self.pending.remove(new); }
        if state.is_some() && def.disable_weapons && !flags.contains(UnitFlags::WEAPONS_OFF) {
            self.muted.insert(new, ());
        } else {
            self.muted.remove(new);
        }
        set_flag(units, new, UnitFlags::CLOAKED, old.flags.contains(UnitFlags::CLOAKED));
    }

    /// The Fleet Operations cloak's pending requests and recloak timers, as the snapshot's own
    /// section stores them.
    pub(crate) fn fleet_cloak_rows(&self) -> FleetCloakRows {
        (self.pending.iter().map(|(i, _)| i).collect(), self.recloak.iter().map(|(i, n)| (i, *n)).collect())
    }

    /// Restore [`Specials::fleet_cloak_rows`]; `None` for rows out of order or a timer of zero.
    pub(crate) fn restore_fleet_cloak(&mut self, (pending, recloak): FleetCloakRows) -> Option<()> {
        if recloak.iter().any(|r| r.1 == 0) {
            return None;
        }
        self.pending = Table::from_rows(pending.into_iter().map(|i| (i, ())).collect())?;
        self.recloak = Table::from_rows(recloak)?;
        Some(())
    }

    /// Roots (`Fo4`): point defence keeps firing while the craft is fully cloaked, also when the
    /// cloak holds its other weapons (measured on the original, bench r3: an ordinary cloaker and
    /// the fire-from-cloak class shot down torpedoes for the whole cloak). INTERIM: the engage and
    /// disengage keep the hold (not measured). Only the cloak's hold is lifted: weapons that are
    /// destroyed, switched off (by a script, [`Specials::edit_weapons_under_cloak`]) or on a
    /// derelict keep point defence silent, as they do outside a cloak (not compared).
    pub(crate) fn point_defence_under_cloak(&self, db: &ContentDb, unit: &crate::world::Entity, subsystems: &crate::combat::damage::Subsystems) -> bool {
        db.profile() == sta_content::Profile::Fo4
            && self.cloak.get(unit.id) == Some(&CloakState::Cloaked)
            && self.muted.get(unit.id).is_some()
            && db.unit(unit.def).is_some_and(|def| !Self::weapons_destroyed(unit.id, def, subsystems))
    }

    /// The crew reload factors for this tick (see [`Specials::crew_delay`]).
    pub(crate) fn set_crew_delay(&mut self, mut rows: Vec<(EntityId, Fixed)>) {
        rows.sort_by_key(|r| r.0);
        rows.dedup_by_key(|r| r.0);
        self.crew_delay = rows;
    }

    /// Start the recloak timer of a Fleet Operations cloak that begins to decloak: `shotDelay`
    /// times the crew reload factor, as the engine's shot-timer reset computes it.
    fn start_recloak(&mut self, id: EntityId, def: CloakDef) {
        let factor = match self.crew_delay.binary_search_by_key(&id, |r| r.0) {
            Ok(i) if def.recloak_crew => self.crew_delay[i].1,
            _ => Fixed::ONE,
        };
        let ticks = if factor == Fixed::ONE {
            def.recloak
        } else {
            let t = Fixed::from_int(def.recloak.min(i32::MAX as u64) as i32) * factor;
            ((t.to_bits() >> 32).max(0) as u64).max(1)
        };
        if def.recloak > 0 {
            self.recloak.insert(id, ticks);
        }
    }

    /// One tick, before weapons: energy, cloak timers, drain, and the flags
    /// the other systems read. An order made this tick takes effect here.
    /// `enhanced`: cloaked craft inside an allied cloak aura, ascending
    /// ([`Specials::cloak_enhanced`]); their weapons are not held off.
    pub(crate) fn step(
        &mut self,
        units: &mut Entities,
        db: &ContentDb,
        subsystems: &crate::combat::damage::Subsystems,
        events: &mut Vec<SimEvent>,
        enhanced: &[EntityId],
    ) {
        let gone: Vec<EntityId> = self
            .energy
            .iter()
            .map(|r| r.0)
            .chain(self.max.iter().map(|r| r.0))
            .chain(self.cloak.iter().map(|r| r.0))
            .chain(self.muted.iter().map(|r| r.0))
            .chain(self.pending.iter().map(|r| r.0))
            .chain(self.recloak.iter().map(|r| r.0))
            .filter(|id| !units.contains(*id))
            .collect();
        for id in gone {
            self.energy.remove(id);
            self.max.remove(id);
            self.cloak.remove(id);
            self.muted.remove(id);
            self.pending.remove(id);
            self.recloak.remove(id);
        }
        // The recloak timers run down whatever the cloak does.
        let timers: Vec<(EntityId, Tick)> = self.recloak.iter().map(|(i, n)| (i, *n)).collect();
        for (id, n) in timers {
            if n <= 1 {
                self.recloak.remove(id);
            } else {
                self.recloak.insert(id, n - 1);
            }
        }
        // Pools start full and refill.
        let ids: Vec<EntityId> = units.iter().map(|u| u.id).collect();
        for &id in &ids {
            let Some(e) = units
                .get(id)
                .and_then(|u| db.unit(u.def))
                .and_then(|d| self.pool(id, d))
            else {
                continue;
            };
            match self.energy.get_mut(id) {
                // No refill in any cloak state (read from the executable, static).
                Some(_) if self.cloak.get(id).is_some() => {}
                Some(v) => {
                    // Widen before adding: Fixed addition wraps before a cap
                    // can apply, including when a mission sets a full pool.
                    let next = i128::from(v.to_bits()) + i128::from(e.rate.to_bits());
                    *v = Fixed::from_bits(next.clamp(0, i128::from(e.max.to_bits())) as i64);
                }
                None => {
                    self.energy.insert(id, e.max);
                }
            }
        }
        // A request kept for lack of energy engages once the pool holds the cost, and is dropped
        // while the recloak timer runs.
        let waiting: Vec<EntityId> = self.pending.iter().map(|r| r.0).collect();
        for id in waiting {
            let def = units.get(id).and_then(|u| self.effective_cloak(db, u));
            let Some((def, flags)) = def.zip(units.get(id).map(|u| u.flags)) else {
                self.pending.remove(id);
                continue;
            };
            if self.cloak.get(id).is_some() || self.recloak.get(id).is_some() {
                self.pending.remove(id);
            } else {
                self.try_engage(id, flags, def, true);
            }
        }
        let cloaking: Vec<(EntityId, CloakState)> =
            self.cloak.iter().map(|(i, c)| (i, *c)).collect();
        for (id, mut state) in cloaking {
            let Some(def) = units
                .get(id)
                .and_then(|u| self.effective_cloak(db, u))
            else {
                self.cloak.remove(id);
                continue;
            };
            if db.profile().has_fo_hook() && matches!(state, CloakState::Engaging(_) | CloakState::Cloaked) {
                if def.disable_weapons && units.get(id).is_some_and(|unit| !unit.flags.contains(UnitFlags::WEAPONS_OFF)) {
                    self.muted.insert(id, ());
                } else if !def.disable_weapons && self.muted.remove(id).is_some() {
                    set_flag(units, id, UnitFlags::WEAPONS_OFF, false);
                }
            }
            // Drains only while fully cloaked (read from the executable, static).
            let draining = state == CloakState::Cloaked && def.drain > Fixed::ZERO;
            if draining && let Some(e) = self.energy.get_mut(id) {
                *e = *e - def.drain;
                if *e <= Fixed::ZERO {
                    *e = Fixed::ZERO;
                    state = CloakState::Disengaging(def.ticks);
                    self.started.push((id, false, def));
                    self.start_recloak(id, def);
                }
            }
            match state {
                CloakState::Engaging(n) => {
                    if n <= 1 {
                        self.cloak.insert(id, CloakState::Cloaked);
                        set_flag(units, id, UnitFlags::CLOAKED, true);
                        events.push(SimEvent::CloakChanged { id, on: true });
                    } else {
                        self.cloak.insert(id, CloakState::Engaging(n - 1));
                    }
                }
                CloakState::Cloaked => {
                    self.cloak.insert(id, state);
                }
                CloakState::Disengaging(n) => {
                    self.settle_visible(units, id, events);
                    if n <= 1 {
                        self.cloak.remove(id);
                    } else {
                        self.cloak.insert(id, CloakState::Disengaging(n - 1));
                    }
                }
            }
        }
        // Weapons stay off for as long as a unit that must not fire has a cloak state,
        // except while it is cloaked inside an allied cloak aura, or is of the Roots fire-from-cloak class.
        let muted: Vec<EntityId> = self.muted.iter().map(|r| r.0).collect();
        for id in muted {
            let on = self.cloak.get(id).is_some();
            let enhanced = self.cloak.get(id) == Some(&CloakState::Cloaked)
                && (enhanced.binary_search(&id).is_ok()
                    || units.get(id).and_then(|unit| db.unit(unit.def)).is_some_and(|def| fires_from_full_cloak(db, def)));
            let damaged = db.profile() == sta_content::Profile::Sta1Classic && !db.rules().legacy_a1_cloaked_specials()
                && units.get(id).and_then(|unit| db.unit(unit.def))
                    .is_some_and(|def| Self::weapons_destroyed(id, def, subsystems));
            set_flag(units, id, UnitFlags::WEAPONS_OFF, damaged || on && !enhanced);
            if !on {
                self.muted.remove(id);
            }
        }
        self.flush_started(events);
    }

    /// Say the cloak state changes made since the last flush, in the order they happened.
    fn flush_started(&mut self, events: &mut Vec<SimEvent>) {
        for (id, on, def) in std::mem::take(&mut self.started) {
            events.push(SimEvent::CloakStarted { id, on, weapon: def.weapon, ticks: def.ticks });
        }
    }

    /// A disengaging unit shows again: drop the flag and say so, once.
    fn settle_visible(&mut self, units: &mut Entities, id: EntityId, events: &mut Vec<SimEvent>) {
        if units
            .get(id)
            .is_some_and(|u| u.flags.contains(UnitFlags::CLOAKED))
        {
            set_flag(units, id, UnitFlags::CLOAKED, false);
            events.push(SimEvent::CloakChanged { id, on: false });
        }
    }

    /// After combat: units hit while cloaked whose cloak decloaks on hit drop
    /// the cloak. Looks at `events[from..]`. Firing never decloaks: no engine
    /// or hook drops a cloak because its craft fired (read from the executable
    /// and the hook DLLs, static).
    pub(crate) fn react(
        &mut self,
        units: &mut Entities,
        db: &ContentDb,
        events: &mut Vec<SimEvent>,
        from: usize,
    ) {
        if self.cloak.is_empty() {
            return;
        }
        let drop: Vec<EntityId> = events[from..]
            .iter()
            .filter_map(|ev| match *ev {
                SimEvent::Hit { target, .. } => Some(target),
                _ => None,
            })
            .filter(|&target| {
                units
                    .get(target)
                    .and_then(|u| db.unit(u.def))
                    .and_then(|d| cloak_def(db, d))
                    .is_some_and(|d| d.decloak_on_hit)
            })
            .collect();
        self.drop_cloaks(units, db, events, drop);
    }

    /// SIM-75: craft in a nebula with `disableCloak` lose an engaging or
    /// engaged cloak, as a hit that decloaks does.
    pub(crate) fn force_decloak(&mut self, units: &mut Entities, db: &ContentDb, events: &mut Vec<SimEvent>, ids: Vec<EntityId>) {
        if self.cloak.is_empty() || ids.is_empty() {
            return;
        }
        self.drop_cloaks(units, db, events, ids);
    }

    fn drop_cloaks(&mut self, units: &mut Entities, db: &ContentDb, events: &mut Vec<SimEvent>, mut drop: Vec<EntityId>) {
        drop.sort();
        drop.dedup();
        for id in drop {
            let Some(def) = units
                .get(id)
                .and_then(|u| db.unit(u.def))
                .and_then(|d| cloak_def(db, d))
            else {
                continue;
            };
            if matches!(
                self.cloak.get(id),
                Some(CloakState::Engaging(_) | CloakState::Cloaked)
            ) {
                self.cloak.insert(id, CloakState::Disengaging(def.ticks));
                self.started.push((id, false, def));
                self.start_recloak(id, def);
                self.settle_visible(units, id, events);
            }
        }
        self.flush_started(events);
    }
}

impl crate::Sim {
    /// Roots (`Fo4`): a unit with a stock cloaking device whose `stepSize` reads zero engages its
    /// cloak as it comes into being, as a normal engage (cost and `effectTimer` apply). Rule (read
    /// from the Roots executable, static): the object constructor every spawn goes through (yard
    /// builds, map objects, script spawns, starting units) ends by triggering the cloak when the
    /// device's `stepSize` raw bits are zero; an absent key is the default 0.1, so no. A saved
    /// game's object load would restore the device's own state afterwards; map files store none
    /// (read from the map files' object records).
    pub(crate) fn cloak_spawned_unit(&mut self, id: EntityId) {
        let Some(db) = self.content.clone() else { return };
        if db.profile() != sta_content::Profile::Fo4 {
            return;
        }
        let Some(unit) = self.units.get(id) else { return };
        let owner = unit.owner;
        let spawns_cloaked = db.unit(unit.def).and_then(|d| specials_of(&db, d).find(|s| s.0 == SpecialKind::Cloak)).is_some_and(|(_, w)| w.cloak_when_built);
        if spawns_cloaked {
            self.specials.cloak_one(&db, &self.units, owner, id, Some(true));
        }
        // The engage says itself at the next step, with the other cloak events.
    }

    /// A mission's immediate cloak ([`crate::command::Edit::ImmediateCloak`]). False for a unit
    /// that is gone, dying or has no cloaking device.
    pub(crate) fn immediate_cloak(&mut self, id: EntityId) -> bool {
        let Some(db) = self.content.clone() else { return false };
        if !self.units.get(id).is_some_and(|u| u.hull[0] > Fixed::ZERO && !u.flags.contains(UnitFlags::DYING)) {
            return false;
        }
        if !self.specials.immediate_cloak(&db, &mut self.units, id, &mut self.events) {
            return false;
        }
        // The routine sets the craft's last-hit time far into the past, as a finished engage does.
        self.alerts.clear_hit(id);
        true
    }

    /// [`Sim::cloak_spawned_unit`] for every unit a yard finished since event `from`.
    pub(crate) fn cloak_built_units(&mut self, from: usize) {
        let built: Vec<EntityId> = self.events[from..].iter().filter_map(|e| match e { SimEvent::Spawned { id } => Some(*id), _ => None }).collect();
        for id in built {
            self.cloak_spawned_unit(id);
        }
    }

    /// Whether a player's cloak order may engage the unit's cloaking device: the device's weapon
    /// must be researched by the unit's owner. Rule (read from the executables, static; every
    /// game): the engine's cloak ability check, behind every engage, requires the research for
    /// every device class (stock, phase and the Fleet Operations device). Only an engage is
    /// gated; a unit whose cloak is already in any state passes, and `slot` naming a special
    /// that is not a cloak passes. The mission property `canCloak` reads the same check through
    /// [`a1::researched_in_view`]; both go through one tech-tree look-up.
    pub(crate) fn cloak_researched(&self, db: &ContentDb, player: PlayerId, id: EntityId, slot: Option<u8>) -> bool {
        if !player.is_player() || self.specials.cloak_state(id).is_some() {
            return true;
        }
        let Some(unit) = self.units.get(id) else { return true };
        let Some(def) = db.unit(unit.def) else { return true };
        let mut specials = specials_of(db, def);
        let weapon = match slot {
            Some(slot) => specials.nth(usize::from(slot)),
            None => specials.find(|(kind, _)| *kind == SpecialKind::Cloak),
        };
        weapon.is_none_or(|(kind, w)| {
            kind != SpecialKind::Cloak
                || a1::researched_in_world(db, &self.units, crate::relations::Diplomacy::new(&self.players, &self.relations), unit, w)
        })
    }
}

impl crate::Sim {
    /// `attack_decloaks` (#1739; measured on stock Armada II, read from the executables and hooks,
    /// static): each tick, a fully cloaked craft holding an attack order starts to disengage. An
    /// order given to a cloaked craft decloaks it at once, and a craft that took one while
    /// engaging disengages on the tick after its engage completes. Exempt, as the engine's attack
    /// state is: a craft inside an allied cloak aura (`enhanced`, ascending), one with a
    /// `cloakEnable` weapon, the Fleet Operations cloak whose weapons stay on (`disableWeapons`
    /// 0), and Roots' fire-from-cloak class.
    pub(crate) fn decloak_attackers(&mut self, db: &ContentDb, enhanced: &[EntityId]) {
        if !db.features().attack_decloaks || self.specials.cloak.is_empty() {
            return;
        }
        let ids: Vec<EntityId> = self.specials.cloak.iter()
            .filter(|(id, state)| **state == CloakState::Cloaked && self.weapons.attack_of(*id).is_some()
                && enhanced.binary_search(id).is_err())
            .map(|(id, _)| id)
            .filter(|&id| {
                let Some(unit) = self.units.get(id) else { return false };
                let Some(def) = db.unit(unit.def) else { return false };
                let cloak_fire = def.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key))
                    .any(crate::combat::hit_roll::fires_from_cloak);
                let open_fleet_cloak = self.specials.effective_cloak(db, unit).is_some_and(|c| c.fleet && !c.disable_weapons);
                !cloak_fire && !open_fleet_cloak && !fires_from_full_cloak(db, def)
            })
            .collect();
        if !ids.is_empty() {
            self.specials.order_cloak(db, &self.units, PlayerId::SCRIPT, &ids, false);
        }
    }
}

/// The `avoidanceClass` whose units Roots lets fire from a full cloak. Rule (read from the Roots
/// executable, static): its fully-cloaked test reads false for a unit of this class in regular
/// and artillery fire and in the attack order.
const ROOTS_FIRE_FROM_CLOAK_CLASS: i32 = 151;

/// Roots (`Fo4`): a unit whose `avoidanceClass` is [`ROOTS_FIRE_FROM_CLOAK_CLASS`] fires its regular
/// weapons from a full cloak and stays cloaked. The special weapons keep their own cloak gate
/// (`cloakEnable`), which Roots leaves as stock. The other profiles read `avoidanceClass` for
/// obstacle avoidance only (read from the executables, static).
pub(crate) fn fires_from_full_cloak(db: &ContentDb, def: &sta_content::UnitDef) -> bool {
    db.profile() == sta_content::Profile::Fo4 && def.stats.avoidance_class == Some(ROOTS_FIRE_FROM_CLOAK_CLASS)
}

/// Whether a decloak order finishes an engaging cloak and starts a full disengage. The Fleet
/// Operations hooks replace the engine's decloak with one that does, for every device; Armada I
/// and II decloak only a fully cloaked craft (read from the executable and hook DLLs, static).
fn decloak_aborts_engage(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    matches!(profile, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4)
}

fn set_flag(units: &mut Entities, id: EntityId, f: UnitFlags, on: bool) {
    if let Some(u) = units.get_mut(id) {
        u.flags = u.flags.with(f, on);
    }
}

pub mod fixture;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod a1_tests;

#[cfg(test)]
mod a2_tests;
