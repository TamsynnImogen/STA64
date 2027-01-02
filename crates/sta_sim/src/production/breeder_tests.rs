//! Synthetic gameplay through the same build command used by the HUD and AI.
use crate::command::{Command, CommandKind, Edit, Order};
use crate::replay::{Recorder, Replay};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{ContentKey, EntityId, Fixed, PlayerId, Sim, SimEvent, TeamId, Vec3, WorldSource};
use sta_content::{ContentDb, DefRef, MapDef, MoveStats, Profile, UnitDef, def::BreederDef};
use std::sync::Arc;

const OWNER: PlayerId = PlayerId(0);
const OTHER: PlayerId = PlayerId(1);
fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}
fn pos(z: i32) -> Vec3 {
    Vec3 {
        z: n(z),
        ..Vec3::ZERO
    }
}

fn setup(control: Control) -> GameSetup {
    fixture(control, false)
}

fn fixture(control: Control, capped: bool) -> GameSetup {
    let policy = BreederDef {
        producer: false,
        mother_radius: n(500),
        consume_radius: n(75),
        seed: None,
        result: None,
        produces: None,
    };
    let mut mother = UnitDef::new("fixture_mother", "shipyard");
    mother.hull = n(100);
    mother.breeder_mother = true;
    mother.breeder = Some(policy.clone());
    let mut virgin = UnitDef::new("fixture_virgin", "shipyard");
    virgin.hull = n(100);
    virgin.breeder = Some(BreederDef {
        producer: true,
        ..policy.clone()
    });
    virgin.build.list = vec![
        DefRef::new("fixture_product"),
        DefRef::new("fixture_invalid"),
    ];
    let mut seed = UnitDef::new("fixture_seed", "craft");
    seed.hull = n(100);
    seed.movement = MoveStats::from_f32(140., 1., 1., 1., 0.2);
    let mut product = seed.clone();
    product.odf = "fixture_product".into();
    product.build.cost = vec![n(9)];
    product.build.ticks = 17;
    if capped {
        product.fleet_cap = Some(Arc::new(sta_content::CapacityList {
            name: "fixture_limit".into(),
            max: 1,
            count_constructions: true,
            members: vec![("fixture_product".into(), 1)],
            ..Default::default()
        }));
    }
    product.breeder = Some(BreederDef {
        seed: Some(DefRef::new("fixture_seed")),
        result: Some(DefRef::new("fixture_committed")),
        ..policy.clone()
    });
    let mut invalid = product.clone();
    invalid.odf = "fixture_invalid".into(); // The committed producer names a different target.
    let mut committed = virgin.clone();
    committed.odf = "fixture_committed".into();
    committed.build.list.clear();
    committed.breeder = Some(BreederDef {
        producer: true,
        produces: Some(DefRef::new("fixture_product")),
        ..policy
    });
    let content = ContentDb::builder()
        .profile(Profile::Fo4)
        .features(Profile::Fo4.features())
        .unit(mother)
        .unit(virgin)
        .unit(seed)
        .unit(product)
        .unit(invalid)
        .unit(committed)
        .build()
        .unwrap();
    let content = if capped {
        content.with_tech_tree(
            sta_content::TechTree::parse("fixture.tt", "fixture_product 0\nfixture_committed 0\n")
                .0,
        )
    } else {
        content
    };
    let seat = |id: PlayerId, control| PlayerSetup {
        id,
        team: TeamId(id.0),
        race: "fixture".into(),
        control,
    };
    GameSetup {
        seed: 14,
        content: Arc::new(content),
        map: Arc::new(MapDef::empty()),
        players: vec![seat(OWNER, control), seat(OTHER, Control::Idle)],
        options: GameOptions::default(),
    }
}
fn edit(seq: u32, edit: Edit) -> Command {
    Command {
        player: PlayerId::BENCH,
        seq,
        kind: CommandKind::Edit(edit),
    }
}
fn spawn(setup: &GameSetup, seq: u32, def: &str, player: PlayerId, z: i32) -> Command {
    edit(
        seq,
        Edit::Spawn {
            odf: setup.content.key(def).unwrap(),
            player,
            pos: pos(z),
            heading: (n(0), n(1)),
        },
    )
}
fn choose(id: EntityId, what: ContentKey) -> Command {
    Command {
        player: OWNER,
        seq: 0,
        kind: CommandKind::Order(Order::Build {
            builder: id,
            what,
            at: None,
        }),
    }
}
fn restore(sim: &Sim) -> Sim {
    let peer = Sim::from_snapshot(&sim.snapshot(), sim.content().cloned()).unwrap();
    assert_eq!(sim.digest(), peer.digest());
    peer
}
fn rejected(events: &[SimEvent]) -> bool {
    events
        .iter()
        .any(|e| matches!(e, SimEvent::Rejected { .. }))
}

