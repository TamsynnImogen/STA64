//! A craft that tows with a tractor beam, or a group with such a member, costs a nebula that switches weapons off as
//! danger, because that ends the tow for good (Armada II family); every other craft costs it by time.

use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MoveStats, Profile, Region, RegionKind, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use super::tests::{gap, nebula, sim_with, sphere, v};
use crate::command::{Command, CommandKind, Edit, MoveMode, Order, Subsystem, Target};
use crate::{Sim, SimEvent, WorldSource};

const ARMADA_TWO: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn ship(name: &str, class: &str, mounts: &[&str]) -> UnitDef {
    let mut u = UnitDef::new(name, class);
    u.hardpoints = mounts.iter().map(|&name| Hardpoint { weapon: DefRef::new(name), node: "hp01".into(), arc: None }).collect();
    u.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
    u.hull = Fixed::from_int(200);
    u.crew = Fixed::from_int(40);
    u.special_energy_max = Fixed::from_int(500);
    u.system_hit_points = [Fixed::from_int(100); 5];
    u.sensor = Fixed::from_int(400);
    u
}

/// `jam`: a nebula that switches weapons off and nothing else (it neither slows nor hurts).
fn content(profile: Profile) -> Arc<ContentDb> {
    let mut beam = WeaponDef::new("tractor", "tractor_bm", WeaponKind::Beam);
    beam.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    beam.base.special = Some(true);
    beam.range = Fixed::from_int(400);
    beam.a2_special = Some(A2SpecialDef {
        effect: A2Effect::TractorBeam(Fixed::from_int(50)),
        target: A2Target::Entity, duration: 0, flight: 10_000, max_targets: 1, hit_condition: 0, projectile: false,
    });
    Arc::new(
        ContentDb::builder().profile(profile).features(profile.features()).weapon(beam)
            .unit(ship("tug", "craft", &["tractor"])).unit(ship("freighter_tug", "freighter", &["tractor"])).unit(ship("escort", "craft", &[])).unit(ship("wreck", "craft", &[]))
            .unit(nebula("jam", "effectRadius = 400\ncraft_speed_coefficient = 1\ndisableWeapons = 1\n"))
            .build().unwrap(),
    )
}

fn jam(x: i32, z: i32) -> Region {
    sphere(RegionKind::Nebula, "jam", x, z, 400)
}

fn put(sim: &mut Sim, name: &str, player: u8, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(player), at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn order(sim: &mut Sim, order: Order) {
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]);
}

fn go(sim: &mut Sim, units: Vec<EntityId>, to: Vec3, mode: Option<MoveMode>) {
    order(sim, Order::Move { units, to, queue: false, mode });
}

fn tows(sim: &Sim, tug: EntityId) -> bool {
    sim.tows(sim.content().unwrap(), tug)
}

/// A craft stops within its class's arrival distance of the point.
fn assert_near(sim: &Sim, id: EntityId, to: Vec3, profile: Profile) {
    let at = sim.unit(id).unwrap().pos;
    assert!(gap(at, to) < 50.0, "{profile:?}: ended at {at:?}, {} short", gap(at, to));
}

fn take(sim: &mut Sim, tug: EntityId, wreck: EntityId) {
    order(sim, Order::Special { units: vec![tug], slot: 0, target: Target::Entity(wreck) });
    sim.step(&[]);
    assert!(tows(sim, tug), "the tow holds");
}

/// A `tug` at the origin, facing +z, and a wreck behind it with its engines off.
fn scene(profile: Profile, tug: &str, regions: Vec<Region>) -> (Sim, EntityId, EntityId) {
    let mut sim = sim_with(regions, content(profile));
    let tug = put(&mut sim, tug, 1, v(0, 0));
    let wreck = put(&mut sim, "wreck", 2, v(0, -150));
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Subsystem(wreck, Subsystem::Engines, false)) }]);
    (sim, tug, wreck)
}

