//! Weapons (SIM-04): targeting, hardpoints, fire arcs, refire, beams and
//! projectiles, emitting `Fired` and `Hit` (S4).
//!
//! - Each armed entity has one mount per hardpoint of its definition. A mount
//!   fires when its weapon is ready, the target is alive, inside the weapon's
//!   range and inside the hardpoint's arc ([`in_arc`]; in the Armada II family the engines'
//!   strict test, [`in_cone`], about the hull's pitched facing for a craft with a pitch servo
//!   ([`in_hull_cone`]) and pitched toward the target for other units that move,
//!   [`in_pitched_cone`] (INTERIM); artillery fire at a point ignores it there).
//!   In a seated game the target must also be in the shooter's team's current
//!   sensor visibility; an allied spotter can supply that vision.
//! - Armada II family: each shot leaves from one node of the weapon's list, the usable node
//!   nearest the target (a planet across a node's line of fire makes it unusable); a weapon
//!   with no usable node does not fire, does not reload and passes over that target
//!   ([`super::fire_node`]).
//! - A beam hits on the tick it fires and is drawn for `duration` ticks (the
//!   client derives `fire.end` as the `Fired` tick plus `duration`). A
//!   projectile flies at `shot_speed` toward its target's current position and
//!   hits on the tick it arrives; its first move is the tick after it fired.
//! - In stock Armada I (read from the executable, static) and with
//!   `beam_damage_at_end` (issue #1068, stock Armada II) a regular beam's hit is
//!   not sent on the tick it fires but on the tick its life ends: the beam is
//!   kept as a [`Beam`] in flight until then. On every tick of its life it is
//!   lost, for good, when its shooter or its target is gone or the target is
//!   farther than [`BEAM_BREAK_RANGE_FACTOR`] times the weapon's range
//!   ([`beam_holds`]). Evidence: the damage lands exactly on the fire tick
//!   plus the life in ticks, and on the fire tick for a life of none
//!   (measured, repeated, no spread); a shooter that dies during the life
//!   loses the beam (measured, repeated); so does a target beyond the range
//!   factor (the factor: measured, repeated, with controls; the point the
//!   distance is taken from is INTERIM, see [`beam_holds`]); the other
//!   cancelling cases are read from the executable, static, not measured. The
//!   beam still lands when the
//!   shooter's weapons are switched off, when it is given a move order or
//!   starts to cloak, and when the target cloaks or changes side (measured,
//!   once each). STA64's own rules, on which the evidence is silent: the hit
//!   roll stays at fire time and a missed beam keeps nothing; a beam follows a
//!   replaced target as a shot does. Only the regular beam class ([`REGULAR_BEAM_CLASS`],
//!   [`lands_at_end`]): the other beam classes, weapons without ordnance, point
//!   defence, sustained special beams and mining beams hit as before.
//! - Under `start_fire_hold` nothing fires before [`START_HOLD_TICKS`] of
//!   mission time (SIM-53). An
//!   `Attack` order adds no delay of its own: a mount fires on the first
//!   tick its reload allows (a new unit's initial reload, SIM-35), and a
//!   re-order onto another target takes effect at each mount's next shot.
//! - Targets: an `Attack` order, else the nearest enemy in the weapon's range
//!   (ties to the lowest id); under `target_score` one best-scoring enemy per
//!   craft (`targeting`). Under `attack_opportunity_fire` (Roots) a weapon whose
//!   ordered target is out of reach takes another enemy as if it had no order. Point-defence weapons do not shoot at units (`pd.rs` runs them).
//! - A unit in its dying phase (`dying_phase`, #1100, see `dying`) fires nothing, is not
//!   picked as a target, and an attack ordered on it ends; shots and beams already on their
//!   way to it land.
//! - `Hit` carries the weapon's damage as `hull` and zero `shield`: applying
//!   it (shields, hull, destruction) is `damage.rs`, which rewrites the split.
//!
//! Order each tick: shots in flight move (ascending shot id), then shooters
//! fire (ascending entity id, hardpoints in definition order).
//! Bursts and some ordnance contact shapes are still open.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, FireArc, Profile, WeaponDef, WeaponKind};
use sta_content::target_hardpoints::AimLocation;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Tick, Vec3};

