//! An idle craft turns to the enemy it holds in its own pick, over authored content (no game data).

use sta_content::Profile;
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

use super::approach_tests::{db, sim};
use crate::command::{AlertState, Command, CommandKind, Edit, Order};
use crate::{Sim, WorldSource};

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
const TURNS: [Profile; 3] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4];

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

fn put(sim: &mut Sim, odf: &str, owner: u8, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(owner), at, AHEAD).unwrap()
}

fn order(order: Order) -> Command {
    Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }
}

fn run(sim: &mut Sim, ticks: u32) {
    for _ in 0..ticks {
        WorldSource::step(sim, &[]);
    }
}

/// A craft at (2000, 2000) that looks up the map, with an unarmed enemy 1500 to its side: in its scan radius, far out
/// of its gun's reach.
fn scene(profile: Profile) -> (Sim, EntityId, EntityId) {
    let mut sim = sim(db(profile, None));
    let craft = put(&mut sim, "st_seer", 1, v(2000, 2000));
    let enemy = put(&mut sim, "st_target", 2, v(3500, 2000));
    (sim, craft, enemy)
}

fn faces_the_enemy(sim: &Sim, craft: EntityId) -> bool {
    sim.unit(craft).unwrap().heading.0 > Fixed::from_f64(0.9)
}

#[test]
fn an_idle_craft_turns_to_the_enemy_in_its_scan_radius_and_stays_idle() {
    for profile in TURNS {
        let (mut sim, craft, _) = scene(profile);
        run(&mut sim, 300);
        assert!(faces_the_enemy(&sim, craft), "{profile:?}: {:?}", sim.unit(craft).unwrap().heading);
        let u = sim.unit(craft).unwrap();
        assert_eq!((u.pos.x, u.pos.z, u.target), (v(2000, 0).x, v(0, 2000).z, None), "{profile:?}: it only turns");
        assert_eq!(sim.weapons.attack_of(craft), None, "{profile:?}: it takes no order");
    }
}

#[test]
fn armada_one_native_and_for_now_roots_craft_keep_their_heading() {
    for profile in [Profile::Native, Profile::Sta1Classic, Profile::Fo4] {
        let (mut sim, craft, _) = scene(profile);
        run(&mut sim, 300);
        assert_eq!(sim.unit(craft).unwrap().heading, AHEAD, "{profile:?}");
    }
}

#[test]
fn a_craft_on_hold_fire_keeps_its_heading() {
    for profile in TURNS {
        let (mut sim, craft, _) = scene(profile);
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Alert(craft, AlertState::Green)));
        run(&mut sim, 300);
        assert_eq!(sim.unit(craft).unwrap().heading, AHEAD, "{profile:?}");
    }
}

/// The turning belongs to a craft without an order: under every order it is off from the order's tick on, and a stop
/// brings it back.
#[test]
fn an_order_of_the_player_ends_the_turning_and_stands() {
    for profile in TURNS {
        let (mut sim, craft, enemy) = scene(profile);
        let ward = put(&mut sim, "st_target", 1, v(2000, 2300));
        run(&mut sim, 1);
        assert_eq!(sim.idle_face_plans().iter().map(|row| row.0).collect::<Vec<_>>(), [craft], "{profile:?}: idle");
        let units = vec![craft];
        for given in [
            Order::move_to(units.clone(), v(2000, 6000), false),
            Order::Guard { units: units.clone(), ward },
            Order::Attack { units: units.clone(), target: enemy },
        ] {
            WorldSource::step(&mut sim, &[order(given.clone())]);
            assert!(sim.idle_face_plans().is_empty(), "{profile:?}: {given:?}");
            run(&mut sim, 5);
            assert!(sim.idle_face_plans().is_empty(), "{profile:?}: {given:?}");
            let kept = match given {
                Order::Move { .. } => sim.unit(craft).unwrap().target.is_some(),
                Order::Attack { target, .. } => sim.weapons.attack_of(craft) == Some(target),
                _ => sim.scripted.job(craft).is_some(),
            };
            assert!(kept, "{profile:?}: {given:?} stands");
        }
        WorldSource::step(&mut sim, &[order(Order::Stop { units })]);
        run(&mut sim, 60);
        assert_eq!(sim.idle_face_plans().len(), 1, "{profile:?}: a stopped craft is idle");
    }
}

/// A craft whose class holds its heading (`turnToFire = 0`) does not turn while idle either.
#[test]
fn a_craft_whose_class_holds_its_heading_does_not_turn() {
    let base = db(Profile::FleetOps4, None);
    let mut builder = sta_content::ContentDb::builder().profile(Profile::FleetOps4).features(Profile::FleetOps4.features());
    for mut unit in base.units().cloned() {
        unit.fleet_policy.hold_heading = unit.odf == "st_seer";
        builder = builder.unit(unit);
    }
    for weapon in base.weapons().cloned() {
        builder = builder.weapon(weapon);
    }
    let mut sim = sim(builder.build().expect("consistent"));
    let craft = put(&mut sim, "st_seer", 1, v(2000, 2000));
    put(&mut sim, "st_target", 2, v(3500, 2000));
    run(&mut sim, 300);
    assert_eq!(sim.unit(craft).unwrap().heading, AHEAD);
}
