//! ADR 0011 G5, the solids rule: formation followers whose slot would put their body into a
//! solid follow the leader's track instead and return to their slot once it is clear.
//!
//! Authored data only (`fake::db_with_formations()` and synthetic units built in code; no game
//! files, ADR 0003). The rule is STA64's own, not measured.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MoveStats, Profile, Region, RegionKind, RegionShape, Rules, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, MoveMode, Order};
use sta_sim::group::rotate_offset;
use sta_sim::movement::FORM_LINE;
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

fn fx(n: i32) -> Fixed {
    Fixed::from_int(n)
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: fx(x), y: Fixed::ZERO, z: fx(z) }
}

fn dist_xz(a: Vec3, b: Vec3) -> f32 {
    let dx = a.x - b.x;
    let dz = a.z - b.z;
    (dx * dx + dz * dz).sqrt().to_f32()
}

fn seat(id: u8) -> PlayerSetup {
    PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human }
}

/// Armada II content: a craft of `radius` (body three quarters of it) and a planet (radius 300,
/// solid 225).
fn db(radius: i32) -> Arc<ContentDb> {
    let base = sta_content::fake::db_with_formations();
    let mut b = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_moon" {
            u.radius = fx(300);
        }
        b = b.unit(u);
    }
    let mut light = UnitDef::new("fx_light", "craft");
    light.race = "fx".into();
    light.movement = MoveStats::from_f32(160.0, 1.5, 1.5, 1.2, 0.3);
    light.hull = fx(300);
    light.radius = fx(radius);
    light.stats.ship_type = Some("b".into());
    let mut heavy = light.clone();
    heavy.odf = "fx_heavy".into();
    heavy.radius = fx(radius * 2);
    let db = b.unit(light).unit(heavy).build().expect("builds").with_formations(base.formations().clone()).with_rules(Rules::default());
    Arc::new(db)
}

fn sim(radius: i32, regions: Vec<Region>) -> Sim {
    let mut map = MapDef::empty();
    map.regions = regions;
    Sim::from_setup(&GameSetup {
        seed: 17,
        map: Arc::new(map),
        content: db(radius),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    })
}

fn order(seq: u32, o: Order) -> Command {
    Command { player: PlayerId(0), seq, kind: CommandKind::Order(o) }
}

fn spawn(sim: &mut Sim, odf: &str, player: u8, pos: Vec3) -> EntityId {
    let key = sim.content().expect("content").key(odf).expect("unit defined");
    sim.spawn_def(key, PlayerId(player), pos, (Fixed::ZERO, Fixed::ONE)).expect("spawns")
}

/// Three craft `spacing` apart across the way, ordered in `mode` from z = 0 to z = 5000 (with
/// `kind`, a SIM-02 formation, or the content's formation when `None`).
fn three(sim: &mut Sim, spacing: i32, mode: MoveMode, kind: Option<u8>) -> [EntityId; 3] {
    let ids = [spawn(sim, "fx_light", 0, v(-spacing, 0)), spawn(sim, "fx_light", 0, v(0, 0)), spawn(sim, "fx_light", 0, v(spacing, 0))];
    let mut cmds = Vec::new();
    if let Some(kind) = kind {
        cmds.push(order(0, Order::Formation { units: ids.to_vec(), kind }));
    }
    cmds.push(order(1, Order::Move { units: ids.to_vec(), to: v(0, 5000), queue: false, mode: Some(mode) }));
    sim.step(&cmds);
    ids
}

/// An asteroid field of `radius` at `(x, z)`.
fn field(x: i32, z: i32, radius: i32) -> Region {
    Region { kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Sphere { centre: v(x, z), radius: fx(radius) } }
}

/// Each follower's distance across the leader's heading from its live slot (the leader's
/// position plus its rotated offset).
fn cross_errors(sim: &Sim, ids: &[EntityId]) -> Vec<f32> {
    let g = sim.group_of(ids[0]).expect("group").clone();
    let leader = sim.unit(g.leader).unwrap();
    let (hx, hz) = (leader.heading.0.to_f32(), leader.heading.1.to_f32());
    ids.iter()
        .filter(|&&id| id != g.leader)
        .map(|&id| {
            let rot = rotate_offset(g.offset_from_leader(id).unwrap(), leader.heading);
            let p = sim.unit(id).unwrap().pos;
            let (dx, dz) = ((p.x - leader.pos.x - rot.x).to_f32(), (p.z - leader.pos.z - rot.z).to_f32());
            (dx * hz - dz * hx).abs()
        })
        .collect()
}

