//! Armada I's bridge scene: the race's bridge picture, with a mission's `PlayBridgeMovie` clip or the
//! running cutscene in its screen opening.
//!
//! **What the opening shows** (read from the executable, static; each row also seen on the original):
//!
//! | `ShowBridgeScene` | `ShowBridgeOnScreen` | clip | picture |
//! |---|---|---|---|
//! | on | off | any | frame; the cutscene re-rendered in the opening ([`view`]), over a clip |
//! | on | on | playing | frame; the clip stretched to the opening |
//! | on | on | none | frame; what the opening showed last, still (black if nothing yet) |
//! | off | any | playing | the clip at the opening's place over the full-window cutscene, no frame |
//! | off | any | none | nothing: the cutscene fills the window |
//!
//! The original's bridge belongs to the cineractive view, so STA64 draws the frame without a clip only
//! while a cineractive is on; outside one a clip plays framed as before, whatever
//! `ShowBridgeOnScreen` says. `PlayBridgeMovie` draws into the bridge display's screen rectangle and
//! `PlayCinematicMovie` into the HUD's cinematic panel (read from the executable, static). STA64's
//! Armada I mission API exposes only the first, so it plays an Armada I mission's in-panel movie here
//! ([`BridgeScreen`]) and leaves the HUD's panel to Armada II. Other games' bridges: not examined.
//!
//! **Layout.** STA64 lays the scene out on the cfg canvas ([`CANVAS`] by default), places the opening at
//! [`movie_rect`] (read from the executable, static) and draws the frame art over it with
//! [`WINDOW_KEY`] keyed transparent (measured). The frame is the race's `<p>bridge_panel` sprite
//! (`<p>bridgeBackground`, `<p>bridgeBackgroundSize` and `<p>bridgeBackground_<n>` of the gui cfg;
//! `<p>` by the bridge type of `SetBridgeSceneRace`). The group keeps its aspect and is centred as a
//! whole on other window aspects (the stock look rule, ADR 0008; the player's decision of 2026-11-19:
//! "i'd like the bridge sprites to be centered on the screen in letterbox format"), black around it,
//! bars left and right or above and below; nothing of the scene shows in the bars (the original is
//! 4:3 only: measured). One transform ([`SceneFit`]) places the pieces and the opening, with every
//! edge on a whole physical pixel. The numbered `<p>bridgeLayer<n>` sprites draw over the frame,
//! including the Borg bridge's additive sweeps, using the flipbooks in the installed sprite table.
//!
//! **Fallback.** No frame art (a mod without the sprites or the cfg keys, no install): a clip is
//! drawn on black at its own aspect over the whole window, the cutscene stays full window, and the
//! reason is logged once.
//!
//! The framed scene covers the HUD and takes the pointer below it; it sits under the script's titles,
//! objectives panel, fade, the pause box and the in-game menu ([`BRIDGE_SCENE_Z`]), so those stay
//! visible and usable over it.

pub mod view;
mod layers;

use std::collections::HashMap;
use std::sync::Arc;

use bevy::image::CompressedImageFormats;
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::FocusPolicy;
use bevy::window::PrimaryWindow;
use sta_assets::a2fmt::spr::Skip;

use super::gui_sprites::{self, GuiImageSampling, GuiSprites};
use super::hud::HudConfig;
use super::hud::layout::R;
use super::hud::stock::layout::StockLayout;
use super::presentation::{BridgeState, CineractiveState, cutscene_running};
use super::radar_layers::{AdditiveImage, AdditiveImagePlugin};
use view::{BridgeLive, BridgeView};
use crate::app::GameSet;
use crate::media::{BridgeScreen, Movies};
use crate::sim_link::ContentRes;
use crate::viewer::Mounted;

/// The canvas of the scene where the gui cfg sets none.
pub const CANVAS: Vec2 = Vec2::new(640.0, 480.0);

/// Global z of the overlay: over the HUD (its panels are far below), under every presentation layer.
pub const BRIDGE_SCENE_Z: i32 = 800;

/// The colour keyed transparent in the frame art (measured; applied to this art only).
const WINDOW_KEY: [u8; 3] = [255, 0, 255];

/// The cfg key prefix of a bridge type: 1 Federation, 2 Klingon, 3 Romulan, 4 Borg, the default scene
/// for any other.
pub fn prefix(race: Option<i32>) -> &'static str {
    match race {
        Some(1) => "f_",
        Some(2) => "k_",
        Some(3) => "r_",
        Some(4) => "b_",
        _ => "d_",
    }
}

/// The screen opening: where the clip or the live cutscene goes in the scene (`x y w h`), per bridge type; fixed in the executable
/// (read from the executable, static), not in any data file. TODO: a cfg key for mods.
pub fn movie_rect(race: Option<i32>) -> [f32; 4] {
    match race {
        Some(1) => [220.0, 10.0, 400.0, 200.0],
        Some(2) => [154.0, 128.0, 400.0, 200.0],
        Some(3) => [84.0, 148.0, 400.0, 200.0],
        Some(4) => [184.0, 126.0, 400.0, 200.0],
        _ => [62.0, 110.0, 400.0, 200.0],
    }
}

/// The scene on a window: the scene group (centred, aspect kept) and the clip's rectangle in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BridgeLayout {
    pub group: R,
    pub movie: R,
}

/// The canvas of the cfg the frame pieces are in (the clip rectangle follows it), [`CANVAS`] without one.
pub fn canvas_of(gui: Option<&sta_content::GuiLayout>) -> Vec2 {
    gui.map(|g| g.canvas).filter(|c| c.0 > 0 && c.1 > 0).map_or(CANVAS, |c| Vec2::new(c.0 as f32, c.1 as f32))
}

/// The one transform from the scene's canvas units to the window's physical pixels, for the frame
/// pieces and the clip alike: one scale (the largest that fits the window, aspect kept), the group
/// centred both ways, black bars on the sides that remain ("bridge sprites centered on the screen in
/// letterbox format": the player's decision of 2026-11-19; the stock look rule of ADR 0008, the group
/// moves only as a whole). Every edge lands on a whole physical pixel and is `origin + round(u * scale)`,
/// so two neighbours that share a canvas edge share the pixel edge (no gap, no overlap at any scale).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneFit {
    scale: f32,
    origin: Vec2,
    size: Vec2,
    canvas: Vec2,
}

impl SceneFit {
    /// `window` is in physical pixels.
    pub fn new(window: Vec2, canvas: Vec2) -> Self {
        let scale = (window.x / canvas.x).min(window.y / canvas.y);
        let size = (canvas * scale).round().min(window);
        let origin = ((window - size) / 2.0).floor().max(Vec2::ZERO);
        Self { scale, origin, size, canvas }
    }

    fn edge(&self, u: f32, axis: usize) -> f32 {
        let (o, size) = if axis == 0 { (self.origin.x, self.size.x) } else { (self.origin.y, self.size.y) };
        o + (u * self.scale).round().min(size)
    }

    /// A canvas rectangle (`x y w h`) in window pixels, its edges snapped.
    pub fn place(&self, [x, y, w, h]: [f32; 4]) -> R {
        let (l, r) = (self.edge(x, 0), self.edge(x + w, 0));
        let (t, b) = (self.edge(y, 1), self.edge(y + h, 1));
        R::new(l, t, r - l, b - t)
    }

