//! The game setup's build-time modifier and the `buildTime` default (`sta_content::build_time`):
//! which items it scales in which profile, and that a yard builds in the scaled time. ODFs are
//! invented.

use super::*;
use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};
use sta_content::{MapDef, Profile};
use sta_core::TeamId;
use std::sync::Arc;

const OWNER: PlayerId = PlayerId(0);

/// Invented ODFs: a yard and items of each class-flag kind.
fn odfs() -> Vec<(&'static str, &'static str)> {
    vec![
        ("yard", "classLabel = \"shipyard\"\nbuildTime = 20\nbuildItem0 = \"cruiser\"\n"),
        ("cruiser", "classLabel = \"wingman\"\nship = 1\nbuildTime = 20\n"),
        ("outpost", "classLabel = \"starbase\"\nbuildTime = 20\n"),
        ("pupa", "classLabel = \"wingman\"\nevolve = 1\nbuildTime = 20\n"),
        ("hangar", "classLabel = \"starbase\"\nship = 1\nfacility = 1\nbuildTime = 20\n"),
        ("market", "classLabel = \"trading_station\"\ntrade_station = 1\nbuildTime = 20\n"),
        ("bare", "classLabel = \"wingman\"\nship = 1\n"),
        ("odd", "classLabel = \"wingman\"\nship = 1\nbuildTime = 5.02\n"),
        // The one file name the engine never scales.
        (exempt(), "classLabel = \"wingman\"\nship = 1\nbuildTime = 20\n"),
    ]
}

/// The stem of [`sta_content::build_time::UNSCALED_FILE`].
fn exempt() -> &'static str {
    sta_content::build_time::UNSCALED_FILE.trim_end_matches(".odf")
}

fn content(profile: Profile) -> Arc<ContentDb> {
    let files = odfs();
    let stems: Vec<String> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
    let (db, warnings) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &stems, &mut |file, layer| {
        let name = file.trim_end_matches(".odf");
        files.iter().find(|(stem, _)| layer == 0 && *stem == name).map(|(_, text)| (*text).to_owned())
    }).unwrap();
    assert!(warnings.iter().all(|w| !w.message.contains("skipped") || w.file == "market" && profile == Profile::Sta1Classic), "{profile:?}: {warnings:?}");
    Arc::new(db)
}

fn ticks(db: &ContentDb, name: &str, percent: u16) -> u64 {
    let times = BuildTimes { setup: sta_content::build_time::modifier(db.profile(), percent), ..BuildTimes::default() };
    ticks_of(db, db.key(name).unwrap(), &times, PlayerId(0))
}

#[test]
fn ships_and_evolve_items_build_in_the_scaled_time() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        assert_eq!(ticks(&db, "cruiser", 50), 300, "{profile:?}: 20 s at 50 %");
        assert_eq!(ticks(&db, "cruiser", 100), 600, "{profile:?}");
        assert_eq!(ticks(&db, "pupa", 50), 300, "{profile:?}: evolve items scale");
        assert_eq!(ticks(&db, "hangar", 50), 300, "{profile:?}: ship and facility scales");
        assert_eq!(ticks(&db, "outpost", 50), 600, "{profile:?}: a station does not scale");
        assert_eq!(ticks(&db, "market", 50), 600, "{profile:?}: a trade station builds unscaled");
        assert_eq!(ticks(&db, exempt(), 50), 600, "{profile:?}: the exempt name");
        // The read seconds are scaled, not the rounded ticks: 5.02 s is 151 ticks, but half of
        // it is 75.3 ticks, so 75.
        assert_eq!(ticks(&db, "odd", 100), 151, "{profile:?}");
        assert_eq!(ticks(&db, "odd", 50), 75, "{profile:?}");
    }
    // Stock Armada II's slider goes to 2.95, the hooks' to 2.00.
    assert_eq!(ticks(&content(Profile::Sta2Classic), "cruiser", 295), 1770);
    assert_eq!(ticks(&content(Profile::Fo4), "cruiser", 295), 1200);
}

#[test]
fn armada_one_has_no_modifier() {
    let db = content(Profile::Sta1Classic);
    assert_eq!(ticks(&db, "cruiser", 50), 600);
    assert_eq!(ticks(&db, "pupa", 50), 600);
}

#[test]
fn an_item_without_build_time_builds_in_five_seconds_in_the_armada_two_family() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        assert_eq!(ticks(&db, "bare", 100), 150, "{profile:?}");
        assert_eq!(ticks(&db, "bare", 50), 75, "{profile:?}");
    }
    // Armada I keeps STA64's one tick (its default was not read).
    assert_eq!(ticks(&content(Profile::Sta1Classic), "bare", 100), 1);
}

/// A yard in a match at 50 % finishes a 20-second ship after 300 ticks, and the producer row
/// shows the scaled time.
#[test]
fn a_yard_builds_in_the_scaled_time() {
    let db = content(Profile::Fo4);
    let options = GameOptions { build_time_percent: 50, ..GameOptions::default() };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![PlayerSetup { id: OWNER, team: TeamId(0), race: "fx".into(), control: Control::Human }],
        options,
    });
    let yard = sim.spawn_def(db.key("yard").unwrap(), OWNER, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let what = db.key("cruiser").unwrap();
    sim.step(&[Command { player: OWNER, seq: 0, kind: CommandKind::Order(Order::Build { builder: yard, what, at: None }) }]);
    let mut built = None;
    for tick in 1..=400u64 {
        let out = sim.step(&[]);
        if tick == 10 {
            let row = out.view.producer_rows.iter().find(|row| row.id == yard).and_then(|row| row.building);
            assert_eq!(row.map(|[_, of]| of), Some(300));
            assert_eq!(out.view.attrs.build_time_factor, Some(0.5), "the view carries the match's factor");
        }
        if out.events.iter().any(|e| matches!(e, SimEvent::Built { builder, .. } if *builder == yard)) {
            built = Some(tick);
            break;
        }
    }
    let built = built.expect("the yard finished the ship");
    assert!((299..=301).contains(&built), "finished after {built} ticks");
}

/// A match at the default modifier carries no factor in the view.
#[test]
fn the_view_carries_no_factor_at_the_default() {
    let db = content(Profile::Fo4);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![PlayerSetup { id: OWNER, team: TeamId(0), race: "fx".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    assert_eq!(sim.step(&[]).view.attrs.build_time_factor, None);
}
