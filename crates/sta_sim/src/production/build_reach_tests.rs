//! How near its site a builder begins, in each game.

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, MoveStats, Profile, UnitDef};
use sta_core::{EntityId, Fixed, TICK_HZ, Vec3};

use super::tests::{build, game_with_content, key, spawn, v};
use crate::{Sim, WorldSource};

const FIXED_REACH: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// `turn`: how fast the builders turn. `stop`: their `tooCloseToTurn`.
fn game(profile: Profile, turn: f32, stop: i32, class: Option<i32>) -> Sim {
    let builder = |odf: &str, label: &str, product: &str| {
        let mut def = UnitDef::new(odf, label);
        def.race = "fx".into();
        def.hull = Fixed::from_int(100);
        def.radius = Fixed::from_int(20);
        def.movement = MoveStats { too_close_to_turn: Fixed::from_int(stop), ..MoveStats::from_f32(100.0, 1.0, turn, 1.0, 1.0) };
        def.stats.avoidance_class = class;
        def.build.list = vec![DefRef::new(product)];
        def
    };
    let station = |odf: &str, label: &str| {
        let mut def = UnitDef::new(odf, label);
        def.hull = Fixed::from_int(100);
        def.radius = Fixed::from_int(60);
        def.build.ticks = 12;
        def
    };
    let mut evolved = station("fx_evolved", "research");
    evolved.is_starbase = true; // an evolver places a site for such a product only
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(builder("fx_rig", "constructionrig", "fx_yard"))
        .unit(builder("fx_embryo", "evolver", "fx_evolved"))
        .unit(station("fx_yard", "shipyard"))
        .unit(evolved);
    game_with_content(Arc::new(db.build().unwrap()))
}

/// A builder at rest, sent to build at the origin from `left` before the point it has to come to, and its first tick.
fn sent(sim: &mut Sim, odf: &str, product: &str, left: i32) -> EntityId {
    let id = spawn(sim, odf, v(5000, 5000));
    let db = sim.content().unwrap().clone();
    let ring = if odf == "fx_embryo" { Fixed::ZERO } else { super::stand_ring(&db, &sim.units, key(sim, product), id) };
    sim.units.get_mut(id).unwrap().pos = Vec3 { x: ring + Fixed::from_int(left), ..Vec3::ZERO };
    assert!(build(sim, id, product, Some(Vec3::ZERO)), "{odf} from {left}");
    id
}

/// Whether a construction rig (else a craft that turns into its station) begins at once from `left`.
fn begins(profile: Profile, rig: bool, class: Option<i32>, left: i32) -> bool {
    // Turns on the spot and stops on its point, so nothing but the game's own reach lets it begin far out.
    let mut sim = game(profile, 100.0, 5, class);
    let (odf, product) = if rig { ("fx_rig", "fx_yard") } else { ("fx_embryo", "fx_evolved") };
    let id = sent(&mut sim, odf, product, left);
    !sim.production.is_deploying(id)
}

#[test]
fn a_rig_begins_at_its_games_distance_from_its_place_beside_the_site() {
    for profile in FIXED_REACH {
        let (near, far) = if profile == Profile::Fo4 { (145, 155) } else { (13, 18) };
        assert!(begins(profile, true, None, near), "{profile:?}");
        assert!(!begins(profile, true, None, far), "{profile:?}");
    }
}

#[test]
fn a_craft_that_turns_into_its_station_comes_nearer_in_roots() {
    for profile in FIXED_REACH {
        let (near, far) = if profile == Profile::Fo4 { (8, 12) } else { (13, 18) };
        assert!(begins(profile, false, None, near), "{profile:?}");
        assert!(!begins(profile, false, None, far), "{profile:?}");
    }
}

#[test]
fn one_avoidance_class_lets_a_roots_rig_build_from_anywhere() {
    for profile in Profile::ALL {
        assert_eq!(begins(profile, true, Some(99), 4000), profile == Profile::Fo4, "{profile:?}");
        assert!(!begins(profile, true, Some(98), 4000), "{profile:?}");
    }
    assert!(!begins(Profile::Fo4, false, Some(99), 12), "it has to come to its site");
}

