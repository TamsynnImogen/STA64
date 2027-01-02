//! The Armada II family's three site layers (#1768): the map edge and the
//! station grid widened by `footprintBuffer`, the object test without it,
//! starbases left to the grid, and the side buffers per game. Invented boxes.

use super::*;
use sta_content::{MapDepth, Profile};
use site::{Bounds, Obstacle, SiteError, candidate, check_candidate, obstacle};

/// Stations from ODF text, each with a model box of x -50..50, z -50..50.
fn stations(profile: Profile, odfs: &[(&str, &str)]) -> ContentDb {
    let names: Vec<String> = odfs.iter().map(|(name, _)| (*name).into()).collect();
    let (content, _) = sta_content::odf::load_with(profile, &Default::default(), &names, &mut |name, version| {
        (version == 0).then(|| odfs.iter().find(|(n, _)| {
            let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
            name.strip_suffix(".odf").unwrap_or(name).eq_ignore_ascii_case(n)
        }).map(|(_, text)| (*text).to_owned())).flatten()
    })
    .unwrap();
    let mut builder = ContentDb::builder().profile(profile);
    for unit in content.units() {
        let mut unit = unit.clone();
        unit.hull = Fixed::from_int(100);
        unit.scale = Fixed::ONE;
        unit.repair_bounds = Some(sta_content::repair_geometry::RepairBounds { min: v(-50, -50), max: v(50, 50) });
        builder = builder.unit(unit);
    }
    builder.build().unwrap()
}

fn with_edge_buffer(db: ContentDb, margin: i32) -> ContentDb {
    let mut rules = db.rules().clone();
    rules.cfg.map_edge_buffer = Some(Fixed::from_int(margin));
    db.with_rules(rules)
}

fn rotating(db: ContentDb) -> ContentDb {
    let rules = db.rules().clone().with_a2fo_station_rotation(true);
    db.with_rules(rules)
}

/// Whether `what` may stand at `at` next to `others` already standing, on an unbounded map.
fn place(db: &ContentDb, what: &str, at: Vec3, others: &[(&str, Vec3)]) -> Result<(), SiteError> {
    let others: Vec<Obstacle> = others.iter().filter_map(|(name, pos)| obstacle(db, db.key(name).unwrap(), *pos, site::FORWARD, MapDepth::Normal)).collect();
    check_candidate(None, candidate(db, db.key(what).unwrap(), at, site::FORWARD, MapDepth::Normal), others)
}

fn yard(buffer: i32) -> String {
    format!("classLabel = \"shipyard\"\nfootprintBuffer = {buffer}\n")
}

#[test]
fn station_grid_spaces_stations_by_both_footprint_buffers() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let (bare, padded) = (yard(0), yard(50));
        let db = stations(profile, &[("bare", &bare), ("padded", &padded)]);
        // Boxes 100 wide: centres 100 apart touch exactly.
        assert_eq!(place(&db, "bare", v(100, 0), &[("bare", v(0, 0))]), Ok(()), "{profile:?}");
        assert_eq!(place(&db, "padded", v(199, 0), &[("padded", v(0, 0))]), Err(SiteError::Blocked), "{profile:?}");
        assert_eq!(place(&db, "padded", v(200, 0), &[("padded", v(0, 0))]), Ok(()), "{profile:?}");
        // A station without a buffer registers no grid cells; the new one's buffer still reaches them.
        assert_eq!(place(&db, "padded", v(149, 0), &[("bare", v(0, 0))]), Ok(()), "{profile:?}");
        assert_eq!(place(&db, "bare", v(149, 0), &[("padded", v(0, 0))]), Err(SiteError::Blocked), "{profile:?}");
    }
}

#[test]
fn object_test_ignores_the_footprint_buffer() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let (bare, padded) = (yard(0), yard(50));
        let db = stations(profile, &[("bare", &bare), ("padded", &padded)]);
        // A ship's square of half-width 10 whose edge is `d` from the box edge blocks iff d < 10.
        let ship = |d: i32| Obstacle::from(Bounds::centered(v(50 + d, 0), Fixed::from_int(10), Fixed::from_int(10)));
        for name in ["bare", "padded"] {
            let at = candidate(&db, db.key(name).unwrap(), v(0, 0), site::FORWARD, MapDepth::Normal);
            assert_eq!(check_candidate(None, at, [ship(9)]), Err(SiteError::Blocked), "{profile:?} {name}");
            assert_eq!(check_candidate(None, at, [ship(10)]), Ok(()), "{profile:?} {name}");
        }
    }
}

/// [`stations`] with one class's hull radius, class radius and the centre of its shape set.
fn shaped(profile: Profile, name: &str, odfs: &[(&str, &str)], (hull, class): (i32, i32), centre: Vec3) -> ContentDb {
    let mut builder = ContentDb::builder().profile(profile);
    for unit in stations(profile, odfs).units() {
        let mut unit = unit.clone();
        if unit.odf == name {
            (unit.radius, unit.build_radius) = (Fixed::from_int(hull), Fixed::from_int(class));
            unit.shield_geometry = Some(sta_content::def::ShieldGeometry { centre, axes: Vec3::from_f32([50.0, 10.0, 50.0]) });
        }
        builder = builder.unit(unit);
    }
    builder.build().unwrap()
}

/// An orbital station is in the way of a site as any other object is, by the square of its class radius.
#[test]
fn an_orbital_station_blocks_by_the_square_of_its_class_radius() {
    let bare = yard(0) + "southBuffer = 0\nenginesHitPoints = 0\n";
    let base = shaped(Profile::Sta2Classic, "old", &[("old", &bare), ("bare", &bare)], (20, 80), v(0, 0));
    let mut old = base.unit(base.key("old").unwrap()).unwrap().clone();
    old.orbit_time = Some(Fixed::from_int(120));
    let bare = base.unit(base.key("bare").unwrap()).unwrap().clone();
    let db = ContentDb::builder().profile(Profile::Sta2Classic).unit(old).unit(bare).build().unwrap();
    assert!(crate::production::orbit::is_orbital(db.unit(db.key("old").unwrap()).unwrap()));
    assert_eq!(place(&db, "bare", v(130, 0), &[("old", v(0, 0))]), Ok(()));
    assert_eq!(place(&db, "bare", v(129, 0), &[("old", v(0, 0))]), Err(SiteError::Blocked));
}

