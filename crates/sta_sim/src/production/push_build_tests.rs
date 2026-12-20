use super::*;
use crate::command::{Command, CommandKind, Edit, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};
use sta_content::{ContentDb, DefRef, MapDef, Profile, UnitDef};
use sta_core::TeamId;
use std::sync::Arc;

const OWNER: PlayerId = PlayerId(0);

fn game() -> Sim {
    let mut product = UnitDef::new("push_product", "craft");
    product.hull = Fixed::from_int(100);
    product.build.cost = vec![Fixed::from_int(10)];
    product.build.ticks = 20;

    let mut yard = UnitDef::new("push_yard", "shipyard");
    yard.hull = Fixed::from_int(100);
    yard.build.cost = vec![Fixed::from_int(20)];
    yard.build.ticks = 2;
    yard.build.queue_limit = Some(10);
    yard.build.list = vec![DefRef::new("push_yard")];
    // Slots 0, 3 and 4 of an authored ODF (2 is `null`): the loader types them in order.
    yard.stats.push_build_items = vec!["push_product".into(), "push_product".into(), "missing_class".into()];

    let mut starter = UnitDef::new("push_starter", "shipyard");
    starter.hull = Fixed::from_int(100);
    starter.build.list = vec![DefRef::new("push_yard")];

    let mut features = Profile::Native.features();
    features.pay_on_queue = true;
    let content = Arc::new(ContentDb::builder().profile(Profile::Native).features(features)
        .unit(product).unit(yard).unit(starter).build().unwrap());
    Sim::from_setup(&GameSetup {
        seed: 20,
        map: Arc::new(MapDef::empty()),
        content,
        players: vec![PlayerSetup { id: OWNER, team: TeamId(0), race: "fx".into(), control: Control::Human }],
        options: GameOptions::default(),
    })
}

fn command(player: PlayerId, kind: CommandKind) -> Command {
    Command { player, seq: 0, kind }
}

