//! `createObject`: the object a Fleet Operations rumble explosion builds (`explosion_object.rs`).

use std::sync::Arc;

use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const FILES: &[(&str, &str)] = &[
    ("ship", "classLabel = \"wingman\"\nunitName = \"Ship\"\nfireball = \"boom\"\nselfDestruct = \"sboom\"\n"),
    ("wreck", "classLabel = \"pod\"\nunitName = \"Wreck\"\n"),
    ("shard", "classLabel = \"pod\"\nunitName = \"Shard\"\n"),
    ("boom", "classLabel = \"rumbleexplode\"\nlength = 1.0\ncreateObject = \"wreck\"\n"),
    ("sboom", "classLabel = \"rumbleexplode\"\nlength = 1.0\ncreateObject = \"shard\"\n"),
];

fn sim(profile: Profile) -> (Sim, Arc<ContentDb>) {
    let stems: Vec<String> = ["ship", "wreck", "shard"].map(String::from).to_vec();
    let (db, _) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &stems, &mut |file, layer| {
        let name = file.trim_end_matches(".odf");
        FILES.iter().find(|(stem, _)| layer == 0 && stem.eq_ignore_ascii_case(name)).map(|(_, text)| (*text).to_owned())
    })
    .unwrap();
    let db = Arc::new(db);
    let sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "st".into(), control: Control::Idle }],
        options: GameOptions::default(),
    });
    (sim, db)
}

fn at() -> Vec3 {
    Vec3 { x: Fixed::from_int(300), y: Fixed::ZERO, z: Fixed::from_int(-200) }
}

/// The units of definition `odf` in the world, with their owner and place.
fn built(sim: &Sim, db: &ContentDb, odf: &str) -> Vec<(PlayerId, Vec3)> {
    let key = db.key(odf).unwrap();
    sim.units.iter().filter(|u| u.def == key).map(|u| (u.owner, u.pos)).collect()
}

fn ship(sim: &mut Sim, db: &ContentDb) -> EntityId {
    sim.spawn_def(db.key("ship").unwrap(), PlayerId(1), at(), (Fixed::ZERO, Fixed::ONE)).unwrap()
}

/// A unit that dies with a rumble `fireball` leaves that explosion's `createObject` where it died, under
/// every Fleet Operations profile; the engines without the hooks have no such class, and Native keeps its own
/// explosions: nothing is built there.
#[test]
fn a_death_fireball_builds_its_object_under_the_hooks_only() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Sta2Classic, Profile::Native] {
        let (mut sim, db) = sim(profile);
        let id = ship(&mut sim, &db);
        assert!(sim.despawn(id, None));
        let want = if profile.has_fo_hook() { vec![(super::explosion_object::EXPLOSION_OBJECT_OWNER, at())] } else { Vec::new() };
        assert_eq!(built(&sim, &db, "wreck"), want, "{profile:?}");
        assert!(built(&sim, &db, "shard").is_empty(), "{profile:?}: not the self-destruct explosion");
    }
}

/// A self-destruct goes with the `selfDestruct` explosion instead of the `fireball`, so its object is built.
#[test]
fn a_self_destruct_builds_the_self_destruct_explosions_object() {
    let (mut sim, db) = sim(Profile::Fo4);
    let id = ship(&mut sim, &db);
    assert!(sim.despawn_self_destructed(id));
    assert_eq!(built(&sim, &db, "shard"), vec![(super::explosion_object::EXPLOSION_OBJECT_OWNER, at())]);
    assert!(built(&sim, &db, "wreck").is_empty());
}

/// A removal that is no explosion (a script's removal) builds nothing.
#[test]
fn a_removal_builds_nothing() {
    let (mut sim, db) = sim(Profile::Fo4);
    let id = ship(&mut sim, &db);
    assert!(sim.despawn_removed(id));
    assert!(built(&sim, &db, "wreck").is_empty() && built(&sim, &db, "shard").is_empty());
}

