//! The minimap / radar (UI-05), after Refit's `ui/HUD.md`, "The minimap".
//!
//! A square of [`RADAR_SIDE`] units at the bottom left, in an LCARS panel of the
//! theme (UI-03), with the two filter strips above it. What it draws, in
//! Refit's order: the dark backing; the static layers and map-icon sprites
//! ([`super::radar_layers`]); one blip per unit the player's side sees (ships
//! round, stations square, never under 7 / 10 units; a white ring round a
//! selected unit; moons and planets as dim discs); fog and shroud; the camera's
//! outline; and black strips where the square is not map. In the stock look
//! the dots are filled squares of a few texels of the 128 x 128 grid, with no
//! ring ([`Blip::texels`]).
//! A mission script's and an event's pings are `radar_ping`; the lines of ships on their way to a yard are
//! `radar_repair`.
//!
//! - Colours: player-owned blips use the loaded team palette (and a map's mark
//!   colour where supplied). Without one, Refit's relation colours remain the
//!   fallback: own `good`, ally `accent2`, enemy `bad`, neutral `warn`.
//! - Filters: ships and stations each cycle all / allies / enemies / neutral
//!   (allies include the player's own). Click a dot to pick a state; click the
//!   name to go to the next, as stock.
//! - Clicks: the square sends a [`RadarClick`] with the map point under the
//!   pointer and the button; the HUD / input turn that into a camera move or a
//!   `GO_WARP` order (UI-02, INT-M3).
//!
//! Positions are the sim's map space: x right, z up the screen (Refit's "v
//! running against z").

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bevy::picking::Pickable;
use bevy::picking::events::PointerClick;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use sta_content::ContentDb;
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, PlayerId, WorldView};

use crate::render::sprite_font::sprite_text;
use crate::render::station_copies::{Spot, StationCopies};
use super::theme::{Theme, ThemePlugin, mix, panel_with};
use crate::shared::widgets::{UiButton, WidgetState};
use crate::render::gui_sprites::{GuiButton, GuiButtonColors, GuiImage, GuiImageSampling};
use crate::app::GameSet;
use crate::sim_link::{ContentRes, Selection, SimLink};
use crate::shared::i18n::tr;
use crate::ui::profile::ProfileSync;
use crate::shared::ui_profile::UiProfile;
use crate::ui::hud::HudConfig;
use crate::ui::hud::stock::layout::StockLayout;

use crate::shared::selection::{Standing, standing};

/// The square's side in theme units (Refit `MinimapSize`, at most 45% of the
/// 1080-unit screen).
pub const RADAR_SIDE: f32 = 300.0;
/// Smallest blip edge, in units: ships, stations, moons and planets.
pub const SHIP_DOT: f32 = 7.0;
pub const STATION_DOT: f32 = 10.0;
pub const BODY_DOT: f32 = 14.0;
/// Edge of a filter dot, in units.
const FILTER_DOT: f32 = 14.0;

/// What a blip stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ship,
    Station,
    /// A moon or planet (or a resource node): drawn dim, never filtered.
    Body,
}


/// A filter state; ships and stations each have one (Refit: 0 all, 1 allies,
/// 2 enemies, 3 neutral).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Allies,
    Enemies,
    Neutral,
}

impl Filter {
    pub const ALL: [Filter; 4] = [Filter::All, Filter::Allies, Filter::Enemies, Filter::Neutral];

    pub fn next(self) -> Filter {
        match self {
            Filter::All => Filter::Allies,
            Filter::Allies => Filter::Enemies,
            Filter::Enemies => Filter::Neutral,
            Filter::Neutral => Filter::All,
        }
    }

    /// The tooltip, as stock names the states.
    pub fn name(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Allies => "Allies",
            Filter::Enemies => "Enemies",
            Filter::Neutral => "Neutral",
        }
    }

    pub fn passes(self, s: Standing) -> bool {
        match self {
            Filter::All => true,
            Filter::Allies => matches!(s, Standing::Own | Standing::Ally),
            Filter::Enemies => s == Standing::Enemy,
            Filter::Neutral => s == Standing::Neutral,
        }
    }
}

/// The map's box in the square: a square `size` units across from `min`
/// (x, z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadarMap {
    pub min: Vec2,
    pub size: f32,
}

impl RadarMap {
    /// A square round every unit of `view`, 10% larger each way, `None` for an
    /// empty world.
    pub fn fit(view: &WorldView) -> Option<RadarMap> {
        let mut pts = view.units.iter().map(|u| Vec2::new(u.pos.x.to_f32(), u.pos.z.to_f32()));
        let first = pts.next()?;
        let (lo, hi) = pts.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let size = ((hi - lo).max_element() * 1.2).max(500.0);
        Some(RadarMap { min: (lo + hi) / 2.0 - Vec2::splat(size / 2.0), size })
    }

    /// The square round a map's rectangle `lo..hi` (x, z): the longer side fills it and the
    /// shorter is centred, so a map that is not square keeps its aspect.
    pub fn of_bounds(lo: Vec2, hi: Vec2) -> RadarMap {
        let size = (hi - lo).max_element().max(1.0);
        RadarMap { min: (lo + hi) / 2.0 - Vec2::splat(size / 2.0), size }
    }

    /// Grow to hold `other` too, never shrink: the picture does not jump as
    /// units come and go.
    pub fn grow(self, other: RadarMap) -> RadarMap {
        let lo = self.min.min(other.min);
        let hi = (self.min + Vec2::splat(self.size)).max(other.min + Vec2::splat(other.size));
        RadarMap { min: lo, size: (hi - lo).max_element() }
    }

    /// Map point (x, z) to the square: `(u, v)` in `0..=1`, `v` down the screen.
    pub fn to_square(self, p: Vec2) -> Vec2 {
        let n = (p - self.min) / self.size;
        Vec2::new(n.x, 1.0 - n.y)
    }

    /// The map point (x, z) under `(u, v)` of the square.
    pub fn to_world(self, uv: Vec2) -> Vec2 {
        self.min + Vec2::new(uv.x, 1.0 - uv.y) * self.size
    }
}

/// How the camera shows on the radar, in map space (x, z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CameraOutline {
    /// The overview camera's view on the ground: the corners of its footprint, in order round it (a trapezoid under a
    /// tilted camera).
    Footprint([Vec2; 4]),
    /// The tactical camera: the point it turns round and where it stands. Drawn as a yellow circle round the point
    /// through the camera, with a tick outward on the side it looks to (read from the executable, static, Armada II).
    Tactical { pivot: Vec2, eye: Vec2 },
}

/// The sides of the tactical camera's circle, and the length of its tick as a share of the radar's side (read from the
/// executable, static, Armada II).
const CIRCLE_SIDES: usize = 36;
const TICK: f32 = 0.07;

impl CameraOutline {
    /// The outline's lines in a square of `side` units, and their colour.
    fn lines(&self, map: RadarMap, side: Vec2) -> (Vec<(Vec2, Vec2)>, Color) {
        match *self {
            CameraOutline::Footprint(corners) => {
                let c = corners.map(|p| map.to_square(p) * side);
                ((0..4).map(|i| (c[i], c[(i + 1) % 4])).collect(), Color::WHITE)
            }
            CameraOutline::Tactical { pivot, eye } => {
                let yellow = Color::srgb(1.0, 1.0, 0.0);
                let (centre, eye) = (map.to_square(pivot), map.to_square(eye));
                let radius = centre.distance(eye);
                // A camera straight over its point has no circle to draw.
                if radius < 1e-3 {
                    return (Vec::new(), yellow);
                }
                let ahead = (centre - eye) / radius;
                let at = |i: usize| centre + radius * Vec2::from_angle(i as f32 / CIRCLE_SIDES as f32 * std::f32::consts::TAU);
                let mut lines: Vec<(Vec2, Vec2)> = (0..CIRCLE_SIDES).map(|i| (at(i) * side, at(i + 1) * side)).collect();
                lines.push(((centre + ahead * radius) * side, (centre + ahead * (radius + TICK)) * side));
                (lines, yellow)
            }
        }
    }
}

/// An object the radar shows a mark for: one in sight, or a station's last-seen copy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Shown {
    pub id: EntityId,
    pub def: sta_sim::ContentKey,
    pub owner: PlayerId,
    /// Map space (x, z).
    pub at: Vec2,
}

/// What the radar draws from: set by [`feed_from_link`] in the game, by the
/// bench in frame runs, and by tests.
#[derive(Resource, Clone)]
pub struct RadarFeed {
    pub view: Arc<WorldView>,
    /// Whose radar this is.
    pub player: PlayerId,
    pub selected: Vec<EntityId>,
    /// Tells stations and moons from ships; without it every unit is a ship.
    pub content: Option<Arc<ContentDb>>,
    pub camera: Option<CameraOutline>,
    /// The last-seen copies of the stations the player no longer sees, with the owner and place of then.
    pub copies: Vec<(EntityId, Spot)>,
}

impl RadarFeed {
    /// The objects with a mark: the last-seen copies, drawn as the living stations of their class are and before
    /// them, then what is in sight (read from the executable, static, Fleet Operations and Roots, whose copies these
    /// are).
    pub(super) fn shown(&self) -> Vec<Shown> {
        let live = self.view.visible_to(self.player);
        let copies = self.copies.iter().filter(|(id, _)| live.iter().all(|u| u.id != *id)).map(|&(id, spot)| Shown {
            id,
            def: spot.def,
            owner: spot.owner,
            at: Vec2::new(spot.pos.0.to_f32(), spot.pos.1.to_f32()),
        });
        let live_marks = live.iter().filter(|u| !u.flags.contains(UnitFlags::DYING)).map(|u| Shown {
            id: u.id,
            def: u.def,
            owner: u.owner,
            at: Vec2::new(u.pos.x.to_f32(), u.pos.z.to_f32()),
        });
        copies.chain(live_marks).collect()
    }
}

