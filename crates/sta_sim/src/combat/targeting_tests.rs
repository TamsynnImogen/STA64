//! SIM-36: targets of opportunity under an attack order, and construction
//! ships holding fire, per profile switch.

use std::sync::Arc;

use sta_content::{ContentDb, MoveStats, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order};
use crate::event::{SimEvent, Target};
use crate::movement::approach_tests;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

/// Who the shooter (id 1) fired at over `ticks`.
fn targets_of_shooter(sim: &mut Sim, first: Vec<Command>, ticks: u32) -> Vec<EntityId> {
    let mut out = Vec::new();
    for i in 0..ticks {
        let cmds = if i == 0 { first.clone() } else { Vec::new() };
        for e in WorldSource::step(sim, &cmds).events {
            if let SimEvent::Fired { shooter: EntityId(1), target: Target::Entity(t), .. } = e
                && !out.contains(&t)
            {
                out.push(t);
            }
        }
    }
    out
}

/// A destroyer ordered onto a target 1000 ahead past a bystander 250 off
/// its path (the measured scene `t1`, lane a).
fn en_route(profile: Profile) -> Vec<EntityId> {
    let mut sim = approach_tests::sim(approach_tests::db(profile, Some(1100)));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let (ship, target) = (db.key("st_destroy").unwrap(), db.key("st_target").unwrap());
    let s = sim.spawn_def(ship, PlayerId(1), v(0, 0), AHEAD).unwrap();
    let t = sim.spawn_def(target, PlayerId(2), v(0, 1000), AHEAD).unwrap();
    sim.spawn_def(target, PlayerId(2), v(250, 500), AHEAD).unwrap();
    let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![s], target: t }) };
    targets_of_shooter(&mut sim, vec![order], 30 * 20)
}

#[test]
fn stock_attacker_fires_only_at_its_target_roots_also_at_a_bystander() {
    assert_eq!(en_route(Profile::Sta2Classic), [EntityId(2)]);
    let roots = en_route(Profile::Fo4);
    assert_eq!(roots[0], EntityId(3), "the bystander comes into range first");
    assert!(roots.contains(&EntityId(2)));
}

#[test]
fn a_moving_craft_fires_at_enemies_in_range_without_leaving_its_course() {
    // Measured on both games at every movement autonomy (scene `t1`, m0-m2).
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let mut sim = approach_tests::sim(approach_tests::db(profile, Some(1100)));
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let s = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(250, 1000), AHEAD).unwrap();
        let mv = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Move { units: vec![s], to: v(0, 2000), queue: false, mode: None }) };
        assert_eq!(targets_of_shooter(&mut sim, vec![mv], 30 * 25), [EntityId(2)]);
        let at = sim.unit(s).unwrap().pos;
        assert!((at.z - Fixed::from_int(2000)).abs() < Fixed::ONE && at.x == Fixed::ZERO, "{:?}", at);
    }
}

/// The fake content plus an armed construction rig, `builder_hold_fire` as asked.
fn builder_game(hold: bool) -> Sim {
    let fake = sta_content::fake::db();
    let mut features = fake.features().clone();
    features.builder_hold_fire = hold;
    let mut rig = UnitDef::new("fx_rig", "constructionrig");
    rig.race = "fx".into();
    rig.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
    rig.hull = Fixed::from_int(100);
    // Its own sight of the enemy: the site it builds has none.
    rig.sensor = Fixed::from_int(1200);
    rig.hardpoints = fake.unit(fake.key("fx_frigate").unwrap()).unwrap().hardpoints.clone();
    rig.hardpoints.iter_mut().for_each(|h| h.arc = None);
    let mut b = ContentDb::builder().profile(fake.profile()).features(features).unit(rig);
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human };
    Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::new(b.build().unwrap()),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    })
}

/// Shots of the rig at an enemy in range while it flies to its site and builds.
fn rig_shots_while_building(hold: bool) -> usize {
    let mut sim = builder_game(hold);
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let rig = sim.spawn_def(db.key("fx_rig").unwrap(), PlayerId(0), v(0, 0), AHEAD).unwrap();
    let enemy = sim.spawn_def(db.key("fx_miner").unwrap(), PlayerId(1), v(300, 0), AHEAD).unwrap();
    assert_eq!(rig, EntityId(1));
    let cargo = Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), 0, Fixed::from_int(5000))) };
    WorldSource::step(&mut sim, &[cargo]);
    let what = db.key("fx_station").unwrap();
    let build = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Build { builder: rig, what, at: Some(v(0, 500)) }) };
    let mut shots = 0;
    for i in 0..30 * 20 {
        let cmds = if i == 0 { vec![build.clone()] } else { Vec::new() };
        let out = WorldSource::step(&mut sim, &cmds);
        assert!(sim.production.is_deploying(rig) || sim.production.is_welding(rig), "the rig is at work for the whole run");
        shots += out.events.iter().filter(|e| matches!(e, SimEvent::Fired { shooter, target: Target::Entity(t), .. } if *shooter == rig && *t == enemy)).count();
    }
    shots
}

#[test]
fn stock_construction_ships_hold_fire_while_going_to_build_and_building_roots_fire() {
    assert_eq!(rig_shots_while_building(true), 0);
    assert!(rig_shots_while_building(false) > 0);
}

