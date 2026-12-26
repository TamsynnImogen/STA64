use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, Region, RegionKind};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::command::{Command, CommandKind, MoveMode, Order};
use super::tests::{content_as, gap, go, put, sim_with, sphere, v};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::snapshot::chain;
use crate::{Sim, WorldSource};

const PROFILES: [Profile; 6] = [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// The ring's stations stand this far from its middle; the gaps between them are too narrow for a cruiser.
const RING: i32 = 500;
/// Eight directions, 45 degrees apart, `RING` long.
const SIDES: [(i32, i32); 8] = [(500, 0), (354, 354), (0, 500), (-354, 354), (-500, 0), (-354, -354), (0, -500), (354, -354)];

/// Content whose stations are round to collision, 150 wide and 80 high in the Armada II family.
fn content(profile: Profile) -> Arc<ContentDb> {
    let base = content_as(profile, None, Vec::new());
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_station" {
            u.radius = Fixed::from_int(200);
            u.scale = Fixed::ONE;
            u.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: Vec3::ZERO, axes: Vec3::from_f32([150.0, 80.0, 150.0]) });
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// A sim with `regions` and a ring of stations of the other side round the origin.
fn ringed(profile: Profile, regions: Vec<Region>) -> Sim {
    let mut sim = sim_with(regions, content(profile));
    let key = sim.content().unwrap().key("fx_station").unwrap();
    for (x, z) in SIDES {
        sim.spawn_def(key, PlayerId(2), v(x, z), (Fixed::ZERO, Fixed::ONE)).unwrap();
    }
    sim
}

fn pos(sim: &Sim, id: EntityId) -> Vec3 {
    sim.unit(id).unwrap().pos
}

fn from_middle(sim: &Sim, id: EntityId) -> f64 {
    gap(pos(sim, id), Vec3::ZERO)
}

/// Run until the craft has no order left; no tick may move it further than it can fly in one.
fn fly(sim: &mut Sim, ship: EntityId, ticks: u32, mut each: impl FnMut(&Sim)) {
    let impulse = sim.unit(ship).unwrap().stats.max_speed.max(sim.unit(ship).unwrap().stats.warp_speed);
    let most = (impulse / Fixed::from_int(TICK_HZ as i32)).to_f32() as f64 * 1.5 + 1.0;
    for _ in 0..ticks {
        let before = pos(sim, ship);
        sim.step(&[]);
        let step = gap(before, pos(sim, ship));
        assert!(step <= most, "{:?}: thrown {step} in one tick at {:?}", sim.content().unwrap().profile(), before.to_f32());
        each(sim);
        if sim.unit(ship).unwrap().target.is_none() {
            break;
        }
    }
}

#[test]
fn a_craft_in_a_ring_of_stations_flies_out_over_them_to_every_side() {
    for profile in PROFILES {
        for (x, z) in SIDES {
            let mut sim = ringed(profile, Vec::new());
            let ship = put(&mut sim, "fx_cruiser", Vec3::ZERO);
            let to = v(x * 5, z * 5);
            go(&mut sim, ship, to);
            let mut top = Fixed::ZERO;
            fly(&mut sim, ship, 6000, |sim| top = top.max(pos(sim, ship).y));
            let left = gap(pos(&sim, ship), to);
            assert!(left < 150.0, "{profile:?} to {x},{z}: stopped {left} short at {:?}", pos(&sim, ship).to_f32());
            assert!(top > Fixed::from_int(100), "{profile:?} to {x},{z}: passed at height {top:?}");
            assert!(sim.over_stations.is_empty(), "{profile:?} to {x},{z}: done");
        }
    }
}

#[test]
fn a_craft_lower_than_the_stations_flies_out_under_them() {
    for profile in PROFILES {
        let mut sim = ringed(profile, Vec::new());
        let low = |x, z| Vec3 { y: Fixed::from_int(-20), ..v(x, z) };
        let ship = put(&mut sim, "fx_cruiser", low(0, 0));
        go(&mut sim, ship, low(2500, 0));
        let (mut top, mut bottom) = (Fixed::from_int(-1000), Fixed::ZERO);
        fly(&mut sim, ship, 6000, |sim| {
            let y = pos(sim, ship).y;
            (top, bottom) = (top.max(y), bottom.min(y));
        });
        assert!(gap(pos(&sim, ship), v(2500, 0)) < 150.0, "{profile:?}: {:?}", pos(&sim, ship).to_f32());
        assert!(bottom < Fixed::from_int(-100) && top < Fixed::ZERO, "{profile:?}: between {bottom:?} and {top:?}");
    }
}

