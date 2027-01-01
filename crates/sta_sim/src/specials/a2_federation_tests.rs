//! Command-path regressions for Armada II Federation utility specials.

use std::sync::Arc;

use sta_content::{
    A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, FederationWeaponDef, Hardpoint, MapDef,
    MoveStats, Profile, SelfDestructBlast, ShieldDef, UnitDef, WeaponDef, WeaponKind,
};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order, Subsystem, Target};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn fixed(n: i32) -> Fixed {
    Fixed::from_int(n)
}
fn at(x: i32) -> Vec3 {
    Vec3 {
        x: fixed(x),
        ..Vec3::ZERO
    }
}

fn ship(name: &str, mounts: &[&str]) -> UnitDef {
    let mut def = UnitDef::new(name, "craft");
    def.hardpoints = mounts
        .iter()
        .map(|&weapon| Hardpoint {
            weapon: DefRef::new(weapon),
            node: "hp01".into(),
            arc: None,
        })
        .collect();
    def.movement = MoveStats::from_f32(120.0, 1.5, 1.6, 1.6, 0.3);
    def.hull = fixed(200);
    def.shields = ShieldDef {
        max: fixed(100),
        recharge: Fixed::ZERO,
    };
    def.crew = fixed(40);
    def.special_energy_max = fixed(200);
    def
}

fn special(name: &str, effect: A2Effect, target: A2Target) -> WeaponDef {
    let mut weapon = WeaponDef::new(name, name, WeaponKind::Beam);
    weapon.base.special = Some(true);
    weapon.range = fixed(600);
    weapon.a2_special = Some(A2SpecialDef {
        effect,
        target,
        duration: 60,
        flight: 60,
        max_targets: 1,
        hit_condition: 0,
        projectile: false,
    });
    weapon
}

fn world(profile: Profile) -> Sim {
    world_with_gate(profile, Fixed::ZERO, 60)
}

fn world_with_gate(profile: Profile, drain: Fixed, duration: sta_core::Tick) -> Sim {
    world_with_source(profile, drain, duration, |_| {})
}

fn world_with_source(profile: Profile, drain: Fixed, duration: sta_core::Tick, edit: impl Fn(&mut UnitDef)) -> Sim {
    world_with_fuse_switch(profile, drain, duration, edit, Some(false), None)
}

fn world_with_fuse_switch(
    profile: Profile,
    drain: Fixed,
    duration: sta_core::Tick,
    edit: impl Fn(&mut UnitDef),
    fuse_switch_to_attack: Option<bool>,
    gate_need_target: Option<bool>,
) -> Sim {
    let mut gate = special("gate", A2Effect::TranswarpGate, A2Target::Point);
    gate.a2_special.as_mut().unwrap().duration = duration;
    // The wormhole generator class starts with `toggle` on.
    gate.toggle = true;
    gate.base.need_target = gate_need_target;
    gate.federation = Some(FederationWeaponDef::Gate {
        portal: "portal".into(),
        drain,
    });
    let mut fuse = special(
        "fuse",
        A2Effect::GalaxyIntegrate {
            initial: fixed(40),
            final_distance: fixed(10),
        },
        A2Target::Immediate,
    );
    // As the stock data: the fusion does not turn into an attack.
    fuse.base.switch_to_attack = fuse_switch_to_attack;
    fuse.federation = Some(FederationWeaponDef::Integrate {
        combined: "fgalaxy".into(),
        parts: ["fsaucer".into(), "fbbridge".into()],
    });
    let mut split = special("split", A2Effect::GalaxySeparate, A2Target::Immediate);
    split.base.switch_to_attack = Some(false);
    let mut destruct = special(
        "destruct",
        A2Effect::SelfDestruct(fixed(90)),
        A2Target::Immediate,
    );
    destruct.a2_special.as_mut().unwrap().duration = 5;
    let mut source = ship(
        "source",
        &["gate", "restore", "holo", "tractor", "destruct"],
    );
    edit(&mut source);
    source.self_destruct_blast = Some(SelfDestructBlast {
        damage: fixed(40),
        radius_factor: Fixed::ONE,
        rate: fixed(300),
        variance: Fixed::ZERO,
        crew_loss: Default::default(), rows: None,
    });
    let mut portal = UnitDef::new("portal", "wormhole_obj");
    portal.hull = fixed(100);
    let db = ContentDb::builder()
        .profile(profile)
        .features(profile.features())
        .unit(source)
        .unit(ship("target", &[]))
        .unit(ship("fgalaxy", &["split"]))
        .unit(ship("fsaucer", &["fuse"]))
        .unit(ship("fbbridge", &[]))
        .unit(portal)
        .weapon(gate)
        .weapon(special(
            "restore",
            A2Effect::RestoreShields(fixed(80)),
            A2Target::Entity,
        ))
        .weapon(special("holo", A2Effect::HoloGenerator, A2Target::Entity))
        .weapon(special(
            "tractor",
            A2Effect::TractorBeam(fixed(40)),
            A2Target::Entity,
        ))
        .weapon(destruct)
        .weapon(split)
        .weapon(fuse)
        .build()
        .unwrap();
    let seat = |id| PlayerSetup {
        id: PlayerId(id),
        team: TeamId(id),
        race: "test".into(),
        control: Control::Idle,
    };
    Sim::from_setup(&GameSetup {
        seed: 7,
        content: Arc::new(db),
        map: Arc::new(MapDef::empty()),
        options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    })
}

