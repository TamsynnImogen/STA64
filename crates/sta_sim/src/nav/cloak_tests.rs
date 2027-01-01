//! ADR 0011, "Cloaked craft keep out of nebulae that decloak them": a craft that is cloaked or
//! engaging its cloak, or a group with such a member, costs a nebula that switches cloaks off as
//! danger; every other craft costs it by time.

use std::sync::Arc;

use sta_content::{ContentDb, Profile, Region, RegionKind};
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

use super::tests::{edit_nebula, gap, nebula, sim_with, sphere, v};
use crate::command::{Command, CommandKind, MoveMode, Order};
use crate::specials::CloakState;
use crate::{Sim, WorldSource};

/// The fake content, the specials fixture's cloakers, and `fx_shroud`: a nebula that switches
/// cloaks off and nothing else (it neither slows nor hurts, so it costs open space by time).
fn content(profile: Profile) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let (mut cloakers, mut devices) = crate::specials::fixture::defs();
    let (stock_cloakers, stock_devices) = crate::specials::fixture::stock_defs();
    cloakers.extend(stock_cloakers);
    devices.extend(stock_devices);
    let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
    for w in fake.weapons().cloned().chain(devices) {
        b = b.weapon(w);
    }
    for mut u in fake.units().cloned().chain(cloakers) {
        u.radius = Fixed::from_int(if u.odf == "fx_cruiser" { 100 } else { 0 });
        b = b.unit(u);
    }
    b = b.unit(nebula("fx_shroud", "effectRadius = 400\ncraft_speed_coefficient = 1\ndisableCloak = 1\n"));
    b = b.unit(nebula("fx_burn", "effectRadius = 400\ncraft_speed_coefficient = 1\ndamageValue = 5\n"));
    Arc::new(b.build().unwrap())
}

fn shroud(x: i32, z: i32) -> Region {
    sphere(RegionKind::Nebula, "fx_shroud", x, z, 400)
}

fn put(sim: &mut Sim, odf: &str, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(1), at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn order(sim: &mut Sim, order: Order) {
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]);
}

fn cloak(sim: &mut Sim, id: EntityId) {
    order(sim, Order::Cloak { units: vec![id], on: true });
    assert!(matches!(sim.specials.cloak_state(id), Some(CloakState::Engaging(_) | CloakState::Cloaked)), "{:?}", sim.specials.cloak_state(id));
}

fn go(sim: &mut Sim, units: Vec<EntityId>, to: Vec3, mode: Option<MoveMode>) {
    order(sim, Order::Move { units, to, queue: false, mode });
}

/// Step until every one of `ids` has arrived (and two more seconds), at most `cap` ticks; the
/// closest each came to `centre`.
fn fly(sim: &mut Sim, ids: &[EntityId], centre: Vec3, cap: u32) -> Vec<f64> {
    let mut closest = vec![f64::MAX; ids.len()];
    let mut done = None;
    for tick in 0..cap {
        sim.step(&[]);
        for (c, &id) in closest.iter_mut().zip(ids) {
            *c = c.min(gap(sim.unit(id).unwrap().pos, centre));
        }
        if done.is_none() && ids.iter().all(|&id| sim.unit(id).unwrap().target.is_none()) {
            done = Some(tick);
        }
        if done.is_some_and(|d| d + 60 <= tick) {
            break;
        }
    }
    closest
}

const PROFILES: [Profile; 5] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::Fo4, Profile::Native];

#[test]
fn a_cloaked_craft_goes_round_a_nebula_that_decloaks_it_where_an_uncloaked_one_flies_through() {
    for profile in PROFILES {
        let run = |cloaked: bool| {
            let mut sim = sim_with(vec![shroud(0, 1500)], content(profile));
            let ship = put(&mut sim, "fx_cloaker_plain", v(0, 0));
            if cloaked {
                cloak(&mut sim, ship);
            }
            go(&mut sim, vec![ship], v(0, 3000), None);
            let closest = fly(&mut sim, &[ship], v(0, 1500), 6000)[0];
            let end = sim.unit(ship).unwrap().pos;
            assert!(gap(end, v(0, 3000)) < 20.0, "{profile:?} cloaked {cloaked}: ended at {end:?}");
            closest
        };
        let open = run(false);
        assert!(open < 100.0, "{profile:?}: an uncloaked craft goes round: {open}");
        let round = run(true);
        assert!(round > 400.0, "{profile:?}: a cloaked craft entered: {round}");
    }
}

