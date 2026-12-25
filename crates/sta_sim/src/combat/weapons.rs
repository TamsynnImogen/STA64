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
use sta_content::{ContentDb, FireArc, WeaponDef, WeaponKind};
use sta_content::target_hardpoints::AimLocation;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use super::{damage::Subsystems, pd::{Pd, PdRec}};
use crate::Rng;
use crate::alert::Opportunity;
use crate::specials::{self, Specials};
use crate::event::{SimEvent, Target};
use crate::ship_upgrades::{Effect, ShipUpgrades};
use crate::relations::Side;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind, Fnv, Table};

/// Ordnance classes whose damage a weapon-enhancer aura multiplies: every other class keeps
/// its damage, while the range factor applies to every weapon. Read from the executable, static.
const AURA_DAMAGE_CLASSES: &[&str] = &["phaser", "photontorpedo", "shieldremovingtorpedo"];

/// The XZ-plane direction from `from` to `to`, normalised, and the distance.
pub(crate) fn flat(from: Vec3, to: Vec3) -> ((Fixed, Fixed), Fixed) {
    let (dx, dz) = (to.x - from.x, to.z - from.z);
    let d = (dx * dx + dz * dz).sqrt();
    if d == Fixed::ZERO {
        ((Fixed::ZERO, Fixed::ZERO), d)
    } else {
        ((dx / d, dz / d), d)
    }
}

/// What a weapon's reach against unit `t` adds to its range, for shooter `u`: under
/// `fire_reach_radii` both bounding radii, otherwise nothing.
pub(crate) fn reach_radii(db: &ContentDb, u: ContentKey, t: ContentKey) -> Fixed {
    if !db.features().fire_reach_radii {
        return Fixed::ZERO;
    }
    let radius = |key| db.unit(key).map_or(Fixed::ZERO, |d| d.radius.max(Fixed::ZERO));
    radius(u) + radius(t)
}

/// Whether unit `t` is within `range` of shooter `u`. Under `fire_reach_radii` (the Armada II
/// family, #883): the 3D centre distance against range plus both bounding radii (measured on
/// stock Armada II with parked shooters at stepped distances against a small and a large
/// target and with a small and a large shooter; the test itself read from the executables,
/// static). Otherwise `flat` decides, centre to centre on the map plane.
pub(crate) fn in_fire_reach(db: &ContentDb, u: &Entity, t: &Entity, range: Fixed) -> bool {
    if db.features().fire_reach_radii {
        within_3d(u.pos, t.pos, range + reach_radii(db, u.def, t.def))
    } else {
        flat(u.pos, t.pos).1 <= range
    }
}

/// Whether `b` lies within `reach` of `a` in 3D, squared in a wide integer so far points cannot wrap.
pub(crate) fn within_3d(a: Vec3, b: Vec3, reach: Fixed) -> bool {
    if reach < Fixed::ZERO {
        return false;
    }
    let d = |p: Fixed, q: Fixed| i128::from(p.to_bits()) - i128::from(q.to_bits());
    let (dx, dy, dz) = (d(a.x, b.x), d(a.y, b.y), d(a.z, b.z));
    let r = i128::from(reach.to_bits());
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)).saturating_add(dz.saturating_mul(dz)) <= r * r
}

/// Is `to` inside a hardpoint's arc, for a unit at `from` facing `heading`
/// (a unit vector `(x, z)`)? The arc is in the unit's frame, +z ahead, +x to
/// starboard; `None` is all round. A target at the same spot is inside.
pub fn in_arc(heading: (Fixed, Fixed), arc: Option<FireArc>, from: Vec3, to: Vec3) -> bool {
    let Some(arc) = arc else { return true };
    let (dir, d) = flat(from, to);
    if d == Fixed::ZERO {
        return true;
    }
    // The arc's direction in world space: x along starboard, z along heading.
    let right = (heading.1, -heading.0);
    let ax = arc.dir.0 * right.0 + arc.dir.1 * heading.0;
    let az = arc.dir.0 * right.1 + arc.dir.1 * heading.1;
    ax * dir.0 + az * dir.1 >= arc.min_dot
}

/// The Armada II engines' arc test (stock, Fleet Operations, Roots): `to` is inside when the
/// angle between the arc's axis and the 3-D line from the shooter's centre `from` to `to` is
/// strictly below the half-width, that is when its cosine is strictly above `arc.min_dot`.
/// `facing` is the shooter's facing `(x, z)`, a level axis. A target at the shooter's centre
/// counts as dead astern (the engines' angle is pi there), so only an arc wider than pi takes
/// it. Evidence: read from the executable, static (the arc is tested from the shooter's
/// centre, not from the firing node).
///
/// Exact integer maths on the raw bits: the dot product and the scaled threshold are compared
/// in 128 bits, the length is an integer square root, so every platform agrees.
pub fn in_cone(facing: (Fixed, Fixed), arc: FireArc, from: Vec3, to: Vec3) -> bool {
    cone(facing, (Fixed::ONE, Fixed::ZERO), arc, from, to, false)
}

/// [`in_cone`] about the facing of a hull pitched by `pitch` radians (nose up positive): the
/// axis is `(facing.x cos pitch, sin pitch, facing.z cos pitch)`. The engines' smooth control
/// answers the model's forward axis, pitch included, as its facing (read from the executable,
/// static).
pub fn in_hull_cone(facing: (Fixed, Fixed), pitch: Fixed, arc: FireArc, from: Vec3, to: Vec3) -> bool {
    cone(facing, crate::kinematics::attitude::cos_sin(pitch), arc, from, to, false)
}

/// [`in_cone`] with the axis pitched toward the target's height, so only the bearing on the
/// map plane counts; a target straight above or below is on the axis. INTERIM, for a unit that
/// moves but has no pitch servo (a Borg control, or a physics file without `pitchOmega`, which no
/// shipped file leaves out): the engines' facing includes the hull's pitch (read from the
/// executable, static), and such a unit in STA64 has none, so a strict level cone would never
/// reach a target well above or below the bow at close range.
pub fn in_pitched_cone(facing: (Fixed, Fixed), arc: FireArc, from: Vec3, to: Vec3) -> bool {
    cone(facing, (Fixed::ONE, Fixed::ZERO), arc, from, to, true)
}

/// `pitch`: the cosine and sine of the hull's pitch. `pitched`: the interim bearing-only test.
fn cone(facing: (Fixed, Fixed), pitch: (Fixed, Fixed), arc: FireArc, from: Vec3, to: Vec3, pitched: bool) -> bool {
    let right = (facing.1, -facing.0);
    let (level, climb) = pitch;
    // The arc's direction in the hull's frame: x along the level starboard axis, z along the
    // pitched bow.
    let ax = arc.dir.0 * right.0 + arc.dir.1 * facing.0 * level;
    let ay = arc.dir.1 * climb;
    let az = arc.dir.0 * right.1 + arc.dir.1 * facing.1 * level;
    let d = |p: Fixed, q: Fixed| i128::from(q.to_bits()) - i128::from(p.to_bits());
    let (dx, dy, dz) = (d(from.x, to.x), d(from.y, to.y), d(from.z, to.z));
    let dy = if pitched {
        if dx == 0 && dz == 0 && dy != 0 {
            // On the pitched axis: an angle of zero.
            return Fixed::ONE > arc.min_dot;
        }
        0
    } else {
        dy
    };
    let length2 = dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)).saturating_add(dz.saturating_mul(dz));
    // Q64.64 under the root, so the root is in the bits' own Q32.32 scale.
    let length = i128::try_from((length2.max(0) as u128).isqrt()).unwrap_or(i128::MAX);
    if length == 0 {
        return arc.min_dot < -Fixed::ONE;
    }
    let dot = i128::from(ax.to_bits()) * dx + i128::from(ay.to_bits()) * dy + i128::from(az.to_bits()) * dz;
    dot > i128::from(arc.min_dot.to_bits()) * length
}

#[derive(Clone, Copy, Default)]
pub(super) struct ArcGate {
    legacy: Option<FireArc>,
    custom: Option<sta_content::fire_arcs::CustomArc>,
    /// Traverse limits in radians in the same hull-local frame as the arc.
    traverse: Option<[[Fixed; 2]; 2]>,
    /// The Armada II family: the hardpoint arc takes the engines' test ([`in_cone`]).
    cone: bool,
    /// Roots: the arc is about the rear axis ([`sta_content::WeaponDef::rear_arc`]).
    rear: bool,
    /// The Armada II family, a unit the engines give no movement control: its arc is about the
    /// world's +z axis, whatever its heading, in full 3-D (that control answers the fixed axis
    /// as its facing; read from the executable, static). Units with a control take their
    /// hull's pitched facing where they have a pitch servo ([`in_hull_cone`]), else the
    /// pitched cone ([`in_pitched_cone`], INTERIM).
    world_axis: bool,
}

impl ArcGate {
    pub(super) fn for_mount(db: &ContentDb, weapon: &sta_content::WeaponDef, legacy: Option<FireArc>) -> Self {
        Self {
            legacy,
            custom: weapon.custom_arc.filter(|_| db.rules().custom_fire_arcs()),
            traverse: None,
            cone: db.profile().is_armada2(),
            rear: weapon.rear_arc,
            world_axis: false,
        }
    }

    /// The gate of a mount on a unit of definition `unit`: [`for_mount`](Self::for_mount) with
    /// the Armada II family's facing rule for units with no movement control.
    pub(super) fn for_unit_mount(db: &ContentDb, unit: &sta_content::UnitDef, weapon: &sta_content::WeaponDef, legacy: Option<FireArc>) -> Self {
        let mut gate = Self::for_mount(db, weapon, legacy);
        gate.world_axis = gate.cone && !unit.movement_control;
        gate
    }

    /// This gate with a turret's traverse limits, in degrees.
    pub(super) fn with_traverse(mut self, yaw: [Fixed; 2], pitch: [Fixed; 2]) -> Self {
        self.traverse = Some([yaw.map(radians), pitch.map(radians)]);
        self
    }

    pub(super) fn allows(self, owner: &Entity, target: Vec3) -> bool {
        self.arc_allows(owner, target) && self.traverse_allows(owner, target)
    }

    /// [`allows`](Self::allows) for fire at a point: the Armada II engines test no hardpoint
    /// arc there (read from the executable, static); a turret's traverse still holds, and
    /// Armada I and Native keep their arcs.
    pub(super) fn allows_point(self, owner: &Entity, at: Vec3) -> bool {
        (self.cone && self.custom.is_none() || self.arc_allows(owner, at)) && self.traverse_allows(owner, at)
    }

    fn arc_allows(self, owner: &Entity, target: Vec3) -> bool {
        if let Some(arc) = self.custom {
            return arc.allows(owner.heading, owner.pos, target);
        }
        match self.legacy {
            Some(arc) if self.cone => {
                let facing = if self.world_axis { (Fixed::ZERO, Fixed::ONE) } else { owner.heading };
                // Roots' rear flag negates the whole facing vector, its pitch included.
                let facing = if self.rear { (-facing.0, -facing.1) } else { facing };
                if self.world_axis {
                    in_cone(facing, arc, owner.pos, target)
                } else if crate::kinematics::attitude::pitches(owner) {
                    let pitch = owner.attitude.map_or(Fixed::ZERO, |a| a.pitch);
                    in_hull_cone(facing, if self.rear { -pitch } else { pitch }, arc, owner.pos, target)
                } else {
                    in_pitched_cone(facing, arc, owner.pos, target)
                }
            }
            arc => in_arc(owner.heading, arc, owner.pos, target),
        }
    }

    fn traverse_allows(self, owner: &Entity, target: Vec3) -> bool {
        self.traverse.is_none_or(|[yaw, pitch]| {
            let [azimuth, angle] = turret_bearing(owner, target, Fixed::ZERO);
            azimuth >= yaw[0] && azimuth <= yaw[1] && angle >= pitch[0] && angle <= pitch[1]
        })
    }
}

/// Which side of a target (heading `heading`, at `at`) `from` is on:
/// 0 fore, 1 aft, 2 port, 3 starboard (the `Hit.facing` of S4).
pub fn facing(heading: (Fixed, Fixed), at: Vec3, from: Vec3) -> u8 {
    impact_sector(heading, at, from, None)
}

/// Select against the original capacities, never against current charge.
/// An empty sector must still pass the hit through to the hull.
pub(crate) fn shield_facing(target: &Entity, from: Vec3) -> u8 {
    impact_sector(target.heading, target.pos, from, target.shields.facing_template.as_ref())
}

/// A homing shot can approach from a different sector than its attacker.
/// Authored shields use the attacking unit when it still exists. Preserve
/// the projectile's last position as the fallback after the attacker dies.
fn projectile_facing(units: &Entities, target: &Entity, shot: &Shot) -> u8 {
    let from = if target.shields.facing_template.is_some() {
        units.get(shot.shooter).map_or(shot.pos, |attacker| attacker.pos)
    } else {
        shot.pos
    };
    shield_facing(target, from)
}