fn spawn(sim: &mut Sim, name: &str, owner: u8, x: i32) -> EntityId {
    let key = sim.content.as_ref().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(owner), at(x), (Fixed::ONE, Fixed::ZERO))
        .unwrap()
}

fn cast(owner: u8, unit: EntityId, slot: u8, target: Target) -> Command {
    Command {
        player: PlayerId(owner),
        seq: 0,
        kind: CommandKind::Order(Order::Special {
            units: vec![unit],
            slot,
            target,
        }),
    }
}

#[test]
fn a_right_click_on_a_transwarp_gate_array_sends_craft_into_its_open_gate() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo4] {
        let mut sim = world_with_source(profile, Fixed::ZERO, 60, |d| {
            d.class.0 = "sensor".into();
            d.is_transwarp_gate = true;
        });
        let array = spawn(&mut sim, "source", 0, 0);
        let craft = spawn(&mut sim, "target", 1, -400);
        let db = sim.content.clone().unwrap();
        // Closed: an enemy array is no gate, so the armed craft attack it.
        let closed = crate::context::context_order(Some(&db), &sim.view(), PlayerId(1), &[craft], array);
        assert!(!matches!(closed, Some(Order::Move { .. })), "{profile:?}: {closed:?}");
        sim.step(&[cast(0, array, 0, Target::Point(at(300)))]);
        let (entry, _) = sim.specials.a2.federation.gate_pairs(sim.tick).next().expect("the gate opened");
        let view = sim.view();
        assert_eq!(view.a1_specials.transwarp_entries, [(array, entry)]);
        // Open: the click on the array is the move onto the gate's near end, whoever owns the array.
        let to = view.unit(entry).unwrap().pos;
        assert_eq!(
            crate::context::context_order(Some(&db), &view, PlayerId(1), &[craft], array),
            Some(Order::Move { units: vec![craft], to, queue: false, mode: None }),
            "{profile:?}"
        );
    }
    // The same array without the flag stays an array.
    let mut sim = world_with_source(Profile::Sta2Classic, Fixed::ZERO, 60, |d| d.class.0 = "sensor".into());
    let array = spawn(&mut sim, "source", 0, 0);
    let craft = spawn(&mut sim, "target", 1, -400);
    let db = sim.content.clone().unwrap();
    sim.step(&[cast(0, array, 0, Target::Point(at(300)))]);
    assert!(sim.specials.a2.federation.gate_pairs(sim.tick).next().is_some());
    let order = crate::context::context_order(Some(&db), &sim.view(), PlayerId(1), &[craft], array);
    assert!(!matches!(order, Some(Order::Move { .. })), "{order:?}");
}

#[test]
fn transwarp_gate_traversal_cancel_and_snapshot() {
    let mut sim = world(Profile::Sta2Classic);
    let source = spawn(&mut sim, "source", 0, 0);
    let opened = sim.step(&[cast(0, source, 0, Target::Point(at(300)))]);
    assert!(
        opened
            .events
            .iter()
            .any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == source))
    );
    let pairs: Vec<_> = sim.specials.a2.federation.gate_pairs(sim.tick).collect();
    assert_eq!(pairs.len(), 2);
    let entry = sim.units.get(pairs[0].0).unwrap().pos;
    let exit = sim.units.get(pairs[0].1).unwrap().pos;
    let traveler = spawn(&mut sim, "target", 0, 0);
    sim.units.get_mut(traveler).unwrap().pos = Vec3 {
        x: entry.x - fixed(10),
        ..entry
    };
    let move_to_gate = Command {
        player: PlayerId(0),
        seq: 1,
        kind: CommandKind::Order(Order::Move {
            units: vec![traveler],
            to: entry,
            queue: false,
            mode: None,
        }),
    };
    let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    let mut traversed = false;
    for tick in 0..30 {
        let orders = if tick == 0 {
            std::slice::from_ref(&move_to_gate)
        } else {
            &[]
        };
        let a = sim.step(orders);
        let b = restored.step(orders);
        assert_eq!(a.view.digest, b.view.digest);
        traversed |= (a.view.unit(traveler).unwrap().pos.x - exit.x).abs() < fixed(100);
        if traversed {
            break;
        }
    }
    assert!(
        traversed,
        "the ordered traveler must arrive at the temporary partner"
    );
    sim.step(&[cast(0, source, 0, Target::None)]);
    assert!(
        sim.specials
            .a2
            .federation
            .gate_pairs(sim.tick)
            .next()
            .is_none()
    );
    assert!(sim.units.get(pairs[0].0).is_none());
    assert!(sim.units.get(pairs[0].1).is_none());
}

