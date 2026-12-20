//! Launch points (SIM-16): a finished unit appears at its builder's launch
//! hardpoint, faces out, and, with no rally order, drives out of the builder's
//! clear circle. The hardpoint comes from the builder's def
//! ([`LaunchPoint`](sta_content::LaunchPoint), read by `sta_content::launch`);
//! a builder without one keeps the old behaviour (centre, own heading).

use sta_content::{ContentDb, Fixed, Profile, UnitDef, Vec3};

/// Margin past the clear circle, units.
const MARGIN: i32 = 20;

/// Where a new unit appears, which way it faces, and the first point it
/// drives to so that it is clear of the builder.
pub(super) struct Launch {
    pub pos: Vec3,
    pub heading: (Fixed, Fixed),
    pub exit: Option<Vec3>,
}

/// Local `(x, z)` (+z ahead) turned to world by the builder's heading.
pub(super) fn turn(h: (Fixed, Fixed), v: (Fixed, Fixed)) -> (Fixed, Fixed) {
    (v.0 * h.1 + v.1 * h.0, v.1 * h.1 - v.0 * h.0)
}

pub(super) fn place(builder: &UnitDef, pos: Vec3, heading: (Fixed, Fixed)) -> Launch {
    let Some(l) = &builder.launch else {
        return Launch {
            pos,
            heading,
            exit: None,
        };
    };
    let (ox, oz) = turn(heading, l.offset);
    let dir = turn(heading, l.dir);
    let at = Vec3 {
        x: pos.x + ox,
        y: pos.y,
        z: pos.z + oz,
    };
    // Distance t along `dir` from the hardpoint to the circle of radius
    // `clear + MARGIN`: |o + t d| = R, with |d| = 1.
    let r = l.clear + Fixed::from_int(MARGIN);
    let b = ox * dir.0 + oz * dir.1;
    let disc = r * r - (ox * ox + oz * oz) + b * b;
    let t = if disc > Fixed::ZERO {
        disc.sqrt() - b
    } else {
        Fixed::ZERO
    };
    let t = if t > Fixed::ZERO { t } else { Fixed::ZERO };
    let exit = Vec3 {
        x: at.x + dir.0 * t,
        y: at.y,
        z: at.z + dir.1 * t,
    };
    Launch {
        pos: at,
        heading: dir,
        exit: Some(exit),
    }
}

fn height(builder: &UnitDef) -> Fixed {
    builder.launch.as_ref().map_or(Fixed::ZERO, |p| p.height)
}

/// Where `builder`'s product appears. Armada I puts it at the build node,
/// height included, and it leaves towards a goal on the builder's own level
/// (measured on the original). The Armada II family builds it at the node's whole
/// world position, height included (read from the executables and the Fleet
/// Operations hooks, static; the hooks move only a construction rig's station), and
/// STA64 leads it out level with the node (the original's exit leg follows the node's
/// own axis, a follow-up). Native keeps the builder's level.
pub(super) fn from_yard(db: &ContentDb, builder: &UnitDef, pos: Vec3, heading: (Fixed, Fixed)) -> Launch {
    let mut out = place(builder, pos, heading);
    if db.profile() == Profile::Sta1Classic {
        out.pos.y = out.pos.y + height(builder);
    } else if db.profile().is_armada2() {
        let height = height(builder);
        out.pos.y = out.pos.y + height;
        if let Some(exit) = &mut out.exit {
            exit.y = exit.y + height;
        }
    }
    out
}

/// A portal occupies the full build hardpoint, including its height.
pub(super) fn through_wormhole(builder: &UnitDef, pos: Vec3, heading: (Fixed, Fixed)) -> Launch {
    let mut out = place(builder, pos, heading);
    let height = height(builder);
    out.pos.y = out.pos.y + height;
    if let Some(exit) = &mut out.exit {
        exit.y = exit.y + height;
    }
    out
}

/// Armada II's default rally uses the construction matrix's horizontal forward
/// axis and the station's bounding sphere (read from the executable, static).
/// If the point would leave the terrain's x (or z) range, that axis component is
/// negated and the point taken again, with no clamp: a reversed point that is
/// still outside stays there (read from the executable, static; every Armada II
/// engine and the Roots executable run the same routine).
pub(super) fn default_rally(
    builder: &UnitDef,
    pos: Vec3,
    dir: (Fixed, Fixed),
    bounds: Option<(Vec3, Vec3)>,
) -> Option<Vec3> {
    if builder.radius <= Fixed::ZERO {
        return None;
    }
    let norm_sq = dir.0 * dir.0 + dir.1 * dir.1;
    let (x, z) = if norm_sq < Fixed::from_f64(0.001) {
        (Fixed::ONE, Fixed::ZERO)
    } else {
        let norm = norm_sq.sqrt();
        (dir.0 / norm, dir.1 / norm)
    };
    let distance = builder.radius * Fixed::from_int(3);
    let (dx, dz) = (distance * x, distance * z);
    let reflect = |at: Fixed, delta: Fixed, low: Fixed, high: Fixed| {
        let ahead = at + delta;
        if ahead < low || ahead > high {
            at - delta
        } else {
            ahead
        }
    };
    let (x, z) = bounds.map_or((pos.x + dx, pos.z + dz), |(low, high)| {
        (reflect(pos.x, dx, low.x, high.x), reflect(pos.z, dz, low.z, high.z))
    });
    Some(Vec3 { x, y: pos.y, z })
}

