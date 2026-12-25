//! Synthetic mounted ownership families. No extension binaries or module
//! declarations are installed, and the child only overrides one class.
use std::{fs, path::PathBuf, sync::Arc};
use sta_content::{ContentDb, MapDef, MapObject, OdfIndex, Profile};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::{Sim, SimEvent, WorldSource};
use sta_sim::command::{Command, CommandKind, Edit, Order, Target};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, GameSetup, PlayerSetup};

fn load(profile: Profile, borg: &str) -> Arc<ContentDb> {
    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    let tmp = Fixture(std::env::temp_dir().join(format!("sta64-variants-{}-{:?}", std::process::id(), std::thread::current().id())));
    let mods = tmp.0.join("Data/Mods");
    let base = mods.join("Base/odf");
    let child = mods.join("Child/odf");
    fs::create_dir_all(&base).unwrap();
    fs::create_dir_all(&child).unwrap();
    fs::write(mods.join("Base/info.ini"), "[mod]\nstandalone=1\n").unwrap();
    fs::write(mods.join("Child/info.ini"), "[mod]\nParentMod=Base\n").unwrap();
    fs::write(base.join("races.odf"), "numberOfRaces=3\nrace0=fed\nrace1=borg\nrace2=kling").unwrap();
    fs::write(base.join("fed.odf"), "name=fed\nfactionTextureSuffix=_missing").unwrap();
    fs::write(base.join("borg.odf"), format!("name=Borg\n{borg}\n")).unwrap();
    fs::write(base.join("kling.odf"), "#include \"culture.odf\"\nname=kling").unwrap();
    fs::write(base.join("culture.odf"), "factionTextureSuffix=\"_K\"").unwrap();
    for (name, max) in [("probe", 100), ("probe_b", 150), ("probe_k", 300), ("probe_b_k", 999)] {
        fs::write(base.join(format!("{name}.odf")), format!("classLabel=craft\nmaxHealth={max}\nmaxShields={max}\nmaxSpecialEnergy={max}\ncrewCost=40\nenginesHitPoints={max}\n")).unwrap();
    }
    fs::write(base.join("caller.odf"), "classLabel=craft\nmaxHealth=100\nmaxSpecialEnergy=100\nweapon1=call\nweaponHardPoints1=hp01\n").unwrap();
    fs::write(base.join("call.odf"), "classLabel=replaceweapon\nspecial=1\nshotDelay=1\ninitialShotDelayModifier=0\nreplacement0Class0=probe\nreplacementKeepOwner=1\nwarpIn=1\nwarpInSpeed=100\n").unwrap();
    fs::write(child.join("probe_b.odf"), "classLabel=craft\nmaxHealth=200\nmaxShields=200\nmaxSpecialEnergy=200\ncrewCost=80\nenginesHitPoints=200\n").unwrap();
    let vfs = sta_vfs::Vfs::mount_install(&tmp.0, Some("Child")).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    Arc::new(ContentDb::load_as(&vfs, profile, &index).unwrap().0)
}

#[test]
fn only_resolved_pairs_change_the_owner_policy() {
    for profile in Profile::ALL {
        let db = load(profile, "");
        if !profile.is_armada2() {
            assert!(!db.has_owner_variants());
            continue;
        }
        let key = db.key("probe").unwrap();
        let target = db.key("probe_b").unwrap();
        let disabled = load(profile, "factionTextureSuffix=\"\"");
        let invalid = load(profile, "factionTextureSuffix=\"../b\"");
        assert_eq!(disabled.owner_variant(key, "borg"), key);
        assert_eq!(invalid.digest(), disabled.digest());
        assert_eq!(db.owner_variant(key, "BORG"), target, "{profile:?}");
        assert_ne!(db.digest(), disabled.digest());
        assert_eq!(db.owner_variant(target, "kling"), db.key("probe_k").unwrap());
        assert_eq!(db.owner_variant(target, "fed"), key);
    }
}