/// Four stations so near that the planner has no free cell between them.
#[test]
fn a_craft_squeezed_between_stations_flies_out() {
    for profile in PROFILES {
        for (x, z) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let mut sim = sim_with(Vec::new(), content(profile));
            let key = sim.content().unwrap().key("fx_station").unwrap();
            for (x, z) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                sim.spawn_def(key, PlayerId(2), v(x * 190, z * 190), (Fixed::ZERO, Fixed::ONE)).unwrap();
            }
            let ship = put(&mut sim, "fx_cruiser", Vec3::ZERO);
            let to = v(x * 2500, z * 2500);
            go(&mut sim, ship, to);
            fly(&mut sim, ship, 6000, |_| {});
            let left = gap(pos(&sim, ship), to);
            assert!(left < 150.0, "{profile:?} to {x},{z}: stopped {left} short at {:?}", pos(&sim, ship).to_f32());
        }
    }
}

/// A base and two posts beside it. The gap between them holds a cruiser that is pushed into it, free cells lie all round.
/// Ship and stations at `percent` of their size: the smaller, the nearer the planner's free cells.
fn base_and_posts(profile: Profile, percent: i32) -> Sim {
    let scaled = |v: Fixed| v * Fixed::from_int(percent) / Fixed::from_int(100);
    let base = content(profile);
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        let round = |u: &mut sta_content::UnitDef, body: i32| {
            let body = scaled(Fixed::from_int(body));
            u.radius = body * Fixed::from_int(4) / Fixed::from_int(3);
            u.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: Vec3::ZERO, axes: Vec3 { x: body, y: scaled(Fixed::from_int(80)), z: body } });
        };
        if u.odf == "fx_cruiser" {
            u.radius = scaled(u.radius);
        }
        if u.odf == "fx_station" {
            let mut post = u.clone();
            post.odf = "fx_post".into();
            round(&mut post, 80);
            b = b.unit(post);
            round(&mut u, 150);
        }
        b = b.unit(u);
    }
    let mut sim = sim_with(Vec::new(), Arc::new(b.build().unwrap()));
    let at = |x, z| Vec3 { x: scaled(Fixed::from_int(x)), y: Fixed::ZERO, z: scaled(Fixed::from_int(z)) };
    for (odf, at) in [("fx_station", at(-178, 0)), ("fx_post", at(122, 96)), ("fx_post", at(122, -96))] {
        let key = sim.content().unwrap().key(odf).unwrap();
        sim.spawn_def(key, PlayerId(2), at, (Fixed::ZERO, Fixed::ONE)).unwrap();
    }
    sim
}

/// Collision pushes a craft in a gap narrower than itself back from both sides for ever. The free cells beside the
/// gap are no way out of it: the craft flies over.
#[test]
fn a_craft_wedged_in_a_gap_narrower_than_itself_flies_out() {
    for profile in PROFILES {
        for percent in [100, 75, 50] {
            for (x, z) in SIDES {
                let mut sim = base_and_posts(profile, percent);
                let ship = put(&mut sim, "fx_cruiser", Vec3::ZERO);
                let to = v(x * 5, z * 5);
                go(&mut sim, ship, to);
                let mut over = false;
                fly(&mut sim, ship, 6000, |sim| over |= !sim.over_stations.is_empty());
                let left = gap(pos(&sim, ship), to);
                let what = format!("{profile:?} at {percent} percent to {x},{z}");
                assert!(left < 150.0, "{what}: stopped {left} short at {:?}", pos(&sim, ship).to_f32());
                assert!(over && sim.over_stations.is_empty(), "{what}: over and down again");
            }
        }
    }
}