/// Two asteroid fields leave a gap 40 wider than a large craft's body (body 195) on the line
/// of flight: the leader plans for its largest member and flies straight through, but the
/// slots to either side lie in the fields. Every member files through the gap on the leader's
/// track (none goes round the outside of a field, which splits the group), none is held at a
/// field (no blocked order), and the formation re-forms beyond the gap: each follower closes on
/// its slot's line and ends in its slot.
#[test]
fn a_formation_files_through_a_narrow_gap_behind_its_leader_and_re_forms() {
    let (gap_z, half, r) = (1500, 215, 200);
    let mut sim = sim(260, vec![field(-(half + r), gap_z, r), field(half + r, gap_z, r)]);
    let ids = three(&mut sim, 540, MoveMode::Formation, None);
    let g = sim.group_of(ids[0]).expect("group").clone();
    let leader = g.leader;
    let mut blocked = 0;
    let mut through = [false; 3];
    let (mut exit, mut across): (Option<Vec<f32>>, Option<Vec<f32>>) = (None, None);
    for _ in 0..3000 {
        let out = sim.step(&[]);
        blocked += out.events.iter().filter(|e| matches!(e, SimEvent::OrderBlocked { .. })).count();
        for (k, &id) in ids.iter().enumerate() {
            let p = sim.unit(id).unwrap().pos;
            if (p.z - fx(gap_z)).abs() < fx(30) {
                assert!(p.x.abs() < fx(half), "{id:?} passed outside the gap at {:?}", p.to_f32());
                // Filing behind the leader, no follower overtakes it in the gap.
                assert!(id == leader || sim.unit(leader).unwrap().pos.z > p.z, "{id:?} overtook the leader in the gap");
                through[k] = true;
            }
        }
        // Beyond the gap each follower steers at its slot again and closes on its slot's line:
        // slowly, as its slot point lies at the far destination, and along the line it catches
        // up only on arrival, flying at the leader's speed.
        let lz = sim.unit(leader).unwrap().pos.z;
        if lz > fx(2400) && exit.is_none() {
            exit = Some(cross_errors(&sim, &ids));
        }
        if lz > fx(4200) && across.is_none() {
            across = Some(cross_errors(&sim, &ids));
        }
        if ids.iter().all(|&id| sim.unit(id).unwrap().target.is_none()) {
            break;
        }
    }
    assert_eq!(blocked, 0, "a member was held at a field");
    assert_eq!(through, [true; 3], "every member passes through the gap");
    let (exit, across) = (exit.expect("the leader passed the gap"), across.expect("the leader neared the end"));
    for (a, b) in across.iter().zip(&exit) {
        assert!(*a + 50.0 < *b, "the followers close on their slots' lines beyond the gap: {exit:?} -> {across:?}");
    }
    // Re-formed: every member ends at the leader's position plus its offset (within 20: the
    // leader's last turn swings the offsets a little).
    let lu = sim.unit(leader).unwrap();
    for &id in &ids {
        let u = sim.unit(id).unwrap();
        assert!(u.target.is_none(), "{id:?} did not arrive, at {:?}", u.pos.to_f32());
        let rot = rotate_offset(g.offset_from_leader(id).unwrap(), lu.heading);
        let slot = Vec3 { x: lu.pos.x + rot.x, y: lu.pos.y, z: lu.pos.z + rot.z };
        assert!(dist_xz(u.pos, slot) < 20.0, "{id:?} ended off its slot {:?}, at {:?}", slot.to_f32(), u.pos.to_f32());
    }
}