/// A gate that stays open until it is closed, with the gate weapon's `needTarget` as given.
fn open_gate(profile: Profile, need_target: Option<bool>) -> (Sim, EntityId) {
    let mut sim = world_with_fuse_switch(profile, Fixed::ZERO, sta_core::Tick::MAX, |_| {}, Some(false), need_target);
    let source = spawn(&mut sim, "source", 0, 0);
    sim.step(&[cast(0, source, 0, Target::Point(at(300)))]);
    assert_eq!(sim.specials.a2.federation.gate_pairs(sim.tick).count(), 2, "{profile:?}: open");
    (sim, source)
}

/// The far end of `source`'s open gate.
fn exit_of(sim: &Sim, source: EntityId) -> Option<Vec3> {
    let (_, _, [_, exit]) = sim.specials.a2.federation.gate_sources(sim.tick).find(|g| g.0 == source)?;
    sim.units.get(exit).map(|u| u.pos)
}

/// An open gate whose weapon has `toggle` and `needTarget = 1`, ordered at another point in
/// reach, closes; the new point is not used and the order is spent. Before: the order was refused
/// and the gate stayed open.
#[test]
fn a_toggled_gate_ordered_at_another_point_in_reach_closes() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::Fo4] {
        let (mut sim, source) = open_gate(profile, Some(true));
        sim.step(&[cast(0, source, 0, Target::Point(at(-300)))]);
        assert_eq!(sim.specials.a2.federation.gate_pairs(sim.tick).count(), 0, "{profile:?}: closed");
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert_eq!(sim.specials.a2.federation.gate_pairs(sim.tick).count(), 0, "{profile:?}: no gate at the new point");
        assert!(!sim.scripted.a1_special_pending(source), "{profile:?}: the order is spent");
    }
}

/// Out of reach the gate closes at once and the craft closes in; in reach it triggers the gate
/// once, which opens it at the new point when it is ready.
#[test]
fn a_toggled_gate_ordered_at_a_point_out_of_reach_closes_and_opens_there_on_arrival() {
    let (mut sim, source) = open_gate(Profile::Sta2Classic, Some(true));
    let far = at(-1500);
    sim.step(&[cast(0, source, 0, Target::Point(far))]);
    assert_eq!(sim.specials.a2.federation.gate_pairs(sim.tick).count(), 0, "closed at once");
    assert!(sim.scripted.a1_special_pending(source), "the order is held");
    for _ in 0..40 * TICK_HZ {
        if exit_of(&sim, source).is_some() {
            break;
        }
        sim.step(&[]);
    }
    let exit = exit_of(&sim, source).expect("a gate opened on arrival");
    assert_eq!((exit.x, exit.z), (far.x, far.z), "at the new point");
}

/// With `needTarget = 0` the engine ignores the repeat; a gate weapon that leaves the key out
/// keeps refusing it in STA64 (the class default is not read). Either way the gate stays open.
#[test]
fn a_toggled_gate_without_need_target_stays_open_when_ordered_again() {
    for (profile, need_target) in [(Profile::Sta2Classic, None), (Profile::Fo4, None), (Profile::Fo4, Some(false))] {
        let (mut sim, source) = open_gate(profile, need_target);
        let before = exit_of(&sim, source);
        sim.step(&[cast(0, source, 0, Target::Point(at(-300)))]);
        assert_eq!(sim.specials.a2.federation.gate_pairs(sim.tick).count(), 2, "{profile:?} {need_target:?}: still open");
        assert_eq!(exit_of(&sim, source), before, "{profile:?} {need_target:?}");
    }
}

#[test]
fn an_armada_two_gate_stays_open_until_its_drain_empties_the_special_energy() {
    // `lifetime` has no effect in Armada II: the gate has no time limit and closes when the pool
    // cannot pay `drainRate` (100 a second here, from a full pool of 200).
    let mut sim = world_with_gate(Profile::Sta2Classic, fixed(100), sta_core::Tick::MAX);
    let source = spawn(&mut sim, "source", 0, 0);
    sim.step(&[cast(0, source, 0, Target::Point(at(300)))]);
    assert_eq!(sim.specials.a2.federation.gate_pairs(sim.tick).count(), 2);
    for _ in 0..TICK_HZ {
        sim.step(&[]);
    }
    assert_eq!(sim.specials.a2.federation.gate_pairs(sim.tick).count(), 2, "open after one second");
    let pool = sim.specials.energy_of(source).unwrap();
    assert!(pool < fixed(110) && pool > fixed(90), "{pool:?}");
    for _ in 0..2 * TICK_HZ {
        sim.step(&[]);
    }
    assert_eq!(sim.specials.a2.federation.gate_pairs(sim.tick).count(), 0, "closed once the pool ran short");
}

