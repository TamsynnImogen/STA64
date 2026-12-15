//! The Armada II searches and counts no stock mission calls (#2028, B7a). Fixtures are authored
//! here; no installed game data.

use sta_core::PlayerId;

use crate::api::area_search::test_world::{derelict, runtime, world};

fn int(rt: &crate::runtime::MissionRuntime, script: &str) -> i64 {
    rt.eval::<i64>(&format!("return {script}")).unwrap_or_else(|e| panic!("{script}: {e}"))
}

#[test]
fn counts_round_a_path_point_are_in_the_ground_plane() {
    let (db, mut view, ids) = world(&[
        ("boat", 0, [100.0, 500.0, 0.0]),
        ("boat", 0, [101.0, 0.0, 0.0]),
        ("boat", 1, [50.0, 0.0, 0.0]),
        ("boat", 0, [10.0, 0.0, 0.0]),
        ("base", 0, [0.0, 0.0, 60.0]),
    ]);
    derelict(&mut view, ids[3]);
    let rt = runtime(db, view, &ids, &[[0.0, 0.0, 0.0], [5000.0, 0.0, 0.0]]);
    assert_eq!(int(&rt, "A2.CountUnitsNearPoint('P', 100, 0, nil, 0)"), 2, "height ignored; the derelict boat is not counted");
    assert_eq!(int(&rt, "A2.CountUnitsNearPoint('P', 100, 0, 'boat', 0)"), 1);
    assert_eq!(int(&rt, "A2.CountUnitsNearPoint('P', 100, -1, nil, 0)"), 3);
    assert_eq!(int(&rt, "A2.CountUnitsNearPoint('P', -1, -1, nil, 0)"), 4, "a negative radius is any distance");
    assert_eq!(int(&rt, "A2.CountUnitsNearPoint('P', 100, 0, nil, 5)"), 0, "no such point");
    assert_eq!(int(&rt, "A2.CountUnitsNearPoint('Nowhere', 100, 0, nil, 0)"), 0);
}

#[test]
fn visible_counts_need_the_viewers_scan_and_both_teams_when_perceived() {
    let (db, mut view, ids) = world(&[("boat", 1, [10.0, 0.0, 0.0]), ("boat", 1, [20.0, 0.0, 0.0]), ("boat", 1, [30.0, 0.0, 0.0])]);
    view.scanned = vec![(PlayerId(0), vec![ids[0], ids[2]])];
    view.perceived_owners = vec![(ids[2], PlayerId(0))];
    let rt = runtime(db, view, &ids, &[[0.0, 0.0, 0.0]]);
    assert_eq!(int(&rt, "A2.CountVisibleUnitsNearPoint(-1, 'P', 100, 1, false, nil, 0)"), 3);
    assert_eq!(int(&rt, "A2.CountVisibleUnitsNearPoint(0, 'P', 100, 1, false, nil, 0)"), 2, "only what team 0 scans");
    assert_eq!(int(&rt, "A2.CountVisibleUnitsNearPoint(0, 'P', 100, 1, true, nil, 0)"), 1, "perceived as team 0: not counted for team 1");
    assert_eq!(int(&rt, "A2.CountVisibleUnitsNearPoint(-1, 'P', 100, 0, true, nil, 0)"), 0, "the real team must match too");
}

#[test]
fn rectangles_are_inclusive_and_the_second_counts_other_odfs() {
    let (db, view, ids) = world(&[
        ("boat", 0, [100.0, 500.0, 50.0]),
        ("boat", 0, [101.0, 0.0, 0.0]),
        ("base", 0, [0.0, 0.0, 100.0]),
        ("rock", 0, [50.0, 0.0, 50.0]),
    ]);
    let rt = runtime(db, view, &ids, &[[0.0, 0.0, 0.0], [100.0, 0.0, 100.0], [100.0, 0.0, 0.0]]);
    assert_eq!(int(&rt, "A2.CountUnitsInRectangle('P', -1, nil, 0, 1)"), 3, "edges included, height ignored, any type");
    assert_eq!(int(&rt, "A2.CountUnitsInRectangle('P', 0, 'boat', 1, 0)"), 1, "either corner order");
    assert_eq!(int(&rt, "A2.CountUnitsInRectangle('P', 0, nil, 0, 3)"), 0, "no point 3");
    assert_eq!(int(&rt, "A2.CountUnitsInRectangle2('P', -1, 'boat', 0, 1)"), 2, "everything but boats");
    assert_eq!(int(&rt, "A2.CountUnitsInRectangle2('P', -1, nil, 0, 1)"), 3, "a nil ODF matches nothing, so all count");
}