/// A group move past a planet: the leader's route turns round it, and a follower on the planet's
/// side would have its shifted turning point inside the planet. That point is left out: no
/// point on a follower's way puts its body into the planet.
#[test]
fn a_group_moves_points_on_the_way_stay_out_of_solids() {
    let mut sim = sim(60, Vec::new());
    let planet = spawn(&mut sim, "fx_moon", 1, v(0, 1500));
    let centre = sim.unit(planet).unwrap().pos;
    let ids = three(&mut sim, 140, MoveMode::Group, None);
    let leader = sim.group_of(ids[0]).expect("group").leader;
    let mut turns = 0;
    for &id in ids.iter().filter(|&&id| id != leader) {
        let mut way: Vec<Vec3> = sim.unit(id).and_then(|u| u.target).into_iter().collect();
        way.extend(sim.course(id).map(|c| c.waypoints.clone()).unwrap_or_default());
        way.pop();
        turns += way.len();
        for p in way {
            let d = dist_xz(p, centre);
            assert!(d >= 225.0 + 45.0, "{id:?} has a point on its way in the planet: {:?}", p.to_f32());
        }
    }
    assert!(turns > 0, "the followers' routes turn round the planet");
}

/// Fields well clear of every slot lane change nothing: tick for tick the formation flies as it
/// does in open space.
#[test]
fn the_open_space_formation_is_unchanged() {
    for mode in [MoveMode::Formation, MoveMode::Group] {
        let mut open = sim(25, Vec::new());
        let ids = three(&mut open, 60, mode, Some(FORM_LINE));
        let mut beside = sim(25, vec![field(-1500, 2000, 200), field(1500, 2000, 200)]);
        let ids_beside = three(&mut beside, 60, mode, Some(FORM_LINE));
        for tick in 0..1500 {
            open.step(&[]);
            beside.step(&[]);
            for (&a, &b) in ids.iter().zip(&ids_beside) {
                assert_eq!(open.unit(a).unwrap().pos, beside.unit(b).unwrap().pos, "{mode:?}: tick {tick}");
            }
        }
    }
}

/// The craft of [`through_gap_of`], just ordered.
fn before_gap(half: i32, n: usize, x: i32, mode: MoveMode) -> (Sim, Vec<EntityId>) {
    before_gap_to(half, n, x, mode, 5000)
}

/// [`before_gap`] with the destination at `to`.
fn before_gap_to(half: i32, n: usize, x: i32, mode: MoveMode, to: i32) -> (Sim, Vec<EntityId>) {
    let mut map = MapDef::empty();
    map.regions = vec![field(x - half - 250, 2200, 250), field(x + half + 250, 2200, 250)];
    let base = db(40);
    let mut b = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_light" {
            u.movement = MoveStats::from_f32(130.0, 0.45, 0.1, 0.25, 1.0);
            u.movement.too_close_to_turn = fx(120);
            u.movement.path_lead = fx(300);
            u.movement.backward_accel = Some(Fixed::from_f64(3.6));
            u.movement.brake_accel = true;
        }
        b = b.unit(u);
    }
    let content = b.build().expect("builds").with_formations(base.formations().clone()).with_rules(Rules::default());
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(map),
        content: Arc::new(content),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    });
    // One craft starts beside the line, a group astride it.
    let side = if n == 1 { 200 } else { 0 };
    let ids: Vec<EntityId> =
        (0..n as i32).map(|i| spawn(&mut sim, "fx_light", 0, v(x + side + (i % 3 - 1) * 122, -(i / 3) * 122))).collect();
    sim.step(&[order(0, Order::Move { units: ids.clone(), to: v(x, to), queue: false, mode: Some(mode) })]);
    (sim, ids)
}

/// Flies `n` craft (Fleet Operations content; body 30, slow to turn, so with a long deploy reach,
/// and quick to brake) from rows before a gap to a point beyond it. The gap is 20 wider on each
/// side than the body, its middle at `x`: which planner cells lie in it depends on `x`. Returns
/// how many never got through, and how many went round the outside.
fn through_gap(n: usize, x: i32, mode: MoveMode) -> (usize, usize) {
    through_gap_of(50, n, x, mode)
}

/// [`through_gap`] for a gap `half` wide on each side of its middle.
fn through_gap_of(half: i32, n: usize, x: i32, mode: MoveMode) -> (usize, usize) {
    let (mut sim, ids) = before_gap(half, n, x, mode);
    let mut outside = vec![false; n];
    for _ in 0..2400 {
        sim.step(&[]);
        for (out, &id) in outside.iter_mut().zip(&ids) {
            let p = sim.unit(id).unwrap().pos;
            *out |= (p.z - fx(2200)).abs() < fx(60) && (p.x - fx(x)).abs() > fx(half + 20);
        }
    }
    let short = ids.iter().filter(|&&id| sim.unit(id).unwrap().pos.z < fx(4000)).count();
    (short, outside.iter().filter(|o| **o).count())
}

