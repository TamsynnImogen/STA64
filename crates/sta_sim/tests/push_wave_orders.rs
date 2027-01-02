//! A repulsion wave only interrupts: every craft it pushes takes up again what it was told before, whatever that was.
//! Authored data only (every name and value invented).

use std::sync::Arc;

use sta_content::stock_special::{PushWave, StockSpecial};
use sta_content::{
    A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, NodeIncome, Profile, Region, RegionKind, RegionShape, StationMining, UnitDef, WeaponDef,
    WeaponKind,
};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, MoveMode, Order, Target};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

const GAMES: [Profile; 3] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo4];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

fn sim(profile: Profile, regions: Vec<Region>) -> Sim {
    let base = sta_content::fake::db_with_formations();
    let mut wave = WeaponDef::new("fx_wave", "fx_wave", WeaponKind::Beam);
    wave.base.special = Some(true);
    wave.initial_shot_delay_modifier = Some(Fixed::ZERO);
    wave.range = n(2000);
    // 15 a tick to 900 all around, one point of damage a second, a push of 250 a second, engines off for two seconds.
    let arc = PushWave { cone_cos: n(-1), end: n(900), rate: n(15 * TICK_HZ as i32 / 2), damage: Fixed::ONE };
    wave.a2_special = Some(A2SpecialDef {
        effect: A2Effect::Stock(StockSpecial::Repulsion { force: n(250), wave: Some(arc) }), target: A2Target::Point, duration: 60, flight: 1,
        max_targets: 20, hit_condition: 0, projectile: false,
    });
    let mut b = ContentDb::builder().profile(profile).features(profile.features()).weapon(wave);
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        match u.odf.as_str() {
            "fx_moon" => {
                let mut node = u.clone();
                node.odf = "fx_node".into();
                node.node_income = Some(NodeIncome { mining_rate: Some(n(15)), ..NodeIncome::default() });
                b = b.unit(node);
                u.radius = n(200);
            }
            "fx_station" => {
                u.radius = n(120);
                u.station_mining = Some(StationMining { multiplier: None, can_handle: Some([true, false, false, false]) });
                if profile == Profile::Sta1Classic {
                    u.class.0 = "mining".into();
                }
            }
            "fx_yard" => u.radius = n(120),
            _ => u.radius = n(30),
        }
        b = b.unit(u);
    }
    let mut pusher = UnitDef::new("fx_pusher", "craft");
    pusher.race = "fx".into();
    pusher.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
    (pusher.hull, pusher.crew, pusher.special_energy_max) = (n(1000), n(40), n(500));
    pusher.hardpoints = vec![Hardpoint { weapon: DefRef::new("fx_wave"), node: "hp01".into(), arc: None }];
    let db = b.unit(pusher).build().expect("builds").with_formations(base.formations().clone());
    let mut map = MapDef::empty();
    map.regions = regions;
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup { seed: 17, map: Arc::new(map), content: Arc::new(db), players: vec![seat(0), seat(1)], options: GameOptions::default() })
}

