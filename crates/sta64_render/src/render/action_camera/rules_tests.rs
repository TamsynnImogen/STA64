//! What each game gets of the action camera.

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use sta_content::Profile::{self, *};

use super::a2::a2_active;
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
