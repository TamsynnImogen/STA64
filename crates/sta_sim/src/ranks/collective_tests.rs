//! Synthetic mounts exercise both the parent module declaration and inherited race ODF.
use super::*;
use crate::{
    WorldSource,
    command::{Command, CommandKind, Edit, Order},
    replay::{Recorder, Replay},
    setup::{Control, GameSetup, PlayerSetup},
};
use sta_content::{MapDef, OdfIndex};
use sta_core::{TeamId, Vec3};
use std::{fs, path::PathBuf, sync::{Arc, atomic::{AtomicUsize, Ordering}}};

const OWNER: PlayerId = PlayerId(0);
const OTHER: PlayerId = PlayerId(1);
const MODULE: &str = "required3=A2FOCollectiveXP";

struct Mount(PathBuf);

impl Mount {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let id = COUNT.fetch_add(1, Ordering::Relaxed);
        let mount = Self(std::env::temp_dir().join(format!("sta64-collective-xp-{}-{id}", std::process::id())));
        mount.write("Data/info.ini", "[mod]\nName=Fixture");
        mount.write("Data/Mods/Parent/info.ini", &format!("[mod]\nName=Parent\n[modules]\n{MODULE}"));
        mount.write("Data/Mods/Child/info.ini", "[mod]\nParentMod=Parent\nAssetVersion=50000");
        mount.write("Data/odf/races.odf", "numberOfRaces=1\nrace0=\"faction.odf\"");
        mount.write("Data/Mods/Parent/odf/flags.odf", "collectiveXP=1\ncollectiveXPModifier=2");
        mount.write("Data/Mods/Child/odf/faction.odf", "#include \"flags.odf\"\nname=\"guild\"\ninstantActionSlot=0");
        for (name, text) in [
            ("patrol", "classLabel=\"craft\"\nXPLevel=1\nnextRankClass=\"veteran\"\nnextRankXP=10\nbuildTime=1\ndilithiumCost=11"),
            ("veteran", "classLabel=\"craft\"\nXPLevel=2\noriginalClass=\"patrol\"\nnextRankClass=\"elite\"\nnextRankXP=20\nbuildTime=2\ndilithiumCost=22"),
            ("elite", "classLabel=\"craft\"\nXPLevel=3\noriginalClass=\"patrol\"\nbuildTime=3\ndilithiumCost=33"),
            ("yard", "classLabel=\"shipyard\"\nbuildItem0=\"patrol\""),
            ("gunship", "classLabel=\"craft\"\naiName=\"CraftProcess\"\nrangeScan=900\nweapon1=\"launcher\""),
            ("target", "classLabel=\"craft\"\nworthXP=75"),
        ] {
            mount.write(&format!("Data/odf/{name}.odf"), &format!("{text}\nmaxHealth=100\nmaxShields=0\n"));
        }
        mount.write("Data/odf/launcher.odf", "classLabel=\"cannon\"\nrange=800\nshotDelay=1\nordName=\"shot\"");
        mount.write("Data/odf/shot.odf", "classLabel=\"photontorpedo\"\ndamageBase=5000\nshotSpeed=5000\nlifespan=2");
        mount
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn load(&self, profile: Profile) -> Arc<ContentDb> {
        let vfs = sta_vfs::Vfs::mount_install(&self.0, Some("Child")).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        Arc::new(ContentDb::load_as(&vfs, profile, &index).unwrap().0)
    }
}

