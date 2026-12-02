//! Armada I alert rules (#1473), over authored content under `Sta1Classic`.

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::TeamId;

use crate::command::{AlertState, Command, CommandKind, Edit, Order};
use crate::event::SimEvent;
use crate::view::UnitFlags;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::warp_override_tests::script;
use crate::{EntityId, Fixed, PlayerId, Sim, Vec3, WorldSource};

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// `a_ship` (armed), `a_green` (armed, `defaultGreenAlert`), `a_target` (unarmed),
/// and two stations: `a_yard` (a shipyard) and `a_lab` (research).
fn db(profile: Profile) -> ContentDb {
    let mut gun = WeaponDef::new("a_gun", "phaser", WeaponKind::Beam);
    gun.range = Fixed::from_int(400);
    gun.damage = Fixed::from_int(1);
    gun.refire = 30;
    gun.duration = 5;
    let mut ship = UnitDef::new("a_ship", "craft");
    ship.race = "st".into();
    ship.movement = sta_content::MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 1.0);
    ship.radius = Fixed::from_int(20);
    ship.sensor = Fixed::from_int(6000);
    ship.hull = Fixed::from_int(100_000);
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("a_gun"), node: "hp01".into(), arc: None }];
    let mut green = ship.clone();
    green.odf = "a_green".into();
    green.stats.default_green_alert = Some(true);
    let mut target = ship.clone();
    target.odf = "a_target".into();
    target.hardpoints.clear();
    let station = |odf: &str, class: &str| {
        let mut s = UnitDef::new(odf, class);
        s.race = "st".into();
        s.radius = Fixed::from_int(30);
        s.hull = Fixed::from_int(100_000);
        s
    };
    ContentDb::builder()
        .profile(profile)
        .features(profile.features())
        .weapon(gun)
        .unit(ship)
        .unit(green)
        .unit(target)
        .unit(station("a_yard", "shipyard"))
        .unit(station("a_lab", "research"))
        .build()
        .expect("consistent")
}

fn game_with(content: Arc<ContentDb>) -> Sim {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "st".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(sta_content::MapDef::empty()),
        content,
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    })
}

fn game() -> Sim {
    game_with(Arc::new(db(Profile::Sta1Classic)))
}

fn put(sim: &mut Sim, odf: &str, owner: u8, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(owner), at, AHEAD).unwrap()
}

fn order(player: u8, o: Order) -> Command {
    Command { player: PlayerId(player), seq: 0, kind: CommandKind::Order(o) }
}

fn alert(sim: &mut Sim, unit: EntityId, level: AlertState) {
    assert!(script(sim, Edit::Alert(unit, level)));
}

/// What `who` fired at over `ticks`.
fn shots(sim: &mut Sim, who: EntityId, ticks: u64) -> Vec<EntityId> {
    let mut at = Vec::new();
    for _ in 0..ticks {
        for e in WorldSource::step(sim, &[]).events {
            if let SimEvent::Fired { shooter, target: crate::event::Target::Entity(t), .. } = e
                && shooter == who
            {
                at.push(t);
            }
        }
    }
    at
}

fn pos(sim: &Sim, id: EntityId) -> Vec3 {
    sim.unit(id).unwrap().pos
}

fn stamp(sim: &mut Sim, id: EntityId) {
    let now = sim.tick;
    sim.alerts.stamp(id, now);
}

#[test]
fn a_default_green_class_starts_green_in_both_games() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let mut sim = game_with(Arc::new(db(profile)));
        let green = put(&mut sim, "a_green", 1, v(0, 0));
        let plain = put(&mut sim, "a_ship", 1, v(0, 100));
        assert_eq!(sim.alert_of(green), AlertState::Green, "{profile:?}");
        assert_eq!(sim.alert_of(plain), AlertState::Red);
    }
}

