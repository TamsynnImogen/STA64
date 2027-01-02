//! The map grid (#1033): a fine line grid over the map's plane.
//!
//! Rule STA64 follows (grades: read from the executable, static, unless said otherwise; the
//! per-install defaults: read from data; that a line adds the same dim colour over every
//! background, is one device pixel wide, does not fade with distance and is drawn under units: measured
//! on one install):
//! - One line every [`GRID_SIZE`] world units along each axis across the map rectangle, counted from the
//!   map's low corner, so a map whose extent is not a multiple of the cell stops short of the far edge.
//!   The plane is the map's ground plane (height 0).
//! - The lines are added to the picture in a dim constant colour per game ([`grid_colour`]): additive, depth tested,
//!   no depth write, one device pixel wide at any zoom, no fade. The grid is drawn under the scene on
//!   [`GRID_LAYER`] by the map's background camera, after the background and before the fog and shroud
//!   layers, which sort after it and cover it (#1145: every object covers it. The original draws build
//!   footprints, the grid, the fog and the shroud, in that order, before every object, and tests and writes
//!   depth for the grid: read from the executable, static). Here the lines are depth tested against the
//!   background camera's own depth and write none: nothing is drawn after them in that camera, so a write
//!   would change nothing, and the scene is not tested against them (it has its own depth).
//! - Per view the grid is shown or not by a mode, 0 grid only, 1 grid with height bars, 2 none. The first
//!   value comes from the mounted `RTS_CFG.h` (`cfgSTRATEGIC_GRID_RENDER` for the original's normal
//!   view, `cfgTACTICAL_GRID_RENDER` for its tactical view), read from data; the grid-toggle action
//!   cycles 0, 1, 2 for the current view. A cfg without a view's key leaves that view at 0, so its grid shows
//!   ([`missing_mode`]). Armada I has one switch in place of the modes ([`one_switch`]): shown from the start, no cfg
//!   entry read, the same lines, spacing, colour and plane. A definition that declares "none" shows no grid until toggled
//!   (ADR 0004 D9: the typed rule comes from the legacy cfg, no new rules file; the keys are client-only
//!   and not part of the resolved sim rules of D10).
//! - The cell size and the colour are not cfg keys: code constants, so a mod cannot change them.
//!
//! The line is drawn by the hardware as one device pixel; under multisampling it can resolve wider and
//! dimmer (measured by the GPU frame test, not tuned).
//!
//! The height bars of mode 1 are STA64's own
//! strategic-view bars (drawn by `render::strategic` whenever that view is active), so mode 1 draws
//! the grid as mode 0 does. The key binding is STA64's own, interim (Alt+G); STA64 does not read an input map
//! for it. Armada I's mission call `GridVisible` sets whether the grid is drawn (`script_grid`); the Armada II
//! family's does nothing (read from the executable, static).
//!
//! One mesh: a line list rebuilt only when the map bounds change, one entity, one draw.
//! Both looks draw it the same way; a look's post chain (tone mapping, bloom) may change the dim colour
//! on screen and is not tuned here.

use crate::app::GameSet;
use crate::shared::keys::{Action, KeyBindings};
use crate::render::fog::FogBounds;
use bevy::asset::{AssetPath, RenderAssetUsages, embedded_asset};
use bevy::camera::visibility::RenderLayers;
use bevy::mesh::{MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use sta_content::Profile;

/// World units between two lines (read from the executable, static; no data key).
pub const GRID_SIZE: f32 = 100.0;
/// The lines' colour, added in framebuffer terms (read from the executable, static; no data key).
pub const GRID_COLOUR: [f32; 3] = [0.149, 0.128, 0.0];
/// The Fleet Operations games' line colour, added the same way (read from the hooks, static; no data key).
pub const FLEET_OPS_GRID_COLOUR: [f32; 3] = [0.0, 0.1, 0.2];
/// The material's sort bias: below the fog layers' (`render::fog`) and above any distance in a map, so the grid
/// draws after the background's blended things and before the fog.
pub const GRID_SORT: f32 = 5.0e5;
/// `RTS_CFG.h` key of the original's normal view's initial mode (read from data).
pub const STRATEGIC_KEY: &str = "cfgSTRATEGIC_GRID_RENDER";
/// `RTS_CFG.h` key of the original's tactical view's initial mode (read from data).
pub const TACTICAL_KEY: &str = "cfgTACTICAL_GRID_RENDER";

/// What a view draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GridMode {
    /// 0: the grid.
    Grid,
    /// 1: the grid and height bars (interim: as `Grid`, see the module docs).
    GridAndBars,
    /// 2: nothing.
    #[default]
    None,
}

