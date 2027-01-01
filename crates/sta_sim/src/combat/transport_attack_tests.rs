//! The transport attack ([`super::boarding`]): an armed `raider` with `ASSAULT` and an unarmed `prize` in transporter
//! range, with invented crews, ranges and shields. The rules are per game ([`super::rules::TransportAttack`]).

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::boarding::TransportRules;
use super::rules::TransportAttack;
use crate::command::{Command, CommandKind, Order};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// The maximum crew of both ships; the raider starts with all of it.
const CREW: i32 = 140;
const LOW: u8 = 0;
const MEDIUM: u8 = 1;
const HIGH: u8 = 2;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(z: i32) -> Vec3 {
    Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: n(z) }
}

fn db(profile: Profile, edit: &dyn Fn(&mut UnitDef)) -> Arc<ContentDb> {
    let mut features = profile.features();
    features.start_fire_hold = false;
    features.crew_weapon_delay = false;
    let mut gun = WeaponDef::new("tt_gun", "phaser", WeaponKind::Beam);
    gun.range = n(600);
    gun.damage = Fixed::ONE;
    gun.refire = 6;
    gun.duration = 1;
    gun.initial_shot_delay_modifier = Some(Fixed::ZERO);
    let mut raider = UnitDef::new("tt_raider", "craft");
    raider.race = "raiders".into();
    raider.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 1.0);
    raider.radius = n(10);
    raider.sensor = n(3000);
    raider.hull = n(100_000);
    raider.crew = n(CREW);
    raider.maximum_crew = Some(n(CREW));
    let mut prize = raider.clone();
    prize.odf = "tt_prize".into();
    prize.race = "prizes".into();
    prize.shields.max = n(5000);
    prize.shields.recharge = Fixed::ZERO;
    prize.repair.recycles_in_place = Some(true);
    prize.repair.recycle_time = Some(n(100));
    prize.movement = UnitDef::new("tt_prize", "craft").movement;
    raider.hardpoints = vec![Hardpoint { weapon: DefRef::new("tt_gun"), node: "hp01".into(), arc: None }];
    raider.transport.assault = true;
    edit(&mut raider);
    Arc::new(ContentDb::builder().profile(profile).features(features).weapon(gun).unit(raider).unit(prize).build().unwrap())
}

struct Scene {
    sim: Sim,
    db: Arc<ContentDb>,
    raider: EntityId,
    prize: EntityId,
}

/// The raider of seat 0, a computer's or a human's, `gap` from the prize of seat 1. Seat 2 is on seat 0's team.
fn scene_of(db: Arc<ContentDb>, computer: bool, gap: i32) -> Scene {
    let seat = |id: u8, team: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(team), race: "tt".into(), control };
    let first = if computer { Control::Ai("test".into()) } else { Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 7,
        map: Arc::new(MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![seat(0, 0, first), seat(1, 1, Control::Idle), seat(2, 0, Control::Idle)],
        options: GameOptions::default(),
    });
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let raider = sim.spawn_def(db.key("tt_raider").unwrap(), PlayerId(0), at(0), ahead).unwrap();
    let prize = sim.spawn_def(db.key("tt_prize").unwrap(), PlayerId(1), at(gap), ahead).unwrap();
    Scene { sim, db, raider, prize }
}

/// In transporter range, the prize's shields down.
fn open_scene(profile: Profile, computer: bool) -> Scene {
    let mut s = scene_of(db(profile, &|_| {}), computer, 250);
    s.lower_shields();
    s
}

