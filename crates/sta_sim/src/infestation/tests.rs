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
const ALLY: PlayerId = PlayerId(2);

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
                "classLabel=craft\naiName=\"CraftProcess\"\nphysicsFile=\"fly.odf\"\ncrewCost=40\nmaxHealth=500\nmaxShields=100\nrangeScan=2000",
            ),
            (
                "source",
                "#include \"hull.odf\"\nweapon1=stinger\nmaxSpecialEnergy=1000",
            ),
            (
                "fly",
                "physics = \"smooth\"\ncombatSpeed=40\nimpulseSpeed=60",
            ),
            ("larva", "#include \"hull.odf\""),
            ("mother", "#include \"hull.odf\"\nbreederMother=YES"),
            (
                "stinger",
                "#include \"policy.odf\"\nclassLabel=cannon\nspecial=1\nneedTarget=1\nrange=1500\nshotDelay=1\ninitialShotDelayModifier=0\nordName=flash",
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
            PlayerSetup {
                id: ALLY,
                team: TeamId(0),
                race: "alpha".into(),
                control: Control::Idle,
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
    let classic = f.db(Profile::Sta2Classic);
    assert!(
        classic
            .unit(classic.key("mother").unwrap())
            .unwrap()
            .breeder_mother
    );
    f.put(
        "Data/odf/mother.odf",
        "#include \"hull.odf\"\nbreederMother=0",
    );
    let unmarked = f.db(Profile::Sta2Classic);
    assert!(
        !unmarked
            .unit(unmarked.key("mother").unwrap())
            .unwrap()
            .breeder_mother
    );
    assert_ne!(classic.digest(), unmarked.digest());
    f.put(
        "Data/odf/mother.odf",
        "#include \"hull.odf\"\nbreederMother=YES",
    );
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
    for _ in 0..=TICK_HZ {
        rec.step(&[]);
    }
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

fn position(x: f32) -> Vec3 {
    Vec3::from_f32([x, 0., 600.])
}

fn spawn(sim: &mut Sim, db: &ContentDb, name: &str, owner: PlayerId, x: f32) -> EntityId {
    sim.spawn_def(
        db.key(name).unwrap(),
        owner,
        position(x),
        (Fixed::ONE, Fixed::ZERO),
    )
    .unwrap()
}

fn infected(db: Arc<ContentDb>) -> (Sim, EntityId, EntityId) {
    let mut sim = Sim::from_setup(&game(db.clone()));
    let source = spawn(&mut sim, &db, "source", A, 500.);
    let victim = spawn(&mut sim, &db, "hull", B, 670.);
    advance(&mut sim, TICK_HZ + 1);
    let view = sim.view();
    assert!(
        crate::specials::a2_special_ready(&view, &db, source, 0),
        "fixture launcher is ready"
    );
    assert!(
        crate::specials::a2_special_target_ok(&view, &db, source, 0, Target::Entity(victim)),
        "fixture enemy is a valid target"
    );
    let cast = Command {
        player: A,
        seq: 0,
        kind: CommandKind::Order(Order::Special {
            units: vec![source],
            slot: 0,
            target: Target::Entity(victim),
        }),
    };
    assert_eq!(
        db.unit(db.key("source").unwrap()).unwrap().controller,
        Some(sta_content::Controller::Craft)
    );
    let mut events = sim.step(&[cast]).events;
    for _ in 0..150 {
        if sim.infestations.victims.contains_key(&victim) {
            return (sim, source, victim);
        }
        events.extend(sim.step(&[]).events);
    }
    panic!("the entity-targeted special did not mark its victim. Events: {events:?}");
}

fn edit(edit: Edit) -> Command {
    Command {
        player: PlayerId::BENCH,
        seq: 0,
        kind: CommandKind::Edit(edit),
    }
}

fn advance(sim: &mut Sim, ticks: u32) -> Vec<SimEvent> {
    (0..ticks).flat_map(|_| sim.step(&[]).events).collect()
}

#[test]
fn yard_order_only_cures_when_the_ship_reaches_its_berth() {
    let f = Fixture::new();
    f.put(
        "Data/odf/yard.odf",
        "classLabel=shipyard\nrepairFacility=1\nmaxHealth=1900",
    );
    let db = f.db(Profile::Fo4);
    let (mut sim, _, victim) = infected(db.clone());
    let yard = spawn(&mut sim, &db, "yard", B, 1800.);
    sim.step(&[edit(Edit::Hull(victim, Fixed::from_int(100)))]);
    sim.step(&[Command {
        player: B,
        seq: 0,
        kind: CommandKind::Order(Order::Repair {
            units: vec![victim],
            yard: Some(yard),
        }),
    }]);
    assert_eq!(sim.repairs().yard_of(victim), Some(yard));
    assert!(
        sim.infestations.victims.contains_key(&victim),
        "still travelling"
    );
    sim.step(&[edit(Edit::Position(victim, position(1790.)))]);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(victim), Some(yard));
    assert!(!sim.infestations.victims.contains_key(&victim));
    let events = advance(&mut sim, 3 * TICK_HZ);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, SimEvent::InfestationExplosion { .. }))
    );
    assert!(sim.infestations.larvae.is_empty());
}