    /// The whole canvas.
    pub fn group(&self) -> R {
        self.place([0.0, 0.0, self.canvas.x, self.canvas.y])
    }
}

/// The clip's rectangle is in the units of [`CANVAS`]; on a cfg canvas of another size it is
/// scaled with it, so it stays over the art's window. `window` is in physical pixels.
pub fn layout(window: Vec2, race: Option<i32>, canvas: Vec2) -> BridgeLayout {
    let fit = SceneFit::new(window, canvas);
    let [x, y, w, h] = movie_rect(race);
    let (kx, ky) = (canvas.x / CANVAS.x, canvas.y / CANVAS.y);
    BridgeLayout { group: fit.group(), movie: fit.place([x * kx, y * ky, w * kx, h * ky]) }
}

/// The largest rectangle of the picture's aspect that fits the window, centred.
fn fit_window(window: Vec2, picture: (u32, u32)) -> R {
    let (pw, ph) = (picture.0 as f32, picture.1 as f32);
    if pw <= 0.0 || ph <= 0.0 || window.x <= 0.0 || window.y <= 0.0 {
        return R::new(0.0, 0.0, window.x, window.y);
    }
    let scale = (window.x / pw).min(window.y / ph);
    let (w, h) = (pw * scale, ph * scale);
    R::new((window.x - w) / 2.0, (window.y - h) / 2.0, w, h)
}

#[derive(Debug)]
struct Art {
    frame: Vec<(usize, Handle<Image>, Rect)>,
    layers: Vec<Arc<layers::Layer>>,
}

/// The frame art of each bridge type, loaded once; `None` when it cannot be had (logged once per type).
#[derive(Resource, Default)]
pub struct BridgeArt {
    by_prefix: HashMap<&'static str, Option<Arc<Art>>>,
    cache: GuiSprites,
}

/// Why art could not be had: a transient cause (no cfg or install yet) is retried, one from the data is kept.
#[derive(Debug)]
pub struct ArtError {
    pub transient: bool,
    pub why: String,
}

impl ArtError {
    fn data(why: impl Into<String>) -> Self {
        Self { transient: false, why: why.into() }
    }
}

impl BridgeArt {
    /// The art of `prefix`, loaded on first use. A failure from the data is remembered and logged once;
    /// a transient one is retried at the next call.
    fn get(&mut self, prefix: &'static str, gui: Option<&sta_content::GuiLayout>, vfs: Option<&sta_vfs::Vfs>, images: &mut Assets<Image>) -> Option<Arc<Art>> {
        if !self.by_prefix.contains_key(prefix) {
            let loaded = match vfs {
                None => Err(ArtError { transient: true, why: "no install is mounted".to_owned() }),
                Some(v) => load_art(prefix, gui, v, images, &mut self.cache),
            };
            match loaded {
                Ok(art) => {
                    self.by_prefix.insert(prefix, Some(Arc::new(art)));
                }
                Err(e) if e.transient => return None,
                Err(e) => {
                    warn!("bridge scene: {}; no frame, a movie plays full screen on black", e.why);
                    self.by_prefix.insert(prefix, None);
                }
            }
        }
        self.by_prefix[prefix].clone()
    }
}

/// The overlay on screen and what it was built from.
#[derive(Resource, Default)]
pub struct BridgeOverlay {
    entity: Option<Entity>,
    built: Option<Built>,
    /// The picture the opening showed last, which `ShowBridgeOnScreen` keeps once no clip plays.
    last: Option<Handle<Image>>,
}

/// How the scene is laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The picture in the opening, the frame art over it, black around the group.
    Framed,
    /// `ShowBridgeScene` is off: the clip at the opening's place over the game picture.
    Bare,
    /// No frame art: the clip over the whole window, on black.
    Fullscreen,
}

/// The mode for the scene's state and whether its art could be had.
pub fn mode(shown: bool, art: bool) -> Mode {
    match (shown, art) {
        (true, true) => Mode::Framed,
        (false, _) => Mode::Bare,
        (true, false) => Mode::Fullscreen,
    }
}

/// What the opening shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// The playing clip.
    Clip,
    /// The cutscene, rendered for the opening.
    Live,
    /// What it showed last, still.
    Held,
}