#[test]
fn the_profiles_switch_the_attack_rules_as_measured() {
    let stock = Profile::Sta2Classic.features();
    assert!(!stock.attack_buffer_roots && stock.attack_combat_speed && stock.assist_on_ally_fire && stock.builder_hold_fire);
    assert!(!stock.attack_opportunity_fire);
    let roots = Profile::Fo4.features();
    assert!(roots.attack_opportunity_fire);
    assert!(roots.attack_buffer_roots && roots.target_score && roots.assist_high_autonomy_only);
    assert!(!(roots.assist_on_ally_fire || roots.attack_combat_speed || roots.builder_hold_fire));
}

fn order_autonomy(sim: &mut Sim, id: EntityId, level: crate::command::AutonomyLevel) {
    let c = Command {
        player: PlayerId::BENCH,
        seq: 9,
        kind: CommandKind::Order(Order::Autonomy { units: vec![id], kind: crate::command::AutonomyKind::Movement, level }),
    };
    WorldSource::step(sim, &[c]);
}

/// The measured assist scene (`s1`): helper `d` before an unarmed ally that
/// an armed enemy attacks from 300 beyond it. Whether the helper attacks the
/// enemy, and its top speed, within 20 s.
fn assist(profile: Profile, d: i32, level: Option<crate::command::AutonomyLevel>) -> (bool, Fixed) {
    let mut sim = approach_tests::sim(approach_tests::db(profile, Some(1100)));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let (ship, plain) = (db.key("st_destroy").unwrap(), db.key("st_target").unwrap());
    let h = sim.spawn_def(ship, PlayerId(1), v(0, 0), AHEAD).unwrap();
    sim.spawn_def(plain, PlayerId(1), v(0, d), AHEAD).unwrap();
    let e = sim.spawn_def(ship, PlayerId(2), v(0, d + 300), (Fixed::ZERO, -Fixed::ONE)).unwrap();
    let ee = sim.units.get_mut(e).unwrap();
    ee.flags = ee.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    if let Some(l) = level {
        order_autonomy(&mut sim, h, l);
    }
    let mut top = Fixed::ZERO;
    let mut engaged = false;
    for _ in 0..30 * 20 {
        WorldSource::step(&mut sim, &[]);
        top = top.max(sim.unit(h).unwrap().speed);
        engaged |= sim.weapons.attack_of(h) == Some(e);
    }
    (engaged, top)
}

#[test]
fn stock_idle_ships_assist_an_attacked_ally_in_sensor_range_at_any_autonomy_at_combat_speed() {
    use crate::command::AutonomyLevel::*;
    for level in [Some(Low), None, Some(High)] {
        let (engaged, top) = assist(Profile::Sta2Classic, 600, level);
        assert!(engaged, "{level:?}");
        assert!(top > Fixed::from_int(60) && top <= Fixed::from_int(71), "{level:?} {top:?}");
    }
    // Out of sensor range (1200): no assist.
    assert_eq!(assist(Profile::Sta2Classic, 1500, None), (false, Fixed::ZERO));
}

#[test]
fn roots_idle_ships_assist_only_at_high_autonomy_at_impulse() {
    use crate::command::AutonomyLevel::*;
    assert!(!assist(Profile::Fo4, 600, Some(Low)).0);
    assert!(!assist(Profile::Fo4, 600, None).0);
    let (engaged, top) = assist(Profile::Fo4, 600, Some(High));
    assert!(engaged);
    assert!(top > Fixed::from_int(130), "{top:?}");
}

/// A hit of a weapon with `registerTargetHit = 0` leaves no last attacker; the shot itself is still one.
#[test]
fn a_hit_the_target_does_not_register_leaves_no_attacker() {
    for registers in [true, false] {
        let mut weapon = sta_content::WeaponDef::new("fx_quiet", "phaser", sta_content::WeaponKind::Beam);
        weapon.fleet_policy.suppress_retaliation = !registers;
        let db = ContentDb::builder().profile(Profile::Fo4).weapon(weapon).build().unwrap();
        let weapon = db.key("fx_quiet").unwrap();
        let (target, by) = (EntityId(1), EntityId(2));
        let events = [
            SimEvent::Fired { shooter: by, weapon, hardpoint: 0, target: Target::Entity(target) },
            SimEvent::Hit { target, by, weapon, facing: 0, shield: Fixed::ONE, hull: Fixed::ZERO, at: v(0, 0) },
        ];
        let mut engagement = super::targeting::Engagement::default();
        engagement.record(Some(&db), 5, &events);
        assert_eq!(engagement.hit_of(target), registers.then_some((5, by)));
        assert!(!engagement.is_empty());
    }
}

