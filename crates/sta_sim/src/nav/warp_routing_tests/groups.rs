//! Groups on a warp move past a planet's field that only their edge would cross: the leader's own line is
//! clear of it, or it goes round, and a follower's place beside it lies in the field. On the scene's small
//! craft and the wide one, whose places lie far apart.

use super::*;
use crate::command::MoveMode;
use crate::movement::approach::IN_WARP;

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

/// A goal beyond the field that only the group's largest hull would reach into it from: the small leader goes
/// round, as it does alone, and the wide craft with it. Each comes no nearer the planet than its own hull may
/// or, where its place at the goal is nearer, than that place, within a cell of the planner.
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
        sim.step(&[move_order(&ids, goal, mode, false, 0)]);
        assert_eq!(sim.group_of(ids[0]).map(|g| g.leader), Some(ids[0]), "{mode:?}: the small craft leads");
        let mut nearest = [n(100_000); 3];
        for _ in 0..120 * HZ {
            sim.step(&[]);
            for (near, id) in nearest.iter_mut().zip(&ids) {
                *near = (*near).min(distance(sim.unit(*id).unwrap().pos, v(0, 0)));
            }
        }
        for (k, (id, hull)) in ids.iter().zip([hull(&db), wide, wide]).enumerate() {
            let u = sim.unit(*id).unwrap();
            assert!(u.target.is_none() && distance(u.pos, goal) < n(600), "{mode:?}: craft {k} arrives: {:?}", u.pos.to_f32());
            let least = (field() + hull).min(distance(u.pos, v(0, 0))) - n(CELL);
            assert!(nearest[k] >= least, "{mode:?}: craft {k} came to {:?}, not under {least:?}; ends at {:?}", nearest[k], u.pos.to_f32());
        }
    }
}

fn move_order(ids: &[EntityId], to: Vec3, mode: MoveMode, queue: bool, seq: u32) -> Command {
    Command { player: PlayerId(1), seq, kind: CommandKind::Order(Order::MoveWarp { units: ids.to_vec(), to, queue, mode: Some(mode) }) }
}

/// Whether the craft is at warp although the way left to the point it steers at no longer allows it: its warp
/// is held up by the leader's. One tick's flight is left out.
fn held_at_warp(sim: &Sim, id: EntityId) -> bool {
    let u = sim.unit(id).unwrap();
    let Some(to) = u.target.filter(|_| sim.approach_warp.phase(id) == Some(IN_WARP)) else { return false };
    let lead = warp_lead(u.stats.warp_speed, u.stats.max_speed, sim.class_radius(u.def));
    distance(u.pos, to) + n(2) * u.stats.warp_speed / n(HZ as i32) < lead
}

/// In a mission script's fleet every ship's warp ends by its own way left (ADR 0011 G13), also while the leader
/// goes round a field; a player's group stays at warp with its leader there.
#[test]
fn a_script_fleets_followers_end_their_warp_by_their_own_way_left_on_the_way_round_too() {
    let db = db(true, None);
    for mode in MODES {
        let held = |script: bool| {
            let mut sim = game(&db, &[v(0, 0)]);
            let ids = block(&mut sim, WIDE, v(0, -3000));
            sim.step(&[move_order(&ids, v(0, 3000), mode, false, 0)]);
            if script {
                assert!(sim.groups.mark_script_fleet(&ids));
            }
            let mut held = 0;
            for _ in 0..60 * HZ {
                sim.step(&[]);
                held += ids.iter().filter(|&&id| sim.group_of(id).is_some_and(|g| g.leader != id) && held_at_warp(&sim, id)).count();
            }
            held
        };
        assert!(held(false) > 0, "{mode:?}: the scene has followers the rule holds at warp");
        assert_eq!(held(true), 0, "{mode:?}");
    }
}

/// A leader that is not at warp itself, here still in the field it starts in, holds nobody at warp: a follower
/// ahead of it would fly circles round its place.
#[test]
fn a_leader_that_is_not_at_warp_holds_no_follower_at_warp() {
    let db = db(true, None);
    let planets = [v(0, 0), v(0, 2200)];
    let mut sim = game(&db, &planets);
    let ids = block(&mut sim, WIDE, v(0, 900));
    sim.step(&[move_order(&ids, v(0, 6000), MoveMode::Formation, false, 0)]);
    let leader = sim.group_of(ids[0]).unwrap().leader;
    sim.unit_mut(leader).unwrap().pos = v(0, 150);
    let mut alone = 0;
    for _ in 0..60 * HZ {
        sim.step(&[]);
        if sim.group_of(leader).is_none() || sim.approach_warp.phase(leader).is_some() {
            break;
        }
        for &id in ids.iter().filter(|&&id| id != leader) {
            alone += usize::from(sim.approach_warp.phase(id) == Some(IN_WARP));
            assert!(!held_at_warp(&sim, id), "{id:?} is held at warp at {:?}", sim.unit(id).unwrap().pos.to_f32());
        }
    }
    assert!(alone > 0, "the scene has followers at warp while the leader is not");
}