#[test]
fn selecting_uses_nearest_eligible_mother_and_loses_or_consumes_one_seed() {
    let setup = setup(Control::Human);
    let mut rec = Recorder::with_interval(&setup, 12);
    rec.step(&[
        spawn(&setup, 0, "fixture_virgin", OWNER, 0),
        spawn(&setup, 1, "fixture_mother", OTHER, 10),
        spawn(&setup, 2, "fixture_mother", OWNER, 600),
        edit(3, Edit::Cargo(OWNER, 0, n(0))),
    ]);
    let virgin = rec.sim().units.iter().next().unwrap().id;
    let what = setup.content.key("fixture_product").unwrap();
    assert!(rejected(&rec.step(&[choose(virgin, what)]).events));
    rec.step(&[
        spawn(&setup, 0, "fixture_mother", OWNER, -200),
        spawn(&setup, 1, "fixture_mother", OWNER, 200),
    ]);
    assert!(rejected(
        &rec.step(&[choose(
            virgin,
            setup.content.key("fixture_invalid").unwrap()
        )])
        .events
    ));
    assert!(!rejected(&rec.step(&[choose(virgin, what)]).events));
    let seed = rec
        .sim()
        .units
        .iter()
        .find(|u| Some(u.def) == setup.content.key("fixture_seed"))
        .unwrap();
    assert!(seed.pos.z < Fixed::ZERO, "equal distances choose lower id");
    let seed = seed.id;
    assert!(rejected(&rec.step(&[choose(virgin, what)]).events));
    assert!(rec.sim().production.queue(virgin).is_empty());
    rec.step(&[edit(0, Edit::Kill(seed))]);
    assert!(rec.sim().production.breeders.waiting_ids().is_empty());
    rec.step(&[choose(virgin, what)]);
    rec.step(&[edit(0, Edit::Team(virgin, OTHER))]);
    let mut altered = restore(rec.sim());
    altered.production.breeders = Default::default();
    assert_ne!(
        rec.sim().digest(),
        altered.digest(),
        "waiting seed identity is authoritative"
    );
    let mut peer = restore(rec.sim());
    let mut committed = None;
    for _ in 0..1100 {
        let out = rec.step(&[]);
        assert_eq!(peer.step(&[]), out);
        committed = out.events.iter().find_map(|e| match e {
            SimEvent::Replaced {
                old,
                new,
                select: true,
            } if *old == virgin => Some(*new),
            _ => None,
        });
        if committed.is_some() {
            break;
        }
    }
    let new = committed.expect("physical seed reaches the replacement radius");
    assert_eq!(rec.sim().unit(new).unwrap().owner, OTHER);
    assert!(
        !rec.sim()
            .units
            .iter()
            .any(|u| Some(u.def) == setup.content.key("fixture_seed"))
    );
    assert!(rec.sim().unit(virgin).is_none());
    let digest = rec.sim().digest();
    assert_eq!(
        Replay::decode(&rec.finish().encode())
            .unwrap()
            .play(setup.content)
            .unwrap()
            .digest(),
        digest
    );
}

#[test]
fn idle_committed_yards_retry_unpaid_jobs_then_charge_once_per_product() {
    for control in [Control::Human, Control::Ai("skirmish".into())] {
        let setup = setup(control);
        let mut rec = Recorder::with_interval(&setup, 10);
        rec.step(&[
            spawn(&setup, 0, "fixture_committed", OWNER, 0),
            edit(1, Edit::Cargo(OWNER, 0, n(0))),
        ]);
        let yard = rec.sim().units.iter().next().unwrap().id;
        let what = setup.content.key("fixture_product").unwrap();
        let cost = rec.sim().view().build_cost(OWNER, &[n(9)])[0];
        assert!(rejected(&rec.step(&[choose(yard, what)]).events));
        let budget = cost + cost;
        let mut peer = restore(rec.sim());
        for t in 0..210 {
            let commands = if t == 0 {
                vec![edit(0, Edit::Cargo(OWNER, 0, budget))]
            } else {
                Vec::new()
            };
            let out = rec.step(&commands);
            assert_eq!(peer.step(&commands), out);
            assert!(rec.sim().production.queue(yard).len() <= 1);
        }
        assert_eq!(rec.sim().units.iter().filter(|u| u.def == what).count(), 2);
        assert_eq!(rec.sim().economy.stock_of(OWNER)[0], Fixed::ZERO);
        assert!(rec.sim().production.queue(yard).is_empty());
        let digest = rec.sim().digest();
        assert_eq!(
            Replay::decode(&rec.finish().encode())
                .unwrap()
                .play(setup.content)
                .unwrap()
                .digest(),
            digest
        );
    }
}

#[test]
fn the_fleet_cap_stops_a_committed_producer_without_debit_and_releases_it_again() {
    let setup = fixture(Control::Human, true);
    let mut sim = Sim::from_setup(&setup);
    sim.step(&[
        spawn(&setup, 0, "fixture_product", OWNER, 700),
        spawn(&setup, 1, "fixture_committed", OWNER, 0),
        edit(2, Edit::Cargo(OWNER, 0, n(25))),
    ]);
    let occupied = sim.units.iter().next().unwrap().id;
    for _ in 0..60 {
        sim.step(&[]);
    }
    assert_eq!(sim.economy.stock_of(OWNER)[0], n(25));
    let what = setup.content.key("fixture_product").unwrap();
    assert_eq!(sim.units.iter().filter(|u| u.def == what).count(), 1);
    sim.step(&[edit(0, Edit::Kill(occupied))]);
    for _ in 0..100 {
        sim.step(&[]);
    }
    assert_eq!(sim.units.iter().filter(|u| u.def == what).count(), 1);
    assert_eq!(sim.economy.stock_of(OWNER)[0], n(16));
}