#[test]
fn shield_first_hatch_reports_the_damage_absorbed() {
    let f = Fixture::new();
    f.put(
        "Data/odf/policy.odf",
        "noxterInfestation=1\ninfestationDelay=2\ninfestationDamage=40\ninfestationBypassShields=0",
    );
    let (mut sim, source, victim) = infected(f.db(Profile::Fo4));
    let before = sim.units.get(victim).unwrap().hull[0];
    let events = advance(&mut sim, 3 * TICK_HZ);
    let hits: Vec<_> = events
        .into_iter()
        .filter_map(|e| match e {
            SimEvent::Hit {
                target,
                by,
                weapon,
                shield,
                hull,
                ..
            } if target == victim && weapon == ContentKey::NONE => Some((by, shield, hull)),
            _ => None,
        })
        .collect();
    assert_eq!(hits, [(source, Fixed::from_int(40), Fixed::ZERO)]);
    assert_eq!(sim.units.get(victim).unwrap().hull[0], before);
}

#[test]
fn an_infector_lost_before_hatch_gets_no_credit_and_its_team_keeps_the_larvae() {
    let db = Fixture::new().db(Profile::Fo4);
    for new_owner in [Some(B), Some(ALLY), None] {
        let (mut sim, source, victim) = infected(db.clone());
        sim.step(&[edit(if let Some(owner) = new_owner {
            Edit::Team(source, owner)
        } else {
            Edit::Kill(source)
        })]);
        let events = advance(&mut sim, 3 * TICK_HZ);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, SimEvent::Hit { target, by, weapon, .. }
            if *target == victim && *by == EntityId::NONE && *weapon == ContentKey::NONE)),
            "new owner {new_owner:?}"
        );
        let larvae: Vec<_> = sim
            .units
            .iter()
            .filter(|u| Some(u.def) == db.key("larva"))
            .collect();
        assert_eq!(larvae.len(), 3);
        assert!(larvae.iter().all(|u| u.owner == A));
    }
}

#[test]
fn a_victim_destroyed_before_hatch_spawns_no_larvae() {
    let db = Fixture::new().db(Profile::Fo4);
    let (mut sim, _, victim) = infected(db.clone());
    sim.step(&[edit(Edit::Kill(victim))]);
    let events = advance(&mut sim, 3 * TICK_HZ);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, SimEvent::InfestationExplosion { .. }))
    );
    assert!(sim.infestations.is_empty());
    assert!(!sim.units.iter().any(|u| Some(u.def) == db.key("larva")));
}

