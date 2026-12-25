//! Everything STA64's client draws on the map (ADR 0016 K3): models, sprites, particles, planets, nebulae, the sky,
//! the ships and the marks over them.
//!
//! It reads `sta64_shared` and nothing above it. The HUD, the menus, the input and the audio are the crates above.

// The shared modules under the names the files of this crate use (K5).
use sta64_shared::{app, clock, engine, shared, sim_link};

pub mod render;
