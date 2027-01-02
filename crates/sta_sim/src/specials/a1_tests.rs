use std::sync::Arc;

use sta_content::{
    A1SpecialDef, A1SpecialKind as K, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile,
    TechTree, UnitDef, WeaponDef, WeaponKind,
};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order, Subsystem, Target};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::specials::{a1_special_active, a1_special_ready, a1_special_researched};
use crate::{Sim, WorldSource};

fn pos(x: i32) -> Vec3 {
    Vec3 {
        x: Fixed::from_int(x),
        ..Vec3::ZERO
    }
}

fn mount(name: &str) -> Hardpoint {
    Hardpoint {
        weapon: DefRef::new(name),
        node: "hp01".into(),
        arc: None,
    }
}

fn craft(name: &str, weapons: &[&str]) -> UnitDef {
    let mut u = UnitDef::new(name, "craft");
    u.hardpoints = weapons.iter().map(|s| mount(s)).collect();
    u.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
    u.hull = Fixed::from_int(200);
    u.casualty.hull_hit_percent = Some(Fixed::from_int(100));
    u.system_hit_points = [Fixed::from_int(100); 5];
    u.special_energy_max = Fixed::from_int(1000);
    u.sensor = Fixed::from_int(400);
    u
}

fn world(tech: Option<&str>, cases: &[K]) -> Sim {
    world_with(tech, cases, Fixed::from_int(6000))
}

fn world_with(tech: Option<&str>, cases: &[K], shot_speed: Fixed) -> Sim {
    world_reflecting(tech, cases, shot_speed, None)
}

/// As [`world_with`], with the reflector's authored reflection chances (A2 profiles read them; `None` is A1's).
fn world_reflecting(tech: Option<&str>, cases: &[K], shot_speed: Fixed, reflect_chance: Option<(Fixed, Fixed)>) -> Sim {
    world_reflecting_in(Profile::Sta1Classic, tech, cases, shot_speed, reflect_chance)
}

/// As [`world_reflecting`], under `profile`.
fn world_reflecting_in(profile: Profile, tech: Option<&str>, cases: &[K], shot_speed: Fixed, reflect_chance: Option<(Fixed, Fixed)>) -> Sim {
    world_shooting_from(profile, tech, cases, shot_speed, reflect_chance, craft("missile_ship", &["torpedo"]))
}

/// As [`world_reflecting_in`], with `missile_ship` as the craft of that name.
fn world_shooting_from(profile: Profile, tech: Option<&str>, cases: &[K], shot_speed: Fixed, reflect_chance: Option<(Fixed, Fixed)>, missile_ship: UnitDef) -> Sim {
    let mut builder = ContentDb::builder()
        .profile(profile)
        .features(profile.features());
    let mut weapon_names = Vec::new();
    for (i, &kind) in cases.iter().enumerate() {
        let name = format!("special{i}");
        let mut w = WeaponDef::new(
            &name,
            "test_special",
            if kind == K::PointDefense {
                WeaponKind::PointDefence
            } else {
                WeaponKind::Projectile
            },
        );
        w.range = Fixed::from_int(400);
        w.shot_speed = shot_speed;
        w.energy_cost = Fixed::from_int(60);
        w.refire = 2;
        w.damage = if matches!(kind, K::Mines | K::ChainPulsar) {
            Fixed::from_int(10)
        } else {
            Fixed::ZERO
        };
        w.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
        w.a1_special = Some(A1SpecialDef {
            duration_ticks: 8,
            flight_ticks: 90,
            radius: Fixed::from_int(180),
            limit: 2,
            bonus_damage: Fixed::from_int(20),
            reflect_beam: true,
            reflect_missile: true,
            hit_condition: 2,
            shields_returned: Fixed::ONE / Fixed::from_int(2),
            detect_class: 3,
            reflect_chance,
            ..A1SpecialDef::new(kind)
        });
        weapon_names.push(name);
        builder = builder.weapon(w);
    }
    let mut beam = WeaponDef::new("beam", "phaser", WeaponKind::Beam);
    beam.range = Fixed::from_int(350);
    beam.damage = Fixed::from_int(40);
    beam.refire = 30;
    let mut torpedo = WeaponDef::new("torpedo", "missile", WeaponKind::Projectile);
    torpedo.range = beam.range;
    torpedo.damage = beam.damage;
    torpedo.refire = beam.refire;
    torpedo.shot_speed = Fixed::from_int(90);
    let mut lab = craft("lab", &[]);
    lab.class = sta_content::ClassLabel::new("research");
    if let Some(tech) = tech {
        builder = builder.tech_tree(TechTree::parse("test", tech).0);
    }
    let db = builder
        .weapon(beam)
        .weapon(torpedo)
        .unit(craft(
            "caster",
            &weapon_names.iter().map(String::as_str).collect::<Vec<_>>(),
        ))
        .unit(craft("ship", &[]))
        .unit(craft("gun", &["beam"]))
        .unit(missile_ship)
        .unit(lab)
        .build()
        .unwrap();
    let seat = |p, team| PlayerSetup {
        id: PlayerId(p),
        team: TeamId(team),
        race: "test".into(),
        control: Control::Idle,
    };
    Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: Arc::new(db),
        players: vec![seat(1, 1), seat(2, 2), seat(3, 1)],
        options: GameOptions::default(),
    })
}

