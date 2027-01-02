use super::*;
use crate::command::{Command, CommandKind, Edit, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};
use sta_content::{ContentDb, MoveStats, UnitDef};
use sta_core::TeamId;
use std::sync::Arc;

#[path = "view_tests.rs"]
mod view_tests;
#[path = "free_unit_tests.rs"]
mod free_unit_tests;
#[path = "site_tests.rs"]
mod site_tests;
#[path = "build_crew_tests.rs"]
mod build_crew_tests;

const P0: PlayerId = PlayerId(0);

pub(super) fn v(x: i32, z: i32) -> Vec3 {
    Vec3 {
        x: Fixed::from_int(x),
        y: Fixed::ZERO,
        z: Fixed::from_int(z),
    }
}

/// The fake content plus a construction rig, with `pay_on_queue` as asked.
fn content(pay_on_queue: bool) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut features = fake.features().clone();
    features.pay_on_queue = pay_on_queue;
    let mut rig = UnitDef::new("fx_rig", "constructionrig");
    rig.race = "fx".into();
    rig.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
    rig.hull = Fixed::from_int(100);
    let mut b = ContentDb::builder()
        .profile(fake.profile())
        .features(features)
        .unit(rig);
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    Arc::new(b.build().unwrap())
}

fn game(pay_on_queue: bool) -> Sim {
    game_with_content(content(pay_on_queue))
}

pub(super) fn game_with_content(content: Arc<ContentDb>) -> Sim {
    let seat = |id| PlayerSetup {
        id: PlayerId(id),
        team: TeamId(id),
        race: "fx".into(),
        control: Control::Human,
    };
    Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(sta_content::MapDef::empty()),
        content,
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    })
}

fn evolution_game() -> Sim {
    evolution_game_in(None)
}

fn evolution_game_in(profile: Option<sta_content::Profile>) -> Sim {
    let mut embryo = UnitDef::new("fx_embryo", "evolver");
    embryo.race = "fx".into();
    embryo.hull = Fixed::from_int(100);
    embryo.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
    embryo.build.list = ["fx_evolved_ship", "fx_evolved_station"].map(sta_content::DefRef::new).to_vec();
    let mut ship = UnitDef::new("fx_evolved_ship", "craft");
    ship.hull = Fixed::from_int(100);
    ship.build.ticks = 12;
    ship.build.cost = vec![Fixed::from_int(40)];
    let mut station = ship.clone();
    station.odf = "fx_evolved_station".into();
    station.class = sta_content::ClassLabel::new("research");
    station.is_starbase = true;
    let mut builder = ContentDb::builder();
    if let Some(profile) = profile {
        builder = builder.profile(profile).features(profile.features());
    }
    let db = builder.unit(embryo).unit(ship).unit(station).build().unwrap();
    let mut sim = game_with_content(Arc::new(db));
    fund(&mut sim, 80);
    sim
}

#[test]
fn evolution_charges_once_and_consumes_the_embryo_at_completion() {
    let mut sim = evolution_game();
    let at = v(100, 220);
    let embryo = spawn(&mut sim, "fx_embryo", at);
    assert!(build(&mut sim, embryo, "fx_evolved_ship", None));
    assert!(!build(&mut sim, embryo, "fx_evolved_ship", None));
    assert_eq!(dilithium(&sim), Fixed::from_int(40));
    assert!(sim.view().units.iter().all(|u| u.id == embryo));
    let mut replaced = None;
    for _ in 0..14 {
        for event in sim.step(&[]).events {
            if let SimEvent::Replaced { old, new, select: true } = event {
                assert_eq!(old, embryo);
                assert!(replaced.replace(new).is_none());
            }
        }
    }
    let product = sim.unit(replaced.expect("evolution completed")).unwrap();
    assert_eq!(product.def, key(&sim, "fx_evolved_ship"));
    assert_eq!(product.pos, at);
    assert!(product.target.is_none());
    assert!(sim.unit(embryo).is_none());
    assert_eq!(dilithium(&sim), Fixed::from_int(40));
}

/// What an evolver turns into, a ship or a station, takes its name by the name setter's rule; in
/// Roots it draws its own.
#[test]
fn what_an_evolver_turns_into_keeps_its_name_except_in_roots() {
    use crate::craft_names_handover_tests::{row, set_names, shown};
    use sta_content::Profile;
    for profile in Profile::ALL.into_iter().filter(|&p| p != Profile::Sta1Classic) {
        for (product, at, kept_row) in [("fx_evolved_ship", None, Some(1)), ("fx_evolved_station", Some(v(100, 220)), None)] {
            let mut sim = evolution_game_in(Some(profile));
            set_names(&mut sim, &[("fx_embryo", &["Aster"]), ("fx_evolved_ship", &["Birch", "Aster"]), ("fx_evolved_station", &["Cedar"])]);
            let embryo = spawn(&mut sim, "fx_embryo", v(100, 220));
            assert_eq!(shown(&sim, embryo), "Aster");
            assert!(build(&mut sim, embryo, product, at), "{profile:?} {product}");
            let new = (0..60).find_map(|_| sim.step(&[]).events.iter().find_map(|e| match e {
                SimEvent::Replaced { old, new, .. } if *old == embryo => Some(*new),
                _ => None,
            })).expect("evolution completed");
            if profile == Profile::Fo4 {
                let drew = row(&sim, new).expect("an entry of its own class");
                assert_eq!(drew.repeat, 0, "{product}");
                assert!(product == "fx_evolved_ship" || shown(&sim, new) == "Cedar");
            } else {
                assert_eq!((shown(&sim, new).as_str(), row(&sim, new).map(|n| n.row)), ("Aster", kept_row), "{profile:?} {product}");
            }
        }
    }
}

#[test]
fn a_built_research_pod_keeps_its_inherited_race_across_saves() {
    let mut yard = UnitDef::new("fixture_yard", "shipyard");
    yard.race = "fixture_race".into();
    yard.hull = Fixed::from_int(100);
    yard.build.list = vec![sta_content::DefRef::new("fixture_pod")];
    let mut pod = UnitDef::new("fixture_pod", "pod");
    pod.hull = Fixed::from_int(100);
    pod.build.ticks = 1;
    let mut prop = UnitDef::new("fixture_prop", "prop");
    prop.hull = Fixed::from_int(100);
    let profile = sta_content::Profile::Fo4;
    let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .unit(yard).unit(pod).unit(prop).build().unwrap());
    let mut sim = game_with_content(db.clone());
    let yard = spawn(&mut sim, "fixture_yard", v(100, 100));
    assert!(build(&mut sim, yard, "fixture_pod", None));
    let pod_key = key(&sim, "fixture_pod");
    let pod = (0..10).find_map(|_| {
        let out = sim.step(&[]);
        out.view.units.iter().find(|u| u.def == pod_key && u.progress.is_none()).map(|u| u.id)
    }).expect("research pod completed");
    assert_eq!(sim.unit_race(pod), Some("fixture_race"));
    assert_eq!(sim.unit(pod).unwrap().kind, EntityKind::Prop);

    let bytes = sim.snapshot();
    let mut restored = Sim::from_snapshot(&bytes, Some(db.clone())).unwrap();
    assert_eq!(restored.unit_race(pod), Some("fixture_race"));
    assert_eq!(restored.snapshot(), bytes);
    for _ in 0..30 {
        assert_eq!(restored.step(&[]).view.digest, sim.step(&[]).view.digest);
    }
    let prop = spawn(&mut sim, "fixture_prop", v(250, 100));
    assert_eq!(sim.unit(prop).unwrap().kind, EntityKind::Prop);
    sim.attrs.set_race(prop, "fixture_race");
    assert!(matches!(Sim::from_snapshot(&sim.snapshot(), Some(db)), Err(crate::snapshot::SnapshotError::Corrupt(_))));
}

#[test]
fn fleet_ops_build_yard_launches_one_ship_and_refunds_the_paid_waiting_job() {
    let mut yard = UnitDef::new("fixture_yard", "buildyard");
    yard.hull = Fixed::from_int(100);
    yard.build.list = vec![sta_content::DefRef::new("fixture_ship")];
    let mut ship = UnitDef::new("fixture_ship", "craft");
    ship.hull = Fixed::from_int(100);
    ship.build.ticks = 12;
    ship.build.cost = vec![Fixed::from_int(40)];
    // Every Fleet Operations hook build runs the same BuildYard routine; stock Armada II has no such class.
    for profile in [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4, sta_content::Profile::Sta2Classic] {
        let mut features = profile.features();
        features.pay_on_queue = true;
        let db = ContentDb::builder().profile(profile).features(features).unit(yard.clone()).unit(ship.clone()).build().unwrap();
        let mut sim = game_with_content(Arc::new(db));
        fund(&mut sim, 100);
        let builder = spawn(&mut sim, "fixture_yard", v(500, 500));
        assert!(build(&mut sim, builder, "fixture_ship", None));
        assert!(build(&mut sim, builder, "fixture_ship", None));
        assert_eq!(dilithium(&sim), Fixed::from_int(20));
        let finished = (0..14).flat_map(|_| sim.step(&[]).events).collect::<Vec<_>>();
        assert_eq!(finished.iter().filter(|e| matches!(e, SimEvent::Built { .. })).count(), 1);
        if profile.has_fo_hook() {
            assert!(sim.unit(builder).is_none(), "{profile:?}");
            assert_eq!(dilithium(&sim), Fixed::from_int(60));
            assert!(finished.iter().any(|e| matches!(e, SimEvent::Replaced { old, .. } if *old == builder)));
        } else {
            assert!(sim.unit(builder).is_some());
            assert_eq!(dilithium(&sim), Fixed::from_int(20));
        }
    }
}

