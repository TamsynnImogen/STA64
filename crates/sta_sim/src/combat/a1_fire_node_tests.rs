//! Armada I: a weapon launches from the listed node nearest its target among those within its range of it, and from
//! nothing else; what goes on working without one (read from the executable, static; `fire_node`, `specials::nodes`).

use std::sync::Arc;

use sta_content::{
    A1SpecialDef, A1SpecialKind, A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, FireArc, Hardpoint,
    MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind,
};
use sta_content::def::{A1AreaCannon, A1AreaRelation};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::fire_node::{Asks, Muzzle, Planets, choose, choose_for_point};
use crate::command::{Command, CommandKind, Order, Target};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const BOW: Vec3 = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(60) };
const STERN: Vec3 = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(-60) };
const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: n(y), z: n(z) }
}

struct World {
    sim: Sim,
    db: Arc<ContentDb>,
    ship: EntityId,
    foe: EntityId,
}

/// A ship at the origin facing +z whose mounts hold `weapons` with their resolved nodes, and an unarmed enemy at `foe`.
fn world(weapons: Vec<(WeaponDef, Vec<Vec3>)>, foe: Vec3) -> World {
    world_with(weapons, foe, |_| {})
}

fn world_with(weapons: Vec<(WeaponDef, Vec<Vec3>)>, foe: Vec3, edit: impl FnOnce(&mut UnitDef)) -> World {
    world_of(weapons, foe, edit, |_| {}, None)
}

fn world_of(weapons: Vec<(WeaponDef, Vec<Vec3>)>, foe: Vec3, edit: impl FnOnce(&mut UnitDef), edit_foe: impl FnOnce(&mut UnitDef), play: Option<sta_content::A1Dynamics>) -> World {
    let mut hulk = UnitDef::new("hulk", "craft");
    hulk.hull = n(100_000);
    hulk.radius = n(12);
    hulk.sensor = n(1000);
    let mut ship = hulk.clone();
    ship.odf = "ship".into();
    ship.special_energy_max = n(1000);
    ship.hit_hardpoints.resolved = true;
    let mut builder = ContentDb::builder().profile(Profile::Sta1Classic).features(Profile::Sta1Classic.features()).a1_play_physics(play);
    for (mount, (weapon, nodes)) in weapons.into_iter().enumerate() {
        ship.hardpoints.push(Hardpoint { weapon: DefRef::new(&weapon.odf), node: "fx".into(), arc: None });
        if !nodes.is_empty() {
            ship.hit_hardpoints.origins.push((mount, nodes));
        }
        builder = builder.weapon(weapon);
    }
    edit(&mut ship);
    edit_foe(&mut hulk);
    let mut torpedo = gun(900);
    torpedo.odf = "fx_torpedo".into();
    torpedo.shot_speed = n(300);
    let mut boat = hulk.clone();
    boat.odf = "boat".into();
    boat.hardpoints.push(Hardpoint { weapon: DefRef::new("fx_torpedo"), node: "fx".into(), arc: None });
    let db = Arc::new(builder.weapon(torpedo).unit(ship).unit(hulk).unit(boat).build().unwrap());
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, map: Arc::new(MapDef::empty()), content: Arc::clone(&db), players: vec![seat(0), seat(1)], options: GameOptions::default(),
    });
    let ship = sim.spawn_def(db.key("ship").unwrap(), PlayerId(0), Vec3::ZERO, AHEAD).unwrap();
    let foe = sim.spawn_def(db.key("hulk").unwrap(), PlayerId(1), foe, AHEAD).unwrap();
    World { sim, db, ship, foe }
}

/// A plain shot of `range`.
fn gun(range: i32) -> WeaponDef {
    let mut w = WeaponDef::new("fx_gun", "pulse", WeaponKind::Projectile);
    w.damage = n(5);
    w.range = n(range);
    w.shot_speed = n(30);
    w.refire = 30;
    w.initial_shot_delay_modifier = Some(Fixed::ZERO);
    w
}

/// A special of `class` (a launcher class) ready at once.
fn special(class: &str, kind: WeaponKind, range: i32) -> WeaponDef {
    let mut w = WeaponDef::new("fx_special", class, kind);
    w.range = n(range);
    w.shot_speed = n(300);
    w.energy_cost = n(60);
    w.refire = 300;
    w.initial_shot_delay_modifier = Some(Fixed::ZERO);
    w
}

