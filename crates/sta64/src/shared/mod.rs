//! State that more than one part of the client reads: with `app`, `clock`, `engine` and `sim_link` the bottom of
//! the client's modules (ADR 0016 K3; to become the crate `sta64_shared`).
//!
//! Components, resources, messages, states, run conditions and pure functions only: no drawing, no
//! windows or panels, no asset file formats (one exception, with its reason: `team_colours`).
//! The owner keeps the systems that write the state. These five modules import nothing else from the
//! client; the test below keeps it so.

pub mod adapter;
pub mod camera;
pub(crate) mod craft_names;
pub mod i18n;
pub mod instance_names;
pub mod keys;
pub mod launch_options;
pub mod local_player;
pub(crate) mod map_objects;
pub mod match_markers;
pub(crate) mod mcp_seat;
pub mod mounted;
pub mod notices;
pub mod run;
pub mod selection;
pub mod settings;
pub mod team_colours;
pub mod ui_profile;
pub mod widgets;

#[cfg(test)]
mod import_guard;