#[test]
fn station_evolution_has_a_site_and_stop_cancels_the_cocoon() {
    let mut sim = evolution_game();
    let at = v(180, 300);
    let embryo = spawn(&mut sim, "fx_embryo", at);
    assert!(!build(&mut sim, embryo, "fx_evolved_station", None));
    assert!(build(&mut sim, embryo, "fx_evolved_station", Some(at)));
    let view = &sim.production_view()[0];
    assert!(view.jobs[0].started);
    assert_eq!(view.site.as_ref().unwrap().pos, at);
    assert_eq!(view.site.as_ref().unwrap().entity, None);
    let cancel = Order::Stop { units: vec![embryo] };
    sim.step(&[cmd(P0, 8, CommandKind::Order(cancel))]);
    assert!(sim.production_view().is_empty());
    assert_eq!(dilithium(&sim), Fixed::from_int(80));
    assert!(sim.unit(embryo).is_some());
    assert!(build(&mut sim, embryo, "fx_evolved_station", Some(at)));
    for _ in 0..14 {
        sim.step(&[]);
    }
    assert!(sim.unit(embryo).is_none());
    assert!(sim.view().units.iter().any(|u| u.def == key(&sim, "fx_evolved_station") && u.pos == at));
}

#[test]
fn stock_station_clearance_is_shared_by_placement_and_planning_only() {
    let load = |buffer: i32| {
        let (content, _) = sta_content::odf::load_with(
            sta_content::Profile::Sta2Classic,
            &Default::default(),
            &["yard".into()],
            &mut |_, version| (version == 0).then(|| format!(
                "classLabel = \"shipyard\"\nwestBuffer = 2\nsouthBuffer = 4\neastBuffer = 8\nnorthBuffer = 16\nfootPrintBuffer = {buffer}"
            )),
        ).unwrap();
        let mut yard = content.units().next().unwrap().clone();
        yard.hull = Fixed::from_int(100);
        yard.radius = Fixed::from_int(60);
        yard.scale = Fixed::from_int(2);
        yard.repair_bounds = Some(sta_content::repair_geometry::RepairBounds {
            min: v(-10, -5),
            max: v(20, 30),
        });
        Arc::new(ContentDb::builder().profile(sta_content::Profile::Sta2Classic).unit(yard).build().unwrap())
    };
    let db = load(3);
    assert_ne!(db.hash(), load(0).hash());
    let yard = db.key("yard").unwrap();
    let at = v(100, 100);
    // The footprint without `footprintBuffer`: the object test and the planner.
    let expected = site::Bounds {
        min: (Fixed::from_int(78), Fixed::from_int(86)),
        max: (Fixed::from_int(148), Fixed::from_int(176)),
    };
    for turns in 0..4 {
        assert_eq!(site::placement_bounds(&db, yard, at, site::cardinal_heading(turns)), expected);
    }
    let clearance = site::Bounds {
        min: (Fixed::from_int(75), Fixed::from_int(83)),
        max: (Fixed::from_int(151), Fixed::from_int(179)),
    };
    assert_eq!(site::station_clearance(&db, yard, at, site::FORWARD), clearance);
    let check = |z| site::check_site(&db, None, yard, at, [(v(100, z), Fixed::ONE)]);
    assert_eq!(check(176), Err(site::SiteError::Blocked));
    assert_eq!(check(177), Ok(()));
    let mut sim = game_with_content(db);
    let id = spawn(&mut sim, "yard", at);
    let hull = sim.obstacles().into_iter().find(|o| o.source == Some(id)).unwrap();
    assert!(matches!(hull.solid, crate::spatial::Solid::Sphere { radius, .. } if radius == Fixed::from_int(45)));
    let obstacle = sim.obstacles_with_planner_bounds(true).into_iter().find(|o| o.source == Some(id)).unwrap();
    let crate::spatial::Solid::Box { min, max } = obstacle.solid else { panic!("expected a box") };
    assert_eq!((min.x, min.z), expected.min);
    assert_eq!((max.x, max.z), expected.max);
}

#[test]
fn facing_changes_placement_and_survives_pending_and_completed_saves() {
    let mut rig = UnitDef::new("rotation_rig", "constructionrig");
    rig.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
    rig.hull = Fixed::from_int(100);
    let (yard_content, _) = sta_content::odf::load_with(
        sta_content::Profile::Sta2Classic,
        &Default::default(),
        &["rotation_yard".into()],
        &mut |_, version| (version == 0).then(|| "classLabel = \"shipyard\"\neastBuffer = 15".into()),
    ).unwrap();
    let mut yard = yard_content.units().next().unwrap().clone();
    yard.hull = Fixed::from_int(100);
    yard.build.ticks = 8;
    yard.radius = Fixed::from_int(130);
    yard.scale = Fixed::ONE;
    yard.repair_bounds = Some(sta_content::repair_geometry::RepairBounds {
        min: Vec3::from_f32([-10.0, -5.0, -50.0]),
        max: Vec3::from_f32([20.0, 5.0, 120.0]),
    });
    let legacy = ContentDb::builder().profile(sta_content::Profile::Sta2Classic)
        .unit(rig).unit(yard).build().unwrap();
    let db = Arc::new(legacy.clone().with_rules(legacy.rules().clone().with_a2fo_station_rotation(true)));
    assert_ne!(db.hash(), legacy.hash());
    let legacy_hash = sta_content::ContentDigest::from_entries(legacy.older_entries().collect()).hash64();
    assert!(!db.with_legacy_feature_rules(legacy_hash).unwrap().rules().a2fo_station_rotation());

    let mut sim = game_with_content(db.clone());
    let builder = spawn(&mut sim, "rotation_rig", v(300, 300));
    let what = key(&sim, "rotation_yard");
    let at = v(1_300, 1_000);
    // Less the engine's own edge margin of 100 (no header entry; read from the executable, static).
    sim.bounds = Some((v(0, 0), v(2_000, 1_150)));
    assert!(!build(&mut sim, builder, "rotation_yard", Some(at)), "the long north side crosses the edge");
    let rotated = Order::BuildFacing { builder, what, at, turns: 1 };
    let output = sim.step(&[cmd(P0, 8, CommandKind::Order(rotated))]);
    assert!(!output.events.iter().any(|event| matches!(event, SimEvent::Rejected { .. })));
    assert_eq!(sim.production_view()[0].site.as_ref().unwrap().heading, (Fixed::ONE, Fixed::ZERO));
    let footprint = site::placement_bounds(&db, what, at, (Fixed::ONE, Fixed::ZERO));
    assert_eq!(footprint.min, (Fixed::from_int(1_250), Fixed::from_int(965)));
    assert_eq!(footprint.max, (Fixed::from_int(1_420), Fixed::from_int(1_010)));

    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
    assert_eq!(loaded.production.rotation_rows(), [(builder, 1)]);
    for _ in 0..1_200 {
        sim.step(&[]);
        loaded.step(&[]);
        if sim.units.iter().any(|unit| unit.def == what && !unit.is_unfinished()) {
            break;
        }
    }
    assert_eq!(loaded.snapshot(), sim.snapshot());
    let yard = loaded.units.iter().find(|unit| unit.def == what && !unit.is_unfinished()).expect("yard finished");
    assert_eq!(yard.heading, (Fixed::ONE, Fixed::ZERO));
    assert!(loaded.obstacles().iter().any(|obstacle| obstacle.source == Some(yard.id) &&
        matches!(obstacle.solid, crate::spatial::Solid::Box { min, max } if (min.x, min.z) == footprint.min && (max.x, max.z) == footprint.max)));
}

fn cmd(player: PlayerId, seq: u32, kind: CommandKind) -> Command {
    Command { player, seq, kind }
}

pub(super) fn key(sim: &Sim, odf: &str) -> ContentKey {
    sim.content().unwrap().key(odf).unwrap()
}

pub(super) fn spawn(sim: &mut Sim, odf: &str, at: Vec3) -> EntityId {
    let e = Edit::Spawn {
        odf: key(sim, odf),
        player: P0,
        pos: at,
        heading: (Fixed::ZERO, Fixed::ONE),
    };
    let id = sim.units.next_id();
    sim.step(&[cmd(PlayerId::BENCH, 0, CommandKind::Edit(e))]);
    assert!(sim.unit(id).is_some());
    id
}

fn fund(sim: &mut Sim, dilithium: i32) {
    let e = Edit::Cargo(P0, 0, Fixed::from_int(dilithium));
    sim.step(&[cmd(PlayerId::BENCH, 1, CommandKind::Edit(e))]);
}