/// The object layer keeps a site off an existing station by the square of its class radius round the centre of its
/// shape, not by its box; the grid still takes the box. Read from the executable, static.
#[test]
fn an_existing_object_blocks_by_the_square_of_its_class_radius() {
    // Roots has a `southBuffer` of its own. The Fleet Operations games pass over a station with engine hit points.
    let bare = yard(0) + "southBuffer = 0\nenginesHitPoints = 0\n";
    let odfs = [("old", bare.as_str()), ("bare", bare.as_str())];
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        // The new yard's box reaches 50 from its centre. The old one's square, above and below its own box.
        for (hull, class) in [(20, 80), (90, 40)] {
            let db = shaped(profile, "old", &odfs, (hull, class), v(30, 0));
            let (east, west, north) = (30 + class + 50, 30 - class - 50, class + 50);
            for (free, taken) in [(v(east, 0), v(east - 1, 0)), (v(west, 0), v(west + 1, 0)), (v(30, north), v(30, north - 1)), (v(30, -north), v(30, 1 - north))] {
                assert_eq!(place(&db, "bare", free, &[("old", v(0, 0))]), Ok(()), "{profile:?}, class {class}: {free:?}");
                assert_eq!(place(&db, "bare", taken, &[("old", v(0, 0))]), Err(SiteError::Blocked), "{profile:?}, class {class}: {taken:?}");
            }
            // The centre turns with the object.
            let old = db.key("old").unwrap();
            let body = obstacle(&db, old, v(0, 0), (Fixed::ONE, Fixed::ZERO), MapDepth::Normal).unwrap().body.unwrap();
            assert_eq!(body, Bounds::centered(v(0, -30), Fixed::from_int(class), Fixed::from_int(class)), "{profile:?}, class {class}");
        }
    }
    // A class that never blocks keeps its plain mark, however large its sprites are.
    let mut cloud = sta_content::UnitDef::new("cloud", "latinum");
    cloud.build_radius = Fixed::from_int(800);
    let db = ContentDb::builder().profile(Profile::Fo4).unit(cloud).build().unwrap();
    let cloud = db.key("cloud").unwrap();
    assert_eq!(obstacle(&db, cloud, v(0, 0), site::FORWARD, MapDepth::Normal), None);
    assert_eq!(site::marked_bounds(&db, cloud, v(0, 0), site::FORWARD), Some(Bounds::centered(v(0, 0), Fixed::from_int(100), Fixed::from_int(100))));
    // Armada I and Native keep the footprint, whatever the class radius.
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let db = shaped(profile, "old", &odfs, (20, 80), v(30, 0));
        let old = db.key("old").unwrap();
        let body = obstacle(&db, old, v(0, 0), site::FORWARD, MapDepth::Normal).unwrap().body;
        assert_eq!(body, Some(site::placement_bounds(&db, old, v(0, 0), site::FORWARD)), "{profile:?}");
    }
}

#[test]
fn map_edge_keeps_the_buffered_footprint_inside_the_margin() {
    let padded = yard(20);
    let map = (v(0, 0), v(2_000, 2_000));
    // The buffered box reaches x = 60 when the station stands at 130.
    let at = v(130, 1_000);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let plain = stations(profile, &[("padded", &padded)]);
        let what = plain.key("padded").unwrap();
        let near_edge = |db: &ContentDb| check_candidate(Some(&map), candidate(db, what, at, site::FORWARD, MapDepth::Normal), []);
        let db = with_edge_buffer(plain.clone(), 0);
        assert_eq!(near_edge(&db), Ok(()), "{profile:?}: the header switches the margin off");
        // A header without the entry leaves the engine's own margin.
        assert_eq!(near_edge(&plain), Err(SiteError::OffMap), "{profile:?}");
        assert_eq!(candidate(&plain, what, at, site::FORWARD, MapDepth::Normal).edge_margin, Some(sta_content::CfgRules::DEFAULT_MAP_EDGE_BUFFER));
        let db = with_edge_buffer(db, 100);
        assert_eq!(check_candidate(Some(&map), candidate(&db, what, at, site::FORWARD, MapDepth::Normal), []), Err(SiteError::OffMap), "{profile:?}");
        // Strictly inside: the buffered box may not end on the margin either.
        assert_eq!(check_candidate(Some(&map), candidate(&db, what, v(170, 1_000), site::FORWARD, MapDepth::Normal), []), Err(SiteError::OffMap), "{profile:?}");
        assert_eq!(check_candidate(Some(&map), candidate(&db, what, v(171, 1_000), site::FORWARD, MapDepth::Normal), []), Ok(()), "{profile:?}");
    }
    // Armada I has no such margin.
    let db = with_edge_buffer(stations(Profile::Sta1Classic, &[("padded", &padded)]), 100);
    assert_eq!(candidate(&db, db.key("padded").unwrap(), at, site::FORWARD, MapDepth::Normal).edge_margin, None);
}

/// A negative `footprintBuffer` is used as written: it shrinks the box the map edge and the
/// station grid test, and the station blocks no grid cells (read from the executable and the
/// hooks, static). STA64 used to clamp it to zero.
#[test]
fn a_negative_footprint_buffer_shrinks_the_edge_and_grid_box() {
    let (narrow, padded) = (yard(-20), yard(50));
    let map = (v(0, 0), v(2_000, 2_000));
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = with_edge_buffer(stations(profile, &[("narrow", &narrow), ("padded", &padded)]), 100);
        let what = db.key("narrow").unwrap();
        // At 135 the model box reaches x = 85, past the margin; shrunk by 20 it starts at 105.
        assert_eq!(check_candidate(Some(&map), candidate(&db, what, v(135, 1_000), site::FORWARD, MapDepth::Normal), []), Ok(()), "{profile:?}");
        assert_eq!(check_candidate(Some(&map), candidate(&db, what, v(120, 1_000), site::FORWARD, MapDepth::Normal), []), Err(SiteError::OffMap), "{profile:?}");
        // At 140 the shrunk box (110..170) stays clear of the padded station's grid (-100..100).
        assert_eq!(place(&db, "narrow", v(140, 0), &[("padded", v(0, 0))]), Ok(()), "{profile:?}");
        assert_eq!(place(&db, "narrow", v(115, 0), &[("padded", v(0, 0))]), Err(SiteError::Blocked), "{profile:?}");
        // It blocks no grid cells of its own: only the object test sees it.
        assert_eq!(place(&db, "padded", v(100, 0), &[("narrow", v(0, 0))]), Ok(()), "{profile:?}");
    }
}