#[test]
fn armada_one_gate_continues_paying_after_snapshot_and_closes_on_shortfall() {
    for rate in [0, 80] {
        let mut sim = world_with_gate(Profile::Sta1Classic, fixed(rate), sta_core::Tick::MAX);
        let source = spawn(&mut sim, "source", 0, 0);
        sim.step(&[cast(0, source, 0, Target::Point(at(300)))]);
        for _ in 0..TICK_HZ {
            sim.step(&[]);
        }
        assert_eq!(sim.specials.a2.federation.gate_pairs(sim.tick).count(), 2);
        let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        for world in [&mut sim, &mut restored] {
            for _ in 0..2 * TICK_HZ {
                world.step(&[]);
            }
            assert_eq!(world.specials.a2.federation.gate_pairs(world.tick).count(), if rate == 0 { 2 } else { 0 });
        }
        assert_eq!(sim.digest(), restored.digest());
    }
}

#[test]
fn restore_shields_caps_an_allied_target() {
    let mut sim = world(Profile::Sta2Classic);
    let source = spawn(&mut sim, "source", 0, 0);
    let ally = spawn(&mut sim, "target", 0, 80);
    sim.units.get_mut(ally).unwrap().shields.now[0] = fixed(30);
    let out = sim.step(&[cast(0, source, 1, Target::Entity(ally))]);
    assert!(
        out.events
            .iter()
            .any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == source))
    );
    assert_eq!(out.view.unit(ally).unwrap().shields[0][0], fixed(100));
}

#[test]
fn galaxy_halves_rejoin_after_real_rendezvous() {
    for separation in [40, 180] {
        galaxy_rendezvous_from(separation);
    }
}

fn galaxy_rendezvous_from(separation: i32) {
    let mut sim = world(Profile::Sta2Classic);
    let galaxy = spawn(&mut sim, "fgalaxy", 0, 0);
    let split = sim.step(&[cast(0, galaxy, 0, Target::None)]);
    assert!(split.view.unit(galaxy).is_none());
    let saucer = split
        .view
        .units
        .iter()
        .find(|u| sim.content.as_ref().unwrap().unit(u.def).unwrap().odf == "fsaucer")
        .unwrap()
        .id;
    let bridge = split
        .view
        .units
        .iter()
        .find(|u| sim.content.as_ref().unwrap().unit(u.def).unwrap().odf == "fbbridge")
        .unwrap()
        .id;
    // Both stock halves brake 50 units from an ordinary move target.
    // The final docking leg still has to reach the authored 10-unit clearance.
    for (id, x) in [(saucer, -separation), (bridge, separation)] {
        let unit = sim.units.get_mut(id).unwrap();
        unit.stats.too_close_to_turn = fixed(50);
        unit.pos = at(x);
    }
    let started = sim.step(&[cast(0, saucer, 0, Target::None)]);
    assert!(
        started
            .events
            .iter()
            .any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == saucer))
    );
    assert!(super::a1::a1_special_active(&started.view, saucer, 0));
    let mut joined = false;
    for _ in 0..600 {
        let out = sim.step(&[]);
        if out
            .events
            .iter()
            .filter(
                |e| matches!(e, SimEvent::Replaced { old, .. } if *old == saucer || *old == bridge),
            )
            .count()
            == 2
        {
            joined = true;
            break;
        }
    }
    assert!(
        joined,
        "both halves must travel to the rendezvous before fusing"
    );
    assert!(sim.view().unit(saucer).is_none() && sim.view().unit(bridge).is_none());
    assert!(
        sim.view()
            .units
            .iter()
            .any(|u| sim.content.as_ref().unwrap().unit(u.def).unwrap().odf == "fgalaxy")
    );
}

