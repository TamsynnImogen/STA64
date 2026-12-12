//! Build sites: the one rule that says whether a structure may stand at a
//! point. `Sim::apply` checks it for a construction rig's `Order::Build`, and
//! the game's placement ghost calls it with the same inputs, so what the
//! ghost shows and what the sim accepts cannot differ.
//!
//! STA64 rule: a site is blocked by any other
//! object under the footprint, own or foreign ships included, and by the
//! edge of the map; the builder itself is ignored. Stations with a usable model box
//! use its horizontal bounds and margins under the stock Armada II and
//! rotation rules. The fallback footprint is a square derived from the unit's model ([`UnitDef::launch`](sta_content::UnitDef) `clear`,
//! the loosest circle round the model), taken at three quarters since a
//! bounding circle is looser than the hull. Positive-area overlap is refused;
//! exact edge contact is permitted. This is STA64's declared placement rule,
//! not a claim of measured native touching behavior.

use sta_content::ContentDb;
use sta_core::{ContentKey, Fixed, Vec3};

/// Shared XZ bounds for build admission and the displayed footprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Bounds {
    pub min: (Fixed, Fixed),
    pub max: (Fixed, Fixed),
}

impl Bounds {
    pub fn centered(at: Vec3, half_x: Fixed, half_z: Fixed) -> Self {
        let offset = |c: Fixed, h: Fixed, add: bool| {
            Fixed::from_bits(if add {
                c.to_bits().saturating_add(h.to_bits())
            } else {
                c.to_bits().saturating_sub(h.to_bits())
            })
        };
        Self {
            min: (offset(at.x, half_x, false), offset(at.z, half_z, false)),
            max: (offset(at.x, half_x, true), offset(at.z, half_z, true)),
        }
    }

    pub fn overlaps(self, other: Self) -> bool {
        self.min.0 < other.max.0
            && other.min.0 < self.max.0
            && self.min.1 < other.max.1
            && other.min.1 < self.max.1
    }
}

/// Footprint radius used when a def has no model-derived one, units.
pub const DEFAULT_FOOTPRINT: i32 = 50;

/// Why a site is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteError {
    /// The footprint reaches past the playable volume.
    OffMap,
    /// Another object stands under the footprint.
    Blocked,
}

/// Footprint radius of `def`, units.
pub fn footprint(db: &ContentDb, def: ContentKey) -> Fixed {
    let r = db
        .unit(def)
        .and_then(|d| d.launch.as_ref())
        .map(|l| l.clear)
        .filter(|c| *c > Fixed::ZERO)
        .unwrap_or(Fixed::from_int(DEFAULT_FOOTPRINT));
    r * Fixed::from_int(3) / Fixed::from_int(4)
}

/// Physical map bodies keep their existing typed extent. A resource volume
/// without a model uses the same 100-unit extent as the existing field display.
pub fn obstacle_radius(db: &ContentDb, def: ContentKey) -> Fixed {
    let Some(unit) = db.unit(def) else {
        return footprint(db, def);
    };
    match crate::world::EntityKind::of_def(unit) {
        crate::world::EntityKind::Resource if unit.radius <= Fixed::ZERO => Fixed::from_int(100),
        crate::world::EntityKind::Resource | crate::world::EntityKind::Prop
            if unit.radius > Fixed::ZERO =>
        {
            unit.radius
        }
        _ => footprint(db, def),
    }
}

pub const FORWARD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

pub fn cardinal_heading(turns: u8) -> (Fixed, Fixed) {
    match turns {
        1 => (Fixed::ONE, Fixed::ZERO),
        2 => (Fixed::ZERO, -Fixed::ONE),
        3 => (-Fixed::ONE, Fixed::ZERO),
        _ => FORWARD,
    }
}

/// The ordinary rig path owns the station's pose. Orbital structures retain their planet bearing.
pub fn can_rotate(db: &ContentDb, builder: ContentKey, product: ContentKey) -> bool {
    db.unit(builder).zip(db.unit(product)).is_some_and(|(builder, product)| {
        (db.rules().a2fo_station_rotation() || db.unit_features(product).station_rotation)
            && crate::world::EntityKind::build_requires_site(builder, product)
            && !builder.is_evolver()
            && crate::world::EntityKind::of_def(product) == crate::world::EntityKind::Station
            && !super::orbit::is_orbital(product)
    })
}

/// Stock Armada II uses a fixed box. Rotation-enabled stations turn their
/// asymmetric margins around the model origin along with the box.
pub fn oriented_station_bounds(db: &ContentDb, def: ContentKey, at: Vec3, heading: (Fixed, Fixed)) -> Option<Bounds> {
    let unit = db.unit(def)?;
    let rotates = db.rules().a2fo_station_rotation();
    if (!rotates && db.profile() != sta_content::Profile::Sta2Classic)
        || crate::world::EntityKind::of_def(unit) != crate::world::EntityKind::Station
        || super::orbit::is_orbital(unit)
    {
        return None;
    }
    let bounds = unit.repair_bounds?;
    let scaled = |p| sta_content::repair_geometry::scale_position(p, unit.scale);
    let min = scaled(bounds.min);
    let max = scaled(bounds.max);
    let (turns, [west, south, east, north]) = if rotates {
        let turns = (0..4).find(|&turns| cardinal_heading(turns) == heading)?;
        (turns, unit.station_placement_margins())
    } else {
        (0, unit.stock_placement_margins())
    };
    let add = |a: Fixed, b: Fixed| Fixed::from_bits(a.to_bits().saturating_add(b.to_bits()));
    let subtract = |a: Fixed, b: Fixed| Fixed::from_bits(a.to_bits().saturating_sub(b.to_bits()));
    let neg = |a: Fixed| subtract(Fixed::ZERO, a);
    let (x0, z0, x1, z1) = (subtract(min.x, west), subtract(min.z, south), add(max.x, east), add(max.z, north));
    if x0 >= x1 || z0 >= z1 {
        return None;
    }
    let (x0, z0, x1, z1) = match turns {
        1 => (z0, neg(x1), z1, neg(x0)),
        2 => (neg(x1), neg(z1), neg(x0), neg(z0)),
        3 => (neg(z1), x0, neg(z0), x1),
        _ => (x0, z0, x1, z1),
    };
    Some(Bounds { min: (add(at.x, x0), add(at.z, z0)), max: (add(at.x, x1), add(at.z, z1)) })
}