#[test]
fn the_best_target_has_the_highest_attack_power_per_shield_point_then_is_nearer() {
    let mut sim = approach_tests::sim(approach_tests::db(Profile::Sta2Classic, Some(1100)));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let (ship, plain) = (db.key("st_destroy").unwrap(), db.key("st_target").unwrap());
    let s = sim.spawn_def(ship, PlayerId(1), v(0, 0), AHEAD).unwrap();
    let strong = sim.spawn_def(plain, PlayerId(2), v(-100, 250), AHEAD).unwrap();
    let weak = sim.spawn_def(plain, PlayerId(2), v(100, 350), AHEAD).unwrap();
    sim.units.get_mut(strong).unwrap().shields.now[0] = Fixed::from_int(400);
    sim.units.get_mut(weak).unwrap().shields.now[0] = Fixed::from_int(100);
    let first = targets_of_shooter(&mut sim, Vec::new(), 30 * 3);
    assert_eq!(first[0], weak, "lower shields score higher, though farther");
    assert_eq!(first.len(), 1, "one target for all weapons");
    let _ = s;

    // Equal scores: the nearer.
    let mut sim = approach_tests::sim(approach_tests::db(Profile::Sta2Classic, Some(1100)));
    sim.spawn_def(ship, PlayerId(1), v(0, 0), AHEAD).unwrap();
    let far = sim.spawn_def(plain, PlayerId(2), v(-100, 350), AHEAD).unwrap();
    let near = sim.spawn_def(plain, PlayerId(2), v(100, 250), AHEAD).unwrap();
    let _ = far;
    assert_eq!(targets_of_shooter(&mut sim, Vec::new(), 30 * 3)[0], near);
}

#[test]
fn engagement_memory_is_digested_snapshotted_and_forgotten_after_a_second() {
    let mut sim = approach_tests::sim(approach_tests::db(Profile::Sta2Classic, Some(1100)));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let ship = db.key("st_destroy").unwrap();
    let a = sim.spawn_def(ship, PlayerId(1), v(0, 0), AHEAD).unwrap();
    let b = sim.spawn_def(ship, PlayerId(2), v(0, 300), (Fixed::ZERO, -Fixed::ONE)).unwrap();
    for id in [a, b] {
        let u = sim.units.get_mut(id).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    }
    // Past the start-of-mission fire hold, to the first exchange.
    for _ in 0..30 * 5 {
        WorldSource::step(&mut sim, &[]);
        if !sim.engagement.is_empty() {
            break;
        }
    }
    assert!(!sim.engagement.is_empty());
    let mut copy = sim.clone();
    copy.engagement = Default::default();
    assert_ne!(copy.digest(), sim.digest());
    assert_eq!(copy.section_digests().differing(&sim.section_digests()), ["combat"]);
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.digest(), sim.digest());
    // Weapons off: after a second nothing is remembered.
    for id in [a, b] {
        let u = sim.units.get_mut(id).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::WEAPONS_OFF, true);
    }
    // A beam fired before the weapons went off still lands when its life ends
    // (`beam_damage_at_end`) and is remembered from then: let those end first.
    for _ in 0..30 * 5 {
        if sim.weapons.beams_in_flight() == 0 {
            break;
        }
        WorldSource::step(&mut sim, &[]);
    }
    assert_eq!(sim.weapons.beams_in_flight(), 0);
    for _ in 0..31 {
        WorldSource::step(&mut sim, &[]);
    }
    assert!(sim.engagement.is_empty());
}

/// A craft variant `name` of the approach scene's armed ship, built by `edit`
/// on its weapon list and class keys (authored data).
fn variant_db(profile: Profile, extra: Vec<sta_content::WeaponDef>, edit: impl Fn(&mut UnitDef)) -> ContentDb {
    let base = approach_tests::db(profile, Some(1100));
    let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for w in base.weapons().chain(extra.iter()) {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }
    let mut v = base.unit(base.key("st_destroy").unwrap()).unwrap().clone();
    v.odf = "st_variant".into();
    edit(&mut v);
    b.unit(v).build().expect("consistent").with_rules(base.rules().clone())
}

/// An idle `st_variant` (player 1) at the origin with an armed, immobile enemy
/// 300 away that shoots at it. Whether the variant ever got an attack order,
/// and how far it moved, within 20 s.
fn answers_fire(db: ContentDb) -> (bool, Fixed) {
    let mut sim = approach_tests::sim(db);
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let c = sim.spawn_def(db.key("st_variant").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let e = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(2), v(0, 300), (Fixed::ZERO, -Fixed::ONE)).unwrap();
    let ee = sim.units.get_mut(e).unwrap();
    ee.flags = ee.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    let mut engaged = false;
    for _ in 0..30 * 20 {
        WorldSource::step(&mut sim, &[]);
        engaged |= sim.weapons.attack_of(c).is_some();
    }
    (engaged, (sim.unit(c).unwrap().pos.z).abs())
}

#[test]
fn an_idle_craft_answers_fire_by_closing_in_only_when_it_may_attack() {
    let p = Profile::Sta2Classic;
    // Control: an armed craft engages as before.
    assert!(answers_fire(variant_db(p, vec![], |_| {})).0);
    // The class key `canAttack = 0`: stays, though it carries a regular weapon.
    let no_attack = |u: &mut UnitDef| u.stats.can_attack = Some(false);
    let (engaged, moved) = answers_fire(variant_db(p, vec![], no_attack));
    assert!(!engaged && moved < Fixed::ONE, "{engaged} {moved:?}");
    // A weapon whose `special` key marks it special does not make a pursuer.
    let mut special = sta_content::WeaponDef::new("st_special", "phaser", sta_content::WeaponKind::Beam);
    special.range = Fixed::from_int(400);
    special.damage = Fixed::ONE;
    special.refire = 60;
    special.duration = 5;
    special.base.special = Some(true);
    let only_special = |u: &mut UnitDef| u.hardpoints[0].weapon = sta_content::DefRef::new("st_special");
    let (engaged, moved) = answers_fire(variant_db(p, vec![special], only_special));
    assert!(!engaged && moved < Fixed::ONE, "{engaged} {moved:?}");
    // A tractor beam (tool class, no `special` key in this data): the interim stand-in.
    let mut tool = sta_content::WeaponDef::new("st_tool", "tractor_bm", sta_content::WeaponKind::Beam);
    tool.range = Fixed::from_int(200);
    tool.refire = 60;
    tool.duration = 5;
    let only_tool = |u: &mut UnitDef| u.hardpoints[0].weapon = sta_content::DefRef::new("st_tool");
    let (engaged, moved) = answers_fire(variant_db(p, vec![tool], only_tool));
    assert!(!engaged && moved < Fixed::ONE, "{engaged} {moved:?}");
}