#[test]
fn captures_rebase_without_stacking_and_preserve_the_damaged_ship() {
    let db = load(Profile::Fo4, "");
    let mut map = MapDef::empty();
    for (odf, owner, x) in [("probe", 0, 0), ("probe", 1, 100), ("probe_b", 2, 200), ("probe", 0, 300)] {
        map.objects.push(MapObject {
            odf: odf.into(), owner: Some(owner), pos: Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO },
            heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None,
        });
    }
    let setup = GameSetup {
        seed: 4, map: Arc::new(map), content: db.clone(),
        players: [(0, "fed"), (1, "borg"), (2, "kling")].into_iter().map(|(id, race)| PlayerSetup {
            id: PlayerId(id), team: TeamId(id), race: race.into(), control: Control::Idle,
        }).collect(), options: Default::default(),
    };
    let mut rec = Recorder::with_interval(&setup, 1);
    let initial = rec.sim().view();
    assert_eq!(initial.units[1].def, db.key("probe_b").unwrap());
    assert_eq!(initial.units[2].def, db.key("probe_k").unwrap());
    let mut old = initial.units[0].id;
    let cmd = |seq, edit| Command { player: PlayerId::SCRIPT, seq, kind: CommandKind::Edit(edit) };
    rec.step(&[
        cmd(0, Edit::Hull(old, Fixed::from_int(50))),
        cmd(1, Edit::UnitCrew(old, Fixed::from_int(17))),
        cmd(2, Edit::ShieldPercent(old, Fixed::ONE / Fixed::from_int(2))),
        cmd(3, Edit::SetEnergy(old, Fixed::from_int(25))),
    ]);
    for (seq, owner, name, max) in [(4, 1, "probe_b", 200), (5, 2, "probe_k", 300), (6, 0, "probe", 100)] {
        let mut restored = Sim::from_snapshot(&rec.sim().snapshot(), Some(db.clone())).unwrap();
        let commands = [cmd(seq, Edit::Team(old, PlayerId(owner)))];
        let out = rec.step(&commands);
        assert_eq!(restored.step(&commands).view.digest, out.view.digest);
        let new = out.events.iter().find_map(|ev| match ev {
            SimEvent::Replaced { old: id, new, select: true } if *id == old => Some(*new),
            _ => None,
        }).expect("one live handoff");
        assert!(out.view.unit(old).is_none());
        assert_eq!(out.view.units.len(), 4);
        let u = out.view.unit(new).unwrap();
        assert_eq!(u.def, db.key(name).unwrap());
        assert_eq!(u.owner, PlayerId(owner));
        assert_eq!(u.hull, [Fixed::from_int(max / 2), Fixed::from_int(max)]);
        assert_eq!(u.shields[0], [Fixed::from_int(max / 2), Fixed::from_int(max)]);
        assert_eq!(u.energy, Some([Fixed::from_int(max / 4), Fixed::from_int(max)]));
        assert_eq!(u.crew.unwrap()[0], Fixed::from_int(17));
        old = new;
    }
    let digest = rec.sim().digest();
    let replay = Replay::decode(&rec.finish().encode()).unwrap();
    assert_eq!(replay.play(db).unwrap().digest(), digest);
}

/// A craft that is still warping in is given to a side with a class of its own for it: the craft is exchanged
/// at once, as any other, and the flight ends with the old one, so it does not go back to the side that called
/// it in. A side without one leaves it its flight, and it goes back.
#[test]
fn an_exchanged_craft_stays_with_its_new_side_in_the_middle_of_its_warp_in() {
    let db = load(Profile::Fo4, "");
    let mut map = MapDef::empty();
    let corner = |xz, y| Vec3 { x: Fixed::from_int(xz), y: Fixed::from_int(y), z: Fixed::from_int(xz) };
    map.bounds = (corner(-2000, -500), corner(2000, 500));
    map.objects.push(MapObject {
        odf: "caller".into(), owner: Some(0), pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None,
    });
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 4, map: Arc::new(map), content: db.clone(),
        players: [(0, "fed"), (1, "borg"), (2, "fed")].into_iter().map(|(id, race)| PlayerSetup {
            id: PlayerId(id), team: TeamId(id), race: race.into(), control: Control::Idle,
        }).collect(), options: Default::default(),
    });
    let caller = sim.view().units[0].id;
    let point = Vec3 { x: Fixed::from_int(300), ..Vec3::ZERO };
    let call = Order::Special { units: vec![caller], slot: 0, target: Target::Point(point) };
    let out = sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(call) }]);
    let probe = db.key("probe").unwrap();
    let flying = out.view.units.iter().find(|u| u.def == probe).expect("called in").id;
    assert!(!sim.unit(flying).unwrap().owner.is_player(), "no side in flight");
    let play = |to: u8| {
        let mut sim = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        let mut commands = vec![Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::Team(flying, PlayerId(to))) }];
        for tick in 0..400 {
            let mut back = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap_or_else(|e| panic!("to {to}, tick {tick}: {e}"));
            assert_eq!(back.step(&commands).view.digest, sim.step(&commands).view.digest, "to {to}, tick {tick}");
            commands.clear();
        }
        let view = sim.view();
        let ship = view.units.iter().find(|u| u.id != caller).expect("still there").clone();
        (ship.id == flying, ship.def, ship.owner, sim.perceived_owner(ship.id))
    };
    assert_eq!(play(1), (false, db.key("probe_b").unwrap(), PlayerId(1), Some(PlayerId(1))), "exchanged");
    assert_eq!(play(2), (true, probe, PlayerId(0), Some(PlayerId(0))), "the flight goes on");
}
