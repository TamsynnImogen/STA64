//! Mounted producer accounts alongside all four stock materials.
use std::fs;
use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MapObject, OdfIndex, Profile, StartingResources};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

struct Fixture(std::path::PathBuf);

impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("sta64-extra-resources-{}", std::process::id()));
        let root = dir.join("Data");
        fs::create_dir_all(root.join("odf")).unwrap();
        fs::create_dir_all(root.join("Mods/Pilot")).unwrap();
        fs::write(root.join("info.ini"), "[modules]\nrequired0=A2FOResources\nrequired1=A2FOFeaturePack\n").unwrap();
        for (name, text) in [
            ("races", "numberOfRaces=1\nrace0=pilot"),
            ("pilot", "#include \"parent.odf\"\nname=pilot\nnormalCredits=7"),
            ("parent", "normalTritanium=8\nnormalSupply=6\nnormalCollectiveConnections=9\nlotsCredits=40\ncreditsRes=Trade Credits\ncreditsIcon=TC"),
            ("yard", "classLabel=shipyard\nunitName=Dock\nqueueInstantDeduct=1\nmaxHealth=1000\nbuildItem1=launch"),
            ("launch", "#include \"hull.odf\"\nunitName=Launch\ncreditsCost=7\ncollectiveconnectionsCost=2"),
            ("hull", "classLabel=cruise1\nunitName=Hull\nmaxHealth=75\nbuildTime=60\nlatinumCost=3\nmetalCost=4\ntritaniumCost=8\nsupplyCost=2"),
        ] { fs::write(root.join(format!("odf/{name}.odf")), text).unwrap(); }
        Self(dir)
    }

    fn load(&self, reject: &str) -> Arc<ContentDb> {
        fs::write(self.0.join("Data/Mods/Pilot/info.ini"), format!("[mod]\nAssetVersion=40000\n[modules]\n{reject}")).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&self.0, Some("Pilot")).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        Arc::new(ContentDb::load_as(&vfs, Profile::FleetOps4, &index).unwrap().0)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn setup(db: Arc<ContentDb>, mode: StartingResources) -> GameSetup {
    let mut map = MapDef::empty();
    map.objects.push(MapObject { odf: "yard".into(), owner: Some(0), pos: Vec3::ZERO,
        heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None });
    let mut options = GameOptions::default();
    options.starting_resources = mode;
    GameSetup { content: db, seed: 13, map: Arc::new(map), options,
        players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "pilot".into(), control: Control::Human }] }
}

fn funds(sim: &Sim) -> Vec<i32> {
    sim.view().player(PlayerId(0)).unwrap().resources.iter().map(|v| (v.to_bits() >> 32) as i32).collect()
}

fn grant(seq: u32, slot: u8, amount: i32) -> Command {
    Command { player: PlayerId::SCRIPT, seq, kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), slot, Fixed::from_int(amount))) }
}

#[test]
fn extra_resources_are_independent_through_a_paid_queue_save_and_replay() {
    let fixture = Fixture::new();
    let db = fixture.load("");
    let launch = db.key("launch").unwrap();
    let price = &db.unit(launch).unwrap().build.cost;
    assert_eq!(price, &[0, 3, 4, 0, 8, 2, 7, 2].map(Fixed::from_int));
    let extra = db.extra_resources().unwrap();
    assert_eq!(extra.text("pilot", 8).unwrap().icon.as_deref(), Some("TC"));
    for reject in ["reject2=A2FOResources", "reject2=A2FOFeaturePack"] {
        let off = fixture.load(reject);
        assert!(off.extra_resources().is_none());
        assert_eq!(off.unit(off.key("launch").unwrap()).unwrap().build.cost, [0, 3, 4].map(Fixed::from_int));
        assert_ne!(db.hash(), off.hash());
        assert_eq!(db.resources(), off.resources());
    }
    let lots = Sim::from_setup(&setup(db.clone(), StartingResources::Lots));
    assert_eq!(funds(&lots)[4..], [0, 0, 40, 0]);
    let unlimited = Sim::from_setup(&setup(db.clone(), StartingResources::Unlimited));
    assert_eq!(unlimited.view().build_cost(PlayerId(0), price)[4..], [Fixed::ZERO; 4]);
    let game = setup(db.clone(), StartingResources::Normal);
    let mut rec = Recorder::with_interval(&game, 1);
    assert_eq!(funds(rec.sim()), [0, 0, 0, 0, 8, 6, 7, 9]);
    let yard = rec.sim().view().units[0].id;
    let build = |seq| Command { player: PlayerId(0), seq, kind: CommandKind::Order(Order::Build { builder: yard, what: launch, at: None }) };
    rec.step(&[grant(1, 1, 12), grant(2, 2, 10), grant(3, 4, 7)]);
    // The stock slot displayed as tritanium cannot cover the independent one.
    let before = funds(rec.sim());
    rec.step(&[build(1)]);
    assert_eq!(funds(rec.sim()), before);
    assert!(rec.sim().production_view().iter().all(|r| r.jobs.is_empty()));
    rec.step(&[grant(4, 4, 8)]);
    rec.step(&[build(2)]);
    assert_eq!(funds(rec.sim()), [0, 9, 6, 0, 0, 4, 0, 7]);
    let bytes = rec.sim().snapshot();
    let peer_db = fixture.load("");
    let mut restored = Sim::from_snapshot(&bytes, Some(peer_db.clone())).unwrap();
    assert_eq!(rec.sim().digest(), restored.digest());
    let job = restored.production_view().into_iter().find(|r| r.builder == yard).unwrap().jobs[0].queue_id.unwrap();
    let cancel = Command { player: PlayerId(0), seq: 3, kind: CommandKind::Order(Order::CancelBuild { builder: yard, slot: 0, job }) };
    restored.step(std::slice::from_ref(&cancel));
    rec.step(&[cancel]);
    assert_eq!(funds(rec.sim()), [0, 12, 10, 0, 8, 6, 7, 9]);
    assert_eq!(restored.digest(), rec.sim().digest());
    let digest = restored.digest();
    let replay = Replay::decode(&rec.finish().encode()).unwrap();
    assert_eq!(replay.play(peer_db).unwrap().digest(), digest);
}
