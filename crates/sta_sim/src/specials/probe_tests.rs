//! The probe torpedo ([`super::probe`]).

use std::sync::Arc;

use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::{Sim, WorldSource};

/// A host with a near-blind sensor and a probe launcher, run by the craft controller (a launcher
/// without one fires nothing on its own); a plain craft for the other side.
fn files(ordnance: &str) -> Vec<(&'static str, String)> {
    vec![
        ("host", format!("classLabel = \"wingman\"\naiName = \"{}\"\nunitName = \"Host\"\nrangeScan = 10\nmaxHealth = 100\nweapon1 = \"launch\"\nweaponHardpoints1 = \"root\"\n", sta_content::Controller::Craft.ai_name())),
        ("other", "classLabel = \"wingman\"\nunitName = \"Other\"\nrangeScan = 10\nmaxHealth = 100\n".to_owned()),
        ("launch", "classLabel = \"areacannon\"\nordName = \"probe\"\nrange = 1000\nshotDelay = 0.1\nneedTarget = 0\nhitCondition = 0\n".to_owned()),
        ("probe", format!("classLabel = \"probetorpedo\"\n{ordnance}")),
    ]
}

fn sim(profile: Profile, ordnance: &str) -> (Sim, Arc<ContentDb>) {
    sim_with(profile, ordnance, &sta_content::Overrides::default())
}

fn sim_with(profile: Profile, ordnance: &str, overrides: &sta_content::Overrides) -> (Sim, Arc<ContentDb>) {
    let files = files(ordnance);
    let stems: Vec<String> = ["host", "other", "launch"].map(String::from).to_vec();
    let (db, _) = sta_content::odf::load_with(profile, overrides, &stems, &mut |file, layer| {
        let name = file.trim_end_matches(".odf");
        files.iter().find(|(stem, _)| layer == 0 && stem.eq_ignore_ascii_case(name)).map(|(_, text)| text.clone())
    })
    .unwrap();
    let db = Arc::new(db);
    let seat = |id, team| PlayerSetup { id: PlayerId(id), team: TeamId(team), race: "st".into(), control: Control::Idle };
    let sim = Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![seat(1, 1), seat(2, 2)],
        options: GameOptions::default(),
    });
    (sim, db)
}

fn at(x: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO }
}

const STILL: &str = "rangeScan = 800\nlifeSpan = 1\nshotSpeed = 0\n";

/// Player 1's host and player 2's craft 500 apart: the host's own sensor does not reach.
fn world(profile: Profile, ordnance: &str) -> (Sim, EntityId, EntityId) {
    let (mut sim, db) = sim(profile, ordnance);
    let host = sim.spawn_def(db.key("host").unwrap(), PlayerId(1), at(0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let other = sim.spawn_def(db.key("other").unwrap(), PlayerId(2), at(500), (Fixed::ZERO, Fixed::ONE)).unwrap();
    (sim, host, other)
}

fn sees(sim: &Sim, player: u8, id: EntityId) -> bool {
    sim.view().visible_to(PlayerId(player)).iter().any(|u| u.id == id)
}

fn steps(sim: &mut Sim, n: u64) {
    for _ in 0..n {
        sim.step(&[]);
    }
}

/// In every Armada II family game the launcher's probes scan their `rangeScan` for their owner: the far craft
/// shows, and the view gives the scanner to the fog. Armada I and Native have no probe.
#[test]
fn a_probe_scans_for_its_owner_in_the_armada_two_family() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Sta1Classic, Profile::Native] {
        let (mut sim, host, other) = world(profile, STILL);
        steps(&mut sim, 10);
        let armada2 = profile.is_armada2();
        assert_eq!(sees(&sim, 1, other), armada2, "{profile:?}");
        assert_eq!(!sim.specials.probes().is_empty(), armada2, "{profile:?}");
        let scans = &sim.view().appearance.probe_scans;
        assert_eq!(!scans.is_empty(), armada2, "{profile:?}");
        assert!(scans.iter().all(|s| s.owner == PlayerId(1) && s.range == Fixed::from_int(800) && s.at == at(0)), "{profile:?}");
        // The other side sees nothing through player 1's probes.
        assert!(!sees(&sim, 2, host), "{profile:?}");
    }
}

/// A probe lasts its `lifeSpan` from launch: with the launcher gone the sight goes when the last probe does.
#[test]
fn a_probe_goes_when_its_life_runs_out() {
    let (mut sim, host, other) = world(Profile::Fo4, STILL);
    steps(&mut sim, 10);
    assert!(sees(&sim, 1, other));
    assert!(sim.despawn(host, None));
    steps(&mut sim, sta_core::TICK_HZ as u64 / 2);
    assert!(sees(&sim, 1, other), "the probes still live");
    steps(&mut sim, sta_core::TICK_HZ as u64);
    assert!(sim.specials.probes().is_empty());
    assert!(!sees(&sim, 1, other));
}

