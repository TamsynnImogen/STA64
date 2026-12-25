//! The session's diagnostics as the in-game menu shows them.

use std::path::{Path, PathBuf};

use bevy::prelude::*;

/// The last lines of this session's report. Written by `diagnostics`.
#[derive(Resource, Default)]
pub struct Diagnostics {
    pub lines: Vec<String>,
    pub path: Option<PathBuf>,
    pub revision: usize,
}

impl Diagnostics {
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn report_path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn total(&self) -> usize {
        self.revision
    }
}