use super::{damage::Subsystems, pd::{Pd, PdRec}, rules::{self, BeamRules, IdleFire, ShotDamage}};
use crate::Rng;
use crate::alert::Opportunity;
use crate::specials::{self, Specials};
use crate::event::{SimEvent, Target};
use crate::ship_upgrades::{Effect, ShipUpgrades};
use crate::relations::Side;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind, Fnv, Table};

mod arcs;
mod beams;
mod fire;
pub(crate) use fire::PulseShot;
mod pick;
mod probes;
mod reach;
mod reload;
mod save;

use super::{a1_area_cannon, a1_beam, casualty, damage, effect_objects, fire_node, flight, hit_condition, hit_roll, muzzle, ordnance_motion, targeting};
use arcs::projectile_facing;
use beams::beam_holds;
use reload::{fleet_ops_cycle, scaled};
pub use arcs::{facing, in_arc, in_cone, in_hull_cone, in_pitched_cone};
pub use beams::{BEAM_BREAK_RANGE_FACTOR, lands_at_end};
pub(crate) use arcs::shield_facing;
pub(crate) use beams::Beam;
use pick::guns_reach;
pub(super) use probes::random_point;
pub(crate) use reach::{flat, in_fire_reach, in_radii_reach, sphere_gap, squared_3d, within_3d};
pub use reload::WeaponWait;
pub(crate) use reload::{BankMount, CannonProgress, first_reload, reload_delay, shot_reload};
pub(crate) use save::{BanksRec, CannonProgressRec, HitLocationsRec, LastTargets, ShiftNodesRec, WeaponsRec};
pub(super) use arcs::ArcGate;
pub(super) use reload::draw;
#[cfg(test)]
pub(crate) use beams::REGULAR_BEAM_CLASS;
#[cfg(test)]
pub(crate) use reload::crew_delay_factor;

/// Whether this weapon attacks units in regular combat. Point defence, special
/// abilities, mining and tractor beams, and colonizer pods use their own paths.
/// Measured on stock A2 and Roots + STA2 Classic: a freighter and a
/// construction ship do not take part in an attack order.
pub fn attacks_units(w: &sta_content::WeaponDef) -> bool {
    w.base.special != Some(true) && !crate::specials::is_special(w) && fires_ordnance(w)
}

/// [`attacks_units`] without the question whether the weapon is a special.
pub(crate) fn fires_ordnance(w: &sta_content::WeaponDef) -> bool {
    let tool = matches!(w.class.0.as_str(), "minebm" | "tractor_bm");
    w.kind != WeaponKind::PointDefence
        && w.probe.is_none()
        && w.resupply_filter.is_none()
        && !tool
        && w.colonize.is_none()
        && w.colonize_beam.is_none()
}

pub(crate) fn regular_artillery(weapon: &sta_content::WeaponDef) -> bool {
    weapon.ground_ordnance.is_some() && !weapon.fleet_policy.terrain_only && attacks_units(weapon)
}

/// May an attack order name `target` at all: an object with a hull that is not dying and not a station under
/// construction, which is no target in the originals until it is finished (read from the executables, static).
pub(crate) fn attackable(target: &Entity) -> bool {
    target.hull[1] > Fixed::ZERO && !target.flags.contains(UnitFlags::DYING) && !target.is_unfinished()
}

/// Does `id` take an `Attack` order on `target` from `player` (any unit, for
/// scripts and the bench): an armed unit that is not the target and that the
/// player may order. The target's own validity is checked by the caller.
pub(crate) fn takes_attack(db: &ContentDb, units: &Entities, player: PlayerId, id: EntityId, target: EntityId) -> bool {
    id != target && takes_attack_order(db, units, player, id)
}

