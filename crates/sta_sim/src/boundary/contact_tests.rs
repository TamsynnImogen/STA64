use sta_core::{Fixed, Vec3};

use super::{Leg, clear, contact, distance, legal_target, near_leg_keeps_clear, product, visible};
use crate::boundary::BoundaryVolume;
use crate::spatial::{Shape, Solid};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 {
        x: Fixed::from_int(x),
        y: Fixed::ZERO,
        z: Fixed::from_int(z),
    }
}

fn volume() -> BoundaryVolume {
    BoundaryVolume::new(
        v(-500, -500),
        v(500, 500),
        Fixed::from_int(100),
        Fixed::from_bits(429496736),
    )
    .unwrap()
}

fn body() -> Fixed {
    Fixed::from_int(75)
}

#[test]
fn legal_target_checks_volume_clearance_and_exact_short_segment() {
    let bounds = BoundaryVolume::new(v(-10, -10), v(10, 10), Fixed::ZERO, Fixed::ZERO).unwrap();
    let raw = |x, z| Vec3 {
        x: Fixed::from_bits(x),
        y: Fixed::ZERO,
        z: Fixed::from_bits(z),
    };
    let tiny = Shape::Solid(Solid::Sphere {
        centre: raw(-1, 2),
        radius: Fixed::from_bits(2),
    });
    assert!(legal_target(
        &bounds,
        raw(0, 0),
        raw(1, 1),
        Fixed::ZERO,
        &[tiny]
    ));
    assert!(!legal_target(
        &bounds,
        raw(-3, 2),
        raw(-1, 2),
        Fixed::ZERO,
        &[tiny]
    ));
    assert!(!legal_target(&bounds, v(0, 0), v(11, 0), Fixed::ZERO, &[]));
    assert!(legal_target(&bounds, v(11, 0), v(10, 0), Fixed::ZERO, &[]));
    assert!(!legal_target(&bounds, v(0, 0), v(0, 0), -Fixed::ONE, &[]));

    let crossing = Shape::Solid(Solid::Sphere {
        centre: v(0, 0),
        radius: Fixed::from_int(2),
    });
    assert!(!legal_target(
        &bounds,
        v(-5, 0),
        v(5, 0),
        Fixed::ZERO,
        &[crossing]
    ));
    assert!(legal_target(
        &bounds,
        v(0, 0),
        v(5, 0),
        Fixed::ZERO,
        &[crossing]
    ));
}

#[test]
fn sphere_contacts_recover_near_every_comparison_border_without_clipping_into_blocker() {
    let bounds = volume();
    let radius = body();
    let margin = Fixed::from_int(12);
    for (centre, origin, desired) in [
        (v(350, 0), v(350, -300), v(467, 0)),
        (v(-350, 0), v(-350, -300), v(-467, 0)),
        (v(0, 350), v(-300, 350), v(0, 467)),
        (v(0, -350), v(-300, -350), v(0, -467)),
        (v(350, 350), v(0, 0), v(467, 467)),
    ] {
        let blocker = Shape::Solid(Solid::Sphere {
            centre,
            radius: Fixed::from_int(30),
        });
        let result = contact(
            &bounds,
            origin,
            desired,
            &blocker,
            radius,
            margin,
            &[blocker],
        )
        .unwrap();
        assert!(!bounds.check(result, false).outside);
        assert!(legal_target(&bounds, origin, result, radius, &[blocker]));
        assert_ne!(result, bounds.check(desired, true).position);
    }
}

#[test]
fn contact_checks_blocker_even_when_omitted_and_chooses_reachable_box_face() {
    let bounds = volume();
    let wall = Shape::Solid(Solid::Box {
        min: v(350, -40),
        max: v(390, 40),
    });
    let result = contact(
        &bounds,
        v(200, 0),
        v(467, 0),
        &wall,
        body(),
        Fixed::from_int(12),
        &[],
    );
    assert_eq!(result, Some(v(263, 0)));
    assert!(legal_target(
        &bounds,
        v(200, 0),
        result.unwrap(),
        body(),
        &[wall]
    ));

    let separating = Shape::Solid(Solid::Box {
        min: v(-50, -500),
        max: v(50, 500),
    });
    let opposite = contact(
        &bounds,
        v(-300, 0),
        v(137, 0),
        &separating,
        body(),
        Fixed::from_int(12),
        &[],
    );
    assert_eq!(opposite, Some(v(-137, 0)));
}

