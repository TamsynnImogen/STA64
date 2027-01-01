//! Synthetic lifecycle coverage for station-mounted research pods.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MoveStats, Profile, RepairAttachment, ResearchSlot, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Order};
use sta_sim::production::view::ResearchBlock;
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

fn n(value: i32) -> Fixed {
    Fixed::from_int(value)
}
fn at(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3 {
        x: n(x),
        y: n(y),
        z: n(z),
    }
}

fn game() -> Sim {
    let mut station = UnitDef::new("station", "research");
    station.hull = n(100);
    station.movement = MoveStats::from_f32(0.0, 0.0, 0.0, 0.0, 0.0);
    station.build.list = ["pod_a", "pod_b"].map(sta_content::DefRef::new).to_vec();
    station.research_slots = vec![
        ResearchSlot {
            node: "slot_a".into(),
            reserved_for: None,
            pose: Some(RepairAttachment {
                origin: at(10, 2, 4),
                axes: [at(1, 0, 0), at(0, 1, 0), at(0, 0, 1)],
            }),
        },
        ResearchSlot {
            node: "slot_b".into(),
            reserved_for: None,
            pose: Some(RepairAttachment {
                origin: at(-6, 3, 8),
                axes: [at(1, 0, 0), at(0, 1, 0), at(0, 0, 1)],
            }),
        },
    ];
    let pod = |name: &str| {
        let mut def = UnitDef::new(name, "pod");
        def.hull = n(20);
        def.build.ticks = 2;
        def
    };
    let mut yard = UnitDef::new("yard", "shipyard");
    yard.hull = n(100);
    yard.build.list.push(sta_content::DefRef::new("reward"));
    let mut reward = UnitDef::new("reward", "craft");
    reward.hull = n(10);
    reward.build.ticks = 2;
    let (tree, warnings) = sta_content::TechTree::parse(
        "tech1.tt",
        "station.odf 0\nyard.odf 0\npod_a.odf 1 station.odf\npod_b.odf 1 station.odf\nreward.odf 1 pod_a.odf\n",
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let content = Arc::new(
        ContentDb::builder()
            .profile(Profile::Sta2Classic)
            .unit(station)
            .unit(pod("pod_a"))
            .unit(pod("pod_b"))
            .unit(yard)
            .unit(reward)
            .tech_tree(tree)
            .build()
            .unwrap(),
    );
    let mut map = MapDef::empty();
    map.bounds = (at(-1000, -100, -1000), at(1000, 100, 1000));
    Sim::from_setup(&GameSetup {
        seed: 91,
        map: Arc::new(map),
        content,
        players: vec![PlayerSetup {
            id: PlayerId(0),
            team: TeamId(0),
            race: "synthetic".into(),
            control: Control::Human,
        }],
        options: GameOptions::default(),
    })
}

fn key(sim: &Sim, name: &str) -> sta_core::ContentKey {
    sim.content().unwrap().key(name).unwrap()
}
fn build(sim: &mut Sim, builder: EntityId, product: &str, seq: u32) -> bool {
    let what = key(sim, product);
    let command = Command {
        player: PlayerId(0),
        seq,
        kind: CommandKind::Order(Order::Build {
            builder,
            what,
            at: None,
        }),
    };
    !sim.step(&[command])
        .events
        .iter()
        .any(|event| matches!(event, sta_sim::SimEvent::Rejected { .. }))
}
fn research(sim: &Sim, station: EntityId) -> sta_sim::production::view::ResearchView {
    sim.production_view()
        .into_iter()
        .find(|row| row.builder == station)
        .unwrap()
        .research
        .unwrap()
}

#[test]
fn pods_use_authored_slots_and_survive_snapshot_and_despawn_lifecycle() {
    let mut sim = game();
    let station_def = key(&sim, "station");
    let station = sim
        .spawn_def(
            station_def,
            PlayerId(0),
            at(100, 7, 200),
            (Fixed::ONE, Fixed::ZERO),
        )
        .unwrap();
    assert!(build(&mut sim, station, "pod_a", 1));
    assert!(
        !build(&mut sim, station, "pod_a", 2),
        "duplicate is rejected while queued"
    );
    for _ in 0..3 {
        sim.step(&[]);
    }
    let first = research(&sim, station);
    assert_eq!(first.pods.len(), 1);
    assert_eq!(first.pods[0].slot, 0);
    assert_eq!(
        first.unavailable,
        vec![(key(&sim, "pod_a"), ResearchBlock::AlreadyResearched)]
    );
    assert_eq!(first.pods[0].axes[0], at(0, 0, -1));
    let pod_a = first.pods[0].entity;
    let pod = sim.unit(pod_a).unwrap();
    assert_eq!(pod.pos, at(104, 9, 190));
    assert_eq!(pod.heading, (Fixed::ONE, Fixed::ZERO));
    assert!(
        !build(&mut sim, station, "pod_a", 3),
        "duplicate is rejected after completion"
    );

    assert!(build(&mut sim, station, "pod_b", 4));
    for _ in 0..3 {
        sim.step(&[]);
    }
    assert_eq!(
        research(&sim, station)
            .pods
            .iter()
            .map(|pod| pod.slot)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    let pod_b = research(&sim, station).pods[1].entity;
    assert!(sim.despawn(pod_a, None));
    assert!(build(&mut sim, station, "pod_a", 5));
    for _ in 0..3 {
        sim.step(&[]);
    }
    assert_eq!(
        research(&sim, station)
            .pods
            .iter()
            .map(|pod| pod.slot)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    let replacement = research(&sim, station)
        .pods
        .iter()
        .find(|pod| pod.entity != pod_b)
        .copied()
        .unwrap();
    assert_eq!(replacement.slot, 0, "first freed authored slot is reused");

    let db = sim.content().unwrap().clone();
    let bytes = sim.snapshot();
    let restored = Sim::from_snapshot(&bytes, Some(db)).unwrap();
    assert_eq!(research(&restored, station), research(&sim, station));
    assert_eq!(restored.snapshot(), bytes);
    assert!(sim.despawn(station, None));
    assert!(sim.unit(pod_b).is_none());
    assert!(sim.unit(replacement.entity).is_none());
}

#[test]
fn only_a_finished_pod_satisfies_a_tech_prerequisite() {
    let mut sim = game();
    let heading = (Fixed::ZERO, Fixed::ONE);
    let station = sim
        .spawn_def(key(&sim, "station"), PlayerId(0), at(0, 0, 0), heading)
        .unwrap();
    let yard = sim
        .spawn_def(key(&sim, "yard"), PlayerId(0), at(500, 0, 0), heading)
        .unwrap();
    assert!(build(&mut sim, station, "pod_a", 1));
    assert!(!build(&mut sim, yard, "reward", 2));
    sim.step(&[]);
    assert!(build(&mut sim, yard, "reward", 3));
    let pod = research(&sim, station).pods[0].entity;
    assert!(sim.despawn(pod, None));
    assert!(!build(&mut sim, yard, "reward", 4));
}

#[test]
fn upgrade_research_replaces_the_matching_system_and_retains_its_prerequisites() {
    use sta_content::{DefRef, ResearchBuildSlot, SystemUpgrade, UpgradeSystem};
    use sta_core::ContentKey;

    // Content keys follow sorted definition names. Two distinct hardpoints
    // make it observable that the first built system need not be button zero.
    let mut station = UnitDef::new("station", "research");
    station.hull = n(100);
    station.build.list = vec![DefRef::new("engines2"), DefRef::new("shield2")];
    station.research_build = vec![
        ResearchBuildSlot { index: 0, primary: Some(ContentKey(0)), successors: vec![ContentKey(1), ContentKey(2)] },
        ResearchBuildSlot { index: 4, primary: Some(ContentKey(3)), successors: vec![ContentKey(4)] },
    ];
    station.research_slots = [10, 20].into_iter().map(|x| ResearchSlot {
        node: format!("slot_{x}"),
        reserved_for: None,
        pose: Some(RepairAttachment {
            origin: at(x, 2, 0),
            axes: [at(1, 0, 0), at(0, 1, 0), at(0, 0, 1)],
        }),
    }).collect();
    let upgrade = |name, system, tier, multiplier| {
        let mut pod = UnitDef::new(name, "pod");
        pod.hull = n(40);
        pod.build.ticks = 2;
        pod.system_upgrade = Some(SystemUpgrade { system, tier, multiplier });
        pod
    };
    let mut ship = UnitDef::new("ship", "craft");
    ship.hull = n(100);
    ship.shields.max = n(80);
    ship.movement.max_speed = n(100);
    ship.movement.combat_speed = n(60);
    ship.movement.warp_speed = n(250);
    let (tree, warnings) = sta_content::TechTree::parse("tech1.tt",
        "engines2.odf 1 station.odf\nengines3.odf 1 engines2.odf\nengines4.odf 2 engines2.odf engines3.odf\nshield2.odf 1 station.odf\nshield3.odf 1 shield2.odf\n");
    assert!(warnings.is_empty(), "{warnings:?}");
    let content = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(station)
        .unit(ship)
        .unit(upgrade("engines2", UpgradeSystem::Engines, 2, Fixed::from_f64(1.25)))
        .unit(upgrade("engines3", UpgradeSystem::Engines, 3, Fixed::from_f64(1.5)))
        .unit(upgrade("engines4", UpgradeSystem::Engines, 4, n(2)))
        .unit(upgrade("shield2", UpgradeSystem::Shields, 2, Fixed::from_f64(1.5)))
        .unit(upgrade("shield3", UpgradeSystem::Shields, 3, n(2)))
        .tech_tree(tree).build().unwrap());
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 21,
        map: Arc::new(MapDef::empty()),
        content: content.clone(),
        players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "test".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    let spawn = |sim: &mut Sim, name, pos| sim.spawn_def(key(sim, name), PlayerId(0), pos, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let station = spawn(&mut sim, "station", Vec3::ZERO);
    let ship = spawn(&mut sim, "ship", at(200, 0, 0));
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0,
        kind: CommandKind::Edit(sta_sim::command::Edit::MaxSpeed(ship, Some(n(20)))) }]);
    assert_eq!(sim.unit(ship).unwrap().stats.max_speed, n(20));

    assert!(!build(&mut sim, station, "engines4", 1));
    let finish = |sim: &mut Sim, what, seq| {
        assert!(build(sim, station, what, seq), "could not queue {what}");
        for _ in 0..3 { sim.step(&[]); }
    };
    finish(&mut sim, "shield2", 2);
    finish(&mut sim, "engines2", 3);
    let old = research(&sim, station).pods[1];
    assert_eq!(sim.unit(ship).unwrap().stats.max_speed, n(125));
    assert_eq!(sim.unit(ship).unwrap().stats.combat_speed, n(75));
    assert_eq!(sim.unit(ship).unwrap().stats.warp_speed, n(250));
    assert_eq!(research(&sim, station).build_slots, Some(vec![(0, key(&sim, "engines3")), (4, key(&sim, "shield3"))]));

    // The old pod keeps granting its benefits during construction and
    // reappears on cancellation without taking a different hardpoint.
    assert!(build(&mut sim, station, "engines3", 4));
    assert_eq!(research(&sim, station).replacing, Some(old.entity));
    assert_eq!(sim.unit(ship).unwrap().stats.max_speed, n(125));
    let row = sim.production_view().into_iter().find(|r| r.builder == station).unwrap();
    sim.step(&[Command {
        player: PlayerId(0), seq: 5,
        kind: CommandKind::Order(Order::CancelBuild { builder: station, slot: 0, job: row.jobs[0].queue_id.unwrap() }),
    }]);
    assert_eq!(research(&sim, station).replacing, None);
    assert_eq!(research(&sim, station).pods[1], old);
    finish(&mut sim, "engines3", 6);
    assert_eq!(sim.unit(ship).unwrap().stats.max_speed, n(150));
    assert_eq!(sim.unit(ship).unwrap().stats.combat_speed, n(90));
    assert_eq!(sim.unit(ship).unwrap().stats.warp_speed, n(250));
    assert!(sim.unit(old.entity).is_none());
    assert_eq!(research(&sim, station).pods[1].slot, old.slot);
    assert_eq!(research(&sim, station).build_slots.unwrap()[0], (0, key(&sim, "engines4")));
    finish(&mut sim, "engines4", 7);
    finish(&mut sim, "shield3", 8);
    assert_eq!(sim.unit(ship).unwrap().stats.max_speed, n(200));
    assert_eq!(sim.unit(ship).unwrap().shields.max, n(160));
    assert_eq!(research(&sim, station).unavailable,
        [(key(&sim, "engines4"), ResearchBlock::AlreadyResearched),
         (key(&sim, "shield3"), ResearchBlock::AlreadyResearched)]);

    // An independent live pod for the same team is the fallback.
    let lower = spawn(&mut sim, "engines2", at(270, 0, 0));
    let restored = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
    assert_eq!(sim.digest(), restored.digest());
    let mut sim = restored;
    let upgraded = research(&sim, station).pods[1].entity;
    sim.despawn(upgraded, None);
    assert_eq!(sim.unit(ship).unwrap().stats.max_speed, n(125));
    sim.despawn(lower, None);
    assert_eq!(sim.unit(ship).unwrap().stats.max_speed, n(100));

    // Map/script placements are visible and reflected in a snapshot before
    // the next tick, just like pods produced by the research queue.
    spawn(&mut sim, "engines2", at(270, 0, 0));
    assert_eq!(sim.unit(ship).unwrap().stats.max_speed, n(125));
    let restored = Sim::from_snapshot(&sim.snapshot(), sim.content().cloned()).unwrap();
    assert_eq!(restored.unit(ship).unwrap().stats.max_speed, n(125));
    assert_eq!(restored.digest(), sim.digest());
}

