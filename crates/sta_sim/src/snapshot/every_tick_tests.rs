//! A match saved and loaded after every tick plays on as the match that was never saved: the loaded
//! sim is saved and loaded again after each tick, so anything a snapshot leaves out shows on the
//! next one. Each scene but the last has one state that waits over the end of a tick for the next.
//! Invented content.

use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{AlertState, Command, CommandKind, Edit, Order, Target};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

/// Roots content. `fx_fighter`: a gun and a beneficial special. `fx_tank`: the same, sturdy and slow.
/// `fx_carrier`: unarmed. `fx_prize`: unarmed, with a cloak that engages when its team changes.
/// `fx_new`: unarmed, with one that engages as the craft comes into being; `fx_yard` builds it.
/// `fx_fleet`: unarmed, with the hooks' cloak, which waits after a decloak, and the special.
fn content() -> Arc<ContentDb> {
    let mut gun = WeaponDef::new("fx_gun", "phaser", WeaponKind::Beam);
    gun.range = n(500);
    gun.damage = n(8);
    gun.refire = 10;
    gun.duration = 2;
    let mut help = WeaponDef::new("fx_help", "fx_help", WeaponKind::Beam);
    help.base.special = Some(true);
    help.base.beneficial = Some(true);
    help.range = n(60);
    help.energy_cost = n(30);
    help.shot_speed = n(1000);
    help.refire = 90;
    help.a2_special = Some(A2SpecialDef {
        effect: A2Effect::RestoreShields(n(50)), target: A2Target::Entity, duration: 7, flight: 100, max_targets: 1, hit_condition: 0, projectile: false,
    });
    let (_, devices) = crate::specials::fixture::stock_defs();
    let device = |name: &str| devices.iter().find(|w| w.odf == name).unwrap().clone();
    let mut built = device("fx_cloak_plain");
    built.cloak_when_built = true;
    let mut taken = device("fx_cloak_phase");
    taken.activate_on_team_change = true;

    let craft = |name: &str, hull: i32, speed: f32, mounts: &[&str]| {
        let mut u = UnitDef::new(name, "craft");
        u.race = "fx".into();
        u.hardpoints = mounts.iter().map(|&m| Hardpoint { weapon: DefRef::new(m), node: "hp01".into(), arc: None }).collect();
        u.movement = MoveStats::from_f32(speed, 1.5, 1.6, 1.6, 0.3);
        u.hull = n(hull);
        u.shields.max = n(90);
        u.crew = n(143);
        u.maximum_crew = Some(n(143));
        u.radius = n(17);
        u.special_energy_max = n(600);
        u.system_hit_points = [n(1000); 5];
        u.sensor = n(2000);
        u.transport.shield_delay = Some(n(3));
        u.build.ticks = 20;
        u
    };
    let mut yard = UnitDef::new("fx_yard", "shipyard");
    yard.race = "fx".into();
    yard.hull = n(2000);
    yard.crew = n(500);
    yard.build.list = vec![DefRef::new("fx_new")];
    let mut features = Profile::Fo4.features();
    features.crew_loss_on_hit = true;
    features.team_change_weapons = true;
    Arc::new(
        ContentDb::builder().profile(Profile::Fo4).features(features)
            .weapon(gun).weapon(help).weapon(built).weapon(taken).weapon(device("fx_cloak_cool"))
            .unit(craft("fx_fighter", 200, 140.0, &["fx_gun", "fx_help"]))
            .unit(craft("fx_tank", 100_000, 5.0, &["fx_gun", "fx_help"]))
            .unit(craft("fx_carrier", 100_000, 140.0, &[]))
            .unit(craft("fx_prize", 100_000, 140.0, &["fx_cloak_phase"]))
            .unit(craft("fx_new", 100_000, 140.0, &["fx_cloak_plain"]))
            .unit(craft("fx_fleet", 100_000, 140.0, &["fx_cloak_cool", "fx_help"]))
            .unit(yard)
            .build().unwrap(),
    )
}

fn game() -> Sim {
    let seat = |p: u8| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "fx".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 3, content: content(), map: Arc::new(MapDef::empty()), options: GameOptions::default(), players: vec![seat(0), seat(1)],
    })
}

fn put(sim: &mut Sim, odf: &str, owner: u8, pos: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(owner), pos, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn order(tick: u64, player: u8, o: Order) -> (u64, Command) {
    (tick, Command { player: PlayerId(player), seq: 0, kind: CommandKind::Order(o) })
}

fn pause(tick: u64, on: bool) -> (u64, Command) {
    (tick, Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::ScriptPause(on)) })
}