/// Content in which a cruiser has the body `ship` and a station the outline `station` (semi-axes along x and z).
fn sized(profile: Profile, ship: i32, station: (i32, i32)) -> Arc<ContentDb> {
    let base = content(profile);
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    let radius = |body: i32| Fixed::from_int(body * 4) / Fixed::from_int(3);
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_cruiser" {
            u.radius = radius(ship);
        }
        if u.odf == "fx_station" {
            u.radius = radius(station.0.max(station.1));
            let axes = Vec3 { x: Fixed::from_int(station.0), y: Fixed::from_int(80), z: Fixed::from_int(station.1) };
            u.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: Vec3::ZERO, axes });
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// A craft in a hole between three stations that it just fits into presses into none of them. The ways out are narrower
/// than it is, and free cells lie beyond them: it flies over.
#[test]
fn a_craft_in_a_hole_between_stations_flies_out() {
    for profile in PROFILES {
        for (x, z) in SIDES {
            let mut sim = sim_with(Vec::new(), sized(profile, 75, (80, 80)));
            let key = sim.content().unwrap().key("fx_station").unwrap();
            for (x, z) in [(0, 157), (136, -78), (-136, -78)] {
                sim.spawn_def(key, PlayerId(2), v(x, z), (Fixed::ZERO, Fixed::ONE)).unwrap();
            }
            let ship = put(&mut sim, "fx_cruiser", Vec3::ZERO);
            let to = v(x * 5, z * 5);
            go(&mut sim, ship, to);
            let mut over = false;
            fly(&mut sim, ship, 6000, |sim| over |= !sim.over_stations.is_empty());
            let left = gap(pos(&sim, ship), to);
            assert!(left < 150.0, "{profile:?} to {x},{z}: stopped {left} short at {:?}", pos(&sim, ship).to_f32());
            assert!(over && sim.over_stations.is_empty(), "{profile:?} to {x},{z}: over and down again");
        }
    }
}

/// A craft that touches a long station near its end goes round it, whichever way its goal lies beyond.
#[test]
fn a_craft_that_touches_a_long_station_goes_round_it() {
    for profile in PROFILES {
        for (x, z) in [(-34, -116), (34, -116), (-34, 116), (34, 116)] {
            for ahead in [50, 0, -50] {
                let mut sim = sim_with(Vec::new(), sized(profile, 31, (38, 113)));
                let key = sim.content().unwrap().key("fx_station").unwrap();
                sim.spawn_def(key, PlayerId(2), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
                let ship = put(&mut sim, "fx_cruiser", v(x, z));
                let to = v(-x.signum() * 900, z.signum() * ahead);
                go(&mut sim, ship, to);
                fly(&mut sim, ship, 3000, |_| {});
                let left = gap(pos(&sim, ship), to);
                assert!(left < 150.0, "{profile:?} from {x},{z} to {ahead}: stopped {left} short at {:?}", pos(&sim, ship).to_f32());
            }
        }
    }
}

/// A craft at the mouth of that gap, touching the base and a post, can leave: it keeps to the ground.
#[test]
fn a_craft_that_touches_two_stations_leaves_on_the_ground() {
    for profile in PROFILES {
        for (x, z) in SIDES {
            let mut sim = base_and_posts(profile, 100);
            let ship = put(&mut sim, "fx_cruiser", v(-19, 160));
            let to = v(x * 5, z * 5);
            go(&mut sim, ship, to);
            fly(&mut sim, ship, 9000, |sim| assert!(sim.over_stations.is_empty(), "{profile:?} to {x},{z}: at {:?}", pos(sim, ship).to_f32()));
            let left = gap(pos(&sim, ship), to);
            assert!(left < 150.0, "{profile:?} to {x},{z}: stopped {left} short at {:?}", pos(&sim, ship).to_f32());
        }
    }
}

/// A craft in a gap between two stations narrower than itself, but not in its middle, is pushed out of it: it keeps to
/// the ground.
#[test]
fn a_craft_off_the_middle_of_a_narrow_gap_leaves_on_the_ground() {
    for profile in PROFILES {
        for (x, z) in SIDES {
            let mut sim = sim_with(Vec::new(), content(profile));
            let key = sim.content().unwrap().key("fx_station").unwrap();
            for z in [-210, 210] {
                sim.spawn_def(key, PlayerId(2), v(0, z), (Fixed::ZERO, Fixed::ONE)).unwrap();
            }
            let ship = put(&mut sim, "fx_cruiser", v(40, 0));
            let to = v(x * 5, z * 5);
            go(&mut sim, ship, to);
            // Not `fly`: collision pushes it out of the gap faster than it flies.
            for _ in 0..3000 {
                sim.step(&[]);
                assert!(sim.over_stations.is_empty(), "{profile:?} to {x},{z}: at {:?}", pos(&sim, ship).to_f32());
            }
            let left = gap(pos(&sim, ship), to);
            assert!(left < 150.0, "{profile:?} to {x},{z}: stopped {left} short at {:?}", pos(&sim, ship).to_f32());
        }
    }
}

/// Craft that leave a ring in formation fly over its stations only, not over one they meet later: a follower back in its
/// place plans no way of its own, and is let go as soon as it is clear.
#[test]
fn a_formation_out_of_a_ring_goes_round_the_next_station() {
    for profile in PROFILES {
        let mut sim = ringed(profile, Vec::new());
        let key = sim.content().unwrap().key("fx_station").unwrap();
        for z in [-350, 0, 350] {
            sim.spawn_def(key, PlayerId(2), v(2500, z), (Fixed::ZERO, Fixed::ONE)).unwrap();
        }
        let ships = [(-90, 0), (90, 0), (0, 170)].map(|(x, z)| put(&mut sim, "fx_cruiser", v(x, z)));
        let to = v(5000, 0);
        let order = Order::Move { units: ships.to_vec(), to, queue: false, mode: Some(MoveMode::Formation) };
        sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(order) }]);
        let (mut over, mut arrived) = (false, [false; 3]);
        for _ in 0..9000 {
            sim.step(&[]);
            for id in sim.over_stations.rows() {
                over = true;
                assert!(from_middle(&sim, id) < 1200.0, "{profile:?}: {id:?} at {:?}", pos(&sim, id).to_f32());
            }
            for (arrived, &id) in arrived.iter_mut().zip(&ships) {
                *arrived |= gap(pos(&sim, id), to) < 700.0;
            }
            // Once there, the craft may leave again to attack the stations.
            if arrived == [true; 3] {
                break;
            }
        }
        assert!(over, "{profile:?}");
        assert_eq!(arrived, [true; 3], "{profile:?}: {:?}", ships.map(|id| pos(&sim, id).to_f32()));
    }
}

