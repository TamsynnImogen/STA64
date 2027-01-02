use super::*;
use crate::command::{Command, CommandKind, Edit, Order};
use crate::replay::{Recorder, Replay};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};
use sta_content::{DefRef, LaunchPoint, MapDef, MoveStats, UnitDef};
use sta_core::TeamId;
use std::sync::Arc;

const OWNER: PlayerId = PlayerId(0);
const ENEMY: PlayerId = PlayerId(1);
fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}
fn point(z: i32) -> Vec3 {
    Vec3 { z: n(z), ..Vec3::ZERO }
}

fn setup(control: Control) -> GameSetup {
    let mut hull = UnitDef::new("fixture_hull", "craft");
    hull.hull = n(100);
    hull.movement = MoveStats::from_f32(140., 1., 1., 1., 0.2);
    let mut new = hull.clone();
    new.odf = "fixture_result".into();
    new.build.cost = vec![n(7)];
    new.build.ticks = 175;
    hull.refit_items.push(DefRef::new(&new.odf));
    let mut yard = UnitDef::new("fixture_dock", "shipyard");
    yard.hull = n(500);
    yard.radius = n(20);
    yard.refit_yard = true;
    yard.launch = Some(LaunchPoint {
        offset: (n(0), n(0)),
        height: n(0),
        dir: (n(0), n(1)),
        clear: n(30),
        node: Some("sleeve".into()),
    });
    let content = Arc::new(
        ContentDb::builder()
            .profile(Profile::Fo4)
            .features(Profile::Fo4.features())
            .unit(hull)
            .unit(new)
            .unit(yard)
            .build()
            .unwrap(),
    );
    let seat = |id: PlayerId, control| PlayerSetup {
        id,
        team: TeamId(id.0),
        race: "fx".into(),
        control,
    };
    GameSetup {
        seed: 13,
        map: Arc::new(MapDef::empty()),
        content,
        players: vec![seat(OWNER, control), seat(ENEMY, Control::Idle)],
        options: GameOptions::default(),
    }
}
fn edit(seq: u32, e: Edit) -> Command {
    Command {
        player: PlayerId::BENCH,
        seq,
        kind: CommandKind::Edit(e),
    }
}
fn order(o: Order) -> Command {
    Command {
        player: OWNER,
        seq: 0,
        kind: CommandKind::Order(o),
    }
}
fn start(setup: &GameSetup, z: i32) -> (Recorder, EntityId, EntityId, ContentKey) {
    let mut rec = Recorder::with_interval(setup, 20);
    let spawn = |seq, key, owner, z| {
        edit(
            seq,
            Edit::Spawn {
                odf: setup.content.key(key).unwrap(),
                player: owner,
                pos: point(z),
                heading: (n(0), n(1)),
            },
        )
    };
    rec.step(&[
        spawn(0, "fixture_dock", ENEMY, z + 10),
        spawn(1, "fixture_dock", OWNER, 1200),
        spawn(2, "fixture_dock", OWNER, 0),
        spawn(3, "fixture_hull", OWNER, z),
        edit(4, Edit::Cargo(OWNER, 0, n(40))),
    ]);
    let ids: Vec<_> = rec.sim().units.iter().map(|u| u.id).collect();
    let what = setup.content.key("fixture_result").unwrap();
    rec.step(&[order(Order::Refit { source: ids[3], what })]);
    (rec, ids[3], ids[2], what)
}
fn cash(sim: &Sim) -> Fixed {
    sim.economy.stock_of(OWNER)[0]
}
fn restored(sim: &Sim) -> Sim {
    let saved = Sim::from_snapshot(&sim.snapshot(), sim.content().cloned()).unwrap();
    assert_eq!(saved.digest(), sim.digest());
    saved
}