fn dilithium(sim: &Sim) -> Fixed {
    sim.economy
        .stock_of(P0)
        .first()
        .copied()
        .unwrap_or(Fixed::ZERO)
}

pub(super) fn build(sim: &mut Sim, builder: EntityId, odf: &str, at: Option<Vec3>) -> bool {
    let what = key(sim, odf);
    let o = Order::Build { builder, what, at };
    let out = sim.step(&[cmd(P0, 7, CommandKind::Order(o))]);
    !out.events
        .iter()
        .any(|e| matches!(e, SimEvent::Rejected { .. }))
}

/// Step `n` ticks, noting `(tick of the step, event)` for the build events.
fn run(sim: &mut Sim, n: u64, log: &mut Vec<(u64, SimEvent)>) {
    for _ in 0..n {
        let t = sim.tick;
        for e in sim.step(&[]).events {
            if matches!(e, SimEvent::Built { .. } | SimEvent::BuildStarted { .. }) {
                log.push((t, e));
            }
        }
    }
}

fn built(log: &[(u64, SimEvent)]) -> Vec<(u64, EntityId, EntityId)> {
    log.iter()
        .filter_map(|(t, e)| match e {
            SimEvent::Built { builder, id } => Some((*t, *builder, *id)),
            _ => None,
        })
        .collect()
}

#[test]
fn yard_queues_two_ships_paid_up_front_built_in_order() {
    let mut sim = game(true);
    let yard = spawn(&mut sim, "fx_yard", v(0, 0));
    fund(&mut sim, 1000);

    let t0 = sim.tick;
    assert!(build(&mut sim, yard, "fx_cruiser", None)); // 600
    assert_eq!(dilithium(&sim), Fixed::from_int(400));
    assert!(build(&mut sim, yard, "fx_frigate", None)); // 250
    assert_eq!(dilithium(&sim), Fixed::from_int(150));
    // Not enough for another cruiser: rejected, nothing taken, queue unchanged.
    assert!(!build(&mut sim, yard, "fx_cruiser", None));
    assert_eq!(dilithium(&sim), Fixed::from_int(150));
    assert_eq!(sim.production.queue(yard).len(), 2);
    // A def the yard's list does not name is rejected too.
    assert!(!build(&mut sim, yard, "fx_station", None));

    let mut log = Vec::new();
    run(&mut sim, 1400, &mut log);
    let b = built(&log);
    assert_eq!(b.len(), 2, "{log:?}");
    // Queued in the step of tick t0 (the first build call): cruiser 900
    // ticks, then frigate 450 more.
    assert_eq!(b[0].0, t0 + 900);
    assert_eq!(b[1].0, t0 + 900 + 450);
    assert_eq!(sim.unit(b[0].2).unwrap().def, key(&sim, "fx_cruiser"));
    assert_eq!(sim.unit(b[1].2).unwrap().def, key(&sim, "fx_frigate"));
    assert!(b[0].2 < b[1].2);
    assert_eq!(sim.unit(b[0].2).unwrap().owner, P0);
    assert!(sim.production.is_empty());
}

#[test]
fn without_pay_on_queue_the_head_waits_for_funds_and_pays_on_start() {
    let mut sim = game(false);
    let yard = spawn(&mut sim, "fx_yard", v(0, 0));
    assert!(build(&mut sim, yard, "fx_frigate", None));
    let mut log = Vec::new();
    run(&mut sim, 100, &mut log);
    assert!(log.is_empty());
    assert_eq!(
        sim.production.queue(yard),
        vec![(key(&sim, "fx_frigate"), 0)]
    );
    // The funding step's own production pass starts the head.
    let t = sim.tick;
    fund(&mut sim, 300);
    run(&mut sim, 500, &mut log);
    assert_eq!(dilithium(&sim), Fixed::from_int(50));
    assert_eq!(built(&log)[0].0, t + 450);
}

#[test]
fn stop_on_a_yard_refunds_the_queue() {
    let mut sim = game(true);
    let yard = spawn(&mut sim, "fx_yard", v(0, 0));
    fund(&mut sim, 1000);
    build(&mut sim, yard, "fx_cruiser", None);
    build(&mut sim, yard, "fx_frigate", None);
    let mut log = Vec::new();
    run(&mut sim, 50, &mut log);
    sim.step(&[cmd(
        P0,
        9,
        CommandKind::Order(Order::Stop { units: vec![yard] }),
    )]);
    assert_eq!(dilithium(&sim), Fixed::from_int(1000));
    assert!(sim.production.queue(yard).is_empty());
}

/// The palette's stop on a producer: the build in work ends by its cancel, the rest of the queue goes on.
#[test]
fn a_stop_that_keeps_the_queue_touches_no_build() {
    let mut sim = game(true);
    let yard = spawn(&mut sim, "fx_yard", v(0, 0));
    fund(&mut sim, 1000);
    build(&mut sim, yard, "fx_cruiser", None);
    build(&mut sim, yard, "fx_frigate", None);
    run(&mut sim, 50, &mut Vec::new());
    let (queue, left) = (sim.production.queue(yard), dilithium(&sim));
    let out = sim.step(&[cmd(P0, 9, CommandKind::Order(Order::StopKeepingQueue { units: vec![yard] }))]);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. } | SimEvent::BuildCancelled { .. })), "{:?}", out.events);
    assert_eq!((sim.production.queue(yard).len(), dilithium(&sim)), (queue.len(), left));
}

#[test]
fn another_players_yard_cannot_be_ordered() {
    let mut sim = game(true);
    let yard = spawn(&mut sim, "fx_yard", v(0, 0));
    fund(&mut sim, 1000);
    let what = key(&sim, "fx_frigate");
    let o = Order::Build {
        builder: yard,
        what,
        at: None,
    };
    let out = sim.step(&[cmd(PlayerId(1), 0, CommandKind::Order(o))]);
    assert!(
        out.events
            .iter()
            .any(|e| matches!(e, SimEvent::Rejected { .. }))
    );
    assert_eq!(dilithium(&sim), Fixed::from_int(1000));
}

#[test]
fn rig_deploys_at_the_site_welds_then_reveals_the_station() {
    let mut sim = game(true);
    let rig = spawn(&mut sim, "fx_rig", v(0, 0));
    fund(&mut sim, 1500);
    // A rig needs a site.
    assert!(!build(&mut sim, rig, "fx_station", None));
    assert_eq!(dilithium(&sim), Fixed::from_int(1500));

    let mut log = Vec::new();
    assert!(build(&mut sim, rig, "fx_station", Some(v(400, 0))));
    assert_eq!(dilithium(&sim), Fixed::from_int(300));
    assert!(sim.production.is_deploying(rig));
    let n = sim.units.len();
    run(&mut sim, 2400, &mut log);

    let d = log
        .iter()
        .find(|(_, e)| matches!(e, SimEvent::BuildStarted { .. }))
        .unwrap()
        .0;
    assert!(d > 100, "the rig had to travel: {d}");
    let b = built(&log);
    assert_eq!(b.len(), 1);
    // Built exactly `ticks` after the deploy tick.
    assert_eq!(b[0].0, d + 1800);
    let s = sim.unit(b[0].2).unwrap();
    assert_eq!(s.kind, EntityKind::Station);
    assert_eq!(s.progress, None);
    assert_eq!(s.pos, v(400, 0));
    assert_eq!(sim.units.len(), n + 1);
    assert!(!sim.production.is_deploying(rig));
    assert!(sim.production.is_empty());
}

#[test]
fn station_is_visible_and_unfinished_while_welding() {
    let mut sim = game(true);
    let rig = spawn(&mut sim, "fx_rig", v(0, 0));
    fund(&mut sim, 1500);
    let t0 = sim.tick;
    assert!(build(&mut sim, rig, "fx_station", Some(v(10, 0)))); // already in reach
    let id = EntityId(rig.0 + 1);
    assert_eq!(sim.unit(id).unwrap().progress, Some(Fixed::ZERO));
    let mut log = Vec::new();
    run(&mut sim, 900, &mut log);
    let p = sim.unit(id).unwrap().progress.unwrap();
    assert!(
        p > Fixed::from_f64(0.45) && p < Fixed::from_f64(0.55),
        "{p:?}"
    );
    run(&mut sim, 1000, &mut log);
    assert_eq!(built(&log)[0].0, t0 + 1800);
    assert_eq!(sim.unit(id).unwrap().progress, None);
}

fn welding_fixture() -> (Sim, EntityId, EntityId) {
    welding_fixture_profile(sta_content::Profile::Native)
}

fn welding_fixture_profile(profile: sta_content::Profile) -> (Sim, EntityId, EntityId) {
    let mut sim = game(true);
    let source = sim.content().unwrap().clone();
    let mut content = ContentDb::builder().profile(profile).features(source.features().clone());
    for unit in source.units() { content = content.unit(unit.clone()); }
    for weapon in source.weapons() { content = content.weapon(weapon.clone()); }
    sim.content = Some(Arc::new(content.build().unwrap()));
    let rig = spawn(&mut sim, "fx_rig", v(0, 0));
    fund(&mut sim, 1500);
    assert!(build(&mut sim, rig, "fx_station", Some(v(10, 0))));
    assert!(sim.production.is_welding(rig));
    (sim, rig, EntityId(rig.0 + 1))
}