impl Default for RadarFeed {
    fn default() -> Self {
        RadarFeed { view: Arc::default(), player: PlayerId(0), selected: Vec::new(), content: None, camera: None, copies: Vec::new() }
    }
}

/// The radar's own state: the filters and the map's box.
#[derive(Resource, Debug, Default, Clone)]
pub struct RadarState {
    pub ships: Filter,
    pub stations: Filter,
    /// `None` until the first view; then it only grows (see [`RadarMap::grow`])
    /// unless a source sets the map's real box.
    pub map: Option<RadarMap>,
    /// Set the map once and keep it: the real map's box from the game setup.
    pub map_fixed: bool,
    /// The map's own rectangle (x, z) inside the square, when the game setup gave one. Without
    /// it the whole square counts as the map.
    pub bounds: Option<(Vec2, Vec2)>,
    /// What the minimap reads of each definition, cached (no key is read per unit per frame).
    pub defs: super::radar_layers::DefCache,
    /// The Armada I rule set (classic profile or the compatibility module), set with the map.
    pub armada1: bool,
    /// Visible units with resolved minimap artwork in this frame.
    pub(crate) art: BTreeSet<EntityId>,
}

/// The map point the player clicked on the square.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct RadarClick {
    /// Map space (x, z).
    pub at: Vec2,
    pub button: PointerButton,
    /// The point is inside the map's rectangle, not in a strip of the square beside it (a map
    /// that is not square leaves strips; orders are not given from them).
    pub inside_map: bool,
}

impl RadarState {
    /// Whether the map point `p` lies inside the map's rectangle.
    pub fn inside_map(&self, p: Vec2) -> bool {
        match (self.bounds, self.map) {
            (Some((lo, hi)), _) => p.cmpge(lo).all() && p.cmple(hi).all(),
            (None, Some(m)) => p.cmpge(m.min).all() && p.cmple(m.min + Vec2::splat(m.size)).all(),
            (None, None) => false,
        }
    }
}

/// One blip, in the square's `(u, v)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blip {
    pub id: EntityId,
    pub owner: PlayerId,
    pub kind: Kind,
    pub standing: Standing,
    pub at: Vec2,
    pub selected: bool,
    /// The stock look's edge in texels of the 128 x 128 grid: the definition's `mapSize` key,
    /// else 2 for a ship, 3 for a station, 1 for the rest (read from the executable, static;
    /// no data key carries the defaults).
    pub texels: f32,
}

impl Blip {
    /// The blip's edge in units.
    pub fn size(&self) -> f32 {
        match self.kind {
            Kind::Ship => SHIP_DOT,
            Kind::Station => STATION_DOT,
            Kind::Body => BODY_DOT,
        }
    }
}


pub(super) fn kind(content: Option<&ContentDb>, def: sta_sim::ContentKey) -> Kind {
    let Some(d) = content.and_then(|c| c.unit(def)) else { return Kind::Ship };
    let class = d.class.0.as_str();
    if d.resource.is_some() || class.contains("planet") || class.contains("moon") {
        Kind::Body
    } else if d.movement.max_speed.to_f32() <= 0.0 {
        Kind::Station
    } else {
        Kind::Ship
    }
}

pub(super) fn passes_filters(state: &RadarState, kind: Kind, standing: Standing) -> bool {
    match kind {
        Kind::Ship => state.ships,
        Kind::Station => state.stations,
        Kind::Body => Filter::All,
    }.passes(standing)
}

/// Filtered fallback dots of what is [shown](RadarFeed::shown), in its order. Resolved artwork replaces the dot.
pub fn blips(feed: &RadarFeed, state: &RadarState, map: &RadarMap) -> Vec<Blip> {
    let db = feed.content.as_deref();
    feed.shown()
        .into_iter()
        .filter_map(|u| {
            if state.art.contains(&u.id) {
                return None;
            }
            let info = feed.content.as_ref().and_then(|c| state.defs.get(c, u.def, state.armada1));
            let kind = kind(db, u.def);
            let st = standing(&feed.view, feed.player, u.owner);
            passes_filters(state, kind, st).then(|| Blip {
                id: u.id,
                owner: u.owner,
                kind,
                standing: st,
                at: map.to_square(u.at),
                selected: feed.selected.contains(&u.id),
                texels: info.as_ref().and_then(|i| i.keys.size).unwrap_or(match kind {
                    Kind::Ship => super::radar_layers::SHIP_TEXELS,
                    Kind::Station => super::radar_layers::STATION_TEXELS,
                    Kind::Body => super::radar_layers::OTHER_TEXELS,
                }),
            })
        })
        .collect()
}

/// A blip's colour: Refit's relation fallback, dim for bodies.
pub fn blip_colour(theme: &Theme, b: &Blip) -> Color {
    match (b.kind, b.standing) {
        (Kind::Body, _) => theme.text_off,
        (_, Standing::Own) => theme.good,
        (_, Standing::Ally) => theme.accent2,
        (_, Standing::Enemy) => theme.bad,
        (_, Standing::Neutral) => theme.warn,
    }
}

/// A filter dot's colour: the state's blip colour, dim unless it is the one in force.
pub fn dot_colour(theme: &Theme, f: Filter, lit: bool) -> Color {
    let c = match f {
        Filter::All => theme.text,
        Filter::Allies => theme.accent2,
        Filter::Enemies => theme.bad,
        Filter::Neutral => theme.warn,
    };
    if lit { c } else { mix(c, theme.panel, 0.65) }
}

// ---- the widgets ----------------------------------------------------------

/// The radar's outermost node.
#[derive(Component)]
pub struct RadarRoot;

/// The replaceable presentation below the persistent radar owner.
#[derive(Component)]
struct RadarChrome;

/// The map square; blips and the camera outline are its children.
#[derive(Component)]
pub struct RadarSquare;

/// On the square of the stock look: its dots are filled squares of the stock's texel sizes
/// with no selection ring.
#[derive(Component)]
pub struct StockRadar;

#[derive(Component)]
pub struct RadarBlip(pub EntityId);

/// One line of the camera's outline in the square.
#[derive(Component)]
pub struct RadarCamera(pub usize);

/// A dot of a filter strip: pick `state` for ships or stations.
#[derive(Component, Debug, Clone, Copy)]
pub struct FilterDot {
    pub station: bool,
    pub state: Filter,
}

/// The name beside a strip: click for the next state.
#[derive(Component, Debug, Clone, Copy)]
pub struct FilterName {
    pub station: bool,
}

/// Blip entities by sim entity.
#[derive(Resource, Default)]
pub struct BlipEntities(BTreeMap<EntityId, Entity>);

/// A caption of the Refit-layout radar: the mod's sprite font where it has one, the TTF
/// otherwise (ADR 0007 T1; same path as the other Refit HUD labels in `hud/panels.rs`).
fn text(s: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    sprite_text(s, size, color)
}

fn strip(theme: &Theme, station: bool) -> impl Bundle {
    let dots: Vec<_> = Filter::ALL
        .iter()
        .map(|&state| {
            let ring = state == Filter::All;
            (
                FilterDot { station, state },
                Node {
                    width: Val::Px(FILTER_DOT),
                    height: Val::Px(FILTER_DOT),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: if station { BorderRadius::px(2.0, 2.0, 2.0, 2.0) } else { BorderRadius::MAX },
                    ..default()
                },
                BackgroundColor(if ring { Color::NONE } else { dot_colour(theme, state, false) }),
                BorderColor::all(dot_colour(theme, state, false)),
            )
        })
        .collect();
    (
        Node { align_items: AlignItems::Center, column_gap: Val::Px(theme.gap * 0.75), ..default() },
        Children::spawn((
            Spawn((
                FilterName { station },
                Node { margin: UiRect::right(Val::Px(2.0)), ..default() },
                children![text(tr(if station { "Stations" } else { "Ships" }), theme.micro_size, theme.text_dim)],
            )),
            SpawnIter(dots.into_iter()),
        )),
    )
}

fn stock_rect(r: crate::ui::hud::layout::R) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(r.x),
        top: Val::Px(r.y),
        width: Val::Px(r.w),
        height: Val::Px(r.h),
        ..default()
    }
}

fn spawn_stock(commands: &mut Commands, root: Entity, theme: &Theme, cfg: &HudConfig, profile: UiProfile) {
    let Some(gui) = cfg.gui.as_ref() else { return };
    let layout = StockLayout::for_aspect_fit(gui, cfg.aspect, cfg.fit);
    let area = layout.panel("minimap");
    let chrome = commands.spawn((
        RadarChrome,
        Node {
            position_type: PositionType::Relative,
            width: Val::Px(area.map_or(0.0, |r| r.w)),
            height: Val::Px(area.map_or(0.0, |r| r.h)),
            display: if area.is_some() { Display::Flex } else { Display::None },
            ..default()
        },
    )).id();
    commands.entity(root).add_child(chrome);
    let Some(_) = area else { return };

    for piece in layout.pieces_in("minimap", "minimapBackgroundPanel") {
        commands.spawn((
            stock_rect(piece.rect),
            GuiImage::new(piece.name).with_frame(piece.frame),
            Pickable::IGNORE,
            ChildOf(chrome),
        ));
    }

    let Some(display) = layout.rect("minimapDisplayArea") else { return };
    commands.spawn((
        stock_rect(display),
        BackgroundColor(mix(theme.panel, theme.track, 0.5)),
        Pickable::IGNORE,
        ChildOf(chrome),
    ));
    if let Some(sprite) = layout.name("minimapBackgroundSprite") {
        commands.spawn((
            stock_rect(display),
            GuiImage::new(sprite).with_sampling(GuiImageSampling::Linear),
            Pickable::IGNORE,
            ChildOf(chrome),
        ));
    }
    commands.spawn((
        RadarSquare,
        StockRadar,
        RelativeCursorPosition::default(),
        Node { overflow: Overflow::clip(), ..stock_rect(display) },
        BackgroundColor(Color::NONE),
        ChildOf(chrome),
    ));

    for (station, key, fallback) in [
        (false, "minimapShipFilterArea", "mapfilter_ship_button"),
        (true, "minimapStationFilterArea", "mapfilter_station_button"),
    ] {
        let Some(rect) = layout.rect(key) else { continue };
        let picture_key = if station { "minimapStationFilterButton" } else { "minimapShipFilterButton" };
        let picture = layout.name(picture_key).unwrap_or(fallback);
        // A standard button of the original: its face takes the shared button colours by state (`button_face`);
        // where none apply (Native) it keeps the plain picture.
        let button = commands.spawn((
            FilterName { station },
            crate::ui::notices::Tooltip::new(crate::shared::i18n::tooltip_key(if station { "Stations" } else { "Ships" })),
            stock_rect(rect),
            UiButton,
            WidgetState::Normal,
            GuiButton { names: vec![picture.to_owned()], keep_label: false },
            GuiButtonColors { normal: Color::WHITE, hovered: Color::WHITE, pressed: Color::WHITE, disabled: Color::WHITE, active: Color::WHITE },
            crate::ui::hud::button_face::StandardFace,
            ChildOf(chrome),
        )).id();
        // The Armada II family's filters have the button panel's border: the cfg's, else the standard one (read from
        // the executable, static).
        let bordered = match profile {
            UiProfile::Armada2 | UiProfile::FleetOps => true,
            UiProfile::Armada1 | UiProfile::Lcars => false,
        };
        if bordered {
            let key = if station { "minimapStationFilterBorder" } else { "minimapShipFilterBorder" };
            crate::ui::hud::button_border::attach(commands, button, layout.name(key).unwrap_or(crate::ui::hud::button_border::STANDARD));
        }
        // No caption in the stock look: the gui cfg gives the filter areas a picture and no
        // text key, and a caption drew over the authored button art at every size. The
        // tooltip carries the name (read from data; the original draws none).
    }
}

