//! Exercise the effective launcher after inheritance, including the point
//! where the simulation actually spends rounds and reports its HUD stores.
use std::sync::Arc;
use sta_content::{MapDef, MapObject, Profile};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::{Sim, SimEvent, WorldSource};
use sta_sim::command::{Command, CommandKind, Order};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, GameSetup, PlayerSetup};

fn battle(profile: Profile, second: bool) -> GameSetup {
    let weapons = format!("#include \"cost.odf\"\nclassLabel = cannon\nrange = 180\nshotDelay = 0.1\nordName = quiet\nquantumTorpedoCost = {}\n", u8::from(second));
    // Run by the craft controller: without one the shooter fires nothing on its own.
    let shooter = format!("classLabel = craft\naiName = \"{}\"\nmaxHealth = 500\nrangeScan = 500\nmaxPhotonTorpedoes = 3\nmaxQuantumTorpedoes = 1\nweapon1 = gun\n", sta_content::Controller::Craft.ai_name());
    let files = [
        ("shooter", shooter.as_str()),
        ("target", "classLabel = craft\nmaxHealth = 5000\n"),
        ("gun", weapons.as_str()),
        ("quiet", "classLabel = phaser\ndamageBase = 0\n"),
        ("cost", "photonTorpedoCost = 1\n"),
    ];
    let names = files[..4].iter().map(|(name, _)| name.to_string()).collect::<Vec<_>>();
    let (db, _) = sta_content::odf::load_with(profile, &Default::default(), &names, &mut |path, layer| {
        let stem = path.trim_end_matches(".odf");
        files.iter().find(|(key, _)| layer == 0 && *key == stem).map(|(_, text)| text.to_string())
    }).unwrap();
    let mut map = MapDef::empty();
    for (owner, odf, z) in [(0, "shooter", 0), (1, "target", 40)] {
        map.objects.push(MapObject {
            odf: odf.into(), owner: Some(owner), pos: Vec3 { z: Fixed::from_int(z), ..Vec3::ZERO },
            heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None,
        });
    }
    GameSetup {
        seed: 3, map: Arc::new(map), content: Arc::new(db),
        players: (0..2).map(|n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: String::new(), control: Control::Idle }).collect(),
        options: Default::default(),
    }
}

#[test]
fn inherited_debit_survives_firing_restore_and_replay() {
    // A1 has different craft definitions. Its parsing control lives in
    // sta_content/tests/launcher_costs.rs alongside all six digest checks.
    for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2() || *p == Profile::Native) {
        for second in [false, true] {
            let game = battle(profile, second);
            let mut rec = Recorder::with_interval(&game, 1);
            let view = rec.sim().view();
            let shooter = view.units[0].id;
            let target = view.units[1].id;
            let fire = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) };
            let count = |events: &[SimEvent]| events.iter().filter(|e| matches!(e, SimEvent::Fired { shooter: id, .. } if *id == shooter)).count();
            let mut shots = count(&rec.step(&[fire]).events);
            // Legacy launchers may take longer to acquire the first target.
            for _ in 0..240 {
                if shots != 0 { break; }
                shots += count(&rec.step(&[]).events);
            }
            assert_eq!(shots, 1, "{profile:?}");
            let mut restored = Sim::from_snapshot(&rec.sim().snapshot(), Some(game.content.clone())).unwrap();
            for _ in 0..240 {
                let tick = rec.step(&[]);
                shots += count(&tick.events);
                assert_eq!(restored.step(&[]).view.digest, tick.view.digest);
            }
            let stores = rec.sim().view().ammunition.stores_for(shooter).unwrap();
            let expected = if !second {
                assert_eq!(shots, 3, "{profile:?}");
                (0, 1)
            } else if profile.is_armada2() {
                assert!(shots > 3, "{profile:?} {shots}");
                (3, 1)
            } else {
                assert_eq!(shots, 1, "{profile:?}");
                (2, 0)
            };
            assert_eq!((stores[0][0], stores[1][0]), (Fixed::from_int(expected.0), Fixed::from_int(expected.1)));
            let digest = rec.sim().digest();
            let replay = Replay::decode(&rec.finish().encode()).unwrap();
            assert_eq!(replay.play(game.content).unwrap().digest(), digest);
        }
    }
}