/// Two halves whose meeting points lie at the edge of a solid, so that the steering moves them out,
/// still count as there and join, from afar and from where they need not move at all.
#[test]
fn halves_that_meet_at_the_edge_of_a_field_join() {
    for start in [400, 65] {
        let empty = world(Profile::Sta2Classic);
        let content = empty.content.clone().unwrap();
        let body = empty.body_radius(content.key("fsaucer").unwrap());
        // The meeting points lie on z = 0, a few units clear of the hulls' contact with the field.
        let centre = Vec3 { z: -(body + fixed(204)), ..Vec3::ZERO };
        let mut map = MapDef::empty();
        map.regions = vec![sta_content::Region {
            kind: sta_content::RegionKind::AsteroidField,
            odf: "field".into(),
            shape: sta_content::RegionShape::Sphere { centre, radius: fixed(200) },
        }];
        let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "test".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup { seed: 7, content, map: Arc::new(map), options: GameOptions::default(), players: vec![seat] });
        let (saucer, bridge) = (spawn(&mut sim, "fsaucer", 0, -start), spawn(&mut sim, "fbbridge", 0, start));
        for id in [saucer, bridge] {
            sim.units.get_mut(id).unwrap().stats.too_close_to_turn = fixed(50);
        }
        assert!(!sim.obstacles().is_empty());
        sim.step(&[cast(0, saucer, 0, Target::None)]);
        let joined = (0..1200).any(|_| sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Transformed { .. })));
        assert!(joined, "from {start}: {:?} {:?}", sim.unit(saucer).map(|u| u.pos.to_f32()), sim.unit(bridge).map(|u| u.pos.to_f32()));
    }
}

/// The halves of a separated craft, apart, with a fusion special that switches to attack.
fn halves_that_switch_to_attack() -> (Sim, EntityId, EntityId) {
    let mut sim = world_with_fuse_switch(Profile::Sta2Classic, Fixed::ZERO, 60, |_| {}, None, None);
    let galaxy = spawn(&mut sim, "fgalaxy", 0, 0);
    let split = sim.step(&[cast(0, galaxy, 0, Target::None)]);
    let find = |odf: &str| {
        split
            .view
            .units
            .iter()
            .find(|u| sim.content.as_ref().unwrap().unit(u.def).unwrap().odf == odf)
            .unwrap()
            .id
    };
    let (saucer, bridge) = (find("fsaucer"), find("fbbridge"));
    for (id, x) in [(saucer, -180), (bridge, 180)] {
        sim.units.get_mut(id).unwrap().pos = at(x);
    }
    (sim, saucer, bridge)
}

/// The press of a fusion special gives no order of its own, so `switchToAttack` does not end the
/// fusion in an attack (read from the executable, static).
#[test]
fn a_fusion_special_that_switches_to_attack_still_fuses() {
    let (mut sim, saucer, _) = halves_that_switch_to_attack();
    assert!(sim.apply_command(&cast(0, saucer, 0, Target::None)));
    assert!(!matches!(sim.scripted.job(saucer), Some(crate::orders::Job::AttackAny)), "no attack follows the press");
    let joined = (0..60 * TICK_HZ).any(|_| sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Transformed { .. })));
    assert!(joined, "the halves fuse");
}

/// An attack without a target ordered after the fusion special is the saucer's new order: the
/// fusion is cancelled and neither half is replaced. The saucer has the COMBAT bit and only a
/// special, which the engine counts as a weapon list (read from the executable, static).
#[test]
fn an_attack_ordered_during_a_fusion_lets_it_lapse_without_replacement() {
    let (mut sim, saucer, bridge) = halves_that_switch_to_attack();
    assert!(sim.apply_command(&cast(0, saucer, 0, Target::None)));
    let attack = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::AttackAny { units: vec![saucer] }) };
    // Looked at before the tick: an attack without a target ends by itself when no enemy is seen.
    assert!(sim.apply_command(&attack));
    assert!(
        matches!(sim.scripted.job(saucer), Some(crate::orders::Job::AttackAny)),
        "the saucer takes the attack without a target"
    );
    for _ in 0..600 {
        let out = sim.step(&[]);
        assert!(
            !out.events.iter().any(|e| matches!(e, SimEvent::Replaced { old, .. } if *old == saucer || *old == bridge)),
            "neither half is replaced"
        );
    }
    assert!(sim.view().unit(saucer).is_some() && sim.view().unit(bridge).is_some());
    // The saucer's travel is gone with the attack, so the halves never meet: the fusion record
    // stays until its duration runs out (STA64 does not cancel it at the order), and no half is
    // replaced even then.
    for _ in 0..(120 * u64::from(TICK_HZ)) {
        let out = sim.step(&[]);
        assert!(
            !out.events.iter().any(|e| matches!(e, SimEvent::Replaced { old, .. } if *old == saucer || *old == bridge)),
            "neither half is replaced"
        );
    }
    assert!(sim.specials.a2.federation.is_empty(), "the fusion lapses at its duration");
}