#[test]
fn contacts_respect_other_solids_and_circle_intersections_when_cardinals_are_outside() {
    let bounds = volume();
    let centre = Shape::Solid(Solid::Sphere {
        centre: v(350, 0),
        radius: Fixed::from_int(30),
    });
    let blockers = [
        centre,
        Shape::Solid(Solid::Sphere {
            centre: v(350, -200),
            radius: Fixed::from_int(30),
        }),
        Shape::Solid(Solid::Sphere {
            centre: v(350, 200),
            radius: Fixed::from_int(30),
        }),
    ];
    let selected = contact(
        &bounds,
        v(0, 0),
        v(467, 0),
        &centre,
        body(),
        Fixed::from_int(12),
        &blockers,
    );
    assert_eq!(selected, Some(v(233, 0)));
    assert!(legal_target(
        &bounds,
        v(0, 0),
        selected.unwrap(),
        body(),
        &blockers
    ));

    let large = Shape::Solid(Solid::Sphere {
        centre: v(0, 0),
        radius: Fixed::from_int(400),
    });
    let corner = contact(
        &bounds,
        v(-400, -400),
        v(487, 0),
        &large,
        body(),
        Fixed::from_int(12),
        &[large],
    )
    .unwrap();
    assert!(corner.x.abs() == Fixed::from_int(400) || corner.z.abs() == Fixed::from_int(400));
    assert!(legal_target(
        &bounds,
        v(-400, -400),
        corner,
        body(),
        &[large]
    ));

    let covered = Shape::Solid(Solid::Sphere {
        centre: v(0, 0),
        radius: Fixed::from_int(1000),
    });
    assert_eq!(
        contact(
            &bounds,
            v(0, 0),
            v(1087, 0),
            &covered,
            body(),
            Fixed::from_int(12),
            &[covered]
        ),
        None
    );
}

#[test]
fn selected_contact_uses_projected_desired_y_and_stable_candidate_order() {
    let bounds = BoundaryVolume::new(
        Vec3 {
            y: Fixed::from_int(-500),
            ..v(-500, -500)
        },
        Vec3 {
            y: Fixed::from_int(500),
            ..v(500, 500)
        },
        Fixed::from_int(100),
        Fixed::from_bits(429496736),
    )
    .unwrap();
    let sphere = Shape::Solid(Solid::Sphere {
        centre: v(0, 0),
        radius: Fixed::from_int(10),
    });
    let desired = Vec3 {
        y: Fixed::from_int(600),
        ..v(0, 0)
    };
    let chosen = contact(
        &bounds,
        v(0, 0),
        desired,
        &sphere,
        Fixed::ZERO,
        Fixed::ZERO,
        &[],
    )
    .unwrap();
    assert_eq!(
        chosen,
        Vec3 {
            y: Fixed::from_int(500),
            ..v(-10, 0)
        }
    );
    assert!(legal_target(
        &bounds,
        v(0, 0),
        chosen,
        Fixed::ZERO,
        &[sphere]
    ));
}

#[test]
fn invalid_or_unprovable_geometry_returns_none_without_panicking() {
    let bounds = volume();
    let sphere = Shape::Solid(Solid::Sphere {
        centre: v(0, 0),
        radius: Fixed::from_int(10),
    });
    assert_eq!(
        contact(
            &bounds,
            v(0, 0),
            v(20, 0),
            &sphere,
            -Fixed::ONE,
            Fixed::ZERO,
            &[]
        ),
        None
    );
    assert_eq!(
        contact(
            &bounds,
            v(0, 0),
            v(20, 0),
            &sphere,
            Fixed::ZERO,
            -Fixed::ONE,
            &[]
        ),
        None
    );
    assert_eq!(
        contact(
            &bounds,
            v(0, 0),
            v(20, 0),
            &sphere,
            Fixed::from_bits(i64::MAX),
            Fixed::ONE,
            &[]
        ),
        None
    );
    let reversed = Shape::Solid(Solid::Box {
        min: v(5, 5),
        max: v(-5, -5),
    });
    assert_eq!(
        contact(
            &bounds,
            v(0, 0),
            v(20, 0),
            &reversed,
            Fixed::ZERO,
            Fixed::ZERO,
            &[]
        ),
        None
    );
    assert!(!legal_target(
        &bounds,
        v(0, 0),
        v(20, 0),
        Fixed::ZERO,
        &[reversed]
    ));
}

