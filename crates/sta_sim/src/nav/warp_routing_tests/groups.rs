//! Groups on a warp move past a planet's field that only their edge would cross: the leader's own line is
//! clear of it, or it goes round, and a follower's place beside it lies in the field. On the scene's small
//! craft and the wide one, whose places lie far apart.

use super::*;
use crate::command::MoveMode;

/// What a group did on its way.
#[derive(Debug, Default)]
pub(super) struct GroupFlight {
    /// Craft that were inside the field as the warp gate counts it, on any tick.
    pub entered: usize,
    /// Times a craft left warp.
    pub leaves: usize,
    /// The farthest any craft fell behind the foremost, along the way.
    pub strung: Fixed,
    /// Ticks from the first craft's arrival to the last's; `None` if one never arrived.
    pub spread: Option<u32>,
    /// Whether the leader was among those inside.
    pub leader_entered: bool,
    /// The leader's nearest approach to the planet's centre.
    pub leader_nearest: Fixed,
    pub digest: u64,
}

/// Nine craft in a block three wide round `centre`, 80 apart.
pub(super) fn block(sim: &mut Sim, odf: &str, centre: Vec3) -> Vec<EntityId> {
    (0..9).map(|i| craft_of(sim, odf, Vec3 { x: centre.x + n(80 * (i % 3 - 1)), y: Fixed::ZERO, z: centre.z + n(80 * (i / 3 - 1)) })).collect()
}

/// Flies the nine craft from round `start` to `goal` (along z) past `planet`, for at most three minutes.
pub(super) fn fly_group(db: &Arc<ContentDb>, odf: &str, planet: Vec3, start: Vec3, goal: Vec3, mode: MoveMode) -> GroupFlight {
    let mut sim = game(db, &[planet]);
    let ids = block(&mut sim, odf, start);
    let first = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::MoveWarp { units: ids.clone(), to: goal, queue: false, mode: Some(mode) }) };
    let mut f = GroupFlight::default();
    let mut inside = vec![false; ids.len()];
    let mut was_out = vec![false; ids.len()];
    let mut arrived: Vec<Option<u32>> = vec![None; ids.len()];
    let reach = field() + db.unit(db.key(odf).unwrap()).unwrap().class_radius();
    let mut leader = None;
    f.leader_nearest = n(100_000);
    for i in 0..180 * HZ {
        sim.step(if i == 0 { std::slice::from_ref(&first) } else { &[] });
        if i == 0 {
            leader = sim.group_of(ids[0]).map(|g| g.leader);
        }
        let mut z = Vec::new();
        for (k, id) in ids.iter().enumerate() {
            let u = sim.unit(*id).unwrap();
            let d = distance(u.pos, planet);
            if Some(*id) == leader {
                f.leader_nearest = f.leader_nearest.min(d);
                f.leader_entered |= d < reach;
            }
            if d < reach {
                inside[k] = true;
            }
            let out = sim.approach_warp.phase(*id) == Some(WARP_OUT);
            f.leaves += usize::from(out && !was_out[k]);
            was_out[k] = out;
            if arrived[k].is_none() && u.target.is_none() && u.speed == Fixed::ZERO && i > HZ {
                arrived[k] = Some(i);
            }
            z.push(u.pos.z);
        }
        if arrived.iter().all(Option::is_none) {
            let (lo, hi) = (z.iter().copied().fold(z[0], Fixed::min), z.iter().copied().fold(z[0], Fixed::max));
            f.strung = f.strung.max(hi - lo);
        }
        if arrived.iter().all(Option::is_some) {
            break;
        }
    }
    f.entered = inside.iter().filter(|i| **i).count();
    if let Some(ticks) = arrived.iter().copied().collect::<Option<Vec<u32>>>() {
        f.spread = Some(ticks.iter().max().unwrap() - ticks.iter().min().unwrap());
    }
    f.digest = sim.digest();
    f
}

const MODES: [MoveMode; 2] = [MoveMode::Formation, MoveMode::Group];

fn seconds(ticks: u32) -> f32 {
    ticks as f32 / HZ as f32
}

#[test]
fn no_member_of_a_group_whose_leader_passes_beside_a_field_enters_it() {
    let db = db(true, None);
    for mode in MODES {
        // The leader's line is clear of the field, on either side of it and from near and far.
        for (x, from) in [(440, 1500), (-440, 3000), (560, 3000)] {
            let f = fly_group(&db, WIDE, v(0, 0), v(x, -from), v(x, 3000), mode);
            assert_eq!((f.entered, f.leaves), (0, 9), "{mode:?} at {x} from {from}: every craft stays out and at warp until its goal: {f:?}");
            let spread = f.spread.expect("all arrive");
            assert!(seconds(spread) <= 1.0, "{mode:?} at {x} from {from}: they arrive together: {f:?}");
            assert!(f.strung < n(900), "{mode:?} at {x} from {from}: none falls behind: {f:?}");
        }
    }
}

#[test]
fn no_member_of_a_group_whose_leader_goes_round_a_field_enters_it() {
    let db = db(true, None);
    for mode in MODES {
        for odf in [SMALL, WIDE] {
            for (x, from) in [(320, 1500), (-380, 3000), (320, 3000)] {
                let f = fly_group(&db, odf, v(0, 0), v(x, -from), v(x, 3000), mode);
                assert_eq!(f.entered, 0, "{odf} {mode:?} at {x} from {from}: {f:?}");
                assert!(!f.leader_entered && f.leader_nearest >= footprint(db.unit(db.key(odf).unwrap()).unwrap().class_radius()) - n(CELL), "the leader keeps its distance: {f:?}");
                let spread = f.spread.expect("all arrive");
                assert!(seconds(spread) <= 1.5, "{odf} {mode:?} at {x} from {from}: they arrive together: {f:?}");
            }
        }
    }
}

