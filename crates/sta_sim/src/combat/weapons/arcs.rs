//! Fire arcs and facings: the arc gate of a mount, turrets, and which side of a ship a shot strikes.

use super::*;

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
pub(in crate::combat) struct ArcGate {
    legacy: Option<FireArc>,
    pub(super) custom: Option<sta_content::fire_arcs::CustomArc>,
    /// Traverse limits in radians in the same hull-local frame as the arc.
    traverse: Option<[[Fixed; 2]; 2]>,
    /// The Armada II family: the hardpoint arc takes the engines' test ([`in_cone`]).
    cone: bool,
    /// The hardpoint arc is asked of a shot at a unit alone, not of one at a point.
    units_only: bool,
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
    pub(in crate::combat) fn for_mount(db: &ContentDb, weapon: &sta_content::WeaponDef, legacy: Option<FireArc>) -> Self {
        Self {
            legacy,
            custom: weapon.custom_arc.filter(|_| db.rules().custom_fire_arcs()),
            traverse: None,
            cone: match db.profile() {
                // Read from the executables, static.
                Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
                // Not established.
                Profile::Sta1Classic => false,
                // Ours.
                Profile::Native => false,
            },
            units_only: match db.profile() {
                // Read from the executables, static.
                Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
                // Ours.
                Profile::Native => false,
            },
            rear: weapon.rear_arc,
            world_axis: false,
        }
    }

    /// The gate of a mount on a unit of definition `unit`: [`for_mount`](Self::for_mount) with
    /// the Armada II family's facing rule for units with no movement control.
    pub(in crate::combat) fn for_unit_mount(db: &ContentDb, unit: &sta_content::UnitDef, weapon: &sta_content::WeaponDef, legacy: Option<FireArc>) -> Self {
        let mut gate = Self::for_mount(db, weapon, legacy);
        gate.world_axis = gate.cone && !unit.movement_control;
        gate
    }

    /// This gate with a turret's traverse limits, in degrees.
    pub(in crate::combat) fn with_traverse(mut self, yaw: [Fixed; 2], pitch: [Fixed; 2]) -> Self {
        self.traverse = Some([yaw.map(radians), pitch.map(radians)]);
        self
    }

    pub(in crate::combat) fn allows(self, owner: &Entity, target: Vec3) -> bool {
        self.arc_allows(owner, target) && self.traverse_allows(owner, target)
    }

    /// [`allows`](Self::allows) for fire at a point: the original engines test no hardpoint
    /// arc there (read from the executables, static); a turret's traverse still holds, and
    /// Native keeps its arcs.
    pub(in crate::combat) fn allows_point(self, owner: &Entity, at: Vec3) -> bool {
        (self.units_only && self.custom.is_none() || self.arc_allows(owner, at)) && self.traverse_allows(owner, at)
    }

    fn arc_allows(self, owner: &Entity, target: Vec3) -> bool {
        if let Some(arc) = self.custom {
            return arc.allows(owner.heading, owner.pos, target);
        }
        match self.legacy {
            Some(arc) if self.cone => {
                let facing = if self.world_axis { (Fixed::ZERO, Fixed::ONE) } else { crate::kinematics::borg::leading_side(owner) };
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
pub(super) fn projectile_facing(units: &Entities, target: &Entity, shot: &Shot) -> u8 {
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

impl Weapons {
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

    pub(super) fn aim_turret(&mut self, unit: &Entity, mount: &sta_content::def::TurretMount, target: Option<&Entity>) -> bool {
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
}