fn a1(class: &str, kind: A1SpecialKind, range: i32) -> WeaponDef {
    let weapon_kind = if kind == A1SpecialKind::PointDefense { WeaponKind::PointDefence } else { WeaponKind::Projectile };
    let mut w = special(class, weapon_kind, range);
    w.a1_special = Some(A1SpecialDef { duration_ticks: 60, flight_ticks: 90, radius: n(100), limit: 4, hit_condition: 2, ..A1SpecialDef::new(kind) });
    w
}

fn a2(class: &str, effect: A2Effect, target: A2Target, range: i32) -> WeaponDef {
    let mut w = special(class, WeaponKind::Projectile, range);
    w.a2_special = Some(A2SpecialDef { target, effect, duration: 30, flight: 30, max_targets: 4, hit_condition: 2, projectile: false });
    w
}

impl World {
    fn step(&mut self, order: Option<Order>) -> Vec<SimEvent> {
        let command = order.map(|order| Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) });
        self.sim.step(command.as_slice()).events
    }

    /// The events of `ticks` ticks after an attack order.
    fn attack(&mut self, ticks: u64) -> Vec<SimEvent> {
        let mut order = Some(Order::Attack { units: vec![self.ship], target: self.foe });
        (0..ticks).flat_map(|_| self.step(order.take())).collect()
    }

    fn cast(&mut self, target: Target) -> Vec<SimEvent> {
        self.step(Some(Order::Special { units: vec![self.ship], slot: 0, target }))
    }

    /// A craft of the ship's own player.
    fn friend(&mut self, at: Vec3) -> EntityId {
        self.sim.spawn_def(self.db.key("hulk").unwrap(), PlayerId(0), at, AHEAD).unwrap()
    }

    fn energy(&self) -> Option<Fixed> {
        self.sim.specials.energy_of(self.ship)
    }

    /// The energy spent, a little of it back by the recharge.
    fn paid(&self) -> bool {
        self.energy().is_some_and(|left| left < n(950))
    }

    fn choose(&self, range: i32) -> Option<u16> {
        let (u, t) = (self.sim.unit(self.ship).unwrap(), self.sim.unit(self.foe).unwrap());
        let planets = Planets::of(&self.db, &self.sim.units);
        choose(&self.db, self.db.unit(u.def).unwrap(), 0, u, t, Asks { planets: &planets, skip: None, range: n(range) }).and_then(Muzzle::index)
    }
}

fn fired(events: &[SimEvent], ship: EntityId) -> usize {
    events.iter().filter(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == ship)).count()
}

fn nodes(events: &[SimEvent], ship: EntityId) -> Vec<(EntityId, Option<u16>)> {
    events.iter().filter_map(|e| match e {
        SimEvent::ShotNodes { shooter, target, firing, .. } if *shooter == ship => Some((*target, *firing)),
        _ => None,
    }).collect()
}

#[test]
fn the_nearest_node_within_range_of_the_target_fires() {
    let at = |foe| world(vec![(gun(500), vec![BOW, STERN])], foe);
    assert_eq!(at(v(0, 0, 300)).choose(500), Some(0), "ahead: the bow");
    assert_eq!(at(v(0, 0, -300)).choose(500), Some(1), "astern: the stern");
    assert_eq!(at(v(300, 0, 0)).choose(500), Some(0), "abeam: a tie goes to the first listed");
    assert_eq!(at(v(0, 0, 300)).choose(240), Some(0), "as far as the range counts as in it");
    assert_eq!(at(v(0, 0, 300)).choose(239), None);
    assert_eq!(at(v(0, 200, 210)).choose(250), Some(0), "the distance is measured in space: 150 and 200");
    assert_eq!(at(v(0, 200, 210)).choose(249), None);
}

/// The reach is the nodes', not the unit's centre's: a bow node reaches farther ahead than the ship, and a ship whose
/// only node is at its far end stays silent at a target its centre reaches. It keeps its target and its reload.
#[test]
fn a_weapon_reaches_what_its_node_reaches() {
    let mut near = world(vec![(gun(250), vec![BOW])], v(0, 0, 300));
    let ship = near.ship;
    assert!(fired(&near.attack(60), ship) > 0, "the bow node reaches past the ship's own range");

    for nodes in [vec![STERN], Vec::new()] {
        let mut silent = world(vec![(gun(310), nodes)], v(0, 0, 300));
        let events = silent.attack(200);
        assert_eq!(fired(&events, ship), 0);
        assert!(!events.iter().any(|e| matches!(e, SimEvent::WeaponFireSound { .. })), "it makes no sound");
        let now = silent.sim.clock;
        assert!(silent.sim.weapons.mount_ready(ship, 0).is_none_or(|ready| ready <= now), "it does not reload");
        assert_eq!(silent.sim.weapons.attack_of(ship), Some(silent.foe), "it keeps its target");
    }
}