#[test]
fn a_craft_that_may_not_attack_keeps_its_move_order_and_an_explicit_attack_order() {
    let p = Profile::Sta2Classic;
    let mut sim = approach_tests::sim(variant_db(p, vec![], |u| u.stats.can_attack = Some(false)));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let c = sim.spawn_def(db.key("st_variant").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let e = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(2), v(300, 0), AHEAD).unwrap();
    let mv = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Move { units: vec![c], to: v(0, 1500), queue: false, mode: None }) };
    WorldSource::step(&mut sim, &[mv]);
    for _ in 0..30 * 40 {
        WorldSource::step(&mut sim, &[]);
    }
    assert!((sim.unit(c).unwrap().pos.z - Fixed::from_int(1500)).abs() < Fixed::from_int(5));
    // A script's attack order is taken (a player's too outside Native: see below).
    let at = Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Order(Order::Attack { units: vec![c], target: e }) };
    WorldSource::step(&mut sim, &[at]);
    assert_eq!(sim.weapons.attack_of(c), Some(e));
}

fn tool_def() -> sta_content::WeaponDef {
    let mut tool = sta_content::WeaponDef::new("st_tool", "tractor_bm", sta_content::WeaponKind::Beam);
    tool.range = Fixed::from_int(400);
    tool.damage = Fixed::ONE;
    tool.refire = 30;
    tool.duration = 5;
    tool
}

#[test]
fn a_craft_with_only_tools_never_fires_idle_or_moving() {
    let only_tool = |u: &mut UnitDef| u.hardpoints[0].weapon = sta_content::DefRef::new("st_tool");
    let mut sim = approach_tests::sim(variant_db(Profile::Sta2Classic, vec![tool_def()], only_tool));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let c = sim.spawn_def(db.key("st_variant").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let e = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(0, 200), AHEAD).unwrap();
    let mv = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Move { units: vec![c], to: v(0, 900), queue: false, mode: None }) };
    let mut shots = 0;
    for i in 0..30 * 30 {
        let cmds = if i == 0 { vec![mv.clone()] } else { Vec::new() };
        shots += WorldSource::step(&mut sim, &cmds).events.iter().filter(|ev| matches!(ev, SimEvent::Fired { shooter, .. } if *shooter == c)).count();
    }
    assert_eq!(shots, 0);
    assert!(sim.unit(e).unwrap().hull[0] == sim.unit(e).unwrap().hull[1]);
}

#[test]
fn an_unfinished_craft_that_may_not_attack_takes_no_order_and_does_not_engage_when_finished() {
    // Both rules at once: unfinished (no fire, no order) and a non-attacker (no assist, no pursuit).
    let mut sim = approach_tests::sim(variant_db(Profile::Sta2Classic, vec![], |u| u.stats.can_attack = Some(false)));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let c = sim.spawn_def(db.key("st_variant").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let e = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(2), v(0, 300), (Fixed::ZERO, -Fixed::ONE)).unwrap();
    sim.units.get_mut(c).unwrap().progress = Some(Fixed::from_int(1) / Fixed::from_int(2));
    let at = Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![c], target: e }) };
    WorldSource::step(&mut sim, &[at]);
    assert_eq!(sim.weapons.attack_of(c), None, "unfinished: no order, even a script's");
    sim.units.get_mut(c).unwrap().progress = None;
    for _ in 0..30 * 10 {
        WorldSource::step(&mut sim, &[]);
        assert_eq!(sim.weapons.attack_of(c), None, "finished, canAttack 0: no assist or answer");
    }
    assert!(sim.unit(c).unwrap().pos.z.abs() < Fixed::ONE);
}

/// #1766: `canAttack = 0` does not refuse a player's attack order in a game profile (measured on
/// stock Armada II: the craft accepts it, closes in and fires; no original game reads the key for
/// an order, static); Native keeps its own refusal. A script's order is taken in both.
#[test]
fn a_player_attack_order_is_taken_for_a_class_that_may_not_attack_except_in_native() {
    for (p, taken) in [(Profile::Sta2Classic, true), (Profile::Fo4, true), (Profile::Sta1Classic, true), (Profile::Native, false)] {
        let mut sim = approach_tests::sim(variant_db(p, vec![], |u| u.stats.can_attack = Some(false)));
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let c = sim.spawn_def(db.key("st_variant").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let e = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(2), v(0, 300), AHEAD).unwrap();
        let at = |player, seq| Command { player, seq, kind: CommandKind::Order(Order::Attack { units: vec![c], target: e }) };
        assert_eq!(crate::combat::weapons::can_attack(&db, db.unit(db.key("st_variant").unwrap()).unwrap()), taken, "{p:?}: the button");
        WorldSource::step(&mut sim, &[at(PlayerId(1), 0)]);
        assert_eq!(sim.weapons.attack_of(c), taken.then_some(e), "{p:?}");
        WorldSource::step(&mut sim, &[at(PlayerId::BENCH, 1)]);
        assert_eq!(sim.weapons.attack_of(c), Some(e), "{p:?}");
    }
}