/// Walled in by nebulae that decloak it, a cloaked craft still goes, through as little of them
/// as it can: the wall is two deep on the straight line and one deep beside it, so the cloaked
/// craft goes out beside and spends less time inside than the uncloaked one, which crosses
/// straight (the nebula costs it nothing). A phase cloak, which these nebulae do not drop in
/// these profiles, so the craft stays cloaked, and routed so, all the way.
#[test]
fn a_cloaked_craft_with_no_way_round_crosses_by_the_shortest_stretch() {
    let ring = [
        (1300, 0), (1126, 650), (650, 1126), (0, 1300), (-650, 1126), (-1126, 650),
        (-1300, 0), (-1126, -650), (-650, -1126), (0, -1300), (650, -1126), (1126, -650),
    ];
    let outer = [(0, 2000), (600, 1908), (-600, 1908)];
    let centres: Vec<Vec3> = ring.iter().chain(&outer).map(|&(x, z)| v(x, z)).collect();
    let wall: Vec<Region> = ring.iter().chain(&outer).map(|&(x, z)| shroud(x, z)).collect();
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let run = |cloaked: bool| {
            let mut sim = sim_with(wall.clone(), content(profile));
            let ship = put(&mut sim, "fx_cloaker_phase", v(0, 0));
            if cloaked {
                cloak(&mut sim, ship);
            }
            go(&mut sim, vec![ship], v(0, 3000), None);
            let (mut ticks, mut inside) = (0, 0);
            while sim.unit(ship).unwrap().target.is_some() && ticks < 9000 {
                sim.step(&[]);
                ticks += 1;
                let p = sim.unit(ship).unwrap().pos;
                if centres.iter().any(|&c| gap(p, c) < 400.0) {
                    inside += 1;
                }
            }
            let end = sim.unit(ship).unwrap().pos;
            assert!(gap(end, v(0, 3000)) < 20.0, "{profile:?} cloaked {cloaked}: ended at {end:?}");
            inside
        };
        let (open, walled) = (run(false), run(true));
        assert!(walled > 0, "{profile:?}: no way round, yet it never went in");
        assert!(walled < open, "{profile:?}: cloaked {walled} ticks inside, uncloaked {open}");
    }
}

/// While no craft is cloaked, a nebula that switches cloaks off changes nothing: the planner
/// takes its flat pass as on a map without it, and a craft flies and is watched as there.
#[test]
fn a_nebula_that_decloaks_changes_nothing_for_uncloaked_craft() {
    let run = |regions: Vec<Region>| {
        let mut sim = sim_with(regions, content(Profile::Sta2Classic));
        let a = put(&mut sim, "fx_cloaker_plain", v(-60, 0));
        let b = put(&mut sim, "fx_cruiser", v(200, 0));
        go(&mut sim, vec![a, b], v(0, 3000), Some(MoveMode::Formation));
        assert!(sim.plans_flat());
        let mut seen = Vec::new();
        for _ in 0..900 {
            sim.step(&[]);
            seen.push([a, b].map(|id| (sim.unit(id).unwrap().pos, sim.watchdog.row(id))));
        }
        seen
    };
    assert_eq!(run(Vec::new()), run(vec![shroud(0, 1500)]));
    // Cloaking one makes the pass plan.
    let mut sim = sim_with(vec![shroud(0, 1500)], content(Profile::Sta2Classic));
    let a = put(&mut sim, "fx_cloaker_plain", v(0, 0));
    go(&mut sim, vec![a], v(0, 3000), None);
    assert!(sim.plans_flat());
    cloak(&mut sim, a);
    assert!(!sim.plans_flat());
}

/// A goal inside such a nebula is an order to go there: it is reached, entered by the shortest
/// stretch, past another one that is gone round.
#[test]
fn a_cloaked_craft_reaches_a_goal_inside_a_nebula_that_decloaks_it() {
    for profile in PROFILES {
        let mut sim = sim_with(vec![shroud(0, 1500), shroud(0, 3000)], content(profile));
        let ship = put(&mut sim, "fx_cloaker_plain", v(0, 0));
        cloak(&mut sim, ship);
        go(&mut sim, vec![ship], v(0, 3000), None);
        let closest = fly(&mut sim, &[ship], v(0, 1500), 6000)[0];
        let end = sim.unit(ship).unwrap().pos;
        assert!(gap(end, v(0, 3000)) < 20.0, "{profile:?}: ended at {end:?}");
        assert!(closest > 400.0, "{profile:?}: entered the one on the way: {closest}");
    }
}

