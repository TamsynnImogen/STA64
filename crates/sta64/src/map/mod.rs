//! Map view: a BZN from the mounted install, every object placed with its model.
//!
//! Object to model: the SOD (or M3D, glTF) named like the object's ODF, scaled by
//! the ODF's `ScaleSOD`; asteroid fields are drawn as individual rocks and have no
//! model. The BZN team picks the object's entry in `teamcolor.odf`. The map's
//! `BackgroundArt` SOD is the skybox, drawn unlit around the camera.
//!
//! Controls: left click/drag select, right click move, Space stop, Left/Right
//! map, PgUp/PgDn x10, WASD pan, middle-drag orbit, wheel zoom, R reset view.

mod rules;
mod sky;
mod stars;

use crate::clock::AnimClock;
use crate::game::flow::ActiveMatch;
use crate::render::model_scene::{self, PartCache, SpawnCtx, to_bevy};
use crate::render::sprites::SpriteTables;
use crate::render::textures::{Loader, TextureCache};
use crate::render::units::SelectRadius;
use crate::sim_link::{CommandQueue, ContentRes, Selection, SimEntity, SimLink};
use crate::shared::{mounted::Mounted, camera::Orbit, team_colours::TeamColours};
use bevy::app::{HierarchyPropagatePlugin, Propagate};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ClearColorConfig, PerspectiveProjection, Projection};
use bevy::image::CompressedImageFormats;
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use sta_assets::a2fmt::Matrix34;
use sta_assets::model::Model;
use std::collections::HashMap;
use std::sync::Arc;
use sta_content::{ContentDb, MapDef, OdfIndex};
use sta_sim::command::LocalRouter;
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{EntityId, Fixed, PlayerId, Sim, TeamId};

use crate::shared::camera::{BACKDROP_LAYER, BACKGROUND_LAYER, BackgroundCamera, MainCamera, SCENE_FAR};
use crate::shared::match_markers::{MapLightSource, BackgroundObject, MatchEntity};
use crate::shared::keys::KeyBindings;
use crate::input::camera_tactical::camera_moves;
use crate::shared::run::DebugOverlay;
use crate::shared::map_objects::{
    FIELD_RADIUS, PLANET_FALLBACK_RADIUS, ghost_pick_radius, planet_under_the_layers, resource_pick_radius,
};
use crate::shared::camera::FocusBounds;

#[derive(Resource)]
pub struct MapBrowser {
    pub maps: Vec<String>,
    pub index: usize,
    pub dirty: bool,
    pub mount_summary: String,
    pub info: String,
}

/// Match and campaign candidates. The scene SOL remains available to the map browser.
pub(crate) fn match_map_paths(vfs: &sta_vfs::Vfs) -> impl Iterator<Item = String> {
    vfs.list("bzn").into_iter().filter(|path| {
        path != crate::frontend::scene::MENU_SOL_PATH && (path.ends_with(".bzn") || path.ends_with(".sol"))
    })
}

pub fn browser(vfs: &sta_vfs::Vfs, initial: Option<&str>, mount_summary: String) -> MapBrowser {
    let mut maps: Vec<String> = vfs
        .list("bzn")
        .into_iter()
        .filter(|p| p.ends_with(".bzn") || p.ends_with(".sol"))
        .map(|p| p.trim_start_matches("bzn/").trim_end_matches(".bzn").trim_end_matches(".sol").to_owned())
        .collect();
    maps.sort();
    maps.dedup();
    let index = initial
        .and_then(|n| {
            let n = n.to_ascii_lowercase();
            maps.iter().position(|m| *m == n.trim_end_matches(".bzn").trim_end_matches(".sol"))
        })
        .unwrap_or(0);
    MapBrowser {
        maps,
        index,
        dirty: true,
        mount_summary,
        info: String::new(),
    }
}

/// The seat this client plays in the map view (`--seat <n>`): the link speaks for
/// it, `LocalPlayer` is it (so the fog and shroud are its) and only its units take
/// orders. `None` (the default) is the view as before: every unit visible, every
/// team's ships ordered, as the bench.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MapSeat(pub Option<u8>);

/// The sim's content, loaded once per mount: the database and the ODF index its
/// map conversions resolve scenery through.
#[derive(Clone)]
pub(crate) struct SimContent {
    pub(crate) db: Arc<ContentDb>,
    pub(crate) index: Arc<OdfIndex>,
    /// The race ODFs: start units, stock, GUI cfg and music per race.
    pub(crate) races: Arc<sta_content::Races>,
}

/// Loaded models, kept across maps, and the render-side ODF cache.
#[derive(Resource, Default)]
pub(crate) struct Catalogue {
    /// What the sim reads: `ContentDb::load` (CON-03) of the mount.
    content: Option<SimContent>,
    /// What only the renderer reads (nebula and planet keys, the starfield's
    /// sprites): the ODFs the map names, as raw keys. The sim's database does not
    /// carry them.
    legacy: sta_content::legacy::Legacy,
    models: HashMap<String, Option<(String, Arc<Model>)>>,
    /// The moon each resource marker is swapped for (RND-16), read from its ODFs.
    moons: crate::render::moons::MoonVariants,
    report: Option<crate::diagnostics::Report>,
}

impl Catalogue {
    pub(crate) fn with_report(report: crate::diagnostics::Report) -> Self {
        Self { report: Some(report), ..Self::default() }
    }

    /// New caches for a mod switch, sharing the same local session log.
    pub(crate) fn next_mount(&self) -> Self {
        Self { report: self.report.clone(), ..Self::default() }
    }

    pub(crate) fn report(&self, category: &str, detail: &str) {
        if let Some(report) = &self.report {
            report.record(category, detail);
        }
    }

    /// The mount's content database, built on first use.
    pub(crate) fn content(&mut self, vfs: &sta_vfs::Vfs) -> Result<&SimContent, String> {
        if self.content.is_none() {
            let (index, dupes) = OdfIndex::build(vfs);
            let (db, warnings) = ContentDb::load(vfs, &index).map_err(|e| {
                let detail = e.to_string();
                self.report("Content load failed", &detail);
                detail
            })?;
            info!(
                "content: {} definitions, profile {:?}, {} warnings ({} duplicate ODFs)",
                db.len(),
                db.profile(),
                warnings.len(),
                dupes.len()
            );
            let (races, race_warnings) = sta_content::Races::load(vfs, &index);
            info!("races: {} ({} warnings)", races.iter().map(|r| r.stem.as_str()).collect::<Vec<_>>().join(", "), race_warnings.len());
            if let Some(report) = &self.report {
                let mounted = vfs.layers().iter().map(|layer| layer.name()).collect::<Vec<_>>().join(" -> ");
                let category = if mounted.is_empty() { "Content".to_owned() } else { format!("Content ({mounted})") };
                report.record_all(&category, warnings.iter().chain(&race_warnings).map(ToString::to_string));
            }
            self.content = Some(SimContent { db: Arc::new(db), index: Arc::new(index), races: Arc::new(races) });
        }
        Ok(self.content.as_ref().expect("just set"))
    }

    fn model(&mut self, vfs: &sta_vfs::Vfs, name: &str) -> Option<(String, Arc<Model>)> {
        let key = name.to_ascii_lowercase();
        let key = key.trim_end_matches(".sod").to_owned();
        if let Some(m) = self.models.get(&key) {
            return m.clone();
        }
        let m = sta_assets::find_model(vfs, &key).and_then(|(path, fmt)| match sta_assets::load_model(vfs, &path, fmt) {
            Ok(m) => Some((path, Arc::new(m))),
            Err(e) => {
                warn!("{e}");
                None
            }
        });
        self.models.insert(key, m.clone());
        m
    }
}

/// The sim entities a map file's objects became, by the object's index in the file: the
/// conversion says which map object each became ([`sta_content::map::Conversion::placed`]), the sim
/// which entity it made of that ([`Sim::map_objects`]). Not by place, definition or owner, which the
/// conversion and the sim may change.
struct Placed {
    objects: Vec<Option<EntityId>>,
    /// Whether the conversion made a map object of it.
    map_object: Vec<bool>,
    /// The entities no object took yet, with their owners.
    left: std::collections::BTreeMap<EntityId, PlayerId>,
}

impl Placed {
    fn of(sim: &Sim, converted: &[Option<usize>]) -> Placed {
        use sta_sim::WorldSource;
        Placed {
            objects: converted.iter().map(|at| sim.map_objects().get((*at)?).copied().flatten()).collect(),
            map_object: converted.iter().map(Option::is_some).collect(),
            left: sim.view().units.iter().map(|u| (u.id, u.owner)).collect(),
        }
    }

    /// The entity of the file's object `index`, once.
    fn take(&mut self, index: usize) -> Option<EntityId> {
        let id = self.peek(index)?;
        self.left.remove(&id);
        Some(id)
    }

    /// The entity [`Placed::take`] would take, left in place.
    fn peek(&self, index: usize) -> Option<EntityId> {
        self.objects.get(index).copied().flatten().filter(|id| self.left.contains_key(id))
    }

    /// Whether the file's object `index` became a map object the sim made nothing of: the fleet of
    /// a seat that got its race's start instead (Armada I).
    fn left_out(&self, index: usize) -> bool {
        self.map_object.get(index) == Some(&true) && self.objects[index].is_none()
    }

    /// Entities no object of the file took (`from_setup` made them from something the
    /// renderer does not draw as a ship).
    #[cfg(test)]
    fn rest(self) -> Vec<EntityId> {
        self.rest_where(|_| true)
    }

    /// As [`Placed::rest`], keeping only the entities `keep` says yes to, by owner; ascending.
    fn rest_where(self, keep: impl Fn(PlayerId) -> bool) -> Vec<EntityId> {
        self.left.into_iter().filter(|(_, owner)| keep(*owner)).map(|(id, _)| id).collect()
    }
}

/// The classes the sim gave the file's objects in place of the ones the map names, by the object's index in the
/// file: a mod's ship whose class goes with its owner (`Sim::owner_class`). The loader draws these.
fn owner_classes(sim: &Sim, map: &MapDef, content: &ContentDb, converted: &[Option<usize>]) -> HashMap<usize, String> {
    let view = sta_sim::WorldSource::view(sim);
    converted.iter().enumerate().filter_map(|(index, at)| {
        let at = (*at)?;
        let class = view.unit(sim.map_objects().get(at).copied().flatten()?)?.def;
        (content.key(&map.objects[at].odf) != Some(class)).then(|| content.name(class).map(|name| (index, name.to_owned())))?
    }).collect()
}

/// Both the map loader and the live editor size the procedural sphere
/// from the source model, never from its gameplay collision radius.
pub(crate) fn planet_radius(odf: &sta_odf::Odf, bounds: Option<([f32; 3], [f32; 3])>) -> f32 {
    let scale = odf.f32("ScaleSOD").filter(|s| *s > 0.0).unwrap_or(1.0);
    bounds.map(|(lo, hi)| (Vec3::from(hi) - Vec3::from(lo)).max_element() * 0.5)
        .unwrap_or(PLANET_FALLBACK_RADIUS) * scale
}


/// A planet's `overlaySod` model on its body: under the body, so it is shown, hidden and removed with it.
fn spawn_planet_overlay(ctx: &mut SpawnCtx, model: &Model, path: String, body: Entity, odf: &sta_odf::Odf) {
    let pivot = ctx.commands.spawn((crate::render::fog_objects::DimWithPlanet, Transform::IDENTITY, Visibility::default(), ChildOf(body))).id();
    model_scene::spawn_overlay(ctx, model, path, body, pivot, odf);
}

fn linked_planet_pick_radius(def: &sta_content::UnitDef, displayed_radius: f32) -> Option<f32> {
    matches!(def.planet_role, Some(sta_content::PlanetRole::Producer))
        .then_some(displayed_radius.max(5.0))
}


pub(crate) fn match_map_path(vfs: &sta_vfs::Vfs, name: &str) -> String {
    let bzn = format!("bzn/{name}.bzn");
    if vfs.resolve(&bzn).is_some() { bzn } else { format!("bzn/{name}.sol") }
}

fn read_match_map(
    vfs: &sta_vfs::Vfs, name: &str, path: &str, index: &OdfIndex, content: &ContentDb, authoring: bool,
) -> Result<(sta_bzn::Map, Option<Vec<u8>>), String> {
    if !authoring && content.profile() == sta_content::Profile::Sta2Classic
        && let Some(seed) = crate::game::random_map::seed(name)
    {
        return Ok((crate::game::random_map::generate(vfs, index, content, seed)?, None));
    }
    let bytes = crate::editor::read_map(vfs, path)?;
    let map = sta_bzn::parse(&bytes).map_err(|error| error.to_string())?;
    Ok((map, Some(bytes)))
}

/// What the sim is made from: the BZN converted to a `MapDef` (CON-07), a `GameSetup`
/// over it and the mount's content, and the sim from that (`Sim::from_setup`).
pub(crate) struct SimSide {
    pub(crate) setup: GameSetup,
    pub(crate) sim: Sim,
    /// Conversion and spawn warnings together.
    pub(crate) warnings: Vec<sta_content::Warning>,
    /// A skirmish's computer players, for the link to think after each tick.
    pub(crate) controllers: Vec<Box<dyn sta_sim::setup::Controller>>,
    /// A skirmish's local race, or why the skirmish could not be set up.
    pub(crate) skirmish: Option<Result<crate::game::Seats, String>>,
    /// A campaign mission's script and race, or why its script could not load (INT-M6).
    pub(crate) mission: Option<Result<MissionSide, String>>,
    /// The map object each object of the file became ([`Placed`]).
    pub(crate) placed: Vec<Option<usize>>,
}

/// What a campaign mission adds to the sim: its script and the seat's race.
pub(crate) struct MissionSide {
    pub(crate) handle: crate::game::mission_host::MissionHandle,
    pub(crate) local: Option<crate::shared::local_player::LocalRace>,
}

/// Parsed layout and authoritative match state, prepared without touching render ECS or the GPU.
pub(crate) struct PreparedMatch {
    pub(crate) map: sta_bzn::Map,
    pub(crate) bytes: Option<Vec<u8>>,
    side: SimSide,
}

pub(crate) fn prepare_match(
    vfs: &sta_vfs::Vfs, name: &str, path: &str, cached: &SimContent, selected: &ActiveMatch,
    mission: Option<&crate::game::mission_host::MissionLaunch>,
) -> Result<PreparedMatch, String> {
    let (map, bytes) = read_match_map(vfs, name, path, &cached.index, &cached.db, false)?;
    let tree = if mission.is_some() { MatchTree::Map(&map.tech_tree_file) } else { MatchTree::TechLevel(selected.setup.options.tech_level) };
    let content = with_match_tech_tree(cached.db.clone(), vfs, &cached.index, tree, name);
    let side = if let Some(launch) = mission {
        build_mission_sim(&map, name, &content, &cached.index, vfs, &cached.races, launch)
    } else {
        instant_action_side(&map, name, content, &cached.index, vfs, &cached.races, selected)
    };
    Ok(PreparedMatch { map, bytes, side })
}

/// Which tech tree a game plays with. Armada I and the Armada II family load the tree of the
/// tech level for every game but a campaign mission, in place of the tree the map names (read
/// from the executables, static; `sta_content::tech_level`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MatchTree<'a> {
    /// A campaign mission, or a map opened without a match (viewer, editor, bench scene): the
    /// tree the map names (`techTreeFilename`).
    Map(&'a str),
    /// An instant-action or network game: the tree of its tech level.
    TechLevel(u32),
}

/// The content with the tech tree `tree` gives the game on `map`: the mount's default tree when
/// that is the one already in use or cannot be loaded (logged).
pub(crate) fn with_match_tech_tree(content: Arc<ContentDb>, vfs: &sta_vfs::Vfs, index: &OdfIndex, tree: MatchTree<'_>, map: &str) -> Arc<ContentDb> {
    let (file, (swapped, warnings)) = match tree {
        MatchTree::Map(file) => (file.to_owned(), content.with_map_tech_tree(vfs, file)),
        MatchTree::TechLevel(level) => {
            let file = sta_content::tech_level::tree_file(vfs, index, content.profile(), level);
            let swapped = content.with_map_tech_tree(vfs, &file);
            (file, swapped)
        }
    };
    for w in &warnings {
        warn!("map {map}: tech tree {}: {}", w.file, w.message);
    }
    match swapped {
        Some(db) => {
            info!("map {map}: tech tree {file}");
            Arc::new(db)
        }
        None => content,
    }
}

/// The sim of a campaign mission (INT-M6): the campaign's seats over the converted map, the
/// mission's script attached as the link's controller.
pub(crate) fn build_mission_sim(
    map: &sta_bzn::Map,
    name: &str,
    content: &Arc<ContentDb>,
    index: &OdfIndex,
    vfs: &sta_vfs::Vfs,
    races: &sta_content::Races,
    launch: &crate::game::mission_host::MissionLaunch,
) -> SimSide {
    let converted = MapDef::convert_bzn_named_in(map, name, content, vfs, index);
    let setup = launch.setup(converted.map, content.clone());
    let (sim, spawn_warnings) = Sim::from_setup_with_warnings(&setup);
    let mission = launch.attach(&setup, &sim).map(|handle| MissionSide { local: launch.local_race(&setup, races), handle });
    let controllers = mission.as_ref().map(|m| vec![m.handle.controller()]).unwrap_or_default();
    let warnings = converted.warnings.into_iter().chain(spawn_warnings).collect();
    SimSide { warnings, setup, sim, controllers, skirmish: None, mission: Some(mission), placed: converted.placed }
}

/// The sim of a map: the map view's (`skirmish: None`: one idle seat per owner or
/// start, nobody starts with anything) or a skirmish's (two seats, each with its
/// race's starting forces, the opponent under the AI or idle).
pub(crate) fn build_sim(
    map: &sta_bzn::Map,
    name: &str,
    content: &Arc<ContentDb>,
    index: &OdfIndex,
    vfs: &sta_vfs::Vfs,
    seat: Option<u8>,
    skirmish: Option<(&crate::game::SkirmishCfg, &sta_content::Races)>,
) -> SimSide {
    let converted = MapDef::convert_bzn_named_in(map, name, content, vfs, index);
    let map_def = converted.map;
    let mut plan = None;
    let players = match skirmish {
        Some((cfg, races)) => match crate::game::seats(&map_def, cfg, races, content) {
            Ok(s) => {
                let players = s.players.clone();
                plan = Some(Ok(s));
                players
            }
            Err(e) => {
                plan = Some(Err(e));
                seats(&map_def, seat, &map.race)
            }
        },
        None => seats(&map_def, seat, &map.race),
    };
    let setup = GameSetup { seed: 1, players, map: Arc::new(map_def), content: content.clone(), options: GameOptions::default() };
    let (sim, spawn_warnings, controllers) = match (&plan, skirmish) {
        (Some(Ok(_)), Some((_, races))) => crate::game::start(&setup, races),
        _ => {
            let (sim, w) = Sim::from_setup_with_warnings(&setup);
            (sim, w, Vec::new())
        }
    };
    for w in converted.warnings.iter().chain(&spawn_warnings).take(20) {
        debug!("{}: {}", w.file, w.message);
    }
    let warnings = converted.warnings.into_iter().chain(spawn_warnings).collect();
    SimSide { warnings, setup, sim, controllers, skirmish: plan, mission: None, placed: converted.placed }
}

fn instant_action_side(
    map: &sta_bzn::Map, name: &str, content: Arc<ContentDb>, index: &OdfIndex, vfs: &sta_vfs::Vfs,
    races: &sta_content::Races, active: &ActiveMatch,
) -> SimSide {
    let converted = MapDef::convert_bzn_named_in(map, name, &content, vfs, index);
    let mut side = build_instant_action(converted.map, content, races, active);
    side.placed = converted.placed;
    side.warnings.extend(converted.warnings);
    side
}

/// The setup screen already resolved every participant, team and option.
fn build_instant_action(map: MapDef, content: Arc<ContentDb>, races: &sta_content::Races, selected: &ActiveMatch) -> SimSide {
    let setup = GameSetup { map: Arc::new(map), content, ..selected.setup.clone() };
    let (sim, warnings, controllers) = crate::game::start(&setup, races);
    for warning in warnings.iter().take(20) {
        debug!("{}: {}", warning.file, warning.message);
    }
    let race = selected.local.and_then(|id| setup.players.iter().find(|p| p.id == id)).map_or("observer", |p| p.race.as_str());
    let skirmish = Some(Ok(crate::game::Seats {
        players: setup.players.clone(),
        local: crate::game::local_race(races, race),
        summary: format!("instant action: {} map seats, {}", setup.players.len(), selected.local.map_or_else(|| "observing".into(), |id| format!("playing seat {}", id.0))),
    }));
    SimSide { setup, sim, warnings, controllers, skirmish, mission: None, placed: Vec::new() }
}