fn impact_sector(heading: (Fixed, Fixed), at: Vec3, from: Vec3, template: Option<&[Fixed; 4]>) -> u8 {
    let (dir, _) = flat(at, from);
    let fwd = dir.0 * heading.0 + dir.1 * heading.1;
    let side = dir.0 * heading.1 - dir.1 * heading.0;
    if let Some(caps) = template {
        match caps.map(|cap| cap > Fixed::ZERO) {
            [true, true, false, false] => return u8::from(fwd < Fixed::ZERO),
            [false, false, true, true] => return if side > Fixed::ZERO { 3 } else { 2 },
            [front, rear, true, true] if front != rear => {
                // The axial sector extends sixty degrees either side of its
                // centre. Compare squared projections without trigonometry.
                let axial = u128::from(fwd.to_bits().unsigned_abs());
                let lateral = u128::from(side.to_bits().unsigned_abs());
                let in_half = if front { fwd >= Fixed::ZERO } else { fwd <= Fixed::ZERO };
                if in_half && lateral * lateral <= 3 * axial * axial {
                    return u8::from(rear);
                }
                return if side > Fixed::ZERO { 3 } else { 2 };
            }
            _ => {}
        }
    }
    if fwd.abs() >= side.abs() {
        if fwd >= Fixed::ZERO { 0 } else { 1 }
    } else if side >= Fixed::ZERO {
        3
    } else {
        2
    }
}

#[test]
fn rotated_sector_edges_follow_local_axes_and_deterministic_ties() {
    let face = |caps: [i32; 4], x, z| {
        impact_sector((Fixed::ONE, Fixed::ZERO), Vec3::ZERO, Vec3::from_f32([x, 0., z]), Some(&caps.map(Fixed::from_int)))
    };
    let tri = [1, 0, 1, 1];
    assert_eq!(face(tri, 100., -173.), 0);
    assert_eq!(face(tri, 100., -174.), 3);
    assert_eq!(face(tri, 100., 174.), 2);
    assert_eq!(face(tri, -100., 0.), 2);
    assert_eq!(face([0, 1, 1, 1], -100., 173.), 1);
    assert_eq!(face([1, 1, 0, 0], 0., 100.), 0);
    assert_eq!(face([0, 0, 1, 1], 100., 0.), 2);
}

/// Whether this weapon attacks units in regular combat. Point defence, special
/// abilities, mining and tractor beams, and colonizer pods use their own paths.
/// Measured on stock A2 and Roots + STA2 Classic: a freighter and a
/// construction ship do not take part in an attack order.
pub fn attacks_units(w: &sta_content::WeaponDef) -> bool {
    let tool = matches!(w.class.0.as_str(), "minebm" | "tractor_bm");
    w.kind != WeaponKind::PointDefence
        && w.probe.is_none()
        && w.resupply_filter.is_none()
        && w.base.special != Some(true)
        && !crate::specials::is_special(w)
        && !tool
        && w.colonize.is_none()
        && w.colonize_beam.is_none()
}

pub(crate) fn regular_artillery(weapon: &sta_content::WeaponDef) -> bool {
    weapon.ground_ordnance.is_some() && !weapon.fleet_policy.terrain_only && attacks_units(weapon)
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
    db.profile() == sta_content::Profile::Native && !crate::movement::approach::class_may_attack(def)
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

/// The probe launcher's reach test ([`Weapons::fire_probes`]): the centre distance `d` less both radii
/// against the range squared, as the engine compares them (read from the executable, static). Worked in
/// 128-bit integers, so no distance or range overflows.
fn probe_reach(d: (Fixed, Fixed, Fixed), radii: Fixed, range: Fixed) -> bool {
    // In 1/65536 of a unit: a square is in 2^-32 units.
    let b = |v: Fixed| i128::from(v.to_bits() >> 16);
    let distance_sq = b(d.0).pow(2) + b(d.1).pow(2) + b(d.2).pow(2);
    // `range^2 + radii`, in 2^-16 units: the distance may not pass it.
    let bound = b(range).pow(2) / 65_536 + b(radii);
    // A bound past 2^44 units is beyond any distance on a map, and its square would not fit.
    bound >= 0 && (bound >= 1 << 60 || distance_sq <= bound * bound)
}

/// A draw from the sim's RNG in [0, 1).
pub(super) fn draw(rng: &mut Rng) -> Fixed {
    Fixed::from_bits((rng.next_u64() >> 32) as i64)
}

/// Whole ticks of `refire` ticks scaled by `factor`.
fn scaled(refire: u64, factor: Fixed) -> u64 {
    let t = Fixed::from_int(refire.min(i32::MAX as u64) as i32) * factor;
    (t.to_bits() >> 32).max(0) as u64
}

/// Ticks of initial reload (SIM-35). `initialShotDelayModifier` m: absent
/// reads as -1 (the engine's default; stock has no such key), 0 -> none,
/// m > 0 -> `shotDelay` x m, m < 0 -> U[0, -m) x `shotDelay`. Evidence: a
/// special launcher measured on stock and Roots; for regular weapons the
/// rule is read from the engine's code only (not measured).
fn initial_reload(w: &sta_content::WeaponDef, rng: &mut Rng) -> u64 {
    if w.refire == 0 {
        return 0;
    }
    let m = w.initial_shot_delay_modifier.unwrap_or(-Fixed::ONE);
    if m == Fixed::ZERO {
        0
    } else if m > Fixed::ZERO {
        scaled(w.refire, m)
    } else {
        scaled(w.refire, draw(rng) * -m)
    }
}

/// Ticks until the weapon may shoot again: `shotDelay` and, under
/// `weapon_shot_timing`, 0 to 5 % jitter from the sim's RNG unless the
/// weapon sets `ignoreShotDelayEffects`. Apply the supplied multipliers before
/// rounding to whole ticks.
pub(crate) fn shot_reload(timing: bool, w: &sta_content::WeaponDef, factor: Fixed, rng: &mut Rng) -> u64 {
    reload_delay(w.refire, timing && !w.ignore_shot_delay_effects, factor, rng)
}

pub(crate) fn reload_delay(delay: u64, jitter: bool, factor: Fixed, rng: &mut Rng) -> u64 {
    if jitter && delay > 0 {
        let jitter = draw(rng) * Fixed::from_int(5) / Fixed::from_int(100);
        scaled(delay, factor * (Fixed::ONE + jitter)).max(1)
    } else if factor != Fixed::ONE {
        scaled(delay, factor).max(1)
    } else {
        delay.max(1)
    }
}

pub(crate) fn ordnance_damage_multiplier(units: &Entities, upgrades: &ShipUpgrades, shooter: EntityId) -> Fixed {
    units.get(shooter).filter(|u| u.hull[0] > Fixed::ZERO && !u.flags.contains(UnitFlags::DYING))
        .map_or(Fixed::ONE, |u| upgrades.multiplier(u.owner, Effect::WeaponDamage))
}

/// Marks the flight of a shot in the weapons digest.
const FLIGHT_TAG: u64 = 0x666c_6967_6874_5f31;

/// Marks the beams block of the weapons digest (hashed only when a beam is in flight).
const BEAMS_TAG: u64 = 0x6265_616d_735f_3031;

/// A beam in flight is lost when its target is farther from its shooter than this many
/// times the weapon's range (`beam_damage_at_end`; a constant of the rule, not a data key).
/// Measured, repeated, with controls, on stock Armada II; also read from the executable,
/// static.
/// Public so the client's drawing breaks a beam at the same distance (one source).
pub const BEAM_BREAK_RANGE_FACTOR: i32 = 2;

/// The ordnance class of the regular beam, the one class the measurement of
/// `beam_damage_at_end` covers (a data key value, as in `sta_content::weapon::BEAM_CLASSES`).
pub(crate) const REGULAR_BEAM_CLASS: &str = "phaser";

/// The Fleet Operations hooks' own beam class, which keeps the engine's beam update (read from the hooks, static).
const HOOK_BEAM_CLASS: &str = "unibeam";

/// Regular phasers with a lifetime land at expiry in Armada I and under
/// `beam_damage_at_end`, and so do the hooks' own beams in their profiles. Beams with no lifetime and other beam classes hit on firing.
pub fn lands_at_end(profile: sta_content::Profile, features: &sta_content::Features, w: &sta_content::WeaponDef) -> bool {
    (profile == sta_content::Profile::Sta1Classic || features.beam_damage_at_end)
        && w.kind == WeaponKind::Beam && w.duration > 0
        && (w.class.0 == REGULAR_BEAM_CLASS || profile.has_fo_hook() && w.class.0 == HOOK_BEAM_CLASS)
}

/// Whether a beam in flight still holds on this tick, and between what: its shooter and its
/// target as they are now. `None`: the beam is lost and never applies its damage.
///
/// - The shooter or the target is gone, or the shooter has started to die (`dying_phase`,
///   #1100; a shooter that dies during the life: measured, repeated). A dying target still
///   takes the hit (measured, repeated).
/// - The target is farther than [`BEAM_BREAK_RANGE_FACTOR`] times the weapon's range.
///   Both stock games check distance in three dimensions (read from the executables, static).
///   Armada I uses the current muzzle and selected target nodes if available.
/// - The target is phased (`Specials::phased`, the state in which `damage` applies no
///   hit): a target that phases during the beam's life and comes back before its end
///   takes nothing. The same for a unit ordnance passes through (`Specials::passes_ordnance`).
///
/// Deliberately not tested, the beam still lands (measured, once each): the shooter's
/// weapons switched off since, a move order to it, the start of its cloak; the target
/// cloaking (a phase cloak is the case above) or changing side. INTERIM, not staged: a
/// new attack target for the shooter, an upgrade or a difficulty factor that completes
/// during the life, a target replaced by an upgrade (STA64 follows the replacement).
/// Armada II cancels a beam when a hiding nebula screens the target or a planet
/// overlaps the beam segment.
fn beam_holds<'a>(db: &ContentDb, units: &'a Entities, specials: &Specials, b: &Beam) -> Option<(&'a Entity, &'a Entity)> {
    let alive = |id: EntityId| units.get(id).filter(|u| u.hull[1] > Fixed::ZERO);
    let s = units.get(b.shooter).filter(|s| !s.flags.contains(UnitFlags::DYING) && (s.hull[1] > Fixed::ZERO
        || db.unit(s.def).is_some_and(|def| super::a1_area_cannon::is_area_hazard(db, def))))?;
    let t = alive(b.target)?;
    let (start, end) = b.endpoints(s, t);
    // Both games and the FO engines (stock beam routine; read from the executable and the
    // hook, static) measure the break in 3D.
    let distance = if db.profile() == sta_content::Profile::Sta1Classic || db.profile().is_armada2() {
        super::ordnance_motion::length(super::ordnance_motion::difference(end, start))
    } else {
        flat(start, end).1
    };
    (distance <= b.range * Fixed::from_int(BEAM_BREAK_RANGE_FACTOR) && !specials.phased(db, t) && !specials.passes_ordnance(t.id)).then_some((s, t))
}

/// One hardpoint's firing state: the first tick its weapon may fire again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Mount {
    ready: u64,
}

/// CannonImp and numbered point defence state. The idle timer starts when the
/// reload reaches zero (read from the executable, static).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub(crate) struct CannonProgress {
    next: u32,
    pub(super) reset_at: Option<u64>,
}

impl CannonProgress {
    fn shot(&mut self, tick: u64, cycle: &sta_content::def::CannonCycleDef, jitter: bool, factor: Fixed, rng: &mut Rng) -> u64 {
        reload_delay(self.next_delay(tick, cycle), jitter, factor, rng)
    }

    /// Only call for a committed shot. Each weapon class applies its own
    /// timer policy to the returned base delay.
    pub(super) fn next_delay(&mut self, tick: u64, cycle: &sta_content::def::CannonCycleDef) -> u64 {
        if self.reset_at.is_some_and(|reset| tick >= reset) {
            self.next = 0;
        }
        let index = self.next as usize;
        let delay = cycle.delays[index];
        self.next = u32::try_from(if index + 1 < cycle.delays.len() { index + 1 } else { cycle.repeat_at }).expect("ODF index");
        delay
    }
}

#[cfg(test)]
#[test]
fn cannon_cycle_uses_indexed_reloads_and_resets_after_ready_idle_time() {
    let cycle = sta_content::def::CannonCycleDef { delays: vec![3, 6, 9], repeat_at: 1, ready_idle_reset: 8 };
    let mut progress = CannonProgress::default();
    let mut rng = Rng::new(1);
    for (tick, delay) in [(0, 3), (3, 6), (9, 9), (18, 6), (31, 3)] {
        assert_eq!(progress.shot(tick, &cycle, false, Fixed::ONE, &mut rng), delay);
        progress.reset_at = Some(tick + delay + cycle.ready_idle_reset - 1);
    }
}

pub(crate) type CannonProgressRec = Vec<((EntityId, u8), CannonProgress)>;
/// [`Weapons::shift_nodes_rec`]: per mount, the weapon and the node it fired from last.
pub(crate) type ShiftNodesRec = Vec<((EntityId, u8), (ContentKey, u16))>;

