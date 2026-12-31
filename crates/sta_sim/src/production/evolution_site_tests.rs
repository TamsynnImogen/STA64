//! A craft that turns into its station comes to the middle of its site past the craft that stand near it.

use std::sync::Arc;

use sta_content::{ContentDb, MoveStats, Profile, UnitDef};
use sta_core::{EntityId, Fixed, Vec3};

use super::tests::{build, game_with_content, key, spawn, v};
use crate::{Sim, WorldSource};

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// The hull circle of the craft and half the side of the station's box.
const CIRCLE: i32 = 100;
const HALF: i32 = 60;

/// `class_radius` is the craft's: `shieldPad` can leave next to nothing of it.
fn game(profile: Profile, class_radius: Fixed) -> Sim {
    game_with(profile, class_radius, CIRCLE, 12)
}

fn game_with(profile: Profile, class_radius: Fixed, circle: i32, build_ticks: u64) -> Sim {
    game_where(profile, class_radius, circle, build_ticks, |_| {})
}

fn game_where(profile: Profile, class_radius: Fixed, circle: i32, build_ticks: u64, station_has: impl Fn(&mut UnitDef)) -> Sim {
    let mut embryo = UnitDef::new("fx_embryo", "evolver");
    embryo.race = "fx".into();
    embryo.hull = Fixed::from_int(100);
    embryo.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
    embryo.radius = Fixed::from_int(circle);
    embryo.build_radius = class_radius;
    embryo.build.list = vec![sta_content::DefRef::new("fx_evolved_station")];
    let mut station = UnitDef::new("fx_evolved_station", "research");
    station.hull = Fixed::from_int(100);
    station.is_starbase = true; // an evolver places a site for such a product only
    station.build.ticks = build_ticks;
    station.radius = Fixed::from_int(HALF);
    station.build_radius = Fixed::from_int(HALF);
    station.launch = Some(sta_content::LaunchPoint {
        offset: (Fixed::ZERO, Fixed::ZERO), height: Fixed::ZERO, dir: (Fixed::ZERO, Fixed::ONE),
        clear: Fixed::from_int(HALF * 4 / 3), node: None,
    });
    station_has(&mut station);
    let db = ContentDb::builder().profile(profile).features(profile.features()).unit(embryo).unit(station).build().unwrap();
    game_with_content(Arc::new(db))
}

fn stations(sim: &Sim) -> Vec<Vec3> {
    let def = key(sim, "fx_evolved_station");
    sim.view().units.iter().filter(|u| u.def == def).map(|u| u.pos).collect()
}

/// Sends a craft from each of eight sides to a site whose middle lies within the circle of a parked one.
fn from_eight_sides(profile: Profile, class_radius: Fixed, beside: Vec3) {
    let site = v(0, 0);
    for (x, z) in [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)] {
        let mut sim = game(profile, class_radius);
        let parked = spawn(&mut sim, "fx_embryo", beside);
        let craft = spawn(&mut sim, "fx_embryo", v(x * 700, z * 700));
        assert!(build(&mut sim, craft, "fx_evolved_station", Some(site)), "{profile:?}: the site is free");
        for _ in 0..1200 {
            sim.step(&[]);
        }
        assert_eq!(stations(&sim), [site], "{profile:?} from {x},{z}");
        assert!(sim.unit(parked).is_some(), "{profile:?} from {x},{z}: the parked craft stays a craft");
    }
}

#[test]
fn a_parked_craft_does_not_hold_one_off_the_site_it_turns_into() {
    for profile in FAMILY {
        from_eight_sides(profile, Fixed::from_f64(0.1), v(HALF + 10, 0));
    }
}

/// Orders `craft` to the nearest place beside the site at the origin that the placement check allows, as a player would.
fn beside_the_origin(sim: &mut Sim, craft: EntityId) -> Vec3 {
    let place = (1..200).map(|n| v(n * 5, 0)).find(|&at| build(sim, craft, "fx_evolved_station", Some(at))).expect("a free place");
    assert!(place.x >= Fixed::from_int(HALF * 2), "the two boxes overlap at {place:?}");
    place
}

fn sorted_stations(sim: &Sim) -> Vec<Vec3> {
    let mut standing = stations(sim);
    standing.sort_by_key(|p| p.x);
    standing
}