/// Engaging the cloak on the way plans the route again at once.
#[test]
fn engaging_the_cloak_mid_route_replans_round_the_nebula() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo4] {
        let mut sim = sim_with(vec![shroud(0, 1500)], content(profile));
        let ship = put(&mut sim, "fx_cloaker_plain", v(0, 0));
        go(&mut sim, vec![ship], v(0, 3000), None);
        for _ in 0..20 {
            sim.step(&[]);
        }
        // Straight on: the leg is clear, no route.
        assert!(sim.clone().debug_route(ship).is_empty(), "{profile:?}: planned before the cloak");
        cloak(&mut sim, ship);
        // The next pass plans round the nebula.
        let route = sim.clone().debug_route(ship);
        assert!(route.iter().any(|p| p.x.abs() > Fixed::from_int(400)), "{profile:?}: not replanned: {route:?}");
        let closest = fly(&mut sim, &[ship], v(0, 1500), 6000)[0];
        assert!(closest > 400.0, "{profile:?}: entered: {closest}");
        assert!(gap(sim.unit(ship).unwrap().pos, v(0, 3000)) < 20.0, "{profile:?}");
    }
}

/// A group with one cloaked member keeps one way, the cloaked one's, in both move modes: the
/// uncloaked members stay out too.
#[test]
fn a_group_with_a_cloaked_member_keeps_out_together() {
    for mode in [MoveMode::Formation, MoveMode::Group] {
        let run = |cloaked: bool| {
            let mut sim = sim_with(vec![shroud(0, 1500)], content(Profile::Sta2Classic));
            let a = put(&mut sim, "fx_cloaker_plain", v(-60, 0));
            let b = put(&mut sim, "fx_cloaker", v(60, 0));
            let c = put(&mut sim, "fx_cloaker", v(0, -100));
            if cloaked {
                cloak(&mut sim, a);
            }
            go(&mut sim, vec![a, b, c], v(0, 3000), Some(mode));
            if cloaked {
                assert!(sim.route_keeps(b).cloak && sim.route_keeps(c).cloak, "{mode:?}: the group is routed cloaked");
            }
            fly(&mut sim, &[a, b, c], v(0, 1500), 9000)
        };
        let open = run(false);
        assert!(open.iter().any(|&c| c < 400.0), "{mode:?}: uncloaked, the group flies through: {open:?}");
        let kept = run(true);
        assert!(kept.iter().all(|&c| c > 400.0), "{mode:?}: a member entered: {kept:?}");
    }
}

/// Start and goal in the margin round the nebula: the craft flies along the margin, not across the nebula.
#[test]
fn a_cloaked_craft_in_the_margin_does_not_cut_across_the_nebula() {
    for (radius, from, to) in [(400, 445, (222, 385)), (300, 345, (0, 345))] {
        let (centre, to) = (v(-from, 0), v(to.0 - from, to.1));
        for profile in PROFILES {
            let mut sim = sim_with(vec![sphere(RegionKind::Nebula, "fx_shroud", -from, 0, radius)], content(profile));
            let ship = put(&mut sim, "fx_cloaker_plain", v(0, 0));
            cloak(&mut sim, ship);
            go(&mut sim, vec![ship], to, None);
            let closest = fly(&mut sim, &[ship], centre, 6000)[0];
            assert!(closest > f64::from(radius), "{profile:?}, radius {radius}: cut across: {closest}");
            assert!(gap(sim.unit(ship).unwrap().pos, to) < 20.0, "{profile:?}, radius {radius}");
        }
    }
}

/// A nebula acts on whole map cells, so on a craft just outside its radius too: a cloaked craft whose straight way
/// leads past it there keeps clear of those cells.
#[test]
fn a_cloaked_craft_keeps_clear_of_the_outermost_cells_a_nebula_acts_on() {
    for profile in PROFILES {
        let mut sim = sim_with(vec![shroud(-410, 1500)], content(profile));
        let ship = put(&mut sim, "fx_cloaker_plain", v(0, 0));
        cloak(&mut sim, ship);
        go(&mut sim, vec![ship], v(0, 3000), None);
        let closest = fly(&mut sim, &[ship], v(-410, 1500), 6000)[0];
        assert!(closest > 435.0, "{profile:?}: {closest} from the centre");
        assert!(gap(sim.unit(ship).unwrap().pos, v(0, 3000)) < 20.0, "{profile:?}");
    }
}

