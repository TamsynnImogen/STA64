//! AI-04: the skirmish AI switches point defence on when an enemy hits the ship and
//! off when it is quiet. Under the `pd_energy` rules, on the fake content.

use std::sync::Arc;

use sta_content::{A1SpecialDef, A1SpecialKind, ContentDb, DefRef, Hardpoint, Profile, WeaponDef, WeaponKind};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order, Target};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

use crate::Registry;

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// The specials fixture (`fx_cloaker` has a 600-point energy pool) with its
/// beam swapped for a PD weapon that costs 20 energy per second.
fn content() -> ContentDb {
    let base = sta_sim::specials::fixture::db();
    let mut features = base.features().clone();
    features.pd_energy = true;
    let mut b = ContentDb::builder().profile(base.profile()).features(features);
    for mut w in base.weapons().cloned() {
        if w.odf == "fx_pd" {
            w.energy_cost = Fixed::from_int(20);
        }
        b = b.weapon(w);
    }
    for mut u in base.units().cloned() {
        if u.odf == "fx_cloaker" {
            u.hardpoints[0] = Hardpoint { weapon: DefRef::new("fx_pd"), node: "hp01".into(), arc: None };
        }
        b = b.unit(u);
    }
    b.build().unwrap()
}

#[test]
fn pd_goes_on_under_attack_catches_the_torpedo_and_goes_off_when_quiet() {
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 9,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::new(content()),
        players: vec![seat(0, Control::Ai(crate::skirmish::SKIRMISH.into())), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let db = Arc::clone(&setup.content);
    let mut sim = Sim::from_setup(&setup);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let ship = sim.spawn_def(db.key("fx_cloaker").unwrap(), PlayerId(0), v(2000, 2800), ahead).unwrap();
    let boat = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(2000, 2000), ahead).unwrap();
    let mut ctl = Registry::builtin().create_for_seat(crate::skirmish::SKIRMISH, &setup, PlayerId(0)).unwrap();

    let (mut events, mut on_at, mut off_at, mut pd_shots, mut hits) = (Vec::<SimEvent>::new(), None, None, 0, Vec::new());
    for t in 0..900u64 {
        let view = sim.view();
        let mut out = Vec::new();
        ctl.think(&view, &events, &mut out);
        if t == 0 {
            // Pin the ship: a torpedo fired from inside PD range cannot be caught.
            out.push(Command { player: PlayerId::BENCH, seq: 9, kind: CommandKind::Edit(Edit::Engines(ship, false)) });
            out.push(Command {
                player: PlayerId(1),
                seq: 0,
                kind: CommandKind::Order(Order::Attack { units: vec![boat], target: ship }),
            });
        }
        if t == 300 {
            // Automatic fire would go on without the order, so silence the guns.
            out.push(Command { player: PlayerId::BENCH, seq: 10, kind: CommandKind::Edit(Edit::Weapons(boat, false)) });
        }
        events = sim.step(&out).events;
        for e in &events {
            match e {
                SimEvent::PointDefenceChanged { id, on: true } if *id == ship => on_at = on_at.or(Some(t)),
                SimEvent::PointDefenceChanged { id, on: false } if *id == ship => off_at = off_at.or(Some(t)),
                SimEvent::Fired { shooter, hardpoint: 0, .. } if *shooter == ship => pd_shots += 1,
                SimEvent::Hit { target, .. } if *target == ship => hits.push(t),
                _ => {}
            }
        }
    }
    let on = on_at.expect("the AI never switched PD on");
    assert_eq!(hits.len(), 1, "only the first torpedo came through: {hits:?}");
    assert!((hits[0]..hits[0] + 40).contains(&on), "on soon after the first hit at {}: tick {on}", hits[0]);
    assert!(pd_shots >= 2, "PD shot at the torpedoes: {pd_shots}");
    let off = off_at.expect("the AI never switched PD off");
    assert!(off > 300, "off only after the attack stopped: tick {off}");
    assert!(off < 300 + 90 + 40, "off within a few seconds of quiet: tick {off}");
    assert!(!sim.view().units.is_empty());
}

