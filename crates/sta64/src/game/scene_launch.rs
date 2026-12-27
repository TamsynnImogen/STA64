//! A windowed match built from a bench scene (`--scene <ini>` without
//! `--headless`, docs/TESTBENCH.md "Scenes"): the map view's own BZN
//! conversion, the scene's `Map=`/`MapObjects=` and `[Object.*]` on top,
//! playing the scene's lowest `Team=` seat. See [`crate::map::build_scene_sim`].

use std::{collections::BTreeSet, path::Path};

use bevy::prelude::*;
use sta_bench::parse::SceneFile;

/// Present for the run when `--scene` was given without `--headless`; read
/// once by the map view's rebuild (parallel to
/// [`super::mission_host::MissionLaunch`]).
#[derive(Resource)]
pub struct SceneLaunch {
    pub scene: SceneFile,
    /// The scene's `Map=`, required for a windowed match (there is no HUD
    /// over an empty map).
    pub map_name: String,
}

impl SceneLaunch {
    pub(crate) fn teams(&self) -> BTreeSet<u8> {
        self.scene.objects.iter().filter(|object| object.team > 0).map(|object| object.team as u8).collect()
    }

    /// Bind the HUD and input to the same first playable team as the scene simulation.
    pub(crate) fn install(self, app: &mut App) {
        let seat = self.teams().first().copied();
        app.insert_resource(crate::map::MapSeat(seat)).insert_resource(self);
    }

    /// Read and parse the scene file named by `--scene`.
    pub fn prepare(path: &Path) -> Result<SceneLaunch, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let scene = SceneFile::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let map_name = scene
            .scene
            .map
            .clone()
            .ok_or_else(|| format!("{}: a windowed --scene needs Map=<name> (the front end has no empty map to show)", path.display()))?;
        Ok(SceneLaunch { scene, map_name })
    }
}
