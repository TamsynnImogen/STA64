//! What each game gets of the action camera.

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use sta_content::Profile::{self, *};

use super::a2::a2_active;
use super::rules::shot_director;
use crate::sim_link::ContentRes;

/// Every game on Armada II's engine has the shot director; Armada I and STA64's own rules keep the fixed frame.
#[test]
fn the_armada_two_family_runs_the_shot_director() {
    let runs = |p: &Profile| {
        let mut w = World::new();
        w.spawn(super::ActionPicture);
        w.insert_resource(ContentRes(std::sync::Arc::new(sta_content::ContentBuilder::default().profile(*p).build().unwrap())));
        w.run_system_once(a2_active).unwrap()
    };
    for p in Profile::ALL {
        assert_eq!(runs(&p), matches!(p, Sta2Classic | Fo3 | FleetOps4 | Fo4), "{p:?}");
    }
}

/// The wide shot after a cut lasts longer in Fleet Operations 3 than anywhere else; the window's far plane is the same.
#[test]
fn fleet_operations_three_holds_the_master_shot_longer() {
    let of = |p| shot_director(p).map(|r| (r.master_secs, r.far_plane));
    for p in [Sta2Classic, FleetOps4, Fo4] {
        assert_eq!(of(p), Some((1.0, 1000.0)), "{p:?}");
    }
    assert_eq!(of(Fo3), Some((10.0, 1000.0)));
    assert_eq!((of(Native), of(Sta1Classic)), (None, None));
}
