//! Strategic icons: zoomed out, each team's ships and stations show as solid
//! team-coloured icons at a fixed screen size (as in Sins of a Solar Empire and
//! Supreme Commander), replacing the model when it gets too small to make out.
//!
//! The Armada II family only grows small craft a little in its normal view
//! (`render::units::DrawnScale`, by the header's `cfgMIN_STRATEGIC_VIEW_OBJECT_RADIUS`
//! and `cfgMAX_STRATEGIC_VIEW_OBJECT_SCALE`); on large maps that still leaves ships
//! as specks, hence the icons. An icon's size test uses the drawn (grown) size.
//!
//! - Each object's icon is its model's silhouette from above, in its team's colour:
//!   the mod's own `<model>_sv` strategic sprite when its sprite table has one
//!   (the FO4 / STA Classic strategic sprite sets), else baked from the model at
//!   load (`sta_assets::silhouette`, the same look). Ships turn with their heading.
//! - Without a model: an arrow for ships, a square for stations, a circle for
//!   support craft.
//! - Each icon replaces its model below [`SYMBOL_ENTER_PX`] and returns to the
//!   model above [`MODEL_RETURN_PX`]. Tab, when let go without laying a waypoint, cycles auto / always / off.
//! - Zoomed out past [`STRATEGIC_HEIGHT`] a height bar drops from each unit to
//!   the map plane (the grid on it is `render::map_grid`'s, in every look). Icons within
//!   [`STACK_RADIUS_PX`] on screen merge into one fleet icon with a count badge,
//!   grouped by id order (see [`stack`]).
//! - Selected units' icons get a team-coloured outline; clicks and drag boxes select by
//!   icon when it shows (see `input::select`).

use crate::render::cull::{CullParams, CullStats, ScriptView};
use crate::render::lod_switch::{self, Class, Representation, SwitchParams};
use crate::render::units::{FromView, MarkColour, NeedsModel, SelectRadius, TeamColour, UnitOwner};
use crate::shared::run::MenuSceneOpen;
use crate::sim_link::{Selection, SimEntity, SimLink};
use sta_sim::EntityId;
use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Projected-radius thresholds in logical pixels, with a hysteresis interval.
pub const SYMBOL_ENTER_PX: f32 = 7.0;
pub const MODEL_RETURN_PX: f32 = 10.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Arrow,
    Square,
    Circle,
}

/// An object shown as an icon when zoomed out.
#[derive(Component, Clone)]
pub struct Strategic {
    pub shape: Shape,
    pub colour: Color,
    /// Model radius after ScaleSOD; root/parent scale is applied when projecting.
    pub radius: f32,
    /// The model-bound centre in local Bevy coordinates.
    pub centre: Vec3,
    /// The object culling distance does not apply (`renderIgnoreCameraDistance`, [`sta_content::DisplayDef::any_distance`]): the model stays drawn
    /// where others give way to their symbol.
    pub any_distance: bool,
    /// This frame's exclusive representation choice, including offscreen roots.
    pub symbol: bool,
    /// How much the icon shows this frame (0 hidden, 1 solid), and where.
    pub shown: f32,
    pub screen: Vec2,
    pub size_px: f32,
    /// The silhouette (white, tinted by `colour`), and its rectangle (0..1) when it
    /// is a sprite in an atlas; `None`: the generic `shape`.
    pub image: Option<Handle<Image>>,
    pub uv: Option<[f32; 4]>,
    owned_visibility: Option<Visibility>,
}

impl Strategic {
    pub fn new(shape: Shape, colour: Color, radius: f32) -> Self {
        Strategic { shape, colour, radius, centre: Vec3::ZERO, any_distance: false, symbol: false, shown: 0.0, screen: Vec2::ZERO, size_px: icon_size(shape, radius), image: None, uv: None, owned_visibility: None }
    }

    pub fn with_centre(mut self, centre: Vec3) -> Self {
        self.centre = centre;
        self
    }

    pub fn with_any_distance(mut self, any_distance: bool) -> Self {
        self.any_distance = any_distance;
        self
    }

    /// With a silhouette image (`uv`: its rectangle in an atlas).
    pub fn with_image(mut self, image: Handle<Image>, uv: Option<[f32; 4]>) -> Self {
        self.image = Some(image);
        self.uv = uv;
        self.size_px = silhouette_size(self.radius);
        self
    }

    /// Whether the map symbol stands in for the model: the handoff itself switched the root off.
    pub fn stands_in(&self) -> bool {
        self.symbol && self.owned_visibility.is_some()
    }
}

/// Midpoint of imported model bounds after ScaleSOD, mirrored into Bevy's Z convention.
pub fn centre_for_bounds(lo: [f32; 3], hi: [f32; 3], scale: f32) -> Vec3 {
    let mid = (Vec3::from(lo) + Vec3::from(hi)) * (0.5 * scale);
    Vec3::new(mid.x, mid.y, -mid.z)
}

/// A silhouette's edge in pixels: small craft 18, growing with size to 40.
pub fn silhouette_size(radius: f32) -> f32 {
    (14.0 + radius * 0.06).clamp(18.0, 40.0)
}

/// Silhouettes baked from models, by model path (`None`: nothing solid).
#[derive(Resource, Default)]
pub struct Silhouettes(std::collections::HashMap<String, Option<Handle<Image>>>);

impl Silhouettes {
    pub fn get(&mut self, key: &str, model: &sta_assets::model::Model, images: &mut Assets<Image>) -> Option<Handle<Image>> {
        self.0
            .entry(key.to_owned())
            .or_insert_with(|| sta_assets::silhouette::bake(model, 64, 4).map(|s| images.add(silhouette_image(&s))))
            .clone()
    }
}

/// White where the silhouette is, with a dark one-pixel rim (it stays dark under
/// the team tint) so icons read against bright nebulae.
pub fn silhouette_image(s: &sta_assets::silhouette::Silhouette) -> Image {
    let n = s.size as i32;
    let at = |x: i32, y: i32| if x < 0 || y < 0 || x >= n || y >= n { 0 } else { s.alpha[(y * n + x) as usize] };
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let a = at(x, y);
            let mut rim = 0u8;
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                rim = rim.max(at(x + dx, y + dy));
            }
            let px = if a >= 128 { [255, 255, 255, a] } else { [30, 30, 30, a.max((rim as f32 * 0.85) as u8)] };
            data.extend_from_slice(&px);
        }
    }
    Image::new(
        Extent3d { width: s.size, height: s.size, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Icon edge in pixels: ships in three tiers by radius, stations larger.
pub fn icon_size(shape: Shape, radius: f32) -> f32 {
    match shape {
        Shape::Square => 20.0,
        Shape::Circle => 14.0,
        Shape::Arrow if radius < 60.0 => 13.0,
        Shape::Arrow if radius < 150.0 => 17.0,
        Shape::Arrow => 22.0,
    }
}

/// The shape for an object from its ODF class label; `mobile` when it moves.
pub fn shape_for(class: &str, mobile: bool) -> Shape {
    match class.to_ascii_lowercase().as_str() {
        "freighter" | "constructionrig" | "borgbore" | "miner" => Shape::Circle,
        _ if mobile => Shape::Arrow,
        _ => Shape::Square,
    }
}

/// Choose one representation by projected size alone; retain the previous choice
/// inside the gap. The map's per-object choice, with distance and class, is
/// [`lod_switch::decide`]; this is that rule at a distance that never culls.
#[cfg(test)]
pub fn symbol_for_radius(mode: Mode, previous: bool, px: f32) -> bool {
    let t = lod_switch::Thresholds { enter_px: SYMBOL_ENTER_PX, return_px: MODEL_RETURN_PX };
    let prev = if previous { Representation::Symbol } else { Representation::Model };
    lod_switch::decide(mode, prev, px, 0.0, &CullParams::default(), t) == Representation::Symbol
}

fn gate_model(s: &mut Strategic, visibility: &mut Visibility, symbol: bool, gone: bool) -> bool {
    let externally_hidden = s.owned_visibility.is_none() && *visibility == Visibility::Hidden;
    if (symbol || gone) && !externally_hidden {
        if s.owned_visibility.is_none() {
            s.owned_visibility = Some(*visibility);
        }
        *visibility = Visibility::Hidden;
    } else if let Some(original) = s.owned_visibility.take() {
        *visibility = original;
    }
    s.symbol = symbol;
    !externally_hidden
}

/// UI nodes use viewport-local coordinates scaled by `UiScale`.
fn icon_node_geometry(screen: Vec2, viewport_min: Vec2, size_px: f32, ui_scale: f32) -> (Vec2, f32) {
    let scale = if ui_scale > 0.0 { ui_scale } else { 1.0 };
    ((screen - viewport_min - Vec2::splat(size_px * 0.5)) / scale, size_px / scale)
}

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    #[default]
    Auto,
    Always,
    Off,
}

/// Camera height above the map plane from which the view is strategic (Auto).
pub const STRATEGIC_HEIGHT: f32 = 2500.0;
/// Icons closer than this on screen merge into one fleet icon.
pub const STACK_RADIUS_PX: f32 = 28.0;

/// A fleet icon: one unit, or several merged. `leader` is the lowest id.
#[derive(Clone, Debug, PartialEq)]
pub struct StackIcon {
    pub leader: EntityId,
    pub members: Vec<EntityId>,
    /// Leader's world position.
    pub pos: Vec3,
}

impl StackIcon {
    pub fn count(&self) -> usize {
        self.members.len()
    }
}

/// A vertical line from a unit down to the map plane (y = 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeightBar {
    pub unit: EntityId,
    pub top: Vec3,
    pub bottom: Vec3,
}

