//! The Armada II family's three site layers (#1768): the map edge and the
//! station grid widened by `footprintBuffer`, the object test without it,
//! starbases left to the grid, and the side buffers per game. Invented boxes.

use super::*;
use sta_content::Profile;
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
    let others: Vec<Obstacle> = others.iter().filter_map(|(name, pos)| obstacle(db, db.key(name).unwrap(), *pos, site::FORWARD)).collect();
    check_candidate(None, candidate(db, db.key(what).unwrap(), at, site::FORWARD), others)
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
            let at = candidate(&db, db.key(name).unwrap(), v(0, 0), site::FORWARD);
            assert_eq!(check_candidate(None, at, [ship(9)]), Err(SiteError::Blocked), "{profile:?} {name}");
            assert_eq!(check_candidate(None, at, [ship(10)]), Ok(()), "{profile:?} {name}");
        }
    }
}

#[test]
fn map_edge_keeps_the_buffered_footprint_inside_the_margin() {
    let padded = yard(20);
    let map = (v(0, 0), v(2_000, 2_000));
    // The buffered box reaches x = 60 when the station stands at 130.
    let at = v(130, 1_000);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = stations(profile, &[("padded", &padded)]);
        let what = db.key("padded").unwrap();
        assert_eq!(check_candidate(Some(&map), candidate(&db, what, at, site::FORWARD), []), Ok(()), "{profile:?}: no header margin");
        let db = with_edge_buffer(db, 100);
        assert_eq!(check_candidate(Some(&map), candidate(&db, what, at, site::FORWARD), []), Err(SiteError::OffMap), "{profile:?}");
        // Strictly inside: the buffered box may not end on the margin either.
        assert_eq!(check_candidate(Some(&map), candidate(&db, what, v(170, 1_000), site::FORWARD), []), Err(SiteError::OffMap), "{profile:?}");
        assert_eq!(check_candidate(Some(&map), candidate(&db, what, v(171, 1_000), site::FORWARD), []), Ok(()), "{profile:?}");
    }
    // Armada I has no such margin.
    let db = with_edge_buffer(stations(Profile::Sta1Classic, &[("padded", &padded)]), 100);
    assert_eq!(candidate(&db, db.key("padded").unwrap(), at, site::FORWARD).edge_margin, None);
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
        assert_eq!(check_candidate(Some(&map), candidate(&db, what, v(135, 1_000), site::FORWARD), []), Ok(()), "{profile:?}");
        assert_eq!(check_candidate(Some(&map), candidate(&db, what, v(120, 1_000), site::FORWARD), []), Err(SiteError::OffMap), "{profile:?}");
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
    assert!(obstacle(&db, base, v(0, 0), site::FORWARD).unwrap().body.is_some());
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
            assert_eq!(candidate(&db, yard, v(0, 0), heading).clearance, expected, "{profile:?} {turns}");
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

#[test]
fn objects_above_or_below_the_footprint_still_block() {
    // No map-depth option: every map plays the default depth, where down/upBuffer have no effect.
    let text = "classLabel = \"shipyard\"\ndownBuffer = 10\nupBuffer = 10\n";
    let db = stations(Profile::Sta2Classic, &[("yard", text)]);
    let high = Obstacle::from(Bounds::centered(Vec3 { y: Fixed::from_int(1_000), ..v(0, 0) }, Fixed::from_int(10), Fixed::from_int(10)));
    assert_eq!(check_candidate(None, candidate(&db, db.key("yard").unwrap(), v(0, 0), site::FORWARD), [high]), Err(SiteError::Blocked));
}

/// Whether a bare yard (box half side 50, no buffer) may stand `d` east of the centre of a
/// nebula of radius 100 with these `addToPathPlanner` and `canWeBuildInHere` values.
fn beside_nebula(profile: Profile, planned: bool, build_inside: bool, d: i32) -> Result<(), SiteError> {
    let base = stations(profile, &[("bare", &yard(0))]);
    let mut nebula = sta_content::UnitDef::new("neb", "nebula_obj");
    nebula.nebula_pathing = Some(sta_content::NebulaPathing { cost: None, planned, build_inside });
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
    check_candidate(None, candidate(&db, db.key("bare").unwrap(), v(d, 0), site::FORWARD), site::region_obstacle(&db, &region))
}

#[test]
fn a_nebula_blocks_the_station_grid_only_when_it_lets_no_one_build_inside() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        // Half side 1.5 × 100 padded by 100: the box (half side 50) must stay 250 off the centre.
        assert_eq!(beside_nebula(profile, true, false, 299), Err(SiteError::Blocked), "{profile:?}");
        assert_eq!(beside_nebula(profile, true, false, 300), Ok(()), "{profile:?}");
        assert_eq!(beside_nebula(profile, true, true, 0), Ok(()), "{profile:?}: built inside");
        assert_eq!(beside_nebula(profile, false, false, 0), Ok(()), "{profile:?}: not registered");
    }
    // Armada I keeps STA64's rule: the nebula's bounding square blocks like an object.
    assert_eq!(beside_nebula(Profile::Sta1Classic, true, true, 0), Err(SiteError::Blocked));
    assert_eq!(beside_nebula(Profile::Sta1Classic, false, false, 0), Err(SiteError::Blocked));
    assert_eq!(beside_nebula(Profile::Sta1Classic, true, false, 300), Ok(()));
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