/// Two instances of the same yard may occupy different sockets. Their
/// queues remain independent while the root owns the physical links.
#[test]
fn attached_yards_reserve_slots_keep_queues_and_follow_the_root_across_saves() {
    use sta_sim::command::Edit;
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let mut lab = UnitDef::new("lab", "research");
        lab.hull = n(100);
        lab.build.list.push(sta_content::DefRef::new("yard"));
        lab.research_slots = [-120, 120].map(|x| ResearchSlot {
            node: format!("dock{x}"), reserved_for: None,
            pose: Some(RepairAttachment {
                origin: at(x, 0, 0), axes: [at(1, 0, 0), at(0, 1, 0), at(0, 0, 1)],
            }),
        }).to_vec();
        let mut yard = UnitDef::new("yard", "shipyard");
        yard.hull = n(60);
        let mut features = profile.features();
        features.pay_on_queue = true;
        yard.features = Some(features);
        yard.build.ticks = 3;
        yard.build.list.push(sta_content::DefRef::new("boat"));
        let mut boat = UnitDef::new("boat", "craft");
        boat.hull = n(15);
        boat.build.ticks = 40;
        boat.build.cost = vec![n(12)];
        let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features()).unit(lab).unit(yard).unit(boat).build().unwrap());
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 17, map: Arc::new(MapDef::empty()), content: db.clone(),
            players: [0, 1].map(|id| PlayerSetup {
                id: PlayerId(id), team: TeamId(id), race: "synthetic".into(), control: Control::Human,
            }).to_vec(), options: GameOptions::default(),
        });
        let root = sim.spawn_def(key(&sim, "lab"), PlayerId(0), at(500, 0, 500), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let owner = PlayerId(0);
        sim.step(&[Command {
            player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Cargo(owner, 0, n(60))),
        }]);
        let funds = |sim: &Sim| sim.view().player(owner).unwrap().resources[0];
        let initial = funds(&sim);
        assert!(build(&mut sim, root, "yard", 1));
        assert!(build(&mut sim, root, "yard", 2));
        assert!(!build(&mut sim, root, "yard", 3));
        for _ in 0..12 { sim.step(&[]); }
        let ids = sim.view().producer(root).unwrap().pods.clone();
        assert_eq!(ids.len(), 2, "{profile:?}");
        assert_eq!(sim.unit(ids[0]).unwrap().pos, at(380, 0, 500));
        assert_eq!(sim.unit(ids[1]).unwrap().pos, at(620, 0, 500));
        for (seq, &id) in ids.iter().enumerate() {
            assert!(build(&mut sim, id, "boat", seq as u32 + 4));
            assert_eq!(sim.view().producer(id).unwrap().queue, [key(&sim, "boat")]);
        }
        let mut peer = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        for _ in 0..50 {
            assert_eq!(peer.step(&[]).view.digest, sim.step(&[]).view.digest);
        }
        assert_eq!(sim.view().units.iter().filter(|u| u.def == key(&sim, "boat")).count(), 2);
        assert!(build(&mut sim, ids[0], "boat", 6));
        assert!(build(&mut sim, ids[1], "boat", 7));
        assert_eq!(funds(&sim), initial - n(48));
        let transfer = |seq, id, owner| Command {
            player: PlayerId::SCRIPT, seq, kind: CommandKind::Edit(Edit::Team(id, PlayerId(owner))),
        };
        sim.step(&[transfer(8, root, 1)]);
        // Both prepaid jobs refund to the previous owner, once each.
        assert_eq!(funds(&sim), initial - n(24));
        for &id in &ids {
            assert_eq!(sim.unit(id).unwrap().owner, PlayerId(1));
            assert!(sim.view().producer(id).is_none_or(|row| row.queue.is_empty()));
        }
        sim.step(&[transfer(9, ids[1], 0)]);
        assert_eq!(sim.view().producer(root).unwrap().pods, [ids[0]]);
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(sim.digest(), loaded.digest());
        assert!(loaded.despawn(root, None));
        assert!(loaded.unit(ids[0]).is_none());
        assert!(loaded.unit(ids[1]).is_some());
    }
}