impl HeightBar {
    pub fn length(&self) -> f32 {
        self.top.y - self.bottom.y
    }
}

/// What the strategic view shows this frame.
#[derive(Resource, Default, Debug)]
pub struct StrategicView {
    pub active: bool,
    pub icons: Vec<StackIcon>,
    pub bars: Vec<HeightBar>,
    /// Units whose own icon is folded into another's.
    pub folded: std::collections::BTreeSet<EntityId>,
}

/// Merge units whose screen distance is under `radius_px` into stacks. Units go
/// in id order; each joins the first stack whose leader (its lowest id) is in
/// range, else leads a new one. Screen distance is the offset across the view
/// direction scaled by `focal / depth` (pixels per world unit at distance 1).
pub fn stack(units: &[(EntityId, Vec3)], eye: Vec3, fwd: Vec3, focal: f32, radius_px: f32) -> Vec<StackIcon> {
    let mut sorted: Vec<(EntityId, Vec3)> = units.to_vec();
    sorted.sort_by_key(|u| u.0);
    let mut out: Vec<StackIcon> = Vec::new();
    for (id, pos) in sorted {
        let depth = (pos - eye).dot(fwd).max(1.0);
        let near = out.iter_mut().find(|s| {
            let d = pos - s.pos;
            (d - fwd * d.dot(fwd)).length() * focal / depth <= radius_px
        });
        match near {
            Some(s) => s.members.push(id),
            None => out.push(StackIcon { leader: id, members: vec![id], pos }),
        }
    }
    out
}

#[derive(Resource)]
struct Masks {
    fill: [Handle<Image>; 3],
    /// The selection ring, drawn around any icon.
    ring: Handle<Image>,
}

/// The UI node drawing an object's icon (and its selection outline child).
#[derive(Component)]
struct Icon {
    target: Entity,
    outline: Entity,
    /// The count badge of a fleet icon.
    badge: Entity,
}

#[derive(SystemParam)]
struct IconColours<'w, 's> {
    selection: Res<'w, Selection>,
    owners: Query<'w, 's, (Option<&'static UnitOwner>, Option<&'static MarkColour>, Has<FromView>)>,
    link: Option<Res<'w, SimLink>>,
    teams: Option<Res<'w, crate::shared::team_colours::TeamColours>>,
    map_teams: Option<Res<'w, crate::shared::team_colours::MapTeamColours>>,
}

pub struct StrategicPlugin;

impl Plugin for StrategicPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Mode>()
            .init_resource::<StrategicView>()
            .init_resource::<CullParams>()
            .init_resource::<ScriptView>()
            .init_resource::<CullStats>()
            .init_resource::<SwitchParams>()
            .add_systems(Startup, make_masks)
            // After the units view's set: `ensure_icons` sizes an arrow from the entity's `SelectRadius`,
            // which `sync_units`, `attach_models` and `pick_bodies` (GameSet::Interpolate) settle.
            .add_systems(Update, (toggle.in_set(IconKey), ensure_icons, attach).chain().after(crate::app::GameSet::Interpolate).run_if(in_match))
            .add_systems(PostUpdate, draw.run_if(resource_exists::<bevy::gizmos::config::GizmoConfigStore>).run_if(in_match).after(update))
            // The handoff precedes both model visibility propagation and UI layout.
            .add_systems(
                PostUpdate,
                update.after(TransformSystems::Propagate)
                    .after(bevy::camera::CameraUpdateSystems)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                    .before(bevy::ui::UiSystems::Prepare),
            );
    }
}

/// The map grid and the symbols belong to the match's map view. The front end's menu scene draws
/// its ships as models from a camera that also satisfies [`crate::shared::camera::MainCamera`], so the
/// systems that make or draw symbols skip it, and `update` clears the handoff while it is open.
fn in_match(menu: Option<Res<MenuSceneOpen>>) -> bool {
    menu.is_none()
}

const MASK: u32 = 64;