fn spawn(sim: &mut Sim, odf: &str, player: u8, pos: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(player), pos, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn order(player: PlayerId, o: Order) -> Command {
    Command { player, seq: 1, kind: CommandKind::Order(o) }
}

/// Fires a wave at `from` and lets it pass; it reaches all of `ids`.
fn push(sim: &mut Sim, from: Vec3, ids: &[EntityId]) {
    let pusher = spawn(sim, "fx_pusher", 0, from);
    let mut hit = std::collections::BTreeSet::new();
    let to = Target::Point(Vec3 { x: from.x + n(50), ..from });
    let mut out = sim.step(&[order(PlayerId(0), Order::Special { units: vec![pusher], slot: 0, target: to })]);
    for _ in 0..70 {
        hit.extend(out.events.iter().filter_map(|e| match e {
            SimEvent::Hit { target, by: EntityId::NONE, .. } => Some(*target),
            _ => None,
        }));
        out = sim.step(&[]);
    }
    assert!(ids.iter().all(|id| hit.contains(id)), "the wave reached {hit:?} of {ids:?}");
}

/// A group under way, in each mode and for a player or a mission script, pushed toward a planet, a station and asteroids.
#[test]
fn pushed_craft_go_on_to_their_goal() {
    for profile in GAMES {
        for mode in [MoveMode::Group, MoveMode::Formation] {
            for by in [PlayerId(0), PlayerId::SCRIPT] {
                let rocks = Region { kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Sphere { centre: at(450, 1000), radius: n(150) } };
                let mut sim = sim(profile, vec![rocks]);
                spawn(&mut sim, "fx_moon", 1, at(420, 1500));
                spawn(&mut sim, "fx_station", 0, at(350, 600));
                let ids: Vec<EntityId> = (0..6).map(|i| spawn(&mut sim, "fx_frigate", 0, at(i % 3 * 90 - 90, i / 3 * 90))).collect();
                sim.step(&[order(by, Order::Move { units: ids.clone(), to: at(0, 4000), queue: false, mode: Some(mode) })]);
                for from in [at(-250, 700), at(-250, 1400)] {
                    while ids.iter().all(|&id| sim.unit(id).unwrap().pos.z < from.z - n(150)) {
                        sim.step(&[]);
                    }
                    push(&mut sim, from, &ids[..1]);
                }
                let mut given_up = Vec::new();
                for _ in 0..2400 {
                    given_up.extend(sim.step(&[]).events.into_iter().filter(|e| matches!(e, SimEvent::OrderAbandoned { .. })));
                }
                let there: Vec<[f32; 3]> = ids.iter().map(|&id| sim.unit(id).unwrap().pos.to_f32()).collect();
                assert!(given_up.is_empty() && there.iter().all(|p| p[2] > 3600.0), "{profile:?} {mode:?} {by:?}: {there:?} {given_up:?}");
            }
        }
    }
}

/// A freighter pushed at any point of its round, at the moon and at the station too, goes on delivering.
#[test]
fn a_pushed_freighter_goes_on_mining() {
    for profile in GAMES {
        let mut moved = 0;
        for start in (0..2000).step_by(250) {
            let mut sim = sim(profile, Vec::new());
            let moon = spawn(&mut sim, "fx_node", 255, at(0, 0));
            spawn(&mut sim, "fx_station", 0, at(900, 0));
            let miner = spawn(&mut sim, "fx_miner", 0, at(300, 0));
            sim.step(&[order(PlayerId(0), Order::Mine { units: vec![miner], node: moon })]);
            for _ in 0..start {
                sim.step(&[]);
            }
            let here = sim.unit(miner).unwrap().pos;
            push(&mut sim, Vec3 { z: here.z - n(200), ..here }, &[miner]);
            moved += i32::from((sim.unit(miner).unwrap().pos.z - here.z).abs() > n(50));
            let mut loads = 0;
            for _ in 0..5000 {
                loads += sim.step(&[]).events.iter().filter(|e| matches!(e, SimEvent::Delivered { .. })).count();
            }
            assert!(loads >= 2, "{profile:?}, pushed after {start}: {loads} loads, at {:?}", sim.unit(miner).unwrap().pos.to_f32());
        }
        assert!(moved > 4, "{profile:?}: {moved}");
    }
}

/// A craft on its way to a yard, or in it, is repaired after all.
#[test]
fn a_craft_pushed_out_of_its_yard_is_still_repaired() {
    for profile in GAMES {
        for start in (0..600).step_by(60) {
            let mut sim = sim(profile, Vec::new());
            let yard = spawn(&mut sim, "fx_yard", 0, at(0, 0));
            let ship = spawn(&mut sim, "fx_frigate", 0, at(0, -700));
            let hurt = Edit::HullValue(ship, n(60));
            sim.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(hurt) }]);
            sim.step(&[order(PlayerId(0), Order::Repair { units: vec![ship], yard: Some(yard) })]);
            for _ in 0..start {
                sim.step(&[]);
            }
            let here = sim.unit(ship).unwrap().pos;
            push(&mut sim, Vec3 { x: here.x - n(200), ..here }, &[ship]);
            let mut ticks = 0;
            while sim.unit(ship).unwrap().hull[0] < sim.unit(ship).unwrap().hull[1] && ticks < 6000 {
                sim.step(&[]);
                ticks += 1;
            }
            let u = sim.unit(ship).unwrap();
            assert!(ticks < 6000, "{profile:?}, pushed after {start}: hull {:?} at {:?}", u.hull, u.pos.to_f32());
            // And it leaves the yard when told to.
            sim.step(&[order(PlayerId(0), Order::Move { units: vec![ship], to: at(900, 900), queue: false, mode: None })]);
            for _ in 0..900 {
                sim.step(&[]);
            }
            let end = sim.unit(ship).unwrap().pos.to_f32();
            assert!((end[0] - 900.0).abs() < 60.0 && (end[2] - 900.0).abs() < 60.0, "{profile:?}, pushed after {start}: {end:?}");
        }
    }
}

/// An order given at any moment while a craft leaves the yard that repaired it is carried out. Before: the yard's rally
/// point, or nothing, took its place.
#[test]
fn an_order_given_while_leaving_the_yard_is_kept() {
    for profile in GAMES {
        for start in (80..200).step_by(4) {
            let mut sim = sim(profile, Vec::new());
            let yard = spawn(&mut sim, "fx_yard", 0, at(0, 0));
            let ship = spawn(&mut sim, "fx_frigate", 0, at(0, -700));
            let hurt = Edit::HullValue(ship, n(290));
            sim.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(hurt) }]);
            sim.step(&[order(PlayerId(0), Order::Repair { units: vec![ship], yard: Some(yard) })]);
            for _ in 0..start {
                sim.step(&[]);
            }
            sim.step(&[order(PlayerId(0), Order::Move { units: vec![ship], to: at(900, 900), queue: false, mode: None })]);
            for _ in 0..1200 {
                sim.step(&[]);
            }
            let end = sim.unit(ship).unwrap().pos.to_f32();
            assert!((end[0] - 900.0).abs() < 60.0 && (end[2] - 900.0).abs() < 60.0, "{profile:?}, ordered after {start}: {end:?}");
        }
    }
}
