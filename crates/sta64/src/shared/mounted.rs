//! The mounted install.

use bevy::prelude::*;

/// The install and the mods over it, as the client reads them. Written by `run` at the start and by the
/// front end when another mod is chosen.
#[derive(Resource)]
pub struct Mounted(pub sta_vfs::Vfs);