impl Drop for Mount {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn setup(db: Arc<ContentDb>, control: Control) -> GameSetup {
    GameSetup {
        seed: 17, map: Arc::new(MapDef::empty()), content: db, options: Default::default(),
        players: vec![
            PlayerSetup { id: OWNER, team: TeamId(0), race: "guild".into(), control },
            PlayerSetup { id: OTHER, team: TeamId(1), race: "stock".into(), control: Control::Human },
        ],
    }
}

fn fixed(n: i32) -> Fixed { Fixed::from_int(n) }

fn spawn(sim: &mut Sim, name: &str, owner: PlayerId) -> EntityId {
    sim.spawn_def(sim.content().unwrap().key(name).unwrap(), owner, Vec3::from_f32([1000.,0.,1000.]), (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn build(db: &ContentDb, yard: EntityId, seq: u32) -> Command {
    Command { player: OWNER, seq, kind: CommandKind::Order(Order::Build { builder: yard, what: db.key("patrol").unwrap(), at: None }) }
}

#[test]
fn inherited_opt_in_requires_a_valid_race_module_and_rank_chain() {
    let mount = Mount::new();
    let db = mount.load(Profile::Fo4);
    assert_eq!(db.collective_xp_modifier("GUILD"), Some(fixed(2)));
    assert_eq!(db.rank_family(db.key("veteran").unwrap()).unwrap().len(), 3);
    assert!(mount.load(Profile::Native).has_collective_xp());
    mount.write("Data/Mods/Child/info.ini", "[mod]\nParentMod=Parent\nAssetVersion=50000\n[Features]\ncollective_xp=off");
    assert!(!mount.load(Profile::Native).has_collective_xp());
    mount.write("Data/Mods/Child/info.ini", "[mod]\nParentMod=Parent\nAssetVersion=50000");
    assert!(!mount.load(Profile::Sta2Classic).has_collective_xp());
    mount.write("Data/Mods/Parent/odf/flags.odf", "collectiveXP=1");
    let default = mount.load(Profile::Fo4);
    assert_eq!(default.collective_xp_modifier("guild"), Some(Fixed::ONE));
    assert_ne!(default.digest(), db.digest());
    for flags in ["collectiveXP=0", "collectiveXP=0.5", "collectiveXP=1\ncollectiveXPModifier=NaN", "collectiveXP=1\ncollectiveXPModifier=-2"] {
        mount.write("Data/Mods/Parent/odf/flags.odf", flags);
        assert!(!mount.load(Profile::Fo4).has_collective_xp(), "{flags}");
    }
    mount.write("Data/Mods/Parent/odf/flags.odf", "collectiveXP=1");
    mount.write("Data/odf/elite.odf", "classLabel=\"craft\"\nXPLevel=4\noriginalClass=\"patrol\"");
    let skipped = mount.load(Profile::Fo4);
    assert!(skipped.rank_family(skipped.key("patrol").unwrap()).is_none());
    mount.write("Data/Mods/Parent/info.ini", "[mod]\nName=Parent");
    assert!(!mount.load(Profile::Fo4).has_collective_xp());
}

#[test]
fn award_without_a_fleet_waits_and_queue_class_is_fixed_for_each_owner() {
    let db = Mount::new().load(Profile::Fo4);
    // The default AI pays 75% per class, truncated to whole resources: 8 + 24.
    for (control, balance) in [(Control::Human, 456), (Control::Ai("fixture".into()), 468)] {
        let mut sim = Sim::from_setup(&setup(db.clone(), control));
        let gunship = spawn(&mut sim, "gunship", OWNER);
        let yard = spawn(&mut sim, "yard", OWNER);
        let enemy = spawn(&mut sim, "target", OTHER);
        let friend = spawn(&mut sim, "target", OWNER);
        sim.despawn(friend, Some(gunship));
        assert_eq!(sim.collective_experience(OWNER), Some((1, Fixed::ZERO)));
        sim.despawn(enemy, Some(gunship));
        assert_eq!(sim.experience(gunship), Fixed::ZERO);
        assert_eq!(sim.collective_experience(OWNER), Some((1, fixed(75))));
        sim.economy.set_stock(OWNER, [fixed(500); 4]);
        sim.step(&[build(&db, yard, 1)]);
        let patrol = spawn(&mut sim, "patrol", OWNER);
        sim.step(&[]);
        assert_eq!(sim.collective_experience(OWNER), Some((3, fixed(15))));
        assert!(sim.units.get(patrol).is_none());
        assert!(sim.units.iter().any(|u| db.name(u.def) == Some("veteran")));
        assert_eq!(sim.production.queue(yard)[0].0, db.key("patrol").unwrap());
        let saved = sim.snapshot();
        let marker = saved.windows(4).position(|bytes| bytes == b"CEXP").unwrap();
        let mut damaged = saved.clone();
        // Length, seat identifier and level are single-byte postcard values in this fixture.
        damaged[marker + 6] = 0;
        assert!(Sim::from_snapshot(&damaged, Some(db.clone())).is_err());
        let mut peer = Sim::from_snapshot(&saved, Some(db.clone())).unwrap();
        assert_eq!(peer.digest(), sim.digest());
        let queued = build(&db, yard, 2);
        assert_eq!(sim.step(std::slice::from_ref(&queued)).view.digest, peer.step(&[queued]).view.digest);
        assert_eq!(sim.production.queue(yard)[1].0, db.key("elite").unwrap());
        let elite = sim.units.iter().find(|u| db.name(u.def) == Some("elite")).unwrap().id;
        let transfer = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Team(elite, OTHER)) };
        assert_eq!(sim.step(std::slice::from_ref(&transfer)).view.digest, peer.step(&[transfer]).view.digest);
        assert_eq!(sim.units.get(elite).unwrap().owner, OTHER);
        assert_eq!(sim.collective_experience(OTHER), None);
        for _ in 0..220 {
            assert_eq!(sim.step(&[]).view.digest, peer.step(&[]).view.digest);
        }
        assert!(sim.production.queue(yard).is_empty());
        assert_eq!(sim.economy.stock_of(OWNER)[0], fixed(balance), "charged the admitted classes at the seat's price");
        assert_eq!(sim.collective_experience(OWNER), Some((3, fixed(15))));
    }
}

#[test]
fn a_recorded_combat_kill_and_ranked_build_replay_on_independently_loaded_content() {
    let mount = Mount::new();
    let db = mount.load(Profile::Fo4);
    let mut record = Recorder::with_interval(&setup(db.clone(), Control::Human), 1);
    let edit = |seq, e| Command { player: PlayerId::BENCH, seq, kind: CommandKind::Edit(e) };
    let spawn = |name, player, z| Edit::Spawn { odf: db.key(name).unwrap(), player,
        pos: Vec3::from_f32([1000.,0.,z]), heading: (Fixed::ZERO, Fixed::ONE) };
    record.step(&[edit(0, spawn("gunship", OWNER, 1000.)), edit(1, spawn("target", OTHER, 1100.)),
        edit(2, spawn("patrol", OWNER, 1250.)), edit(3, spawn("yard", OWNER, 1700.)),
        edit(4, Edit::Cargo(OWNER, 0, fixed(100)))]);
    let id = |name| record.sim().view().units.iter().find(|u| db.name(u.def) == Some(name)).unwrap().id;
    let (gunship, target, yard) = (id("gunship"), id("target"), id("yard"));
    record.step(&[Command { player: OWNER, seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![gunship], target }) }]);
    for _ in 0..300 {
        if record.sim().collective_experience(OWNER).unwrap().0 == 3 { break; }
        record.step(&[]);
    }
    assert_eq!(record.sim().collective_experience(OWNER), Some((3, fixed(15))));
    record.step(&[build(&db, yard, 1)]);
    assert_eq!(record.sim().production.queue(yard)[0].0, db.key("elite").unwrap());
    let digest = record.sim().digest();
    let replay = Replay::decode(&record.finish().encode()).unwrap();
    assert_eq!(replay.play(mount.load(Profile::Fo4)).unwrap().digest(), digest);
}