/// With path planning switched off by a mission, a craft flying over stations is let go once it is clear of them too.
#[test]
fn a_craft_over_stations_is_let_go_without_path_planning() {
    let mut sim = ringed(Profile::Fo4, Vec::new());
    let ship = put(&mut sim, "fx_cruiser", Vec3::ZERO);
    go(&mut sim, ship, v(2500, 0));
    for _ in 0..3000 {
        sim.step(&[]);
        if !sim.over_stations.is_empty() {
            break;
        }
    }
    sim.mission_switches.path_planning = Some(false);
    for _ in 0..3000 {
        sim.step(&[]);
        assert!(sim.over_stations.is_empty() || from_middle(&sim, ship) < 900.0, "at {:?}", pos(&sim, ship).to_f32());
    }
    assert!(sim.over_stations.is_empty());
}

/// [`content`] with stations of a square building footprint, `half` from its middle to its edge.
fn with_footprint(profile: Profile, half: i32) -> Arc<ContentDb> {
    let half = Fixed::from_int(half);
    let base = content(profile);
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_station" {
            u.repair_bounds = Some(sta_content::repair_geometry::RepairBounds {
                min: Vec3 { x: -half, y: Fixed::ZERO, z: -half },
                max: Vec3 { x: half, y: Fixed::ZERO, z: half },
            });
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// Neither a station's building footprint, which only the planner keeps craft out of, nor the one station a craft
/// stands in walls it in: beside a yard, and in the yard that built it, a craft leaves on the ground.
#[test]
fn a_craft_in_or_beside_one_station_does_not_fly_over_it() {
    for profile in PROFILES {
        for (x, to) in [(230, -2500), (230, 2500), (40, 2500), (40, -2500)] {
            let mut sim = sim_with(Vec::new(), with_footprint(profile, 450));
            let key = sim.content().unwrap().key("fx_station").unwrap();
            sim.spawn_def(key, PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
            let ship = put(&mut sim, "fx_cruiser", v(x, 0));
            go(&mut sim, ship, v(to, 0));
            for _ in 0..6000 {
                sim.step(&[]);
                assert!(sim.over_stations.is_empty(), "{profile:?} {x} to {to}: at {:?}", pos(&sim, ship).to_f32());
            }
            assert!(gap(pos(&sim, ship), v(to, 0)) < 150.0, "{profile:?} {x} to {to}: {:?}", pos(&sim, ship).to_f32());
        }
    }
}

/// A ring that only the footprints close: a craft leaves through a gap between the stations.
#[test]
fn a_ring_closed_by_footprints_alone_is_left_through_a_gap() {
    for profile in PROFILES {
        for (x, z) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let mut sim = sim_with(Vec::new(), with_footprint(profile, 620));
            let key = sim.content().unwrap().key("fx_station").unwrap();
            for (x, z) in SIDES {
                sim.spawn_def(key, PlayerId(2), v(x * 3, z * 3), (Fixed::ZERO, Fixed::ONE)).unwrap();
            }
            let ship = put(&mut sim, "fx_cruiser", Vec3::ZERO);
            let to = v(x * 4000, z * 4000);
            go(&mut sim, ship, to);
            fly(&mut sim, ship, 9000, |sim| assert!(sim.over_stations.is_empty(), "{profile:?}: at {:?}", pos(sim, ship).to_f32()));
            assert!(gap(pos(&sim, ship), to) < 150.0, "{profile:?} to {x},{z}: {:?}", pos(&sim, ship).to_f32());
        }
    }
}

/// A ring whose gaps are wide enough for the craft but narrower than a cell of the planner's grid: it leaves through one.
#[test]
fn a_ring_with_gaps_narrower_than_a_cell_is_left_through_one() {
    for profile in PROFILES {
        for (x, z) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let mut sim = sim_with(Vec::new(), content(profile));
            let key = sim.content().unwrap().key("fx_station").unwrap();
            let ship = put(&mut sim, "fx_cruiser", Vec3::ZERO);
            sim.spawn_def(key, PlayerId(2), v(3000, 3000), (Fixed::ZERO, Fixed::ONE)).unwrap();
            let station = sim.obstacles().iter().filter(|o| o.station).map(|o| super::circle(&o.solid).1).max().unwrap();
            let clearance = super::whole(sim.body_radius(sim.unit(ship).unwrap().def)) + crate::avoid::clearance_margin();
            // Neighbours in a ring of eight stand 0.765 of its radius apart.
            let ring = (station + clearance + Fixed::from_int(10)).to_f32() * 2.0 / 0.765;
            for (x, z) in SIDES {
                let at = |side: i32| (side as f32 / RING as f32 * ring) as i32;
                sim.spawn_def(key, PlayerId(2), v(at(x), at(z)), (Fixed::ZERO, Fixed::ONE)).unwrap();
            }
            let to = v(x * 4000, z * 4000);
            go(&mut sim, ship, to);
            fly(&mut sim, ship, 9000, |sim| assert!(sim.over_stations.is_empty(), "{profile:?}: at {:?}", pos(sim, ship).to_f32()));
            assert!(gap(pos(&sim, ship), to) < 150.0, "{profile:?} to {x},{z}: {:?}", pos(&sim, ship).to_f32());
        }
    }
}

