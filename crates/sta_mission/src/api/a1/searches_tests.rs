//! The Armada I searches and counts no stock mission imports (#2028, B7a).

use crate::api::area_search::test_world::{derelict, runtime, world};
use crate::runtime::MissionRuntime;

fn int(rt: &MissionRuntime, script: &str) -> i64 {
    rt.eval::<i64>(&format!("return {script}")).unwrap_or_else(|e| panic!("{script}: {e}"))
}

#[test]
fn nearest_object_and_vehicle_answer_zero_for_a_dead_centre_and_clamp_the_path_index() {
    let (db, mut view, ids) = world(&[
        ("boat", 0, [0.0, 0.0, 0.0]),
        ("base", 1, [5.0, 0.0, 0.0]),
        ("boat", 1, [50.0, 0.0, 0.0]),
        ("boat", 1, [500.0, 0.0, 0.0]),
    ]);
    derelict(&mut view, ids[2]);
    let rt = runtime(db, view, &ids, &[[0.0, 0.0, 0.0], [480.0, 0.0, 0.0]]);
    assert_eq!(int(&rt, "A1.GetNearestObject(u1)"), int(&rt, "u2"));
    assert_eq!(int(&rt, "A1.GetNearestVehicle(u1)"), int(&rt, "u3"), "a ship, derelict included");
    assert_eq!(int(&rt, "A1.GetNearestObject(4242)"), 0, "the original crashes here");
    assert_eq!(int(&rt, "A1.GetNearestVehicle('P', 99)"), int(&rt, "u4"), "clamped to the last point");
    assert_eq!(int(&rt, "A1.GetNearestVehicle('P', -1)"), int(&rt, "u1"), "clamped to the first point");
    assert_eq!(int(&rt, "A1.GetNearestVehicle('Nowhere', 0)"), 0);
}

#[test]
fn yards_need_the_teams_sight_and_the_repair_form_skips_derelicts_and_docks() {
    let (db, mut view, ids) = world(&[
        ("boat", 0, [0.0, 0.0, 0.0]),
        ("dock", 0, [10.0, 0.0, 0.0]),
        ("yard", 0, [20.0, 0.0, 0.0]),
        ("yard", 0, [30.0, 0.0, 0.0]),
        ("yard", 0, [5.0, 0.0, 0.0]),
    ]);
    derelict(&mut view, ids[2]);
    view.scanned = vec![(sta_core::PlayerId(0), vec![ids[0], ids[1], ids[2], ids[3]])];
    let rt = runtime(db, view, &ids, &[]);
    assert_eq!(int(&rt, "A1.GetNearestShipyard(u1, 0, false)"), int(&rt, "u2"), "any yard; the unseen one is skipped");
    assert_eq!(int(&rt, "A1.GetNearestRepairFacility(u1, 0)"), int(&rt, "u4"), "not the dock, not the derelict");
    assert_eq!(int(&rt, "A1.GetNearestShipyard(u1, -1, true)"), 0, "team -1 sees nothing");
    assert_eq!(int(&rt, "A1.GetNearestShipyard(777, 0, true)"), 0);
}

#[test]
fn rectangle_and_visible_point_counts() {
    let (db, mut view, ids) = world(&[
        ("boat", 1, [50.0, 0.0, 50.0]),
        ("boat", 1, [150.0, 0.0, 50.0]),
        ("boat", 1, [60.0, 0.0, 0.0]),
    ]);
    view.scanned = vec![(sta_core::PlayerId(0), vec![ids[0]])];
    let rt = runtime(db, view, &ids, &[[0.0, 0.0, 0.0], [100.0, 0.0, 100.0]]);
    assert_eq!(int(&rt, "A1.CountUnitsInRectangle('P', 1, nil, 0, 1)"), 2);
    assert_eq!(int(&rt, "A1.CountUnitsInRectangle('P', 1, '', 0, 1)"), 0, "an empty ODF matches nothing");
    assert_eq!(int(&rt, "A1.CountUnitsInRectangle('P', 1, nil, 0, 2)"), 0, "no point 2");
    assert_eq!(int(&rt, "A1.CountVisibleUnitsNearPoint(-1, 'P', 100, 1, false, nil, 0)"), 2);
    assert_eq!(int(&rt, "A1.CountVisibleUnitsNearPoint(0, 'P', 100, 1, false, 'boat', 0)"), 1, "only what team 0 scans");
}

#[test]
fn find_game_event_and_the_strength_variables() {
    let (db, view, ids) = world(&[("boat", 0, [0.0, 0.0, 0.0]), ("boat", 1, [0.0, 0.0, 0.0]), ("base", 1, [0.0, 0.0, 0.0])]);
    let rt = runtime(db, view, &ids, &[]);
    assert_eq!((int(&rt, "A1.FindGameEvent('Alpha')"), int(&rt, "A1.FindGameEvent('Quiet')"), int(&rt, "A1.FindGameEvent('x')")), (1, 0, 0));
    assert_eq!(rt.eval::<(f64, f64)>("return A1.strength_team_1(), A1.strength_team_2()").unwrap(), (200.0, 0.0), "slot numbering: team 1 is seat 1; a station is a craft");
}
