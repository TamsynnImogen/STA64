//! What each game gets of the cloak look. How a craft fades in a running match is tested in `stock_cloak.rs`.

use sta_content::Profile::{self, *};

use super::*;

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

fn row(phase: CloakPhase, left: Tick) -> CloakRow {
    CloakRow { id: sta_sim::EntityId(1), phase, left, total: 10 }
}

#[test]
fn each_game_gets_its_ripple() {
    let ripple = |rule| games(|p| ShimmerRule::of(p) == rule);
    assert_eq!(ripple(ShimmerRule::None), [Sta1Classic]);
    assert_eq!(ripple(ShimmerRule::Engine), [Native, FleetOps4, Fo3, Sta2Classic]);
    assert_eq!(ripple(ShimmerRule::Roots), [Fo4]);
}

#[test]
fn only_roots_keeps_more_of_a_cloaked_craft() {
    assert_eq!(games(|p| cloaked_alpha(p) == ROOTS_CLOAKED_ALPHA), [Fo4]);
    assert_eq!(games(|p| cloaked_alpha(p) == CLOAKED_ALPHA), [Native, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert_eq!(games(|p| alpha(p, Some(&row(CloakPhase::Cloaked, 0)), 0.0, 0.4) == cloaked_alpha(p)), Profile::ALL);
    assert_eq!(games(|p| alpha(p, None, 0.0, 0.4) == 1.0), Profile::ALL);
}

/// Half way through either change: Armada I shows the one value all its craft share, the others the craft's own way.
#[test]
fn only_armada_one_fades_all_craft_together() {
    for phase in [CloakPhase::Engaging, CloakPhase::Disengaging] {
        let shown = |p, ping| alpha(p, Some(&row(phase, 5)), 1.0, ping);
        assert_eq!(games(|p| shown(p, 0.4) == 0.4 && shown(p, 0.7) == 0.7), [Sta1Classic], "{phase:?}");
        assert_eq!(games(|p| (shown(p, 0.4) - (1.0 + cloaked_alpha(p)) / 2.0).abs() < 1e-6), [Native, Fo4, FleetOps4, Fo3, Sta2Classic], "{phase:?}");
    }
}