/// The unit chooses and closes in on its target without asking the nodes.
#[test]
fn a_ship_without_a_node_still_closes_in_on_its_target() {
    let mut w = world_with(vec![(gun(300), Vec::new())], v(0, 0, 900), |ship| ship.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3));
    let ship = w.ship;
    assert_eq!(fired(&w.attack(400), ship), 0);
    assert!(w.sim.unit(ship).unwrap().pos.z > n(300), "{:?}", w.sim.unit(ship).unwrap().pos);
}

/// A beam keeps the node it started at, and its start follows that node.
#[test]
fn a_beam_keeps_its_node_while_its_ship_moves() {
    let mut beam = WeaponDef::new("fx_beam", "phaser", WeaponKind::Beam);
    (beam.range, beam.damage, beam.refire, beam.duration) = (n(500), n(5), 200, 60);
    beam.initial_shot_delay_modifier = Some(Fixed::ZERO);
    let mut w = world(vec![(beam, vec![BOW, STERN])], v(0, 0, -300));
    let mut order = Some(Order::Attack { units: vec![w.ship], target: w.foe });
    let started = (0..200).any(|_| !{ w.step(order.take()); w.sim.weapons.beam_aims() }.is_empty());
    assert!(started, "the beam fires");
    assert_eq!(w.sim.weapons.beam_aims()[0].1.attachment.muzzle, STERN, "the node nearest the target");
    // The target is ahead now: a new shot would leave from the bow.
    w.sim.units.get_mut(w.foe).unwrap().pos = v(0, 0, 300);
    assert_eq!(w.choose(500), Some(0));
    for _ in 0..10 {
        w.step(None);
        assert_eq!(w.sim.weapons.beam_aims()[0].1.attachment.muzzle, STERN);
    }
}

/// The fire arc is one answer for the weapon, and only of a shot at a unit.
#[test]
fn no_arc_is_asked_at_a_point() {
    let w = world(vec![(gun(500), vec![BOW])], v(0, 0, 300));
    let arc = FireArc { dir: AHEAD, min_dot: Fixed::from_f64(0.5) };
    let gate = super::weapons::ArcGate::for_mount(&w.db, w.db.weapon(w.db.key("fx_gun").unwrap()).unwrap(), Some(arc));
    let ship = w.sim.unit(w.ship).unwrap();
    assert!(gate.allows(ship, v(0, 0, 300)) && !gate.allows(ship, v(0, 0, -300)));
    assert!(gate.allows_point(ship, v(0, 0, -300)));
}

#[test]
fn point_defence_shoots_what_a_node_reaches_and_else_only_drains() {
    for (list, takes) in [(vec![BOW], true), (vec![v(0, 0, -400)], false), (Vec::new(), false)] {
        let mut w = world(vec![(a1("pointdefenselaser", A1SpecialKind::PointDefense, 200), list.clone())], v(0, 0, 5000));
        let boat = w.sim.spawn_def(w.db.key("boat").unwrap(), PlayerId(1), v(0, 0, 600), AHEAD).unwrap();
        let ship = w.ship;
        let mut events = w.cast(Target::None);
        let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![boat], target: ship }) };
        events.extend(w.sim.step(&[order]).events);
        for _ in 0..200 {
            events.extend(w.step(None));
        }
        assert!(fired(&events, boat) > 0);
        assert_eq!(fired(&events, ship) > 0, takes, "{list:?}");
        assert_eq!(nodes(&events, ship).first(), takes.then_some(&(EntityId::NONE, Some(0))), "{list:?}: the drawing is told the node");
        assert_eq!(events.iter().any(|e| matches!(e, SimEvent::Hit { target, .. } if *target == ship)), !takes, "{list:?}");
        assert!(w.paid(), "{list:?}: it drains energy all the same");
    }
}

fn area(range: i32) -> WeaponDef {
    let mut w = gun(range);
    w.launcher = sta_content::ClassLabel::new("areacannon");
    w.area_launcher = true;
    w.a1_area_cannon = Some(A1AreaCannon { max_targets: 8, relation: A1AreaRelation::NonAllies });
    w
}

