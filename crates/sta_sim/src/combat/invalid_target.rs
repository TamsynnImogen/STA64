//! The per-team "invalid as target" mark of the Armada II family (ordnance
//! `forceInvalidateTarget`, and the Roots `lodShift` gate on it).
//!
//! Rules (stock Armada II, Fleet Operations 3.x and 4.0 and the Roots engine; read from the
//! executables and the Fleet Operations hooks, static; not measured in a running game):
//!
//! - **The mark** is one bit per team (seat) on each unit. A set bit tells that team's own units
//!   to leave the unit alone; other teams are not affected.
//! - **Who marks.** Ordnance whose class sets `forceInvalidateTarget` (the key is read from the
//!   ordnance only; on a weapon it is dead data) marks its target for its owner's team when it
//!   takes its target (a shot's launch, a beam's start), every update a beam is sustained, and when
//!   it hits. It does not mark (and drops its target) when the target is phase cloaked, or when
//!   the target is hidden in a nebula and its owner is not; nor when its owner is gone or dying
//!   ([`Sim::mark_from_ordnance`]). A commanded special of such ordnance marks its target for the
//!   caster's team as its cast is tried, whether it takes or not ([`Sim::mark_on_commanded_special`]).
//! - **Class mark.** A unit whose class sets the Fleet Operations hooks' `invalidAsTarget` (the
//!   content reads it for no other original game) is marked for every seat each time its marks are cleared.
//! - **Lifetime.** The marks the readers see in one update are those made in the update before
//!   (the engine clears the mask between its command processing and its ordnance update):
//!   [`Sim::begin_invalid_marks`] opens the update's ordnance phase, [`Sim::finish_invalid_marks`]
//!   closes it. The Armada II family clears every mark at that point. The Roots hook keeps the
//!   marks of a craft or station that an enemy hit within its window ([`ROOTS_KEEP_TICKS`]),
//!   so marks pile up while it is under fire. A new order that names a craft or station clears the
//!   ordering team's bit on it ([`Sim::clear_invalid_mark_on_order`]), so an explicit attack fires
//!   on the update of the order and then holds fire while the mark is renewed.
//! - **Readers** (each reads the ordering unit's own team bit): regular weapon fire, explicit
//!   attack target included (`weapons::pick`); the fire at targets of opportunity, an idle craft's
//!   own pick (`targeting`) and the attack without a target (`orders`), all through the engine's
//!   valid-target test; the guard's attacker; the automatic special weapons' enemy picks, unless
//!   the weapon sets `ignoreValidAsTarget` (`specials::automatic`).
//! - **Roots gate** (`lodShift`, an ordnance key only the Roots engine reads): ordnance of a
//!   computer seat's unit with a non-zero `lodShift` does not mark a target whose current crew is
//!   above it; a negative value never marks ([`roots_gate_skips`]). The commanded cast is not gated.
//!
//! Armada I has no such key, and Native keeps no marks.

use sta_content::{ContentDb, Profile, WeaponDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ};

use crate::event::SimEvent;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind, Fnv, Table};
use crate::Sim;

/// Roots: a craft or station hit by an enemy fewer than this many ticks ago keeps its marks at the
/// clear (the Roots hook's window of eight fifths of a second, in ticks; read from the hook, static).
pub(crate) const ROOTS_KEEP_TICKS: u64 = 8 * TICK_HZ as u64 / 5;

/// What ordnance with `forceInvalidateTarget` leaves on its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InvalidMarks {
    None,
    /// A mark that the next update's ordnance phase clears.
    ForOneUpdate,
    /// The same, but the marks of a craft or station under enemy fire stay ([`ROOTS_KEEP_TICKS`]), and ordnance of
    /// a computer seat's unit leaves none on a target with more crew than its `lodShift` ([`roots_gate_skips`]).
    StayUnderFire,
}

impl InvalidMarks {
    fn of(profile: Profile) -> Self {
        match profile {
            // Read from the executables and the hooks, static.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => Self::ForOneUpdate,
            // Read from the engine and the hook, static.
            Profile::Fo4 => Self::StayUnderFire,
            // The game has no such key.
            Profile::Sta1Classic => Self::None,
            // Ours.
            Profile::Native => Self::None,
        }
    }
}

/// Whether the game has the marks at all, so that a save may hold some.
pub(crate) fn units_get_marked(profile: Profile) -> bool {
    InvalidMarks::of(profile) != InvalidMarks::None
}