/// Whether `p` is outside the circle `l` leaves around a builder at `at`.
#[cfg(test)]
pub(super) fn is_clear(builder: &UnitDef, at: Vec3, p: Vec3) -> bool {
    let Some(l) = &builder.launch else {
        return true;
    };
    let (dx, dz) = (p.x - at.x, p.z - at.z);
    (dx * dx + dz * dz).sqrt() >= l.clear
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::LaunchPoint;

    fn n(v: i32) -> Fixed {
        Fixed::from_int(v)
    }

    fn yard() -> UnitDef {
        let mut d = UnitDef::new("y", "shipyard");
        d.launch = Some(LaunchPoint {
            offset: (n(10), n(0)),
            height: Fixed::ZERO,
            dir: (n(0), n(1)),
            clear: n(100),
            node: Some("hp99".into()),
        });
        d
    }

    #[test]
    fn no_launch_point_is_the_old_behaviour() {
        let d = UnitDef::new("y", "shipyard");
        let at = Vec3 {
            x: n(5),
            y: n(0),
            z: n(7),
        };
        let l = place(&d, at, (n(1), n(0)));
        assert_eq!((l.pos, l.heading, l.exit), (at, (n(1), n(0)), None));
    }

    #[test]
    fn offset_and_direction_follow_the_builder_heading() {
        let d = yard();
        let at = Vec3 {
            x: n(0),
            y: n(0),
            z: n(0),
        };
        let a = place(&d, at, (n(0), n(1)));
        assert_eq!((a.pos.x, a.pos.z, a.heading), (n(10), n(0), (n(0), n(1))));
        // Turned a quarter: local +x becomes world -z, local +z becomes +x.
        let b = place(&d, at, (n(1), n(0)));
        assert_eq!((b.pos.x, b.pos.z, b.heading), (n(0), n(-10), (n(1), n(0))));
    }

    #[test]
    fn the_exit_is_clear_of_the_builder() {
        let d = yard();
        let at = Vec3 {
            x: n(30),
            y: n(0),
            z: n(-40),
        };
        let l = place(&d, at, (n(0), n(1)));
        assert!(is_clear(&d, at, l.exit.unwrap()));
        assert!(!is_clear(&d, at, l.pos));
    }

    #[test]
    fn armada_i_starts_at_the_node_height_and_leaves_towards_the_builders_level() {
        let mut d = yard();
        d.launch.as_mut().unwrap().height = n(17);
        let at = Vec3 { x: n(30), y: n(5), z: n(-40) };
        let of = |profile| {
            let db = ContentDb::builder().profile(profile).build().unwrap();
            from_yard(&db, &d, at, (n(0), n(1)))
        };
        let a1 = of(Profile::Sta1Classic);
        assert_eq!((a1.pos.y, a1.exit.unwrap().y), (n(22), n(5)));
        assert_eq!(of(Profile::Native).pos.y, n(5));
    }

    /// The Armada II family builds the unit at the node's height, above or below the yard, and
    /// leads it out at that height (read from the executables and hooks, static). Invented values.
    #[test]
    fn the_armada_ii_family_starts_at_the_node_height() {
        let mut d = yard();
        let at = Vec3 { x: n(30), y: n(5), z: n(-40) };
        for (node, want) in [(-30, -25), (17, 22)] {
            d.launch.as_mut().unwrap().height = n(node);
            for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
                let db = ContentDb::builder().profile(profile).build().unwrap();
                let out = from_yard(&db, &d, at, (n(0), n(1)));
                assert_eq!((out.pos.y, out.exit.unwrap().y), (n(want), n(want)), "{profile:?} node {node}");
            }
        }
    }

    #[test]
    fn default_rally_uses_three_radii_and_turns_inward_at_an_edge() {
        let mut d = yard();
        d.radius = n(100);
        let pos = Vec3 { x: n(450), y: n(13), z: n(0) };
        let low = Vec3 { x: n(-500), y: n(-100), z: n(-500) };
        let high = Vec3 { x: n(500), y: n(100), z: n(500) };
        let bounds = Some((low, high));
        assert_eq!(default_rally(&d, pos, (n(1), n(0)), bounds), Some(Vec3 { x: n(150), ..pos }));
        assert_eq!(default_rally(&d, pos, (n(0), n(1)), bounds), Some(Vec3 { z: n(300), ..pos }));
    }

    #[test]
    fn a_reversed_default_rally_is_not_clamped_to_the_map() {
        let mut d = yard();
        d.radius = n(200);
        let pos = Vec3 { x: n(450), y: n(0), z: n(0) };
        let bounds = Some((Vec3 { x: n(-500), y: n(-100), z: n(-500) }, Vec3 { x: n(500), y: n(100), z: n(500) }));
        // Ahead (x = 1050) leaves the map; the reversed point (x = -150) is inside.
        assert_eq!(default_rally(&d, pos, (n(1), n(0)), bounds), Some(Vec3 { x: n(-150), ..pos }));
        // Ahead (z = 600) and reversed (z = -600) both leave it: the reversed point stays outside.
        assert_eq!(default_rally(&d, pos, (n(0), n(1)), bounds), Some(Vec3 { z: n(-600), ..pos }));
    }
}