#[test]
fn owner_level_uses_the_fleet_sum_and_each_technology_gate() {
    let mount = Mount::new();
    for blocked in ["patrol", "veteran"] {
        let db = Arc::try_unwrap(mount.load(Profile::Fo4)).unwrap();
        let mut rules = String::from("yard 0\ntarget 0\n");
        for class in ["patrol", "veteran"] {
            let requirement = if blocked == class { "1 target" } else { "0" };
            rules.push_str(&format!("{class} {requirement}\n"));
        }
        let (tree, warnings) = sta_content::TechTree::parse("rank.tt", &rules);
        assert!(warnings.is_empty(), "{warnings:?}");
        let db = Arc::new(db.with_tech_tree(tree));
        let mut sim = Sim::from_setup(&setup(db.clone(), Control::Human));
        let yard = spawn(&mut sim, "yard", OWNER);
        let killer = spawn(&mut sim, "patrol", OWNER);
        let wing = spawn(&mut sim, "patrol", OWNER);
        let enemy = spawn(&mut sim, "target", OTHER);
        sim.despawn(enemy, Some(killer));
        // Two base ships require 40 XP in total, two veterans then require 80.
        assert_eq!(sim.collective_experience(OWNER), Some((2, fixed(35))));
        sim.economy.set_stock(OWNER, [fixed(500); 4]);
        let rejected = sim.step(&[build(&db, yard, 1)]);
        assert!(rejected.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{blocked}");
        assert!(sim.production.queue(yard).is_empty());
        assert!(sim.units.get(wing).is_none());
        spawn(&mut sim, "target", OWNER);
        sim.step(&[build(&db, yard, 2)]);
        assert_eq!(sim.production.queue(yard)[0].0, db.key("veteran").unwrap());
    }
}

#[test]
fn capture_by_a_second_collective_player_keeps_the_native_rank_and_separate_bank() {
    let db = Mount::new().load(Profile::Fo4);
    let mut game = setup(db.clone(), Control::Human);
    game.players[1].race = "guild".into();
    let mut sim = Sim::from_setup(&game);
    let killer = spawn(&mut sim, "gunship", OTHER);
    let veteran = spawn(&mut sim, "veteran", OWNER);
    assert!(sim.transfer_owner(PlayerId::SCRIPT, veteran, OTHER));
    sim.step(&[]);
    assert_eq!(sim.units.get(veteran).unwrap().def, db.key("veteran").unwrap());
    let enemy = spawn(&mut sim, "target", OWNER);
    sim.despawn(enemy, Some(killer));
    // The captured level-two ship contributes 20 × 2 even while its new owner is level one.
    assert_eq!(sim.collective_experience(OTHER), Some((2, fixed(35))));
    assert_eq!(sim.collective_experience(OWNER), Some((1, Fixed::ZERO)));
    sim.step(&[]);
    assert!(sim.units.get(veteran).is_some());
    assert_eq!(sim.collective_experience(OTHER), Some((2, fixed(35))));
}
