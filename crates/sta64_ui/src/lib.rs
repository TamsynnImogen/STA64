//! The HUD, the widgets and panels the menus are built from, and the player's input (ADR 0016 K3).
//!
//! It reads `sta64_shared` and `sta64_render` and nothing above them: what it wants done it asks for with a message. The
//! front end's screens, the match, saving, the movies and the audio are in the client, `sta64`.

// The crates below, under the names the files of this crate use (K5).
use sta64_render::render;
use sta64_shared::{app, clock, engine, shared, sim_link};

pub mod input;
pub mod ui;