#[test]
fn exact_products_and_distance_keys_cover_widest_raw_values() {
    assert_eq!(product(u128::MAX, u128::MAX), (u128::MAX - 1, 1));
    let min = Vec3 {
        x: Fixed::from_bits(i64::MIN),
        y: Fixed::ZERO,
        z: Fixed::from_bits(i64::MIN),
    };
    let max = Vec3 {
        x: Fixed::from_bits(i64::MAX),
        y: Fixed::ZERO,
        z: Fixed::from_bits(i64::MAX),
    };
    assert!(distance(min, max).0);
}

/// The shortcut for far solids only ever answers where the checked tests answer true:
/// random legs round random spheres, boxes and ellipses, near and far, a few touching.
#[test]
fn a_solid_far_from_the_leg_is_one_the_checked_tests_pass() {
    let mut s = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move |m: u64| {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 20) % m
    };
    let point = |next: &mut dyn FnMut(u64) -> u64| Vec3 {
        x: Fixed::from_bits(((next(4000) as i64 - 2000) << 32) + next(1 << 32) as i64),
        y: Fixed::ZERO,
        z: Fixed::from_bits(((next(4000) as i64 - 2000) << 32) - next(1 << 32) as i64),
    };
    let (mut far, mut near) = (0, 0);
    for _ in 0..200_000 {
        let (a, b) = (point(&mut next), point(&mut next));
        let c = point(&mut next);
        let solid = if next(3) == 0 {
            let d = point(&mut next);
            Shape::Solid(Solid::Box { min: Vec3 { x: c.x.min(d.x), y: Fixed::ZERO, z: c.z.min(d.z) }, max: Vec3 { x: c.x.max(d.x), y: Fixed::ZERO, z: c.z.max(d.z) } })
        } else if next(3) == 0 {
            let semi = |v: u64| Fixed::from_bits((v + (1 << 32)) as i64);
            let k = Fixed::ONE / Fixed::from_int(5);
            Shape::Ellipse(crate::spatial::Ellipse { centre: c, radii: (semi(next(800 << 32)), semi(next(800 << 32))), heading: (k * Fixed::from_int(3), k * Fixed::from_int(4)) })
        } else {
            Shape::Solid(Solid::Sphere { centre: c, radius: Fixed::from_bits(next(800 << 32) as i64) })
        };
        let radius = Fixed::from_bits(next(200 << 32) as i64);
        if Leg::new(a, b, radius).is_some_and(|leg| leg.far(&solid)) {
            far += 1;
            assert!(clear(b, &solid, radius) && visible(a, b, &solid, radius), "{a:?} -> {b:?} by {solid:?} at {radius:?}");
            assert!(near_leg_keeps_clear(a, b, &solid, radius), "{a:?} -> {b:?} by {solid:?} at {radius:?}");
        } else {
            near += 1;
        }
    }
    assert!(far > 10_000 && near > 10_000, "both kinds tried: {far} far, {near} near");
}