#[test]
fn hologram_projects_then_cancels_without_replacing_source() {
    let mut sim = world(Profile::Sta2Classic);
    let source = spawn(&mut sim, "source", 0, 0);
    let enemy = spawn(&mut sim, "target", 1, 80);
    let model = sim.units.get(enemy).unwrap().def;
    let out = sim.step(&[cast(0, source, 2, Target::Entity(enemy))]);
    assert_eq!(out.view.unit(source).unwrap().owner, PlayerId(0));
    assert_eq!(out.view.appearance.projected_model(source), Some(model));
    assert_eq!(out.view.perceived_owner(source), Some(PlayerId(1)));
    let cancelled = sim.step(&[cast(0, source, 2, Target::None)]);
    assert_eq!(cancelled.view.appearance.projected_model(source), Some(model), "the projection runs out, it does not vanish");
    let mut last = cancelled;
    for _ in 0..TICK_HZ {
        last = sim.step(&[]);
    }
    assert_eq!(last.view.appearance.projected_model(source), None);
    let cancelled = last;
    assert_eq!(cancelled.view.perceived_owner(source), Some(PlayerId(0)));
    assert_eq!(
        cancelled.view.unit(source).unwrap().def,
        sim.content.as_ref().unwrap().key("source").unwrap()
    );
}

/// Ticks (after the switch-off order) for which the projection is still shown, counted until it is gone.
fn ticks_shown_after_switch_off(sim: &mut Sim, source: EntityId, model: ContentKey) -> u32 {
    let mut shown = 0;
    while sim.step(&[]).view.appearance.projected_model(source) == Some(model) {
        shown += 1;
        assert!(shown <= TICK_HZ, "the projection runs out");
    }
    shown
}

#[test]
fn a_switched_off_hologram_runs_out_within_half_a_second_in_every_armada_two_profile() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = world(profile);
        let source = spawn(&mut sim, "source", 0, 0);
        let enemy = spawn(&mut sim, "target", 1, 80);
        let model = sim.units.get(enemy).unwrap().def;
        sim.step(&[cast(0, source, 2, Target::Entity(enemy))]);
        sim.step(&[cast(0, source, 2, Target::None)]);
        let shown = ticks_shown_after_switch_off(&mut sim, source, model);
        assert!((1..=TICK_HZ / 2).contains(&shown), "{profile:?}: shown {shown} ticks");
        assert_eq!(sim.step(&[]).view.perceived_owner(source), Some(PlayerId(0)));
    }
}

#[test]
fn a_hologram_ordered_on_again_while_running_out_has_no_gap() {
    let mut sim = world(Profile::Sta2Classic);
    let source = spawn(&mut sim, "source", 0, 0);
    let enemy = spawn(&mut sim, "target", 1, 80);
    let model = sim.units.get(enemy).unwrap().def;
    sim.step(&[cast(0, source, 2, Target::Entity(enemy))]);
    sim.step(&[cast(0, source, 2, Target::None)]);
    for _ in 0..3 {
        let out = sim.step(&[]);
        assert_eq!(out.view.appearance.projected_model(source), Some(model), "no gap before the re-order");
    }
    let again = sim.step(&[cast(0, source, 2, Target::Entity(enemy))]);
    assert_eq!(again.view.appearance.projected_model(source), Some(model));
    for _ in 0..TICK_HZ {
        assert_eq!(sim.step(&[]).view.appearance.projected_model(source), Some(model), "it stays up as a fresh projection");
    }
    assert_eq!(sim.step(&[cast(0, source, 2, Target::None)]).view.appearance.projected_model(source), Some(model));
}

#[test]
fn a_running_out_hologram_that_outlasts_the_run_out_is_refused_on_load() {
    let mut sim = world(Profile::Sta2Classic);
    let source = spawn(&mut sim, "source", 0, 0);
    let enemy = spawn(&mut sim, "target", 1, 80);
    sim.step(&[cast(0, source, 2, Target::Entity(enemy))]);
    sim.step(&[cast(0, source, 2, Target::None)]);
    let db = sim.content.clone();
    let ok = |sim: &Sim| sim.specials.a2.valid(sim.clock, &sim.units, db.as_deref());
    assert!(ok(&sim), "a fresh run-out is valid");
    sim.specials.a2.federation.stretch_run_out(TICK_HZ.into());
    assert!(!ok(&sim), "a run-out beyond the half second is not");
}