/// The numbered `shotDelay#` cycle of a Fleet Operations cannon. The Evolution and Roots hooks replace
/// the engine's shot-delay getter with the cycle; the 3.x hook keeps the stock getter, so its cannons fire
/// at the first numbered delay (read from the hooks, static). Native keeps the cycle.
fn fleet_ops_cycle<'a>(db: &ContentDb, weapon: &'a sta_content::WeaponDef) -> Option<&'a sta_content::def::CannonCycleDef> {
    use sta_content::Profile;
    weapon.cannon_cycle.as_ref().filter(|cycle| {
        let supported = if weapon.kind == WeaponKind::PointDefence {
            db.weapon_features(weapon).point_defense_cycles
        } else {
            matches!(db.profile(), Profile::FleetOps4 | Profile::Fo4 | Profile::Native)
        };
        supported && cycle.repeat_at < cycle.delays.len()
    })
}

#[cfg(test)]
#[test]
fn cannon_cycle_runs_where_the_hook_replaces_the_shot_delay() {
    use sta_content::Profile;
    let mut gun = sta_content::WeaponDef::new("gun", "cannonimp", WeaponKind::Projectile);
    gun.cannon_cycle = Some(sta_content::def::CannonCycleDef { delays: vec![3, 6], repeat_at: 0, ready_idle_reset: 0 });
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let db = ContentDb::builder().profile(profile).weapon(gun.clone()).build().unwrap();
        let weapon = db.weapons().next().unwrap();
        assert_eq!(fleet_ops_cycle(&db, weapon).is_some(), matches!(profile, Profile::FleetOps4 | Profile::Fo4 | Profile::Native), "{profile:?}");
    }
}

/// [`Weapons::hit_locations_rec`]: `(shot id, location)` and `(beam index, location)` rows.
pub(crate) type HitLocationsRec = (Vec<(u32, u8)>, Vec<(usize, u8)>);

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

fn radians(degrees: Fixed) -> Fixed {
    degrees * crate::kinematics::pi() / Fixed::from_int(180)
}

fn wrap_radians(angle: Fixed) -> Fixed {
    let pi = crate::kinematics::pi();
    if angle > pi {
        angle - pi - pi
    } else if angle < -pi {
        angle + pi + pi
    } else {
        angle
    }
}

fn turret_bearing(owner: &Entity, at: Vec3, fallback_yaw: Fixed) -> [Fixed; 2] {
    use super::ordnance_motion::{difference, length};
    use crate::kinematics::atan2;

    let delta = difference(at, owner.pos);
    let (hx, hz) = owner.heading;
    let distance = length(Vec3 { y: Fixed::ZERO, ..delta });
    let yaw = if distance == Fixed::ZERO {
        fallback_yaw
    } else {
        atan2(delta.x * hz - delta.z * hx, delta.x * hx + delta.z * hz)
    };
    [yaw, atan2(delta.y, distance)]
}

/// A beam in flight under `beam_damage_at_end`: fired, its damage not yet applied.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Beam {
    pub(super) shooter: EntityId,
    pub(super) weapon: ContentKey,
    pub(super) target: EntityId,
    /// The tick the beam's life ends and its hit is sent: the fire tick plus `duration`
    /// (measured, repeated, no spread; a beam with no `duration` hits on the fire tick and
    /// is never kept).
    pub(super) ends: u64,
    /// Armada I rolls the base damage at launch. There and in the Armada II family the team's
    /// upgrade applies at impact and is not in here.
    pub(super) damage: Fixed,
    /// The weapon's range. INTERIM: as it was at fire (when it is read is not settled).
    pub(super) range: Fixed,
    /// The extra snapshot record preserves geometry without changing the legacy row.
    #[serde(skip)]
    pub(super) a1_aim: Option<super::a1_beam::BeamAim>,
    /// As [`Shot::location`].
    #[serde(skip)]
    pub(super) location: Option<AimLocation>,
}

impl Beam {
    fn endpoints(&self, shooter: &Entity, target: &Entity) -> (Vec3, Vec3) {
        self.a1_aim.map_or((shooter.pos, target.pos), |aim| aim.endpoints(shooter, target))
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
    shots: Vec<Shot>,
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
    /// Transient: the mounts made since [`Weapons::take_first_waits`] that are not ready at once, as (unit,
    /// hardpoint, ready tick). Empty between ticks.
    first_waits: Vec<(EntityId, usize, u64)>,
}

/// [`Weapons`] as the snapshot stores it (SIM-10).
#[derive(Serialize, Deserialize)]
pub(crate) struct WeaponsRec {
    attack: Vec<(EntityId, EntityId)>,
    mounts: Vec<(EntityId, Vec<Mount>)>,
    shots: Vec<Shot>,
    next_shot: u32,
    /// Point-defence cycle timers (SIM-06); a format change for snapshot.rs.
    pd: PdRec,
}

impl Weapons {
    pub(crate) fn to_rec(&self) -> WeaponsRec {
        WeaponsRec {
            attack: self.attack.iter().map(|(id, t)| (id, *t)).collect(),
            mounts: self.mounts.iter().map(|(id, m)| (id, m.clone())).collect(),
            shots: self.shots.clone(),
            next_shot: self.next_shot,
            pd: self.pd.to_rec(),
        }
    }

    /// `None` if the rows are not ascending by id.
    pub(crate) fn from_rec(r: WeaponsRec) -> Option<Weapons> {
        Some(Weapons {
            ammunition: Default::default(),
            attack: Table::from_rows(r.attack)?,
            turret_angles: BTreeMap::new(),
            mounts: Table::from_rows(r.mounts)?,
            cannon_cycles: BTreeMap::new(),
            cannon_history: BTreeMap::new(),
            shift_nodes: BTreeMap::new(),
            shots: r.shots,
            beams: Vec::new(),
            next_shot: r.next_shot,
            legacy_damage_through: 0,
            pd: Pd::from_rec(r.pd)?,
            held: Vec::new(),
            quiet: Vec::new(),
            sole: Vec::new(),
            attack_points: Vec::new(),
            hidden: Vec::new(),
            ended: Vec::new(),
            crew_delay: Vec::new(),
            guard_fire: Vec::new(),
            special_fire: Vec::new(),
            beneficial_picks: Vec::new(),
            invalid: Vec::new(),
            first_waits: Vec::new(),
        })
    }

    /// The `HardpointShift` mounts' last nodes, as the snapshot stores them (a record of its own).
    pub(crate) fn shift_nodes_rec(&self) -> ShiftNodesRec {
        self.shift_nodes.iter().map(|(&mount, &node)| (mount, node)).collect()
    }

    /// Puts back [`Weapons::shift_nodes_rec`]; `None` (a corrupt record) when the rows do not
    /// ascend or name a mount whose unit is gone.
    pub(crate) fn restore_shift_nodes(&mut self, rows: ShiftNodesRec, units: &Entities) -> Option<()> {
        if !rows.windows(2).all(|w| w[0].0 < w[1].0) || rows.iter().any(|((id, _), _)| !units.contains(*id)) {
            return None;
        }
        self.shift_nodes = rows.into_iter().collect();
        Some(())
    }

    pub(crate) fn cannon_progress_rec(&self) -> CannonProgressRec {
        self.cannon_cycles.iter().map(|(&mount, &progress)| (mount, progress)).collect()
    }

    pub(crate) fn forget_unit(&mut self, id: EntityId) {
        self.ammunition.forget(id);
        self.turret_angles.retain(|&(unit, _), _| unit != id);
        self.cannon_cycles.retain(|&(shooter, _), _| shooter != id);
        self.shift_nodes.retain(|&(shooter, _), _| shooter != id);
        self.cannon_history.retain(|&(shooter, _), targets| {
            targets.retain(|&target| target != id);
            shooter != id && !targets.is_empty()
        });
    }

    pub(crate) fn restore_cannon_progress(&mut self, rows: CannonProgressRec, units: &Entities, db: Option<&ContentDb>) -> Option<()> {
        if !rows.windows(2).all(|w| w[0].0 < w[1].0) {
            return None;
        }
        for ((id, index), progress) in rows {
            let db = db?;
            let unit = db.unit(units.get(id)?.def)?;
            let weapon = db.weapon(unit.hardpoints.get(usize::from(index))?.weapon.key)?;
            let cycle = fleet_ops_cycle(db, weapon)?;
            if progress.next as usize >= cycle.delays.len()
                || progress.reset_at.is_some() != (cycle.ready_idle_reset > 0)
            {
                return None;
            }
            self.cannon_cycles.insert((id, index), progress);
        }
        Some(())
    }

    pub(crate) fn legacy_damage_through(&self) -> u32 {
        self.legacy_damage_through
    }

    pub(crate) fn restore_legacy_damage(&mut self, through: Option<u32>) -> Option<()> {
        let through = through.unwrap_or(self.next_shot);
        if through > self.next_shot {
            return None;
        }
        self.legacy_damage_through = self.shots.iter().filter(|s| s.id <= through).map(|s| s.id).max().unwrap_or(0);
        Some(())
    }

    /// SIM-74: the reload multipliers for the next step, `(unit, factor)` (sorted here).
    /// The beams in flight, as the snapshot stores them (its own record, after [`WeaponsRec`]).
    pub(crate) fn beams_rec(&self) -> Vec<Beam> {
        self.beams.clone()
    }

    pub(crate) fn launch_cleansing_beam(&mut self, shooter: EntityId, target: EntityId, weapon: &WeaponDef, tick: u64) {
        self.beams.push(Beam {
            shooter, weapon: weapon.key, target,
            ends: tick.saturating_add(weapon.duration.max(1)),
            damage: weapon.damage,
            range: weapon.range,
            a1_aim: None,
            location: None,
        });
    }

    /// The hit locations rolled at fire, as the snapshot stores them (a record of its own):
    /// the shots' by shot id, the beams' by their place in fire order.
    pub(crate) fn hit_locations_rec(&self) -> HitLocationsRec {
        (
            self.shots.iter().filter_map(|s| s.location.map(|at| (s.id, at.index()))).collect(),
            self.beams.iter().enumerate().filter_map(|(i, b)| b.location.map(|at| (i, at.index()))).collect(),
        )
    }

    /// The aim nodes of the shots that carry one, by shot id, as the snapshot stores them (a
    /// record of its own, after [`Weapons::hit_locations_rec`]).
    pub(crate) fn aim_nodes_rec(&self) -> Vec<(u32, u16)> {
        self.shots.iter().filter_map(|s| s.aim_node.map(|node| (s.id, node))).collect()
    }

    /// Puts back [`Weapons::aim_nodes_rec`] after the hit locations; `false` (a corrupt record)
    /// when the ids do not ascend or a row names a shot that is not in flight or carries no
    /// location. A node past the target's list aims at its centre.
    pub(crate) fn restore_aim_nodes(&mut self, rows: Vec<(u32, u16)>) -> bool {
        if rows.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return false;
        }
        for (id, node) in rows {
            let Some(shot) = self.shots.iter_mut().find(|s| s.id == id && s.location.is_some()) else { return false };
            shot.aim_node = Some(node);
        }
        true
    }