#[test]
fn yellow_fires_only_at_whoever_is_firing_at_it() {
    let mut sim = game();
    let me = put(&mut sim, "a_ship", 1, v(0, 0));
    alert(&mut sim, me, AlertState::Yellow);
    let passive = put(&mut sim, "a_target", 2, v(0, 100));
    stamp(&mut sim, me);
    assert_eq!(shots(&mut sim, me, 90), [], "a recent hit alone opens nothing in Armada I");
    let attacker = put(&mut sim, "a_ship", 2, v(0, 300));
    let at = shots(&mut sim, me, 90);
    assert!(!at.is_empty() && at.iter().all(|&t| t == attacker), "{at:?}, passive {passive:?}");
    // It stops firing at an attacker that goes to green and so holds fire.
    alert(&mut sim, attacker, AlertState::Green);
    assert_eq!(shots(&mut sim, me, 90), []);
}

#[test]
fn a_cloaked_red_craft_holds_its_fire_until_it_is_aimed_at() {
    let mut sim = game();
    let me = put(&mut sim, "a_ship", 1, v(0, 0));
    sim.units.get_mut(me).unwrap().flags = UnitFlags::CLOAKED;
    put(&mut sim, "a_target", 2, v(0, 100));
    assert_eq!(shots(&mut sim, me, 60), []);
}

#[test]
fn red_fires_at_any_enemy_in_range() {
    let mut sim = game();
    let me = put(&mut sim, "a_ship", 1, v(0, 0));
    let passive = put(&mut sim, "a_target", 2, v(0, 100));
    assert!(shots(&mut sim, me, 60).contains(&passive));
}

/// A green ship at the origin and its owner's yard to the east.
fn flee_scene() -> (Sim, EntityId, EntityId) {
    let mut sim = game();
    let me = put(&mut sim, "a_ship", 1, v(0, 0));
    alert(&mut sim, me, AlertState::Green);
    let yard = put(&mut sim, "a_yard", 1, v(1500, 0));
    put(&mut sim, "a_lab", 1, v(-200, 0));
    (sim, me, yard)
}

fn run(sim: &mut Sim, ticks: u64) {
    for _ in 0..ticks {
        sim.step(&[]);
    }
}

#[test]
fn a_hit_green_craft_flees_to_its_yard_and_stops_beside_it() {
    let (mut sim, me, yard) = flee_scene();
    stamp(&mut sim, me);
    sim.step(&[]);
    let to = sim.unit(me).unwrap().target.expect("on its way");
    // 1.2 times both radii (20 + 30) short of the yard, on the craft's side.
    assert_eq!((to.x, to.z), (pos(&sim, yard).x - Fixed::from_int(60), Fixed::ZERO));
    run(&mut sim, 30 * 60);
    assert!((pos(&sim, me).x - to.x).abs() < Fixed::from_int(60), "{:?}", pos(&sim, me));
}

#[test]
fn only_threatened_idle_green_craft_with_a_yard_flee() {
    let moved = |sim: &mut Sim, me: EntityId| {
        let from = pos(sim, me);
        run(sim, 60);
        pos(sim, me) != from
    };
    let (mut sim, me, _) = flee_scene();
    assert!(!moved(&mut sim, me), "no hit");
    for level in [AlertState::Red, AlertState::Yellow] {
        let (mut sim, me, _) = flee_scene();
        alert(&mut sim, me, level);
        stamp(&mut sim, me);
        assert!(!moved(&mut sim, me), "{level:?}");
    }
    let (mut sim, me, yard) = flee_scene();
    assert!(sim.despawn(yard, None));
    stamp(&mut sim, me);
    assert!(!moved(&mut sim, me), "a research station is no refuge");
    let (mut sim, me, _) = flee_scene();
    let far = put(&mut sim, "a_target", 1, v(0, 900));
    stamp(&mut sim, far);
    assert!(!moved(&mut sim, me), "a friend hit far away");
    let (mut sim, me, _) = flee_scene();
    let near = put(&mut sim, "a_target", 1, v(0, 300));
    stamp(&mut sim, near);
    assert!(moved(&mut sim, me), "a friend hit nearby");
    let (mut sim, me, _) = flee_scene();
    sim.units.get_mut(me).unwrap().flags = UnitFlags::CLOAKED;
    let near = put(&mut sim, "a_target", 1, v(0, 300));
    stamp(&mut sim, near);
    sim.step_green_flee();
    assert!(sim.unit(me).unwrap().target.is_none(), "cloaked: a friend's hit does not send it");
    stamp(&mut sim, me);
    sim.step_green_flee();
    assert!(sim.unit(me).unwrap().target.is_some(), "its own hit does");
    // An attack order keeps it where it is told to be.
    let (mut sim, me, _) = flee_scene();
    let enemy = put(&mut sim, "a_target", 2, v(0, 150));
    WorldSource::step(&mut sim, &[order(1, Order::Attack { units: vec![me], target: enemy })]);
    stamp(&mut sim, me);
    run(&mut sim, 1);
    assert!(sim.unit(me).unwrap().target.is_none_or(|t| t.x == Fixed::ZERO), "not sent to the yard");
    assert_eq!(sim.weapons.attack_of(me), Some(enemy));
}