#[test]
fn tractor_tows_only_a_disabled_target() {
    let mut sim = world(Profile::Sta2Classic);
    let source = spawn(&mut sim, "source", 0, 0);
    let target = spawn(&mut sim, "target", 1, 180);
    let rejected = sim.step(&[cast(0, source, 3, Target::Entity(target))]);
    assert!(
        rejected
            .events
            .iter()
            .any(|e| matches!(e, SimEvent::Rejected { .. }))
    );
    let disable = Command {
        player: PlayerId::SCRIPT,
        seq: 1,
        kind: CommandKind::Edit(Edit::Subsystem(target, Subsystem::Engines, false)),
    };
    sim.step(&[disable]);
    let before = sim.units.get(target).unwrap().pos.x;
    let fired = sim.step(&[cast(0, source, 3, Target::Entity(target))]);
    assert!(
        fired
            .events
            .iter()
            .any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == source))
    );
    for _ in 0..3 {
        sim.step(&[]);
    }
    assert!(
        sim.units.get(target).unwrap().pos.x < before,
        "disabled target should be pulled toward caster"
    );
    sim.step(&[cast(0, source, 3, Target::None)]);
    assert!(!super::a1::a1_special_active(&sim.view(), source, 3));
}

#[test]
fn a1_tractor_pulls_toward_the_tow_distance_in_three_dimensions() {
    let mut sim = world(Profile::Sta1Classic);
    let source = spawn(&mut sim, "source", 0, 0);
    let target = spawn(&mut sim, "target", 1, 120);
    sim.units.get_mut(target).unwrap().pos.y = fixed(160);
    let disable = Command {
        player: PlayerId::SCRIPT,
        seq: 0,
        kind: CommandKind::Edit(Edit::Subsystem(target, Subsystem::Engines, false)),
    };
    sim.step(&[disable]);
    let out = sim.step(&[cast(0, source, 3, Target::Entity(target))]);
    assert!(out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == source)));
    let pos = sim.units.get(target).unwrap().pos;
    let scale = Fixed::ONE - fixed(160) / fixed(200) / fixed(TICK_HZ as i32);
    assert!((pos.x - fixed(120) * scale).abs() < Fixed::from_f64(0.001));
    assert!((pos.y - fixed(160) * scale).abs() < Fixed::from_f64(0.001));

    let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    for _ in 0..10 {
        sim.step(&[]);
        restored.step(&[]);
        assert_eq!(sim.digest(), restored.digest());
    }
    assert!(sim.units.get(target).unwrap().pos.y < pos.y);
    sim.step(&[cast(0, source, 3, Target::None)]);
    assert!(!super::a1::a1_special_active(&sim.view(), source, 3));
}

#[test]
fn a1_self_destruct_uses_immediate_special_and_can_cancel() {
    let mut sim = world(Profile::Sta1Classic);
    let source = spawn(&mut sim, "source", 0, 0);
    let started = sim.step(&[cast(0, source, 4, Target::None)]);
    assert!(super::a1::a1_special_active(&started.view, source, 4));
    let cancelled = sim.step(&[cast(0, source, 4, Target::None)]);
    assert!(!super::a1::a1_special_active(&cancelled.view, source, 4));
    for _ in 0..8 {
        sim.step(&[]);
    }
    assert!(sim.view().unit(source).is_some());
}

/// Both halves of a separated ship take its name and the rejoined ship takes the saucer's, each by
/// the name setter's rule (`crate::craft_names`).
#[test]
fn separated_halves_and_the_rejoined_ship_keep_the_name() {
    use crate::craft_names_handover_tests::{row, set_names, shown};
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = world(profile);
        set_names(&mut sim, &[("fgalaxy", &["Aster"]), ("fsaucer", &["Birch", "Aster"]), ("fbbridge", &["Cedar"])]);
        let galaxy = spawn(&mut sim, "fgalaxy", 0, 0);
        sim.step(&[cast(0, galaxy, 0, Target::None)]);
        let part = |sim: &Sim, odf: &str| {
            let key = sim.content.as_ref().unwrap().key(odf).unwrap();
            sim.units.iter().find(|u| u.def == key).map(|u| u.id)
        };
        let (saucer, bridge) = (part(&sim, "fsaucer").unwrap(), part(&sim, "fbbridge").unwrap());
        assert_eq!((shown(&sim, saucer).as_str(), row(&sim, saucer).map(|n| n.row)), ("Aster", Some(1)), "{profile:?}");
        assert_eq!((shown(&sim, bridge).as_str(), row(&sim, bridge)), ("Aster", None), "{profile:?}: not in its list");
        sim.apply_switch_edit(&Edit::Name(saucer, "Larkspur".into()));
        for (id, x) in [(saucer, -40), (bridge, 40)] {
            sim.units.get_mut(id).unwrap().pos = at(x);
        }
        sim.step(&[cast(0, saucer, 0, Target::None)]);
        let joined = (0..600).find_map(|_| {
            sim.step(&[]);
            part(&sim, "fgalaxy")
        }).expect("the halves rejoin");
        assert_eq!((shown(&sim, joined).as_str(), row(&sim, joined)), ("Larkspur", None), "{profile:?}");
    }
}

