//! The mounted install.

use bevy::prelude::*;

/// The install and the mods over it, as the client reads them. Written by `run` at the start, by `game::flow` when
/// another mod is chosen, and by `bench`.
#[derive(Resource)]
pub struct Mounted(pub sta_vfs::Vfs);