/// The points a group move stored on its way, round another nebula, lie in nebulae that decloak: once a member
/// cloaks, nobody flies to them any more.
#[test]
fn a_cloak_engaged_on_a_group_move_drops_the_stored_points_in_the_nebula() {
    let shrouds = [v(900, 1500), v(-900, 1500)];
    let mut regions = vec![sphere(RegionKind::Nebula, "fx_burn", 0, 1500, 400)];
    regions.extend(shrouds.iter().map(|_| sphere(RegionKind::Nebula, "fx_shroud", 0, 0, 300)));
    for (r, at) in regions[1..].iter_mut().zip(shrouds) {
        r.shape = sta_content::RegionShape::Sphere { centre: at, radius: Fixed::from_int(300) };
    }
    let mut sim = sim_with(regions, content(Profile::Sta2Classic));
    let ids = [put(&mut sim, "fx_cloaker_plain", v(-60, 0)), put(&mut sim, "fx_cloaker", v(60, 0)), put(&mut sim, "fx_cloaker", v(0, -100))];
    go(&mut sim, ids.to_vec(), v(0, 3500), Some(MoveMode::Group));
    for _ in 0..10 {
        sim.step(&[]);
    }
    let stored = |sim: &Sim| {
        ids.iter().flat_map(|&id| sim.movement.course(id).map_or(Vec::new(), |c| c.waypoints.clone()).into_iter().chain(sim.unit(id).unwrap().target)).filter(|&p| shrouds.iter().any(|&c| gap(p, c) < 300.0)).count()
    };
    assert!(stored(&sim) > 0, "the scene stores points in a shroud");
    cloak(&mut sim, ids[0]);
    assert_eq!(stored(&sim), 0);
    let mut closest = f64::MAX;
    for _ in 0..9000 {
        sim.step(&[]);
        closest = ids.iter().flat_map(|&id| shrouds.map(|c| gap(sim.unit(id).unwrap().pos, c))).fold(closest, f64::min);
    }
    assert!(closest > 300.0, "a member entered: {closest}");
    assert!(ids.iter().all(|&id| gap(sim.unit(id).unwrap().pos, v(0, 3500)) < 300.0), "all arrive");
}

/// What a moved and then removed nebula leaves behind counts by its own height at each of its two places.
#[test]
fn a_leftover_is_gone_round_only_where_it_reaches_the_plane() {
    let high = |x: i32| Vec3 { y: Fixed::from_int(500), ..v(x, 1500) };
    for (placed, drawn, round) in [(v(3000, 1500), high(0), false), (high(3000), v(0, 1500), true)] {
        let mut region = shroud(0, 0);
        region.shape = sta_content::RegionShape::Sphere { centre: placed, radius: Fixed::from_int(400) };
        let mut sim = sim_with(vec![region], content(Profile::Sta2Classic));
        edit_nebula(&mut sim, crate::command::RegionEdit::Move(0, drawn));
        edit_nebula(&mut sim, crate::command::RegionEdit::Remove(0));
        let ship = put(&mut sim, "fx_cloaker_plain", v(0, 0));
        cloak(&mut sim, ship);
        go(&mut sim, vec![ship], v(0, 3000), None);
        let closest = fly(&mut sim, &[ship], v(0, 1500), 6000)[0];
        assert_eq!(closest > 400.0, round, "{placed:?} drawn at {drawn:?}: {closest}");
    }
}

/// The same scene twice comes to the same state, tick for tick.
#[test]
fn a_cloaked_route_is_deterministic() {
    let run = || {
        let mut sim = sim_with(vec![shroud(0, 1500), shroud(400, 2600)], content(Profile::Fo4));
        let ship = put(&mut sim, "fx_cloaker_plain", v(0, 0));
        cloak(&mut sim, ship);
        go(&mut sim, vec![ship], v(0, 3000), None);
        (0..900)
            .map(|_| {
                sim.step(&[]);
                sim.digest()
            })
            .collect::<Vec<u64>>()
    };
    assert_eq!(run(), run());
}
