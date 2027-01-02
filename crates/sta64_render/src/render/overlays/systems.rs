//! The icons of a unit's failed systems, in a row under the unit (#1163, #2785). The Armada II family draws them with
//! one routine; who shows them differs between its games.
//!
//! Rules (grades: "measured" is from frames of Roots on the bench; "static" read from the executables and the hooks):
//! - **Who.** Stock Armada II: every ship that shows its bars ([`readout::shows`]: the hovered one, and with it the
//!   selected ones of its team), as long as it shows them (static). The Fleet Operations games: every unit of the local
//!   player, hovered and selected or not, at the same strength; other teams' units never (measured in Roots; 3.x and 4
//!   static). No planet in Fleet Operations 4 and Roots ([`plain_planet`]).
//! - **Which.** A system the class has and that does not work: destroyed (until it is wholly repaired), switched off or
//!   disabled for a time. A damaged system that works has no icon (measured). A derelict shows all it has,
//!   in grey and red: losing the crew switches the systems off, but does not hold them off (static).
//! - **Order.** Shields, engines, life support, sensors, weapons; a working system leaves its place empty (measured).
//! - **Look.** The icon in dark grey; over it the part of the system still to be repaired in red, a sector that shrinks
//!   clockwise from the top; and the whole icon in yellow, blinking, while the system is held off by a switch or an
//!   effect. All icons blink in step (measured).
//! - **Strength.** Roots draws at full strength in the colours of its GUI sheet ([`SystemIconStyle`]); the others have
//!   fixed colours at half strength, stock Armada II rising to it with the readout (static).
//! - **Place.** Left edge, spacing and distance below the unit's box are fixed in units of the GUI sheet's canvas; the
//!   sheet gives each icon's rectangle (`selectSystem_<n>`) (static; the spacing measured).
//! - **Art.** The install's global GUI sprite table has one numbered entry per system, read at run time. The sheet names
//!   the entries (`selectSystem`); without a name they are [`SPRITE`] (static).
//! - The icons lie under the HUD's panels (our choice).
//! - Interim: none while a cineractive runs (not established for the originals).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::transform::helper::TransformHelper;
use bevy::ui::UiScale;
use sta_content::Profile;
use sta_sim::appearance::SystemAppearance;
use sta_sim::world::EntityKind;
use sta_sim::{EntityId, UnitView};

use super::hover_readout::HoverReadout;
use super::readout::{self, bars_look, fleet_ops_look, plain_planet};
use super::{DEFAULT_RADIUS, ModelBounds, armada2_look, geometry};
use crate::render::fx::stock_shields_down::derelict;
use crate::render::gui_sprites::{self, Face, GuiImageSampling, GuiSprites};
use crate::render::units::SelectRadius;
use crate::shared::local_player::LocalPlayer;
use crate::shared::mounted::Mounted;
use crate::shared::ui_profile::UiProfile;
use crate::sim_link::{ContentRes, Selection, SimEntities, SimLink};

/// The sprite key of the system icons in the global GUI sprite table where the sheet names none: entry `<key>.<n>` is
/// the icon of the engine's system `n`.
pub const SPRITE: &str = "select_system";
/// The height of the GUI sheet's canvas, in whose units the row is laid out.
const CANVAS_HEIGHT: f32 = 1200.0;
/// From the box's centre line to the left edge of the first place, in canvas units (static).
const LEFT: f32 = -64.0;
/// Between neighbouring places, in canvas units (static, measured).
const PITCH: f32 = 28.0;
/// From the box's bottom edge down to the icons, in canvas units (static).
const BELOW_BOX: f32 = 32.0;
/// The number of systems (static).
pub const COUNT: usize = 5;
/// The row from left to right: the system's place in [`sta_sim::appearance::AppearanceView::systems`] (engines, weapons,
/// shields, life support, sensors), and the number of its icon (static, measured).
const ROW: [(usize, usize); COUNT] = [(2, 0), (0, 1), (3, 3), (4, 4), (1, 2)];
/// Seconds an icon of a held system is yellow, and then is not (static).
const BLINK_SECONDS: f32 = 0.4;
/// The grey under the colours (static).
const GROUND: f32 = 0.2;
/// The steps in which a sector or a strength changes: each step is a picture of its own.
const STEPS: f32 = 64.0;

/// What the GUI sheet says about the icons.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct SystemIconStyle {
    /// `selectSystem`, the sprite key of the icons ([`SPRITE`]).
    pub sprite: String,
    /// Each icon's rectangle within its place, in canvas units, by icon number.
    pub rects: [Rect; COUNT],
    /// `systemIconCriticalColor`, for what is still to be repaired. Read by Roots only.
    pub critical: [f32; 3],
    /// `systemIconDisabledColor`, for a system held off. Read by Roots only.
    pub disabled: [f32; 3],
}