#[test]
fn nearest_object_near_path_uses_the_first_point() {
    let (db, view, ids) = world(&[("boat", 0, [50.0, 0.0, 0.0]), ("boat", 0, [80.0, 0.0, 0.0]), ("boat", 0, [1000.0, 0.0, 0.0])]);
    let rt = runtime(db, view, &ids, &[[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0]]);
    assert_eq!(int(&rt, "A2.GetNearestObjectNearPath('P', -1, -1, nil, -1, false)"), int(&rt, "u1"));
    assert_eq!(int(&rt, "A2.GetNearestObjectNearPath('P', 10, -1, nil, -1, false)"), 0, "radius from point 0");
    assert_eq!(int(&rt, "A2.GetNearestObjectNearPath('Nowhere', -1, -1, nil, -1, false)"), 0);
}

#[test]
fn nearest_object_and_vehicle_skip_nothing_but_the_centre_and_dead_centres_answer_zero() {
    let (db, mut view, ids) = world(&[
        ("boat", 0, [0.0, 0.0, 0.0]),
        ("base", 1, [5.0, 0.0, 0.0]),
        ("boat", 1, [50.0, 900.0, 0.0]),
        ("boat", 1, [60.0, 0.0, 0.0]),
        ("rock", 0, [3.0, 0.0, 0.0]),
    ]);
    derelict(&mut view, ids[2]);
    let rt = runtime(db, view, &ids, &[[100.0, 0.0, 0.0], [70.0, 0.0, 0.0]]);
    assert_eq!(int(&rt, "A2.GetNearestObject(u1)"), int(&rt, "u5"), "any type");
    assert_eq!(int(&rt, "A2.GetNearestVehicle(u1)"), int(&rt, "u2"), "a station carries the craft bit too");
    assert_eq!(int(&rt, "A2.GetNearestVehicle(u2)"), int(&rt, "u1"), "not the moon");
    assert_eq!(int(&rt, "A2.GetNearestVehicle(u4)"), int(&rt, "u3"), "derelict included, ground plane");
    assert_eq!(int(&rt, "A2.GetNearestObject(u5)"), 0, "a moon is no centre");
    assert_eq!(int(&rt, "A2.GetNearestVehicle(123456)"), 0, "the original crashes here");
    assert_eq!(int(&rt, "A2.GetNearestVehicle('P', 0)"), int(&rt, "u4"));
    assert_eq!(int(&rt, "A2.GetNearestVehicle('P', -3)"), int(&rt, "u4"), "clamped to the first point");
    assert_eq!(int(&rt, "A2.GetNearestVehicle('P', 99)"), int(&rt, "u4"), "clamped to the last point");
    assert_eq!(int(&rt, "A2.GetNearestVehicle('Nowhere', 0)"), 0);
}

#[test]
fn nearest_starbase_is_3d_and_nearest_repair_facility_needs_sight_and_a_team() {
    let (db, mut view, ids) = world(&[
        ("boat", 0, [0.0, 0.0, 0.0]),
        ("base", 0, [10.0, 100.0, 0.0]),
        ("base", 0, [60.0, 0.0, 0.0]),
        ("base", 1, [5.0, 0.0, 0.0]),
        ("dock", 0, [20.0, 0.0, 0.0]),
        ("yard", 0, [30.0, 0.0, 0.0]),
        ("yard", 0, [40.0, 0.0, 0.0]),
        ("yard", 0, [300.0, 0.0, 0.0]),
    ]);
    derelict(&mut view, ids[5]);
    view.scanned = vec![(PlayerId(0), vec![ids[0], ids[4], ids[5], ids[6]])];
    let rt = runtime(db, view, &ids, &[]);
    assert_eq!(int(&rt, "A2.GetNearestStarbase(u1, 0)"), int(&rt, "u3"), "3D: the raised base is further");
    assert_eq!(int(&rt, "A2.GetNearestStarbase(u1, -1)"), int(&rt, "u4"));
    assert_eq!(int(&rt, "A2.GetNearestStarbase(9999, 0)"), 0);
    assert_eq!(int(&rt, "A2.GetNearestRepairFacility(u1, 0)"), int(&rt, "u7"), "not the dock, not the derelict, not the unseen yard");
    assert_eq!(int(&rt, "A2.GetNearestRepairFacility(u1, -1)"), 0, "a negative team sees nothing");
    assert_eq!(int(&rt, "A2.GetNearestRepairFacility(u1, 1)"), 0);
}