#[test]
fn welding_rig_refuses_direct_queued_and_replacement_orders() {
    for profile in [sta_content::Profile::Native, sta_content::Profile::Sta1Classic,
        sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4] {
    let (mut sim, rig, station) = welding_fixture_profile(profile);
    let at = sim.unit(rig).unwrap().pos;
    let stock = dilithium(&sim);
    for (seq, queue) in [false, true].into_iter().enumerate() {
        let out = sim.step(&[cmd(P0, seq as u32, CommandKind::Order(Order::Move {
            units: vec![rig], to: v(1000, 900), queue, mode: None,
        }))]);
        assert!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
        assert_eq!(sim.unit(rig).unwrap().pos, at);
        assert!(sim.movement.course(rig).is_none());
        assert!(sim.unit(station).unwrap().progress.is_some());
        assert_eq!(dilithium(&sim), stock);
    }
    assert!(!build(&mut sim, rig, "fx_station", Some(v(500, 400))));
    assert_eq!(dilithium(&sim), stock);
    assert!(sim.view().unit(rig).unwrap().flags.contains(crate::view::UnitFlags::BUILDING));
    }
}

#[test]
fn welding_holds_velocity_courses_and_collision_position_but_not_other_units() {
    let (mut sim, rig, _station) = welding_fixture();
    let at = sim.unit(rig).unwrap().pos;
    // A restored stale velocity/target or another actor cannot move the rig.
    let unit = sim.units.get_mut(rig).unwrap();
    unit.speed = Fixed::from_int(100);
    unit.omega = Fixed::ONE;
    unit.target = Some(v(1000, 1000));
    let other = spawn(&mut sim, "fx_cruiser", at);
    let out = sim.step(&[cmd(P0, 20, CommandKind::Order(Order::Move {
        units: vec![rig, other], to: v(800, 800), queue: true, mode: None,
    }))]);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    for _ in 0..90 {
        sim.step(&[]);
        let unit = sim.unit(rig).unwrap();
        assert_eq!(unit.pos, at);
        assert_eq!(unit.speed, Fixed::ZERO);
        assert_eq!(unit.omega, Fixed::ZERO);
        assert_eq!(unit.target, None);
    }
    assert_ne!(sim.unit(other).unwrap().pos, at);
}

#[test]
fn stop_cancels_weld_without_refunding_and_releases_move_in_same_batch() {
    let (mut sim, rig, station) = welding_fixture();
    let stock = dilithium(&sim);
    let out = sim.step(&[cmd(PlayerId(1), 0, CommandKind::Order(Order::Stop { units: vec![rig] }))]);
    assert!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert!(sim.production.is_welding(rig));
    let out = sim.step(&[
        cmd(P0, 30, CommandKind::Order(Order::Stop { units: vec![rig] })),
        cmd(P0, 31, CommandKind::Order(Order::Move { units: vec![rig], to: v(700, 0), queue: false, mode: None })),
    ]);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert!(out.events.iter().any(|e| matches!(e, SimEvent::Destroyed { id, .. } if *id == station)));
    assert!(sim.unit(station).is_none());
    assert!(!sim.production.is_welding(rig));
    assert_eq!(dilithium(&sim), stock);
    assert!(!sim.view().unit(rig).unwrap().flags.contains(crate::view::UnitFlags::BUILDING));
    assert_eq!(sim.unit(rig).unwrap().target, Some(v(700, 0)));
}

#[test]
fn weld_lock_survives_snapshot_and_completion_releases_it_at_existing_tick() {
    let (mut sim, rig, station) = welding_fixture();
    let db = sim.content().unwrap().clone();
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(sim.digest(), restored.digest());
    let at = sim.unit(rig).unwrap().pos;
    for _ in 0..1800 {
        let a = sim.step(&[]);
        let b = restored.step(&[]);
        assert_eq!(a, b);
        assert_eq!(sim.unit(rig).unwrap().pos, at);
    }
    assert_eq!(sim.unit(station).unwrap().progress, None);
    assert!(!sim.production.is_welding(rig));
    assert!(!sim.view().unit(rig).unwrap().flags.contains(crate::view::UnitFlags::BUILDING));
    let out = sim.step(&[cmd(P0, 50, CommandKind::Order(Order::Move {
        units: vec![rig], to: v(700, 0), queue: false, mode: None,
    }))]);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert_ne!(sim.unit(rig).unwrap().pos, at);
}

#[test]
fn destroying_unfinished_station_releases_constructor_lock() {
    let (mut sim, rig, station) = welding_fixture();
    assert!(sim.despawn(station, None));
    assert!(!sim.production.is_welding(rig));
    let out = sim.step(&[cmd(P0, 60, CommandKind::Order(Order::Move {
        units: vec![rig], to: v(700, 0), queue: false, mode: None,
    }))]);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
}

#[test]
fn welding_rig_stays_fixed_when_a_field_overlaps_its_parked_position() {
    let (mut sim, rig, _station) = welding_fixture();
    let at = sim.unit(rig).unwrap().pos;
    sim.regions.push(sta_content::Region {
        kind: sta_content::RegionKind::AsteroidField,
        odf: "test_field".into(),
        shape: sta_content::RegionShape::Sphere { centre: at, radius: Fixed::from_int(100) },
    });
    for _ in 0..10 {
        sim.step(&[]);
        assert_eq!(sim.unit(rig).unwrap().pos, at);
    }
}

#[test]
fn stop_on_the_unfinished_station_cancels_only_its_weld() {
    let (mut sim, rig, station) = welding_fixture();
    let stock = dilithium(&sim);
    let out = sim.step(&[cmd(P0, 70, CommandKind::Order(Order::Stop { units: vec![station] }))]);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert!(sim.unit(station).is_none());
    assert!(!sim.production.is_welding(rig));
    assert!(sim.unit(rig).is_some());
    assert_eq!(dilithium(&sim), stock);
}

/// Armada II family: a stopped rig loses its unfinished station and its owner gets the whole price back.
#[test]
fn a_stopped_rig_gives_the_price_of_its_station_back_in_the_armada_two_family() {
    for profile in EVERY_GAME {
        let (mut sim, rig, station) = welding_fixture_profile(profile);
        let paid = sim.economy.stock_of(P0);
        let price = sim.content().unwrap().unit(key(&sim, "fx_station")).unwrap().build.cost.clone();
        let full: Vec<Fixed> = paid.iter().enumerate()
            .map(|(i, &have)| have + price.get(i).copied().unwrap_or(Fixed::ZERO))
            .collect();
        assert_ne!(full, paid, "the station costs something");
        for _ in 0..5 { sim.step(&[]); }
        sim.step(&[cmd(P0, 9, CommandKind::Order(Order::Stop { units: vec![rig] }))]);
        assert!(sim.unit(station).is_none(), "{profile:?}");
        assert_eq!(sim.economy.stock_of(P0), if profile.is_armada2() { full } else { paid }, "{profile:?}");
    }
}

const EVERY_GAME: [sta_content::Profile; 6] = {
    use sta_content::Profile::*;
    [Native, Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4]
};

/// The weld of `station` runs to its last tick and completes.
fn finish_weld(sim: &mut Sim, station: EntityId) {
    let weld = sim.production.welds.get_mut(station).unwrap();
    weld.done = weld.ticks - 1;
    sim.step(&[]);
    assert_eq!(sim.unit(station).unwrap().progress, None);
}

/// The construction site is lost with its rig: without an explosion, and nothing is refunded.
#[test]
fn a_site_goes_with_its_rig() {
    for profile in EVERY_GAME {
        let (mut sim, rig, station) = welding_fixture_profile(profile);
        let stock = dilithium(&sim);
        assert!(sim.despawn(rig, None));
        assert!(sim.unit(station).is_none(), "{profile:?}");
        assert!(sim.production.is_empty(), "{profile:?}");
        let events = sim.step(&[]).events;
        assert!(events.iter().any(|e| matches!(e, SimEvent::Destroyed { id, cause: crate::event::Removal::Removed, .. } if *id == station)),
            "{profile:?}: {events:?}");
        // The rig is a loss for the computer players' maps, the site is not one more. Before: both were.
        let lost: Vec<EntityId> = events.iter().filter_map(|e| match e {
            SimEvent::Lost { id, .. } => Some(*id),
            _ => None,
        }).collect();
        assert_eq!(lost, [rig], "{profile:?}");
        assert_eq!(dilithium(&sim), stock, "{profile:?}");
    }
}

#[test]
fn a_site_sees_nothing_until_it_is_finished() {
    for profile in EVERY_GAME {
        let (mut sim, _, station) = welding_fixture_profile(profile);
        let at = sim.unit(station).unwrap().pos;
        let sees = |sim: &mut Sim| sim.step(&[]).view.sight.as_ref().unwrap().discs(P0).any(|d| d.x == at.x && d.z == at.z);
        assert!(!sees(&mut sim), "{profile:?}");
        finish_weld(&mut sim, station);
        assert!(sees(&mut sim), "{profile:?}: finished");
    }
}