fn colonising_def() -> sta_content::WeaponDef {
    let mut pod = sta_content::WeaponDef::new("st_pod", "colonizerpod", sta_content::WeaponKind::Projectile);
    pod.range = Fixed::from_int(400);
    pod.damage = Fixed::ONE;
    pod.refire = 30;
    pod.shot_speed = Fixed::from_int(100);
    pod.colonize = Some(sta_content::ColonizePodDef { party_size: Fixed::from_int(100), orbit_range: Fixed::from_int(150) });
    pod
}

#[test]
fn a_craft_with_only_a_colonising_weapon_does_not_fight() {
    let only_pod = |u: &mut UnitDef| u.hardpoints[0].weapon = sta_content::DefRef::new("st_pod");
    let p = Profile::Sta2Classic;
    // Hit while idle: stays, takes no assist.
    let (engaged, moved) = answers_fire(variant_db(p, vec![colonising_def()], only_pod));
    assert!(!engaged && moved < Fixed::ONE, "{engaged} {moved:?}");
    // Never fires, and a player's attack order is refused.
    let mut sim = approach_tests::sim(variant_db(p, vec![colonising_def()], only_pod));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let c = sim.spawn_def(db.key("st_variant").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let e = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(0, 200), AHEAD).unwrap();
    let at = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![c], target: e }) };
    let mut shots = 0;
    for i in 0..30 * 20 {
        let cmds = if i == 0 { vec![at.clone()] } else { Vec::new() };
        shots += WorldSource::step(&mut sim, &cmds).events.iter().filter(|ev| matches!(ev, SimEvent::Fired { shooter, .. } if *shooter == c)).count();
    }
    assert_eq!(shots, 0);
    assert_eq!(sim.weapons.attack_of(c), None);
}

/// The approach scene plus unarmed targets `name` with the `attackPower` given (authored data).
fn powered_db(profile: Profile, targets: &[(&str, Option<f64>)]) -> ContentDb {
    powered_db_with(profile, targets, |_, _| {})
}

/// [`powered_db`], each target def passed through `edit` with its name.
fn powered_db_with(profile: Profile, targets: &[(&str, Option<f64>)], edit: impl Fn(&str, &mut UnitDef)) -> ContentDb {
    let base = approach_tests::db(profile, Some(1100));
    let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }
    for (name, power) in targets {
        let mut t = base.unit(base.key("st_target").unwrap()).unwrap().clone();
        t.odf = (*name).into();
        t.attack_power = power.map(Fixed::from_f64);
        // Shields that hold what a test sets, without recharging.
        t.shields = sta_content::ShieldDef { max: Fixed::from_int(10_000), recharge: Fixed::ZERO };
        edit(name, &mut t);
        b = b.unit(t);
    }
    b.build().expect("consistent").with_rules(base.rules().clone())
}

/// An idle shooter (id 1) at the origin and the targets given as (name, x, z, hull now,
/// shields now); whom it fired at within three seconds.
fn idle_picks(profile: Profile, defs: &[(&str, Option<f64>)], placed: &[(&str, i32, i32, i32, i32)]) -> Vec<EntityId> {
    let mut sim = approach_tests::sim(powered_db(profile, defs));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    for &(name, x, z, hull, shields) in placed {
        let id = sim.spawn_def(db.key(name).unwrap(), PlayerId(2), v(x, z), AHEAD).unwrap();
        let t = sim.units.get_mut(id).unwrap();
        t.hull[0] = Fixed::from_int(hull);
        t.shields.now[0] = Fixed::from_int(shields);
        t.flags = t.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    }
    targets_of_shooter(&mut sim, Vec::new(), 30 * 3)
}

const FLEET_OPS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// The Fleet Operations hooks score `attackPower / (current hull + current shields)`: of two
/// targets with the same shields the one with less hull is picked, though farther. Stock Armada
/// II divides by shields alone, so the two tie and the nearer is picked (read from the executable
/// and the three hooks, static). Invented values.
#[test]
fn fleet_ops_scores_by_hull_plus_shields_stock_by_shields_alone() {
    let defs = [("st_power", Some(1.0))];
    // id 2: much hull, near; id 3: little hull, farther.
    let scene = [("st_power", -100, 250, 5000, 100), ("st_power", 100, 350, 50, 100)];
    assert_eq!(idle_picks(Profile::Sta2Classic, &defs, &scene)[0], EntityId(2), "stock: a tie on shields, the nearer");
    for profile in FLEET_OPS {
        assert_eq!(idle_picks(profile, &defs, &scene)[0], EntityId(3), "{profile:?}: less hull scores higher");
    }
    // Below one point of shields stock scores `attackPower` alone; the hooks still divide.
    let bare = [("st_power", -100, 250, 5000, 0), ("st_power", 100, 350, 50, 0)];
    assert_eq!(idle_picks(Profile::Sta2Classic, &defs, &bare)[0], EntityId(2));
    for profile in FLEET_OPS {
        assert_eq!(idle_picks(profile, &defs, &bare)[0], EntityId(3), "{profile:?}");
    }
}