impl GridMode {
    /// A cfg value; anything outside 0..=2 is "none".
    pub fn from_value(v: i64) -> GridMode {
        match v {
            0 => GridMode::Grid,
            1 => GridMode::GridAndBars,
            _ => GridMode::None,
        }
    }

    /// The next mode of the toggle: 0, 1, 2, 0.
    pub fn next(self) -> GridMode {
        match self {
            GridMode::Grid => GridMode::GridAndBars,
            GridMode::GridAndBars => GridMode::None,
            GridMode::None => GridMode::Grid,
        }
    }

    pub fn shown(self) -> bool {
        self != GridMode::None
    }
}

/// The lines' colour in each game.
pub fn grid_colour(profile: Profile) -> [f32; 3] {
    match profile {
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => FLEET_OPS_GRID_COLOUR,
        // Both games set the same colour (read from the executables, static).
        Profile::Sta2Classic | Profile::Sta1Classic => GRID_COLOUR,
        // STA64's own choice.
        Profile::Native => GRID_COLOUR,
    }
}

/// The mode of a view whose key the cfg lacks.
pub fn missing_mode(profile: Profile) -> GridMode {
    match profile {
        // The mode stays at its zero start (read from the executable, static).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => GridMode::Grid,
        // The grid starts shown ([`one_switch`]).
        Profile::Sta1Classic => GridMode::Grid,
        // STA64's own choice.
        Profile::Native => GridMode::None,
    }
}

/// Whether the game has one switch for the grid, shown or hidden, in place of a mode per view: it starts shown whatever
/// `RTS_CFG.h` says, and the toggle and the mission call flip or set it for every view.
pub fn one_switch(profile: Profile) -> bool {
    match profile {
        // One flag that starts set; only the toggle, the mission call and the drawing touch it, and no cfg entry is read
        // for it. Lines, spacing, colour and height are stock Armada II's (read from the executable, static).
        Profile::Sta1Classic => true,
        // A mode per view, started from the two cfg entries (read from the executable, static).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
        // STA64's own choice: as the Armada II family.
        Profile::Native => false,
    }
}

/// The mode of each of the original's views.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GridModes {
    /// The normal RTS view: STA64's orbit camera.
    pub rts: GridMode,
    /// The tactical camera's grid mode.
    pub tactical: GridMode,
}

impl GridModes {
    /// The cfg's modes; a view without a key takes the game's [`missing_mode`], and so does every view of a game with
    /// [`one_switch`].
    pub fn from_cfg(profile: Profile, cfg: Option<&sta_assets::cfg_h::CfgH>) -> GridModes {
        let cfg = cfg.filter(|_| !one_switch(profile));
        let read = |k: &str| cfg.and_then(|c| c.i64(k)).map_or(missing_mode(profile), GridMode::from_value);
        GridModes { rts: read(STRATEGIC_KEY), tactical: read(TACTICAL_KEY) }
    }

    /// Show or hide the grid in both views; a view that shows it already keeps its mode.
    fn set_shown(&mut self, shown: bool) {
        for mode in [&mut self.rts, &mut self.tactical] {
            if mode.shown() != shown {
                *mode = if shown { GridMode::Grid } else { GridMode::None };
            }
        }
    }
}

/// Line positions along one axis from `lo` to `hi`: `ftol((hi - lo) / cell) + 1` of them, each a cell after the
/// last from `lo`.
pub fn line_positions(lo: f32, hi: f32) -> Vec<f32> {
    let n = ((hi - lo) / GRID_SIZE).max(0.0) as usize + 1;
    (0..n).map(|i| lo + i as f32 * GRID_SIZE).collect()
}

/// The line list for a map rectangle (sim `x`, `z`; render space mirrors Z), as vertex pairs.
pub fn grid_vertices(min: Vec2, max: Vec2) -> Vec<[f32; 3]> {
    let (xs, zs) = (line_positions(min.x, max.x), line_positions(min.y, max.y));
    let mut v = Vec::with_capacity((xs.len() + zs.len()) * 2);
    for x in xs {
        v.push([x, 0.0, -min.y]);
        v.push([x, 0.0, -max.y]);
    }
    for z in zs {
        v.push([min.x, 0.0, -z]);
        v.push([max.x, 0.0, -z]);
    }
    v
}