/// An area cannon goes off, is heard and reloads whatever its nodes reach; each target is asked of them by itself.
#[test]
fn an_area_cannon_goes_off_and_skips_the_targets_no_node_reaches() {
    for (list, reached) in [(vec![BOW], 1), (Vec::new(), 0)] {
        let mut w = world(vec![(area(310), list)], v(0, 0, 300));
        // Within the ship's reach, out of the bow node's.
        w.sim.spawn_def(w.db.key("hulk").unwrap(), PlayerId(1), v(0, 0, -300), AHEAD).unwrap();
        let ship = w.ship;
        let mut order = Some(Order::Attack { units: vec![ship], target: w.foe });
        let events = (0..200).map(|_| w.step(order.take())).find(|events| events.iter().any(|e| matches!(e,
            SimEvent::Fired { shooter, .. } | SimEvent::WeaponFireSound { shooter, .. } if *shooter == ship))).expect("it goes off");
        assert_eq!(nodes(&events, ship), vec![(w.foe, Some(0)); reached]);
        assert_eq!(fired(&events, ship), reached);
        let now = w.sim.clock;
        assert!(w.sim.weapons.mount_ready(ship, 0).is_some_and(|ready| ready > now), "it reloads");
    }
}

/// An area special pays and is heard; only the targets its nodes reach are hit.
#[test]
fn an_area_special_pays_and_asks_its_nodes_for_each_target() {
    for (list, reached) in [(vec![BOW], 1), (Vec::new(), 0)] {
        let mut w = world(vec![(a1("areacannon", A1SpecialKind::EngineOverload, 310), list)], v(0, 0, 300));
        w.sim.spawn_def(w.db.key("hulk").unwrap(), PlayerId(1), v(0, 0, -300), AHEAD).unwrap();
        let ship = w.ship;
        let events = w.cast(Target::None);
        assert_eq!(fired(&events, ship), 1);
        assert!(w.paid());
        assert_eq!(events.iter().filter(|e| matches!(e, SimEvent::Hit { by, .. } if *by == ship)).count(), reached);
    }
}

/// An ordered special at a unit or at a point needs a node within its range; else it is not used and nothing is paid.
#[test]
fn a_targeted_special_needs_a_node_in_reach() {
    let foe = v(0, 0, 300);
    for (list, used) in [(vec![BOW], true), (vec![STERN], false), (Vec::new(), false)] {
        let mut w = world(vec![(a1("launcher", A1SpecialKind::Gemini, 310), list.clone())], foe);
        let (ship, target, friend) = (w.ship, w.foe, w.friend(v(0, 30, 300)));
        let events = w.cast(Target::Entity(friend));
        assert_eq!((fired(&events, ship) > 0, w.paid()), (used, used), "{list:?}: at a unit");
        assert_eq!(nodes(&events, ship), if used { vec![(friend, Some(0))] } else { Vec::new() });

        let mut w = world(vec![(a1("launcher", A1SpecialKind::Stasis, 310), list.clone())], foe);
        let events = w.cast(Target::Point(foe));
        assert_eq!((fired(&events, ship) > 0, w.paid()), (used, used), "{list:?}: at a point");

        let mut w = world(vec![(a2("cannon", A2Effect::Polaron, A2Target::Entity, 310), list.clone())], foe);
        let events = w.cast(Target::Entity(target));
        assert_eq!((fired(&events, ship) > 0, w.paid()), (used, used), "{list:?}: the other path");
    }
}

/// What a player may click is what the simulation takes.
#[test]
fn the_cursor_asks_the_nodes_too() {
    for (list, used) in [(vec![BOW], true), (vec![STERN], false)] {
        let mut w = world(vec![(a1("launcher", A1SpecialKind::Gemini, 310), list.clone())], v(0, 0, 5000));
        let friend = w.friend(v(0, 0, 300));
        assert_eq!(crate::specials::a1_special_target_ok(&w.sim.view(), &w.db, w.ship, 0, Target::Entity(friend)), used);
        let w = world(vec![(a2("cannon", A2Effect::Polaron, A2Target::Entity, 310), list)], v(0, 0, 300));
        assert_eq!(crate::specials::a2_special_target_ok(&w.sim.view(), &w.db, w.ship, 0, Target::Entity(w.foe)), used);
    }
}