/// Coverage of each shape at (x, y) in -1..1 (y down), as signed distance in
/// mask pixels: positive inside.
fn inside(shape: Shape, x: f32, y: f32) -> f32 {
    let px = MASK as f32 / 2.0;
    match shape {
        Shape::Square => (0.78 - x.abs()).min(0.78 - y.abs()) * px,
        Shape::Circle => (0.8 - (x * x + y * y).sqrt()) * px,
        Shape::Arrow => {
            // A dart pointing up: tip (0,-0.95), wings (+-0.75, 0.85), notch (0, 0.45).
            let tri = [Vec2::new(0.0, -0.95), Vec2::new(0.75, 0.85), Vec2::new(0.0, 0.45), Vec2::new(-0.75, 0.85)];
            let p = Vec2::new(x, y);
            // Signed distance to the polygon (inside positive).
            let mut d = f32::MAX;
            let mut sign = -1.0;
            for i in 0..4 {
                let (a, b) = (tri[i], tri[(i + 1) % 4]);
                let e = b - a;
                let t = ((p - a).dot(e) / e.length_squared()).clamp(0.0, 1.0);
                d = d.min((p - a - e * t).length());
                if (a.y > y) != (b.y > y) && x < (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x {
                    sign = -sign;
                }
            }
            sign * d * px
        }
    }
}

/// White fill with a dark rim (tinted by the team colour, the rim stays dark), and
/// a white ring around the shape for the selection outline.
fn mask(shape: Shape, outline: bool) -> Image {
    let mut data = Vec::with_capacity((MASK * MASK * 4) as usize);
    for j in 0..MASK {
        for i in 0..MASK {
            let x = (i as f32 + 0.5) / MASK as f32 * 2.0 - 1.0;
            let y = (j as f32 + 0.5) / MASK as f32 * 2.0 - 1.0;
            // Shrink the shape so the outline ring fits inside the mask.
            let d = inside(shape, x / 0.82, y / 0.82) * 0.82;
            let px = if outline {
                let ring = (d + 6.0).clamp(0.0, 1.0) * (1.0 - (d + 1.0).clamp(0.0, 1.0));
                [255, 255, 255, (ring * 255.0) as u8]
            } else {
                let a = d.clamp(0.0, 1.0);
                let v = if d > 3.5 { 255 } else { 40 };
                [v, v, v, (a * 255.0) as u8]
            };
            data.extend_from_slice(&px);
        }
    }
    Image::new(
        Extent3d { width: MASK, height: MASK, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn shape_index(s: Shape) -> usize {
    match s {
        Shape::Arrow => 0,
        Shape::Square => 1,
        Shape::Circle => 2,
    }
}

fn make_masks(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let shapes = [Shape::Arrow, Shape::Square, Shape::Circle];
    commands.insert_resource(Masks {
        fill: shapes.map(|s| images.add(mask(s, false))),
        ring: images.add(mask(Shape::Circle, true)),
    });
}

/// Whether the player has asked for map icons (the "Strategic icons when zoomed out" setting; off by default for
/// every game and look, STA64's own addition: the stock games draw models at every zoom).
pub fn icons_enabled(settings: Option<&crate::shared::settings::Settings>) -> bool {
    settings.is_some_and(|s| s.strategic_icons)
}

/// The mode the handoff runs in: models only while the setting is off, in a model view (cutscene, ground camera)
/// or in the menu scene; otherwise the player's Tab choice.
fn effective_mode(mode: Mode, icons: bool, model_view: bool) -> Mode {
    if model_view || !icons { Mode::Off } else { mode }
}

/// The set of [`toggle`] alone, for whoever hands it the facts it reads.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IconKey;

fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    fixed: crate::shared::keys::FunctionKeys,
    mut mode: ResMut<Mode>,
    patrol: Option<Res<crate::shared::selection::PatrolPick>>,
    settings: Option<Res<crate::shared::settings::Settings>>,
    path: Option<Res<crate::shared::selection::WaypointPath>>,
    mut press: Local<Option<bool>>,
) {
    // Tab is also the waypoint key: it cycles the icons when it is let go, unless it laid patrol waypoints (that
    // pick was armed when it went down) or the points of a move path while it was held. Only a release whose press
    // this system saw counts: a handler that took the press (the editor's Back key clears it, a build key keeps it) keeps
    // the release from cycling. `press` holds whether the patrol pick was armed at that press.
    if fixed.just_pressed(KeyCode::Tab) {
        *press = Some(patrol.is_some_and(|p| p.0));
    }
    // With icons off there is no icon mode to cycle.
    if keys.just_released(KeyCode::Tab)
        && let Some(patrol_at_press) = press.take()
        && !patrol_at_press
        && !path.is_some_and(|p| p.laid)
        && icons_enabled(settings.as_deref())
    {
        *mode = match *mode {
            Mode::Auto => Mode::Always,
            Mode::Always => Mode::Off,
            Mode::Off => Mode::Auto,
        };
    }
}

/// A view-drawn thing that never gets a strategic icon: map scenery (a planet), which has no symbol to fall back to.
#[derive(Component)]
pub struct NoIcon;

/// Units drawn from the view get an icon too (an arrow in the owner's colour).
#[allow(clippy::type_complexity)]
pub fn ensure_icons(
    mut commands: Commands,
    units: Query<(Entity, Option<&TeamColour>, Option<&MarkColour>, Option<&SelectRadius>), (With<FromView>, With<SimEntity>, Without<Strategic>, Without<NeedsModel>, Without<NoIcon>)>,
) {
    for (e, colour, mark, radius) in &units {
        let colour = mark.map(|c| c.0).or_else(|| colour.map(|c| c.0)).unwrap_or(Color::WHITE);
        commands.entity(e).insert(Strategic::new(Shape::Arrow, colour, radius.map_or(20.0, |r| r.0)));
    }
}

fn draw(view: Res<StrategicView>, mut gizmos: Gizmos) {
    if !view.active {
        return;
    }
    // The zoomed-out view no longer draws a grid of its own: the original's map grid
    // (`render::map_grid`, shown by its mode) is the one grid, in every look.
    for b in view.bars.iter().filter(|b| b.length() > 0.0) {
        gizmos.line(b.top, b.bottom, Color::srgba(0.8, 0.9, 1.0, 0.5));
    }
}

/// Give each new strategic object its UI icon.
fn attach(mut commands: Commands, masks: Res<Masks>, added: Query<(Entity, &Strategic), Added<Strategic>>) {
    for (e, s) in &added {
        let i = shape_index(s.shape);
        let size = Val::Px(s.size_px);
        let node = Node {
            position_type: PositionType::Absolute,
            width: size,
            height: size,
            display: Display::None,
            ..default()
        };
        // The ring, a little larger than the icon and centred on it.
        let outline = commands
            .spawn((
                ImageNode { image: masks.ring.clone(), color: s.colour, ..default() },
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(-25.0),
                    top: Val::Percent(-25.0),
                    width: Val::Percent(150.0),
                    height: Val::Percent(150.0),
                    ..default()
                },
                Visibility::Hidden,
            ))
            .id();
        let badge = commands
            .spawn((
                Text::new(""),
                TextFont { font_size: 12.0.into(), ..default() },
                TextColor(Color::WHITE),
                Node { position_type: PositionType::Absolute, left: Val::Percent(85.0), top: Val::Percent(-45.0), ..default() },
                Visibility::Hidden,
            ))
            .id();
        let image = s.image.clone().unwrap_or_else(|| masks.fill[i].clone());
        commands
            .spawn((
                Icon { target: e, outline, badge },
                ImageNode { image, color: s.colour, ..default() },
                node,
                UiTransform::IDENTITY,
                // Under the HUD text, over the scene.
                GlobalZIndex(-1),
            ))
            .add_children(&[outline, badge]);
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update(
    mut commands: Commands,
    mode: Res<Mode>,
    camera: Query<(Entity, &Camera, &GlobalTransform, &Projection), crate::shared::camera::MainCamera>,
    mut objects: Query<(&GlobalTransform, &mut Strategic, &mut Visibility, Option<&SimEntity>), With<Strategic>>,
    colours: IconColours,
    mut icons: Query<(Entity, &Icon, &mut Node, &mut ImageNode, &mut UiTransform, Option<&UiTargetCamera>)>,
    mut outlines: Query<(&mut Visibility, Option<&mut ImageNode>), (Without<Icon>, Without<Strategic>)>,
    mut texts: Query<&mut Text>,
    mut sv: ResMut<StrategicView>,
    images: Res<Assets<Image>>,
    ui_scale: Option<Res<UiScale>>,
    limits: crate::render::cull::ViewLimits,
    switch: Res<SwitchParams>,
    mut stats: ResMut<CullStats>,
    menu: Option<Res<MenuSceneOpen>>,
    (cine, tactical, composite, settings): (
        Option<Res<crate::shared::run::CineractiveState>>,
        Option<Res<crate::shared::camera::TacticalView>>,
        Query<Entity, With<crate::render::render_scale::CompositeCamera>>,
        Option<Res<crate::shared::settings::Settings>>,
    ),
) {
    *stats = CullStats::default();
    // A cineractive is a model view, like the menu scene: no symbol, marker, number or line is
    // drawn while it runs. What is drawn is the original's rule ([`CullParams::cineractive_hides`]):
    // a model whole up to the limits of the view (the cineractive far plane, and in the games
    // that cull by distance the object culling distance), nothing past them. The player's Tab
    // choice comes back with the cutscene's end.
    let cutscene = crate::shared::run::cutscene_running(cine);
    let models = cutscene || !crate::shared::camera::overview_active(tactical);
    let mode = effective_mode(*mode, icons_enabled(settings.as_deref()), models);
    let mode = &mode;
    // The script's distances replace the file's; the map symbols take over from the model a
    // little later than the originals stop drawing it (STA64's own, `SYMBOL_DISTANCE_FACTOR`).
    let limits = limits.get();
    let cull = &limits.for_symbols();
    let hide = &limits;
    // The menu scene is a model view: nothing is a symbol, and what a match left is undone.
    if menu.is_some() {
        clear_unprojected(&mut objects, &mut icons, &mut sv);
        return;
    }
    let Ok((camera_e, cam, cam_tf, proj)) = camera.single() else {
        clear_unprojected(&mut objects, &mut icons, &mut sv);
        return;
    };
    let Some(view) = cam.logical_viewport_size() else {
        clear_unprojected(&mut objects, &mut icons, &mut sv);
        return;
    };
    let Some(viewport) = cam.logical_viewport_rect() else {
        clear_unprojected(&mut objects, &mut icons, &mut sv);
        return;
    };
    let fov = match proj {
        Projection::Perspective(p) => p.fov,
        _ => 0.8,
    };
    // Pixels per world unit at distance 1.
    let focal = view.y * 0.5 / (fov * 0.5).tan();
    let eye = cam_tf.translation();
    let fwd = cam_tf.forward().as_vec3();
    let scale = ui_scale.map_or(1.0, |s| if s.0 > 0.0 { s.0 } else { 1.0 });
    sv.active = match *mode {
        Mode::Always => true,
        Mode::Off => false,
        Mode::Auto => eye.y.abs() > STRATEGIC_HEIGHT,
    };
    sv.icons.clear();
    sv.bars.clear();
    sv.folded.clear();
    let mut list = Vec::new();
    for (gt, mut s, mut visibility, sim) in &mut objects {
        let pos = gt.transform_point(s.centre);
        let depth = (pos - eye).dot(fwd);
        let screen = if depth > 1.0 { cam.world_to_viewport(cam_tf, pos).ok().filter(|p| viewport.contains(*p)) } else { None };
        let root_scale = gt.to_scale_rotation_translation().0.abs().max_element();
        let projected_radius = if depth > 1.0 { s.radius * root_scale * focal / depth } else { f32::INFINITY };
        // For a class drawn at any distance, no distance is too far.
        let distance = if s.any_distance { 0.0 } else { CullParams::distance(eye, pos) };
        stats.count(hide, distance);
        let previous = if s.symbol { Representation::Symbol } else { Representation::Model };
        let symbol = if s.any_distance && *mode == Mode::Auto {
            false
        } else {
            lod_switch::decide(*mode, previous, projected_radius, distance, cull, switch.of(Class::of(s.shape))) == Representation::Symbol
        };
        let gone = cutscene && hide.cineractive_hides(distance, depth, s.radius * root_scale);
        let eligible = gate_model(&mut s, &mut visibility, symbol, gone);
        s.shown = if symbol && eligible && screen.is_some() { 1.0 } else { 0.0 };
        if let Some(p) = screen {
            s.screen = p;
        }
        if s.shown > 0.0
            && let Some(sim) = sim
        {
            list.push((sim.0, pos));
        }
    }
    sv.icons = stack(&list, eye, fwd, focal, STACK_RADIUS_PX);
    let folded: Vec<EntityId> = sv.icons.iter().flat_map(|i| i.members.iter().skip(1).copied()).collect();
    sv.folded.extend(folded);
    if sv.active {
        sv.bars = list.iter().map(|&(unit, p)| HeightBar { unit, top: p, bottom: Vec3::new(p.x, 0.0, p.z) }).collect();
        sv.bars.sort_by_key(|b| b.unit);
    }
    // The symbols are UI over the view: drawn by the camera that draws the HUD, at the window's resolution
    // when the scene is drawn at a lower one (the positions are the scene camera's logical ones either way).
    let ui_camera = crate::render::render_scale::ui_camera(&composite, camera_e);
    for (icon_e, icon, mut node, mut img, mut ui_tf, target_camera) in &mut icons {
        if target_camera.is_none_or(|target| target.0 != ui_camera) {
            commands.entity(icon_e).insert(UiTargetCamera(ui_camera));
        }
        let Ok((gt, mut s, _, sim)) = objects.get_mut(icon.target) else {
            commands.entity(icon_e).despawn();
            continue;
        };
        let (owner, mark, from_view) = colours.owners.get(icon.target).ok().unwrap_or((None, None, false));
        let live_owner = sim.and_then(|id| colours.link.as_ref()?.curr().unit(id.0)).map(|unit| unit.owner);
        // The simulation is authoritative for map-placed roots (which have no UnitOwner).
        // Keep the authored Strategic tint so a neutral/custom root can return to it.
        let tint = match live_owner.or_else(|| owner.map(|o| o.0)) {
            Some(owner) if owner.is_player() => crate::shared::team_colours::owner_mark_colour(colours.teams.as_deref(), colours.map_teams.as_deref(), owner)
                .or_else(|| mark.map(|m| m.0))
                .unwrap_or(s.colour),
            Some(_) if from_view => Color::WHITE,
            Some(_) => s.colour,
            None => mark.map_or(s.colour, |m| m.0),
        };
        let selected = sim.is_some_and(|e| colours.selection.0.contains(&e.0));
        let Some(p) = (s.shown > 0.0).then_some(s.screen) else {
            node.display = Display::None;
            continue;
        };
        let id = sim.map(|e| e.0);
        // Folded into a fleet icon: only the leader draws.
        let folded = id.is_some_and(|i| sv.folded.contains(&i));
        if folded {
            s.shown = 0.0;
        }
        let count = id.and_then(|i| sv.icons.iter().find(|s| s.leader == i)).map_or(1, StackIcon::count);
        if let Ok((mut v, _)) = outlines.get_mut(icon.badge) {
            *v = if count > 1 && !folded { Visibility::Inherited } else { Visibility::Hidden };
        }
        if count > 1
            && let Ok(mut t) = texts.get_mut(icon.badge)
            && t.0 != count.to_string()
        {
            t.0 = count.to_string();
        }
        node.display = if folded { Display::None } else { Display::Flex };
        let (ui_pos, ui_size) = icon_node_geometry(p, viewport.min, s.size_px, scale);
        node.width = Val::Px(ui_size);
        node.height = Val::Px(ui_size);
        node.left = Val::Px(ui_pos.x);
        node.top = Val::Px(ui_pos.y);
        img.color = tint;
        // An atlas sprite: its rectangle in pixels once the atlas has loaded.
        if img.rect.is_none()
            && let (Some(uv), Some(h)) = (s.uv, s.image.as_ref())
            && let Some(atlas) = images.get(h)
        {
            let size = atlas.size_f32();
            img.rect = Some(Rect::new(uv[0] * size.x, uv[1] * size.y, (uv[0] + uv[2]) * size.x, (uv[1] + uv[3]) * size.y));
        }
        // Silhouettes keep the object's facing as seen on screen; of the generic
        // shapes only the ships' arrow turns.
        if s.image.is_some() || s.shape == Shape::Arrow {
            // Point along the heading as it falls on the screen.
            let pos = gt.transform_point(s.centre);
            let ahead = cam.world_to_viewport(cam_tf, pos + gt.forward().as_vec3() * s.radius.max(1.0)).ok();
            if let Some(a) = ahead.map(|a| a - p).filter(|d| d.length_squared() > 1e-6) {
                // The mask points up (-y on screen); UI rotation is clockwise.
                ui_tf.rotation = Rot2::radians(a.x.atan2(-a.y));
            }
        }
        if let Ok((mut v, outline)) = outlines.get_mut(icon.outline) {
            *v = if selected { Visibility::Inherited } else { Visibility::Hidden };
            if let Some(mut outline) = outline {
                outline.color = tint;
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn clear_unprojected(
    objects: &mut Query<(&GlobalTransform, &mut Strategic, &mut Visibility, Option<&SimEntity>), With<Strategic>>,
    icons: &mut Query<(Entity, &Icon, &mut Node, &mut ImageNode, &mut UiTransform, Option<&UiTargetCamera>)>,
    view: &mut StrategicView,
) {
    view.active = false;
    view.icons.clear();
    view.bars.clear();
    view.folded.clear();
    for (_, mut s, mut visibility, _) in objects.iter_mut() {
        s.shown = 0.0;
        s.symbol = false;
        if let Some(original) = s.owned_visibility.take() {
            *visibility = original;
        }
    }
    for (_, _, mut node, _, _, _) in icons.iter_mut() {
        node.display = Display::None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_handoff_mode_is_off_unless_icons_are_enabled_in_a_map_view() {
        for mode in [Mode::Auto, Mode::Always, Mode::Off] {
            assert_eq!(effective_mode(mode, false, false), Mode::Off);
            assert_eq!(effective_mode(mode, true, true), Mode::Off);
            assert_eq!(effective_mode(mode, true, false), mode);
        }
    }

    #[test]
    fn exclusive_handoff_has_a_hysteresis_gap_and_mode_overrides() {
        assert!(!symbol_for_radius(Mode::Auto, false, 7.01));
        assert!(symbol_for_radius(Mode::Auto, false, 7.0));
        assert!(symbol_for_radius(Mode::Auto, true, 9.99));
        assert!(!symbol_for_radius(Mode::Auto, true, 10.0));
        assert!(symbol_for_radius(Mode::Always, false, 100.0));
        assert!(!symbol_for_radius(Mode::Off, true, 0.0));
    }

    #[test]
    fn model_bounds_centre_uses_scale_and_z_mirror() {
        assert_eq!(centre_for_bounds([2.0, -4.0, 6.0], [6.0, 2.0, 10.0], 2.0), Vec3::new(8.0, -2.0, -16.0));
        assert_eq!(Strategic::new(Shape::Square, Color::WHITE, 2.0).with_centre(Vec3::X).centre, Vec3::X);
    }

    #[test]
    fn root_visibility_is_restored_only_when_owned() {
        // No SimEntity is needed: this is the same gate used for static roots.
        let mut static_root = Strategic::new(Shape::Square, Color::WHITE, 20.0);
        let mut visible = Visibility::Visible;
        assert!(gate_model(&mut static_root, &mut visible, true, false));
        assert_eq!(visible, Visibility::Hidden);
        assert!(static_root.symbol);
        assert!(static_root.stands_in());
        assert!(gate_model(&mut static_root, &mut visible, false, false));
        assert!(!static_root.stands_in());
        assert_eq!(visible, Visibility::Visible);
        let mut hidden = Visibility::Hidden;
        assert!(!gate_model(&mut static_root, &mut hidden, true, false));
        assert_eq!(hidden, Visibility::Hidden);
        assert_eq!(static_root.owned_visibility, None);
        assert!(!static_root.stands_in(), "a root something else hid is not drawn as its symbol either");
    }

    #[test]
    fn ui_geometry_is_viewport_local_and_unscaled() {
        let (pos, size) = icon_node_geometry(Vec2::new(500.0, 350.0), Vec2::new(100.0, 50.0), 20.0, 2.0);
        assert_eq!(pos, Vec2::new(195.0, 145.0));
        assert_eq!(size, 10.0);
    }

    #[test]
    fn shapes_by_role() {
        assert_eq!(shape_for("Craft", true), Shape::Arrow);
        assert_eq!(shape_for("shipyard", false), Shape::Square);
        assert_eq!(shape_for("Craft", false), Shape::Square);
        assert_eq!(shape_for("freighter", true), Shape::Circle);
        assert!(icon_size(Shape::Arrow, 30.0) < icon_size(Shape::Arrow, 300.0));
    }

    #[test]
    fn masks_have_a_solid_centre_and_clear_corners() {
        for s in [Shape::Arrow, Shape::Square, Shape::Circle] {
            assert!(inside(s, 0.0, 0.3) > 3.0, "{s:?} centre");
            assert!(inside(s, 0.98, 0.98) < 0.0, "{s:?} corner");
        }
        // The arrow points up: its tip region is inside, the bottom middle (notch) not.
        assert!(inside(Shape::Arrow, 0.0, -0.8) > 0.0);
        assert!(inside(Shape::Arrow, 0.0, 0.7) < 0.0);
    }

    #[test]
    fn stacking_is_by_id_order_and_screen_distance() {
        let eye = Vec3::new(0.0, 5000.0, 0.0);
        let fwd = Vec3::NEG_Y;
        let focal = 700.0;
        // 5000 up: 1 px is ~7 world units, so the radius is ~200 units.
        let near = |x: f32| Vec3::new(x, 0.0, 0.0);
        let out = stack(&[(EntityId(3), near(150.0)), (EntityId(1), near(0.0)), (EntityId(2), near(5000.0))], eye, fwd, focal, STACK_RADIUS_PX);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].leader, EntityId(1));
        assert_eq!(out[0].members, vec![EntityId(1), EntityId(3)]);
        assert_eq!(out[1].members, vec![EntityId(2)]);
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;
    use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo};
    use crate::app::configure_sets;
    use crate::render::units::add_view_systems;
    use crate::shared::local_player::LocalPlayer;
    use crate::sim_link::{SimLink, SimLinkPlugin};
    use crate::shared::team_colours::TeamColours;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;
    use sta_sim::PlayerId;
    use sta_sim::command::LocalRouter;
    use sta_sim::fake::ScriptedSource;

    fn rig(text: &str, local: Option<PlayerId>, cam_y: f32) -> App {
        let mut app = App::new();
        let db = sta_content::ContentDb::builder().build().unwrap();
        let source = ScriptedSource::from_json5(text, &db).unwrap();
        app.add_plugins(MinimalPlugins)
            .add_plugins(bevy::transform::TransformPlugin)
            .add_plugins(AssetPlugin::default())
            .init_asset::<Image>()
            .init_resource::<Selection>()
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 30.0)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(LocalPlayer(local))
            .insert_resource(crate::shared::settings::Settings { strategic_icons: true, ..default() })
            .insert_resource(TeamColours(vec![("e".into(), Color::WHITE), ("b".into(), Color::srgb(0.0, 0.0, 1.0)), ("r".into(), Color::srgb(1.0, 0.0, 0.0))]))
            .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(1)));
        configure_sets(&mut app);
        add_view_systems(&mut app);
        app.add_plugins(StrategicPlugin);
        let mut projection = PerspectiveProjection::default();
        projection.update(1280.0, 720.0);
        let camera = Camera {
            computed: ComputedCameraValues {
                clip_from_view: projection.get_clip_from_view(),
                target_info: Some(RenderTargetInfo { physical_size: UVec2::new(1280, 720), scale_factor: 1.0 }),
                ..default()
            },
            ..default()
        };
        app.world_mut().spawn((Camera3d::default(), camera, Projection::Perspective(projection), Transform::from_xyz(0.0, cam_y, 0.0).looking_to(Vec3::NEG_Y, Vec3::NEG_Z)));
        app
    }

    fn unit(id: u32, owner: u32, x: f32, y: f32, z: f32) -> String {
        format!("{{ id: {id}, owner: {owner}, hull: 100, rails: [{{ at: 0, pos: {{ x: {x}, y: {y}, z: {z} }} }}] }}")
    }

    fn world(units: &[String]) -> String {
        format!("{{ units: [{}] }}", units.join(","))
    }

    fn view(app: &App) -> &StrategicView {
        app.world().resource::<StrategicView>()
    }

    fn visible(app: &mut App, id: u32) -> Visibility {
        let mut q = app.world_mut().query::<(&SimEntity, &Visibility)>();
        *q.iter(app.world()).find(|(s, _)| s.0 == EntityId(id)).unwrap().1
    }

    fn camera_height(app: &mut App, y: f32) {
        let mut q = app.world_mut().query_filtered::<&mut Transform, With<Camera3d>>();
        q.single_mut(app.world_mut()).unwrap().translation.y = y;
        app.update();
    }

    fn static_state(app: &mut App, root: Entity) -> (Visibility, bool, f32, Display) {
        let s = app.world().get::<Strategic>(root).unwrap();
        let visibility = *app.world().get::<Visibility>(root).unwrap();
        let symbol = s.symbol;
        let shown = s.shown;
        let mut icons = app.world_mut().query::<(&Icon, &Node)>();
        let display = icons.iter(app.world()).find(|(i, _)| i.target == root).unwrap().1.display;
        (visibility, symbol, shown, display)
    }

    fn icon_and_ring_colours(app: &mut App, root: Entity) -> (Color, Color) {
        let mut icons = app.world_mut().query::<(&Icon, &ImageNode)>();
        let (icon, image) = icons.iter(app.world()).find(|(i, _)| i.target == root).unwrap();
        (image.color, app.world().get::<ImageNode>(icon.outline).unwrap().color)
    }

    #[test]
    fn strategic_ring_tracks_owner_mark_and_preserves_custom_icon_tint() {
        let mut app = rig(&world(&[unit(1, 0, 200.0, 0.0, 0.0)]), None, 2500.0);
        let owned = app.world_mut().spawn((
            Strategic::new(Shape::Arrow, Color::WHITE, 20.0),
            UnitOwner(PlayerId(0)),
            Transform::default(),
            Visibility::Inherited,
        )).id();
        let custom = Color::srgb(0.8, 0.4, 0.2);
        let static_root = app.world_mut().spawn((
            Strategic::new(Shape::Square, custom, 20.0),
            Transform::from_xyz(100.0, 0.0, 0.0),
            Visibility::Inherited,
        )).id();
        let map_root = app.world_mut().spawn((
            Strategic::new(Shape::Arrow, custom, 20.0),
            SimEntity(EntityId(1)),
            Transform::from_xyz(200.0, 0.0, 0.0),
            Visibility::Inherited,
        )).id();
        app.update();
        app.update();
        let blue = Color::srgb(0.0, 0.0, 1.0);
        assert_eq!(icon_and_ring_colours(&mut app, owned), (blue, blue));
        assert_eq!(icon_and_ring_colours(&mut app, static_root), (custom, custom));
        assert_eq!(icon_and_ring_colours(&mut app, map_root), (blue, blue));

        app.world_mut().entity_mut(owned).insert(UnitOwner(PlayerId(1)));
        app.update();
        let red = Color::srgb(1.0, 0.0, 0.0);
        assert_eq!(icon_and_ring_colours(&mut app, owned), (red, red));

        let green = Color::srgb(0.0, 1.0, 0.0);
        app.world_mut().resource_mut::<TeamColours>().0[2].1 = green;
        app.update();
        assert_eq!(icon_and_ring_colours(&mut app, owned), (green, green));
        assert_eq!(icon_and_ring_colours(&mut app, static_root), (custom, custom));
        assert_eq!(icon_and_ring_colours(&mut app, map_root), (blue, blue));

        app.world_mut().entity_mut(owned).insert(UnitOwner(sta_sim::world::NEUTRAL));
        app.update();
        assert_eq!(icon_and_ring_colours(&mut app, owned), (Color::WHITE, Color::WHITE));
    }

    #[test]
    fn static_roots_handoff_exclusively_at_projected_thresholds() {
        let mut app = rig(&world(&[]), None, 1600.0);
        let small = app.world_mut().spawn((Strategic::new(Shape::Arrow, Color::WHITE, 20.0), Transform::default(), Visibility::Inherited)).id();
        let large = app.world_mut().spawn((Strategic::new(Shape::Square, Color::WHITE, 300.0), Transform::from_xyz(400.0, 0.0, 0.0), Visibility::Inherited)).id();
        app.update();
        app.update();
        assert_eq!(static_state(&mut app, small), (Visibility::Inherited, false, 0.0, Display::None));
        camera_height(&mut app, 2500.0); // ~6.8 px for the small root
        assert_eq!(static_state(&mut app, small), (Visibility::Hidden, true, 1.0, Display::Flex));
        assert_eq!(static_state(&mut app, large), (Visibility::Inherited, false, 0.0, Display::None));
        camera_height(&mut app, 2100.0); // ~8.1 px: retain symbol
        assert_eq!(static_state(&mut app, small), (Visibility::Hidden, true, 1.0, Display::Flex));
        camera_height(&mut app, 1800.0); // ~9.5 px: still symbol
        assert_eq!(static_state(&mut app, small), (Visibility::Hidden, true, 1.0, Display::Flex));
        camera_height(&mut app, 1600.0); // >10 px: restore model
        assert_eq!(static_state(&mut app, small), (Visibility::Inherited, false, 0.0, Display::None));
    }

    /// RND-27: a camera-distance sweep, up and back, over every class and several
    /// sizes (and the culling distance, which a tall camera reaches with the lateral
    /// offsets): in no frame are the model and the symbol both drawn, and the model
    /// is drawn exactly when the object is not a symbol.
    #[test]
    fn distance_sweep_has_no_frame_with_both_model_and_symbol() {
        let mut app = rig(&world(&[]), None, 100.0);
        let kinds = [(Shape::Arrow, 15.0), (Shape::Arrow, 90.0), (Shape::Arrow, 220.0), (Shape::Square, 40.0), (Shape::Square, 320.0), (Shape::Circle, 25.0)];
        let roots: Vec<Entity> = kinds
            .iter()
            .enumerate()
            .map(|(i, (shape, r))| {
                app.world_mut().spawn((Strategic::new(*shape, Color::WHITE, *r), Transform::from_xyz(i as f32 * 900.0 - 2200.0, 0.0, 0.0), Visibility::Inherited)).id()
            })
            .collect();
        app.update();
        app.update();
        let heights: Vec<f32> = (0..400).map(|i| 100.0 + i as f32 * 60.0).collect();
        let mut seen_symbol = [false; 6];
        let mut seen_model = [false; 6];
        for y in heights.iter().chain(heights.iter().rev()) {
            camera_height(&mut app, *y);
            for (i, root) in roots.iter().enumerate() {
                let (visibility, symbol, _, display) = static_state(&mut app, *root);
                let model = visibility != Visibility::Hidden;
                assert!(!(model && display == Display::Flex), "both drawn: class {i} at height {y}");
                assert_eq!(model, !symbol, "model drawn iff not a symbol: class {i} at height {y}");
                seen_symbol[i] |= symbol;
                seen_model[i] |= !symbol;
            }
        }
        assert!(seen_symbol.iter().all(|s| *s) && seen_model.iter().all(|m| *m), "the sweep crosses every handoff");
    }

    #[test]
    fn culled_objects_hand_to_their_symbol_and_return_through_the_band() {
        // Camera 1000 up counts 250 (a quarter): lateral offset sets the distance.
        let mut app = rig(&world(&[]), None, 1000.0);
        let far = app.world_mut().spawn((Strategic::new(Shape::Square, Color::WHITE, 5000.0), Transform::from_xyz(0.0, 0.0, 0.0), Visibility::Inherited)).id();
        app.update();
        app.update();
        let place = |app: &mut App, x: f32| {
            app.world_mut().entity_mut(far).insert(Transform::from_xyz(x, 0.0, 0.0));
            app.update();
            app.update();
        };
        // Huge on screen: only the distance decides, the handoff distance being the culling
        // distance times the symbol factor. d = sqrt(x^2 + 250^2).
        let k = crate::render::cull::SYMBOL_DISTANCE_FACTOR;
        let (cull, band) = (2800.0 * k, 2520.0 * k);
        let d = |x: f32| (x * x + 250.0f32 * 250.0).sqrt();
        place(&mut app, 2000.0 * k);
        assert!(d(2000.0 * k) < band);
        assert!(!app.world().get::<Strategic>(far).unwrap().symbol);
        place(&mut app, cull);
        assert!(d(cull) >= cull);
        assert!(app.world().get::<Strategic>(far).unwrap().symbol);
        place(&mut app, 2600.0 * k); // inside the handoff distance, inside the band
        assert!(d(2600.0 * k) > band && d(2600.0 * k) < cull);
        assert!(app.world().get::<Strategic>(far).unwrap().symbol);
        place(&mut app, 2400.0 * k);
        assert!(d(2400.0 * k) < band);
        assert!(!app.world().get::<Strategic>(far).unwrap().symbol);
        assert!(app.world().resource::<CullStats>().objects >= 1);
    }

    #[test]
    fn hidden_static_root_stays_hidden_and_camera_loss_restores_owned_visibility() {
        let mut app = rig(&world(&[]), None, 300.0);
        let hidden = app.world_mut().spawn((Strategic::new(Shape::Square, Color::WHITE, 20.0), Transform::default(), Visibility::Hidden)).id();
        let owned = app.world_mut().spawn((Strategic::new(Shape::Arrow, Color::WHITE, 20.0), Transform::from_xyz(200.0, 0.0, 0.0), Visibility::Visible)).id();
        app.update();
        *app.world_mut().resource_mut::<Mode>() = Mode::Always;
        app.update();
        assert_eq!(static_state(&mut app, hidden), (Visibility::Hidden, true, 0.0, Display::None));
        assert_eq!(static_state(&mut app, owned), (Visibility::Hidden, true, 1.0, Display::Flex));
        *app.world_mut().resource_mut::<Mode>() = Mode::Off;
        app.update();
        assert_eq!(static_state(&mut app, hidden), (Visibility::Hidden, false, 0.0, Display::None));
        assert_eq!(static_state(&mut app, owned), (Visibility::Visible, false, 0.0, Display::None));
        *app.world_mut().resource_mut::<Mode>() = Mode::Always;
        app.update();
        let mut q = app.world_mut().query_filtered::<Entity, With<Camera3d>>();
        let camera = q.single(app.world()).unwrap();
        app.world_mut().despawn(camera);
        app.update();
        assert_eq!(static_state(&mut app, hidden), (Visibility::Hidden, false, 0.0, Display::None));
        assert_eq!(static_state(&mut app, owned), (Visibility::Visible, false, 0.0, Display::None));
    }

    #[test]
    fn spread_units_each_get_an_icon_and_a_height_bar() {
        let us = [unit(1, 1, -2000.0, 0.0, 0.0), unit(2, 1, 0.0, 120.0, 0.0), unit(3, 2, 2000.0, 40.0, 500.0)];
        let mut app = rig(&world(&us), None, 6000.0);
        app.update();
        app.update();
        let v = view(&app);
        assert!(v.active);
        assert_eq!(v.icons.len(), 3);
        assert!(v.icons.iter().all(|i| i.count() == 1));
        assert_eq!(v.bars.len(), 3);
        let lens: Vec<f32> = v.bars.iter().map(|b| b.length()).collect();
        assert_eq!(lens, vec![0.0, 120.0, 40.0]);
        assert!(v.bars.iter().all(|b| b.bottom.y == 0.0 && b.bottom.x == b.top.x));
    }

    #[test]
    fn close_units_merge_and_split_again() {
        // Three units within ~120 units of each other merge; one moved away splits off.
        let us = [
            unit(1, 1, 0.0, 0.0, 0.0),
            unit(2, 1, 100.0, 0.0, 0.0),
            unit(3, 1, 120.0, 0.0, 0.0),
        ];
        let mut app = rig(&world(&us), None, 6000.0);
        app.update();
        app.update();
        let v = view(&app);
        assert_eq!(v.icons.len(), 1);
        assert_eq!(v.icons[0].count(), 3);
        assert_eq!(v.icons[0].leader, EntityId(1));
        assert_eq!(v.folded.len(), 2);
        // `place` rewrites transforms each frame, so check the split on the pure function.
        let eye = Vec3::new(0.0, 6000.0, 0.0);
        let near = stack(&[(EntityId(1), Vec3::ZERO), (EntityId(3), Vec3::new(4000.0, 0.0, 0.0))], eye, Vec3::NEG_Y, 700.0, STACK_RADIUS_PX);
        assert_eq!(near.len(), 2);
    }

    /// The setting is off by default and then every ship and station stays a model at any zoom; Tab offers no icon mode.
    #[test]
    fn with_the_icon_setting_off_models_stay_at_every_zoom() {
        assert!(!crate::shared::settings::Settings::default().strategic_icons);
        assert!(!icons_enabled(None));
        assert!(!icons_enabled(Some(&crate::shared::settings::Settings::default())));
        let us = [unit(1, 1, 0.0, 0.0, 0.0)];
        for height in [300.0, 6000.0, 60000.0] {
            let mut app = rig(&world(&us), None, height);
            app.insert_resource(crate::shared::settings::Settings::default());
            app.update();
            app.update();
            assert!(view(&app).icons.is_empty(), "no icon at {height}");
            assert_eq!(visible(&mut app, 1), Visibility::Inherited, "the model stays at {height}");
            *app.world_mut().resource_mut::<Mode>() = Mode::Always;
            app.update();
            assert_eq!(visible(&mut app, 1), Visibility::Inherited, "even if a mode was left on Always");
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Tab);
            *app.world_mut().resource_mut::<Mode>() = Mode::Auto;
            app.update();
            // The mode cycles on the release.
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.clear();
            keys.release(KeyCode::Tab);
            app.update();
            assert_eq!(*app.world().resource::<Mode>(), Mode::Auto, "Tab offers no icon mode");
        }
    }

    /// Tab cycles the icon mode when it is let go, and not when it laid the points of a move path.
    #[test]
    fn tab_cycles_the_icons_on_release_unless_it_laid_waypoints() {
        let us = [unit(1, 1, 0.0, 0.0, 0.0)];
        let mut app = rig(&world(&us), None, 300.0);
        app.init_resource::<crate::shared::selection::WaypointPath>();
        app.update();
        let tab = |app: &mut App, down: bool| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.clear();
            if down { keys.press(KeyCode::Tab) } else { keys.release(KeyCode::Tab) }
        };
        let before = *app.world().resource::<Mode>();
        tab(&mut app, true);
        app.update();
        assert_eq!(*app.world().resource::<Mode>(), before, "nothing on the press");
        tab(&mut app, false);
        app.update();
        let after = *app.world().resource::<Mode>();
        assert_ne!(after, before, "the release cycles the mode");
        tab(&mut app, true);
        app.update();
        app.world_mut().resource_mut::<crate::shared::selection::WaypointPath>().laid = true;
        tab(&mut app, false);
        app.update();
        assert_eq!(*app.world().resource::<Mode>(), after, "a release that laid waypoints keeps the mode");
        // A press another handler took (the editor clears Tab's press for its Back key): its release keeps the mode.
        app.world_mut().resource_mut::<crate::shared::selection::WaypointPath>().laid = false;
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.clear();
            keys.press(KeyCode::Tab);
            let _ = keys.clear_just_pressed(KeyCode::Tab);
        }
        app.update();
        tab(&mut app, false);
        app.update();
        assert_eq!(*app.world().resource::<Mode>(), after, "a release whose press was taken keeps the mode");
        // So does a press that builds a selected producer's item.
        app.insert_resource(crate::shared::keys::BuildKeys(vec![KeyCode::Tab]));
        tab(&mut app, true);
        app.update();
        app.insert_resource(crate::shared::keys::BuildKeys::default());
        tab(&mut app, false);
        app.update();
        assert_eq!(*app.world().resource::<Mode>(), after, "a build key keeps the mode");
    }

    #[test]
    fn strategic_mode_toggles_icons_and_models() {
        let us = [unit(1, 1, 0.0, 0.0, 0.0)];
        let mut low = rig(&world(&us), None, 300.0);
        low.update();
        low.update();
        assert!(!view(&low).active);
        assert!(view(&low).icons.is_empty() && view(&low).bars.is_empty());
        assert_eq!(visible(&mut low, 1), Visibility::Inherited);
        *low.world_mut().resource_mut::<Mode>() = Mode::Always;
        low.update();
        assert!(view(&low).active);
        assert_eq!(view(&low).icons.len(), 1);
        assert_eq!(visible(&mut low, 1), Visibility::Hidden);
        *low.world_mut().resource_mut::<Mode>() = Mode::Off;
        low.update();
        assert!(!view(&low).active);
        assert_eq!(visible(&mut low, 1), Visibility::Inherited);
        let mut high = rig(&world(&us), None, 6000.0);
        high.update();
        high.update();
        assert!(view(&high).active);
        assert_eq!(visible(&mut high, 1), Visibility::Hidden);
    }

    /// While a cineractive runs nothing is a symbol (no icon node, grid, height bar or
    /// fleet number), however high or far the camera; the model shows. The icon state is
    /// back as soon as the cutscene ends.
    #[test]
    fn a_cineractive_draws_models_only() {
        let us = [unit(1, 1, 0.0, 0.0, 0.0), unit(2, 1, 20.0, 0.0, 0.0)];
        let mut app = rig(&world(&us), None, 9000.0);
        app.update();
        app.update();
        assert!(view(&app).active);
        assert_eq!(visible(&mut app, 1), Visibility::Hidden);
        app.insert_resource(crate::shared::run::CineractiveState { on: true, skippable: true });
        app.update();
        assert!(!view(&app).active);
        assert!(view(&app).icons.is_empty() && view(&app).bars.is_empty() && view(&app).folded.is_empty());
        assert_eq!(visible(&mut app, 1), Visibility::Inherited);
        assert_eq!(visible(&mut app, 2), Visibility::Inherited);
        let mut icons = app.world_mut().query::<(&Icon, &Node)>();
        assert!(icons.iter(app.world()).all(|(_, n)| n.display == Display::None));
        // Over: the hand-off decides again.
        app.insert_resource(crate::shared::run::CineractiveState::default());
        app.update();
        assert!(view(&app).active);
        assert_eq!(visible(&mut app, 1), Visibility::Hidden);
    }

    /// The player's Always choice is kept through a cutscene (the stored mode is not
    /// touched) and comes back with its end, even from a camera low enough for Auto to
    /// draw models.
    #[test]
    fn the_players_always_choice_survives_a_cineractive() {
        let us = [unit(1, 1, 0.0, 0.0, 0.0)];
        let mut app = rig(&world(&us), None, 300.0);
        *app.world_mut().resource_mut::<Mode>() = Mode::Always;
        app.update();
        app.update();
        assert!(view(&app).active);
        assert_eq!(visible(&mut app, 1), Visibility::Hidden);
        app.insert_resource(crate::shared::run::CineractiveState { on: true, skippable: true });
        app.update();
        assert_eq!(*app.world().resource::<Mode>(), Mode::Always);
        assert!(!view(&app).active && view(&app).icons.is_empty());
        assert_eq!(visible(&mut app, 1), Visibility::Inherited);
        app.insert_resource(crate::shared::run::CineractiveState::default());
        app.update();
        assert_eq!(*app.world().resource::<Mode>(), Mode::Always);
        assert!(view(&app).active);
        assert_eq!(view(&app).icons.len(), 1);
        assert_eq!(visible(&mut app, 1), Visibility::Hidden);
    }

    fn cineractive(app: &mut App, on: bool) {
        app.insert_resource(crate::shared::run::CineractiveState { on, skippable: on });
        app.update();
    }

    /// In a cineractive of a game that culls by distance (Armada II family) a model is whole
    /// inside the culling distance and gone past it, with no symbol either way; the script's
    /// distance replaces the file's; out of the cutscene the same objects are symbols past the
    /// handoff distance, which is later than the culling distance.
    #[test]
    fn a_cineractive_culls_models_at_the_object_culling_distance_without_symbols() {
        // Camera 9000 up, so the distance counts a quarter of it (2250): x = 1000 is 2462 away
        // (inside 2800), x = 4000 is 4590 away.
        let us = [unit(1, 1, 1000.0, 0.0, 0.0), unit(2, 1, 4000.0, 0.0, 0.0)];
        let mut app = rig(&world(&us), None, 9000.0);
        app.update();
        app.update();
        cineractive(&mut app, true);
        assert_eq!(visible(&mut app, 1), Visibility::Inherited);
        assert_eq!(visible(&mut app, 2), Visibility::Hidden, "past the culling distance: not drawn");
        assert!(!view(&app).active && view(&app).icons.is_empty(), "and no symbol takes its place");
        // A script's distance: 5000 brings the far one back, 1200 takes the near one away.
        app.world_mut().resource_mut::<ScriptView>().cull = Some(5000.0);
        app.update();
        assert_eq!(visible(&mut app, 2), Visibility::Inherited);
        app.world_mut().resource_mut::<ScriptView>().cull = Some(1200.0);
        app.update();
        assert_eq!(visible(&mut app, 1), Visibility::Hidden);
        app.world_mut().resource_mut::<ScriptView>().cull = None;
        // The cutscene's end: the models are small at that height, so both are symbols again.
        cineractive(&mut app, false);
        assert_eq!(visible(&mut app, 1), Visibility::Hidden);
        assert_eq!(visible(&mut app, 2), Visibility::Hidden);
        assert_eq!(view(&app).icons.len(), 2);
    }

    /// The cineractive far plane: a script's `SetClippingDistance` replaces the executable's constant,
    /// and a game with no object culling (Armada I) is limited by it alone.
    #[test]
    fn a_cineractive_far_plane_hides_what_lies_wholly_past_it() {
        let us = [unit(1, 1, 0.0, 0.0, 0.0)];
        // Armada I: far plane 1000, no culling by distance.
        let mut a1 = rig(&world(&us), None, 1200.0);
        *a1.world_mut().resource_mut::<CullParams>() = CullParams {
            object_culling: false,
            cineractive_far: crate::render::cull::CINERACTIVE_FAR_A1,
            ..CullParams::default()
        };
        a1.update();
        a1.update();
        cineractive(&mut a1, true);
        assert_eq!(visible(&mut a1, 1), Visibility::Hidden, "1200 away is past 1000");
        camera_height(&mut a1, 900.0);
        assert_eq!(visible(&mut a1, 1), Visibility::Inherited);
        // Armada II: the far plane is a script's.
        let mut a2 = rig(&world(&us), None, 6000.0);
        a2.update();
        a2.update();
        cineractive(&mut a2, true);
        assert_eq!(visible(&mut a2, 1), Visibility::Inherited);
        a2.world_mut().resource_mut::<ScriptView>().far = Some(4000.0);
        a2.update();
        assert_eq!(visible(&mut a2, 1), Visibility::Hidden, "6000 is past a script's 4000");
    }

    /// Normal play: the swap to a symbol is later than the culling distance by the named factor.
    #[test]
    fn the_symbol_handoff_is_later_than_the_culling_distance() {
        // Camera low (300): x = 3000 is about 3015 away: past the culling distance of 2800,
        // inside the handoff distance (3500). Its projected size is above the pixel threshold
        // for a large static root, so only the distance decides.
        let mut app = rig(&world(&[]), None, 300.0);
        let root = app.world_mut().spawn((Strategic::new(Shape::Square, Color::WHITE, 4000.0), Transform::from_xyz(3000.0, 0.0, 0.0), Visibility::Inherited)).id();
        app.update();
        app.update();
        assert!(!static_state(&mut app, root).1, "a model at 3015, past 2800");
        app.world_mut().get_mut::<Transform>(root).unwrap().translation.x = 3600.0;
        app.update();
        app.update();
        assert!(static_state(&mut app, root).1, "a symbol at 3612, past 3500");
    }

    /// A class with `renderIgnoreCameraDistance` stays a model at any distance, however small, and in a cineractive;
    /// the player's own choice of symbols still counts.
    #[test]
    fn a_class_drawn_at_any_distance_keeps_its_model() {
        let mut app = rig(&world(&[]), None, 300.0);
        let mut spawn = |any: bool| {
            let icon = Strategic::new(Shape::Square, Color::WHITE, 20.0).with_any_distance(any);
            app.world_mut().spawn((icon, Transform::from_xyz(9000.0, 0.0, 0.0), Visibility::Inherited)).id()
        };
        let (set, plain) = (spawn(true), spawn(false));
        app.update();
        app.update();
        assert!(!static_state(&mut app, set).1, "a model at 9000");
        assert!(static_state(&mut app, plain).1, "a symbol at 9000");
        cineractive(&mut app, true);
        let drawn = |app: &App, e| *app.world().get::<Visibility>(e).unwrap() != Visibility::Hidden;
        assert!(drawn(&app, set) && !drawn(&app, plain), "the culling distance hides the other class only");
        cineractive(&mut app, false);
        *app.world_mut().resource_mut::<Mode>() = Mode::Always;
        app.update();
        assert!(static_state(&mut app, set).1, "symbols asked for");
    }

    #[test]
    fn only_units_visible_to_the_local_player_get_icons() {
        // Unit 2 (player 2) is far outside player 1's sight; 1 and 3 are mine.
        let us = [unit(1, 1, 0.0, 0.0, 0.0), unit(2, 2, 90000.0, 0.0, 90000.0), unit(3, 1, 2000.0, 0.0, 0.0)];
        let mut all = rig(&world(&us), None, 6000.0);
        all.update();
        all.update();
        assert_eq!(view(&all).icons.len(), 2);
        let mut q = all.world_mut().query::<(&SimEntity, &Strategic)>();
        assert_eq!(q.iter(all.world()).find(|(e, _)| e.0 == EntityId(2)).unwrap().1.shown, 0.0);
        let mut mine = rig(&world(&us), Some(PlayerId(1)), 6000.0);
        mine.update();
        mine.update();
        let drawn: Vec<EntityId> = view(&mine).icons.iter().flat_map(|icon| icon.members.iter().copied()).collect();
        let seen: Vec<EntityId> = mine.world().resource::<SimLink>().curr().visible_to(PlayerId(1)).iter().map(|u| u.id).collect();
        assert!(drawn.iter().all(|id| seen.contains(id)));
        assert_eq!(drawn, vec![EntityId(1), EntityId(3)]);
    }

    /// The front end's menu scene is a model view: no grid, no symbols, no handoff, however far
    /// out its camera is; the match's map view (no `MenuSceneOpen`) has them again.
    #[test]
    fn the_menu_scene_has_no_grid_symbols_or_handoff() {
        let link = |text: &str| {
            let db = sta_content::ContentDb::builder().build().unwrap();
            SimLink::new(Box::new(ScriptedSource::from_json5(text, &db).unwrap()), Box::new(LocalRouter::new()), PlayerId(1))
        };
        let mut app = rig(&world(&[unit(1, 1, 0.0, 0.0, 0.0)]), None, 6000.0);
        app.update();
        app.update();
        assert!(view(&app).active, "the match view shows its grid this far out");
        let icons = |app: &mut App| app.world_mut().query::<&Icon>().iter(app.world()).count();
        let ships = |app: &mut App| app.world_mut().query::<&SimEntity>().iter(app.world()).count();
        assert!(icons(&mut app) > 0);
        // The menu scene opens: its sim replaces the match's.
        app.insert_resource(MenuSceneOpen).insert_resource(link(&world(&[unit(2, 1, 0.0, 0.0, 0.0), unit(3, 1, 9.0, 0.0, 0.0)])));
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(ships(&mut app), 2, "the scene's ships are there");
        assert!(!view(&app).active, "no grid behind the menu");
        assert!(view(&app).icons.is_empty() && view(&app).bars.is_empty());
        // Icons that existed before the scene opened are the match's; the scene adds none.
        let before = icons(&mut app);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(icons(&mut app), before, "the scene's ships get no symbols");
        let mut hidden = app.world_mut().query_filtered::<&Visibility, With<SimEntity>>();
        assert!(hidden.iter(app.world()).all(|v| *v != Visibility::Hidden), "no ship is swapped for a symbol");
        // Back to a match.
        app.world_mut().remove_resource::<MenuSceneOpen>();
        for _ in 0..3 {
            app.update();
        }
        assert!(view(&app).active, "the match view has its grid again");
    }
}

#[cfg(test)]
#[path = "strategic_gpu.rs"]
mod gpu_tests;