#[test]
fn two_craft_do_not_turn_into_stations_inside_each_other() {
    let (first, inside) = (v(0, 0), v(HALF, 0));
    for profile in FAMILY {
        let mut sim = game(profile, Fixed::from_f64(0.1));
        let craft: [EntityId; 2] = [spawn(&mut sim, "fx_embryo", v(-600, 0)), spawn(&mut sim, "fx_embryo", v(700, 300))];
        assert!(build(&mut sim, craft[0], "fx_evolved_station", Some(first)), "{profile:?}");
        // On the way, while it turns and once it stands: the place inside it is refused.
        while stations(&sim).is_empty() {
            assert!(sim.clock < 1200, "{profile:?}: the first never stands");
            assert!(!build(&mut sim, craft[1], "fx_evolved_station", Some(inside)), "{profile:?} at {}", sim.clock);
        }
        assert!(!build(&mut sim, craft[1], "fx_evolved_station", Some(inside)), "{profile:?}: the site is built on");
        let next = beside_the_origin(&mut sim, craft[1]);
        for _ in 0..1200 {
            sim.step(&[]);
        }
        assert_eq!(sorted_stations(&sim), [first, next], "{profile:?}");
    }
}

#[test]
fn two_craft_sent_to_neighbouring_sites_at_once_both_get_there() {
    for profile in FAMILY {
        let mut sim = game(profile, Fixed::from_f64(0.1));
        let craft = [spawn(&mut sim, "fx_embryo", v(-600, 0)), spawn(&mut sim, "fx_embryo", v(-600, 300))];
        assert!(build(&mut sim, craft[0], "fx_evolved_station", Some(v(0, 0))), "{profile:?}");
        let next = beside_the_origin(&mut sim, craft[1]);
        for _ in 0..1500 {
            sim.step(&[]);
        }
        assert_eq!(sorted_stations(&sim), [v(0, 0), next], "{profile:?}");
    }
}

#[test]
fn a_craft_that_turns_for_long_does_not_hold_the_next_one_off() {
    for profile in FAMILY {
        let mut sim = game_with(profile, Fixed::from_f64(0.1), CIRCLE, 3000);
        let turning = spawn(&mut sim, "fx_embryo", v(0, 5));
        assert!(build(&mut sim, turning, "fx_evolved_station", Some(v(0, 0))), "{profile:?}");
        for _ in 0..100 {
            sim.step(&[]);
        }
        // From the far side: the one that stands fast lies exactly on the way.
        let craft = spawn(&mut sim, "fx_embryo", v(-700, 0));
        let next = beside_the_origin(&mut sim, craft);
        while sim.production.is_deploying(craft) {
            assert!(sim.clock < 2000, "{profile:?}: held off while the first one turns");
            assert_eq!(sim.unit(turning).map_or(v(0, 0), |u| u.pos), v(0, 0), "{profile:?}: it stands fast");
            sim.step(&[]);
        }
        for _ in 0..3100 {
            sim.step(&[]);
        }
        assert_eq!(sorted_stations(&sim), [v(0, 0), next], "{profile:?}");
    }
}

/// Sends a craft much wider than its station from each of eight sides to the nearest free place beside such a station.
/// `each` gets the sim and the place.
fn beside_a_station_from_eight_sides(circle: i32, station_has: impl Fn(&mut UnitDef), each: impl Fn(&Sim, Vec3)) {
    for profile in FAMILY {
        for (x, z) in [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)] {
            let mut sim = game_where(profile, Fixed::from_f64(0.1), circle, 12, &station_has);
            spawn(&mut sim, "fx_evolved_station", v(0, 0));
            let craft = spawn(&mut sim, "fx_embryo", v(x * 1200, z * 1200));
            let next = beside_the_origin(&mut sim, craft);
            assert!(next.x > Fixed::from_int(CIRCLE * 3 / 2), "{profile:?}: too near at {next:?}");
            each(&sim, next);
            for _ in 0..2000 {
                sim.step(&[]);
            }
            assert_eq!(sorted_stations(&sim), [v(0, 0), next], "{profile:?} from {x},{z}");
        }
    }
}

#[test]
fn a_site_is_free_only_where_a_station_leaves_the_craft_room_at_its_middle() {
    beside_a_station_from_eight_sides(CIRCLE * 2, |_| {}, |_, _| {});
}

