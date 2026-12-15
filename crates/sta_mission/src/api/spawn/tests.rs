use std::sync::Arc;

use sta_content::{ContentDb, MapDef, fake};
use sta_core::{EntityId, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

use super::*;
use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;

#[test]
fn default_mine_distance_orders_extreme_fixed_coordinates_without_overflow() {
    let point = |x, y, z| Vec3 {
        x: Fixed::from_bits(x),
        y: Fixed::from_bits(y),
        z: Fixed::from_bits(z),
    };
    let origin = point(0, 0, 0);
    assert_eq!(flat_distance(origin, point(3, i64::MAX, 4)), (false, 25));
    assert_eq!(flat_distance(origin, point(0, i64::MIN, 0)), (false, 0));
    let lo = point(i64::MIN, 0, i64::MIN);
    let hi = point(i64::MAX, 0, i64::MAX);
    let axis = flat_distance(lo, point(i64::MAX, 0, i64::MIN));
    assert_eq!(axis, (false, u128::MAX - ((1u128 << 65) - 2)));
    let diagonal = flat_distance(lo, hi);
    assert_eq!(diagonal, (true, u128::MAX - ((1u128 << 66) - 3)));
    assert!(axis < diagonal);
    assert_eq!(diagonal, flat_distance(hi, lo));
}

fn setup() -> (Sim, Arc<ContentDb>) {
    let db = Arc::new(fake::db());
    let seat = |n| PlayerSetup {
        id: PlayerId(n),
        team: TeamId(n),
        race: "fx".into(),
        control: Control::Idle,
    };
    let game = GameSetup {
        seed: 17,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    };
    (Sim::from_setup(&game), db)
}

fn runtime(sim: &Sim, db: Arc<ContentDb>, script: &str) -> MissionRuntime {
    let cfg = MissionConfig {
        content: Some(db),
        view: Some((*sim.view()).clone()),
        ..MissionConfig::default()
    };
    let rt = MissionRuntime::from_source_with("spawn.lua", script, 17, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt
}

#[test]
fn two_pending_handles_resolve_before_callback_and_deferred_orders_replay() {
    let (mut sim, db) = setup();
    let record_setup = GameSetup {
        seed: 17,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: (0..=1)
            .map(|n| PlayerSetup {
                id: PlayerId(n),
                team: TeamId(n),
                race: "fx".into(),
                control: Control::Idle,
            })
            .collect(),
        options: GameOptions::default(),
    };
    let mut recorder = Recorder::with_interval(&record_setup, 1);
    let script = r#"
        a = Entity.add('fx_cruiser', 0, Vector(1000, 0, 0))
        b = Entity.add('fx_cruiser', 1, Vector(2000, 0, 0))
        before = { a.valid, a.pending, a.id, a.position.x, b.valid, b.pending, b.id }
        a:giveOrder(Order.Go, Vector(1100, 0, 0))
        b:giveOrder(Order.Stop)
        MMM.register(function()
            seen = { a.id, b.id, a.pending, b.pending,
                a == EntityFinder():findOne({ odf='fx_cruiser', center=Vector(1000,0,0), radius=20 }) }
        end)
    "#;
    let mut rt = runtime(&sim, db.clone(), script);
    let initial: (bool, bool, bool, f64, bool, bool, bool) = rt
        .eval("return before[1], before[2], before[3] == nil, before[4], before[5], before[6], before[7] == nil")
        .unwrap();
    assert_eq!(initial, (true, true, true, 1000.0, true, true, true));
    let first = rt.take_commands();
    assert_eq!(first.len(), 2);
    let requests: Vec<_> = first
        .iter()
        .map(|c| match &c.kind {
            CommandKind::Edit(Edit::SpawnRequest { request, .. }) if c.player == PlayerId::SCRIPT => *request,
            other => panic!("pending action escaped before receipt: {other:?}"),
        })
        .collect();
    assert_eq!(requests, [1, 2]);
    assert!(sim.view().units.is_empty());

    let out = sim.step(&first);
    let replay_out = recorder.step(&first);
    assert_eq!(out.events, replay_out.events);
    let ids: Vec<_> = requests
        .iter()
        .map(|&request| {
            out.events
                .iter()
                .find_map(|e| match e {
                    SimEvent::ScriptSpawned { request: r, id } if *r == request => Some(*id),
                    _ => None,
                })
                .expect("real spawn receipt")
        })
        .collect();
    assert!(ids.iter().all(|id| *id != EntityId::NONE));
    let mut deferred = Vec::new();
    rt.think(&out.view, &out.events, &mut deferred);
    let seen: (u32, u32, bool, bool, bool) = rt.eval("return seen[1], seen[2], seen[3], seen[4], seen[5]").unwrap();
    assert_eq!(seen, (ids[0].0, ids[1].0, false, false, true));
    assert_eq!(deferred.len(), 2);
    assert_eq!(
        deferred[0].kind,
        CommandKind::ScriptOrder(Order::Move {
            units: vec![ids[0]],
            to: Vec3::from_f32([1100.0, 0.0, 0.0]),
            queue: false,
            mode: None
        })
    );
    assert_eq!(
        deferred[1].kind,
        CommandKind::ScriptOrder(Order::Stop { units: vec![ids[1]] })
    );
    assert_eq!((deferred[0].player, deferred[1].player), (PlayerId(0), PlayerId(1)));
    let out = sim.step(&deferred);
    assert_eq!(out.events, recorder.step(&deferred).events);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    let bytes = recorder.finish().encode();
    let playback = Replay::decode(&bytes).unwrap().play(db).unwrap();
    assert_eq!(sim.digest(), playback.digest());
}

#[test]
fn rejected_spawn_and_same_tick_death_drop_buffered_actions() {
    let (_, db) = setup();
    let mut no_content = Sim::new(17);
    let mut rt = runtime(
        &no_content,
        db.clone(),
        "h=Entity.add('fx_cruiser',0,Vector(0,0,0)); h:giveOrder(Order.Stop)",
    );
    let first = rt.take_commands();
    assert_eq!(first.len(), 1);
    let out = no_content.step(&first);
    assert!(out.events.iter().any(|e| matches!(
        e,
        SimEvent::Rejected {
            player: PlayerId::SCRIPT,
            ..
        }
    )));
    let mut deferred = Vec::new();
    rt.think(&out.view, &out.events, &mut deferred);
    assert!(deferred.is_empty());
    let state: (bool, bool, bool) = rt.eval("return h.valid, h.pending, h.id == nil").unwrap();
    assert_eq!(state, (false, false, true));

    let (mut sim, db) = setup();
    let mut rt = runtime(
        &sim,
        db,
        "h=Entity.add('fx_cruiser',0,Vector(0,0,0)); h.invincible=true; h:giveOrder(Order.Stop)",
    );
    let mut commands = rt.take_commands();
    // Empty-map fixture allocates ID 1 for this first spawn; only the test
    // predicts it so the same batch can destroy the new unit after receipt.
    commands.push(Command {
        player: PlayerId::SCRIPT,
        seq: commands[0].seq + 1,
        kind: CommandKind::Edit(Edit::Kill(EntityId(1))),
    });
    let out = sim.step(&commands);
    assert!(
        out.events
            .iter()
            .any(|e| matches!(e, SimEvent::ScriptSpawned { id: EntityId(1), .. }))
    );
    assert!(out.view.unit(EntityId(1)).is_none());
    let mut deferred = Vec::new();
    rt.think(&out.view, &out.events, &mut deferred);
    assert!(deferred.is_empty());
    let state: (bool, bool, u32) = rt.eval("return h.valid, h.pending, h.id").unwrap();
    assert_eq!(state, (false, false, 1));
}

#[test]
fn pending_destroyed_monitors_keep_handle_identity_across_receipts() {
    let (mut sim, db) = setup();
    let unrelated = sim
        .spawn_def(
            db.key("fx_cruiser").unwrap(),
            PlayerId(0),
            Vec3::from_f32([3000.0, 0.0, 0.0]),
            (sta_core::Fixed::ZERO, sta_core::Fixed::ONE),
        )
        .unwrap();
    let mut rt = runtime(
        &sim,
        db,
        r#"
        FIRED_A, FIRED_B = 0, 0
        a = Entity.add('fx_cruiser', 0, Vector(1000, 0, 0))
        b = Entity.add('fx_cruiser', 1, Vector(2000, 0, 0))
        "#,
    );
    let mut first = rt.take_commands();
    assert_eq!(first.len(), 2);
    assert!(matches!(
        first[0].kind,
        CommandKind::Edit(Edit::SpawnRequest { request: 1, .. })
    ));
    assert!(matches!(
        first[1].kind,
        CommandKind::Edit(Edit::SpawnRequest { request: 2, .. })
    ));
    // Register after drain so both handles are submitted, but unresolved.
    rt.eval::<()>(
        r#"
        Monitor():hook(Monitor.Destroyed, a, function(dead)
          FIRED_A = FIRED_A + 1; DEAD_A = dead.id; VALID_A = dead.valid
        end)
        Monitor.destroyed(b, function(dead)
          FIRED_B = FIRED_B + 1; DEAD_B = dead.id; VALID_B = dead.valid
        end)
        EntityFinder():findOne({ player=0 }):remove()
        "#,
    )
    .unwrap();
    let mut unrelated_death = rt.take_commands();
    assert_eq!(unrelated_death.len(), 1);
    assert_eq!(
        unrelated_death[0].kind,
        CommandKind::Edit(Edit::Remove(unrelated))
    );
    first.append(&mut unrelated_death);

    let out = sim.step(&first);
    let ids: Vec<_> = [1, 2]
        .into_iter()
        .map(|request| {
            out.events
                .iter()
                .find_map(|event| match event {
                    SimEvent::ScriptSpawned { request: got, id } if *got == request => Some(*id),
                    _ => None,
                })
                .expect("spawn receipt")
        })
        .collect();
    assert!(
        out.events
            .iter()
            .any(|event| matches!(event, SimEvent::Destroyed { id, .. } if *id == unrelated))
    );
    let mut commands = Vec::new();
    rt.think(&out.view, &out.events, &mut commands);
    assert_eq!(
        rt.eval::<(i64, i64)>("return FIRED_A, FIRED_B").unwrap(),
        (0, 0)
    );
    assert_eq!(
        rt.eval::<(u32, u32)>("return a.id, b.id").unwrap(),
        (ids[0].0, ids[1].0)
    );

    rt.eval::<()>("a:remove()").unwrap();
    let commands = rt.take_commands();
    let out = sim.step(&commands);
    rt.think(&out.view, &out.events, &mut Vec::new());
    assert_eq!(
        rt.eval::<(i64, i64, u32, bool)>("return FIRED_A, FIRED_B, DEAD_A, VALID_A")
            .unwrap(),
        (1, 0, ids[0].0, false)
    );

    rt.eval::<()>("b:remove()").unwrap();
    let commands = rt.take_commands();
    let out = sim.step(&commands);
    rt.think(&out.view, &out.events, &mut Vec::new());
    assert_eq!(
        rt.eval::<(i64, u32, bool, bool)>("return FIRED_B, DEAD_B, VALID_B, b.pending")
            .unwrap(),
        (1, ids[1].0, false, false)
    );
    assert_eq!(rt.eval::<i64>("return FIRED_A").unwrap(), 1);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn pending_destroyed_monitor_fires_for_same_batch_spawn_and_death() {
    let (mut sim, db) = setup();
    let mut rt = runtime(
        &sim,
        db,
        r#"
        FIRED = 0
        h = Entity.add('fx_cruiser', 0, Vector(0, 0, 0))
        Monitor.destroyed(h, function(dead)
          FIRED = FIRED + 1; DEAD_ID = dead.id; DEAD_VALID = dead.valid
        end)
        "#,
    );
    let mut commands = rt.take_commands();
    assert_eq!(commands.len(), 1);
    // The empty-map fixture allocates the first entity ID as 1.
    commands.push(Command {
        player: PlayerId::SCRIPT,
        seq: commands[0].seq + 1,
        kind: CommandKind::Edit(Edit::Kill(EntityId(1))),
    });
    let out = sim.step(&commands);
    let actual_id = out
        .events
        .iter()
        .find_map(|event| match event {
            SimEvent::ScriptSpawned { request: 1, id } => Some(*id),
            _ => None,
        })
        .expect("spawn receipt");
    assert_eq!(actual_id, EntityId(1));
    assert!(
        out.events
            .iter()
            .any(|event| matches!(event, SimEvent::Destroyed { id, .. } if *id == actual_id))
    );
    assert!(out.view.unit(actual_id).is_none());

    rt.think(&out.view, &out.events, &mut Vec::new());
    assert_eq!(rt.eval::<i64>("return FIRED").unwrap(), 1);
    assert_eq!(rt.eval::<u32>("return h.id").unwrap(), actual_id.0);
    assert!(!rt.eval::<bool>("return h.pending or h.valid").unwrap());
    assert_eq!(
        rt.eval::<(u32, bool)>("return DEAD_ID, DEAD_VALID")
            .unwrap(),
        (actual_id.0, false)
    );
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn resolved_pending_destroyed_monitor_uses_missing_view_fallback() {
    let (mut sim, db) = setup();
    let mut rt = runtime(
        &sim,
        db,
        r#"
        FIRED = 0
        h = Entity.add('fx_cruiser', 0, Vector(0, 0, 0))
        Monitor.destroyed(h, function(dead)
          FIRED = FIRED + 1; DEAD_ID = dead.id; DEAD_VALID = dead.valid
        end)
        "#,
    );
    let commands = rt.take_commands();
    let out = sim.step(&commands);
    let actual_id = out
        .events
        .iter()
        .find_map(|event| match event {
            SimEvent::ScriptSpawned { request: 1, id } => Some(*id),
            _ => None,
        })
        .expect("spawn receipt");
    rt.think(&out.view, &out.events, &mut Vec::new());
    assert_eq!(rt.eval::<i64>("return FIRED").unwrap(), 0);

    // Simulate a later authoritative view that omits the unit but carries no
    // Destroyed event; the existing seen-alive fallback should fire once.
    let mut missing = (*out.view).clone();
    missing.units.retain(|unit| unit.id != actual_id);
    missing.tick += 1;
    rt.think(&missing, &[], &mut Vec::new());
    assert_eq!(rt.eval::<i64>("return FIRED").unwrap(), 1);
    assert_eq!(
        rt.eval::<(u32, bool)>("return DEAD_ID, DEAD_VALID")
            .unwrap(),
        (actual_id.0, false)
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn stopped_pending_destroyed_monitor_stays_disabled_after_receipt() {
    for cancellation in ["M:stop()", "M:unhook()", "Monitor.stopAll()"] {
        let (mut sim, db) = setup();
        let script = format!(
            r#"
            FIRED = 0
            h = Entity.add('fx_cruiser', 0, Vector(0, 0, 0))
            M = Monitor()
            M:hook(Monitor.Destroyed, h, function() FIRED = FIRED + 1 end)
            {cancellation}
            "#
        );
        let mut rt = runtime(&sim, db, &script);
        let spawn = rt.take_commands();
        let out = sim.step(&spawn);
        let actual_id = out
            .events
            .iter()
            .find_map(|event| match event {
                SimEvent::ScriptSpawned { request: 1, id } => Some(*id),
                _ => None,
            })
            .expect("spawn receipt");
        rt.think(&out.view, &out.events, &mut Vec::new());
        assert_eq!(
            rt.eval::<(i64, u32, String)>("return FIRED, h.id, M.state")
                .unwrap(),
            (0, actual_id.0, "Stopped".into()),
            "cancellation: {cancellation}"
        );

        rt.eval::<()>("h:remove()").unwrap();
        let commands = rt.take_commands();
        let out = sim.step(&commands);
        rt.think(&out.view, &out.events, &mut Vec::new());
        assert_eq!(rt.eval::<i64>("return FIRED").unwrap(), 0, "cancellation: {cancellation}");
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    }
}

#[test]
fn failed_pending_destroyed_monitors_disable_without_firing() {
    let verify_unresolved = |events: Vec<SimEvent>| {
        let (sim, db) = setup();
        let mut rt = runtime(
            &sim,
            db,
            r#"
            FIRED = 0
            h = Entity.add('fx_cruiser', 0, Vector(0, 0, 0))
            M = Monitor.destroyed(h, function() FIRED = FIRED + 1 end)
            "#,
        );
        let commands = rt.take_commands();
        assert_eq!(commands.len(), 1);
        let mut later = (*sim.view()).clone();
        later.tick += 1;
        rt.think(&later, &events, &mut Vec::new());
        assert_eq!(
            rt.eval::<(i64, bool, bool, String)>("return FIRED, h.pending, h.id == nil, M.state")
                .unwrap(),
            (0, false, true, "Stopped".into())
        );
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    };

    // No receipt by the following view is a failed spawn request.
    verify_unresolved(Vec::new());
    // Duplicate receipts for one request are conflicting and fail closed.
    verify_unresolved(vec![
        SimEvent::ScriptSpawned {
            request: 1,
            id: EntityId(9),
        },
        SimEvent::ScriptSpawned {
            request: 1,
            id: EntityId(10),
        },
    ]);

    // A real host rejection also disables a waiting hook without calling it.
    let (_, db) = setup();
    let mut no_content = Sim::new(17);
    let mut rt = runtime(
        &no_content,
        db,
        r#"
        FIRED = 0
        h = Entity.add('fx_cruiser', 0, Vector(0, 0, 0))
        M = Monitor.destroyed(h, function() FIRED = FIRED + 1 end)
        "#,
    );
    let commands = rt.take_commands();
    let out = no_content.step(&commands);
    assert!(out.events.iter().any(|event| matches!(
        event,
        SimEvent::Rejected {
            player: PlayerId::SCRIPT,
            ..
        }
    )));
    rt.think(&out.view, &out.events, &mut Vec::new());
    assert_eq!(
        rt.eval::<(i64, bool, bool, String)>("return FIRED, h.pending, h.id == nil, M.state")
            .unwrap(),
        (0, false, true, "Stopped".into())
    );
    rt.eval::<()>("late = Monitor.destroyed(h, function() FIRED = FIRED + 1 end)")
        .unwrap();
    assert_eq!(
        rt.unsupported()
            .iter()
            .filter(|(name, _)| name == "Monitor:hook Destroyed")
            .count(),
        1
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn unsolicited_and_conflicting_receipts_fail_closed() {
    let (sim, db) = setup();
    let mut c = Ctx::new(
        MissionConfig {
            content: Some(db.clone()),
            view: Some((*sim.view()).clone()),
            ..MissionConfig::default()
        },
        17,
    );
    let a = queue_spawn(&mut c, db.key("fx_cruiser").unwrap(), PlayerId(0), Vec3::ZERO).unwrap();
    c.view.tick = 1;
    c.events = vec![SimEvent::ScriptSpawned {
        request: 1,
        id: EntityId(9),
    }];
    process(&mut c);
    assert!(a.pending(), "queued request must not consume a receipt before drain");
    assert_eq!(c.spawns.outstanding.len(), 1);
    assert_eq!(c.unsupported.get("Entity.add: unexpected spawn receipt"), Some(&1));

    let submitted = drain(&mut c);
    assert_eq!(submitted.len(), 1);
    c.view.tick = 2;
    c.events = vec![
        SimEvent::ScriptSpawned {
            request: 1,
            id: EntityId(9),
        },
        SimEvent::ScriptSpawned {
            request: 1,
            id: EntityId(10),
        },
    ];
    process(&mut c);
    assert!(!a.pending() && a.id().is_none());
    assert!(c.spawns.outstanding.is_empty());
    assert_eq!(
        c.unsupported.get("Entity.add: missing or conflicting spawn receipt"),
        Some(&1)
    );

    let b = queue_spawn(&mut c, db.key("fx_cruiser").unwrap(), PlayerId(0), Vec3::ZERO).unwrap();
    let d = queue_spawn(&mut c, db.key("fx_cruiser").unwrap(), PlayerId(0), Vec3::ZERO).unwrap();
    drain(&mut c);
    c.view.tick = 3;
    c.events = vec![
        SimEvent::ScriptSpawned {
            request: 2,
            id: EntityId(11),
        },
        SimEvent::ScriptSpawned {
            request: 3,
            id: EntityId(11),
        },
    ];
    process(&mut c);
    assert!(b.id().is_none() && d.id().is_none());
    assert!(!b.pending() && !d.pending());
}

#[test]
fn token_and_sequence_exhaustion_leave_no_partial_spawn() {
    let (sim, db) = setup();
    let key = db.key("fx_cruiser").unwrap();
    let make = || {
        Ctx::new(
            MissionConfig {
                content: Some(db.clone()),
                view: Some((*sim.view()).clone()),
                ..MissionConfig::default()
            },
            17,
        )
    };
    let mut c = make();
    c.spawns.next = u64::MAX;
    assert!(matches!(
        queue_spawn(&mut c, key, PlayerId(0), Vec3::ZERO),
        Err("spawn request ids exhausted")
    ));
    assert!(c.commands.is_empty() && c.spawns.outstanding.is_empty());
    assert_eq!(c.spawns.next, u64::MAX);

    let mut c = make();
    c.seq.insert(PlayerId::SCRIPT, u32::MAX);
    assert!(matches!(
        queue_spawn(&mut c, key, PlayerId(0), Vec3::ZERO),
        Err("command sequence exhausted")
    ));
    assert!(c.commands.is_empty() && c.spawns.outstanding.is_empty());
    assert_eq!(c.spawns.next, 0);
    assert_eq!(c.seq.get(&PlayerId::SCRIPT), Some(&u32::MAX));
}

#[test]
fn malformed_add_calls_do_not_queue_and_position_lookup_can_reenter_finder() {
    let (sim, db) = setup();
    let mut rt = runtime(&sim, db, "");
    for script in [
        "Entity.add('fx_cruiser', 0)",
        "Entity.add('fx_cruiser', 8, Vector(0,0,0))",
        "Entity.add('fx_cruiser', 0.5, Vector(0,0,0))",
        "Entity.add('fx_cruiser', 0, Vector(0/0,0,0))",
        "Entity.add('fx_cruiser', 0, Vector(2147483648,0,0))",
        "Entity.add('fx_cruiser', 0, {x=0,y='invalid',z=0})",
    ] {
        assert!(rt.eval::<()>(script).is_err(), "{script}");
        assert!(rt.take_commands().is_empty(), "{script} queued a command");
    }
    // An ODF the engine does not find: nil, nothing queued, reported (Roots, read from the
    // executable, static).
    assert!(rt.eval::<bool>("return Entity.add('missing_odf', 0, Vector(0,0,0)) == nil").unwrap());
    assert!(rt.take_commands().is_empty());
    assert_eq!(rt.unsupported(), vec![("Entity.add: ODF 'missing_odf' not found".to_owned(), 1)]);
    rt.eval::<()>("local p=setmetatable({x=50,z=0},{__index=function(_,k) EntityFinder():findOne('fx_cruiser'); return 0 end}); h=Entity.add('fx_cruiser',0,p)").unwrap();
    assert_eq!(rt.take_commands().len(), 1);
}

#[test]
fn existing_actor_keeps_attack_then_stop_order_while_waiting_for_a_pending_target() {
    let (mut sim, db) = setup();
    let hero = sim
        .spawn_def(
            db.key("fx_cruiser").unwrap(),
            PlayerId(0),
            Vec3::ZERO,
            (sta_core::Fixed::ZERO, sta_core::Fixed::ONE),
        )
        .unwrap();
    let mut rt = runtime(
        &sim,
        db,
        r#"
        target = Entity.add('fx_cruiser.odf', Player(1), Vector(3000, 0, 0))
        local actor = EntityFinder():findOne({ player=0 })
        actor:giveOrder(GameObject.Order.Attack, target)
        actor:giveOrder(GameObject.Order.Stop)
    "#,
    );
    let first = rt.take_commands();
    assert_eq!(first.len(), 1);
    assert!(matches!(first[0].kind, CommandKind::Edit(Edit::SpawnRequest { .. })));
    let output = sim.step(&first);
    let mut commands = Vec::new();
    rt.think(&output.view, &output.events, &mut commands);
    let id = EntityId(rt.eval::<u32>("return target.id").unwrap());
    assert_ne!(id, EntityId::NONE);
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[0].player, PlayerId(0));
    assert_eq!(
        commands[0].kind,
        CommandKind::ScriptOrder(Order::Attack {
            units: vec![hero],
            target: id
        })
    );
    assert_eq!(commands[1].player, PlayerId(0));
    assert_eq!(commands[1].kind, CommandKind::ScriptOrder(Order::Stop { units: vec![hero] }));
    let output = sim.step(&commands);
    assert!(!output.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert!(
        sim.unit(hero).unwrap().target.is_none(),
        "the later Stop must remain effective"
    );
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn pending_edits_use_allocated_ids_and_keep_no_actions_after_their_first_dispatch() {
    let (mut sim, db) = setup();
    let mut rt = runtime(
        &sim,
        db,
        r#"
        survivor = Entity.add('fx_cruiser', 0, Vector(2000, 0, 0))
        survivor.invincible = true
        survivor.hull = survivor.hull / 2
        removed = Entity.add('fx_cruiser', 1, Vector(-2000, 0, 0))
        removed:remove()
    "#,
    );
    let first = rt.take_commands();
    assert_eq!(first.len(), 2);
    assert!(
        first
            .iter()
            .all(|c| matches!(c.kind, CommandKind::Edit(Edit::SpawnRequest { .. })))
    );
    let output = sim.step(&first);
    let mut edits = Vec::new();
    rt.think(&output.view, &output.events, &mut edits);
    let (survivor, removed): (u32, u32) = rt.eval("return survivor.id, removed.id").unwrap();
    let (survivor, removed) = (EntityId(survivor), EntityId(removed));
    assert_eq!(edits.len(), 3);
    assert!(edits.iter().all(|c| c.player == PlayerId::SCRIPT));
    assert_eq!(edits[0].kind, CommandKind::Edit(Edit::Immortal(survivor, true)));
    assert_eq!(
        edits[1].kind,
        CommandKind::Edit(Edit::HullValue(
            survivor,
            output.view.unit(survivor).unwrap().hull[1] / sta_core::Fixed::from_int(2),
        )),
        "`hull` is a fraction: half of the maximum, through the engine's hit-point setter",
    );
    assert_eq!(edits[2].kind, CommandKind::Edit(Edit::Remove(removed)));
    let output = sim.step(&edits);
    let unit = output.view.unit(survivor).unwrap();
    assert!(unit.flags.contains(sta_sim::view::UnitFlags::IMMORTAL));
    assert_eq!(unit.hull[0], unit.hull[1], "an invincible unit ignores a lower hit-point value");
    assert!(output.view.unit(removed).is_none());
    assert!(!output.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    let mut later = Vec::new();
    rt.think(&output.view, &output.events, &mut later);
    assert!(later.is_empty());
    assert!(!rt.eval::<bool>("return removed.valid or removed.pending").unwrap());
}

#[test]
fn a_unit_replaced_by_remove_and_add_keeps_its_map_label() {
    let (mut sim, db) = setup();
    let mut first = runtime(&sim, db.clone(), "Entity.add('fx_cruiser', 0, Vector(1000, 0, 0))");
    let out = sim.step(&first.take_commands());
    let old = out.events.iter().find_map(|e| if let SimEvent::ScriptSpawned { id, .. } = e { Some(*id) } else { None }).expect("spawned");

    let cfg = MissionConfig {
        content: Some(db),
        view: Some((*out.view).clone()),
        labels: [(old, "Flagship".to_owned())].into_iter().collect(),
        ..MissionConfig::default()
    };
    let mut rt = MissionRuntime::from_source_with(
        "replace.lua",
        r#"
        done = false
        MMM.register(function()
            if done then return end
            done = true
            local f = EntityFinder():findOne({ label = 'Flagship' })
            local odf, owner, pos = f.odf, f.player.number, f.position
            Entity.remove(f)
            Entity.add(odf, owner, pos)
            -- another def at the same place does not take the label
            Entity.add('fx_frigate', owner, pos)
        end)
        "#,
        17,
        cfg,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let mut commands = Vec::new();
    rt.think(&out.view, &out.events, &mut commands);
    let out = sim.step(&commands);
    let new: Vec<EntityId> = out.events.iter().filter_map(|e| if let SimEvent::ScriptSpawned { id, .. } = e { Some(*id) } else { None }).collect();
    assert_eq!(new.len(), 2, "{:?}", out.events);
    rt.think(&out.view, &out.events, &mut Vec::new());
    let found: Option<u32> = rt.eval("local f = EntityFinder():findOne({ label = 'Flagship' }) return f and f.id").unwrap();
    assert_eq!(found, Some(new[0].0), "the cruiser that replaced it carries the label");
    let other: Option<String> = rt.eval("local e = EntityFinder():findOne({ odf = 'fx_frigate' }) return e and e.label").unwrap();
    assert_eq!(other, None);
}

/// A script's spawn of a class with a `label` carries that label; the finder finds it by it
/// (read from the executables, static; invented names).
#[test]
fn a_spawn_without_a_label_takes_its_class_label() {
    let base = fake::db();
    let mut b = ContentDb::builder().features(base.features().clone());
    for unit in base.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_cruiser" {
            unit.stats.label = Some("FixtureHero".into());
        }
        b = b.unit(unit);
    }
    for weapon in base.weapons() {
        b = b.weapon(weapon.clone());
    }
    let db = Arc::new(b.build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 17, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default(),
    });
    let mut rt = runtime(&sim, db, "hero = Entity.add('fx_cruiser', 0, Vector(1000, 0, 0))\nother = Entity.add('fx_frigate', 0, Vector(0, 0, 0))");
    assert_eq!(rt.eval::<Option<String>>("return hero.label").unwrap().as_deref(), Some("FixtureHero"), "pending");
    let out = sim.step(&rt.take_commands());
    rt.think(&out.view, &out.events, &mut Vec::new());
    let hero: u32 = rt.eval("return hero.id").unwrap();
    let found: Option<u32> = rt.eval("local f = EntityFinder():findOne({ label = 'FixtureHero' }) return f and f.id").unwrap();
    assert_eq!(found, Some(hero));
    assert_eq!(rt.eval::<Option<String>>("return other.label").unwrap(), None, "a class without a label gives none");
}

#[test]
fn the_finder_sees_a_spawn_at_once_and_no_longer_sees_a_removed_unit() {
    let (mut sim, db) = setup();
    let mut first = runtime(&sim, db.clone(), "Entity.add('fx_cruiser', 0, Vector(1000, 0, 0))");
    let out = sim.step(&first.take_commands());
    let old = out.events.iter().find_map(|e| if let SimEvent::ScriptSpawned { id, .. } = e { Some(*id) } else { None }).expect("spawned");
    let cfg = MissionConfig { content: Some(db), view: Some((*out.view).clone()), labels: [(old, "Flagship".to_owned())].into_iter().collect(), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with(
        "finder.lua",
        r#"
        done = false
        MMM.register(function()
            if done then return end
            done = true
            local before = EntityFinder():find({ odf = 'fx_cruiser' })
            local f = before[1]
            Entity.remove(f)
            Entity.add('fx_cruiser', 0, f.position)
            Entity.add('fx_frigate', 1, Vector(5, 0, 5))
            local after = EntityFinder():find({ odf = 'fx_cruiser' })
            local fr = EntityFinder(function(e) return e:isType(Entity.Type.Craft) and e.player.number == 1 end):findOne()
            seen = { #before, #after, after[1].pending, after[1].label, fr ~= nil and fr.pending }
            -- an edit on the pending handle waits for its receipt, it does not raise
            fr.hull = 50
        end)
        "#,
        17,
        cfg,
    );
    let mut commands = Vec::new();
    rt.think(&out.view, &out.events, &mut commands);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let seen: (u32, u32, bool, String, bool) = rt.eval("return seen[1], seen[2], seen[3], seen[4], seen[5]").unwrap();
    assert_eq!(seen, (1, 1, true, "Flagship".to_owned(), true), "the old one is gone to the finder, its replacement is found");
}

#[test]
fn only_entity_remove_is_listed_as_a_removal_a_hull_edit_to_zero_is_not() {
    let (mut sim, db) = setup();
    let mut first = runtime(&sim, db.clone(), "Entity.add('fx_cruiser', 0, Vector(1000, 0, 0)) Entity.add('fx_frigate', 0, Vector(2000, 0, 0))");
    let out = sim.step(&first.take_commands());
    let ids: Vec<EntityId> = out.events.iter().filter_map(|e| if let SimEvent::ScriptSpawned { id, .. } = e { Some(*id) } else { None }).collect();
    assert_eq!(ids.len(), 2);
    let cfg = MissionConfig { content: Some(db), view: Some((*out.view).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with(
        "removed.lua",
        r#"
        done = false
        MMM.register(function()
            if done then return end
            done = true
            local c = EntityFinder():findOne({ odf = 'fx_cruiser' })
            local f = EntityFinder():findOne({ odf = 'fx_frigate' })
            Entity.remove(c)
            f.hull = 0
        end)
        "#,
        17,
        cfg,
    );
    rt.think(&out.view, &out.events, &mut Vec::new());
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert_eq!(rt.take_removed(), vec![ids[0]], "the removal call is listed, the hull edit is not");
    assert!(rt.take_removed().is_empty(), "taken once");
}

#[test]
fn a_unit_that_is_already_dead_is_not_listed_when_the_script_removes_it() {
    let (mut sim, db) = setup();
    let mut first = runtime(&sim, db.clone(), "Entity.add('fx_cruiser', 0, Vector(1000, 0, 0))");
    let out = sim.step(&first.take_commands());
    let id = out.events.iter().find_map(|e| if let SimEvent::ScriptSpawned { id, .. } = e { Some(*id) } else { None }).expect("spawned");
    let cfg = MissionConfig { content: Some(db), view: Some((*out.view).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("dead.lua", "kept = nil\nMMM.register(function() if not kept then kept = EntityFinder():findOne({ odf = 'fx_cruiser' }) end end)\n", 17, cfg);
    rt.think(&out.view, &out.events, &mut Vec::new());
    // The unit dies on its own tick; the script then removes it in the think after that tick.
    let out = sim.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::Kill(id)) }]);
    rt.think(&out.view, &out.events, &mut Vec::new());
    rt.eval::<()>("Entity.remove(kept)").ok();
    assert!(rt.take_removed().is_empty(), "its real death effect is kept");
}