    /// Puts back [`Weapons::hit_locations_rec`]; `false` (a corrupt record) when a row names a
    /// shot or beam that is not there, a location past the hull, or rows are out of order.
    pub(crate) fn restore_hit_locations(&mut self, (shots, beams): HitLocationsRec) -> bool {
        if shots.windows(2).any(|pair| pair[0].0 >= pair[1].0) || beams.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return false;
        }
        for (id, at) in shots {
            let (Some(shot), Some(at)) = (self.shots.iter_mut().find(|s| s.id == id), AimLocation::from_index(at)) else { return false };
            shot.location = Some(at);
        }
        for (i, at) in beams {
            let (Some(beam), Some(at)) = (self.beams.get_mut(i), AimLocation::from_index(at)) else { return false };
            beam.location = Some(at);
        }
        true
    }

    /// Puts back the beams a snapshot held; `false` (a corrupt record) when one names a
    /// weapon `db` does not have. The order is the order they fired in (weapons differ in
    /// `duration`, so end ticks need not ascend). A beam that names a unit that does not
    /// exist is accepted, unlike such a row in other records: a unit destroyed after the
    /// weapons step is removed in the same tick, so a snapshot taken at the end of that
    /// tick holds its beams until the next step drops them.
    pub(crate) fn set_beams(&mut self, db: Option<&ContentDb>, beams: Vec<Beam>) -> bool {
        if db.is_some_and(|db| beams.iter().any(|b| db.weapon(b.weapon).is_none())) {
            return false;
        }
        self.beams = beams;
        true
    }

    pub(crate) fn beam_aims(&self) -> Vec<(usize, super::a1_beam::BeamAim)> {
        self.beams.iter().enumerate().filter_map(|(index, beam)| beam.a1_aim.map(|aim| (index, aim))).collect()
    }

    pub(crate) fn restore_beam_aims(&mut self, db: Option<&ContentDb>, aims: Vec<(usize, super::a1_beam::BeamAim)>) -> bool {
        if aims.is_empty() {
            return true;
        }
        let Some(db) = db.filter(|db| db.profile() == sta_content::Profile::Sta1Classic) else { return false };
        if aims.windows(2).any(|pair| pair[0].0 >= pair[1].0) || aims.iter().any(|&(i, aim)| {
            !aim.valid() || self.beams.get(i).and_then(|b| db.weapon(b.weapon))
                .is_none_or(|w| !lands_at_end(db.profile(), db.weapon_features(w), w))
        }) {
            return false;
        }
        for (i, aim) in aims {
            self.beams[i].a1_aim = Some(aim);
        }
        true
    }

    /// The flights of the shots that have one, by shot id, as the snapshot stores them (its own record).
    pub(crate) fn flights_rec(&self) -> Vec<(u32, super::flight::Flight)> {
        self.shots.iter().filter_map(|s| s.flight.map(|f| (s.id, f))).collect()
    }

    pub(crate) fn flight_heading_y_rec(&self) -> Vec<(u32, Fixed)> {
        self.shots.iter().filter_map(|s| s.flight.filter(|f| f.heading_y != Fixed::ZERO).map(|f| (s.id, f.heading_y))).collect()
    }

    /// Puts back the flights a snapshot taken at `tick` held; `false` (a corrupt record) when the ids do not
    /// ascend, a row names a shot that is not in flight, a shot whose weapon does not fly this way (its switch is
    /// off, or it is not a torpedo with a `lifeSpan`), or a flight no live game could have made (see
    /// `flight::plausible`).
    pub(crate) fn set_flights(&mut self, db: Option<&ContentDb>, rows: Vec<(u32, super::flight::Flight)>, height: Vec<(u32, Fixed)>, tick: u64) -> bool {
        if rows.windows(2).any(|w| w[0].0 >= w[1].0)
            || height.windows(2).any(|w| w[0].0 >= w[1].0)
            || !height.is_empty() && !db.is_some_and(|d| super::flight::stock(d.profile()))
        {
            return false;
        }
        let mut height = height.into_iter().peekable();
        for (id, mut f) in rows {
            let Some(s) = self.shots.iter_mut().find(|s| s.id == id) else { return false };
            if let Some(&(which, y)) = height.peek() && which == id {
                if y == Fixed::ZERO { return false; }
                f.heading_y = y;
                height.next();
            }
            let life = db.and_then(|db| db.weapon(s.weapon).and_then(|w| super::flight::life_ticks(db.profile(), db.weapon_features(w), w)));
            if !life.is_some_and(|life| super::flight::plausible(&f, tick, life)) {
                return false;
            }
            s.flight = Some(f);
        }
        height.next().is_none()
    }

    /// A snapshot from before shots had a flight: each shot that would fly this way gets one, its heading toward
    /// its target and its life counted from `tick` (INTERIM: the launch is not known).
    pub(crate) fn adopt_flights(&mut self, db: &ContentDb, units: &Entities, tick: u64) {
        for s in &mut self.shots {
            let Some(w) = db.weapon(s.weapon) else { continue };
            s.flight = super::flight::adopt(db.profile(), db.weapon_features(w), w, s.pos, units.get(s.target), tick);
        }
    }

    /// Beams in flight.
    pub fn beams_in_flight(&self) -> usize {
        self.beams.len()
    }

    /// The beams in flight as the view shows them, sorted (derived, not state).
    pub(crate) fn beam_rows(&self) -> Vec<crate::view::BeamRow> {
        let mut rows: Vec<_> = self.beams.iter().map(|b| crate::view::BeamRow {
            shooter: b.shooter,
            weapon: b.weapon,
            target: b.target,
            ends: b.ends,
            attachment: b.a1_aim.map(|aim| aim.attachment),
        }).collect();
        rows.sort_by_key(|r| (r.shooter, r.weapon, r.target, r.ends));
        rows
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

    pub(crate) fn set_crew_delay(&mut self, mut rows: Vec<(EntityId, Fixed)>) {
        rows.sort_by_key(|r| r.0);
        rows.dedup_by_key(|r| r.0);
        self.crew_delay = rows;
    }

    /// Order `unit` to attack `target` until it is gone.
    pub fn set_attack(&mut self, unit: EntityId, target: EntityId) {
        self.attack.insert(unit, target);
    }

    pub(crate) fn retarget_replacement_shots(&mut self, old: EntityId, new: EntityId) {
        for shot in &mut self.shots {
            if shot.target == old {
                shot.target = new;
            }
        }
        self.beams.retain(|b| b.target != old || b.a1_aim.is_none());
        for beam in &mut self.beams {
            if beam.target == old {
                beam.target = new;
            }
        }
    }

    pub(crate) fn promote_attacker(&mut self, old: EntityId, new: EntityId, keep_attack: bool) {
        let attack = self.attack.remove(old);
        for (_, target) in self.attack.iter_mut() {
            if *target == old { *target = new; }
        }
        if keep_attack && let Some(target) = attack.filter(|&target| target != old) {
            self.attack.insert(new, target);
        }
        self.retarget_replacement_shots(old, new);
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

    pub(crate) fn turret_angles(&self) -> Vec<((EntityId, u8), [Fixed; 2])> {
        self.turret_angles.iter().map(|(&id, &aim)| (id, aim)).collect()
    }

    pub(crate) fn restore_turret_angles(
        &mut self, rows: Vec<((EntityId, u8), [Fixed; 2])>, units: &Entities, db: Option<&ContentDb>,
    ) -> Option<()> {
        if !rows.windows(2).all(|pair| pair[0].0 < pair[1].0) {
            return None;
        }
        for &((id, slot), [yaw, pitch]) in &rows {
            let unit = db?.unit(units.get(id)?.def)?;
            let mount = unit.turret_mounts.iter().find(|mount| mount.slot == slot)?;
            let [left, right] = mount.yaw_limits.map(radians);
            let [low, high] = mount.pitch_limits.map(radians);
            if yaw < left || yaw > right || pitch < low || pitch > high
            {
                return None;
            }
        }
        self.turret_angles = rows.into_iter().collect();
        Some(())
    }

    fn aim_turret(&mut self, unit: &Entity, mount: &sta_content::def::TurretMount, target: Option<&Entity>) -> bool {
        let rest = [radians(mount.rest_yaw), radians(mount.rest_pitch)];
        let aim = self.turret_angles.entry((unit.id, mount.slot)).or_insert(rest);
        let wanted = match target {
            Some(target) => turret_bearing(unit, target.pos, aim[0]),
            None if mount.return_to_rest => rest,
            None => return false,
        };
        let full_sweep = mount.yaw_limits == [-180, 180].map(Fixed::from_int);
        let yaw_error = |delta| if full_sweep { wrap_radians(delta) } else { delta };
        let rate = [mount.yaw_rate, mount.pitch_rate].map(|rate| radians(rate) / Fixed::from_int(TICK_HZ as i32));
        aim[0] = aim[0] + yaw_error(wanted[0] - aim[0]).clamp(-rate[0], rate[0]);
        if full_sweep {
            aim[0] = wrap_radians(aim[0]);
        }
        aim[1] = aim[1] + (wanted[1] - aim[1]).clamp(-rate[1], rate[1]);
        let tolerance = radians(Fixed::from_f64(1.5));
        target.is_some() && yaw_error(wanted[0] - aim[0]).abs() <= tolerance
            && (wanted[1] - aim[1]).abs() <= tolerance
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
            beams: _,
            legacy_damage_through: _,
            // Set anew by every tick before it reads them.
            held: _,
            quiet: _,
            sole: _,
            attack_points: _,
            hidden: _,
            crew_delay: _,
            invalid: _,
            // Set anew by every tick, but `Sim::beneficial_picks` reads the last tick's rows first
            // (`current_target`): a known gap, that one read finds nothing after a load (docs/todo).
            beneficial_picks: _,
            guard_fire: _,
            special_fire: _,
            // Empty between ticks.
            ended: _,
            // A known gap (docs/todo): a special ordered in the step in which a script pauses the
            // match keeps its row until the pause ends, and a save made in between loses it.
            first_waits: _,
        } = self;
    }

    /// The crafts that hold fire on the next step (ascending, deduplicated).
    pub(crate) fn set_guard_fire(&mut self, rows: Vec<(EntityId, EntityId)>) {
        self.guard_fire = rows;
    }

    fn guard_target(&self, id: EntityId) -> Option<EntityId> {
        self.guard_fire.binary_search_by_key(&id, |r| r.0).ok().map(|i| self.guard_fire[i].1)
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

    /// The order's target the regular weapons of `id` fire at: its attack order's, else the
    /// target its held commanded special gives them, unless the unit holds its fire
    /// (`Opportunity::No`; STA64's choice, not traced in the original).
    ///
    /// After a beneficial special the attack order's target may be replaced
    /// ([`Weapons::beneficial_pick`]); the replacement is fired at only while opportunity fire
    /// is allowed.
    fn ordered_target(&self, id: EntityId, opportunity: Opportunity) -> Option<EntityId> {
        if let Some(&t) = self.attack.get(id) {
            return match self.beneficial_pick(id) {
                None => Some(t),
                Some(pick) => pick.filter(|_| opportunity != Opportunity::No),
            };
        }
        if opportunity == Opportunity::No {
            return None;
        }
        self.special_fire.binary_search_by_key(&id, |r| r.0).ok().map(|i| self.special_fire[i].1)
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

    /// Every attack order, `(unit, target)` ascending by unit.
    pub(crate) fn attacks(&self) -> Vec<(EntityId, EntityId)> {
        self.attack.iter().map(|(id, t)| (id, *t)).collect()
    }

    /// Make a unit's mounts with their initial reload when any of its weapons
    /// uses `weapon_shot_timing` and it has none yet.
    pub(crate) fn init_mounts(&mut self, tick: u64, db: &ContentDb, id: EntityId, def: &sta_content::UnitDef, rng: &mut Rng) {
        if self.mounts.get(id).is_some() {
            return;
        }
        let timed = |hp: &sta_content::Hardpoint| {
            db.weapon(hp.weapon.key)
                // A probe launcher keeps its shot timer whatever the timing switch says: it fires only on it.
                .filter(|w| w.kind != WeaponKind::PointDefence && (db.weapon_features(w).weapon_shot_timing || w.probe.is_some()))
        };
        if !def.hardpoints.iter().any(|hp| timed(hp).is_some()) {
            return;
        }
        let cycle_first = crate::specials::rules::weapon_start(db.profile()).cycle_times_first_shot;
        let ready: Vec<Mount> = def
            .hardpoints
            .iter()
            .map(|hp| Mount { ready: tick.saturating_add(timed(hp).map_or(0, |w| {
                // The first shot comes from `shotDelay`, never from the numbered cycle (measured in Roots on
                // effect objects); Native starts its cycle at the first delay.
                match fleet_ops_cycle(db, w).filter(|_| cycle_first) {
                    Some(cycle) => cycle.delays[0],
                    None => initial_reload(w, rng),
                }
            })) })
            .collect();
        self.first_waits.extend(ready.iter().enumerate().filter(|(_, m)| m.ready > tick).map(|(i, m)| (id, i, m.ready)));
        self.mounts.insert(id, ready);
    }

    /// The initial reloads of the mounts made since the last call, for the specials that keep their wait outside
    /// the mounts ([`crate::Sim::seed_first_waits`]).
    pub(crate) fn take_first_waits(&mut self) -> Vec<(EntityId, usize, u64)> {
        std::mem::take(&mut self.first_waits)
    }

    /// The probe launchers of `u` (Armada II family; [`crate::specials::probe`]): each ready one hits every craft
    /// and station in its reach but `u` itself, up to its `maxTargets` and past its `hitCondition` and `validTargets`, and puts a probe
    /// at `u` aimed at each; with none it fires one probe at a point its range away. A launcher is ready on its shot
    /// timer, as any weapon's; a unit that is dying, has its weapons off or is held fires none. The reach test is
    /// the engine's: the centre distance less both radii against the range squared (read from the executable,
    /// static; the Fleet Operations hooks leave the reach and the probe alone).
    #[allow(clippy::too_many_arguments)]
    fn fire_probes(&mut self, tick: u64, db: &ContentDb, units: &Entities, u: &Entity, def: &sta_content::UnitDef,
        teams: crate::relations::Diplomacy<'_>, specials: &mut Specials, rng: &mut Rng)
    {
        if u.flags.contains(UnitFlags::WEAPONS_OFF) || u.flags.contains(UnitFlags::DYING) || u.is_unfinished()
            || self.held.binary_search(&u.id).is_ok() || specials.stasis(u.id, tick)
        {
            return;
        }
        self.init_mounts(tick, db, u.id, def, rng);
        for (i, hp) in def.hardpoints.iter().enumerate() {
            let Some(w) = db.weapon(hp.weapon.key) else { continue };
            let Some(probe) = w.probe else { continue };
            if self.mounts.get(u.id).is_some_and(|m| m[i].ready > tick) {
                continue;
            }
            let mut aims = Vec::new();
            for t in units.iter() {
                if aims.len() as u32 >= probe.max_targets {
                    break;
                }
                if t.id == u.id || !matches!(t.kind, EntityKind::Craft | EntityKind::Station) || t.hull[0] <= Fixed::ZERO
                    || t.flags.contains(UnitFlags::DYING)
                {
                    continue;
                }
                let relation = teams.view(u.owner, t.owner);
                if super::hit_condition::hit_condition(db, w, probe.hit_condition, relation, t) == super::hit_condition::Condition::Skip
                    || super::hit_condition::passes_over(db.profile(), w, probe.hit_condition, relation, specials.cloak_state(t.id), self.invalid_for(t.id, u.owner))
                    || !super::hit_roll::valid_target(db, w, t)
                {
                    continue;
                }
                let radius = |e: &Entity| db.unit(e.def).map_or(Fixed::ZERO, |d| d.radius);
                let (dx, dy, dz) = (t.pos.x - u.pos.x, t.pos.y - u.pos.y, t.pos.z - u.pos.z);
                if dx.abs() > w.range || dz.abs() > w.range {
                    continue;
                }
                if probe_reach((dx, dy, dz), radius(t) + radius(u), w.range) {
                    aims.push((t.pos, t.id));
                }
            }
            if aims.is_empty() {
                // A point the launcher's range away, in a direction drawn from the sim's RNG on the ground plane
                // (INTERIM: the original's draw is not traced).
                let (x, z) = (draw(rng) * Fixed::from_int(2) - Fixed::ONE, draw(rng) * Fixed::from_int(2) - Fixed::ONE);
                let length = (x * x + z * z).sqrt();
                let (x, z) = if length > Fixed::ZERO { (x / length, z / length) } else { (Fixed::ONE, Fixed::ZERO) };
                aims.push((Vec3 { x: u.pos.x + x * w.range, y: u.pos.y, z: u.pos.z + z * w.range }, EntityId::NONE));
            }
            for (goal, target) in aims {
                specials.launch_probe(db, tick, u.owner, w.key, u.pos, goal, target);
            }
            if let Some(m) = self.mounts.get_mut(u.id) {
                m[i].ready = tick.saturating_add(shot_reload(true, w, Fixed::ONE, rng));
            }
        }
    }

    /// The ticks left on the timer of the point defence at hardpoint `index` of `id` (tests).
    #[cfg(test)]
    pub(crate) fn pd_reload(&self, id: EntityId, index: usize) -> Fixed {
        self.pd.reload(id, index)
    }

    pub(crate) fn delay_point_defence(&mut self, id: EntityId, mount_count: usize, index: usize, delay: u64) {
        self.pd.delay(id, mount_count, index, delay);
    }

    pub(crate) fn delay_mount(&mut self, tick: u64, id: EntityId, mount_count: usize, index: usize, delay: u64) {
        if index >= mount_count {
            return;
        }
        if self.mounts.get(id).is_none() {
            self.mounts.insert(id, vec![Mount { ready: 0 }; mount_count]);
        }
        if let Some(mount) = self.mounts.get_mut(id).and_then(|mounts| mounts.get_mut(index)) {
            mount.ready = mount.ready.max(tick).saturating_add(delay);
        }
    }

    /// Carries a hardpoint's shot timer to a new unit's hardpoint. A Fleet Operations cannon also
    /// passes the delay its timer counts down (the tick held here covers both), not its place in
    /// the delay cycle or its target list: the new cannon starts its cycle at the first delay
    /// (read from the hooks, static).
    /// An old hardpoint without a timer is ready, and passes that on over the new weapon's
    /// initial delay.
    pub(crate) fn copy_preserved_mount(&mut self, old: EntityId, new: EntityId, from: usize, to: usize, mount_count: usize) {
        let mount = self.mounts.get(old).and_then(|mounts| mounts.get(from)).copied().unwrap_or(Mount { ready: 0 });
        if self.mounts.get(new).is_none() {
            if mount.ready == 0 { return; }
            self.mounts.insert(new, vec![Mount { ready: 0 }; mount_count]);
        }
        if let Some(slot) = self.mounts.get_mut(new).and_then(|mounts| mounts.get_mut(to)) { *slot = mount; }
    }

    #[cfg(test)]
    pub(crate) fn mount_ready(&self, id: EntityId, index: usize) -> Option<u64> {
        self.mounts.get(id).and_then(|mounts| mounts.get(index)).map(|mount| mount.ready)
    }

    #[cfg(test)]
    pub(crate) fn set_cannon_progress(&mut self, id: EntityId, index: u8, next: u32) {
        self.cannon_cycles.insert((id, index), CannonProgress { next, reset_at: None });
        self.cannon_history.insert((id, index), vec![id]);
    }

    /// Is the PD weapon at hardpoint `i` of `unit` switched on (energy model)?
    pub fn pd_on(&self, unit: EntityId, i: usize) -> bool {
        self.pd.is_on(unit, i)
    }

    /// The point-defence rows, as the snapshot stores them.
    #[cfg(test)]
    pub(crate) fn pd_rec(&self) -> PdRec {
        self.pd.to_rec()
    }

    /// Projectiles in flight.
    pub fn shots_in_flight(&self) -> usize {
        self.shots.len()
    }

    /// Nothing to hash: the digest then equals the one from before weapons.
    pub(crate) fn is_empty(&self) -> bool {
        self.ammunition.is_empty() && self.attack.is_empty()
            && self.mounts.is_empty()
            && self.turret_angles.is_empty()
            && self.cannon_cycles.is_empty()
            && self.cannon_history.is_empty()
            && self.shift_nodes.is_empty()
            && self.shots.is_empty()
            && self.beams.is_empty()
            && self.next_shot == 0
            && self.pd.is_empty()
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        self.ammunition.hash_into(h);
        if !self.turret_angles.is_empty() {
            h.str("native-turret-angles");
            h.u64(self.turret_angles.len() as u64);
            for (&(unit, slot), &[yaw, pitch]) in &self.turret_angles {
                h.u64(unit.0 as u64);
                h.u64(u64::from(slot));
                h.fixed(yaw);
                h.fixed(pitch);
            }
        }
        if !self.cannon_history.is_empty() {
            h.str("fleet-ops-cannon-target-history");
            h.u64(self.cannon_history.len() as u64);
            for (&(id, slot), targets) in &self.cannon_history {
                h.u64(u64::from(id.0));
                h.u64(u64::from(slot));
                h.u64(targets.len() as u64);
                for target in targets { h.u64(u64::from(target.0)); }
            }
        }
        h.u64(self.attack.len() as u64);
        for (id, t) in self.attack.iter() {
            h.u64(id.0 as u64);
            h.u64(t.0 as u64);
        }
        h.u64(self.mounts.len() as u64);
        for (id, ms) in self.mounts.iter() {
            h.u64(id.0 as u64);
            for m in ms {
                h.u64(m.ready);
            }
        }
        if !self.cannon_cycles.is_empty() {
            h.str("fleet_ops_cannon_cycles");
            h.u64(self.cannon_cycles.len() as u64);
            for (&(id, mount), cycle) in &self.cannon_cycles {
                h.u64(u64::from(id.0));
                h.u64(u64::from(mount));
                h.u64(u64::from(cycle.next));
                h.u64(u64::from(cycle.reset_at.is_some()));
                h.u64(cycle.reset_at.unwrap_or(0));
            }
        }
        if !self.shift_nodes.is_empty() {
            h.str("shift_nodes");
            h.u64(self.shift_nodes.len() as u64);
            for (&(id, mount), &(weapon, node)) in &self.shift_nodes {
                h.u64(u64::from(id.0));
                h.u64(u64::from(mount));
                h.u64(u64::from(weapon.0));
                h.u64(u64::from(node));
            }
        }
        h.u64(self.shots.len() as u64);
        for s in &self.shots {
            h.u64(s.id as u64);
            h.u64(s.shooter.0 as u64);
            h.u64(s.weapon.0 as u64);
            h.u64(s.target.0 as u64);
            for f in [s.pos.x, s.pos.y, s.pos.z, s.step, s.damage] {
                h.fixed(f);
            }
            // Only a flown shot, so the digest of a game without `ordnance_flight` is unchanged.
            if let Some(f) = s.flight {
                h.u64(FLIGHT_TAG);
                h.fixed(f.heading.0);
                h.fixed(f.heading.1);
                h.u64(f.ends);
                if f.heading_y != Fixed::ZERO {
                    h.str("ordnance_heading_y");
                    h.fixed(f.heading_y);
                }
            }
            // Only a shot that carries a location, so other games' digests are unchanged.
            if let Some(at) = s.location {
                h.str("hit-location");
                h.u64(u64::from(at.index()));
                if let Some(node) = s.aim_node {
                    h.str("aim-node");
                    h.u64(u64::from(node));
                }
            }
        }
        h.u64(self.next_shot as u64);
        if self.legacy_damage_through != 0 {
            h.str("launch_weapon_damage");
            h.u64(self.legacy_damage_through as u64);
        }
        if !self.pd.is_empty() {
            self.pd.hash_into(h);
        }
        // Only when a beam is in flight, so the digest of a game without
        // `beam_damage_at_end` is the one from before it.
        if !self.beams.is_empty() {
            h.u64(BEAMS_TAG);
            h.u64(self.beams.len() as u64);
            for b in &self.beams {
                h.u64(b.shooter.0 as u64);
                h.u64(b.weapon.0 as u64);
                h.u64(b.target.0 as u64);
                h.u64(b.ends);
                h.fixed(b.damage);
                h.fixed(b.range);
            }
            for (i, beam) in self.beams.iter().enumerate() {
                if let Some(aim) = beam.a1_aim {
                    h.str("armada-one-beam-aim");
                    h.u64(i as u64);
                    aim.hash_into(h);
                }
                if let Some(at) = beam.location {
                    h.str("hit-location");
                    h.u64(i as u64);
                    h.u64(u64::from(at.index()));
                }
            }
        }
    }

    /// One tick of weapons at tick `tick` (the tick being computed).
    ///
    /// Standalone form: it has no special-energy pools and draws from a
    /// throwaway RNG, so it is only right for content without
    /// `pd_energy` and `weapon_shot_timing`; the sim uses
    /// [`Weapons::step_with_perception`].
    pub fn step(
        &mut self,
        tick: u64,
        units: &Entities,
        db: &ContentDb,
        teams: &[(PlayerId, TeamId)],
        events: &mut Vec<SimEvent>,
    ) {
        let (mut specials, mut rng) = (Specials::default(), Rng::new(1));
        let (subsystems, attrs) = (Subsystems::default(), crate::attrs::Attrs::default());
        let mut alerts = crate::alert::Alerts::default();
        self.step_with_perception(tick, units, db, crate::relations::Diplomacy::plain(teams), &[], &Table::new(), &mut specials, &subsystems, &mut rng, &Default::default(), &mut alerts, events, &mut Default::default(), super::targeting::Derelicts::of(&subsystems, &attrs, &[], &[]), false, None);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step_with_perception(
        &mut self,
        tick: u64,
        units: &Entities,
        db: &ContentDb,
        teams: crate::relations::Diplomacy<'_>,
        factions: &[(PlayerId, String)],
        perception: &Table<PlayerId>,
        specials: &mut Specials,
        subsystems: &Subsystems,
        rng: &mut Rng,
        switches: &crate::switches::SwitchTable,
        alerts: &mut crate::alert::Alerts,
        events: &mut Vec<SimEvent>,
        sight: &mut crate::sensors::Memo,
        derelicts: super::targeting::Derelicts<'_>,
        cease_fire: bool,
        bounds: Option<(Vec3, Vec3)>,
    ) -> Vec<(usize, super::damage::ImpactRule)> {
        use super::damage::ImpactRule;

        self.ammunition.reload(tick, units, db);
        let upgrades = ShipUpgrades::collect(db, units);
        let stock_upgrades = db.profile().is_armada2();
        let normal_weapon_tree = db.tech_tree().filter(|_| db.rules().normal_weapon_tech());
        let mut weapon_availability = BTreeMap::new();
        let mut impact_rules = Vec::new();
        let mut a1_area_grid = None;
        let alive = |id: EntityId| units.get(id).filter(|u| u.hull[1] > Fixed::ZERO);
        // An attack on a unit that has started to die ends (#1100: no new shot at it,
        // measured once); shots and beams already on their way still land on it.
        let gone: Vec<EntityId> = self
            .attack
            .iter()
            .filter(|(id, t)| !units.contains(*id) || alive(**t).is_none_or(|t| t.flags.contains(UnitFlags::DYING)))
            .map(|(id, _)| id)
            .collect();
        for id in gone {
            self.attack.remove(id);
            if units.contains(id) {
                self.ended.push(id);
            }
        }
        let gone: Vec<EntityId> = self
            .mounts
            .iter()
            .filter(|(id, _)| !units.contains(*id))
            .map(|(id, _)| id)
            .collect();
        for id in gone {
            self.mounts.remove(id);
        }
        self.cannon_cycles.retain(|&(id, _), _| units.contains(id));
        self.shift_nodes.retain(|&(id, _), _| units.contains(id));

        self.pd
            .step(tick, units, db, teams, &mut self.shots, specials, subsystems, &mut self.ammunition, &mut self.cannon_cycles, bounds, rng, events);

        // Shots in flight home on the target's current position.
        let mut flying = Vec::with_capacity(self.shots.len());
        for mut s in std::mem::take(&mut self.shots) {
            if s.flight.is_some() {
                let mut target = super::flight::valid(units, specials, db, s.target);
                if super::flight::stock(db.profile()) {
                    let hidden_target = self.screened(s.shooter, s.target)
                        && units.get(s.shooter).is_some_and(|u| !u.flags.contains(UnitFlags::DYING));
                    if target.is_none() || hidden_target {
                        s.target = EntityId::NONE;
                        target = None;
                    }
                }
                let aim = target.map_or(Vec3::ZERO, |t| s.aim_offset(db, t));
                match super::flight::fly(db, tick, &mut s, target, aim) {
                    super::flight::Fate::Gone => {}
                    super::flight::Fate::Flying => flying.push(s),
                    super::flight::Fate::Hit(impact) => {
                        let Some(t) = target else { continue };
                        let multiplier = if stock_upgrades && s.id > self.legacy_damage_through {
                            ordnance_damage_multiplier(units, &upgrades, s.shooter)
                        } else {
                            Fixed::ONE
                        };
                        if let Some(rule) = ImpactRule::for_hit(multiplier, s.location) {
                            impact_rules.push((events.len(), rule));
                        }
                        events.push(SimEvent::Hit {
                            target: s.target,
                            by: s.shooter,
                            weapon: s.weapon,
                            facing: projectile_facing(units, t, &s),
                            shield: Fixed::ZERO,
                            hull: s.damage * multiplier,
                            at: impact,
                        });
                    }
                }
                continue;
            }
            let Some(t) = alive(s.target) else { continue };
            // An Armada II family shot flies to the aim node it chose when it was made.
            let aim = s.aim_offset(db, t);
            let goal = Vec3 { x: t.pos.x + aim.x, y: t.pos.y + aim.y, z: t.pos.z + aim.z };
            let (dir, d) = flat(s.pos, goal);
            if d <= s.step {
                let face = projectile_facing(units, t, &s);
                let multiplier = if stock_upgrades && s.id > self.legacy_damage_through {
                    ordnance_damage_multiplier(units, &upgrades, s.shooter)
                } else {
                    Fixed::ONE
                };
                if let Some(rule) = ImpactRule::for_hit(multiplier, s.location) {
                    impact_rules.push((events.len(), rule));
                }
                events.push(SimEvent::Hit {
                    target: s.target,
                    by: s.shooter,
                    weapon: s.weapon,
                    facing: face,
                    shield: Fixed::ZERO,
                    hull: s.damage * multiplier,
                    at: goal,
                });
            } else {
                s.pos.x = s.pos.x + dir.0 * s.step;
                s.pos.z = s.pos.z + dir.1 * s.step;
                flying.push(s);
            }
        }
        self.shots = flying;
        if self.legacy_damage_through != 0 {
            self.restore_legacy_damage(Some(self.legacy_damage_through));
        }

        // Beams in flight, in the order they fired: one that no longer holds is dropped
        // (it never lands, even if its target comes back); one whose life ends lands now.
        // Armada II's beam routine, kept by the FO engines (read from the executable and the
        // hook, static): a hiding nebula's screen or a planet across the beam cancels it.
        let stock_beams = db.profile().is_armada2();
        // The planets that block a line of fire this tick (`fire_node`), found when first needed.
        let planets = std::cell::OnceCell::new();
        let planets = || planets.get_or_init(|| super::fire_node::Planets::of(db, units));
        let mut lasting = Vec::with_capacity(self.beams.len());
        for b in std::mem::take(&mut self.beams) {
            let Some((s, t)) = beam_holds(db, units, specials, &b) else { continue };
            if stock_beams && (self.screened(s.id, t.id) || planets().block(s.pos, t.pos, t.id)) {
                continue;
            }
            if b.ends > tick {
                lasting.push(b);
                continue;
            }
            let (start, end) = b.endpoints(s, t);
            let damage = if let Some(location) = b.a1_aim.and_then(|aim| aim.location) {
                impact_rules.push((events.len(), ImpactRule::A1Beam(location)));
                b.damage * upgrades.multiplier(s.owner, Effect::WeaponDamage)
            } else {
                // Armada II family: the team's upgrade scales the damage with its random part
                // when the beam lands, as for a projectile (read from the executable, static, for
                // projectiles; inferred for beams).
                let multiplier = if stock_upgrades { ordnance_damage_multiplier(units, &upgrades, b.shooter) } else { Fixed::ONE };
                if let Some(rule) = ImpactRule::for_hit(multiplier, b.location) {
                    impact_rules.push((events.len(), rule));
                }
                b.damage * multiplier
            };
            events.push(SimEvent::Hit {
                target: b.target,
                by: b.shooter,
                weapon: b.weapon,
                facing: shield_facing(t, if t.shields.facing_template.is_some() { s.pos } else { start }),
                shield: Fixed::ZERO,
                hull: damage,
                at: end,
            });
        }
        self.beams = lasting;

        // Visibility is computed after this tick's movement, using the same shared-vision rule
        // as WorldView (which then also leaves out `hidden = 1` units), and only once a mount
        // picks a target; it is then shared by the mounts that follow.
        // `invalidAsTarget = 1` units are never picked automatically (SIM-28); an explicit order is not refused (unmeasured).
        // Do not use last tick's view or explored fog.
        let mut visibility = None;
        for u in units.iter() {
            let Some(def) = db.unit(u.def) else { continue };
            let area_hazard = super::a1_area_cannon::is_area_hazard(db, def);
            // #2400: a unit without a behaviour controller, or one whose controller never fights
            // (trader, mine), fires nothing on its own (`controller`).
            let passive = !crate::controller::fights_on_its_own(db, def);
            if db.profile().is_armada2() && !passive && def.hardpoints.iter().any(|hp| db.weapon(hp.weapon.key).is_some_and(|w| w.probe.is_some())) {
                self.fire_probes(tick, db, units, u, def, teams, specials, rng);
            }
            if def.hardpoints.is_empty() || (def.class.0 == "u_ball_obj" && !area_hazard) {
                continue;
            }
            // A station under construction fires nothing and has no mounts yet; they are
            // made, with their initial reload, on the first tick it is complete
            // (stated by a player: stock stations shoot only once completed).
            if u.is_unfinished() {
                continue;
            }
            // SIM-35: a weapon is created with an initial reload, also when
            // its unit starts with weapons off. A unit's mounts are made the
            // first tick it is seen, the creation tick for all practical
            // purposes; ascending id keeps the draws stable.
            self.init_mounts(tick, db, u.id, def, rng);
            // LUA-32: green never fires at a target other than the ordered one; yellow only
            // after a recent enemy hit, under Armada I only at who is firing at it.
            let armada1 = db.profile() == sta_content::Profile::Sta1Classic;
            let point_order = self.attack_points.binary_search_by_key(&u.id, |row| row.0)
                .ok().map(|i| self.attack_points[i].1);
            let opportunity = match alerts.opportunity(u.id, tick, armada1) {
                _ if self.quiet.binary_search(&u.id).is_ok() => Opportunity::No,
                // Armada I: a cloaked unit at red only returns fire.
                Opportunity::Any if armada1 && u.flags.contains(UnitFlags::CLOAKED) => Opportunity::Attackers,
                other => other,
            };
            // #1100: a dying unit fires nothing (read from the executable, static).
            if passive
                || u.flags.contains(UnitFlags::WEAPONS_OFF)
                || u.flags.contains(UnitFlags::DYING)
                || self.held.binary_search(&u.id).is_ok()
                || specials.stasis(u.id, tick)
                || specials.a2_held(u.id, crate::command::Subsystem::Weapons, tick)
            {
                alerts.clear_aim(u.id);
                continue;
            }
            // Armada I keeps one fire target a unit, and only while it could still pick it.
            if let Some(aim) = alerts.aim_of(u.id) {
                let keeps = units.get(aim).is_some_and(|t| {
                    t.hull[1] > Fixed::ZERO
                        && !t.flags.contains(UnitFlags::DYING)
                        && !self.screened(u.id, t.id)
                        && (!t.flags.contains(UnitFlags::CLOAKED) || teams.confirmed_ally(t.owner, u.owner))
                        && crate::movement::approach::attack_range(db, def).is_some_and(|r| flat(u.pos, t.pos).1 <= r)
                        && (self.attack.get(u.id) == Some(&t.id)
                            || self.guard_target(u.id) == Some(t.id)
                            || opportunity == Opportunity::Any
                            || opportunity == Opportunity::Attackers && self.fires_at(db, t, u, alerts))
                });
                if !keeps {
                    alerts.clear_aim(u.id);
                }
            }
            // The unit's best-scoring target, found once for all its mounts (see `pick`).
            let mut scored = None;
            let extra: Vec<_> = specials.fleet_extra_weapons(u.id, tick).collect();
            let weapons = def.hardpoints.iter().map(|hp| (hp.weapon.key, hp.arc))
                .chain(extra.into_iter().take(256usize.saturating_sub(def.hardpoints.len())).map(|weapon| (weapon, None)));
            for (i, (key, hardpoint_arc)) in weapons.enumerate() {
                let temporary = i >= def.hardpoints.len();
                let turret = def.turret_mounts.iter().find(|mount| usize::from(mount.slot) == i);
                let cooling = if temporary { !specials.fleet_extra_ready(u.id, key, tick) }
                    else { self.mounts.get(u.id).is_some_and(|m| m[i].ready > tick) };
                let Some(w) = db.weapon(key) else { continue };
                let sole = self.sole.binary_search_by_key(&u.id, |row| row.0).ok().map(|n| self.sole[n].1);
                if sole.is_some_and(|only| only != key) {
                    continue;
                }
                let sole = sole.is_some();
                let hardpoint_arc = hardpoint_arc.filter(|_| db.legacy_fire_arcs(def, w));
                if turret.is_none() && cooling {
                    continue;
                }
                if area_hazard && w.a1_area_cannon.is_none() {
                    continue;
                }
                let resupply = w.resupply_filter.is_some();
                let artillery = regular_artillery(w);
                if point_order.is_some() && !armada1 && !artillery {
                    continue;
                }
                // Tools and specials do not fire as regular weapons.
                if (!resupply && !attacks_units(w)) || w.resource.is_some() || cease_fire && !w.fleet_policy.override_cease_fire {
                    continue;
                }
                if !resupply && teams.is_seat(u.owner) && let Some(tree) = normal_weapon_tree
                    && !*weapon_availability.entry((u.owner, key)).or_insert_with(|| {
                        if tree.entry(&w.odf).is_none() {
                            return true;
                        }
                        let race = factions.iter().find_map(|(owner, race)| (*owner == u.owner).then_some(race.as_str())).unwrap_or("");
                        let owned = crate::tech::Owned::with_diplomacy(db, units, teams, u.owner, race);
                        tree.availability(&w.odf, &owned).is_available()
                    })
                {
                    continue;
                }
                if resupply && db.tech_tree().is_some_and(|tree| tree.entry(&w.odf).is_some())
                    && !crate::specials::a1::researched_in_world(db, units, teams, u, w)
                { continue; }
                if tick < START_HOLD_TICKS && db.weapon_features(w).start_fire_hold {
                    continue;
                }
                // SIM-73 `weapon_cloak_fire` (off in every profile): from a cloak only `cloakEnable` weapons fire.
                if db.weapon_features(w).weapon_cloak_fire && u.flags.contains(UnitFlags::CLOAKED) && !super::hit_roll::fires_from_cloak(w) {
                    continue;
                }
                let affordable = self.ammunition.affordable(u, def, w.ammunition_cost);
                if affordable == 0 { continue; }
                let mut arc = ArcGate::for_unit_mount(db, def, w, hardpoint_arc);
                if let Some(mount) = turret {
                    arc = arc.with_traverse(mount.yaw_limits, mount.pitch_limits);
                }
                // `HardpointShift`: the node fired from last, forgotten once the cannon cycle resets.
                let shift = w.fleet_policy.shift_hardpoint;
                if self.shift_nodes.get(&(u.id, i as u8)).is_some_and(|&(weapon, _)| weapon != w.key) {
                    self.shift_nodes.remove(&(u.id, i as u8));
                }
                let skip = self.shift_nodes.get(&(u.id, i as u8)).map(|&(_, node)| node).filter(|_| shift
                    && !self.cannon_cycles.get(&(u.id, i as u8)).and_then(|p| p.reset_at).is_some_and(|reset| tick >= reset));
                // The node a shot at `t` leaves from; `None`: no usable node, no shot (`fire_node`).
                // `validTargets` is part of the same test.
                let fires_from = |t: &Entity| super::hit_roll::valid_target(db, w, t)
                    .then(|| super::fire_node::choose(db, def, i, u, t, planets(), skip)).flatten();
                let masked = db.weapon_features(w).weapon_target_masks.then_some(w);
                use sta_content::stock_special::Aura;
                let (damage_factor, range_factor) = specials.auras(db, units, tick, u, teams)
                    .find_map(|aura| match aura {
                        Aura::Weapons { damage, range } => Some((
                            if AURA_DAMAGE_CLASSES.contains(&w.class.0.as_str()) { damage } else { Fixed::ONE },
                            range,
                        )),
                        _ => None,
                    }).unwrap_or((Fixed::ONE, Fixed::ONE));
                // The aura keeps a negative `rangeFactor` for Roots' hit roll (`hit_roll::misses`); the
                // reach never shrinks below nothing. How the original uses a negative factor for reach is
                // not traced: STA64's choice.
                let (range_factor, enhancer) = (range_factor.max(Fixed::ZERO), range_factor);
                let trigger = opportunity != Opportunity::No || self.ordered_target(u.id, opportunity).is_some() || self.guard_target(u.id).is_some();
                let rogue = specials.rogue(u.id, tick);
                let cannon_search = !resupply && trigger && !temporary && w.cannon_targets.is_some();
                let point_aim = point_order.filter(|_| artillery);
                let needs_sight = point_aim.is_some() || !resupply && trigger && (!rogue || cannon_search);
                let seen = (needs_sight && !teams.players.is_empty()).then(|| {
                    let visibility = visibility.get_or_insert_with(|| {
                        crate::sensors::compute_memo(sight, units, Some(db), teams, specials, subsystems, tick).shared
                    });
                    visibility.iter().find(|(player, _)| *player == u.owner).map_or(&[][..], |(_, ids)| ids.as_slice())
                });
                let target = if point_aim.is_some() {
                    None
                } else if sole {
                    // The missile controller fires its regular detonator at the order's target
                    // alone, once the bounding-sphere gap is below the range (`orders::missile_detonator`).
                    self.attack_of(u.id).and_then(|id| units.get(id)).filter(|target|
                        target.hull[0] > Fixed::ZERO && !target.flags.contains(UnitFlags::DYING)
                            && crate::orders::missile_detonator::sphere_gap(db, u, target) < w.range
                            && arc.allows(u, target.pos))
                } else if resupply {
                    self.ammunition.marker_target(u.id, i as u8).and_then(|target| units.get(target))
                        .filter(|target| flat(u.pos, target.pos).1 <= w.range && arc.allows(u, target.pos))
                } else if rogue {
                    self.attack_of(u.id).and_then(|id| units.get(id)).filter(|target|
                        target.hull[0] > Fixed::ZERO && !self.screened(u.id, target.id)
                            && in_fire_reach(db, u, target, w.range)
                            && arc.allows(u, target.pos))
                } else if trigger {
                    let primary_only = arc.custom.is_some() && w.cannon_targets.is_some_and(|rule| rule.primary);
                    self.pick(db, u, w.range * range_factor, arc, &|t| fires_from(t).is_some(), units, teams, perception, seen, (switches, derelicts), (opportunity, alerts), masked, primary_only, &mut scored)
                } else {
                    None
                };
                if let Some(mount) = turret && !self.aim_turret(u, mount, target) {
                    continue;
                }
                if cooling {
                    continue;
                }
                let a1_area = w.a1_area_cannon.filter(|_| armada1);
                let spread = if let Some(rule) = a1_area {
                    if target.is_none() && !area_hazard {
                        continue;
                    }
                    let grid = a1_area_grid.get_or_insert_with(|| super::a1_area_cannon::A1AreaGrid::new(units, db, bounds, teams, perception));
                    grid.targets(u, rule, w.range * range_factor, specials.holographic_team(u.id, tick), affordable,
                        |target| arc.allows(u, target.pos))
                } else if cannon_search {
                    // As if on search and destroy: a cannon still hits a derelict beside its target (TODO `docs/todo/combat-auto-targets.md`).
                    self.cannon_targets(tick, db, units, u, w, i as u8, arc, target, &|t| fires_from(t).is_some(), (switches, derelicts.searching()), teams, perception, seen, w.range * range_factor, affordable, rng)
                } else {
                    Vec::new()
                };
                // A target no node can fire at gets no shot (artillery fires at a point).
                let mut targets = spread.into_iter().chain(target.filter(|_| !cannon_search && a1_area.is_none()))
                    .filter_map(|t| Some((t, if artillery {
                        // The target is an object, so its class is asked; an ordered point has none.
                        super::hit_roll::valid_target(db, w, t).then_some(super::fire_node::Muzzle::Centre)?
                    } else {
                        fires_from(t)?
                    })));
                let first = targets.next();
                let impact = if artillery {
                    point_aim.or_else(|| first.map(|(target, _)| target.pos)).filter(|&at| {
                        (teams.players.is_empty() || sight.covers(u.owner, at))
                            && flat(u.pos, at).1 <= w.range * range_factor
                            && if point_aim.is_some() { arc.allows_point(u, at) } else { arc.allows(u, at) }
                    })
                } else {
                    None
                };
                if impact.is_none() && (artillery || first.is_none() && a1_area.is_none()) {
                    continue;
                }
                // A second mount does not move it, except onto the ordered target.
                if let Some((t, _)) = first
                    && !resupply && armada1 && !area_hazard && (alerts.aim_of(u.id).is_none() || self.attack.get(u.id) == Some(&t.id) || self.guard_target(u.id) == Some(t.id))
                {
                    alerts.set_aim(u.id, t.id);
                }
                if temporary {
                    let reload = shot_reload(db.weapon_features(w).weapon_shot_timing, w, Fixed::ONE, rng);
                    specials.fleet_cool_extra(u.id, w.key, tick.saturating_add(reload));
                } else if self.mounts.get(u.id).is_none() {
                    self.mounts
                        .insert(u.id, vec![Mount { ready: 0 }; def.hardpoints.len()]);
                }
                let chant = specials.a2_chant(db, u.id, tick);
                if !temporary && let Some(m) = self.mounts.get_mut(u.id) {
                    let crew = if db.weapon_features(w).crew_weapon_delay
                        && w.base.crew_affects_weapon_delay != Some(false)
                        && let Ok(i) = self.crew_delay.binary_search_by_key(&u.id, |r| r.0)
                    {
                        self.crew_delay[i].1
                    } else {
                        Fixed::ONE
                    };
                    // `ignoreShotDelayEffects` (Evolution and Roots) drops the team modifier and
                    // the hyper factor on every weapon class and keeps the crew factor (read from
                    // the hooks, static).
                    let upgrade = if w.ignore_shot_delay_effects { Fixed::ONE } else { upgrades.multiplier(u.owner, Effect::WeaponReload) };
                    let timing = db.weapon_features(w).weapon_shot_timing;
                    let cannon = fleet_ops_cycle(db, w);
                    let mut reload = if let Some(cycle) = cannon {
                        let jitter = !w.ignore_shot_delay_effects;
                        let factor = crew * upgrade;
                        let progress = self.cannon_cycles.entry((u.id, i as u8)).or_default();
                        if w.fleet_policy.shift_hardpoint && progress.reset_at.is_some_and(|reset| tick >= reset) {
                            self.shift_nodes.remove(&(u.id, i as u8));
                            events.push(SimEvent::CannonMuzzleReset {
                                shooter: u.id, weapon: w.key, hardpoint: i as u8,
                            });
                        }
                        progress.shot(tick, cycle, jitter, factor, rng)
                    } else if stock_upgrades && upgrade != Fixed::ONE {
                        shot_reload(timing, w, crew * upgrade, rng)
                    } else {
                        let base = shot_reload(timing, w, Fixed::ONE, rng);
                        let crew_adjusted = if crew == Fixed::ONE { base } else { scaled(base, crew).max(1) };
                        if upgrade == Fixed::ONE { crew_adjusted } else { scaled(crew_adjusted, upgrade).max(1) }
                    };
                    if let Some(sta_content::A2Effect::DeathChant { fire, .. }) = chant
                        && !w.ignore_shot_delay_effects
                        && fire > Fixed::ZERO && fire != Fixed::ONE
                    {
                        reload = scaled(reload, Fixed::ONE / fire).max(1);
                    }
                    m[i].ready = tick.saturating_add(reload);
                    if let Some(cycle) = cannon && let Some(progress) = self.cannon_cycles.get_mut(&(u.id, i as u8)) {
                        progress.reset_at = (cycle.ready_idle_reset > 0).then(|| m[i].ready.saturating_add(cycle.ready_idle_reset - 1));
                    }
                }
                if let Some(at) = impact {
                    if self.ammunition.spend(u, def, w.ammunition_cost) {
                        let id = crate::specials::follows_artillery(db.profile()).then(|| {
                            self.next_shot += 1;
                            self.next_shot
                        });
                        specials.launch_stock_artillery(tick, u, w, at, id);
                        events.push(SimEvent::Fired { shooter: u.id, weapon: w.key, hardpoint: i as u8, target: Target::Point(at) });
                    }
                    continue;
                }
                for (t, muzzle) in first.into_iter().chain(targets) {
                    if !self.ammunition.spend(u, def, w.ammunition_cost) { break; }
                    if shift && let Some(node) = muzzle.index() {
                        self.shift_nodes.insert((u.id, i as u8), (w.key, node));
                    }
                    events.push(SimEvent::Fired {
                        shooter: u.id,
                        weapon: w.key,
                        hardpoint: i as u8,
                        target: Target::Entity(t.id),
                    });
                    // SIM-73, both off by default: the hit roll (one draw, only for a
                    // target that can be missed) and the target's own damage row.
                    // A chant does not change the hit roll (`HitModifier` has no effect in any game,
                    // read from the executable, static).
                    let features = db.weapon_features(w);
                    let interference = specials.auras(db, units, tick, t, teams)
                        .filter_map(|aura| match aura { Aura::Sensors { fraction } => Some(fraction), _ => None })
                        .max().unwrap_or(Fixed::ZERO);
                    let chance = if features.weapon_hit_roll {
                        // `engines_held` also counts Armada I's stasis hold, which the Armada II family
                        // gets only from a special whose ordnance has Armada I's stasis class; whether
                        // the original clears the engines flag there is not traced (todo).
                        let state = super::hit_roll::TargetState {
                            engines_online: !t.flags.contains(UnitFlags::ENGINES_OFF) && !specials.engines_held(t.id, tick),
                            derelict: subsystems.get(t.id).is_some_and(|r| r.derelict),
                        };
                        super::hit_roll::hit_chance(db, w, u, t, state)
                    } else {
                        (interference > Fixed::ZERO && t.stats.max_speed > Fixed::ZERO).then_some(Fixed::ONE)
                    };
                    let shot_nodes = |aim: Option<u16>| (muzzle.index().is_some() || aim.is_some()).then_some(SimEvent::ShotNodes {
                        shooter: u.id, weapon: w.key, hardpoint: i as u8, target: t.id, firing: muzzle.index(), aim,
                    });
                    if super::hit_roll::misses(db, w, chance, interference, enhancer, || draw(rng)) {
                        // A miss fires and does no damage: no shot is flown and no `Hit` is sent.
                        events.extend(shot_nodes(None));
                        continue;
                    }
                    // Armada II family: a craft's shot at a craft or station rolls its hit location
                    // now and carries it to the hit (static executable; `casualty::roll_at_fire`).
                    // The firing node is the one the shot leaves from (`fire_node`), and the shot
                    // aims at the rolled location's node nearest that (with no shooting craft,
                    // nearest the target's centre).
                    let rolled = (stock_upgrades && features.crew_loss_on_hit
                        && matches!(t.kind, EntityKind::Craft | EntityKind::Station))
                        .then(|| db.unit(t.def)).flatten()
                        .map(|victim| {
                            let firing = matches!(u.kind, EntityKind::Craft | EntityKind::Station)
                                .then(|| muzzle.at(u));
                            let row = subsystems.get(t.id).unwrap_or_default();
                            let at = super::casualty::roll_at_fire(db, Some((&*specials, tick)), firing, t, victim, &row, rng);
                            (at, super::casualty::aim_node(victim, at, t, firing.unwrap_or(t.pos)))
                        });
                    let aim = rolled.map(|(at, _)| at);
                    if let Some(at) = aim {
                        events.push(SimEvent::HitLocationRolled {
                            shooter: u.id, weapon: w.key, hardpoint: i as u8, target: t.id, location: at.index(),
                        });
                    }
                    events.extend(shot_nodes(rolled.and_then(|(_, node)| node)));
                    let base_damage = if features.weapon_target_damage { super::hit_roll::damage_for(db, w, t) } else { w.damage };
                    let team_damage = if stock_upgrades && (w.kind == WeaponKind::Projectile || lands_at_end(db.profile(), features, w)) {
                        Fixed::ONE
                    } else {
                        upgrades.multiplier(u.owner, Effect::WeaponDamage)
                    };
                    let damage = base_damage * team_damage * damage_factor;
                    let damage = match chant {
                        Some(sta_content::A2Effect::DeathChant { damage: factor, .. }) => damage * factor,
                        _ => damage,
                    };
                    if w.kind == WeaponKind::Projectile {
                        self.next_shot += 1;
                        let step = w.shot_speed / Fixed::from_int(TICK_HZ as i32);
                        let pose = turret.and_then(|mount| self.turret_angles.get(&(u.id, mount.slot)).copied());
                        let native = super::muzzle::native(def, i, u.pos, u.heading, pose)
                            .map(|at| (at, turret.is_some()));
                        let (pos, flight) = super::flight::launch(db, w, u, i, t, tick, native, muzzle);
                        self.shots.push(Shot {
                            id: self.next_shot,
                            shooter: u.id,
                            weapon: w.key,
                            target: t.id,
                            pos,
                            step,
                            damage,
                            flight,
                            location: aim,
                            aim_node: rolled.and_then(|(_, node)| node),
                        });
                    } else if lands_at_end(db.profile(), features, w) {
                        let (damage, a1_aim) = if armada1 {
                            let victim_def = db.unit(t.def);
                            let rolled = victim_def.filter(|def| features.crew_loss_on_hit && super::damage::a1_health(t, def, db));
                            let (damage, location) = if let Some(victim_def) = rolled {
                                let damage = super::casualty::varied(base_damage, w.damage_variance, rng) * damage_factor;
                                let location = super::casualty::a1_locate(t, victim_def, &subsystems.get(t.id).unwrap_or_default(), rng);
                                (damage, Some(location))
                            } else {
                                (damage, None)
                            };
                            (damage, super::a1_beam::BeamAim::new(u, def, i, t, victim_def, location))
                        } else {
                            (damage, None)
                        };
                        self.beams.push(Beam {
                            shooter: u.id,
                            weapon: w.key,
                            target: t.id,
                            ends: tick.saturating_add(w.duration),
                            damage,
                            range: w.range,
                            a1_aim,
                            location: aim,
                        });
                    } else {
                        let face = shield_facing(t, u.pos);
                        let multiplier = if stock_upgrades { team_damage } else { Fixed::ONE };
                        if let Some(rule) = ImpactRule::for_hit(multiplier, aim) {
                            impact_rules.push((events.len(), rule));
                        }
                        events.push(SimEvent::Hit {
                            target: t.id,
                            by: u.id,
                            weapon: w.key,
                            facing: face,
                            shield: Fixed::ZERO,
                            hull: damage,
                            at: t.pos,
                        });
                    }
                }
            }
        }
        impact_rules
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
                    // Armada II family: from a full cloak only a `cloakEnable` weapon may be
                    // switched on, unless a cloak enhancer covers the craft (read from the
                    // executable, static).
                    let barred = db.profile().is_armada2() && !self.pd.is_on(id, i)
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
    /// the target is not a valid one or no unit took the order.
    pub(crate) fn order_attack(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        player: PlayerId,
        ids: &[EntityId],
        target: EntityId,
    ) -> bool {
        if !units.get(target).is_some_and(|t| t.hull[1] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING)) {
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

    /// Whether `u` is the fire target of `t`: its ordered target or the one it holds, within
    /// its reach (Armada I).
    fn fires_at(&self, db: &ContentDb, t: &Entity, u: &Entity, alerts: &crate::alert::Alerts) -> bool {
        (self.attack.get(t.id) == Some(&u.id) || alerts.aim_of(t.id) == Some(u.id))
            && db.unit(t.def).and_then(|d| crate::movement::approach::attack_range(db, d)).is_some_and(|r| flat(t.pos, u.pos).1 <= r)
    }

    /// The target a mount of `u` shoots at, if any: the ordered one when it
    /// can be hit, else (when `opportunity`, the alert gate) the nearest enemy that can.
    #[allow(clippy::too_many_arguments)]
    fn pick<'a>(
        &self,
        db: &ContentDb,
        u: &Entity,
        range: Fixed,
        arc: ArcGate,
        // Whether a node of the mount can fire at the target (`fire_node`).
        clear: &dyn Fn(&Entity) -> bool,
        units: &'a Entities,
        teams: crate::relations::Diplomacy<'_>,
        perception: &Table<PlayerId>,
        seen: Option<&[EntityId]>,
        (switches, derelicts): (&crate::switches::SwitchTable, super::targeting::Derelicts<'_>),
        (opportunity, alerts): (Opportunity, &crate::alert::Alerts),
        masked: Option<&sta_content::WeaponDef>,
        primary_only: bool,
        // `(reach, best)` of an earlier mount of `u` this tick: the best-scoring candidate
        // depends on the unit and the reach only, not on the mount.
        scored: &mut Option<(Fixed, Option<EntityId>)>,
    ) -> Option<&'a Entity> {
        // A cloaked unit is only a target for mutual allies (SIM-63).
        let unseen = |t: &Entity| seen.is_none() && t.flags.contains(UnitFlags::CLOAKED) && !teams.confirmed_ally(t.owner, u.owner);
        // A craft fires its regular weapons at the target of its attack order whoever owns it or seems to,
        // without the `targetAllied...` keys (read from the executable, static; an own ship measured in stock
        // Armada II). A freighter has no such fire: its Mine attack keeps the keys.
        let commanded = |t: &Entity| self.attack.get(u.id) == Some(&t.id) && db.unit(u.def).is_some_and(|d| !d.miner);
        // SIM-73 `weapon_target_masks` (off by default): what this weapon may be fired at.
        let allowed = |t: &Entity| {
            masked.is_none_or(|w| {
                let perceived = perception.get(t.id).copied().unwrap_or(t.owner);
                let (me, them) = (Side::of(u, u.owner), Side::of(t, perceived));
                let stance = if teams.units_enemy(me, them) {
                    super::hit_roll::Stance::Enemy
                } else if teams.units_ally(me, them) && !commanded(t) {
                    super::hit_roll::Stance::Ally
                } else {
                    super::hit_roll::Stance::Neutral
                };
                super::hit_roll::can_target(db, w, u, t, stance)
            })
        };
        // Under the population rules no weapon fires at an unowned planet, also on an attack
        // order (measured, stock Armada II 1.1, with a mission-script order; a player's click
        // was not measured).
        let unowned_planet = |t: &Entity| {
            t.owner == crate::world::NEUTRAL && db.rules().population().is_some() && db.unit(t.def).is_some_and(|d| d.planet_role.is_some())
        };
        let hittable = |t: &Entity| {
            t.id != u.id
                && allowed(t)
                && !unowned_planet(t)
                && seen.is_none_or(|ids| ids.binary_search(&t.id).is_ok())
                && !unseen(t)
                && !self.screened(u.id, t.id)
                && t.hull[1] > Fixed::ZERO
                && !t.flags.contains(UnitFlags::DYING)
                && in_fire_reach(db, u, t, range)
                && arc.allows(u, t.pos)
                && clear(t)
        };
        // Armada II family: no regular fire at a target marked invalid for the unit's team, the
        // guard's and the ordered target included (read from the executable, static).
        let invalid = |t: &Entity| self.invalid_for(t.id, u.owner);
        if let Some(t) = self.guard_target(u.id).and_then(|t| units.get(t)).filter(|t| hittable(t) && !invalid(t)) {
            return Some(t);
        }
        if let Some(t) = self.ordered_target(u.id, opportunity).and_then(|t| units.get(t)) {
            if invalid(t) {
                return None;
            }
            // SIM-36: on Roots a weapon that cannot reach the ordered target
            // fires at another enemy in range (measured; stock does not).
            if hittable(t) || primary_only || !db.features().attack_opportunity_fire {
                return hittable(t).then_some(t);
            }
        }
        let ordered = self.ordered_target(u.id, opportunity);
        if !teams.is_seat(u.owner) || opportunity == Opportunity::No {
            return None;
        }
        // Armada I yellow (and a cloaked red) returns fire only.
        let returns = |t: &Entity| opportunity != Opportunity::Attackers || self.fires_at(db, t, u, alerts);
        // SIM-36 `target_score`: one target per craft, the best-scoring enemy
        // within its longest regular weapon range; this weapon fires at it
        // when it can (see `targeting`). Armada II family: the best-scoring enemy within the
        // scan radius, kept even out of reach, so a better target just out of reach holds fire
        // while a worse one sits in reach (read from the executable, static; not measured).
        if let Some(def) = db.unit(u.def).filter(|d| db.unit_features(d).target_score) {
            let reach = crate::movement::approach::attack_range(db, def).unwrap_or(range);
            let (reach, fire) = if db.profile().is_armada2() { (super::targeting::scan_radius(def, reach), false) } else { (reach, true) };
            let best = match *scored {
                Some((r, best)) if r == reach => best.and_then(|id| units.get(id)),
                _ => {
                    // A planet in the way does not count here: the best one is held, and the shot waits
                    // for a clear line (`clear`; Armada II family, read from the executable, static).
                    // The ordered target stays a candidate there (Roots, closing on it out of
                    // reach): when it scores best, the fire is held (read from the executable,
                    // static). Armada I and Native leave it out.
                    let left_out = |t: &Entity| !db.profile().is_armada2() && Some(t.id) == ordered;
                    let candidates = units.iter().filter(|t| !left_out(t) && super::targeting::candidate(db, u, t, teams, perception, seen, Some(switches), derelicts) && !self.screened(u.id, t.id) && returns(t) && !invalid(t));
                    let best = super::targeting::best(db, u, reach, fire, candidates);
                    *scored = Some((reach, best.map(|t| t.id)));
                    best
                }
            };
            return best.filter(|t| hittable(t));
        }
        let mut best: Option<(Fixed, &Entity)> = None;
        for t in units.iter() {
            let perceived = perception.get(t.id).copied().unwrap_or(t.owner);
            if !teams.units_enemy(Side::of(u, u.owner), Side::of(t, perceived)) || !hittable(t) || db.unit(t.def).is_some_and(|d| d.invalid_as_target || d.fleet_policy.ignored_target) || switches.blocked_for(t.id, u.owner) || derelicts.spares(db, u, t.id) || !returns(t) || invalid(t) {
                continue;
            }
            let d = flat(u.pos, t.pos).1;
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, t));
            }
        }
        best.map(|b| b.1)
    }
}

/// SIM-74 `crew_weapon_delay` (read from the stock Armada II executable, static; not
/// measured): a unit's reload multiplier from its crew status. At or below its race's
/// `crewYellowStatus` (engine default 0.5) a reload takes `weaponYellow` (3) times as long,
/// at or below `crewRedStatus` (0.25) `weaponRed` (9) times; above both, 1. The crew
/// status is crew over maximum, capped at 1. A unit without a crew maximum is never slowed.
pub(crate) fn crew_delay_factor(repair: sta_content::RaceRepair, crew: [Fixed; 2]) -> Fixed {
    let [now, max] = crew;
    if max <= Fixed::ZERO {
        return Fixed::ONE;
    }
    let fraction = Fixed::from_bits(((i128::from(now.to_bits().max(0)) << 32) / i128::from(max.to_bits())).min(1 << 32) as i64);
    let mut factor = Fixed::ONE;
    if fraction <= repair.crew_yellow_status.unwrap_or(Fixed::from_bits(1 << 31)) {
        factor = repair.weapon_yellow.unwrap_or(Fixed::from_int(3));
    }
    if fraction <= repair.crew_red_status.unwrap_or(Fixed::from_bits(1 << 30)) {
        factor = repair.weapon_red.unwrap_or(Fixed::from_int(9));
    }
    factor
}

impl crate::Sim {
    /// The units whose reloads [`crew_delay_factor`] slows, when any weapon has the switch.
    pub(crate) fn crew_weapon_delays(&self, db: &ContentDb) -> Vec<(EntityId, Fixed)> {
        if !db.features().crew_weapon_delay && !db.weapons().any(|w| db.weapon_features(w).crew_weapon_delay) {
            return Vec::new();
        }
        // Runs twice a tick over every crewed unit. A match has only a few races, and
        // `race_repair_of` allocates for each lookup, so each race's rules are looked up
        // once per call. The answer depends on the race string alone, so the memo is exact.
        let mut repairs: Vec<(&str, sta_content::RaceRepair)> = Vec::new();
        self.units
            .iter()
            .filter_map(|u| {
                let crew = u.crew?;
                // Every game slows only a class whose `crewCost` is not 0 (read from the
                // executables, static); Native keeps STA64's crew-maximum test alone.
                if db.profile() != sta_content::Profile::Native && db.unit(u.def).is_none_or(|d| d.crew == Fixed::ZERO) {
                    return None;
                }
                let race = self.unit_race(u.id).unwrap_or("");
                let repair = match repairs.iter().find(|(r, _)| *r == race) {
                    Some(&(_, repair)) => repair,
                    None => {
                        let repair = db.rules().race_repair_of(race).unwrap_or_default();
                        repairs.push((race, repair));
                        repair
                    }
                };
                let factor = crew_delay_factor(repair, crew);
                (factor != Fixed::ONE).then_some((u.id, factor))
            })
            .collect()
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