/// A station's shield outline: a fast leg through it stops at the outline grown by the body,
/// legs past it are free, and a checked contact round it lies on its contact line.
#[test]
fn legs_and_contacts_follow_an_ellipse() {
    use crate::spatial::Ellipse;
    let outline = Shape::Ellipse(Ellipse { centre: v(50, 0), radii: (Fixed::from_int(200), Fixed::from_int(80)), heading: (Fixed::ZERO, Fixed::ONE) });
    let radius = Fixed::from_int(20);
    let stop = super::stop_at_solid(v(-450, 0), v(450, 0), &outline, radius).expect("stopped");
    assert!((stop.x - Fixed::from_int(-170)).abs() < Fixed::from_f64(0.001) && stop.z == Fixed::ZERO, "{stop:?}");
    // Through the minor side, past the end of the major axis, and along it outside.
    assert!(super::stop_at_solid(v(50, -450), v(50, 450), &outline, radius).is_some_and(|p| (p.z + Fixed::from_int(100)).abs() < Fixed::from_f64(0.001)));
    assert_eq!(super::stop_at_solid(v(-450, 120), v(450, 120), &outline, radius), None);
    assert_eq!(super::stop_at_solid(v(300, -450), v(300, 450), &outline, radius), None);
    // The circle round the centre that holds the outline grown by the body would block this.
    assert!(clear(v(200, 90), &outline, radius) && visible(v(200, 90), v(450, 90), &outline, radius));
    assert!(!clear(v(240, 0), &outline, radius));
    let bounds = volume();
    let point = contact(&bounds, v(-450, 10), v(50, 10), &outline, radius, Fixed::ZERO, &[outline]).expect("a contact");
    // On the contact line: the outline's own distance in its direction plus the body.
    let (x, z) = ((point.x - Fixed::from_int(50)).to_f32() as f64, point.z.to_f32() as f64);
    #[allow(clippy::disallowed_methods)] // the reference distance in floats
    let (d, outline_at) = {
        let d = (x * x + z * z).sqrt();
        (d, 1.0 / ((x / d / 200.0).powi(2) + (z / d / 80.0).powi(2)).sqrt())
    };
    assert!((d - outline_at - 20.0).abs() < 0.01 && clear(point, &outline, radius), "{point:?}");
}

/// A body that touches an outline can stand inside the outline grown by its radius. A leg that leads away from the centre
/// there may still graze the contact region: it is not clear then.
#[test]
fn a_leg_from_a_touching_body_is_clear_only_outside_the_contact_region() {
    use crate::spatial::{Ellipse, push_from_ellipse};
    let ellipse = Ellipse { centre: v(0, 0), radii: (Fixed::from_int(38), Fixed::from_int(113)), heading: (Fixed::ZERO, Fixed::ONE) };
    let (outline, radius) = (Shape::Ellipse(ellipse), Fixed::from_int(31));
    let (mut grazing, mut free) = (0, 0);
    let round = [(1, 9), (3, 9), (5, 9), (8, 9), (9, 8), (9, 5), (9, 3), (9, 1)];
    for (x, z) in round.into_iter().flat_map(|(x, z)| [(x, z), (-x, z), (x, -z), (-x, -z)]) {
        let near = v(x, z);
        let (dx, dz) = push_from_ellipse(near, radius + Fixed::from_f64(0.001), &ellipse);
        let from = Vec3 { x: near.x + dx, y: near.y, z: near.z + dz };
        assert!(clear(from, &outline, radius), "{from:?} touches");
        for (tx, tz) in round.into_iter().flat_map(|(x, z)| [(x, z), (-x, z), (x, -z), (-x, -z)]) {
            let to = Vec3 { x: from.x + Fixed::from_int(tx * 20), y: from.y, z: from.z + Fixed::from_int(tz * 20) };
            if !clear(to, &outline, radius) {
                continue;
            }
            let on_way = |k: i32| Vec3 { x: from.x + (to.x - from.x) * Fixed::from_int(k) / Fixed::from_int(90), y: from.y, z: from.z + (to.z - from.z) * Fixed::from_int(k) / Fixed::from_int(90) };
            // Deeper than a leg can dip between two of its samples.
            let deep = (1..90).any(|k| !clear(on_way(k), &outline, radius - Fixed::from_f64(0.05)));
            let seen = visible(from, to, &outline, radius);
            assert!(!(seen && deep), "from {from:?} to {to:?}");
            (grazing, free) = (grazing + i32::from(deep), free + i32::from(seen));
        }
    }
    assert!(grazing > 0 && free > 0, "{grazing} blocked, {free} free");
}