/// The sim of a windowed `--scene` match (docs/TESTBENCH.md "Scenes"): one idle seat per
/// `Team=` the scene's `[Object.*]` name (no sim-made starting forces, like a mission's
/// own map, not a skirmish's), the lowest team human, then the scene's objects and
/// `Attack=` orders placed on top (`Bench::from_sim`, the headless bench's own scene
/// builder, so the two agree digest for digest; no AI controller, the scene's orders are
/// the only ones queued). `map` is the map view's own BZN conversion (`MapObjects=`
/// already applied by the caller), not a second one.
fn build_scene_sim(map: MapDef, content: Arc<ContentDb>, races: &sta_content::Races, launch: &crate::game::scene_launch::SceneLaunch) -> Result<SimSide, String> {
    let teams = launch.teams();
    let local_team = *teams.first().ok_or("the scene has no [Object.*] with a Team > 0 to play")?;
    let race_of = |team: u8| -> String {
        launch
            .scene
            .objects
            .iter()
            .filter(|o| o.team as u8 == team)
            .find_map(|o| content.key(&o.odf).and_then(|k| content.unit(k)).map(|def| def.race.clone()).filter(|r| !r.is_empty()))
            .unwrap_or_else(|| "federation".to_owned())
    };
    let players: Vec<PlayerSetup> = teams
        .iter()
        .map(|&t| PlayerSetup { id: PlayerId(t), team: TeamId(t), race: race_of(t), control: if t == local_team { Control::Human } else { Control::Idle } })
        .collect();
    let setup = GameSetup { seed: launch.scene.scene.seed.unwrap_or(1), map: Arc::new(map), content: content.clone(), players, options: GameOptions::default() };
    let (sim, warnings) = Sim::from_setup_with_warnings(&setup);
    let run_cfg = Arc::new(sta_bench::run::RunConfig { content: content.clone(), aliases: Default::default(), maps: Default::default(), scene_dir: Default::default(), scenario_dir: Default::default(), data_dir: Default::default(), content_warnings: Vec::new(), model_check: None });
    let mut bench = sta_bench::run::Bench::from_sim(run_cfg, &launch.scene, sim)?;
    // Flushes the immortal/engines/weapons edits and the `Attack=` orders the scene's
    // objects queued (tick 0 -> 1); the match then runs at the wall clock as usual.
    bench.advance();
    let race = setup.players.iter().find(|p| p.id == PlayerId(local_team)).map_or("federation", |p| p.race.as_str());
    let skirmish = Some(Ok(crate::game::Seats {
        players: setup.players.clone(),
        local: crate::game::local_race(races, race),
        summary: format!("scene: {} seats over {}, playing seat {local_team}", setup.players.len(), launch.map_name),
    }));
    Ok(SimSide { setup, sim: bench.sim, warnings, controllers: Vec::new(), skirmish, mission: None, placed: Vec::new() })
}

/// The seats of a map: every owner and start slot, and the one the client plays.
fn seats(map: &MapDef, me: Option<u8>, race: &str) -> Vec<PlayerSetup> {
    let n = map.objects.iter().filter_map(|o| o.owner).chain(map.starts.iter().map(|s| s.slot)).chain(me).max().map_or(1, |m| m as usize + 1);
    (0..n.min(250) as u8)
        .map(|i| PlayerSetup {
            id: PlayerId(i),
            team: TeamId(i),
            race: race.to_owned(),
            control: if me == Some(i) { Control::Human } else { Control::Idle },
        })
        .collect()
}

#[derive(Component)]
pub(crate) struct MapRoot;

/// Camera limits for the current map (Bevy space) and settings from RTS_CFG.h.
#[derive(Resource)]
pub struct CameraLimits {
    max_dist: f32,
    /// Pixels from the window edge that scroll the view (`SCROLL_BORDER_WIDTH`).
    border: f32,
    /// The eye's lowest and highest height over the map plane (`OVERVIEW_MIN_HEIGHT`,
    /// `OVERVIEW_MAX_HEIGHT`); `None` where the cfg has no such key.
    min_height: Option<f32>,
    max_height: Option<f32>,
    /// The mission start camera (UI-36): `OVERVIEW_INIT_HEIGHT`, `OVERVIEW_PARABOLA_FOCUS`,
    /// `OVERVIEW_INIT_ROTATION` and the look point's height, the middle of
    /// `SHIP_COMBAT_FLOOR` / `SHIP_COMBAT_CEILING`.
    pub start: StartCamera,
}

/// The original's strategy camera at a mission's start (A1 `Armada.exe` and A2 `Armada2.exe`,
/// static; values read from `RTS_CFG.h`): it looks at point 0 of the map path
/// `Camera_<team>`, the eye at height `init_height` (absolute), `sqrt(height * focus)` back
/// along the rotation (rotation 0 looks toward +z). A1: 450 / 200 -> 509 units away, 53.9 deg
/// down; A2 stock 1000 / 200; Roots 2000 / 200. The original then applies the height the
/// player's profile saved (not read: a new profile's start is used).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StartCamera {
    pub height: f32,
    pub focus: f32,
    pub rotation: f32,
    pub look_y: f32,
}

impl Default for StartCamera {
    fn default() -> Self {
        // The executables' compiled defaults (A2, static) and a floor at 0.
        StartCamera { height: 150.0, focus: 100.0, rotation: 0.0, look_y: 0.0 }
    }
}

impl StartCamera {
    pub fn from_cfg(cfg: Option<&sta_assets::cfg_h::CfgH>) -> StartCamera {
        let d = StartCamera::default();
        let get = |k: &str| cfg.and_then(|c| c.f32(k)).filter(|v| v.is_finite());
        let look_y = match (get("SHIP_COMBAT_FLOOR"), get("SHIP_COMBAT_CEILING")) {
            (Some(a), Some(b)) => (a + b) * 0.5,
            _ => d.look_y,
        };
        StartCamera {
            height: get("OVERVIEW_INIT_HEIGHT").filter(|h| *h > 0.0).unwrap_or(d.height),
            focus: get("OVERVIEW_PARABOLA_FOCUS").filter(|f| *f > 0.0).unwrap_or(d.focus),
            rotation: get("OVERVIEW_INIT_ROTATION").unwrap_or(d.rotation),
            look_y,
        }
    }

    /// The orbit pose over `look` (game space x, z): focus, yaw, pitch and distance in Bevy space.
    pub fn pose(&self, look_x: f32, look_z: f32) -> crate::shared::camera::Pose {
        let back = (self.height * self.focus).sqrt();
        let look = [look_x, self.look_y, look_z];
        // The eye is above the look point even where the height is under the combat plane.
        let eye = [look_x - self.rotation.sin() * back, self.height.max(self.look_y + 1.0), look_z - self.rotation.cos() * back];
        crate::shared::camera::pose_looking(crate::render::units::to_bevy(eye), crate::render::units::to_bevy(look))
    }
}

impl CameraLimits {
    pub fn from_cfg(cfg: Option<&sta_assets::cfg_h::CfgH>) -> CameraLimits {
        CameraLimits {
            max_dist: 1e9,
            border: cfg.and_then(|c| c.f32("SCROLL_BORDER_WIDTH")).unwrap_or(8.0),
            min_height: cfg.and_then(|c| c.f32("OVERVIEW_MIN_HEIGHT")).filter(|v| v.is_finite()),
            max_height: cfg.and_then(|c| c.f32("OVERVIEW_MAX_HEIGHT")).filter(|v| v.is_finite() && *v > 0.0),
            start: StartCamera::from_cfg(cfg),
        }
    }
}

#[derive(Component)]
#[require(Propagate<RenderLayers> = Propagate(RenderLayers::layer(BACKGROUND_LAYER)))]
pub(crate) struct Sky;

#[derive(Component)]
pub(crate) struct BackgroundCube(pub(crate) String);


// The legacy engines choose procedural objects by class. Only Native
// exposes a separate switch to omit the ordinary model.
pub(crate) fn suppress_model(profile: sta_content::Profile, odf: &sta_odf::Odf) -> bool {
    profile == sta_content::Profile::Native && odf.i64("dont_load_SOD").unwrap_or(0) != 0
}


#[derive(Component)]
pub(crate) struct MapHud;

/// Frames per second, top right.
#[derive(Component)]
struct FpsText;

/// The map's lights in file order. The first two double as the viewer's defaults.
#[derive(Component)]
struct MapLight(usize);

struct AuthoredLight {
    label: String,
    direction: Vec3,
    colour: Color,
}

#[derive(Resource)]
struct ArmadaOneLights(Vec<AuthoredLight>);

impl ArmadaOneLights {
    fn enabled_at(&self, slot: usize, disabled: &[String]) -> Option<&AuthoredLight> {
        self.0.get(slot).filter(|light| disabled.binary_search(&light.label).is_err())
    }

    fn spawn_extra(&self, commands: &mut Commands, root: Entity) {
        // Armada I creates a separate directional light for each authored scene light (static).
        for (slot, authored) in self.0.iter().enumerate().skip(2) {
            let mut source = MapLightSource(true);
            let mut transform = Transform::IDENTITY;
            let mut light = DirectionalLight::default();
            aim_map_light(slot, true, Some(authored), &mut source, &mut transform, &mut light);
            commands.spawn((MapLight(slot), source, light, transform, ChildOf(root),
                RenderLayers::from_layers(&[0, BACKGROUND_LAYER, BACKDROP_LAYER])));
        }
    }
}

type MapLightQuery<'w, 's> = Query<'w, 's, (&'static MapLight, &'static mut MapLightSource, &'static mut Transform, &'static mut DirectionalLight), Without<Orbit>>;

fn aim_map_light(
    slot: usize,
    map_has_lights: bool,
    authored: Option<&AuthoredLight>,
    source: &mut MapLightSource,
    transform: &mut Transform,
    light: &mut DirectionalLight,
) {
    let dark = map_has_lights && authored.is_none();
    source.0 = map_has_lights;
    light.illuminance = if dark { 0.0 } else if slot == 0 { 6000.0 } else { 1500.0 };
    if let Some(authored) = authored {
        let direction = authored.direction;
        let up = if direction.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
        *transform = Transform::IDENTITY.looking_to(direction, up);
        light.color = authored.colour;
    } else {
        let from = if slot == 0 { Vec3::new(3.0, 5.0, 4.0) } else { Vec3::new(-4.0, -2.0, -3.0) };
        *transform = Transform::from_translation(from).looking_at(Vec3::ZERO, Vec3::Y);
        light.color = if dark { Color::BLACK } else { Color::WHITE };
    }
}

fn follow_map_lights(
    authored: Option<Res<ArmadaOneLights>>,
    sim: Option<Res<crate::sim_link::SimLink>>,
    mut lights: MapLightQuery,
    mut last: Local<Vec<String>>,
) {
    let Some(authored) = authored else { last.clear(); return; };
    let disabled = sim.as_ref().map_or(&[][..], |link| link.curr().disabled_map_lights.as_slice());
    if !authored.is_changed() && disabled == last.as_slice() {
        return;
    }
    last.clear();
    last.extend_from_slice(disabled);
    for (slot, mut source, mut transform, mut light) in &mut lights {
        aim_map_light(slot.0, !authored.0.is_empty(), authored.enabled_at(slot.0, disabled), &mut source, &mut transform, &mut light);
    }
}

/// An asteroid field's root (its rocks are its descendants); the performance run hides it.
#[derive(Component)]
pub(crate) struct AsteroidField;

/// An asteroid field's rocks and the entities that draw them (`render::asteroid_field`).
#[derive(Component)]
pub(crate) struct RockMotion {
    layout: crate::render::asteroid_field::RockField,
    rocks: Vec<Entity>,
    /// The sim tick the rocks were last stepped to.
    tick: Option<sta_sim::Tick>,
}

/// At most this many ticks of rock motion are caught up in one frame; a field that was out of
/// sight or behind a load resumes from where it stood (the engine moves rocks only on screen).
const ROCK_CATCH_UP: u64 = 4;

/// A rock's place in its field, from the engine's axes into the world's (mirrored in Z).
fn rock_transform(rock: &crate::render::asteroid_field::Rock) -> Transform {
    let q = rock.rot;
    Transform::from_xyz(rock.pos.x, rock.pos.y, -rock.pos.z).with_rotation(Quat::from_xyzw(-q.x, -q.y, q.z, q.w))
}

/// Steps each asteroid field in sight one sim tick at a time and places its rocks.
fn move_rocks(clock: Res<AnimClock>, mut fields: Query<(&mut RockMotion, &InheritedVisibility), Without<crate::render::spin::SpinPaused>>, mut rocks: Query<&mut Transform>) {
    let now = clock.tick();
    for (mut motion, visible) in &mut fields {
        let last = *motion.tick.get_or_insert(now);
        motion.tick = Some(now);
        if !visible.get() || now <= last {
            continue;
        }
        for _ in 0..(now - last).min(ROCK_CATCH_UP) {
            motion.layout.step(1.0 / sta_sim::TICK_HZ as f32);
        }
        let motion = &*motion;
        for (entity, rock) in motion.rocks.iter().zip(&motion.layout.rocks) {
            if let Ok(mut t) = rocks.get_mut(*entity) {
                *t = rock_transform(rock);
            }
        }
    }
}



/// The rock models an asteroid field draws from (the engine's fixed table).
const ROCKS: [&str; 8] = ["master", "master1", "master2", "master3", "master4", "master5", "master4", "master7"];

/// Small deterministic generator, seeded per field.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

pub(crate) type MapEntities = Or<(With<MapRoot>, With<Sky>)>;

/// The rest of the map's state, as one system parameter.
type MapState<'w> = (
    ResMut<'w, crate::render::particles::Particles>,
    ResMut<'w, Selection>,
    ResMut<'w, CommandQueue>,
    ResMut<'w, AnimClock>,
    (ResMut<'w, CameraLimits>, ResMut<'w, FocusBounds>),
    ResMut<'w, Assets<crate::render::planet::PlanetMaterial>>,
    Res<'w, MapSeat>,
    Option<Res<'w, crate::game::SkirmishCfg>>,
    Option<Res<'w, ActiveMatch>>,
    Option<Res<'w, crate::game::mission_host::MissionLaunch>>,
    Option<Res<'w, crate::render::profile::RenderProfile>>,
    Option<Res<'w, crate::render::profile::ProfileEffects>>,
    crate::game::net_match::NetBuild<'w>,
    Option<Res<'w, crate::mcp::AuthorizedSeat>>,
    Option<Res<'w, crate::game::scene_launch::SceneLaunch>>,
    Option<Res<'w, crate::shared::settings::Settings>>,
);

/// The ambient light and the two map lights, as one system parameter.
type Lighting<'w, 's> = (
    ResMut<'w, crate::render::strategic::Silhouettes>,
    ResMut<'w, GlobalAmbientLight>,
    MapLightQuery<'w, 's>,
);

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MapRebuild;

pub struct MapPlugin;

impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TextureCache>()
            .init_resource::<PartCache>()
            .init_resource::<Catalogue>()
            .init_resource::<MapSeat>()
            .add_message::<crate::ui::radar::RadarClick>()
            .init_resource::<crate::render::particles::Particles>()
            .insert_resource(ClearColor(Color::BLACK))
            .insert_resource(GlobalAmbientLight {
                color: Color::WHITE,
                brightness: 60.0,
                ..default()
            })
            .insert_resource(crate::shared::camera::OrbitButtons {
                rotate: MouseButton::Middle,
                pan: None,
            })
            .add_plugins(crate::render::planet::PlanetPlugin)
            .add_plugins(crate::render::quality::QualityPlugin)
            .add_plugins(crate::render::render_scale::RenderScalePlugin)
            .add_plugins(crate::render::rock::RockPlugin)
            .add_plugins(crate::render::nebula::NebulaPlugin)
            // ADR 0009: the sprite nodes' shared look materials and colour slots; adopts every sprite node.
            .add_plugins(crate::render::sprites::material::SpriteMaterialPlugin)
            .add_plugins(crate::render::stock::StockBackgroundsPlugin)
            .add_plugins(crate::render::strategic::StrategicPlugin)
            .init_resource::<crate::render::strategic::Silhouettes>()
            .init_resource::<DebugOverlay>()
            .init_resource::<FocusBounds>()
            .init_resource::<crate::shared::camera::TacticalView>()
            .add_message::<crate::input::select::CameraFocus>()
            .add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default())
            .add_plugins(HierarchyPropagatePlugin::<RenderLayers>::new(PostUpdate))
            .add_systems(OnEnter(crate::app::AppState::FrontEnd), clear_match);
        // Behind the front end the match's cameras, lights and texts exist only from the
        // loading screen to the front end's return (INT-M4); otherwise from the start.
        if app.world().contains_resource::<crate::shared::run::Flow>() {
            app.add_systems(OnEnter(crate::app::AppState::Loading), setup);
        } else {
            app.add_systems(Startup, setup);
        }
        app.init_resource::<crate::input::camera_tactical::TacticalConfig>();
        crate::platform::keep_surfaces(app);
        app.add_systems(Update, crate::render::belts::follow_belts.in_set(crate::app::GameSet::Interpolate));
        app.add_systems(Update, follow_map_lights.after(MapRebuild).after(crate::app::GameSet::SimLink).before(crate::app::GameSet::Render));
        app.add_systems(
                Update,
                (
                    crate::clock::advance_idle_clock.run_if(
                        not(resource_exists::<crate::sim_link::SimLink>)
                            .or_else(resource_exists::<crate::sim_link::SimHeld>)
                            .or_else(not(crate::shared::run::play_mode)),
                    ),
                    // The camera's Home key and a new map's own view win over a script's shot of the same frame.
                    input.after_weak(crate::input::camera_cinematic::consume).run_if(crate::shared::run::menu_closed)
                        .run_if(crate::shared::text_entry::game_input_free)
                        .run_if(not(crate::shared::run::cutscene_running)),
                    (rebuild.in_set(MapRebuild).after_weak(crate::input::camera_cinematic::consume), stars::follow_detail, stars::apply_script_stars).chain(),
                    (crate::render::stock::nebula::follow_regions, crate::render::stock::nebula::switch).chain(),
                    radar_click.run_if(crate::shared::run::menu_closed).run_if(crate::shared::text_entry::game_input_free),
                    // Under the in-game menu (UI-34) the camera stands still.
                    crate::input::camera_tactical::update
                        .after(crate::input::camera_cinematic::consume)
                        .before(crate::app::GameSet::Render)
                        .run_if(crate::shared::run::menu_closed)
                        .run_if(crate::shared::text_entry::game_input_free),
                    (
                        pan_keys.after(crate::app::GameSet::Input),
                        crate::viewer::orbit_camera.in_set(crate::shared::camera::OrbitCamera),
                    ).chain()
                        .run_if(crate::shared::run::menu_closed)
                        .run_if(crate::shared::text_entry::game_input_free)
                        .run_if(crate::editor::canvas_input_free)
                        .run_if(crate::shared::camera::overview_active),
                    radar_camera,
                    pause_spin,
                    move_rocks.after(pause_spin),
                    crate::render::spin::turn_systems(),
                    (sky::apply_script_background, sky_follows_camera
                        // The sky is centred on where a scripted shot puts the camera in this frame.
                        .after_weak(crate::input::camera_cinematic::hold)).chain(),
                    hud,
                    hud_toggle.before_weak(crate::app::GameSet::Render),
                    fps,
                    model_scene::animate,
                    // Before the systems that hand nodes material copies (the cloak and build fade, the
                    // placement ghost), so the copy is taken from this frame's values.
                    crate::render::sprites::animate.before(crate::render::fx::specials::apply_fade).before(crate::render::ghost::tint_ghost),
                    crate::render::sprites::face_camera,
                    crate::render::particles::simulate,
                    crate::render::particles::draw,
                )
                    .chain()
                    .after(crate::app::GameSet::SimLink)
                    .run_if(crate::shared::run::match_running)
                    .run_if(crate::shared::run::foreground),
            );
    }
}