#[test]
fn approach_payment_name_launch_and_replay_for_human_and_computer() {
    for control in [Control::Human, Control::Ai("skirmish".into())] {
        let setup = setup(control);
        let (mut rec, source, yard, what) = start(&setup, -450);
        assert!(rec.sim().production.queue(yard).is_empty());
        assert!(rec.sim().unit(source).unwrap().target.is_some());
        assert_eq!(cash(rec.sim()), n(40));
        let paid_stock = n(40) - rec.sim().view().build_cost(OWNER, &[n(7)])[0];
        let mut peer = restored(rec.sim());
        let mut docked = false;
        let mut product = None;
        for tick in 0..1800 {
            let commands = if tick == 0 {
                vec![edit(0, Edit::Name(source, "Surveyor".into()))]
            } else {
                Vec::new()
            };
            let output = rec.step(&commands);
            assert_eq!(peer.step(&commands), output);
            if !docked && rec.sim().production.refit_held(source) {
                assert_eq!(cash(rec.sim()), paid_stock);
                assert_eq!(rec.sim().production.queue(yard)[0].0, what);
                peer = restored(rec.sim());
                docked = true;
            }
            product = output.events.iter().find_map(|event| match event {
                SimEvent::Replaced { old, new, select: true } if *old == source => Some(*new),
                _ => None,
            });
            if product.is_some() {
                break;
            }
        }
        let result = product.expect("refit completed");
        assert!(docked && rec.sim().unit(source).is_none() && rec.sim().unit(yard).is_some());
        assert_eq!(rec.sim().unit(result).unwrap().owner, OWNER);
        assert_eq!(rec.sim().carried_craft_name(result).as_deref(), Some("Surveyor"));
        assert_eq!(cash(rec.sim()), paid_stock);
        let digest = rec.sim().digest();
        let replay = Replay::decode(&rec.finish().encode()).unwrap();
        assert_eq!(replay.play(setup.content).unwrap().digest(), digest);
    }
}

#[test]
fn cancellation_refunds_and_yard_loss_obeys_the_normal_queue_rule() {
    for outcome in 0..3 {
        let setup = setup(Control::Human);
        let (mut rec, source, yard, what) = start(&setup, -160);
        for _ in 0..8 {
            rec.step(&[]);
        }
        assert!(rec.sim().production.refit_held(source));
        let mut sim = restored(rec.sim());
        let id = sim.production.queues.get(yard).unwrap()[0].id;
        match outcome {
            0 => {
                sim.step(&[order(Order::StopKeepingQueue { units: vec![source] })]);
            }
            1 => {
                sim.step(&[order(Order::CancelBuild {
                    builder: yard,
                    slot: 0,
                    job: id,
                })]);
            }
            _ => {
                sim.despawn_removed(yard);
                sim.step(&[]);
            }
        }
        let pay_on_queue = setup
            .content
            .unit_features(setup.content.unit(setup.content.key("fixture_dock").unwrap()).unwrap())
            .pay_on_queue;
        assert_eq!(cash(&sim), if outcome == 2 && !pay_on_queue { n(33) } else { n(40) });
        assert!(sim.unit(source).is_some() && sim.production.refits.is_empty());
        assert!(sim.production.queue(yard).is_empty());
        for _ in 0..200 {
            sim.step(&[]);
        }
        assert!(sim.units.iter().all(|u| u.def != what));
        if outcome != 2 {
            sim.step(&[order(Order::Refit { source, what })]);
            assert!(sim.production.refits.contains_key(&source));
        }
    }
}

#[test]
fn unstarted_refit_stays_in_its_own_queue_slot_and_source_loss_cannot_build_an_extra_ship() {
    let setup = setup(Control::Human);
    let mut sim = Sim::from_setup(&setup);
    let yard_key = setup.content.key("fixture_dock").unwrap();
    let source_key = setup.content.key("fixture_hull").unwrap();
    let what = setup.content.key("fixture_result").unwrap();
    let yard = sim.spawn_def(yard_key, OWNER, point(0), (n(0), n(1))).unwrap();
    let source = sim.spawn_def(source_key, OWNER, point(-160), (n(0), n(1))).unwrap();
    sim.step(&[edit(0, Edit::Cargo(OWNER, 0, n(40)))]);
    sim.step(&[order(Order::Build {
        builder: yard,
        what,
        at: None,
    })]);
    sim.step(&[order(Order::Refit { source, what })]);
    let jobs: Vec<_> = sim.production.queues.get(yard).unwrap().iter().map(|i| i.id).collect();
    assert_eq!(jobs.len(), 2);
    assert_ne!(jobs[0], jobs[1]);
    assert!(!sim.production.refit_held(source));
    let mut sim = restored(&sim);
    sim.despawn_removed(source);
    sim.step(&[]);
    assert_eq!(sim.production.queues.get(yard).unwrap()[0].id, jobs[0]);
    assert_eq!(sim.production.queue(yard).len(), 1);
    assert_eq!(cash(&sim), n(33));
    for _ in 0..230 {
        sim.step(&[]);
    }
    assert_eq!(sim.units.iter().filter(|u| u.def == what).count(), 1);
}