/// The craft outside, the one with its goal in the ring with it, and the one that something other
/// than stations holds, keep to the ground.
#[test]
fn only_a_craft_that_stations_alone_wall_in_flies_over_them() {
    for profile in PROFILES {
        let never_over = |sim: &Sim| assert!(sim.over_stations.is_empty(), "{profile:?}: {:?}", sim.over_stations.rows().iter().map(|&id| pos(sim, id).to_f32()).collect::<Vec<_>>());
        let mut sim = ringed(profile, Vec::new());
        let ship = put(&mut sim, "fx_cruiser", v(2500, 0));
        go(&mut sim, ship, Vec3::ZERO);
        fly(&mut sim, ship, 3000, never_over);
        assert!(from_middle(&sim, ship) > f64::from(RING), "{profile:?}: outside");

        let mut sim = ringed(profile, Vec::new());
        let ship = put(&mut sim, "fx_cruiser", v(-200, 0));
        go(&mut sim, ship, v(200, 0));
        fly(&mut sim, ship, 1000, never_over);
        assert!(from_middle(&sim, ship) < f64::from(RING), "{profile:?}: inside");

        // Fields close the ring a second time. Armada I blocks only the core of a field, which closes nothing.
        if profile == Profile::Sta1Classic {
            continue;
        }
        let fields = SIDES.map(|(x, z)| sphere(RegionKind::AsteroidField, "fx_asteroids", x * 5 / 2, z * 5 / 2, 700));
        let mut sim = ringed(profile, fields.to_vec());
        let ship = put(&mut sim, "fx_cruiser", Vec3::ZERO);
        go(&mut sim, ship, v(4000, 0));
        fly(&mut sim, ship, 1000, never_over);
        assert!(from_middle(&sim, ship) < f64::from(RING), "{profile:?}: fields too");
    }
}