/// Does `id` take an attack order from `player` at all, on a unit or at a point: an armed,
/// finished unit the player may order. The others drop the order and keep what they were
/// doing (Armada II: the craft's check of a new command refuses an attack to a craft that cannot attack or
/// has no weapons, read from the executable, static; measured for an attack on a unit).
pub(crate) fn takes_attack_order(db: &ContentDb, units: &Entities, player: PlayerId, id: EntityId) -> bool {
    units.get(id).is_some_and(|u| {
        !u.is_unfinished()
            && (!player.is_player() || u.owner == player)
            && db.unit(u.def).is_some_and(|d| armed(db, d) && (!player.is_player() || !class_refuses_attack_order(db, d)))
    })
}

/// Can a player order this craft to attack (HUD, right-click, hotkey)? Armed
/// ([`armed`]) and not refused by [`class_refuses_attack_order`].
pub fn can_attack(db: &ContentDb, def: &sta_content::UnitDef) -> bool {
    armed(db, def) && !class_refuses_attack_order(db, def)
}

/// Does the class key `canAttack = 0` refuse a player's attack order? Only in Native (STA64's
/// own rule). Every original game reads the key only in the idle and stop handler and the AI,
/// never to accept an order or show its button (read from the executables and hooks, static);
/// stock Armada II accepts the order and closes in (measured, #1766), so a game profile
/// accepts it.
pub(crate) fn class_refuses_attack_order(db: &ContentDb, def: &sta_content::UnitDef) -> bool {
    match db.profile() {
        Profile::Native => !crate::movement::approach::class_may_attack(def),
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
    }
}

/// A hardpoint whose weapon [`attacks_units`].
pub fn armed(db: &ContentDb, def: &sta_content::UnitDef) -> bool {
    def.hardpoints.iter().any(|hp| db.weapon(hp.weapon.key).is_some_and(attacks_units))
}

/// Under `start_fire_hold`, no weapon fires at a unit before this much
/// mission time (SIM-53): every craft holds fire for the first two seconds
/// of a game, also with its weapons long ready. Measured on stock A2 1.1 and Roots + STA2
/// Classic (scenes built 0.33 to 0.86 s into the mission: first shots on the
/// first frame after 2.0 s; built at 5.1 s, no hold); no ODF or cfg key
/// sets it, and the engine code that holds fire was not found (not
/// measured: Armada I, point defence and specials, which keep their rules).
pub const START_HOLD_TICKS: u64 = 2 * TICK_HZ as u64;

/// The team upgrade on a shot that lands: the shooter's, while it is in the world. An effect object has no hull and
/// counts all the same (the engine asks for the object and its team only; read from the executables, static).
pub(crate) fn ordnance_damage_multiplier(units: &Entities, upgrades: &ShipUpgrades, shooter: EntityId) -> Fixed {
    units.get(shooter).filter(|u| (u.hull[0] > Fixed::ZERO || u.hull[1] <= Fixed::ZERO) && !u.flags.contains(UnitFlags::DYING))
        .map_or(Fixed::ONE, |u| upgrades.multiplier(u.owner, Effect::WeaponDamage))
}

/// One hardpoint's firing state: the first tick its weapon may fire again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Mount {
    ready: u64,
}

/// A projectile in flight.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Shot {
    pub(super) id: u32,
    pub(super) shooter: EntityId,
    pub(super) weapon: ContentKey,
    pub(super) target: EntityId,
    pub(super) pos: Vec3,
    /// Units per tick.
    pub(super) step: Fixed,
    pub(super) damage: Fixed,
    /// The shot's own flight under `ordnance_flight` (see `flight`); `None`: it homes on its
    /// target every tick. Not part of this record: the snapshot keeps it in a record of its own.
    #[serde(skip)]
    pub(super) flight: Option<super::flight::Flight>,
    /// The hit location an Armada II family shot rolled when it was made (`casualty::roll_at_fire`).
    /// The snapshot keeps it in a record of its own.
    #[serde(skip)]
    pub(super) location: Option<AimLocation>,
    /// The node of `location`'s aim list the shot flies to, chosen when it was made
    /// (`casualty::aim_node`); `None`: the model root. The snapshot keeps it in a record of its own.
    #[serde(skip)]
    pub(super) aim_node: Option<u16>,
}