/// A mod that sets `pd_energy` without `point_defense_cycles` gets no PD
/// slot, so the AI sends nothing and nothing is refused over and over.
#[test]
fn without_the_cycles_bit_the_ai_sends_no_pd_orders() {
    let base = content();
    let mut features = base.features().clone();
    features.point_defense_cycles = false;
    let mut b = ContentDb::builder().profile(base.profile()).features(features);
    for w in base.weapons().cloned() {
        b = b.weapon(w);
    }
    for u in base.units().cloned() {
        b = b.unit(u);
    }
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 9,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::new(b.build().unwrap()),
        players: vec![seat(0, Control::Ai(crate::skirmish::SKIRMISH.into())), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let db = Arc::clone(&setup.content);
    let mut sim = Sim::from_setup(&setup);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let ship = sim.spawn_def(db.key("fx_cloaker").unwrap(), PlayerId(0), v(2000, 2800), ahead).unwrap();
    let boat = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(2000, 2000), ahead).unwrap();
    let mut ctl = Registry::builtin().create_for_seat(crate::skirmish::SKIRMISH, &setup, PlayerId(0)).unwrap();
    let mut events = Vec::<SimEvent>::new();
    for t in 0..300u64 {
        let view = sim.view();
        let mut out = Vec::new();
        ctl.think(&view, &events, &mut out);
        assert!(!out.iter().any(|c| matches!(c.kind, CommandKind::Order(Order::Special { .. }))), "tick {t}");
        if t == 0 {
            out.push(Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![boat], target: ship }) });
        }
        events = sim.step(&out).events;
        assert!(!events.iter().any(|e| matches!(e, SimEvent::Rejected { player, .. } if *player == PlayerId(0))));
    }
}

/// R6: point defence whose weapon does not set `toggle` is not switched off by an order, so the
/// AI leaves it on once quiet instead of sending a refused off order on every think.
#[test]
fn pd_without_toggle_gets_no_off_orders_once_quiet() {
    let base = content();
    let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for mut w in base.weapons().cloned() {
        if w.odf == "fx_pd" {
            w.toggle = false;
        }
        b = b.weapon(w);
    }
    for u in base.units().cloned() {
        b = b.unit(u);
    }
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 9,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::new(b.build().unwrap()),
        players: vec![seat(0, Control::Ai(crate::skirmish::SKIRMISH.into())), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let db = Arc::clone(&setup.content);
    let mut sim = Sim::from_setup(&setup);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let ship = sim.spawn_def(db.key("fx_cloaker").unwrap(), PlayerId(0), v(2000, 2800), ahead).unwrap();
    let boat = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(2000, 2000), ahead).unwrap();
    let mut ctl = Registry::builtin().create_for_seat(crate::skirmish::SKIRMISH, &setup, PlayerId(0)).unwrap();
    let (mut events, mut on, mut late_orders) = (Vec::<SimEvent>::new(), false, 0);
    for t in 0..700u64 {
        let view = sim.view();
        let mut out = Vec::new();
        ctl.think(&view, &events, &mut out);
        if t > 300 {
            late_orders += out.iter().filter(|c| matches!(&c.kind, CommandKind::Order(Order::Special { units, .. }) if units.contains(&ship))).count();
        }
        if t == 0 {
            out.push(Command { player: PlayerId::BENCH, seq: 9, kind: CommandKind::Edit(Edit::Engines(ship, false)) });
            out.push(Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![boat], target: ship }) });
        }
        if t == 300 {
            out.push(Command { player: PlayerId::BENCH, seq: 10, kind: CommandKind::Edit(Edit::Weapons(boat, false)) });
        }
        events = sim.step(&out).events;
        on |= events.iter().any(|e| matches!(e, SimEvent::PointDefenceChanged { id, on: true } if *id == ship));
    }
    assert!(on, "the AI switched PD on under attack");
    assert_eq!(late_orders, 0, "no off order to a weapon without toggle");
}

