//! The hidden craft Fleet Operations data puts on each moon (`sta_content::map::marker_companions`): it stands there for
//! weapons that look for it and for scripts, and changes nothing else in a match.

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, MapDef, MapObject, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{AlertState, Command, CommandKind, Edit, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::UnitFlags;
use sta_sim::{Sim, SimEvent, WorldSource};

const SPOT: i32 = 600;

fn content(profile: Profile) -> Arc<ContentDb> {
    let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
    (gun.damage, gun.range, gun.refire) = (Fixed::ONE, Fixed::from_int(5000), 5);
    let mut ship = UnitDef::new("ship", "craft");
    (ship.hull, ship.radius, ship.sensor) = (Fixed::from_int(1000), Fixed::from_int(40), Fixed::from_int(2000));
    ship.movement = MoveStats::from_f32(152.0, 0.625, 0.15625, 0.375, 1.0);
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("gun"), node: "hp01".into(), arc: None }];
    let mut beacon = UnitDef::new("beacon", "craft");
    // As the data has it: `hidden = 1`, `avoidMe = 0`, `avoidanceClass = 0`, `ignoreInterface = 1`.
    (beacon.hull, beacon.radius, beacon.hidden, beacon.skip_craft_separation) = (Fixed::ONE, Fixed::from_int(40), true, true);
    beacon.stats.avoidance_class = Some(0);
    beacon.fleet_policy.ignore_interface = true;
    Arc::new(ContentDb::builder().profile(profile).features(profile.features()).unit(ship).unit(beacon).weapon(gun).build().unwrap())
}

fn sim(profile: Profile, beacon: bool) -> Sim {
    let object = |odf: &str, owner, x, z| MapObject {
        odf: odf.into(), owner, pos: Vec3::from_f32([x, 0.0, z]), heading: (Fixed::ONE, Fixed::ZERO), label: None, initial: None,
    };
    let mut map = MapDef::empty();
    map.objects = vec![object("ship", Some(0), 0.0, 0.0), object("ship", Some(0), 0.0, 300.0)];
    if beacon {
        map.objects.push(object("beacon", None, SPOT as f32, 0.0));
    }
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 9, map: Arc::new(map), content: content(profile), options: GameOptions::default(), players: vec![seat(0), seat(1)],
    })
}

fn order(order: Order) -> Command {
    Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) }
}

/// One ship flies through the beacon's place, the other to that very place and parks there: each moves as if there were
/// no beacon. Nobody fires at it on red alert or when ordered to, no seat sees it, it cannot be selected, and a save
/// carries it.
#[test]
fn a_hidden_beacon_is_in_nobodys_way_and_no_target() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let run = |beacon: bool| {
            let mut sim = sim(profile, beacon);
            let ids: Vec<EntityId> = sim.view().units.iter().map(|u| u.id).collect();
            let go = |unit, x: i32| order(Order::Move { units: vec![unit], to: Vec3::from_f32([x as f32, 0.0, 0.0]), queue: false, mode: None });
            let alert = |unit| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Alert(unit, AlertState::Red)) };
            let mut commands = vec![alert(ids[0]), alert(ids[1]), go(ids[0], 2 * SPOT), go(ids[1], SPOT)];
            let mut track = Vec::new();
            for tick in 0..900 {
                if tick == 100 {
                    sim = Sim::from_snapshot(&sim.snapshot(), sim.content().cloned()).unwrap();
                }
                let out = sim.step(&std::mem::take(&mut commands));
                assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Fired { .. })), "{profile:?}: nothing to fire at");
                track.push(ids[..2].iter().map(|&id| out.view.unit(id).unwrap().pos).collect::<Vec<_>>());
                if beacon {
                    let hidden = out.view.unit(ids[2]).unwrap_or_else(|| panic!("{profile:?}: gone at {tick}"));
                    assert!(!hidden.flags.contains(UnitFlags::SELECTABLE) && !hidden.owner.is_player(), "{profile:?}");
                    for seat in 0..2 {
                        assert!(out.view.visible_to(PlayerId(seat)).iter().all(|u| u.id != hidden.id), "{profile:?}: seat {seat} sees it");
                    }
                }
            }
            assert_eq!(sim.winners(), None, "{profile:?}");
            if beacon {
                let fired = |out: &sta_sim::TickOutput| out.events.iter().any(|e| matches!(e, SimEvent::Fired { .. }));
                let ordered = fired(&sim.step(&[order(Order::Attack { units: vec![ids[0]], target: ids[2] })]));
                assert!(!ordered && !(0..100).any(|_| fired(&sim.step(&[]))), "{profile:?}: an order fires at it");
            }
            track
        };
        let (with, without) = (run(true), run(false));
        assert!(without.last().unwrap()[0].x > Fixed::from_int(SPOT), "{profile:?}: the fixture moves");
        assert_eq!(with, without, "{profile:?}: the ships move as without it");
    }
}