/// The fixed colours, also what a sheet's missing or black colour stands for (static).
const RED: [f32; 3] = [1.0, 0.0, 0.0];
const YELLOW: [f32; 3] = [1.0, 1.0, 0.0];

impl Default for SystemIconStyle {
    fn default() -> Self {
        Self { sprite: SPRITE.to_owned(), rects: [Rect::new(0.0, 0.0, 23.0, 23.0); COUNT], critical: RED, disabled: YELLOW }
    }
}

impl SystemIconStyle {
    /// From the sheet's sprite key, rectangles and colours, each `None` where the sheet does not state it.
    pub fn from_cfg(sprite: Option<&str>, rects: [Option<Rect>; COUNT], critical: Option<Color>, disabled: Option<Color>) -> Self {
        let own = Self::default();
        let colour = |c: Option<Color>, own| c.map(|c| { let c = c.to_srgba(); [c.red, c.green, c.blue] }).filter(|c| *c != [0.0; 3]).unwrap_or(own);
        Self {
            sprite: sprite.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&own.sprite).to_owned(),
            rects: std::array::from_fn(|i| rects[i].unwrap_or(own.rects[i])),
            critical: colour(critical, own.critical),
            disabled: colour(disabled, own.disabled),
        }
    }
}

/// What one icon shows.
#[derive(Debug, Clone, Copy, PartialEq)]
struct State {
    /// The part of the system still to be repaired, 0 to 1.
    to_repair: f32,
    /// Held off by a switch or an effect.
    held: bool,
}

/// The state of a system's icon, `None` without one. `held` is the system's bit in the view's `held_systems`, which is
/// also set for every system of a derelict: losing the crew switches them all off.
fn state_of(s: &SystemAppearance, held: bool, derelict: bool) -> Option<State> {
    let [now, max] = s.health.map(|v| v.to_f32());
    (max > 0.0 && !s.enabled).then(|| State { to_repair: (1.0 - now / max).clamp(0.0, 1.0), held: held && !derelict })
}

/// The states of a unit's icons from left to right, from its `systems` in the view.
fn states_of(view: &sta_sim::WorldView, unit: &UnitView, systems: &[Option<SystemAppearance>; COUNT]) -> [Option<State>; COUNT] {
    let rows = &view.attrs.held_systems;
    let held = rows.binary_search_by_key(&unit.id, |r| r.0).map_or(0, |i| rows[i].1);
    ROW.map(|(system, _)| systems[system].and_then(|s| state_of(&s, held & (1 << system) != 0, derelict(unit))))
}

/// Whether the held systems' icons are yellow at `seconds` of real time.
fn blink_on(seconds: f32) -> bool {
    (seconds / BLINK_SECONDS) as u64 % 2 == 1
}

/// The colours of an icon: `inside` the sector of `share`, `outside` it. In display values, in [`STEPS`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct Paint {
    inside: [f32; 3],
    outside: [f32; 3],
    share: f32,
}

type PaintKey = (usize, [u32; 7]);

impl Paint {
    fn new(state: State, blink: bool, strength: f32, critical: [f32; 3], disabled: [f32; 3]) -> Self {
        let step = |v: f32| (v * STEPS).round() / STEPS;
        let k = step(strength);
        let ground = [GROUND * k; 3];
        if state.held && blink {
            let yellow = disabled.map(|c| c * k);
            return Self { inside: yellow, outside: yellow, share: 0.0 };
        }
        // The whole icon from 99 parts in a hundred, nothing below one (static).
        let share = match state.to_repair {
            r if r > 0.99 => 1.0,
            r if r > 0.01 => step(r),
            _ => 0.0,
        };
        Self { inside: critical.map(|c| c * k), outside: ground, share }
    }

    fn key(&self, icon: usize) -> PaintKey {
        let ([a, b, c], [d, e, f]) = (self.inside, self.outside);
        (icon, [a, b, c, d, e, f, self.share].map(f32::to_bits))
    }
}

/// How the running game draws the row.
#[derive(Debug, Clone, Copy, PartialEq)]
struct GameLook {
    strength: f32,
    /// Whether the sheet's colours count.
    sheet_colours: bool,
}

/// The look under `profile`. `fade` is the hover readout's, which the strength follows outside the Fleet Operations look.
fn game_look(profile: Profile, fleet_ops: bool, fade: f32) -> GameLook {
    match profile {
        Profile::Fo4 => GameLook { strength: 1.0, sheet_colours: true },
        Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => {
            GameLook { strength: if fleet_ops { 0.5 } else { (fade - HoverReadout::BARS_ABOVE).max(0.0) }, sheet_colours: false }
        }
    }
}