/// The planner keeps goals out of the footprint box too, which can reach farther than the shape craft are pushed off.
/// Here it would hold the craft farther from the middle than where it starts to turn.
#[test]
fn a_craft_gets_to_its_site_beside_a_station_whose_footprint_is_wider_than_its_shape() {
    beside_a_station_from_eight_sides(CIRCLE * 8, |station| {
        let half = Fixed::from_int(150);
        station.repair_bounds = Some(sta_content::repair_geometry::RepairBounds {
            min: Vec3 { x: -half, y: -half, z: -half }, max: Vec3 { x: half, y: half, z: half },
        });
    }, |sim, next| {
        let station = key(sim, "fx_evolved_station");
        let footprint = super::site::oriented_station_bounds(sim.content.as_deref().unwrap(), station, v(0, 0), super::site::FORWARD).unwrap();
        let craft = sim.units.iter().find(|u| u.def == key(sim, "fx_embryo")).unwrap();
        let held_off = footprint.max.0 + sim.body_radius(craft.def) + crate::avoid::clearance_margin() - next.x;
        let starts = craft.stats.too_close_to_turn + crate::kinematics::arrive_distance();
        assert!(held_off > starts, "the footprint would hold the craft {held_off:?} off, it starts within {starts:?}");
    });
}

#[test]
fn an_asteroid_field_keeps_only_a_craft_that_turns_into_the_station_farther_off() {
    use super::site::{self, SiteError};
    use sta_content::{MapDepth, Region, RegionKind, RegionShape};
    for profile in FAMILY {
        let sim = game_with(profile, Fixed::from_f64(0.1), CIRCLE * 2, 12);
        let db = sim.content.as_deref().unwrap();
        let field = Region {
            kind: RegionKind::AsteroidField, odf: String::new(),
            shape: RegionShape::Sphere { centre: v(0, 0), radius: Fixed::from_int(50) },
        };
        let stands = |x: i32, builder: Option<&str>| {
            let mut candidate = site::candidate(db, key(&sim, "fx_evolved_station"), v(x, 0), site::FORWARD, MapDepth::Normal);
            if let Some(builder) = builder {
                candidate = candidate.for_builder(db, key(&sim, builder), v(x, 0));
            }
            site::check_candidate(None, candidate, site::region_obstacle(db, &field))
        };
        assert_eq!(stands(120, None), Ok(()), "{profile:?}");
        assert_eq!(stands(120, Some("fx_embryo")), Err(SiteError::Blocked), "{profile:?}");
        assert_eq!(stands(220, Some("fx_embryo")), Ok(()), "{profile:?}");
    }
}

/// A craft on its way to turn into its station keeps the room it needs to get there: what another builder puts up
/// beside its site leaves it that room.
#[test]
fn a_site_beside_one_a_craft_is_on_its_way_to_leaves_it_room() {
    for profile in FAMILY {
        let base = game(profile, Fixed::from_f64(0.1)).content.clone().unwrap();
        let mut builder = ContentDb::builder().profile(profile).features(profile.features());
        for unit in base.units() {
            builder = builder.unit(unit.clone());
        }
        // A small box that craft steer round from far off: 3/4 of its radius.
        let mut wide = UnitDef::new("fx_wide", "research");
        wide.radius = Fixed::from_int(200);
        wide.launch = base.unit(base.key("fx_evolved_station").unwrap()).unwrap().launch.clone();
        let db = Arc::new(builder.unit(wide).build().unwrap());
        let mut sim = game_with_content(Arc::clone(&db));
        let craft = spawn(&mut sim, "fx_embryo", v(-900, 0));
        assert!(build(&mut sim, craft, "fx_evolved_station", Some(v(0, 0))), "{profile:?}");
        let free = |x: i32| super::site::check_candidate(
            None,
            super::site::candidate(&db, db.key("fx_wide").unwrap(), v(x, 0), super::site::FORWARD, sta_content::MapDepth::Normal),
            sim.production.site_obstacles(&db, &sim.units, |_| false, [].iter(), &[], sta_content::MapDepth::Normal),
        ).is_ok();
        // The boxes and the starbase's buffer end 220 apart, the wide shape and the craft's room 150 + 75 + 12.
        assert!(!free(230), "{profile:?}: too near for the craft to come to its middle");
        assert!(free(240), "{profile:?}");
    }
}
