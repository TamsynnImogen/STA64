//! What each game gets of the yard's building motion. The motion itself is tested in `anim.rs`.

use sta_content::Profile::{self, *};

use super::*;

/// The games whose new yard answers `want` to `asked` (building, launching) in turn, in the order of [`Profile::ALL`].
fn yards(asked: &[(bool, bool)], want: &[bool]) -> Vec<Profile> {
    let opens = |p| {
        let mut yard = YardPlayback::new(p);
        asked.iter().map(|&(building, launching)| yard.open(building, launching)).collect::<Vec<_>>()
    };
    Profile::ALL.into_iter().filter(|&p| opens(p) == want).collect()
}

#[test]
fn only_armada_ones_yard_rests_shut_until_its_first_build_ends() {
    let builds = [(false, false), (true, false), (false, false)];
    assert_eq!(yards(&builds, &[false, false, true]), [Sta1Classic]);
    assert_eq!(yards(&builds, &[true, false, true]), [Native, Fo4, FleetOps4, Fo3, Sta2Classic]);
}

#[test]
fn only_the_armada_two_family_holds_a_yard_while_its_craft_leaves() {
    let leaves = [(true, false), (false, true), (false, false)];
    assert_eq!(yards(&leaves, &[false, false, true]), [Fo4, FleetOps4, Fo3, Sta2Classic]);
    assert_eq!(yards(&leaves, &[false, true, true]), [Native, Sta1Classic]);
}

/// Shut half way through opening: the family's yard jumps to its last key, the others move on from where they are.
#[test]
fn only_the_armada_two_family_restarts_the_motion_on_each_change() {
    let keys = AnimKeys::Matrix((0..20).map(|i| Transform::from_xyz(i as f32, 0.0, 0.0)).collect());
    let track = NodeAnim { period: 2.0, base: Transform::IDENTITY, keys };
    let jumps = |p: &Profile| {
        let mut yard = YardPlayback::new(*p);
        yard.pose(&track, 0.0, true, false);
        yard.pose(&track, 0.0, false, false);
        yard.pose(&track, 1.0, true, false).translation.x == 19.0
    };
    assert_eq!(Profile::ALL.into_iter().filter(jumps).collect::<Vec<_>>(), [Fo4, FleetOps4, Fo3, Sta2Classic]);
}

/// A dish or a ring that nothing in the unit's content plays stands still in every original game.
#[test]
fn idle_tracks_loop_only_in_the_native_profile_and_on_asteroid_fields() {
    let rests = |class: &str| Profile::ALL.into_iter().filter(|&p| rules::idle_tracks_rest(p, class)).collect::<Vec<_>>();
    assert_eq!(rests("sensor"), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert_eq!(rests("research"), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert_eq!(rests("planet_obj"), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert!(rests("AsteroidField").is_empty());
}

/// A starbase and a trading station move while a freighter is docked, without a dock named in their ODF.
#[test]
fn starbases_and_trading_stations_dock_freighters_in_the_original_games() {
    let docks = |class: &str| Profile::ALL.into_iter().filter(|&p| rules::docks_freighters(p, class)).collect::<Vec<_>>();
    assert_eq!(docks("starbase"), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert_eq!(docks("Trading_Station"), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert!(docks("research").is_empty());
}