/// The row's icon rectangles for a unit box, in camera pixels, from left to right.
fn row_rects(b: Rect, window_height: f32, style: &SystemIconStyle) -> [Rect; COUNT] {
    let s = window_height / CANVAS_HEIGHT;
    std::array::from_fn(|place| {
        let icon = style.rects[ROW[place].1];
        let corner = Vec2::new(b.center().x + (LEFT + PITCH * place as f32) * s, b.max.y + BELOW_BOX * s);
        Rect { min: corner + icon.min * s, max: corner + icon.max * s }
    })
}

/// The table entry of icon `index` under the sprite key `key`: the numbered entry, and for the first one a bare entry too.
pub fn icon_entry<'a>(table: &'a gui_sprites::InterfaceTables, key: &str, index: usize) -> Option<&'a sta_assets::a2fmt::spr::Sprite> {
    table.sprite(&format!("{key}.{index}")).or_else(|| (index == 0).then(|| table.sprite(key)).flatten())
}

/// The faces of the five icons, when the look has them and the install defines the entries, and the pictures painted
/// from them so far.
#[derive(Resource, Default)]
pub struct SystemArt {
    faces: [Option<Face>; COUNT],
    painted: HashMap<PaintKey, Handle<Image>>,
    tried_for_mount: bool,
    /// The sprite key the faces were looked up by.
    sprite: String,
    /// The race's table the art was looked up with ([`gui_sprites::skin_path`]): another one reads again.
    table: Option<String>,
}

impl SystemArt {
    /// The picture of icon `icon` in `paint`, made at its first use; `None` without the icon's face.
    fn picture(&mut self, icon: usize, paint: &Paint, images: &mut Assets<Image>) -> Option<Handle<Image>> {
        let face = self.faces[icon].as_ref()?;
        Some(self.painted.entry(paint.key(icon)).or_insert_with(|| {
            let Face { mut pixels, w, h } = face.clone();
            gui_sprites::two_colour_sweep(&mut pixels, w, h, paint.inside, paint.outside, paint.share);
            images.add(gui_sprites::face_image(pixels, w, h, GuiImageSampling::Linear))
        }).clone())
    }
}

pub(super) fn load_art(mut art: ResMut<SystemArt>, style: Res<SystemIconStyle>, profile: Option<Res<UiProfile>>, mounted: Option<Res<Mounted>>, skin: Option<Res<gui_sprites::GuiSkin>>) {
    let Some(mounted) = mounted.filter(|_| bars_look(profile.as_deref())) else {
        if art.tried_for_mount {
            *art = SystemArt::default();
        }
        return;
    };
    let path = gui_sprites::skin_path(skin.as_deref());
    if art.tried_for_mount && !mounted.is_changed() && art.sprite == style.sprite && art.table == path {
        return;
    }
    let table = gui_sprites::InterfaceTables::read(&mounted.0, path.as_deref());
    let mut cache = GuiSprites::default();
    let faces = std::array::from_fn(|i| Face::of(icon_entry(&table, &style.sprite, i)?, &mounted.0, &mut cache));
    *art = SystemArt { faces, painted: HashMap::new(), tried_for_mount: true, sprite: style.sprite.clone(), table: path };
}

/// One icon's node: `place` 0 to 4 in the unit's row.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SystemIcon {
    pub unit: EntityId,
    pub place: u8,
}

impl SystemIcon {
    /// The system the icon is of: its place in [`sta_sim::appearance::AppearanceView::systems`].
    pub fn system(&self) -> usize {
        ROW[usize::from(self.place)].0
    }
}

/// The nodes of the icons.
type IconQuery<'w, 's> = Query<'w, 's, (Entity, &'static SystemIcon, &'static mut Node, &'static mut ImageNode)>;

/// Bring the UI nodes in line with `want` (each icon's rectangle in UI pixels and its picture), keeping the ones that stay.
fn reconcile(commands: &mut Commands, existing: &mut IconQuery, want: &BTreeMap<SystemIcon, (Rect, Handle<Image>)>) {
    let mut have = BTreeSet::new();
    let node_of = |r: &Rect| Node {
        position_type: PositionType::Absolute,
        left: Val::Px(r.min.x),
        top: Val::Px(r.min.y),
        width: Val::Px(r.width()),
        height: Val::Px(r.height()),
        ..default()
    };
    for (e, icon, mut node, mut image) in existing.iter_mut() {
        let Some((rect, picture)) = want.get(icon).filter(|_| have.insert(*icon)) else {
            commands.entity(e).try_despawn();
            continue;
        };
        node.set_if_neq(node_of(rect));
        if image.image != *picture {
            image.image = picture.clone();
        }
    }
    for (icon, (rect, picture)) in want.iter().filter(|(icon, _)| !have.contains(icon)) {
        commands.spawn((Name::new("system icon"), *icon, node_of(rect), ImageNode::new(picture.clone()), GlobalZIndex(-1), bevy::picking::Pickable::IGNORE));
    }
}

/// What decides which units show a row.
#[derive(SystemParam)]
pub(super) struct Who<'w> {
    profile: Option<Res<'w, UiProfile>>,
    readout: Res<'w, HoverReadout>,
    cine: Option<Res<'w, crate::shared::run::CineractiveState>>,
    content: Option<Res<'w, ContentRes>>,
    local: Option<Res<'w, LocalPlayer>>,
    selection: Res<'w, Selection>,
}