/// Back at the front end: the map, its sky, the match's cameras and the match's unit and effect
/// entities go, with what maps them (UI-34: nothing of the match may outlive it).
#[allow(clippy::type_complexity)]
pub(crate) fn clear_match(
    mut commands: Commands,
    q: Query<Entity, Or<(MapEntities, With<MatchEntity>, With<crate::render::units::FromView>)>>,
    mut particles: ResMut<crate::render::particles::Particles>,
    mut entities: ResMut<crate::sim_link::SimEntities>,
    copies: Option<ResMut<crate::render::station_copies::StationCopies>>,
) {
    particles.clear();
    // The station copies are match entities (despawned below); their memory goes with the match (#2244).
    if let Some(mut copies) = copies {
        *copies = crate::render::station_copies::StationCopies::default();
    }
    // The sim ids the match's entities answered to; the menu scene's units are made again from its view.
    entities.0.clear();
    commands.remove_resource::<crate::render::fog::FogState>();
    commands.remove_resource::<crate::render::fog_objects::FogRegions>();
    commands.remove_resource::<ArmadaOneLights>();
    commands.insert_resource(crate::shared::camera::TacticalView::default());
    commands.remove_resource::<crate::shared::instance_names::InstanceNames>();
    // The playtest capture's record of how the match began (a networked match does not write one).
    commands.remove_resource::<crate::capture::MatchMeta>();
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// What a map object's model needs besides its place, whoever draws it later: the class rule for its repeating tracks
/// where the model's root (`under`) is no unit of the sim, and for a unit whether its race asked for the assimilated look
/// (`units::sync_units` draws it anew once that changes). Returns whether to build it with that look: by its class's
/// race, which a unit has at the start. A planet never has the look, whoever holds it (read from the executables,
/// static), so it keeps the drawing the map made.
fn dress_object(commands: &mut Commands, entity: Entity, under: Entity, is_unit: bool, def: &sta_content::UnitDef) -> bool {
    use crate::render::units::assimilated::{Assimilated, race_is_assimilated};
    let craft = !crate::render::units::is_scenery_class(&def.class.0);
    let assimilated = craft && race_is_assimilated(&def.race);
    if is_unit && craft {
        commands.entity(entity).insert(Assimilated(assimilated));
    }
    if under != entity || !is_unit {
        commands.entity(under).insert(crate::render::anim::SceneryTracks::of(def));
    }
    assimilated
}

/// The gate under `root` that hides a nebula, asteroid field or planet while the local player's side
/// has never had it in sight (#1146): `o` is the map's object, `radius` its footprint. A nebula or field
/// (`kind` given) has the region of the map at its place, or one made for it (decided by its own footprint, like a
/// planet; interim: the research does not say how an object with no region is decided). `hidden`: the gate starts
/// hidden (a fog grid is on its way), so a never-seen object is not drawn for the frames before the first grid.
fn sight_gate(
    commands: &mut Commands,
    root: Entity,
    regions: &mut crate::render::fog_objects::FogRegions,
    kind: Option<sta_content::RegionKind>,
    o: &sta_bzn::MapObject,
    radius: f32,
    hidden: bool,
) -> Entity {
    let (x, z) = (o.transform[9], o.transform[11]);
    let region = kind.map(|k| regions.region_or_add(k, x, z, radius));
    // The light of the hull and rock models under the gate out of sight: a planet's measured fraction, a field's rocks
    // the interim one, a nebula has none (its puffs and gas are dimmed by their own paths).
    let ghost = match kind {
        None => crate::render::fog_objects::ghost::planet_linear(),
        Some(sta_content::RegionKind::AsteroidField) => crate::render::fog_objects::ghost::INTERIM_LINEAR,
        Some(_) => 1.0,
    };
    commands
        .spawn((
            crate::render::fog_objects::SightGate { pos: Vec2::new(x, z), radius, region, ghost },
            Transform::IDENTITY,
            if hidden { Visibility::Hidden } else { Visibility::Inherited },
            ChildOf(root),
        ))
        .id()
}

fn setup(mut commands: Commands) {
    let projection = Projection::Perspective(PerspectiveProjection {
        near: 1.0,
        far: SCENE_FAR,
        ..default()
    });
    // The scene, drawn over the background camera's picture with its own depth.
    commands
        .spawn((
            MatchEntity,
            Camera3d::default(),
            // The overlay layer (rings, bars, grid) is drawn by this camera only.
            RenderLayers::from_layers(&[0, crate::render::action_camera::OVERLAY_LAYER]),
            Camera {
                order: 1,
                clear_color: ClearColorConfig::None,
                ..default()
            },
            // The nebulae's march stops at the scene's depth: a depth prepass while gas is drawn.
            crate::render::quality::GasDepthPrepass,
            // Drawn at the render scale (#1141): both cameras into one picture when it is below 1.
            crate::render::render_scale::SceneScaled::default(),
            projection.clone(),
            Transform::from_xyz(0.0, 3000.0, 6000.0).looking_at(Vec3::ZERO, Vec3::Y),
            Orbit {
                focus: Vec3::ZERO,
                yaw: 0.0,
                pitch: 0.9,
                dist: 8000.0,
                home: (Vec3::ZERO, 8000.0),
            },
        ))
        // The background camera also draws the map grid, the fog and the shroud (under the scene, #1145).
        .with_child((
            BackgroundCamera,
            Camera3d::default(),
            Camera { order: 0, ..default() },
            crate::render::render_scale::SceneScaled::default(),
            projection,
            RenderLayers::from_layers(&[BACKGROUND_LAYER, BACKDROP_LAYER, crate::render::action_camera::GROUND_LAYER, crate::render::action_camera::GRID_LAYER]),
        ));
    commands.spawn((
        MatchEntity,
        MapLight(0),
        MapLightSource(false),
        RenderLayers::from_layers(&[0, BACKGROUND_LAYER, BACKDROP_LAYER]),
        DirectionalLight {
            illuminance: 6000.0,
            ..default()
        },
        Transform::from_xyz(3.0, 5.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        MatchEntity,
        MapLight(1),
        MapLightSource(false),
        RenderLayers::from_layers(&[0, BACKGROUND_LAYER, BACKDROP_LAYER]),
        DirectionalLight {
            illuminance: 1500.0,
            ..default()
        },
        Transform::from_xyz(-4.0, -2.0, -3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        MatchEntity,
        FpsText,
        Text::new(""),
        Visibility::Hidden,
        TextFont {
            font_size: bevy::text::FontSize::Px(15.0),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(12.0),
            right: Val::Px(12.0),
            ..default()
        },
        // Over the pages that cover the match (the menu, the save and load screens, the log), under notices: the
        // counter is the player's own setting and stays readable on their black.
        GlobalZIndex(990),
        bevy::picking::Pickable::IGNORE,
    ));
    commands.spawn((
        MatchEntity,
        MapHud,
        Text::new(""),
        TextFont {
            font_size: bevy::text::FontSize::Px(15.0),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(12.0),
            left: Val::Px(12.0),
            max_width: Val::Percent(HUD_TEXT_WIDTH_PCT),
            ..default()
        },
    ));
}

/// Camera distance a skirmish opens at, over the player's start.
const START_DIST: f32 = 2500.0;

#[allow(clippy::too_many_arguments)]
pub(crate) fn input(keys: Res<ButtonInput<KeyCode>>, fixed: crate::shared::keys::FunctionKeys, mut browser: ResMut<MapBrowser>, mut orbit: Query<&mut Orbit>, skirmish: Option<Res<crate::game::SkirmishCfg>>, instant: Option<Res<ActiveMatch>>, editor_map: Option<Res<crate::shared::run::AuthoringRun>>, seat: Option<Res<MapSeat>>) {
    let n = browser.maps.len() as isize;
    if n == 0 {
        return;
    }
    // A match stays on its map: the browser's keys are the map viewer's.
    let browsing = skirmish.is_none() && instant.is_none() && editor_map.is_none() && seat.is_none_or(|seat| seat.0.is_none());
    let step = [
        (KeyCode::ArrowRight, 1),
        (KeyCode::ArrowLeft, -1),
        (KeyCode::PageDown, 10),
        (KeyCode::PageUp, -10),
    ]
    .iter()
    .find(|(k, _)| keys.just_pressed(*k))
    .map(|(_, s)| *s)
    .filter(|_| browsing);
    if let Some(s) = step {
        browser.index = (browser.index as isize + s).rem_euclid(n) as usize;
        browser.dirty = true;
    }
    let reset = if browsing { KeyCode::KeyR } else { KeyCode::Home };
    if crate::shared::keys::plain_modifiers(&keys) && fixed.just_pressed(reset) {
        for mut o in &mut orbit {
            (o.focus, o.dist) = o.home;
        }
    }
}

/// A click or drag on the radar puts the camera over that map point, when the point is inside
/// the map's rectangle (a strip beside a non-square map does nothing).
fn radar_click(
    mut clicks: MessageReader<crate::ui::radar::RadarClick>,
    bounds: Res<FocusBounds>,
    mut q: Query<&mut Orbit>,
    mode: Option<Res<crate::shared::camera::TacticalView>>,
) {
    let Some(at) = clicks.read().filter_map(crate::ui::radar::camera_point).last() else { return };
    if !crate::shared::camera::overview_active(mode) { return; }
    for mut o in &mut q {
        let at = Vec3::new(at.x, 0.0, -at.y);
        o.focus = bounds.clamp(at);
    }
}

/// The camera's view on the map plane for the radar: where its four screen corners
/// look at ground level (sim x, z). A corner above the horizon goes far along its ray. The tactical camera is told by
/// its point and its place instead.
fn radar_camera(
    camera: Query<(&Camera, &GlobalTransform), MainCamera>,
    limits: Res<CameraLimits>,
    tactical: Option<Res<crate::shared::camera::TacticalView>>,
    script: Option<Res<crate::shared::camera::CinematicCamera>>,
    feed: Option<ResMut<crate::ui::radar::RadarFeed>>,
) {
    let (Some(mut feed), Ok((cam, gt))) = (feed, camera.single()) else { return };
    let flat = |p: Vec3| Vec2::new(p.x, -p.z);
    let scripted = script.is_some_and(|c| c.locked);
    if let Some(shot) = tactical.as_ref().filter(|_| !scripted).and_then(|t| t.shot.as_ref()) {
        feed.camera = Some(crate::ui::radar::CameraOutline::Tactical { pivot: flat(shot.focus), eye: flat(gt.translation()) });
        return;
    }
    let Some(size) = cam.logical_viewport_size() else { return };
    let far = limits.max_dist.min(1e6) * 3.0;
    let corners = [Vec2::ZERO, Vec2::new(size.x, 0.0), size, Vec2::new(0.0, size.y)];
    let mut out = [Vec2::ZERO; 4];
    for (o, c) in out.iter_mut().zip(corners) {
        let Ok(ray) = cam.viewport_to_world(gt, c) else { return };
        let (p, d) = (ray.origin, *ray.direction);
        let t = if d.y < -1e-3 { (-p.y / d.y).min(far) } else { far };
        *o = flat(p + d * t);
    }
    feed.camera = Some(crate::ui::radar::CameraOutline::Footprint(out));
}

/// The window edges and camera keys move the focus over the map plane.
/// The browser uses WASD; a match or editor playtest uses the arrows.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn pan_keys(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    (limits, bounds): (Res<CameraLimits>, Res<FocusBounds>),
    (settings, bindings, speed): (Option<Res<crate::shared::settings::Settings>>, Option<Res<KeyBindings>>, Option<Res<crate::shared::camera_speed::CameraSpeed>>),
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    right_drag: Option<Res<crate::input::right_drag::OverviewDrag>>,
    (instant, editor, seat): (Option<Res<ActiveMatch>>, Option<Res<crate::shared::run::AuthoringRun>>, Option<Res<MapSeat>>),
    mut q: Query<(&mut Orbit, &Transform)>,
) {
    // A script's camera shot may sit outside the player's overview heights.
    let scripted = crate::shared::run::cutscene_running(cine);
    let edge = window.single().ok().and_then(|w| {
        let c = w.cursor_position()?;
        let (wd, ht, b) = (w.width(), w.height(), limits.border);
        Some(Vec2::new(
            if c.x <= b { -1.0 } else if c.x >= wd - b { 1.0 } else { 0.0 },
            if c.y <= b { 1.0 } else if c.y >= ht - b { -1.0 } else { 0.0 },
        ))
    });
    let [side, fore] = if instant.is_some() || editor.is_some() || seat.is_some_and(|seat| seat.0.is_some()) {
        let [side, fore, ..] = bindings.map_or_else(|| camera_moves(&KeyBindings::default(), &keys), |bindings| camera_moves(&bindings, &keys));
        [side, fore]
    } else if crate::shared::keys::plain_modifiers(&keys) {
        [(KeyCode::KeyD, KeyCode::KeyA), (KeyCode::KeyW, KeyCode::KeyS)].map(|(plus, minus)| f32::from(keys.pressed(plus)) - f32::from(keys.pressed(minus)))
    } else {
        [0.0; 2]
    };
    // Keep the existing camera rate at the default slider value of 50.
    let rate = |percent: f32| 0.4 + 0.008 * percent.clamp(0.0, 100.0);
    let speed = speed.map(|speed| *speed).unwrap_or_default();
    let mouse_rate = speed.edge * settings.as_ref().map_or(0.8, |s| rate(s.scroll_speed));
    let keyboard_rate = speed.keys * settings.as_ref().map_or(0.8, |s| rate(s.keyboard_scroll_speed.unwrap_or(s.scroll_speed)));
    for (mut o, tf) in &mut q {
        let fwd = Vec3::new(tf.forward().x, 0.0, tf.forward().z).normalize_or_zero();
        let right = Vec3::new(tf.right().x, 0.0, tf.right().z).normalize_or_zero();
        let mut d = (right * side + fwd * fore) * keyboard_rate;
        if let Some(e) = edge {
            d += (right * e.x + fwd * e.y) * mouse_rate;
        }
        let step = d * o.dist * time.delta_secs();
        o.focus += step;
        if let Some(drag) = &right_drag {
            let delta = drag.displacement(tf.translation.y, limits.start.height);
            o.focus += right * delta.x - fwd * delta.y;
        }
        o.focus = bounds.clamp(o.focus);
        o.dist = if scripted { o.dist.clamp(50.0, limits.max_dist) } else { limits.clamp_dist(o.dist, o.pitch, o.focus.y) };
    }
}

impl CameraLimits {
    /// The orbit distance kept within the map's size and, where the cfg sets them, within
    /// `OVERVIEW_MIN_HEIGHT` .. `OVERVIEW_MAX_HEIGHT` of eye height over the look point's plane
    /// (the original's overview camera, the keys read from data; the parabola it zooms along is
    /// not followed: the pitch stays the player's).
    pub fn clamp_dist(&self, dist: f32, pitch: f32, focus_y: f32) -> f32 {
        let (mut lo, mut hi) = (50.0f32, self.max_dist.max(50.0));
        let s = pitch.sin();
        if s > 0.05 {
            if let Some(max_h) = self.max_height {
                hi = hi.min(((max_h - focus_y) / s).max(lo));
            }
            if let Some(min_h) = self.min_height {
                lo = lo.max(((min_h - focus_y) / s).min(hi));
            }
        }
        dist.clamp(lo, hi)
    }
}

/// A planet or asteroid field the local player's side has seen before and does not have in sight stands still
/// (rule: read from the executable, static; #1146): everything under its gate that spins or turns gets
/// [`SpinPaused`](crate::render::spin::SpinPaused) while the gate carries [`OutOfSight`](crate::render::fog_objects::OutOfSight).
#[allow(clippy::type_complexity)]
fn pause_spin(
    mut commands: Commands,
    added: Query<Entity, Added<crate::render::fog_objects::OutOfSight>>,
    mut removed: RemovedComponents<crate::render::fog_objects::OutOfSight>,
    children: Query<&Children>,
    spinning: Query<(), Or<(With<crate::render::spin::Turn>, With<crate::render::spin::UpSpin>, With<crate::render::planet::CloudSpin>, With<crate::render::planet::CloudWobble>, With<RockMotion>)>>,
) {
    for gate in &added {
        for d in children.iter_descendants(gate) {
            if spinning.contains(d) {
                commands.entity(d).try_insert(crate::render::spin::SpinPaused);
            }
        }
    }
    for gate in removed.read() {
        for d in children.iter_descendants(gate) {
            if spinning.contains(d) {
                commands.entity(d).try_remove::<crate::render::spin::SpinPaused>();
            }
        }
    }
}

fn sky_follows_camera(camera: Query<&Transform, (MainCamera, Without<Sky>)>, mut sky: Query<&mut Transform, (With<Sky>, Without<crate::render::space::WorldFixed>)>) {
    let Ok(cam) = camera.single() else { return };
    for mut t in &mut sky {
        t.translation = cam.translation;
    }
}

/// Insert the map's own team colours as a resource when the map has them and no skirmish runs; remove
/// the old map's otherwise. Returns what was inserted.
fn set_map_team_colours(commands: &mut Commands, map: &sta_bzn::Map, skirmish: bool) -> Option<crate::shared::team_colours::MapTeamColours> {
    let colours = if skirmish { None } else { crate::shared::team_colours::MapTeamColours::from_map(map) };
    match &colours {
        Some(m) => commands.insert_resource(m.clone()),
        None => commands.remove_resource::<crate::shared::team_colours::MapTeamColours>(),
    }
    colours
}

#[allow(clippy::too_many_arguments)]
fn rebuild(
    mut commands: Commands,
    mut browser: ResMut<MapBrowser>,
    vfs: Res<Mounted>,
    roots: Query<Entity, MapEntities>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut cache: ResMut<TextureCache>,
    mut parts: ResMut<PartCache>,
    mut catalogue: ResMut<Catalogue>,
    device: Option<Res<RenderDevice>>,
    tables: Res<SpriteTables>,
    teams: Res<TeamColours>,
    mut orbit: Query<&mut Orbit>,
    (state, editing_map, mut deployment): (
        MapState, Option<Res<crate::editor::EditorLoad>>, Option<ResMut<crate::frontend::deployment::Deployment>>,
    ),
    lighting: Lighting,
) {
    let (mut silhouettes, mut ambient, mut lights) = lighting;
    let (mut particles, mut selection, mut queue, mut clock, (mut limits, mut focus_bounds), mut planet_materials, seat, skirmish_cfg, instant, mission_launch, profile, profile_effects, mut net, mcp_seat, scene_launch, settings) = state;
    let gas_volumes = crate::render::stock::nebula::volumetric(profile.as_deref(), profile_effects.as_deref());
    if !browser.dirty {
        return;
    }
    browser.dirty = false;
    particles.clear();
    // The old map's sim goes; the new one is linked once its ships are placed.
    commands.remove_resource::<SimLink>();
    commands.insert_resource(crate::shared::camera::TacticalView::default());
    selection.0.clear();
    queue.0.clear();
    *clock = AnimClock::new(clock.mode(), clock.seed());
    for e in &roots {
        commands.entity(e).despawn();
    }
    let editor_path = editing_map.as_ref().and_then(|request| request.requested().then(|| request.path.clone()));
    let Some(name) = editor_path.as_deref().and_then(crate::editor::map_stem).map(str::to_owned)
        .or_else(|| browser.maps.get(browser.index).cloned()) else {
        browser.info = "No maps under bzn/".into();
        return;
    };
    let mut prepared_side = None;
    let mut read_match_map = |vfs: &sta_vfs::Vfs, name: &str, path: &str, index: &OdfIndex, content: &ContentDb, authoring| {
        match deployment.as_mut().and_then(|d| d.take_map(path)) {
            Some(Ok(prepared)) => {
                prepared_side = Some(prepared.side);
                Ok((prepared.map, prepared.bytes))
            }
            Some(Err(error)) => Err(error),
            None => self::read_match_map(vfs, name, path, index, content, authoring),
        }
    };
    let header = format!("{name}  ({}/{})", browser.index + 1, browser.maps.len());
    let authoring = editor_path.is_some();
    let path = editor_path.unwrap_or_else(|| match_map_path(&vfs.0, &name));
    // The sim's side: the mount's content, the map converted to a `MapDef`, a
    // `GameSetup` and the sim from it.
    let (content, index, races) = match catalogue.content(&vfs.0) {
        Ok(c) => (c.db.clone(), c.index.clone(), c.races.clone()),
        Err(e) => {
            browser.info = format!("{header}\ncontent: {e}");
            return;
        }
    };
    let (mut map, source_bytes) = match read_match_map(&vfs.0, &name, &path, &index, &content, authoring) {
        Ok(loaded) => loaded,
        Err(error) => {
            catalogue.report("Cannot load map", &format!("{path}: {error}"));
            browser.info = format!("{header}\n{error}");
            return;
        }
    };
    // A match from the multiplayer lobby (INT-M5): the sim is the host's `Start` over this
    // machine's own copy of the map, refused unless it is the host's map.
    let mut net_match = net.take();
    let instant = instant.filter(|_| mission_launch.is_none() && net_match.is_none());
    // A new match starts at the session's default pace until its first step reads the setting.
    clock.set_game_speed(1.0);
    // A network or instant-action game (and a command-line skirmish) plays with the tree of its
    // tech level; a campaign mission and a map opened without a match with the tree the map
    // names (`techTreeFilename`). A tree the install lacks leaves the default one, with a log line.
    let content = if let Some(nm) = &net_match {
        // Use the exact database acknowledged at Ready, even if the mount changed.
        nm.setup.content.clone()
    } else if let Some(side) = &prepared_side {
        side.setup.content.clone()
    } else {
        let tree = match instant.as_deref() {
            Some(active) => MatchTree::TechLevel(active.setup.options.tech_level),
            None if mission_launch.is_none()
                && scene_launch.is_none()
                && skirmish_cfg.is_some() =>
            {
                MatchTree::TechLevel(sta_content::tech_level::DEFAULT_TECH_LEVEL)
            }
            None => MatchTree::Map(&map.tech_tree_file),
        };
        with_match_tech_tree(content, &vfs.0, &index, tree, &name)
    };
    // The map's own models are built by the game's mesh rules, as the units' are.
    parts.set_game(content.profile());
    let side = match net_match.take() {
        Some(nm) => {
            let converted = MapDef::convert_bzn_named_in(&map, &name, &content, &vfs.0, &index);
            match crate::game::net_match::build_side(&nm, converted.map, content.clone(), &races) {
                Ok(n) => {
                    net_match = Some(nm);
                    Some(SimSide { warnings: converted.warnings, setup: n.setup, sim: n.sim, controllers: n.controllers, skirmish: Some(Ok(n.seats)), mission: None, placed: converted.placed })
                }
                Err(why) => {
                    warn!("net match refused: {why}");
                    browser.info = format!("{header}\n{why}");
                    net.fail(nm, why);
                    return;
                }
            }
        }
        None => None,
    };
    let SimSide { setup, mut sim, warnings: sim_warnings, controllers, skirmish, mission, placed: converted } =
        match (side.or(prepared_side), mission_launch.as_deref(), instant.as_deref(), scene_launch.as_deref()) {
            (Some(side), _, _, _) => side,
            (None, Some(launch), _, _) => build_mission_sim(&map, &name, &content, &index, &vfs.0, &races, launch),
            (None, None, Some(active), _) => instant_action_side(&map, &name, content.clone(), &index, &vfs.0, &races, active),
            (None, None, None, Some(launch)) => {
                if launch.scene.map_objects() == sta_bench::parse::scene::MapObjects::Strip {
                    map.objects.clear();
                }
                let converted = MapDef::convert_bzn_named_in(&map, &name, &content, &vfs.0, &index);
                match build_scene_sim(converted.map, content.clone(), &races, launch) {
                    Ok(mut side) => {
                        side.placed = converted.placed;
                        side.warnings.extend(converted.warnings);
                        side
                    }
                    Err(e) => {
                        warn!("--scene: {e}");
                        browser.info = format!("{header}\n--scene: {e}");
                        return;
                    }
                }
            }
            (None, None, None, None) => build_sim(&map, &name, &content, &index, &vfs.0, seat.0, skirmish_cfg.as_deref().map(|c| (c, &*races))),
        };
    if let Some(report) = &catalogue.report {
        report.record_all(&format!("Map {name}"), sim_warnings.iter().map(ToString::to_string));
    }
    let mut skirmish_note = None;
    let mut played_race = None;
    let is_match = matches!(skirmish, Some(Ok(_)));
    // A campaign mission is played like a match (the camera opens over the seat's units, the units
    // view draws what the sim makes) but is built by `Sim::from_setup`, so a replay starts it plain.
    let is_mission = mission_launch.is_some();
    match mission {
        Some(Ok(m)) => {
            if let Some(local) = m.local {
                played_race = Some(local.name.clone());
                commands.insert_resource(local);
            }
            commands.insert_resource(m.handle);
        }
        Some(Err(e)) => {
            warn!("mission script: {e}");
            browser.info = format!("{header}\nmission script: {e}");
            return;
        }
        None => {}
    }
    match skirmish {
        Some(Ok(s)) => {
            info!("{}", s.summary);
            skirmish_note = Some(s.summary);
            played_race = Some(s.local.name.clone());
            commands.insert_resource(s.local);
        }
        Some(Err(e)) => {
            warn!("skirmish: {e}");
            skirmish_note = Some(format!("not a skirmish: {e}"));
        }
        None => {}
    }
    let map_def = setup.map.clone();
    // The names this map gives its objects other than craft and stations, joined to the sim's ids by label (host-only; the
    // HUD reads them). A map without names gives an empty table.
    let mut instance_names = crate::ui::hud::instance_names::names_of_map(&map, &sim);
    let mut placed = Placed::of(&sim, &converted);
    if let Some(bytes) = source_bytes
        && (authoring || (net_match.is_none() && (instant.is_some() || is_mission || is_match)))
    {
        let mut source_placements = Placed::of(&sim, &converted);
        let ids = map.objects.iter().enumerate().filter_map(|(index, _)| Some((source_placements.take(index)?, index))).collect();
        match crate::editor::Document::new(path, bytes, map.clone()) {
            Ok(document) => {
                if authoring && let Err(e) = document.restore_properties(&mut sim, &ids, &mut instance_names) {
                    browser.info = format!("{header}\n{e}");
                    return;
                }
                commands.insert_resource(document);
                commands.insert_resource(crate::editor::AuthoredIds(ids));
            }
            Err(e) if authoring => {
                browser.info = format!("{header}\n{e}");
                return;
            }
            Err(e) => warn!("map editor: {e}"),
        }
    }
    commands.insert_resource(instance_names);
    commands.insert_resource(ContentRes(content.clone()));
    // The races' city textures, for the colonies' lights (RND-12).
    commands.insert_resource(crate::render::planet::CityRaces::load(&vfs.0, &index, &races));
    let seat_player = seat.0.map(PlayerId);
    if authoring {
        let view = sta_sim::WorldSource::view(&sim);
        let race = view.units.iter().filter(|unit| Some(unit.owner) == seat_player)
            .filter_map(|unit| content.unit(unit.def).map(|def| def.race.as_str()))
            .find(|race| !race.is_empty())
            .unwrap_or(&map.race);
        commands.insert_resource(crate::game::local_race(&races, race));
    }
    commands.insert_resource(crate::shared::local_player::LocalPlayer(seat_player));
    let mut fog_regions = crate::render::fog_objects::FogRegions::of_map(&map_def);
    // With a local player a fog grid is expected: the gates start hidden and `apply_gates` shows what is seen.
    let gates_start_hidden = seat_player.is_some();
    {
        let (lo, hi) = map_def.bounds;
        // The radar draws the map's own rectangle, not the units' spread.
        let (rlo, rhi) = (Vec2::new(lo.x.to_f32(), lo.z.to_f32()), Vec2::new(hi.x.to_f32(), hi.z.to_f32()));
        commands.queue(move |w: &mut World| {
            if let Some(mut st) = w.get_resource_mut::<crate::ui::radar::RadarState>() {
                st.map = Some(crate::ui::radar::RadarMap::of_bounds(rlo, rhi));
                st.map_fixed = true;
                st.bounds = Some((rlo, rhi));
            }
        });
        commands.insert_resource(crate::ui::hud::ghost::PlacementBounds(Some((lo, hi))));
        // The map grid's first mode per view, from the mounted `RTS_CFG.h` (a new match starts from it again).
        let rts = sta_content::layered::cfg_h(&vfs.0, "RTS_CFG.h");
        commands.insert_resource(crate::render::map_grid::GridModes::from_cfg(content.profile(), rts.as_ref()));
        commands.insert_resource(crate::input::camera_tactical::TacticalConfig::from_cfg(rts.as_ref()));
        commands.insert_resource(crate::shared::camera_speed::CameraSpeed::mounted(&vfs.0));
        commands.insert_resource(crate::render::fog::FogBounds {
            min: Vec2::new(lo.x.to_f32(), lo.z.to_f32()),
            max: Vec2::new(hi.x.to_f32(), hi.z.to_f32()),
        });
    }
    // Every ODF the map names, its ships' physics ODFs come with them, and the starfield:
    // what the renderer reads that the sim's database does not carry.
    let owner_classes = owner_classes(&sim, &map_def, &content, &converted);
    let star_odf = map.starfield_odf.trim_end_matches(".odf").trim_end_matches(".ODF").to_owned();
    let db = Arc::new(catalogue.legacy.db(&vfs.0, map.objects.iter().map(|o| o.odf.as_str()).chain(owner_classes.values().map(String::as_str)).chain([star_odf.as_str()])));
    // The minimap's regions and scenery. Prefer definitions with SOD geometry attached.
    let armada1_radar = content.profile() == sta_content::Profile::Sta1Classic || sta_content::profile::a1_compat(&vfs.0);
    commands.queue(move |w: &mut World| {
        if let Some(mut st) = w.get_resource_mut::<crate::ui::radar::RadarState>() {
            st.armada1 = armada1_radar;
        }
    });
    commands.insert_resource(crate::ui::radar_layers::RadarStatics::of_map(&map, &map_def.regions, armada1_radar, content.profile(), |name| {
        content.key(name).and_then(|key| content.unit(key)).or_else(|| db.key(name).and_then(|key| db.unit(key)))
    }));
    let formats = device
        .map(|d| CompressedImageFormats::from_features(d.features()))
        .unwrap_or(CompressedImageFormats::BC);
    let a = map.ambient;
    ambient.color = Color::srgb(a[0].clamp(0.0, 1.0), a[1].clamp(0.0, 1.0), a[2].clamp(0.0, 1.0));
    ambient.brightness = 250.0;

    let neutral = teams.team_colour(0).unwrap_or(Color::WHITE);
    // The map's own team colours (Armada I maps with a team table) apply where the player picked none:
    // not in a skirmish, whose set-up is the player's pick. A mission or the map view takes the map's.
    let map_team_colours = set_map_team_colours(&mut commands, &map, skirmish_cfg.is_some() || instant.is_some());
    let root = commands.spawn((MapRoot,
        crate::ui::hud::object_footprints::MapFootprintRegions(map_def.clone()),
        Transform::IDENTITY, Visibility::default())).id();
    let (mut drawn, mut no_model, mut no_odf, mut tris, mut planets, mut rocks) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let mut missing: Vec<String> = Vec::new();
    let mut map_lights = Vec::new();
    let mut nebulae = 0usize;
    // Every map nebula, however it is drawn (an Armada I nebula is drawn without a gas volume).
    let mut nebula_objects = 0usize;
    let mut units = 0usize;
    // Cache each class's recipe lookup, including misses, together with its radius and centres.
    // With each centre's map region (#1485: a mission may move or remove it).
    type NebulaClass = (Option<sta_surface::nebula::NebulaRecipe>, f32, Vec<[f32; 3]>, Vec<Option<u32>>);
    let mut regions_taken = vec![false; map_def.regions.len()];
    let mut gas = std::collections::BTreeMap::<String, NebulaClass>::new();
    let mut stock_nebulae = Vec::new();
    let mut hidden = 0usize;
    // The planet renderer may know a body radius that the sim definition does
    // not (notably its model-less fallback). Keep it for the separate pick ghost.
    let mut planet_pick_radii = HashMap::<EntityId, f32>::new();

    // Armada I's nebula light switch (`render/stock/nebula_light.rs`, `a1_sheds_light`): one read per map.
    let a1_light_switch = (content.profile() == sta_content::Profile::Sta1Classic)
        .then(|| sta_content::layered::cfg_h(&vfs.0, "RTS_CFG.h").and_then(|c| c.i64("ST3D_SHOW_LIGHT_SOURCE_INFO")));
    for (index, o) in map.objects.iter().enumerate() {
        let class = owner_classes.get(&index).map_or(o.odf.as_str(), String::as_str);
        let sim_key = content.key(class).filter(|&k| content.unit(k).is_some());
        // An Armada I officer upgrade is no unit of the sim, but is drawn.
        if placed.left_out(index) && sim_key.and_then(|k| content.unit(k)).is_some_and(|d| d.a1_officer_upgrade_gain.is_none()) {
            continue;
        }
        let Some(def) = db.key(class).and_then(|k| db.unit(k)) else {
            no_odf += 1;
            missing.push(o.odf.clone());
            continue;
        };
        let odf = &*def.raw;
        // Classes with `hidden = 1` are editor markers, drawn only in edit mode.
        // A directional-light marker aims the map's lights along its front axis.
        if odf.i64("hidden").unwrap_or(0) != 0 {
            if o.odf.to_ascii_lowercase().contains("light") {
                let f = [o.transform[6], o.transform[7], -o.transform[8]];
                let colour = o.light_colour.map(|[r, g, b]| Color::srgb(r, g, b)).unwrap_or(Color::WHITE);
                map_lights.push(AuthoredLight {
                    label: o.label.trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_owned(),
                    direction: Vec3::from(f).normalize_or(Vec3::NEG_Y),
                    colour,
                });
            }
            hidden += 1;
            continue;
        }
        // The map region a nebula is (#1485), for the drawing to follow what a mission does to it.
        let mut nebula_light: Option<Entity> = None;
        let mut nebula_start: Option<Quat> = None;
        if odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case("nebula_obj")) {
            nebula_objects += 1;
        }
        let region = if odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case("nebula_obj")) {
            crate::render::stock::nebula::match_region(&map_def.regions, &mut regions_taken, sta_content::RegionKind::Nebula, &o.odf, o.transform[9], o.transform[11])
        } else {
            None
        };
        // The object's ambient sound; the simulation's units bring their own (`audio::ambient`).
        let ambient = placed.peek(index).is_none().then(|| crate::audio::AmbientSound::of(def)).flatten().map(|sound| {
            let label = |class: &str| odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case(class));
            let (kind, radius) = if label("nebula_obj") {
                (Some(sta_content::RegionKind::Nebula), crate::ui::radar_layers::nebula_draw_radius(odf))
            } else if label("asteroidfield") {
                (Some(sta_content::RegionKind::AsteroidField), crate::ui::radar_layers::field_radius(odf, content.profile()))
            } else {
                (None, def.radius.to_f32())
            };
            let gate = sight_gate(&mut commands, root, &mut fog_regions, kind, o, radius, gates_start_hidden);
            let entity = commands.spawn((sound, to_bevy(&Matrix34 { m: o.transform }), Visibility::default(), ChildOf(gate))).id();
            if let Some(r) = region {
                commands.entity(entity).insert(crate::render::stock::nebula::MapRegion(r));
            }
            entity
        });
        // Gather each class's recipe once, independent of the current render profile.
        let gas_class = odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case("nebula_obj") || c.eq_ignore_ascii_case("latinum"));
        let has_gas = if gas_class {
            let key = o.odf.to_ascii_lowercase();
            let entry = gas.entry(key.clone()).or_insert_with(|| {
                let latinum = odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case("latinum"));
                let radius = if latinum { FIELD_RADIUS } else { crate::ui::radar_layers::nebula_draw_radius(odf) };
                (crate::render::nebula::recipe(&vfs.0, &key), radius, Vec::new(), Vec::new())
            });
            if entry.0.is_some() {
                entry.2.push([o.transform[9], o.transform[10], -o.transform[11]]);
                entry.3.push(region);
                // The gas masking finds its nebula's region by place: made here when the map declares none.
                fog_regions.region_or_add(sta_content::RegionKind::Nebula, o.transform[9], o.transform[11], entry.1);
                if gas_volumes { nebulae += 1; }
            }
            entry.0.is_some()
        } else { false };
        // Every nebula carries a light (`render/stock/nebula_light.rs`). The Stock look lights hulls with the
        // engine's light (the glow keys with their defaults, the pulse, the falloff); the other looks keep
        // Refit's (lights.rs: the ODF's red/green/blue_glow x 1.4, out to 8x its falloff; a gas class takes
        // its recipe's hue at that strength; calibrated against the key light at the falloff's start, cut
        // off at its end), which the Stock look switches off.
        if odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case("nebula_obj")) {
            let mut rng = Lcg(o.entity_id as u32 as u64 ^ 0x51a7_c3e9_0d24_86bf);
            // The tumble's axis weights are drawn after K; Roots draws them and uses none (no tumble).
            let k_draw = rng.next();
            // Ids next to each other must not give weights next to each other: the generator is seeded from a mixed id.
            let mut axis_rng = Lcg(crate::render::stock::nebula_light::mix_seed(o.entity_id as u32 as u64));
            // The engine draws the start direction first, then the weights (render-side; STA64 need not repeat its sequence).
            let start_draws = [axis_rng.next(), axis_rng.next(), axis_rng.next()];
            nebula_start = Some(crate::render::stock::nebula_light::start_orientation(start_draws));
            let axis_draws = [axis_rng.next(), axis_rng.next(), axis_rng.next()];
            let stock_glow = crate::render::stock::nebula_light::NebulaGlow::from_keys(|k| odf.f32(k), k_draw, crate::ui::radar_layers::nebula_draw_radius(odf))
                .with_axes(axis_draws, content.profile() != sta_content::Profile::Fo4)
                .with_light(a1_light_switch.is_none_or(|show| {
                    crate::render::stock::nebula_light::a1_sheds_light(show, odf.i64("one_in_n_chance_of_light_source"), rng.next())
                }));
            let light = commands.spawn((
                stock_glow,
                Transform::from_xyz(o.transform[9], o.transform[10], -o.transform[11]),
                Visibility::default(),
                ChildOf(root),
            )).id();
            let glow = Vec3::new(odf.f32("red_glow").unwrap_or(0.0), odf.f32("green_glow").unwrap_or(0.0), odf.f32("blue_glow").unwrap_or(0.0));
            let strength = glow.length();
            if strength > 0.0 {
                let hue = gas.get(&o.odf.to_ascii_lowercase()).and_then(|g| g.0.as_ref()).map(|r| Vec3::from(r.gas_a)).filter(|h| h.length() > 0.0).unwrap_or(glow);
                let c = hue / hue.max_element().max(1e-3);
                let start = odf.f32("glow_falloff_start").unwrap_or(60.0) * 8.0;
                let reach = start + odf.f32("glow_falloff_range").unwrap_or(60.0) * 8.0;
                commands.entity(light).insert(PointLight {
                    color: Color::srgb(c.x, c.y, c.z),
                    intensity: 1.4 * strength * crate::render::planet::KEY_LUX * 4.0 * std::f32::consts::PI * start * start,
                    range: reach,
                    shadow_maps_enabled: false,
                    ..default()
                });
            }
            if let Some(r) = region {
                commands.entity(light).insert(crate::render::stock::nebula::MapRegion(r));
            }
            nebula_light = Some(light);
        }
        if odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case("asteroidfield")) {
            // minAsteroids..maxAsteroids rocks from the engine's table within fieldRadius, scaled by
            // ScaleSOD, moving as the field's spring system (render::asteroid_field).
            let mut rng = Lcg(o.entity_id as u32 as u64 ^ 0x9e37_79b9_7f4a_7c15);
            let count = crate::render::asteroid_field::asteroid_count(odf, rng.next());
            let radius = crate::ui::radar_layers::field_radius(odf, content.profile());
            let scale = odf.f32("ScaleSOD").or_else(|| odf.f32("scaleSOD")).filter(|s| *s > 0.0).unwrap_or(1.0);
            let gate = sight_gate(&mut commands, root, &mut fog_regions, Some(sta_content::RegionKind::AsteroidField), o, radius, gates_start_hidden);
            // An Armada I field bound to a belt moves with the sim (#1482).
            let belt = crate::render::stock::nebula::match_region(&map_def.regions, &mut regions_taken, sta_content::RegionKind::AsteroidField, &o.odf, o.transform[9], o.transform[11])
                .filter(|r| map_def.belts.iter().any(|b| b.region == *r));
            let field = commands
                .spawn((
                    to_bevy(&Matrix34 { m: o.transform }),
                    Visibility::default(),
                    ChildOf(gate),
                    AsteroidField,
                ))
                .id();
            if let Some(region) = belt {
                for entity in std::iter::once(field).chain(ambient) {
                    commands.entity(entity).insert(crate::render::belts::BeltField(region));
                }
            }
            // Each rock's reach from its model's origin: the bounding sphere's centre distance plus its radius.
            let picks: Vec<_> = (0..count)
                .filter_map(|_| {
                    let name = ROCKS[(rng.next() * ROCKS.len() as f32) as usize % ROCKS.len()];
                    let (path, model) = catalogue.model(&vfs.0, name)?;
                    let reach = model.bounds().map_or(0.0, |(lo, hi)| {
                        let (lo, hi) = (Vec3::from(lo), Vec3::from(hi));
                        ((lo + hi) * 0.5).length() + (hi - lo).length() * 0.5
                    });
                    Some((path, model, reach * scale))
                })
                .collect();
            let radii: Vec<f32> = picks.iter().map(|p| p.2).collect();
            let keys = crate::render::asteroid_field::FieldKeys::of(odf, radius);
            let layout = crate::render::asteroid_field::RockField::new(keys, &radii, || rng.next());
            let mut entities = Vec::with_capacity(picks.len());
            for ((path, model, _), state) in picks.into_iter().zip(&layout.rocks) {
                let rock = commands.spawn((rock_transform(state), Visibility::default(), ChildOf(field))).id();
                entities.push(rock);
                let mut ctx = SpawnCtx {
                    commands: &mut commands,
                    meshes: &mut meshes,
                    materials: &mut materials,
                    textures: Loader {
                        vfs: &vfs.0,
                        cache: &mut cache,
                        images: &mut images,
                        formats,
                    },
                    team: neutral,
                    borg: false,
                    sprites: &tables.0,
                    damage: crate::render::model_scene::DamageNodes::LeftOut,
                    normal_maps: true,
                    parts: Some(&mut parts),
                    model_key: path,
                    unlit: false,
                    scale,
                    diffuse_tint: false,
                };
                tris += model_scene::spawn(&mut ctx, &model, rock).triangles;
                rocks += 1;
            }
            commands.entity(field).insert(RockMotion { layout, rocks: entities, tick: None });
            drawn += 1;
            continue;
        }
        if suppress_model(content.profile(), odf) {
            no_model += 1;
            continue;
        }
        if odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case("planet")) {
            // Planets are bodies the engine builds itself; the SOD's sphere only
            // gives the radius.
            let bounds = catalogue.model(&vfs.0, &def.model).and_then(|(_, m)| m.bounds());
            let radius = planet_radius(odf, bounds);
            // The sim's class names the overlay: the map view's own definitions (`def`) do not carry the key.
            let overlay = sim_key.and_then(|k| content.unit(k)?.overlay_model.as_deref()).and_then(|name| catalogue.model(&vfs.0, name));
            let keys = crate::render::planet_rules::PlanetKeys::from_odf(odf);
            let planet_tf = to_bevy(&Matrix34 { m: o.transform });
            let gate = sight_gate(&mut commands, root, &mut fog_regions, None, o, radius, gates_start_hidden);
            let entity = commands.spawn((planet_tf, Visibility::default(), ChildOf(gate))).id();
            // The body turns about its own vertical axis on game time (#1047, visual only).
            let planet_key = crate::render::spin::object_key(o.entity_id, [o.transform[9], o.transform[10], o.transform[11]]);
            let ground_turn = crate::render::spin::planet_turn(planet_key, odf.f32("rotationSpeed"));
            if let Some(rate) = ground_turn {
                commands.entity(entity).insert(crate::render::spin::Turn { base: planet_tf.rotation, axis: Vec3::Y, rate });
            }
            // The sim's planet at this place gives the body its cities (RND-12); the ghost entity that stands for
            // it (below) stays, as nothing here takes it.
            if let Some(id) = placed.peek(index) {
                commands.entity(entity).insert(crate::render::planet::PlanetColony(id));
                if let Some(pick) = sim_key.and_then(|k| content.unit(k)).and_then(|d| linked_planet_pick_radius(d, radius)) {
                    planet_pick_radii.insert(id, pick);
                }
            }
            let mut loader = Loader {
                vfs: &vfs.0,
                cache: &mut cache,
                images: &mut images,
                formats,
            };
            missing.extend(crate::render::planet::spawn(&mut commands, &mut meshes, &mut planet_materials, &mut loader, &keys, radius, ground_turn.map(|rate| crate::render::planet::GroundTurn { rate, key: planet_key }), entity));
            // The class's `overlaySod` model (a planet's glow): the unit models' pass leaves planets to this view.
            if let Some((path, model)) = overlay {
                let mut ctx = SpawnCtx {
                    commands: &mut commands,
                    meshes: &mut meshes,
                    materials: &mut materials,
                    textures: Loader { vfs: &vfs.0, cache: &mut cache, images: &mut images, formats },
                    team: neutral,
                    borg: false,
                    sprites: &tables.0,
                    damage: crate::render::model_scene::DamageNodes::LeftOut,
                    normal_maps: true,
                    parts: Some(&mut parts),
                    model_key: String::new(),
                    unlit: false,
                    // `ScaleSOD` places the model's nodes and leaves a sprite's size, as for any other object.
                    scale: odf.f32("ScaleSOD").filter(|s| *s > 0.0).unwrap_or(1.0),
                    diffuse_tint: false,
                };
                spawn_planet_overlay(&mut ctx, &model, path, entity, odf);
            }
            planets += 1;
            drawn += 1;
            continue;
        }
        // A resource marker (`trigger_dilithium`, `trigger_tritanium`, ...) is drawn as the
        // moon the game swaps it for (RND-16), the same for whichever resource it is.
        let sim_def = sim_key.and_then(|k| content.unit(k));
        let moon = sim_def.and_then(|d| catalogue.moons.moon_for(&vfs.0, &content, d, o.entity_id as u64));
        let (def, odf) = moon.map_or((def, odf), |m| (m, &*m.raw));
        let Some((path, model)) = catalogue.model(&vfs.0, &def.model) else {
            if has_gas && gas_volumes { drawn += 1; } else { no_model += 1; }
            continue;
        };
        let scale = odf.f32("ScaleSOD").filter(|s| *s > 0.0).unwrap_or(1.0) * crate::render::units::own_model_scale(content.profile(), odf);
        // ScaleSOD goes to the model's positions, not to the object's transform.
        let tf = to_bevy(&Matrix34 { m: o.transform });
        // Background objects (suns, background planets, wrecks, gates) stay where the
        // map puts them but are drawn before the scene, which they never hide.
        let background_obj = odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case("background_obj"));
        let nebula = odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case("nebula_obj"));
        let parent = if nebula {
            sight_gate(&mut commands, root, &mut fog_regions, Some(sta_content::RegionKind::Nebula), o, crate::ui::radar_layers::nebula_draw_radius(odf), gates_start_hidden)
        } else {
            root
        };
        let entity = commands.spawn((tf, if has_gas && gas_volumes { Visibility::Hidden } else { Visibility::Inherited }, ChildOf(parent))).id();
        if nebula {
            let shape = model.bounds().map_or_else(
                || crate::render::overlays::ModelBounds::fallback(crate::ui::radar_layers::nebula_draw_radius(odf)),
                |(lo, hi)| crate::render::overlays::ModelBounds::from_legacy(lo, hi, scale),
            );
            commands.entity(entity).insert(crate::render::stock::nebula::NebulaPick::new(def, shape));
        }
        if has_gas { stock_nebulae.push(entity); }
        if background_obj || odf.class_label().is_some_and(|c| planet_under_the_layers(content.profile(), c)) {
            commands.entity(entity).insert(BackgroundObject);
        }
        // A stock nebula drawn as billboards: its puffs fade near and behind others.
        if odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case("nebula_obj")) {
            let radius = crate::ui::radar_layers::nebula_draw_radius(odf);
            commands.entity(entity).insert(crate::render::nebula::NebulaBoards { radius });
            // The glow's phase turns these puffs from the nebula's random start orientation, which
            // replaces the map's (`render::stock::nebula_light`).
            if let (Some(light), Some(start)) = (nebula_light, nebula_start) {
                commands.entity(light).insert(crate::render::stock::nebula_light::TumbleTarget { entity, base: start });
                commands.entity(entity).insert(Transform { rotation: start, ..tf });
            }
            if let Some(r) = region {
                commands.entity(entity).insert(crate::render::stock::nebula::MapRegion(r));
            }
        }
        let units_before = units;
        let mut is_sim_object = false;
        // What the sim made of the object (a unit of the content database) is drawn
        // by this entity: the ship moves with it and takes orders as one.
        // (The sim placed the moon in the marker's place: the same pick, see `MapDef::convert_bzn`.)
        if let Some(id) = placed.take(index) {
            commands.entity(entity).insert(SimEntity(id));
            is_sim_object = true;
            // A resource (a moon) is neutral and never moves but is clicked for its info and
            // as a mining target.
            if def.movement.max_speed > Fixed::ZERO || o.team > 0 || def.resource.is_some() || def.class.0.eq_ignore_ascii_case("wormhole_obj") {
                let radius = model
                    .bounds()
                    .map(|(lo, hi)| (Vec3::from(hi) - Vec3::from(lo)).length() * 0.5)
                    .unwrap_or(if def.resource.is_some() { 0.0 } else { 20.0 })
                    * scale;
                let radius = if def.resource.is_some() { resource_pick_radius(radius) } else { radius };
                commands.entity(entity).insert(SelectRadius(radius.max(5.0)));
            }
            // The strategic-view growth of a small craft (#2304), as `render::units::attach_models` gives it.
            if let Some(drawn) = crate::render::units::DrawnScale::for_class(content.profile(), &content.rules().strategic_view, &def.class, &model, scale) {
                commands.entity(entity).insert(drawn);
            }
            if def.movement.max_speed > Fixed::ZERO {
                units += 1;
            }
        }
        let team = map_team_colours.as_ref().and_then(|m| m.map(&teams, o.team.max(0) as u32)).or_else(|| teams.team_colour(o.team.max(0) as u32)).unwrap_or(neutral);
        // Team-owned ships and stations: their strategic icon, the mod's `<model>_sv`
        // sprite or a silhouette baked from the model.
        let class = odf.class_label().unwrap_or("").to_ascii_lowercase();
        if o.team > 0 && !matches!(class.as_str(), "background_obj" | "latinum" | "asteroidfield" | "nebula_obj" | "planet" | "wormhole_obj") {
            let radius = model.bounds().map(|(lo, hi)| (Vec3::from(hi) - Vec3::from(lo)).length() * 0.5).unwrap_or(20.0) * scale;
            let mobile = units_before != units;
            let centre = model.bounds().map(|(lo, hi)| crate::render::strategic::centre_for_bounds(lo, hi, scale)).unwrap_or_default();
            let mut icon = crate::render::strategic::Strategic::new(crate::render::strategic::shape_for(&class, mobile), team, radius).with_centre(centre);
            let sv = tables.0.sprite(&format!("{}_sv", def.model));
            if let Some(sprite) = sv
                && let Some(tex) = (Loader { vfs: &vfs.0, cache: &mut cache, images: &mut images, formats }).colour(&sprite.texture, false)
            {
                let uv = sta_assets::spr_anim::sprite_uv(&tables.0, sprite, 0.0);
                icon = icon.with_image(tex, Some(uv));
            } else if let Some(img) = silhouettes.get(&path, &model, &mut images) {
                icon = icon.with_image(img, None);
            }
            commands.entity(entity).insert(icon);
        }
        let damage = crate::render::units::damage_nodes_for(def, is_sim_object);
        let mut ctx = SpawnCtx {
            commands: &mut commands,
            meshes: &mut meshes,
            materials: &mut materials,
            textures: Loader {
                vfs: &vfs.0,
                cache: &mut cache,
                images: &mut images,
                formats,
            },
            team,
            borg: false,
            sprites: &tables.0,
            // A unit of the sim keeps its state nodes in the tree: `render::units::show_damage`
            // switches them by the unit's systems and crew, as for a unit drawn by `attach_models`.
            damage,
            normal_maps: true,
            parts: Some(&mut parts),
            model_key: path,
            unlit: false,
            scale,
            diffuse_tint: false,
        };
        // A resource rock's model turns on a pivot below the object, which `render::units::place` leaves alone. The
        // map's own orientation of the object (under the untilted map root) sets a background planet's spin axis.
        let under = crate::render::spin::scenery_pivot(ctx.commands, entity, &class, odf, crate::render::spin::object_key(o.entity_id, [o.transform[9], o.transform[10], o.transform[11]]), content.profile().is_armada2(), tf.rotation);
        ctx.borg = dress_object(ctx.commands, entity, under, is_sim_object, def);
        let stats = model_scene::spawn(&mut ctx, &model, under);
        if damage == model_scene::DamageNodes::Live {
            crate::render::units::state_nodes::mark(ctx.commands, content.profile(), &model, &stats);
        }
        // An Armada I planet's nimbus (`planets.spr`), looked up by the planet's model name.
        if class == "planet_obj" {
            model_scene::spawn_planet_nimbus(&mut ctx, &def.model, entity);
        }
        if !has_gas || !gas_volumes {
            tris += stats.triangles;
        }
        drawn += 1;
    }

    let sky_note = if map.background.is_empty() {
        String::from("none")
    } else {
        sky::spawn_background(&map.background, &mut catalogue, &mut SpawnCtx {
            commands: &mut commands,
            meshes: &mut meshes,
            materials: &mut materials,
            textures: Loader { vfs: &vfs.0, cache: &mut cache, images: &mut images, formats },
            team: Color::WHITE,
            borg: false,
            sprites: &tables.0,
            damage: crate::render::model_scene::DamageNodes::LeftOut,
            normal_maps: false,
            parts: Some(&mut parts),
            model_key: String::new(),
            unlit: true,
            scale: 1.0,
            diffuse_tint: false,
        }).1
    };

    // Starfield: the map's starfield ODF (`bstar|mstar|cstar.<N>` and `.scale`), or Armada I's ART_CFG counts.
    let mut star_note = format!("{} (not found)", map.starfield_odf);
    let art_cfg = sta_content::layered::cfg_h(&vfs.0, "ART_CFG.h");
    let star_def = db.key(&star_odf).and_then(|k| db.unit(k)).map(|d| &*d.raw);
    if let Some(entries) = crate::render::space::star_entries(content.profile(), star_def, art_cfg.as_ref()) {
        use crate::render::space as space;
        let remaster = matches!(profile.as_deref(), Some(crate::render::profile::RenderProfile::Refit));
        let root = if remaster {
            commands.spawn((Sky, Transform::IDENTITY, Visibility::default())).id()
        } else {
            // The engine's stars stand in a shell about the map centre and do not follow the camera.
            let (lo, hi) = map_def.bounds;
            let centre = Vec3::new((lo.x.to_f32() + hi.x.to_f32()) * 0.5, 0.0, -(lo.z.to_f32() + hi.z.to_f32()) * 0.5);
            commands.spawn((Sky, space::WorldFixed, Transform::from_translation(centre), Visibility::default())).id()
        };
        let mut loader = Loader {
            vfs: &vfs.0,
            cache: &mut cache,
            images: &mut images,
            formats,
        };
        let n = if remaster {
            let sizing = space::StarSizing::from_cfg(art_cfg.as_ref());
            space::starfield(&mut commands, &mut meshes, &mut materials, &mut loader, content.profile(), &tables.0, &entries, &sizing, sky::STARFIELD_RADIUS, root)
        } else {
            // Render-only random numbers, seeded off the match seed the clock carries (no sim state).
            let seed = crate::clock::splitmix64(clock.seed() ^ 0x5741_3634);
            let shell = stars::StarShell::new(content.profile(), entries, seed, settings.as_deref());
            let n = shell.draw(&mut commands, &mut meshes, &mut materials, &mut loader, &tables, root);
            commands.entity(root).insert(shell);
            n
        };
        star_note = format!("{} ({n} stars)", map.starfield_odf);
    }

    // The map's nebulae and asteroid fields (and those made for objects the map declares no region for), for the
    // per-object visibility states (#1144).
    commands.insert_resource(fog_regions);
    // Nebula fields, one per class with a recipe.
    let (gas, gas_regions): (Vec<_>, Vec<_>) = gas
        .into_values()
        .filter_map(|(recipe, radius, pos, regions)| recipe.filter(|_| !pos.is_empty()).map(|recipe| ((recipe, radius, pos), regions)))
        .unzip();
    let classes = if gas_volumes { gas.len() } else { 0 };
    if !gas.is_empty() {
        // The chained profile system prepares fields for an initial Refit load or a later switch.
        commands.entity(root).insert(crate::render::stock::nebula::MapNebulae {
            gas, gas_regions, boards: stock_nebulae, fields: Vec::new(), volumetric: false,
        });
    }

    let armada_one = content.profile() == sta_content::Profile::Sta1Classic;
    // The two persistent lights have defaults for maps without authored lights.
    // Any extras from the previous map still in the query leave with its root.
    for (ml, mut source, mut tf, mut light) in lights.iter_mut().filter(|(ml, ..)| ml.0 < 2) {
        let authored = map_lights.get(ml.0);
        let has_lights = authored.is_some() || (armada_one && !map_lights.is_empty());
        aim_map_light(ml.0, has_lights, authored, &mut source, &mut tf, &mut light);
    }
    let map_light_count = map_lights.len();
    if armada_one {
        let authored = ArmadaOneLights(map_lights);
        authored.spawn_extra(&mut commands, root);
        commands.insert_resource(authored);
    } else {
        commands.remove_resource::<ArmadaOneLights>();
    }

    // Frame the playable area (SOD space: mirror Z).
    let (lo, size) = (Vec3::from(map.min_extent), Vec3::from(map.size));
    let centre = lo + size * 0.5;
    let focus = Vec3::new(centre.x, 0.0, -centre.z);
    let mut dist = size.x.max(size.z).max(2000.0) * 0.75;
    // A match opens over the local seat's own starting units (their centroid; the start marker
    // is only where the grid begins), near enough to see the base; R returns there.
    let focus = {
        use sta_sim::WorldSource;
        let mine: Vec<Vec2> = match seat_player.filter(|_| is_match || is_mission) {
            Some(p) => sim.view().units.iter().filter(|u| u.owner == p).map(|u| Vec2::new(u.pos.x.to_f32(), u.pos.z.to_f32())).collect(),
            None => Vec::new(),
        };
        if mine.is_empty() {
            focus
        } else {
            dist = dist.min(START_DIST);
            let c = mine.iter().sum::<Vec2>() / mine.len() as f32;
            Vec3::new(c.x, 0.0, -c.y)
        }
    };
    // A campaign mission opens as the original does (UI-36): over point 0 of `Camera_<team>`
    // (the local seat's team, 1-based), else over the seat's units, at the start height of
    // `RTS_CFG.h` (`StartCamera`). Skirmish keeps its own opening.
    let start_pose = is_mission.then(|| {
        let team = seat_player.map_or(1, |p| u32::from(p.0) + 1);
        let label = format!("Camera_{team}");
        let point = map.paths.iter().find(|p| p.label == label).and_then(|p| p.points.first().copied())
            .or_else(|| map.a1.as_ref().and_then(|a| a.paths.iter().find(|p| p.label == label)).and_then(|p| p.points.first().copied()));
        match point {
            Some(p) => limits.start.pose(p[0], p[2]),
            None => limits.start.pose(focus.x, -focus.z),
        }
    });
    for mut o in &mut orbit {
        match start_pose {
            Some(p) => (o.focus, o.yaw, o.pitch, o.dist) = (p.focus, p.yaw, p.pitch, p.dist),
            None => (o.focus, o.dist) = (focus, dist),
        }
        o.home = (o.focus, o.dist);
    }
    // Keep the focus over the map (with a margin) and the zoom within its size.
    let margin = size.x.max(size.z) * 0.25;
    let (a, b) = (Vec3::new(lo.x, lo.y, -(lo.z + size.z)), Vec3::new(lo.x + size.x, lo.y + size.y, -lo.z));
    *focus_bounds = FocusBounds { lo: a.min(b) - Vec3::splat(margin), hi: a.max(b) + Vec3::splat(margin) };
    limits.max_dist = size.x.max(size.z).max(2000.0) * 2.0;

    // Sim entities the renderer draws some other way (planets, nebulae, rocks, things
    // without a model): linked to a bare entity, so the units view does not draw them a
    // second time.
    // A match's start units (a seat's outpost, builders) are made by the sim, not by a BZN
    // object, so nothing took them: they are left to the units view, which draws them.
    let unlinked = placed.rest_where(|owner| !(is_match || is_mission) || owner == sta_sim::world::NEUTRAL);
    let ghosts = unlinked.len();
    let ghost_view = sta_sim::WorldSource::view(&sim);
    for id in unlinked {
        let mut ghost = commands.spawn((SimEntity(id), Transform::IDENTITY, Visibility::default(), ChildOf(root)));
        // A planet or a resource node the renderer draws some other way is still clicked for its
        // info and as a mining target: its pick body comes from the data, not from a mesh.
        if let Some(u) = ghost_view.unit(id)
            && let Some(r) = planet_pick_radii.get(&id).copied().or_else(|| content.unit(u.def).and_then(ghost_pick_radius))
        {
            ghost.insert((Transform::from_translation(crate::render::units::to_bevy(u.pos.to_f32())), SelectRadius(r)));
        }
    }

    // The sim, stepped by the sim link. Without a seat the view orders any team's ships,
    // so the link speaks as the bench, which the sim does not restrict to its own units;
    // with one it speaks as the seat and the sim holds it to its own.
    let mut net_error = None;
    match net_match {
        // The link steps only through the lockstep peer (the sim's replay is the peer's).
        Some(nm) => match crate::game::net_match::link(nm, &setup, sim, &races, controllers, &net.options()) {
            Ok((link, game)) => crate::game::net_match::enter(&mut commands, link, game),
            Err(why) => net_error = Some(why),
        },
        None => {
            let link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), seat_player.unwrap_or(PlayerId::BENCH)).with_controllers(controllers)
                // The Fleet Operations engines preload a race's units with its default start units, which a campaign
                // mission has none of (read from the hooks and the executable, static).
                .with_seat_races(setup.players.iter().filter(|_| !is_mission).map(|p| p.race.clone()).collect())
                .with_mission_journal(is_mission)
                .with_match_fog_lifted(instant.as_ref().is_some_and(|active| active.fog.lifted().0));
            let link = if instant.as_ref().is_some_and(|active| active.local.is_none()) { link.with_observer() } else { link };
            let authorized = instant.as_ref().and_then(|active| active.mcp_seat).or(mcp_seat.map(|cli| cli.0))
                .filter(|&seat| is_match && !authoring && !is_mission &&
                setup.players.iter().any(|player| player.id == seat &&
                    matches!(player.control, sta_sim::setup::Control::Human | sta_sim::setup::Control::Ai(_) | sta_sim::setup::Control::Idle)));
            let mut link = if let Some(seat) = authorized { link.with_mcp_seat(seat, map_def.bounds) } else { link };
            // The player's speed choice is a write of the session's game-speed setting, the one a
            // mission script writes too, on the first tick. A loaded game's link is replaced by the
            // saved one, which keeps the setting the session had.
            if let Some(setting) = instant.as_ref().and_then(|active| active.speed.setting(content.rules().game_speed(content.profile()))) {
                link.submit_game_speed(setting);
            }
            if authoring {
                commands.insert_resource(link);
            } else {
                crate::capture::arm(&mut commands, link, &setup, is_match.then_some(&*races), &vfs.0);
            }
        }
    }

    missing.sort();
    missing.dedup();
    let mut info = format!(
        "{header}\n{}  v{}  {}\nsize {:.0} x {:.0}   {}   tech tree {}   scripts {:?}\nsky {}   starfield {}\n{} objects: {} drawn ({} ships under the sim, {} planets, {} asteroid rocks, {} nebulae ({} as {} gas fields)), {} editor markers ({} lights), {} without a model, {} without an ODF   {} triangles",
        map.description,
        map.version,
        if map.binary { "binary" } else { "text" },
        map.size[0],
        map.size[2],
        race_field(&map.race, played_race.as_deref()),
        map.tech_tree_file,
        map.scripts,
        sky_note,
        star_note,
        map.objects.len(),
        drawn,
        units,
        planets,
        rocks,
        nebula_objects,
        nebulae,
        classes,
        hidden,
        map_light_count,
        no_model,
        no_odf,
        tris
    );
    info.push_str(&format!(
        "\nsim: {} objects, {} regions, {} starts, {} seats ({}), {} without a model of their own   content {} defs, {:?}, {} conversion warnings",
        map_def.objects.len(),
        map_def.regions.len(),
        map_def.starts.len(),
        setup.players.len(),
        seat.0.map_or("viewing as the bench".to_owned(), |s| format!("playing seat {s}")),
        ghosts,
        content.len(),
        content.profile(),
        sim_warnings.len()
    ));
    if let Some(n) = skirmish_note {
        info.push_str(&format!("\n{n}"));
    }
    if !missing.is_empty() {
        info.push_str(&format!("\nnot found: {}", missing.iter().take(12).cloned().collect::<Vec<_>>().join(", ")));
    }
    if let Some(why) = net_error {
        info.push_str(&format!("\n{why}"));
        net.failed_with(why);
    }
    info!("map {}", info.replace('\n', " | "));
    browser.info = info;
}

