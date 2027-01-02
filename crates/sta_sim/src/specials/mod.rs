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
//! state. A toggle (`Order::Special`, the cloak button) made while a cloak
//! engages or disengages is kept and acts once the device is fully cloaked or
//! off (measured in Roots for the plain device while it engages, otherwise read
//! from the executables and the hook DLLs, static). A cloak has no reload,
//! except the Fleet Operations device: after a decloak it waits `shotDelay`
//! before it engages again, and drops a press made meanwhile. A decloak order
//! (`Order::Cloak`) is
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

use self::cloak_rules::{EndsAnEngage, UnderCloak};
use crate::event::SimEvent;
use crate::view::UnitFlags;
use crate::world::{Entities, Fnv, Table};

pub(crate) mod a1;
mod a2;
mod a1_support;
mod hook_rules;
pub(crate) mod nodes;
pub(crate) mod automatic;
pub(crate) mod cloak_rules;
mod computer_cloak;
pub(crate) mod ordnance_effects;
pub(crate) use ordnance_effects::{Landed, Landing};
pub(crate) mod probe;
pub(crate) mod rules;
pub(crate) mod weapon_hold;
pub(crate) mod weapon_rules;
pub use a1::{EffectView, ScrambleView, SpecialView, StatusKind, StatusView, a1_special_active, a1_special_ready, a1_special_researched, a1_special_target_ok};
pub use a1::researched_in_view as a1_weapon_researched;
pub use rules::a_special_press_is_a_command;
pub(crate) use a1::pd_enabled;
pub use weapon_rules::follows_artillery;
pub use a2::{affector_pulse_period, ships_to_fuse, a2_special_can_snap_to_entity, galaxy_separation_product, a2_special_ready, a2_special_takes_order, special_takes_press, a2_special_wait_left, a2_special_researched, a2_special_target_ok};
pub(crate) use a2::special_in_reach as a2_special_in_reach_of;
pub(crate) use a2::Round as ArtilleryRound;
pub(crate) use a2::bio_pulse::BioPulse;
pub(crate) use a2::WaveRow as PushWaveRow;
pub(crate) use a2::Wave;
pub(crate) use a2::placed_storm_life;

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
    /// A Fleet Operations `resourceweapon`: a press switches a button one on or off
    /// ([`crate::Sim::toggle_resource_weapon`]).
    Resource,
}