/// The picture for the scene's state (the module's table), `None` when there is no scene to draw.
pub fn picture(state: &BridgeState, cineractive: bool, clip: bool) -> Option<Picture> {
    match (state.shown && cineractive, state.on_screen, clip) {
        (true, false, _) => Some(Picture::Live),
        (_, _, true) => Some(Picture::Clip),
        (true, true, false) => Some(Picture::Held),
        (false, _, false) => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Built {
    window: (u32, u32),
    race: Option<i32>,
    mode: Mode,
    picture: Picture,
    image: Option<AssetId<Image>>,
}

/// The clip's picture when there is no frame: fitted to the window as the picture's size is known.
#[derive(Component)]
struct FallbackPicture;

/// The screen the mission's clip is written to exists while an Armada I game runs.
pub fn provide_screen(
    mut commands: Commands,
    content: Option<Res<ContentRes>>,
    images: Option<ResMut<Assets<Image>>>,
    screen: Option<Res<BridgeScreen>>,
) {
    let a1 = content.is_some_and(|c| c.0.profile() == sta_content::Profile::Sta1Classic);
    match (a1, screen.is_some(), images) {
        (true, false, Some(mut images)) => {
            let blank = Image::new_fill(
                Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                TextureDimension::D2,
                &[0, 0, 0, 255],
                TextureFormat::Rgba8UnormSrgb,
                bevy::asset::RenderAssetUsages::default(),
            );
            commands.insert_resource(BridgeScreen { image: images.add(blank) });
        }
        (false, true, _) => commands.remove_resource::<BridgeScreen>(),
        _ => {}
    }
}

/// The art of one bridge type: every `<p>bridgeBackground_<n>` piece of the cfg cropped from its
/// sprite `<name>.<n>` of `gui_global.spr`, with the window colour keyed out. `None` (and a log
/// line) when the cfg has no pieces, the table lacks a sprite or a texture is missing.
fn load_art(
    prefix: &str,
    gui: Option<&sta_content::GuiLayout>,
    vfs: &sta_vfs::Vfs,
    images: &mut Assets<Image>,
    cache: &mut GuiSprites,
) -> Result<Art, ArtError> {
    let gui = gui.ok_or(ArtError { transient: true, why: "no gui cfg yet".to_owned() })?;
    let layout = StockLayout::new(gui, canvas_of(Some(gui)));
    let pieces = layout.pieces(&format!("{prefix}bridgeBackground"));
    if pieces.is_empty() {
        return Err(ArtError::data(format!("the gui cfg has no `{prefix}bridgeBackground` pieces")));
    }
    let table = gui_sprites::read_table(vfs, "sprites/gui_global.spr");
    let mut frame = Vec::new();
    for piece in pieces {
        let name = format!("{}.{}", piece.name, piece.frame);
        let sprite = table.sprite(&name).ok_or_else(|| ArtError::data(format!("sprite `{name}` is not in gui_global.spr")))?;
        let mut keyed = sprite.clone();
        keyed.skip = Skip::Colour(WINDOW_KEY);
        let (handle, size) = gui_sprites::page(&keyed, GuiImageSampling::Nearest, vfs, cache, images, CompressedImageFormats::empty())
            .ok_or_else(|| ArtError::data(format!("texture of `{name}` is missing")))?;
        let crop = gui_sprites::crop(&keyed, size).ok_or_else(|| ArtError::data(format!("sprite `{name}` has no usable rectangle")))?;
        frame.push((piece.frame, handle, crop));
    }
    let layers = layers::load(prefix, &layout, &table, vfs, images, cache);
    Ok(Art { frame, layers })
}

fn absolute(r: R, window: Vec2) -> Node {
    // Fractions of the window (`window` in the units of `r`), so the scene does not depend on the UI scale.
    Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(r.x / window.x * 100.0),
        top: Val::Percent(r.y / window.y * 100.0),
        width: Val::Percent(r.w / window.x * 100.0),
        height: Val::Percent(r.h / window.y * 100.0),
        ..default()
    }
}

/// The picture takes exactly its node's rectangle: `Auto` would size it by the source's aspect (an
/// aspect off by a pixel after snapping, or a clip of another shape, would then move an edge).
fn stretched(mut n: ImageNode) -> ImageNode {
    n.image_mode = NodeImageMode::Stretch;
    n
}

/// Draw the scene for the bridge calls, the cineractive and the clip, and remove it after.
#[allow(clippy::too_many_arguments)]
pub fn drive(
    mut commands: Commands,
    screen: Option<Res<BridgeScreen>>,
    scene_view: Option<Res<BridgeView>>,
    movies: Option<Res<Movies>>,
    (state, cine): (Res<BridgeState>, Option<Res<CineractiveState>>),
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    hud: Option<Res<HudConfig>>,
    mounted: Option<Res<Mounted>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut materials: Option<ResMut<Assets<AdditiveImage>>>,
    mut art: ResMut<BridgeArt>,
    mut overlay: ResMut<BridgeOverlay>,
    mut live: ResMut<BridgeLive>,
) {
    let busy = screen.as_ref().zip(movies.as_ref()).is_some_and(|(s, m)| m.panel_busy_for(&s.image));
    // The bridge is an Armada I picture: there is a screen only then.
    let gui = hud.as_ref().and_then(|h| h.gui.as_ref());
    let vfs = mounted.as_ref().map(|m| &m.0);
    let preload = state.preloaded.filter(|_| screen.is_some());
    if let (Some(race), Some(images)) = (preload, images.as_deref_mut()) {
        art.get(prefix(Some(race)), gui, vfs, images);
    }
    let wanted = screen.as_ref().and(picture(&state, cutscene_running(cine), busy));
    let Some(mut wanted) = wanted else {
        remove(&mut commands, &mut overlay, &mut live);
        // A preload stays warm while this match has a bridge; the frontend resets BridgeState.
        if preload.is_none() && !art.by_prefix.is_empty() {
            *art = BridgeArt::default();
        }
        return;
    };
    let (Some(screen), Some(window), Some(mut images)) = (screen, window, images) else { return };
    // Physical pixels: every edge of the scene is snapped to one (see [`SceneFit`]); the overlay's
    // fractions are of the same window whatever the scale factor or UI scale.
    let size = window.physical_size().as_vec2();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let race = state.race;
    let key = prefix(race);
    let bridge_art = if state.shown { art.get(key, gui, vfs, &mut images) } else { None };
    let mode = mode(state.shown, bridge_art.is_some());
    if mode == Mode::Fullscreen {
        // Without the frame only a clip has something to show.
        if !busy {
            remove(&mut commands, &mut overlay, &mut live);
            return;
        }
        wanted = Picture::Clip;
    }
    let l = layout(size, race, canvas_of(gui));
    let image = match wanted {
        Picture::Clip => Some(screen.image.clone()),
        Picture::Live => scene_view.map(|v| v.image.clone()),
        Picture::Held => overlay.last.clone(),
    };
    overlay.last = image.clone();
    let target = (wanted == Picture::Live).then(|| UVec2::new(l.movie.w as u32, l.movie.h as u32));
    if live.0 != target {
        live.0 = target;
    }
    let built = Built { window: (size.x as u32, size.y as u32), race, mode, picture: wanted, image: image.as_ref().map(Handle::id) };
    let alive = overlay.entity.is_some_and(|e| commands.get_entity(e).is_ok());
    if alive && overlay.built.as_ref() == Some(&built) {
        return;
    }
    if let Some(e) = overlay.entity.take() {
        commands.entity(e).despawn();
    }
    let root = commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
            // Above the HUD, below titles, fades, boxes and menus.
            GlobalZIndex(BRIDGE_SCENE_Z),
            FocusPolicy::Block,
            Pickable { should_block_lower: true, is_hoverable: true },
        ))
        .id();
    if mode != Mode::Bare {
        commands.entity(root).insert(BackgroundColor(Color::BLACK));
    }
    if let Some(image) = image {
        let picture = stretched(ImageNode::new(image));
        let at = if mode == Mode::Fullscreen { R::new(0.0, 0.0, size.x, size.y) } else { l.movie };
        let node = commands.spawn((absolute(at, size), picture, Pickable::IGNORE, ChildOf(root))).id();
        if mode == Mode::Fullscreen {
            commands.entity(node).insert(FallbackPicture);
        }
    }
    if let (Some(art), Some(gui)) = (bridge_art, gui) {
        let fit = SceneFit::new(size, canvas_of(Some(gui)));
        for (frame, _, r) in StockLayout::new(gui, size).canvas_pieces(&format!("{key}bridgeBackground")) {
            if let Some((_, image, crop)) = art.frame.iter().find(|(f, _, _)| *f == frame) {
                let rect = fit.place([r.x as f32, r.y as f32, r.w as f32, r.h as f32]);
                commands.spawn((absolute(rect, size), ImageNode { image: image.clone(), rect: Some(*crop), image_mode: NodeImageMode::Stretch, ..default() }, Pickable::IGNORE, ChildOf(root)));
            }
        }
        layers::spawn(&mut commands, root, &art.layers, fit, size, materials.as_deref_mut());
    }
    overlay.entity = Some(root);
    overlay.built = Some(built);
}

/// Take the scene off the screen and forget what its opening showed.
fn remove(commands: &mut Commands, overlay: &mut BridgeOverlay, live: &mut BridgeLive) {
    if let Some(e) = overlay.entity.take() {
        commands.entity(e).despawn();
    }
    overlay.built = None;
    overlay.last = None;
    if live.0.is_some() {
        live.0 = None;
    }
}

/// Fit the fallback picture to the window at its own aspect, as its size becomes known.
fn fit_fallback(
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    screen: Option<Res<BridgeScreen>>,
    images: Option<Res<Assets<Image>>>,
    mut pictures: Query<&mut Node, With<FallbackPicture>>,
) {
    let (Some(window), Some(screen), Some(images)) = (window, screen, images) else { return };
    let Some(img) = images.get(&screen.image) else { return };
    let size = window.physical_size().as_vec2();
    let next = absolute(fit_window(size, (img.width(), img.height())), size);
    for mut node in &mut pictures {
        if node.left != next.left || node.top != next.top || node.width != next.width || node.height != next.height {
            node.left = next.left;
            node.top = next.top;
            node.width = next.width;
            node.height = next.height;
        }
    }
}

pub struct BridgeScenePlugin;