/// Fleet Operations hooks: a pod whose class outlives its station stays with the old owner when the station changes
/// hands, and is no longer one of its pods. Other pods go with the station.
#[test]
fn a_pod_that_outlives_its_station_stays_with_the_old_owner() {
    use sta_sim::command::Edit;
    for outlives in [false, true] {
        let mut lab = UnitDef::new("lab", "research");
        lab.hull = n(100);
        lab.build.list.push(sta_content::DefRef::new("probe"));
        lab.research_slots = vec![ResearchSlot {
            node: "dock".into(), reserved_for: None,
            pose: Some(RepairAttachment { origin: at(50, 0, 0), axes: [at(1, 0, 0), at(0, 1, 0), at(0, 0, 1)] }),
        }];
        let mut probe = UnitDef::new("probe", "pod");
        probe.hull = n(20);
        probe.build.ticks = 2;
        probe.fleet_policy.keep_research = outlives;
        let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features()).unit(lab).unit(probe).build().unwrap());
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 17, map: Arc::new(MapDef::empty()), content: db.clone(),
            players: [0, 1].map(|id| PlayerSetup {
                id: PlayerId(id), team: TeamId(id), race: "synthetic".into(), control: Control::Human,
            }).to_vec(), options: GameOptions::default(),
        });
        let root = sim.spawn_def(key(&sim, "lab"), PlayerId(0), at(500, 0, 500), (Fixed::ZERO, Fixed::ONE)).unwrap();
        assert!(build(&mut sim, root, "probe", 1));
        for _ in 0..12 { sim.step(&[]); }
        let pods = sim.view().producer(root).unwrap().pods.clone();
        assert_eq!(pods.len(), 1);
        sim.step(&[Command { player: PlayerId::SCRIPT, seq: 2, kind: CommandKind::Edit(Edit::Team(root, PlayerId(1))) }]);
        assert_eq!(sim.unit(root).unwrap().owner, PlayerId(1));
        assert_eq!(sim.unit(pods[0]).unwrap().owner, PlayerId(u8::from(!outlives)));
        assert_eq!(sim.view().producer(root).map_or(0, |row| row.pods.len()), usize::from(!outlives));
        let loaded = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(sim.digest(), loaded.digest());
    }
}