impl Shot {
    /// Where on `t` the shot flies to, as an offset from its centre in world axes: its aim
    /// node for a shot that rolled its hit location when it was made, else the centre.
    pub(super) fn aim_offset(&self, db: &ContentDb, t: &Entity) -> Vec3 {
        self.location.map_or(Vec3::ZERO, |location| super::casualty::aim_offset(db, location, self.aim_node, t))
    }
}

/// Weapon state of the whole sim.
#[derive(Debug, Clone, Default)]
pub struct Weapons {
    pub(crate) ammunition: super::ammunition::Ammunition,
    /// What each unit was ordered to attack.
    attack: Table<EntityId>,
    turret_angles: BTreeMap<(EntityId, u8), [Fixed; 2]>,
    mounts: Table<Vec<Mount>>,
    pub(super) cannon_cycles: BTreeMap<(EntityId, u8), CannonProgress>,
    pub(super) cannon_history: BTreeMap<(EntityId, u8), Vec<EntityId>>,
    /// `HardpointShift` mounts: the weapon and the node of its list each fired from last, which
    /// its next shot passes over unless no other node is usable (`fire_node`). A mount whose
    /// weapon is now another (gained in play, replaced) has its entry dropped before it fires.
    shift_nodes: BTreeMap<(EntityId, u8), (ContentKey, u16)>,
    /// The mounts of cannons that bank shots ([`BankMount`]).
    banks: BTreeMap<(EntityId, u8), BankMount>,
    shots: Vec<Shot>,
    /// The shots of bio pulses to fire in this tick's step; empty between ticks.
    pulse_shots: Vec<PulseShot>,
    /// Beams whose life has not ended (`beam_damage_at_end`), in the order they fired.
    beams: Vec<Beam>,
    next_shot: u32,
    /// Pre-format-62 shots already included the shooter's upgrade at launch.
    legacy_damage_through: u32,
    pd: Pd,
    /// Crafts that hold fire this tick (SIM-36 `builder_hold_fire`: a
    /// construction ship flying to its site or building). Set by the sim
    /// before each step from production state; not state of its own.
    held: Vec<EntityId>,
    /// Idle units that fire nothing on their own initiative this tick, whatever their alert (an idle
    /// Roots hook fighter whose carrier is at green or scouting, `fleet_ops4`). Ascending id. Set by
    /// the sim before each step; not state of its own.
    quiet: Vec<EntityId>,
    /// Craft whose attack is one without a target, by the profiles of
    /// [`super::rules::an_attack_outlives_its_target`]: the enemy they took is no ordered target, and is fired at only
    /// while opportunity fire is allowed. Ascending id. Set by the sim before each step; not state of its own.
    unordered: Vec<EntityId>,
    /// Craft that fire one weapon alone this tick, with that weapon (a missile controller whose
    /// detonator is a regular weapon, `orders::missile_detonator`). Ascending id. Set by the sim
    /// before each step; not state of its own.
    sole: Vec<(EntityId, ContentKey)>,
    /// Current direct point orders, supplied by the scripted order step.
    attack_points: Vec<(EntityId, Vec3)>,
    /// Units inside a hiding nebula this tick (`hideContents`), ascending: only
    /// a unit that is itself in one may fire at them. Set by the sim before each
    /// step; not state of its own.
    hidden: Vec<EntityId>,
    /// Units whose attack ended this step because the target is gone; the
    /// sim takes them right after the step (not state of its own).
    ended: Vec<EntityId>,
    /// SIM-74 `crew_weapon_delay`: the reload multiplier of each unit at yellow or red
    /// crew status, ascending id; absent means 1. Set by the sim before each step from
    /// the unit's race and crew; not state of its own.
    crew_delay: Vec<(EntityId, Fixed)>,
    /// Guards' fire targets this tick (`Sim::guard_fire_targets`; Armada I and the Armada II
    /// family): fired at whatever the alert level and without an attack order, so without the
    /// approach. Ascending guard id. Set by
    /// the sim before each step from the guard orders, alerts and hits; not state of its own.
    guard_fire: Vec<(EntityId, EntityId)>,
    /// The regular weapons' target of each craft holding a commanded special
    /// (`Sim::special_fire_targets`): fired at as an attack order's target is. Ascending
    /// craft id. Set by the sim before each step; not state of its own.
    special_fire: Vec<(EntityId, EntityId)>,
    /// The crafts whose attack order's target fails the commanded-target test because their last
    /// commanded special was `beneficial`, with the enemy that takes its place as their current
    /// target, `None` for no target at all (`Sim::beneficial_picks`): fired at and approached
    /// as the order's target is. Ascending craft id. Set by the sim before each tick's
    /// approach; not state of its own.
    beneficial_picks: Vec<(EntityId, Option<EntityId>)>,
    /// The invalid-target marks of this update (`super::invalid_target`): team bits per unit,
    /// ascending id. Set by the sim before each step; not state of its own.
    invalid: Vec<(EntityId, u32)>,
    /// Transient: the shots of this step whose ordnance has an effect of its own ([`crate::specials::Landed`]); the
    /// sim carries them out right after the step.
    pub(super) landings: Vec<crate::specials::Landed>,
    /// Transient: the mounts made since [`Weapons::take_first_waits`] that are not ready at once, as (unit,
    /// hardpoint, ready tick). A script pause keeps them until it ends (`snapshot::NextTickRec`).
    pub(crate) first_waits: Vec<(EntityId, usize, u64)>,
}