/// The marks as the snapshot stores them: `(unit, team bits)`, ascending unit, no zero bits.
pub(crate) type InvalidTargetRows = Vec<(EntityId, u32)>;

/// The bit of `team` in a mark; seats past the mask's width carry none.
fn bit(team: PlayerId) -> Option<u32> {
    (team.0 < 32).then(|| 1u32 << team.0)
}

/// The marks, and the state of the ordnance phase that is open while the sim updates its weapons.
#[derive(Debug, Clone, Default)]
pub struct InvalidTargets {
    /// What the readers see in this update: team bits per unit, ascending id, none zero.
    marks: Table<u32>,
    /// Marks made in this update's ordnance phase, by ordnance or by a unit's class: they become [`Self::marks`] when
    /// the phase closes. Empty between updates.
    next: Table<u32>,
    /// The ordnance phase is open (between `begin` and `finish`).
    open: bool,
    /// Roots: the units whose marks survive this update's clear (ascending). Empty between updates.
    keep: Vec<EntityId>,
    /// The units hidden in a nebula in this update (ascending). Empty between updates.
    hidden: Vec<EntityId>,
}

impl InvalidTargets {
    pub(crate) fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }

    /// Is `target` marked for `team`?
    pub(crate) fn marked(&self, target: EntityId, team: PlayerId) -> bool {
        bit(team).is_some_and(|b| self.marks.get(target).is_some_and(|m| m & b != 0))
    }

    pub(crate) fn rows(&self) -> InvalidTargetRows {
        self.marks.iter().map(|(id, m)| (id, *m)).collect()
    }

    fn or(table: &mut Table<u32>, target: EntityId, team: PlayerId) {
        let Some(b) = bit(team) else { return };
        let m = table.get(target).copied().unwrap_or(0);
        table.insert(target, m | b);
    }

    /// Mark `target` for `team` in the marks the readers see now.
    pub(crate) fn mark_now(&mut self, target: EntityId, team: PlayerId) {
        Self::or(&mut self.marks, target, team);
    }

    /// Clear `team`'s bit on `target` in the marks the readers see now.
    pub(crate) fn clear_team(&mut self, target: EntityId, team: PlayerId) {
        let Some(b) = bit(team) else { return };
        if let Some(m) = self.marks.get(target).copied() {
            if m & !b == 0 {
                self.marks.remove(target);
            } else {
                self.marks.insert(target, m & !b);
            }
        }
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.marks.remove(id);
        self.next.remove(id);
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("invalid-targets-v1");
        h.u64(self.marks.len() as u64);
        for (id, m) in self.marks.iter() {
            h.u64(id.0 as u64);
            h.u64(u64::from(*m));
        }
    }

    /// `None` when rows do not ascend, a row is zero, names no unit that `exists` or sets the bit
    /// of a team that is no `seat`.
    pub(crate) fn from_rows(rows: InvalidTargetRows, exists: impl Fn(EntityId) -> bool, seat: impl Fn(PlayerId) -> bool) -> Option<InvalidTargets> {
        let seats = (0..32u8).filter(|&p| seat(PlayerId(p))).fold(0u32, |m, p| m | 1 << p);
        if rows.iter().any(|(id, m)| *m == 0 || *m & !seats != 0 || !exists(*id)) {
            return None;
        }
        Some(InvalidTargets { marks: Table::from_rows(rows)?, ..InvalidTargets::default() })
    }
}

/// Roots: does the `lodShift` gate keep ordnance of a computer seat's unit from marking a target
/// with `crew` (its current crew; none counts as zero)? The engine compares the two values' float
/// bit patterns as signed integers: for values at or above zero that is the float order, and a
/// negative `lodShift` is below every crew (read from the Roots engine, static).
pub(crate) fn roots_gate_skips(lod_shift: Fixed, crew: Fixed) -> bool {
    lod_shift != Fixed::ZERO && (lod_shift < Fixed::ZERO || lod_shift < crew)
}