/// The best slot starts at -1 and must be beaten strictly, so a target scoring -1 or less is never
/// picked: an idle ship holds fire at it in every Armada II profile (read from the executable,
/// static). Invented values.
#[test]
fn a_target_scoring_minus_one_or_less_is_never_picked() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        // Stock: -2 / 1 shield; the hooks: -2 / (1 hull + 1 shield) = -1, not above the floor.
        let shunned = [("st_shunned", Some(-2.0))];
        assert!(idle_picks(profile, &shunned, &[("st_shunned", 0, 250, 1, 1)]).is_empty(), "{profile:?}");
        // A score just above the floor is picked.
        let low = [("st_low", Some(-0.5))];
        assert_eq!(idle_picks(profile, &low, &[("st_low", 0, 250, 1, 1)]), [EntityId(2)], "{profile:?}");
    }
}

/// A negative `attackPower` above the floor ranks below every non-negative score but is still
/// picked when it is alone. Invented values.
#[test]
fn a_negative_attack_power_ranks_last_but_is_picked_alone() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let defs = [("st_low", Some(-1.0)), ("st_zero", Some(0.0))];
        let scene = [("st_low", 0, 200, 500, 500), ("st_zero", 0, 350, 500, 500)];
        assert_eq!(idle_picks(profile, &defs, &scene)[0], EntityId(3), "{profile:?}");
        assert_eq!(idle_picks(profile, &defs, &scene[..1]), [EntityId(2)], "{profile:?}");
    }
}

/// Without `attackPower` in the ODF chain the craft class's root value, 0.5, applies (read from the
/// executable, static): it beats 0.4 and loses to 0.6 at the same shields. Invented values.
#[test]
fn an_absent_attack_power_scores_one_half() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let defs = [("st_plain", None), ("st_less", Some(0.4)), ("st_more", Some(0.6))];
        let less = [("st_less", 0, 200, 500, 500), ("st_plain", 0, 350, 500, 500)];
        assert_eq!(idle_picks(profile, &defs, &less)[0], EntityId(3), "{profile:?}");
        let more = [("st_plain", 0, 200, 500, 500), ("st_more", 0, 350, 500, 500)];
        assert_eq!(idle_picks(profile, &defs, &more)[0], EntityId(3), "{profile:?}");
    }
}

/// An attack without a commanded target takes the best-scoring enemy, else the nearest: a target
/// scoring at or below the floor is still attacked when it is the only one (read from the
/// executable, static). Invented values.
#[test]
fn an_attack_without_a_target_falls_back_to_the_nearest() {
    let mut sim = approach_tests::sim(powered_db(Profile::Sta2Classic, &[("st_shunned", Some(-2.0))]));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let s = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let t = sim.spawn_def(db.key("st_shunned").unwrap(), PlayerId(2), v(0, 800), AHEAD).unwrap();
    sim.units.get_mut(t).unwrap().shields.now[0] = Fixed::ONE;
    let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::AttackAny { units: vec![s] }) };
    WorldSource::step(&mut sim, &[order]);
    WorldSource::step(&mut sim, &[]);
    assert_eq!(sim.weapons.attack_of(s), Some(t));
}

/// The -1 floor (and so the nearest fallback behind it) is the Armada II family's: Armada I
/// (paused) and Native keep STA64's earlier pick, where any score can be the best. Invented values.
#[test]
fn the_score_floor_is_the_armada_two_familys_only() {
    for profile in [Profile::Sta1Classic, Profile::Native, Profile::Sta2Classic, Profile::Fo4] {
        let mut sim = approach_tests::sim(powered_db(profile, &[("st_shunned", Some(-2.0))]));
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let s = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let t = sim.spawn_def(db.key("st_shunned").unwrap(), PlayerId(2), v(0, 250), AHEAD).unwrap();
        let target = sim.units.get_mut(t).unwrap();
        target.hull[0] = Fixed::ONE;
        target.shields.now[0] = Fixed::ONE;
        let u = sim.units.get(s).unwrap();
        let best = super::targeting::best(&db, u, Fixed::from_int(400), false, sim.units.iter().filter(|e| e.id == t)).map(|e| e.id);
        let floor = profile.is_armada2();
        assert_eq!(best, (!floor).then_some(t), "{profile:?}");
    }
}