#[test]
fn starbases_block_only_through_the_station_grid() {
    let starbase = "classLabel = \"starbase\"\nis_starbase = 1\n";
    let unplanned = "classLabel = \"starbase\"\nis_starbase = 1\naddToPlanner = 0\n";
    let bare = yard(0);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = stations(profile, &[("base", starbase), ("unplanned", unplanned), ("bare", &bare)]);
        assert!(db.unit(db.key("base").unwrap()).unwrap().is_starbase);
        // Overlapping the starbase's own box: the object test passes over it.
        assert_eq!(place(&db, "bare", v(60, 0), &[("unplanned", v(0, 0))]), Ok(()), "{profile:?}");
        // The starbase default (`STARBASE_FOOTPRINT_BUFFER`) blocks through the grid.
        assert_eq!(place(&db, "bare", v(199, 0), &[("base", v(0, 0))]), Err(SiteError::Blocked), "{profile:?}");
        assert_eq!(place(&db, "bare", v(200, 0), &[("base", v(0, 0))]), Ok(()), "{profile:?}");
    }
    // Armada I keeps every object in the test.
    let db = stations(Profile::Sta1Classic, &[("base", starbase)]);
    let base = db.key("base").unwrap();
    assert!(obstacle(&db, base, v(0, 0), site::FORWARD, MapDepth::Normal).unwrap().body.is_some());
}

#[test]
fn fleet_operations_without_rotation_use_the_stock_box() {
    let text = "classLabel = \"shipyard\"\nwestBuffer = 2\nsouthBuffer = 4\neastBuffer = 8\nnorthBuffer = 16\n";
    for profile in [Profile::Fo3, Profile::FleetOps4] {
        let db = stations(profile, &[("yard", text)]);
        let yard = db.key("yard").unwrap();
        assert!(!db.rules().a2fo_station_rotation());
        let box_ = Bounds { min: (Fixed::from_int(-52), Fixed::from_int(-54)), max: (Fixed::from_int(58), Fixed::from_int(66)) };
        assert_eq!(site::placement_bounds(&db, yard, v(0, 0), site::FORWARD), box_, "{profile:?}");
        assert_eq!(site::oriented_station_bounds(&db, yard, v(0, 0), site::FORWARD), Some(box_), "{profile:?}");
    }
}

#[test]
fn rotated_footprint_adds_the_buffer_on_every_side() {
    let text = "classLabel = \"shipyard\"\nwestBuffer = 2\nsouthBuffer = 4\neastBuffer = 8\nnorthBuffer = 16\nfootprintBuffer = 32\n";
    let int = |x0: i32, z0: i32, x1: i32, z1: i32| Bounds {
        min: (Fixed::from_int(x0), Fixed::from_int(z0)),
        max: (Fixed::from_int(x1), Fixed::from_int(z1)),
    };
    // Model box -50..50 both ways, rigidly rotated with its side buffers.
    let rows = [int(-52, -54, 58, 66), int(-54, -58, 66, 52), int(-58, -66, 52, 54), int(-66, -52, 54, 58)];
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let db = rotating(stations(profile, &[("yard", text)]));
        let yard = db.key("yard").unwrap();
        for (turns, body) in rows.iter().enumerate() {
            let heading = site::cardinal_heading(turns as u8);
            assert_eq!(site::placement_bounds(&db, yard, v(0, 0), heading), *body, "{profile:?} {turns}");
            let grown = int(-32, -32, 32, 32);
            let expected = Bounds { min: (body.min.0 + grown.min.0, body.min.1 + grown.min.1), max: (body.max.0 + grown.max.0, body.max.1 + grown.max.1) };
            assert_eq!(site::station_clearance(&db, yard, v(0, 0), heading), expected, "{profile:?} {turns}");
            assert_eq!(candidate(&db, yard, v(0, 0), heading, MapDepth::Normal).clearance, expected, "{profile:?} {turns}");
        }
    }
}

#[test]
fn roots_south_buffer_defaults_to_its_engine_value() {
    let text = "classLabel = \"shipyard\"\n";
    let db = rotating(stations(Profile::Fo4, &[("yard", text)]));
    let unit = db.unit(db.key("yard").unwrap()).unwrap();
    let south = Fixed::from_f64(sta_content::ROOTS_SOUTH_BUFFER);
    assert!(south > Fixed::ZERO);
    assert_eq!(unit.station_placement_margins(Profile::Fo4), [Fixed::ZERO, south, Fixed::ZERO, Fixed::ZERO]);
    let body = site::placement_bounds(&db, db.key("yard").unwrap(), v(0, 0), site::FORWARD);
    assert_eq!(body.min.1, Fixed::from_int(-50) - south);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        assert_eq!(unit.station_placement_margins(profile), [Fixed::ZERO; 4], "{profile:?}");
    }
    // An authored value wins, zero included.
    let db = stations(Profile::Fo4, &[("yard", "classLabel = \"shipyard\"\nsouthBuffer = 0\n")]);
    assert_eq!(db.unit(db.key("yard").unwrap()).unwrap().station_placement_margins(Profile::Fo4), [Fixed::ZERO; 4]);
}

/// A ship at height `y` with bounding radius `r` whose square reaches the box of a yard at the origin.
fn aloft(y: i32, r: i32) -> Obstacle {
    let at = Vec3 { y: Fixed::from_int(y), ..v(0, 0) };
    Obstacle { height: Some((at.y, Fixed::from_int(r))), ..Obstacle::from(Bounds::centered(at, Fixed::from_int(10), Fixed::from_int(10))) }
}

fn blocked(db: &ContentDb, depth: MapDepth, other: Obstacle) -> bool {
    let at = candidate(db, db.key("yard").unwrap(), v(0, 0), site::FORWARD, depth);
    check_candidate(None, at, [other]) == Err(SiteError::Blocked)
}