impl SpecialKind {
    /// The ability a weapon definition stands for, if any.
    pub fn of(w: &WeaponDef) -> Option<SpecialKind> {
        match w.class.0.as_str() {
            "cloakingdevice" | "cloakingdeviceimp" | "phasecloakdevice" => Some(SpecialKind::Cloak),
            _ if w.replace.is_some() => Some(SpecialKind::Replace),
            _ if w.resource.is_some() => Some(SpecialKind::Resource),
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

/// A cloak that began to engage (`on`) or disengage and was not said yet ([`SimEvent::CloakStarted`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CloakStart {
    id: EntityId,
    on: bool,
    weapon: sta_core::ContentKey,
    ticks: Tick,
}

/// A recloak wait to be timed: the device's wait, and whether the craft's crew factor scales it
/// ([`CloakDef::recloak`], [`CloakDef::recloak_crew`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RecloakDue {
    id: EntityId,
    weapon: sta_core::ContentKey,
    ticks: Tick,
    crew: bool,
}

/// Whether the unit has its special at `slot` on: a running special or toggle, point defence that is on, or a cloak
/// that is engaging or engaged.
pub fn special_on(view: &crate::WorldView, db: &ContentDb, unit: EntityId, slot: u8) -> bool {
    use crate::view::CloakPhase::{Cloaked, Engaging};
    a1_special_active(view, unit, slot)
        || view.cloak_of(unit).is_some_and(|row| matches!(row.phase, Engaging | Cloaked))
            && view.unit(unit).and_then(|u| db.unit(u.def))
                .and_then(|def| specials_in_view(db, def, view, unit).nth(usize::from(slot)))
                .is_some_and(|(kind, _)| kind == SpecialKind::Cloak)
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
    // Existing cloak and point-defence slot numbers are used by scripts and AI, so the kinds
    // added later count after them.
    supported().filter(|(_, kind, _)| !matches!(kind, SpecialKind::Replace | SpecialKind::Resource))
        .chain(supported().filter(|(_, kind, _)| *kind == SpecialKind::Replace))
        .chain(supported().filter(|(_, kind, _)| *kind == SpecialKind::Resource))
}

pub(crate) fn with_assimilated<'a, 'iter>(
    db: &'a ContentDb, u: &'a UnitDef, extra: impl Iterator<Item = sta_core::ContentKey> + 'iter,
) -> impl Iterator<Item = (usize, SpecialKind, &'a WeaponDef)> + 'iter where 'a: 'iter {
    specials_indexed(db, u).chain(extra.enumerate().filter_map(|(index, key)| {
        let weapon = db.weapon(key)?;
        Some((u.hardpoints.len() + index, SpecialKind::of(weapon)?, weapon))
    }))
}

/// A mission script's order of a transwarp gate, whose exit may lie beyond the playable map.
pub(crate) fn authored_a1_gate_exit(db: &ContentDb, player: PlayerId, weapon: &WeaponDef) -> bool {
    weapon_rules::a_script_may_place_a_gate_off_the_map(db.profile()) && player == PlayerId::SCRIPT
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
/// Switching off does not require energy. Armada I and the Armada II family ask the full `specialEnergyCost`
/// of every point defence class (read from the executable and the hooks, static).
pub fn point_defence_has_energy(db: &ContentDb, weapon: &WeaponDef, energy: Option<Fixed>) -> bool {
    match energy {
        Some(energy) if db.weapon_features(weapon).pd_debt_timer || rules::special_gate(db.profile()).point_defence_full_cost => {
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
    /// Per-object invincible states a mission wrote (`Edit::Invincible`); the class's `invincible`
    /// flag otherwise ([`Specials::invincible`]).
    invincible: Table<bool>,
    cloak: Table<CloakState>,
    /// Cloaks with a request they have not acted on: a press made while the device engages or
    /// disengages, a phase device short of energy, a Fleet Operations cloak asked to engage with too
    /// little special energy (the stock devices drop that one).
    pending: Table<()>,
    /// Ticks left before a Fleet Operations cloak may engage again after a decloak.
    recloak: Table<Tick>,
    /// Recloak timers started since the sim last timed them ([`crate::Sim::time_recloaks`]): the
    /// wait takes the team's reload modifier and a draw from the sim RNG, which this module does
    /// not hold. Timed before the cloak step and after the tick's reactions; a decloak ordered in
    /// the step in which a script pauses the match waits for the end of the pause, so they are
    /// saved (`snapshot::NextTickRec`).
    pub(crate) recloak_due: Vec<RecloakDue>,
    /// Units whose `WEAPONS_OFF` this module set.
    muted: Table<()>,
    /// State changes of a cloak not yet said as [`SimEvent::CloakStarted`]; flushed by the step
    /// that follows. A craft that engages as it is built waits for the next tick's, so they are
    /// saved (`snapshot::NextTickRec`).
    pub(crate) started: Vec<CloakStart>,
    /// The crew reload factor of each slowed unit, ascending id (`Sim::crew_weapon_delays`). Set by
    /// the sim at the start of each tick; not state of its own (neither hashed nor saved).
    crew_delay: Vec<(EntityId, Fixed)>,
    /// The craft a cloak enhancer covers, ascending ([`Specials::cloak_enhanced`]), for the orders and
    /// the fights of this tick. Set by the sim before them; not state of its own (neither hashed nor saved).
    enhanced_for_orders: Vec<EntityId>,
    /// The units ordnance passes through, ascending id: the replacement results still warping in
    /// ([`crate::warp_in`]). Set by the sim before each tick's combat; not state of its own
    /// (neither hashed nor saved).
    ordnance_pass: Vec<EntityId>,
    pub(crate) a1: a1::State,
    pub(crate) a2: a2::State,
    /// The live probe torpedoes, in launch order ([`probe`]); saved as a record of their own.
    probes: Vec<probe::Probe>,
    /// Running shield charges ([`ordnance_effects`]); saved as a record of their own.
    pub(crate) ordnance: ordnance_effects::State,
    /// Craft whose weapons are down and whose running `overrideSubSystem` weapons went off for
    /// it, ascending ([`weapon_hold`]); saved as a record of their own.
    pub(crate) weapons_dropped: Vec<EntityId>,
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
    /// [`Self::weapons_destroyed`], and where the game has it ([`UnderCloak::destroyed_weapons_wait_for_whole`])
    /// also a weapons system a hit or a script's damage destroyed that repair has not made whole yet (its latch).
    fn weapons_out(db: &ContentDb, id: EntityId, def: &sta_content::UnitDef, subsystems: &crate::combat::damage::Subsystems) -> bool {
        let index = crate::combat::damage::system(crate::command::Subsystem::Weapons);
        Self::weapons_destroyed(id, def, subsystems)
            || UnderCloak::of(db.profile()).destroyed_weapons_wait_for_whole && subsystems.get(id).is_some_and(|s| s.destroyed(index))
    }

    /// The craft's weapons system is destroyed, absent (the class gives it no hit points in the
    /// Armada II family, so nothing brings it online) or the craft is derelict.
    pub(crate) fn weapons_destroyed(id: EntityId, def: &sta_content::UnitDef, subsystems: &crate::combat::damage::Subsystems) -> bool {
        let index = crate::combat::damage::system(crate::command::Subsystem::Weapons);
        let health = def.system_hit_points[index];
        def.systems_absent & (1 << index) != 0
            || subsystems.get(id).is_some_and(|s| s.derelict || (health > Fixed::ZERO && s.damage[index] >= health.to_bits()))
    }

    /// The craft's weapons are held by its own cloak only: not destroyed, derelict or switched
    /// off besides.
    pub(crate) fn cloak_only_weapon_hold(&self, db: &ContentDb, id: EntityId, def: &sta_content::UnitDef, subsystems: &crate::combat::damage::Subsystems) -> bool {
        self.muted.get(id).is_some() && !Self::weapons_out(db, id, def, subsystems)
    }

    /// The cloak of `id` engages or disengages and leaves the weapons on all the same
    /// ([`cloak_rules::only_a_full_cloak_holds_the_weapons`]), with no cloak enhancer near. Such a craft carries out its
    /// attack order, but of its own accord it neither fires (measured in Roots while the cloak engages) nor takes up an
    /// attack (the engine's idle routine asks for any cloak state there; read from the executable, static).
    pub(crate) fn fights_on_orders_only(&self, db: &ContentDb, id: EntityId) -> bool {
        cloak_rules::only_a_full_cloak_holds_the_weapons(db.profile())
            && self.muted.get(id).is_some()
            && matches!(self.cloak.get(id), Some(CloakState::Engaging(_) | CloakState::Disengaging(_)))
            && self.enhanced_for_orders.binary_search(&id).is_err()
    }

    /// A mine's target search skips the unit for its cloak ([`cloak_rules::mines_skip_a_changing_cloak`]).
    pub(crate) fn hidden_from_mines(&self, db: &ContentDb, unit: &crate::world::Entity) -> bool {
        unit.flags.contains(UnitFlags::CLOAKED)
            || cloak_rules::mines_skip_a_changing_cloak(db.profile()) && self.cloak.get(unit.id).is_some()
    }

    /// The unit is fully cloaked by a Fleet Operations cloak (`cloakingdeviceimp`).
    pub(crate) fn fleet_fully_cloaked(&self, db: &ContentDb, unit: &crate::world::Entity) -> bool {
        self.cloak.get(unit.id) == Some(&CloakState::Cloaked) && self.effective_cloak(db, unit).is_some_and(|c| c.fleet)
    }

    /// The unit's Fleet Operations cloak leaves its weapons on (`disableWeapons = 0`, by class or
    /// by a cloak mode switch): the hooks' cloak tests answer "not cloaked" for it, so every fire
    /// gate is open (read from the hook DLLs, static).
    pub(crate) fn cloak_fire_open(&self, db: &ContentDb, unit: &crate::world::Entity) -> bool {
        self.effective_cloak(db, unit).is_some_and(|c| c.fleet && !c.disable_weapons)
    }

    /// The unit has a cloak state (engaging, cloaked, disengaging) of a cloak that switches its weapons off.
    pub(crate) fn cloak_holds_weapons(&self, db: &ContentDb, unit: &crate::world::Entity) -> bool {
        self.cloak.get(unit.id).is_some() && self.effective_cloak(db, unit).is_some_and(|cloak| cloak.disable_weapons)
    }

    /// A script can switch the actual weapons system while a cloak is holding it
    /// ([`rules::script_switch_is_not_the_cloaks`]): switching off drops the cloak's hold, so the
    /// weapons stay off after the cloak; switching on during a cloak that holds the weapons keeps
    /// them held.
    pub(crate) fn edit_weapons_under_cloak(&mut self, db: &ContentDb, unit: &crate::Unit, enabled: bool) -> bool {
        let hold = enabled && self.cloak_holds_weapons(db, unit);
        if hold {
            self.muted.insert(unit.id, ());
        } else {
            self.muted.remove(unit.id);
        }
        !enabled || hold
    }

    /// A stasis hold on `id` until `until` (tests).
    #[cfg(test)]
    pub(crate) fn hold_stasis_for_test(&mut self, id: EntityId, until: Tick) {
        self.a1.hold_stasis_for_test(id, until);
    }

    #[cfg(test)]
    pub(crate) fn hold_engines_for_test(&mut self, id: EntityId, until: Tick) {
        self.a1.hold_engines_for_test(id, until);
    }

    pub fn is_empty(&self) -> bool {
        self.energy.is_empty() && self.max.is_empty() && self.invincible.is_empty() && self.cloak.is_empty() && self.pending.is_empty() && self.recloak.is_empty() && self.muted.is_empty() && self.a1.is_empty() && self.a2.is_empty() && self.probes.is_empty() && self.ordnance.is_empty() && self.weapons_dropped.is_empty()
    }

    /// Whether `id` turns or closes in with its fusion, which moves it then (`a2_fusion`).
    pub(crate) fn fusion_guides(&self, id: EntityId) -> bool {
        self.a2.federation.guides(id)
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
    /// clamp to the new maximum (the Armada II family's energy edits do not). The pool is made (full, at the old maximum) if it was not yet.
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

    /// The engine's per-object invincible flag: what a mission last wrote (the Roots `invincible`
    /// field), else the class's `invincible` flag, which the Fleet Operations hooks copy into it
    /// when the object is created. While set, the craft's damage routine returns before any
    /// shield, hull, system or crew damage, a script's system `Damage*` included, and the health
    /// setter drops any decrease; the object stays a target and a destroy call still removes it
    /// (read from the executable and the hooks, static). Not `CraftCannotDie`
    /// ([`crate::view::UnitFlags::IMMORTAL`]), which keeps its own rules.
    ///
    /// A shield remodulation (Armada II family) holds the same flag: its timed effect sets it on
    /// every update while it lasts and clears it when it ends, whatever the class or a mission
    /// said before ([`Sim::end_remodulation`](crate::Sim::end_remodulation); read from the
    /// executable, static).
    pub(crate) fn invincible(&self, db: Option<&ContentDb>, unit: &crate::world::Entity, now: Tick) -> bool {
        self.a2_invulnerable(unit.id, now)
            || self.invincible.get(unit.id).copied().unwrap_or_else(|| crate::combat::damage::invincible(db, unit))
    }

    /// `Edit::Invincible`: false for anything gone or dying.
    pub(crate) fn set_invincible(&mut self, units: &Entities, id: EntityId, on: bool) -> bool {
        if !units.get(id).is_some_and(|u| !u.flags.contains(crate::view::UnitFlags::DYING)) {
            return false;
        }
        self.invincible.insert(id, on);
        true
    }

    /// The written invincible states, ascending id, for the snapshot.
    pub(crate) fn invincible_rows(&self) -> Vec<(EntityId, bool)> {
        self.invincible.iter().map(|(i, on)| (i, *on)).collect()
    }

    /// Restore [`Specials::invincible_rows`]; `None` for rows out of order.
    pub(crate) fn restore_invincible(&mut self, rows: Vec<(EntityId, bool)>) -> Option<()> {
        self.invincible = Table::from_rows(rows)?;
        Some(())
    }

    /// `Edit::SetEnergy` in the Armada II family: the energy as given, above the maximum or below zero,
    /// as the engine's setter stores it (read from the executable, static), within -1e9..1e9 (STA64's
    /// bounds). The next refill brings it back within the pool; a cloaked craft has none. Other games clamp it
    /// ([`Specials::set_energy`]).
    pub(crate) fn write_energy(&mut self, units: &Entities, db: &ContentDb, id: EntityId, to: Fixed) -> bool {
        if !self.set_energy(units, db, id, to) {
            return false;
        }
        if rules::weapon_start(db.profile()).energy_as_written {
            let bound = Fixed::from_int(1_000_000_000);
            self.energy.insert(id, to.max(-bound).min(bound));
        }
        true
    }

    /// Set the energy within the pool. False for a unit with no pool.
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

    /// The unit's special energy; its maximum while the pool has not been made (pools start full).
    pub(crate) fn energy_left(&self, id: EntityId, def: &UnitDef) -> Fixed {
        self.energy_of(id).unwrap_or_else(|| self.max_energy(id, def))
    }

    /// Take `cost` from the unit's pool, if it has one. A negative cost gives energy, up to the maximum.
    pub(crate) fn pay_energy(&mut self, id: EntityId, def: &UnitDef, cost: Fixed) {
        self.ensure_pool(id, def);
        let max = self.max_energy(id, def);
        if let Some(energy) = self.energy_mut(id) {
            *energy = if cost < Fixed::ZERO { (*energy - cost).min(max.max(*energy)) } else { *energy - cost };
        }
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
        if !self.invincible.is_empty() {
            h.u64(self.invincible.len() as u64);
            for (id, on) in self.invincible.iter() {
                h.u64(id.0 as u64);
                h.u64(u64::from(*on));
            }
        }
        self.hash_probes(h);
        self.ordnance.hash_into(h);
        // Absent while no such craft is down, so digests without one stay as they were.
        if !self.weapons_dropped.is_empty() {
            h.str("weapons-dropped");
            h.u64(self.weapons_dropped.len() as u64);
            for id in &self.weapons_dropped {
                h.u64(id.0 as u64);
            }
        }
    }

    pub(crate) fn to_rec(&self) -> SpecialsRec {
        let Specials {
            energy,
            cloak,
            pending,
            recloak,
            muted,
            a1,
            a2,
            // Records of their own.
            max: _,
            invincible: _,
            probes: _,
            ordnance: _,
            weapons_dropped: _,
            // `snapshot::NextTickRec`.
            recloak_due: _,
            started: _,
            // Set anew by every tick before it reads them.
            crew_delay: _,
            enhanced_for_orders: _,
            ordnance_pass: _,
        } = self;
        SpecialsRec {
            energy: energy.iter().map(|(i, e)| (i, *e)).collect(),
            cloak: cloak.iter().map(|(i, c)| (i, *c)).collect(),
            pending: pending.iter().map(|(i, _)| i).collect(),
            recloak: recloak.iter().map(|(i, n)| (i, *n)).collect(),
            muted: muted.iter().map(|(i, _)| i).collect(),
            a1: a1.to_rec(),
            a2: a2.clone(),
        }
    }

    /// `None` if rows are not ascending by id.
    pub(crate) fn from_rec(r: SpecialsRec) -> Option<Specials> {
        Some(Specials {
            energy: Table::from_rows(r.energy)?,
            cloak: Table::from_rows(r.cloak)?,
            pending: Table::from_rows(r.pending.into_iter().map(|i| (i, ())).collect())?,
            recloak: Table::from_rows(r.recloak)?,
            recloak_due: Vec::new(),
            muted: Table::from_rows(r.muted.into_iter().map(|i| (i, ())).collect())?,
            max: Table::default(),
            invincible: Table::default(),
            started: Vec::new(),
            crew_delay: Vec::new(),
            enhanced_for_orders: Vec::new(),
            ordnance_pass: Vec::new(),
            a1: a1::State::from_rec(r.a1)?,
            a2: r.a2,
            probes: Vec::new(),
            ordnance: Default::default(),
            weapons_dropped: Vec::new(),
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
                Some(SpecialKind::PointDefence | SpecialKind::Replace | SpecialKind::Resource | SpecialKind::A1(_) | SpecialKind::A2(_)) | None => false,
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
        // A button press made while the device engages or disengages is kept until the device acts on
        // it, off or fully cloaked ([`Specials::step`]). The Fleet Operations cloak drops it while its
        // recloak wait runs. Read from the executables and the hook DLLs, static; measured in Roots
        // for a plain device that engages.
        if on.is_none() && matches!(state, Some(CloakState::Engaging(_) | CloakState::Disengaging(_))) {
            if self.recloak_running(id) {
                return false;
            }
            self.pending.insert(id, ());
            return true;
        }
        let engage = on.unwrap_or(matches!(state, None | Some(CloakState::Disengaging(_))));
        if engage {
            if state.is_some() {
                return false;
            }
            // The Fleet Operations cloak drops a request while its recloak timer runs.
            if self.recloak_running(id) {
                return false;
            }
            self.try_engage(id, u.flags, def, def.fleet)
        } else {
            match state {
                Some(CloakState::Engaging(_)) if on == Some(false) && EndsAnEngage::of(db.profile()).a_decloak_order => {
                    // The Fleet Operations hooks' decloak finishes the engage and decloaks at
                    // once, so the full disengage time runs (read from a hook DLL, static).
                    self.start_decloak(id, def);
                    true
                }
                Some(CloakState::Cloaked) => {
                    // The flag drops and the event comes with the next step.
                    self.start_decloak(id, def);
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
        self.started.push(CloakStart { id, on: true, weapon: def.weapon, ticks: def.ticks });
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
        // The jump does not clear a request the device holds: on its next step the now fully cloaked
        // device takes it as a decloak, or, a Fleet Operations one, drops it while its recloak wait
        // runs (read from the executables and the hook DLLs, static).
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
        self.started.retain(|s| s.id != new);
        match self.recloak.get(old.id).copied() {
            Some(n) => { self.recloak.insert(new, n); }
            None => { self.recloak.remove(new); }
        }
        // A recloak wait started in this step and not yet timed moves with the cloak.
        self.recloak_due.retain(|r| r.id != new);
        for row in self.recloak_due.iter_mut().filter(|r| r.id == old.id) {
            row.id = new;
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

    /// Point defence fires through the cloak's weapon hold ([`UnderCloak::point_defence_ignores_the_hold`]). The
    /// Fleet Operations ordnance defence (`ordnancedefenseweapon`, not a toggled weapon) keeps firing from a full
    /// cloak; a toggled point defence is switched off when the engage starts
    /// ([`crate::Sim::toggle_off_for_cloak`]) and asks a gate before it goes on again
    /// ([`UnderCloak::point_defence_asks_the_gate`]). Only the cloak's hold is lifted: weapons that are destroyed,
    /// switched off (by a script) or on a derelict keep point defence silent, as they do outside a cloak (not
    /// compared).
    pub(crate) fn point_defence_under_cloak(&self, db: &ContentDb, unit: &crate::world::Entity, subsystems: &crate::combat::damage::Subsystems) -> bool {
        UnderCloak::of(db.profile()).point_defence_ignores_the_hold
            && self.cloak.get(unit.id).is_some()
            && db.unit(unit.def).is_some_and(|def| self.cloak_only_weapon_hold(db, unit.id, def, subsystems))
    }

    /// The crew reload factors for this tick (see [`Specials::crew_delay`]).
    pub(crate) fn set_crew_delay(&mut self, mut rows: Vec<(EntityId, Fixed)>) {
        rows.sort_by_key(|r| r.0);
        rows.dedup_by_key(|r| r.0);
        self.crew_delay = rows;
    }

    /// Start the disengage. It uses up any request the device still held.
    fn start_decloak(&mut self, id: EntityId, def: CloakDef) {
        self.pending.remove(id);
        self.cloak.insert(id, CloakState::Disengaging(def.ticks));
        self.started.push(CloakStart { id, on: false, weapon: def.weapon, ticks: def.ticks });
        self.start_recloak(id, def);
    }

    /// Start the recloak timer of a Fleet Operations cloak that begins to decloak; the sim times
    /// it ([`crate::Sim::time_recloaks`]) before anything reads it.
    fn start_recloak(&mut self, id: EntityId, def: CloakDef) {
        if def.recloak > 0 {
            self.recloak_due.retain(|r| r.id != id);
            self.recloak_due.push(RecloakDue { id, weapon: def.weapon, ticks: def.recloak, crew: def.recloak_crew });
        }
    }

    /// The Fleet Operations cloak's recloak wait runs, or was started this tick.
    fn recloak_running(&self, id: EntityId) -> bool {
        self.recloak.get(id).is_some() || self.recloak_due.iter().any(|r| r.id == id)
    }

    /// The craft a cloak enhancer covers during this tick's orders (see [`Specials::enhanced_for_orders`]).
    pub(crate) fn set_enhanced_for_orders(&mut self, ids: Vec<EntityId>) {
        self.enhanced_for_orders = ids;
    }

    /// Every cloak fire gate of the craft is open to an order given now: a cloak enhancer covers it,
    /// or its Fleet Operations cloak leaves the weapons on.
    pub(crate) fn cloak_gate_open_to_orders(&self, db: &ContentDb, unit: &crate::world::Entity) -> bool {
        self.enhanced_for_orders.binary_search(&unit.id).is_ok() || self.cloak_fire_open(db, unit)
    }

    /// The running recloak waits as (unit, special slot, the tick the cloak may engage again),
    /// ascending: what the Fleet Operations hooks' button sweep measures.
    pub(crate) fn recloak_ready(&self, db: &ContentDb, units: &Entities, tick: Tick) -> Vec<(EntityId, u8, Tick)> {
        self.recloak.iter().filter_map(|(id, left)| {
            let def = db.unit(units.get(id)?.def)?;
            let slot = specials_of(db, def).position(|(kind, _)| kind == SpecialKind::Cloak)?;
            Some((id, u8::try_from(slot).ok()?, tick.saturating_add(*left)))
        }).collect()
    }

    /// The recloak timers started since the last call, for [`crate::Sim::time_recloaks`].
    pub(crate) fn take_recloaks(&mut self) -> Vec<RecloakDue> {
        std::mem::take(&mut self.recloak_due)
    }

    /// The crew reload factor of the unit this tick (one when its crew does not slow it).
    /// The units ordnance passes through this tick (see [`Specials::ordnance_pass`]), ascending id.
    pub(crate) fn set_ordnance_pass(&mut self, ids: Vec<EntityId>) {
        debug_assert!(ids.windows(2).all(|w| w[0] < w[1]));
        self.ordnance_pass = ids;
    }

    /// Whether ordnance passes through `id`: no shot hits it and a shot aimed at it is lost.
    pub(crate) fn passes_ordnance(&self, id: EntityId) -> bool {
        self.ordnance_pass.binary_search(&id).is_ok()
    }

    pub(crate) fn crew_delay_of(&self, id: EntityId) -> Fixed {
        self.crew_delay.binary_search_by_key(&id, |r| r.0).map_or(Fixed::ONE, |i| self.crew_delay[i].1)
    }

    /// Set a timed recloak wait.
    pub(crate) fn set_recloak(&mut self, id: EntityId, ticks: Tick) {
        self.recloak.insert(id, ticks.max(1));
    }

    /// One tick, before weapons: energy, cloak timers, drain, and the flags
    /// the other systems read. An order made this tick takes effect here.
    /// `enhanced`: craft whose cloak-enhancer timer runs, ascending
    /// ([`Specials::cloak_enhanced`]); their weapons are not held off. `unresearched`: units
    /// with a request or a fully cloaked Fleet Operations cloak whose device their team has not
    /// researched, ascending ([`crate::Sim::unresearched_cloaks`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step(
        &mut self,
        units: &mut Entities,
        db: &ContentDb,
        subsystems: &crate::combat::damage::Subsystems,
        events: &mut Vec<SimEvent>,
        enhanced: &[EntityId],
        unresearched: &[EntityId],
        tick: Tick,
    ) {
        let gone: Vec<EntityId> = self
            .energy
            .iter()
            .map(|r| r.0)
            .chain(self.max.iter().map(|r| r.0))
            .chain(self.invincible.iter().map(|r| r.0))
            .chain(self.cloak.iter().map(|r| r.0))
            .chain(self.muted.iter().map(|r| r.0))
            .chain(self.pending.iter().map(|r| r.0))
            .chain(self.recloak.iter().map(|r| r.0))
            .filter(|id| !units.contains(*id))
            .collect();
        for id in gone {
            self.energy.remove(id);
            self.max.remove(id);
            self.invincible.remove(id);
            self.cloak.remove(id);
            self.muted.remove(id);
            self.pending.remove(id);
            self.recloak.remove(id);
        }
        // The device's step is one of its craft's weapons', and those are skipped with the craft.
        let skipped = |specials: &Self, id: EntityId| specials.update_skipped(db.profile(), id, tick);
        // The recloak timers run down whatever the cloak does.
        let timers: Vec<(EntityId, Tick)> = self.recloak.iter().map(|(i, n)| (i, *n)).filter(|r| !skipped(self, r.0)).collect();
        for (id, n) in timers {
            if n <= 1 {
                self.recloak.remove(id);
            } else {
                self.recloak.insert(id, n - 1);
            }
        }
        // Pools start full and refill. A station under construction has none until it is finished, when the
        // originals make the building (read from the executables, static).
        let ids: Vec<EntityId> = units.iter().filter(|u| !u.is_unfinished()).map(|u| u.id).collect();
        for &id in &ids {
            let Some((e, keeps)) = units
                .get(id)
                .and_then(|u| db.unit(u.def))
                // An effect object's own update refills nothing (read from the executables, static).
                .and_then(|d| Some((self.pool(id, d)?, crate::combat::effect_objects::is_effect_object(db.profile(), d))))
            else {
                continue;
            };
            let paused = skipped(self, id);
            match self.energy.get_mut(id) {
                Some(_) if keeps => {}
                Some(_) if paused => {}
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
        // Requests the device takes on its step (read from the executables and the hook DLLs,
        // static): a fully cloaked device decloaks (a phase device or Fleet Operations cloak short
        // of energy, a Fleet Operations cloak whose research is gone, or a press it kept); an off
        // device engages (a Fleet Operations request it cannot pay for or whose research is
        // missing waits; a stock one is dropped). A request made while the device engages or
        // disengages waits for the end of that; the Fleet Operations cloak drops any while its
        // recloak timer runs.
        let waiting: Vec<EntityId> = self.pending.iter().map(|r| r.0).filter(|&id| !skipped(self, id)).collect();
        for id in waiting {
            let def = units.get(id).and_then(|u| self.effective_cloak(db, u));
            let Some((def, flags)) = def.zip(units.get(id).map(|u| u.flags)) else {
                self.pending.remove(id);
                continue;
            };
            if def.fleet && self.recloak_running(id) {
                self.pending.remove(id);
                continue;
            }
            match self.cloak.get(id).copied() {
                None if unresearched.binary_search(&id).is_ok() => {
                    if !def.fleet {
                        self.pending.remove(id);
                    }
                }
                None => {
                    if !self.try_engage(id, flags, def, def.fleet) {
                        self.pending.remove(id);
                    }
                }
                Some(CloakState::Cloaked) => {
                    self.start_decloak(id, def);
                }
                Some(CloakState::Engaging(_) | CloakState::Disengaging(_)) => {}
            }
        }
        let cloaking: Vec<(EntityId, CloakState)> =
            self.cloak.iter().map(|(i, c)| (i, *c)).filter(|r| !skipped(self, r.0)).collect();
        for (id, state) in cloaking {
            let Some(def) = units
                .get(id)
                .and_then(|u| self.effective_cloak(db, u))
            else {
                self.cloak.remove(id);
                continue;
            };
            // Weapons that come back on under the cloak (a repair, a script) are held anew.
            if UnderCloak::of(db.profile()).hold_is_renewed && matches!(state, CloakState::Engaging(_) | CloakState::Cloaked) {
                if def.disable_weapons && units.get(id).is_some_and(|unit| !unit.flags.contains(UnitFlags::WEAPONS_OFF)) {
                    self.muted.insert(id, ());
                } else if !def.disable_weapons && self.muted.remove(id).is_some() {
                    let destroyed = units.get(id).and_then(|unit| db.unit(unit.def))
                        .is_some_and(|def| Self::weapons_out(db, id, def, subsystems));
                    set_flag(units, id, UnitFlags::WEAPONS_OFF, destroyed);
                }
            }
            // Drains only while fully cloaked (read from the executable, static). A pool short of
            // one tick's drain gives nothing and asks for the decloak, which starts on the next
            // step; a pool of exactly one tick's drain is drained to zero and stays cloaked until
            // the next tick's check (the phase device and the Fleet Operations cloak alike; read
            // from the executable and the hook DLLs, static).
            let draining = state == CloakState::Cloaked && def.drain > Fixed::ZERO;
            if draining && let Some(e) = self.energy.get_mut(id) {
                if *e < def.drain {
                    self.pending.insert(id, ());
                } else {
                    *e = *e - def.drain;
                }
            }
            // A fully cloaked Fleet Operations cloak whose device its team no longer has researched
            // asks for the decloak as when its energy runs out (read from the hook DLLs, static).
            if def.fleet && state == CloakState::Cloaked && unresearched.binary_search(&id).is_ok() {
                self.pending.insert(id, ());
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
        // Weapons stay off for as long as a unit that must not fire has a cloak state, except
        // while an allied cloak enhancer's timer runs on it (every cloak state), while it is
        // fully cloaked and of the Roots fire-from-cloak class, or where only a full cloak holds them.
        let muted: Vec<EntityId> = self.muted.iter().map(|r| r.0).collect();
        for id in muted {
            let on = self.cloak.get(id).is_some();
            let enhanced = enhanced.binary_search(&id).is_ok()
                || match self.cloak.get(id) {
                    Some(CloakState::Cloaked) => units.get(id).and_then(|unit| db.unit(unit.def)).is_some_and(|def| fires_from_full_cloak(db, def)),
                    Some(_) => cloak_rules::only_a_full_cloak_holds_the_weapons(db.profile())
                        && units.get(id).and_then(|unit| self.effective_cloak(db, unit)).is_some_and(|cloak| !cloak.fleet),
                    None => false,
                };
            // The hold lifts without clearing a weapons system that is destroyed or derelict: in
            // every game such a craft does not fire, whatever its cloak.
            let damaged = !cloak_rules::the_hold_lifts_over_dead_weapons(db)
                && units.get(id).and_then(|unit| db.unit(unit.def))
                    .is_some_and(|def| Self::weapons_out(db, id, def, subsystems));
            set_flag(units, id, UnitFlags::WEAPONS_OFF, damaged || on && !enhanced);
            if !on {
                self.muted.remove(id);
            }
        }
        self.flush_started(events);
    }

    /// Say the cloak state changes made since the last flush, in the order they happened.
    fn flush_started(&mut self, events: &mut Vec<SimEvent>) {
        for CloakStart { id, on, weapon, ticks } in std::mem::take(&mut self.started) {
            events.push(SimEvent::CloakStarted { id, on, weapon, ticks });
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

    /// SIM-75: craft in a nebula with `disableCloak` lose their cloak. Where the nebula does not end an engage
    /// ([`EndsAnEngage::a_nebula`]), an engaging craft finishes it and is decloaked on the next pass after it becomes
    /// fully cloaked.
    pub(crate) fn force_decloak(&mut self, units: &mut Entities, db: &ContentDb, events: &mut Vec<SimEvent>, mut ids: Vec<EntityId>) {
        if self.cloak.is_empty() || ids.is_empty() {
            return;
        }
        if !EndsAnEngage::of(db.profile()).a_nebula {
            ids.retain(|&id| self.cloak.get(id) == Some(&CloakState::Cloaked));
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
                self.start_decloak(id, def);
                self.settle_visible(units, id, events);
            }
        }
        self.flush_started(events);
    }
}

impl crate::Sim {
    /// Where the game has it ([`cloak_rules::a_stepless_cloak_engages_at_once`]), a unit with a cloaking device whose
    /// `stepSize` reads zero engages its cloak as it comes into being, as a normal engage (cost and `effectTimer` apply). Rule (read
    /// from the Roots executable, static): the object constructor every spawn goes through (yard
    /// builds, map objects, script spawns, starting units) ends by triggering the cloak when the
    /// device's `stepSize` raw bits are zero; an absent key is the default 0.1, so no. A saved
    /// game's object load would restore the device's own state afterwards; map files store none
    /// (read from the map files' object records).
    ///
    /// The engage runs only when the craft is able to cloak, as for any engage: the device is
    /// researched by the owner's team, the pool holds `specialEnergyCost` and, for a craft, its
    /// weapons system is not switched off ([`Sim::cloak_researched`], the engage's energy test).
    /// The constructor finds the device by a type test the Fleet Operations cloak class also
    /// passes, so a `cloakingdeviceimp` whose `stepSize` reads zero engages too, by that device's
    /// own rules (read from the Roots executable and hook, static).
    pub(crate) fn cloak_spawned_unit(&mut self, id: EntityId) {
        let Some(db) = self.content.clone() else { return };
        if !cloak_rules::a_stepless_cloak_engages_at_once(db.profile()) {
            return;
        }
        let Some(unit) = self.units.get(id) else { return };
        let owner = unit.owner;
        let Some(def) = db.unit(unit.def) else { return };
        let Some((_, device)) = specials_of(&db, def).find(|s| s.0 == SpecialKind::Cloak) else { return };
        let spawns_cloaked = device.cloak_when_built
            && self.specials.energy_of(id).unwrap_or_else(|| self.specials.max_energy(id, def)) >= device.energy_cost;
        let switched_off = unit.kind == crate::world::EntityKind::Craft
            && (unit.flags.contains(UnitFlags::WEAPONS_OFF) && self.specials.muted.get(id).is_none()
                || self.specials.a2_held(id, crate::command::Subsystem::Weapons, self.clock));
        if spawns_cloaked && !switched_off && self.cloak_researched(&db, id, None) {
            self.specials.cloak_one(&db, &self.units, owner, id, Some(true));
        }
        // The engage says itself at the next step, with the other cloak events.
    }

    /// An engage of the unit's cloak by an issuer other than a player's order (a script job, a
    /// team change, a cloak mode switch): it passes the research test as every engage does
    /// ([`Sim::cloak_researched`]).
    pub(crate) fn engage_cloak(&mut self, db: &ContentDb, player: PlayerId, id: EntityId) -> bool {
        self.cloak_researched(db, id, None) && self.specials.order_cloak(db, &self.units, player, &[id], true)
    }

    /// Units with a cloak request, or a fully cloaked Fleet Operations cloak, whose device their
    /// team has not researched, ascending: [`Specials::step`] holds their engage and decloaks the
    /// Fleet Operations cloak.
    pub(crate) fn unresearched_cloaks(&self, db: &ContentDb) -> Vec<EntityId> {
        let fleet_cloaked = self.specials.cloak.iter()
            .filter(|(_, state)| **state == CloakState::Cloaked)
            .map(|(id, _)| id)
            .filter(|&id| self.units.get(id).and_then(|u| self.specials.effective_cloak(db, u)).is_some_and(|c| c.fleet));
        let mut ids: Vec<EntityId> = self.specials.pending.iter().map(|(id, _)| id).chain(fleet_cloaked).collect();
        ids.sort_unstable();
        ids.dedup();
        let dip = self.diplomacy();
        ids.retain(|&id| {
            let Some(unit) = self.units.get(id) else { return false };
            let Some(def) = db.unit(unit.def) else { return false };
            specials_of(db, def).find(|(kind, _)| *kind == SpecialKind::Cloak)
                .is_some_and(|(_, w)| !a1::researched_in_world(db, &self.units, dip, unit, w))
        });
        ids
    }

    /// Time the recloak waits started since the last call. Rule (read from the hook DLLs and the
    /// executable, static; the routines are unchanged in Roots): on a decloak the Fleet
    /// Operations cloak resets its shot timer through the engine's shot-delay routine:
    /// `shotDelay` times the owning team's weapon reload modifier times one plus the shot
    /// reload's random jitter (from the sim RNG, as a shot's reload draws it), times the crew
    /// factor when crew affects the weapon. Nothing on this path tests `ignoreShotDelayEffects`.
    pub(crate) fn time_recloaks(&mut self, db: &ContentDb) {
        let due = self.specials.take_recloaks();
        if due.is_empty() {
            return;
        }
        let upgrades = crate::ship_upgrades::ShipUpgrades::collect(db, &self.units);
        for RecloakDue { id, weapon, ticks, crew } in due {
            let Some(unit) = self.units.get(id) else { continue };
            if cloak_rules::a_computers_full_cloak_skips_the_recloak_wait(db.profile()) && self.a2_computer_seat(unit.owner)
                && self.specials.fleet_cloak_control(db, id).or_else(|| db.weapon(weapon)?.fleet_cloak).is_some_and(|c| c.disable_weapons && c.disable_shields)
            {
                continue;
            }
            let crew = if crew { self.specials.crew_delay_of(id) } else { Fixed::ONE };
            let team = upgrades.multiplier(unit.owner, crate::ship_upgrades::Effect::WeaponReload);
            let timing = db.weapon(weapon).is_some_and(|w| db.weapon_features(w).weapon_shot_timing);
            let ticks = crate::combat::weapons::reload_delay(ticks, timing, crew * team, &mut self.rng);
            self.specials.set_recloak(id, ticks);
        }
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

    /// The stock devices' engage switches off every toggled-on weapon of the craft except the
    /// cloak: a toggled point defence, a reflect weapon, switched-on auras and boosts, sustained beams
    /// ([`UnderCloak::engage_switches_off`]). The Fleet Operations cloak does so only with
    /// `disableWeapons` on (read from the hook DLLs, static). An immediate cloak runs no engage
    /// and switches nothing off. Acts on the engages said since event `from`.
    pub(crate) fn toggle_off_for_cloak(&mut self, db: &ContentDb, from: usize) {
        if !UnderCloak::of(db.profile()).engage_switches_off {
            return;
        }
        let engaged: Vec<EntityId> = self.events[from..].iter().filter_map(|e| match e {
            SimEvent::CloakStarted { id, on: true, .. } => Some(*id),
            _ => None,
        }).collect();
        for id in engaged {
            let Some(unit) = self.units.get(id) else { continue };
            let Some(def) = db.unit(unit.def) else { continue };
            if !self.specials.effective_cloak(db, unit).is_some_and(|c| c.stock_class || c.disable_weapons) {
                continue;
            }
            self.weapons.switch_off_point_defence(db, id, def, &mut self.events);
            self.specials.a1.drop_reflector(id);
            self.specials.a2.end_toggles(id);
        }
    }

    /// [`Sim::cloak_spawned_unit`] for every unit a yard finished since event `from`.
    pub(crate) fn cloak_built_units(&mut self, from: usize) {
        let built: Vec<EntityId> = self.events[from..].iter().filter_map(|e| match e { SimEvent::Spawned { id } => Some(*id), _ => None }).collect();
        for id in built {
            self.cloak_spawned_unit(id);
        }
    }

    /// The special an order's `slot` names on `id`: its own ones first, then those it gained in play. The engine
    /// adds a gained weapon to the same list its buttons and special orders read (read from the executable, static).
    pub(crate) fn ordered_special<'a>(&self, db: &'a ContentDb, id: EntityId, slot: u8) -> Option<(usize, SpecialKind, &'a WeaponDef)> {
        let def = db.unit(self.units.get(id)?.def)?;
        with_assimilated(db, def, self.specials.assimilated(id)).nth(usize::from(slot))
    }

    /// Whether an engage of the unit's cloaking device passes the research test: the device's
    /// weapon must be researched by the unit's owner. Rule (read from the executables and the
    /// hook DLLs, static; every game): the engine's cloak ability check, behind every engage
    /// whoever issues it (a player's button, a script's cloak call, a computer player, followers
    /// and spotters, the Fleet Operations `initialCloak` start and the Roots spawn engage),
    /// requires the research for every device class (stock, phase and the Fleet Operations
    /// device); only the immediate cloak skips it. A unit whose cloak is already in any state
    /// passes, and `slot` naming a special that is not a cloak passes. The mission property
    /// `canCloak` reads the same check through [`a1::researched_in_view`]; both go through one
    /// tech-tree look-up.
    pub(crate) fn cloak_researched(&self, db: &ContentDb, id: EntityId, slot: Option<u8>) -> bool {
        if self.specials.cloak_state(id).is_some() {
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
                || a1::researched_in_world(db, &self.units, self.diplomacy(), unit, w)
        })
    }
}

impl crate::Sim {
    /// `attack_decloaks` (#1739): each tick, a fully cloaked craft whose attack shows it starts to disengage. An attack
    /// on an enemy it was ordered to does so once the craft is in weapon range: it flies there under its cloak. One that
    /// was engaging when the order came does so at the earliest on the tick after the engage completes. Exempt, as the
    /// engine's attack state is: a craft inside an allied cloak aura (`enhanced`, ascending), the Fleet Operations
    /// cloak whose weapons stay on (`disableWeapons` 0), and Roots' fire-from-cloak class. The engine asks `cloakEnable`
    /// of the special the order fires only, never of the other weapons aboard: the cloaking device itself sets it. An
    /// enemy the craft chose itself ([`Sim::attacks_a_named_enemy`]) decloaks it only in Roots
    /// ([`cloak_rules::a_free_attack_decloaks`]); a computer player's attack fleets get an attack without a target when
    /// they arrive, so elsewhere they stay cloaked beside the enemy. While a craft holds a special order, that order
    /// decides ([`Sim::held_special_decloaks`]).
    ///
    /// Evidence grade: measured on stock Armada II and Roots (bench): an attack order on a far enemy decloaks the ship at
    /// weapon range, and in stock one that names no enemy leaves it cloaked and silent beside one. The rest is read from
    /// the executables and hooks, static.
    pub(crate) fn decloak_attackers(&mut self, db: &ContentDb, enhanced: &[EntityId]) {
        if !db.features().attack_decloaks || self.specials.cloak.is_empty() {
            return;
        }
        let ids: Vec<EntityId> = self.specials.cloak.iter()
            .filter(|(id, state)| **state == CloakState::Cloaked && enhanced.binary_search(id).is_err())
            .map(|(id, _)| id)
            .filter(|&id| self.held_special_decloaks(db, id).unwrap_or_else(|| self.attack_decloaks(db, id)))
            .filter(|&id| !self.fights_from_cloak(db, id))
            .collect();
        if !ids.is_empty() {
            self.specials.order_cloak(db, &self.units, PlayerId::SCRIPT, &ids, false);
        }
    }

    /// Whether the attack of the fully cloaked `id` shows it now: see [`Sim::decloak_attackers`].
    fn attack_decloaks(&self, db: &ContentDb, id: EntityId) -> bool {
        let any_attack = cloak_rules::a_free_attack_decloaks(db.profile());
        let Some(enemy) = self.weapons.attack_of(id) else {
            // It has no enemy to fly to first.
            return any_attack && self.attacks_without_a_target(id);
        };
        (any_attack || self.attacks_a_named_enemy(id)) && self.closed_in_under_cloak(db, id, enemy)
    }

    /// Whether the cloaked `id` has come as near to `enemy` as it flies before it decloaks: into weapon range, with no
    /// planet between them. The engine's distance: between the hulls, and one more radius of a target that is a ship
    /// (measured on a station, the ship's part read from the executable, static).
    fn closed_in_under_cloak(&self, db: &ContentDb, id: EntityId, enemy: EntityId) -> bool {
        let (Some(u), Some(t)) = (self.units.get(id), self.units.get(enemy)) else { return false };
        if self.attack_mode(id).is_some() && cloak_rules::an_ordered_pattern_decloaks_from_afar(db.profile()) {
            return true;
        }
        let range = db.unit(u.def).and_then(|def| crate::orders::missile_detonator::attack_order_range(db, def)).unwrap_or(Fixed::ZERO);
        let ship = if t.kind == crate::world::EntityKind::Craft { db.unit(t.def).map_or(Fixed::ZERO, sta_content::UnitDef::class_radius) } else { Fixed::ZERO };
        !crate::movement::approach::out_of_reach(db, u, t, range + ship)
            && !crate::combat::fire_node::Planets::of(db, &self.units).block(u.pos, t.pos, t.id)
    }

    /// Whether the fully cloaked `id` need not show itself to fight: see [`Sim::decloak_attackers`].
    fn fights_from_cloak(&self, db: &ContentDb, id: EntityId) -> bool {
        let Some(unit) = self.units.get(id) else { return true };
        let Some(def) = db.unit(unit.def) else { return true };
        let open_fleet_cloak = self.specials.effective_cloak(db, unit).is_some_and(|c| c.fleet && !c.disable_weapons);
        open_fleet_cloak || fires_from_full_cloak(db, def)
    }
}

/// The unit fires its regular weapons from a full cloak and stays cloaked ([`cloak_rules::fire_from_cloak_class`]).
pub(crate) fn fires_from_full_cloak(db: &ContentDb, def: &sta_content::UnitDef) -> bool {
    cloak_rules::is_of_class(def, cloak_rules::fire_from_cloak_class(db.profile()))
}

/// Whether a special weapon may be fired or switched on through its own cloak's weapon hold.
/// Armada I lets only a `cloakEnable` special through. The Armada II family's special gate tests
/// only the full cloak, so during the engage and the disengage a special is ordered as usual
/// (read from the executables, static); the full cloak is [`cloak_lets_special`]'s.
pub(crate) fn passes_cloak_hold(db: &ContentDb, weapon: &WeaponDef) -> bool {
    db.a1_cloaked_special(weapon)
        || rules::special_gate(db.profile()).one_trigger && (weapon.a1_special.is_some() || weapon.a2_special.is_some())
}

/// The full-cloak gate of a special order: a fully cloaked craft may fire or switch on only a
/// weapon that sets `cloakEnable`, unless an allied cloak enhancer opens its gates (Armada II
/// family) or its Fleet Operations cloak leaves the weapons on (read from the executables and the
/// hook DLLs, static).
pub(crate) fn cloak_lets_special(flags: UnitFlags, weapon: &WeaponDef, open: impl FnOnce() -> bool) -> bool {
    !flags.contains(UnitFlags::CLOAKED) || weapon.base.cloak_enable == Some(true) || open()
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
#[cfg(test)]
mod probe_tests;
#[cfg(test)]
mod singularity_tests;
#[cfg(test)]
mod weapon_hold_tests;
#[cfg(test)]
mod cloak_gate_tests;
#[cfg(test)]
mod pause_tests;
