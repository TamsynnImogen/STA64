use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{CommandKind, Edit, Order};
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::UnitFlags;
use sta_sim::{MoveStats, Sim, WorldSource};
use std::sync::Arc;

fn scene() -> (Sim, EntityId, EntityId) {
    let mut sim = Sim::new(7);
    let stats = MoveStats::from_f32(20.0, 1.0, 1.0, 1.0, 0.2);
    let a = sim.spawn(
        0,
        Vec3::from_f32([100.0, 20.0, -30.0]),
        (Fixed::ZERO, Fixed::ONE),
        stats,
    );
    let b = sim.spawn(
        1,
        Vec3::from_f32([200.0, 0.0, 0.0]),
        (Fixed::ZERO, Fixed::ONE),
        stats,
    );
    (sim, a, b)
}

fn runtime(sim: &Sim) -> MissionRuntime {
    let cfg = MissionConfig {
        view: Some((*sim.view()).clone()),
        ..MissionConfig::default()
    };
    let rt = MissionRuntime::from_source_with("objects.lua", "", 7, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt
}

#[test]
fn existence_queries_use_view_membership_even_for_dying_or_zero_hull_units() {
    let (mut sim, live, dying) = scene();
    let zero_hull = sim.spawn(
        0,
        Vec3::from_f32([300.0, 0.0, 0.0]),
        (Fixed::ZERO, Fixed::ONE),
        MoveStats::STATIC,
    );
    let mut view = (*sim.view()).clone();
    let dying_unit = view.units.iter_mut().find(|u| u.id == dying).unwrap();
    dying_unit.flags = UnitFlags::DYING;
    view.units
        .iter_mut()
        .find(|u| u.id == zero_hull)
        .unwrap()
        .hull[0] = Fixed::ZERO;
    let cfg = MissionConfig {
        view: Some(view),
        ..MissionConfig::default()
    };
    let mut rt = MissionRuntime::from_source_with("exists.lua", "", 7, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());

    for (id, exists, alive) in [
        (live.0, true, true),
        (dying.0, true, false),
        (zero_hull.0, true, true),
        (0, false, false),
    ] {
        let result: (bool, bool, bool) = rt
            .eval(&format!(
                "return A2.Exists({id}), A2.DoesNotExist({id}), A2.IsAlive({id})"
            ))
            .unwrap();
        assert_eq!(result, (exists, !exists, alive), "id {id}");
    }
    assert!(rt.take_commands().is_empty());
}

#[test]
fn a_scripted_removal_is_visible_to_existence_queries_before_its_receipt() {
    let (mut sim, id, _) = scene();
    let mut rt = runtime(&sim);
    rt.eval::<()>(&format!("A2.RemoveObject({0}); A2.RemoveObject({0})", id.0))
        .unwrap();
    let commands = rt.take_commands();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].kind, CommandKind::Edit(Edit::Remove(id)));
    let out = sim.step(&commands);
    assert!(out.view.unit(id).is_none());

    let before: (bool, bool) = rt
        .eval(&format!(
            "return A2.Exists({0}), A2.DoesNotExist({0})",
            id.0
        ))
        .unwrap();
    assert_eq!(before, (false, true));
    rt.think(&out.view, &out.events, &mut Vec::new());
    let after: (bool, bool) = rt
        .eval(&format!(
            "return A2.Exists({0}), A2.DoesNotExist({0})",
            id.0
        ))
        .unwrap();
    assert_eq!(after, (false, true));
    assert!(rt.take_commands().is_empty());
}

#[test]
fn existence_queries_reject_bad_handles_without_queuing_commands() {
    let (sim, _, _) = scene();
    let mut rt = runtime(&sim);
    for name in ["Exists", "DoesNotExist"] {
        for args in ["", "1, 2", "-1", "1.5", "4294967296", "'1'", "0/0", "1/0"] {
            let script = format!("A2.{name}({args})");
            assert!(rt.eval::<()>(&script).is_err(), "{script}");
            assert!(rt.take_commands().is_empty(), "{script}");
        }
    }
}