fn spawn(sim: &mut Sim, name: &str, owner: u8, x: i32) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(owner), pos(x), (Fixed::ONE, Fixed::ZERO))
        .unwrap()
}

fn order(player: u8, order: Order) -> Command {
    Command {
        player: PlayerId(player),
        seq: 0,
        kind: CommandKind::Order(order),
    }
}

fn special(id: EntityId, slot: u8, target: Target) -> Command {
    order(
        1,
        Order::Special {
            units: vec![id],
            slot,
            target,
        },
    )
}

#[test]
fn scripted_special_cast_approaches_resumes_the_move_and_survives_a_save() {
    use crate::orders::A1OrderMode;

    let mut sim = world(None, &[K::Stasis]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let destination = pos(-900);
    let move_order = order(1, Order::move_to(vec![caster], destination, false));
    let target = Target::Point(pos(800));
    let attack = order(PlayerId::SCRIPT.0, Order::A1SpecialAttack { caster, slot: 0, target });
    let started = sim.step(&[move_order, attack]);
    assert!(started.view.attrs.a1_order_modes.contains(&(caster, A1OrderMode::SpecialAttack)));
    assert!(!started.events.iter().any(|event| matches!(event, SimEvent::Fired { .. })));
    for _ in 0..30 {
        sim.step(&[]);
    }
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content().cloned()).unwrap();
    assert!(loaded.view().attrs.a1_order_modes.contains(&(caster, A1OrderMode::SpecialAttack)));
    for _ in 0..350 {
        let tick = sim.step(&[]);
        assert_eq!(tick.view.digest, loaded.step(&[]).view.digest);
        if tick.events.iter().any(|event| matches!(event, SimEvent::Fired { shooter, target: at, .. } if *shooter == caster && *at == target)) {
            assert!(tick.view.attrs.a1_order_modes.contains(&(caster, A1OrderMode::Other)));
            assert_eq!(sim.units.get(caster).unwrap().target, Some(destination));
            return;
        }
    }
    panic!("the A1 craft never finished the scripted cast");
}

fn rejected(events: &[SimEvent]) -> bool {
    events
        .iter()
        .any(|ev| matches!(ev, SimEvent::Rejected { .. }))
}