impl Who<'_> {
    fn shows(&self, u: &UnitView) -> bool {
        let Some(def) = self.content.as_deref().and_then(|c| c.0.unit(u.def)) else { return false };
        let kind = EntityKind::of_def(def);
        if fleet_ops_look(self.profile.as_deref()) {
            self.local.as_ref().is_some_and(|l| l.0 == Some(u.owner))
                && matches!(kind, EntityKind::Craft | EntityKind::Station)
                && !plain_planet(self.content.as_deref(), u.def)
        } else {
            let starbase = readout::is_starbase(self.content.as_deref(), u.def);
            armada2_look(self.profile.as_deref())
                && kind == EntityKind::Craft
                && readout::shows(&self.readout, u.id, u.owner, self.selection.0.contains(&u.id), starbase)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_icons(
    mut commands: Commands,
    who: Who,
    mut art: ResMut<SystemArt>,
    style: Res<SystemIconStyle>,
    images: Option<ResMut<Assets<Image>>>,
    time: Option<Res<Time<Real>>>,
    ui_scale: Option<Res<UiScale>>,
    link: Res<SimLink>,
    ents: Res<SimEntities>,
    cam: Query<(Entity, &Camera, &Projection), crate::shared::camera::MainCamera>,
    parents: Query<(Option<&ModelBounds>, Option<&SelectRadius>)>,
    helper: TransformHelper,
    mut existing: IconQuery,
) {
    let mut want = BTreeMap::new();
    if art.faces.iter().any(Option::is_some)
        && !who.cine.as_ref().is_some_and(|c| c.on)
        && let Some(profile) = who.content.as_ref().map(|c| c.0.profile())
        && let Some(mut images) = images
        && let Ok((cam_entity, camera, projection)) = cam.single()
        && let (Some(window), Ok(transform)) = (camera.logical_viewport_size(), helper.compute_global_transform(cam_entity))
    {
        let view = link.curr();
        let origin = camera.logical_viewport_rect().map_or(Vec2::ZERO, |r| r.min);
        let clip = projection.get_clip_from_view() * transform.to_matrix().inverse();
        let ui = ui_scale.map_or(1.0, |s| s.0).max(1e-3);
        let blink = blink_on(time.map_or(0.0, |t| t.elapsed_secs_wrapped()));
        let look = game_look(profile, fleet_ops_look(who.profile.as_deref()), who.readout.fade);
        let (critical, disabled) = if look.sheet_colours { (style.critical, style.disabled) } else { (RED, YELLOW) };
        for (id, systems) in &view.appearance.systems {
            let Some(unit) = view.unit(*id) else { continue };
            let states = states_of(view, unit, systems);
            if states.iter().all(Option::is_none) || !who.shows(unit) {
                continue;
            }
            let Some(&root) = ents.0.get(id) else { continue };
            let (Ok(world), Ok((bounds, radius))) = (helper.compute_global_transform(root), parents.get(root)) else { continue };
            let bounds = bounds.copied().unwrap_or_else(|| ModelBounds::fallback(radius.map_or(DEFAULT_RADIUS, |r| r.0)));
            let Some((b, _)) = geometry::project(bounds, world.to_matrix(), clip, window) else { continue };
            let rects = row_rects(Rect { min: b.min + origin, max: b.max + origin }, window.y, &style);
            for (place, state) in states.into_iter().enumerate() {
                let Some(state) = state else { continue };
                let paint = Paint::new(state, blink, look.strength, critical, disabled);
                if let Some(picture) = art.picture(ROW[place].1, &paint, &mut images) {
                    let r = rects[place];
                    want.insert(SystemIcon { unit: *id, place: place as u8 }, (Rect { min: r.min / ui, max: r.max / ui }, picture));
                }
            }
        }
    }
    reconcile(&mut commands, &mut existing, &want);
}

#[cfg(test)]
#[path = "systems_tests.rs"]
pub(super) mod tests;