/// Step until every one of `ids` has arrived; the closest each came to `centre`. No order may be given up.
fn fly(sim: &mut Sim, ids: &[EntityId], centre: Vec3) -> Vec<f64> {
    let mut closest = vec![f64::MAX; ids.len()];
    for _ in 0..200 * TICK_HZ {
        let out = sim.step(&[]);
        assert!(!out.events.iter().any(|e| matches!(e, SimEvent::OrderAbandoned { .. })), "an order was given up");
        for (c, &id) in closest.iter_mut().zip(ids) {
            *c = c.min(gap(sim.unit(id).unwrap().pos, centre));
        }
        if ids.iter().all(|&id| sim.unit(id).unwrap().target.is_none()) {
            return closest;
        }
    }
    panic!("not there: {:?}", ids.iter().map(|&id| sim.unit(id).unwrap().pos).collect::<Vec<_>>());
}

#[test]
fn a_towing_craft_goes_round_a_nebula_that_ends_the_tow_where_the_same_craft_alone_flies_through() {
    for profile in ARMADA_TWO {
        let (mut sim, tug, wreck) = scene(profile, "tug", vec![jam(0, 1500)]);
        let mut alone = sim.clone();
        go(&mut alone, vec![tug], v(0, 3000), None);
        let open = fly(&mut alone, &[tug], v(0, 1500))[0];
        assert!(open < 100.0, "{profile:?}: without a tow it goes round: {open}");

        take(&mut sim, tug, wreck);
        go(&mut sim, vec![tug], v(0, 3000), None);
        let round = fly(&mut sim, &[tug], v(0, 1500))[0];
        assert!(round > 400.0, "{profile:?}: entered: {round}");
        assert_near(&sim, tug, v(0, 3000), profile);
        assert!(tows(&sim, tug), "{profile:?}: lost its load");
    }
}

/// Where the nebula leaves the tow alone the way stays straight: a freighter's weapons stay on, and Armada I ends no tow.
#[test]
fn a_tow_the_nebula_leaves_alone_goes_straight_through() {
    for (profile, name) in [(Profile::Sta2Classic, "freighter_tug"), (Profile::Sta1Classic, "tug")] {
        let (mut sim, tug, wreck) = scene(profile, name, vec![jam(0, 1500)]);
        take(&mut sim, tug, wreck);
        go(&mut sim, vec![tug], v(0, 3000), None);
        let open = fly(&mut sim, &[tug], v(0, 1500))[0];
        assert!(open < 100.0, "{profile:?}: goes round: {open}");
        assert!(tows(&sim, tug), "{profile:?}: lost its load");
    }
}

/// A nebula that hangs above the plane the craft fly in acts on none of them, so none goes round it.
#[test]
fn a_towing_craft_ignores_a_nebula_out_of_reach() {
    let mut high = jam(0, 1500);
    let sta_content::RegionShape::Sphere { centre, .. } = &mut high.shape else { panic!("a sphere") };
    centre.y = Fixed::from_int(500);
    let (mut sim, tug, wreck) = scene(Profile::Sta2Classic, "tug", vec![high]);
    take(&mut sim, tug, wreck);
    go(&mut sim, vec![tug], v(0, 3000), None);
    let open = fly(&mut sim, &[tug], v(0, 1500))[0];
    assert!(open < 100.0, "goes round: {open}");
    assert!(tows(&sim, tug), "lost its load");
}

/// Start and goal in the margin round the nebula: the tug flies along the margin, not across the nebula.
#[test]
fn a_towing_craft_in_the_margin_does_not_cut_across_the_nebula() {
    for (radius, from, to) in [(400, 445, (222, 385)), (300, 345, (0, 345))] {
        let (centre, to) = (v(-from, 0), v(to.0 - from, to.1));
        for profile in ARMADA_TWO {
            let (mut sim, tug, wreck) = scene(profile, "tug", vec![sphere(RegionKind::Nebula, "jam", -from, 0, radius)]);
            take(&mut sim, tug, wreck);
            go(&mut sim, vec![tug], to, None);
            let closest = fly(&mut sim, &[tug], centre)[0];
            assert!(closest > f64::from(radius), "{profile:?}, radius {radius}: cut across: {closest}");
            assert_near(&sim, tug, to, profile);
            assert!(tows(&sim, tug), "{profile:?}, radius {radius}: lost its load");
        }
    }
}

