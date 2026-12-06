//! Verify the unchanged FO4Nexus Akira torpedo and McKinley resupply ODFs.

use std::{path::PathBuf, sync::Arc};

use sta_content::{ContentDb, MapDef, OdfIndex};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

#[test]
fn nexus_akira_spends_a_round_only_in_arc_and_mckinley_replaces_it() {
    let (Ok(nexus), Ok(parent)) = (std::env::var("STA64_TEST_NEXUS_PACKAGE"), std::env::var("STA64_TEST_FO4_INSTALL")) else {
        return;
    };
    let mut vfs = sta_vfs::Vfs::default();
    vfs.push_dir("Nexus".into(), PathBuf::from(nexus)).unwrap();
    vfs.push_dir("Fleet Ops 4.0".into(), PathBuf::from(parent).join("Data")).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let db = Arc::new(db);
    let key = |name: &str| db.key(name).unwrap();
    let weapon = key("nx_fedW_akiraY2");
    let full = Fixed::from_int(96);
    let launcher = db.weapon(weapon).unwrap();
    assert_eq!(launcher.ammunition_cost[0], Fixed::ONE);
    let arc = launcher.custom_arc.unwrap();
    assert!(!arc.cone);
    assert_eq!(arc.widths, [Fixed::from_int(120), Fixed::from_int(90)]);
    assert_eq!(db.unit(key("fed_akiraY")).unwrap().ammunition.capacity()[0], full);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 13,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: [(0, "unitedfederation"), (1, "borg")].into_iter().map(|(id, race)| PlayerSetup {
            id: PlayerId(id), team: TeamId(id), race: race.into(), control: Control::Human,
        }).collect(),
        options: GameOptions::default(),
    });
    let pos = |x, z| Vec3 { x: Fixed::from_int(x), z: Fixed::from_int(z), ..Vec3::ZERO };
    let akira = sim.spawn_def(key("fed_akiraY"), PlayerId(0), Vec3::ZERO, ahead).unwrap();
    let victim = sim.spawn_def(key("bor_detector"), PlayerId(1), pos(0, -400), ahead).unwrap();
    let edit = |seq, edit| Command { player: PlayerId::BENCH, seq, kind: CommandKind::Edit(edit) };
    let attack = Command {
        player: PlayerId(0), seq: 0,
        kind: CommandKind::Order(Order::Attack { units: vec![akira], target: victim }),
    };
    sim.step(&[edit(0, Edit::Engines(akira, false)), edit(1, Edit::Engines(victim, false)),
        edit(2, Edit::Weapons(victim, false)), edit(3, Edit::Immortal(victim, true))]);
    let fired = |events: &[SimEvent]| events.iter().any(|event| {
        matches!(event, SimEvent::Fired { shooter, weapon: key, .. } if *shooter == akira && *key == weapon)
    });
    assert!(!fired(&sim.step(&[attack]).events));
    for _ in 0..90 { assert!(!fired(&sim.step(&[]).events)); }
    assert_eq!(sim.view().ammunition.stores_for(akira).unwrap()[0][0], full);

    let moved = sim.step(&[edit(4, Edit::Position(victim, pos(0, 400)))]);
    let in_arc = fired(&moved.events) || (0..90).any(|_| fired(&sim.step(&[]).events));
    assert!(in_arc, "{:?}", sim.view().unit(akira));
    assert_eq!(sim.view().ammunition.stores_for(akira).unwrap()[0][0], full - Fixed::ONE);
    sim.step(&[edit(5, Edit::Weapons(akira, false))]);
    let yard = sim.spawn_def(key("fed_mckinley_yard"), PlayerId(0), pos(280, 0), ahead).unwrap();
    assert!(sim.view().unit(yard).is_some());

    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
    for _ in 0..25 {
        assert_eq!(sim.step(&[]).view.digest, restored.step(&[]).view.digest);
    }
    assert_eq!(sim.view().ammunition.stores_for(akira).unwrap()[0], [full, full]);
    println!("Nexus Akira 96 rounds, rear arc blocked, forward shot spent one, McKinley replenished it");
}