impl Scene {
    fn lower_shields(&mut self) {
        self.sim.units.get_mut(self.prize).unwrap().shields.now = [Fixed::ZERO; 4];
    }
    fn autonomy(&mut self, level: u8) {
        self.sim.autonomy.set_for_test(self.raider, [1, level]);
    }
    fn set_crew(&mut self, id: EntityId, now: i32) {
        self.sim.units.get_mut(id).unwrap().crew = Some([n(now), n(CREW)]);
    }
    fn crew(&self, id: EntityId) -> Fixed {
        self.sim.units.get(id).unwrap().crew.unwrap()[0]
    }
    fn owner(&self, id: EntityId) -> PlayerId {
        self.sim.units.get(id).unwrap().owner
    }
    fn boarding(&self) -> bool {
        self.sim.transports().boarding_target_of(self.raider) == Some(self.prize)
    }
    fn attacking(&self) -> bool {
        self.sim.weapons.attack_of(self.raider) == Some(self.prize)
    }
    /// The shots the raider fires in `ticks` ticks.
    fn run(&mut self, ticks: u64) -> usize {
        (0..ticks).map(|_| self.sim.step(&[]).events.iter().filter(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == self.raider)).count()).sum()
    }
    fn order(&mut self, player: u8, order: Order) {
        self.sim.step(&[Command { player: PlayerId(player), seq: 0, kind: CommandKind::Order(order) }]);
    }
    fn attack(&mut self) {
        self.order(0, Order::Attack { units: vec![self.raider], target: self.prize });
    }
    fn transport(&mut self, attack: bool) {
        self.order(0, Order::Transport { units: vec![self.raider], target: self.prize, attack });
    }
    fn stop(&mut self) {
        self.order(0, Order::Stop { units: vec![self.raider] });
    }
    /// The raider picks the prize itself, as an idle craft does.
    fn pick(&mut self) {
        self.sim.attack_own_pick(self.raider, crate::watchdog::OwnPick { enemy: self.prize, named: false });
        self.sim.step(&[]);
    }
}

#[test]
fn an_ordered_transport_attack_fires_at_raised_shields_and_boards_without_a_shot_once_they_are_down() {
    for profile in FAMILY {
        let mut s = scene_of(db(profile, &|_| {}), false, 250);
        s.autonomy(LOW); // the order counts, not the ship's own choice
        s.transport(true);
        assert!(s.attacking() && !s.boarding(), "{profile:?}: it attacks");
        assert!(s.run(30) > 0, "{profile:?}: it fires");
        assert_eq!(s.crew(s.raider), n(CREW), "{profile:?}: nobody beams through shields");
        s.lower_shields();
        assert_eq!(s.run(1), 0, "{profile:?}");
        assert!(s.boarding(), "{profile:?}: the shields are down");
        assert!(s.crew(s.raider) < n(CREW), "{profile:?}: the first party is off");
        assert_eq!(s.run(40), 0, "{profile:?}: no shot while it boards");
        assert!(s.attacking(), "{profile:?}: the attack stands");
    }
}

#[test]
fn a_transport_attack_closes_in_on_a_target_out_of_reach() {
    for profile in FAMILY {
        let mut s = scene_of(db(profile, &|_| {}), false, 1500);
        s.transport(true);
        s.run(150);
        assert!(s.attacking(), "{profile:?}");
        assert!(s.sim.unit(s.raider).unwrap().pos.z > n(50), "{profile:?}: on its way");
    }
}

#[test]
fn the_capture_ends_the_transport_attack() {
    for profile in FAMILY {
        let mut s = open_scene(profile, false);
        s.set_crew(s.prize, 2);
        s.transport(true);
        assert!(s.boarding(), "{profile:?}");
        s.run(TransportRules::of(&s.db).action_delay);
        assert_eq!(s.owner(s.prize), PlayerId(0), "{profile:?}: taken");
        s.run(1);
        assert!(!s.attacking() && !s.sim.transports().is_attack(s.raider), "{profile:?}");
        assert_eq!(s.sim.transports().target_of(s.raider), None, "{profile:?}: no crew for the captured ship");
    }
}

/// The red status of the crew, a quarter without a race key, stops a plain transport and not this one.
#[test]
fn a_transport_attack_goes_on_to_the_crew_floor_and_then_fires_again() {
    for profile in FAMILY {
        let mut s = open_scene(profile, false);
        let rules = TransportRules::of(&s.db);
        s.set_crew(s.raider, 20);
        s.transport(true);
        s.run(5 * rules.delay);
        assert!(s.crew(s.raider) <= rules.min_crew, "{profile:?}: {:?}", s.crew(s.raider));
        assert!(s.attacking() && !s.boarding(), "{profile:?}");
        assert!(s.run(30) > 0, "{profile:?}: back to its guns");
    }
}

#[test]
fn a_plain_attack_becomes_a_transport_attack_by_game_commander_and_autonomy() {
    for profile in FAMILY {
        let roots = profile == Profile::Fo4;
        for (computer, level) in [false, true].into_iter().flat_map(|c| [LOW, MEDIUM, HIGH].map(|l| (c, l))) {
            let mut s = open_scene(profile, computer);
            s.autonomy(level);
            s.set_crew(s.prize, 20);
            s.attack();
            let want = match (roots, computer) {
                (true, true) => level != LOW,
                (true, false) => false,
                (false, true) => true,
                (false, false) => level != LOW,
            };
            assert!(s.attacking(), "{profile:?}, computer {computer}, {level}");
            assert_eq!(s.boarding(), want, "{profile:?}, computer {computer}, {level}");
        }
    }
    assert!(TransportAttack::of(Profile::Sta1Classic).is_none() && TransportAttack::of(Profile::Native).is_none());
}

