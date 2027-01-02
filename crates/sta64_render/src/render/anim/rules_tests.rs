//! How each game plays a model at each cue. The motion itself is tested in `motion_tests.rs`.

use sta_content::Profile::{self, *};

use super::rules::{Cue, Docks, Play, YardAsks, at_creation, docks, moves_whole_models, of_effects, play, upgrade_leaves_yard_shut, workers_leave_only_at_the_start, yard_asks};

const ARMADA_TWO: [Profile; 4] = [Fo4, FleetOps4, Fo3, Sta2Classic];

/// The games that answer `want`, in the order of [`Profile::ALL`].
fn games<T: PartialEq>(ask: impl Fn(Profile) -> T, want: T) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| ask(p) == want).collect()
}

#[test]
fn every_cue_plays_as_its_game_has_it() {
    use Cue::*;
    let row = |cue| (play(Sta1Classic, cue), ARMADA_TWO.map(|p| play(p, cue)));
    let all = |play| (Some(play), [Some(play); 4]);
    assert_eq!(row(OwnWeaponFires), (None, [Some(Play::Forward); 4]));
    assert_eq!(row(Replaces), (None, [Some(Play::Forward); 4]));
    assert_eq!(row(FreighterLeaves), (Some(Play::Forward), [Some(Play::Rest); 4]));
    for cue in [RigStarts, CraftDocks, YardDone, UnderConstruction] {
        assert_eq!(row(cue), all(Play::Forward), "{cue:?}");
    }
    for cue in [RigDone, CraftLeaves, YardBuilds] {
        assert_eq!(row(cue), all(Play::Back), "{cue:?}");
    }
    assert_eq!(row(FreighterDocks), all(Play::Loop));
    assert_eq!((row(WormholesOpen), row(WormholesClose)), (all(Play::Loop), all(Play::Forward)));
    assert_eq!(row(Ghost), all(Play::Rest));
}

#[test]
fn only_the_native_profile_plays_tracks_one_by_one() {
    assert_eq!(games(moves_whole_models, false), [Native]);
    assert_eq!(games(|p| at_creation(p, "research", None).is_none(), true), [Native]);
    assert_eq!(games(|p| play(p, Cue::RigStarts), None), [Native]);
    assert_eq!(games(of_effects, Some(Play::Loop)), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
}

#[test]
fn only_armada_one_asks_a_yard_at_each_build_alone() {
    assert_eq!(games(yard_asks, Some(YardAsks::AtEachBuild)), [Sta1Classic]);
    assert_eq!(games(yard_asks, Some(YardAsks::Always)), ARMADA_TWO);
}

/// A dish or a ring that nothing in the unit's content plays stands still in every original game, and the rocks of an
/// asteroid field never do.
#[test]
fn idle_tracks_rest_except_on_asteroid_fields() {
    let way = |class: &'static str| move |p| at_creation(p, class, None).map(|(play, _)| play);
    for class in ["sensor", "research", "planet_obj"] {
        assert_eq!(games(way(class), Some(Play::Rest)), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic], "{class}");
    }
    assert_eq!(games(way("AsteroidField"), Some(Play::Loop)), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
}

/// A starbase takes freighters and craft for repairs in the Armada II family; in Armada I only the craft move it.
#[test]
fn whose_docking_moves_a_station() {
    let of = |class: &'static str| {
        move |p| {
            let mut def = sta_content::UnitDef::new("fx_station", class);
            def.repair.repair_facility = Some(true);
            docks(p, &def)
        }
    };
    let originals = [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic];
    let freight = Docks { freighter: true, craft: false };
    let craft = Docks { freighter: false, craft: true };
    assert_eq!(games(of("mining"), freight), originals);
    assert_eq!(games(of("starbase"), Docks { freighter: true, craft: true }), ARMADA_TWO);
    assert_eq!(games(of("starbase"), craft), [Sta1Classic]);
    assert_eq!(games(of("trading_station"), freight), ARMADA_TWO);
    assert_eq!(games(of("shipyard"), craft), originals);
    assert_eq!(games(of("mining"), Docks::default()), [Native]);
}

#[test]
fn only_armada_one_has_upgrades_whose_end_moves_nothing() {
    assert_eq!(games(upgrade_leaves_yard_shut, true), [Sta1Classic]);
    assert_eq!(games(workers_leave_only_at_the_start, false), [Native]);
}
