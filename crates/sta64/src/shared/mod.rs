//! State that more than one part of the client reads: the bottom of the client's modules
//! (ADR 0016 K3; to become the crate `sta64_shared`).
//!
//! Components, resources, messages, states, run conditions and pure functions only: no drawing, no
//! windows or panels, no asset file formats (one exception, with its reason: `team_colours`).
//! The owner keeps the systems that write the state. Nothing here imports another module of the client;
//! the test below keeps it so.

pub mod camera;
pub mod local_player;
pub mod match_markers;
pub mod mounted;
pub mod team_colours;

#[cfg(test)]
mod import_guard;