/// The nearest fallback ranks from surface to surface: the 3D centre distance less both bounding
/// radii (read from the executable, stock and the Roots engine alike, static). A large target
/// whose centre is farther is nearer than a small one, in every Armada II profile, for an attack
/// without a commanded target. Invented values.
#[test]
fn the_nearest_fallback_measures_from_surface_to_surface() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let defs = [("st_small", Some(-2.0)), ("st_large", Some(-2.0))];
        let db = powered_db_with(profile, &defs, |name, d| {
            d.radius = Fixed::from_int(if name == "st_large" { 300 } else { 10 });
        });
        let mut sim = approach_tests::sim(db);
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let s = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        // Centres 500 and 700 away; surfaces 490 and 400 away, less the shooter's radius.
        let small = sim.spawn_def(db.key("st_small").unwrap(), PlayerId(2), v(0, 500), AHEAD).unwrap();
        let large = sim.spawn_def(db.key("st_large").unwrap(), PlayerId(2), v(0, -700), AHEAD).unwrap();
        for t in [small, large] {
            // Both score at or below the floor (stock -2 / 1, the hooks -2 / (1 + 1)): no best.
            let t = sim.units.get_mut(t).unwrap();
            t.hull[0] = Fixed::ONE;
            t.shields.now[0] = Fixed::ONE;
            t.flags = t.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
        }
        let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::AttackAny { units: vec![s] }) };
        WorldSource::step(&mut sim, &[order]);
        WorldSource::step(&mut sim, &[]);
        assert_eq!(sim.weapons.attack_of(s), Some(large), "{profile:?}");
    }
}

/// The surface distance is measured in 3D: a target raised off the plane is farther than its
/// flat distance says. Invented values.
#[test]
fn the_nearest_fallback_counts_height() {
    let db = powered_db(Profile::Fo4, &[("st_shunned", Some(-2.0))]);
    let mut sim = approach_tests::sim(db);
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let s = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let raised = sim.spawn_def(db.key("st_shunned").unwrap(), PlayerId(2), v(0, 500), AHEAD).unwrap();
    let level = sim.spawn_def(db.key("st_shunned").unwrap(), PlayerId(2), v(0, -550), AHEAD).unwrap();
    sim.units.get_mut(raised).unwrap().pos.y = Fixed::from_int(300);
    let u = sim.units.get(s).unwrap();
    let pick = super::targeting::nearest(&db, u, Fixed::from_int(1000), sim.units.iter().filter(|e| e.id != s)).map(|e| e.id);
    assert_eq!(pick, Some(level));
}

const ARMADA_TWO: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// An idle shooter (id 1) at the origin, a weak target (id 2) in weapon reach and a strong one
/// (id 3) out of reach but within the scan radius, `strong_height` off the plane; whom the shooter
/// fired at within three seconds, and how far it moved.
fn held_fire(profile: Profile, strong_height: i32) -> (Vec<EntityId>, Fixed) {
    let defs = [("st_weak", Some(0.1)), ("st_strong", Some(5.0))];
    let mut sim = approach_tests::sim(powered_db(profile, &defs));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let s = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    // Weapon reach 400, scan radius 1200 (`approach_tests::db`).
    for (name, z, y) in [("st_weak", 250, 0), ("st_strong", 1000, strong_height)] {
        let id = sim.spawn_def(db.key(name).unwrap(), PlayerId(2), v(0, z), AHEAD).unwrap();
        let t = sim.units.get_mut(id).unwrap();
        t.pos.y = Fixed::from_int(y);
        t.hull[0] = Fixed::from_int(500);
        t.shields.now[0] = Fixed::from_int(500);
        t.flags = t.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    }
    let fired = targets_of_shooter(&mut sim, Vec::new(), 30 * 3);
    let p = sim.units.get(s).unwrap().pos;
    (fired, (p.x * p.x + p.z * p.z).sqrt())
}

/// Armada II family: the best-scoring enemy within the scan radius is kept even out of weapon
/// reach, so a better target just out of reach holds an idle craft's fire while a worse one sits
/// in reach, and the craft stays where it is (read from the executable, stock and the Roots engine
/// alike, static; not measured). Armada I and Native pick within weapon reach. Invented values.
#[test]
fn a_better_target_out_of_reach_holds_idle_fire_in_the_armada_two_family() {
    for profile in ARMADA_TWO {
        let (fired, moved) = held_fire(profile, 0);
        assert!(fired.is_empty(), "{profile:?}: {fired:?}");
        assert_eq!(moved, Fixed::ZERO, "{profile:?}");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert_eq!(held_fire(profile, 0).0, [EntityId(2)], "{profile:?}");
    }
}

/// Armada II family: target candidates are taken by the 3D centre distance, so the better target
/// raised far enough off the plane leaves the scan radius and the craft fires at the one in reach
/// (read from the executable, stock and the Roots engine alike, static). Invented values.
#[test]
fn target_candidates_are_scanned_in_three_dimensions_in_the_armada_two_family() {
    for profile in ARMADA_TWO {
        // Centre 1000 ahead on the plane, 800 up: about 1281 away, beyond the 1200 scan radius.
        assert_eq!(held_fire(profile, 800).0, [EntityId(2)], "{profile:?}");
    }
}

/// `best` and `nearest` test a scan reach in 3D in the Armada II family and on the map plane in
/// Armada I and Native: a target 300 ahead and 300 up (about 424 away) is outside a 400 reach only
/// in the former. Invented values.
#[test]
fn scan_reach_counts_height_in_the_armada_two_family_only() {
    for profile in [Profile::Sta1Classic, Profile::Native, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = approach_tests::sim(powered_db(profile, &[("st_power", Some(1.0))]));
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let s = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let t = sim.spawn_def(db.key("st_power").unwrap(), PlayerId(2), v(0, 300), AHEAD).unwrap();
        sim.units.get_mut(t).unwrap().pos.y = Fixed::from_int(300);
        let u = sim.units.get(s).unwrap();
        let reach = Fixed::from_int(400);
        let only = || sim.units.iter().filter(|e| e.id == t);
        let expect = (!profile.is_armada2()).then_some(t);
        assert_eq!(super::targeting::best(&db, u, reach, false, only()).map(|e| e.id), expect, "{profile:?}: best");
        assert_eq!(super::targeting::nearest(&db, u, reach, only()).map(|e| e.id), expect, "{profile:?}: nearest");
    }
}