fn reload(sim: &Sim) -> Sim {
    let bytes = sim.snapshot();
    let back = Sim::from_snapshot(&bytes, sim.content().cloned()).unwrap();
    assert_eq!(back.digest(), sim.digest());
    assert!(back.snapshot() == bytes, "loading and saving again gives other bytes");
    back
}

/// Runs `live` for `ticks`, and beside it a copy loaded anew before every tick; the two must agree on
/// each. The live sim at the end and every event.
fn saved_on_every_tick(mut live: Sim, script: &[(u64, Command)], ticks: u64) -> (Sim, Vec<SimEvent>) {
    let mut loaded = reload(&live);
    let mut events = Vec::new();
    for t in 0..ticks {
        let commands: Vec<Command> = script.iter().filter(|(tick, _)| *tick == t).enumerate()
            .map(|(i, (_, c))| Command { seq: i as u32, ..c.clone() })
            .collect();
        let want = live.step(&commands);
        let got = loaded.step(&commands);
        assert!(!want.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "tick {t}: {:?}", want.events);
        assert_eq!(got.view.digest, want.view.digest, "digest of tick {t}");
        assert_eq!(got.events, want.events, "events of tick {t}");
        assert!(got == want, "view of tick {t}");
        events.extend(want.events);
        loaded = reload(&loaded);
    }
    (live, events)
}

fn cloaks(events: &[SimEvent], craft: EntityId) -> bool {
    events.iter().any(|e| matches!(e, SimEvent::CloakStarted { id, on: true, .. } if *id == craft))
}

/// An enemy's nearly empty craft with its shields down, and a carrier of seat 0 in reach.
fn boarding(sim: &mut Sim, x: i32, z: i32) -> (EntityId, EntityId) {
    let carrier = put(sim, "fx_carrier", 0, at(x, z));
    let prize = put(sim, "fx_prize", 1, at(x + 300, z));
    let u = sim.units.get_mut(prize).unwrap();
    u.shields.now = [Fixed::ZERO; 4];
    u.crew = Some([Fixed::from_f64(2.5), n(143)]);
    (carrier, prize)
}

#[test]
fn a_craft_captured_by_boarding_switches_its_team_change_weapons_on() {
    let mut sim = game();
    let (carrier, prize) = boarding(&mut sim, 0, 0);
    let script = [order(0, 0, Order::Transport { units: vec![carrier], target: prize, attack: false })];
    let (sim, events) = saved_on_every_tick(sim, &script, 90);
    assert_eq!(sim.unit(prize).unwrap().owner, PlayerId(0), "captured");
    assert!(cloaks(&events, prize), "and cloaked by it");
}

#[test]
fn a_craft_built_cloaked_says_that_its_cloak_starts() {
    let mut sim = game();
    let yard = put(&mut sim, "fx_yard", 0, at(0, 0));
    let what = sim.content().unwrap().key("fx_new").unwrap();
    let (_, events) = saved_on_every_tick(sim, &[order(0, 0, Order::Build { builder: yard, what, at: None })], 60);
    let built = events.iter().find_map(|e| match e { SimEvent::Built { id, .. } => Some(*id), _ => None }).expect("built");
    assert!(cloaks(&events, built));
}

/// A craft at yellow alert with an attack order, after a beneficial special. Its ordered target guards
/// another enemy and so aims at the craft without an attack order of its own; that keeps the order's
/// target the craft's current one, though the other enemy scores better.
fn guarded_target(sim: &mut Sim, x: i32, z: i32) -> (EntityId, [(u64, Command); 2]) {
    let craft = put(sim, "fx_tank", 0, at(x, z));
    let ordered = put(sim, "fx_tank", 1, at(x + 300, z));
    let better = put(sim, "fx_tank", 1, at(x - 200, z));
    for id in [ordered, better] {
        let u = sim.units.get_mut(id).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    }
    assert!(sim.edit_alert(craft, AlertState::Yellow) && sim.edit_alert(better, AlertState::Green));
    sim.last_special_beneficial.set(craft, true);
    let guard = order(0, 1, Order::Guard { units: vec![ordered], ward: better });
    (craft, [guard, order(3, 0, Order::Attack { units: vec![craft], target: ordered })])
}

#[test]
fn after_a_beneficial_special_the_ordered_target_stays_while_it_aims_at_the_craft() {
    let mut sim = game();
    let (craft, script) = guarded_target(&mut sim, 0, 0);
    let (sim, _) = saved_on_every_tick(sim, &script, 60);
    assert_eq!(sim.weapons.beneficial_pick(craft), None, "the ordered target is kept");
}