/// A probe launcher aims at no class its `validTargets` leaves out, and then fires at a point as with nobody there
/// (read from the hooks, static).
#[test]
fn a_probe_launcher_aims_only_at_the_classes_its_table_names() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for allowed in [Fixed::ZERO, Fixed::ONE] {
            let loaded = sim(profile, STILL).1;
            let mut b = ContentDb::builder().profile(profile).features(profile.features());
            for mut w in loaded.weapons().cloned() {
                w.valid_targets = Some(sta_content::Lookup { base: Fixed::ZERO, rows: vec![("other".into(), allowed)].into() });
                b = b.weapon(w);
            }
            for u in loaded.units().cloned() {
                b = b.unit(u);
            }
            let db = Arc::new(b.build().unwrap());
            let seat = |id, team| PlayerSetup { id: PlayerId(id), team: TeamId(team), race: "st".into(), control: Control::Idle };
            let mut sim = Sim::from_setup(&GameSetup {
                seed: 3, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db),
                players: vec![seat(1, 1), seat(2, 2)], options: GameOptions::default(),
            });
            sim.spawn_def(db.key("host").unwrap(), PlayerId(1), at(0), (Fixed::ZERO, Fixed::ONE)).unwrap();
            let enemy = sim.spawn_def(db.key("other").unwrap(), PlayerId(2), at(500), (Fixed::ZERO, Fixed::ONE)).unwrap();
            steps(&mut sim, 10);
            let probes = sim.specials.probes();
            assert!(!probes.is_empty(), "{profile:?}");
            let aim = if allowed == Fixed::ONE { enemy } else { EntityId::NONE };
            assert!(probes.iter().all(|p| p.target == aim), "{profile:?} {allowed:?}: {probes:?}");
        }
    }
}

/// A probe launcher is an area cannon: its `hitCondition` from 3 up chooses the craft its probes are aimed at in the
/// Fleet Operations games and skips nobody in stock Armada II.
#[test]
fn a_launchers_hit_condition_from_three_up_chooses_whom_its_probes_are_aimed_at() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (mode, hooked) in [(4, false), (5, true), (9, false)] {
            let loaded = sim(profile, STILL).1;
            let mut b = ContentDb::builder().profile(profile).features(profile.features());
            for mut w in loaded.weapons().cloned() {
                if let Some(probe) = &mut w.probe {
                    probe.hit_condition = mode;
                }
                b = b.weapon(w);
            }
            for u in loaded.units().cloned() {
                b = b.unit(u);
            }
            let db = Arc::new(b.build().unwrap());
            let seat = |id, team| PlayerSetup { id: PlayerId(id), team: TeamId(team), race: "st".into(), control: Control::Idle };
            let mut sim = Sim::from_setup(&GameSetup {
                seed: 3, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db),
                players: vec![seat(1, 1), seat(2, 2)], options: GameOptions::default(),
            });
            sim.spawn_def(db.key("host").unwrap(), PlayerId(1), at(0), (Fixed::ZERO, Fixed::ONE)).unwrap();
            let enemy = sim.spawn_def(db.key("other").unwrap(), PlayerId(2), at(500), (Fixed::ZERO, Fixed::ONE)).unwrap();
            steps(&mut sim, 10);
            let probes = sim.specials.probes();
            assert!(!probes.is_empty(), "{profile:?} {mode}");
            let aimed = profile == Profile::Sta2Classic || hooked;
            assert!(probes.iter().all(|p| p.target == if aimed { enemy } else { EntityId::NONE }), "{profile:?} {mode}: {probes:?}");

            // An enemy marked invalid for the launcher's team is no aim under the cannon's own table.
            let seen = sim.specials.probes().len();
            for _ in 0..10 {
                sim.invalid_targets.mark_now(enemy, PlayerId(1));
                steps(&mut sim, 1);
            }
            let late = &sim.specials.probes()[seen..];
            assert!(!late.is_empty(), "{profile:?} {mode}");
            assert!(late.iter().all(|p| (p.target == enemy) == (profile == Profile::Sta2Classic)), "{profile:?} {mode}: marked");
        }
    }
}