fn hit(target: EntityId, by: EntityId, weapon: ContentKey) -> SimEvent {
    SimEvent::Hit { target, by, weapon, facing: 0, shield: Fixed::ONE, hull: Fixed::ZERO, at: Vec3::ZERO }
}

/// Point defence goes on for a registered enemy hit alone: not for a shot under way, an own ship's hit, a shot of
/// ordnance with `registerTargetHit = 0`, or a shot whose shooter is gone; an artillery ring whose shooter is gone
/// counts. Before: every shot at the ship and every hit by an enemy still in the world.
#[test]
fn only_a_registered_enemy_hit_switches_point_defence_on() {
    let base = content();
    let mut b = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features());
    let mut quiet = WeaponDef::new("fx_quiet", "phaser", WeaponKind::Beam);
    quiet.fleet_policy.suppress_retaliation = true;
    for mut w in base.weapons().cloned().chain([quiet]) {
        if w.odf == "fx_pd" {
            w.class.0 = "pointdefenselaser".into();
            w.a1_special = Some(A1SpecialDef::new(A1SpecialKind::PointDefense));
            w.base.special = Some(true);
            w.initial_shot_delay_modifier = Some(Fixed::ZERO);
        }
        b = b.weapon(w);
    }
    for u in base.units().cloned() {
        b = b.unit(u);
    }
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 9,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::new(b.build().unwrap()),
        players: vec![seat(0, Control::Ai(crate::skirmish::SKIRMISH.into())), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let db = Arc::clone(&setup.content);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let beam = db.key("fx_beam").unwrap();
    let pd = sta_sim::specials::point_defence_slot(&db, db.unit(db.key("fx_cloaker").unwrap()).unwrap()).unwrap();
    let ordered = |event: &dyn Fn(EntityId, EntityId, EntityId) -> SimEvent| {
        let mut sim = Sim::from_setup(&setup);
        let ship = sim.spawn_def(db.key("fx_cloaker").unwrap(), PlayerId(0), v(2000, 2800), ahead).unwrap();
        let friend = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), v(2100, 2800), ahead).unwrap();
        // Out of reach, so that no other attack is heard of.
        let foe = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(2000, 200), ahead).unwrap();
        let mut ctl = Registry::builtin().create_for_seat(crate::skirmish::SKIRMISH, &setup, PlayerId(0)).unwrap();
        sim.step(&[]);
        (0..60).any(|_| {
            let mut out = Vec::new();
            ctl.think(&sim.view(), &[event(ship, friend, foe)], &mut out);
            sim.step(&[]);
            out.iter().any(|c| matches!(&c.kind, CommandKind::Order(Order::Special { units, slot, .. }) if units.contains(&ship) && *slot == pd))
        })
    };
    let gone = EntityId(9999);
    assert!(ordered(&|ship, _, foe| hit(ship, foe, beam)), "an enemy's hit");
    assert!(ordered(&|ship, _, _| hit(ship, gone, ContentKey::NONE)), "an artillery ring whose shooter is gone");
    assert!(!ordered(&|ship, _, foe| SimEvent::Fired { shooter: foe, weapon: beam, hardpoint: 0, target: Target::Entity(ship) }), "a shot under way");
    assert!(!ordered(&|ship, friend, _| hit(ship, friend, beam)), "an own ship's hit");
    assert!(!ordered(&|ship, _, foe| hit(ship, foe, db.key("fx_quiet").unwrap())), "registerTargetHit = 0");
    assert!(!ordered(&|ship, _, _| hit(ship, gone, beam)), "a shot whose shooter is gone");
}