/// The info panel's race field: the race the local seat plays when there is a match,
/// else the map's default race (a bare map view plays nobody).
fn race_field(map_race: &str, played: Option<&str>) -> String {
    match played {
        Some(r) => format!("race {r}"),
        None => format!("race {map_race} (map default)"),
    }
}

/// Width of the top-left text, as a share of the screen. The notices (top centre) take
/// [`crate::ui::notices::NOTICE_WIDTH_PCT`] around the middle, so this stops short of
/// them; the text wraps inside it.
pub(crate) const HUD_TEXT_WIDTH_PCT: f32 = 33.0;

fn fps(
    diag: Res<bevy::diagnostic::DiagnosticsStore>,
    settings: Option<Res<crate::shared::settings::Settings>>,
    mut q: Query<(&mut Text, &mut Visibility), With<FpsText>>,
) {
    let visible = settings.as_deref().is_some_and(|settings| settings.show_fps);
    if !visible {
        for (_, mut visibility) in &mut q {
            *visibility = Visibility::Hidden;
        }
        return;
    }
    let fps = diag
        .get(&bevy::diagnostic::FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.0);
    for (mut t, mut visibility) in &mut q {
        *visibility = Visibility::Inherited;
        t.0 = format!("{fps:.0} fps");
    }
}

