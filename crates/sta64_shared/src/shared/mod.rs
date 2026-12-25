//! State that more than one part of the client reads: with `app`, `clock`, `engine` and `sim_link` the bottom of
//! the client (ADR 0016 K3).
//!
//! Components, resources, messages, states, run conditions and pure functions only: no drawing, no
//! windows or panels, no asset file formats (one exception, with its reason: `team_colours`).
//! The owner keeps the systems that write the state.

pub mod adapter;
pub mod camera;
pub mod craft_names;
pub mod diagnostics;
pub mod i18n;
pub mod instance_names;
pub mod keys;
pub mod launch_options;
pub mod local_player;
pub mod map_objects;
pub mod match_markers;
pub mod mcp_seat;
pub mod mission_run;
pub mod mounted;
pub mod movies;
pub mod notices;
pub mod outcome;
pub mod run;
pub mod saves;
pub mod selection;
pub mod settings;
pub mod sound;
pub mod team_colours;
pub mod text_entry;
pub mod ui_profile;
pub mod user_dirs;
pub mod widgets;