/// A special without a target leaves from the node nearest a point just behind the ship; without one it is not used.
#[test]
fn a_mine_leaves_from_the_stern_node() {
    for (list, from) in [(vec![BOW, STERN], Some(STERN)), (vec![v(0, 0, 900)], None), (Vec::new(), None)] {
        let mut w = world(vec![(a1("minelayer", A1SpecialKind::Mines, 400), list)], v(0, 0, 5000));
        let ship = w.ship;
        let events = w.cast(Target::None);
        let laid = w.sim.view().a1_specials.effects.first().map(|mine| mine.at);
        assert_eq!(laid, from);
        assert_eq!((fired(&events, ship) > 0, w.paid()), (from.is_some(), from.is_some()));
    }
}

/// Specials whose launcher uses no node go on working without one.
#[test]
fn a_special_that_launches_nothing_needs_no_node() {
    let mut w = world(vec![(a1("reflectweapon", A1SpecialKind::Reflector, 0), Vec::new())], v(0, 0, 5000));
    w.cast(Target::None);
    assert!(crate::specials::a1_special_active(&w.sim.view(), w.ship, 0), "the reflector is on");

    for (class, effect) in [("regeneration", A2Effect::Regeneration(n(5))), ("selfdestruct", A2Effect::SelfDestruct(Default::default()))] {
        let mut w = world(vec![(a2(class, effect, A2Target::Immediate, 0), Vec::new())], v(0, 0, 5000));
        let ship = w.ship;
        assert_eq!(fired(&w.cast(Target::None), ship), 1, "{class}");
    }
}

/// A toggle weapon goes on and is paid without a node; only its object is missing.
#[test]
fn a_toggle_weapon_without_a_node_is_paid_and_makes_nothing() {
    for (list, made) in [(vec![BOW], true), (Vec::new(), false)] {
        let mut w = world(vec![(a1("toggleweapon", A1SpecialKind::Mines, 400), list)], v(0, 0, 5000));
        let ship = w.ship;
        assert_eq!(fired(&w.cast(Target::None), ship), 1);
        assert!(w.paid());
        assert_eq!(w.sim.view().a1_specials.effects.len(), usize::from(made));
    }
}

/// A mission script's special: the ship closes in until a node reaches, and an order no node can ever carry out ends.
#[test]
fn a_scripted_special_closes_in_for_its_node_and_never_hangs() {
    for (list, used) in [(vec![STERN], true), (Vec::new(), false)] {
        let mut w = world_with(vec![(a1("launcher", A1SpecialKind::Stasis, 310), list)], v(0, 0, 5000),
            |ship| ship.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3));
        let ship = w.ship;
        let order = Order::A1SpecialAttack { caster: ship, slot: 0, target: Target::Point(v(0, 0, 300)) };
        let mut events = w.sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Order(order) }]).events;
        assert_eq!(fired(&events, ship), 0, "its centre reaches, its node does not yet");
        for _ in 0..150 {
            events.extend(w.step(None));
        }
        assert_eq!(fired(&events, ship) > 0, used);
        assert!(!w.sim.scripted.a1_special_pending(ship), "the order is over");
        if !used {
            assert_eq!(w.sim.unit(ship).unwrap().pos, Vec3::ZERO, "it does not chase what it can never hit");
        }
    }
}

/// Two long ships bow to bow, farther apart than the range from their centres: the one on yellow alert answers the one
/// that hits it, for its bow node reaches as well. A neighbour that does not shoot at it is left alone at that distance.
#[test]
fn a_ship_hit_from_beyond_its_centre_s_range_answers_with_the_node_that_reaches() {
    use crate::command::{AlertState, Edit};
    for hostile in [true, false] {
        let mut w = world(vec![(gun(250), vec![BOW, STERN])], v(0, 0, 5000));
        let key = w.db.key("ship").unwrap();
        let other = w.sim.spawn_def(key, PlayerId(1), v(0, 0, 300), (Fixed::ZERO, -Fixed::ONE)).unwrap();
        let ship = w.ship;
        let alert = |seq, id, state| Command { player: PlayerId::BENCH, seq, kind: CommandKind::Edit(Edit::Alert(id, state)) };
        let mut events = w.sim.step(&[alert(0, other, AlertState::Yellow), alert(1, ship, AlertState::Yellow)]).events;
        if hostile {
            events.extend(w.step(Some(Order::Attack { units: vec![ship], target: other })));
        }
        for _ in 0..300 {
            events.extend(w.step(None));
        }
        assert_eq!((fired(&events, ship) > 0, fired(&events, other) > 0), (hostile, hostile), "hostile: {hostile}");
        if hostile {
            let reached = events.iter().filter(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == other)).count();
            assert!(reached > 1, "it goes on answering");
        }
    }
}