impl Weapons {
    pub(crate) fn forget_unit(&mut self, id: EntityId) {
        self.ammunition.forget(id);
        self.turret_angles.retain(|&(unit, _), _| unit != id);
        self.cannon_cycles.retain(|&(shooter, _), _| shooter != id);
        self.shift_nodes.retain(|&(shooter, _), _| shooter != id);
        self.banks.retain(|&(shooter, _), _| shooter != id);
        self.cannon_history.retain(|&(shooter, _), targets| {
            targets.retain(|&target| target != id);
            shooter != id && !targets.is_empty()
        });
    }

    /// The flown shots as the view shows them, by shot id (derived, not state).
    /// The number of the next shot in flight.
    pub(crate) fn number_shot(&mut self) -> u32 {
        self.next_shot += 1;
        self.next_shot
    }

    /// The last number given to a shot, and whether a torpedo in flight has `id`.
    pub(crate) fn last_shot(&self) -> u32 {
        self.next_shot
    }

    pub(crate) fn has_shot(&self, id: u32) -> bool {
        self.shots.binary_search_by_key(&id, |shot| shot.id).is_ok()
    }

    pub(crate) fn shot_rows(&self) -> Vec<crate::view::ShotRow> {
        self.shots
            .iter()
            .filter_map(|s| s.flight.map(|f| crate::view::ShotRow {
                id: s.id, shooter: s.shooter, weapon: s.weapon, target: s.target, pos: s.pos,
                heading: f.heading, heading_y: f.heading_y,
            }))
            .collect()
    }

    /// Order `unit` to attack `target` until it is gone.
    pub fn set_attack(&mut self, unit: EntityId, target: EntityId) {
        self.attack.insert(unit, target);
    }

    /// The shots and beams on their way to `old` go on to `new`. A shot that rolled its hit location picks its node
    /// again, on the new unit's own list: the one nearest where the shot is.
    pub(crate) fn retarget_replacement_shots(&mut self, db: &ContentDb, units: &Entities, old: EntityId, new: EntityId) {
        let unit = units.get(new);
        let class = unit.and_then(|unit| db.unit(unit.def));
        for shot in &mut self.shots {
            if shot.target == old {
                shot.target = new;
                shot.aim_node = shot.location.zip(unit.zip(class))
                    .and_then(|(location, (unit, class))| super::casualty::aim_node(class, location, unit, shot.pos));
            }
        }
        self.beams.retain(|b| b.target != old || b.a1_aim.is_none());
        for beam in &mut self.beams {
            if beam.target == old {
                beam.target = new;
            }
        }
    }

    pub(crate) fn promote_attacker(&mut self, db: &ContentDb, units: &Entities, old: EntityId, new: EntityId, keep_attack: bool) {
        let attack = self.attack.remove(old);
        for (_, target) in self.attack.iter_mut() {
            if *target == old { *target = new; }
        }
        if keep_attack && let Some(target) = attack.filter(|&target| target != old) {
            self.attack.insert(new, target);
        }
        self.retarget_replacement_shots(db, units, old, new);
        for shot in &mut self.shots {
            if shot.shooter == old { shot.shooter = new; }
        }
        self.beams.retain(|b| b.shooter != old || b.a1_aim.is_none());
        for beam in &mut self.beams {
            if beam.shooter == old { beam.shooter = new; }
        }
    }