#[test]
fn a_plain_attack_without_the_assault_key_only_fires() {
    for profile in FAMILY {
        let mut s = scene_of(db(profile, &|raider| raider.transport.assault = false), true, 250);
        s.lower_shields();
        s.set_crew(s.prize, 20);
        s.autonomy(HIGH);
        s.attack();
        assert!(s.attacking() && !s.boarding(), "{profile:?}");
        assert_eq!(s.crew(s.raider), n(CREW), "{profile:?}");
    }
}

/// A target the ship picked itself: high autonomy boards, medium with more than half the crew, low never.
#[test]
fn a_humans_ship_boards_its_own_pick_as_its_autonomy_allows() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        for (level, crew, want) in [(HIGH, 60, true), (MEDIUM, 80, true), (MEDIUM, 70, false), (LOW, 140, false)] {
            let mut s = open_scene(profile, false);
            s.autonomy(level);
            s.set_crew(s.raider, crew);
            s.set_crew(s.prize, 20);
            s.pick();
            assert!(s.attacking(), "{profile:?}");
            assert_eq!(s.boarding(), want, "{profile:?}: autonomy {level}, crew {crew}");
        }
        // The level counts as it stands, also while it boards.
        let mut s = open_scene(profile, false);
        s.autonomy(HIGH);
        s.set_crew(s.prize, 100);
        s.pick();
        assert!(s.boarding(), "{profile:?}");
        s.autonomy(LOW);
        s.run(1);
        assert!(!s.boarding(), "{profile:?}: turned off");
    }
}

/// A craft that boards stands still on purpose. The stuck-order watch on an attack of its own pick, begun while it
/// still closed in, ends there: left running it would end the attack while the parties still go over.
#[test]
fn boarding_ends_the_watch_on_an_attack_that_closed_in() {
    let mut s = open_scene(Profile::Sta2Classic, false);
    s.autonomy(HIGH);
    s.set_crew(s.prize, 100);
    s.pick();
    assert!(s.boarding() && s.attacking());
    // As a tick on which the prize was still out of the guns' reach left it.
    let tick = s.sim.clock;
    s.sim.watchdog.note_closing(s.raider, Some(s.prize), tick);
    assert_eq!(s.sim.watchdog.closing_rec().len(), 1);
    s.run(1);
    assert!(s.boarding() && s.attacking());
    assert!(s.sim.watchdog.closing_rec().is_empty(), "no watch on the way while it boards");
}

/// The hooks compare the crews: a computer wants a target of under half its own maximum, a human's ship one of under
/// its whole maximum where it chose the target itself; the player's order is not weighed.
#[test]
fn the_fleet_operations_hooks_weigh_the_crews_and_stock_does_not() {
    for profile in FAMILY {
        let hooks = profile != Profile::Sta2Classic;
        for (theirs, want) in [(69, true), (70, !hooks)] {
            let mut s = open_scene(profile, true);
            s.autonomy(HIGH);
            s.set_crew(s.prize, theirs);
            s.attack();
            assert_eq!(s.boarding(), want, "{profile:?}: a computer against {theirs}");
        }
        let mut ordered = open_scene(profile, false);
        ordered.transport(true);
        assert!(ordered.boarding(), "{profile:?}: a player's order at a full crew");
        if profile == Profile::Fo4 {
            continue; // A human's own pick never boards there.
        }
        for (theirs, want) in [(139, true), (140, !hooks)] {
            let mut s = open_scene(profile, false);
            s.autonomy(HIGH);
            s.set_crew(s.prize, theirs);
            s.pick();
            assert_eq!(s.boarding(), want, "{profile:?}: an own pick with {theirs}");
        }
    }
}

#[test]
fn another_order_ends_the_transport_attack() {
    let mut s = open_scene(Profile::Sta2Classic, false);
    s.transport(true);
    assert!(s.boarding());
    s.order(0, Order::Move { units: vec![s.raider], to: at(-500), queue: false, mode: None });
    assert!(!s.sim.transports().is_attack(s.raider) && s.sim.transports().target_of(s.raider).is_none());
    // Neither an ally nor the seat's own ship is a target.
    s.sim.units.get_mut(s.prize).unwrap().owner = PlayerId(2);
    s.transport(true);
    assert!(!s.attacking() && !s.sim.transports().is_attack(s.raider));
}