#[test]
fn object_calls_queue_commands_and_read_the_latest_snapshot() {
    let (mut sim, a, b) = scene();
    let mut replay = sim.clone();
    let mut rt = runtime(&sim);
    let alive: bool = rt.eval(&format!("return A2.IsAlive({})", a.0)).unwrap();
    assert!(alive);
    let location: (f64, f64, f64) = rt.eval(&format!("local p = A2.GetLocation({}); return p.x, p.y, p.z", a.0)).unwrap();
    assert_eq!(location, (100.0, 20.0, -30.0));
    let owner: i64 = rt.eval(&format!("return A2.GetRealTeam({})", a.0)).unwrap();
    assert_eq!(owner, 0);

    rt.eval::<()>(&format!(
        "A2.CraftCannotDie({}, true); A2.Cloak({}); A2.Decloak({}); A2.RemoveObject({})",
        a.0, a.0, a.0, b.0
    ))
    .unwrap();
    let still_alive: bool = rt.eval(&format!("return A2.IsAlive({})", b.0)).unwrap();
    assert!(!still_alive, "the DLL sees the immediate scripted removal");
    assert!(sim.view().unit(b).is_some(), "the simulation applies the command on its next step");
    let commands = rt.take_commands();
    assert_eq!(commands.len(), 4);
    assert_eq!(
        (commands[0].player, &commands[0].kind),
        (
            PlayerId::SCRIPT,
            &CommandKind::Edit(Edit::Immortal(a, true))
        )
    );
    assert_eq!(
        (commands[1].player, &commands[1].kind),
        (
            PlayerId(0),
            &CommandKind::ScriptOrder(Order::Cloak {
                units: vec![a],
                on: true
            })
        )
    );
    assert_eq!(
        (commands[2].player, &commands[2].kind),
        (
            PlayerId(0),
            &CommandKind::ScriptOrder(Order::Cloak {
                units: vec![a],
                on: false
            })
        )
    );
    assert_eq!(
        (commands[3].player, &commands[3].kind),
        (PlayerId::SCRIPT, &CommandKind::Edit(Edit::Remove(b)))
    );

    let output = sim.step(&commands);
    assert_eq!(replay.step(&commands).events, output.events);
    assert_eq!(sim.digest(), replay.digest());
    assert!(
        sim.view()
            .unit(a)
            .unwrap()
            .flags
            .contains(UnitFlags::IMMORTAL)
    );
    assert!(sim.view().unit(b).is_none());
    // Cloak without content is rejected by Sim; the bridge proves that it
    // dispatched the owner commands, while the replay proves the outcome.
    let mut emitted = Vec::new();
    rt.think(&output.view, &output.events, &mut emitted);
    assert!(emitted.is_empty());
    let alive_after: bool = rt.eval(&format!("return A2.IsAlive({})", b.0)).unwrap();
    assert!(!alive_after);
}

#[test]
fn invalid_arguments_and_stale_handles_never_queue_commands() {
    let (mut sim, a, _) = scene();
    let unowned = sim.spawn(
        255,
        Vec3::ZERO,
        (Fixed::ZERO, Fixed::ONE),
        MoveStats::STATIC,
    );
    let mut rt = runtime(&sim);
    let missing: bool = rt.eval("return A2.IsAlive(0)").unwrap();
    assert!(!missing);
    let bad = [
        "A2.IsAlive(-1)",
        "A2.IsAlive(1.5)",
        "A2.IsAlive(4294967296)",
        "A2.IsAlive('1')",
        "A2.GetLocation(1, 2)",
        "A2.CraftCannotDie(1, 1)",
        "A2.RemoveObject(-1.5)",
    ];
    for script in bad {
        assert!(rt.eval::<()>(script).is_err(), "{script}");
        assert!(
            rt.take_commands().is_empty(),
            "{script} partly queued a command"
        );
    }
    // The engine's cloak calls look the handle up and do nothing when it names no craft (read
    // from the executable, static); a unit without a player seat cannot take the order.
    rt.eval::<()>("A2.Cloak(99999); A2.Decloak(99999)").unwrap();
    assert!(rt.take_commands().is_empty());
    rt.eval::<()>(&format!("A2.Cloak({})", unowned.0)).unwrap();
    assert!(rt.take_commands().is_empty());
    let mut dying = (*sim.view()).clone();
    dying.units.iter_mut().find(|u| u.id == a).unwrap().flags = UnitFlags::DYING;
    let cfg = MissionConfig {
        view: Some(dying),
        ..MissionConfig::default()
    };
    let mut rt = MissionRuntime::from_source_with("dying.lua", "", 7, cfg);
    assert!(
        !rt.eval::<bool>(&format!("return A2.IsAlive({})", a.0))
            .unwrap()
    );
    rt.eval::<()>("A2.RemoveObject(nil); A2.RemoveObject(-1); A2.RemoveObject(99999)").unwrap();
    assert!(rt.take_commands().is_empty());
    rt.eval::<()>(&format!("A2.RemoveObject({})", a.0)).unwrap();
    assert!(matches!(&rt.take_commands()[..], [c] if c.kind == CommandKind::Edit(Edit::Remove(a))));
}