/// Spawn the radar bottom left, in the theme's panel. Does nothing if one exists.
pub fn spawn_radar(
    editing: Option<Res<crate::shared::run::EditorOpen>>,
    mut commands: Commands,
    theme: Res<Theme>,
    profile: Option<Res<UiProfile>>,
    config: Option<Res<HudConfig>>,
    existing: Query<(Entity, Option<&Children>), With<RadarRoot>>,
) {
    let t = &*theme;
    let stock = profile.map(|p| *p).filter(|p| editing.is_none() && p.is_stock() && config.as_ref().is_some_and(|c| c.gui.is_some()));
    let root = if let Some((root, children)) = existing.iter().next() {
        if children.is_some_and(|children| !children.is_empty()) { return; }
        root
    } else {
        commands.spawn((
            RadarRoot,
            RelativeCursorPosition::default(),
            Node { position_type: PositionType::Absolute, left: Val::Px(10.0), bottom: Val::Px(10.0), ..default() },
        )).id()
    };
    if let Some(profile) = stock {
        spawn_stock(&mut commands, root, t, config.as_ref().unwrap(), profile);
        return;
    }
    let content = (
        Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(t.gap * 0.5), ..default() },
        children![
            (
                Node { justify_content: JustifyContent::SpaceBetween, width: Val::Px(RADAR_SIDE), ..default() },
                children![strip(t, false), strip(t, true)],
            ),
            (
                RadarSquare,
                RelativeCursorPosition::default(),
                Node {
                    width: Val::Px(RADAR_SIDE),
                    height: Val::Px(RADAR_SIDE),
                    overflow: Overflow::clip(),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(mix(t.panel, t.track, 0.5)),
                BorderColor::all(t.accent2),
            ),
        ],
    );
    commands.entity(root).with_child((
        RadarChrome,
        panel_with(t, text(t.caps(&tr("Radar"), t.caps_titles), t.title_size, t.title), content),
    ));
}

// ---- systems ---------------------------------------------------------------

/// Copy the game's view, player, selection, content and last-seen copies into the feed.
pub fn feed_from_link(
    link: Res<SimLink>,
    selection: Res<Selection>,
    content: Option<Res<ContentRes>>,
    copies: Option<Res<StationCopies>>,
    mut feed: ResMut<RadarFeed>,
) {
    feed.view = link.curr().clone();
    feed.player = link.player();
    feed.selected.clone_from(&selection.0);
    feed.content = content.map(|c| c.0.clone());
    feed.copies.clear();
    if let Some(copies) = copies {
        feed.copies.extend(copies.memory.copies());
    }
}

/// Keep the radar square stable when a test scene has no authored map bounds.
pub(super) fn fit_map(feed: Res<RadarFeed>, mut state: ResMut<RadarState>) {
    if !state.map_fixed
        && let Some(fit) = RadarMap::fit(&feed.view)
    {
        state.map = Some(state.map.map_or(fit, |m| m.grow(fit)));
    }
}

/// The box the square's children lay out in: inside the legacy square's 1 unit border (the
/// stock display area has none). The percent-placed blips and the fog follow the same box.
pub(super) fn square_inner(square: &Node) -> Vec2 {
    let border = |b: Val| match b { Val::Px(b) => b, _ => 0.0 };
    Vec2::new(
        match square.width { Val::Px(w) if w > 0.0 => w, _ => RADAR_SIDE },
        match square.height { Val::Px(h) if h > 0.0 => h, _ => RADAR_SIDE },
    ) - Vec2::new(border(square.border.left) + border(square.border.right), border(square.border.top) + border(square.border.bottom))
}

/// A straight line from `a` to `b` in the square's units, as a node turned to its direction.
pub(super) fn line_node(a: Vec2, b: Vec2, width: f32) -> (Node, UiTransform) {
    let (mid, d) = ((a + b) / 2.0, b - a);
    let node = Node {
        position_type: PositionType::Absolute,
        left: Val::Px(mid.x - d.length() / 2.0),
        top: Val::Px(mid.y - width / 2.0),
        width: Val::Px(d.length()),
        height: Val::Px(width),
        ..default()
    };
    (node, UiTransform::from_rotation(Rot2::radians(d.y.atan2(d.x))))
}

/// Place the blips and the camera outline.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::type_complexity)]
pub fn refresh(
    mut commands: Commands,
    theme: Res<Theme>,
    feed: Res<RadarFeed>,
    teams: Option<Res<crate::shared::team_colours::TeamColours>>,
    map_teams: Option<Res<crate::shared::team_colours::MapTeamColours>>,
    state: Res<RadarState>,
    mut ents: ResMut<BlipEntities>,
    square: Query<(Entity, &Node, Has<StockRadar>), (With<RadarSquare>, Without<RadarCamera>)>,
    mut nodes: Query<(&mut Node, &mut BackgroundColor, &mut BorderColor), (Without<RadarCamera>, Without<RadarSquare>)>,
    outline: Query<(Entity, &RadarCamera)>,
    mut lines_q: Query<(&mut Node, &mut UiTransform, &mut BackgroundColor), (With<RadarCamera>, Without<RadarSquare>)>,
) {
    let Ok((square, square_node, stock)) = square.single() else { return };
    let Some(map) = state.map else { return };
    let list = blips(&feed, &state, &map);
    let live: Vec<EntityId> = list.iter().map(|b| b.id).collect();
    ents.0.retain(|id, e| {
        let keep = live.contains(id);
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });
    let t = &*theme;
    for b in &list {
        let d = b.size();
        // The stock look: a filled square of `texels` of the 128 grid (a share of the square, so
        // the same at any size), no ring. The other look keeps its round dots and ring.
        let node = if stock {
            let side = b.texels / super::radar_layers::GRID as f32 * 100.0;
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(b.at.x * 100.0),
                top: Val::Percent(b.at.y * 100.0),
                margin: UiRect::all(Val::Percent(-side / 2.0)),
                width: Val::Percent(side),
                height: Val::Percent(side),
                ..default()
            }
        } else {
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(b.at.x * 100.0),
                top: Val::Percent(b.at.y * 100.0),
                margin: UiRect::all(Val::Px(-d / 2.0)),
                width: Val::Px(d),
                height: Val::Px(d),
                border: UiRect::all(Val::Px(if b.selected { 2.0 } else { 0.0 })),
                border_radius: if b.kind == Kind::Station { BorderRadius::ZERO } else { BorderRadius::MAX },
                ..default()
            }
        };
        let mark = b.owner.is_player()
            .then(|| crate::shared::team_colours::owner_mark_colour(teams.as_deref(), map_teams.as_deref(), b.owner))
            .flatten();
        let bg = mark.unwrap_or_else(|| blip_colour(t, b));
        let ring = if b.selected && !stock { mark.unwrap_or(Color::WHITE) } else { Color::NONE };
        match ents.0.get(&b.id).and_then(|&e| nodes.get_mut(e).ok()) {
            Some((mut n, mut c, mut br)) => {
                if *n != node {
                    *n = node;
                }
                if c.0 != bg {
                    c.0 = bg;
                }
                *br = BorderColor::all(ring);
            }
            None => {
                let e = commands
                    .spawn((RadarBlip(b.id), node, BackgroundColor(bg), BorderColor::all(ring), Pickable::IGNORE, ChildOf(square)))
                    .id();
                ents.0.insert(b.id, e);
            }
        }
    }
    // The camera's outline: thin lines, each a node turned to its direction.
    let (lines, colour) = feed.camera.map_or((Vec::new(), Color::WHITE), |c| c.lines(map, square_inner(square_node)));
    let have: Vec<(Entity, usize)> = outline.iter().map(|(e, c)| (e, c.0)).collect();
    for (e, i) in &have {
        if *i >= lines.len() {
            commands.entity(*e).despawn();
        }
    }
    for (i, &(a, b)) in lines.iter().enumerate() {
        let (node, tf) = line_node(a, b, 1.5);
        match have.iter().find(|(_, j)| *j == i) {
            Some((e, _)) => {
                if let Ok((mut n, mut t, mut c)) = lines_q.get_mut(*e) {
                    *n = node;
                    *t = tf;
                    c.set_if_neq(BackgroundColor(colour));
                }
            }
            None => {
                // Over the fog; under the black strips (`radar_layers`).
                commands.spawn((RadarCamera(i), node, tf, BackgroundColor(colour), ZIndex(5), Pickable::IGNORE, ChildOf(square)));
            }
        }
    }
}