#[test]
fn objects_above_or_below_the_footprint_block_unless_the_depth_is_deep() {
    // The yard's box is flat (height 0); the margins below and above are 10.
    let text = "classLabel = \"shipyard\"\ndownBuffer = 10\nupBuffer = 10\n";
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let db = stations(profile, &[("yard", text)]);
        for depth in [MapDepth::Skinny, MapDepth::Normal] {
            assert!(blocked(&db, depth, aloft(1_000, 10)), "{profile:?} {depth:?}: every height blocks");
        }
        // Deep: blocked only where the object's sphere reaches the band -10..10 (strictly).
        assert!(!blocked(&db, MapDepth::Deep, aloft(1_000, 10)), "{profile:?}");
        assert!(blocked(&db, MapDepth::Deep, aloft(19, 10)), "{profile:?}");
        assert!(!blocked(&db, MapDepth::Deep, aloft(20, 10)), "{profile:?}");
        assert!(blocked(&db, MapDepth::Deep, aloft(-19, 10)), "{profile:?}");
        assert!(!blocked(&db, MapDepth::Deep, aloft(-20, 10)), "{profile:?}");
        // The band follows the site's own height.
        let high = candidate(&db, db.key("yard").unwrap(), Vec3 { y: Fixed::from_int(500), ..v(0, 0) }, site::FORWARD, MapDepth::Deep);
        assert_eq!(check_candidate(None, high, [aloft(0, 10)]), Ok(()), "{profile:?}");
        assert_eq!(check_candidate(None, high, [aloft(485, 10)]), Err(SiteError::Blocked), "{profile:?}");
    }
}

#[test]
fn the_vertical_margins_default_per_game_and_roots_takes_its_upper_one_from_shield_scale() {
    // Absent keys: 200 each (stock and the Fleet Operations hooks); Roots 300 below and no margin above.
    let bare = "classLabel = \"shipyard\"\n";
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let db = stations(profile, &[("yard", bare)]);
        assert!(blocked(&db, MapDepth::Deep, aloft(209, 10)), "{profile:?}");
        assert!(!blocked(&db, MapDepth::Deep, aloft(210, 10)), "{profile:?}");
        assert!(blocked(&db, MapDepth::Deep, aloft(-209, 10)), "{profile:?}");
        assert!(!blocked(&db, MapDepth::Deep, aloft(-210, 10)), "{profile:?}");
    }
    let db = stations(Profile::Fo4, &[("yard", bare)]);
    assert!(blocked(&db, MapDepth::Deep, aloft(-309, 10)));
    assert!(!blocked(&db, MapDepth::Deep, aloft(-310, 10)));
    assert!(blocked(&db, MapDepth::Deep, aloft(9, 10)));
    assert!(!blocked(&db, MapDepth::Deep, aloft(10, 10)));
    // Roots has no `upBuffer` key; its slot is `shieldScale`.
    let db = stations(Profile::Fo4, &[("yard", "classLabel = \"shipyard\"\nupBuffer = 500\nshieldScale = 100\ndownBuffer = 0\n")]);
    assert!(blocked(&db, MapDepth::Deep, aloft(109, 10)));
    assert!(!blocked(&db, MapDepth::Deep, aloft(110, 10)));
    assert!(!blocked(&db, MapDepth::Deep, aloft(-10, 10)), "an authored zero below is zero");
    // Stock reads `upBuffer`, not `shieldScale`.
    let db = stations(Profile::Sta2Classic, &[("yard", "classLabel = \"shipyard\"\nupBuffer = 5\nshieldScale = 100\ndownBuffer = 5\n")]);
    assert!(!blocked(&db, MapDepth::Deep, aloft(15, 10)));
    assert!(blocked(&db, MapDepth::Deep, aloft(14, 10)));
}

#[test]
fn only_the_armada_two_family_has_a_deep_depth() {
    let text = "classLabel = \"shipyard\"\ndownBuffer = 10\nupBuffer = 10\n";
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let db = stations(profile, &[("yard", text)]);
        assert!(blocked(&db, MapDepth::Deep, aloft(1_000, 10)), "{profile:?}");
    }
}

#[test]
fn a_starbase_is_an_object_and_holds_no_grid_cells_on_the_deep_depth() {
    let starbase = "classLabel = \"starbase\"\nis_starbase = 1\ndownBuffer = 10\nupBuffer = 10\nenginesHitPoints = 0\n";
    // Without grid cells of its own at any depth, so only the object layer is in play.
    let unplanned = "classLabel = \"starbase\"\nis_starbase = 1\naddToPlanner = 0\nenginesHitPoints = 0\n";
    let bare = yard(0);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = stations(profile, &[("base", starbase), ("unplanned", unplanned), ("bare", &bare)]);
        let (base, unplanned, new) = (db.key("base").unwrap(), db.key("unplanned").unwrap(), db.key("bare").unwrap());
        let at = |depth, other, pos| {
            let others: Vec<Obstacle> = obstacle(&db, other, pos, site::FORWARD, depth).into_iter().collect();
            check_candidate(None, candidate(&db, new, v(60, 0), site::FORWARD, depth), others)
        };
        // Below deep: passed over by the object layer, blocking through its grid cells at 199, not at 200.
        let grid = |depth, x| check_candidate(None, candidate(&db, new, v(x, 0), site::FORWARD, depth), obstacle(&db, base, v(0, 0), site::FORWARD, depth));
        assert_eq!(at(MapDepth::Normal, unplanned, v(0, 0)), Ok(()), "{profile:?}");
        assert_eq!(grid(MapDepth::Normal, 199), Err(SiteError::Blocked), "{profile:?}");
        // Deep: it blocks as an object where it stands level with the site...
        assert_eq!(at(MapDepth::Deep, unplanned, v(0, 0)), Err(SiteError::Blocked), "{profile:?}");
        // ...is passed over far above it...
        assert_eq!(at(MapDepth::Deep, unplanned, Vec3 { y: Fixed::from_int(2_000), ..v(0, 0) }), Ok(()), "{profile:?}");
        // ...and, not registered in the planners, blocks no grid cells: its buffer reaches nothing.
        assert_eq!(grid(MapDepth::Deep, 199), Ok(()), "{profile:?}");
        assert!(obstacle(&db, base, v(0, 0), site::FORWARD, MapDepth::Deep).unwrap().grid.is_none(), "{profile:?}");
    }
}