    pub fn attack_of(&self, unit: EntityId) -> Option<EntityId> {
        self.attack.get(unit).copied()
    }

    /// The units ordered to attack `target`, ascending.
    pub(crate) fn attackers_of(&self, target: EntityId) -> Vec<EntityId> {
        self.attack.iter().filter(|&(_, &t)| t == target).map(|(id, _)| id).collect()
    }

    /// Every field is named here, without `..`: a new one does not compile until it is saved in a
    /// record or listed with the reason it is not.
    fn _every_field_is_saved_or_not(&self) {
        let Weapons {
            // `to_rec`.
            attack: _,
            mounts: _,
            shots: _,
            next_shot: _,
            pd: _,
            // Records of their own.
            ammunition: _,
            turret_angles: _,
            cannon_cycles: _,
            cannon_history: _,
            shift_nodes: _,
            banks: _,
            beams: _,
            legacy_damage_through: _,
            // Set anew by every tick before it reads them.
            pulse_shots: _,
            held: _,
            quiet: _,
            unordered: _,
            sole: _,
            attack_points: _,
            hidden: _,
            crew_delay: _,
            invalid: _,
            // `last_targets`.
            beneficial_picks: _,
            guard_fire: _,
            special_fire: _,
            // Empty between ticks.
            ended: _,
            landings: _,
            first_waits: _, // `snapshot::NextTickRec`
        } = self;
    }

    /// The crafts that hold fire on the next step (ascending, deduplicated).
    pub(crate) fn set_guard_fire(&mut self, rows: Vec<(EntityId, EntityId)>) {
        self.guard_fire = rows;
    }

    /// The regular weapons' targets of crafts holding a commanded special, for the next step.
    pub(crate) fn set_special_fire(&mut self, mut rows: Vec<(EntityId, EntityId)>) {
        rows.sort();
        rows.dedup_by_key(|r| r.0);
        self.special_fire = rows;
    }

    /// The enemies that take the place of attack orders' targets this tick (ascending craft id).
    pub(crate) fn set_beneficial_picks(&mut self, rows: Vec<(EntityId, Option<EntityId>)>) {
        self.beneficial_picks = rows;
    }

    /// The current target of `id` as far as its orders say: its attack order's (or what replaces
    /// it after a beneficial special), else its held commanded special's, else its guard
    /// target. STA64 keeps no per-craft current target of the engine's kind; this stands in
    /// for it where a rule asks whom a unit targets.
    pub(crate) fn current_target(&self, id: EntityId) -> Option<EntityId> {
        if let Some(&t) = self.attack.get(id) {
            return self.beneficial_pick(id).unwrap_or(Some(t));
        }
        self.special_fire.binary_search_by_key(&id, |r| r.0).ok().map(|i| self.special_fire[i].1)
            .or_else(|| self.guard_target(id))
    }

    /// What takes the place of `id`'s attack order's target this tick, if anything: an enemy,
    /// or `Some(None)` for no target at all.
    pub(crate) fn beneficial_pick(&self, id: EntityId) -> Option<Option<EntityId>> {
        self.beneficial_picks.binary_search_by_key(&id, |r| r.0).ok().map(|i| self.beneficial_picks[i].1)
    }

    /// The invalid-target marks for the next step (ascending unit id).
    pub(crate) fn set_invalid_marks(&mut self, rows: Vec<(EntityId, u32)>) {
        self.invalid = rows;
    }

    /// Is `target` marked invalid for `team` (`super::invalid_target`)? The engine's regular fire
    /// refuses such a target, also an explicit attack target.
    pub(super) fn invalid_for(&self, target: EntityId, team: PlayerId) -> bool {
        team.0 < 32 && self.invalid_teams(target) & (1 << team.0) != 0
    }