/// Within its `tooCloseToTurn` a builder begins once it has nearly stopped.
#[test]
fn a_builder_beside_its_place_begins_only_when_it_is_slow() {
    for profile in FIXED_REACH {
        let mut sim = game(profile, 100.0, 40, None);
        // An evolver, whose reach is the short one in every game.
        let id = sent(&mut sim, "fx_embryo", "fx_evolved", 200);
        let deploy = *sim.production.deploys.get(id).unwrap();
        let db = sim.content().unwrap().clone();
        for (speed, begins) in [(3, false), (2, true)] {
            let u = sim.units.get_mut(id).unwrap();
            (u.pos, u.speed) = (v(35, 0), Fixed::from_int(speed));
            assert_eq!(super::within_build_reach(&db, &sim.units, id, &deploy), begins, "{profile:?} at {speed}");
        }
    }
}

/// The height counts for the game's distance, and not for a builder whose steering has ended its way.
#[test]
fn a_builder_that_comes_no_nearer_begins_from_where_it_stands() {
    for profile in FIXED_REACH {
        // Turns so wide that it can count on no less than 129 of its point.
        let mut sim = game(profile, 0.1, 5, None);
        let id = sent(&mut sim, "fx_rig", "fx_yard", 400);
        let deploy = *sim.production.deploys.get(id).unwrap();
        let db = sim.content().unwrap().clone();
        let ring = super::stand_ring(&db, &sim.units, deploy.def, id);
        let u = sim.units.get_mut(id).unwrap();
        (u.pos, u.speed) = (Vec3 { x: ring + Fixed::from_int(100), y: Fixed::from_int(200), z: Fixed::ZERO }, Fixed::from_int(4));
        let target = u.target;
        assert!(target.is_some());
        assert!(!super::within_build_reach(&db, &sim.units, id, &deploy), "{profile:?}: still on its way");
        // Still rolling: the planner would end its order in the same tick. Or standing.
        for (target, speed) in [(None, 4), (target, 0)] {
            let u = sim.units.get_mut(id).unwrap();
            (u.target, u.speed) = (target, Fixed::from_int(speed));
            assert!(super::within_build_reach(&db, &sim.units, id, &deploy), "{profile:?}, speed {speed}: it would stand for good");
        }
    }
}

/// Whether a `product` stands within `seconds`.
fn builds_within(sim: &mut Sim, product: &str, seconds: u64) -> bool {
    let product = key(sim, product);
    (0..seconds * u64::from(TICK_HZ)).any(|_| {
        sim.step(&[]);
        sim.view().units.iter().any(|u| u.def == product)
    })
}

/// A slow turn with a small `pathLeadDistance`: the rig halts before its place, which it cannot turn to, and builds
/// long before the stuck-order watch would end its order.
#[test]
fn a_rig_that_halts_before_its_place_builds() {
    for profile in FIXED_REACH {
        let mut sim = game(profile, 0.1, 12, None);
        let id = spawn(&mut sim, "fx_rig", Vec3::ZERO);
        let stats = &mut sim.units.get_mut(id).unwrap().stats;
        (stats.max_speed, stats.combat_speed) = (Fixed::from_int(80), Fixed::from_int(80));
        stats.path_lead = Fixed::from_f64(5.5);
        assert!(build(&mut sim, id, "fx_yard", Some(v(130, 0))));
        assert!(builds_within(&mut sim, "fx_yard", 45), "{profile:?}");
    }
}

/// A rig on its own site flies out to its place beside it first, where that is farther than its game's reach.
#[test]
fn a_rig_on_its_site_gets_out_of_the_way() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let mut sim = game(profile, 1.0, 25, None);
        let id = spawn(&mut sim, "fx_rig", Vec3::ZERO);
        assert!(build(&mut sim, id, "fx_yard", Some(Vec3::ZERO)));
        assert!(sim.production.is_deploying(id), "{profile:?}");
        assert!(builds_within(&mut sim, "fx_yard", 45), "{profile:?}");
    }
}

/// Sites ahead, abeam and behind, near and far, for builders that turn well and badly.
#[test]
fn every_builder_gets_to_build() {
    for profile in Profile::ALL {
        for turn in [0.3, 1.0, 5.0] {
            for (odf, product) in [("fx_rig", "fx_yard"), ("fx_embryo", "fx_evolved")] {
                for (x, z) in [(0, 150), (0, 900), (200, 0), (900, 0), (0, -200), (0, -900)] {
                    let mut sim = game(profile, turn, 25, None);
                    let id = spawn(&mut sim, odf, Vec3::ZERO);
                    assert!(build(&mut sim, id, product, Some(v(x, z))));
                    assert!(builds_within(&mut sim, product, 90), "{profile:?}, turn {turn}, {odf} to {x},{z}");
                }
            }
        }
    }
}