/// A mounted alias must run the normal research lifecycle, including the
/// one-use hardpoint and deterministic restoration of a pending job.
#[test]
fn hybrid_host_retains_research_admission_and_restores_a_pending_pod() {
    use std::fs;
    const INFO: &str = include_str!("../../../tools/testbed/fixtures/hybrid/STA64Testbed_Hybrid/info.ini");
    const LAB: &str = include_str!("../../../tools/testbed/fixtures/hybrid/STA64Testbed_Hybrid/odf/terran/tb_t_research.odf");
    const RELAY: &str = include_str!("../../../tools/testbed/fixtures/hybrid/STA64Testbed_Hybrid/odf/terran/tb_relay.odf");
    struct Temp(std::path::PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    let dir = Temp(std::env::temp_dir().join(format!("sta-hybrid-{}", std::process::id())));
    let root = dir.0.join("Data");
    fs::create_dir_all(root.join("odf")).unwrap();
    fs::create_dir_all(root.join("techtree")).unwrap();
    // One synthetic SOD 1.93 null node. Research rejects a slot whose
    // model has no attachment pose, even when the ODF declares it.
    fs::create_dir_all(root.join("sod")).unwrap();
    let mut model = b"Storm3D_SW".to_vec();
    model.extend(1.93_f32.to_le_bytes());
    model.extend(b"\0\0\x01\0\0\0\x05\0pod01\0\0");
    for v in [1_f32, 0., 0., 0., 1., 0., 0., 0., 1., 12., 0., 0.] {
        model.extend(v.to_le_bytes());
    }
    model.extend([0; 4]);
    fs::write(root.join("sod/euresear.sod"), model).unwrap();
    fs::write(root.join("odf/tb_relay.odf"), RELAY).unwrap();
    fs::write(root.join("techtree/tech1.tt"), "lab.odf 0\ntb_relay.odf 1 lab.odf\n").unwrap();
    let load = |profile, info: &str, lab: &str| {
        fs::write(root.join("info.ini"), info.replace("ParentMod=STA64Testbed", "")).unwrap();
        fs::write(root.join("odf/lab.odf"), lab).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&dir.0, None).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        Arc::new(ContentDb::load_as(&vfs, profile, &index).unwrap().0)
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = load(profile, INFO, LAB);
        let station = db.unit(db.key("lab").unwrap()).unwrap();
        assert_eq!(station.class.0, "research", "{profile:?}");
        assert!(station.research_slots[0].pose.is_some());
        assert_eq!(station.raw.class_label(), Some("HybridBuild"));
        assert_eq!(station.research_slots[0].reserved_for.as_deref(), Some("tb_relay"));
        let native = load(profile, INFO, &LAB.replace("HybridBuild", "research"));
        assert_eq!(db.digest(), native.digest());
        let explicit = LAB.replace("buildItem0 = \"tb_relay\"", "buildItem0 = lab\nReSeArChItem56 = tb_relay\nresearchItem57 = lab\nsecondaryBuildItem0 = lab");
        assert_ne!(explicit, LAB);
        let db = load(profile, INFO, &explicit);
        let host = db.unit(db.key("lab").unwrap()).unwrap();
        assert_eq!(host.build.list.iter().map(|v| v.odf.as_str()).collect::<Vec<_>>(), ["tb_relay"]);
        assert!(host.research_build.is_empty());
        let ordinary = load(profile, INFO, &explicit.replace("HybridBuild", "research"));
        let ordinary = ordinary.unit(ordinary.key("lab").unwrap()).unwrap();
        assert_eq!(ordinary.build.list[0].odf, "lab");
        let invalid = load(profile, INFO, &format!("{LAB}\nresearchItem1 = lab\nresearchItem2 = missing"));
        assert!(invalid.unit(invalid.key("lab").unwrap()).unwrap().build.list.is_empty());
        let conflict = load(profile, INFO, &format!("{explicit}\nyardItem2 = \"fleet/TB_RELAY.ODF\""));
        assert!(conflict.unit(conflict.key("lab").unwrap()).unwrap().build.list.is_empty());
        assert_ne!(db.digest(), conflict.digest());
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 41, map: Arc::new(MapDef::empty()), content: db.clone(),
            players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "terran".into(), control: Control::Human }],
            options: GameOptions::default(),
        });
        let id = sim.spawn_def(key(&sim, "lab"), PlayerId(0), at(0, 0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        assert!(build(&mut sim, id, "tb_relay", 1));
        let job = sim.production_view().into_iter().find(|r| r.builder == id).unwrap().jobs[0].queue_id.unwrap();
        sim.step(&[Command { player: PlayerId(0), seq: 2, kind: CommandKind::Order(Order::CancelBuild { builder: id, slot: 0, job }) }]);
        assert!(build(&mut sim, id, "tb_relay", 3));
        assert!(!build(&mut sim, id, "tb_relay", 4));
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        for _ in 0..100 {
            sim.step(&[]);
            restored.step(&[]);
        }
        assert_eq!(research(&sim, id).pods.len(), 1);
        assert_eq!(research(&sim, id).pods[0].slot, 0);
        assert_eq!(sim.digest(), restored.digest());
    }
    let anonymous = LAB.replace("unitName", "description");
    let selected = load(Profile::Sta2Classic, INFO, &anonymous);
    assert!(selected.key("lab").is_some());
    for (profile, info) in [
        (Profile::Sta1Classic, INFO), (Profile::Native, INFO), (Profile::Sta2Classic, ""),
        (Profile::Fo4, &format!("{INFO}\nreject2=A2FOHybridBuild")),
        (Profile::Fo3, &format!("{INFO}\nreject2=A2FOFeaturePack")),
    ] {
        assert!(load(profile, info, &anonymous).key("lab").is_none(), "{profile:?}");
    }
}