/// A guard sent to a temporary gate keeps what it carries there while it flies. Before: its order was given back and
/// taken again every tick, so nothing that watches an order ever saw it last.
#[test]
fn a_guard_on_its_way_to_a_transwarp_gate_is_sent_once() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, _) = open_gate(profile, None);
        let (entry, _) = sim.specials.a2.federation.gate_pairs(sim.tick).next().expect("open");
        let (gate, entry) = (entry, sim.units.get(entry).unwrap().pos);
        let guard = spawn(&mut sim, "target", 0, -600);
        let ward = spawn(&mut sim, "target", 0, -900);
        let order = |seq, order| Command { player: PlayerId(0), seq, kind: CommandKind::Order(order) };
        sim.step(&[
            order(1, Order::Guard { units: vec![guard], ward }),
            order(2, Order::Move { units: vec![ward], to: entry, queue: false, mode: None }),
        ]);
        let mut on_its_way = 0;
        for _ in 0..90 * TICK_HZ {
            sim.step(&[]);
            if sim.wormhole_transit.going_into(guard) == Some(gate) {
                assert!(sim.scripted.job(guard).is_none(), "{profile:?}: the order is carried, not running");
                on_its_way += 1;
            }
        }
        assert!(on_its_way > 1, "{profile:?}: {on_its_way} ticks on its way");
        assert!(matches!(sim.scripted.job(guard), Some(crate::orders::Job::Guard { ward: of, .. }) if *of == ward), "{profile:?}");
    }
}

/// A guard that comes to a temporary gate after its ward still goes through: what it carries there is kept while it
/// flies, also once the ward is on the far side. Before: the carried order was dropped every tick, and with the ward
/// through nothing sent the guard into the gate again, so it flew the long way round.
#[test]
fn a_guard_behind_its_ward_follows_it_through_a_transwarp_gate() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, _) = open_gate(profile, None);
        let (entry, _) = sim.specials.a2.federation.gate_pairs(sim.tick).next().expect("open");
        let entry = sim.units.get(entry).unwrap().pos;
        let ward = spawn(&mut sim, "target", 0, -600);
        let guard = spawn(&mut sim, "target", 0, -1000);
        let order = |seq, order| Command { player: PlayerId(0), seq, kind: CommandKind::Order(order) };
        sim.step(&[
            order(1, Order::Guard { units: vec![guard], ward }),
            order(2, Order::Move { units: vec![ward], to: entry, queue: false, mode: None }),
        ]);
        // A gate takes a craft over in one tick; none flies that far in one.
        let mut jumps = Vec::new();
        for _ in 0..90 * TICK_HZ {
            let before = [guard, ward].map(|id| sim.units.get(id).unwrap().pos);
            sim.step(&[]);
            for (id, was) in [guard, ward].into_iter().zip(before) {
                let now = sim.units.get(id).unwrap().pos;
                if (now.x - was.x).abs() + (now.z - was.z).abs() > fixed(50) {
                    jumps.push(id);
                }
            }
        }
        assert_eq!(jumps, [ward, guard], "{profile:?}: the ward, then its guard, each once");
        assert!(matches!(sim.scripted.job(guard), Some(crate::orders::Job::Guard { ward: of, .. }) if *of == ward), "{profile:?}");
    }
}

/// A temporary gate has no queues. A guard nearer to it than its ward still goes through once and waits on the far
/// side. Before the note was taken there it flew back to the near end.
#[test]
fn a_guard_goes_through_a_transwarp_gate_once() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, _) = open_gate(profile, None);
        let (entry, _) = sim.specials.a2.federation.gate_pairs(sim.tick).next().expect("open");
        let entry = sim.units.get(entry).unwrap().pos;
        let guard = spawn(&mut sim, "target", 0, -150);
        let ward = spawn(&mut sim, "target", 0, -900);
        let order = |seq, order| Command { player: PlayerId(0), seq, kind: CommandKind::Order(order) };
        sim.step(&[
            order(1, Order::Guard { units: vec![guard], ward }),
            order(2, Order::Move { units: vec![ward], to: entry, queue: false, mode: None }),
        ]);
        // A gate takes a craft over in one tick; none flies that far in one.
        let mut jumps = Vec::new();
        for _ in 0..90 * TICK_HZ {
            let before = [guard, ward].map(|id| sim.units.get(id).unwrap().pos);
            sim.step(&[]);
            for (id, was) in [guard, ward].into_iter().zip(before) {
                let now = sim.units.get(id).unwrap().pos;
                if (now.x - was.x).abs() + (now.z - was.z).abs() > fixed(50) {
                    jumps.push(id);
                }
            }
        }
        assert_eq!(jumps, [guard, ward], "{profile:?}: each once");
        assert!(matches!(sim.scripted.job(guard), Some(crate::orders::Job::Guard { ward: of, .. }) if *of == ward), "{profile:?}");
    }
}