/// An order ended above a station leaves the craft there; the next one takes it on, and a goal
/// inside a station still ends at its edge.
#[test]
fn a_craft_halted_over_a_station_is_not_thrown_off_it() {
    for profile in PROFILES {
        let mut sim = ringed(profile, Vec::new());
        let ship = put(&mut sim, "fx_cruiser", Vec3::ZERO);
        go(&mut sim, ship, v(2500, 0));
        for _ in 0..3000 {
            sim.step(&[]);
            if from_middle(&sim, ship) > 480.0 {
                break;
            }
        }
        sim.units.get_mut(ship).unwrap().target = None;
        let halted = pos(&sim, ship);
        fly(&mut sim, ship, 1, |_| {});
        assert!(sim.over_stations.contains(ship) && gap(halted, pos(&sim, ship)) < 20.0, "{profile:?}");
        // The station at the ring's left.
        go(&mut sim, ship, v(-500, 0));
        fly(&mut sim, ship, 6000, |_| {});
        let left = gap(pos(&sim, ship), v(-500, 0));
        assert!(left > 220.0, "{profile:?}: {left} from the station's middle");
    }
}

#[test]
fn a_flight_over_stations_is_saved() {
    let mut sim = ringed(Profile::Fo4, Vec::new());
    let ship = put(&mut sim, "fx_cruiser", Vec3::ZERO);
    go(&mut sim, ship, v(2500, 0));
    for _ in 0..3000 {
        sim.step(&[]);
        if from_middle(&sim, ship) > 400.0 {
            break;
        }
    }
    assert_eq!(sim.over_stations.rows(), [ship]);
    let bytes = sim.snapshot();
    let content = sim.content().cloned();
    let mut loaded = Sim::from_snapshot(&bytes, content.clone()).unwrap();
    assert_eq!(loaded.digest(), sim.digest());
    for _ in 0..600 {
        sim.step(&[]);
        loaded.step(&[]);
        assert_eq!(sim.digest(), loaded.digest());
    }
    assert!(sim.over_stations.is_empty() && from_middle(&sim, ship) > 700.0);

    for rows in [vec![EntityId(9999)], vec![ship, ship]] {
        let bad = chain::with(&bytes, chain::OVER_STATIONS, chain::enc(&rows));
        assert!(chain::corrupt(&bad, content.clone()).contains("craft over stations"), "{rows:?}");
    }
}