/// The repair search's list holds the starbases: one whose ODF makes it repair is found, a plain
/// one is not.
#[test]
fn a_starbase_that_repairs_is_a_repair_facility() {
    let (db, mut view, ids) = world(&[
        ("boat", 0, [0.0, 0.0, 0.0]),
        ("base", 0, [5.0, 0.0, 0.0]),
        ("drydock", 0, [10.0, 0.0, 0.0]),
        ("yard", 0, [20.0, 0.0, 0.0]),
    ]);
    view.scanned = vec![(PlayerId(0), ids.clone())];
    let rt = runtime(db, view, &ids, &[]);
    assert_eq!(int(&rt, "A2.GetNearestRepairFacility(u1, 0)"), int(&rt, "u3"));
}

#[test]
fn find_game_event_answers_zero_for_a_miss_and_for_the_first_event() {
    let (db, view, ids) = world(&[]);
    let rt = runtime(db, view, &ids, &[]);
    assert_eq!(int(&rt, "A2.FindGameEvent('Alpha')"), 1);
    assert_eq!(int(&rt, "A2.FindGameEvent('Quiet')"), 0);
    assert_eq!(int(&rt, "A2.FindGameEvent('alpha')"), 0, "case counts");
    assert_eq!(int(&rt, "A2.FindGameEvent('none')"), 0);
    assert_eq!(int(&rt, "A2.FindGameEvent(nil)"), 0);
}

/// A name repeated in the events file answers its first block, and every later block keeps its
/// own number: the repeat is counted.
#[test]
fn find_game_event_counts_every_block_of_the_file() {
    let (_, view, ids) = world(&[]);
    let db = std::sync::Arc::new(crate::api::area_search::test_world::db().with_game_events(
        ["Quiet", "Alpha", "Quiet", "Beta"].map(String::from).to_vec(),
    ));
    let rt = runtime(db, view, &ids, &[]);
    assert_eq!((int(&rt, "A2.FindGameEvent('Quiet')"), int(&rt, "A2.FindGameEvent('Beta')")), (0, 3));
}

#[test]
fn input_control_pointer_reads_the_hosts_current_value() {
    let (db, view, ids) = world(&[]);
    let rt = runtime(db, view, &ids, &[]);
    rt.eval::<()>("held = A2.GetInputControlPointer('Fire'); other = A2.GetInputControlPointer('nothing')").unwrap();
    assert_eq!(int(&rt, "held()"), 0);
    rt.eval::<()>("A2.inputControls.fire = 1").unwrap();
    assert_eq!((int(&rt, "held()"), int(&rt, "other()")), (1, 0), "read at each call; an unknown control reads 0");
    rt.eval::<()>("A2.inputControls.fire = nil").unwrap();
    assert_eq!(int(&rt, "held()"), 0);
}

/// `CountVisibleUnitsNearObject`: round the object in the ground plane, edges included, what its
/// team scans, the object itself included, no derelicts; `perceived` adds the perceived team.
#[test]
fn visible_units_near_an_object_are_what_its_team_scans_round_it() {
    let (db, mut view, ids) = world(&[
        ("boat", 0, [0.0, 0.0, 0.0]),
        ("boat", 1, [100.0, 900.0, 0.0]),
        ("boat", 1, [0.0, 0.0, 50.0]),
        ("boat", 1, [0.0, 0.0, 60.0]),
        ("base", 1, [30.0, 0.0, 0.0]),
        ("boat", 1, [5000.0, 0.0, 0.0]),
    ]);
    derelict(&mut view, ids[3]);
    view.scanned = vec![(PlayerId(0), ids[..5].to_vec())];
    view.perceived_owners = vec![(ids[2], PlayerId(0))];
    let rt = runtime(db, view, &ids, &[]);
    assert_eq!(int(&rt, "A2.CountVisibleUnitsNearObject(u1, 100, 1, false, nil)"), 3, "at the edge, height ignored; the derelict left out");
    assert_eq!(int(&rt, "A2.CountVisibleUnitsNearObject(u1, 100, -1, false, nil)"), 4, "the object itself counts");
    assert_eq!(int(&rt, "A2.CountVisibleUnitsNearObject(u1, -1, 1, false, nil)"), 3, "any distance, but only what team 0 scans");
    assert_eq!(int(&rt, "A2.CountVisibleUnitsNearObject(u1, 100, 1, false, 'base')"), 1, "a station too");
    assert_eq!(int(&rt, "A2.CountVisibleUnitsNearObject(u1, 100, 1, true, nil)"), 2, "the one perceived as team 0 drops out");
    assert_eq!(int(&rt, "A2.CountVisibleUnitsNearObject(u1, 100, 0, true, nil)"), 1, "real team 0 and perceived team 0: only u1");
    assert_eq!(int(&rt, "A2.CountVisibleUnitsNearObject(0, 100, -1, false, nil)"), 0);
}