    /// The team bits of `target`'s invalid-target mark, zero when it has none.
    pub(super) fn invalid_teams(&self, target: EntityId) -> u32 {
        self.invalid.binary_search_by_key(&target, |r| r.0).map_or(0, |i| self.invalid[i].1)
    }

    /// Whether `id` was held from firing this tick.
    #[cfg(test)]
    pub(crate) fn holds_fire(&self, id: EntityId) -> bool {
        self.held.binary_search(&id).is_ok()
    }

    pub(crate) fn hold_fire(&mut self, mut ids: Vec<EntityId>) {
        ids.sort();
        ids.dedup();
        self.held = ids;
    }

    /// The idle units that fire nothing on their own initiative this tick (see the field).
    pub(crate) fn quiet_idle_fire(&mut self, mut ids: Vec<EntityId>) {
        ids.sort_unstable();
        ids.dedup();
        self.quiet = ids;
    }

    /// The craft that attack without a target this tick, ascending (see the field).
    pub(crate) fn set_unordered(&mut self, ids: Vec<EntityId>) {
        self.unordered = ids;
    }

    pub(crate) fn fire_only(&mut self, rows: Vec<(EntityId, ContentKey)>) {
        self.sole = rows;
    }

    pub(crate) fn set_attack_points(&mut self, points: Vec<(EntityId, Vec3)>) {
        self.attack_points = points;
    }

    /// The units inside a hiding nebula this step (ascending), set before the first target pick.
    pub(crate) fn set_hidden(&mut self, ids: Vec<EntityId>) {
        self.hidden = ids;
    }

    /// The units inside a hiding nebula this step (ascending).
    pub(crate) fn hidden(&self) -> &[EntityId] {
        &self.hidden
    }

    /// Whether a hiding nebula keeps `shooter` from firing at `target`: the
    /// target is inside one and the shooter is not (see `nebula`).
    pub(crate) fn screened(&self, shooter: EntityId, target: EntityId) -> bool {
        self.hidden.binary_search(&target).is_ok() && self.hidden.binary_search(&shooter).is_err()
    }

    /// The units whose attack ended in the last step (their target is gone).
    pub(crate) fn take_ended(&mut self) -> Vec<EntityId> {
        std::mem::take(&mut self.ended)
    }

    /// The shots of the last step whose ordnance has an effect of its own, in the order they were fired.
    pub(crate) fn take_landings(&mut self) -> Vec<crate::specials::Landed> {
        std::mem::take(&mut self.landings)
    }

    /// Every attack order, `(unit, target)` ascending by unit.
    pub(crate) fn attacks(&self) -> Vec<(EntityId, EntityId)> {
        self.attack.iter().map(|(id, t)| (id, *t)).collect()
    }

    /// Is the PD weapon at hardpoint `i` of `unit` switched on (energy model)?
    pub fn pd_on(&self, unit: EntityId, i: usize) -> bool {
        self.pd.is_on(unit, i)
    }

    /// Projectiles in flight.
    pub fn shots_in_flight(&self) -> usize {
        self.shots.len()
    }

    /// Whether a projectile in flight is aimed at `target`.
    #[cfg(test)]
    pub(crate) fn flies_at(&self, target: EntityId) -> bool {
        self.shots.iter().any(|shot| shot.target == target)
    }

