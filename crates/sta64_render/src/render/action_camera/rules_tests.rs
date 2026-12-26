//! What each game gets of the action camera.

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use sta_content::Profile::{self, *};

use super::a2::a2_active;
use crate::sim_link::ContentRes;

/// Armada II's window has a shot director; every other game keeps the Armada I window's fixed frame.
#[test]
fn only_armada_two_runs_the_shot_director() {
    let runs = |p: &Profile| {
        let mut w = World::new();
        w.spawn(super::ActionPicture);
        w.insert_resource(ContentRes(std::sync::Arc::new(sta_content::ContentBuilder::default().profile(*p).build().unwrap())));
        w.run_system_once(a2_active).unwrap()
    };
    assert_eq!(Profile::ALL.into_iter().filter(runs).collect::<Vec<_>>(), [Sta2Classic]);
}