/// A script pauses the match in the step of the player's decloak: the recloak wait and its random draw
/// come after the pause.
#[test]
fn a_decloak_as_a_script_pauses_the_match_keeps_its_recloak_wait() {
    let mut sim = game();
    let craft = put(&mut sim, "fx_fleet", 0, at(0, 0));
    let cloak = |tick, on| order(tick, 0, Order::Cloak { units: vec![craft], on });
    let script = [cloak(0, true), cloak(60, false), pause(60, true), pause(80, false)];
    let (sim, events) = saved_on_every_tick(sim, &script, 100);
    assert!(events.iter().any(|e| matches!(e, SimEvent::CloakStarted { id, on: false, .. } if *id == craft)));
    let db = sim.content().unwrap();
    assert_eq!(sim.specials.recloak_ready(db, &sim.units, sim.clock).len(), 1, "it waits");
}

/// The first order of a craft makes its weapons, here in the step in which a script pauses the match.
#[test]
fn a_special_ordered_as_a_script_pauses_the_match_keeps_the_crafts_first_waits() {
    let mut sim = game();
    let craft = put(&mut sim, "fx_fleet", 0, at(0, 0));
    let cloak = order(0, 0, Order::Special { units: vec![craft], slot: 0, target: Target::None });
    let (_, events) = saved_on_every_tick(sim, &[cloak, pause(0, true), pause(20, false)], 60);
    assert!(cloaks(&events, craft));
}

/// Everything at once: a fight with losses, a boarding, builds that start cloaked, cloaks switched on
/// and off, a special held out of reach and the guarded target.
#[test]
fn a_match_saved_on_every_tick_plays_on_the_same() {
    let mut sim = game();
    let ours: Vec<EntityId> = (0..3).map(|i| put(&mut sim, "fx_fighter", 0, at(i * 100, 0))).collect();
    let theirs: Vec<EntityId> = (0..3).map(|i| put(&mut sim, "fx_fighter", 1, at(i * 100, 700))).collect();
    let (carrier, prize) = boarding(&mut sim, 0, -4000);
    let cloaker = put(&mut sim, "fx_prize", 0, at(4000, 0));
    let yard = put(&mut sim, "fx_yard", 0, at(-4000, 0));
    let helper = put(&mut sim, "fx_tank", 0, at(4000, 4000));
    let helped = put(&mut sim, "fx_tank", 0, at(4000, 4600));
    let what = sim.content().unwrap().key("fx_new").unwrap();
    let (_, guarded) = guarded_target(&mut sim, -4000, 4000);
    let mut script = vec![
        order(1, 0, Order::Attack { units: ours.clone(), target: theirs[0] }),
        order(1, 1, Order::Attack { units: theirs.clone(), target: ours[0] }),
        order(5, 0, Order::Transport { units: vec![carrier], target: prize, attack: false }),
        order(10, 0, Order::Build { builder: yard, what, at: None }),
        order(20, 0, Order::Build { builder: yard, what, at: None }),
        order(30, 0, Order::Cloak { units: vec![cloaker], on: true }),
        order(100, 0, Order::Cloak { units: vec![cloaker], on: false }),
        order(40, 0, Order::Special { units: vec![helper], slot: 0, target: Target::Entity(helped) }),
    ];
    script.extend(guarded);
    let (sim, events) = saved_on_every_tick(sim, &script, 400);
    let gone = |ids: &[EntityId]| ids.iter().any(|&id| sim.unit(id).is_none());
    assert!(gone(&ours) || gone(&theirs), "a craft is lost");
    assert_eq!(sim.unit(prize).unwrap().owner, PlayerId(0), "captured");
    assert!(cloaks(&events, cloaker) && cloaks(&events, prize));
    assert_eq!(events.iter().filter(|e| matches!(e, SimEvent::Built { .. })).count(), 2);
}

/// Boarding: the carrier or the prize changes sides while the crew beams over.
#[test]
fn a_boarded_craft_or_its_boarder_changes_sides_on_every_tick() {
    let mut sim = game();
    let (carrier, prize) = boarding(&mut sim, 0, 0);
    let (_, transport) = order(0, 0, Order::Transport { units: vec![carrier], target: prize, attack: false });
    sim.step(&[transport]);
    let running = |s: &Sim| !s.transports.is_empty();
    super::hand_over::Scene { what: "boarding", units: &[carrier, prize], state: &running, ticks: [30, 90], after: 3 }.hand_over(sim);
}
