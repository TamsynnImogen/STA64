//! Scripted and held special-weapon attacks: the order process that makes a craft close
//! in on a special's target and fire it, then hand control back.
//!
//! Two callers share it. Under Armada I (`Sta1Classic`) a mission script orders a unit's
//! special ([`Sim::order_a1_special_attack`], script player only); in the Armada II family a
//! player's or a mission script's special ordered out of reach is held here ([`Sim::hold_a2_special`]) until the
//! craft is in range. While a row is held, [`Sim::special_fire_targets`] also decides what
//! the craft's regular weapons shoot at, which differs between stock Armada II and the
//! Fleet Operations hooks (see that function).
//!
//! The rows are simulation state: they are hashed into the digest and kept in snapshots,
//! so a new field needs both.
use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile, WeaponDef};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Vec3};

use super::Scripted;
use crate::Sim;
use crate::command::Target;
use crate::view::UnitFlags;
use crate::world::{Entities, EntityKind, Fnv, Table};

/// Armada I temporarily takes over the craft's process while a scripted
/// special is pending. A completed cast gives control back to its last task.
///
/// Under `special_order_approach` (the Armada II family, #1769) the same process holds a
/// player's special ordered out of reach, or while the craft's weapons are off: the order replaced the craft's orders, so a completed
/// cast returns to nothing and takes the order flow's follow-up instead
/// ([`Sim::after_commanded_special`]); a target that can no longer be taken ends it. The research was asked when the
/// order was given, so a technology lost on the way does not stop the shot ([`Sim::commanded_a2_special`]).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct SpecialAttack {
    slot: u8,
    weapon: ContentKey,
    target: Target,
    detour: Option<Detour>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Detour {
    return_to: Option<Vec3>,
}

impl SpecialAttack {
    pub(super) fn replace_target(&mut self, old: EntityId, new: EntityId) {
        if self.target == Target::Entity(old) {
            self.target = Target::Entity(new);
        }
    }

    pub(super) fn hash_into(&self, h: &mut Fnv, v3: impl Copy + Fn(&mut Fnv, &Vec3)) {
        h.u64(u64::from(self.slot));
        h.u64(u64::from(self.weapon.0));
        match self.target {
            Target::None => h.u64(0),
            Target::Entity(id) => {
                h.u64(1);
                h.u64(u64::from(id.0));
            }
            Target::Point(at) => {
                h.u64(2);
                v3(h, &at);
            }
        }
        match self.detour {
            None => h.u64(0),
            Some(Detour { return_to: None }) => h.u64(1),
            Some(Detour { return_to: Some(at) }) => {
                h.u64(2);
                v3(h, &at);
            }
        }
    }
}

impl Scripted {
    /// `id`'s special in slot `gone` has left: an ordered later one moves along. An order of the
    /// special itself finds another weapon there and ends.
    pub(crate) fn vacate_special_slot(&mut self, id: EntityId, gone: u8) {
        if let Some(process) = self.special_attacks.get_mut(id) && process.slot > gone {
            process.slot -= 1;
        }
    }

    pub(crate) fn a1_special_pending(&self, id: EntityId) -> bool {
        self.special_attacks.get(id).is_some()
    }

    pub(crate) fn drop_special_attack(&mut self, id: EntityId) {
        self.special_attacks.remove(id);
    }

    pub(crate) fn a1_special_detouring(&self, id: EntityId) -> bool {
        self.special_attacks.get(id).is_some_and(|process| process.detour.is_some())
    }

    pub(crate) fn a1_special_rows(&self) -> Vec<(EntityId, SpecialAttack)> {
        self.special_attacks.iter().map(|(id, process)| (id, *process)).collect()
    }

    pub(crate) fn restore_a1_specials(
        &mut self, rows: Vec<(EntityId, SpecialAttack)>, units: &Entities, db: Option<&ContentDb>,
    ) -> Option<()> {
        if rows.is_empty() { return Some(()) }
        let db = db.filter(|db| db.profile() == Profile::Sta1Classic || db.features().special_order_approach)?;
        if rows.iter().any(|(id, process)| {
            matches!(process.target, Target::Entity(EntityId::NONE))
                || db.weapon(process.weapon).is_none()
                || units.get(*id).is_none_or(|unit| !matches!(unit.kind, EntityKind::Craft | EntityKind::Station))
        }) {
            return None;
        }
        self.special_attacks = Table::from_rows(rows)?;
        Some(())
    }
}