#[test]
fn nobody_beams_over_to_a_ship_that_is_being_taken_apart() {
    for profile in FAMILY {
        let mut s = open_scene(profile, false);
        s.order(1, Order::Decommission { units: vec![s.prize], yard: None });
        assert!(s.sim.recycles.job_of(s.prize).is_some_and(|job| job.left.is_some()), "{profile:?}");
        s.transport(true);
        assert!(s.attacking() && !s.boarding(), "{profile:?}: the attack only fires");
        s.transport(false);
        assert_eq!(s.crew(s.raider), n(CREW), "{profile:?}: nor does a plain transport");
    }
}

/// Stopping and starting anew does not shorten the wait between two parties (Armada II family; read from the
/// executable, static).
#[test]
fn a_transport_ordered_again_keeps_the_wait_for_its_next_party() {
    for profile in FAMILY {
        for attack in [false, true] {
            let mut s = open_scene(profile, false);
            let (party, delay) = (TransportRules::of(&s.db).party, TransportRules::of(&s.db).delay);
            let sent = |s: &Scene| n(CREW) - s.crew(s.raider);
            s.transport(attack);
            assert_eq!(sent(&s), party, "{profile:?}: at once");
            s.run(5);
            s.transport(attack);
            s.stop();
            s.transport(attack);
            s.run(delay - 9);
            assert_eq!(sent(&s), party, "{profile:?}: no party for an order");
            s.run(1);
            assert_eq!(sent(&s), party + party, "{profile:?}: the next when it is due");
        }
    }
}

/// Roots: the plain transport order of a class with `weldingAnimSpeed` 0 becomes a transport attack where it cannot
/// start.
#[test]
fn a_plain_transport_that_cannot_start_becomes_a_transport_attack_in_roots() {
    let weld = |profile, speed: i32, gap| scene_of(db(profile, &|raider| {
        raider.transport.assault = false;
        raider.transport.welding_anim_speed = Some(n(speed));
    }), false, gap);
    let mut s = weld(Profile::Fo4, 0, 250);
    s.transport(false);
    assert!(s.attacking() && s.run(30) > 0, "raised shields: it opens fire");
    s.lower_shields();
    s.run(1);
    assert!(s.boarding(), "and boards when they fall");
    let mut far = weld(Profile::Fo4, 0, 1500);
    far.lower_shields();
    far.transport(false);
    assert!(far.attacking(), "out of transporter range");
    let mut open = weld(Profile::Fo4, 0, 250);
    open.lower_shields();
    open.transport(false);
    assert!(!open.attacking() && open.sim.transports().ordered_target_of(open.raider).is_some(), "it can start: a plain transport");
    for (profile, speed) in [(Profile::Fo4, 1), (Profile::FleetOps4, 0), (Profile::Sta2Classic, 0)] {
        let mut s = weld(profile, speed, 250);
        s.transport(false);
        assert!(!s.attacking() && !s.sim.transports().is_attack(s.raider), "{profile:?}, {speed}");
    }
}

/// An attack that has not boarded yet, one that does and a wait left behind are all in the snapshot.
#[test]
fn a_transport_attack_and_a_wait_survive_a_snapshot() {
    let same = |s: &mut Scene, what: &str| {
        let mut copy = Sim::from_snapshot(&s.sim.snapshot(), Some(Arc::clone(&s.db))).unwrap();
        assert_eq!(copy.digest(), s.sim.digest(), "{what}");
        assert_eq!(copy.transports().to_rec().attacks, s.sim.transports().to_rec().attacks, "{what}");
        assert_eq!(copy.transports().to_rec().holds, s.sim.transports().to_rec().holds, "{what}");
        for _ in 0..40 {
            copy.step(&[]);
            s.sim.step(&[]);
            assert_eq!(copy.digest(), s.sim.digest(), "{what}");
        }
    };
    let mut s = scene_of(db(Profile::Sta2Classic, &|_| {}), false, 250);
    s.transport(true);
    s.run(3);
    assert!(s.sim.transports().is_attack(s.raider) && !s.boarding());
    same(&mut s, "attacking");
    s.lower_shields();
    s.run(2);
    assert!(s.boarding());
    same(&mut s, "boarding");
    s.run(3);
    s.stop();
    assert!(s.sim.transports().target_of(s.raider).is_none() && !s.sim.transports().is_empty());
    same(&mut s, "waiting");
}