fn hud(browser: Res<MapBrowser>, instant: Option<Res<ActiveMatch>>, editor: Option<Res<crate::shared::run::AuthoringRun>>, seat: Option<Res<MapSeat>>, mut q: Query<&mut Text, With<MapHud>>) {
    if !browser.is_changed() {
        return;
    }
    let camera = if instant.is_some() || editor.is_some() || seat.is_some_and(|seat| seat.0.is_some()) {
        "arrow keys pan  Home reset"
    } else {
        "Left/Right map  PgUp/PgDn x10  WASD pan  R reset"
    };
    for mut t in &mut q {
        t.0 = format!(
            "STA64 {} map view\n{}\n\n{}\n\nleft click/drag select (Shift adds)  right click move\n\
             {camera}  Tab icons  middle-drag orbit  wheel zoom  F11 hide this\n\
             Shift+F11 selected craft's paths  Ctrl+F11 planner map",
            sta_vfs::build::version(),
            browser.mount_summary,
            browser.info
        );
    }
}

/// The map view's debug text sits where a match puts its command grid, so a match
/// starts with it hidden; F11 shows or hides it (and debug overlays such as move-order lines).
/// The bare map view starts with debug overlays visible.
#[allow(clippy::too_many_arguments)] // Bevy injects these system parameters.
pub(crate) fn hud_toggle(
    keys: Res<ButtonInput<KeyCode>>,
    function_keys: crate::shared::keys::FunctionKeys,
    skirmish: Option<Res<crate::game::SkirmishCfg>>,
    instant: Option<Res<ActiveMatch>>,
    editor: Option<Res<crate::shared::run::AuthoringRun>>,
    mut seeded: Local<bool>,
    mut debug: ResMut<DebugOverlay>,
    mut q: Query<&mut Visibility, With<MapHud>>,
) {
    if !*seeded {
        *seeded = true;
        debug.0 = skirmish.is_none() && instant.is_none();
    }
    // Shift+F11 and Ctrl+F11 pick the path debug overlay's layers (`render::path_debug`).
    if crate::render::path_debug::plain_f11(&keys) && function_keys.just_pressed(KeyCode::F11) {
        debug.0 = !debug.0;
    }
    let want = if debug.0 && editor.is_none() { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut q {
        if *v != want {
            *v = want;
        }
    }
}

#[cfg(test)]
mod a1_start_tests;
#[cfg(test)]
mod planet_lights_frame_tests;
#[cfg(test)]
mod schedule_tests;
#[cfg(test)]
mod unit_model_install_tests;

#[cfg(test)]
mod tests {
    /// A map's own ship of the Borg race is built with the assimilated look and remembers it, so a later change of its
    /// race is seen; a model whose root is no unit has its class's rule for its tracks.
    #[test]
    fn a_map_object_is_dressed_by_its_class() {
        use super::*;
        use crate::render::anim::SceneryTracks;
        use crate::render::units::assimilated::Assimilated;
        let mut world = World::new();
        let class = |class: &str, race: &str| {
            let mut def = sta_content::UnitDef::new("t_object", class);
            def.race = race.into();
            def
        };
        let mut dress = |of: &str, race: &str, pivot: bool, is_unit: bool| {
            let entity = world.spawn_empty().id();
            let under = if pivot { world.spawn_empty().id() } else { entity };
            let look = dress_object(&mut world.commands(), entity, under, is_unit, &class(of, race));
            world.flush();
            (look, world.get::<Assimilated>(entity).copied(), world.get::<SceneryTracks>(under).is_some())
        };
        assert_eq!(dress("craft", "borg", false, true), (true, Some(Assimilated(true)), false));
        assert_eq!(dress("craft", "other", false, true), (false, Some(Assimilated(false)), false));
        assert_eq!(dress("craft", "other", true, true), (false, Some(Assimilated(false)), true), "a unit on a pivot");
        assert_eq!(dress("planet", "borg", true, true), (false, None, true), "a planet has no such look and is never drawn anew for it");
        assert_eq!(dress("nebula", "", false, false), (false, None, true), "a nebula the sim does not hold");
    }

    /// The camera's sky follows it; the star shell stays where the map put it (parallax).
    #[test]
    fn the_sky_follows_the_camera_but_the_star_shell_does_not() {
        use bevy::prelude::*;
        let mut world = World::new();
        world.spawn((Camera3d::default(), Transform::from_xyz(700.0, 50.0, -20.0)));
        let sky = world.spawn((super::Sky, Transform::IDENTITY)).id();
        let shell = world.spawn((super::Sky, crate::render::space::WorldFixed, Transform::from_xyz(1.0, 2.0, 3.0))).id();
        world.run_system_cached(super::sky_follows_camera).unwrap();
        assert_eq!(world.get::<Transform>(sky).unwrap().translation, Vec3::new(700.0, 50.0, -20.0));
        assert_eq!(world.get::<Transform>(shell).unwrap().translation, Vec3::new(1.0, 2.0, 3.0));
    }

    #[test]
    fn an_ordinary_legacy_object_keeps_its_model_despite_the_native_switch() {
        for value in ["", "dont_load_SOD=0", "dont_load_SOD=1"] {
            let odf = sta_odf::resolve("sample", &mut |_| Some(format!("classLabel=craft\n{value}\n"))).unwrap();
            for profile in sta_content::Profile::ALL {
                assert_eq!(super::suppress_model(profile, &odf),
                    profile == sta_content::Profile::Native && value.ends_with('1'), "{profile:?} {value}");
            }
        }
    }

    #[test]
    fn armada_one_map_lights_keep_their_slots_when_scripts_toggle_them() {
        use super::*;
        use sta_sim::command::{Command, CommandKind, Edit};
        use sta_sim::WorldSource;

        let content = sta_content::ContentBuilder::default().profile(sta_content::Profile::Sta1Classic).build().unwrap();
        let setup = GameSetup {
            map: Arc::new(MapDef::empty()), content: Arc::new(content),
            players: Vec::new(), options: Default::default(), seed: 1,
        };
        let authored = ArmadaOneLights([Vec3::X, Vec3::Y, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Y]
            .into_iter().enumerate().map(|(slot, direction)| AuthoredLight {
                label: format!("lamp_{slot}"), direction, colour: Color::WHITE,
            }).collect());
        let mut app = App::new();
        app.add_systems(Update, follow_map_lights);
        let root = app.world_mut().spawn(Transform::IDENTITY).id();
        for slot in 0..2 {
            app.world_mut().spawn((MapLight(slot), MapLightSource(false), DirectionalLight::default()));
        }
        authored.spawn_extra(&mut app.world_mut().commands(), root);
        app.world_mut().flush();
        app.insert_resource(authored);

        let lights = |app: &mut App| {
            let world = app.world_mut();
            let mut rows: Vec<_> = world.query::<(&MapLight, &MapLightSource, &DirectionalLight, &Transform)>()
                .iter(world).map(|(slot, source, light, transform)| {
                    assert!(source.0);
                    (slot.0, light.illuminance, transform.rotation)
                }).collect();
            rows.sort_by_key(|row| row.0);
            rows
        };
        app.update();
        let initial = lights(&mut app);
        assert_eq!(initial.len(), 5);
        assert!(initial.iter().all(|(_, lux, _)| *lux > 0.0));

        let mut sim = sta_sim::Sim::from_setup(&setup);
        sim.step(&[0, 3].map(|slot| Command {
            player: PlayerId::SCRIPT, seq: slot,
            kind: CommandKind::Edit(Edit::A1MapLight { label: format!("lamp_{slot}"), enabled: false }),
        }));
        app.insert_resource(SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0)));
        app.update();
        let toggled = lights(&mut app);
        assert_eq!(toggled[0].1, 0.0);
        assert_eq!(toggled[3].1, 0.0);
        for slot in [1, 2, 4] {
            assert_eq!(toggled[slot], initial[slot]);
        }
        app.world_mut().entity_mut(root).despawn();
        assert_eq!(lights(&mut app).len(), 2);
    }

    #[test]
    fn instant_action_applies_the_full_roster_and_starting_options_for_play_and_observe() {
        use super::*;
        use crate::frontend::screens::{ScreenData, SeatControl, SetupDraft};
        use sta_content::{Rules, StartingResources};
        use sta_sim::WorldSource;

        let mut data = ScreenData::fake();
        let rules = Rules::from_header(r#"
            int MP_OFFICER_LIST_SIZE = 2;
            Officer MP_OFFICER_LIMIT[2] = { "ol_normal", 600, "ol_small", 300 };
        "#).0;
        data.content = Arc::new((*data.content).clone().with_rules(rules));
        for observing in [false, true] {
            let mut draft = SetupDraft::new(&data);
            draft.set_map(&data, 1);
            draft.select_control(2, SeatControl::Human);
            draft.set_observing(observing);
            draft.seats[3].team = 1;
            draft.options.starting_resources = StartingResources::Lots;
            draft.options.officer_limit = 1;
            let setup = draft.to_setup(&data).unwrap();
            let local = (!observing).then_some(PlayerId(2));
            let active = ActiveMatch { setup, local, speed: Default::default(), fog: Default::default(), mcp_seat: None, requested: true, frames: 0 };
            let side = build_instant_action((*active.setup.map).clone(), data.content.clone(), &data.races, &active);
            assert_eq!(side.setup.players, active.setup.players);
            assert_eq!(side.setup.options, active.setup.options);
            let view = side.sim.view();
            assert_eq!(side.controllers.len(), if observing { 4 } else { 3 });
            assert_eq!(view.players.len(), 4);
            assert_eq!(view.player(PlayerId(3)).unwrap().team, TeamId(1));
            let loadout = data.races.loadout_with_mode(&data.content, "fx", StartingResources::Lots);
            for p in &view.players {
                assert_eq!(p.officers[1], Fixed::from_int(300));
                assert_eq!(p.resources[0], loadout.stock[0]);
                assert!(view.units.iter().any(|u| u.owner == p.id));
            }
        }
    }

    /// A campaign mission (and a map opened without a match) plays with the tree its map names; an
    /// instant-action or network game with the tree of its tech level, whatever the map names
    /// (read from the executables, static; invented names). Content rebuilt from the same map
    /// and level has the same digest (a save of such a game reloads against it).
    #[test]
    fn a_mission_plays_the_maps_tree_and_a_match_the_tech_levels() {
        use sta_content::{ContentDb, TechTree, UnitDef};
        let dir = std::env::temp_dir().join(format!("sta64_maptree_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (rel, text) in [
            ("Data/techtree/tech1.tt", "yard.odf 0\nship.odf 1 yard.odf\n"),
            ("Data/techtree/small.tt", "yard.odf 0\n"),
            ("Data/techtree/wide.tt", "yard.odf 0\nship.odf 0\n"),
            ("Data/odf/techlvl.odf", "techFile0 = \"tech1.tt\"\ntechFile1 = \"wide.tt\"\n"),
            ("Data/Mods/M/info.ini", "[mod]\n"),
        ] {
            let p = dir.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let vfs = sta_vfs::Vfs::mount_install(&dir, Some("M")).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        let mut b = ContentDb::builder().tech_tree(TechTree::parse("tech1.tt", "yard.odf 0\nship.odf 1 yard.odf\n").0);
        for n in ["yard", "ship"] {
            b = b.unit(UnitDef::new(n, "craft"));
        }
        let default = Arc::new(b.build().unwrap());
        let tree = |t| super::with_match_tech_tree(default.clone(), &vfs, &index, t, "m");
        let mission = tree(MatchTree::Map("small.tt"));
        let again = tree(MatchTree::Map("small.tt"));
        let level0 = tree(MatchTree::TechLevel(0));
        let level1 = tree(MatchTree::TechLevel(1));
        let level1_again = tree(MatchTree::TechLevel(1));
        let missing = tree(MatchTree::TechLevel(4));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(mission.tech_tree().unwrap().entry("ship").is_none(), "the map's tree replaced the default");
        assert_eq!(mission.digest(), again.digest());
        assert!(Arc::ptr_eq(&level0, &default), "level 0 names the tree already in use");
        assert_eq!(level1.tech_tree().unwrap().name, "wide.tt", "level 1's tree, not the map's");
        assert_eq!(level1.digest(), level1_again.digest());
        assert!(Arc::ptr_eq(&missing, &default), "no entry: the engine's default tree, in use already");
    }

    use super::*;
    use sta_sim::Vec3 as SimVec3;

    /// A planet's `overlaySod` model hangs on the planet's body, so the sight gate's hiding and the body's removal
    /// reach it. Its sprite keeps the table's size whatever `ScaleSOD` says, and it adds nothing to click on.
    #[test]
    fn a_planets_overlay_model_hangs_on_its_body() {
        use bevy::ecs::world::CommandQueue;
        use sta_assets::a2fmt::Matrix34;
        use sta_assets::model::{Node, NodeKind, SourceFormat};
        let table = sta_assets::a2fmt::spr::SpriteTable::parse(
            b"sprite_table\n@reference=64\n@tmaterial=additive\nglow tex 0 0 64 64\n@sprite_node halo glow const (100,80) (0,0.5,1) billboard\n",
        );
        let node = Node { name: "halo".into(), parent: None, children: vec![], transform: Matrix34::IDENTITY, kind: NodeKind::Sprite };
        let model = Model { format: SourceFormat::Sod, version: 1.93, materials: vec![], nodes: vec![node], channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None };
        let odf = sta_odf::resolve("p.odf", &mut |_| Some("classLabel = \"planet\"\nScaleSOD = 3\n".into())).unwrap();
        let vfs = sta_vfs::Vfs::default();
        let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
        let mut cache = TextureCache::default();
        let mut world = World::new();
        let body = world.spawn((Transform::IDENTITY, Visibility::default())).id();
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut ctx = SpawnCtx {
                commands: &mut commands,
                meshes: &mut meshes,
                materials: &mut materials,
                textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                team: Color::WHITE,
                borg: false,
                sprites: &table,
                damage: crate::render::model_scene::DamageNodes::LeftOut,
                normal_maps: false,
                parts: None,
                model_key: String::new(),
                unlit: false,
                scale: 3.0,
                diffuse_tint: false,
            };
            spawn_planet_overlay(&mut ctx, &model, "halo.sod".into(), body, &odf);
        }
        queue.apply(&mut world);
        let mut sprites = world.query_filtered::<(Entity, &Transform), With<crate::render::sprites::SpriteFx>>();
        let (sprite, pose) = sprites.single(&world).expect("the glow's sprite");
        assert_eq!(pose.scale, Vec3::new(200.0, 160.0, 1.0));
        let mut up = sprite;
        let mut dimmed = false;
        while let Some(parent) = world.get::<ChildOf>(up).map(ChildOf::parent) {
            up = parent;
            dimmed |= world.get::<crate::render::fog_objects::DimWithPlanet>(up).is_some();
        }
        assert!(dimmed && up == body);
        assert!(world.query::<&SelectRadius>().iter(&world).next().is_none());
        assert!(world.query::<&crate::render::overlays::ModelBounds>().iter(&world).next().is_none());
        world.despawn(body);
        assert!(world.get_entity(sprite).is_err());
    }

    /// A match starts without the debug overlay; F11 switches it on and off.
    #[test]
    fn f11_switches_the_debug_overlay_of_a_match() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<DebugOverlay>()
            .insert_resource(crate::game::SkirmishCfg { seat: 0, opponent: crate::app::Opponent::Idle, race: None, opponent_race: None })
            .add_systems(Update, hud_toggle);
        app.update();
        assert!(!app.world().resource::<DebugOverlay>().0);
        for on in [true, false] {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F11);
            app.update();
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset(KeyCode::F11);
            app.update();
            assert_eq!(app.world().resource::<DebugOverlay>().0, on);
        }
    }

    #[test]
    fn the_eye_stays_within_the_cfgs_overview_heights() {
        let cfg = sta_assets::cfg_h::CfgH::parse("float OVERVIEW_MAX_HEIGHT = 700.0;\nfloat OVERVIEW_MIN_HEIGHT = 100.0;\n");
        let mut limits = CameraLimits::from_cfg(Some(&cfg));
        limits.max_dist = 10_000.0;
        let pitch = std::f32::consts::FRAC_PI_6; // sin = 0.5
        assert!((limits.clamp_dist(5_000.0, pitch, 0.0) - 1_400.0).abs() < 0.5, "700 high at most");
        assert!((limits.clamp_dist(60.0, pitch, 0.0) - 200.0).abs() < 0.5, "100 high at least");
        assert_eq!(limits.clamp_dist(800.0, pitch, 0.0), 800.0);
        // A look point raised by 100 leaves 600 above it.
        assert!((limits.clamp_dist(5_000.0, pitch, 100.0) - 1_200.0).abs() < 0.5);
        // No keys: the old limits (50 .. the map's size).
        let mut plain = CameraLimits::from_cfg(None);
        plain.max_dist = 3_000.0;
        assert_eq!(plain.clamp_dist(5_000.0, pitch, 0.0), 3_000.0);
        assert_eq!(plain.clamp_dist(10.0, pitch, 0.0), 50.0);
    }

    /// The map view's step that publishes the map's own team colours: inserted for a map with a table and
    /// no skirmish, removed for a skirmish, a map without a table, and the next map.
    #[test]
    fn the_map_view_inserts_and_removes_the_map_team_colours() {
        use crate::shared::team_colours::MapTeamColours;
        #[derive(Resource)]
        struct Step(sta_bzn::Map, bool);
        fn run(mut commands: Commands, step: Res<Step>) {
            set_map_team_colours(&mut commands, &step.0, step.1);
        }
        let with = sta_bzn::Map { team_colours: vec![[0, 0], [2, 3]], ..Default::default() };
        let mut app = App::new();
        app.add_systems(Update, run);
        let go = |app: &mut App, map: &sta_bzn::Map, skirmish: bool| {
            app.insert_resource(Step(map.clone(), skirmish));
            app.update();
            app.world().get_resource::<MapTeamColours>().cloned()
        };
        assert_eq!(go(&mut app, &with, false), Some(MapTeamColours(vec![[0, 0], [2, 3]])));
        assert_eq!(go(&mut app, &with, true), None, "a skirmish's own set-up wins");
        assert!(go(&mut app, &with, false).is_some());
        assert_eq!(go(&mut app, &sta_bzn::Map::default(), false), None, "the next map has no table");
    }

    #[test]
    fn fps_text_follows_saved_visibility_and_defaults_hidden() {
        let mut app = App::new();
        app.init_resource::<bevy::diagnostic::DiagnosticsStore>()
            .add_systems(Update, fps);
        let entity = app.world_mut().spawn((FpsText, Text::new("pending"), Visibility::Inherited)).id();
        app.update();
        assert_eq!(*app.world().get::<Visibility>(entity).unwrap(), Visibility::Hidden);
        assert_eq!(app.world().get::<Text>(entity).unwrap().0, "pending");

        let settings = crate::shared::settings::Settings { show_fps: true, ..Default::default() };
        app.insert_resource(settings);
        app.update();
        assert_eq!(*app.world().get::<Visibility>(entity).unwrap(), Visibility::Inherited);
        assert_eq!(app.world().get::<Text>(entity).unwrap().0, "0 fps");

        app.world_mut().resource_mut::<crate::shared::settings::Settings>().show_fps = false;
        app.update();
        assert_eq!(*app.world().get::<Visibility>(entity).unwrap(), Visibility::Hidden);
    }

    #[test]
    fn the_mission_start_camera_follows_the_cfg_parabola() {
        // An authored cfg with A1's values: height 450, focus 200, combat plane 10..67.
        let cfg = sta_assets::cfg_h::CfgH::parse("float OVERVIEW_INIT_HEIGHT = 450.0;\nfloat OVERVIEW_PARABOLA_FOCUS = 200.0;\nfloat OVERVIEW_INIT_ROTATION = 0.0;\nfloat SHIP_COMBAT_FLOOR = 10.0;\nfloat SHIP_COMBAT_CEILING = 67.0;\n");
        let s = StartCamera::from_cfg(Some(&cfg));
        assert_eq!(s, StartCamera { height: 450.0, focus: 200.0, rotation: 0.0, look_y: 38.5 });
        let p = s.pose(1000.0, 2000.0);
        // Looks at (1000, 38.5, 2000) from 300 units back in -z (game), i.e. +z in Bevy.
        assert!(p.focus.distance(Vec3::new(1000.0, 38.5, -2000.0)) < 1e-3, "{:?}", p.focus);
        let eye = crate::shared::camera::camera_translation(&p);
        assert!(eye.distance(Vec3::new(1000.0, 450.0, -1700.0)) < 1e-2, "{eye:?}");
        assert!((p.dist - 509.4).abs() < 0.5, "{}", p.dist);
        assert!((p.pitch.to_degrees() - 53.9).abs() < 0.1, "{}", p.pitch.to_degrees());
        // No cfg: the executables' compiled defaults.
        assert_eq!(StartCamera::from_cfg(None), StartCamera::default());
    }

    #[test]
    fn the_info_panel_names_the_played_race() {
        let played = race_field("federation", Some("borg"));
        assert_eq!(played, "race borg");
        assert!(!played.contains("federation"));
        assert_eq!(race_field("federation", None), "race federation (map default)");
    }

    /// The info text (left) and the notices (centre) never share a column, at any
    /// screen width a match runs at.
    #[test]
    fn the_notices_clear_the_info_text() {
        for w in [800.0_f32, 1280.0, 1920.0, 3440.0] {
            let info_right = 12.0 + w * HUD_TEXT_WIDTH_PCT / 100.0;
            let notice_left = crate::ui::notices::notice_span(w).0;
            assert!(info_right <= notice_left, "{w}: info ends at {info_right}, notices start at {notice_left}");
        }
    }

    /// A planet or resource node the map draws without a mesh of its own gets a pick body from
    /// its definition; scenery does not.
    #[test]
    fn a_wormhole_with_a_radius_has_a_pick_body() {
        let mut gate = sta_content::UnitDef::new("gate", "wormhole_obj");
        assert_eq!(ghost_pick_radius(&gate), None, "no radius, no body");
        gate.radius = Fixed::from_int(60);
        assert_eq!(ghost_pick_radius(&gate), Some(60.0));
        gate.radius = Fixed::from_int(2);
        assert_eq!(ghost_pick_radius(&gate), Some(5.0), "never smaller than a click can hit");
        let ship = sta_content::UnitDef::new("ship", "frigate");
        assert_eq!(ghost_pick_radius(&ship), None);
    }

    #[test]
    fn ghosts_of_planets_and_resources_get_a_pick_radius() {
        let db = sta_content::fake::db();
        let get = |n: &str| db.unit(db.key(n).unwrap()).unwrap().clone();
        let mut moon = get("fx_moon");
        moon.resource = Some(0);
        moon.radius = Fixed::from_int(260);
        assert_eq!(ghost_pick_radius(&moon), Some(260.0));
        moon.radius = Fixed::from_int(2);
        assert_eq!(ghost_pick_radius(&moon), Some(5.0));
        moon.radius = Fixed::ZERO;
        assert_eq!(ghost_pick_radius(&moon), Some(FIELD_RADIUS), "a volume without model extent is picked by its field");
        let mut node = get("fx_station");
        node.radius = Fixed::from_int(30);
        assert_eq!(ghost_pick_radius(&node), None, "an ordinary unit is no ghost to pick");
        node.resource = Some(0);
        assert_eq!(ghost_pick_radius(&node), Some(30.0));
        let mut planet = get("fx_station");
        planet.radius = Fixed::from_int(130);
        planet.planet_role = Some(sta_content::PlanetRole::Producer);
        assert_eq!(ghost_pick_radius(&planet), Some(130.0));
        planet.planet_role = Some(sta_content::PlanetRole::Background);
        assert_eq!(ghost_pick_radius(&planet), None, "a backdrop planet is scenery");
    }

    #[test]
    fn model_less_colonizable_producer_uses_its_displayed_planet_radius_for_picking() {
        let mut planet = sta_content::UnitDef::new("colony_planet", "planet");
        planet.planet_role = Some(sta_content::PlanetRole::Producer);
        planet.planet_colonizable = true;
        planet.scale = Fixed::from_f64(0.5);
        assert_eq!(planet.radius, Fixed::ZERO);
        let displayed = PLANET_FALLBACK_RADIUS * 0.5;
        assert_eq!(linked_planet_pick_radius(&planet, displayed), Some(displayed));
        assert_eq!(ghost_pick_radius(&planet), Some(displayed), "a rebuilt ghost keeps the fallback radius");

        planet.planet_role = Some(sta_content::PlanetRole::Background);
        assert_eq!(linked_planet_pick_radius(&planet, displayed), None);
        assert_eq!(ghost_pick_radius(&planet), None, "background planets remain scenery");
    }

    /// A latinum nebula (no model extent) and a dilithium moon, seen from tilted cameras (the pick is a ray test, so the
    /// window shape cannot matter; the HUD's hit area is ruled out by the capture): a ray through the centre and inside the edge picks the node, one just outside
    /// does not.
    #[test]
    fn resource_nodes_are_picked_inside_their_footprint_at_any_window_shape() {
        use bevy::ecs::system::RunSystemOnce;
        let db = sta_content::fake::db();
        let get = |n: &str| db.unit(db.key(n).unwrap()).unwrap().clone();
        let mut nebula = get("fx_moon");
        nebula.resource = Some(1);
        nebula.radius = Fixed::ZERO;
        let mut moon = get("fx_moon");
        moon.resource = Some(0);
        moon.radius = Fixed::from_int(36);
        for def in [&nebula, &moon] {
            let r = ghost_pick_radius(def).expect("a resource node has a pick body");
            let mut app = App::new();
            let centre = Vec3::new(500.0, 0.0, -300.0);
            app.world_mut().spawn((crate::sim_link::SimEntity(EntityId(7)), SelectRadius(r), GlobalTransform::from(Transform::from_translation(centre))));
            for pitch in [35.0f32, 60.0, 85.0] {
                let p = pitch.to_radians();
                let eye = centre + Vec3::new(0.0, p.sin(), p.cos()) * 1500.0;
                let cam = Transform::from_translation(eye).looking_at(centre, Vec3::Y);
                let ray_to = |target: Vec3| Ray3d::new(eye, Dir3::new((target - eye).normalize()).unwrap());
                let pick = |app: &mut App, target: Vec3| {
                    let ray = ray_to(target);
                    app.world_mut().run_system_once(move |units: crate::input::select::Targetable| crate::input::select::unit_under(Vec2::ZERO, ray, &units)).unwrap()
                };
                let across = cam.rotation * Vec3::X;
                assert_eq!(pick(&mut app, centre), Some(EntityId(7)), "centre, pitch {pitch}");
                assert_eq!(pick(&mut app, centre + across * r * 0.9), Some(EntityId(7)), "near edge, pitch {pitch}");
                assert_eq!(pick(&mut app, centre + across * r * 1.3), None, "just outside, pitch {pitch}");
            }
        }
    }

    /// A freighter mining inside a nebula's field is still the thing clicked, on either side of
    /// the field's centre.
    #[test]
    fn a_ship_inside_a_resource_volume_is_picked_over_it() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        let nebula = Vec3::new(0.0, 0.0, 0.0);
        app.world_mut().spawn((crate::sim_link::SimEntity(EntityId(1)), SelectRadius(FIELD_RADIUS), GlobalTransform::from(Transform::from_translation(nebula))));
        for (i, z) in [-40.0f32, 40.0].into_iter().enumerate() {
            app.world_mut().spawn((crate::sim_link::SimEntity(EntityId(2 + i as u32)), SelectRadius(12.0), GlobalTransform::from(Transform::from_xyz(0.0, 0.0, z))));
        }
        let eye = Vec3::new(0.0, 866.0, 500.0);
        for (i, z) in [-40.0f32, 40.0].into_iter().enumerate() {
            let target = Vec3::new(0.0, 0.0, z);
            let ray = Ray3d::new(eye, Dir3::new((target - eye).normalize()).unwrap());
            let hit = app.world_mut().run_system_once(move |units: crate::input::select::Targetable| crate::input::select::unit_under(Vec2::ZERO, ray, &units)).unwrap();
            assert_eq!(hit, Some(EntityId(2 + i as u32)));
        }
    }

    /// A match's start units (owned by a seat, made by the sim) are not ghosts: the units
    /// view must draw and pick them; neutral leftovers (planets, nebulae) stay ghosts.
    #[test]
    fn a_matchs_start_units_are_not_ghosted() {
        let placed = || Placed { objects: Vec::new(), map_object: Vec::new(), left: [(EntityId(2), sta_sim::world::NEUTRAL), (EntityId(1), PlayerId(0))].into() };
        assert_eq!(placed().rest_where(|o| o == sta_sim::world::NEUTRAL), vec![EntityId(2)]);
        assert_eq!(placed().rest(), vec![EntityId(1), EntityId(2)]);
    }

    /// Each object of a map file finds the entity the sim made of it, wherever the conversion put it: an orbital
    /// station stands on its planet's ring, not where the file has it. One that missed its entity was drawn at the
    /// file's place as well, with nothing behind it. Peeking leaves the entity (RND-12), taking takes it once.
    #[test]
    fn a_station_moved_onto_its_ring_finds_its_entity() {
        let mut planet = sta_content::UnitDef::new("fx_world", "planet");
        (planet.radius, planet.build_radius, planet.can_have_orbital_station) = (Fixed::from_int(90), Fixed::from_int(125), true);
        let mut station = sta_content::UnitDef::new("fx_orbital", "p_mining");
        station.orbit_time = Some(Fixed::from_int(100));
        let content = Arc::new(ContentDb::builder().profile(sta_content::Profile::Sta2Classic).unit(planet).unit(station).build().unwrap());
        let handle = |n: i32| i32::MIN + n;
        let thing = |odf: &str, id: i32, names: Option<i32>, team: i32, x: f32| sta_bzn::MapObject {
            odf: odf.into(), entity_id: handle(id), a2_class_handle: names.map(handle), team,
            transform: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, x, 0.0, 1000.0],
            ..Default::default()
        };
        let map = sta_bzn::Map {
            version: u32::MAX,
            size: [10000.0, 1000.0, 10000.0],
            objects: vec![
                thing("fx_unknown", 1, None, 0, 500.0),
                thing("fx_orbital", 2, Some(4), 1, 1900.0),
                thing("fx_orbital", 3, Some(5), 1, 4700.0),
                thing("fx_world", 4, None, 0, 1000.0),
                thing("fx_world", 5, None, 0, 5000.0),
            ],
            ..Default::default()
        };
        let converted = MapDef::convert_bzn(&map, &content, &mut |_| None);
        let players = seats(&converted.map, Some(0), "fx");
        let setup = GameSetup { seed: 1, players, map: Arc::new(converted.map), content, options: GameOptions::default() };
        let sim = Sim::from_setup(&setup);
        let mut placed = Placed::of(&sim, &converted.placed);
        let view = sim.view();
        assert_eq!(placed.peek(0), None, "no unit definition");
        for (index, x) in [(1, 1200), (2, 4800), (3, 1000), (4, 5000)] {
            let id = placed.peek(index).unwrap_or_else(|| panic!("object {index} finds its entity"));
            assert_eq!(view.unit(id).unwrap().pos.x, Fixed::from_int(x), "object {index}");
            assert_eq!(placed.take(index), Some(id), "peeking takes nothing");
            assert_eq!(placed.take(index), None, "taken once");
        }
        assert_eq!(placed.rest(), vec![], "nothing is left to draw a second time");
    }

    /// The loader draws the class the sim gave a ship by its owner, not the one the map names.
    #[test]
    fn a_ship_whose_class_goes_with_its_owner_is_drawn_as_the_sim_has_it() {
        let ship = |odf: &str| sta_content::UnitDef::new(odf, "craft");
        let content = ContentDb::builder().profile(sta_content::Profile::Fo4).unit(ship("fx_probe")).unit(ship("fx_probe_b")).build().unwrap()
            .with_owner_suffixes(&[("fy".into(), "_b".into())]);
        let content = Arc::new(content);
        let thing = |odf: &str, team: i32| sta_bzn::MapObject { odf: odf.into(), team, ..Default::default() };
        let map = sta_bzn::Map { objects: vec![thing("fx_unknown", 2), thing("fx_probe", 1), thing("fx_probe", 2)], ..Default::default() };
        let converted = MapDef::convert_bzn(&map, &content, &mut |_| None);
        let mut players = seats(&converted.map, Some(0), "fx");
        players[1].race = "fy".into();
        let setup = GameSetup { seed: 1, players, map: Arc::new(converted.map), content: content.clone(), options: GameOptions::default() };
        let sim = Sim::from_setup(&setup);
        assert_eq!(owner_classes(&sim, &setup.map, &content, &converted.placed), HashMap::from([(2, "fx_probe_b".to_owned())]));
        let placed = Placed::of(&sim, &converted.placed);
        assert!(placed.peek(1).is_some() && placed.peek(2).is_some(), "both find their entity");
    }

    /// A map object the sim made nothing of is told from one that never was a map object: the first is not drawn,
    /// the second is scenery.
    #[test]
    fn an_object_the_sim_left_out_is_told_from_scenery() {
        let placed = Placed { objects: vec![None, None, Some(EntityId(4))], map_object: vec![false, true, true], left: [(EntityId(4), PlayerId(0))].into() };
        assert_eq!([0, 1, 2].map(|index| placed.left_out(index)), [false, true, false]);
    }

    use sta_sim::command::{Command, CommandKind, Edit, Order};
    use sta_sim::WorldSource;

    #[test]
    fn seats_cover_owners_starts_and_the_player() {
        let mut map = MapDef::empty();
        assert_eq!(seats(&map, None, "x").len(), 1);
        map.starts.push(sta_content::StartPos { slot: 3, pos: Default::default(), heading: (Fixed::ZERO, Fixed::ONE) });
        let s = seats(&map, Some(5), "x");
        assert_eq!(s.len(), 6);
        assert_eq!(s.iter().filter(|p| p.control == Control::Human).count(), 1);
        assert_eq!(s[5].control, Control::Human);
        assert_eq!(s[2].team, TeamId(2));
    }

    /// A windowed `--scene` match (docs/TESTBENCH.md "Scenes"): one idle seat per `Team=` in
    /// the scene's `[Object.*]`, the lowest playing (its race taken from its own objects'
    /// ODF, not a fallback), the scene's objects in the sim, and `skirmish: Some(Ok(_))` so
    /// it plays like a match (object linking, camera focus, capture arm all key off it).
    #[test]
    fn build_scene_sim_plays_the_scenes_lowest_team_with_its_objects_and_orders() {
        use sta_sim::WorldSource;
        let content = Arc::new(sta_content::fake::db());
        let (races, _) = sta_content::Races::load_with(&mut |_, _| None);
        let text = "[Scene]\nSeed=3\n\n\
            [Object.a]\nOdf=fx_cruiser\nTeam=2\nX=0\nY=0\nZ=0\n\n\
            [Object.b]\nOdf=fx_frigate\nTeam=1\nX=50\nY=0\nZ=0\nAttack=a\n";
        let scene = sta_bench::parse::SceneFile::parse(text).unwrap();
        let launch = crate::game::scene_launch::SceneLaunch { scene, map_name: "x".into() };
        let mut app = App::new();
        launch.install(&mut app);
        let launch = app.world().resource::<crate::game::scene_launch::SceneLaunch>();
        let side = build_scene_sim(MapDef::empty(), content, &races, launch).unwrap();

        assert_eq!(side.setup.players.len(), 2);
        let local = side.setup.players.iter().find(|p| p.control == Control::Human).expect("a local seat");
        assert_eq!(local.id, PlayerId(1), "the lowest Team= plays");
        assert_eq!(app.world().resource::<MapSeat>().0.map(PlayerId), Some(local.id), "input and HUD must own the human player’s ships");
        assert_eq!(local.race, "fx", "the local seat's race comes from its own objects' ODF");
        assert_eq!(side.setup.players.iter().find(|p| p.id == PlayerId(2)).unwrap().control, Control::Idle);
        assert_eq!(side.sim.view().units.len(), 2, "the scene's two objects are in the sim");
        assert!(matches!(side.skirmish, Some(Ok(_))), "a scene plays like a match");
    }

    /// With an install variable (docs/GATED_TESTS.md): the map
    /// view's sim side on real maps. Every BZN object the sim made a unit of finds its
    /// entity again, a ship obeys a move order, and two hostile ships fight.
    #[test]
    fn install_maps_build_a_sim_that_moves_and_fights() {
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
        let root = found.root_string();
        let m = found.mod_string();
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        let (db, index) = (Arc::new(db), Arc::new(index));
        let mut names: Vec<String> = vfs.list("bzn").into_iter().filter(|p| p.ends_with(".bzn")).collect();
        names.sort();
        let (mut maps, mut linked, mut moved) = (0, 0, 0);
        // Every map is tried; what failed is listed at the end.
        let mut failed: Vec<String> = Vec::new();
        for path in names.iter().step_by((names.len() / 8).max(1)) {
            let Some(Ok(data)) = vfs.read(path) else { continue };
            let Ok(bzn) = sta_bzn::parse(&data) else { continue };
            if bzn.objects.is_empty() {
                continue;
            }
            let name = path.trim_start_matches("bzn/").trim_end_matches(".bzn");
            let SimSide { setup, mut sim, warnings, placed: converted, .. } = build_sim(&bzn, name, &db, &index, &vfs, Some(0), None);
            let mut placed = Placed::of(&sim, &converted);
            let wanted = converted.iter().flatten().count();
            let missed: Vec<&str> = (0..bzn.objects.len()).filter(|&i| converted[i].is_some() && placed.take(i).is_none()).map(|i| bzn.objects[i].odf.as_str()).collect();
            let units = sim.view().units.len();
            println!("{path}: {units} sim units, {}/{wanted} objects linked, {} unlinked, {} seats, {} warnings", wanted - missed.len(), placed.rest().len(), setup.players.len(), warnings.len());
            linked += wanted;
            if !missed.is_empty() {
                failed.push(format!("{path}: placed objects without an entity: {missed:?}"));
            }
            maps += 1;

            // A seat's ship moves when told to (the bench speaks for any seat). Not an unowned one: a match takes the
            // traders of a map without a trading station out of play (`sta_sim::ferengi`).
            let view = sim.view();
            let ship = view.units.iter().find(|u| {
                u.owner.is_player() && u.hull[0] > Fixed::ZERO && u.crew.is_none_or(|crew| crew[0] >= Fixed::ONE)
                    && db.unit(u.def).is_some_and(sta_sim::world::EntityKind::orderable_def)
            });
            if let Some(ship) = ship {
                let (min, max) = setup.map.bounds;
                let forward = if ship.pos.x <= (min.x + max.x) / Fixed::from_int(2) { 1 } else { -1 };
                let x = (ship.pos.x + Fixed::from_int(forward * 2000)).max(min.x).min(max.x);
                let to = SimVec3 { x, ..ship.pos };
                let cmd = Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Order(Order::Move { units: vec![ship.id], to, queue: false, mode: None }) };
                let start = ship.pos;
                let out = sim.step(&[cmd]);
                if out.events.iter().any(|event| matches!(event, sta_sim::SimEvent::Rejected { .. })) {
                    failed.push(format!("{path}: the move of {:?} was rejected", db.name(ship.def)));
                    continue;
                }
                let mut v = out.view;
                for _ in 0..300 {
                    v = sim.step(&[]).view;
                }
                match v.unit(ship.id).map(|now| now.pos) {
                    None => failed.push(format!("{path}: {:?} is gone after its move order", db.name(ship.def))),
                    Some(now) if now == start => failed.push(format!("{path}: {:?} did not move", db.name(ship.def))),
                    Some(_) => moved += 1,
                }
            }
        }

        // Two armed ships of different seats, in range, shoot.
        // "Armed" means a weapon that can hurt at a distance and fires within the window: mods
        // carry script-hook units (FO4's 8472active) whose only hardpoint is a dummy weapon
        // with a one-unit range and a refire of about a day, which never shoots by design.
        let armed: Vec<_> = db
            .units()
            .filter(|u| u.movement.max_speed > Fixed::ZERO && u.hull > Fixed::ZERO)
            .filter(|u| {
                u.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key)).any(|w| w.damage > Fixed::ZERO && w.range >= Fixed::from_int(50) && w.refire <= 450)
            })
            .collect();
        let a = armed.first().expect("an armed ship");
        let reach = a.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key)).map(|w| w.range).max().unwrap_or(Fixed::ZERO);
        let gap = (reach.to_f32() / 2.0).clamp(10.0, 300.0) as i32;
        let setup = GameSetup {
            seed: 3,
            map: Arc::new(MapDef::empty()),
            content: db.clone(),
            players: vec![
                PlayerSetup { id: PlayerId(0), team: TeamId(0), race: String::new(), control: Control::Human },
                PlayerSetup { id: PlayerId(1), team: TeamId(1), race: String::new(), control: Control::Idle },
            ],
            options: GameOptions::default(),
        };
        let mut sim = Sim::from_setup(&setup);
        let at = |x: i32| SimVec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO };
        let spawn = |seq, player, x| Command {
            player: PlayerId::BENCH,
            seq,
            kind: CommandKind::Edit(Edit::Spawn { odf: a.key, player: PlayerId(player), pos: at(x), heading: (Fixed::ONE, Fixed::ZERO) }),
        };
        let mut v = sim.step(&[spawn(0, 0, 0), spawn(1, 1, gap)]).view;
        let (first, second) = (v.units[0].id, v.units[1].id);
        let attack = |seq, by, target| Command { player: PlayerId::BENCH, seq, kind: CommandKind::Order(Order::Attack { units: vec![by], target }) };
        v = sim.step(&[attack(2, first, second), attack(3, second, first)]).view;
        let mut hits = 0;
        for _ in 0..900 {
            let out = sim.step(&[]);
            hits += out.events.iter().filter(|e| matches!(e, sta_sim::SimEvent::Hit { .. })).count();
            v = out.view;
        }
        println!("{}: {hits} hits in 30 s, units left {}", a.odf, v.units.len());
        if hits == 0 {
            failed.push(format!("{}: armed ships in range do not hit each other", a.odf));
        }
        assert!(failed.is_empty(), "{} failed:\n{}", failed.len(), failed.join("\n"));
        println!("{maps} maps, a ship moved on {moved}");
        assert!(maps > 0 && linked > 0, "no map with units to test on");
        if moved == 0 {
            // A mod with multiplayer maps alone may place no seat's ship.
            println!("SKIP: no sampled map has a seat's ship to move (the links and the fight were checked)");
        }
    }

    /// With an install variable (docs/GATED_TESTS.md): every mobile builder in the
    /// install deploys a structure at a site abeam of it, however wide its turning circle.
    #[test]
    fn install_construction_ships_deploy_at_a_site_abeam() {
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
        let root = found.root_string();
        let m = found.mod_string();
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        let db = Arc::new(db);
        let mut tried = 0;
        for b in db.units().filter(|u| sta_sim::world::EntityKind::orderable_def(u) && u.movement.turn_omega > Fixed::ZERO) {
            let Some(what) = b.build.list.iter().find(|r| db.unit(r.key).is_some_and(|d| {
                sta_sim::world::EntityKind::build_requires_site(b, d) && d.build.ticks > 0
            })) else { continue };
            let setup = GameSetup {
                seed: 5,
                map: Arc::new(MapDef::empty()),
                content: db.clone(),
                players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: String::new(), control: Control::Human }],
                options: GameOptions::default(),
            };
            let mut sim = Sim::from_setup(&setup);
            let f = Fixed::from_int;
            let spawn = Command {
                player: PlayerId::BENCH,
                seq: 0,
                kind: CommandKind::Edit(Edit::Spawn { odf: b.key, player: PlayerId(0), pos: SimVec3 { x: f(0), y: f(0), z: f(0) }, heading: (f(0), f(1)) }),
            };
            let id = sim.step(&[spawn]).view.units[0].id;
            let rich = |r: u32| Command { player: PlayerId::BENCH, seq: 1 + r, kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), r as u8, f(100_000))) };
            sim.step(&[rich(0), rich(1), rich(2), rich(3)]);
            let site = SimVec3 { x: f(400), y: f(0), z: f(0) };
            let order = Command { player: PlayerId::BENCH, seq: 9, kind: CommandKind::Order(Order::Build { builder: id, what: what.key, at: Some(site) }) };
            let first = sim.step(&[order]).events;
            if let Some(r) = first.iter().find(|e| matches!(e, sta_sim::SimEvent::Rejected { .. })) {
                println!("{}: {r:?}, skipped", b.odf);
                continue;
            }
            let mut started = first.iter().any(|e| matches!(e, sta_sim::SimEvent::BuildStarted { .. }));
            for _ in 0..3000 {
                if started {
                    break;
                }
                started = sim.step(&[]).events.iter().any(|e| matches!(e, sta_sim::SimEvent::BuildStarted { .. }));
            }
            println!("{}: reach {:?}, deploys {} -> {started}", b.odf, sta_sim::production::deploy_reach(&b.movement, sta_sim::kinematics::Model::for_content(&db)).to_f32(), what.odf);
            assert!(started, "{}: never deployed {}", b.odf, what.odf);
            tried += 1;
        }
        println!("{tried} builders tried");
    }
}