#[test]
fn health_and_immortality_on_a_dead_handle_do_nothing() {
    let (sim, live, dying) = scene();
    let mut view = (*sim.view()).clone();
    view.units.iter_mut().find(|u| u.id == dying).unwrap().flags = UnitFlags::DYING;
    let cfg = MissionConfig { view: Some(view), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("dead.lua", "", 7, cfg);
    for id in [0, dying.0, 99999] {
        for script in [format!("A2.SetCurrentHealth({id}, 5)"), format!("A2.CraftCannotDie({id}, true)"), format!("A2.SetSpecialEnergy({id}, 5)")] {
            rt.eval::<()>(&script).unwrap_or_else(|e| panic!("{script}: {e}"));
            assert!(rt.take_commands().is_empty() && rt.unsupported().is_empty(), "{script}");
        }
    }
    assert!(rt.eval::<()>("A2.SetCurrentHealth(99999)").is_err());
    // The queries answer the engine's constants: team 0 and a null race name.
    for id in [0, dying.0, 99999] {
        assert_eq!(rt.eval::<i64>(&format!("return A2.GetRealTeam({id})")).unwrap(), 0, "{id}");
        assert!(rt.eval::<bool>(&format!("return A2.GetOriginalRace({id}) == nil")).unwrap(), "{id}");
    }
    assert!(rt.eval::<()>("A2.SetCurrentHealth(99999, 'x')").is_err());
    rt.eval::<()>(&format!("A2.SetCurrentHealth({}, 5)", live.0)).unwrap();
    assert_eq!(rt.take_commands().len(), 1);
}

#[test]
fn cloak_and_decloak_commands_apply_and_replay_with_capable_content() {
    let db = Arc::new(sta_sim::specials::fixture::db());
    let setup = GameSetup {
        seed: 7,
        map: Arc::new(sta_content::MapDef::empty()),
        content: db.clone(),
        players: vec![PlayerSetup {
            id: PlayerId(0),
            team: TeamId(0),
            race: "fx".into(),
            control: Control::Human,
        }],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let id = sim
        .spawn_def(
            db.key("fx_cloaker_loud").unwrap(),
            PlayerId(0),
            Vec3::ZERO,
            (Fixed::ZERO, Fixed::ONE),
        )
        .unwrap();
    let mut replay = sim.clone();
    let mut rt = runtime(&sim);

    rt.eval::<()>(&format!("A2.Cloak({})", id.0)).unwrap();
    let engage = rt.take_commands();
    assert_eq!(engage.len(), 1);
    assert_eq!(engage[0].player, PlayerId(0));
    assert_eq!(
        engage[0].kind,
        CommandKind::ScriptOrder(Order::Cloak {
            units: vec![id],
            on: true
        })
    );
    let out = sim.step(&engage);
    assert_eq!(replay.step(&engage).events, out.events);
    assert!(
        !out.events
            .iter()
            .any(|e| matches!(e, sta_sim::SimEvent::Rejected { .. }))
    );
    assert!(
        out.view
            .unit(id)
            .unwrap()
            .flags
            .contains(UnitFlags::CLOAKED)
    );

    let mut emitted = Vec::new();
    rt.think(&out.view, &out.events, &mut emitted);
    rt.eval::<()>(&format!("A2.Decloak({})", id.0)).unwrap();
    let disengage = rt.take_commands();
    assert_eq!(disengage.len(), 1);
    assert_eq!(disengage[0].player, PlayerId(0));
    assert_eq!(
        disengage[0].kind,
        CommandKind::ScriptOrder(Order::Cloak {
            units: vec![id],
            on: false
        })
    );
    let out = sim.step(&disengage);
    assert_eq!(replay.step(&disengage).events, out.events);
    assert!(
        !out.events
            .iter()
            .any(|e| matches!(e, sta_sim::SimEvent::Rejected { .. }))
    );
    assert!(
        !out.view
            .unit(id)
            .unwrap()
            .flags
            .contains(UnitFlags::CLOAKED)
    );
    assert_eq!(sim.digest(), replay.digest());
}

#[test]
fn cloak_orders_require_a_listed_available_device_but_immediate_cloak_bypasses_research() {
    use sta_content::{ContentDb, Profile, TechTree};
    use sta_sim::command::Command;

    let xml = r#"<techtree>
        <capacitylist name="slots" maxCapValue="1"><obj>fx_yard</obj><obj>fx_cloak_loud</obj></capacitylist>
        <object ODF="fx_cloak_loud"><requirement><obj>fx_station</obj><capList>slots</capList></requirement></object>
    </techtree>"#;
    for (profile, file, listed, absent) in [
        (
            Profile::Sta2Classic,
            "trial.tt",
            "fx_cloak_loud.odf 1 fx_station.odf\n",
            "fx_station.odf 0\n",
        ),
        (
            Profile::FleetOps4,
            "trial.xml",
            xml,
            r#"<techtree><object ODF="fx_station"/></techtree>"#,
        ),
        (
            Profile::Fo4,
            "trial.xml",
            xml,
            r#"<techtree><object ODF="fx_station"/></techtree>"#,
        ),
    ] {
        for station in [false, true] {
            let base = sta_sim::specials::fixture::db();
            let mut builder = ContentDb::builder()
                .profile(profile)
                .features(profile.features());
            for weapon in base.weapons() {
                builder = builder.weapon(weapon.clone());
            }
            for mut unit in base.units().cloned() {
                if station && unit.odf == "fx_cloaker_loud" {
                    unit.class = sta_content::UnitDef::new("dock", "starbase").class;
                    unit.movement = MoveStats::STATIC;
                }
                builder = builder.unit(unit);
            }
            let base = builder.build().unwrap();
            for (tree, researched, full, expected) in [
                (absent, true, false, false),
                (listed, false, false, false),
                (listed, true, false, true),
                (listed, true, true, profile == Profile::Sta2Classic),
            ] {
                let (tree, warnings) = TechTree::parse(file, tree);
                assert!(warnings.is_empty(), "{warnings:?}");
                let db = Arc::new(base.clone().with_tech_tree(tree));
                let owner = PlayerId(0);
                let setup = GameSetup {
                    seed: 17,
                    map: Arc::new(sta_content::MapDef::empty()),
                    content: db.clone(),
                    players: vec![PlayerSetup {
                        id: owner,
                        team: TeamId(0),
                        race: "fx".into(),
                        control: Control::Human,
                    }],
                    options: GameOptions::default(),
                };
                let mut sim = Sim::from_setup(&setup);
                let mut spawn = |name, x| {
                    sim.spawn_def(
                        db.key(name).unwrap(),
                        owner,
                        Vec3::from_f32([x, 0.0, 0.0]),
                        (Fixed::ZERO, Fixed::ONE),
                    )
                    .unwrap()
                };
                let id = spawn("fx_cloaker_loud", 0.0);
                if researched {
                    spawn("fx_station", 900.0);
                }
                if full {
                    spawn("fx_yard", -900.0);
                }
                // Ship orders from Lua require script control. Stations are never flagged.
                let flag = Command {
                    player: PlayerId::SCRIPT,
                    seq: 1,
                    kind: CommandKind::Edit(Edit::SpecialForces(id, true)),
                };
                sim.step(if station {
                    &[]
                } else {
                    std::slice::from_ref(&flag)
                });
                let cfg = MissionConfig {
                    view: Some((*sim.view()).clone()),
                    content: Some(db.clone()),
                    ..MissionConfig::default()
                };
                let mut rt = MissionRuntime::from_source_with("trial.lua", "", 17, cfg);
                assert!(rt.errors().is_empty(), "{:?}", rt.errors());
                let direct = Command {
                    player: owner,
                    seq: 0,
                    kind: CommandKind::ScriptOrder(Order::Cloak {
                        units: vec![id],
                        on: true,
                    }),
                };
                rt.eval::<()>(&format!("A2.Cloak({})", id.0)).unwrap();
                let script = rt.take_commands();
                assert_eq!(script.len(), 1);
                assert_eq!(script[0].player, owner);
                assert_eq!(script[0].kind, direct.kind);
                rt.eval::<()>(&format!("A2.ImmediateCloak({})", id.0))
                    .unwrap();
                let immediate = rt.take_commands();
                assert_eq!(immediate.len(), 1);
                assert_eq!(
                    immediate[0].kind,
                    CommandKind::Edit(Edit::ImmediateCloak(id))
                );
                for (commands, want) in [
                    (vec![direct], expected),
                    (script, expected),
                    (immediate, true),
                ] {
                    let result = sim.clone().step(&commands);
                    assert_eq!(
                        result
                            .view
                            .unit(id)
                            .unwrap()
                            .flags
                            .contains(UnitFlags::CLOAKED),
                        want,
                        "{profile:?} station={station} researched={researched} full={full} {commands:?}"
                    );
                }
            }
        }
    }
}

/// The setters that need a craft take the engine's Craft class tree: a `planet`-class planet is
/// one, a moon is not.
#[test]
fn craft_setters_reach_a_planet_class_craft_and_skip_a_moon() {
    use crate::api::area_search::test_world::{runtime, world};
    let (db, view, ids) = world(&[("orb", 0, [0.0, 0.0, 0.0]), ("rock", 0, [500.0, 0.0, 0.0])]);
    let mut rt = runtime(db, view, &ids, &[]);
    rt.eval::<()>("A2.CraftCannotDie(u1, true); A2.CraftCannotDie(u2, true)").unwrap();
    let edits: Vec<_> = rt.take_commands().into_iter().map(|c| c.kind).collect();
    assert_eq!(edits, [CommandKind::Edit(Edit::Immortal(ids[0], true))]);
}