/// A planner's aim point is no place to arrive at. In a gap little wider than the craft it lies
/// nearer a solid than a destination may, but has the planner's own room: the craft flies on
/// through it instead of halting before the gap as if its order were done there.
///
/// Gap positions 24 to 44 are left out here and below: no planner cell has its centre in the
/// passable strip there, so the planner sees no gap and its way leads round, whatever steering does
/// (a group's file: `a_group_move_files_through_a_gap_the_planner_does_not_see`).
#[test]
fn a_craft_does_not_halt_at_the_planners_aim_point_in_a_narrow_gap() {
    for x in [0, 4, 20, 48] {
        assert_eq!(through_gap(1, x, MoveMode::Group), (0, 0), "one craft, gap at {x}");
    }
}

#[test]
fn a_group_does_not_halt_or_split_at_the_planners_aim_point_in_a_narrow_gap() {
    for mode in [MoveMode::Formation, MoveMode::Group] {
        for x in [0, 20, 48] {
            assert_eq!(through_gap(9, x, mode), (0, 0), "{mode:?}, gap at {x}");
        }
    }
}

/// The points each follower of a group move has before its last, just after the order.
fn points_on_the_way(sim: &Sim, ids: &[EntityId]) -> Vec<(EntityId, Vec<Vec3>)> {
    let leader = sim.group_of(ids[0]).expect("group").leader;
    ids.iter()
        .filter(|&&id| id != leader)
        .map(|&id| {
            let mut way: Vec<Vec3> = sim.unit(id).and_then(|u| u.target).into_iter().collect();
            way.extend(sim.course(id).map(|c| c.waypoints.clone()).unwrap_or_default());
            way.pop();
            (id, way)
        })
        .collect()
}

/// In a group move a follower whose own leg would meet the solid beside a gap follows the leader's
/// track through it, in file, also where no planner cell lies in the gap: planning a way of its
/// own from beside the track would lead it round the outside.
#[test]
fn a_group_move_files_through_a_gap_the_planner_does_not_see() {
    for n in [6, 9, 12] {
        for x in [24, 32, 40] {
            assert_eq!(through_gap(n, x, MoveMode::Group), (0, 0), "{n} craft, gap at {x}");
        }
    }
}

/// No two members of the file fly to the same point, also where the destination lies so close
/// behind the gap that the points after it have to close up.
#[test]
fn no_two_craft_of_a_file_share_a_point() {
    for to in [2550, 2700, 3200, 5000] {
        let (sim, ids) = before_gap_to(50, 12, 24, MoveMode::Group, to);
        let mut seen = std::collections::BTreeSet::new();
        let mut on_track = 0;
        for (id, way) in points_on_the_way(&sim, &ids) {
            for p in way {
                assert!(seen.insert((p.x.to_bits(), p.z.to_bits())), "{id:?} shares {:?}, destination {to}", p.to_f32());
                on_track += usize::from((p.x - fx(24)).abs() < fx(1));
            }
        }
        assert!(on_track > 12, "the followers have points on the leader's track, destination {to}");
    }
}

