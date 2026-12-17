//! Objects whose class sets `moveBelowCombatArea` are placed at `y = -distanceBelowGrid` (Armada II
//! family); a positive `distanceBelowGrid` alone, Roots' AI tag, never sinks anything. Invented
//! names and values.

use std::sync::Arc;

use sta_content::{ContentDb, MoveStats, Profile, UnitDef};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};

use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::Sim;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: n(y), z: n(z) }
}

/// A class of `class` label with the given flag and depth.
fn def(odf: &str, class: &str, flag: Option<bool>, depth: Option<i32>) -> UnitDef {
    let mut d = UnitDef::new(odf, class);
    d.hull = n(100);
    if class != "blackhole_obj" {
        d.movement = MoveStats::from_f32(60.0, 1.0, 1.0, 1.0, 1.0);
    }
    d.stats.move_below_combat_area = flag;
    d.stats.distance_below_grid = depth.map(n);
    if class == "blackhole_obj" {
        d.black_hole = Some(sta_content::def::BlackHoleDef { radius: n(100), event_radius: n(10), force: n(50) });
    }
    d
}

fn sim_with(profile: Profile, units: Vec<UnitDef>) -> (Sim, Arc<ContentDb>) {
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for u in units {
        b = b.unit(u);
    }
    let db = Arc::new(b.build().unwrap());
    let sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "st".into(), control: Control::Idle }],
        options: GameOptions::default(),
    });
    (sim, db)
}

fn height_of(sim: &mut Sim, db: &ContentDb, odf: &str, y: i32) -> Fixed {
    let heading = (Fixed::ZERO, Fixed::ONE);
    let id = sim.spawn_def(db.key(odf).unwrap(), PlayerId::BENCH, at(10, y, 20), heading).unwrap();
    let pos = sim.unit(id).unwrap().pos;
    assert_eq!((pos.x, pos.z), (n(10), n(20)));
    pos.y
}

fn units() -> Vec<UnitDef> {
    vec![
        def("hole", "blackhole_obj", None, Some(70)),
        def("hole_off", "blackhole_obj", Some(false), Some(70)),
        def("hole_bare", "blackhole_obj", None, None),
        def("moon", "scrap_obj", None, Some(70)),
        def("gate", "wormhole_obj", None, Some(40)),
        def("tagged_craft", "craft", None, Some(50)),
        def("tagged_station", "starbase", Some(false), Some(50)),
        def("flagged", "craft", Some(true), Some(30)),
        def("flagged_up", "craft", Some(true), Some(-25)),
    ]
}

#[test]
fn the_armada_two_family_places_flagged_classes_at_minus_their_depth() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, db) = sim_with(profile, units());
        // The given height is discarded.
        assert_eq!(height_of(&mut sim, &db, "hole", 0), n(-70), "{profile:?}");
        assert_eq!(height_of(&mut sim, &db, "hole", 500), n(-70), "{profile:?}");
        assert_eq!(height_of(&mut sim, &db, "flagged", 0), n(-30), "{profile:?}");
        // A negative depth raises the object.
        assert_eq!(height_of(&mut sim, &db, "flagged_up", 0), n(25), "{profile:?}");
        // No depth: the plane.
        assert_eq!(height_of(&mut sim, &db, "hole_bare", 40), n(0), "{profile:?}");
        // The flag off in the file wins over the black hole default.
        assert_eq!(height_of(&mut sim, &db, "hole_off", 40), n(40), "{profile:?}");
        // Moons and wormholes default to off, whatever their depth.
        assert_eq!(height_of(&mut sim, &db, "moon", 40), n(40), "{profile:?}");
        assert_eq!(height_of(&mut sim, &db, "gate", 40), n(40), "{profile:?}");
    }
}

/// Roots gives many craft and stations a positive `distanceBelowGrid` as an AI tag: none sinks.
#[test]
fn a_positive_depth_without_the_flag_never_sinks_a_craft() {
    for profile in Profile::ALL {
        let (mut sim, db) = sim_with(profile, units());
        assert_eq!(height_of(&mut sim, &db, "tagged_craft", 15), n(15), "{profile:?}");
        assert_eq!(height_of(&mut sim, &db, "tagged_station", 15), n(15), "{profile:?}");
    }
}

#[test]
fn armada_one_keeps_the_given_height() {
    let (mut sim, db) = sim_with(Profile::Sta1Classic, units());
    assert_eq!(height_of(&mut sim, &db, "hole", 0), n(0));
    assert_eq!(height_of(&mut sim, &db, "flagged", 0), n(0));
}

/// The sunk hole pulls in three dimensions: a drifting craft at the hole's x and z, on the plane, falls.
#[test]
fn a_sunk_black_hole_pulls_a_craft_on_the_plane_downward() {
    let drift = |depth: Option<i32>| {
        let (mut sim, db) = sim_with(Profile::Sta2Classic, vec![
            def("well", "blackhole_obj", None, depth),
            def("craft", "craft", None, None),
        ]);
        let heading = (Fixed::ZERO, Fixed::ONE);
        sim.spawn_def(db.key("well").unwrap(), PlayerId::BENCH, Vec3::ZERO, heading).unwrap();
        let ship = sim.spawn_def(db.key("craft").unwrap(), PlayerId(1), at(60, 0, 0), heading).unwrap();
        let u = sim.units.get_mut(ship).unwrap();
        u.flags = u.flags.with(UnitFlags::ENGINES_OFF, true);
        for _ in 0..4 {
            sim.step_black_holes();
        }
        sim.unit(ship).unwrap().pos
    };
    assert_eq!(drift(None).y, n(0), "a hole on the plane has no vertical pull on the plane");
    let sunk = drift(Some(70));
    assert!(sunk.y < n(0) && sunk.x < n(60), "{sunk:?}");
}