/// The Fleet Operations hooks pass over what is not in the way (read from the hooks, static): a class with engine hit
/// points, one with `avoidMe = 0`, a class that others need not avoid unless it says so, and every ball. Such an object
/// is not marked either. In stock Armada II all of them block.
#[test]
fn the_fleet_operations_games_pass_over_what_is_not_in_the_way() {
    let object = |class: &str, set: fn(&mut sta_content::UnitDef)| {
        let mut unit = sta_content::UnitDef::new("thing", class);
        (unit.radius, unit.build_radius) = (Fixed::from_int(40), Fixed::from_int(40));
        set(&mut unit);
        unit
    };
    let engines = |unit: &mut sta_content::UnitDef| unit.system_hit_points[0] = Fixed::from_int(10);
    let cases = [
        ("a ship with engines", object("craft", engines), false),
        ("a ship without engines", object("craft", |_| ()), true),
        ("a ship that others fly through", object("craft", |unit| unit.skip_craft_separation = true), false),
        ("a prop", object("asteroid", |_| ()), true),
        ("a wreck", object("scrap", |_| ()), false),
        ("a wreck with avoidMe", object("scrap", |unit| unit.avoid_me = true), true),
        ("a ball with avoidMe", object("u_ball_obj", |unit| unit.avoid_me = true), false),
    ];
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (name, unit, in_the_way) in &cases {
            let base = stations(profile, &[("bare", &yard(0))]);
            let mut builder = ContentDb::builder().profile(profile).unit(unit.clone());
            for station in base.units() {
                builder = builder.unit(station.clone());
            }
            let db = builder.build().unwrap();
            let blocks = *in_the_way || profile == Profile::Sta2Classic;
            let want = if blocks { Err(SiteError::Blocked) } else { Ok(()) };
            assert_eq!(place(&db, "bare", v(0, 0), &[("thing", v(0, 0))]), want, "{profile:?}: {name}");
            let marked = site::marked_bounds(&db, db.key("thing").unwrap(), v(0, 0), site::FORWARD);
            assert_eq!(marked.is_some(), blocks, "{profile:?}: {name}");
        }
    }
}

/// Whether a bare yard (box half side 50, no buffer) may stand `d` east of the centre of a
/// nebula of radius 100 with these `addToPathPlanner` and `canWeBuildInHere` values.
fn beside_nebula(profile: Profile, planned: bool, build_inside: bool, d: i32) -> Result<(), SiteError> {
    let base = stations(profile, &[("bare", &yard(0))]);
    let mut nebula = sta_content::UnitDef::new("neb", "nebula_obj");
    nebula.nebula_pathing = Some(sta_content::NebulaPathing { cost: None, planned, build_inside, cost_authoritative: false });
    let mut builder = ContentDb::builder().profile(profile).unit(nebula);
    for unit in base.units() {
        builder = builder.unit(unit.clone());
    }
    let db = builder.build().unwrap();
    let region = sta_content::Region {
        kind: sta_content::RegionKind::Nebula,
        odf: "neb".into(),
        shape: sta_content::RegionShape::Sphere { centre: v(0, 0), radius: Fixed::from_int(100) },
    };
    check_candidate(None, candidate(&db, db.key("bare").unwrap(), v(d, 0), site::FORWARD, MapDepth::Normal), site::region_obstacle(&db, &region))
}

#[test]
fn a_nebula_blocks_the_station_grid_only_when_it_lets_no_one_build_inside() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        // Half side 100, its `effectRadius`: the box (half side 50) must stay 150 off the centre.
        assert_eq!(beside_nebula(profile, true, false, 149), Err(SiteError::Blocked), "{profile:?}");
        assert_eq!(beside_nebula(profile, true, false, 150), Ok(()), "{profile:?}");
        assert_eq!(beside_nebula(profile, true, true, 0), Ok(()), "{profile:?}: built inside");
        assert_eq!(beside_nebula(profile, false, false, 0), Ok(()), "{profile:?}: not registered");
    }
    // Armada I keeps STA64's rule: the nebula's bounding square blocks like an object.
    assert_eq!(beside_nebula(Profile::Sta1Classic, true, true, 0), Err(SiteError::Blocked));
    assert_eq!(beside_nebula(Profile::Sta1Classic, false, false, 0), Err(SiteError::Blocked));
    assert_eq!(beside_nebula(Profile::Sta1Classic, true, false, 300), Ok(()));
}

/// The Armada II family: a nebula made in the match (a special weapon's or a script's) blocks the station grid by its
/// class as a map's nebula does, and never as a plain object (read from the executable, static).
#[test]
fn a_nebula_made_in_the_match_blocks_by_its_class_like_a_map_nebula() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let beside = |planned: bool, build_inside: bool, d: i32| {
            let base = stations(profile, &[("bare", &yard(0))]);
            let mut nebula = sta_content::UnitDef::new("neb", "nebula_obj");
            nebula.radius = Fixed::from_int(100);
            nebula.special_hazard = Some(sta_content::stock_special::Hazard { radius: Fixed::from_int(100), damage: Fixed::ZERO, lifetime: 300, storm: None });
            nebula.nebula_pathing = Some(sta_content::NebulaPathing { cost: None, planned, build_inside, cost_authoritative: false });
            let mut builder = ContentDb::builder().profile(profile).unit(nebula);
            for unit in base.units() {
                builder = builder.unit(unit.clone());
            }
            place(&builder.build().unwrap(), "bare", v(d, 0), &[("neb", v(0, 0))])
        };
        assert_eq!(beside(true, false, 149), Err(SiteError::Blocked), "{profile:?}");
        assert_eq!(beside(true, false, 150), Ok(()), "{profile:?}");
        assert_eq!(beside(true, true, 0), Ok(()), "{profile:?}: its class lets anyone build inside");
        assert_eq!(beside(false, false, 0), Ok(()), "{profile:?}: not registered");
    }
}

/// A nebula that does nothing.
fn plain_effects() -> sta_content::NebulaEffects {
    sta_content::NebulaEffects {
        disable_weapons: false,
        disable_shields: false,
        disable_crew: false,
        disable_sensors: false,
        clear_effects: false,
        disable_cloak: false,
        hide_contents: false,
        damage: Fixed::ZERO,
        damage_variance: Fixed::ZERO,
        crew_loss: sta_content::OrdnanceCrewLoss::default(),
        regen: Fixed::ZERO,
        repair: Fixed::ZERO,
        speed_coefficient: Fixed::ONE,
        speed_limit: None,
        max_speed_fraction: None,
        kind: 0,
        expiry: None,
    }
}