fn grid_mesh(b: &FogBounds) -> Mesh {
    let v = grid_vertices(b.min, b.max);
    let n = v.len();
    Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, v)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
}

/// The lines' material: a constant colour, added. A material of its own (and not `StandardMaterial`) because the
/// sort bias that puts the grid before the fog layers would be a GPU depth bias there, which line lists refuse.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct GridMaterial {
    #[uniform(0)]
    pub colour: LinearRgba,
}

impl Material for GridMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(AssetPath::parse("embedded://sta64_render/render/map_grid.wesl").into_owned())
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
    /// Sort only: the grid is the first of the ground layers.
    fn depth_bias(&self) -> f32 {
        GRID_SORT
    }
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        crate::render::stored_blend::specialize(descriptor, key.mesh_key);
        Ok(())
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

/// Register the material and its shader (a render app is needed; the pure tests have none).
pub fn add_material(app: &mut App) {
    embedded_asset!(app, "map_grid.wesl");
    app.add_plugins(MaterialPlugin::<GridMaterial>::default());
}

/// The grid's one entity; `bounds` is what its mesh was built for, `colour` its material, `builds` how many times a
/// mesh was built.
#[derive(Component, Debug)]
pub struct MapGrid {
    pub bounds: (Vec2, Vec2),
    pub colour: [f32; 3],
    pub builds: u32,
}

/// Cycle the current view's mode on the grid-toggle chord (the reveal modifier and the grid key); in a game with
/// [`one_switch`], show or hide the grid in every view. Not run while a
/// cutscene runs (the grid is hidden then; see `update`), so the key does not change the mode unseen.
fn toggle(
    mut modes: ResMut<GridModes>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    bindings: Res<KeyBindings>,
    tactical: Option<Res<crate::shared::camera::TacticalView>>,
    content: Option<Res<crate::sim_link::ContentRes>>,
) {
    let Some(keys) = keys else { return };
    if bindings.pressed(Action::RevealModifier, &keys) && bindings.just_pressed(Action::GridToggle, &keys) {
        if content.is_some_and(|c| one_switch(c.0.profile())) {
            let shown = modes.rts.shown();
            modes.set_shown(!shown);
            return;
        }
        let mode = if tactical.as_ref().is_some_and(|view| view.is_active()) { &mut modes.tactical } else { &mut modes.rts };
        *mode = mode.next();
    }
}

/// Armada I's mission call `GridVisible(shown)` sets the flag that decides whether the grid is drawn, the same one the
/// toggle changes (read from the executable, static).
fn script_grid(mut events: MessageReader<crate::sim_link::SimMsg>, mut modes: ResMut<GridModes>) {
    use sta_sim::present::{Arg, Presentation};
    for crate::sim_link::SimMsg(event) in events.read() {
        if let sta_sim::SimEvent::Present(Presentation::Call { name, args }) = event
            && name == "A1.GridVisible"
            && let [Arg::Bool(shown)] = args.as_slice()
        {
            modes.set_shown(*shown);
        }
    }
}

/// The added colour is the framebuffer's own, so it goes in as sRGB.
fn grid_material([r, g, b]: [f32; 3]) -> GridMaterial {
    GridMaterial { colour: Color::srgb(r, g, b).to_linear() }
}