/// Two walls with a gap each, the second across the way after a bend: a follower that files through
/// both stays on the leader's track from the one to the other. It is not sent to its own point
/// beside the track in between, and the whole group arrives.
#[test]
fn a_file_stays_on_the_track_from_one_gap_to_the_next() {
    let mut walls = Vec::new();
    for side in [-1, 1] {
        for i in 0..20 {
            let off = side * (350 + i * 400);
            walls.push(field(off, 2200, 250));
            if off > -900 {
                walls.push(field(1500, 3400 + off, 250));
            }
        }
    }
    let mut sim = sim(30, walls);
    let ids: Vec<EntityId> = (0..9).map(|i| spawn(&mut sim, "fx_light", 0, v((i % 3 - 1) * 122, -(i / 3) * 122))).collect();
    sim.step(&[order(0, Order::Move { units: ids.clone(), to: v(4000, 3400), queue: false, mode: Some(MoveMode::Group) })]);
    let files = sim.group_of(ids[0]).expect("group").files.clone();
    assert!(files.len() > 1, "a file at each gap: {files:?}");
    let on_track = |p: &Vec3| {
        files.iter().any(|f| {
            let (dx, dz) = (f.to.x - f.from.x, f.to.z - f.from.z);
            let length = dx.abs().max(dz.abs());
            ((p.x - f.from.x) * (dz / length) - (p.z - f.from.z) * (dx / length)).abs() < fx(3)
        })
    };
    let mut twice = 0;
    for (id, way) in points_on_the_way(&sim, &ids) {
        let marks: Vec<bool> = way.iter().map(on_track).collect();
        let (Some(first), Some(end)) = (marks.iter().position(|m| *m), marks.iter().rposition(|m| *m)) else { continue };
        twice += usize::from(end - first > 4);
        assert!(marks[first..=end].iter().all(|m| *m), "{id:?} leaves the track between the files: {:?}", way.iter().map(|p| p.to_f32()).collect::<Vec<_>>());
    }
    assert!(twice > 0, "some craft file through both gaps");
    let late = all_arrive(&mut sim, &ids, 6000, |_, p| p.x > fx(3000));
    assert!(late.is_empty(), "not there: {late:?}");
}

/// The leader of a group move plans for the group's largest member (G5), as its followers' route
/// does: a gap that only the small leader fits through does not split the group.
#[test]
fn a_small_leader_goes_round_with_its_larger_followers() {
    let mut sides = Vec::new();
    for lead in [0, 1, 2] {
        let mut sim = sim(40, vec![field(-300, 2200, 250), field(300, 2200, 250)]);
        let ids: Vec<EntityId> = (0..3).map(|i| spawn(&mut sim, if i == lead { "fx_light" } else { "fx_heavy" }, 0, v((i - 1) * 200, 0))).collect();
        sim.step(&[order(0, Order::Move { units: ids.clone(), to: v(0, 5000), queue: false, mode: Some(MoveMode::Group) })]);
        let leader = sim.group_of(ids[0]).expect("group").leader;
        let mut inside = vec![false; 3];
        for _ in 0..2400 {
            sim.step(&[]);
            for (inside, &id) in inside.iter_mut().zip(&ids) {
                let p = sim.unit(id).unwrap().pos;
                *inside |= (p.z - fx(2200)).abs() < fx(60) && p.x.abs() < fx(60);
            }
        }
        sides.push((leader == ids[lead as usize], inside));
    }
    assert!(sides.iter().any(|s| s.0), "the small craft leads in one of them");
    for (small_leads, inside) in sides {
        assert!(inside.iter().all(|i| !i), "small craft leads: {small_leads}, went through: {inside:?}");
    }
}

/// Filing costs the group little time, and the narrowest gap it still flies through together: the
/// last craft of six arrives at most a tenth later than in open space.
#[test]
fn filing_through_a_tight_gap_costs_little_time() {
    let last = |half: i32| {
        let (mut sim, ids) = before_gap(half, 6, 24, MoveMode::Group);
        (1..2400).find(|_| {
            sim.step(&[]);
            ids.iter().all(|&id| sim.unit(id).unwrap().pos.z > fx(4600))
        })
    };
    assert_eq!(through_gap_of(44, 6, 24, MoveMode::Group), (0, 0));
    let (open, tight) = (last(2000).expect("arrives"), last(44).expect("arrives"));
    assert!(tight * 10 <= open * 11, "{tight} ticks against {open}");
}

/// A save made while a group files through a gap flies on as the game it was made in.
#[test]
fn a_file_goes_on_after_a_load() {
    let (mut sim, ids) = before_gap(50, 6, 24, MoveMode::Group);
    for _ in 0..300 {
        sim.step(&[]);
    }
    assert!(!sim.group_of(ids[0]).expect("group").files.is_empty(), "the group files");
    let content = sim.content().cloned();
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), content).expect("loads");
    for tick in 0..400 {
        assert_eq!(sim.step(&[]).view.digest, loaded.step(&[]).view.digest, "tick {tick}");
    }
}