pub fn placement_bounds(db: &ContentDb, def: ContentKey, at: Vec3, heading: (Fixed, Fixed)) -> Bounds {
    oriented_station_bounds(db, def, at, heading).unwrap_or_else(|| unit_bounds(db, def, at))
}

pub fn unit_bounds(db: &ContentDb, def: ContentKey, at: Vec3) -> Bounds {
    let r = obstacle_radius(db, def);
    Bounds::centered(at, r, r)
}

/// A station may omit its permanent footprint. Other map bodies still have physical extent.
pub fn obstacle_bounds(db: &ContentDb, def: ContentKey, at: Vec3) -> Option<Bounds> {
    oriented_obstacle_bounds(db, def, at, FORWARD)
}

pub fn oriented_obstacle_bounds(db: &ContentDb, def: ContentKey, at: Vec3, heading: (Fixed, Fixed)) -> Option<Bounds> {
    let unit = db.unit(def)?;
    if unit.fleet_policy.no_footprint && crate::world::EntityKind::of_def(unit) == crate::world::EntityKind::Station {
        return None;
    }
    Some(placement_bounds(db, def, at, heading))
}

pub fn region_bounds(region: &sta_content::Region) -> Option<Bounds> {
    use sta_content::RegionShape;
    match region.shape {
        RegionShape::Sphere { centre, radius } if radius > Fixed::ZERO => {
            Some(Bounds::centered(centre, radius, radius))
        }
        RegionShape::Box { min, max } if min.x < max.x && min.z < max.z => Some(Bounds {
            min: (min.x, min.z),
            max: (max.x, max.z),
        }),
        _ => None,
    }
}

/// A straight deployment leg intersects a station's navigation body. A rig
/// touching a station may leave it on a leg pointing away from the station.
pub fn station_blocks_approach(from: Vec3, to: Vec3, station: Vec3, station_radius: Fixed, builder_radius: Fixed) -> bool {
    if station_radius <= Fixed::ZERO { return false; }
    let whole = |v: Fixed| i128::from(v.to_bits() >> 32);
    let dx = |p: Vec3| whole(p.x) - whole(from.x);
    let dz = |p: Vec3| whole(p.z) - whole(from.z);
    if dx(to) * dx(station) + dz(to) * dz(station) <= 0 { return false; }
    let radius = (station_radius + builder_radius) * Fixed::from_f64(0.75) + Fixed::from_int(6);
    crate::nav::segment_near(from, to, station, radius)
}

/// Shared rectangle intersection test. The grid's outer border is clipped to
/// these exact bounds; cell spacing is presentation only.
pub fn check_bounds(
    bounds: Option<&(Vec3, Vec3)>,
    candidate: Bounds,
    others: impl IntoIterator<Item = Bounds>,
) -> Result<(), SiteError> {
    if let Some((lo, hi)) = bounds
        && (candidate.min.0 < lo.x
            || candidate.max.0 > hi.x
            || candidate.min.1 < lo.z
            || candidate.max.1 > hi.z)
    {
        return Err(SiteError::OffMap);
    }
    if others.into_iter().any(|other| candidate.overlaps(other)) {
        return Err(SiteError::Blocked);
    }
    Ok(())
}

/// Whether `what` may stand at `at`. `bounds` is the map's playable volume
/// (`None`: unbounded); `others` are the obstacles as `(position, footprint)`,
/// with the builder and anything that does not block (shots) already left
/// out. Only X and Z count.
pub fn check_site(
    db: &ContentDb,
    bounds: Option<&(Vec3, Vec3)>,
    what: ContentKey,
    at: Vec3,
    others: impl IntoIterator<Item = (Vec3, Fixed)>,
) -> Result<(), SiteError> {
    check_bounds(
        bounds,
        placement_bounds(db, what, at, FORWARD),
        others.into_iter().map(|(p, r)| Bounds::centered(p, r, r)),
    )
}

/// The obstacles in a view, for callers outside the sim (the placement
/// ghost): every unit with a content def except `ignore`. Additional pending
/// deploys and typed regions are supplied by the live placement adapter.
pub fn view_obstacles(
    db: &ContentDb,
    view: &crate::WorldView,
    ignore: Option<sta_core::EntityId>,
) -> Vec<(Vec3, Fixed)> {
    view.units
        .iter()
        .filter(|u| Some(u.id) != ignore)
        .filter(|u| obstacle_bounds(db, u.def, u.pos).is_some())
        .map(|u| (u.pos, obstacle_radius(db, u.def)))
        .chain(view.retained_footprints.iter().map(|r| {
            let two = Fixed::from_int(2);
            (Vec3 { x: r.min.0 + (r.max.0 - r.min.0) / two, y: Fixed::ZERO, z: r.min.1 + (r.max.1 - r.min.1) / two },
                (r.max.0 - r.min.0) / two)
        }))
        .collect()
}