/// Keep the one mesh and entity current and show or hide it by the mode.
#[allow(clippy::too_many_arguments)]
fn update(
    mut commands: Commands,
    modes: Res<GridModes>,
    bounds: Option<Res<FogBounds>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<GridMaterial>>,
    mut grid: Query<(&mut MapGrid, &mut Mesh3d, &mut MeshMaterial3d<GridMaterial>, &mut Visibility)>,
    content: Option<Res<crate::sim_link::ContentRes>>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    tactical: Option<Res<crate::shared::camera::TacticalView>>,
) {
    // Interim (grade: stated by a player; not measured, not read from the original): no grid while a cutscene
    // runs, in every look and whatever the mode. The mode value is not touched.
    let mode = if tactical.as_ref().is_some_and(|view| view.is_active()) { modes.tactical } else { modes.rts };
    let want = mode.shown() && bounds.is_some() && !crate::shared::run::cutscene_running(cine);
    let Some(bounds) = bounds else { return };
    let now = (bounds.min, bounds.max);
    let colour = content.as_ref().map_or(GRID_COLOUR, |c| grid_colour(c.0.profile()));
    if let Ok((mut g, mut mesh, mut material, mut vis)) = grid.single_mut() {
        if g.colour != colour {
            g.colour = colour;
            material.0 = materials.add(grid_material(colour));
        }
        if g.bounds != now {
            g.bounds = now;
            g.builds += 1;
            mesh.0 = meshes.add(grid_mesh(&bounds));
        }
        let v = if want { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != v {
            *vis = v;
        }
        return;
    }
    // Additive, depth tested and not written (a blended pass writes none).
    let material = materials.add(grid_material(colour));
    commands.spawn((
        MapGrid { bounds: now, colour, builds: 1 },
        Mesh3d(meshes.add(grid_mesh(&bounds))),
        MeshMaterial3d(material),
        bevy::light::NotShadowCaster,
        Transform::IDENTITY,
        if want { Visibility::Inherited } else { Visibility::Hidden },
        bevy::camera::visibility::NoFrustumCulling,
        // Only the map's own background camera draws it, under the scene: not the action camera's window.
        RenderLayers::layer(crate::render::action_camera::GRID_LAYER),
        crate::shared::match_markers::MatchEntity,
    ));
}

/// The grid key. `cheats::input` keeps it still while its box takes the keys, as [`crate::app::InputStep::Reveal`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GridKey;

pub struct MapGridPlugin;

impl Plugin for MapGridPlugin {
    fn build(&self, app: &mut App) {
        if app.get_sub_app(bevy::render::RenderApp).is_some() {
            add_material(app);
        }
        app.init_resource::<GridModes>().init_resource::<KeyBindings>().add_systems(
            Update,
            (
                toggle.in_set(GameSet::Input).in_set(GridKey).run_if(crate::shared::run::match_running).run_if(crate::shared::run::menu_closed).run_if(not(crate::shared::run::cutscene_running)),
                script_grid.in_set(GameSet::Render).before(update).run_if(resource_exists::<Messages<crate::sim_link::SimMsg>>).run_if(crate::shared::run::match_running),
                update.in_set(GameSet::Render).run_if(resource_exists::<Assets<Mesh>>).run_if(resource_exists::<Assets<GridMaterial>>).run_if(crate::shared::run::match_running).run_if(not(resource_exists::<crate::shared::run::MenuSceneOpen>)),
            ),
        );
    }
}

#[cfg(test)]
#[path = "map_grid_gpu.rs"]
mod gpu;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grids_shader_validates() {
        crate::render::fx::validate_wgsl(include_str!("map_grid.wesl"));
    }

    fn cfg(strategic: Option<i64>, tactical: Option<i64>) -> sta_assets::cfg_h::CfgH {
        let mut s = String::new();
        if let Some(v) = strategic {
            s += &format!("int {STRATEGIC_KEY} = {v};\n");
        }
        if let Some(v) = tactical {
            s += &format!("int {TACTICAL_KEY} = {v};\n");
        }
        sta_assets::cfg_h::CfgH::parse(&s)
    }

    #[test]
    fn a_whole_number_of_cells_gets_a_line_on_the_far_edge() {
        let xs = line_positions(-300.0, 300.0);
        assert_eq!(xs.len(), 7);
        assert_eq!(xs.first(), Some(&-300.0));
        assert_eq!(xs.last(), Some(&300.0));
    }

    #[test]
    fn a_map_that_is_not_a_multiple_of_the_cell_stops_short_of_the_far_edge() {
        let xs = line_positions(-250.0, 330.0);
        // 580 / 100 -> 5, so 6 lines: -250 .. 250; the edge at 330 has none.
        assert_eq!(xs, vec![-250.0, -150.0, -50.0, 50.0, 150.0, 250.0]);
        // A map narrower than a cell: its low edge only.
        assert_eq!(line_positions(10.0, 60.0), vec![10.0]);
    }

    #[test]
    fn the_vertices_are_one_pair_per_line_spanning_the_whole_rectangle_in_render_space() {
        let (min, max) = (Vec2::new(0.0, 0.0), Vec2::new(200.0, 150.0));
        let v = grid_vertices(min, max);
        // 3 lines of constant x and 2 of constant z.
        assert_eq!(v.len(), (3 + 2) * 2);
        assert!(v.iter().all(|p| p[1] == 0.0));
        // The first line: x = 0 from z = 0 to z = 150, the sim's z mirrored.
        assert_eq!(v[0], [0.0, 0.0, 0.0]);
        assert_eq!(v[1], [0.0, 0.0, -150.0]);
        // The last: z = 100 from x = 0 to x = 200.
        assert_eq!(v[8], [0.0, 0.0, -100.0]);
        assert_eq!(v[9], [200.0, 0.0, -100.0]);
    }

    #[test]
    fn the_mode_cycles_and_cfg_values_give_the_initial_modes() {
        assert_eq!(GridMode::Grid.next(), GridMode::GridAndBars);
        assert_eq!(GridMode::GridAndBars.next(), GridMode::None);
        assert_eq!(GridMode::None.next(), GridMode::Grid);
        let read = |cfg: &sta_assets::cfg_h::CfgH| GridModes::from_cfg(Profile::Sta2Classic, Some(cfg));
        let on = read(&cfg(Some(0), Some(2)));
        assert_eq!((on.rts, on.tactical), (GridMode::Grid, GridMode::None));
        let bars = read(&cfg(Some(1), Some(0)));
        assert_eq!((bars.rts, bars.tactical), (GridMode::GridAndBars, GridMode::Grid));
        // "None" shows no grid until toggled.
        let none = read(&cfg(Some(2), Some(2)));
        assert!(!none.rts.shown() && !none.tactical.shown());
        assert_eq!(none.rts.next(), GridMode::Grid);
    }

    /// A view without a key shows the grid without bars in the original games; the other view keeps its own value.
    #[test]
    fn a_cfg_without_a_grid_key_shows_the_grid() {
        let shown = GridModes { rts: GridMode::Grid, tactical: GridMode::Grid };
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(GridModes::from_cfg(profile, Some(&cfg(None, None))), shown, "{profile:?}");
            assert_eq!(GridModes::from_cfg(profile, None), shown, "{profile:?}");
            assert_eq!(GridModes::from_cfg(profile, Some(&cfg(None, Some(2)))), GridModes { tactical: GridMode::None, ..shown }, "{profile:?}");
        }
        assert_eq!(GridModes::from_cfg(Profile::Native, Some(&cfg(None, None))), GridModes::default());
    }

    /// Armada I has one switch that starts shown and reads no cfg entry: a file that says "bars" or "none" changes nothing.
    #[test]
    fn armada_one_starts_with_the_grid_shown_whatever_the_cfg_says() {
        let shown = GridModes { rts: GridMode::Grid, tactical: GridMode::Grid };
        for file in [None, Some(cfg(None, None)), Some(cfg(Some(2), Some(2))), Some(cfg(Some(1), Some(2)))] {
            assert_eq!(GridModes::from_cfg(Profile::Sta1Classic, file.as_ref()), shown);
        }
        assert_eq!(GridModes::from_cfg(Profile::Sta2Classic, Some(&cfg(Some(2), Some(1)))), GridModes { rts: GridMode::None, tactical: GridMode::GridAndBars });
        assert_eq!(grid_colour(Profile::Sta1Classic), grid_colour(Profile::Sta2Classic));
    }

    /// Armada I's key shows or hides the grid for every view; there is no mode with bars.
    #[test]
    fn armada_one_s_toggle_shows_or_hides_the_grid_in_every_view() {
        let db = sta_content::ContentDb::builder().profile(Profile::Sta1Classic).build().unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<KeyBindings>()
            .insert_resource(crate::sim_link::ContentRes(std::sync::Arc::new(db)))
            .insert_resource(GridModes::from_cfg(Profile::Sta1Classic, None))
            .add_systems(Update, toggle);
        for want in [GridMode::None, GridMode::Grid, GridMode::None] {
            let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            input.release_all();
            input.clear();
            input.press(KeyCode::AltLeft);
            input.press(KeyCode::KeyG);
            app.update();
            assert_eq!(*app.world().resource::<GridModes>(), GridModes { rts: want, tactical: want });
        }
    }

    #[test]
    fn the_fleet_operations_games_draw_a_blue_grid() {
        let drawn = |profile: Profile| {
            let db = sta_content::ContentDb::builder().profile(profile).build().unwrap();
            let mut app = rig(GridModes { rts: GridMode::Grid, tactical: GridMode::None });
            // The match's content comes after the grid: the entity takes the colour over.
            app.insert_resource(crate::sim_link::ContentRes(std::sync::Arc::new(db)));
            app.update();
            let handle = app.world_mut().query_filtered::<&MeshMaterial3d<GridMaterial>, With<MapGrid>>().single(app.world()).unwrap().0.clone();
            app.world().resource::<Assets<GridMaterial>>().get(&handle).unwrap().colour
        };
        let linear = |[r, g, b]: [f32; 3]| Color::srgb(r, g, b).to_linear();
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(drawn(profile), linear(FLEET_OPS_GRID_COLOUR), "{profile:?}");
        }
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Native] {
            assert_eq!(drawn(profile), linear(GRID_COLOUR), "{profile:?}");
        }
    }

    #[test]
    fn an_armada_one_mission_shows_and_hides_the_grid() {
        use crate::sim_link::SimMsg;
        use sta_sim::present::{Arg, Presentation};
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<SimMsg>()
            .insert_resource(GridModes { rts: GridMode::Grid, tactical: GridMode::Grid })
            .add_systems(Update, script_grid);
        let mut call = |name: &str, shown: bool| {
            let event = Presentation::Call { name: name.into(), args: vec![Arg::Bool(shown)] };
            app.world_mut().write_message(SimMsg(sta_sim::SimEvent::Present(event)));
            app.update();
            let modes = app.world().resource::<GridModes>();
            (modes.rts.shown(), modes.tactical.shown())
        };
        assert_eq!(call("A2.GridVisible", false), (true, true), "the Armada II family's call does nothing");
        assert_eq!(call("A1.GridVisible", false), (false, false));
        assert_eq!(call("A1.GridVisible", true), (true, true));
    }

    fn rig(modes: GridModes) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<GridMaterial>>()
            .insert_resource(modes)
            
            .insert_resource(FogBounds { min: Vec2::new(0.0, 0.0), max: Vec2::new(1000.0, 450.0) })
            .add_systems(Update, update);
        app.update();
        app
    }

    fn grids(app: &mut App) -> Vec<(u32, Visibility)> {
        app.world_mut().query::<(&MapGrid, &Visibility)>().iter(app.world()).map(|(g, v)| (g.builds, *v)).collect()
    }

    #[test]
    fn one_entity_one_mesh_rebuilt_only_when_the_bounds_change() {
        let mut app = rig(GridModes { rts: GridMode::Grid, tactical: GridMode::None });
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(grids(&mut app), vec![(1, Visibility::Inherited)]);
        let mesh = app.world_mut().query::<&Mesh3d>().single(app.world()).unwrap().0.clone();
        let verts = app.world().resource::<Assets<Mesh>>().get(&mesh).unwrap().count_vertices();
        // 11 lines of constant x and 5 of constant z.
        assert_eq!(verts, (11 + 5) * 2);
        assert_eq!(app.world().resource::<Assets<Mesh>>().get(&mesh).unwrap().primitive_topology(), PrimitiveTopology::LineList);
        app.world_mut().insert_resource(FogBounds { min: Vec2::new(0.0, 0.0), max: Vec2::new(300.0, 300.0) });
        app.update();
        assert_eq!(grids(&mut app), vec![(2, Visibility::Inherited)]);
        let mesh = app.world_mut().query::<&Mesh3d>().single(app.world()).unwrap().0.clone();
        assert_eq!(app.world().resource::<Assets<Mesh>>().get(&mesh).unwrap().count_vertices(), (4 + 4) * 2);
    }

    #[test]
    fn the_grid_is_on_the_grid_layer_and_sorts_before_the_fog() {
        let mut app = rig(GridModes { rts: GridMode::Grid, tactical: GridMode::None });
        let layers = app.world_mut().query_filtered::<&RenderLayers, With<MapGrid>>().single(app.world()).unwrap().clone();
        assert_eq!(layers, RenderLayers::layer(crate::render::action_camera::GRID_LAYER));
        let handle = app.world_mut().query_filtered::<&MeshMaterial3d<GridMaterial>, With<MapGrid>>().single(app.world()).unwrap().0.clone();
        let bias = Material::depth_bias(app.world().resource::<Assets<GridMaterial>>().get(&handle).unwrap());
        assert!(bias > 1.0e5 && bias < 1.0e6, "above any distance in a map, below the fog layers: {bias}");
    }

    #[test]
    fn the_grid_does_not_come_back_after_the_match_ends() {
        use crate::app::AppState;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<AppState>()
            .insert_resource(crate::shared::run::Flow)
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<GridMaterial>>()
            .insert_resource(GridModes { rts: GridMode::Grid, tactical: GridMode::None })
            .insert_resource(FogBounds { min: Vec2::ZERO, max: Vec2::splat(500.0) })
            .add_plugins(MapGridPlugin);
        crate::app::configure_sets(&mut app);
        let go = |app: &mut App, to: AppState| {
            app.world_mut().resource_mut::<NextState<AppState>>().set(to);
            app.update();
            app.update();
        };
        go(&mut app, AppState::InGame);
        assert_eq!(grids(&mut app).len(), 1, "the match draws its grid");
        // Back at the front end: the match's entities go (`map::clear_match`), the bounds resource stays.
        let e = app.world_mut().query_filtered::<Entity, With<MapGrid>>().single(app.world()).unwrap();
        app.world_mut().entity_mut(e).despawn();
        go(&mut app, AppState::FrontEnd);
        for _ in 0..3 {
            app.update();
        }
        assert!(grids(&mut app).is_empty(), "no grid is respawned in the front end");
    }

    #[test]
    fn the_mode_shows_and_hides_the_one_entity_in_every_look() {
        use crate::render::profile::RenderProfile;
        for look in [RenderProfile::Stock, RenderProfile::Refit] {
            let mut app = rig(GridModes { rts: GridMode::None, tactical: GridMode::Grid });
            app.insert_resource(look);
            app.update();
            assert_eq!(grids(&mut app), vec![(1, Visibility::Hidden)], "{look:?}");
            app.world_mut().resource_mut::<GridModes>().rts = GridMode::Grid;
            app.update();
            assert_eq!(grids(&mut app), vec![(1, Visibility::Inherited)], "{look:?}");
                app.world_mut().resource_mut::<GridModes>().rts = GridMode::GridAndBars;
            app.update();
            assert_eq!(grids(&mut app), vec![(1, Visibility::Inherited)], "{look:?}");
        }
    }

    #[test]
    fn a_running_cutscene_hides_the_grid_in_every_look_and_leaves_the_mode() {
        use crate::render::profile::RenderProfile;
        use crate::shared::run::CineractiveState;
        for look in [RenderProfile::Stock, RenderProfile::Refit] {
            for mode in [GridMode::Grid, GridMode::GridAndBars] {
                let mut app = rig(GridModes { rts: mode, tactical: GridMode::None });
                app.insert_resource(look);
                app.update();
                assert_eq!(grids(&mut app), vec![(1, Visibility::Inherited)], "{look:?}");
                app.insert_resource(CineractiveState { on: true, skippable: false });
                app.update();
                assert_eq!(grids(&mut app), vec![(1, Visibility::Hidden)], "{look:?}");
                assert_eq!(app.world().resource::<GridModes>().rts, mode);
                app.insert_resource(CineractiveState::default());
                app.update();
                assert_eq!(grids(&mut app), vec![(1, Visibility::Inherited)], "{look:?}");
                assert_eq!(app.world().resource::<GridModes>().rts, mode);
            }
        }
    }

    #[test]
    fn the_toggle_chord_cycles_the_current_view() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<KeyBindings>()
            .insert_resource(GridModes { rts: GridMode::None, tactical: GridMode::None })
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, toggle);
        let press = |app: &mut App, keys: &[KeyCode]| {
            let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            input.release_all();
            input.clear();
            for k in keys {
                input.press(*k);
            }
        };
        // The key alone does nothing.
        press(&mut app, &[KeyCode::KeyG]);
        app.update();
        assert_eq!(app.world().resource::<GridModes>().rts, GridMode::None);
        // Alt+G: 2 -> 0 -> 1 -> 2.
        for want in [GridMode::Grid, GridMode::GridAndBars, GridMode::None] {
            press(&mut app, &[KeyCode::AltLeft, KeyCode::KeyG]);
            app.update();
            assert_eq!(app.world().resource::<GridModes>().rts, want);
        }
        assert_eq!(app.world().resource::<GridModes>().tactical, GridMode::None);
    }

    #[test]
    fn the_colour_and_cell_are_constants_and_the_bindings_name_the_action() {
        assert_eq!(GRID_SIZE, 100.0);
        assert!(GRID_COLOUR.iter().all(|c| (0.0..0.2).contains(c)));
        assert_eq!(KeyBindings::default().keys(Action::GridToggle), [KeyCode::KeyG]);
        assert_eq!(Action::from_name("grid_toggle"), Some(Action::GridToggle));
    }
}