/// Whether the computer orders point defence on for an attacked ship of the Armada II family with a stock cloak and a
/// reflect weapon, both switched as asked first.
fn orders_point_defence(profile: Profile, cloak_enable: bool, cloak_ticks: Option<u64>, reflector: bool) -> bool {
    let base = content();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    let mut mirror = WeaponDef::new("fx_mirror", "reflectweapon", WeaponKind::Projectile);
    mirror.a1_special = Some(A1SpecialDef::new(A1SpecialKind::Reflector));
    mirror.base.special = Some(true);
    mirror.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    for mut w in base.weapons().cloned().chain([mirror]) {
        match w.odf.as_str() {
            "fx_pd" => {
                w.class.0 = "pointdefenselaser".into();
                w.a1_special = Some(A1SpecialDef::new(A1SpecialKind::PointDefense));
                w.base.special = Some(true);
                w.base.cloak_enable = Some(cloak_enable);
                w.initial_shot_delay_modifier = Some(Fixed::ZERO);
            }
            "fx_cloak" => {
                w.class.0 = "cloakingdevice".into();
                w.effect_ticks = cloak_ticks.unwrap_or(1);
            }
            _ => {}
        }
        b = b.weapon(w);
    }
    for mut u in base.units().cloned() {
        if u.odf == "fx_cloaker" && reflector {
            u.hardpoints.push(Hardpoint { weapon: DefRef::new("fx_mirror"), node: "hp03".into(), arc: None });
        }
        b = b.unit(u);
    }
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 9,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::new(b.build().unwrap()),
        players: vec![seat(0, Control::Ai(crate::skirmish::SKIRMISH.into())), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let db = Arc::clone(&setup.content);
    let mut sim = Sim::from_setup(&setup);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let ship = sim.spawn_def(db.key("fx_cloaker").unwrap(), PlayerId(0), v(2000, 2800), ahead).unwrap();
    let boat = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(2000, 2000), ahead).unwrap();
    let mut ctl = Registry::builtin().create_for_seat(crate::skirmish::SKIRMISH, &setup, PlayerId(0)).unwrap();
    let order = |order| Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) };
    // The boat keeps quiet: the attack the controller hears of is the one below.
    sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Weapons(boat, false)) }]);
    let mut first = Vec::new();
    if reflector {
        first.push(order(Order::Special { units: vec![ship], slot: 2, target: Target::None }));
    }
    if cloak_ticks.is_some() {
        first.push(order(Order::Cloak { units: vec![ship], on: true }));
    }
    sim.step(&first);
    for _ in 0..20 {
        sim.step(&[]);
    }
    let view = sim.view();
    assert_eq!(view.cloak_of(ship).is_some(), cloak_ticks.is_some(), "{profile:?}");
    assert_eq!(sta_sim::specials::a1_special_active(&view, ship, 2), reflector, "{profile:?}");
    let pd = sta_sim::specials::point_defence_slot(&db, db.unit(db.key("fx_cloaker").unwrap()).unwrap()).unwrap();
    // The computer's orders are read, not carried out: the ship keeps the state set up above.
    (0..60).any(|_| {
        let attack = hit(ship, boat, db.key("fx_beam").unwrap());
        let mut out = Vec::new();
        ctl.think(&sim.view(), &[attack], &mut out);
        sim.step(&[]);
        out.iter().any(|c| matches!(&c.kind, CommandKind::Order(Order::Special { units, slot, .. }) if units.contains(&ship) && *slot == pd))
    })
}

/// Read from the executable, static: the computer takes only `cloakEnable` specials in every cloak state, and none
/// while another special is in use.
#[test]
fn a_cloaking_or_reflecting_ship_gets_no_point_defence_order() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert!(orders_point_defence(profile, false, None, false), "{profile:?}: uncloaked");
        assert!(!orders_point_defence(profile, false, None, true), "{profile:?}: the reflector is in use");
        for (state, ticks) in [("engaging", 3000), ("cloaked", 5)] {
            for cloak_enable in [false, true] {
                assert_eq!(orders_point_defence(profile, cloak_enable, Some(ticks), false), cloak_enable, "{profile:?}: {state}, cloakEnable {cloak_enable}");
            }
        }
    }
}