/// Whether a bare yard (box half side 50, no buffer) may stand `d` east of the centre of a
/// nebula that lets anyone build inside, with this `nebulaType`, `effectRadius` and class
/// radius (zero: none read), and with `avoidMe` on.
fn beside_typed_nebula(profile: Profile, kind: i32, effect_radius: i32, model_radius: i32, d: i32) -> Result<(), SiteError> {
    let bare = yard(0);
    let base = stations(profile, &[("bare", &bare)]);
    let mut builder = ContentDb::builder().profile(profile);
    for unit in base.units() {
        builder = builder.unit(unit.clone());
    }
    let mut neb = sta_content::UnitDef::new("neb", "nebula_obj");
    neb.build_radius = Fixed::from_int(model_radius);
    neb.avoid_me = true;
    neb.nebula_pathing = Some(sta_content::NebulaPathing { cost: None, planned: true, build_inside: true, cost_authoritative: false });
    neb.nebula_effects = Some(sta_content::NebulaEffects { kind, ..plain_effects() });
    builder = builder.unit(neb);
    let db = builder.build().unwrap();
    let region = sta_content::Region {
        kind: sta_content::RegionKind::Nebula,
        odf: "neb".into(),
        shape: sta_content::RegionShape::Sphere { centre: v(0, 0), radius: Fixed::from_int(effect_radius) },
    };
    check_candidate(None, candidate(&db, db.key("bare").unwrap(), v(d, 0), site::FORWARD, MapDepth::Normal), site::region_obstacle(&db, &region))
}

/// Armada II family: `nebulaType = 6` blocks station placement in the object layer even when
/// `canWeBuildInHere = 1`, whereas `nebulaType = 5` has no reader and does not (read from the
/// executables, static).
#[test]
fn nebula_type_6_blocks_station_placement_in_object_layer() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (kind, expected) in [(6, Err(SiteError::Blocked)), (5, Ok(())), (0, Ok(()))] {
            assert_eq!(beside_typed_nebula(profile, kind, 100, 0, 0), expected, "{profile:?} nebulaType={kind}");
        }
    }
}

/// Armada II family: a `nebulaType = 6` nebula blocks when its centre lies strictly within
/// its class radius of the station box, however large the nebula (read from the executables, static).
#[test]
fn nebula_type_6_blocks_up_to_its_class_radius() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(beside_typed_nebula(profile, 6, 100, 500, 549), Err(SiteError::Blocked), "{profile:?}");
        assert_eq!(beside_typed_nebula(profile, 6, 100, 500, 550), Ok(()), "{profile:?}");
        // The class radius, when read, replaces `effectRadius`; the comparison is strict.
        assert_eq!(beside_typed_nebula(profile, 6, 500, 30, 79), Err(SiteError::Blocked), "{profile:?}");
        assert_eq!(beside_typed_nebula(profile, 6, 500, 30, 80), Ok(()), "{profile:?}");
        // Other types never block in the object layer, however close.
        assert_eq!(beside_typed_nebula(profile, 0, 500, 0, 0), Ok(()), "{profile:?}");
    }
}

/// On the deep map depth a `nebulaType = 6` nebula blocks as any object does, only where its sphere reaches the site's
/// vertical band; the ground a nebula takes from the station grid has no height (read from the executables, static).
#[test]
fn a_nebula_far_above_the_site_blocks_through_the_grid_only_on_the_deep_depth() {
    let text = yard(0) + "downBuffer = 10\nupBuffer = 10\nshieldScale = 10\n";
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let base = stations(profile, &[("yard", &text)]);
        for (build_inside, high_blocks) in [(true, false), (false, true)] {
            let mut neb = sta_content::UnitDef::new("neb", "nebula_obj");
            neb.build_radius = Fixed::from_int(40);
            neb.avoid_me = true;
            neb.nebula_pathing = Some(sta_content::NebulaPathing { cost: None, planned: true, build_inside, cost_authoritative: false });
            neb.nebula_effects = Some(sta_content::NebulaEffects { kind: 6, ..plain_effects() });
            let db = ContentDb::builder().profile(profile).unit(neb).unit(base.unit(base.key("yard").unwrap()).unwrap().clone()).build().unwrap();
            let by = |y: i32, depth| {
                let centre = Vec3 { y: Fixed::from_int(y), ..v(0, 0) };
                let region = sta_content::Region {
                    kind: sta_content::RegionKind::Nebula,
                    odf: "neb".into(),
                    shape: sta_content::RegionShape::Sphere { centre, radius: Fixed::from_int(100) },
                };
                blocked(&db, depth, site::region_obstacle(&db, &region).unwrap())
            };
            // The band is -10..10, the nebula's class radius 40.
            assert!(by(49, MapDepth::Deep), "{profile:?}");
            assert_eq!(by(50, MapDepth::Deep), high_blocks, "{profile:?}, build inside {build_inside}");
            assert!(by(1_000, MapDepth::Normal), "{profile:?}: every height blocks");
        }
    }
}

/// The site rule of the `beneficialBuild` keys (read from the Fleet Operations hooks, static).
#[test]
fn a_forced_class_is_built_only_near_what_it_names() {
    let class = |keys: &str| yard(0) + "beneficialBuild = \"depot nothing\"\nbeneficialBuildRadius = 200\n" + keys;
    let (free, forced, turned) = (class(""), class("beneficialBuildForce = 1\n"), class("beneficialBuildForce = 1\nbeneficialBuildInvert = 1\n"));
    let lost = yard(0) + "beneficialBuild = \"nothing\"\nbeneficialBuildForce = 1\n";
    let bare = yard(0);
    for profile in Profile::ALL {
        let db = stations(profile, &[("depot", &bare), ("free", &free), ("forced", &forced), ("turned", &turned), ("lost", &lost)]);
        let depot = db.key("depot").unwrap();
        let fo = profile.has_fo_hook();
        let suits = |what: &str, objects: &[(Vec3, bool, bool)]| {
            site::suits(&db, db.key(what).unwrap(), v(0, 0), objects.iter().map(|&(at, own, allied)| (depot, at, own, allied)))
        };
        let (near, far) = ((v(200, 0), true, true), (v(201, 0), true, true));
        assert!(suits("forced", &[near]), "{profile:?}: exactly the radius counts");
        assert_eq!(suits("forced", &[far]), !fo, "{profile:?}");
        let above = Vec3 { y: Fixed::from_int(201), ..v(0, 0) };
        assert_eq!(suits("forced", &[(above, true, true)]), !fo, "{profile:?}: the height counts");
        assert!(suits("free", &[far]), "{profile:?}: not forced");
        assert!(suits("lost", &[]), "{profile:?}: no listed name is a class");
        // Whose object counts: the player's own, in Roots an ally's too.
        assert_eq!(suits("forced", &[(v(0, 0), false, true)]), !fo || profile == Profile::Fo4, "{profile:?}");
        assert_eq!(suits("forced", &[(v(0, 0), false, false)]), !fo, "{profile:?}");
        // Turned round: must not be near. The 3.x hook does not read that key.
        let inverts = profile.is_fleet_ops4_family();
        assert_eq!(suits("turned", &[near]), !inverts, "{profile:?}");
        assert_eq!(suits("turned", &[far]), !fo || inverts, "{profile:?}");
    }
}

