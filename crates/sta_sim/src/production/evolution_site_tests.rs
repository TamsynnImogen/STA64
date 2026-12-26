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
    let mut embryo = UnitDef::new("fx_embryo", "evolver");
    embryo.race = "fx".into();
    embryo.hull = Fixed::from_int(100);
    embryo.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
    embryo.radius = Fixed::from_int(CIRCLE);
    embryo.build_radius = class_radius;
    embryo.build.list = vec![sta_content::DefRef::new("fx_evolved_station")];
    let mut station = UnitDef::new("fx_evolved_station", "research");
    station.hull = Fixed::from_int(100);
    station.is_starbase = true; // an evolver places a site for such a product only
    station.build.ticks = 12;
    station.radius = Fixed::from_int(HALF);
    station.build_radius = Fixed::from_int(HALF);
    station.launch = Some(sta_content::LaunchPoint {
        offset: (Fixed::ZERO, Fixed::ZERO), height: Fixed::ZERO, dir: (Fixed::ZERO, Fixed::ONE),
        clear: Fixed::from_int(HALF * 4 / 3), node: None,
    });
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
    let place = (1..80).map(|n| v(n * 5, 0)).find(|&at| build(sim, craft, "fx_evolved_station", Some(at))).expect("a free place");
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