/// How often each of `ids` leaves warp in `ticks`.
fn leaves(sim: &mut Sim, ids: &[EntityId], ticks: u32) -> Vec<u32> {
    let mut out = vec![0; ids.len()];
    let mut was = vec![false; ids.len()];
    for _ in 0..ticks {
        sim.step(&[]);
        for (k, id) in ids.iter().enumerate() {
            let now = sim.approach_warp.phase(*id) == Some(WARP_OUT);
            out[k] += u32::from(now && !was[k]);
            was[k] = now;
        }
    }
    out
}

/// The leader of a group move is lost on the way: the craft that takes over still flies its shifted route, and
/// leaves warp once, before its goal.
#[test]
fn a_craft_that_takes_over_a_group_move_stays_at_warp_through_its_points() {
    let db = db(true, None);
    let mut sim = game(&db, &[v(0, 0)]);
    let ids = block(&mut sim, WIDE, v(320, -3000));
    sim.step(&[move_order(&ids, v(320, 3000), MoveMode::Group, false, 0)]);
    let leader = sim.group_of(ids[0]).unwrap().leader;
    assert!(sim.despawn(leader, None));
    sim.step(&[]);
    let heir = ids.iter().filter(|id| **id != leader).find_map(|id| sim.group_of(*id)).unwrap().leader;
    assert!(sim.movement.course(heir).is_some_and(|c| !c.waypoints.is_empty()), "it has points on its way");
    assert_eq!(leaves(&mut sim, &[heir], 60 * HZ), [1]);
}

/// With more warp moves queued behind the first, also one back to the same destination, a follower's warp ends at
/// the first destination, as its leader's does.
#[test]
fn queued_legs_do_not_keep_the_followers_at_warp_past_the_first_goal() {
    let db = db(true, None);
    for back in [false, true] {
        let mut sim = game(&db, &[v(0, 0)]);
        let ids = block(&mut sim, WIDE, v(320, -3000));
        sim.step(&[move_order(&ids, v(320, 3000), MoveMode::Group, false, 0)]);
        sim.step(&[move_order(&ids, v(320, 9000), MoveMode::Group, true, 1)]);
        if back {
            sim.step(&[move_order(&ids, v(320, 3000), MoveMode::Group, true, 2)]);
        }
        let mut ended = vec![None; ids.len()];
        for _ in 0..30 * HZ {
            sim.step(&[]);
            for (end, id) in ended.iter_mut().zip(&ids) {
                let u = sim.unit(*id).unwrap();
                if end.is_none() && sim.approach_warp.phase(*id) == Some(WARP_OUT) {
                    *end = u.target.map(|to| (u.pos.z < to.z && to.z < n(5000), distance(u.pos, to), warp_lead(u.stats.warp_speed, u.stats.max_speed, sim.class_radius(u.def))));
                }
            }
        }
        for (id, end) in ids.iter().zip(&ended) {
            let (first, left, lead) = end.unwrap_or_else(|| panic!("{id:?} never leaves warp"));
            assert!(first && left >= lead * n(9) / n(10), "back {back}, {id:?}: {left:?} before its first place, not {lead:?}");
        }
    }
}

/// In a group move of craft far apart a point on the way can lie as near the destination as a follower's place
/// there: the warp ends before the place, not before that point.
#[test]
fn a_point_near_the_goal_does_not_end_the_warp_of_a_wide_groups_followers() {
    let db = db(true, None);
    for gap in [200, 300] {
        let mut sim = game(&db, &[v(0, 0)]);
        let ids: Vec<_> = (0..9).map(|i| craft_of(&mut sim, WIDE, v(320 + gap * (i % 3 - 1), -4000 + gap * (i / 3 - 1)))).collect();
        sim.step(&[move_order(&ids, v(320, 1200), MoveMode::Group, false, 0)]);
        let mut ended = vec![false; ids.len()];
        for _ in 0..60 * HZ {
            sim.step(&[]);
            for (ended, id) in ended.iter_mut().zip(&ids) {
                let u = sim.unit(*id).unwrap();
                if !*ended && sim.approach_warp.phase(*id) == Some(WARP_OUT) {
                    *ended = true;
                    let (left, lead) = (distance(u.pos, u.target.unwrap()), warp_lead(u.stats.warp_speed, u.stats.max_speed, sim.class_radius(u.def)));
                    assert!(left <= lead, "{gap} apart, {id:?}: {left:?} before its place, not {lead:?}");
                }
            }
        }
        assert!(ended.iter().all(|e| *e), "{gap} apart: {ended:?}");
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
