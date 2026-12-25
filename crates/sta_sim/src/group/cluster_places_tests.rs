//! The places at the goal of one order's clusters: apart for large craft too, on the
//! map and clear of solids. Invented content.

use std::sync::Arc;

use sta_content::def::BlackHoleDef;
use sta_content::{ContentDb, MapDef, MapObject, MoveStats, Profile, Region, RegionKind, RegionShape, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, MoveMode, Order};
use crate::group::formation_move::flat_dist_xz;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

const RADII: [(&str, i32); 3] = [("fx_hulk", 150), ("fx_barge", 90), ("fx_dart", 25)];

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

fn sim(map: MapDef) -> Sim {
    sim_of(Profile::Sta2Classic, map)
}

fn sim_of(profile: Profile, map: MapDef) -> Sim {
    let mut hole = UnitDef::new("fx_hole", "blackhole");
    hole.black_hole = Some(BlackHoleDef { event_radius: Fixed::from_int(200), radius: Fixed::from_int(400), force: Fixed::ZERO });
    let gate = UnitDef::new("fx_gate", "wormhole_obj");
    let mut b = ContentDb::builder().profile(profile).features(profile.features()).unit(hole).unit(gate);
    for (name, radius) in RADII {
        let mut u = UnitDef::new(name, "craft");
        u.race = "fx".into();
        u.movement = MoveStats::from_f32(120.0, 1.0, 1.0, 1.0, 0.2);
        u.hull = Fixed::from_int(1000);
        u.radius = Fixed::from_int(radius);
        b = b.unit(u);
    }
    Sim::from_setup(&GameSetup {
        seed: 11,
        map: Arc::new(map),
        content: Arc::new(b.build().expect("builds")),
        players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human }],
        options: GameOptions::default(),
    })
}

/// Bunches of craft farther apart than one cluster reaches, `names` in turn, each bunch in a row.
fn bunches(sim: &mut Sim, sizes: &[usize], names: &[&str]) -> Vec<EntityId> {
    let mut ids = Vec::new();
    for (k, &n) in sizes.iter().enumerate() {
        for i in 0..n {
            let key = sim.content().unwrap().key(names[ids.len() % names.len()]).unwrap();
            let at = v(k as i32 * 2600, i as i32 * -350);
            ids.push(sim.spawn_def(key, PlayerId(0), at, (Fixed::ZERO, Fixed::ONE)).unwrap());
        }
    }
    ids
}

fn body(sim: &Sim, id: EntityId) -> Fixed {
    sim.body_radius(sim.unit(id).unwrap().def)
}

/// The pairs of `at` nearer to each other than their body radii.
fn overlaps(sim: &Sim, at: &[(EntityId, Vec3)]) -> usize {
    at.iter().enumerate().map(|(i, a)| at[..i].iter().filter(|b| flat_dist_xz(a.1, b.1) < body(sim, a.0) + body(sim, b.0)).count()).sum()
}

/// The places a formation order to `to` gives out.
fn places(sim: &mut Sim, ids: &[EntityId], to: Vec3) -> Vec<(EntityId, Vec3)> {
    sim.plan_group_move(ids, to, false, Some(MoveMode::Formation)).into_iter().map(|(id, way)| (id, *way.last().unwrap())).collect()
}

const FLEETS: [(&[usize], &[&str]); 5] =
    [(&[3, 2], &["fx_hulk"]), (&[4, 5], &["fx_hulk"]), (&[3, 2], &["fx_hulk", "fx_dart", "fx_barge"]), (&[4, 5], &["fx_dart", "fx_hulk", "fx_barge"]), (&[3, 3, 3], &["fx_hulk"])];

#[test]
fn clusters_of_large_craft_get_places_apart() {
    for (sizes, names) in FLEETS {
        let mut sim = sim(MapDef::empty());
        let ids = bunches(&mut sim, sizes, names);
        let at = places(&mut sim, &ids, v(1300, 6000));
        assert_eq!(sim.groups().len(), sizes.len(), "one group a bunch");
        assert_eq!(overlaps(&sim, &at), 0, "{sizes:?} {names:?}: {at:?}");
    }
}

#[test]
fn clusters_of_small_craft_keep_the_original_line() {
    let mut sim = sim(MapDef::empty());
    let ids = bunches(&mut sim, &[2, 2], &["fx_dart"]);
    places(&mut sim, &ids, v(1300, 6000));
    let spacing = sim.group_rules().formation_spacing;
    let (a, b) = (sim.group_of(ids[0]).unwrap().destination, sim.group_of(ids[2]).unwrap().destination);
    let off = flat_dist_xz(a, b) - spacing * Fixed::from_int(2);
    assert!(off.abs() < Fixed::ONE, "{off:?}");
}

#[test]
fn a_shifted_cluster_stays_on_the_map_and_clear_of_solids() {
    let mut map = MapDef::empty();
    map.bounds = (v(-500, -3000), v(3200, 8000));
    let rocks = (v(500, 6000), Fixed::from_int(250));
    map.regions = vec![Region { kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Sphere { centre: rocks.0, radius: rocks.1 } }];
    let mut sim = sim(map);
    let ids = bunches(&mut sim, &[3, 2], &["fx_hulk"]);
    // The later cluster's own side ends at the map's edge, the other holds the rocks.
    let at = places(&mut sim, &ids, v(2500, 6000));
    assert_eq!(overlaps(&sim, &at), 0, "{at:?}");
    for &(id, p) in &at {
        let r = body(&sim, id);
        assert_eq!(crate::boundary::keep_on_map(p, sim.bounds, r), p, "on the map");
        assert!(flat_dist_xz(p, rocks.0) >= rocks.1 + r, "clear of the rocks: {p:?}");
    }
}