/// The cells a box covers, as one rectangle from the map's corner.
#[test]
fn the_covered_cells_reach_from_the_first_to_the_end_of_the_last() {
    let grid = site::StationGrid::new(v(-100, -100), v(900, 900), Fixed::from_int(50)).unwrap();
    let rect = |x0: i32, z0: i32, x1: i32, z1: i32| Bounds { min: (Fixed::from_int(x0), Fixed::from_int(z0)), max: (Fixed::from_int(x1), Fixed::from_int(z1)) };
    assert_eq!(grid.covered(rect(10, 60, 90, 100)), rect(0, 50, 100, 150));
}

/// A latinum field never blocks a station site, in any Armada II family game (its class reads
/// no placement key and the object test skips it; read from the executables, static) and in
/// Native. A moon of the same size still does. Armada I has no latinum class: there a def with
/// that label keeps STA64's resource rule and blocks.
#[test]
fn a_latinum_field_never_blocks_a_station_site() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native, Profile::Sta1Classic] {
        let bare = yard(0);
        let base = stations(profile, &[("bare", &bare)]);
        let mut builder = ContentDb::builder().profile(profile);
        for unit in base.units() {
            builder = builder.unit(unit.clone());
        }
        for (name, class) in [("field", "latinum"), ("rock", "moon")] {
            let mut unit = sta_content::UnitDef::new(name, class);
            unit.radius = Fixed::from_int(100);
            builder = builder.unit(unit);
        }
        let db = builder.build().unwrap();
        let field = if profile == Profile::Sta1Classic { Err(SiteError::Blocked) } else { Ok(()) };
        assert_eq!(place(&db, "bare", v(0, 0), &[("field", v(0, 0))]), field, "{profile:?}");
        assert_eq!(place(&db, "bare", v(0, 0), &[("rock", v(0, 0))]), Err(SiteError::Blocked), "{profile:?}");
    }
}

/// `footprintAligned` (Fleet Operations 4 and Roots): the site snaps to the placement grid's cell centre, x and z
/// cut toward zero; Roots puts it on the cell's corner when the class's `freighterSize` low byte is zero. The header's
/// cell size counts, else the engine's own. Other games and unset classes keep the point.
#[test]
fn a_footprint_aligned_station_snaps_its_site_to_the_placement_grid() {
    let odfs = [
        ("aligned", "classLabel = \"starbase\"\nfootprintAligned = true\n"),
        ("corner", "classLabel = \"starbase\"\nfootprintAligned = 1\nfreighterSize = 256\n"),
        ("free", "classLabel = \"starbase\"\nfootprintAligned = 0\n"),
    ];
    let point = |x: f64, z: f64| Vec3 { x: Fixed::from_f64(x), z: Fixed::from_f64(z), ..Vec3::ZERO };
    for profile in [Profile::FleetOps4, Profile::Fo4] {
        let db = stations(profile, &odfs);
        let at = |name: &str, p: Vec3| site::aligned(&db, db.key(name).unwrap(), p);
        assert_eq!(at("aligned", point(130.0, -20.0)), point(125.0, 25.0), "{profile:?}: cut toward zero, half a cell on");
        assert_eq!(at("free", point(130.0, -20.0)), point(130.0, -20.0), "{profile:?}");
        let corner = if profile == Profile::Fo4 { point(100.0, 0.0) } else { point(125.0, 25.0) };
        assert_eq!(at("corner", point(130.0, -20.0)), corner, "{profile:?}: the low byte of freighterSize");
        let mut rules = db.rules().clone();
        rules.cfg.station_placement_grid_size = Some(Fixed::from_int(64));
        let db = db.with_rules(rules);
        assert_eq!(site::aligned(&db, db.key("aligned").unwrap(), point(130.0, 90.0)), point(160.0, 96.0), "{profile:?}: the header's cell");
    }
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::Native] {
        let db = stations(profile, &odfs);
        assert_eq!(site::aligned(&db, db.key("aligned").unwrap(), point(130.0, -20.0)), point(130.0, -20.0), "{profile:?}: no such key");
    }
}

/// Whether `what` facing `heading` may stand at `at` next to `others` already standing (each with its
/// heading), on the map spanning `lo..hi`.
fn place_on(db: &ContentDb, (lo, hi): (Vec3, Vec3), what: (&str, Vec3, u8), others: &[(&str, Vec3, u8)]) -> Result<(), SiteError> {
    let others: Vec<Obstacle> = others
        .iter()
        .filter_map(|(name, pos, turns)| obstacle(db, db.key(name).unwrap(), *pos, site::cardinal_heading(*turns), MapDepth::Normal))
        .collect();
    let (name, at, turns) = what;
    check_candidate(Some(&(lo, hi)), candidate(db, db.key(name).unwrap(), at, site::cardinal_heading(turns), MapDepth::Normal), others)
}

const MAP: (Vec3, Vec3) = (Vec3::ZERO, Vec3 { x: Fixed::from_int(2_000), y: Fixed::ZERO, z: Fixed::from_int(2_000) });