impl Plugin for BridgeScenePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<AdditiveImagePlugin>() {
            app.add_plugins(AdditiveImagePlugin);
        }
        app.init_resource::<BridgeState>()
            .init_resource::<BridgeArt>()
            .init_resource::<BridgeOverlay>()
            .add_plugins(view::BridgeViewPlugin)
            .add_systems(Update, (provide_screen, drive, layers::animate, fit_fallback).chain().after(super::presentation::bridge_state).in_set(GameSet::Ui));
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use bevy::camera::RenderTarget;

    use super::*;

    mod gpu;
    use crate::media::mission::target_for;
    use crate::media::{MovieId, MovieTarget, PanelKind, PanelScreen, PlayMovie};

    fn gui(text: &str) -> sta_content::GuiLayout {
        let (cfg, warnings) = sta_content::GuiCfg::parse("synthetic.cfg", text);
        assert!(warnings.is_empty(), "{warnings:?}");
        cfg.layout((640, 480))
    }

    /// Authored cfg text: two pieces for the Federation prefix (numbers match no stock sheet).
    const CFG: &str = "\
f_bridgeBackground = \"f_bridge_panel\"
f_bridgeBackgroundSize = 2
f_bridgeBackground_0 = 0 0 320 480
f_bridgeBackground_1 = 320 0 320 480
";

    #[test]
    fn the_scene_fills_a_4_by_3_window_and_the_clip_scales_with_it() {
        let l = layout(Vec2::new(1280.0, 960.0), Some(1), CANVAS);
        assert_eq!(l.group, R::new(0.0, 0.0, 1280.0, 960.0));
        let [x, y, w, h] = movie_rect(Some(1));
        assert_eq!(l.movie, R::new(x * 2.0, y * 2.0, w * 2.0, h * 2.0));
        let native = layout(Vec2::new(640.0, 480.0), Some(1), CANVAS);
        assert_eq!(native.movie, R::new(x, y, w, h));
    }

    #[test]
    fn on_a_wide_window_the_group_keeps_its_aspect_and_is_centred_as_a_whole() {
        let l = layout(Vec2::new(1920.0, 1080.0), Some(3), CANVAS);
        assert_eq!(l.group.h, 1080.0);
        assert!((l.group.w / l.group.h - 4.0 / 3.0).abs() < 1e-4, "{:?}", l.group);
        assert_eq!(l.group.x, (1920.0 - l.group.w) / 2.0);
        // The clip keeps its place inside the group and its own aspect, whatever the window.
        let [x, y, w, h] = movie_rect(Some(3));
        let s = l.group.h / 480.0;
        assert_eq!(l.movie, R::new(l.group.x + x * s, y * s, w * s, h * s));
        assert!(l.movie.x >= l.group.x && l.movie.right() <= l.group.right() && l.movie.bottom() <= l.group.bottom());
        assert!((l.movie.w / l.movie.h - w / h).abs() < 1e-4);
        // A narrow window scales by the width and centres vertically.
        let tall = layout(Vec2::new(640.0, 960.0), None, CANVAS);
        assert_eq!((tall.group.w, tall.group.h, tall.group.y), (640.0, 480.0, 240.0));
    }

    /// Window sizes in physical pixels: the sheet's own aspect, wide, ultrawide, tall, odd and fractional scales.
    const SIZES: [(f32, f32); 9] = [
        (640.0, 480.0),
        (1280.0, 960.0),
        (1920.0, 1080.0),
        (3440.0, 1440.0),
        (2752.0, 1152.0),
        (1001.0, 777.0),
        (800.0, 1280.0),
        (1000.0, 1500.0),
        (333.0, 1021.0),
    ];

    #[test]
    fn the_group_is_centred_as_a_whole_with_bars_on_the_remaining_sides() {
        for (w, h) in SIZES {
            let l = layout(Vec2::new(w, h), Some(1), CANVAS);
            let g = l.group;
            assert!(g.x >= 0.0 && g.y >= 0.0 && g.right() <= w && g.bottom() <= h, "{w}x{h}: {g:?}");
            // Equal bars (one pixel apart at most when the difference is odd).
            assert!(((g.x) - (w - g.right())).abs() <= 1.0, "{w}x{h}: horizontal bars {g:?}");
            assert!(((g.y) - (h - g.bottom())).abs() <= 1.0, "{w}x{h}: vertical bars {g:?}");
            // The picture keeps its aspect (to the pixel) and touches the window on the limiting axis.
            assert!((g.w / g.h - 4.0 / 3.0).abs() < 2.0 / g.h.min(g.w), "{w}x{h}: {g:?}");
            assert!(g.x <= 1.0 || g.y <= 1.0, "{w}x{h}: it is the largest that fits {g:?}");
            // Whole pixels.
            assert!([g.x, g.y, g.w, g.h].iter().all(|v| v.fract() == 0.0), "{w}x{h}: {g:?}");
        }
        // Wide: bars left and right; tall: bars above and below.
        let wide = layout(Vec2::new(2752.0, 1152.0), None, CANVAS).group;
        assert_eq!((wide.y, wide.h), (0.0, 1152.0));
        assert!(wide.x > 0.0);
        let tall = layout(Vec2::new(800.0, 1280.0), None, CANVAS).group;
        assert_eq!((tall.x, tall.w), (0.0, 800.0));
        assert!(tall.y > 0.0);
    }

    #[test]
    fn the_clip_rectangle_is_the_opening_mapped_through_the_pictures_own_transform() {
        for race in [None, Some(1), Some(2), Some(3), Some(4)] {
            for (w, h) in SIZES {
                let window = Vec2::new(w, h);
                let fit = SceneFit::new(window, CANVAS);
                let l = layout(window, race, CANVAS);
                assert_eq!(l.movie, fit.place(movie_rect(race)), "{race:?} {w}x{h}");
                // Inside the group, whole pixels, and within a pixel of the exact scaled rectangle.
                let g = l.group;
                let m = l.movie;
                assert!(m.x >= g.x && m.y >= g.y && m.right() <= g.right() && m.bottom() <= g.bottom(), "{race:?} {w}x{h}");
                let s = g.w / CANVAS.x;
                let [x, y, mw, mh] = movie_rect(race);
                for (got, want) in [(m.x - g.x, x * s), (m.y - g.y, y * s), (m.w, mw * s), (m.h, mh * s)] {
                    assert!(got.fract() == 0.0 && (got - want).abs() <= 1.0, "{race:?} {w}x{h}: {got} vs {want}");
                }
            }
        }
    }

    #[test]
    fn pieces_that_share_a_canvas_edge_share_the_pixel_edge_at_every_scale() {
        // Authored pieces that tile the canvas at odd cuts.
        let cuts_x = [0.0, 107.0, 213.0, 427.0, 640.0];
        let cuts_y = [0.0, 77.0, 241.0, 480.0];
        for (w, h) in SIZES {
            let fit = SceneFit::new(Vec2::new(w, h), CANVAS);
            let g = fit.group();
            let mut cover = 0.0;
            for yi in 0..cuts_y.len() - 1 {
                for xi in 0..cuts_x.len() - 1 {
                    let r = fit.place([cuts_x[xi], cuts_y[yi], cuts_x[xi + 1] - cuts_x[xi], cuts_y[yi + 1] - cuts_y[yi]]);
                    let right = fit.place([cuts_x[xi + 1], cuts_y[yi], 1.0, 1.0]);
                    assert_eq!(r.right(), right.x, "{w}x{h}: right neighbour shares the edge");
                    let below = fit.place([cuts_x[xi], cuts_y[yi + 1], 1.0, 1.0]);
                    assert_eq!(r.bottom(), below.y, "{w}x{h}: lower neighbour shares the edge");
                    assert!([r.x, r.y, r.w, r.h].iter().all(|v| v.fract() == 0.0));
                    cover += r.w * r.h;
                }
            }
            assert_eq!(cover, g.w * g.h, "{w}x{h}: the pieces tile the group exactly");
        }
    }

    #[test]
    fn the_pieces_of_a_cfg_are_placed_through_the_same_transform_as_the_clip() {
        let g = gui(CFG);
        let layout_ = StockLayout::new(&g, Vec2::new(2752.0, 1152.0));
        let fit = SceneFit::new(Vec2::new(2752.0, 1152.0), canvas_of(Some(&g)));
        let raw = layout_.canvas_pieces("f_bridgeBackground");
        assert_eq!(raw.len(), 2);
        let placed: Vec<R> = raw.iter().map(|(_, _, r)| fit.place([r.x as f32, r.y as f32, r.w as f32, r.h as f32])).collect();
        // Centred, as a whole: the two halves span the group.
        assert_eq!(placed[0].x, fit.group().x);
        assert_eq!(placed[1].right(), fit.group().right());
        assert_eq!(placed[0].right(), placed[1].x);
    }

    #[test]
    fn every_bridge_type_has_a_clip_rectangle_inside_the_scene_and_its_own_prefix() {
        let mut seen = std::collections::BTreeSet::new();
        for race in [None, Some(0), Some(1), Some(2), Some(3), Some(4), Some(9)] {
            let [x, y, w, h] = movie_rect(race);
            assert!(x >= 0.0 && y >= 0.0 && x + w <= CANVAS.x && y + h <= CANVAS.y, "{race:?}");
            seen.insert(prefix(race));
        }
        assert_eq!(seen.len(), 5);
        assert_eq!(prefix(Some(7)), prefix(None), "an unknown type takes the default scene");
    }

    #[test]
    fn an_armada_i_bridge_movie_goes_to_the_bridge_screen_and_other_movies_keep_their_target() {
        let mut images = Assets::<Image>::default();
        let bridge = BridgeScreen { image: images.add(Image::default()) };
        let panel = PanelScreen { image: images.add(Image::default()), kind: PanelKind::Cinematic };
        // Armada I: the HUD's panel is not used for the call.
        assert!(matches!(target_for(true, Some(&bridge), Some(&panel)), MovieTarget::Panel(h) if h.id() == bridge.image.id()));
        assert!(matches!(target_for(true, Some(&bridge), None), MovieTarget::Panel(h) if h.id() == bridge.image.id()));
        // Armada II: the HUD's panel, or full screen when it has none.
        assert!(matches!(target_for(true, None, Some(&panel)), MovieTarget::Panel(h) if h.id() == panel.image.id()));
        assert!(matches!(target_for(true, None, None), MovieTarget::Fullscreen));
        // A full-screen request stays full screen (the bridge screen is for the bridge call only).
        assert!(matches!(target_for(false, Some(&bridge), Some(&panel)), MovieTarget::Fullscreen));
    }

    #[test]
    fn the_mode_follows_the_scene_flag_and_the_art() {
        assert_eq!(mode(true, true), Mode::Framed);
        assert_eq!(mode(true, false), Mode::Fullscreen);
        assert_eq!(mode(false, true), Mode::Bare);
        assert_eq!(mode(false, false), Mode::Bare);
    }

    /// A temporary install root, removed when dropped.
    pub(super) struct Tmp(std::path::PathBuf);

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(super) fn mount(files: &[(&str, Vec<u8>)]) -> (sta_vfs::Vfs, Tmp) {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("sta64-bridge-scene-{}-{nonce}", std::process::id()));
        let data = root.join("Data");
        for (name, bytes) in files {
            let path = data.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        fs::create_dir_all(&data).unwrap();
        (sta_vfs::Vfs::mount_install(&root, None).unwrap(), Tmp(root))
    }

    /// A 2x1 true-colour TGA: one magenta pixel (the window) and one grey.
    pub(super) fn tga() -> Vec<u8> {
        let mut bytes = vec![0u8; 18];
        bytes[2] = 2;
        bytes[12] = 2;
        bytes[14] = 1;
        bytes[16] = 24;
        bytes[17] = 0x20;
        bytes.extend_from_slice(&[255, 0, 255, 90, 90, 90]);
        bytes
    }

    #[test]
    fn the_frame_art_is_the_cfg_pieces_cropped_from_the_table_with_the_window_keyed_out() {
        let spr = b"f_bridge_panel.0 tile 0 0 1 1\nf_bridge_panel.1 tile 1 0 1 1\n".to_vec();
        let (vfs, _tmp) = mount(&[("sprites/gui_global.spr", spr), ("textures/rgb/tile.tga", tga())]);
        let mut images = Assets::<Image>::default();
        let mut cache = GuiSprites::default();
        let layout = gui(CFG);
        let art = load_art("f_", Some(&layout), &vfs, &mut images, &mut cache).expect("art");
        assert_eq!(art.frame.iter().map(|a| a.0).collect::<Vec<_>>(), [0, 1]);
        let (_, handle, _) = &art.frame[0];
        let img = images.get(handle).unwrap();
        let data = img.data.as_ref().unwrap();
        assert_eq!(data[3], 0, "the magenta pixel is transparent");
        assert_eq!(data[7], 255, "the other pixel is opaque");
    }

    #[test]
    fn missing_pieces_sprites_or_textures_give_no_art_and_say_why() {
        let layout = gui(CFG);
        let mut images = Assets::<Image>::default();
        let mut cache = GuiSprites::default();
        let (no_table, _t1) = mount(&[]);
        let why = load_art("f_", Some(&layout), &no_table, &mut images, &mut cache).unwrap_err().why;
        assert!(why.contains("f_bridge_panel.0"), "{why}");
        let (no_texture, _t2) = mount(&[("sprites/gui_global.spr", b"f_bridge_panel.0 tile 0 0 1 1\nf_bridge_panel.1 tile 1 0 1 1\n".to_vec())]);
        let why = load_art("f_", Some(&layout), &no_texture, &mut images, &mut cache).unwrap_err().why;
        assert!(why.contains("texture"), "{why}");
        // Another bridge type's keys are not in the cfg; no cfg at all.
        assert!(load_art("k_", Some(&layout), &no_table, &mut images, &mut cache).unwrap_err().why.contains("no `k_bridgeBackground`"));
        assert!(load_art("f_", None, &no_table, &mut images, &mut cache).is_err());
    }

    fn app(shown: bool, race: Option<i32>) -> (App, Handle<Image>) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<Assets<Image>>().init_resource::<Movies>().init_resource::<BridgeArt>().init_resource::<BridgeOverlay>().init_resource::<BridgeLive>();
        app.insert_resource(BridgeState { race, shown, ..default() });
        app.world_mut().spawn((Window { resolution: (1920u32, 1080u32).into(), ..default() }, PrimaryWindow));
        let handle = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
        app.insert_resource(BridgeScreen { image: handle.clone() });
        app.add_systems(Update, (drive, layers::animate, fit_fallback).chain());
        (app, handle)
    }

    fn play(app: &mut App, image: &Handle<Image>) {
        app.world_mut().resource_mut::<Movies>().queue_for_test(PlayMovie { id: MovieId(1), name: "x".into(), target: MovieTarget::Panel(image.clone()), skippable: false, plays: 1 });
        app.update();
    }

    fn overlay_nodes(app: &mut App) -> Vec<Node> {
        let entity = app.world().resource::<BridgeOverlay>().entity;
        let Some(root) = entity else { return Vec::new() };
        let mut q = app.world_mut().query::<(&ChildOf, &Node)>();
        q.iter(app.world()).filter(|(c, _)| c.parent() == root).map(|(_, n)| n.clone()).collect()
    }

    #[test]
    fn a_preloaded_layer_draws_over_the_frame_and_animates_without_rebuilding_it() {
        let cfg = gui(&format!("{CFG}f_bridgeLayer0Rect = 100 240 30 40\n"));
        let (vfs, _tmp) = mount(&[
            ("sprites/gui_global.spr", b"@include lights.spr\n@reference=2 1\n@tmaterial=interface\nf_bridge_panel.0 tile 0 0 1 1\nf_bridge_panel.1 tile 1 0 1 1\nbridge_layer_0 tile 0 0 1 1 @anim=lights\n".to_vec()),
            ("sprites/lights.spr", b"sprite_table\n@animation lights\noffset 2 1 step\n@auto=row\n@keyframes\n".to_vec()),
            ("textures/rgb/tile.tga", tga()),
        ]);
        let (mut app, clip) = app(false, Some(1));
        app.insert_resource(Mounted(vfs))
            .insert_resource(HudConfig { gui: Some(cfg), ..default() })
            .init_resource::<crate::clock::AnimClock>();
        app.world_mut().resource_mut::<BridgeState>().preloaded = Some(1);
        app.update();
        let loaded = app.world().resource::<BridgeArt>().by_prefix["f_"].as_ref().unwrap();
        assert_eq!(loaded.layers.len(), 1);
        assert!(app.world().resource::<BridgeOverlay>().entity.is_none());

        app.world_mut().resource_mut::<BridgeState>().shown = true;
        play(&mut app, &clip);
        let root = app.world().resource::<BridgeOverlay>().entity.unwrap();
        let children = app.world().get::<Children>(root).unwrap();
        let layer = children[3];
        assert_eq!(children.len(), 4, "movie, two frame pieces, then the layer");
        let first = app.world().get::<ImageNode>(layer).unwrap().rect.unwrap();
        assert_eq!(first.min, Vec2::ZERO);
        for _ in 0..19 {
            app.world_mut().resource_mut::<crate::clock::AnimClock>().ticked();
        }
        app.update();
        assert_eq!(app.world().resource::<BridgeOverlay>().entity, Some(root));
        let second = app.world().get::<ImageNode>(layer).unwrap().rect.unwrap();
        assert_eq!(second.min, Vec2::X);
        app.world_mut().resource_mut::<BridgeState>().layer_restart += 1;
        app.update();
        assert_eq!(app.world().get::<ImageNode>(layer).unwrap().rect, Some(first));
    }

    /// The real `drive` system, Framed, with art made for the test: the spawned nodes put the pieces
    /// and the clip on one origin (the defect of the first version: pieces at the window's left,
    /// the clip inside a centred group).
    #[test]
    fn drive_places_the_pieces_and_the_clip_through_one_centred_transform() {
        const CUTS: &str = "\
f_bridgeBackground = \"f_bridge_panel\"
f_bridgeBackgroundSize = 3
f_bridgeBackground_0 = 0 0 213 480
f_bridgeBackground_1 = 213 0 427 240
f_bridgeBackground_2 = 213 240 427 240
";
        let spr = b"f_bridge_panel.0 tile 0 0 1 1\nf_bridge_panel.1 tile 0 0 1 1\nf_bridge_panel.2 tile 0 0 1 1\n".to_vec();
        for (w, h) in [(2752u32, 1152u32), (800, 1280), (1280, 960)] {
            let (vfs, _tmp) = mount(&[("sprites/gui_global.spr", spr.clone()), ("textures/rgb/tile.tga", tga())]);
            let (mut app, image) = app(true, Some(1));
            app.world_mut().query::<&mut Window>().single_mut(app.world_mut()).unwrap().resolution = (w, h).into();
            app.insert_resource(Mounted(vfs)).insert_resource(HudConfig { gui: Some(gui(CUTS)), ..default() });
            play(&mut app, &image);
            assert_eq!(app.world().resource::<BridgeOverlay>().built.as_ref().map(|b| b.mode), Some(Mode::Framed), "{w}x{h}");
            let entity = app.world().resource::<BridgeOverlay>().entity.unwrap();
            let mut q = app.world_mut().query::<(&ChildOf, &Node, &ImageNode)>();
            let rect = |n: &Node| {
                let px = |v: Val, of: f32| match v {
                    Val::Percent(p) => p * of / 100.0,
                    other => panic!("{other:?}"),
                };
                R::new(px(n.left, w as f32), px(n.top, h as f32), px(n.width, w as f32), px(n.height, h as f32))
            };
            let (mut clip, mut pieces) = (Vec::new(), Vec::new());
            for (c, n, i) in q.iter(app.world()).filter(|(c, _, _)| c.parent() == entity) {
                let _ = c;
                if i.image.id() == image.id() { clip.push(rect(n)) } else { pieces.push(rect(n)) }
            }
            assert_eq!((clip.len(), pieces.len()), (1, 3), "{w}x{h}: the clip is drawn once, over three pieces");
            let l = layout(Vec2::new(w as f32, h as f32), Some(1), CANVAS);
            let close = |a: R, b: R| (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01 && (a.w - b.w).abs() < 0.01 && (a.h - b.h).abs() < 0.01;
            // The pieces' union is the centred group; the first piece starts at its left edge.
            let left = pieces.iter().map(|p| p.x).fold(f32::MAX, f32::min);
            let top = pieces.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            let right = pieces.iter().map(|p| p.right()).fold(0.0, f32::max);
            let bottom = pieces.iter().map(|p| p.bottom()).fold(0.0, f32::max);
            let union = R::new(left, top, right - left, bottom - top);
            assert!(close(union, l.group), "{w}x{h}: pieces {union:?} vs group {:?}", l.group);
            assert!(pieces.iter().any(|p| (p.x - l.group.x).abs() < 0.01), "{w}x{h}");
            // The clip is the opening mapped through the same transform, inside the group.
            let fit = SceneFit::new(Vec2::new(w as f32, h as f32), CANVAS);
            assert!(close(clip[0], fit.place(movie_rect(Some(1)))), "{w}x{h}: clip {:?}", clip[0]);
            let g = l.group;
            assert!(clip[0].x >= g.x && clip[0].y >= g.y && clip[0].right() <= g.right() && clip[0].bottom() <= g.bottom(), "{w}x{h}");
        }
    }

    #[test]
    fn without_frame_art_the_clip_plays_full_screen_on_black_and_the_overlay_goes_with_the_clip() {
        let (mut app, image) = app(true, Some(1));
        app.update();
        assert!(app.world().resource::<BridgeOverlay>().entity.is_none(), "nothing without a clip");
        play(&mut app, &image);
        // No install, no cfg: the fallback is one picture over the whole window.
        assert_eq!(app.world().resource::<BridgeOverlay>().built.as_ref().map(|b| b.mode), Some(Mode::Fullscreen));
        assert_eq!(overlay_nodes(&mut app).len(), 1);
        // The clip ends: the overlay is gone.
        app.world_mut().resource_mut::<Movies>().stop_for_test();
        app.update();
        assert!(app.world().resource::<BridgeOverlay>().entity.is_none());
    }

    #[test]
    fn with_the_scene_off_the_clip_plays_in_its_rectangle() {
        let (mut app, image) = app(false, Some(1));
        play(&mut app, &image);
        assert_eq!(app.world().resource::<BridgeOverlay>().built.as_ref().map(|b| b.mode), Some(Mode::Bare));
        let nodes = overlay_nodes(&mut app);
        assert_eq!(nodes.len(), 1);
        let l = layout(Vec2::new(1920.0, 1080.0), Some(1), CANVAS);
        let Val::Percent(left) = nodes[0].left else { panic!("{:?}", nodes[0].left) };
        assert!((left - l.movie.x / 1920.0 * 100.0).abs() < 1e-3);
    }

    const FED_ART: &str = "f_bridgeBackground = \"f_bridge_panel\"\nf_bridgeBackgroundSize = 1\nf_bridgeBackground_0 = 0 0 640 480\n";

    /// An app with the frame art, the camera pair of the screen and the map's two cameras.
    fn scene(on_screen: bool, cineractive: bool) -> (App, Handle<Image>, Tmp) {
        use crate::map::BackgroundCamera;
        use bevy::camera::visibility::RenderLayers;
        let (vfs, tmp) = mount(&[("sprites/gui_global.spr", b"f_bridge_panel.0 tile 0 0 1 1\n".to_vec()), ("textures/rgb/tile.tga", tga())]);
        let (mut app, clip) = app(true, Some(1));
        app.add_plugins(view::BridgeViewPlugin)
            .insert_resource(Mounted(vfs))
            .insert_resource(HudConfig { gui: Some(gui(FED_ART)), ..default() })
            .insert_resource(CineractiveState { on: cineractive, skippable: true });
        app.world_mut().resource_mut::<BridgeState>().on_screen = on_screen;
        app.world_mut()
            .spawn((Camera3d::default(), RenderLayers::from_layers(&[0, 3]), Projection::Perspective(PerspectiveProjection { fov: 0.7, ..default() }), Transform::from_xyz(1.0, 2.0, 3.0)))
            .with_child((BackgroundCamera, Camera3d::default(), RenderLayers::layer(1)));
        (app, clip, tmp)
    }

    /// The picture the overlay's opening shows (the node that is not a frame piece).
    fn opening(app: &mut App) -> Option<AssetId<Image>> {
        let root = app.world().resource::<BridgeOverlay>().entity?;
        let mut q = app.world_mut().query::<(&ChildOf, &ImageNode)>();
        q.iter(app.world()).find(|(c, i)| c.parent() == root && i.rect.is_none()).map(|(_, i)| i.image.id())
    }

    fn view_image(app: &App) -> AssetId<Image> {
        app.world().resource::<view::BridgeView>().image.id()
    }

    fn active(app: &mut App) -> Vec<bool> {
        let mut q = app.world_mut().query_filtered::<&Camera, Or<(With<view::BridgeCamera>, With<view::BridgeSky>)>>();
        q.iter(app.world()).map(|c| c.is_active).collect()
    }

    /// #1343: `ShowBridgeScene` with the screen off shows the cutscene itself in the opening, with
    /// no clip: the main camera's pose and vertical field of view, the opening's size and aspect.
    #[test]
    fn the_screen_shows_the_live_cutscene_without_a_clip() {
        let (mut app, _, _tmp) = scene(false, true);
        app.update();
        app.update();
        assert_eq!(opening(&mut app), Some(view_image(&app)));
        assert_eq!(active(&mut app), [true, true]);
        let m = layout(Vec2::new(1920.0, 1080.0), Some(1), CANVAS).movie;
        let image = app.world().resource::<Assets<Image>>().get(view_image(&app)).unwrap();
        assert_eq!((image.width(), image.height()), (m.w as u32, m.h as u32));
        let mut q = app.world_mut().query_filtered::<(&Transform, &Projection, &RenderTarget), Or<(With<view::BridgeCamera>, With<view::BridgeSky>)>>();
        for (t, p, target) in q.iter(app.world()) {
            assert_eq!(t.translation, Vec3::new(1.0, 2.0, 3.0));
            let Projection::Perspective(p) = p else { panic!("perspective") };
            assert_eq!(p.fov, 0.7);
            assert!((p.aspect_ratio - m.w / m.h).abs() < 1e-4);
            assert_eq!(target.as_image().map(Handle::id), Some(view_image(&app)));
        }
        // The screen's cameras are not taken for the player's.
        assert_eq!(app.world_mut().query_filtered::<Entity, crate::map::MainCamera>().iter(app.world()).count(), 1);
        // `ShowBridgeScene(false)`: the cutscene fills the window again.
        app.world_mut().resource_mut::<BridgeState>().shown = false;
        app.update();
        assert!(app.world().resource::<BridgeOverlay>().entity.is_none());
        assert_eq!(active(&mut app), [false, false]);
    }

    #[test]
    fn the_screen_flag_chooses_the_clip_over_the_live_scene_and_keeps_the_last_picture() {
        let (mut app, clip, _tmp) = scene(false, true);
        play(&mut app, &clip);
        assert_eq!(opening(&mut app), Some(view_image(&app)), "screen off: the live scene covers a clip");
        app.world_mut().resource_mut::<BridgeState>().on_screen = true;
        app.update();
        assert_eq!(opening(&mut app), Some(clip.id()));
        assert_eq!(active(&mut app), [false, false]);
        app.world_mut().resource_mut::<Movies>().stop_for_test();
        app.update();
        assert_eq!(opening(&mut app), Some(clip.id()), "the clip's last frame stays");

        // No clip after a live picture: that picture, no longer drawn.
        let (mut app, _, _tmp) = scene(false, true);
        app.update();
        app.update();
        app.world_mut().resource_mut::<BridgeState>().on_screen = true;
        app.update();
        assert_eq!(opening(&mut app), Some(view_image(&app)));
        assert_eq!(active(&mut app), [false, false]);

        // Never anything: the frame with a black opening.
        let (mut app, _, _tmp) = scene(true, true);
        app.update();
        assert!(app.world().resource::<BridgeOverlay>().entity.is_some());
        assert_eq!(opening(&mut app), None);
    }

    #[test]
    fn outside_a_cineractive_only_a_clip_brings_the_bridge_up() {
        let (mut app, clip, _tmp) = scene(false, false);
        app.update();
        assert!(app.world().resource::<BridgeOverlay>().entity.is_none());
        play(&mut app, &clip);
        assert_eq!(opening(&mut app), Some(clip.id()));
    }

    #[test]
    fn with_the_scene_off_the_game_picture_stays_around_the_clip() {
        for (shown, black) in [(false, false), (true, true)] {
            let (mut app, image) = app(shown, Some(1));
            play(&mut app, &image);
            let root = app.world().resource::<BridgeOverlay>().entity.unwrap();
            assert_eq!(app.world().get::<BackgroundColor>(root).is_some_and(|c| c.0 == Color::BLACK), black, "shown {shown}");
        }
    }

    #[test]
    fn the_overlay_sits_over_the_hud_and_under_every_presentation_layer() {
        use crate::ui::{ingame_menu::MENU_Z, pause_box::PAUSE_BOX_Z, presentation::{FADE_Z, OBJECTIVES_Z, TITLES_Z}};
        // The HUD's cinematic panel is the highest HUD layer (z 8).
        assert!(BRIDGE_SCENE_Z > 8);
        for z in [TITLES_Z, OBJECTIVES_Z, PAUSE_BOX_Z, FADE_Z, MENU_Z] {
            assert!(BRIDGE_SCENE_Z < z, "{BRIDGE_SCENE_Z} must stay under {z}");
        }
    }

    #[test]
    fn the_clip_rectangle_follows_the_cfg_canvas_with_the_frame_pieces() {
        let big = gui(&format!("screenWidth = 1280\nscreenHeight = 960\n{CFG}"));
        assert_eq!(canvas_of(Some(&big)), Vec2::new(1280.0, 960.0));
        assert_eq!(canvas_of(None), CANVAS);
        let window = Vec2::new(1280.0, 960.0);
        let l = layout(window, Some(1), canvas_of(Some(&big)));
        // On a 1280x960 canvas in a 1280x960 window one unit is one pixel, so the executable's
        // 640x480 rectangle is doubled: the same fraction of the group as with the default canvas.
        let d = layout(window, Some(1), CANVAS);
        assert_eq!(l.movie, d.movie);
        // And the pieces of that cfg land in the same group.
        let pieces = StockLayout::new(&big, window).pieces("f_bridgeBackground");
        assert_eq!(pieces.len(), 2);
        assert_eq!(StockLayout::new(&big, window).hud, l.group);
    }

    #[test]
    fn a_transient_failure_is_retried_and_a_data_failure_is_kept_and_the_art_resets_on_remount() {
        let (vfs, _t) = mount(&[("sprites/gui_global.spr", b"f_bridge_panel.0 tile 0 0 1 1\nf_bridge_panel.1 tile 1 0 1 1\n".to_vec()), ("textures/rgb/tile.tga", tga())]);
        let layout = gui(CFG);
        let mut images = Assets::<Image>::default();
        let mut art = BridgeArt::default();
        // No cfg yet, no install yet: nothing is remembered.
        assert!(art.get("f_", None, Some(&vfs), &mut images).is_none());
        assert!(art.get("f_", Some(&layout), None, &mut images).is_none());
        assert!(art.by_prefix.is_empty());
        // Now it loads.
        assert!(art.get("f_", Some(&layout), Some(&vfs), &mut images).is_some());
        // A prefix the cfg lacks is a data failure: remembered.
        assert!(art.get("k_", Some(&layout), Some(&vfs), &mut images).is_none());
        assert!(art.by_prefix.contains_key("k_"));
        // A remount (the flow's cache invalidation) drops it all.
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).insert_resource(Mounted(vfs)).insert_resource(art);
        app.add_systems(Update, crate::game::flow::invalidate_mount_caches);
        app.update();
        assert!(app.world().resource::<BridgeArt>().by_prefix.is_empty());
    }

    /// #1683: the script's closing sequence, replayed with authored data: a fade out, the cineractive
    /// with the bridge scene and a clip, the fade in, the clip's end, then the scene off and the first
    /// shot. After the first shot nothing may cover the 3D view: no fade, no scene overlay.
    #[test]
    fn after_the_bridge_clip_the_first_shot_has_nothing_over_the_view() {
        use crate::input::camera_cinematic::{CinematicCamera, CinematicCameraPlugin, ScenePaths};
        use crate::ui::presentation::{FadeState, PresentationPlugin};
        use crate::sim_link::SimMsg;
        use sta_sim::{SimEvent, present::{Arg, Presentation}};
        let (mut app, clip, _tmp) = scene(true, false);
        app.init_resource::<ButtonInput<KeyCode>>().add_plugins((PresentationPlugin, CinematicCameraPlugin));
        crate::app::configure_sets(&mut app);
        app.insert_resource(ScenePaths(vec![("CAM".into(), vec![[0.0, 50.0, 0.0], [100.0, 50.0, 0.0]]), ("LOOK".into(), vec![[0.0, 0.0, 300.0]])]));
        app.insert_resource(Time::<Real>::default());
        let main = app.world_mut().query_filtered::<Entity, crate::map::MainCamera>().iter(app.world()).next().unwrap();
        app.world_mut().entity_mut(main).insert(crate::viewer::Orbit { focus: Vec3::ZERO, yaw: 0.0, pitch: 0.7, dist: 400.0, home: (Vec3::ZERO, 1.0) });
        app.world_mut().resource_mut::<BridgeState>().shown = false;
        let send = |app: &mut App, p: Presentation| app.world_mut().write_message(SimMsg(SimEvent::Present(p)));
        let call = |name: &str, args: Vec<Arg>| Presentation::Call { name: name.into(), args };
        let secs = |s: f64| sta_core::Fixed::from_f64(s);
        let step = |app: &mut App, seconds: f32| {
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(seconds)));
            app.update();
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO));
        };
        step(&mut app, 0.0);
        // The fade out before the cineractive, then the cineractive with the scene, the clip and the fade in.
        send(&mut app, Presentation::Fade { out: true, seconds: secs(3.0), rgb: [0, 0, 0] });
        step(&mut app, 3.5);
        assert_eq!(app.world().resource::<FadeState>().alpha, 1.0);
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        send(&mut app, call("A1.ShowBridgeScene", vec![Arg::Bool(true)]));
        send(&mut app, call("A1.ShowBridgeOnScreen", vec![Arg::Bool(true)]));
        send(&mut app, call("A1.SetBridgeSceneRace", vec![Arg::Int(0)]));
        app.world_mut().resource_mut::<Movies>().queue_for_test(PlayMovie { id: MovieId(1), name: "x".into(), target: MovieTarget::Panel(clip.clone()), skippable: true, plays: 1 });
        send(&mut app, Presentation::Fade { out: false, seconds: secs(1.0), rgb: [0, 0, 0] });
        step(&mut app, 0.1);
        assert!(app.world().resource::<BridgeOverlay>().entity.is_some(), "the scene is up while the clip plays");
        step(&mut app, 1.5);
        assert_eq!(app.world().resource::<FadeState>().alpha, 0.0, "the fade in cleared the screen");
        // The clip ends, and the script turns the scene off, stops the clip and places the shot.
        app.world_mut().resource_mut::<Movies>().stop_for_test();
        step(&mut app, 0.05);
        send(&mut app, call("A1.ShowBridgeScene", vec![Arg::Bool(false)]));
        send(&mut app, call("A1.ShowBridgeOnScreen", vec![Arg::Bool(false)]));
        send(&mut app, Presentation::StopMovie);
        send(&mut app, call("A1.CineractiveShot", vec![Arg::Text("CAM".into()), Arg::Int(0), Arg::Text("LOOK".into()), Arg::Int(0)]));
        step(&mut app, 0.05);
        step(&mut app, 0.05);
        assert_eq!(app.world().resource::<FadeState>().alpha, 0.0, "no fade over the shot");
        assert!(app.world().resource::<CineractiveState>().on);
        assert!(app.world().resource::<CinematicCamera>().locked && app.world().resource::<CinematicCamera>().shots == 1, "the shot is placed");
        assert!(app.world().resource::<BridgeOverlay>().entity.is_none(), "no bridge scene over the shot");
        let mut opaque = app.world_mut().query::<&BackgroundColor>();
        assert!(opaque.iter(app.world()).all(|c| c.0.alpha() < 1.0), "no opaque UI node is left over the shot");
    }
}