/// Whoever orders ships to a point expects them there: with room only far off the cluster keeps its place.
#[test]
fn a_cluster_is_not_moved_far_from_the_ordered_point() {
    let to = v(1300, 6000);
    let shift = |field: i32| {
        let mut map = MapDef::empty();
        map.bounds = (v(-20_000, -20_000), v(20_000, 20_000));
        if field > 0 {
            // Room for the first cluster only, between two fields.
            map.regions = [-1, 1].map(|side| Region { kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Sphere { centre: v(1300 + side * (field + 300), 6000), radius: Fixed::from_int(field) } }).to_vec();
        }
        let mut sim = sim(map);
        let ids = bunches(&mut sim, &[3, 2, 2], &["fx_hulk"]);
        places(&mut sim, &ids, to);
        ids.iter().map(|&id| flat_dist_xz(sim.group_of(id).unwrap().destination, to)).fold(Fixed::ZERO, Fixed::max)
    };
    let open = shift(0);
    let far: Vec<Fixed> = (1..=12).map(|k| shift(k * 150)).collect();
    assert!(far.iter().all(|&d| d < Fixed::from_int(2000)), "{open:?}: {far:?}");
    assert!(far.iter().any(|&d| d > open), "a little farther is fine: {far:?}");
    assert!(far.last().unwrap() < &open, "the old place: {far:?}");
}

/// The place of a cluster is not moved into a black hole.
#[test]
fn a_shifted_cluster_keeps_out_of_a_black_hole() {
    let free = |hole: Option<Vec3>| {
        let mut sim = sim(MapDef::empty());
        if let Some(at) = hole {
            let key = sim.content().unwrap().key("fx_hole").unwrap();
            sim.spawn_def(key, PlayerId(0), at, (Fixed::ZERO, Fixed::ONE)).unwrap();
        }
        let ids = bunches(&mut sim, &[3, 2], &["fx_hulk"]);
        let at = places(&mut sim, &ids, v(1300, 6000));
        assert_eq!(overlaps(&sim, &at), 0, "{at:?}");
        (sim.group_of(ids[3]).unwrap().destination, at.into_iter().filter(|(id, _)| ids[3..].contains(id)).collect::<Vec<_>>())
    };
    let (before, _) = free(None);
    let (after, at) = free(Some(before));
    assert_ne!(before, after);
    for (id, p) in at {
        assert!(flat_dist_xz(p, before) > Fixed::from_int(200), "{id:?} is sent into the hole: {p:?}");
    }
}

/// Nor is the place of a craft moved onto a wormhole gate, which would take the craft away.
#[test]
fn a_shifted_cluster_keeps_off_a_gate() {
    let gate = |(i, &pos): (usize, &Vec3)| MapObject { odf: "fx_gate".into(), owner: None, pos, heading: (Fixed::ONE, Fixed::ZERO), label: Some(format!("G{i}")), initial: None };
    let shifted = |gates: &[Vec3]| {
        let mut map = MapDef::empty();
        map.objects = gates.iter().enumerate().map(gate).collect();
        let mut sim = sim(map);
        let ids = bunches(&mut sim, &[3, 2], &["fx_hulk"]);
        let at = places(&mut sim, &ids, v(1300, 6000));
        (at.iter().filter(|(_, p)| sim.is_gate_destination(*p)).count(), at[3..].iter().map(|&(_, p)| p).collect::<Vec<_>>())
    };
    let (_, free) = shifted(&[]);
    let (on_gate, moved) = shifted(&[free[0], v(-9000, -9000)]);
    assert_eq!(on_gate, 0, "{moved:?}");
    assert_ne!(free, moved, "the gate stood on a place of the later cluster");
}

/// Native and Armada I set their clusters by the number of craft alone.
#[test]
fn other_profiles_keep_their_places() {
    let line = |profile, name| {
        let mut sim = sim_of(profile, MapDef::empty());
        let ids = bunches(&mut sim, &[2, 2], &[name]);
        places(&mut sim, &ids, v(1300, 6000));
        let (a, b) = (sim.group_of(ids[0]).unwrap().destination, sim.group_of(ids[2]).unwrap().destination);
        flat_dist_xz(a, b)
    };
    for profile in [Profile::Native, Profile::Sta1Classic] {
        assert_eq!(line(profile, "fx_hulk"), line(profile, "fx_dart"), "{profile:?}");
    }
    assert!(line(Profile::Sta2Classic, "fx_hulk") > line(Profile::Sta2Classic, "fx_dart"));
}

#[test]
fn large_craft_of_two_clusters_come_to_rest_apart() {
    for mode in [MoveMode::Formation, MoveMode::Group] {
        for (sizes, names) in FLEETS {
            let mut sim = sim(MapDef::empty());
            let ids = bunches(&mut sim, sizes, names);
            let order = Order::Move { units: ids.clone(), to: v(1300, 6000), queue: false, mode: Some(mode) };
            let mut ended = 0;
            sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) }]);
            for _ in 0..9000 {
                ended += sim.step(&[]).events.iter().filter(|e| matches!(e, SimEvent::OrderAbandoned { .. })).count();
                if ids.iter().all(|&i| sim.unit(i).unwrap().target.is_none()) {
                    break;
                }
            }
            let at: Vec<_> = ids.iter().map(|&i| (i, sim.unit(i).unwrap().pos)).collect();
            assert_eq!((overlaps(&sim, &at), ended), (0, 0), "{mode:?} {sizes:?} {names:?}");
        }
    }
}