/// The station grid counts whole cells of `STATION_PLACEMENT_GRID_SIZE` from the map's minimum corner, cut
/// toward zero, both end cells included (read from the executable, static). Two grown boxes in one cell
/// refuse each other below their exact distance.
#[test]
fn the_station_grid_counts_whole_cells_from_the_map_corner() {
    let padded = yard(50);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = stations(profile, &[("padded", &padded)]);
        let at = |x: i32| ("padded", v(x, 1_000), 0);
        let placed = [("padded", v(1_000, 1_000), 0)];
        // The placed station's grown box (900..1100) ends on a cell line: that cell counts.
        assert_eq!(place(&db, "padded", v(1_200, 1_000), &[("padded", v(1_000, 1_000))]), Ok(()), "{profile:?}: exact");
        assert_eq!(place_on(&db, MAP, at(1_200), &placed), Err(SiteError::Blocked), "{profile:?}: touching boxes share a cell");
        assert_eq!(place_on(&db, MAP, at(1_249), &placed), Err(SiteError::Blocked), "{profile:?}: same cell");
        assert_eq!(place_on(&db, MAP, at(1_250), &placed), Ok(()), "{profile:?}: next cell");
        // A map corner 25 further on moves the cell lines with it.
        let shifted = (v(25, 25), MAP.1);
        assert_eq!(place_on(&db, shifted, at(1_224), &placed), Err(SiteError::Blocked), "{profile:?}");
        assert_eq!(place_on(&db, shifted, at(1_225), &placed), Ok(()), "{profile:?}");
        // The header's cell side counts.
        let mut rules = db.rules().clone();
        rules.cfg.station_placement_grid_size = Some(Fixed::from_int(64));
        let db = db.with_rules(rules);
        // 1100 lies in cell 17 (1088..1152): the new grown box must start at 1152.
        assert_eq!(place_on(&db, MAP, at(1_251), &placed), Err(SiteError::Blocked), "{profile:?}: header cell");
        assert_eq!(place_on(&db, MAP, at(1_252), &placed), Ok(()), "{profile:?}: header cell");
    }
}

/// A negative `footprintBuffer` registers no grid cells, but the site's own shrunk box is still tested in
/// cells; an inverted box tests the cell both its corners fall in, and none when they fall in different
/// cells (read from the executable, static).
#[test]
fn a_negative_footprint_buffer_blocks_no_cells_but_tests_its_own() {
    let (narrow, padded, inverted) = (yard(-20), yard(50), yard(-60));
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = stations(profile, &[("narrow", &narrow), ("padded", &padded), ("inverted", &inverted)]);
        let placed = |name| [(name, v(1_000, 1_000), 0)];
        // The padded box grown to 1000..1200 lies in the narrow station's cells: nothing blocks.
        assert_eq!(place_on(&db, MAP, ("padded", v(1_100, 1_000), 0), &placed("narrow")), Ok(()), "{profile:?}");
        // The narrow site's shrunk box (1105..1165) is clear of the padded grid (900..1100) but shares its cell 22.
        assert_eq!(place(&db, "narrow", v(1_135, 1_000), &[("padded", v(1_000, 1_000))]), Ok(()), "{profile:?}: exact");
        assert_eq!(place_on(&db, MAP, ("narrow", v(1_135, 1_000), 0), &placed("padded")), Err(SiteError::Blocked), "{profile:?}");
        assert_eq!(place_on(&db, MAP, ("narrow", v(1_180, 1_000), 0), &placed("padded")), Ok(()), "{profile:?}");
        // Inverted (corners at p + 10 and p - 10; z 1035 and 1015, both in cell 20): x both in cell 22 at
        // 1115, in cells 22 and 21 at 1100.
        assert_eq!(place_on(&db, MAP, ("inverted", v(1_115, 1_025), 0), &placed("padded")), Err(SiteError::Blocked), "{profile:?}");
        assert_eq!(place_on(&db, MAP, ("inverted", v(1_100, 1_025), 0), &placed("padded")), Ok(()), "{profile:?}");
    }
}

/// Roots (and any rotation-enabled game) turns the buffered box first; the grid then counts the cells of the
/// turned box grown by `footprintBuffer`.
#[test]
fn a_rotated_station_counts_the_cells_of_its_turned_box() {
    let text = "classLabel = \"shipyard\"\neastBuffer = 40\nfootprintBuffer = 10\n";
    let padded = yard(50);
    let db = rotating(stations(Profile::Fo4, &[("yard", text), ("padded", &padded)]));
    let placed = [("padded", v(1_000, 1_000), 0)];
    // Turned twice, the east buffer faces the placed station: the grown box starts at x - 100.
    let others: Vec<Obstacle> = obstacle(&db, db.key("padded").unwrap(), v(1_000, 1_000), site::FORWARD, MapDepth::Normal).into_iter().collect();
    let turned = candidate(&db, db.key("yard").unwrap(), v(1_240, 1_000), site::cardinal_heading(2), MapDepth::Normal);
    assert_eq!(check_candidate(None, turned, others), Ok(()), "exact");
    assert_eq!(place_on(&db, MAP, ("yard", v(1_240, 1_000), 2), &placed), Err(SiteError::Blocked));
    assert_eq!(place_on(&db, MAP, ("yard", v(1_250, 1_000), 2), &placed), Ok(()));
    // Unturned it starts at x - 60.
    assert_eq!(place_on(&db, MAP, ("yard", v(1_240, 1_000), 0), &placed), Ok(()));
    // Turned once the east buffer faces lower z: the grown box starts at z - 100; turned three times, at z - 60.
    assert_eq!(place_on(&db, MAP, ("yard", v(1_000, 1_240), 1), &placed), Err(SiteError::Blocked));
    assert_eq!(place_on(&db, MAP, ("yard", v(1_000, 1_250), 1), &placed), Ok(()));
    assert_eq!(place_on(&db, MAP, ("yard", v(1_000, 1_240), 3), &placed), Ok(()));
}

/// Armada I and Native keep STA64's exact rectangles: no station grid cells.
#[test]
fn armada_one_and_native_keep_exact_rectangles() {
    let padded = yard(50);
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let db = stations(profile, &[("padded", &padded)]);
        let what = db.key("padded").unwrap();
        assert_eq!(candidate(&db, what, v(1_000, 1_000), site::FORWARD, MapDepth::Normal).grid_cell, None, "{profile:?}");
        assert_eq!(place_on(&db, MAP, ("padded", v(1_100, 1_000), 0), &[("padded", v(1_000, 1_000), 0)]), Ok(()), "{profile:?}");
    }
}