#[test]
fn a_site_recharges_no_shields_and_has_no_special_energy() {
    for profile in EVERY_GAME {
        let (mut sim, _, station) = welding_fixture_profile(profile);
        let source = sim.content().unwrap().clone();
        let mut content = ContentDb::builder().profile(profile).features(source.features().clone());
        for unit in source.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_station" { unit.special_energy_max = Fixed::from_int(100); }
            content = content.unit(unit);
        }
        for weapon in source.weapons() { content = content.weapon(weapon.clone()); }
        sim.content = Some(Arc::new(content.build().unwrap()));
        sim.units.get_mut(station).unwrap().shields.now[0] = Fixed::ONE;
        for _ in 0..30 { sim.step(&[]); }
        assert_eq!(sim.unit(station).unwrap().shields.now[0], Fixed::ONE, "{profile:?}");
        assert_eq!(sim.specials.energy_of(station), None, "{profile:?}");
        finish_weld(&mut sim, station);
        for _ in 0..30 { sim.step(&[]); }
        assert!(sim.unit(station).unwrap().shields.now[0] > Fixed::ONE, "{profile:?}: finished");
        assert_eq!(sim.specials.energy_of(station), Some(Fixed::from_int(100)), "{profile:?}: finished");
    }
}

/// No attack order takes a site, and a shot that reaches one all the same does nothing.
#[test]
fn a_site_is_no_target_and_takes_no_hit() {
    for profile in EVERY_GAME {
        let (mut sim, rig, station) = welding_fixture_profile(profile);
        sim.units.get_mut(rig).unwrap().hull = [Fixed::from_int(1_000_000); 2];
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let foe = sim.spawn_def(key(&sim, "fx_cruiser"), PlayerId(1), v(10, -300), ahead).unwrap();
        let attack = |seq| cmd(PlayerId(1), seq, CommandKind::Order(Order::Attack { units: vec![foe], target: station }));
        let out = sim.step(&[attack(0)]);
        assert!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{profile:?}");
        assert_eq!(sim.weapons.attack_of(foe), None, "{profile:?}");

        let whole = |sim: &Sim| { let u = sim.unit(station).unwrap(); (u.hull[0], u.shields.now[0]) };
        let before = whole(&sim);
        sim.weapons.set_attack(foe, station);
        let mut arrived = 0;
        for _ in 0..600 {
            let out = sim.step(&[]);
            arrived += out.events.iter().filter(|e| matches!(e, SimEvent::Hit { target, .. } if *target == station)).count();
        }
        assert!(arrived > 0, "{profile:?}: shots reach the site");
        assert_eq!(whole(&sim), before, "{profile:?}");

        finish_weld(&mut sim, station);
        let out = sim.step(&[attack(1)]);
        assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{profile:?}: finished");
    }
}

#[test]
fn moving_a_rig_cancels_its_deploy_with_a_refund() {
    let mut sim = game(true);
    let rig = spawn(&mut sim, "fx_rig", v(0, 0));
    fund(&mut sim, 1500);
    build(&mut sim, rig, "fx_station", Some(v(400, 0)));
    let o = Order::Move {
        units: vec![rig],
        to: v(0, 300),
        queue: false,
        mode: None,
    };
    sim.step(&[cmd(P0, 9, CommandKind::Order(o))]);
    assert_eq!(dilithium(&sim), Fixed::from_int(1500));
    assert!(!sim.production.is_deploying(rig));
    let mut log = Vec::new();
    run(&mut sim, 600, &mut log);
    assert!(log.is_empty());
}

/// Two yards, a ship each, plus a rig welding: all at once.
fn parallel() -> (Sim, Vec<(u64, SimEvent)>, [EntityId; 2], u64) {
    let mut sim = game(true);
    let a = spawn(&mut sim, "fx_yard", v(0, 0));
    let b = spawn(&mut sim, "fx_yard", v(500, 0));
    let rig = spawn(&mut sim, "fx_rig", v(-300, 0));
    fund(&mut sim, 5000);
    let t0 = sim.tick;
    let (c, f, s) = (
        key(&sim, "fx_cruiser"),
        key(&sim, "fx_frigate"),
        key(&sim, "fx_station"),
    );
    let orders = [
        Order::Build {
            builder: a,
            what: c,
            at: None,
        },
        Order::Build {
            builder: b,
            what: f,
            at: None,
        },
        Order::Build {
            builder: rig,
            what: s,
            at: Some(v(-300, 20)),
        },
    ];
    let cmds: Vec<_> = orders
        .into_iter()
        .enumerate()
        .map(|(i, o)| cmd(P0, i as u32, CommandKind::Order(o)))
        .collect();
    let out = sim.step(&cmds);
    assert!(
        !out.events
            .iter()
            .any(|e| matches!(e, SimEvent::Rejected { .. }))
    );
    let mut log = Vec::new();
    run(&mut sim, 2000, &mut log);
    (sim, log, [a, b], t0)
}

#[test]
fn two_yards_build_in_parallel_and_the_digest_is_pinned() {
    let (sim, log, [a, b], t0) = parallel();
    let got = built(&log);
    assert_eq!(got.len(), 3, "{log:?}");
    // Completed production uses the same initialized canonical crew pool.
    for &(_, _, id) in &got {
        let unit = sim.unit(id).unwrap();
        let definition = sim.content.as_ref().unwrap().unit(unit.def).unwrap();
        assert_eq!(unit.crew, Some([definition.crew.max(Fixed::ZERO); 2]));
    }
    let at = |builder: EntityId| got.iter().find(|g| g.1 == builder).unwrap().0;
    assert_eq!(at(a), t0 + 900);
    assert_eq!(at(b), t0 + 450);
    assert_eq!(got.iter().filter(|g| g.0 == t0 + 1800).count(), 1);
    assert_eq!(dilithium(&sim), Fixed::from_int(5000 - 600 - 250 - 1200));
    assert_eq!(sim.digest(), parallel().0.digest());
    // The legacy digest predates both the crew pool and the queue id counter.
    assert_eq!(sim.production.last_job_id, 2);
    assert!(sim.production.is_empty());
    let mut legacy = sim.clone();
    legacy.production.last_job_id = 0;
    legacy.production.memory = Default::default();
    assert_eq!(crate::unit_status_tests::digest_before_crew(&legacy), 0xe023_fe79_e704_9aaf);
    // So does this one what producers keep of finished builds: exactly that differs.
    let mut unremembered = sim.clone();
    unremembered.production.memory = Default::default();
    assert_ne!(sim.digest(), unremembered.digest(), "what a script reads of a finished build is in the digest");
    assert_eq!(unremembered.digest(), PINNED_DIGEST, "digest {:#x}", unremembered.digest());
}

/// Re-pinned by SIM-21: the rig now parks beside its site (the footprint's
/// edge plus a gap) instead of deploying where it happens to be, so its
/// final position, and the digest, moved. It was `0x1f6ba950228b3166`.
/// The canonical state now includes crew and the last allocated queue job id.
const PINNED_DIGEST: u64 = 0xade2_2a7f_e5b7_d492;

/// A yard 600 ticks into a cruiser (frigate queued behind) and a rig 600
/// ticks into welding a station; for the snapshot test.
pub(crate) fn mid_build() -> (Sim, Arc<ContentDb>) {
    let mut sim = game(true);
    let yard = spawn(&mut sim, "fx_yard", v(0, 0));
    let rig = spawn(&mut sim, "fx_rig", v(-300, 0));
    fund(&mut sim, 5000);
    build(&mut sim, yard, "fx_cruiser", None);
    build(&mut sim, yard, "fx_frigate", None);
    build(&mut sim, rig, "fx_station", Some(v(-300, 20)));
    let mut log = Vec::new();
    run(&mut sim, 600, &mut log);
    let db = Arc::clone(sim.content().unwrap());
    (sim, db)
}

#[test]
fn records_round_trip() {
    let mut sim = game(true);
    let yard = spawn(&mut sim, "fx_yard", v(0, 0));
    let rig = spawn(&mut sim, "fx_rig", v(0, 0));
    fund(&mut sim, 3000);
    build(&mut sim, yard, "fx_cruiser", None);
    build(&mut sim, yard, "fx_frigate", None);
    build(&mut sim, rig, "fx_station", Some(v(900, 0)));
    let mut log = Vec::new();
    run(&mut sim, 20, &mut log);
    let rec = sim.production.to_rec();
    let bytes = postcard::to_allocvec(&rec).unwrap();
    let back: ProductionRec = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(Production::from_rec(&back).unwrap(), sim.production);
    assert!(!sim.production.is_empty());
}