#[cfg(test)]
mod sight_gate_tests {
    use super::*;
    use crate::render::fog_objects::{FogRegions, SightGate};
    use sta_content::{MapDef, Region, RegionKind, RegionShape};

    fn object(x: f32, z: f32) -> sta_bzn::MapObject {
        let mut o = sta_bzn::MapObject::default();
        o.transform[9] = x;
        o.transform[11] = z;
        o
    }

    fn regions() -> FogRegions {
        let v = |x: i32, z: i32| sta_sim::Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) };
        let mut map = MapDef::empty();
        map.regions.push(Region { kind: RegionKind::Nebula, odf: "n".into(), shape: RegionShape::Sphere { centre: v(100, 200), radius: Fixed::from_int(300) } });
        map.regions.push(Region { kind: RegionKind::AsteroidField, odf: "f".into(), shape: RegionShape::Sphere { centre: v(-500, 50), radius: Fixed::from_int(150) } });
        FogRegions::of_map(&map)
    }

    /// #1145: the map's cameras. The background camera (a child of the main camera, drawn first with its own depth)
    /// draws the background, the ground layers and the grid; the scene camera draws the default layer and the
    /// overlay layer over its picture and never the ground layers.
    #[test]
    fn the_map_cameras_pin_the_layers_and_the_order_of_the_ground_layers() {
        use crate::render::action_camera::{GRID_LAYER, GROUND_LAYER, OVERLAY_LAYER};
        use bevy::camera::visibility::RenderLayers;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_systems(Startup, setup);
        app.update();
        let w = app.world_mut();
        let (scene_e, scene, scene_layers) = {
            let mut q = w.query_filtered::<(Entity, &Camera, &RenderLayers), (With<Camera3d>, Without<BackgroundCamera>)>();
            let (e, c, l) = q.iter(w).next().expect("the scene camera");
            (e, (c.order, c.clear_color), l.clone())
        };
        let (bg_order, bg_layers, bg_parent) = {
            let mut q = w.query_filtered::<(&Camera, &RenderLayers, &ChildOf), With<BackgroundCamera>>();
            let (c, l, p) = q.iter(w).next().expect("the background camera");
            (c.order, l.clone(), p.parent())
        };
        assert_eq!(scene.0, 1);
        assert!(matches!(scene.1, ClearColorConfig::None), "the scene camera draws over the background's picture");
        assert_eq!(scene_layers, RenderLayers::from_layers(&[0, OVERLAY_LAYER]));
        assert!(!scene_layers.intersects(&RenderLayers::from_layers(&[GROUND_LAYER, GRID_LAYER])), "the scene camera never draws the ground layers");
        assert_eq!(bg_order, 0, "the background camera is drawn first");
        assert_eq!(bg_layers, RenderLayers::from_layers(&[BACKGROUND_LAYER, BACKDROP_LAYER, GROUND_LAYER, GRID_LAYER]));
        assert_eq!(bg_parent, scene_e, "it follows the main camera");
    }

    /// #1146: what spins or turns under a gate stands still while the gate is out of sight, and goes on after.
    #[test]
    fn spin_pauses_under_a_gate_out_of_sight_and_resumes_in_sight() {
        use crate::render::fog_objects::OutOfSight;
        use crate::render::spin::SpinPaused;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_systems(Update, pause_spin);
        let gate = app.world_mut().spawn((Transform::IDENTITY, Visibility::Inherited)).id();
        let keys = crate::render::asteroid_field::FieldKeys { radius: 100.0, orbiting_speed: 1.0, spacing: 50.0, rotation_speed: 0.2 };
        let rocks = || RockMotion { layout: crate::render::asteroid_field::RockField::new(keys, &[], || 0.5), rocks: Vec::new(), tick: None };
        let turn = || crate::render::spin::Turn { base: Quat::IDENTITY, axis: Vec3::Y, rate: 1.0 };
        let field = app.world_mut().spawn((rocks(), Transform::IDENTITY, ChildOf(gate))).id();
        let rock = app.world_mut().spawn((turn(), Transform::IDENTITY, ChildOf(field))).id();
        let other = app.world_mut().spawn((turn(), Transform::IDENTITY)).id();
        app.update();
        assert!(app.world().get::<SpinPaused>(rock).is_none());
        app.world_mut().entity_mut(gate).insert(OutOfSight);
        app.update();
        app.update();
        assert!(app.world().get::<SpinPaused>(field).is_some() && app.world().get::<SpinPaused>(rock).is_some(), "all that spins under the gate stands still");
        assert!(app.world().get::<SpinPaused>(other).is_none(), "what is not under it goes on");
        app.world_mut().entity_mut(gate).remove::<OutOfSight>();
        app.update();
        app.update();
        assert!(app.world().get::<SpinPaused>(field).is_none() && app.world().get::<SpinPaused>(rock).is_none());
    }

    /// The three kinds are spawned under a gate that does not move them; an object with a region of the map is
    /// gated by it, a planet by its footprint, and a nebula or field the map declares no region for gets a region of
    /// its own (decided by its footprint, not shown early).
    #[test]
    fn gates_keep_the_world_transform_and_an_object_without_a_region_gets_one() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::transform::TransformPlugin));
        let root = app.world_mut().spawn((MapRoot, Transform::IDENTITY, Visibility::default())).id();
        let mut regions = regions();
        let mut made = Vec::new();
        {
            let mut commands = app.world_mut().commands();
            made.push(sight_gate(&mut commands, root, &mut regions, Some(RegionKind::Nebula), &object(100.0, 200.0), 300.0, false));
            made.push(sight_gate(&mut commands, root, &mut regions, Some(RegionKind::AsteroidField), &object(-500.0, 50.0), 150.0, false));
            made.push(sight_gate(&mut commands, root, &mut regions, None, &object(7.0, 8.0), 60.0, true));
            // No region at this place, whatever the kind: one is made.
            made.push(sight_gate(&mut commands, root, &mut regions, Some(RegionKind::Nebula), &object(4000.0, 4000.0), 300.0, false));
            made.push(sight_gate(&mut commands, root, &mut regions, Some(RegionKind::AsteroidField), &object(100.0, 200.0), 300.0, false));
        }
        app.world_mut().flush();
        let gate = |i: usize| *app.world().get::<SightGate>(made[i]).unwrap();
        assert_eq!(gate(0).region, Some(0));
        assert_eq!(gate(1).region, Some(1));
        assert_eq!((gate(2).region, gate(2).pos, gate(2).radius), (None, Vec2::new(7.0, 8.0), 60.0));
        assert_eq!((gate(3).region, gate(4).region), (Some(2), Some(3)), "regions made for the two with none");
        assert_eq!(regions.0.len(), 4);
        assert_eq!((regions.0[2].centre, regions.0[2].radius, regions.0[2].kind), (Vec2::new(4000.0, 4000.0), 300.0, RegionKind::Nebula));
        assert_eq!(app.world().get::<Visibility>(made[2]), Some(&Visibility::Hidden), "a gate can start hidden");
        // An object under a gate has the world transform it had under the root.
        let place = Transform::from_xyz(100.0, 0.0, -200.0).with_rotation(Quat::from_rotation_y(0.7));
        let under_root = app.world_mut().spawn((place, ChildOf(root))).id();
        let under_gate = app.world_mut().spawn((place, ChildOf(made[0]))).id();
        app.update();
        assert_eq!(app.world().get::<GlobalTransform>(under_gate).unwrap(), app.world().get::<GlobalTransform>(under_root).unwrap());
        assert_eq!(app.world().get::<Transform>(made[0]), Some(&Transform::IDENTITY));
        assert_eq!(app.world().get::<Visibility>(made[0]), Some(&Visibility::Inherited), "the object's own visibility is untouched");
    }
}