/// The crafts whose last commanded special was `beneficial` (Armada II family; read from the
/// executable, static). The engine keeps the value in a per-craft flag that a commanded special
/// writes as it is set up and that only the next commanded special overwrites; its target rule
/// for a plain attack order reads it too ([`Sim::beneficial_picks`]). A craft is listed while
/// its flag is on. Saved in one record appended in the development format, in the digest once
/// any is listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LastSpecialBeneficial(std::collections::BTreeSet<EntityId>);

impl LastSpecialBeneficial {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn contains(&self, id: EntityId) -> bool {
        self.0.contains(&id)
    }

    pub(crate) fn set(&mut self, id: EntityId, on: bool) {
        if on {
            self.0.insert(id);
        } else {
            self.0.remove(&id);
        }
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.0.remove(&id);
    }

    /// The snapshot record: the listed crafts in id order.
    pub(crate) fn rows(&self) -> Vec<EntityId> {
        let LastSpecialBeneficial(crafts) = self;
        crafts.iter().copied().collect()
    }

    /// `None` for rows out of order, repeated or of an unknown entity.
    pub(crate) fn from_rows(rows: Vec<EntityId>, exists: impl Fn(EntityId) -> bool) -> Option<Self> {
        if !rows.windows(2).all(|w| w[0] < w[1]) || !rows.iter().all(|&id| exists(id)) {
            return None;
        }
        Some(Self(rows.into_iter().collect()))
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("last_special_beneficial");
        h.u64(self.0.len() as u64);
        for id in &self.0 {
            h.u64(u64::from(id.0));
        }
    }
}

impl Sim {
    pub(crate) fn order_a1_special_attack(
        &mut self, player: PlayerId, id: EntityId, slot: u8, target: Target,
    ) -> bool {
        let Some(db) = self.content.as_deref().filter(|db| db.profile() == Profile::Sta1Classic) else {
            return false;
        };
        let Some(unit) = self.units.get(id) else { return false };
        let Some(weapon) = self.a1_script_special(db, id, slot) else { return false };
        if player != PlayerId::SCRIPT || !matches!(unit.kind, EntityKind::Craft | EntityKind::Station)
            || unit.hull[0] <= Fixed::ZERO || unit.is_unfinished() || self.production.is_welding(id)
            || self.wormhole_transit.is_stuffed(id) || self.wormhole_transit.in_transit(id)
            || matches!(target, Target::Entity(other) if !self.live_special_target(other))
            || matches!(target, Target::Point(at) if !crate::specials::authored_a1_gate_exit(db, player, weapon)
                && !self.bounds.is_none_or(|(min, max)|
                    at.x >= min.x && at.x <= max.x && at.z >= min.z && at.z <= max.z))
        {
            return false;
        }
        let detour = self.scripted.special_attacks.get(id).and_then(|active| active.detour);
        self.scripted.special_attacks.insert(id, SpecialAttack { slot, weapon: weapon.key, target, detour });
        true
    }

    /// Keep a player's or a script's special ordered out of reach (see [`SpecialAttack`]); the craft closes in
    /// from the next step on.
    pub(crate) fn hold_a2_special(&mut self, db: &ContentDb, id: EntityId, slot: u8, target: Target) {
        if let Some(weapon) = self.a1_script_special(db, id, slot) {
            let key = weapon.key;
            self.scripted.special_attacks.insert(id, SpecialAttack { slot, weapon: key, target, detour: None });
        }
    }

    /// Whether the special order `id` holds asks a fully cloaked craft to decloak: once in reach
    /// of the order's unit target, with a weapon that does not set `cloakEnable` (Armada II
    /// family; read from the executables, static). Only Roots does so for an order at a point;
    /// elsewhere such an order waits under the cloak until the player drops it. `None`: it holds
    /// no special order.
    pub(crate) fn held_special_decloaks(&self, db: &ContentDb, id: EntityId) -> Option<bool> {
        if !db.profile().is_armada2() {
            return None;
        }
        let held = self.scripted.special_attacks.get(id)?;
        let aimed = match held.target {
            Target::Entity(_) => true,
            Target::Point(_) => db.profile() == Profile::Fo4,
            Target::None => false,
        };
        Some(aimed && self.a2_special_in_reach(db, id, held.slot, held.target)
            && self.a1_script_special(db, id, held.slot).is_some_and(|w| w.base.cloak_enable != Some(true)))
    }