/// The leader flies planner's points at warp without leaving it; a follower in a group move, whose route is
/// the leader's shifted by its slot, does the same.
#[test]
fn a_follower_in_a_group_move_stays_at_warp_through_the_points_of_its_shifted_route() {
    let db = db(true, None);
    let f = fly_group(&db, WIDE, v(0, 0), v(320, -3000), v(320, 3000), MoveMode::Group);
    assert_eq!(f.leaves, 9, "each craft leaves warp once, before its goal: {f:?}");
}

/// A field the goal lies in is flown into as before, and so is the way out of one the group starts in.
#[test]
fn a_group_still_flies_to_places_inside_a_field_and_out_of_one() {
    let db = db(true, None);
    for mode in MODES {
        for odf in [SMALL, WIDE] {
            let into = fly_group(&db, odf, v(0, 0), v(200, -3000), v(200, -150), mode);
            assert!(into.spread.is_some() && into.entered > 0, "{odf} {mode:?}: all arrive at a goal inside: {into:?}");
            let out = fly_group(&db, odf, v(0, 0), v(150, 200), v(150, 3000), mode);
            assert!(out.spread.is_some() && out.entered > 0, "{odf} {mode:?}: all arrive from a start inside: {out:?}");
        }
    }
}

/// The field is grown by the largest hull of the group for every member, so a wide craft on the track of a
/// small one is not stopped by the gate.
#[test]
fn a_group_of_small_and_wide_craft_keeps_every_hull_out_of_the_field() {
    let db = db(true, None);
    for mode in MODES {
        let planet = v(0, 0);
        let mut sim = game(&db, &[planet]);
        let mut ids = vec![craft(&mut sim, v(0, -2000))];
        ids.extend([-300, 300].map(|x| craft_of(&mut sim, WIDE, v(x, -2300))));
        let first = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::MoveWarp { units: ids.clone(), to: v(0, 3000), queue: false, mode: Some(mode) }) };
        let wide = db.unit(db.key(WIDE).unwrap()).unwrap().class_radius();
        let mut nearest = [n(100_000); 3];
        for i in 0..120 * HZ {
            sim.step(if i == 0 { std::slice::from_ref(&first) } else { &[] });
            for (k, id) in ids.iter().enumerate() {
                nearest[k] = nearest[k].min(distance(sim.unit(*id).unwrap().pos, planet));
            }
        }
        assert!(ids.iter().all(|id| sim.unit(*id).unwrap().pos.z > n(2500)), "{mode:?}: they all got past");
        assert!(nearest[0] >= field() + hull(&db), "{mode:?}: the small craft: {nearest:?}");
        assert!(nearest[1..].iter().all(|d| *d >= field() + wide), "{mode:?}: no wide craft in the field: {nearest:?}");
    }
}

/// A goal beyond the field that only the group's largest hull would reach into it from: the small leader still
/// goes round, as it does alone.
#[test]
fn a_goal_just_outside_a_field_is_flown_to_round_it_in_a_mixed_group_too() {
    let db = db(true, None);
    let wide = db.unit(db.key(WIDE).unwrap()).unwrap().class_radius();
    let goal = v(0, 385);
    assert!(goal.z > footprint(hull(&db)) && goal.z < footprint(wide), "between the two footprints");
    for mode in MODES {
        let mut sim = game(&db, &[v(0, 0)]);
        let mut ids = vec![craft(&mut sim, v(0, -2000))];
        ids.extend([-300, 300].map(|x| craft_of(&mut sim, WIDE, v(x, -2300))));
        let small = ids[0];
        let first = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::MoveWarp { units: ids, to: goal, queue: false, mode: Some(mode) }) };
        let mut nearest = n(100_000);
        for i in 0..120 * HZ {
            sim.step(if i == 0 { std::slice::from_ref(&first) } else { &[] });
            if i == 0 {
                assert_eq!(sim.group_of(small).map(|g| g.leader), Some(small), "{mode:?}: the small craft leads");
            }
            nearest = nearest.min(distance(sim.unit(small).unwrap().pos, v(0, 0)));
        }
        assert!(nearest >= field(), "{mode:?}: it goes round: {nearest:?}");
    }
}

#[test]
fn a_group_on_its_way_round_a_field_runs_the_same_twice_and_from_a_snapshot() {
    let db = db(true, None);
    for mode in MODES {
        let run = || fly_group(&db, WIDE, v(0, 0), v(380, -1500), v(380, 3000), mode).digest;
        assert_eq!(run(), run(), "{mode:?}");
        let mut sim = game(&db, &[v(0, 0)]);
        let ids = block(&mut sim, WIDE, v(380, -1500));
        sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::MoveWarp { units: ids, to: v(380, 3000), queue: false, mode: Some(mode) }) }]);
        for _ in 0..4 * HZ {
            sim.step(&[]);
        }
        let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        for _ in 0..6 * HZ {
            sim.step(&[]);
            back.step(&[]);
            assert_eq!(sim.digest(), back.digest(), "{mode:?}");
        }
    }
}

/// Without the switch a group flies as before: the followers' places are not moved and no leg is planned.
#[test]
fn with_the_switch_off_the_followers_fly_into_the_field() {
    let db = db(false, None);
    let f = fly_group(&db, WIDE, v(0, 0), v(440, -1500), v(440, 3000), MoveMode::Formation);
    assert!(f.entered > 0, "{f:?}");
}