#[test]
fn the_alert_order_cancels_an_attack_at_yellow_and_green_but_not_at_red() {
    for (profile, level, kept) in [
        (Profile::Sta1Classic, AlertState::Yellow, false),
        (Profile::Sta1Classic, AlertState::Green, false),
        (Profile::Sta1Classic, AlertState::Red, true),
        (Profile::Sta2Classic, AlertState::Green, true),
    ] {
        let mut sim = game_with(Arc::new(db(profile)));
        let me = put(&mut sim, "a_ship", 1, v(0, 0));
        let enemy = put(&mut sim, "a_target", 2, v(0, 2000));
        WorldSource::step(&mut sim, &[order(1, Order::Attack { units: vec![me], target: enemy })]);
        run(&mut sim, 5);
        WorldSource::step(&mut sim, &[order(1, Order::Alert { units: vec![me], level })]);
        assert_eq!(sim.weapons.attack_of(me) == Some(enemy), kept, "{profile:?} {level:?}");
        assert_eq!(sim.unit(me).unwrap().target.is_some(), kept, "{profile:?} {level:?}");
    }
    // A script's alert call sets the level and nothing else.
    let mut sim = game();
    let me = put(&mut sim, "a_ship", 1, v(0, 0));
    let enemy = put(&mut sim, "a_target", 2, v(0, 2000));
    WorldSource::step(&mut sim, &[order(1, Order::Attack { units: vec![me], target: enemy })]);
    alert(&mut sim, me, AlertState::Green);
    assert_eq!(sim.weapons.attack_of(me), Some(enemy));
}

#[test]
fn the_fire_targets_survive_a_snapshot_and_exist_only_under_armada_i() {
    let content = Arc::new(db(Profile::Sta1Classic));
    let mut sim = game_with(content.clone());
    let me = put(&mut sim, "a_ship", 1, v(0, 0));
    alert(&mut sim, me, AlertState::Yellow);
    let attacker = put(&mut sim, "a_ship", 2, v(0, 300));
    run(&mut sim, 45);
    assert_eq!(sim.alerts.aim_of(attacker), Some(me));
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
    assert_eq!(loaded.alerts.aim_rows(), sim.alerts.aim_rows());
    assert_eq!(loaded.digest(), sim.digest());
    run(&mut sim, 90);
    run(&mut loaded, 90);
    assert_eq!(loaded.digest(), sim.digest());
    assert!(sim.despawn(me, None));
    assert_eq!(sim.alerts.aim_of(attacker), None, "no row outlives its target");

    let mut sim = game_with(Arc::new(db(Profile::Sta2Classic)));
    put(&mut sim, "a_ship", 1, v(0, 0));
    put(&mut sim, "a_ship", 2, v(0, 300));
    run(&mut sim, 45);
    assert_eq!(sim.alerts.aim_rows(), []);
}