#[test]
fn larvae_refresh_their_move_order_and_retarget_a_surviving_mother() {
    let db = Fixture::new().db(Profile::Fo4);
    let (mut sim, _, _) = infected(db.clone());
    let near = spawn(&mut sim, &db, "mother", A, 1000.);
    let far = spawn(&mut sim, &db, "mother", A, 2100.);
    spawn(&mut sim, &db, "mother", B, 680.);
    spawn(&mut sim, &db, "mother", ALLY, 720.);
    for _ in 0..3 * TICK_HZ {
        sim.step(&[]);
        if !sim.infestations.larvae.is_empty() {
            break;
        }
    }
    let check = |sim: &Sim, mother: EntityId| {
        assert_eq!(sim.infestations.larvae.len(), 3);
        let to = sim.units.get(mother).unwrap().pos;
        for (id, route) in &sim.infestations.larvae {
            assert_eq!(route.mother, Some(mother));
            assert_eq!(sim.units.get(*id).unwrap().target, Some(to));
        }
    };
    check(&sim, near);
    sim.step(&[edit(Edit::Position(near, position(1300.)))]);
    advance(&mut sim, TICK_HZ);
    check(&sim, near);
    sim.step(&[edit(Edit::Kill(near))]);
    advance(&mut sim, TICK_HZ);
    check(&sim, far);
    let to = sim.units.get(far).unwrap().pos;
    let arrivals: Vec<_> = sim
        .infestations
        .larvae
        .keys()
        .map(|&larva| edit(Edit::Position(larva, to)))
        .collect();
    sim.step(&arrivals);
    advance(&mut sim, TICK_HZ);
    assert!(
        sim.infestations.larvae.is_empty(),
        "the mother releases arrived larvae"
    );
    assert_eq!(
        sim.units
            .iter()
            .filter(|u| Some(u.def) == db.key("larva"))
            .count(),
        3
    );
}

#[test]
fn capturing_the_victim_preserves_the_original_mark() {
    let db = Fixture::new().db(Profile::Fo4);
    let (mut sim, source, victim) = infected(db.clone());
    sim.step(&[edit(Edit::Team(victim, A))]);
    let events = advance(&mut sim, 3 * TICK_HZ);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, SimEvent::Hit { target, by, weapon, .. }
        if *target == victim && *by == source && *weapon == ContentKey::NONE))
    );
    assert_eq!(sim.units.get(victim).unwrap().owner, A);
    assert_eq!(
        sim.units
            .iter()
            .filter(|u| Some(u.def) == db.key("larva") && u.owner == A)
            .count(),
        3
    );
}

#[test]
fn disabled_child_retains_the_native_shot_without_marking_or_hatching() {
    let f = Fixture::new();
    f.put(
        "Data/Mods/Child/info.ini",
        "[mod]\nAssetVersion=50000\n[modules]\nreject0=A2FOInfestation",
    );
    let db = f.db(Profile::Fo4);
    let mut sim = Sim::from_setup(&game(db.clone()));
    let source = spawn(&mut sim, &db, "source", A, 500.);
    let victim = spawn(&mut sim, &db, "hull", B, 670.);
    advance(&mut sim, TICK_HZ + 1);
    let cast = Command {
        player: A,
        seq: 0,
        kind: CommandKind::Order(Order::Special {
            units: vec![source],
            slot: 0,
            target: Target::Entity(victim),
        }),
    };
    let shot = sim.step(&[cast]);
    assert!(shot.events.iter().any(|event| matches!(event, SimEvent::Fired { shooter, weapon, .. } if *shooter == source && Some(*weapon) == db.key("stinger"))));
    assert!(sim.infestations.is_empty());
    let hull = sim.units.get(victim).unwrap().hull[0];
    let events = advance(&mut sim, 3 * TICK_HZ);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, SimEvent::InfestationExplosion { .. }))
    );
    assert_eq!(sim.units.get(victim).unwrap().hull[0], hull);
    assert!(!sim.units.iter().any(|u| Some(u.def) == db.key("larva")));
}