/// Optional assembled testbed. Native parent movement data alone leaves
/// constructors immobile under the Armada II rules needed by this child.
#[test]
fn assembled_hybrid_testbed_can_move_a_constructor_and_complete_research() {
    let Some(root) = std::env::var_os("STA64_TEST_HYBRID_INSTALL") else { return };
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some("STA64Testbed_Hybrid")).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), Profile::Sta2Classic);
    let tree = db.tech_tree().unwrap();
    let has_base = sta_content::Owned::new("terran").with("tb_t_starbase", 1);
    assert!(tree.availability_for_builder(&db, "tb_t_research", "tb_t_constructor", &has_base, false).is_available());
    assert!(tree.allows_ai_build(&db, "tb_relay", "tb_t_research", &has_base.with("tb_t_research", 1), true));
    let mut map = MapDef::empty();
    map.bounds = (at(-4000, -500, -4000), at(4000, 500, 4000));
    let owner = PlayerId(0);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 41, map: Arc::new(map), content: Arc::new(db),
        players: vec![PlayerSetup { id: owner, team: TeamId(0), race: "terran".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    let facing = (Fixed::ZERO, Fixed::ONE);
    let ship = sim.spawn_def(key(&sim, "tb_t_constructor"), owner, Vec3::ZERO, facing).unwrap();
    let lab = sim.spawn_def(key(&sim, "tb_t_research"), owner, at(-1500, 0, 0), facing).unwrap();
    sim.step(&[Command { player: owner, seq: 0, kind: CommandKind::Order(Order::Move {
        units: vec![ship], to: at(0, 0, 1500), queue: false, mode: None,
    }) }]);
    assert!(build(&mut sim, lab, "tb_relay", 1));
    for _ in 0..120 { sim.step(&[]); }
    assert_ne!(sim.unit(ship).unwrap().pos, Vec3::ZERO);
    assert_eq!(research(&sim, lab).pods.len(), 1);
}