#[test]
fn deploy_reach_follows_the_rigs_turning_circle() {
    use crate::kinematics::Model;
    let reach = |speed, omega, model| deploy_reach(&MoveStats::from_f32(speed, 1.0, omega, 1.0, 0.2), model);
    // Native: orbit = 0.1 * 200 / (2 * (0.2 + 0.8 * 0.1)) = 35.7; plus a quarter and the arrival distance.
    let r = reach(200.0, 2.0, Model::Native).to_f32();
    assert!((r - (35.7 * 1.25 + 4.0)).abs() < 0.5, "{r}");
    // The smooth and Armada I models keep the full turn rate below impulse speed (the at-rest
    // fraction acts only above it): orbit = 0.1 * 200 / 2 = 10.
    for model in [Model::Smooth, Model::A1] {
        let r = reach(200.0, 2.0, model).to_f32();
        assert!((r - (10.0 * 1.25 + 4.0)).abs() < 0.1, "{model:?} {r}");
    }
    // A nimble rig has to nearly arrive; a sluggish one deploys from further out.
    assert!(reach(100.0, 20.0, Model::Native) < reach(100.0, 2.0, Model::Native));
    // No turn rate: only the arrival distance, never a panic.
    assert_eq!(reach(100.0, 0.0, Model::Smooth), crate::arrive_distance());
}

/// A rig whose turning circle is wider than the old fixed reach of 30 cannot
/// close on a site abeam of it, and used to circle it for ever.
#[test]
fn wide_turning_rig_still_deploys() {
    let mut sim = game(true);
    let rig = spawn(&mut sim, "fx_rig", v(0, 0));
    sim.units.get_mut(rig).unwrap().stats = MoveStats::from_f32(200.0, 1.0, 0.5, 1.0, 0.2);
    fund(&mut sim, 1500);
    assert!(build(&mut sim, rig, "fx_station", Some(v(300, 0))));
    let mut log = Vec::new();
    run(&mut sim, 2400, &mut log);
    assert!(
        log.iter()
            .any(|(_, e)| matches!(e, SimEvent::BuildStarted { .. }))
    );
    assert_eq!(built(&log).len(), 1);
}

#[test]
fn a_site_off_the_map_or_under_another_structure_is_refused() {
    let mut sim = game(true);
    let rig = spawn(&mut sim, "fx_rig", v(0, 0));
    spawn(&mut sim, "fx_yard", v(1000, 0));
    fund(&mut sim, 5000);
    // Under the yard, and a little beside it (inside both footprints).
    assert!(!build(&mut sim, rig, "fx_station", Some(v(1000, 0))));
    assert!(!build(&mut sim, rig, "fx_station", Some(v(1020, 10))));
    // Past the empty map's edge (8192).
    assert!(!build(&mut sim, rig, "fx_station", Some(v(8190, 0))));
    assert!(!build(&mut sim, rig, "fx_station", Some(v(-9000, 0))));
    // Refusals cost nothing and leave no deploy.
    assert_eq!(dilithium(&sim), Fixed::from_int(5000));
    assert!(!sim.production.is_deploying(rig));
    // Open space, and the builder itself never blocks.
    assert!(build(&mut sim, rig, "fx_station", Some(v(3000, 3000))));
    assert!(sim.production.is_deploying(rig));
}

#[test]
fn the_ghost_rule_is_the_sims_rule() {
    use super::site::{SiteError, check_site, footprint, view_obstacles};
    let mut sim = game(true);
    let rig = spawn(&mut sim, "fx_rig", v(0, 0));
    spawn(&mut sim, "fx_yard", v(1000, 0));
    fund(&mut sim, 5000);
    let db = sim.content().unwrap().clone();
    let what = key(&sim, "fx_station");
    let view = sim.view();
    let bounds = (v(-8192, -8192), v(8192, 8192));
    let status = |at| check_site(&db, Some(&bounds), what, at, view_obstacles(&db, &view, Some(rig)));
    assert_eq!(status(v(3000, 3000)), Ok(()));
    assert_eq!(status(v(1000, 20)), Err(SiteError::Blocked));
    assert_eq!(status(v(8200, 0)), Err(SiteError::OffMap));
    // Just clear of the yard's footprint plus the station's.
    let gap = footprint(&db, what) + footprint(&db, key(&sim, "fx_yard"));
    assert_eq!(status(Vec3 { x: v(1000, 0).x + gap + Fixed::ONE, ..v(0, 0) }), Ok(()));
    // The sim agrees on each.
    for (at, ok) in [(v(3000, 3000), true), (v(1000, 20), false), (v(8200, 0), false)] {
        assert_eq!(build(&mut sim, rig, "fx_station", Some(at)), ok, "{at:?}");
    }
}

/// SIM-21: the structure goes up at the chosen point, the rig parks beside it
/// (outside the footprint, neither pushed), and leaves when done.
#[test]
fn rig_parks_beside_its_site_and_neither_is_pushed() {
    let fake = sta_content::fake::db();
    let mut features = fake.features().clone();
    features.pay_on_queue = true;
    let mut rig = UnitDef::new("fx_rig", "constructionrig");
    rig.race = "fx".into();
    rig.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
    rig.hull = Fixed::from_int(100);
    rig.radius = Fixed::from_int(60); // body 45
    let mut b = ContentDb::builder().profile(fake.profile()).features(features).unit(rig);
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        if u.odf == "fx_station" {
            u.radius = Fixed::from_int(200); // body 150
        }
        b = b.unit(u);
    }
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::new(b.build().unwrap()),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    });
    let rig = spawn(&mut sim, "fx_rig", v(0, 0));
    fund(&mut sim, 1500);
    let site = v(600, 0);
    assert!(build(&mut sim, rig, "fx_station", Some(site)));
    let gap = |sim: &Sim, id| {
        let p = sim.unit(id).unwrap().pos;
        let (dx, dz) = (p.x - site.x, p.z - site.z);
        (dx * dx + dz * dz).sqrt().to_f32() as f64
    };
    let mut log = Vec::new();
    run(&mut sim, 300, &mut log);
    let station = EntityId(rig.0 + 1);
    assert_eq!(sim.unit(station).unwrap().pos, site, "the structure stands on the chosen point");
    // Beside the footprint: outside station body plus rig body, a gap and the
    // deploy reach from it.
    let ring = 150.0 + 45.0 + 10.0;
    let d = gap(&sim, rig);
    // Welding now holds at the deployment boundary instead of coasting closer
    // after BuildStarted. Its outer limit is the rig's authored deploy reach.
    let model = crate::kinematics::Model::for_content(sim.content.as_deref().unwrap());
    let reach = deploy_reach(&sim.unit(rig).unwrap().stats, model).to_f32() as f64;
    assert!(d >= 150.0 + 45.0 && d <= ring + reach + 1.0, "rig {d} from the site");
    let rig_at = sim.unit(rig).unwrap().pos;
    run(&mut sim, 2400, &mut log);
    assert_eq!(sim.unit(rig).unwrap().pos, rig_at, "the rig is not pushed while it welds");
    assert_eq!(sim.unit(station).unwrap().pos, site);
    assert_eq!(sim.unit(station).unwrap().progress, None, "built");
    // Afterwards the rig leaves without touching the structure.
    let to = Order::Move { units: vec![rig], to: v(0, 600), queue: false, mode: None };
    sim.step(&[cmd(P0, 9, CommandKind::Order(to))]);
    for i in 0..600 {
        sim.step(&[]);
        let g = gap(&sim, rig);
        // The rig faces the structure and drifts ahead a little as it turns
        // away; it never gets more than 20 units into the structure's body (own
        // structures are not solid to their owner's craft).
        assert!(g >= 130.0, "rig inside the structure: {g} at {i}, rig {:?} was {rig_at:?}", sim.unit(rig).unwrap().pos);
    }
}

#[test]
fn square_footprint_overlap_refuses_diagonal_encroachment_and_preserves_reservation() {
    let mut sim = game(true);
    let rig = spawn(&mut sim, "fx_rig", v(-1000, -1000));
    let yard = spawn(&mut sim, "fx_yard", v(1000, 1000));
    fund(&mut sim, 5000);
    let what = key(&sim, "fx_station");
    let db = sim.content().unwrap().clone();
    let gap = site::footprint(&db, what) + site::footprint(&db, sim.unit(yard).unwrap().def);
    let centre = sim.unit(yard).unwrap().pos;
    let diagonal = Vec3 {
        x: centre.x + gap - Fixed::ONE,
        z: centre.z + gap - Fixed::ONE,
        ..centre
    };
    let cash = dilithium(&sim);
    assert!(
        !build(&mut sim, rig, "fx_station", Some(diagonal)),
        "diagonal squares overlap even when circles would clear"
    );
    assert_eq!(dilithium(&sim), cash);
    let valid = v(3000, 3000);
    assert!(build(&mut sim, rig, "fx_station", Some(valid)));
    let reserved = sim.production.view(&db, &sim.units);
    let cash = dilithium(&sim);
    assert!(!build(&mut sim, rig, "fx_station", Some(diagonal)));
    assert_eq!(dilithium(&sim), cash);
    assert_eq!(
        sim.production.view(&db, &sim.units),
        reserved,
        "bad replacement keeps old site"
    );
    let second = spawn(&mut sim, "fx_rig", v(-2000, -2000));
    assert!(
        !build(&mut sim, second, "fx_station", Some(valid)),
        "pending site reserves its square"
    );
}