/// Who the event names as the killer of an enemy craft caught in a self-destruct ring, when the
/// `selfDestruct` explosion holds the lines `blame`: that, the exploding craft and the craft that hit it last.
/// `victim_hit`: that craft hit the victim before too.
fn ring_killer(profile: Profile, blame: &str, victim_hit: bool) -> Option<(Option<EntityId>, EntityId, EntityId)> {
    let sboom = format!("classLabel = \"fireballexplode\"\nshockwave = \"ring\"\n{blame}");
    // Both craft run the general controller, so the self-destruct order is carried out.
    let ai = sta_content::Controller::Craft.ai_name();
    let files: Vec<(&str, String)> = vec![
        ("caster", format!("classLabel = \"wingman\"\nunitName = \"Caster\"\naiName = \"{ai}\"\nmaxHealth = 500\nweapon1 = \"destruct\"\nselfDestruct = \"sboom\"\n")),
        ("victim", format!("classLabel = \"wingman\"\nunitName = \"Victim\"\naiName = \"{ai}\"\nmaxHealth = 5\nmaxShields = 0\n")),
        ("destruct", "classLabel = \"selfdestruct\"\nwpnName = \"Destruct\"\nspecial = 1\nspecialEnergyCost = 0\nradius = 300\ntimer = 0.5\nshotDelay = 0\n".into()),
        ("sboom", sboom),
        ("ring", "classLabel = \"shockwavexplode\"\ndamageBase = 100000\nradiusFactor = 1\nrate = 200\n".into()),
    ];
    let stems: Vec<String> = ["caster", "victim", "destruct"].map(String::from).to_vec();
    let (db, warnings) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &stems, &mut |file, layer| {
        let name = file.trim_end_matches(".odf");
        files.iter().find(|(stem, _)| layer == 0 && stem.eq_ignore_ascii_case(name)).map(|(_, text)| text.clone())
    })
    .unwrap();
    let db = Arc::new(db);
    assert!(db.unit(db.key("caster").unwrap()).unwrap().self_destruct_blast.is_some(), "{profile:?}: {warnings:?}");
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "st".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    });
    let heading = (Fixed::ZERO, Fixed::ONE);
    let caster = sim.spawn_def(db.key("caster").unwrap(), PlayerId(0), Vec3::default(), heading).unwrap();
    let place = Vec3 { x: Fixed::from_int(100), ..Vec3::default() };
    let victim = sim.spawn_def(db.key("victim").unwrap(), PlayerId(1), place, heading).unwrap();
    let far = Vec3 { x: Fixed::from_int(3000), ..Vec3::default() };
    let shooter = sim.spawn_def(db.key("caster").unwrap(), PlayerId(1), far, heading).unwrap();
    for target in [Some(caster), victim_hit.then_some(victim)].into_iter().flatten() {
        let from = sim.events.len();
        sim.events.push(crate::SimEvent::Hit {
            target, by: shooter, weapon: sta_content::ContentKey::NONE, facing: 0, shield: Fixed::ZERO, hull: Fixed::ZERO, at: far,
        });
        sim.record_last_attackers(from);
        sim.events.truncate(from);
    }
    let order = crate::command::Command {
        player: PlayerId(0),
        seq: 0,
        kind: crate::command::CommandKind::Order(crate::command::Order::Special { units: vec![caster], slot: 0, target: crate::command::Target::None }),
    };
    let mut commands = vec![order];
    for _ in 0..(60 * sta_core::TICK_HZ) {
        let out = sim.step(&commands);
        commands.clear();
        for event in &out.events {
            if let crate::SimEvent::Destroyed { id, by, .. } = *event
                && id == victim
            {
                return Some((by, caster, shooter));
            }
        }
    }
    None
}

/// In the Armada II family a self-destruct ring's kill is the exploding craft's only when its `selfDestruct`
/// explosion sets `blameTheExploder`. With `blameTheShooter` alone it is that of the craft that hit the exploding
/// craft last; without either the ring carries no source and the kill is the victim's own last attacker's, if any.
#[test]
fn a_self_destruct_rings_kill_is_the_exploders_only_with_blame_the_exploder() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let killer = |blame: &str, victim_hit| ring_killer(profile, blame, victim_hit).expect("the ring kills the victim");
        for shooter_too in ["", "blameTheShooter = 1\n"] {
            let (blamed, caster, _) = killer(&format!("blameTheExploder = 1\n{shooter_too}"), true);
            assert_eq!(blamed, Some(caster), "{profile:?}: the exploding craft is credited");
        }
        let (blamed, _, shooter) = killer("blameTheShooter = 1\n", false);
        assert_eq!(blamed, Some(shooter), "{profile:?}: the craft that hit the exploding one last");
        let (unblamed, _, _) = killer("", false);
        assert_eq!(unblamed, None, "{profile:?}: no killer without a key");
        let (last, _, shooter) = killer("", true);
        assert_eq!(last, Some(shooter), "{profile:?}: the craft that hit the victim last");
    }
}
