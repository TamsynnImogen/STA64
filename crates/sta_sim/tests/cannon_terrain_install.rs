//! Set STA64_TEST_FO4_INSTALL to a Fleet Operations AssetVersion 40000 mount.

use std::{path::Path, sync::Arc};

use sta_content::{ContentDb, MapDef, OdfIndex, Profile};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order, Target};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

#[test]
fn mounted_cannon_imp_terrain_fire_keeps_the_targets_launch_position() {
    let Ok(root) = std::env::var("STA64_TEST_FO4_INSTALL") else { return };
    let vfs = sta_vfs::Vfs::mount_install(Path::new(&root), None).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), Profile::FleetOps4);
    let db = Arc::new(db);
    let n = Fixed::from_int;
    let plot = |z| Vec3 { z: n(z), ..Vec3::ZERO };
    for (weapon, prefix) in [("rom_silentresolve", "rom_serkas"), ("dom_tetrionsingularity", "dom_dreadnought")] {
        let key = db.key(weapon).unwrap();
        let caster = db.units().find(|unit| unit.odf.starts_with(prefix)
            && unit.hardpoints.iter().any(|mount| mount.weapon.key == key)).unwrap();
        let target = db.key("fed_venture").unwrap();
        let owner = PlayerId(0);
        let enemy = PlayerId(1);
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 11,
            map: Arc::new(MapDef::empty()),
            content: db.clone(),
            players: [(owner, caster.race.as_str()), (enemy, "unitedfederation")].into_iter().map(|(id, race)| {
                PlayerSetup { id, team: TeamId(id.0), race: race.into(), control: Control::Human }
            }).collect(),
            options: GameOptions::default(),
        });
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let gun = sim.spawn_def(caster.key, owner, Vec3::ZERO, ahead).unwrap();
        if weapon == "rom_silentresolve" {
            let research = db.key("romR_silentresolve").unwrap();
            sim.spawn_def(research, owner, plot(-1750), ahead).unwrap();
        }
        let start = plot(350);
        let victim = sim.spawn_def(target, enemy, start, ahead).unwrap();
        sim.step(&[]);
        let initial = sim.view().unit(victim).unwrap().pos;
        let slot = (0..8).find(|&slot| sta_sim::specials::a2_special_can_snap_to_entity(&sim.view(), &db, gun, slot)
            && sta_sim::specials::a2_special_target_ok(&sim.view(), &db, gun, slot, Target::Entity(victim)))
            .expect("authored artillery can target a visible ship");
        assert!(sta_sim::specials::a2_special_ready(&sim.view(), &db, gun, slot), "{weapon} is not ready");
        let out = sim.step(&[
            Command { player: owner, seq: 0, kind: CommandKind::Order(Order::Special {
                units: vec![gun], slot, target: Target::Entity(victim),
            }) },
            Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Position(victim, plot(1750))) },
        ]);
        assert!(out.events.contains(&SimEvent::Fired { shooter: gun, weapon: key, hardpoint:
            caster.hardpoints.iter().position(|mount| mount.weapon.key == key).unwrap() as u8,
            target: Target::Point(initial),
        }), "{weapon} {:?}", out.events);
        let mut back = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        let mut impact = None;
        for _ in 0..500 {
            let step = sim.step(&[]);
            let restored = back.step(&[]);
            assert_eq!(step.view.digest, restored.view.digest);
            assert_eq!(step.events, restored.events);
            if step.events.contains(&SimEvent::GroundImpact { weapon: key, at: initial }) {
                impact = Some(step.view.tick);
                break;
            }
        }
        assert!(impact.is_some(), "{weapon} did not land at the original coordinates");
        println!("{weapon}: hit the fixed aim point at tick {}", impact.unwrap());
    }
}