/// Steps until every craft of `ids` still in the game is past `done`, at most `ticks`.
fn all_arrive(sim: &mut Sim, ids: &[EntityId], ticks: u32, done: impl Fn(EntityId, Vec3) -> bool) -> Vec<(EntityId, [f32; 3])> {
    let late = |sim: &Sim| ids.iter().filter_map(|&id| sim.unit(id).map(|u| (id, u.pos))).filter(|&(id, p)| !done(id, p)).map(|(id, p)| (id, p.to_f32())).collect::<Vec<_>>();
    for _ in 0..ticks {
        sim.step(&[]);
        if late(sim).is_empty() {
            break;
        }
    }
    late(sim)
}

/// Two groups that meet in one gap, one behind the other or head on, both get through.
#[test]
fn two_groups_meeting_in_one_gap_both_arrive() {
    for (start, end) in [(-900, 5600), (5200, -900)] {
        let (mut sim, first) = before_gap(50, 6, 24, MoveMode::Group);
        let row = |i: i32| if start < end { -(i / 3) * 122 } else { (i / 3) * 122 };
        let second: Vec<EntityId> = (0..6).map(|i| spawn(&mut sim, "fx_light", 0, v(24 + (i % 3 - 1) * 122, start + row(i)))).collect();
        sim.step(&[order(1, Order::Move { units: second.clone(), to: v(24, end), queue: false, mode: Some(MoveMode::Group) })]);
        let ids: Vec<EntityId> = first.iter().chain(&second).copied().collect();
        let north = |id: EntityId| start < end || first.contains(&id);
        let late = all_arrive(&mut sim, &ids, 6000, |id, p| if north(id) { p.z > fx(4000) } else { p.z < fx(400) });
        assert!(late.is_empty(), "second group from {start} to {end}: not there {late:?}");
    }
}

/// The leader's death in the file neither stops nor splits the rest of it.
#[test]
fn a_file_goes_on_when_its_leader_dies() {
    let (mut sim, ids) = before_gap(50, 9, 24, MoveMode::Group);
    let leader = sim.group_of(ids[0]).expect("group").leader;
    while sim.unit(leader).unwrap().pos.z < fx(1900) {
        sim.step(&[]);
    }
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(sta_sim::command::Edit::Remove(leader)) }]);
    assert!(sim.unit(leader).is_none(), "the leader is gone");
    let rest: Vec<EntityId> = ids.iter().copied().filter(|&id| id != leader).collect();
    let outside = std::cell::RefCell::new(std::collections::BTreeSet::new());
    let late = all_arrive(&mut sim, &rest, 1500, |id, p| {
        if (p.z - fx(2200)).abs() < fx(60) && (p.x - fx(24)).abs() > fx(70) {
            outside.borrow_mut().insert(id);
        }
        p.z > fx(4000)
    });
    assert!(late.is_empty(), "not there: {late:?}");
    assert!(outside.borrow().is_empty(), "round the outside: {outside:?}");
}

/// A gap plugged after the file was laid out, by a parked craft or a station the group cannot
/// push away: no order ends as stuck, and the group arrives another way, also when its leader dies
/// before the gap and one of the file takes over.
#[test]
fn a_blocked_file_frees_its_craft() {
    for (plug, leader_dies) in [("fx_light", false), ("fx_moon", false), ("fx_light", true), ("fx_moon", true)] {
        let (mut sim, mut ids) = before_gap(50, 9, 24, MoveMode::Group);
        assert!(!sim.group_of(ids[0]).expect("group").files.is_empty(), "the group files");
        spawn(&mut sim, plug, 1, v(24, 2200));
        let mut ended = Vec::new();
        for tick in 0..4500 {
            let mut edits = Vec::new();
            if leader_dies && tick == 200 {
                let leader = sim.group_of(ids[0]).expect("group").leader;
                ids.retain(|&id| id != leader);
                edits.push(Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(sta_sim::command::Edit::Remove(leader)) });
            }
            let out = sim.step(&edits);
            ended.extend(out.events.iter().filter_map(|e| match e {
                SimEvent::OrderAbandoned { id } if ids.contains(id) => Some(*id),
                _ => None,
            }));
        }
        let late: Vec<_> = ids.iter().map(|&id| (id, sim.unit(id).unwrap().pos)).filter(|(_, p)| p.z < fx(4000)).map(|(id, p)| (id, p.to_f32())).collect();
        assert!(ended.is_empty() && late.is_empty(), "{plug}, leader dies: {leader_dies}: ended {ended:?}, not there {late:?}");
    }
}