fn spawn(sim: &mut Sim, name: &str) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(key, OWNER, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn fund(sim: &mut Sim) {
    sim.step(&[command(PlayerId::BENCH, CommandKind::Edit(Edit::Cargo(OWNER, 0, Fixed::from_int(100))))]);
}

#[test]
fn finished_immediate_producer_pushes_indexed_duplicates_with_gaps() {
    let mut sim = game();
    fund(&mut sim);
    let yard = spawn(&mut sim, "push_yard");
    let product = sim.content().unwrap().key("push_product").unwrap();
    assert_eq!(sim.production.queue(yard), vec![(product, 0), (product, 0)]);
    assert_eq!(sim.economy.stock_of(OWNER)[0], Fixed::from_int(80));
}

#[test]
fn normally_completed_producer_receives_push_queue_once() {
    let mut sim = game();
    fund(&mut sim);
    let starter = spawn(&mut sim, "push_starter");
    let yard_def = sim.content().unwrap().key("push_yard").unwrap();
    sim.step(&[command(OWNER, CommandKind::Order(Order::Build { builder: starter, what: yard_def, at: None }))]);
    let mut built_yard = None;
    for _ in 0..4 {
        let out = sim.step(&[]);
        for event in out.events {
            if let SimEvent::Built { builder, id } = event
                && builder == starter
            {
                built_yard = Some(id);
            }
        }
        if built_yard.is_some() { break; }
    }
    let yard = built_yard.expect("yard completed");
    let product = sim.content().unwrap().key("push_product").unwrap();
    assert_eq!(sim.production.queue(yard), vec![(product, 0), (product, 0)]);
    assert_eq!(sim.economy.stock_of(OWNER)[0], Fixed::from_int(60));
}

/// `priorityBuild`: the job goes behind the one in progress; a short queue takes it at the back.
#[test]
fn a_priority_build_goes_straight_behind_the_job_in_progress() {
    let mut product = UnitDef::new("plain", "craft");
    product.hull = Fixed::from_int(100);
    product.build.ticks = 20;
    let mut urgent = product.clone();
    urgent.odf = "urgent".into();
    urgent.fleet_policy.priority_build = true;
    let mut yard = UnitDef::new("yard", "shipyard");
    yard.hull = Fixed::from_int(100);
    yard.build.queue_limit = Some(5);
    let content = Arc::new(ContentDb::builder().profile(Profile::Fo4).unit(product).unit(urgent).unit(yard).build().unwrap());
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 21,
        map: Arc::new(MapDef::empty()),
        content: Arc::clone(&content),
        players: vec![PlayerSetup { id: OWNER, team: TeamId(0), race: "fx".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    let yard = spawn(&mut sim, "yard");
    let (plain, urgent) = (content.key("plain").unwrap(), content.key("urgent").unwrap());
    let build = |what| command(OWNER, CommandKind::Order(Order::Build { builder: yard, what, at: None }));
    let defs = |sim: &Sim| sim.production.queue(yard).into_iter().map(|(def, _)| def).collect::<Vec<_>>();
    sim.step(&[build(plain)]);
    sim.step(&[build(urgent)]);
    assert_eq!(defs(&sim), [plain, urgent], "one job queued: at the back");
    sim.step(&[build(plain)]);
    sim.step(&[build(urgent)]);
    assert_eq!(defs(&sim), [plain, urgent, urgent, plain], "behind the job in progress");
    assert!(sim.production.queue(yard)[0].1 > 0, "the head keeps building");
}

#[test]
fn a_priority_build_goes_first_when_the_head_has_not_started() {
    let item = |id, started| Item { id: BuildQueueId(id), def: ContentKey(id as u32), owner: OWNER, done: 0, started, paid: false, ticks: None };
    let mut waiting = vec![item(1, false), item(2, false)];
    insert_priority(&mut waiting, item(3, false));
    assert_eq!(waiting.iter().map(|i| i.id.0).collect::<Vec<_>>(), [3, 1, 2]);
    let mut running = vec![item(1, true), item(2, false)];
    insert_priority(&mut running, item(3, false));
    assert_eq!(running.iter().map(|i| i.id.0).collect::<Vec<_>>(), [1, 3, 2]);
}

/// `priorityBuild` on a full queue: under the Fleet Operations hooks the job goes in behind the
/// one in progress and the last job is lost (given back its cost when it was paid on queueing);
/// Native refuses it like any job.
#[test]
fn a_priority_build_on_a_full_queue_bumps_the_last_job_under_the_hooks() {
    for (profile, pay_on_queue) in [(Profile::Fo3, false), (Profile::FleetOps4, false), (Profile::Fo4, true), (Profile::Native, false)] {
        let mut product = UnitDef::new("plain", "craft");
        product.hull = Fixed::from_int(100);
        product.build.ticks = 20;
        product.build.cost = vec![Fixed::from_int(10)];
        let mut urgent = product.clone();
        urgent.odf = "urgent".into();
        urgent.fleet_policy.priority_build = true;
        let mut last = product.clone();
        last.odf = "last".into();
        let mut yard = UnitDef::new("yard", "shipyard");
        yard.hull = Fixed::from_int(100);
        yard.build.queue_limit = Some(3);
        let mut features = profile.features();
        features.pay_on_queue = pay_on_queue;
        let content = Arc::new(ContentDb::builder().profile(profile).features(features)
            .unit(product).unit(urgent).unit(last).unit(yard).build().unwrap());
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 21,
            map: Arc::new(MapDef::empty()),
            content: Arc::clone(&content),
            players: vec![PlayerSetup { id: OWNER, team: TeamId(0), race: "fx".into(), control: Control::Human }],
            options: GameOptions::default(),
        });
        sim.economy.credit_stock(None, OWNER, 0, Fixed::from_int(1_000));
        let yard = spawn(&mut sim, "yard");
        let [plain, urgent, last] = ["plain", "urgent", "last"].map(|name| content.key(name).unwrap());
        let build = |what| command(OWNER, CommandKind::Order(Order::Build { builder: yard, what, at: None }));
        sim.step(&[build(plain)]);
        sim.step(&[build(plain)]);
        sim.step(&[build(last)]);
        let defs = |sim: &Sim| sim.production.queue(yard).into_iter().map(|(def, _)| def).collect::<Vec<_>>();
        assert_eq!(defs(&sim), [plain, plain, last], "{profile:?}: full");
        let stock = sim.economy.stock_of(OWNER)[0];
        sim.step(&[build(urgent)]);
        if profile.has_fo_hook() {
            assert_eq!(defs(&sim), [plain, urgent, plain], "{profile:?}: the last job is lost");
            // Under pay-on-queue the urgent job pays and the lost one is given back.
            assert_eq!(sim.economy.stock_of(OWNER)[0], stock, "{profile:?}");
        } else {
            assert_eq!(defs(&sim), [plain, plain, last], "{profile:?}: refused");
        }
    }
}