impl Sim {
    /// Open the ordnance phase of this update (see the module docs): `hidden` are the units
    /// hidden in a nebula. Under Roots the marks of a craft or station an enemy hit within
    /// [`ROOTS_KEEP_TICKS`] are kept at the clear; every other profile keeps none. A unit whose
    /// marks are cleared and whose class sets `invalidAsTarget` gets every seat's mark back.
    pub(crate) fn begin_invalid_marks(&mut self, db: &ContentDb, hidden: &[EntityId]) {
        let rule = InvalidMarks::of(db.profile());
        if rule == InvalidMarks::None {
            return;
        }
        let by_class: Vec<EntityId> = self.units.iter().filter(|u| db.unit(u.def).is_some_and(|d| d.invalid_as_target)).map(|u| u.id).collect();
        let mut keep: Vec<EntityId> = match rule {
            InvalidMarks::None | InvalidMarks::ForOneUpdate => Vec::new(),
            InvalidMarks::StayUnderFire => self
                .invalid_targets
                .marks
                .iter()
                .map(|(id, _)| id)
                .chain(by_class.iter().copied())
                .filter(|&id| {
                    self.units.get(id).is_some_and(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station))
                        && self.alerts.since_hit(id, self.clock).is_some_and(|age| age < ROOTS_KEEP_TICKS)
                })
                .collect(),
        };
        keep.sort_unstable();
        keep.dedup();
        let everyone = self.players.iter().filter_map(|(seat, _)| bit(*seat)).fold(0u32, |all, b| all | b);
        let it = &mut self.invalid_targets;
        it.keep = keep;
        it.hidden = hidden.to_vec();
        it.hidden.sort_unstable();
        it.next = Table::new();
        for id in by_class {
            if everyone != 0 && it.keep.binary_search(&id).is_err() {
                it.next.insert(id, everyone);
            }
        }
        it.open = true;
    }

    /// Close the ordnance phase: the clear (keeping the marks [`Sim::begin_invalid_marks`] chose
    /// to keep), then this phase's marks.
    pub(crate) fn finish_invalid_marks(&mut self, db: &ContentDb, from: usize) {
        if !self.invalid_targets.open {
            return;
        }
        // Ordnance that took its target or hit this update (a shot's launch, a hit).
        let rows: Vec<(EntityId, sta_core::ContentKey, EntityId)> = self.events[from..]
            .iter()
            .filter_map(|e| match *e {
                SimEvent::Fired { shooter, weapon, target: crate::command::Target::Entity(t), .. } => Some((shooter, weapon, t)),
                SimEvent::Hit { target, by, weapon, .. } => Some((by, weapon, target)),
                _ => None,
            })
            .collect();
        for (by, weapon, target) in rows {
            if let Some(w) = db.weapon(weapon) {
                self.mark_from_ordnance(db, w, by, target);
            }
        }
        let it = &mut self.invalid_targets;
        let keep = std::mem::take(&mut it.keep);
        let mut marks: Table<u32> = Table::new();
        for (id, m) in it.marks.iter() {
            if keep.binary_search(&id).is_ok() {
                marks.insert(id, *m);
            }
        }
        for (id, m) in std::mem::take(&mut it.next).iter() {
            let old = marks.get(id).copied().unwrap_or(0);
            marks.insert(id, old | *m);
        }
        it.marks = marks;
        it.hidden.clear();
        it.open = false;
    }

    /// Ordnance of `w` from `owner` marks `target` (see the module docs), during the ordnance
    /// phase: the mark is seen from the next update on.
    pub(crate) fn mark_from_ordnance(&mut self, db: &ContentDb, w: &WeaponDef, owner: EntityId, target: EntityId) {
        if !self.invalid_targets.open || w.base.force_invalidate_target != Some(true) || owner == target {
            return;
        }
        let (Some(o), Some(t)) = (self.units.get(owner), self.units.get(target)) else { return };
        if o.flags.contains(UnitFlags::DYING) || self.specials.phased(db, t) {
            return;
        }
        let hidden = |id: EntityId| self.invalid_targets.hidden.binary_search(&id).is_ok();
        if hidden(target) && !hidden(owner) {
            return;
        }
        if InvalidMarks::of(db.profile()) == InvalidMarks::StayUnderFire
            && self.ai_seats.contains(&o.owner)
            && roots_gate_skips(w.base.lod_shift.unwrap_or(Fixed::ZERO), t.crew.map_or(Fixed::ZERO, |c| c[0]))
        {
            return;
        }
        // Only a seat's side has a bit (the snapshot refuses any other).
        if !self.is_seat_owner(o.owner) {
            return;
        }
        let team = o.owner;
        InvalidTargets::or(&mut self.invalid_targets.next, target, team);
    }

    /// A holding or tractor beam of `w` from `owner` held on `target` this update: the engine's
    /// beam hits its target every update, which notes the beam's owner as the target's attacker (the
    /// assist answers it, `targeting`, and a death without a named killer falls to it, `death_rings`) and
    /// stamps the target's last enemy hit as any hit
    /// does (`alert`: the yellow-alert opportunity window, the automatic specials' under-attack
    /// test, the Roots keep above), unless
    /// the target is phase cloaked or hidden in a nebula from an owner that is not (read from the
    /// executables, static). Ordnance with the Fleet Operations hooks' `registerTargetHit = 0`
    /// stamps nothing, as its other hits do not (the hook's effect here is not traced; todo).
    /// Armada II family only.
    pub(crate) fn stamp_sustained_hit(&mut self, db: &ContentDb, w: &WeaponDef, owner: EntityId, target: EntityId) {
        if !self.invalid_targets.open || w.fleet_policy.suppress_retaliation || owner == target {
            return;
        }
        let (Some(o), Some(t)) = (self.units.get(owner), self.units.get(target)) else { return };
        if o.flags.contains(UnitFlags::DYING) || self.specials.phased(db, t) {
            return;
        }
        let hidden = |id: EntityId| self.invalid_targets.hidden.binary_search(&id).is_ok();
        if hidden(target) && !hidden(owner) {
            return;
        }
        let enemy = crate::relations::Diplomacy::new(&self.players, &self.relations).is_enemy(t.owner, o.owner);
        if self.keeps_engagement() {
            self.engagement.note_hit(target, self.clock, owner);
        }
        self.note_last_attacker(db, target, owner);
        if enemy {
            self.alerts.stamp(target, self.clock);
        }
    }

    /// A commanded special of `w` that `caster` tried to cast at `target`: an ordnance with
    /// `forceInvalidateTarget` marks the target for the caster's team at once (seen by the
    /// readers of this update; the clear of the ordnance phase applies to it).
    pub(crate) fn mark_on_commanded_special(&mut self, db: &ContentDb, w: &WeaponDef, caster: EntityId, target: EntityId) {
        if !units_get_marked(db.profile()) || w.base.force_invalidate_target != Some(true) {
            return;
        }
        let Some(team) = self.units.get(caster).map(|u| u.owner).filter(|&p| self.is_seat_owner(p)) else { return };
        if self.units.get(target).is_some_and(|t| !t.flags.contains(UnitFlags::DYING)) {
            self.invalid_targets.mark_now(target, team);
        }
    }

    /// A new order of `units` names `target`: when it is a live craft or station, each ordered
    /// unit's team bit on it is cleared.
    pub(crate) fn clear_invalid_mark_on_order(&mut self, units: &[EntityId], target: EntityId) {
        if self.invalid_targets.is_empty()
            || !self.units.get(target).is_some_and(|t| matches!(t.kind, EntityKind::Craft | EntityKind::Station) && !t.flags.contains(UnitFlags::DYING))
        {
            return;
        }
        let teams: Vec<PlayerId> = units.iter().filter_map(|&id| self.units.get(id).map(|u| u.owner)).collect();
        for team in teams {
            self.invalid_targets.clear_team(target, team);
        }
    }

    /// Is `owner` one of the match's seats (the only sides the marks carry)?
    fn is_seat_owner(&self, owner: PlayerId) -> bool {
        self.players.iter().any(|(p, _)| *p == owner)
    }

    /// Is `t` marked for `u`'s team?
    pub(crate) fn marked_for(&self, u: &Entity, t: &Entity) -> bool {
        self.invalid_targets.marked(t.id, u.owner)
    }

    /// The view's copy of what the engine's target-validity tests read of each unit; only the Fleet Operations
    /// profiles' combat situation reads it, so it stays empty in the others.
    pub(crate) fn target_tests_view(&self) -> crate::view::TargetTestsView {
        let empty = crate::view::TargetTestsView::default();
        let Some(db) = self.content.as_deref() else { return empty };
        match db.profile() {
            // The combat situation is the hooks' own (read from the hooks, static).
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {}
            Profile::Sta1Classic | Profile::Sta2Classic | Profile::Native => return empty,
        }
        let derelicts = self.units.iter().filter(|u| self.subsystems.get(u.id).is_some_and(|r| r.derelict)).map(|u| u.id).collect();
        let searching = self
            .units
            .iter()
            .filter(|u| matches!(self.scripted.job(u.id), Some(crate::orders::Job::SearchAndDestroy)))
            .map(|u| u.id)
            .collect();
        crate::view::TargetTestsView {
            derelicts,
            barred: self.switches.barred_rows(),
            invalid_marks: self.invalid_targets.rows(),
            nebula_hidden: self.nebula_hidden_now(),
            searching,
        }
    }
}