/// Roots, an attack order closing on its target out of reach: the engine fires at its table's
/// best-scoring enemy and the table keeps the ordered target, so a best-scoring ordered target out
/// of reach holds the fire while a weaker enemy sits in reach (read from the executable, static).
/// An ordered target that scores lower leaves the fire to the one in reach. Invented values.
#[test]
fn roots_holds_opportunity_fire_while_a_best_scoring_ordered_target_is_out_of_reach() {
    let defs = [("st_weak", Some(0.1)), ("st_strong", Some(5.0)), ("st_faint", Some(0.01))];
    for (ordered, fires) in [("st_strong", false), ("st_faint", true)] {
        let mut sim = approach_tests::sim(powered_db(Profile::Fo4, &defs));
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let s = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let mut ids = Vec::new();
        for (name, z) in [("st_weak", 250), (ordered, 1000)] {
            let id = sim.spawn_def(db.key(name).unwrap(), PlayerId(2), v(0, z), AHEAD).unwrap();
            let t = sim.units.get_mut(id).unwrap();
            t.hull[0] = Fixed::from_int(500);
            t.shields.now[0] = Fixed::from_int(500);
            t.flags = t.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
            ids.push(id);
        }
        // The shooter's engines are off, so the ordered target stays out of reach.
        let shooter = sim.units.get_mut(s).unwrap();
        shooter.flags = shooter.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
        let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![s], target: ids[1] }) };
        let fired = targets_of_shooter(&mut sim, vec![order], 30 * 6);
        assert_eq!(fired, if fires { vec![ids[0]] } else { vec![] }, "ordered {ordered}");
    }
}

/// An attack without a commanded target keeps its current target within the same scan reach the
/// picks test: in the Armada II family the 3D centre distance, so a target raised out of it is
/// dropped for one in reach. Invented values.
#[test]
fn an_attack_without_a_target_keeps_its_target_within_the_scan_reach_in_three_dimensions() {
    for profile in ARMADA_TWO {
        let defs = [("st_weak", Some(0.1)), ("st_strong", Some(5.0))];
        let mut sim = approach_tests::sim(powered_db(profile, &defs));
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let s = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let mut ids = Vec::new();
        for (name, z) in [("st_weak", -300), ("st_strong", 1100)] {
            let id = sim.spawn_def(db.key(name).unwrap(), PlayerId(2), v(0, z), AHEAD).unwrap();
            let t = sim.units.get_mut(id).unwrap();
            t.hull[0] = Fixed::from_int(500);
            t.shields.now[0] = Fixed::from_int(500);
            t.flags = t.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
            ids.push(id);
        }
        let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::AttackAny { units: vec![s] }) };
        WorldSource::step(&mut sim, &[order]);
        WorldSource::step(&mut sim, &[]);
        assert_eq!(sim.weapons.attack_of(s), Some(ids[1]), "{profile:?}: the better target first");
        // Raised 800 off the plane: still 1100 away on the plane, about 1360 in 3D, past the 1200 reach.
        sim.units.get_mut(ids[1]).unwrap().pos.y = Fixed::from_int(800);
        WorldSource::step(&mut sim, &[]);
        WorldSource::step(&mut sim, &[]);
        assert_eq!(sim.weapons.attack_of(s), Some(ids[0]), "{profile:?}");
    }
}

/// The reach test without a square root is the one with it, at the edge of a raw unit and past every range.
#[test]
fn the_scan_reach_is_the_scan_distance_at_its_edge() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = powered_db(profile, &[]);
        let def = db.unit(db.key("st_destroy").unwrap()).unwrap();
        let at = |x: i64, y: i64, z: i64| {
            let pos = Vec3 { x: Fixed::from_bits(x), y: Fixed::from_bits(y), z: Fixed::from_bits(z) };
            crate::world::Entity::from_def(def, db.features(), PlayerId(1), pos, AHEAD)
        };
        let u = at(0, 0, 0);
        let far = i64::from(i32::MAX) << 32;
        for (x, y, z) in [(0, 0, 0), (1, 0, 0), (1 << 16, 0, 0), (65_537, 3, 0), (300 << 32, 40 << 32, 5), (12_345_678_901, -98_765_432_109, 7), (far, far, -far)] {
            let t = at(x, y, z);
            let d = super::targeting::scan_distance(&db, &u, &t);
            for reach in [Fixed::from_int(-1), Fixed::ZERO, Fixed::from_bits(1), Fixed::from_bits(d.to_bits() - 1), d, Fixed::from_bits(d.to_bits() + 1), Fixed::from_bits(i64::MAX)] {
                assert_eq!(super::targeting::in_scan_reach(&db, &u, &t, reach), d <= reach, "{profile:?}: {x} {y} {z} within {reach:?}");
            }
        }
    }
}