/// Light the dot of the filter in force.
pub fn paint_filters(theme: Res<Theme>, state: Res<RadarState>, mut dots: Query<(&FilterDot, &mut BackgroundColor, &mut BorderColor)>) {
    for (d, mut bg, mut border) in &mut dots {
        let lit = (if d.station { state.stations } else { state.ships }) == d.state;
        let c = dot_colour(&theme, d.state, lit);
        let fill = if d.state == Filter::All { Color::NONE } else { c };
        if bg.0 != fill {
            bg.0 = fill;
        }
        *border = BorderColor::all(c);
    }
}

/// Pick a filter state; the pure part of a click on a dot or a name.
pub fn set_filter(state: &mut RadarState, station: bool, to: Option<Filter>) {
    let f = if station { &mut state.stations } else { &mut state.ships };
    *f = to.unwrap_or(f.next());
}

/// The click for a pointer at `normalized` (the square's own `-0.5..0.5` coordinates, so
/// independent of its pixel size and of the window): the map point under it, and whether that
/// point is inside the map's rectangle.
pub fn click_at(state: &RadarState, map: RadarMap, normalized: Vec2, button: PointerButton) -> RadarClick {
    let uv = (normalized + Vec2::splat(0.5)).clamp(Vec2::ZERO, Vec2::ONE);
    let at = map.to_world(uv);
    RadarClick { at, button, inside_map: state.inside_map(at) }
}

fn on_click(
    ev: On<PointerClick>,
    dots: Query<&FilterDot>,
    names: Query<&FilterName>,
    squares: Query<&RelativeCursorPosition, With<RadarSquare>>,
    mut state: ResMut<RadarState>,
    mut out: MessageWriter<RadarClick>,
) {
    let e = ev.entity;
    if let Ok(d) = dots.get(e) {
        set_filter(&mut state, d.station, Some(d.state));
    } else if let Ok(n) = names.get(e) {
        set_filter(&mut state, n.station, None);
    } else if let (Ok(rel), Some(map)) = (squares.get(e), state.map)
        && let Some(p) = rel.normalized
    {
        out.write(click_at(&state, map, p, ev.button));
    }
}

/// The map point a radar click moves the camera to: a primary-button click (a held right button
/// with an empty selection is sent as one by [`drag`]) inside the map's rectangle; a point in a
/// strip beside a non-square map does nothing (read from the executable, static).
pub fn camera_point(c: &RadarClick) -> Option<Vec2> {
    (c.button == PointerButton::Primary && c.inside_map).then_some(c.at)
}

/// Holding the left button on the square, or the right button with an EMPTY selection, keeps
/// sending camera clicks: dragging moves the camera along (`on_click` alone only sees the
/// release). Read from the executable, static: the command button with an empty selection moves
/// the camera to the map point every frame, like the other button; with a selection it orders
/// (`input::orders::radar_order`). INTERIM: a non-empty selection that holds no own unit (an
/// inspected enemy) neither orders nor moves the camera; what the original does there is not
/// established. Only a point inside the map's rectangle moves it: a click or
/// drag in a strip of the square beside a non-square map does nothing (same grade). A pointer that has left the
/// square moves nothing until it is back, and the tactical view takes clicks only, no drag (read from the executable,
/// static, Armada II; Armada I not read). The same in every look: the input rules are not part of the look.
fn drag(
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    squares: Query<&RelativeCursorPosition, With<RadarSquare>>,
    state: Res<RadarState>,
    feed: Res<RadarFeed>,
    tactical: Option<Res<crate::shared::camera::TacticalView>>,
    mut held: Local<[bool; 2]>,
    mut out: MessageWriter<RadarClick>,
) {
    let (Some(buttons), Ok(rel), Some(map)) = (buttons, squares.single(), state.map) else { return };
    if buttons.just_pressed(MouseButton::Left) {
        held[0] = rel.cursor_over;
    }
    if buttons.just_pressed(MouseButton::Right) {
        held[1] = rel.cursor_over && feed.selected.is_empty();
    }
    held[0] &= buttons.pressed(MouseButton::Left);
    held[1] &= buttons.pressed(MouseButton::Right);
    if (held[0] || held[1])
        && rel.cursor_over
        && crate::shared::camera::overview_active(tactical)
        && let Some(p) = rel.normalized
    {
        let click = click_at(&state, map, p, PointerButton::Primary);
        if click.inside_map {
            out.write(click);
        }
    }
}

pub struct RadarPlugin;

/// Radar UI is rebuilt and refreshed before the HUD positions its root.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RadarUi;

// Bevy's own change detection stands in for a cloned-and-compared snapshot of
// `HudConfig` (a `GuiLayout` is several `BTreeMap<String, _>`s, so cloning and
// comparing it every frame costs real time for a rebuild that fires maybe
// once a match): `fit_screen` and `apply_race` only write `config.aspect`,
// `.fit` or `.gui` when the new value differs, and `sync_profile` only writes
// `UiProfile` the same way, so `is_changed()` on either is already gated on
// an actual change (measured, trace build: ~0.21 ms/frame before, now runs
// only on the rare frame something changed).
fn rebuild_on_theme_change(
    (editing, mut last_mode): (Option<Res<crate::shared::run::EditorOpen>>, Local<Option<bool>>),
    mut commands: Commands,
    theme: Res<Theme>,
    profile: Option<Res<UiProfile>>,
    config: Option<Res<HudConfig>>,
    roots: Query<Option<&Children>, With<RadarRoot>>,
    mut blips: ResMut<BlipEntities>,
) {
    let changed = *last_mode != Some(editing.is_some())
        || theme.is_changed()
        || profile.as_ref().is_some_and(|p| p.is_changed())
        || config.as_ref().is_some_and(|c| c.is_changed());
    *last_mode = Some(editing.is_some());
    if !changed {
        return;
    }
    for children in &roots {
        for child in children.into_iter().flatten() {
            commands.entity(*child).despawn();
        }
    }
    blips.0.clear();
}

/// The map editor owns the left edge. Use the standalone radar in the
/// opposite corner, even when the race GUI normally embeds it in a console.
fn editor_position(mut roots: Query<&mut Node, With<RadarRoot>>) {
    for mut node in &mut roots {
        if node.right != Val::Px(10.0) || node.left != Val::Auto {
            node.left = Val::Auto;
            node.top = Val::Auto;
            node.right = Val::Px(10.0);
            node.bottom = Val::Px(10.0);
        }
    }
}

impl Plugin for RadarPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ThemePlugin>() {
            app.add_plugins(ThemePlugin);
        }
        super::radar_trace::install(app);
        app.add_plugins(super::radar_fog::RadarFogPlugin)
            .add_plugins(super::radar_layers::RadarLayersPlugin)
            .add_plugins(super::radar_ping::RadarPingPlugin)
            .add_plugins(super::radar_repair::RadarRepairPlugin)
            .init_resource::<RadarFeed>()
            .init_resource::<RadarState>()
            .init_resource::<BlipEntities>()
            .add_message::<RadarClick>()
            .add_observer(on_click)
            .add_systems(Startup, spawn_radar)
            .add_systems(
                Update,
                (
                    rebuild_on_theme_change,
                    spawn_radar,
                    editor_position.run_if(resource_exists::<crate::shared::run::EditorOpen>),
                    feed_from_link.run_if(resource_exists::<SimLink>).run_if(not(resource_exists::<super::hud::ExternalFeed>)),
                    // Not over a cutscene: the hidden square keeps its last cursor position.
                    drag.run_if(not(crate::shared::run::cutscene_running)),
                    fit_map,
                    refresh,
                    paint_filters,
                ).chain().in_set(GameSet::Ui).in_set(RadarUi).after(ProfileSync),
            );
    }
}

// ---- frame runs --------------------------------------------------------------

/// `STA64_UI_RADAR=1`: draw the radar over the headless frames
/// (`--headless --frames`). An environment switch, not a flag: `app.rs` is
/// the INT lane's; INT-M3 can promote it.
pub fn frame_overlay_requested() -> bool {
    std::env::var("STA64_UI_RADAR").as_deref() == Ok("1")
}

/// Add the radar to a frame run: a 2D camera into the capture image `target`,
/// the UI scaled to the 1080-unit screen the theme is written for, and the
/// radar's root aimed at that camera.
pub fn add_frame_overlay(app: &mut App, target: Handle<Image>, frame_height: u32) {
    use bevy::camera::RenderTarget;
    app.add_plugins(RadarPlugin).insert_resource(UiScale(frame_height as f32 / 1080.0)).add_systems(
        Startup,
        move |mut commands: Commands| {
            let cam = commands
                .spawn((
                    Camera2d,
                    Camera { order: 1, clear_color: ClearColorConfig::None, ..default() },
                    RenderTarget::from(target.clone()),
                    Msaa::Off,
                ))
                .id();
            commands.insert_resource(FrameUiCamera(cam));
        },
    );
    app.add_systems(Update, aim_at_camera.before(GameSet::Ui));
}

#[derive(Resource)]
pub(crate) struct FrameUiCamera(pub(crate) Entity);

