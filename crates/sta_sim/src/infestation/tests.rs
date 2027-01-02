use super::*;
use crate::{
    WorldSource,
    command::Edit,
    replay::{Recorder, Replay},
    setup::{Control, GameSetup, PlayerSetup},
};
use sta_content::{MapDef, OdfIndex, Profile};
use sta_core::TeamId;
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let f = Self(std::env::temp_dir().join(format!(
            "sta-infest-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        )));
        f.put(
            "Data/info.ini",
            "[mod]\nName=Fixture\n[modules]\nrequired0=A2FOInfestation",
        );
        f.put("Data/Mods/Child/info.ini", "[mod]\nAssetVersion=50000");
        for (name, body) in [
            (
                "hull",
                "classLabel=craft\nmaxHealth=500\nmaxShields=100\nrangeScan=2000",
            ),
            (
                "source",
                "#include \"hull.odf\"\nweapon1=stinger\nmaxSpecialEnergy=1000",
            ),
            ("larva", "#include \"hull.odf\""),
            ("mother", "#include \"hull.odf\"\nbreederMother=YES"),
            (
                "stinger",
                "#include \"policy.odf\"\nclassLabel=cannon\nspecial=1\nneedTarget=1\nrange=1500\nshotDelay=1\nordName=flash",
            ),
            (
                "policy",
                "noxterInfestation=1\ninfestationDelay=2\ninfestationDamage=40\ninfestationLarva=larva.odf\ninfestationLarvaCount=3\ninfestationSpawnRadius=24\ninfestationExplosion=bloom",
            ),
            (
                "flash",
                "classLabel=phaser\ndamageBase=0\nspecialEnergyCost=10",
            ),
            ("bloom", "classLabel=explosion"),
        ] {
            f.put(&format!("Data/odf/{name}.odf"), body);
        }
        f
    }
    fn put(&self, path: &str, text: &str) {
        let p = self.0.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    fn db(&self, profile: Profile) -> Arc<ContentDb> {
        let v = sta_vfs::Vfs::mount_install(&self.0, Some("Child")).unwrap();
        let (i, _) = OdfIndex::build(&v);
        Arc::new(ContentDb::load_as(&v, profile, &i).unwrap().0)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn game(db: Arc<ContentDb>) -> GameSetup {
    GameSetup {
        seed: 43,
        map: Arc::new(MapDef::empty()),
        content: db,
        options: Default::default(),
        players: vec![
            PlayerSetup {
                id: A,
                team: TeamId(0),
                race: "alpha".into(),
                control: Control::Human,
            },
            PlayerSetup {
                id: B,
                team: TeamId(1),
                race: "beta".into(),
                control: Control::Ai("test".into()),
            },
        ],
    }
}

#[test]
fn inherited_rule_and_marker_require_the_module_and_enter_the_digest() {
    let f = Fixture::new();
    let db = f.db(Profile::Fo4);
    let rule = db.infestation(db.key("stinger").unwrap()).unwrap();
    assert_eq!(rule.count, 3);
    assert!(rule.bypass);
    assert_eq!(rule.larva, db.key("larva"));
    assert_eq!(rule.delay, 2 * u64::from(TICK_HZ));
    assert!(db.unit(db.key("mother").unwrap()).unwrap().breeder_mother);
    f.put(
        "Data/Mods/Child/info.ini",
        "[mod]\nAssetVersion=50000\n[modules]\nreject0=A2FOInfestation",
    );
    let off = f.db(Profile::Fo4);
    assert!(off.infestation(off.key("stinger").unwrap()).is_none());
    assert_ne!(db.digest(), off.digest());
    assert!(!off.unit(off.key("mother").unwrap()).unwrap().breeder_mother);
}

#[test]
fn native_trigger_hatches_once_and_preserves_rally_across_save_and_replay() {
    let f = Fixture::new();
    let db = f.db(Profile::Fo4);
    let mut rec = Recorder::with_interval(&game(db.clone()), 1);
    let spawn = |seq, name, player, x| Command {
        player: PlayerId::BENCH,
        seq,
        kind: CommandKind::Edit(Edit::Spawn {
            odf: db.key(name).unwrap(),
            player,
            pos: Vec3::from_f32([x, 0., 600.]),
            heading: (Fixed::ONE, Fixed::ZERO),
        }),
    };
    rec.step(&[
        spawn(0, "source", A, 500.),
        spawn(1, "hull", B, 670.),
        spawn(2, "mother", A, 340.),
    ]);
    let id = |name| {
        rec.sim()
            .units
            .iter()
            .find(|u| db.name(u.def) == Some(name))
            .unwrap()
            .id
    };
    let (source, victim, mother) = (id("source"), id("hull"), id("mother"));
    let cast = |seq, target| Command {
        player: A,
        seq,
        kind: CommandKind::Order(Order::Special {
            units: vec![source],
            slot: 0,
            target: Target::Entity(target),
        }),
    };
    rec.step(&[cast(0, mother)]);
    assert!(rec.sim().infestations.victims.is_empty());
    rec.step(&[cast(1, victim)]);
    for _ in 0..150 {
        if rec.sim().infestations.victims.contains_key(&victim) {
            break;
        }
        rec.step(&[]);
    }
    let hatch = rec
        .sim()
        .infestations
        .victims
        .get(&victim)
        .expect("committed entity special")
        .hatch;
    rec.step(&[cast(2, victim)]);
    assert_eq!(
        rec.sim().infestations.victims.get(&victim).unwrap().hatch,
        hatch
    );
    let victim_before = rec.sim().units.get(victim).unwrap().hull[0];
    let mut peer = Sim::from_snapshot(&rec.sim().snapshot(), Some(f.db(Profile::Fo4))).unwrap();
    let mut explosions = 0;
    for _ in 0..3 * u64::from(TICK_HZ) {
        let step = rec.step(&[]);
        assert_eq!(peer.step(&[]), step);
        explosions += step
            .events
            .iter()
            .filter(|e| matches!(e, SimEvent::InfestationExplosion { .. }))
            .count();
    }
    assert_eq!(explosions, 1);
    assert_eq!(
        rec.sim().units.get(victim).unwrap().hull[0],
        victim_before - Fixed::from_int(40)
    );
    assert_eq!(rec.sim().infestations.larvae.len(), 3);
    assert!(
        rec.sim()
            .infestations
            .larvae
            .values()
            .all(|r| r.owner == A && r.mother == Some(mother))
    );
    let expected = peer.digest();
    assert_eq!(
        Sim::from_snapshot(&peer.snapshot(), Some(f.db(Profile::Fo4)))
            .unwrap()
            .digest(),
        expected
    );
    assert_eq!(
        Replay::decode(&rec.finish().encode())
            .unwrap()
            .play(f.db(Profile::Fo4))
            .unwrap()
            .digest(),
        expected
    );
}