/// Only Roots copies `detectCloak` into the probe's scanner: there the probe sees a cloaked craft; elsewhere the
/// key is stored and does nothing.
#[test]
fn a_roots_probe_with_detect_cloak_sees_cloaked_craft() {
    let ordnance = format!("{STILL}detectCloak = 1\n");
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, _, other) = world(profile, &ordnance);
        let flags = &mut sim.units.get_mut(other).unwrap().flags;
        *flags = flags.with(UnitFlags::CLOAKED, true);
        steps(&mut sim, 10);
        assert_eq!(sees(&sim, 1, other), profile == Profile::Fo4, "{profile:?}");
    }
    // Without the key the Roots probe does not see it either.
    let (mut sim, _, other) = world(Profile::Fo4, STILL);
    let flags = &mut sim.units.get_mut(other).unwrap().flags;
    *flags = flags.with(UnitFlags::CLOAKED, true);
    steps(&mut sim, 10);
    assert!(!sees(&sim, 1, other));
}

/// A probe with a speed flies toward the craft it was fired at and stops for good at the point it was fired at;
/// the speed comes from the ordnance's `shotSpeed`.
#[test]
fn a_probe_flies_to_its_point_and_stops() {
    let (mut sim, host, other) = world(Profile::Sta2Classic, "rangeScan = 100\nlifeSpan = 30\nshotSpeed = 300\n");
    steps(&mut sim, 10);
    let first = *sim.specials.probes().iter().find(|p| p.target == other).expect("a probe at the craft");
    assert_eq!(first.goal, at(500));
    assert!(first.at.x > Fixed::ZERO && first.at.x < Fixed::from_int(500), "on its way: {:?}", first.at);
    // The launcher stops firing; the probes fired arrive and stay.
    assert!(sim.despawn(host, None));
    steps(&mut sim, 3 * sta_core::TICK_HZ as u64);
    let probes = sim.specials.probes();
    assert!(!probes.is_empty());
    assert!(probes.iter().filter(|p| p.target == other).all(|p| p.stopped && p.at == at(500)));
    assert!(sees(&sim, 1, other));
}

/// The live probes are saved and hashed: a snapshot restores them with the same digest, and a run on from it
/// matches the one that was not saved.
#[test]
fn the_probes_round_trip_through_a_snapshot() {
    let (mut sim, _, _) = world(Profile::Fo4, "rangeScan = 100\nlifeSpan = 30\nshotSpeed = 300\ndetectCloak = 1\n");
    steps(&mut sim, 10);
    assert!(!sim.specials.probes().is_empty());
    let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.specials.probes(), sim.specials.probes());
    assert_eq!(back.digest(), sim.digest());
    steps(&mut sim, 20);
    steps(&mut back, 20);
    assert_eq!(back.digest(), sim.digest());
    // The probes enter the digest.
    let mut without = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    without.specials.restore_probes(Vec::new(), None).unwrap();
    assert_ne!(without.digest(), sim.digest());
}

/// A probe launcher fires on its shot timer also where the content switches the weapons' shot timing off:
/// probes without a life do not pile up one a tick.
#[test]
fn a_probe_launcher_keeps_its_timer_with_shot_timing_off() {
    let mut overrides = sta_content::Overrides::default();
    assert!(overrides.insert("weapon_shot_timing", false));
    let (mut sim, db) = sim_with(Profile::Fo4, "rangeScan = 800\nshotSpeed = 0\n", &overrides);
    assert!(!db.features().weapon_shot_timing);
    sim.spawn_def(db.key("host").unwrap(), PlayerId(1), at(0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    steps(&mut sim, 30);
    // One shot per `shotDelay` (three ticks) and one probe a shot, as nothing is in reach.
    let fired = sim.specials.probes().len();
    assert!((9..=11).contains(&fired), "{fired} probes");
}

/// A probe whose target craft is gone flies straight on along the last heading it had, past its point, and
/// does not stop.
#[test]
fn a_probe_flies_on_when_its_target_is_gone() {
    let (mut sim, host, other) = world(Profile::Sta2Classic, "rangeScan = 100\nlifeSpan = 30\nshotSpeed = 30\n");
    steps(&mut sim, 10);
    assert!(sim.despawn(host, None));
    // The craft moves off the line, so the probes turn toward it.
    sim.units.get_mut(other).unwrap().pos = Vec3 { x: Fixed::from_int(500), y: Fixed::ZERO, z: Fixed::from_int(300) };
    steps(&mut sim, 1);
    let turned: Vec<_> = sim.specials.probes().iter().filter(|p| p.target == other).map(|p| (p.at, p.heading)).collect();
    assert!(!turned.is_empty() && turned.iter().all(|(_, h)| h.z > Fixed::ZERO));
    assert!(sim.despawn(other, None));
    steps(&mut sim, 3);
    let after: Vec<_> = sim.specials.probes().iter().filter(|p| p.target == other).collect();
    for ((was, heading), p) in turned.iter().zip(&after) {
        assert_eq!(p.heading, *heading, "the last heading is kept");
        assert!(!p.stopped && p.at.z > was.z, "it flies on: {:?} from {:?}", p.at, was);
    }
}