    /// An `Order::Special` (SIM-34, SIM-35): `slot` counts the unit's
    /// specials in hardpoint order. A point-defence slot is toggled here; any
    /// other goes to `specials`. Neither waits for the weapon's shot timer: a
    /// plain cloak can be pressed at any time (measured in Roots; read from
    /// the executables, static), and the Fleet Operations one keeps its wait
    /// after a decloak itself ([`Specials`]). True when one unit took it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn order_special(
        &mut self,
        tick: u64,
        db: &ContentDb,
        units: &Entities,
        specials: &mut Specials,
        rng: &mut Rng,
        events: &mut Vec<SimEvent>,
        player: PlayerId,
        ids: &[EntityId],
        slot: u8,
    ) -> bool {
        let mut any = false;
        for &id in ids {
            let Some(u) = units.get(id).filter(|u| (!player.is_player() || u.owner == player) && u.hull[0] > Fixed::ZERO && !u.is_unfinished()) else {
                continue;
            };
            let Some(def) = db.unit(u.def) else { continue };
            let Some((i, kind, w)) = specials::specials_indexed(db, def).nth(slot as usize) else { continue };
            if kind == specials::SpecialKind::Replace { continue; }
            self.init_mounts(tick, db, id, def, rng);
            any |= match kind {
                specials::SpecialKind::PointDefence => {
                    specials.ensure_pool(id, def);
                    // Where it asks the gate, only a `cloakEnable` one goes on from a full cloak, unless a
                    // cloak enhancer covers the craft.
                    let barred = specials::cloak_rules::UnderCloak::of(db.profile()).point_defence_asks_the_gate && !self.pd.is_on(id, i)
                        && !specials::cloak_lets_special(u.flags, w, || specials.cloak_gate_open_to_orders(db, u));
                    let took = !barred && self.pd.toggle(db, specials, id, def, i);
                    if took {
                        events.push(SimEvent::PointDefenceChanged { id, on: self.pd.is_on(id, i) });
                    }
                    took
                }
                _ => specials.order_special(db, units, player, &[id], slot),
            };
        }
        any
    }

    /// Is the point-defence weapon at hardpoint `i` of `id` switched on (SIM-29)?
    pub(crate) fn pd_is_on(&self, id: EntityId, i: usize) -> bool {
        self.pd.is_on(id, i)
    }

    /// [`Pd::switch_off_toggled`], with the change said.
    pub(crate) fn switch_off_point_defence(&mut self, db: &ContentDb, id: EntityId, def: &sta_content::UnitDef, events: &mut Vec<SimEvent>) {
        if self.pd.switch_off_toggled(db, id, def) {
            events.push(SimEvent::PointDefenceChanged { id, on: false });
        }
    }

    /// [`Pd::switch_off_override`], with the change said.
    pub(crate) fn switch_off_override_point_defence(&mut self, db: &ContentDb, id: EntityId, def: &sta_content::UnitDef, events: &mut Vec<SimEvent>) {
        if self.pd.switch_off_override(db, id, def) {
            events.push(SimEvent::PointDefenceChanged { id, on: false });
        }
    }

    pub(crate) fn active_point_defence(&self, db: &ContentDb, units: &Entities) -> Vec<(EntityId, u8)> {
        let mut active = Vec::new();
        for id in self.pd.active_entities() {
            let Some(def) = units.get(id).and_then(|unit| db.unit(unit.def)) else { continue };
            for (slot, (mount, kind, _)) in (0..=u8::MAX).zip(specials::specials_indexed(db, def)) {
                if kind == specials::SpecialKind::PointDefence && self.pd.is_on(id, mount) {
                    active.push((id, slot));
                }
            }
        }
        active
    }

    /// Drop the attack orders of the listed units that `player` may order.
    pub(crate) fn stop_attack(&mut self, units: &Entities, player: PlayerId, ids: &[EntityId]) {
        for &id in ids {
            if units
                .get(id)
                .is_some_and(|u| !player.is_player() || u.owner == player)
            {
                self.attack.remove(id);
            }
        }
    }

    /// Apply an `Attack` order: every listed unit of `player` (any, for
    /// scripts and the bench) that [`can_attack`] is set on `target`; the
    /// others keep what they were doing. False when
    /// the target is not a valid one ([`attackable`]) or no unit took the order.
    pub(crate) fn order_attack(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        player: PlayerId,
        ids: &[EntityId],
        target: EntityId,
    ) -> bool {
        if !units.get(target).is_some_and(attackable) {
            return false;
        }
        let mut any = false;
        for &id in ids {
            if takes_attack(db, units, player, id, target) {
                self.set_attack(id, target);
                any = true;
            }
        }
        any
    }
}

#[cfg(test)]
#[path = "hit_location_rec_tests.rs"]
mod hit_location_rec_tests;

#[cfg(test)]
#[path = "hit_aim_tests.rs"]
mod hit_aim_tests;

#[cfg(test)]
#[path = "fire_node_tests.rs"]
mod fire_node_tests;