#[test]
fn mines_wait_for_a_hostile_and_follow_it_only_after_research() {
    let mut sim = world(Some("special0.odf 1 lab.odf\n"), &[K::Mines]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let ally = spawn(&mut sim, "ship", 3, 60);
    let enemy = spawn(&mut sim, "ship", 2, 500);
    let v = sim.step(&[]).view;
    let db = sim.content().unwrap().clone();
    assert!(!a1_special_researched(&v, &db, caster, 0));
    let cast = special(caster, 0, Target::None);
    assert!(rejected(&sim.step(std::slice::from_ref(&cast)).events));
    let lab = spawn(&mut sim, "lab", 1, -350);
    sim.units.get_mut(lab).unwrap().progress = Some(Fixed::ONE / Fixed::from_int(2));
    assert!(rejected(&sim.step(std::slice::from_ref(&cast)).events));
    sim.units.get_mut(lab).unwrap().progress = None;
    let out = sim.step(&[cast]);
    assert!(!rejected(&out.events));
    assert_eq!(out.view.a1_specials.effects.len(), 1);
    assert_eq!(out.view.a1_specials.effects[0].target, None);
    assert!(!a1_special_ready(&out.view, &db, caster, 0));
    assert_eq!(
        out.view.unit(caster).unwrap().energy.unwrap()[0],
        Fixed::from_int(940)
    );
    for _ in 0..3 {
        sim.step(&[]);
    }
    sim.units.get_mut(enemy).unwrap().pos = pos(140);
    let out = sim.step(&[]);
    assert!(
        out.events
            .iter()
            .any(|e| matches!(e, SimEvent::Hit { target, .. } if *target == enemy))
    );
    assert_eq!(out.view.unit(ally).unwrap().hull[0], Fixed::from_int(200));
    assert!(out.view.a1_specials.effects.is_empty());
}

fn mine_hits(sim: &mut Sim, target: EntityId) -> bool {
    (0..4).any(|_| {
        sim.step(&[])
            .events
            .iter()
            .any(|e| matches!(e, SimEvent::Hit { target: t, .. } if *t == target))
    })
}

/// Lays a mine with nothing in range, then puts `target` beside it.
fn mine_beside(sim: &mut Sim, caster: EntityId, target: EntityId) -> bool {
    let out = sim.step(&[special(caster, 0, Target::None)]);
    assert!(!rejected(&out.events));
    sim.units.get_mut(target).unwrap().pos = pos(120);
    mine_hits(sim, target)
}

#[test]
fn mines_take_every_owner_but_a_mutual_ally() {
    use crate::view::Relation;
    // The neutral owner (no seat), which also holds a mission's derelicts.
    let mut sim = world(None, &[K::Mines]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let neutral = spawn(&mut sim, "ship", 7, 3000);
    assert!(mine_beside(&mut sim, caster, neutral));

    // A seat the caster counts as an ally while it counts the caster as an enemy.
    let mut sim = world(None, &[K::Mines]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let other = spawn(&mut sim, "ship", 2, 3000);
    sim.relations.set(PlayerId(1), PlayerId(2), Relation::Ally, Relation::Enemy);
    assert!(mine_beside(&mut sim, caster, other));

    // Allied both ways: never taken.
    let mut sim = world(None, &[K::Mines]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let friend = spawn(&mut sim, "ship", 3, 3000);
    assert!(!mine_beside(&mut sim, caster, friend));
    assert_eq!(sim.step(&[]).view.a1_specials.effects.len(), 1, "the mine still waits");
}

#[test]
fn a_mine_hull_hit_empties_health_and_costs_crew_without_destroying_the_craft() {
    let mut sim = world(None, &[K::Mines]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let victim = spawn(&mut sim, "ship", 2, 3000);
    let unit = sim.units.get_mut(victim).unwrap();
    unit.hull[0] = Fixed::from_int(5);
    unit.crew = Some([Fixed::from_int(20); 2]);
    assert!(mine_beside(&mut sim, caster, victim));
    let unit = sim.unit(victim).unwrap();
    assert_eq!(unit.hull[0], crate::combat::casualty::A1_HEALTH_ZERO);
    assert_eq!(unit.crew.unwrap()[0], Fixed::from_int(19));
}

#[test]
fn a_mine_whose_target_is_gone_is_spent() {
    // A slow mine, so it is still on its way when its target goes.
    let mut sim = world_with(None, &[K::Mines], Fixed::from_int(30));
    let caster = spawn(&mut sim, "caster", 1, 0);
    let first = spawn(&mut sim, "ship", 2, 170);
    let second = spawn(&mut sim, "ship", 2, 3000);
    let out = sim.step(&[special(caster, 0, Target::None)]);
    assert!(!rejected(&out.events));
    let out = sim.step(&[]);
    assert_eq!(out.view.a1_specials.effects[0].target, Some(first));
    sim.retire(first);
    sim.units.get_mut(second).unwrap().pos = pos(60);
    assert!(!mine_hits(&mut sim, second));
    assert!(sim.step(&[]).view.a1_specials.effects.is_empty());
}

#[test]
fn chain_hits_each_target_once_and_increases_damage() {
    let mut sim = world(None, &[K::ChainPulsar]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let a = spawn(&mut sim, "ship", 2, 110);
    let b = spawn(&mut sim, "ship", 2, 225);
    let c = spawn(&mut sim, "ship", 2, 340);
    sim.step(&[special(caster, 0, Target::None)]);
    let mut hits = Vec::new();
    for _ in 0..4 {
        hits.extend(sim.step(&[]).events.iter().filter_map(|e| match e {
            SimEvent::Hit { target, hull, .. } => Some((*target, *hull)),
            _ => None,
        }));
    }
    assert_eq!(
        hits,
        [(b, Fixed::from_int(30))],
        "first leg hit during cast tick"
    );
    assert_eq!(sim.unit(a).unwrap().hull[0], Fixed::from_int(190));
    assert_eq!(sim.unit(c).unwrap().hull[0], Fixed::from_int(200));
}

#[test]
fn holds_affect_only_enemies_pause_movement_and_survive_saving() {
    let mut sim = world(None, &[K::EngineOverload, K::ShieldDisruptor, K::Stasis]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let enemy = spawn(&mut sim, "gun", 2, 150);
    let ally = spawn(&mut sim, "ship", 3, 170);
    sim.step(&[
        special(caster, 0, Target::None),
        order(
            2,
            Order::Move {
                units: vec![enemy],
                to: pos(500),
                queue: false,
                mode: None,
            },
        ),
    ]);
    assert!(!sim.subsystem_state(enemy, Subsystem::Engines).unwrap().0);
    assert!(sim.subsystem_state(ally, Subsystem::Engines).unwrap().0);
    sim.step(&[special(caster, 1, Target::None)]);
    assert!(!sim.subsystem_state(enemy, Subsystem::Shields).unwrap().0);
    let out = sim.step(&[special(caster, 2, Target::Point(pos(150)))]);
    assert_eq!(out.view.a1_specials.stasis, [enemy]);
    assert!(!sim.subsystem_state(enemy, Subsystem::Weapons).unwrap().0);
    let bytes = sim.snapshot();
    let mut loaded = Sim::from_snapshot(&bytes, sim.content().cloned()).unwrap();
    let initial = sim.unit(enemy).unwrap().pos;
    for _ in 0..10 {
        let a = sim.step(&[]);
        let b = loaded.step(&[]);
        assert_eq!(a.view.digest, b.view.digest);
        assert_eq!(a.events, b.events);
    }
    assert!(sim.subsystem_state(enemy, Subsystem::Shields).unwrap().0);
    assert!(sim.subsystem_state(enemy, Subsystem::Engines).unwrap().0);
    assert!(sim.subsystem_state(enemy, Subsystem::Weapons).unwrap().0);
    assert_ne!(sim.unit(enemy).unwrap().pos, initial);
}

#[test]
fn the_view_lists_each_hold_as_a_status_with_its_end() {
    use crate::specials::{StatusKind as S, StatusView};
    let mut sim = world(None, &[K::EngineOverload, K::ShieldDisruptor, K::Stasis, K::Reflector]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let enemy = spawn(&mut sim, "gun", 2, 150);
    let kinds = |v: &[StatusView], unit| v.iter().filter(|s| s.unit == unit).map(|s| (s.kind, s.until.is_some())).collect::<Vec<_>>();
    let out = sim.step(&[special(caster, 0, Target::None)]);
    assert_eq!(kinds(&out.view.a1_specials.statuses, enemy), [(S::EnginesDisabled, true)]);
    sim.step(&[special(caster, 1, Target::None)]);
    let out = sim.step(&[special(caster, 2, Target::Point(pos(150))), special(caster, 3, Target::None)]);
    let v = &out.view.a1_specials.statuses;
    assert_eq!(kinds(v, enemy), [(S::ShieldsDisabled, true), (S::EnginesDisabled, true), (S::Stasis, true)]);
    assert_eq!(kinds(v, caster), [(S::Reflector, false)], "the reflector lasts while it is on");
    let stasis = v.iter().find(|s| s.unit == enemy && s.kind == S::Stasis).unwrap();
    assert!(stasis.until.unwrap() > out.view.tick);
    // Each ends with its hold.
    for _ in 0..12 {
        sim.step(&[]);
    }
    let out = sim.step(&[special(caster, 3, Target::None)]);
    assert!(out.view.a1_specials.statuses.is_empty(), "{:?}", out.view.a1_specials.statuses);
}

/// Roots: a reflector authored with a reflection ratio of zero reflects nothing; it is a switch other rules read (a
/// yard's repeat build), so the view draws nothing for it: no status and no effect row. The press still turns it on,
/// which the button shows (`active`). Read from the executable, static (the Roots executable skips the effect for
/// ratio zero); a yard with it on in play draws nothing. Every other Armada II family profile draws it as any
/// reflector (the stock routine and the hooks have no such test; read from the executables, static).
#[test]
fn a_reflector_that_reflects_nothing_draws_nothing_in_roots_but_stays_on() {
    for (profile, draws) in [(Profile::Fo4, false), (Profile::Sta2Classic, true), (Profile::Fo3, true), (Profile::FleetOps4, true)] {
        let mut sim = world_reflecting_in(profile, None, &[K::Reflector], Fixed::from_int(6000), Some((Fixed::ZERO, Fixed::ZERO)));
        let caster = spawn(&mut sim, "caster", 1, 0);
        let out = sim.step(&[special(caster, 0, Target::None)]);
        assert!(a1_special_active(&out.view, caster, 0), "{profile:?}: the switch is on");
        assert_eq!(out.view.a1_specials.statuses.len(), usize::from(draws), "{profile:?}: {:?}", out.view.a1_specials.statuses);
        assert_eq!(out.view.a1_specials.effects.len(), usize::from(draws), "{profile:?}: {:?}", out.view.a1_specials.effects);
        // A real reflector still draws.
        let mut sim = world_reflecting_in(profile, None, &[K::Reflector], Fixed::from_int(6000), Some((Fixed::ONE / Fixed::from_int(2), Fixed::ZERO)));
        let caster = spawn(&mut sim, "caster", 1, 0);
        let out = sim.step(&[special(caster, 0, Target::None)]);
        assert_eq!(out.view.a1_specials.statuses.len(), 1, "{profile:?}");
        assert_eq!(out.view.a1_specials.effects.len(), 1, "{profile:?}");
    }
}

#[test]
fn engineering_repairs_a1_health_and_gemini_spawns_a_timed_copy() {
    let mut sim = world(None, &[K::EngineeringTeam, K::Gemini]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let ally = spawn(&mut sim, "ship", 3, 130);
    let enemy = spawn(&mut sim, "ship", 2, 210);
    sim.units.get_mut(ally).unwrap().hull[0] = Fixed::from_int(50);
    sim.edit_subsystem_damage(ally, Subsystem::Engines, Fixed::from_int(100));
    assert!(rejected(
        &sim.step(&[special(caster, 0, Target::Entity(enemy))])
            .events
    ));
    sim.step(&[special(caster, 0, Target::Entity(ally))]);
    assert_eq!(sim.unit(ally).unwrap().hull[0], Fixed::from_int(100));
    assert_eq!(
        sim.subsystem_state(ally, Subsystem::Engines),
        Some((true, Fixed::ZERO))
    );
    let out = sim.step(&[special(caster, 1, Target::Entity(ally))]);
    let copy = out
        .events
        .iter()
        .find_map(|ev| match ev {
            SimEvent::Spawned { id } => Some(*id),
            _ => None,
        })
        .unwrap();
    assert_eq!(out.view.unit(copy).unwrap().owner, PlayerId(1));
    assert_eq!(out.view.unit(copy).unwrap().hull[0], Fixed::from_int(100));
    assert!(out.view.a1_specials.copies.contains(&copy));
    assert!(out.view.a1_specials.statuses.iter().any(|s| s.unit == copy && s.kind == crate::specials::StatusKind::Clone && s.until.is_some()));
    for id in [caster, ally, copy] {
        let mut crew = [Fixed::from_int(40), Fixed::from_int(50)];
        if id == caster { crew[0] = crew[1]; }
        sim.units.get_mut(id).unwrap().crew = Some(crew);
    }
    assert!(!sim.apply_transport(PlayerId(1), &[caster], copy, false));
    assert!(!sim.apply_transport(PlayerId(1), &[copy], caster, false));
    assert!(sim.apply_transport(PlayerId(1), &[caster], ally, false));
    for _ in 0..8 {
        sim.step(&[]);
    }
    assert!(sim.unit(copy).is_none());
    assert!(sim.unit(ally).is_some());
}

#[test]
fn reflector_returns_an_incoming_beam_and_drains_while_active() {
    let mut sim = world(None, &[K::Reflector]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let enemy = spawn(&mut sim, "gun", 2, 150);
    let out = sim.step(&[special(caster, 0, Target::None)]);
    assert!(out.events.iter().any(
        |e| matches!(e, SimEvent::Hit { target, by, .. } if *target == enemy && *by == caster)
    ));
    assert_eq!(out.view.unit(caster).unwrap().hull[0], Fixed::from_int(200));
    assert_eq!(
        out.view.unit(caster).unwrap().energy.unwrap()[0],
        Fixed::from_int(998)
    );
    assert!(a1_special_active(&out.view, caster, 0));
    assert!(!a1_special_active(
        &sim.step(&[special(caster, 0, Target::None)]).view,
        caster,
        0
    ));
}

#[test]
fn detection_reveals_a_cloak_without_turning_the_cloak_off() {
    let mut sim = world(Some("special0.odf 1 lab.odf\n"), &[K::DetectCloak]);
    let scout = spawn(&mut sim, "caster", 1, 0);
    let enemy = spawn(&mut sim, "ship", 2, 165);
    sim.units.get_mut(enemy).unwrap().flags =
        crate::view::UnitFlags::SELECTABLE | crate::view::UnitFlags::CLOAKED;
    assert!(
        !sim.step(&[])
            .view
            .visible_to(PlayerId(1))
            .iter()
            .any(|u| u.id == enemy)
    );
    spawn(&mut sim, "lab", 1, -220);
    let out = sim.step(&[special(scout, 0, Target::None)]);
    assert!(rejected(&out.events));
    assert!(
        out.view
            .visible_to(PlayerId(1))
            .iter()
            .any(|u| u.id == enemy)
    );
    assert!(
        out.view
            .unit(enemy)
            .unwrap()
            .flags
            .contains(crate::view::UnitFlags::CLOAKED)
    );
}

#[test]
fn nebula_point_defence_uses_the_a1_toggle_even_without_a2_feature_flags() {
    let mut sim = world(None, &[K::PointDefense]);
    let nebula = spawn(&mut sim, "caster", 1, 0);
    spawn(&mut sim, "missile_ship", 2, 150);
    let out = sim.step(&[special(nebula, 0, Target::None)]);
    assert!(out.view.point_defence_on(nebula, 0));
    assert!(sim.weapons.shots_in_flight() > 0);
    let out = sim.step(&[]);
    assert!(
        out.events
            .iter()
            .any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == nebula))
    );
    assert_eq!(sim.weapons.shots_in_flight(), 0);
}

#[test]
fn a_special_cast_after_a_script_pause_lasts_its_own_duration() {
    // #1576: timed specials end on the game clock, which a pause holds; one cast after a pause
    // is not lengthened by it.
    let mut sim = world(None, &[K::Gemini]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let ally = spawn(&mut sim, "ship", 3, 130);
    let script = |on| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(crate::command::Edit::ScriptPause(on)) };
    sim.step(&[script(true)]);
    for _ in 0..50 {
        sim.step(&[]);
    }
    sim.step(&[script(false)]);
    let out = sim.step(&[special(caster, 0, Target::Entity(ally))]);
    let copy = out.events.iter().find_map(|ev| match ev {
        SimEvent::Spawned { id } => Some(*id),
        _ => None,
    }).unwrap();
    let status = out.view.a1_specials.statuses.iter().find(|s| s.unit == copy).unwrap();
    assert!(status.until.unwrap() <= out.view.tick + 8, "the view's end is on its own tick");
    for _ in 0..8 {
        sim.step(&[]);
    }
    assert!(sim.unit(copy).is_none(), "the copy lasts its duration, not the pause on top");
}

#[test]
fn a_special_ordered_during_a_script_pause_takes_effect_after_it() {
    // #1576, measured on the original: a special weapon ordered in a pause (on the HUD or by a
    // script) changes nothing until the pause ends, then fires at once.
    let mut sim = world(None, &[K::Gemini]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let ally = spawn(&mut sim, "ship", 3, 130);
    let script = |on| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(crate::command::Edit::ScriptPause(on)) };
    let spawned = |events: &[SimEvent]| events.iter().any(|ev| matches!(ev, SimEvent::Spawned { .. }));
    sim.step(&[script(true)]);
    let units = sim.units.len();
    let out = sim.step(&[special(caster, 0, Target::Entity(ally))]);
    assert!(!spawned(&out.events) && !rejected(&out.events));
    for _ in 0..5 {
        assert!(!spawned(&sim.step(&[]).events), "nothing in the pause");
    }
    assert_eq!(sim.units.len(), units);
    // The order is kept across a save made in the pause.
    let mut sim = Sim::from_snapshot(&sim.snapshot(), sim.content().cloned()).unwrap();
    let out = sim.step(&[script(false)]);
    assert!(spawned(&out.events), "the copy comes on the first step after the pause");
}

/// The Armada II family: a reflected shot keeps the location it rolled when it was fired, with its variance, and lands
/// on that location's node on the shooter nearest the point it had reached; one without a location lands at the centre.
/// Before: the location was dropped and the hit landed at the centre.
#[test]
fn a_reflected_hit_keeps_the_location_its_shot_rolled() {
    use crate::combat::damage::ImpactRule;
    use sta_content::target_hardpoints::AimLocation;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let along = |z| Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(z) };
        let mut shooter = craft("missile_ship", &["torpedo"]);
        shooter.hit_hardpoints.locations[usize::from(AimLocation::System(1).index())] = vec![along(40), along(-40)];
        let mut sim = world_shooting_from(profile, None, &[K::Reflector], Fixed::from_int(6000), None, shooter);
        let caster = spawn(&mut sim, "caster", 1, 0);
        // It faces away from the caster: its second node is the nearer one.
        let enemy = spawn(&mut sim, "missile_ship", 2, 150);
        sim.step(&[special(caster, 0, Target::None)]);
        // An idle craft begins to turn to the enemy it picked (`movement::idle_facing`); the nodes are asked in the
        // pose the craft was set in.
        sim.units.get_mut(enemy).unwrap().heading = (Fixed::ONE, Fixed::ZERO);
        let db = Arc::clone(sim.content().unwrap());
        let torpedo = db.key("torpedo").unwrap();
        let from = sim.events.len();
        for _ in 0..3 {
            sim.events.push(SimEvent::Hit { target: caster, by: enemy, weapon: torpedo, facing: 0, shield: Fixed::ZERO, hull: Fixed::from_int(40), at: pos(0) });
        }
        let rules = vec![
            (from, ImpactRule::Aimed(Fixed::from_int(2), AimLocation::System(1))),
            (from + 1, ImpactRule::Aimed(Fixed::ONE, AimLocation::Hull)),
        ];
        sim.reflect_special_hits(&db, from, &rules);
        let landed: Vec<_> = sim.events[from..].iter().map(|e| match e {
            SimEvent::Hit { target, by, at, .. } => (*target, *by, *at),
            other => panic!("{other:?}"),
        }).collect();
        assert_eq!(landed, [(enemy, caster, pos(110)), (enemy, caster, pos(150)), (enemy, caster, pos(150))], "{profile:?}");
    }
}

/// The area special's `hitCondition` 2 skips allies only, so a neutral craft is taken with the enemies (before:
/// 2 took enemies only).
#[test]
fn an_area_hold_with_hit_condition_two_takes_neutrals_but_not_allies() {
    let mut sim = world(None, &[K::EngineOverload]);
    let caster = spawn(&mut sim, "caster", 1, 0);
    let neutral = spawn(&mut sim, "ship", 9, 100);
    let ally = spawn(&mut sim, "ship", 3, 120);
    let enemy = spawn(&mut sim, "ship", 2, 150);
    sim.step(&[special(caster, 0, Target::None)]);
    assert!(!sim.subsystem_state(neutral, Subsystem::Engines).unwrap().0, "the neutral is held");
    assert!(!sim.subsystem_state(enemy, Subsystem::Engines).unwrap().0, "the enemy is held");
    assert!(sim.subsystem_state(ally, Subsystem::Engines).unwrap().0, "the ally is skipped");
}

/// The Armada II family's engineering team raises the shields to `shieldsReturned` times their
/// maximum when they are lower, never lowers them, and does not cap the factor at one (read
/// from the executable, static): a factor above one lifts them over the maximum.
#[test]
fn the_armada_two_engineering_team_does_not_cap_shields_returned_at_one() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut patient = craft("patient", &[]);
        patient.shields.max = Fixed::from_int(100);
        let db = ContentDb::builder().profile(profile).features(profile.features()).unit(patient).build().unwrap();
        let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "test".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 3, map: Arc::new(MapDef::empty()), content: Arc::new(db), players: vec![seat], options: GameOptions::default(),
        });
        let id = spawn(&mut sim, "patient", 1, 0);
        let db = sim.content().unwrap().clone();
        sim.units.get_mut(id).unwrap().shields.now[0] = Fixed::from_int(20);
        sim.a1_engineering(&db, id, Fixed::from_int(3) / Fixed::from_int(2));
        assert_eq!(sim.units.get(id).unwrap().shields.now[0], Fixed::from_int(150), "{profile:?}: over the maximum");
        sim.a1_engineering(&db, id, Fixed::ONE / Fixed::from_int(2));
        assert_eq!(sim.units.get(id).unwrap().shields.now[0], Fixed::from_int(150), "{profile:?}: never lowered");
    }
}

/// Directional shields: each facing is raised to `shieldsReturned` times its own cap, not times
/// the total maximum.
#[test]
fn the_engineering_team_raises_each_shield_facing_to_its_own_cap() {
    let mut patient = craft("patient", &[]);
    patient.shields.max = Fixed::from_int(100);
    let profile = Profile::Native;
    let db = ContentDb::builder().profile(profile).features(profile.features()).unit(patient).build().unwrap();
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "test".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, map: Arc::new(MapDef::empty()), content: Arc::new(db), players: vec![seat], options: GameOptions::default(),
    });
    let id = spawn(&mut sim, "patient", 1, 0);
    let db = sim.content().unwrap().clone();
    {
        let shields = &mut sim.units.get_mut(id).unwrap().shields;
        shields.directional = true;
        shields.facing_template = Some([40, 20, 20, 20].map(Fixed::from_int));
        shields.now = [Fixed::ZERO; 4];
    }
    sim.a1_engineering(&db, id, Fixed::ONE / Fixed::from_int(2));
    assert_eq!(sim.units.get(id).unwrap().shields.now, [20, 10, 10, 10].map(Fixed::from_int));
}

/// A combat copy carries its original's name: Armada I hands it the entry, with no letter; the
/// Armada II family sets the name, and the original counts.
#[test]
fn a_combat_copy_carries_the_name_of_its_original() {
    use crate::craft_names::CraftName;
    use crate::craft_names_handover_tests::{row, set_names, shown};
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = world_reflecting_in(profile, None, &[K::Gemini], Fixed::from_int(6000), None);
        set_names(&mut sim, &[("ship", &["Aster", "Birch", "Cedar"])]);
        let caster = spawn(&mut sim, "caster", 1, 0);
        let ship = spawn(&mut sim, "ship", 3, 130);
        let name = row(&sim, ship).unwrap();
        let out = sim.step(&[special(caster, 0, Target::Entity(ship))]);
        let copy = *out.view.a1_specials.copies.first().expect("a copy");
        let a1 = profile == Profile::Sta1Classic;
        assert_eq!(row(&sim, copy), Some(CraftName { row: name.row, repeat: u32::from(!a1) }), "{profile:?}");
        if !a1 {
            assert_eq!(shown(&sim, copy), format!("{}-A", shown(&sim, ship)));
        }
    }
}