    /// The regular weapons' target of each craft holding a commanded special (Armada II family;
    /// read from the executable and the three Fleet Operations hooks, static). The special's
    /// unit target becomes the target the craft's regular weapons fire at when it is visible to
    /// the craft's owner, no planet lies across the line from the craft to it (the attack
    /// approach's test) and the special is not `beneficial`; stock Armada II also gives it to a
    /// computer player's craft whatever the special. The Fleet Operations hooks drop that
    /// computer-player case, so under them a beneficial special never turns the regular weapons
    /// on the unit it helps. Under Roots a craft that is still closing in has no row either
    /// ([`closing_in_for_a_special_fires_at_the_own_pick`](crate::combat::rules::closing_in_for_a_special_fires_at_the_own_pick)).
    /// Without a row the craft picks its target as it would idle (an
    /// enemy, or none). The engine keeps the last commanded special's `beneficial`
    /// and applies the same test to a later attack order's target ([`Sim::beneficial_picks`]).
    pub(crate) fn special_fire_targets(&mut self, db: &ContentDb) -> Vec<(EntityId, EntityId)> {
        if self.scripted.special_attacks.is_empty() || !db.profile().is_armada2() {
            return Vec::new();
        }
        let held: Vec<(EntityId, u8, EntityId)> = self.scripted.special_attacks.iter()
            .filter_map(|(id, process)| match process.target {
                Target::Entity(t) if t != id && self.live_special_target(t) => Some((id, process.slot, t)),
                _ => None,
            })
            .collect();
        if held.is_empty() {
            return Vec::new();
        }
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations);
        let visibility = crate::sensors::compute_memo(&mut self.nav.sight, &self.units, Some(db), dip, &self.specials, &self.subsystems, self.clock, self.bounds).shared;
        let computer_case = !db.profile().has_fo_hook();
        let planets = crate::combat::fire_node::Planets::of(db, &self.units);
        let own_pick_on_the_way = crate::combat::rules::closing_in_for_a_special_fires_at_the_own_pick(db.profile());
        held.into_iter().filter_map(|(id, slot, target)| {
            if own_pick_on_the_way && !self.a2_special_in_reach(db, id, slot, Target::Entity(target)) {
                return None;
            }
            let caster = self.units.get(id)?;
            let owner = caster.owner;
            let beneficial = self.a1_script_special(db, id, slot)?.base.beneficial == Some(true);
            let visible = self.players.is_empty()
                || visibility.iter().find(|(p, _)| *p == owner).is_some_and(|(_, ids)| ids.binary_search(&target).is_ok());
            // A target gone from the units blocks nothing: the computer-player case keeps its row.
            let blocked = self.units.get(target).is_some_and(|t| planets.block(caster.pos, t.pos, target));
            let computer = computer_case && self.a2_computer_seat(owner);
            ((visible && !blocked && !beneficial) || computer).then_some((id, target))
        }).collect()
    }

    /// A commanded special of `id` in `slot` at `target`, ordered by `player`, is stored as the
    /// craft's order (Armada II family): the craft's flag takes the special's `beneficial`,
    /// whatever the cast then does (cooldown, energy and readiness are not asked). The engine
    /// stores no order, and so sets nothing, for an order with no target or for a multi-ship
    /// special (`multiReqClass` keys); a computer player fires its specials directly,
    /// never through this order (read from the executable, static), so STA64's computer
    /// players' special orders set nothing either.
    pub(crate) fn latch_commanded_special(&mut self, db: &ContentDb, player: PlayerId, id: EntityId, slot: u8, target: Target) {
        if !db.profile().is_armada2() || target == Target::None || self.ai_seats.contains(&player) {
            return;
        }
        let Some(weapon) = self.a1_script_special(db, id, slot) else { return };
        if weapon.multi_ship {
            return;
        }
        let on = weapon.base.beneficial == Some(true);
        self.last_special_beneficial.set(id, on);
    }

    /// The crafts whose plain attack order's target fails the commanded-target test this tick
    /// because their last commanded special was `beneficial`, with what becomes their current
    /// target instead (Armada II family; read from the executable and the three Fleet
    /// Operations hooks, static). Stock Armada II lets a computer player's craft keep its
    /// ordered target whatever the flag; the hooks remove that case. For a failing craft:
    ///
    /// - at green alert the engine's pick gives no target at all: the row says `None`;
    /// - it keeps its ordered target (no row) while that target is within its weapons' reach,
    ///   seen by its owner, an enemy, not marked invalid for it and not behind a planet, and,
    ///   at yellow or while the craft is cloaked, has this craft as its own current target;
    /// - otherwise the combat assessment's best-scored enemy becomes its current target: its
    ///   regular weapons fire at it (at yellow only while opportunity fire is allowed) and it
    ///   closes on it as on an attack order's target. When that enemy is the ordered target
    ///   itself there is no row; when there is none the row says `None`.
    ///
    /// A `None` row: the regular weapons fire at nothing and the craft closes on its ordered
    /// target's centre, without the attack buffer and without turning to face it.
    ///
    /// The assessment is approximated (see the `beneficial` key note): its reach is the larger
    /// of the craft's sensor range and its weapons' reach, centre to centre in three
    /// dimensions, without the team's sensor upgrade; it is taken every tick (the engine
    /// refreshes it every two seconds or when a unit it tracks dies), and ties go to the
    /// nearer on the map plane, then the lower id. Ascending.
    pub(crate) fn beneficial_picks(&mut self, db: &ContentDb) -> Vec<(EntityId, Option<EntityId>)> {
        if self.last_special_beneficial.is_empty() || !db.profile().is_armada2() {
            return Vec::new();
        }
        let computer_case = !db.profile().has_fo_hook();
        let latched: Vec<(EntityId, EntityId)> = self.last_special_beneficial.rows().into_iter()
            .filter(|&id| !(computer_case && self.units.get(id).is_some_and(|u| self.a2_computer_seat(u.owner))))
            .filter_map(|id| Some((id, self.weapons.attack_of(id)?)))
            .collect();
        if latched.is_empty() {
            return Vec::new();
        }
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations).with_unlike(&self.enemy_of_all);
        let derelicts = crate::combat::targeting::Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
        let visibility = crate::sensors::compute_memo(&mut self.nav.sight, &self.units, Some(db), dip, &self.specials, &self.subsystems, self.clock, self.bounds).shared;
        let planets = crate::combat::fire_node::Planets::of(db, &self.units);
        let mut rows = Vec::new();
        for (id, ordered) in latched {
            let (Some(u), Some(o)) = (self.units.get(id), self.units.get(ordered)) else { continue };
            if self.alerts.state(id) == crate::command::AlertState::Green {
                rows.push((id, None));
                continue;
            }
            let Some(def) = db.unit(u.def) else { continue };
            let Some(range) = crate::movement::approach::attack_range(db, def) else { continue };
            let seen = visibility.iter().find(|(p, _)| *p == u.owner).map(|(_, ids)| ids.as_slice());
            let side = |t: &crate::world::Entity| crate::relations::Side::of(t, self.perception.get(t.id).copied().unwrap_or(t.owner));
            // At yellow, and at red while cloaked, the engine keeps the ordered target only while
            // that target's own current target is this craft; STA64 reads the target's current
            // target from its orders ([`crate::combat::weapons::Weapons::current_target`]).
            let targeting_me_only = match self.alerts.state(id) {
                crate::command::AlertState::Yellow => true,
                _ => u.flags.contains(crate::view::UnitFlags::CLOAKED),
            };
            let valid = crate::combat::weapons::in_fire_reach(db, u, o, range)
                && seen.is_none_or(|ids| ids.binary_search(&ordered).is_ok())
                && dip.units_enemy(crate::relations::Side::of(u, u.owner), side(o))
                && !self.marked_for(u, o)
                && !self.nebula_hides(db, u, o)
                && !planets.block(u.pos, o.pos, ordered)
                && (!targeting_me_only || self.weapons.current_target(ordered) == Some(id));
            if valid {
                continue;
            }
            let reach = def.sensor.max(range);
            let candidates = self.units.iter().filter(|t| crate::combat::weapons::within_3d(u.pos, t.pos, reach)
                && crate::combat::targeting::candidate(db, u, t, dip, &self.perception, seen, Some(&self.switches), derelicts)
                && !self.marked_for(u, t) && !self.nebula_hides(db, u, t));
            match crate::combat::targeting::best(db, u, reach, false, candidates) {
                Some(pick) if pick.id == ordered => {}
                pick => rows.push((id, pick.map(|p| p.id))),
            }
        }
        rows
    }

    /// A special ordered at a target under a cease-fire its weapon does not override: the craft
    /// stops instead ([`Sim::step_a1_special_attack`]). True when it did.
    pub(crate) fn stop_special_under_cease_fire(&mut self, db: &ContentDb, c: &crate::command::Command, id: EntityId, slot: u8, target: Target) -> bool {
        let stops = !self.ai_seats.contains(&c.player) && self.a2_special_hold_valid(db, c.player, id, slot, target)
            && self.units.get(id).is_some_and(|u| u.kind == EntityKind::Craft);
        stops && self.apply_command(&crate::command::Command {
            player: c.player, seq: c.seq,
            kind: crate::command::CommandKind::Order(crate::command::Order::Stop { units: vec![id] }),
        })
    }

    /// Whether `id`'s special in `slot` has `warpEnable` on (absent: off).
    pub(crate) fn special_warp_enabled(&self, db: &ContentDb, id: EntityId, slot: u8) -> bool {
        self.units.get(id).and_then(|u| db.unit(u.def))
            .and_then(|def| crate::specials::with_assimilated(db, def, self.specials.assimilated(id)).nth(usize::from(slot)))
            .is_some_and(|(_, _, w)| w.base.warp_enable == Some(true))
    }

    /// A special order with `warpEnable` replaces the craft's orders without ending its warp: its
    /// attack, aims, legs, work and scripted order end, the warp state stays.
    pub(crate) fn clear_orders_keeping_warp(&mut self, player: PlayerId, id: EntityId) {
        self.weapons.stop_attack(&self.units, player, &[id]);
        self.alerts.clear_aims(&self.units, player, &[id]);
        self.economy.cancel(self.content.as_deref(), &self.units, player, &[id]);
        self.movement.clear_waypoints(id);
        self.scripted.remove(id);
    }

    fn a1_script_special<'a>(&self, db: &'a ContentDb, id: EntityId, slot: u8) -> Option<&'a WeaponDef> {
        self.mounted_script_special(db, id, slot).map(|(_, weapon)| weapon)
    }

    /// The special with its mount.
    fn mounted_script_special<'a>(&self, db: &'a ContentDb, id: EntityId, slot: u8) -> Option<(usize, &'a WeaponDef)> {
        let def = db.unit(self.units.get(id)?.def)?;
        let (mount, _, weapon) = crate::specials::with_assimilated(db, def, self.specials.assimilated(id))
            .nth(usize::from(slot))?;
        (weapon.a1_special.is_some() || weapon.a2_special.is_some()).then_some((mount, weapon))
    }

    fn live_special_target(&self, id: EntityId) -> bool {
        self.units.get(id).is_some_and(|unit| unit.hull[0] > Fixed::ZERO && !unit.flags.contains(UnitFlags::DYING))
    }

    pub(super) fn step_a1_special_attack(&mut self, db: &ContentDb, id: EntityId) {
        let Some(SpecialAttack { slot, target, weapon, detour }) = self.scripted.special_attacks.get(id).copied() else { return };
        let Some((mount, weapon)) = self.mounted_script_special(db, id, slot).filter(|(_, w)| w.key == weapon) else {
            self.finish_a1_special_attack(id);
            return;
        };
        // The engine's attack routine turns the order into a stop while a cease-fire is on (read
        // from the executable, static). STA64 lets a weapon that overrides the cease-fire go on.
        if self.fleet_cease_fire() && !weapon.fleet_policy.override_cease_fire {
            self.finish_a1_special_attack(id);
            self.set_target(id, None);
            return;
        }
        // Its model has none of the weapon's nodes: it would close in for ever.
        let never = |def: &sta_content::UnitDef| crate::specials::nodes::never_reaches(db, def, mount);
        if target != Target::None && self.units.get(id).and_then(|u| db.unit(u.def)).is_some_and(never) {
            self.finish_a1_special_attack(id);
            return;
        }
        let at = match target {
            Target::None => None,
            Target::Point(at) => Some(at),
            Target::Entity(other) if self.live_special_target(other) => self.units.get(other).map(|unit| unit.pos),
            Target::Entity(_) => {
                self.finish_a1_special_attack(id);
                return;
            }
        };
        // Armada I's process belongs to the mission script; the Armada II family's is its owner's order.
        let commanded = db.profile() != Profile::Sta1Classic;
        let player = if commanded { self.units.get(id).map_or(PlayerId::SCRIPT, |u| u.owner) } else { PlayerId::SCRIPT };
        // A held order at a running toggled special ([`Sim::a2_toggle_refire`]) triggers it only
        // once in reach, as a switch-off (dropped while its shot timer runs); out of reach the
        // craft only closes in (read from the executable, static).
        let refire = commanded && self.a2_toggle_refire(db, id, slot, target);
        let switch_off = refire && self.a2_special_in_reach(db, id, slot, target);
        if (!refire || switch_off)
            && self.commanded_a2_special(db, player, id, slot, target)
                .or_else(|| self.commanded_a1_special(db, player, id, slot, target)) == Some(true)
        {
            self.finish_a1_special_attack(id);
            if switch_off {
                self.after_toggle_switch_off(db, (player, 0), id, slot, target);
            } else if commanded {
                self.after_commanded_special(db, (player, 0), id, slot, target, false);
            }
            return;
        }
        // A target it may no longer take ends the order, whoever gave it.
        if commanded && !self.a2_special_hold_valid(db, PlayerId::SCRIPT, id, slot, target) {
            self.finish_a1_special_attack(id);
            return;
        }
        // In reach, the engine triggers the weapon once and the order is spent: a cooldown that
        // still runs, or special energy or ammunition it lacks, make the weapon's own update drop
        // the shot, and the order's follow-up runs all the same (read from the executable,
        // static; the Fleet Operations hooks add no readiness test, static). Anything else that
        // stops the cast (a cloak, a weapons hold) keeps the order, retried each tick.
        // So does a target the weapon's `validTargets` leaves out.
        if commanded && self.a2_special_in_reach(db, id, slot, target) && self.a2_special_unready(db, id, slot)
            && !self.a2_special_refuses(db, id, slot, target)
        {
            self.finish_a1_special_attack(id);
            self.delay_for_unfired_special(db, id, slot);
            self.after_unfired_special(db, (player, 0), id, slot, target);
            return;
        }
        let out_of_reach = if commanded {
            !self.a2_special_in_reach(db, id, slot, target)
        } else {
            at.is_some_and(|at| self.units.get(id).is_some_and(|unit| db.unit(unit.def).is_some_and(|def|
                !crate::specials::nodes::reaches(db, unit, def, mount, weapon, at, || crate::specials::a1::in_range(unit.pos, at, weapon.range)))))
        };
        let Some(unit) = self.units.get(id) else { return };
        if let Some(at) = at.filter(|_| unit.kind == EntityKind::Craft && unit.mobile()
            && weapon.range > Fixed::ZERO && out_of_reach)
        {
            let previous = unit.target;
            if detour.is_none() {
                if let Some(process) = self.scripted.special_attacks.get_mut(id) {
                    process.detour = Some(Detour { return_to: previous });
                }
                self.leave_group(id);
                self.watchdog.remove(id);
            }
            self.set_target(id, Some(at));
        } else if detour.is_some() {
            self.set_target(id, None);
        }
    }

    fn finish_a1_special_attack(&mut self, id: EntityId) {
        if let Some(process) = self.scripted.special_attacks.remove(id)
            && let Some(detour) = process.detour
        {
            self.set_target(id, detour.return_to);
        }
    }
}