#[test]
fn square_bounds_allow_edge_contact_but_reject_one_bit_overlap_and_map_regions() {
    use site::{Bounds, SiteError, check_bounds};
    let a = Bounds::centered(v(0, 0), Fixed::from_int(50), Fixed::from_int(50));
    let edge = Bounds::centered(v(100, 0), Fixed::from_int(50), Fixed::from_int(50));
    assert_eq!(check_bounds(None, a, [edge]), Ok(()));
    let tiny = Bounds {
        min: (edge.min.0 - Fixed::from_bits(1), edge.min.1),
        ..edge
    };
    assert_eq!(check_bounds(None, a, [tiny]), Err(SiteError::Blocked));
    let mut sim = game(true);
    let rig = spawn(&mut sim, "fx_rig", v(-1000, -1000));
    fund(&mut sim, 5000);
    sim.regions.push(sta_content::Region {
        kind: sta_content::RegionKind::Nebula,
        odf: String::new(),
        shape: sta_content::RegionShape::Box {
            min: v(500, 500),
            max: v(1500, 750),
        },
    });
    assert!(!build(&mut sim, rig, "fx_station", Some(v(1490, 740))));
    assert!(!sim.production.is_deploying(rig));
    assert_eq!(dilithium(&sim), Fixed::from_int(5000));
}

#[test]
fn a_model_less_resource_blocks_its_displayed_field_footprint() {
    let mut sim = game(true);
    let rig = spawn(&mut sim, "fx_rig", v(-1000, -1000));
    spawn(&mut sim, "fx_moon", v(1000, 1000));
    fund(&mut sim, 5000);
    // This fake resource has no authored body radius. Its displayed field
    // half-extent is 100, beyond the ordinary model-less craft fallback.
    assert!(!build(&mut sim, rig, "fx_station", Some(v(1120, 1120))));
    assert_eq!(dilithium(&sim), Fixed::from_int(5000));
    assert!(!sim.production.is_deploying(rig));
}

#[test]
fn cancel_waiting_and_active_jobs_preserves_order_and_refunds_only_payments() {
    for prepaid in [false, true] {
        let mut sim = game(prepaid);
        let yard = spawn(&mut sim, "fx_yard", v(0, 0));
        fund(&mut sim, 1500);
        assert!(build(&mut sim, yard, "fx_frigate", None));
        assert!(build(&mut sim, yard, "fx_cruiser", None));
        assert!(build(&mut sim, yard, "fx_frigate", None));
        let jobs = sim.production_view().remove(0).jobs;
        assert_eq!(dilithium(&sim), Fixed::from_int(if prepaid { 400 } else { 1250 }));

        let cancel = |slot: u32| cmd(P0, slot, CommandKind::Order(Order::CancelBuild {
            builder: yard,
            slot,
            job: jobs[slot as usize].queue_id.unwrap(),
        }));
        assert!(!sim.step(&[cancel(1)]).events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
        let remaining = sim.production_view().remove(0).jobs;
        assert_eq!([remaining[0].queue_id, remaining[1].queue_id], [jobs[0].queue_id, jobs[2].queue_id]);
        assert_eq!(dilithium(&sim), Fixed::from_int(if prepaid { 1000 } else { 1250 }));

        let out = sim.step(&[cancel(0)]);
        assert!(out.events.contains(&SimEvent::BuildStarted { builder: yard, what: jobs[2].def }));
        let remaining = sim.production_view().remove(0).jobs;
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].queue_id, jobs[2].queue_id);
        assert!(remaining[0].started && remaining[0].paid);
        assert_eq!(remaining[0].progress, Fixed::ZERO);
        assert_eq!(dilithium(&sim), Fixed::from_int(1250));
    }
}

/// A game whose classes `locked` refuse to leave a build queue (`allowBuildQueuePop` off).
fn game_with_locked(locked: &[&str]) -> Sim {
    let base = content(false);
    let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        u.fleet_policy.lock_queue = locked.contains(&u.odf.as_str());
        b = b.unit(u);
    }
    game_with_content(Arc::new(b.build().unwrap()))
}

/// `allowBuildQueuePop` (Fleet Operations hooks, static): the queued item's class refuses the
/// cancel, the builder's does not.
#[test]
fn cancel_asks_the_class_of_the_queued_item() {
    for (locked, first, second) in [("fx_yard", true, true), ("fx_cruiser", true, false)] {
        let mut sim = game_with_locked(&[locked]);
        let yard = spawn(&mut sim, "fx_yard", v(0, 0));
        fund(&mut sim, 5000);
        assert!(build(&mut sim, yard, "fx_frigate", None));
        assert!(build(&mut sim, yard, "fx_cruiser", None));
        let jobs = sim.production_view().remove(0).jobs;
        for (slot, taken) in [(1, second), (0, first)] {
            let out = sim.step(&[cmd(P0, slot, CommandKind::Order(Order::CancelBuild {
                builder: yard, slot, job: jobs[slot as usize].queue_id.unwrap(),
            }))]);
            assert_eq!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), taken, "{locked} slot {slot}");
        }
        let left: Vec<_> = sim.production_view().into_iter().flat_map(|p| p.jobs).map(|j| j.def).collect();
        assert_eq!(left, if second { vec![] } else { vec![jobs[1].def] }, "{locked}");
    }
}

/// A stop drops the queue but the builds whose class refuses it, which go on; the builder's own
/// class does not matter.
#[test]
fn a_stop_leaves_the_locked_items_of_a_queue() {
    for (locked, stays) in [("fx_yard", false), ("fx_cruiser", true)] {
        let mut sim = game_with_locked(&[locked]);
        let yard = spawn(&mut sim, "fx_yard", v(0, 0));
        fund(&mut sim, 5000);
        for what in ["fx_frigate", "fx_cruiser", "fx_frigate"] {
            assert!(build(&mut sim, yard, what, None));
        }
        let jobs = sim.production_view().remove(0).jobs;
        sim.step(&[cmd(P0, 9, CommandKind::Order(Order::Stop { units: vec![yard] }))]);
        let left: Vec<_> = sim.production_view().into_iter().flat_map(|p| p.jobs).map(|j| j.queue_id).collect();
        assert_eq!(left, if stays { vec![jobs[1].queue_id] } else { vec![] }, "{locked}");
    }
}

#[test]
fn cancel_rejects_stale_slots_foreign_builders_and_same_class_replacements() {
    let mut sim = game(true);
    let yard = spawn(&mut sim, "fx_yard", v(0, 0));
    fund(&mut sim, 1000);
    assert!(build(&mut sim, yard, "fx_frigate", None));
    assert!(build(&mut sim, yard, "fx_frigate", None));
    let jobs = sim.production_view().remove(0).jobs;
    let cancel = |slot: u32, player: PlayerId| cmd(player, slot, CommandKind::Order(Order::CancelBuild {
        builder: yard,
        slot,
        job: jobs[slot as usize].queue_id.unwrap(),
    }));
    let assert_no_effect = |sim: &mut Sim, command: Command| {
        let mut baseline = sim.clone();
        baseline.step(&[]);
        let event = SimEvent::Rejected { player: command.player, seq: command.seq };
        assert!(sim.step(&[command]).events.contains(&event));
        assert_eq!(sim.digest(), baseline.digest());
    };
    assert_no_effect(&mut sim, cancel(1, PlayerId(1)));
    assert!(!sim.step(&[cancel(0, P0)]).events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert_no_effect(&mut sim, cancel(1, P0));
    assert!(build(&mut sim, yard, "fx_frigate", None));
    assert_no_effect(&mut sim, cancel(0, P0));
    assert_no_effect(&mut sim, cancel(1, P0));

    sim.step(&[cmd(P0, 2, CommandKind::Order(Order::Stop { units: vec![yard] }))]);
    assert_no_effect(&mut sim, cancel(0, P0));
    let content = Arc::clone(sim.content().unwrap());
    let mut resumed = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
    assert!(build(&mut resumed, yard, "fx_frigate", None));
    assert_no_effect(&mut resumed, cancel(0, P0));
}

#[test]
fn a_rotated_yard_guides_a_new_hull_out_before_rally_steering() {
    let base = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(sta_content::Profile::Sta2Classic).features(base.features().clone());
    for weapon in base.weapons() { b = b.weapon(weapon.clone()); }
    for unit in base.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_yard" {
            unit.radius = Fixed::from_int(90);
            unit.launch = Some(sta_content::LaunchPoint {
                offset: (Fixed::from_int(10), Fixed::ZERO), height: Fixed::ZERO,
                dir: (Fixed::ZERO, Fixed::ONE), clear: Fixed::from_int(135), node: Some("bay".into()),
            });
        } else if unit.odf == "fx_frigate" {
            unit.radius = Fixed::from_int(25);
            unit.build.ticks = 4;
        }
        b = b.unit(unit);
    }
    let db = Arc::new(b.build().unwrap());
    let mut sim = game_with_content(db.clone());
    let yard = spawn(&mut sim, "fx_yard", Vec3::ZERO);
    sim.units.get_mut(yard).unwrap().heading = (Fixed::ONE, Fixed::ZERO);
    fund(&mut sim, 5000);
    let ship = sim.units.next_id();
    assert!(build(&mut sim, yard, "fx_frigate", None));
    for _ in 0..10 {
        if sim.units.contains(ship) { break; }
        sim.step(&[]);
    }
    assert!(sim.repairs.guided(ship));
    let destination = v(-400, 600);
    sim.step(&[cmd(P0, 99, CommandKind::Order(Order::Move {
        units: vec![ship], to: destination, queue: false, mode: None,
    }))]);
    assert!(sim.repairs.guided(ship), "a new order must not cancel the output corridor");
    let mut copy = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    for _ in 0..200 {
        let start = sim.units.get(ship).unwrap().pos;
        sim.step(&[]);
        copy.step(&[]);
        let end = sim.units.get(ship).unwrap().pos;
        assert!(end.x >= start.x && end.x - start.x < Fixed::from_int(20));
        assert_eq!(end.z, Fixed::from_int(-10));
        if !sim.repairs.guided(ship) { break; }
    }
    assert_eq!(sim.digest(), copy.digest());
    assert!(!sim.repairs.guided(ship));
    assert!(sim.units.get(ship).unwrap().pos.x > Fixed::from_int(115));
    for _ in 0..1800 { sim.step(&[]); }
    assert!(sim.units.get(ship).unwrap().pos.x < Fixed::ZERO, "the new order must survive launch");
}