#[cfg(test)]
mod scroll_speed_tests {
    use super::*;
    use crate::shared::camera_speed::CameraSpeed;
    use crate::shared::settings::Settings;

    /// How far an arrow key scrolls in one frame.
    fn scrolled(speed: Option<CameraSpeed>, percent: f32) -> f32 {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(50)))
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(CameraLimits::from_cfg(None))
            .insert_resource(FocusBounds { lo: Vec3::splat(-1e6), hi: Vec3::splat(1e6) })
            .insert_resource(Settings { keyboard_scroll_speed: Some(percent), ..default() })
            .insert_resource(MapSeat(Some(0)))
            .add_systems(Update, pan_keys);
        if let Some(speed) = speed {
            app.insert_resource(speed);
        }
        let orbit = Orbit { focus: Vec3::ZERO, yaw: 0.0, pitch: 0.7, dist: 1000.0, home: (Vec3::ZERO, 1000.0) };
        let cam = app.world_mut().spawn((orbit, Transform::default())).id();
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ArrowRight);
        let before = app.world().get::<Orbit>(cam).unwrap().focus.x;
        app.update();
        app.world().get::<Orbit>(cam).unwrap().focus.x - before
    }

    #[test]
    fn the_mods_factor_and_the_players_setting_multiply() {
        let own = scrolled(None, 50.0);
        assert!(own > 0.0);
        assert_eq!(scrolled(Some(CameraSpeed::default()), 50.0), own);
        let twice = CameraSpeed { keys: 2.0, ..default() };
        assert!((scrolled(Some(twice), 50.0) - 2.0 * own).abs() < 1e-3);
        assert!((scrolled(Some(twice), 100.0) - 3.0 * own).abs() < 1e-3);
    }
}