fn aim_at_camera(mut commands: Commands, cam: Option<Res<FrameUiCamera>>, roots: Query<Entity, (With<RadarRoot>, Without<UiTargetCamera>)>) {
    let Some(cam) = cam else { return };
    for e in &roots {
        commands.entity(e).insert(UiTargetCamera(cam.0));
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::configure_sets;
    use crate::render::fog::{FogGrid, FogState};
    use crate::ui::radar_fog::RadarFog;
    use sta_bench::parse::SceneFile;
    use sta_bench::run::{Bench, RunConfig};
    use sta_sim::command::{Command, CommandKind, Order};
    use sta_sim::fake::ViewLog;
    use sta_sim::{Vec3 as SimVec3, WorldSource};

    /// A drag begun on the square moves the camera; while a cutscene runs it sends nothing
    /// (the hidden square keeps its last cursor position), and it works again after.
    #[test]
    fn the_minimap_drag_sends_no_click_during_a_cutscene() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<RadarClick>()
            .init_resource::<ButtonInput<MouseButton>>()
            .insert_resource(RadarState { map: Some(RadarMap { min: Vec2::ZERO, size: 100.0 }), ..default() })
            .init_resource::<RadarFeed>()
            .init_resource::<crate::shared::run::CineractiveState>()
            .add_systems(Update, drag.run_if(not(crate::shared::run::cutscene_running)));
        app.world_mut().spawn((RadarSquare, RelativeCursorPosition { cursor_over: true, normalized: Some(Vec2::ZERO) }));
        let sent = |app: &mut App| app.world_mut().resource_mut::<Messages<RadarClick>>().drain().count();
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.update();
        assert_eq!(sent(&mut app), 1, "the drag sends clicks without a cutscene");
        app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = true;
        app.update();
        app.update();
        assert_eq!(sent(&mut app), 0, "no click during a cutscene");
        app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = false;
        app.update();
        assert_eq!(sent(&mut app), 1, "it sends again after");
    }

    /// The camera follows the left button, or the right button with an empty selection, over a point
    /// inside the map; the right button with a selection orders instead (`radar_order`; an enemy-only
    /// selection gives no order and no camera move, INTERIM), and
    /// a strip beside a non-square map does nothing for either (read from the executable, static;
    /// the same in every look).
    #[test]
    fn the_minimap_camera_follows_left_or_empty_selection_right_and_ignores_strips() {
        // A 2:1 map in its square: the middle half of the square's height is map.
        let (lo, hi) = (Vec2::ZERO, Vec2::new(2000.0, 1000.0));
        let (mut log, db, flagship) = log();
        let enemy = omniscient(feed_at(&mut log, &db, 0)).view.units.iter().find(|u| u.owner != ME).unwrap().id;
        // 0: empty selection, 1: an own unit, 2: an enemy only (inspected).
        for (sel, button, at, moves) in [
            (0, MouseButton::Left, Vec2::ZERO, true),
            (0, MouseButton::Right, Vec2::ZERO, true),
            (1, MouseButton::Right, Vec2::ZERO, false),
            (2, MouseButton::Right, Vec2::ZERO, false),
            (1, MouseButton::Left, Vec2::ZERO, true),
            (2, MouseButton::Left, Vec2::ZERO, true),
            (0, MouseButton::Left, Vec2::new(0.0, 0.4), false),
            (0, MouseButton::Right, Vec2::new(0.0, -0.4), false),
        ] {
            let mut feed = omniscient(feed_at(&mut log, &db, 0));
            feed.selected = [Vec::new(), vec![flagship], vec![enemy]][sel].clone();
            let own = sel;
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .add_message::<RadarClick>()
                .init_resource::<ButtonInput<MouseButton>>()
                .insert_resource(RadarState { map: Some(RadarMap::of_bounds(lo, hi)), map_fixed: true, bounds: Some((lo, hi)), ..default() })
                .insert_resource(feed)
                .add_systems(Update, drag);
            app.world_mut().spawn((RadarSquare, RelativeCursorPosition { cursor_over: true, normalized: Some(at) }));
            app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(button);
            app.update();
            let sent: Vec<RadarClick> = app.world_mut().resource_mut::<Messages<RadarClick>>().drain().collect();
            assert_eq!(sent.iter().filter_map(camera_point).count(), usize::from(moves), "own={own} {button:?} {at}: {sent:?}");
            assert!(sent.iter().all(|c| c.button == PointerButton::Primary && c.inside_map));
        }
    }

    /// A held button sends clicks only while the pointer is on the square and the overview camera has the view; back on
    /// the square it goes on.
    #[test]
    fn a_drag_rests_beside_the_square_and_in_the_tactical_view() {
        use crate::shared::camera::TacticalView;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<RadarClick>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<TacticalView>()
            .insert_resource(RadarState { map: Some(RadarMap { min: Vec2::ZERO, size: 100.0 }), ..default() })
            .init_resource::<RadarFeed>()
            .add_systems(Update, drag);
        let square = app.world_mut().spawn((RadarSquare, RelativeCursorPosition { cursor_over: true, normalized: Some(Vec2::ZERO) })).id();
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        for (over, tactical, sends) in [(true, false, 1), (false, false, 0), (true, false, 1), (true, true, 0)] {
            app.world_mut().get_mut::<RelativeCursorPosition>(square).unwrap().cursor_over = over;
            app.insert_resource(if tactical { TacticalView::active_for_test() } else { TacticalView::default() });
            app.update();
            let sent = app.world_mut().resource_mut::<Messages<RadarClick>>().drain().count();
            assert_eq!(sent, sends, "over the square: {over}, tactical view: {tactical}");
            // The button stays down: only the first update has the press.
            app.world_mut().resource_mut::<ButtonInput<MouseButton>>().clear();
        }
    }

    /// The tactical camera is a circle round its point through the camera, with a tick on the side it looks to.
    #[test]
    fn the_tactical_outline_is_a_circle_with_a_tick_ahead() {
        let map = RadarMap { min: Vec2::ZERO, size: 1000.0 };
        let side = Vec2::splat(100.0);
        // The camera stands south of its point, so it looks north: up the screen.
        let outline = CameraOutline::Tactical { pivot: Vec2::new(500.0, 500.0), eye: Vec2::new(500.0, 400.0) };
        let (lines, colour) = outline.lines(map, side);
        assert_eq!((lines.len(), colour), (CIRCLE_SIDES + 1, Color::srgb(1.0, 1.0, 0.0)));
        let (tick, circle) = lines.split_last().unwrap();
        assert!(circle.iter().all(|(a, b)| (a.distance(Vec2::splat(50.0)) - 10.0).abs() < 1e-3 && (b.distance(Vec2::splat(50.0)) - 10.0).abs() < 1e-3));
        assert!(tick.0.distance(Vec2::new(50.0, 40.0)) < 1e-3 && tick.1.distance(Vec2::new(50.0, 33.0)) < 1e-3, "{tick:?}");
        let above = CameraOutline::Tactical { pivot: Vec2::splat(500.0), eye: Vec2::splat(500.0) };
        assert!(above.lines(map, side).0.is_empty(), "straight over its point");
    }

    /// A last-seen copy is a blip as the living station's is, of the owner and at the place of then; the station's own
    /// blip stands for it as soon as it is in sight.
    #[test]
    fn a_last_seen_copy_is_a_blip_of_the_owner_and_place_of_then() {
        let (mut log, db, _) = log();
        let mut feed = omniscient(feed_at(&mut log, &db, 0));
        let map = RadarMap::fit(&feed.view).unwrap();
        let (mut view, state) = ((*feed.view).clone(), RadarState::default());
        let live = blips(&feed, &state, &map).into_iter().find(|b| b.kind == Kind::Station && b.standing == Standing::Enemy).unwrap();
        let station = view.unit(live.id).unwrap().clone();
        let spot = Spot { pos: (station.pos.x, station.pos.z), owner: live.owner, edge: sta_core::Fixed::ZERO, def: station.def, progress: None };
        feed.copies = vec![(live.id, spot)];
        assert_eq!(blips(&feed, &state, &map).iter().filter(|b| b.id == live.id).count(), 1, "in sight");
        // Gone, or out of sight: the copy stands for it, and the filters see the owner of then.
        view.units.retain(|u| u.id != live.id);
        feed.view = Arc::new(view);
        assert_eq!(blips(&feed, &state, &map).first(), Some(&live));
        let own = RadarState { stations: Filter::Allies, ..default() };
        assert!(blips(&feed, &own, &map).iter().all(|b| b.id != live.id));
    }

    #[test]
    fn only_a_primary_click_inside_the_map_is_a_camera_point() {
        let click = |button, inside_map| RadarClick { at: Vec2::new(3.0, 4.0), button, inside_map };
        assert_eq!(camera_point(&click(PointerButton::Primary, true)), Some(Vec2::new(3.0, 4.0)));
        assert_eq!(camera_point(&click(PointerButton::Primary, false)), None, "a strip");
        assert_eq!(camera_point(&click(PointerButton::Secondary, true)), None, "an order, not the camera");
    }

    const SCENE: &str = include_str!("../../../sta64/tests/fixtures/radar.ini");
    const ME: PlayerId = PlayerId(1);

    /// A recorded run of the radar scene: 90 ticks with the flagship ordered
    /// across the map, replayed from a `ViewLog`.
    fn log() -> (ViewLog, Arc<ContentDb>, EntityId) {
        let cfg = Arc::new(RunConfig::fake());
        let content = cfg.content.clone();
        let mut bench = Bench::build(cfg, &SceneFile::parse(SCENE).unwrap()).unwrap();
        let flagship = bench.resolve("flagship").unwrap();
        let order = Command {
            player: ME,
            seq: 0,
            kind: CommandKind::Order(Order::Move { units: vec![flagship], to: SimVec3::from_f32([1500.0, 0.0, 1500.0]), queue: false, mode: None }),
        };
        let batches = (0..90).map(|t| if t == 0 { vec![order.clone()] } else { Vec::new() });
        (ViewLog::record(&mut bench.sim, batches), content, flagship)
    }

    fn feed_at(log: &mut ViewLog, content: &Arc<ContentDb>, ticks: usize) -> RadarFeed {
        log.rewind();
        for _ in 0..ticks {
            log.step(&[]);
        }
        RadarFeed { view: log.view(), player: ME, selected: Vec::new(), content: Some(content.clone()), ..default() }
    }

    /// The same view without fog: everything is seen.
    fn omniscient(mut feed: RadarFeed) -> RadarFeed {
        let mut v = (*feed.view).clone();
        v.visibility.clear();
        feed.view = Arc::new(v);
        feed
    }

    fn ships(b: &[Blip]) -> Vec<&Blip> {
        b.iter().filter(|b| b.kind == Kind::Ship).collect()
    }

    #[test]
    fn blips_come_from_the_view_log() {
        let (mut log, db, flagship) = log();
        let fogged = feed_at(&mut log, &db, 0);
        let feed = omniscient(fogged.clone());
        let state = RadarState::default();
        let map = RadarMap::fit(&feed.view).unwrap();
        // The sim's visibility shows: of the rival's three units only the
        // raider near the flagship is seen.
        let seen = blips(&fogged, &state, &map);
        assert_eq!((seen.len(), seen.iter().filter(|b| b.standing == Standing::Enemy).count()), (6, 1), "{seen:?}");
        let b = blips(&feed, &state, &map);
        assert_eq!(b.len(), 8, "{b:?}");
        assert_eq!(ships(&b).len(), 5);
        assert_eq!(b.iter().filter(|b| b.kind == Kind::Station).count(), 2);
        assert_eq!(b.iter().filter(|b| b.kind == Kind::Body).count(), 1);
        // Own side and rivals (the ownerless moon is a body).
        let count = |s| b.iter().filter(|b| b.standing == s && b.kind != Kind::Body).count();
        assert_eq!((count(Standing::Own), count(Standing::Enemy)), (4, 3));
        // Everything lands inside the square, z up the screen.
        assert!(b.iter().all(|b| (0.0..=1.0).contains(&b.at.x) && (0.0..=1.0).contains(&b.at.y)), "{b:?}");
        let at = |b: &[Blip], id| b.iter().find(|b| b.id == id).unwrap().at;
        let rival = b.iter().find(|b| b.kind == Kind::Station && b.standing == Standing::Enemy).unwrap().at;
        let flag = at(&b, flagship);
        assert!(rival.y < flag.y && rival.x > flag.x, "the rival base is north-east of the flagship");
        // The recorded flagship moves; its blip follows it.
        let later = omniscient(feed_at(&mut log, &db, 80));
        let b2 = blips(&later, &state, &map);
        let p1 = at(&b2, flagship);
        assert!(p1.x > flag.x && p1.y < flag.y, "{flag} -> {p1}");
    }

    #[test]
    fn filters_pick_by_standing() {
        let (mut log, db, _) = log();
        let feed = omniscient(feed_at(&mut log, &db, 0));
        let map = RadarMap::fit(&feed.view).unwrap();
        let mut state = RadarState { ships: Filter::Enemies, stations: Filter::Allies, ..default() };
        let b = blips(&feed, &state, &map);
        assert!(ships(&b).iter().all(|b| b.standing == Standing::Enemy) && ships(&b).len() == 2);
        let stations: Vec<_> = b.iter().filter(|b| b.kind == Kind::Station).collect();
        assert!(stations.len() == 1 && stations[0].standing == Standing::Own);
        // Bodies ignore the filters; nothing else is neutral here.
        state.ships = Filter::Neutral;
        state.stations = Filter::Neutral;
        let b = blips(&feed, &state, &map);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].kind, Kind::Body);
        // Clicking cycles as stock does.
        let mut s = RadarState::default();
        set_filter(&mut s, false, None);
        set_filter(&mut s, true, Some(Filter::Neutral));
        assert_eq!((s.ships, s.stations), (Filter::Allies, Filter::Neutral));
        assert_eq!(Filter::Neutral.next(), Filter::All);
    }

    #[test]
    fn dying_units_leave_the_radar_and_the_map_never_shrinks() {
        let (mut log, db, _) = log();
        let mut feed = omniscient(feed_at(&mut log, &db, 0));
        let mut view = (*feed.view).clone();
        view.units[0].flags = view.units[0].flags | UnitFlags::DYING;
        feed.view = Arc::new(view);
        let map = RadarMap::fit(&feed.view).unwrap();
        assert_eq!(blips(&feed, &RadarState::default(), &map).len(), 7);

        let small = RadarMap { min: Vec2::new(0.0, 0.0), size: 1000.0 };
        let far = RadarMap { min: Vec2::new(2000.0, -500.0), size: 1000.0 };
        let both = small.grow(far);
        assert_eq!(both.grow(small), both);
        assert!(both.size >= 3000.0 && both.min == Vec2::new(0.0, -500.0));
        let p = Vec2::new(1234.0, 567.0);
        assert!(both.to_world(both.to_square(p)).distance(p) < 1e-3);
        // North is up: larger z is a smaller v.
        assert!(both.to_square(Vec2::new(0.0, 900.0)).y < both.to_square(Vec2::new(0.0, 100.0)).y);
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        configure_sets(&mut app);
        app.add_plugins(RadarPlugin);
        app.update();
        app
    }

    fn count<C: Component>(app: &mut App) -> usize {
        app.world_mut().query_filtered::<(), With<C>>().iter(app.world()).count()
    }

    #[test]
    fn theme_switch_rebuilds_ui_and_keeps_radar_data_and_fog() {
        let (mut log, db, flagship) = log();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<Assets<Image>>();
        configure_sets(&mut app);
        app.add_plugins(RadarPlugin);
        let map = RadarMap::of_bounds(Vec2::ZERO, Vec2::splat(2000.0));
        app.world_mut().resource_mut::<RadarState>().map = Some(map);
        app.world_mut().resource_mut::<RadarState>().map_fixed = true;
        app.world_mut().resource_mut::<RadarState>().ships = Filter::Enemies;
        app.world_mut().resource_mut::<RadarFeed>().clone_from(&omniscient(feed_at(&mut log, &db, 0)));
        app.world_mut().resource_mut::<RadarFeed>().selected = vec![flagship];
        app.insert_resource(FogState { grid: FogGrid::new([0.0, 0.0], [2000.0, 2000.0]), updates: 1 });
        app.update();
        let old_root = app.world_mut().query_filtered::<Entity, With<RadarRoot>>().single(app.world()).unwrap();
        let old_square = app.world_mut().query_filtered::<Entity, With<RadarSquare>>().single(app.world()).unwrap();
        let target = app.world_mut().spawn_empty().id();
        app.world_mut().entity_mut(old_root).insert(UiTargetCamera(target));
        assert!(count::<RadarFog>(&mut app) > 0);
        let old_blips = count::<RadarBlip>(&mut app);
        assert!(old_blips > 0);

        let new_theme = crate::ui::theme::Theme::from(crate::shared::ui_profile::UiProfile::Armada2);
        app.world_mut().insert_resource(new_theme.clone());
        app.update();
        let new_root = app.world_mut().query_filtered::<Entity, With<RadarRoot>>().single(app.world()).unwrap();
        let new_square = app.world_mut().query_filtered::<Entity, With<RadarSquare>>().single(app.world()).unwrap();
        assert_eq!(old_root, new_root);
        assert_eq!(app.world().get::<UiTargetCamera>(new_root).unwrap().0, target);
        assert_ne!(old_square, new_square);
        assert_eq!(app.world().get::<BackgroundColor>(new_square).unwrap().0, mix(new_theme.panel, new_theme.track, 0.5));
        assert_eq!(app.world().get::<BorderColor>(new_square).unwrap().top, new_theme.accent2);
        assert_eq!(count::<RadarBlip>(&mut app), old_blips);
        assert_eq!(count::<RadarFog>(&mut app), 1);
        let state = app.world().resource::<RadarState>();
        assert_eq!((state.ships, state.map, state.map_fixed), (Filter::Enemies, Some(map), true));
        assert_eq!(app.world().resource::<RadarFeed>().selected, vec![flagship]);
        assert!(app.world().resource::<BlipEntities>().0.values().all(|&entity| app.world().get::<RadarBlip>(entity).is_some()));
    }

    #[test]
    fn the_panel_has_a_square_two_strips_and_a_blip_per_unit() {
        let (mut log, db, flagship) = log();
        let mut app = app();
        // The kit's panel and the radar's pieces.
        assert_eq!(count::<RadarRoot>(&mut app), 1);
        assert_eq!(count::<super::super::theme::Panel>(&mut app), 1);
        assert_eq!(count::<RadarSquare>(&mut app), 1);
        assert_eq!(count::<FilterDot>(&mut app), 8);
        assert_eq!(count::<FilterName>(&mut app), 2);
        assert_eq!(count::<RadarBlip>(&mut app), 0);

        let mut feed = omniscient(feed_at(&mut log, &db, 0));
        feed.selected = vec![flagship];
        feed.camera = Some(CameraOutline::Footprint([Vec2::new(500.0, 500.0), Vec2::new(1500.0, 500.0), Vec2::new(1500.0, 1200.0), Vec2::new(500.0, 1200.0)]));
        *app.world_mut().resource_mut::<RadarFeed>() = feed;
        app.update();
        assert_eq!(count::<RadarBlip>(&mut app), 8);
        assert_eq!(count::<RadarCamera>(&mut app), 4);

        let theme = app.world().resource::<Theme>().clone();
        let ent = *app.world().resource::<BlipEntities>().0.get(&flagship).unwrap();
        let node = app.world().get::<Node>(ent).unwrap().clone();
        // Own ship, selected: green, 7 units, white ring.
        assert_eq!((node.width, node.height), (Val::Px(SHIP_DOT), Val::Px(SHIP_DOT)));
        assert_eq!(node.border, UiRect::all(Val::Px(2.0)));
        assert_eq!(app.world().get::<BackgroundColor>(ent).unwrap().0, theme.good);
        assert_eq!(app.world().get::<BorderColor>(ent).unwrap().top, Color::WHITE);

        // Pick "Enemies" for ships: the filter and the dots follow.
        let dot = app
            .world_mut()
            .query::<(Entity, &FilterDot)>()
            .iter(app.world())
            .find(|(_, d)| !d.station && d.state == Filter::Enemies)
            .unwrap()
            .0;
        assert_eq!(app.world().get::<BorderColor>(dot).unwrap().top, dot_colour(&theme, Filter::Enemies, false));
        set_filter(&mut app.world_mut().resource_mut::<RadarState>(), false, Some(Filter::Enemies));
        app.update();
        assert_eq!(count::<RadarBlip>(&mut app), 5, "2 enemy ships, 2 stations, the moon");
        assert_eq!(app.world().get::<BorderColor>(dot).unwrap().top, theme.bad, "the lit dot is the full colour");

        // Everything leaves the view: the blips go.
        app.world_mut().resource_mut::<RadarFeed>().view = Arc::new(WorldView::default());
        app.update();
        assert_eq!(count::<RadarBlip>(&mut app), 0);
    }

    fn stock_config() -> HudConfig {
        let cfg = "\
screenWidth = 1600
screenHeight = 1200
minimapPanelArea = 0 800 400 400
minimapBackgroundPanel = \"map_panel\"
minimapBackgroundPanelSize = 2
minimapBackgroundPanel_0 = 0 0 400 400
minimapBackgroundPanel_1 = 2 3 20 30
minimapBackgroundSprite = \"map_background\"
minimapDisplayArea = 10 20 320 280
minimapShipFilterArea = 4 305 120 30
minimapStationFilterArea = 140 305 120 30
minimapShipFilterButton = \"ship_art\"
minimapStationFilterButton = \"station_art\"
minimapShipFilterBorder = \"ship_border\"
";
        let (parsed, warnings) = sta_content::GuiCfg::parse("radar.cfg", cfg);
        assert!(warnings.is_empty(), "{warnings:?}");
        HudConfig { gui: Some(parsed.layout((1600, 1200))), aspect: 16.0 / 9.0, ..default() }
    }

    #[test]
    fn stock_rectangles_art_filters_and_state_survive_rebuild() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<Assets<Image>>();
        configure_sets(&mut app);
        app.insert_resource(crate::shared::ui_profile::UiProfile::Armada2);
        app.insert_resource(stock_config());
        app.add_plugins(RadarPlugin);
        let map = RadarMap::of_bounds(Vec2::ZERO, Vec2::splat(2000.0));
        app.world_mut().resource_mut::<RadarState>().map = Some(map);
        app.world_mut().resource_mut::<RadarState>().map_fixed = true;
        app.world_mut().resource_mut::<RadarState>().ships = Filter::Enemies;
        app.world_mut().resource_mut::<RadarFeed>().camera = Some(CameraOutline::Footprint([
            Vec2::new(500.0, 500.0),
            Vec2::new(1500.0, 500.0),
            Vec2::new(1500.0, 1500.0),
            Vec2::new(500.0, 1500.0),
        ]));
        app.insert_resource(FogState { grid: FogGrid::new([0.0, 0.0], [2000.0, 2000.0]), updates: 1 });
        app.update();

        let root = app.world_mut().query_filtered::<Entity, With<RadarRoot>>().single(app.world()).unwrap();
        let square = app.world_mut().query_filtered::<Entity, With<RadarSquare>>().single(app.world()).unwrap();
        let node = app.world().get::<Node>(square).unwrap();
        assert_eq!((node.left, node.top, node.width, node.height),
            (Val::Px(9.0), Val::Px(18.0), Val::Px(288.0), Val::Px(252.0)));
        assert_eq!(count::<super::super::theme::Panel>(&mut app), 0);
        assert_eq!(count::<FilterDot>(&mut app), 0);
        assert_eq!(count::<FilterName>(&mut app), 2);
        // No caption over the authored button art in the stock look.
        assert_eq!(count::<crate::render::sprite_font::SpriteText>(&mut app), 0);
        assert_eq!(count::<Text>(&mut app), 0);
        // The panel's two pieces, the background, and a border on each filter: the cfg's and the standard one.
        assert_eq!(count::<GuiImage>(&mut app), 5);
        // The filters are standard buttons: their faces take the shared button colours.
        let filters = app.world_mut().query_filtered::<&GuiButton, (With<FilterName>, With<crate::ui::hud::button_face::StandardFace>)>()
            .iter(app.world()).map(|b| b.names[0].clone()).collect::<Vec<_>>();
        assert!(filters.contains(&"ship_art".to_owned()) && filters.contains(&"station_art".to_owned()), "{filters:?}");
        assert_eq!(count::<RadarFog>(&mut app), 1);
        let outline = app.world_mut().query::<(&RadarCamera, &Node)>().iter(app.world())
            .find(|(camera, _)| camera.0 == 0).map(|(_, node)| node.clone()).unwrap();
        assert_eq!((outline.left, outline.top, outline.width),
            (Val::Px(72.0), Val::Px(188.25), Val::Px(144.0)));
        let names: Vec<_> = app.world_mut().query::<&GuiImage>().iter(app.world())
            .map(|image| (image.names[0].clone(), image.frame)).collect();
        assert!(names.contains(&("map_panel".to_owned(), 0)));
        assert!(names.contains(&("map_panel".to_owned(), 1)));
        assert!(names.contains(&("map_background".to_owned(), 0)));
        assert!(names.contains(&("ship_border".to_owned(), 0)));
        assert!(names.contains(&(crate::ui::hud::button_border::STANDARD.to_owned(), 0)));
        let background = app.world_mut().query::<&GuiImage>().iter(app.world())
            .find(|image| image.names[0] == "map_background").unwrap();
        assert_eq!(background.sampling, crate::render::gui_sprites::GuiImageSampling::Linear);

        let target = app.world_mut().spawn_empty().id();
        app.world_mut().entity_mut(root).insert(UiTargetCamera(target));
        app.world_mut().insert_resource(crate::shared::ui_profile::UiProfile::Lcars);
        app.update();
        assert_eq!(app.world_mut().query_filtered::<Entity, With<RadarRoot>>().single(app.world()).unwrap(), root);
        assert_ne!(app.world_mut().query_filtered::<Entity, With<RadarSquare>>().single(app.world()).unwrap(), square);
        assert_eq!(app.world().get::<UiTargetCamera>(root).unwrap().0, target);
        assert_eq!(count::<super::super::theme::Panel>(&mut app), 1);
        // Refit layout: the panel title and both strip names are sprite text (ADR 0007 T1), not hand-spawned Bevy text.
        assert_eq!(count::<crate::render::sprite_font::SpriteText>(&mut app), 3);
        assert_eq!(count::<GuiImage>(&mut app), 0);
        assert_eq!(app.world().resource::<RadarState>().ships, Filter::Enemies);
        assert_eq!(app.world().resource::<RadarState>().map, Some(map));
    }

    #[test]
    fn stock_zero_filter_and_missing_panel_disable_only_their_chrome() {
        let mut config = stock_config();
        let gui = config.gui.as_mut().unwrap();
        gui.rects.iter_mut().find(|(key, _)| key.eq_ignore_ascii_case("minimapShipFilterArea")).unwrap().1.w = 0;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        configure_sets(&mut app);
        app.insert_resource(crate::shared::ui_profile::UiProfile::FleetOps);
        app.insert_resource(config);
        app.add_plugins(RadarPlugin);
        app.update();
        assert_eq!(count::<FilterName>(&mut app), 1);
        let root = app.world_mut().query_filtered::<Entity, With<RadarRoot>>().single(app.world()).unwrap();
        app.world_mut().resource_mut::<HudConfig>().gui.as_mut().unwrap().panels.get_mut("minimap").unwrap().area = None;
        app.update();
        assert_eq!(count::<RadarSquare>(&mut app), 0);
        let chrome = app.world().get::<Children>(root).unwrap()[0];
        assert_eq!(app.world().get::<Node>(chrome).unwrap().display, Display::None);
    }

    /// Fleet Ops' 16:9 sheet (canvas 2134x1200, display area 320x320 in a 351x383 panel).
    fn fo_sheet() -> sta_content::GuiLayout {
        let cfg = "\
screenWidth = 2134
screenHeight = 1200
minimapPanelArea = -1 818 351 383
minimapBackgroundSprite = \"map_background\"
minimapDisplayArea = 16 19 320 320
";
        let (parsed, warnings) = sta_content::GuiCfg::parse("radar.cfg", cfg);
        assert!(warnings.is_empty(), "{warnings:?}");
        parsed.layout((2134, 1200))
    }

    /// The map layer (blips, camera outline) and the shroud layer share one box and one
    /// transform at every HUD aspect, including non-square maps. A world point lands on the
    /// corresponding sensor cell and the material covers the whole box.
    #[test]
    fn shroud_and_map_content_share_one_transform_at_any_aspect() {
        use crate::render::fog::CELL;
        use crate::ui::radar_fog::RadarFogMaterial;
        let maps = [
            (Vec2::ZERO, Vec2::new(120.0 * CELL, 120.0 * CELL)),
            (Vec2::new(-30.0 * CELL, 10.0 * CELL), Vec2::new(90.0 * CELL, 70.0 * CELL)),
            (Vec2::new(5.0 * CELL, -40.0 * CELL), Vec2::new(35.0 * CELL, 80.0 * CELL)),
        ];
        for aspect in [4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0, 32.0 / 9.0] {
            let config = HudConfig { gui: Some(fo_sheet()), aspect, ..default() };
            for (lo, hi) in maps {
                let mut app = App::new();
                app.add_plugins(MinimalPlugins).init_resource::<Assets<Image>>();
                configure_sets(&mut app);
                app.insert_resource(crate::shared::ui_profile::UiProfile::FleetOps).insert_resource(config.clone());
                app.add_plugins(RadarPlugin);
                let map = RadarMap::of_bounds(lo, hi);
                {
                    let mut st = app.world_mut().resource_mut::<RadarState>();
                    st.map = Some(map);
                    st.map_fixed = true;
                }
                app.insert_resource(FogState { grid: FogGrid::new(lo.to_array(), hi.to_array()), updates: 1 });
                app.update();
                let square = app.world_mut().query_filtered::<Entity, With<RadarSquare>>().single(app.world()).unwrap();
                let fog = app.world().get::<Children>(square).unwrap()[0];
                let node_material = app.world().get::<MaterialNode<RadarFogMaterial>>(fog).expect("the fog material");
                let material = app.world().resource::<Assets<RadarFogMaterial>>().get(&node_material.0).unwrap();
                let transform = material.params.mask_uv;
                let node = app.world().get::<Node>(fog).unwrap();
                assert_eq!((node.left, node.top, node.width, node.height),
                    (Val::Px(0.0), Val::Px(0.0), Val::Percent(100.0), Val::Percent(100.0)));
                // One factor for both axes (UI-37): the square display stays square (within the
                // rounding of its edges) and sits inside the one clamped HUD rectangle.
                let sq = app.world().get::<Node>(square).unwrap();
                let (Val::Px(w), Val::Px(h)) = (sq.width, sq.height) else { panic!("px box") };
                assert!((w - h).abs() <= 1.0, "{aspect}: box {w}x{h}");
                let hud = StockLayout::for_aspect(&fo_sheet(), aspect).hud;
                let chrome = app.world().get::<ChildOf>(square).unwrap().parent();
                let (Val::Px(cw), Val::Px(ch)) = ({ let n = app.world().get::<Node>(chrome).unwrap(); (n.width, n.height) }) else { panic!("px chrome") };
                assert!(cw <= hud.w && ch <= hud.h, "{aspect}: chrome {cw}x{ch} in {hud:?}");

                // The mask coordinates are in low-Z-first grid order; blip coordinates are top down.
                let grid = &app.world().resource::<FogState>().grid;
                let (cols, rows) = (grid.w, grid.h);
                for (cx, cz) in [(0, 0), (cols - 1, 0), (0, rows - 1), (cols - 1, rows - 1), (cols / 2, rows / 2)] {
                    let p = lo + Vec2::new(cx as f32 + 0.5, cz as f32 + 0.5) * grid.cell;
                    let uv = map.to_square(p);
                    let mask_uv = Vec2::new(transform.x, transform.y) + uv * Vec2::new(transform.z, transform.w);
                    let texel = mask_uv * Vec2::new(cols as f32, rows as f32);
                    assert!(texel.distance(Vec2::new(cx as f32 + 0.5, cz as f32 + 0.5)) < 1.0e-4, "{aspect}: {lo:?}..{hi:?} cell {cx},{cz} mapped to {texel:?}");
                    assert!(map.to_world(uv).distance(p) < 1e-2);
                }
            }
        }
    }

    /// The stock look draws a dot as a filled square of its texels of the 128 grid (a share of the
    /// square, so the same at any size) with no selection ring; the other look keeps its round
    /// dots, its sizes in units and its ring.
    #[test]
    fn stock_dots_are_filled_squares_of_texels_with_no_ring_and_the_other_look_keeps_its_own() {
        for stock in [true, false] {
            let (mut log, db, flagship) = log();
            let mut app = App::new();
            app.add_plugins(MinimalPlugins).init_resource::<Assets<Image>>();
            configure_sets(&mut app);
            if stock {
                app.insert_resource(crate::shared::ui_profile::UiProfile::Armada2);
                app.insert_resource(stock_config());
            }
            app.add_plugins(RadarPlugin);
            let map = RadarMap::of_bounds(Vec2::ZERO, Vec2::splat(2000.0));
            app.world_mut().resource_mut::<RadarState>().map = Some(map);
            app.world_mut().resource_mut::<RadarState>().map_fixed = true;
            let mut feed = omniscient(feed_at(&mut log, &db, 0));
            feed.selected = vec![flagship];
            let list = blips(&feed, app.world().resource::<RadarState>(), &map);
            app.world_mut().resource_mut::<RadarFeed>().clone_from(&feed);
            app.update();
            assert_eq!(count::<StockRadar>(&mut app), usize::from(stock));
            let mut seen = Vec::new();
            for (blip, node, ring) in app.world_mut().query::<(&RadarBlip, &Node, &BorderColor)>().iter(app.world()) {
                let b = list.iter().find(|b| b.id == blip.0).unwrap();
                seen.push(b.kind);
                if stock {
                    let side = Val::Percent(b.texels / 128.0 * 100.0);
                    assert_eq!((node.width, node.height, node.border, node.border_radius), (side, side, UiRect::all(Val::Px(0.0)), BorderRadius::ZERO), "{b:?}");
                    assert_eq!(*ring, BorderColor::all(Color::NONE), "no ring on a selected unit: {b:?}");
                } else {
                    assert_eq!((node.width, node.height), (Val::Px(b.size()), Val::Px(b.size())), "{b:?}");
                    let want = if b.selected { Color::WHITE } else { Color::NONE };
                    assert_eq!(*ring, BorderColor::all(want), "{b:?}");
                }
            }
            assert_eq!(seen.len(), list.len());
            // Ship 2 texels, station 3, a moon 1 (no `mapSize` in the authored definitions).
            let texels = |k| list.iter().find(|b| b.kind == k).map(|b| b.texels);
            assert_eq!((texels(Kind::Ship), texels(Kind::Station), texels(Kind::Body)), (Some(2.0), Some(3.0), Some(1.0)));
        }
    }

    #[test]
    fn player_blips_and_selected_ring_follow_mark_palette_changes() {
        use crate::shared::team_colours::{MapTeamColours, TeamColours};

        let (mut log, db, flagship) = log();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<Assets<Image>>();
        configure_sets(&mut app);
        app.add_plugins(RadarPlugin);
        app.world_mut().resource_mut::<RadarState>().map = Some(RadarMap::of_bounds(Vec2::ZERO, Vec2::splat(2000.0)));
        app.world_mut().resource_mut::<RadarState>().map_fixed = true;
        let mut feed = omniscient(feed_at(&mut log, &db, 0));
        feed.selected = vec![flagship];
        let enemy = feed.view.units.iter().find(|u| u.owner == PlayerId(2)).unwrap().id;
        app.world_mut().resource_mut::<RadarFeed>().clone_from(&feed);

        let red = Color::srgb(1.0, 0.0, 0.0);
        let blue = Color::srgb(0.0, 0.0, 1.0);
        let colours = TeamColours(vec![
            ("empty".into(), Color::WHITE),
            ("white".into(), Color::WHITE),
            ("blue".into(), blue),
            ("red".into(), red),
        ]);
        let colour_of = |app: &mut App, id| {
            app.world_mut().query::<(&RadarBlip, &BackgroundColor, &BorderColor)>()
                .iter(app.world())
                .find(|(blip, _, _)| blip.0 == id)
                .map(|(_, bg, ring)| (bg.0, *ring))
                .unwrap()
        };
        app.update();
        let fallback = colour_of(&mut app, flagship);
        assert_eq!(fallback.1, BorderColor::all(Color::WHITE));
        app.insert_resource(colours);
        app.update();
        // PlayerId(1) and PlayerId(2) use entries 2 and 3, irrespective of relation.
        assert_eq!(colour_of(&mut app, flagship), (blue, BorderColor::all(blue)));
        assert_eq!(colour_of(&mut app, enemy).0, red);

        // A map's mark entry supersedes its hull/seat colour, even on existing nodes.
        app.insert_resource(MapTeamColours(vec![[0, 0], [0, 1], [0, 2], [0, 3]]));
        app.update();
        assert_eq!(colour_of(&mut app, flagship), (red, BorderColor::all(red)));
        assert_eq!(colour_of(&mut app, enemy).0, blue);
        app.world_mut().remove_resource::<TeamColours>();
        app.update();
        assert_eq!(colour_of(&mut app, flagship), fallback);
    }

    /// The stock draw order of the square's layers, by their stacking: the pictures and icons
    /// under the dots, then fog, the camera's outline and the black strips.
    #[test]
    fn the_squares_layers_stack_in_the_stock_order() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<Assets<Image>>();
        configure_sets(&mut app);
        app.insert_resource(crate::shared::ui_profile::UiProfile::Armada2);
        app.insert_resource(stock_config());
        app.add_plugins(RadarPlugin);
        let map = RadarMap::of_bounds(Vec2::ZERO, Vec2::new(2000.0, 1000.0));
        {
            let mut st = app.world_mut().resource_mut::<RadarState>();
            st.map = Some(map);
            st.map_fixed = true;
            st.bounds = Some((Vec2::ZERO, Vec2::new(2000.0, 1000.0)));
        }
        app.world_mut().resource_mut::<RadarFeed>().camera = Some(CameraOutline::Footprint([Vec2::new(500.0, 200.0), Vec2::new(1500.0, 200.0), Vec2::new(1500.0, 800.0), Vec2::new(500.0, 800.0)]));
        app.insert_resource(FogState { grid: FogGrid::new([0.0, 0.0], [2000.0, 2000.0]), updates: 1 });
        app.update();
        app.update();
        let z = |app: &mut App, f: fn(&mut World) -> Option<i32>| f(app.world_mut());
        let fog = z(&mut app, |w| w.query_filtered::<&ZIndex, With<RadarFog>>().iter(w).next().map(|z| z.0));
        let camera = z(&mut app, |w| w.query_filtered::<&ZIndex, With<RadarCamera>>().iter(w).next().map(|z| z.0));
        let strip = z(&mut app, |w| w.query_filtered::<&ZIndex, With<crate::ui::radar_layers::RadarStrip>>().iter(w).next().map(|z| z.0));
        // Dots have the default index 0: pictures and icons (negative) < dots (0) < fog < camera < strips.
        assert!(matches!((fog, camera, strip), (Some(f), Some(c), Some(s)) if 0 < f && f < c && c < s), "{fog:?} {camera:?} {strip:?}");
        // A 2:1 map: the strips above and below the map are black nodes.
        let strips = app.world_mut().query::<(&crate::ui::radar_layers::RadarStrip, &BackgroundColor)>().iter(app.world()).filter(|(_, c)| c.0 == Color::BLACK).count();
        assert_eq!(strips, 4);
    }
}