/// A large station, an attacker under Armada I flight and its one gun's node: the attacker that would rest just short
/// closes in until the node reaches. One whose node never will stops at the usual goal, outside the station, and stays
/// there facing it.
#[test]
fn an_attacker_closes_in_until_a_node_reaches_and_no_farther() {
    // It would rest some 360 from the station's centre: the range less 50, half the station's radius and its own.
    let (range, station) = (300, 200);
    for (node, hits) in [(v(0, 0, 20), true), (v(0, 0, -400), false)] {
        let mut w = world_of(vec![(gun(range), vec![node])], v(0, 0, 900),
            |ship| ship.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3),
            |foe| { foe.radius = n(station); foe.class = sta_content::ClassLabel::new("starbase"); },
            Some(crate::kinematics::a1_tests::play()));
        let (ship, foe) = (w.ship, w.foe);
        assert!(crate::kinematics::a1::params(&w.db, w.db.key("ship").unwrap()).is_some());
        let mut events = w.attack(1500);
        assert_eq!(fired(&events, ship) > 0, hits, "{node:?}");
        let gap = |w: &World| w.sim.unit(foe).unwrap().pos.z - w.sim.unit(ship).unwrap().pos.z;
        // The goal keeps both radii and 50 away from the centre.
        assert!(gap(&w) >= n(station + 12 + 40), "{node:?}: {:?}", gap(&w));
        let (rest, heading) = { let u = w.sim.unit(ship).unwrap(); (u.pos, u.heading) };
        events.clear();
        for _ in 0..300 {
            events.extend(w.step(None));
        }
        let u = w.sim.unit(ship).unwrap();
        assert_eq!((u.pos, u.heading), (rest, heading), "{node:?}: it rests");
        assert!(heading.1 > Fixed::from_f64(0.99), "{node:?}: facing the station: {heading:?}");
        assert_eq!(fired(&events, ship) > 0, hits, "{node:?}: and goes on as it was");
        assert_eq!(w.sim.weapons.attack_of(ship), Some(foe));
    }
}

/// An artillery round tells the drawing which node it left from.
#[test]
fn an_artillery_round_names_its_node() {
    let mut shell = WeaponDef::new("fx_gun", "artillery", WeaponKind::Projectile);
    shell.base.targets.location = Some(true);
    (shell.range, shell.shot_speed, shell.refire) = (n(500), n(300), 90);
    shell.initial_shot_delay_modifier = Some(Fixed::ZERO);
    shell.ground_ordnance = Some(sta_content::def::GroundOrdnance { explosion: "blast".into(), radius: n(10), life: 180, blast: None });
    let mut w = world(vec![(shell, vec![BOW, STERN])], v(0, 0, -300));
    let ship = w.ship;
    assert_eq!(nodes(&w.attack(200), ship).first(), Some(&(EntityId::NONE, Some(1))));
}

/// On an Armada I install: each ordinary weapon a craft carries launches from the nearest of its own nodes, ahead and
/// astern, and the files hold craft whose nodes differ between the two.
#[test]
fn installed_armada_one_craft_fire_from_their_nearest_node() {
    let Ok(root) = std::env::var("STA64_TEST_A1_INSTALL") else { return };
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), Profile::Sta1Classic);
    let db = Arc::new(db);
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, map: Arc::new(MapDef::empty()), content: Arc::clone(&db), players: vec![seat(0)], options: GameOptions::default(),
    });
    let mut differ = 0;
    for def in db.units().filter(|def| def.movement.max_speed > Fixed::ZERO && def.hit_hardpoints.resolved) {
        let id = sim.spawn_def(def.key, PlayerId(0), Vec3::ZERO, AHEAD).unwrap();
        let unit = sim.unit(id).unwrap();
        for (mount, listed) in &def.hit_hardpoints.origins {
            let chosen = |at| choose_for_point(&db, def, *mount, unit, at, n(5000)).and_then(Muzzle::index).unwrap();
            let (ahead, astern) = (chosen(v(0, 0, 1000)), chosen(v(0, 0, -1000)));
            let z = |index: u16| listed[usize::from(index)].z;
            assert!(z(ahead) >= z(astern), "{} mount {mount}", def.odf);
            differ += usize::from(ahead != astern);
        }
    }
    assert!(differ > 0, "no weapon changes its node");
}
