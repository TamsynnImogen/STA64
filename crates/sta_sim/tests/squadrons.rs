//! A squadron is a producer job. Only its members enter the map or the physical selection.
use sta_content::{ContentDb, MapDef, MapObject, OdfIndex, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};
use std::{fs, path::PathBuf, sync::Arc};

struct Fixture(PathBuf);
impl Fixture {
    fn load(&self, policy: &str) -> Arc<ContentDb> {
        let root = self.0.join("Data");
        fs::create_dir_all(root.join("odf")).unwrap();
        fs::create_dir_all(root.join("Mods/Pilot")).unwrap();
        fs::write(
            root.join("info.ini"),
            "[modules]\nrequired0=A2FOSquadrons\nrequired1=A2FOResources\nrequired2=A2FOFeaturePack",
        )
        .unwrap();
        fs::write(
            root.join("Mods/Pilot/info.ini"),
            format!("[mod]\nAssetVersion=40000\n[modules]\n{policy}"),
        )
        .unwrap();
        for (name, val) in [
            ("races", "numberOfRaces=1\nrace0=pilot"),
            ("pilot", "name=pilot\nnormalCredits=50"),
            (
                "yard",
                "classLabel=shipyard\nunitName=Dock\nqueueInstantDeduct=1\nrepairFacility=1\nmaxHealth=1000\nbuildItem1=flight\nbuildItem2=disabled_repair",
            ),
            (
                "wing",
                "classLabel=craft\nunitName=Scout\nphysicsFile=wingmove.odf\nmaxHealth=125\ncreditsCost=2\nmetalCost=1\nbuildTime=0.2",
            ),
            ("wingmove", "impulseSpeed=100\nforwardAccel=100\nturnRate=2"),
            (
                "heavy",
                "#include \"wing.odf\"\nunitName=Heavy\ncreditsCost=5\nmetalCost=3\nbuildTime=0.3",
            ),
            (
                "flight",
                "#include \"flightbase.odf\"\nsquadMember12=heavy.odf\nsquadMemberCount12=1\nmetalCost=999\nbuildTime=50",
            ),
            (
                "flightbase",
                "classLabel=squadron\nunitName=Recon\nsquadMember2=wing\nsquadMemberCount2=2",
            ),
            ("disabled_repair", "#include \"flight.odf\"\nsquadReinforceAtYard=0"),
            (
                "nested",
                "classLabel=squadron\nunitName=Nested\nsquadMember0=flight\nsquadMemberCount0=1",
            ),
            (
                "unknown",
                "classLabel=squadron\nunitName=Unknown\nsquadMember0=absent\nsquadMemberCount0=1",
            ),
            (
                "stationmember",
                "classLabel=squadron\nunitName=Invalid\nsquadMember0=yard\nsquadMemberCount0=1",
            ),
            (
                "large",
                "classLabel=squadron\nunitName=Large\nsquadMember0=wing\nsquadMemberCount0=31",
            ),
        ] {
            fs::write(root.join(format!("odf/{name}.odf")), val).unwrap();
        }
        let vfs = sta_vfs::Vfs::mount_install(&self.0, Some("Pilot")).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        Arc::new(ContentDb::load_as(&vfs, Profile::FleetOps4, &index).unwrap().0)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn order(seq: u32, order: Order) -> Command {
    Command {
        player: PlayerId(0),
        seq,
        kind: CommandKind::Order(order),
    }
}
fn setup(content: Arc<ContentDb>) -> GameSetup {
    let mut map = MapDef::empty();
    map.objects.push(MapObject {
        odf: "yard".into(),
        owner: Some(0),
        pos: Vec3::ZERO,
        heading: (Fixed::ZERO, Fixed::ONE),
        initial: None,
        label: None,
    });
    GameSetup {
        seed: 73,
        content,
        map: Arc::new(map),
        options: GameOptions::default(),
        players: [0, 1]
            .map(|id| PlayerSetup {
                id: PlayerId(id),
                race: "pilot".into(),
                team: TeamId(id),
                control: Control::Human,
            })
            .to_vec(),
    }
}

#[test]
fn squadrons_validate_and_launch_sparse_slots_across_recovery() {
    let fixture = Fixture(std::env::temp_dir().join(format!("sta64-squadron-{}", std::process::id())));
    assert!(fixture.load("reject3=A2FOSquadrons").key("flight").is_none());
    let db = fixture.load("");
    for bad in ["nested", "unknown", "stationmember", "large"] {
        assert!(db.key(bad).is_none(), "{bad}");
    }
    let flight = db.key("flight").unwrap();
    let d = db.unit(flight).unwrap();
    let form = d.squadron.as_ref().unwrap();
    assert_eq!(form.members().collect::<Vec<_>>(), ["wing", "wing", "heavy"]);
    assert!(form.reinforce);
    assert!(
        !db.unit(db.key("disabled_repair").unwrap())
            .unwrap()
            .squadron
            .as_ref()
            .unwrap()
            .reinforce
    );
    assert_eq!(d.build.cost[2], Fixed::from_int(5));
    assert_eq!(d.build.cost[6], Fixed::from_int(9));
    assert_eq!(d.build.ticks, 21);
    let game = setup(db.clone());
    let mut r = Recorder::with_interval(&game, 1);
    let yard = r.sim().view().units[0].id;
    let build = |seq| {
        order(
            seq,
            Order::Build {
                builder: yard,
                what: flight,
                at: None,
            },
        )
    };
    r.step(&[build(0)]);
    assert!(r.sim().production_view().iter().all(|y| y.jobs.is_empty()));
    r.step(&[Command {
        player: PlayerId::SCRIPT,
        seq: 1,
        kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), 2, Fixed::from_int(15))),
    }]);
    r.step(&[build(1)]);
    let job = r
        .sim()
        .production_view()
        .into_iter()
        .find(|y| y.builder == yard)
        .unwrap()
        .jobs[0]
        .queue_id
        .unwrap();
    r.step(&[order(
        2,
        Order::CancelBuild {
            builder: yard,
            slot: 0,
            job,
        },
    )]);
    assert_eq!(
        r.sim().view().player(PlayerId(0)).unwrap().resources[6],
        Fixed::from_int(50)
    );
    r.step(&[build(3)]);
    for _ in 0..60 {
        if !r.sim().view().squads.is_empty() {
            break;
        }
        r.step(&[]);
    }
    let first = r.sim().view().squads[0].clone();
    assert_eq!(first.slots.iter().flatten().count(), 1);
    let mut interrupted = Sim::from_snapshot(&r.sim().snapshot(), Some(db.clone())).unwrap();
    assert!(interrupted.despawn(yard, None));
    interrupted.step(&[]);
    assert_eq!(interrupted.view().squads[0].slots.iter().flatten().count(), 1);
    let mut restored = Sim::from_snapshot(&r.sim().snapshot(), Some(db.clone())).unwrap();
    for _ in 0..4 {
        restored.step(&[]);
        r.step(&[]);
        assert_eq!(r.sim().digest(), restored.digest());
    }
    let slots: Vec<EntityId> = restored.view().squads[0].slots.iter().flatten().copied().collect();
    assert_eq!(slots.len(), 3);
    assert!(restored.view().units.iter().all(|u| u.def != flight));
    assert_eq!(db.name(restored.unit(slots[2]).unwrap().def), Some("heavy"));
    // A healthy survivor enters a repair cycle only after an explicit accepted order.
    let mut repair = Sim::from_snapshot(&restored.snapshot(), Some(db.clone())).unwrap();
    assert!(repair.despawn(slots[0], None));
    assert!(repair.despawn(slots[1], None));
    let survivor = slots[2];
    let here = repair.unit(yard).unwrap().pos;
    let move_to = Command {
        player: PlayerId::SCRIPT,
        seq: 7,
        kind: CommandKind::Edit(Edit::Position(survivor, here)),
    };
    repair.step(&[move_to]);
    let at_yard = |seq| {
        order(
            seq,
            Order::Repair {
                units: vec![survivor],
                yard: Some(yard),
            },
        )
    };
    repair.step(&[at_yard(8)]);
    for _ in 0..240 {
        if repair
            .production_view()
            .iter()
            .any(|p| p.builder == yard && !p.jobs.is_empty())
        {
            break;
        }
        repair.step(&[]);
    }
    let jobs = repair
        .production_view()
        .into_iter()
        .find(|p| p.builder == yard && !p.jobs.is_empty())
        .expect("one paid replacement")
        .jobs;
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].def, db.key("wing").unwrap());
    assert_eq!(
        repair.view().player(PlayerId(0)).unwrap().resources[6],
        Fixed::from_int(39)
    );
    let mut paid = Sim::from_snapshot(&repair.snapshot(), Some(db.clone())).unwrap();
    repair.step(&[order(
        9,
        Order::CancelBuild {
            builder: yard,
            slot: 0,
            job: jobs[0].queue_id.unwrap(),
        },
    )]);
    for _ in 0..40 {
        repair.step(&[]);
    }
    assert_eq!(
        repair.view().player(PlayerId(0)).unwrap().resources[6],
        Fixed::from_int(41)
    );
    assert_eq!(repair.view().squads[0].slots, [None, None, Some(survivor)]);
    for _ in 0..240 {
        if paid.view().squads[0].slots.iter().all(Option::is_some) {
            break;
        }
        paid.step(&[]);
    }
    assert!(paid.view().squads[0].slots.iter().all(Option::is_some));
    assert_eq!(paid.view().squads[0].slots[2], Some(survivor));
    assert_eq!(
        paid.view().player(PlayerId(0)).unwrap().resources[6],
        Fixed::from_int(37)
    );

    assert!(restored.despawn(slots[0], None));
    let capture = Command {
        player: PlayerId::SCRIPT,
        seq: 5,
        kind: CommandKind::Edit(Edit::Team(slots[1], PlayerId(1))),
    };
    restored.step(&[capture]);
    assert_eq!(restored.view().squads[0].slots, [None, None, Some(slots[2])]);
    assert!(restored.despawn(slots[2], None));
    assert!(restored.view().squads.is_empty());
    let digest = r.sim().digest();
    assert_eq!(
        Replay::decode(&r.finish().encode())
            .unwrap()
            .play(fixture.load(""))
            .unwrap()
            .digest(),
        digest
    );
}