/// A map barrier across the way out pushes the hull back every tick: it is let go there and steers for itself, or it
/// would stand at the barrier for good with every later hull of that yard.
#[test]
fn a_new_hull_whose_way_out_is_shut_by_a_field_is_let_go() {
    let base = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(sta_content::Profile::Sta2Classic).features(base.features().clone());
    for weapon in base.weapons() { b = b.weapon(weapon.clone()); }
    for unit in base.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_yard" {
            unit.radius = Fixed::from_int(90);
            unit.build_radius = Fixed::from_int(300);
            unit.launch = Some(sta_content::LaunchPoint {
                offset: (Fixed::ZERO, Fixed::ZERO), height: Fixed::ZERO,
                dir: (Fixed::ZERO, Fixed::ONE), clear: Fixed::from_int(135), node: Some("bay".into()),
            });
        } else if unit.odf == "fx_frigate" {
            unit.radius = Fixed::from_int(25);
            unit.build.ticks = 4;
        }
        b = b.unit(unit);
    }
    let db = Arc::new(b.build().unwrap());
    let edge = Fixed::from_int(500);
    // A round field, and a straight barrier along the edge of the map.
    for shape in [
        sta_content::RegionShape::Sphere { centre: v(400, 0), radius: Fixed::from_int(200) },
        sta_content::RegionShape::Box { min: v(200, -2000), max: v(500, 2000) },
    ] {
        let what = format!("{shape:?}");
        let map = sta_content::MapDef {
            bounds: (Vec3 { y: Fixed::from_int(-500), ..v(-2000, -2000) }, Vec3 { x: edge, y: Fixed::from_int(500), z: Fixed::from_int(2000) }),
            regions: vec![sta_content::Region { kind: sta_content::RegionKind::AsteroidField, odf: String::new(), shape }],
            ..sta_content::MapDef::empty()
        };
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human };
        let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: Arc::clone(&db), players: vec![seat(0), seat(1)], options: GameOptions::default() });
        let yard = spawn(&mut sim, "fx_yard", Vec3::ZERO);
        sim.units.get_mut(yard).unwrap().heading = (Fixed::ONE, Fixed::ZERO);
        fund(&mut sim, 5000);
        let ship = sim.units.next_id();
        assert!(build(&mut sim, yard, "fx_frigate", None));
        for _ in 0..10 {
            if sim.units.contains(ship) { break; }
            sim.step(&[]);
        }
        assert!(sim.repairs.guided(ship), "{what}");
        sim.step(&[cmd(P0, 99, CommandKind::Order(Order::Move { units: vec![ship], to: v(-900, 600), queue: false, mode: None }))]);
        for _ in 0..1800 { sim.step(&[]); }
        assert!(!sim.repairs.guided(ship), "{what}");
        let at = sim.units.get(ship).unwrap().pos;
        assert!(at.x < Fixed::from_int(-600), "{what}: still at {:?}", at.to_f32());
    }
}

/// A stock Armada II yard (invented: collision radius 90, shield outline 120 by 300 along its
/// launch axis, class radius `class_radius`) has built a frigate; the frigate is stepped until the
/// guided exit leg ends. Returns the sim and the hull.
fn released_from_outline_yard(class_radius: i32) -> (Sim, EntityId) {
    let base = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(sta_content::Profile::Sta2Classic).features(base.features().clone());
    for weapon in base.weapons() { b = b.weapon(weapon.clone()); }
    for unit in base.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_yard" {
            unit.radius = Fixed::from_int(90);
            unit.build_radius = Fixed::from_int(class_radius);
            unit.launch = Some(sta_content::LaunchPoint {
                offset: (Fixed::from_int(10), Fixed::ZERO), height: Fixed::ZERO,
                dir: (Fixed::ZERO, Fixed::ONE), clear: Fixed::from_int(135), node: Some("bay".into()),
            });
            unit.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: Vec3::ZERO, axes: Vec3::from_f32([120.0, 80.0, 300.0]) });
        } else if unit.odf == "fx_frigate" {
            unit.radius = Fixed::from_int(25);
            unit.build.ticks = 4;
        }
        b = b.unit(unit);
    }
    let db = Arc::new(b.build().unwrap());
    let mut sim = game_with_content(db);
    let yard = spawn(&mut sim, "fx_yard", Vec3::ZERO);
    sim.units.get_mut(yard).unwrap().heading = (Fixed::ONE, Fixed::ZERO);
    // The test turns the yard after it appeared: it takes its rally point anew.
    sim.production.restore_kept_rallies(Vec::new());
    fund(&mut sim, 5000);
    let ship = sim.units.next_id();
    assert!(build(&mut sim, yard, "fx_frigate", None));
    for _ in 0..10 {
        if sim.units.contains(ship) { break; }
        sim.step(&[]);
    }
    assert!(sim.repairs.guided(ship));
    for _ in 0..400 {
        sim.step(&[]);
        if !sim.repairs.guided(ship) { break; }
    }
    assert!(!sim.repairs.guided(ship));
    (sim, ship)
}

/// The Armada II family's hull is let go where the engine's leg ends, 1.1 times the two class
/// radii along the node's axis, with no extra push out of the outline (read from the executable,
/// static). Here the class radius (invented, 100) is smaller than the outline, so the leg ends
/// inside it; the hull is let go on the launch line there.
#[test]
fn a_new_hull_is_let_go_at_the_end_of_the_exit_leg_even_inside_its_builders_outline() {
    let (sim, ship) = released_from_outline_yard(100);
    // 1.1 * (100 + 25) = 137.5 along the node's axis (the bay sits 10 to the side).
    let at = sim.units.get(ship).unwrap().pos;
    assert!((at.x - Fixed::from_f64(137.5)).abs() < Fixed::from_int(5), "let go at {:?}", at.to_f32());
    assert!((at.z - Fixed::from_int(-10)).abs() < Fixed::from_int(2), "off the launch line: {:?}", at.to_f32());
}

/// With the class radius spanning the outline (as real content gives it: the class sphere is the
/// largest radius of the shield ellipsoid), the leg ends beyond the outline and the hull leaves
/// cleanly after the release: no step jumps it and it never turns back through the outline while it drives on to its rally point.
#[test]
fn a_hull_released_beyond_the_outline_drives_on_without_a_jump() {
    let (mut sim, ship) = released_from_outline_yard(300);
    let released = sim.units.get(ship).unwrap().pos;
    assert!(released.x > Fixed::from_int(300), "released at {:?}", released.to_f32());
    let mut last = released;
    for _ in 0..200 {
        sim.step(&[]);
        let now = sim.units.get(ship).unwrap().pos;
        assert!((now.x - last.x).abs() < Fixed::from_int(10) && (now.z - last.z).abs() < Fixed::from_int(10), "jumped from {:?} to {:?}", last.to_f32(), now.to_f32());
        assert!(now.x >= last.x, "went back through the outline: {:?} to {:?}", last.to_f32(), now.to_f32());
        last = now;
    }
}

/// `allowBuildQueuePop` keeps queue items; a rig on its way to build such a station gives the job up,
/// with its refund, like any other (the hooks ask the build in work and the queue, static).
#[test]
fn a_rig_gives_up_a_locked_station_it_has_not_begun() {
    let away = |rig| Order::Move { units: vec![rig], to: v(0, 300), queue: false, mode: None };
    let stop = |rig| Order::Stop { units: vec![rig] };
    for order in [&away as &dyn Fn(EntityId) -> Order, &stop] {
        let mut sim = game_with_locked(&["fx_station"]);
        let rig = spawn(&mut sim, "fx_rig", v(0, 0));
        fund(&mut sim, 1500);
        assert!(build(&mut sim, rig, "fx_station", Some(v(400, 0))));
        assert!(sim.production.is_deploying(rig));
        sim.step(&[cmd(P0, 9, CommandKind::Order(order(rig)))]);
        assert!(!sim.production.is_deploying(rig));
        assert_eq!(dilithium(&sim), Fixed::from_int(1500));
    }
}