/// An order into the nebula is flown, past another one on the way, and costs the tow.
#[test]
fn a_goal_inside_the_nebula_is_reached_and_ends_the_tow() {
    for profile in ARMADA_TWO {
        let (mut sim, tug, wreck) = scene(profile, "tug", vec![jam(0, 1500), jam(0, 3000)]);
        take(&mut sim, tug, wreck);
        go(&mut sim, vec![tug], v(0, 3000), None);
        let closest = fly(&mut sim, &[tug], v(0, 1500))[0];
        assert!(closest > 400.0, "{profile:?}: entered the one on the way: {closest}");
        assert_near(&sim, tug, v(0, 3000), profile);
        assert!(!tows(&sim, tug), "{profile:?}: still tows");
    }
}

/// Walled in by such nebulae, a towing craft still goes, and the tow ends on the way.
#[test]
fn a_towing_craft_with_no_way_round_still_arrives() {
    let ring = [
        (1300, 0), (1126, 650), (650, 1126), (0, 1300), (-650, 1126), (-1126, 650),
        (-1300, 0), (-1126, -650), (-650, -1126), (0, -1300), (650, -1126), (1126, -650),
    ];
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let (mut sim, tug, wreck) = scene(profile, "tug", ring.iter().map(|&(x, z)| jam(x, z)).collect());
        take(&mut sim, tug, wreck);
        go(&mut sim, vec![tug], v(0, 3000), None);
        fly(&mut sim, &[tug], v(0, 1300));
        assert_near(&sim, tug, v(0, 3000), profile);
        assert!(!tows(&sim, tug), "{profile:?}");
    }
}

/// A tow that starts or ends on the way plans the route again at once.
#[test]
fn a_tow_that_starts_or_ends_mid_route_replans() {
    for profile in ARMADA_TWO {
        let (mut sim, tug, wreck) = scene(profile, "tug", vec![jam(0, 1500)]);
        go(&mut sim, vec![tug], v(0, 3000), None);
        for _ in 0..10 {
            sim.step(&[]);
        }
        assert!(sim.clone().debug_route(tug).is_empty(), "{profile:?}: planned round without a tow");
        take(&mut sim, tug, wreck);
        go(&mut sim, vec![tug], v(0, 3000), None);
        let route = sim.clone().debug_route(tug);
        assert!(route.iter().any(|p| p.x.abs() > Fixed::from_int(400)), "{profile:?}: not replanned: {route:?}");
        sim.release_tractor(tug, 0);
        assert!(sim.clone().debug_route(tug).is_empty(), "{profile:?}: still goes round after the tow ended");
    }
}

/// A group with one towing member keeps one way, the tug's, in both move modes.
#[test]
fn a_group_with_a_towing_member_keeps_out_together() {
    for mode in [MoveMode::Formation, MoveMode::Group] {
        let (mut sim, tug, wreck) = scene(Profile::Sta2Classic, "tug", vec![jam(0, 1500)]);
        let escorts = [put(&mut sim, "escort", 1, v(120, 0)), put(&mut sim, "escort", 1, v(-120, 0))];
        let ids = [tug, escorts[0], escorts[1]];
        let mut alone = sim.clone();
        go(&mut alone, ids.to_vec(), v(0, 3000), Some(mode));
        let open = fly(&mut alone, &ids, v(0, 1500));
        assert!(open.iter().any(|&c| c < 400.0), "{mode:?}: without a tow the group flies through: {open:?}");

        take(&mut sim, tug, wreck);
        go(&mut sim, ids.to_vec(), v(0, 3000), Some(mode));
        let kept = fly(&mut sim, &ids, v(0, 1500));
        assert!(kept.iter().all(|&c| c > 400.0), "{mode:?}: a member entered: {kept:?}");
        assert!(tows(&sim, tug), "{mode:?}: lost its load");
    }
}
