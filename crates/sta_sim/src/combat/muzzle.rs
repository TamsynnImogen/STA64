//! Weapon origins derived from authoritative unit and turret poses.

use sta_content::{ContentDb, Profile, UnitDef, native_muzzle::Axis};
use sta_core::{EntityId, Fixed, Vec3};

use crate::WorldView;

pub(super) fn native(
    unit: &UnitDef,
    slot: usize,
    at: Vec3,
    heading: (Fixed, Fixed),
    angles: Option<[Fixed; 2]>,
) -> Option<Vec3> {
    let i = unit.native_muzzles.binary_search_by_key(&slot, |muzzle| muzzle.slot).ok()?;
    let muzzle = &unit.native_muzzles[i];
    let mut point = muzzle.at;
    let [yaw, pitch] = angles.unwrap_or_default();
    for parent in &muzzle.parents {
        if let Some((axis, [sx, sy, sz])) = parent.pivot {
            let Vec3 { x, y, z } = point;
            let [x, y, z] = [x * sx, y * sy, z * sz];
            let (cos, sin) = crate::kinematics::rotate_by((Fixed::ONE, Fixed::ZERO), match axis {
                Axis::Yaw => yaw,
                Axis::Pitch => pitch,
            });
            point = match axis {
                Axis::Yaw => Vec3 { x: cos * x + sin * z, y, z: cos * z - sin * x },
                Axis::Pitch => Vec3 { x, y: cos * y + sin * z, z: cos * z - sin * y },
            };
        }
        let [i, j, k] = parent.basis;
        let Vec3 { x, y, z } = point;
        point = Vec3 {
            x: parent.at.x + x * i.x + y * j.x + z * k.x,
            y: parent.at.y + x * i.y + y * j.y + z * k.y,
            z: parent.at.z + x * i.z + y * j.z + z * k.z,
        };
    }
    let scale = unit.scale;
    let offset = crate::group::rotate_offset(
        Vec3 { x: point.x * scale, y: point.y * scale, z: point.z * scale },
        heading,
    );
    Some(Vec3 { x: at.x + offset.x, y: at.y + offset.y, z: at.z + offset.z })
}

/// The same native muzzle calculation used at projectile launch, using the
/// published simulation pose for this tick. Render effects can share it.
pub fn in_view(db: &ContentDb, view: &WorldView, shooter: EntityId, slot: u8) -> Option<Vec3> {
    match db.profile() {
        // Ours.
        Profile::Native => {}
        // The drawing finds the original's firing node itself.
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => return None,
    }
    let unit = view.unit(shooter)?;
    let def = db.unit(unit.def)?;
    let angles = &view.appearance.turret_angles;
    let pose = angles.binary_search_by_key(&(shooter, slot), |row| row.0).ok().map(|i| angles[i].1);
    native(def, usize::from(slot), unit.pos, unit.heading, pose)
}
