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

/// A ship of player 1 whose special releases a probe from one of two nodes, ahead of it and behind it; its ordnance's
/// `orders` and the launcher's `keys`. It faces along x.
fn releaser(profile: Profile, keys: &str, ordnance: &str) -> (Sim, Arc<ContentDb>, EntityId) {
    let host = format!("classLabel = \"wingman\"\naiName = \"{}\"\nunitName = \"Host\"\nrangeScan = 10\nmaxHealth = 100\nmaxSpecialEnergy = 100\n\
        weapon1 = \"launch\"\nweaponHardpoints1 = \"bow\" \"stern\"\n", sta_content::Controller::Craft.ai_name());
    let launch = format!("classLabel = \"minelayer\"\nwpnName = \"Probe\"\nspecial = 1\nneedTarget = 0\ntargetLocation = 0\nordName = \"probe\"\nrange = 600\nshotDelay = 1\ninitialShotDelayModifier = 0\n{keys}");
    let files = [
        ("host", host),
        ("other", "classLabel = \"wingman\"\nunitName = \"Other\"\nrangeScan = 10\nmaxHealth = 100\n".to_owned()),
        ("launch", launch),
        ("probe", format!("classLabel = \"probetorpedo\"\nrangeScan = 400\nlifeSpan = 20\nshotSpeed = 150\n{ordnance}")),
    ];
    let (loaded, _) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &["host", "other", "launch"].map(String::from), &mut |file, layer| {
        let name = file.trim_end_matches(".odf");
        files.iter().find(|(stem, _)| layer == 0 && stem.eq_ignore_ascii_case(name)).map(|(_, text)| text.clone())
    })
    .unwrap();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in loaded.weapons().cloned() {
        b = b.weapon(w);
    }
    for mut u in loaded.units().cloned() {
        if Some(u.key) == loaded.key("host") {
            let node = |z| Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(z) };
            u.hit_hardpoints.resolved = true;
            u.hit_hardpoints.origins = vec![(0, vec![node(40), node(-20)])];
        }
        b = b.unit(u);
    }
    let db = Arc::new(b.build().unwrap());
    let seat = |id, team| PlayerSetup { id: PlayerId(id), team: TeamId(team), race: "st".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db),
        players: vec![seat(1, 1), seat(2, 2)], options: GameOptions::default(),
    });
    let host = sim.spawn_def(db.key("host").unwrap(), PlayerId(1), at(1000), (Fixed::ONE, Fixed::ZERO)).unwrap();
    (sim, db, host)
}

fn press(sim: &mut Sim, ship: EntityId) -> Vec<crate::SimEvent> {
    use crate::command::{Command, CommandKind, Order, Target};
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![ship], slot: 0, target: Target::None }) }]).events
}

/// Pressed, the special `minelayer` lets one probe go: from the node behind the ship, straight along the ship's front at
/// `shotSpeed`, scanning for its owner's team until `lifeSpan` is over. The press is paid, heard and recharged.
#[test]
fn a_special_minelayer_lets_a_probe_go_at_the_press() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, db, host) = releaser(profile, "", "specialEnergyCost = 30\n");
        let other = sim.spawn_def(db.key("other").unwrap(), PlayerId(2), at(2500), (Fixed::ZERO, Fixed::ONE)).unwrap();
        steps(&mut sim, 30);
        assert!(sim.specials.probes().is_empty(), "{profile:?}: it waits for its order");
        let energy = sim.specials.energy_of(host).unwrap();
        let events = press(&mut sim, host);
        let fired = |events: &[crate::SimEvent]| events.iter().filter(|e| matches!(e, crate::SimEvent::Fired { shooter, .. } if *shooter == host)).count();
        assert_eq!(fired(&events), 1, "{profile:?}: {events:?}");
        assert!(sim.specials.energy_of(host).unwrap() < energy - Fixed::from_int(29), "{profile:?}");
        let [probe] = sim.specials.probes() else { panic!("{profile:?}: {:?}", sim.specials.probes()) };
        assert_eq!((probe.owner, probe.target, probe.from), (PlayerId(1), EntityId::NONE, at(980)), "{profile:?}");
        assert_eq!(fired(&press(&mut sim, host)), 0, "{profile:?}: recharging");
        steps(&mut sim, 8 * sta_core::TICK_HZ as u64);
        let row = sim.view().appearance.probes[0];
        // 980 + 8 s at 150.
        assert!((row.at.x - Fixed::from_int(2180)).abs() < Fixed::from_int(20) && row.at.z.abs() < Fixed::ONE, "{profile:?}: {row:?}");
        assert!(sees(&sim, 1, other), "{profile:?}: in the probe's reach");
        // The probe flies on after a save.
        let saved = sim.snapshot();
        let back = Sim::from_snapshot(&saved, Some(db.clone())).unwrap();
        assert_eq!((back.specials.probes(), back.digest()), (sim.specials.probes(), sim.digest()), "{profile:?}");
        steps(&mut sim, 12 * sta_core::TICK_HZ as u64 + 2);
        assert!(sim.specials.probes().is_empty(), "{profile:?}: its life is over");
        assert!(!sees(&sim, 1, other), "{profile:?}");
    }
}

/// A custom fire arc has nothing to leave out of a press without a target.
#[test]
fn a_fire_arc_does_not_hold_a_probe_back() {
    let (mut sim, db, host) = releaser(Profile::Fo4, "fireArcMode = \"cone\"\nfireArcYaw = 0\nfireArcPitch = 13\nfireArcAngle = 40\n", "");
    let launch = db.weapon(db.key("launch").unwrap()).unwrap();
    assert!(launch.custom_arc.is_some() && db.rules().custom_fire_arcs(), "the arc is read");
    press(&mut sim, host);
    assert_eq!(sim.specials.probes().len(), 1);
}

/// Without a node of its list on the model the launcher lets nothing go, and nothing is paid.
#[test]
fn a_probe_needs_a_node() {
    let (sim, db, _) = releaser(Profile::Fo4, "", "specialEnergyCost = 30\n");
    let host = db.key("host").unwrap();
    let caster = sim.units.iter().next().unwrap();
    let mut bare = db.unit(host).unwrap().clone();
    bare.hit_hardpoints.origins.clear();
    let weapon = db.weapon(db.key("launch").unwrap()).unwrap();
    let start = super::nodes::start(&db, caster, &bare, 0, weapon, crate::command::Target::None, caster.pos);
    assert_eq!(start, super::nodes::Start::Refused);
}

/// Every volley of an area launcher's probes is heard once, and its probes are drawn, those without a scanner too.
#[test]
fn an_area_launchers_probes_are_heard_and_drawn() {
    let (mut sim, host, _) = world(Profile::Fo4, "rangeScan = 0\nlifeSpan = 5\nshotSpeed = 50\n");
    let mut heard = 0;
    for _ in 0..40 {
        heard += sim.step(&[]).events.iter().filter(|e| matches!(e, crate::SimEvent::WeaponFireSound { shooter, .. } if *shooter == host)).count();
    }
    let view = sim.view();
    assert!(heard > 0);
    assert_eq!((view.appearance.probes.len(), view.appearance.probe_scans.len()), (heard, 0));
}