/// A craft between the edge of the map and a row of stations stands where the planner has no free cell, and the nearest
/// ones lie beyond the row, behind gaps narrower than itself. That does not make it a craft beyond the row: it gets out,
/// whichever side of the map the row is on, and also where one gap has a little more room than it needs. (Only the
/// Armada II family holds craft in at the edge.)
#[test]
fn a_craft_between_a_row_of_stations_and_the_map_edge_gets_out() {
    const EDGE: i32 = 3000;
    for profile in PROFILES {
        for quarters in 0..4 {
            let at = |x: i32, z: i32| { let (x, z) = (0..quarters).fold((x, z), |(x, z), _| (-z, x)); v(x, z) };
            let goals = [(320, EDGE - 58), (-190, EDGE - 58), (-2000, 2000), (0, 1000)];
            let cases = [0, 20].into_iter().flat_map(|wider| [80, 100, -180, -160].map(|x| (wider, x)));
            for (wider, x, goal) in cases.flat_map(|(wider, x)| goals.map(|goal| (wider, x, goal))) {
                let mut map = MapDef::empty();
                // Craft are held a hundred inside the bounds.
                let corner = |side: i32| Vec3 { y: Fixed::from_int(side * 500), ..v(side * (EDGE + 100), side * (EDGE + 100)) };
                map.bounds = (corner(-1), corner(1));
                let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
                let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: sized(profile, 25, (47, 47)), players: vec![seat(1), seat(2)], options: GameOptions::default() });
                let key = sim.content().unwrap().key("fx_station").unwrap();
                for i in -3..=3 {
                    sim.spawn_def(key, PlayerId(1), at(i * 130 + if i > 0 { wider } else { 0 }, EDGE - 80), (Fixed::ZERO, Fixed::ONE)).unwrap();
                }
                let ship = put(&mut sim, "fx_cruiser", at(x, EDGE - 19));
                let to = at(goal.0, goal.1);
                go(&mut sim, ship, to);
                for _ in 0..3000 {
                    sim.step(&[]);
                    if sim.unit(ship).unwrap().target.is_none() {
                        break;
                    }
                }
                let left = gap(pos(&sim, ship), to);
                assert!(left < 150.0, "{profile:?}, side {quarters}, a gap {wider} wider, {x} to {goal:?}: stopped {left} short at {:?}", pos(&sim, ship).to_f32());
            }
        }
    }
}

/// The same craft on its way to a repair yard: it stands beside the row like one on a move, so it is watched like one,
/// gets out and is repaired.
#[test]
fn a_craft_between_a_row_of_stations_and_the_map_edge_gets_to_its_yard() {
    const EDGE: i32 = 3000;
    let half = Fixed::from_int(400);
    for profile in PROFILES {
        let base = sized(profile, 25, (47, 47));
        let mut b = ContentDb::builder().profile(profile).features(profile.features());
        for w in base.weapons() {
            b = b.weapon(w.clone());
        }
        for u in base.units() {
            let mut u = u.clone();
            if u.odf == "fx_yard" {
                u.repair.repair_facility = Some(true);
                u.radius = Fixed::from_int(100);
            }
            b = b.unit(u);
        }
        let content = Arc::new(b.build().unwrap());
        for quarters in 0..4 {
            let at = |x: i32, z: i32| { let (x, z) = (0..quarters).fold((x, z), |(x, z), _| (-z, x)); v(x, z) };
            for (wider, x) in [0, 20].into_iter().flat_map(|wider| [80, 100, -180, -160].map(|x| (wider, x))) {
                let mut map = MapDef::empty();
                let corner = |side: i32| Vec3 { y: Fixed::from_int(side * 500), ..v(side * (EDGE + 100), side * (EDGE + 100)) };
                map.bounds = (corner(-1), corner(1));
                let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
                let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: Arc::clone(&content), players: vec![seat(1), seat(2)], options: GameOptions::default() });
                let key = content.key("fx_station").unwrap();
                for i in -3..=3 {
                    sim.spawn_def(key, PlayerId(1), at(i * 130 + if i > 0 { wider } else { 0 }, EDGE - 80), (Fixed::ZERO, Fixed::ONE)).unwrap();
                }
                let yard = put(&mut sim, "fx_yard", at(0, 1000));
                let ship = put(&mut sim, "fx_cruiser", at(x, EDGE - 19));
                sim.units.get_mut(ship).unwrap().hull[0] = half;
                sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Repair { units: vec![ship], yard: Some(yard) }) }]);
                assert_eq!(sim.repairs().yard_of(ship), Some(yard));
                for _ in 0..4000 {
                    sim.step(&[]);
                    if sim.repairs().yard_of(ship).is_none() {
                        break;
                    }
                }
                let u = sim.unit(ship).unwrap();
                assert!(u.hull[0] == u.hull[1], "{profile:?}, side {quarters}, a gap {wider} wider, {x}: not repaired, at {:?}, still in line: {}", u.pos.to_f32(), sim.repairs().yard_of(ship).is_some());
            }
        }
    }
}
