//! Stock resource and selection display. Only values exposed by `HudFeed` are drawn.

use bevy::picking::Pickable;
use bevy::prelude::*;
use sta_sim::{EntityId, Fixed};
use sta_sim::world::EntityKind;

use super::super::layout::R;
use super::super::model::{self, HudFeed, Info};
use super::super::panels::GroupTile;
use super::super::status::node_fraction;
use super::layout::StockLayout;
use crate::render::gui_sprites::{GuiAtlasCrop, GuiImage, GuiImageDisplayTint, GuiImageSampling};
use crate::ui::notices::Tooltip;
use crate::ui::hud::{portrait, readouts::{self, Readout}};
use crate::render::sprite_font::{FontRole, SpriteText, SpriteTextStyle, sprite_text_styled};
use crate::render::stock_font::{FontRule, HAlign, StockRole, StockTextCanvas, VAlign};
use crate::ui::theme::Theme;
use crate::shared::team_colours::{MapTeamColours, TeamColours, owner_mark_colour};
use crate::shared::widgets::{UiButton, WidgetState};

#[path = "identity.rs"]
mod identity;

#[cfg(test)]
pub(in crate::ui::hud) use identity::{IdentityField, IdentityText};

#[derive(Component, Clone, Copy)]
pub(in crate::ui::hud) enum StockText {
    Resource(usize),
    Population(EntityId),
    RigJob(EntityId),
    Ammunition(EntityId, usize),
}

/// Mod-authored captions belong to the mounted game. Keep explicit empty
/// translations and fall back to STA64 strings only for absent game keys.
pub(in crate::ui::hud) fn magazine_caption(feed: &HudFeed, key: &str, fallback: &str) -> String {
    if let Some(value) = feed.texts.get(key) {
        return value.to_owned();
    }
    let value = crate::shared::i18n::tr(key);
    if value == key { fallback.to_owned() } else { value }
}

fn ammunition_text(feed: &HudFeed, id: EntityId, slot: usize) -> Option<String> {
    use sta64_shared::engine::ammunition_readout::{AmmunitionValue, readout};
    let pool = feed.view.ammunition.stores_for(id)?[slot];
    let def = feed.def(feed.view.unit(id)?)?;
    let prefix = sta_content::ammunition::PREFIXES[slot];
    let key = def.raw.str(&format!("{prefix}Label")).unwrap_or(sta_content::ammunition::LABELS[slot]);
    let icon = def.raw.f32(&format!("{prefix}DisplayMode")) == Some(2.0);
    let mode = def.raw.f32(&format!("{prefix}ValueDisplayMode"));
    let supplied = feed.view.ammunition.supplied.binary_search(&id).is_ok();
    let value = match readout(mode, pool, def.ammunition.stores[slot], supplied)? {
        AmmunitionValue::Text(text) => text,
        AmmunitionValue::Ready => magazine_caption(feed, "GUI_SD_SPE_READY", "Ready"),
        AmmunitionValue::Waiting => magazine_caption(feed, "GUI_SD_AMMO_WAITING", "Resupply"),
        AmmunitionValue::Bar => String::new(),
    };
    if icon { return Some(value); }
    let label = magazine_caption(feed, key, key);
    Some(if value.is_empty() { label } else if label.is_empty() { value } else { format!("{label}: {value}") })
}

#[derive(Component, Clone, Copy)]
pub(in crate::ui::hud) struct AmmunitionTint(EntityId, usize);

/// Fit a translated caption and live amount as one line. Glyph runs are
/// measured before UI transforms, so a shorter replacement can grow back
/// to full size. Scaling about the centre needs a half-width correction
/// to keep the left edge pinned to the authored area.
fn magazine_fit(width: f32, available: f32) -> UiTransform {
    if width <= available || available <= 0.0 {
        return UiTransform::IDENTITY;
    }
    UiTransform {
        scale: Vec2::splat(available / width),
        translation: Val2::px((available - width) * 0.5, 0.0),
        ..default()
    }
}

#[allow(clippy::type_complexity)] // Each row can carry its tint in any of these UI components.
pub(in crate::ui::hud) fn tint_ammunition(
    feed: Res<HudFeed>,
    stock: Res<super::StockState>,
    mut rows: Query<(&AmmunitionTint, Has<StockBar>, Option<&mut SpriteText>, Option<&mut GuiImage>, Option<&mut BackgroundColor>)>,
    mut captions: Query<(&ComputedNode, &ChildOf, &mut UiTransform), (With<AmmunitionTint>, With<SpriteText>)>,
    nodes: Query<&ComputedNode>,
) {
    for (run, parent, mut transform) in &mut captions {
        let Ok(area) = nodes.get(parent.parent()) else { continue };
        let inv = run.inverse_scale_factor();
        let fit = magazine_fit(run.size().x * inv, area.size().x * inv);
        if *transform != fit { *transform = fit; }
    }
    for (&AmmunitionTint(id, slot), is_bar, text, icon, bar) in &mut rows {
        let Some([now, max]) = feed.view.ammunition.stores_for(id).map(|row| row[slot]) else { continue; };
        let fraction = now.to_f32() / max.to_f32();
        let (suffix, fallback) = if fraction <= 0.25 { ("CriticalColor", Color::srgb(1.0, 0.20, 0.15)) }
            else if fraction <= 0.5 { ("LowColor", Color::srgb(1.0, 0.85, 0.20)) }
            else { ("Color", Color::srgb(0.25, 1.0, 0.30)) };
        let key = format!("{}{suffix}", sta_content::ammunition::PREFIXES[slot]);
        let color = stock.layout.as_ref().and_then(|layout| layout.colour(&key)).unwrap_or(fallback);
        if let Some(mut text) = text && text.color != color { text.color = color; }
        if let Some(mut icon) = icon && icon.color != color { icon.color = color; }
        // Bevy also gives labels and icons a background. Filling it with
        // the foreground colour makes the caption disappear.
        if is_bar && let Some(mut bar) = bar && bar.0 != color { bar.0 = color; }
    }
}

#[derive(Component, Clone, Copy)]
pub(in crate::ui::hud) enum StockBar {
    Hull(f32),
    Shield(f32),
    NativeHealth(f32),
    GroupNativeHealth(EntityId, f32),
    Progress(f32),
    /// Armada I's energy bar (UI-19).
    Energy(f32),
    Group(EntityId, f32),
    /// A group tile's shield bar (`infoMultiShipShield_<n>`).
    GroupShield(EntityId, f32),
    /// An Armada I group tile's energy bar (`infoMultiEnergyBarArea`).
    GroupEnergy(EntityId, f32),
    /// UI-48: a resource node's amount left over what it started with.
    Node(f32),
    Ammunition(EntityId, usize, f32),
}

/// Use the authored planet-metal bar for metal-producing planets and the
/// dilithium bar geometry for other mineable nodes.
fn node_bar(def: &sta_content::UnitDef) -> Option<(&'static str, &'static str, &'static str)> {
    match super::super::status::node_slot(def)? {
        2 if def.planet_role == Some(sta_content::PlanetRole::Producer) => {
            Some(("infoSinglePlanetMetalBarArea", "infoSinglePlanetMetalBarDisableColor", "infoSinglePlanetMetalBarColor"))
        }
        _ => Some(("infoSingleDilithiumBarArea", "infoSingleDilithiumBarDisableColor", "infoSingleDilithiumBarColor")),
    }
}

/// The cfg keys of a node bar's fill; none leaves the resource palette's colour. Outside the family the authored
/// dilithium fill is for slot 0, and other resources in the same rectangle keep their palette colour.
fn node_fill(area: &str, fill: &'static str, slot: usize, family: bool) -> Vec<&'static str> {
    if area == "infoSinglePlanetMetalBarArea" || slot == 0 && !family { vec![fill] } else { Vec::new() }
}

/// The cfg key that names a node bar's picture. The Armada II family's engines draw a planet's metal bar with
/// the picture `infoSingleDilithiumBar` names and read no `infoSinglePlanetMetalBar` (read from the executable,
/// static); outside the family each bar keeps the key of its own area.
fn node_sprite_key(area: &'static str, family: bool) -> &'static str {
    if family { "infoSingleDilithiumBar" } else { area.trim_end_matches("Area") }
}

/// `family`: an Armada II family game, whose dilithium bar takes the resource palette's colour and reads no key for it
/// (read from the executable, static); the planet-metal bar has its key.
#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_node_bar(
    commands: &mut Commands, root: Entity, layout: &StockLayout, origin: Vec2,
    def: &sta_content::UnitDef, fallback: Option<R>, theme: &Theme, unit: EntityId, family: bool,
) {
    let Some((area, track, fill)) = node_bar(def) else { return };
    let Some(r) = layout.at(origin, area).or_else(|| layout.raw_rect(area).is_none().then_some(fallback).flatten()) else { return };
    let slot = super::super::status::node_slot(def).expect("node bar has a resource");
    let fill_keys = node_fill(area, fill, slot, family);
    let fallback_tint = resource_colour(layout, slot + 2, theme.accent);
    cfg_bar(commands, root, layout, r, 1.0, (&[track], &fill_keys, fallback_tint), StockBar::Node(r.w), node_sprite_key(area, family));
    readouts::at(commands, root, r, unit, Readout::Deposit);
}

/// UI-48: a system icon of the single-selection card, by cfg slot (`infoSystemIcon_<n>`: 0
/// sensors, 1 shield generator, 2 weapons, 3 engines, 4 life support; the slots' meaning is
/// the stock cfgs' comments, read from data).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui::hud) struct SystemIcon(pub usize);

#[derive(Component)]
pub(in crate::ui::hud) struct SystemHealth(usize);

/// The colour-bearing entity of a hull bar without a CFG fill colour.
#[derive(Component)]
pub(in crate::ui::hud) struct FallbackHullTint(StockBar);

/// The sim's system index ([`sta_sim::combat::damage::SystemView`] order: engines, weapons,
/// shield generator, life support, sensors) of cfg slot `n`.
const SLOT_SYSTEM: [usize; 5] = [SENSORS, 2, WEAPONS, 0, 3];
/// The sim's system index of the weapons and of the sensors.
pub(super) const WEAPONS: usize = 1;
pub(super) const SENSORS: usize = 4;

/// The resolved ODF retains inherited keys. An omitted key has no authored
/// maximum in STA64's content model, so it keeps the stock icon default.
const SYSTEM_HP_KEYS: [&str; 5] = [
    "enginesHitPoints", "weaponsHitPoints", "shieldGeneratorHitPoints",
    "lifeSupportHitPoints", "sensorsHitPoints",
];

fn system_slot_visible(def: &sta_content::UnitDef, slot: usize) -> bool {
    let system = SLOT_SYSTEM[slot];
    def.raw.f32(SYSTEM_HP_KEYS[system]).is_none()
        || def.system_hit_points[system] > Fixed::ZERO
}

/// CFG keys use the A2FOExtensions thresholds. Stock Armada II uses a green
/// icon, a quarter-green base plus a three-quarter-green wedge for damage,
/// and a fifth-intensity neutral base when off (read from the executable,
/// static). Blend the two green values by health for STA64's single tint.
pub(super) fn system_tint(layout: Option<&StockLayout>, health: sta_sim::Fixed, on: bool, healthy: Color) -> Color {
    let h = health.to_f32().clamp(0.0, 1.0);
    let fallback = if !on {
        Color::srgb(0.2, 0.2, 0.2)
    } else if h == 1.0 {
        healthy
    } else {
        // The damage blend keeps the healthy colour's hue, scaled.
        let scale = 0.25 + 0.5 * h;
        let c = healthy.to_srgba();
        Color::srgb(c.red * scale, c.green * scale, c.blue * scale)
    };
    layout.and_then(|l| l.colour(&system_icon_key(health, on))).unwrap_or(fallback)
}

/// The `systemIcon*Color` key for a subsystem's state: disabled, destroyed (zero), healthy above 50%,
/// low above 25%, critical at or below (read from the modding guide).
pub(super) fn system_icon_key(health: sta_sim::Fixed, on: bool) -> String {
    let h = health.to_f32().clamp(0.0, 1.0);
    let state = if !on {
        "Disabled"
    } else if h <= 0.0 {
        "Destroyed"
    } else if h > 0.5 {
        "Healthy"
    } else if h > 0.25 {
        "Low"
    } else {
        "Critical"
    };
    format!("systemIcon{state}Color")
}

/// CFG slots follow the HUD's order. Units absent from the feed are whole and on.
fn slot_status(status: Option<&crate::ui::hud::status::StatusFeed>, id: EntityId, slot: usize) -> (Fixed, bool) {
    let n = SLOT_SYSTEM[slot];
    status.and_then(|s| s.systems.iter().find(|v| v.entity == id))
        .map_or((Fixed::ONE, true), |v| (v.health[n], v.on[n]))
}

fn health_label(health: Fixed) -> String {
    let percent = (health.to_f32().clamp(0.0, 1.0) * 100.0).round() as u32;
    percent.to_string()
}

fn system_readout_rect(layout: &StockLayout, origin: Vec2, builder: bool, slot: usize, icon: Option<R>) -> Option<(R, bool)> {
    let build = format!("infoBuildSystem_{slot}");
    let single = format!("infoSystem_{slot}");
    let key = if builder && layout.raw_rect(&build).is_some() { &build } else { &single };
    if layout.raw_rect(key).is_some() {
        layout.at(origin, key).map(|rect| (rect, true))
    } else {
        icon.map(|r| (R::new(r.x + r.w + 2.0, r.y, r.w * 2.0, r.h), false))
    }
}

pub(super) fn node(r: R) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(r.x),
        top: Val::Px(r.y),
        width: Val::Px(r.w),
        height: Val::Px(r.h),
        ..default()
    }
}

pub(super) fn place(origin: Vec2, r: R) -> R {
    R::new(origin.x + r.x, origin.y + r.y, r.w, r.h)
}

pub(super) fn picture(commands: &mut Commands, root: Entity, r: R, name: &str, frame: usize) {
    commands
        .entity(root)
        .with_child((node(r), Pickable::IGNORE, GuiImage::new(name).with_frame(frame)));
}

pub(in crate::ui::hud) fn text(commands: &mut Commands, root: Entity, r: R, value: String, color: Color, size: f32, kind: Option<StockText>) -> Entity {
    // Name and class lines and the numbers beside the bars: left, vertically centred (the
    // original's rule for these elements; grade in `stock_font::StockPlace`).
    let style = SpriteTextStyle::default().stock_label().placed(HAlign::Left, VAlign::Centre);
    text_styled(commands, root, r, value, color, size, kind, style)
}

/// A resource readout: the number is centred, both ways, in its cfg text rectangle, not
/// top-left anchored with a baseline lift. Armada II stock: measured on one original
/// 1280x720 frame, the digits' ink centre lies within 1 px of the rectangle's centre on
/// both axes (rectangles scaled per axis from the sheet). Armada I: not measured (its
/// rectangle sits centred in its panel, which suggests the same rule); TODO.md has the check.
pub(super) fn readout(commands: &mut Commands, root: Entity, r: R, value: String, color: Color, size: f32, kind: Option<StockText>) -> Entity {
    let style = SpriteTextStyle::default().stock_label().centered_in_box().placed(HAlign::Centre, VAlign::Centre);
    text_styled(commands, root, r, value, color, size, kind, style)
}

#[allow(clippy::too_many_arguments)]
fn readout_tip(commands: &mut Commands, root: Entity, r: R, value: String, color: Color, size: f32, kind: Option<StockText>, tip: Option<Tooltip>) -> Entity {
    let style = SpriteTextStyle::default().stock_label().centered_in_box().placed(HAlign::Centre, VAlign::Centre);
    text_styled_with_tip(commands, root, r, value, color, size, kind, style, tip)
}

#[allow(clippy::too_many_arguments)]
fn text_styled(commands: &mut Commands, root: Entity, r: R, value: String, color: Color, size: f32, kind: Option<StockText>, style: SpriteTextStyle) -> Entity {
    text_styled_with_tip(commands, root, r, value, color, size, kind, style, None)
}

#[allow(clippy::too_many_arguments)]
fn text_styled_with_tip(commands: &mut Commands, root: Entity, r: R, value: String, color: Color, size: f32, kind: Option<StockText>, mut style: SpriteTextStyle, tip: Option<Tooltip>) -> Entity {
    if let Some(place) = style.place.as_mut() {
        place.rect = Vec2::new(r.w, r.h);
    }
    // SpriteFontPlugin replaces the SpriteText entity's Node while resolving glyphs.
    // Keep authored placement on a separate parent that it never rewrites.
    let mut wrap_node = node(r);
    // The centring relies on the SpriteText node keeping taffy rounding on (no LayoutConfig):
    // `use_rounding: false` there would bring back half-pixel blur.
    if style.in_box {
        wrap_node.align_items = AlignItems::Center;
        wrap_node.justify_content = JustifyContent::Center;
    }
    let wrapper = if let Some(tip) = tip {
        commands.spawn((wrap_node, tip)).id()
    } else {
        commands.spawn((wrap_node, Pickable::IGNORE)).id()
    };
    let size = if style.min_size { size.max(18.0) } else { size };
    let mut e = commands.spawn(sprite_text_styled(value, size, color, style));
    if let Some(kind) = kind {
        e.insert(kind);
    }
    let child = e.id();
    commands.entity(wrapper).add_child(child);
    commands.entity(root).add_child(wrapper);
    child
}

/// Keeps a free-text name (a map's or a script's, up to the buffer's length) inside its authored
/// rect: the placement parent of the text clips what does not fit, so it cannot run over
/// neighbouring panels. Only the horizontal axis is clipped (the glyph line may be taller than
/// the authored rect, so a vertical clip would cut every name); `vertical` also clips the other
/// axis, for a wrapped name whose extra lines would spill over what is below.
pub(super) fn clip_to_rect(commands: &mut Commands, text: Entity, vertical: bool) {
    commands.queue(move |world: &mut World| {
        let Some(parent) = world.get::<ChildOf>(text).map(ChildOf::parent) else { return };
        // The original never clips text to its rectangle: on the stock text path of the Armada II
        // family's engines a long free-text name runs on, as there. The clip stays for every other path
        // (Armada I's own rule is not read), also for a text the rule's font cannot draw: another font draws it,
        // without the placement.
        if on_stock_path(world, text) {
            return;
        }
        if let Some(mut node) = world.get_mut::<Node>(parent) {
            node.overflow = if vertical { Overflow::clip() } else { Overflow::clip_x() };
        }
    });
}

/// Whether the font rule of an Armada II family engine draws and places `text`.
fn on_stock_path(world: &mut World, text: Entity) -> bool {
    use crate::render::sprite_font::SpriteFonts;
    let scale = world.query_filtered::<&Window, With<bevy::window::PrimaryWindow>>().iter(world).next().map_or(1.0, |w| w.scale_factor());
    let px = world.get_resource::<UiScale>().map_or(1.0, |u| u.0) * scale;
    let (Some(words), Some(style)) = (world.get::<SpriteText>(text), world.get::<SpriteTextStyle>(text)) else { return false };
    let (Some(fonts), Some(canvas)) = (world.get_resource::<SpriteFonts>(), world.get_resource::<StockTextCanvas>()) else { return false };
    style.place.is_some()
        && matches!(fonts.rule, Some(FontRule::Stock | FontRule::Roots))
        && style.stock.is_some_and(|role| fonts.stock_text(&words.text, role, canvas, px).is_some())
}

/// A group tile name longer than this wraps in the stock tile font and is clipped on both axes.
const TILE_NAME_WRAPS_FROM: usize = 16;

/// The unfilled part of a stock bar when the cfg names no colour for it.
const BAR_TRACK: Color = Color::srgba(0.0, 0.0, 0.0, 0.5);

/// The colours of a stock bar as `(track, fill)` (UI-48), from the first of
/// `tracks` and of `fills` the cfg sets (full key names, so each key the HUD
/// reads is written out where it is used). The original
/// draws the whole bar in `<stem>DisableColor`, then the filled part over it
/// in the bar's own colour, which for bars with a fixed colour is
/// `<stem>Color` (read from the stock Armada II executable, static; not
/// compared by eye). A key the cfg does not set leaves the fallback.
pub(super) fn bar_colours(layout: &StockLayout, tracks: &[&str], fills: &[&str], fill: Color) -> (Color, Color) {
    let first = |keys: &[&str]| keys.iter().find_map(|key| layout.colour(key));
    (first(tracks).unwrap_or(BAR_TRACK), first(fills).unwrap_or(fill))
}

pub(super) fn bar(commands: &mut Commands, root: Entity, r: R, value: f32, (track, color): (Color, Color), kind: StockBar) -> Entity {
    let fill = commands.spawn((
        kind,
        Node {
            width: Val::Px(r.w * value.clamp(0.0, 1.0)),
            height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(color),
        Pickable::IGNORE,
    )).id();
    commands.spawn((
        node(r),
        BackgroundColor(track),
        Pickable::IGNORE,
        ChildOf(root),
    )).add_child(fill);
    fill
}

/// The stock Armada II health gradient and shield blue, read from the
/// executable, static. These fill colours also apply when the CFG names a sprite.
fn native_hull_tint(health: f32) -> Color {
    let health = health.clamp(0.0, 1.0);
    Color::srgb(1.0 - health, health, 0.0)
}

const STOCK_SHIELD_TINT: Color = Color::srgb(0.0, 0.0, 1.0);

/// Whether the shield bar runs green to red by the shields and the hull bar blue to yellow by the hull, and a
/// unit without shields shows its hull in the shield bar's place: the bar every Fleet Operations hook puts in
/// (read from the hooks, static; the colours measured in Roots, on the single panel and the group's tiles).
fn fo_bars(feed: &HudFeed) -> bool {
    use sta_content::Profile;
    feed.content.as_deref().is_some_and(|db| match db.profile() {
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Native => false,
    })
}

/// The hull bar's colour at this share of the hull, where the sheet names none.
fn hull_bar_tint(fo: bool, hull: f32) -> Color {
    if fo {
        let hull = hull.clamp(0.0, 1.0);
        Color::srgb(1.0 - hull, 1.0 - hull, hull)
    } else {
        native_hull_tint(hull)
    }
}

/// The shield bar's colour at this share of the shields, where the sheet names none.
fn shield_bar_tint(fo: bool, shield: f32) -> Color {
    if fo { native_hull_tint(shield) } else { STOCK_SHIELD_TINT }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn cfg_bar(commands: &mut Commands, root: Entity, layout: &StockLayout, r: R, value: f32, (tracks, fills, fallback): (&[&str], &[&str], Color), kind: StockBar, sprite_key: &str) {
    let (track, fill) = bar_colours(layout, tracks, fills, fallback);
    let fill_entity = match layout.name(sprite_key) {
        Some(sprite) => sprite_bar(commands, root, r, value, (track, fill), kind, sprite),
        None => bar(commands, root, r, value, (track, fill), kind),
    };
    if matches!(kind, StockBar::Hull(_) | StockBar::Shield(_) | StockBar::NativeHealth(_) | StockBar::Group(..) | StockBar::GroupShield(..) | StockBar::GroupNativeHealth(..))
        && fills.iter().all(|key| layout.colour(key).is_none())
    {
        commands.entity(fill_entity).insert(FallbackHullTint(kind));
    }
}

pub(super) fn sprite_bar(commands: &mut Commands, root: Entity, r: R, value: f32, (track, color): (Color, Color), kind: StockBar, sprite: &str) -> Entity {
    let track = commands.spawn((
        node(r),
        BackgroundColor(track),
        Pickable::IGNORE,
        ChildOf(root),
    )).id();
    let clip = commands.spawn((
        kind,
        Node { width: Val::Px(r.w * value.clamp(0.0, 1.0)), height: Val::Percent(100.0), overflow: Overflow::clip(), ..default() },
        Pickable::IGNORE,
        ChildOf(track),
    )).id();
    commands.spawn((
        Node { width: Val::Px(r.w), height: Val::Percent(100.0), flex_shrink: 0.0, ..default() },
        Pickable::IGNORE,
        GuiImage::new(sprite).with_color(color),
        ChildOf(clip),
    )).id()
}

pub(in crate::ui::hud) fn update_hull_tints(
    feed: Res<HudFeed>,
    status: Option<Res<crate::ui::hud::status::StatusFeed>>,
    mut fills: Query<(&FallbackHullTint, Option<&mut BackgroundColor>, Option<&mut GuiImage>)>,
) {
    if fills.is_empty() {
        return;
    }
    let selected = feed.selected_units();
    let fo = fo_bars(&feed);
    for (kind, bg, image) in &mut fills {
        let unit = match kind.0 {
            StockBar::Hull(_) | StockBar::Shield(_) | StockBar::NativeHealth(_) => selected.first().copied(),
            StockBar::Group(id, _) | StockBar::GroupShield(id, _) | StockBar::GroupNativeHealth(id, _) => feed.view.unit(id),
            _ => None,
        };
        let Some(unit) = unit else { continue };
        let tint = if matches!(kind.0, StockBar::NativeHealth(_) | StockBar::GroupNativeHealth(..))
            && feed.def(unit).is_some_and(|d| matches!(EntityKind::of_def(d), EntityKind::Craft | EntityKind::Station))
        {
            let (_, online) = slot_status(status.as_deref(), unit.id, 1);
            let shield = unit.shields.iter().map(|pair| i128::from(pair[0].to_bits())).sum::<i128>();
            if online && shield >= i128::from(Fixed::ONE.to_bits()) {
                native_hull_tint(model::shield_frac(unit).unwrap_or(0.0))
            } else {
                STOCK_SHIELD_TINT
            }
        } else if matches!(kind.0, StockBar::Shield(_) | StockBar::GroupShield(..)) {
            shield_bar_tint(fo, model::shield_frac(unit).unwrap_or(0.0))
        } else {
            hull_bar_tint(fo, model::frac(unit.hull))
        };
        if let Some(mut image) = image {
            if image.color != tint {
                image.color = tint;
            }
        } else if let Some(mut bg) = bg
            && bg.0 != tint
        {
            bg.0 = tint;
        }
    }
}

fn resource_slot(id: usize) -> Option<usize> {
    match id {
        2 => Some(0),
        3 => Some(1),
        4 => Some(2),
        5 => Some(3),
        _ => None,
    }
}

fn whole(v: Fixed) -> i64 {
    v.to_bits() / Fixed::ONE.to_bits()
}

fn resource_text(feed: &HudFeed, id: usize) -> Option<String> {
    let player = feed.view.player(feed.player)?;
    if id == 0 {
        return player.crew.map(|crew| whole(crew).to_string());
    }
    if id == 1 {
        return Some(model::officer_text(player.officers));
    }
    if let Some(index) = id.checked_sub(6) {
        let extra = feed.content.as_ref()?.extra_resources()?;
        let glyph = extra.text(feed.player_race(), id).and_then(|t| t.icon.as_deref())
            .or(sta_content::resources::extra::ICONS.get(id).copied().flatten())?;
        let balance = player.resources.get(sta_content::resources::SLOTS + index)?;
        return Some(format!("{} {}", feed.texts.get_or_key(glyph), whole(*balance)));
    }
    let slot = resource_slot(id)?;
    player.resources.get(slot).map(|v| whole(*v).to_string())
}

/// Resource IDs and keys are the branches the native resource readout takes for its short and
/// verbose tooltips (read from the executable, static). Keep keys until display so the mounted
/// native header wins, including blanks.
fn resource_tip(feed: &HudFeed, layout: Option<&StockLayout>, id: usize) -> Option<Tooltip> {
    let extra = feed.content.as_ref().and_then(|db| db.extra_resources());
    let text = extra.and_then(|resources| resources.text(feed.player_race(), id));
    if let Some(index) = id.checked_sub(6) {
        extra?;
        let name = sta_content::resources::extra::NAMES.get(index)?;
        return Some(Tooltip::new(text.and_then(|t| t.tooltip.as_deref()).unwrap_or(name))
            .verbose(text.and_then(|t| t.verbose.as_deref()).unwrap_or(name)));
    }
    let mut tip = stock_resource_tip(feed, layout, id)?;
    if let Some(text) = text {
        if let Some(key) = &text.tooltip { tip.short.clone_from(key); }
        if let Some(key) = &text.verbose { tip.verbose = Some(key.clone()); }
    }
    Some(tip)
}

fn stock_resource_tip(feed: &HudFeed, layout: Option<&StockLayout>, id: usize) -> Option<Tooltip> {
    if id == 0 {
        let available = feed.view.player(feed.player).and_then(|p| p.crew);
        let capacity = feed.view.attrs.seats.iter().find(|s| s.player == feed.player).and_then(|s| s.crew_capacity);
        return Some(match (available, capacity) {
            (Some(available), Some(capacity)) => Tooltip::new("GUI_RD_CREW_TOOLTIP").verbose("GUI_RD_CREW_VTOOLTIP").stock_two_numbers(whole(available), whole(capacity)),
            _ => Tooltip::new(""),
        });
    }
    let stem = match id {
        1 => {
            // The officer readout's tooltip keys: the player's race ODF in the Armada II family, the player
            // race's GUI cfg in Armada I (read from the executables, static).
            let race = feed.view.attrs.seats.iter().find(|s| s.player == feed.player).and_then(|s| s.race.as_deref()).unwrap_or("");
            let cfg_name = |key: &str| layout.and_then(|l| l.name(key)).map(str::to_owned);
            let (short, verbose) = crate::ui::hud::officer_text::tooltip_keys(feed.content.as_deref(), race, &cfg_name);
            return Some(Tooltip::new(short).verbose(verbose));
        }
        2 => "DILITHIUM",
        3 => "LATINUM",
        4 => "METAL",
        5 => {
            // Roots: the player's race may call it by its other name (read from the executable, static).
            if feed.alternative_biomatter() { "BIOMA_ALT" } else { "BIOMATTER" }
        }
        _ => return None,
    };
    Some(Tooltip::new(format!("GUI_RD_{stem}_TOOLTIP")).verbose(format!("GUI_RD_{stem}_VTOOLTIP")))
}

/// The palette's entry after the resources: a hold without one (read from the executable, static).
pub(in crate::ui::hud) const NO_RESOURCE: usize = 6;

/// Stock A2's resource palette (read from the executable, static). Roots' authored
/// resource_N_color overrides take priority, including white or black.
pub(in crate::ui::hud) fn resource_colour(layout: &StockLayout, id: usize, fallback: Color) -> Color {
    if let Some(colour) = layout.colour(&format!("resource_{id}_color")) {
        return colour;
    }
    let [r, g, b] = match id {
        0 => [0.0, 1.0, 0.0],
        1 => [1.0, 1.0, 1.0],
        2 => [0.6, 0.9, 1.0],
        3 => [1.0, 1.0, 0.0],
        4 => [0.8, 0.8, 0.8],
        5 => [1.0, 0.0, 0.0],
        NO_RESOURCE => [1.0, 0.5, 0.5],
        _ => return fallback,
    };
    Color::srgb(r, g, b)
}

fn info_background(variant: usize) -> &'static str {
    match variant {
        0 => "infoLowBackgroundPanel",
        1 => "infoMiddleBackgroundPanel",
        _ => "infoBackgroundPanel",
    }
}

/// An authored disabled builder rectangle must not revive the single layout.
pub(super) fn chosen_rect(layout: &StockLayout, origin: Vec2, builder: bool, builder_key: &str, single_key: &str) -> Option<R> {
    if builder && layout.raw_rect(builder_key).is_some() {
        layout.at(origin, builder_key)
    } else {
        layout.at(origin, single_key)
    }
}

pub(super) fn wireframe_rect(layout: &StockLayout, origin: Vec2, builder: bool) -> Option<R> {
    if builder {
        for key in ["infoBuildWireframeIconArea", "infoBuildWireframe"] {
            if layout.raw_rect(key).is_some() {
                return layout.at(origin, key);
            }
        }
    }
    layout.at(origin, "infoSingleWireframeIconArea")
}

fn model_stem(model: &str) -> String {
    let name = model.rsplit(['/', '\\']).next().unwrap_or(model).to_ascii_lowercase();
    match name.rsplit_once('.') {
        Some((stem, ext)) if ["sod", "glb", "gltf", "m3d"].contains(&ext) => stem.to_owned(),
        _ => name,
    }
}

/// Fleet Ops names the single-selection systems backdrop after the equipped
/// model. The GUI sprite painter leaves it transparent when the SPR entry or
/// its texture is absent, preserving the stock icon/value layout.
fn system_background(commands: &mut Commands, root: Entity, r: R, model: &str) -> Option<Entity> {
    let stem = model_stem(model);
    if stem.is_empty() { return None; }
    Some(commands.spawn((node(r), Pickable::IGNORE, GuiImage::new(format!("{stem}_si")), ChildOf(root))).id())
}

#[derive(Component)]
pub(in crate::ui::hud) struct BackdropFallback(Entity);

pub(in crate::ui::hud) fn update_backdrop_fallback(
    pictures: Query<(), With<ImageNode>>,
    mut fallbacks: Query<(&BackdropFallback, &mut Visibility)>,
) {
    for (BackdropFallback(backdrop), mut visibility) in &mut fallbacks {
        let next = if pictures.contains(*backdrop) { Visibility::Hidden } else { Visibility::Inherited };
        if *visibility != next {
            *visibility = next;
        }
    }
}

fn wireframe_names(model: &str, layer: usize) -> Vec<String> {
    let stem = model_stem(model);
    if stem.is_empty() || !(1..=5).contains(&layer) {
        return Vec::new();
    }
    let mut names = vec![format!("{stem}w{layer}")];
    if layer == 1 {
        names.push(format!("{stem}_s"));
    }
    names
}

/// The native wireframe draws five independent GUI SPR layers in one square.
pub(super) fn wireframe_layers(commands: &mut Commands, root: Entity, r: R, model: &str) {
    wireframe_layers_of(commands, root, r, model, None, None, None);
}

/// UI-28: a wireframe layer of a unit on the panel, tinted by its system's state each frame.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui::hud) struct WireLayer {
    pub unit: EntityId,
    /// 1..=5, the `w<n>` sprite.
    pub layer: usize,
}

/// The sim's system index ([`sta_sim::combat::damage::SystemView`] order) of wireframe layer `w<n>`:
/// w1 weapons, w2 engines, w3 life support, w4 shield generator, w5 sensors (read from the stock
/// wireframe art by eye; the original draws layer n with the ship's system n-1).
const LAYER_SYSTEM: [usize; 5] = [1, 0, 3, 2, 4];

/// A wireframe layer's colour (A2, read from the executable, static):
/// white; with damage left `r` above 0.01, `(r, 0.2(1 - r), 0.2(1 - r))`, pure red when destroyed;
/// a switched-off system yellow (the original flashes it; here it is steady, ours).
pub(super) fn wire_tint(health: Fixed, on: bool) -> Color {
    if !on {
        return Color::srgb(1.0, 1.0, 0.0);
    }
    let r = (1.0 - health.to_f32()).clamp(0.0, 1.0);
    if r > 0.01 { Color::srgb(r, 0.2 * (1.0 - r), 0.2 * (1.0 - r)) } else { Color::WHITE }
}

fn layer_tint(status: Option<&crate::ui::hud::status::StatusFeed>, w: WireLayer) -> Color {
    let Some(&n) = LAYER_SYSTEM.get(w.layer.wrapping_sub(1)) else { return Color::WHITE };
    status.and_then(|s| s.systems.iter().find(|v| v.entity == w.unit)).map_or(Color::WHITE, |v| wire_tint(v.health[n], v.on[n]))
}

/// [`wireframe_layers`] for a unit whose layers follow its systems' state (`None`: plain art).
pub(super) fn wireframe_layers_of(
    commands: &mut Commands, root: Entity, r: R, model: &str, unit: Option<EntityId>,
    backdrop: Option<Entity>, focus: Option<(&str, Option<&str>)>,
) {
    let stem = model_stem(model);
    if stem.is_empty() {
        return;
    }
    for layer in 1..=5 {
        let mut image = GuiImage::new("").with_sampling(GuiImageSampling::Linear);
        image.names = wireframe_names(&stem, layer);
        let mut e = commands.spawn((node(r), Pickable::IGNORE, image, ChildOf(root)));
        if let Some(unit) = unit {
            e.insert(WireLayer { unit, layer });
            if let Some((name, details)) = focus {
                e.insert(portrait::bind(unit, name, details));
            }
        }
        if let Some(backdrop) = backdrop {
            e.insert(BackdropFallback(backdrop));
        }
    }
}

/// Armada I's GUI cfgs (read from data: `gui_fed/kli/rom/bor.cfg`) have no `resourcePanelArea`;
/// each readout is its own panel keyed `<n>PanelArea`, with `<n>BackgroundPanel[Size|_0]`,
/// `<n>Icon` + `<n>IconArea` and `<n>TextArea` (the last two relative to the panel).
/// Used only when the single resource panel is absent. The stock texts show crew and
/// dilithium as plain whole numbers and officers as "in use / available" (the
/// `GUI_RD_OFFICERS_VTOOLTIP` string says so); the number format itself is assumed.
const SEPARATE_RESOURCES: [(&str, usize, &str); 3] = super::SEPARATE_RESOURCES;

/// Text colour of the separate resource readouts (also what the GPU test samples).
pub(super) const SEPARATE_READOUT_TEXT: Color = Color::srgb(0.5, 0.5, 0.5);

/// The icon of one of the separate resource readouts.
#[derive(Component)]
pub(in crate::ui::hud) struct ResourceIcon;

/// Armada I multiplies the icons of its three resource readouts by the local player's map colour, in stored values
/// (measured with a red, a blue and a green player). Nothing else of the readout takes it. The product is not
/// brightened: a yellow icon is dark green for a blue player, as in the original.
pub(in crate::ui::hud) fn tint_resource_icons(
    feed: Res<HudFeed>,
    palette: Option<Res<TeamColours>>,
    map: Option<Res<MapTeamColours>>,
    mut icons: Query<(&mut GuiImage, &mut GuiImageDisplayTint), With<ResourceIcon>>,
) {
    for (mut image, mut tint) in &mut icons {
        let colour = owner_mark_colour(palette.as_deref(), map.as_deref(), feed.player).unwrap_or(Color::WHITE);
        if image.color != colour {
            image.color = colour;
        }
        let c = colour.to_srgba();
        tint.set_if_neq(GuiImageDisplayTint([c.red, c.green, c.blue]));
    }
}

fn spawn_separate_resources(commands: &mut Commands, root: Entity, layout: &StockLayout, feed: &HudFeed, theme: &Theme) {
    for (prefix, id, flag) in SEPARATE_RESOURCES {
        let Some(area) = layout.panel(prefix) else {
            continue;
        };
        // Same convention as the single panel: an authored non-zero flag hides it.
        if layout.number(flag).is_some_and(|n| n != 0.0) {
            continue;
        }
        let origin = Vec2::new(area.x, area.y);
        for piece in layout.pieces_in(prefix, &format!("{prefix}BackgroundPanel")) {
            picture(commands, root, place(origin, piece.rect), &piece.name, piece.frame);
        }
        if let Some(name) = layout.name(&format!("{prefix}Icon"))
            && let Some(r) = layout.at(origin, &format!("{prefix}IconArea"))
        {
            commands.entity(root).with_child((node(r), Pickable::IGNORE, GuiImage::new(name), GuiImageDisplayTint([1.0; 3]), ResourceIcon));
        }
        let Some(r) = layout.at(origin, &format!("{prefix}TextArea")) else {
            continue;
        };
        let value = resource_text(feed, id).unwrap_or_default();
        // The three readouts all draw in one colour of their own, not the theme's text
        // colour (read from the executable, static).
        readout_tip(commands, root, r, value, SEPARATE_READOUT_TEXT, theme.small_size, Some(StockText::Resource(id)), resource_tip(feed, Some(layout), id));
    }
}

/// The sheet's keys that hide a readout of the resource strip, by the CFG's resource id.
const HIDDEN_RESOURCE: [&str; 6] = ["noCrew", "noOfficers", "noDilithium", "noLatinum", "noMetal", "noBiomatter"];

pub(super) fn spawn_resource(commands: &mut Commands, root: Entity, layout: &StockLayout, feed: &HudFeed, theme: &Theme) {
    if super::separate_resources(layout) {
        spawn_separate_resources(commands, root, layout, feed, theme);
        return;
    }
    let Some(area) = layout.panel("resource") else {
        return;
    };
    let origin = Vec2::new(area.x, area.y);
    for piece in layout.pieces_in("resource", "resourcePanel") {
        picture(commands, root, place(origin, piece.rect), &piece.name, piece.frame);
    }
    if feed.content.as_ref().is_some_and(|db| db.extra_resources().is_some()) {
        for id in 6..10 {
            let Some(r) = layout.extra_resource_rect(origin, id) else { continue };
            let color = layout.colour(&format!("resource_{id}_color")).unwrap_or(theme.text);
            readout_tip(commands, root, r, resource_text(feed, id).unwrap_or_default(), color, theme.small_size,
                Some(StockText::Resource(id)), resource_tip(feed, Some(layout), id));
        }
    }
    // CFG resource IDs are different from the shared four-slot stock vector.
    for (id, flag) in HIDDEN_RESOURCE.into_iter().enumerate() {
        if layout.number(flag).is_some_and(|n| n != 0.0) {
            continue;
        }
        // Keep the node even before a player arrives; `update` fills it later.
        let value = resource_text(feed, id).unwrap_or_default();
        let Some(r) = layout.at(origin, &format!("resource_{id}")) else {
            continue;
        };
        let color = resource_colour(layout, id, theme.text);
        readout_tip(
            commands,
            root,
            r,
            value,
            color,
            theme.small_size,
            Some(StockText::Resource(id)),
            resource_tip(feed, Some(layout), id),
        );
    }
}

/// The game's keys for the selected unit's name text (single and builder panel), after STA64's own
/// `infoSingleNameTextColor`. Stock Armada II colours it with `infoTextColor` only; the Fleet
/// Operations 3.x and 4 hooks let `nameTextColor` replace it; the Roots hook reads `shipNameColor`
/// in that place and never `nameTextColor` (read from the executable and the hooks, static).
/// Native keeps STA64's chain; Armada I has its own panel.
fn name_colour_keys(profile: sta_content::Profile) -> &'static [&'static str] {
    use sta_content::Profile;
    match profile {
        Profile::Sta2Classic => &["infoTextColor"],
        Profile::Fo4 => &["shipNameColor", "infoTextColor"],
        Profile::Fo3 | Profile::FleetOps4 | Profile::Native | Profile::Sta1Classic => &["nameTextColor", "infoTextColor"],
    }
}

/// The game's keys for the selected unit's class text, after STA64's own `infoSingleClassTextColor`.
/// `classTextColor` is read by the three Fleet Operations hooks (Roots included) only; stock Armada II
/// uses `infoTextColor` (read from the executable and the hooks, static).
fn class_colour_keys(profile: sta_content::Profile) -> &'static [&'static str] {
    if profile == sta_content::Profile::Sta2Classic { &["infoTextColor"] } else { &["classTextColor", "infoTextColor"] }
}

/// The first colour the sheet states among `own` (an STA64 key) and then the game's `keys`.
fn panel_text_colour(layout: &StockLayout, own: &str, keys: &[&str]) -> Option<Color> {
    std::iter::once(own).chain(keys.iter().copied()).find_map(|key| layout.colour(key))
}

/// The tooltip of the single selection's systems picture ([`sta_content::SystemsTip`]) for a craft of `class`, or `None`
/// where it is the stock one. The wireframe that stands in for a class without that picture always has the stock one.
fn systems_picture_tip<'a>(tip: &'a sta_content::SystemsTip, texts: &'a sta_content::strings::StringTable, class: &'a str) -> Option<&'a str> {
    match tip {
        sta_content::SystemsTip::Stock => None,
        sta_content::SystemsTip::Class => Some(class),
        sta_content::SystemsTip::Text(key) => Some(texts.get_or_key(key)),
    }
}

fn spawn_single(
    commands: &mut Commands,
    root: Entity,
    layout: &StockLayout,
    feed: &HudFeed,
    theme: &Theme,
    origin: Vec2,
    single: &model::Single,
) {
    let builder = layout.info_uses_builder(single);
    let profile = feed.content.as_deref().map_or_else(sta_content::Profile::default, sta_content::ContentDb::profile);
    let unit = feed.view.unit(single.id);
    let def = unit.and_then(|u| feed.content.as_deref().and_then(|db| db.unit(u.def)));
    if let Some(def) = def {
        super::selection_readouts::spawn(commands, root, layout, origin, theme, single, def);
    }
    let is_node = def.is_some_and(|d| super::super::status::node_slot(d).is_some());
    let details = def.and_then(|d| d.raw.quoted("verboseTooltip"));
    let display = chosen_rect(layout, origin, builder, "infoBuildSystemsDisplay", "infoSingleSystemsDisplay");
    let backdrop = display.zip(def).and_then(|(rect, def)| system_background(commands, root, rect, &def.model));
    if let Some(backdrop) = backdrop {
        let own = def.and_then(|def| systems_picture_tip(&def.display.systems_tip, &feed.texts, &single.class));
        commands.entity(backdrop).insert(match own {
            Some(tip) => portrait::bind(single.id, tip, None),
            None => portrait::bind(single.id, &single.name, details),
        });
    }
    let icon_size = chosen_rect(layout, origin, builder, "infoBuildSystemsIcon", "infoSingleSystemsIcon");
    if let (Some(backdrop), Some(display), Some(icon_size), Some(unit), Some(db)) =
        (backdrop, display, icon_size, unit, feed.content.as_deref())
    {
        super::weapon_icons::spawn(commands, root, (display, icon_size), backdrop, unit, db);
        super::effect_bar::spawn(commands, root, (display, icon_size), layout.scale, backdrop, unit, db);
    }
    if let Some(r) = chosen_rect(
        layout,
        origin,
        builder,
        "infoBuildName",
        "infoSingleNameTextArea",
    ) {
        let name = text(
            commands,
            root,
            r,
            single.name.clone(),
            panel_text_colour(layout, "infoSingleNameTextColor", name_colour_keys(profile)).unwrap_or(theme.text),
            theme.small_size,
            None,
        );
        clip_to_rect(commands, name, false);
    }
    if let Some(r) = chosen_rect(
        layout,
        origin,
        builder,
        "infoBuildClass",
        "infoSingleClassTextArea",
    ) {
        text(
            commands,
            root,
            r,
            single.class.clone(),
            panel_text_colour(layout, "infoSingleClassTextColor", class_colour_keys(profile)).unwrap_or(theme.text_dim),
            theme.micro_size,
            None,
        );
    }
    let construction_rig = def.is_some_and(|def| def.class.0 == "constructionrig");
    identity::spawn(commands, root, layout, theme, origin, single, construction_rig);
    if single.own && let Some(def) = def && def.shield_facings.is_some() {
        super::shield_ring::spawn(commands, root, layout, origin, builder, single.id, def);
        if let Some(unit) = unit.filter(|_| EntityKind::of_def(def) == EntityKind::Craft)
            && let Some(mode) = sta64_shared::engine::shield_readout::ShieldValueMode::from_setting(def.raw.f32("directionalShieldValueDisplayMode"))
        {
            super::shield_values::spawn(commands, root, layout, origin, builder, theme, unit, mode);
        }
    }
    if single.own && let Some(values) = feed.view.ammunition.stores_for(single.id) {
        const AREAS: [&str; 3] = ["infoSinglePhotonTorpedoesTextArea", "infoSingleQuantumTorpedoesTextArea", "infoSingleShuttleCraftTextArea"];
        let anchor = chosen_rect(layout, origin, builder, "infoBuildClass", "infoSingleClassTextArea");
        let mut offset = 0.0;
        for (slot, [_, max]) in values.into_iter().enumerate() {
            if max <= Fixed::ZERO { continue; }
            let Some(r) = layout.at(origin, AREAS[slot]).or_else(|| anchor.map(|r| {
                let next = R::new(r.x, r.bottom() + 2.0 + offset, r.w.max(120.0 * layout.scale_x), r.h);
                offset += r.h;
                next
            })) else { continue; };
            let Some(value) = ammunition_text(feed, single.id, slot) else { continue; };
            let prefix = sta_content::ammunition::PREFIXES[slot];
            let tint = AmmunitionTint(single.id, slot);
            let mut area = r;
            if let Some(def) = def && def.raw.f32(&format!("{prefix}DisplayMode")) == Some(2.0) {
                let crop = def.raw.str(&format!("{prefix}IconPos")).and_then(|value| {
                    value.split_whitespace().map(str::parse::<f32>).collect::<Result<Vec<_>, _>>().ok()?.try_into().ok()
                });
                if let (Some(image), Some(crop)) = (def.raw.str(&format!("{prefix}Icon")), crop) {
                    commands.entity(root).with_child((node(R::new(r.x, r.y, r.h, r.h)), GuiImage::new(image), GuiAtlasCrop(crop), tint));
                    area.x += r.h + 2.0;
                    area.w = (area.w - r.h - 2.0).max(0.0);
                }
            }
            if def.is_some_and(|def| def.raw.f32(&format!("{prefix}ValueDisplayMode")) == Some(3.0)) {
                let width = area.w * 0.45;
                let track = R::new(area.right() - width, r.y + r.h * 0.25, width, r.h * 0.5);
                let fill = bar(commands, root, track, values[slot][0].to_f32() / max.to_f32(), (Color::srgb(0.1, 0.1, 0.1), theme.text), StockBar::Ammunition(single.id, slot, width));
                commands.entity(fill).insert(tint);
                area.w -= width;
            }
            let row = text(commands, root, area, value, theme.text, theme.micro_size, Some(StockText::Ammunition(single.id, slot)));
            commands.entity(row).insert(tint);
            clip_to_rect(commands, row, false);
            if let Some(def) = def {
                let tip = def.raw.str(&format!("{prefix}Tooltip")).unwrap_or(sta_content::ammunition::LABELS[slot]);
                let mut tip = Tooltip::new(crate::shared::i18n::tooltip_key(tip));
                if let Some(verbose) = def.raw.str(&format!("{prefix}VerboseTooltip")) {
                    tip = tip.verbose(crate::shared::i18n::tooltip_key(verbose));
                }
                commands.entity(row).insert(tip);
            }
        }
    }
    if let Some(r) = wireframe_rect(layout, origin, builder)
        && let Some(def) = def
    {
        wireframe_layers_of(commands, root, r, &def.model, Some(single.id), backdrop, Some((&single.name, details)));
    }
    let hull_rect = chosen_rect(
        layout,
        origin,
        builder,
        "infoBuildHullBar",
        "infoSingleHullBarArea",
    );
    let fo = fo_bars(feed);
    if !is_node && let Some(r) = hull_rect {
        let fills: &[&str] = if builder { &["infoBuildHullBarColor", "infoSingleHullBarColor"] } else { &["infoSingleHullBarColor"] };
        cfg_bar(commands, root, layout, r, single.hull, (&["infoSingleHullBarDisableColor", "infoSingleShieldBarDisableColor"], fills, hull_bar_tint(fo, single.hull)), StockBar::Hull(r.w), "infoSingleHullBar");
        readouts::at(commands, root, r, single.id, Readout::Hull);
    }
    let native_health = layout.has_a2_info() && !is_node;
    let hull_for_shield = fo && !is_node && single.shield.is_none()
        && def.is_some_and(|d| matches!(EntityKind::of_def(d), EntityKind::Craft | EntityKind::Station));
    let health = if native_health || hull_for_shield { Some(single.hull) } else { single.shield };
    if let Some(value) = health
        && let Some(r) = chosen_rect(
            layout,
            origin,
            builder,
            "infoBuildShieldBar",
            "infoSingleShieldBarArea",
        )
    {
        let fills: &[&str] = if builder { &["infoBuildShieldBarColor", "infoSingleShieldBarColor"] } else { &["infoSingleShieldBarColor"] };
        // The stock health bar uses hull for width and shields for tint.
        let (kind, tip, tint) = if native_health {
            (StockBar::NativeHealth(r.w), Readout::Hull, STOCK_SHIELD_TINT)
        } else if hull_for_shield {
            (StockBar::Hull(r.w), Readout::Hull, hull_bar_tint(fo, value))
        } else {
            (StockBar::Shield(r.w), Readout::Shields, shield_bar_tint(fo, value))
        };
        cfg_bar(commands, root, layout, r, value, (&["infoSingleShieldBarDisableColor"], fills, tint), kind, "infoSingleShieldBar");
        readouts::at(commands, root, r, single.id, tip);
    }
    if let Some(progress) = single.progress
        && let Some(r) = layout.at(origin, "infoSingleConstructionBarArea")
    {
        bar(commands, root, r, progress, bar_colours(layout, &["infoSingleConstructionBarDisableColor"], &["infoSingleConstructionBarColor"], theme.warn), StockBar::Progress(r.w));
        readouts::at(commands, root, r, single.id, Readout::Construction);
    }
    if let Some(def) = def {
        spawn_node_bar(commands, root, layout, origin, def, hull_rect, theme, single.id,
            feed.content.as_deref().is_some_and(|db| crate::ui::hud::cargo_label::written(db.profile())));
    }
    if let Some(population) = super::super::status::population_text(feed, single.id)
        && let Some((r, captain_area)) = population_rect(layout, origin)
    {
        let kind = Some(StockText::Population(single.id));
        if captain_area {
            let colour = layout.colour("infoSingleCaptainTextColor").or_else(|| layout.colour("infoTextColor")).unwrap_or(theme.text);
            text(commands, root, r, population, colour, theme.small_size, kind);
        } else {
            let entity = text(commands, root, r, population, theme.text, theme.micro_size, kind);
            clip_to_rect(commands, entity, false);
        }
    }
    // The stock engine gives the system picture and health percentage their
    // own rectangles. Read both from the mounted CFG.
    let native_systems = layout.has_a2_info() && def.is_some_and(|d| {
        matches!(EntityKind::of_def(d), EntityKind::Craft | EntityKind::Station)
    });
    if let Some(def) = def.filter(|d| native_systems || d.system_hit_points.iter().any(|hp| *hp > Fixed::ZERO)) {
        for (slot, system) in SLOT_SYSTEM.into_iter().enumerate() {
            if !native_systems && !system_slot_visible(def, slot) {
                continue;
            }
            let icon = chosen_rect(layout, origin, builder, &format!("infoBuildSystemIcon_{slot}"), &format!("infoSystemIcon_{slot}"));
            if let Some(r) = icon {
                commands.entity(root).with_child((node(r), readouts::bind(single.id, Readout::System(system)), SystemIcon(slot), GuiImage::new("infosystem").with_frame(slot), bevy::ui::RelativeCursorPosition::default()));
            }
            if (native_systems || def.system_hit_points[system] > Fixed::ZERO)
                && let Some((r, authored)) = system_readout_rect(layout, origin, builder, slot, icon)
            {
                // Authored system values use the same label font and alignment as
                // crew, officers and energy, including CFGs mounted with Fleet Ops chrome.
                let label = if native_systems || authored {
                    text(commands, root, r, String::new(), theme.text, theme.small_size, None)
                } else {
                    text_styled(
                        commands, root, r, String::new(), theme.text, r.h * 0.8, None,
                        SpriteTextStyle { tint_all: true, ..default() }.centered_in_box(),
                    )
                };
                commands.entity(label).insert(SystemHealth(slot));
                clip_to_rect(commands, label, false);
                readouts::at(commands, root, r, single.id, Readout::System(system));
            }
        }
    }

}

#[allow(clippy::too_many_arguments)]
fn spawn_group(
    commands: &mut Commands,
    root: Entity,
    layout: &StockLayout,
    feed: &HudFeed,
    theme: &Theme,
    origin: Vec2,
    variant: usize,
    tiles: &[model::Tile],
) {
    let (small, limit) = layout.info_group_slots(variant);
    let own_labels = feed.content.as_deref().and_then(|db| small_ship_labels(db.profile()));
    let fo = fo_bars(feed);
    for (i, tile) in tiles.iter().take(limit).enumerate() {
        let key = if small {
            format!("infoMultiShipIconSm_{i}")
        } else {
            format!("infoMultiShipIcon_{i}")
        };
        let Some(r) = layout.at(origin, &key) else {
            continue;
        };
        let entity = commands
            .spawn((
                GroupTile(tile.id),
                UiButton,
                WidgetState::Normal,
                Tooltip::new(tile.name.clone()),
                node(r),
            ))
            .id();
        // Bevy's Node inserts a default BackgroundColor; omit it so the shared
        // widget painter cannot tint the transparent wireframe hit area.
        commands.entity(entity).remove::<BackgroundColor>();
        commands.entity(root).add_child(entity);
        let wireframe_key = if small {
            format!("infoMultiShipWireframeSm_{i}")
        } else {
            format!("infoMultiShipWireframe_{i}")
        };
        let wireframe = if layout.raw_rect(&wireframe_key).is_some() {
            layout.at(origin, &wireframe_key)
                .map(|area| R::new(area.x - r.x, area.y - r.y, area.w, area.h))
        } else {
            Some(R::new(0.0, 0.0, r.w, r.h))
        };
        if let Some(wireframe) = wireframe
            && let Some(unit) = feed.view.unit(tile.id)
            && let Some(def) = feed.content.as_deref().and_then(|db| db.unit(unit.def))
        {
            wireframe_layers_of(commands, entity, wireframe, &def.model, Some(tile.id), None, None);
        }
        let name_rect = layout.at(origin, &format!("infoMultiShipName_{i}"))
            .map(|name| R::new(name.x - r.x, name.y - r.y, name.w, name.h))
            .or_else(|| (!layout.has_a2_info()).then(|| R::new(2.0, 2.0, (r.w - 4.0).max(0.0), (r.h - 4.0).max(0.0))));
        if !small && !own_labels.is_some_and(|limit| tiles.len() > limit) && let Some(name_rect) = name_rect {
            let (colour, style) = if own_labels.is_some() {
                (Color::WHITE, small_label_style(name_rect.w))
            } else {
                (theme.text, group_label_style(layout, name_rect.w))
            };
            let name = text_styled(commands, entity, name_rect, tile.name.clone(), colour, theme.micro_size, None, style);
            clip_to_rect(commands, name, tile.name.chars().count() > TILE_NAME_WRAPS_FROM);
        }
        let hull_key = if small {
            format!("infoMultiShipHullSm_{i}")
        } else {
            format!("infoMultiShipHull_{i}")
        };
        if let Some(hull) = layout.at(origin, &hull_key) {
            cfg_bar(commands, root, layout, hull, tile.hull, (&["infoMultiHullBarDisableColor", "infoMultiShieldBarDisableColor"], &["infoMultiHullBarColor"], hull_bar_tint(fo, tile.hull)), StockBar::Group(tile.id, hull.w), "infoMultiHullBar");
        }
        let shield_key = if small { format!("infoMultiShipShieldSm_{i}") } else { format!("infoMultiShipShield_{i}") };
        if let Some(r) = layout.at(origin, &shield_key) {
            let native_craft = layout.has_a2_info() && feed.view.unit(tile.id).and_then(|unit| feed.def(unit))
                .is_some_and(|def| matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station));
            let display = if native_craft {
                Some((tile.hull, StockBar::GroupNativeHealth(tile.id, r.w), STOCK_SHIELD_TINT))
            } else if let Some(shield) = tile.shield {
                Some((shield, StockBar::GroupShield(tile.id, r.w), shield_bar_tint(fo, shield)))
            } else {
                fo.then(|| (tile.hull, StockBar::Group(tile.id, r.w), hull_bar_tint(fo, tile.hull)))
            };
            if let Some((value, kind, tint)) = display {
                cfg_bar(commands, root, layout, r, value, (&["infoMultiShieldBarDisableColor"], &["infoMultiShieldBarColor"], tint), kind, "infoMultiShieldBar");
            }
        }
    }
}

/// The largest selection whose icons carry the ship's name in the extra small font, white: the label the Roots
/// hook adds to each ship icon (read from the hook, static). `None` where the game has no such label or its
/// hook is not read; the names there keep STA64's own style.
fn small_ship_labels(profile: sta_content::Profile) -> Option<usize> {
    use sta_content::Profile;
    match profile {
        Profile::Fo4 => Some(16),
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Native => None,
    }
}

/// The style of a [`small_ship_labels`] name: wrapped at its rectangle's width, each line centred, the last line on
/// the rectangle's bottom edge, so a second line goes up and nothing is cut (read from the hook, static). An
/// install without the small font set keeps the nearest font.
fn small_label_style(width: f32) -> SpriteTextStyle {
    SpriteTextStyle { tint_all: true, ..SpriteTextStyle::role(FontRole::Small).stock_role(StockRole::Small).wrapped(width).centered().placed(HAlign::Centre, VAlign::Bottom) }
}

/// The CFG's information font names a stock role when it matches one of the
/// mounted sprite fonts. Compact names honor micro size as the HUD scales.
fn group_label_style(layout: &StockLayout, width: f32) -> SpriteTextStyle {
    let role = layout.name("InformationFont").and_then(FontRole::from_name).unwrap_or(FontRole::Small);
    // Stock text (declared-material filter); `scaled` keeps its own size, so no role rule.
    SpriteTextStyle { scaled: true, tint_all: true, stock: Some(crate::render::stock_font::StockRole::Default), ..SpriteTextStyle::role(role).wrapped(width) }
}

pub(super) fn spawn(
    commands: &mut Commands,
    root: Entity,
    layout: &StockLayout,
    feed: &HudFeed,
    theme: &Theme,
    info: &Info,
    variant: usize,
) {
    spawn_resource(commands, root, layout, feed, theme);
    let Some(area) = layout.info_area(variant) else {
        return;
    };
    let origin = Vec2::new(area.x, area.y);
    let background = info_background(variant);
    if layout.has_a2_info() {
        // The native info panel draws a half-opacity black backing in the active
        // variant's own infoBlackArea before drawing the frame and contents.
        if let Some(rect) = layout.info_at(variant, &format!("infoBlackArea_{variant}")) {
            commands.spawn((node(rect), BackgroundColor(Color::BLACK.with_alpha(0.5)), Pickable::IGNORE, ChildOf(root)));
        }
        for (frame, name, rect) in layout.info_frame(variant, background) {
            picture(commands, root, rect, &name, frame);
        }
    } else {
        for piece in layout.pieces_from(background, layout.info_canvas_origin(variant)) {
            picture(commands, root, place(origin, piece.rect), &piece.name, piece.frame);
        }
    }
    match info {
        Info::None => {}
        Info::Single(single) => spawn_single(commands, root, layout, feed, theme, origin, single),
        Info::Group(tiles) => spawn_group(commands, root, layout, feed, theme, origin, variant, tiles),
    }
}

/// Where a planet's population is written, and whether that is the cfg's `infoSingleCaptainTextArea`. The
/// Armada II family's engines write it into that area, which also holds a producer's job and a freighter's
/// cargo (read from the executable, static). A sheet without the area gets STA64's own line under the owner
/// row (or the class row), which leaves the sheet's bars and title where they are.
fn population_rect(layout: &StockLayout, origin: Vec2) -> Option<(R, bool)> {
    if let Some(r) = layout.at(origin, "infoSingleCaptainTextArea") {
        return Some((r, true));
    }
    let r = layout.at(origin, "infoSinglePlanetTeamTextArea").or_else(|| layout.at(origin, "infoSingleClassTextArea"))?;
    Some((R::new(r.x, r.bottom() + 3.0, r.w.max(190.0 * layout.scale_x), r.h), false))
}

/// The stock info panel uses the captain row for the producer's active item
/// name (read statically from Armada II). Read the same job as the build meter.
fn rig_job_title<'a>(
    feed: &'a HudFeed,
    id: EntityId,
    strings: Option<&'a crate::shared::i18n::Strings>,
) -> Option<&'a str> {
    let producer = feed.production.iter().find(|row| row.builder == id)?;
    let job = producer.jobs.first().filter(|head| head.queue_id.is_none() && head.paid && head.started)?;
    let item = feed.content.as_deref()?.unit(job.def)?;
    let title = crate::shared::craft_names::unit_name(item).unwrap_or(&item.odf);
    Some(strings.map_or(title, |strings| strings.game_text(title)))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy injects these system parameters.
pub(in crate::ui::hud) fn update(
    feed: Res<HudFeed>,
    status: Option<Res<crate::ui::hud::status::StatusFeed>>,
    mut texts: Query<(Entity, &StockText, &mut SpriteText)>,
    parents: Query<&ChildOf>,
    mut tips: Query<&mut Tooltip>,
    mut bars: Query<(&StockBar, &mut Node)>,
    mut crew: Query<&mut SpriteText, (With<super::a1::info::CrewText>, Without<StockText>)>,
    mut health_labels: Query<(&SystemHealth, &mut SpriteText), (Without<StockText>, Without<super::a1::info::CrewText>)>,
    mut icons: Query<(&SystemIcon, &mut GuiImage), Without<WireLayer>>,
    mut layers: Query<(&WireLayer, &mut GuiImage), Without<SystemIcon>>,
    state: Option<Res<super::StockState>>,
    strings: Option<Res<crate::shared::i18n::Strings>>,
) {
    for (w, mut image) in &mut layers {
        let tint = layer_tint(status.as_deref(), *w);
        if image.color != tint {
            image.color = tint;
        }
    }
    let info = model::info(&feed);
    if let Info::Single(s) = &info {
        let layout = state.as_deref().and_then(|st| st.layout.as_ref());
        let native = layout.is_some_and(StockLayout::has_a2_info);
        let def = feed.view.unit(s.id).and_then(|unit| feed.def(unit));
        let absent = |slot: usize| {
            native && def.is_some_and(|d| d.system_hit_points[SLOT_SYSTEM[slot]] <= Fixed::ZERO)
        };
        for (icon, mut image) in &mut icons {
            let (health, on) = if absent(icon.0) {
                (Fixed::ZERO, false)
            } else {
                slot_status(status.as_deref(), s.id, icon.0)
            };
            let tint = system_tint(layout, health, on, state.as_deref().map_or_else(super::infobar::healthy_colour, |st| st.info_style.healthy()));
            if image.color != tint {
                image.color = tint;
            }
        }
        for (slot, mut text) in &mut health_labels {
            let (health, on) = slot_status(status.as_deref(), s.id, slot.0);
            let missing = absent(slot.0);
            let label = health_label(if missing { Fixed::ZERO } else { health });
            // Stock Armada II draws functioning system percentages in green
            // and permanently disabled ones in dim grey. The feed has no
            // native timed-repair overlay, so a failed damaged system is red.
            let tint = if missing {
                Color::srgb(0.2, 0.2, 0.2)
            } else if on {
                Color::srgb(0.0, 1.0, 0.0)
            } else if health < Fixed::ONE {
                Color::srgb(1.0, 0.0, 0.0)
            } else {
                Color::srgb(0.2, 0.2, 0.2)
            };
            // A sheet's `systemIcon*Color` also colours the value text.
            let tint = if missing { tint } else { layout.and_then(|l| l.colour(&system_icon_key(health, on))).unwrap_or(tint) };
            if text.text != label {
                text.text = label;
            }
            if text.color != tint {
                text.color = tint;
            }
        }
    }
    let extra = super::a1::info::extra(&feed);
    for mut text in &mut crew {
        let value = extra.as_ref().and_then(|e| e.crew).map(|(now, max, _)| super::a1::info::crew_readout(now, max)).unwrap_or_default();
        if text.text != value {
            text.text = value;
        }
    }
    let layout = state.as_deref().and_then(|st| st.layout.as_ref());
    for (entity, kind, mut text) in &mut texts {
        if let StockText::Resource(id) = *kind
            && let Ok(parent) = parents.get(entity)
            && let Ok(mut tip) = tips.get_mut(parent.parent())
            && let Some(next) = resource_tip(&feed, layout, id)
            && *tip != next
        {
            *tip = next;
        }
        let value = match *kind {
            StockText::Resource(id) => resource_text(&feed, id),
            StockText::Population(id) => super::super::status::population_text(&feed, id),
            StockText::Ammunition(id, slot) => ammunition_text(&feed, id, slot),
            StockText::RigJob(id) => match &info {
                Info::Single(selected) if selected.id == id => selected.own
                    .then(|| rig_job_title(&feed, id, strings.as_deref()))
                    .flatten()
                    .or(selected.captain.as_deref())
                    .map(str::to_owned),
                _ => None,
            },
        }.unwrap_or_default();
        if text.text != value {
            text.text = value;
        }
    }
    for (kind, mut node) in &mut bars {
        let (value, width) = match (kind, &info) {
            (StockBar::Hull(w) | StockBar::NativeHealth(w), Info::Single(s)) => (s.hull, *w),
            (StockBar::Shield(w), Info::Single(s)) => (s.shield.unwrap_or(0.0), *w),
            (StockBar::Progress(w), Info::Single(s)) => (s.progress.unwrap_or(0.0), *w),
            (StockBar::Energy(w), Info::Single(_)) => (extra.as_ref().and_then(|e| e.energy).unwrap_or(0.0), *w),
            (StockBar::Node(w), Info::Single(s)) => (node_fraction(status.as_deref(), s.id), *w),
            (StockBar::Ammunition(id, slot, w), Info::Single(_)) => (feed.view.ammunition.stores_for(*id)
                .map_or(0.0, |pool| pool[*slot][0].to_f32() / pool[*slot][1].to_f32()), *w),
            (StockBar::Group(id, w) | StockBar::GroupNativeHealth(id, w), Info::Group(tiles)) => (
                tiles.iter().find(|tile| tile.id == *id).map_or(0.0, |tile| tile.hull),
                *w,
            ),
            (StockBar::GroupEnergy(id, w), Info::Group(_)) => (
                feed.view.unit(*id).and_then(|u| u.energy).filter(|e| e[1] > Fixed::ZERO).map_or(0.0, |e| (e[0].to_f32() / e[1].to_f32()).clamp(0.0, 1.0)),
                *w,
            ),
            (StockBar::GroupShield(id, w), Info::Group(tiles)) => (
                tiles.iter().find(|tile| tile.id == *id).and_then(|tile| tile.shield).unwrap_or(0.0),
                *w,
            ),
            _ => continue,
        };
        let next = Val::Px(width * value.clamp(0.0, 1.0));
        if node.width != next {
            node.width = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::world::CommandQueue;
    use sta_content::gui_cfg::{GuiLayout, Rect};
    use sta_sim::fake::ScriptedSource;
    use sta_sim::{
        Fixed, PlayerId, TeamId, WorldSource,
        view::{PlayerView, WorldView},
    };
    use std::sync::Arc;

    #[test]
    fn translated_magazine_line_preserves_its_left_edge_and_recovers_after_shortening() {
        let fit = magazine_fit(240., 150.);
        assert_eq!(fit.scale, Vec2::splat(0.625));
        assert_eq!(fit.translation, Val2::px(-45., 0.));
        assert_eq!(magazine_fit(110., 150.), UiTransform::IDENTITY);
        assert_eq!(magazine_fit(240., 0.), UiTransform::IDENTITY);
        assert_eq!(magazine_fit(0., 0.), UiTransform::IDENTITY);
    }

    #[test]
    fn ammunition_tint_changes_text_and_icons_without_filling_their_backgrounds() {
        let mut app = App::new();
        let mut feed = HudFeed::default();
        let id = EntityId(1);
        Arc::make_mut(&mut feed.view).ammunition.stores.push((id, [[Fixed::ONE; 2]; 3]));
        app.insert_resource(feed)
            .init_resource::<super::super::StockState>()
            .add_systems(Update, tint_ammunition);
        let tint = AmmunitionTint(id, 0);
        let label = app.world_mut().spawn((
            tint, SpriteText { text: "Reserve".into(), size: 12., color: Color::WHITE }, BackgroundColor(Color::NONE),
        )).id();
        let icon = app.world_mut().spawn((tint, crate::render::gui_sprites::GuiImage::new("reserve"), BackgroundColor(Color::NONE))).id();
        let fill = app.world_mut().spawn((tint, StockBar::Ammunition(id, 0, 80.), BackgroundColor(Color::NONE))).id();
        app.update();
        let healthy = Color::srgb(0.25, 1.0, 0.30);
        let world = app.world();
        assert_eq!(world.get::<SpriteText>(label).unwrap().color, healthy);
        assert_eq!(world.get::<GuiImage>(icon).unwrap().color, healthy);
        assert_eq!(world.get::<BackgroundColor>(fill).unwrap().0, healthy);
        for entity in [label, icon] {
            assert_eq!(world.get::<BackgroundColor>(entity).unwrap().0, Color::NONE);
        }
    }

    #[test]
    fn magazine_labels_and_status_use_the_mounted_game_translation_first() {
        let feed = HudFeed {
            texts: Arc::new(sta_content::strings::StringTable::parse(
                r#"{ "TEST_MAG", "Réserve", "GUI_SD_SPE_READY", "Prêt", "TEST_EMPTY", "" }"#,
            )),
            ..Default::default()
        };
        assert_eq!(magazine_caption(&feed, "TEST_MAG", "TEST_MAG"), "Réserve");
        assert_eq!(magazine_caption(&feed, "GUI_SD_SPE_READY", "Ready"), "Prêt");
        assert_eq!(magazine_caption(&feed, "TEST_EMPTY", "unused"), "");
        assert_eq!(magazine_caption(&feed, "TEST_NOT_FOUND", "Resupply"), "Resupply");
        assert_eq!(magazine_caption(&feed, "Reserve A", "Reserve A"), "Reserve A");
    }

    #[test]
    fn the_systems_picture_names_the_class_or_its_hull_tooltip() {
        use sta_content::SystemsTip;
        let texts = sta_content::strings::StringTable::parse("\"MADE_UP_HULL\", \"Made-up hull\"");
        let tip = |key: &str| SystemsTip::Text(key.to_owned());
        assert_eq!(systems_picture_tip(&tip("MADE_UP_HULL"), &texts, "Cruiser"), Some("Made-up hull"));
        assert_eq!(systems_picture_tip(&tip("Not a key"), &texts, "Cruiser"), Some("Not a key"), "a key the table lacks shows as written");
        assert_eq!(systems_picture_tip(&SystemsTip::Class, &texts, "Cruiser"), Some("Cruiser"));
        assert_eq!(systems_picture_tip(&SystemsTip::Stock, &texts, "Cruiser"), None);
    }

    #[test]
    fn native_resource_keys_and_pickable_readout_area() {
        let mut feed = HudFeed { player: PlayerId(1), ..default() };
        feed.view = Arc::new(WorldView {
            players: vec![PlayerView {
                id: PlayerId(1), team: TeamId(1), resources: vec![Fixed::ZERO; 4],
                officers: [Fixed::ZERO; 2], eliminated: false, relations: Vec::new(), crew: Some(Fixed::from_int(7)),
            }],
            ..default()
        });
        Arc::make_mut(&mut feed.view).attrs.seats.push(sta_sim::attrs::SeatView {
            player: PlayerId(1), race: Some("borg".into()), crew_capacity: Some(Fixed::from_int(12)), ..default()
        });
        let look = |key: &str| match key {
            "GUI_RD_CREW_TOOLTIP" => "Crew: %d/%d".to_owned(),
            "GUI_RD_CREW_VTOOLTIP" => "Crew: %d/%d available".to_owned(),
            _ => key.to_owned(),
        };
        let delays = crate::ui::stock_tooltip::TipDelays::STOCK;
        let crew = resource_tip(&feed, None, 0).unwrap();
        assert_eq!(crew.stock_text_at(delays.short, &delays, &look).as_deref(), Some("Crew: 7/12"));
        assert_eq!(crew.stock_text_at(delays.verbose, &delays, &look).as_deref(), Some("Crew: 7/12 available"));
        assert_eq!(resource_tip(&feed, None, 1).unwrap().short, "GUI_RD_OFFICERS_TOOLTIP", "a race name is no key: the default stands");
        assert_eq!(resource_tip(&feed, None, 2).unwrap().verbose.as_deref(), Some("GUI_RD_DILITHIUM_VTOOLTIP"));

        let mut world = World::new();
        let root = world.spawn(Node::default()).id();
        let rect = R::new(20.0, 30.0, 90.0, 22.0);
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            readout_tip(&mut commands, root, rect, "7".into(), Color::WHITE, 12.0, Some(StockText::Resource(0)), Some(crew));
        }
        queue.apply(&mut world);
        let (node, tip) = world.query::<(&Node, &Tooltip)>().single(&world).unwrap();
        assert_eq!((node.left, node.top, node.width, node.height), (Val::Px(20.0), Val::Px(30.0), Val::Px(90.0), Val::Px(22.0)));
        assert_eq!(tip.short, "GUI_RD_CREW_TOOLTIP");
        assert!(world.query::<(&Tooltip, &Pickable)>().iter(&world).next().is_none(), "the tooltip wrapper remains pickable");
    }

    fn officer_feed(profile: sta_content::Profile, race: &str) -> HudFeed {
        let mut feed = HudFeed { player: PlayerId(1), ..default() };
        Arc::make_mut(&mut feed.view).attrs.seats.push(sta_sim::attrs::SeatView {
            player: PlayerId(1), race: Some(race.into()), ..default()
        });
        let db = sta_content::ContentDb::builder().profile(profile).build().unwrap().with_race_officer_text(vec![(
            "alphan".into(),
            sta_content::RaceOfficerText { tooltip: Some("K_TIP".into()), verbose_tooltip: Some("K_VTIP".into()), ..default() },
        )]);
        feed.content = Some(Arc::new(db));
        feed
    }

    #[test]
    fn the_officer_readout_tooltip_is_the_player_races_odf_keys_in_the_armada_ii_family() {
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::Fo4, sta_content::Profile::FleetOps4] {
            let tip = resource_tip(&officer_feed(profile, "alphan"), None, 1).unwrap();
            assert_eq!((tip.short.as_str(), tip.verbose.as_deref()), ("K_TIP", Some("K_VTIP")));
            let other = resource_tip(&officer_feed(profile, "someone"), None, 1).unwrap();
            assert_eq!((other.short.as_str(), other.verbose.as_deref()), ("GUI_RD_OFFICERS_TOOLTIP", Some("GUI_RD_OFFICERS_VTOOLTIP")));
        }
    }

    /// Roots: the biomatter readout's tooltip keys follow the player's race.
    #[test]
    fn the_biomatter_readout_tooltip_takes_the_other_name_for_a_race_that_has_it() {
        let mut feed = officer_feed(sta_content::Profile::Fo4, "alphan");
        let tip = |feed: &HudFeed| resource_tip(feed, None, 5).map(|t| (t.short, t.verbose.unwrap())).unwrap();
        assert_eq!(tip(&feed), ("GUI_RD_BIOMATTER_TOOLTIP".into(), "GUI_RD_BIOMATTER_VTOOLTIP".into()));
        let db = feed.content.as_deref().unwrap().clone().with_alternative_biomatter(vec!["alphan".into()]);
        feed.content = Some(Arc::new(db));
        assert_eq!(tip(&feed), ("GUI_RD_BIOMA_ALT_TOOLTIP".into(), "GUI_RD_BIOMA_ALT_VTOOLTIP".into()));
    }

    #[test]
    fn the_armada_one_officer_readout_tooltip_comes_from_the_gui_cfg_not_the_race_odf() {
        let feed = officer_feed(sta_content::Profile::Sta1Classic, "alphan");
        let mut cfg = GuiLayout { canvas: (640, 480), ..Default::default() };
        cfg.names.insert("officerTooltip".into(), "C_TIP".into());
        cfg.names.insert("officerVerboseTooltip".into(), "C_VTIP".into());
        let layout = StockLayout::new(&cfg, Vec2::new(640.0, 480.0));
        let tip = resource_tip(&feed, Some(&layout), 1).unwrap();
        assert_eq!((tip.short.as_str(), tip.verbose.as_deref()), ("C_TIP", Some("C_VTIP")));
        let bare = resource_tip(&feed, None, 1).unwrap();
        assert_eq!((bare.short.as_str(), bare.verbose.as_deref()), ("GUI_RD_OFFICERS_TOOLTIP", Some("GUI_RD_OFFICERS_VTOOLTIP")));
    }

    #[test]
    fn resource_tooltip_is_present_before_the_player_feed_and_recomposes_when_crew_arrives() {
        let mut feed = HudFeed { player: PlayerId(1), ..default() };
        assert_eq!(resource_tip(&feed, None, 2).unwrap().short, "GUI_RD_DILITHIUM_TOOLTIP");
        assert_eq!(resource_tip(&feed, None, 0).unwrap().short, "");
        Arc::make_mut(&mut feed.view).players.push(PlayerView {
            id: PlayerId(1), team: TeamId(1), resources: vec![Fixed::ZERO; 4],
            officers: [Fixed::ZERO; 2], eliminated: false, relations: Vec::new(), crew: Some(Fixed::from_int(4)),
        });
        assert_eq!(resource_tip(&feed, None, 0).unwrap().short, "", "capacity is still absent");
        Arc::make_mut(&mut feed.view).attrs.seats.push(sta_sim::attrs::SeatView {
            player: PlayerId(1), crew_capacity: Some(Fixed::from_int(9)), ..default()
        });
        let tip = resource_tip(&feed, None, 0).unwrap();
        assert_eq!(tip.short, "GUI_RD_CREW_TOOLTIP");
        assert_eq!(tip.stock_text_at(3.0, &crate::ui::stock_tooltip::TipDelays::STOCK, &|key| {
            if key == "GUI_RD_CREW_VTOOLTIP" { "Crew: %d/%d".into() } else { key.into() }
        }).as_deref(), Some("Crew: 4/9"));
    }

    #[test]
    fn system_visibility_uses_resolved_maximum_not_current_damage() {
        let odf = sta_odf::resolve("child", &mut |name| {
            Some(if name.eq_ignore_ascii_case("base.odf") {
                "sensorsHitPoints = 0\nweaponsHitPoints = 40\n".to_owned()
            } else {
                "#include \"base.odf\"\nenginesHitPoints = 0\n".to_owned()
            })
        }).unwrap();
        let mut warnings = Vec::new();
        let def = sta_content::unit::unit_def("child", &odf, None, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(def.raw.raw("sensorsHitPoints"), Some("0"), "inherited zero remains resolved");
        assert!(!system_slot_visible(&def, 0), "inherited zero hides sensors");
        assert!(!system_slot_visible(&def, 3), "local zero hides engines");
        assert!(system_slot_visible(&def, 2), "positive weapons maximum remains visible");
        assert!(system_slot_visible(&def, 1), "omitted shield maximum keeps its icon default");
        assert!(system_slot_visible(&def, 4), "omitted life-support maximum keeps its icon default");

        let view = sta_sim::combat::damage::SystemView {
            entity: EntityId(5),
            health: [Fixed::ONE, Fixed::ZERO, Fixed::ONE, Fixed::ONE, Fixed::ONE],
            on: [true; 5],
        };
        let feed = crate::ui::hud::status::StatusFeed { systems: vec![view], ..Default::default() };
        assert_eq!(slot_status(Some(&feed), EntityId(5), 2).0, Fixed::ZERO);
        assert!(system_slot_visible(&def, 2), "destroyed weapons keep their icon and readout");
    }

    /// UI-48: a stock bar's track and fill come from the cfg when it names them.
    #[test]
    fn bar_colours_come_from_the_cfg_and_fall_back_per_key() {
        use sta_content::gui_cfg::Colour;
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        let colour = |r: f32, g: f32, b: f32| Colour { r, g, b, a: 1.0 };
        cfg.colours.insert("infoSingleConstructionBarColor".into(), colour(1.0, 0.6, 0.2));
        cfg.colours.insert("infoSingleConstructionBarDisableColor".into(), colour(0.3, 0.3, 0.3));
        cfg.colours.insert("infosingleshieldbardisablecolor".into(), colour(0.2, 0.2, 0.2));
        cfg.colours.insert("infoMultiShieldBarDisableColor".into(), colour(0.1, 0.1, 0.1));
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let fallback = Color::srgb(0.0, 1.0, 0.0);
        // Both keys set.
        assert_eq!(bar_colours(&layout, &["infoSingleConstructionBarDisableColor"], &["infoSingleConstructionBarColor"], fallback), (Color::srgba(0.3, 0.3, 0.3, 1.0), Color::srgba(1.0, 0.6, 0.2, 1.0)));
        // Only the track is set (key case does not matter): the fill keeps the fallback.
        assert_eq!(bar_colours(&layout, &["infoSingleShieldBarDisableColor"], &["infoSingleShieldBarColor"], fallback), (Color::srgba(0.2, 0.2, 0.2, 1.0), fallback));
        // Neither: the built-in track and the fallback fill.
        assert_eq!(bar_colours(&layout, &["infoSingleHullBarDisableColor"], &["infoSingleHullBarColor"], fallback), (BAR_TRACK, fallback));
        // The first key the cfg sets wins.
        assert_eq!(bar_colours(&layout, &["infoMultiHullBarDisableColor", "infoMultiShieldBarDisableColor"], &["infoMultiHullBarColor"], fallback), (Color::srgba(0.1, 0.1, 0.1, 1.0), fallback));
    }

    /// A long free-text name (a mod map can carry up to the buffer's length) stays inside its
    /// authored rect: the placement parent of the single card's name and of a group tile's name
    /// clips. Invented 127-character name.
    #[test]
    fn a_long_given_name_is_clipped_to_its_authored_rect() {
        let long = "Wanderer ".repeat(15)[..127].to_owned();
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.rects.insert("infoSingleNameTextArea".into(), Rect { x: 10, y: 10, w: 120, h: 12 });
        cfg.rects.insert("infoMultiShipIcon_0".into(), Rect { x: 10, y: 20, w: 40, h: 40 });
        cfg.rects.insert("infoMultiShipName_0".into(), Rect { x: 10, y: 61, w: 40, h: 9 });
        cfg.rects.insert("infoMultiShipIcon_1".into(), Rect { x: 60, y: 20, w: 40, h: 40 });
        cfg.rects.insert("infoMultiShipName_1".into(), Rect { x: 60, y: 61, w: 40, h: 9 });
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let theme = Theme::default();
        let feed = HudFeed::default();
        let single = model::Single {
            id: EntityId(1),
            name: long.clone(),
            captain: None,
            registry: None,
            class: "Class".into(),
            own: true,
            hull: 1.0,
            hull_now: 10,
            hull_max: 10,
            shield: None,
            progress: None,
            builder: false,
            has_build_queue: false,
            yard: false,
        };
        let tile = model::Tile { id: EntityId(1), name: long, hull: 1.0, shield: None };
        let short = model::Tile { id: EntityId(2), name: "Short".into(), hull: 1.0, shield: None };
        let mut world = World::new();
        let root = world.spawn(Node::default()).id();
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            spawn_single(&mut commands, root, &layout, &feed, &theme, Vec2::ZERO, &single);
            spawn_group(&mut commands, root, &layout, &feed, &theme, Vec2::ZERO, 1, &[tile.clone(), short]);
        }
        queue.apply(&mut world);
        let mut texts = world.query::<(&SpriteText, &ChildOf)>();
        let mut overflow = |pred: &dyn Fn(&str) -> bool| -> Vec<Overflow> {
            texts.iter(&world).filter(|(t, _)| pred(&t.text)).filter_map(|(_, parent)| world.get::<Node>(parent.parent()).map(|n| n.overflow)).collect()
        };
        // The single card's name: horizontal clip only (the stock look keeps the line's height).
        // The long wrapped tile name: both axes; a short tile name: horizontal only.
        assert_eq!(overflow(&|t| t.len() >= 100), vec![Overflow::clip_x(), Overflow::clip()]);
        assert_eq!(overflow(&|t| t == "Short"), vec![Overflow::clip_x()]);
    }

    /// An authored font of every ASCII glyph, as the file `name`.
    fn ascii_font(name: &str) -> crate::render::sprite_font::LoadedFont {
        let (corners, widths) = ("0\t0\n".repeat(95), "5\n".repeat(95));
        let text = format!("sprite_table\n@referenceWidth=64\n@referenceHeight=64\n\n@animation f_uv\n@keyframes\n{corners}\n@animation f_w\n@keyframes\n{widths}\npagea\ttex\t\t0\t0\t0\t10\t@anim=f_uv\t@anim=f_w\n");
        let font = crate::render::sprite_font::SpriteFont::parse(name, &text).expect("authored font");
        crate::render::sprite_font::LoadedFont::new(font, vec![])
    }

    /// A placed name on the stock path of the Armada II family's engines runs on past its rectangle; every
    /// other install keeps the clip, and so does a name the rule's font cannot draw: without the font file, or with
    /// a character it lacks.
    #[test]
    fn a_placed_name_is_clipped_only_outside_the_armada_ii_family() {
        use crate::render::sprite_font::SpriteFonts;
        use crate::render::stock_font::{STOCK_SPACE, StockCanvas};
        let (plain, lacking) = ("A long given name", "A long g\u{ef}ven name");
        let (label, small) = (StockRole::Default, StockRole::Small);
        let (stock, roots) = (Some(FontRule::Stock), Some(FontRule::Roots));
        for (rule, role, file, name, clipped) in [
            (stock, label, "fontfinal4_10", plain, false),
            (roots, label, "fontfinal4_9", plain, false),
            (roots, small, "fontsmall_5", plain, false),
            (roots, small, "fontsmall_5", lacking, true),
            (roots, small, "fontfinal4_9", plain, true),
            (Some(FontRule::Armada1), label, "font", plain, true),
            (None, label, "fontfinal4_10", plain, true),
        ] {
            let mut world = World::new();
            let mut fonts = SpriteFonts { rule, ..default() };
            fonts.fonts.insert(file.into(), ascii_font(file));
            world.insert_resource(fonts);
            world.insert_resource(StockTextCanvas(Some(StockCanvas { hud: STOCK_SPACE, window: STOCK_SPACE, sheet: STOCK_SPACE, fit: crate::shared::settings::HudFit::Centred })));
            let slot = world.spawn(Node::default()).id();
            let style = SpriteTextStyle::default().stock_role(role).placed(HAlign::Left, VAlign::Centre);
            let text = world.spawn((sprite_text_styled(name, 18.0, Color::WHITE, style), ChildOf(slot))).id();
            let mut queue = CommandQueue::default();
            clip_to_rect(&mut Commands::new(&mut queue, &world), text, false);
            queue.apply(&mut world);
            let want = if clipped { Overflow::clip_x() } else { Overflow::visible() };
            assert_eq!(world.get::<Node>(slot).unwrap().overflow, want, "{rule:?} {role:?} {file} {name}");
        }
    }

    /// Roots writes the ship's name on each icon in the small font, white, for up to sixteen selected ships.
    /// Every other game keeps the names in their own style.
    #[test]
    fn ship_icons_carry_the_small_name_in_roots_up_to_sixteen_ships() {
        use sta_content::Profile;
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.rects.insert("infoMultiShipIcon_0".into(), Rect { x: 10, y: 20, w: 40, h: 40 });
        cfg.rects.insert("infoMultiShipName_0".into(), Rect { x: 10, y: 61, w: 40, h: 9 });
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let theme = Theme::default();
        let names = |profile: Profile, count: u32| -> Vec<(Color, SpriteTextStyle)> {
            let content = sta_content::ContentDb::builder().profile(profile).build().unwrap();
            let feed = HudFeed { content: Some(std::sync::Arc::new(content)), ..Default::default() };
            let tiles: Vec<_> = (1..=count).map(|n| model::Tile { id: EntityId(n), name: "Ship".into(), hull: 1.0, shield: None }).collect();
            let mut world = World::new();
            let root = world.spawn(Node::default()).id();
            let mut queue = CommandQueue::default();
            spawn_group(&mut Commands::new(&mut queue, &world), root, &layout, &feed, &theme, Vec2::ZERO, 1, &tiles);
            queue.apply(&mut world);
            world.query::<(&SpriteText, &SpriteTextStyle)>().iter(&world).map(|(t, s)| (t.color, s.clone())).collect()
        };
        let roots = names(Profile::Fo4, 16);
        assert_eq!(roots.len(), 1);
        assert_eq!((roots[0].0, roots[0].1.stock, roots[0].1.scaled), (Color::WHITE, Some(StockRole::Small), false));
        let place = roots[0].1.place.expect("placed in its rectangle");
        assert_eq!((place.h, place.v, place.rect), (HAlign::Centre, VAlign::Bottom, Vec2::new(40.0, 9.0)));
        assert_eq!((roots[0].1.wrap, roots[0].1.align), (Some(40.0), crate::render::sprite_font::Align::Center));
        assert!(names(Profile::Fo4, 17).is_empty(), "a larger selection shows no names");
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
            let other = names(profile, 17);
            assert_eq!((other.len(), other[0].1.stock), (1, Some(StockRole::Default)), "{profile:?}");
        }
    }

    #[test]
    fn resource_ids_follow_native_stock_order() {
        assert_eq!(
            (0..6).map(resource_slot).collect::<Vec<_>>(),
            [None, None, Some(0), Some(1), Some(2), Some(3)]
        );
    }

    #[test]
    fn information_background_tracks_native_variant() {
        assert_eq!(info_background(0), "infoLowBackgroundPanel");
        assert_eq!(info_background(1), "infoMiddleBackgroundPanel");
        assert_eq!(info_background(2), "infoBackgroundPanel");
    }

    #[test]
    fn builder_zero_rectangle_suppresses_single_fallback() {
        let mut cfg = GuiLayout {
            canvas: (1600, 1200),
            ..Default::default()
        };
        cfg.rects.insert(
            "infoSingleNameTextArea".into(),
            Rect {
                x: 4,
                y: 5,
                w: 30,
                h: 10,
            },
        );
        let origin = Vec2::new(100.0, 200.0);
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        assert_eq!(
            chosen_rect(&layout, origin, true, "infoBuildName", "infoSingleNameTextArea"),
            Some(R::new(104.0, 205.0, 30.0, 10.0))
        );
        cfg.rects
            .insert("infoBuildName".into(), Rect { x: 8, y: 8, w: 0, h: 0 });
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        assert_eq!(
            chosen_rect(&layout, origin, true, "infoBuildName", "infoSingleNameTextArea"),
            None
        );
    }

    #[test]
    fn native_wireframe_names_are_layered() {
        assert_eq!(
            wireframe_names("models/Fed_ConSt.SOD", 1),
            ["fed_constw1", "fed_const_s"]
        );
        assert_eq!(wireframe_names("models/Fed_ConSt.SOD", 5), ["fed_constw5"]);
    }

    #[test]
    fn system_backdrop_uses_model_sprite_and_only_an_authored_visible_rect() {
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.rects.insert("infoSingleSystemsDisplay".into(), Rect { x: 10, y: 18, w: 512, h: 128 });
        let mut world = World::new();
        let root = world.spawn(Node::default()).id();
        let mut queue = CommandQueue::default();
        {
            let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
            let mut commands = Commands::new(&mut queue, &world);
            assert!(layout.at(Vec2::new(30.0, 40.0), "infoSingleSystemsDisplay").and_then(|rect| system_background(&mut commands, root, rect, "models/Fed_ConSt.SOD")).is_some());
        }
        queue.apply(&mut world);
        let child = world.get::<Children>(root).unwrap()[0];
        let image = world.get::<GuiImage>(child).unwrap();
        assert_eq!(image.names, ["fed_const_si"]);
        let node = world.get::<Node>(child).unwrap();
        assert_eq!((node.left, node.top, node.width, node.height),
            (Val::Px(40.0), Val::Px(58.0), Val::Px(512.0), Val::Px(128.0)));

        cfg.rects.insert("infoSingleSystemsDisplay".into(), Rect { x: 10, y: 18, w: 0, h: 128 });
        let disabled = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let absent = StockLayout::new(&GuiLayout::default(), Vec2::new(1600.0, 1200.0));
        let origin = Vec2::ZERO;
        assert!(chosen_rect(&disabled, origin, false, "infoBuildSystemsDisplay", "infoSingleSystemsDisplay").is_none());
        assert!(chosen_rect(&absent, origin, true, "infoBuildSystemsDisplay", "infoSingleSystemsDisplay").is_none());
        assert_eq!(world.get::<Children>(root).unwrap().len(), 1);
    }

    #[test]
    fn system_backdrop_hides_the_wireframe_only_when_its_image_resolves() {
        let mut app = App::new();
        app.add_systems(Update, update_backdrop_fallback);
        let backdrop = app.world_mut().spawn_empty().id();
        let fallback = app.world_mut().spawn((BackdropFallback(backdrop), Visibility::Inherited)).id();
        app.update();
        assert_eq!(app.world().get::<Visibility>(fallback), Some(&Visibility::Inherited));
        app.world_mut().entity_mut(backdrop).insert(ImageNode::default());
        app.update();
        assert_eq!(app.world().get::<Visibility>(fallback), Some(&Visibility::Hidden));
        app.world_mut().entity_mut(backdrop).remove::<ImageNode>();
        app.update();
        assert_eq!(app.world().get::<Visibility>(fallback), Some(&Visibility::Inherited));
    }

    #[test]
    fn stock_wireframe_layers_opt_into_linear_sampling() {
        let mut world = World::new();
        let root = world.spawn(Node::default()).id();
        let rect = R::new(12.0, 18.0, 64.0, 64.0);
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            wireframe_layers(&mut commands, root, rect, "models/Fed_ConSt.SOD");
        }
        queue.apply(&mut world);
        let children = world.get::<Children>(root).unwrap();
        assert_eq!(children.len(), 5);
        for (index, entity) in children.iter().enumerate() {
            let image = world.get::<GuiImage>(entity).unwrap();
            assert_eq!(image.sampling, crate::render::gui_sprites::GuiImageSampling::Linear);
            assert_eq!(image.names, wireframe_names("fed_const", index + 1));
            let node = world.get::<Node>(entity).unwrap();
            assert_eq!((node.left, node.top, node.width, node.height),
                (Val::Px(12.0), Val::Px(18.0), Val::Px(64.0), Val::Px(64.0)));
        }
    }

    #[test]
    fn group_tile_keeps_full_name_and_transparent_hit_area() {
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.rects.insert("infoMultiShipIcon_0".into(), Rect { x: 10, y: 20, w: 100, h: 60 });
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let feed = HudFeed::default();
        let theme = Theme::default();
        let name = "USS Long Ship Name";
        let tile = model::Tile { id: EntityId(7), name: name.into(), hull: 1.0, shield: None };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        crate::app::configure_sets(&mut app);
        app.add_plugins(crate::ui::theme::ThemePlugin);
        let root = app.world_mut().spawn(Node::default()).id();
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, app.world());
            spawn_group(&mut commands, root, &layout, &feed, &theme, Vec2::ZERO, 1, &[tile]);
        }
        queue.apply(app.world_mut());
        let entity = app.world_mut().query_filtered::<Entity, With<GroupTile>>().single(app.world()).unwrap();
        assert!(app.world().get::<UiButton>(entity).is_some());
        assert!(app.world().get::<Tooltip>(entity).is_some());
        assert!(app.world().get::<Node>(entity).is_some());
        assert!(app.world().get::<BackgroundColor>(entity).is_none());
        for state in [crate::shared::widgets::WidgetState::Normal, crate::shared::widgets::WidgetState::Hovered, crate::shared::widgets::WidgetState::Pressed, crate::shared::widgets::WidgetState::Disabled] {
            *app.world_mut().get_mut::<WidgetState>(entity).unwrap() = state;
            app.update();
            assert!(app.world().get::<BackgroundColor>(entity).is_none(), "painted {state:?} tile");
        }
        let mut labels = app.world_mut().query::<(&SpriteText, &SpriteTextStyle, &ChildOf)>();
        let label = labels
            .iter(app.world())
            .find(|(_, _, parent)| app.world().get::<ChildOf>(parent.parent()).is_some_and(|p| p.parent() == entity))
            .unwrap();
        assert_eq!(label.0.text, name);
        assert_eq!(label.1.wrap, Some(96.0));
        assert_eq!(label.0.size, theme.micro_size);
        assert_eq!(label.1.role, Some(crate::render::sprite_font::FontRole::Small));
        assert!(!label.1.native);
        assert!(label.1.scaled);
        assert!(!label.1.min_size);
        assert_eq!(app.world().get::<Tooltip>(entity).unwrap().short, name);
    }

    #[test]
    fn group_label_uses_recognized_information_font_role() {
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.names.insert("InformationFont".into(), "FontMedium".into());
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let style = group_label_style(&layout, 76.0);
        assert_eq!(style.role, Some(crate::render::sprite_font::FontRole::Medium));
        assert_eq!(style.wrap, Some(76.0));
        assert!(!style.native);
        assert!(!style.min_size);

        cfg.names.insert("InformationFont".into(), "custom_font_alias".into());
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        assert_eq!(group_label_style(&layout, 76.0).role, Some(crate::render::sprite_font::FontRole::Small));
    }

    #[test]
    fn group_name_uses_authored_rectangle_and_small_tiles_have_no_caption() {
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.rects.insert("infoMultiShipIcon_0".into(), Rect { x: 70, y: 90, w: 40, h: 40 });
        cfg.rects.insert("infoMultiShipName_0".into(), Rect { x: 50, y: 77, w: 90, h: 9 });
        cfg.rects.insert("infoMultiShipIconSm_0".into(), Rect { x: 70, y: 90, w: 40, h: 40 });
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let feed = HudFeed::default();
        let theme = Theme::default();
        for variant in [1, 2] {
            let mut world = World::new();
            let root = world.spawn(Node::default()).id();
            let mut queue = CommandQueue::default();
            {
                let mut commands = Commands::new(&mut queue, &world);
                let tile = model::Tile { id: EntityId(7), name: "USS Dunlop".into(), hull: 1.0, shield: None };
                spawn_group(&mut commands, root, &layout, &feed, &theme, Vec2::ZERO, variant, &[tile]);
            }
            queue.apply(&mut world);
            let label = world.query::<(&SpriteText, &ChildOf)>().iter(&world)
                .find(|(text, _)| text.text == "USS Dunlop");
            if variant == 2 {
                assert!(label.is_none());
                continue;
            }
            let (label, parent) = label.unwrap();
            assert_eq!(label.size, theme.micro_size);
            let wrapper = parent.parent();
            let tile = world.query_filtered::<Entity, With<GroupTile>>().single(&world).unwrap();
            assert_eq!(world.get::<ChildOf>(wrapper).unwrap().parent(), tile);
            let rect = world.get::<Node>(wrapper).unwrap();
            let expected = R::new(-20.0, -13.0, 90.0, 9.0);
            assert_eq!((rect.left, rect.top, rect.width, rect.height),
                (Val::Px(expected.x), Val::Px(expected.y), Val::Px(expected.w), Val::Px(expected.h)));
            let style = world.get::<SpriteTextStyle>(world.get::<Children>(wrapper).unwrap()[0]).unwrap();
            assert_eq!(style.wrap, Some(expected.w));
            assert!(!style.native && !style.min_size && style.scaled);
        }
    }

    #[test]
    fn seeded_group_tiers_use_authored_wireframes_and_only_normal_names() {
        let db = Arc::new(sta_content::fake::db());
        let units = (1..=30)
            .map(|id| format!("{{ id: {id}, def: 'fx_cruiser', owner: 1, hull: 100, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }}"))
            .collect::<Vec<_>>()
            .join(",");
        let mut source = ScriptedSource::from_json5(&format!("{{ units: [{units}] }}"), &db).unwrap();
        let feed = HudFeed {
            view: source.step(&[]).view,
            content: Some(db),
            ..default()
        };
        let tiles = (1..=30)
            .map(|id| model::Tile { id: EntityId(id), name: format!("Ship {id} full name"), hull: 1.0, shield: None })
            .collect::<Vec<_>>();
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        for i in 0..30 {
            // The normal CFG has 16 slots; the compact CFG has 30.
            for suffix in if i < 16 { &["", "Sm"][..] } else { &["Sm"][..] } {
                cfg.rects.insert(format!("infoMultiShipIcon{suffix}_{i}"), Rect { x: 10 + i * 50, y: 20, w: 40, h: 40 });
                cfg.rects.insert(format!("infoMultiShipWireframe{suffix}_{i}"), Rect { x: 14 + i * 50, y: 26, w: 25, h: 25 });
            }
            if i < 16 {
                cfg.rects.insert(format!("infoMultiShipName_{i}"), Rect { x: 10 + i * 50, y: 61, w: 40, h: 9 });
            }
        }
        // An explicit disabled wireframe stays disabled; an absent key uses the icon.
        cfg.rects.insert("infoMultiShipWireframeSm_1".into(), Rect { x: 0, y: 0, w: 0, h: 0 });
        cfg.rects.remove("infoMultiShipWireframeSm_2");
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let theme = Theme::default();
        for (variant, count) in [(1, 16), (2, 30)] {
            let mut world = World::new();
            let root = world.spawn(Node::default()).id();
            let mut queue = CommandQueue::default();
            {
                let mut commands = Commands::new(&mut queue, &world);
                spawn_group(&mut commands, root, &layout, &feed, &theme, Vec2::ZERO, variant, &tiles[..count]);
            }
            queue.apply(&mut world);
            let mut tile_query = world.query::<(&GroupTile, &Node, &Tooltip, Option<&BackgroundColor>, Option<&Children>)>();
            let rendered = tile_query.iter(&world).collect::<Vec<_>>();
            assert_eq!(rendered.len(), count);
            for (group, hit, tooltip, background, children) in rendered {
                let i = group.0.0 as usize - 1;
                assert_eq!(tooltip.short, tiles[i].name);
                assert!(background.is_none());
                assert_eq!((hit.width, hit.height), (Val::Px(40.0), Val::Px(40.0)));
                let frames = children.into_iter().flat_map(|c| c.iter()).filter_map(|child| world.get::<GuiImage>(child).map(|_| child)).collect::<Vec<_>>();
                if variant == 2 && i == 1 {
                    assert!(frames.is_empty());
                } else {
                    assert_eq!(frames.len(), 5);
                    let image_node = world.get::<Node>(frames[0]).unwrap();
                    let expected = if variant == 2 && i == 2 {
                        (Val::Px(0.0), Val::Px(0.0), Val::Px(40.0), Val::Px(40.0))
                    } else {
                        (Val::Px(4.0), Val::Px(6.0), Val::Px(25.0), Val::Px(25.0))
                    };
                    assert_eq!((image_node.left, image_node.top, image_node.width, image_node.height), expected);
                }
            }
            let labels = world.query::<&SpriteText>().iter(&world).count();
            assert_eq!(labels, if variant == 1 { 16 } else { 0 });
        }
    }

    /// Uses installed CFG rectangles and parsed sprite font sheets when opted in.
    #[test]
    fn installed_group_names_fit_one_line_above_hulls() {
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::ModFamily) else { return };
        let root = found.root.clone();
        let Some(mode) = found.active_mod.clone() else {
            sta_testkit::skip("set STA64_TEST_ROOTS_MOD (this test needs the mod's race sheets)");
            return;
        };
        let cfg_name = match mode.as_str() {
            "STA2 Classic" | "STA2 Classic Mod" => "gui_fed.cfg",
            "FO4" | "Fleet Ops 4.0" => "gui_federation16x9.cfg",
            _ => return,
        };
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(&mode)).unwrap();
        let cfg = crate::ui::hud::gui_sheet::gui_layout(&vfs, cfg_name).unwrap();
        let layout = StockLayout::new(&cfg, Vec2::new(1920.0, 1080.0));
        let origin = layout.info_origin(1);
        assert!(!crate::render::sprite_font::read_fonts(&vfs).is_empty(), "{mode}: no parsed sprite fonts");
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(crate::render::sprite_font::SpriteFontPlugin);
        app.init_resource::<Assets<Image>>();
        app.insert_resource(crate::shared::mounted::Mounted(vfs));
        app.update();
        assert!(!app.world().resource::<crate::render::sprite_font::SpriteFonts>().fonts.is_empty(), "{mode}: no supported sprite font sheets");
        for (i, ship) in ["USS Dunlop", "USS Hayduk"].into_iter().enumerate() {
            let name = layout.at(origin, &format!("infoMultiShipName_{i}")).unwrap();
            let hull = layout.at(origin, &format!("infoMultiShipHull_{i}")).unwrap();
            let label = app.world_mut().spawn(sprite_text_styled(
                ship, Theme::default().micro_size, Color::WHITE, group_label_style(&layout, name.w),
            )).id();
            let unwrapped = app.world_mut().spawn(sprite_text_styled(
                ship, Theme::default().micro_size, Color::WHITE, group_label_style(&layout, name.w * 10.0),
            )).id();
            app.update();
            let node = app.world().get::<Node>(label).unwrap();
            let (Val::Px(width), Val::Px(height)) = (node.width, node.height) else { panic!("{mode}: unresolved sprite text") };
            let Val::Px(single_line_height) = app.world().get::<Node>(unwrapped).unwrap().height else { panic!("{mode}: unresolved baseline") };
            eprintln!("{mode} {ship}: name={name:?}, hull={hull:?}, resolved={width}x{height}");
            assert!(width <= name.w, "{mode} {ship}: label width {width} > authored {}", name.w);
            assert_eq!(height, single_line_height, "{mode} {ship}: wrapped beyond one line");
            assert!(height <= hull.y - name.y, "{mode} {ship}: label height {height} reaches hull at {}", hull.y);
        }
    }

    #[test]
    fn resources_can_arrive_after_initial_feed() {
        let mut feed = HudFeed {
            player: PlayerId(1),
            ..default()
        };
        assert_eq!(resource_text(&feed, 1), None);
        assert_eq!(resource_text(&feed, 0), None);
        feed.view = Arc::new(WorldView {
            players: vec![PlayerView { crew: None,
                id: PlayerId(1),
                team: TeamId(1),
                resources: vec![Fixed::ZERO; 4],
                officers: [Fixed::ZERO; 2],
                eliminated: false,
                relations: Vec::new(),
            }],
            ..Default::default()
        });
        assert_eq!(resource_text(&feed, 1).as_deref(), Some("0/0"));
        assert_eq!(resource_text(&feed, 0), None);
        Arc::make_mut(&mut feed.view).players[0].officers = [Fixed::from_int(3), Fixed::from_int(10)];
        assert_eq!(resource_text(&feed, 1).as_deref(), Some("3/10"));
        Arc::make_mut(&mut feed.view).players[0].crew = Some(Fixed::ZERO);
        assert_eq!(resource_text(&feed, 0).as_deref(), Some("0"));
    }

    #[test]
    fn fixed_whole_values_truncate_toward_zero_without_float_rounding() {
        assert_eq!(whole(Fixed::from_bits(Fixed::ONE.to_bits() * 16_777_217)), 16_777_217);
        assert_eq!(whole(Fixed::from_bits(-Fixed::ONE.to_bits() - 1)), -1);
    }

    /// Rule on installed data, no values: the text rectangle of every resource readout a race's sheets show lies
    /// inside its panel (the single strip, or each separate panel of the Armada I family), for every playable race and
    /// every aspect ratio it has a sheet for. The sheets of the Fleet Operations family place readouts past the
    /// strip's right end (read from data), and STA64 draws them there in full; there a readout must only keep to the
    /// strip's rows, start right of its left end and stay on the screen.
    /// Runs on each install whose variable is set. One that cannot be mounted or read fails; with none it skips.
    #[test]
    fn installed_resource_text_rectangles_lie_inside_their_panels() {
        let a1 = sta_testkit::find(sta_testkit::Kind::FirstGame).map(|f| f.root.into_os_string());
        let mut mounts: Vec<_> = a1.map(|root| (root, None)).into_iter().collect();
        for kind in [sta_testkit::Kind::ModFamily, sta_testkit::Kind::StockSecond, sta_testkit::Kind::Evolution] {
            mounts.extend(sta_testkit::find(kind).map(|found| (found.root.into_os_string(), found.active_mod)));
        }
        if mounts.is_empty() {
            sta_testkit::skip("set STA64_TEST_A1_INSTALL, STA64_TEST_A2_STOCK_INSTALL, STA64_TEST_ROOTS_INSTALL or STA64_TEST_EVOLUTION_INSTALL");
            return;
        }
        for (root, mode) in mounts {
            let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), mode.as_deref())
                .unwrap_or_else(|e| panic!("cannot mount {root:?} ({mode:?}): {e:?}"));
            let runs_over = !sta_content::Profile::detect(&vfs).is_stock_armada();
            let (races, _) = sta_content::Races::load(&vfs, &sta_content::OdfIndex::build(&vfs).0);
            let present = |name: &str| vfs.read(&format!("misc/{}", name.rsplit(['/', '\\']).next().unwrap_or(name))).is_some();
            let mut sheets = std::collections::BTreeSet::new();
            for race in races.playable() {
                let own = race.interface.as_deref().unwrap_or_else(|| panic!("a playable race of {root:?} ({mode:?}) names no interface sheet: {}", race.name));
                assert!(present(own), "the interface sheet {own} of a playable race is not in {root:?} ({mode:?})");
                // The sheets for other aspects are optional.
                sheets.extend(crate::ui::hud::gui_sheet::gui_names(own).into_iter().filter(|name| present(name)));
            }
            assert!(!sheets.is_empty(), "{root:?} ({mode:?}) has no playable race");
            for cfg_name in &sheets {
                let cfg = crate::ui::hud::gui_sheet::gui_layout(&vfs, cfg_name).unwrap_or_else(|| panic!("{cfg_name} missing"));
                for canvas in [Vec2::new(1024.0, 768.0), Vec2::new(2752.0, 1152.0)] {
                    let layout = StockLayout::new(&cfg, canvas);
                    let inside = |outer: R, inner: R| {
                        inner.x >= outer.x - 0.01
                            && inner.y >= outer.y - 0.01
                            && inner.right() <= outer.right() + 0.01
                            && inner.bottom() <= outer.bottom() + 0.01
                    };
                    let mut checked = 0;
                    if super::super::separate_resources(&layout) {
                        for (prefix, ..) in SEPARATE_RESOURCES {
                            let Some(panel) = layout.panel(prefix) else { continue };
                            let Some(text) = layout.at(Vec2::new(panel.x, panel.y), &format!("{prefix}TextArea")) else { continue };
                            assert!(inside(panel, text), "{cfg_name}: {prefix} text {text:?} outside panel {panel:?}");
                            checked += 1;
                        }
                    } else if let Some(panel) = layout.panel("resource") {
                        for (id, flag) in HIDDEN_RESOURCE.into_iter().enumerate() {
                            let Some(text) = layout.at(Vec2::new(panel.x, panel.y), &format!("resource_{id}")) else { continue };
                            if layout.number(flag).is_some_and(|n| n != 0.0) {
                                continue;
                            }
                            let room = if runs_over { R::new(panel.x, panel.y, canvas.x - panel.x, panel.h) } else { panel };
                            assert!(inside(room, text), "{cfg_name}: resource_{id} text {text:?} outside panel {panel:?}");
                            checked += 1;
                        }
                    }
                    assert!(checked > 0, "{cfg_name} {canvas:?}: no readout rectangle found");
                    eprintln!("{cfg_name} {canvas:?}: {checked} readout rectangles inside their panels");
                }
            }
        }
    }

    /// Readouts are centred in their rectangle on both axes, whatever its size and the
    /// window's (the rectangle is already in logical px); other stock text is not.
    #[test]
    fn readout_wrapper_centres_its_text_in_the_rectangle() {
        for r in [R::new(10.0, 4.0, 60.0, 12.0), R::new(500.0, 40.0, 300.0, 60.0)] {
            let mut world = World::new();
            let root = world.spawn(Node::default()).id();
            let mut queue = CommandQueue::default();
            {
                let mut commands = Commands::new(&mut queue, &world);
                readout(&mut commands, root, r, "10".into(), Color::WHITE, 12.0, Some(StockText::Resource(2)));
                text(&mut commands, root, r, "10".into(), Color::WHITE, 12.0, None);
            }
            queue.apply(&mut world);
            let mut found = Vec::new();
            for (node, kids) in world.query::<(&Node, &Children)>().iter(&world) {
                if node.position_type == PositionType::Absolute && node.left == Val::Px(r.x) {
                    let kid = kids[0];
                    let centred = world.get::<crate::render::sprite_font::SpriteTextStyle>(kid).unwrap().in_box;
                    found.push((centred, node.align_items, node.justify_content, node.width, node.height));
                }
            }
            found.sort_by_key(|f| !f.0);
            assert_eq!(found.len(), 2);
            assert_eq!(found[0], (true, AlignItems::Center, JustifyContent::Center, Val::Px(r.w), Val::Px(r.h)));
            assert_ne!(found[1].1, AlignItems::Center);
            assert_ne!(found[1].2, JustifyContent::Center);
        }
    }

    /// Runs bevy_ui layout on an invented box with an odd leftover, at two scales: the readout's
    /// text is centred on both axes (within one physical pixel, the snapping), sits on a whole physical
    /// pixel, stays centred when the string changes, and the plain helper's wrapper is exactly
    /// the authored node.
    #[test]
    fn readout_text_is_centred_and_pixel_aligned_after_layout() {
        use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
        use bevy::ui::UiGlobalTransform;
        let r = R::new(13.0, 7.0, 61.0, 29.0);
        for scale in [1.0_f32, 4.0 / 3.0] {
            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                bevy::transform::TransformPlugin,
                bevy::asset::AssetPlugin::default(),
                bevy::window::WindowPlugin { primary_window: None, ..default() },
                bevy::input::InputPlugin,
                bevy::a11y::AccessibilityPlugin,
                bevy::picking::DefaultPickingPlugins,
                bevy::text::TextPlugin,
                bevy::ui::UiPlugin,
            ));
            app.init_resource::<Assets<Image>>();
            app.init_resource::<Assets<bevy::image::TextureAtlasLayout>>();
            app.insert_resource(UiScale(scale));
            app.world_mut().spawn((
                Camera2d,
                Camera {
                    computed: ComputedCameraValues {
                        target_info: Some(RenderTargetInfo { physical_size: UVec2::new(800, 600), scale_factor: 1.0 }),
                        ..default()
                    },
                    viewport: Some(Viewport { physical_size: UVec2::new(800, 600), ..default() }),
                    ..default()
                },
            ));
            let root = app.world_mut().spawn(Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }).id();
            let mut queue = CommandQueue::default();
            let (readout_text, plain_text) = {
                let mut commands = Commands::new(&mut queue, app.world());
                let a = readout(&mut commands, root, r, "7".into(), Color::WHITE, 12.0, Some(StockText::Resource(2)));
                let b = text(&mut commands, root, r, "7".into(), Color::WHITE, 12.0, None);
                (a, b)
            };
            queue.apply(app.world_mut());
            let wrapper_of = |app: &App, e: Entity| app.world().get::<ChildOf>(e).unwrap().parent();
            // What `resolve_text` leaves: a fixed-size node of the glyph run (odd sizes).
            for width in [11.0, 41.0] {
                for e in [readout_text, plain_text] {
                    app.world_mut().entity_mut(e).insert(Node { width: Val::Px(width), height: Val::Px(15.0), flex_shrink: 0.0, ..default() });
                }
                app.update();
                let centre = |app: &App, e: Entity| app.world().get::<UiGlobalTransform>(e).unwrap().translation;
                let size = |app: &App, e: Entity| app.world().get::<ComputedNode>(e).unwrap().size;
                let wrapper = wrapper_of(&app, readout_text);
                let (wc, tc) = (centre(&app, wrapper), centre(&app, readout_text));
                // Whole-pixel snapping of both nodes' edges can leave one physical pixel at a fractional scale.
                assert!((wc.x - tc.x).abs() <= 1.0 && (wc.y - tc.y).abs() <= 1.0, "scale {scale} width {width}: wrapper {wc:?} text {tc:?}");
                let ts = size(&app, readout_text);
                let (left, top) = (tc.x - ts.x / 2.0, tc.y - ts.y / 2.0);
                assert!((left - left.round()).abs() < 1e-3 && (top - top.round()).abs() < 1e-3, "scale {scale}: text at {left},{top} off the pixel grid");
            }
            let plain_wrapper = app.world().get::<Node>(wrapper_of(&app, plain_text)).unwrap();
            assert_eq!(*plain_wrapper, node(r));
        }
    }

    #[test]
    fn sprite_text_node_replacement_preserves_authored_wrapper() {
        let mut world = World::new();
        let root = world.spawn(Node::default()).id();
        let authored = R::new(31.0, 42.0, 80.0, 20.0);
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            text(
                &mut commands,
                root,
                authored,
                "10".into(),
                Color::WHITE,
                12.0,
                Some(StockText::Resource(2)),
            );
        }
        queue.apply(&mut world);
        let inner = world
            .query_filtered::<Entity, With<StockText>>()
            .single(&world)
            .unwrap();
        assert_eq!(world.get::<SpriteText>(inner).unwrap().size, 18.0);
        // UI-16 / ADR 0007 T1: the mod's sprite font, never the scalable TTF override.
        assert!(world.get::<crate::render::sprite_font::ScalableText>(inner).is_none());
        assert!(world.get::<Node>(inner).is_some());
        let wrapper = world.get::<ChildOf>(inner).unwrap().parent();
        assert_eq!(world.get::<ChildOf>(wrapper).unwrap().parent(), root);
        // SpriteFontPlugin::resolve_text replaces this inner Node with glyph dimensions.
        world.entity_mut(inner).insert(Node {
            width: Val::Px(24.0),
            height: Val::Px(12.0),
            ..default()
        });
        let wrapper_node = world.get::<Node>(wrapper).unwrap();
        assert_eq!(
            (
                wrapper_node.left,
                wrapper_node.top,
                wrapper_node.width,
                wrapper_node.height
            ),
            (Val::Px(31.0), Val::Px(42.0), Val::Px(80.0), Val::Px(20.0))
        );
    }

    /// UI-48: which node draws which bar, and the fraction it shows.
    #[test]
    fn a_node_shows_its_amount_left_on_the_dilithium_or_planet_metal_bar() {
        use sta_content::UnitDef;
        let fake = sta_content::fake::db();
        let moon = fake.units().find(|u| u.odf == "fx_moon").unwrap().clone();
        assert_eq!(node_bar(&moon).map(|b| b.0), Some("infoSingleDilithiumBarArea"));
        let mut planet = UnitDef::new("p", "planet");
        planet.planet_role = Some(sta_content::PlanetRole::Producer);
        planet.resource = Some(2);
        assert_eq!(node_bar(&planet).map(|b| b.0), Some("infoSinglePlanetMetalBarArea"));
        assert!(node_bar(&UnitDef::new("c", "craft")).is_none());
        // The family's dilithium bar reads no colour key; its planet-metal bar does.
        let (area, _, fill) = node_bar(&moon).unwrap();
        assert!(node_fill(area, fill, 0, true).is_empty());
        assert_eq!(node_fill(area, fill, 0, false), [fill]);
        let (area, _, fill) = node_bar(&planet).unwrap();
        assert_eq!(node_fill(area, fill, 2, true), [fill]);
        // The family's engines name both bars' picture with the dilithium bar's key; other games keep each bar's own.
        assert_eq!(node_sprite_key("infoSinglePlanetMetalBarArea", true), "infoSingleDilithiumBar");
        assert_eq!(node_sprite_key("infoSingleDilithiumBarArea", true), "infoSingleDilithiumBar");
        assert_eq!(node_sprite_key("infoSinglePlanetMetalBarArea", false), "infoSinglePlanetMetalBar");
        assert_eq!(node_sprite_key("infoSingleDilithiumBarArea", false), "infoSingleDilithiumBar");
        let node = |amount: i32, infinite| sta_sim::economy::view::NodeView { entity: EntityId(5), resource: 0, amount: Fixed::from_int(amount), start: Fixed::from_int(400), infinite };
        let feed = |n| crate::ui::hud::status::StatusFeed { nodes: vec![n], ..Default::default() };
        assert_eq!(node_fraction(Some(&feed(node(100, false))), EntityId(5)), 0.25);
        assert_eq!(node_fraction(Some(&feed(node(100, true))), EntityId(5)), 1.0, "infinite: always full");
        let empty = sta_sim::economy::view::NodeView { start: Fixed::ZERO, ..node(0, false) };
        assert_eq!(node_fraction(Some(&feed(empty)), EntityId(5)), 0.0);
        assert_eq!(node_fraction(None, EntityId(5)), 1.0);
    }

    /// Subsystem values come from the sim in CFG slot order and respect each authored colour.
    #[test]
    fn system_icons_are_tinted_by_their_systems_state() {
        use sta_content::gui_cfg::{Colour, GuiLayout};
        use sta_sim::combat::damage::SystemView;
        let f = Fixed::from_f64;
        let view = SystemView { entity: EntityId(5), health: [f(0.125), Fixed::ONE, f(0.5), Fixed::ZERO, Fixed::ONE], on: [true, true, true, true, false] };
        let feed = crate::ui::hud::status::StatusFeed { systems: vec![view], ..Default::default() };
        let slot_tint = |layout, id, slot| {
            let (health, on) = slot_status(Some(&feed), id, slot);
            system_tint(layout, health, on, Color::srgb(0.0, 1.0, 0.0))
        };
        assert_eq!(slot_tint(None, EntityId(5), 3), Color::srgb(0.0, 0.3125, 0.0));
        assert_eq!(slot_tint(None, EntityId(5), 1), Color::srgb(0.0, 0.5, 0.0));
        assert_eq!(slot_tint(None, EntityId(5), 4), Color::srgb(0.0, 0.25, 0.0));
        assert_eq!(slot_tint(None, EntityId(5), 0), Color::srgb(0.2, 0.2, 0.2));
        assert_eq!(slot_tint(None, EntityId(5), 2), Color::srgb(0.0, 1.0, 0.0));
        let blue = Color::srgb(0.0, 0.25, 1.0);
        let (health, on) = slot_status(Some(&feed), EntityId(9), 3);
        assert_eq!(system_tint(None, health, on, blue), blue, "a whole system takes the given healthy colour");
        let (health, on) = slot_status(Some(&feed), EntityId(5), 3);
        assert_eq!(system_tint(None, health, on, blue), { let c = blue.to_srgba(); Color::srgb(c.red * 0.3125, c.green * 0.3125, c.blue * 0.3125) }, "damage keeps the hue");
        assert_eq!(slot_tint(None, EntityId(9), 3), Color::srgb(0.0, 1.0, 0.0), "an unlisted unit is whole");
        assert_eq!(health_label(slot_status(Some(&feed), EntityId(5), 1).0), "50");
        assert_eq!(health_label(slot_status(Some(&feed), EntityId(5), 4).0), "0");
        assert_eq!(health_label(slot_status(Some(&feed), EntityId(9), 0).0), "100");
        // With the palette (as Roots' STL mod sets it).
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        let c = |r, g, b| Colour { r, g, b, a: 1.0 };
        for (k, v) in [("systemIconHealthyColor", c(0.0, 0.25, 1.0)), ("systemIconLowColor", c(1.0, 0.9, 0.0)), ("systemIconCriticalColor", c(1.0, 0.15, 0.0)), ("systemIconDisabledColor", c(0.25, 0.55, 1.0)), ("systemIconDestroyedColor", c(1.0, 0.0, 1.0))] {
            cfg.colours.insert(k.into(), v);
        }
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let l = Some(&layout);
        assert_eq!(slot_tint(l, EntityId(5), 3), Color::srgba(1.0, 0.15, 0.0, 1.0), "critical");
        assert_eq!(slot_tint(l, EntityId(5), 1), Color::srgba(1.0, 0.9, 0.0, 1.0), "low");
        assert_eq!(slot_tint(l, EntityId(5), 4), Color::srgba(1.0, 0.0, 1.0, 1.0), "destroyed");
        assert_eq!(slot_tint(l, EntityId(5), 0), Color::srgba(0.25, 0.55, 1.0, 1.0), "disabled");
        assert_eq!(slot_tint(l, EntityId(5), 2), Color::srgba(0.0, 0.25, 1.0, 1.0), "healthy");
    }

    #[test]
    fn system_values_use_their_own_cfg_rectangles() {
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.rects.insert("infoSystem_0".into(), Rect { x: 80, y: 15, w: 55, h: 20 });
        cfg.rects.insert("infoBuildSystem_0".into(), Rect { x: 44, y: 52, w: 50, h: 20 });
        cfg.rects.insert("infoSystem_1".into(), Rect { x: 0, y: 0, w: 0, h: 0 });
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let origin = Vec2::new(100.0, 120.0);
        let icon = Some(R::new(20.0, 30.0, 20.0, 20.0));
        assert_eq!(system_readout_rect(&layout, origin, false, 0, icon), Some((R::new(180.0, 135.0, 55.0, 20.0), true)));
        assert_eq!(system_readout_rect(&layout, origin, true, 0, icon), Some((R::new(144.0, 172.0, 50.0, 20.0), true)));
        assert_eq!(system_readout_rect(&layout, origin, false, 1, icon), None);
        assert_eq!(system_readout_rect(&layout, origin, false, 2, icon), Some((R::new(42.0, 30.0, 40.0, 20.0), false)));
    }

    /// UI-28: each wireframe layer takes its system's state; a destroyed system's layer is pure
    /// red, the others white; hull damage plays no part.
    #[test]
    fn wireframe_layers_follow_their_systems_state() {
        use sta_sim::combat::damage::SystemView;
        let f = Fixed::from_f64;
        // Sim order: engines destroyed, weapons whole, shields 75 %, life support off, sensors whole.
        let view = SystemView { entity: EntityId(5), health: [Fixed::ZERO, Fixed::ONE, f(0.75), Fixed::ONE, Fixed::ONE], on: [true, true, true, false, true] };
        let feed = crate::ui::hud::status::StatusFeed { systems: vec![view], ..Default::default() };
        let at = |layer| layer_tint(Some(&feed), WireLayer { unit: EntityId(5), layer });
        assert_eq!(at(2), Color::srgb(1.0, 0.0, 0.0), "w2 engines: destroyed");
        assert_eq!(at(1), Color::WHITE, "w1 weapons: whole");
        assert_eq!(at(4), Color::srgb(0.25, 0.15, 0.15), "w4 shield generator: a quarter of its damage");
        assert_eq!(at(3), Color::srgb(1.0, 1.0, 0.0), "w3 life support: off");
        assert_eq!(at(5), Color::WHITE);
        assert_eq!(layer_tint(Some(&feed), WireLayer { unit: EntityId(9), layer: 2 }), Color::WHITE, "an unlisted unit is whole");
    }

    /// A bar with a cfg sprite: the picture tinted by the fill colour inside a clip the update
    /// resizes, over the track colour.
    #[test]
    fn a_sprite_bar_tints_its_picture_and_clips_it_at_the_value() {
        let mut world = World::new();
        let root = world.spawn_empty().id();
        let mut queue = CommandQueue::default();
        let track = Color::srgb(0.2, 0.2, 0.2);
        let blue = Color::srgb(0.0, 0.0, 1.0);
        sprite_bar(&mut Commands::new(&mut queue, &world), root, R::new(0.0, 0.0, 200.0, 10.0), 0.5, (track, blue), StockBar::Node(200.0), "large_dilithium_bar");
        queue.apply(&mut world);
        let outer = world.get::<Children>(root).unwrap()[0];
        assert_eq!(world.get::<BackgroundColor>(outer).unwrap().0, track);
        let clip = world.get::<Children>(outer).unwrap()[0];
        assert_eq!(world.get::<Node>(clip).unwrap().width, Val::Px(100.0));
        let picture = world.get::<Children>(clip).unwrap()[0];
        let image = world.get::<GuiImage>(picture).unwrap();
        assert_eq!((image.names[0].as_str(), image.color), ("large_dilithium_bar", blue));
        assert_eq!(world.get::<Node>(picture).unwrap().width, Val::Px(200.0), "the picture keeps the full bar's size");
    }


    /// The named sprite takes the author's fill when present and the fallback otherwise.
    #[test]
    fn cfg_bars_tint_named_sprites_and_respect_authored_colours() {
        use sta_content::gui_cfg::{Colour, GuiLayout};
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.names.insert("infoSingleHullBar".into(), "large_hull_bar".into());
        cfg.names.insert("infoSingleShieldBar".into(), "large_shield_bar".into());
        cfg.colours.insert("infoSingleShieldBarColor".into(), Colour { r: 0.0, g: 0.0, b: 1.0, a: 1.0 });
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let mut world = World::new();
        let root = world.spawn_empty().id();
        let mut queue = CommandQueue::default();
        let r = R::new(0.0, 0.0, 100.0, 10.0);
        let green = Color::srgb(0.0, 1.0, 0.0);
        {
            let mut c = Commands::new(&mut queue, &world);
            cfg_bar(&mut c, root, &layout, r, 1.0, (&[], &["infoSingleHullBarColor"], green), StockBar::Hull(100.0), "infoSingleHullBar");
            cfg_bar(&mut c, root, &layout, r, 1.0, (&[], &["infoSingleShieldBarColor"], green), StockBar::Shield(100.0), "infoSingleShieldBar");
            cfg_bar(&mut c, root, &layout, r, 1.0, (&[], &[], green), StockBar::Progress(100.0), "infoSingleConstructionBar");
        }
        queue.apply(&mut world);
        let images: Vec<(String, Color)> = world.query::<&GuiImage>().iter(&world).map(|i| (i.names[0].clone(), i.color)).collect();
        assert!(images.contains(&("large_hull_bar".to_owned(), green)), "{images:?}");
        assert!(images.contains(&("large_shield_bar".to_owned(), Color::srgba(0.0, 0.0, 1.0, 1.0))), "{images:?}");
        assert_eq!(images.len(), 2, "no sprite named: the construction bar stays flat");
    }

    /// A planet's population stands in the captain's area when the sheet has one; else on STA64's own line
    /// under the owner row.
    #[test]
    fn a_planets_population_takes_the_captains_area_when_the_sheet_has_it() {
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.rects.insert("infoSinglePlanetTeamTextArea".into(), Rect { x: 10, y: 40, w: 300, h: 20 });
        let origin = Vec2::new(5.0, 7.0);
        let own_line = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        assert_eq!(population_rect(&own_line, origin), Some((R::new(15.0, 70.0, 300.0, 20.0), false)));
        cfg.rects.insert("infoSingleCaptainTextArea".into(), Rect { x: 100, y: 200, w: 400, h: 40 });
        let captain = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        assert_eq!(population_rect(&captain, origin), Some((R::new(105.0, 207.0, 400.0, 40.0), true)));
        // A zero-sized area is no area.
        cfg.rects.insert("infoSingleCaptainTextArea".into(), Rect { x: 100, y: 200, w: 0, h: 40 });
        let empty = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        assert_eq!(population_rect(&empty, origin).map(|p| p.1), Some(false));
        assert_eq!(population_rect(&StockLayout::new(&GuiLayout { canvas: (1600, 1200), ..Default::default() }, Vec2::new(1600.0, 1200.0)), origin), None);
    }

    /// UI-48: a group tile carries its shield share; a bar is drawn at `infoMultiShipShield_<n>`.
    #[test]
    fn group_tiles_draw_their_shield_bar_from_the_cfg() {
        use sta_content::gui_cfg::{GuiLayout, Rect};
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.rects.insert("infoMultiShipShield_0".into(), Rect { x: 10, y: 20, w: 72, h: 7 });
        // A tile is drawn only where its icon rectangle is authored.
        cfg.rects.insert("infoMultiShipIcon_0".into(), Rect { x: 10, y: 30, w: 72, h: 40 });
        cfg.rects.insert("infoMultiShipIcon_1".into(), Rect { x: 90, y: 30, w: 72, h: 40 });
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let mut world = World::new();
        let root = world.spawn_empty().id();
        let mut queue = CommandQueue::default();
        let feed = HudFeed::default();
        let theme = Theme::default();
        let tiles = vec![model::Tile { id: EntityId(1), name: "A".into(), hull: 1.0, shield: Some(0.5) }, model::Tile { id: EntityId(2), name: "B".into(), hull: 1.0, shield: None }];
        spawn_group(&mut Commands::new(&mut queue, &world), root, &layout, &feed, &theme, Vec2::ZERO, 1, &tiles);
        queue.apply(&mut world);
        let shields: Vec<(EntityId, Val)> = world.query::<(&StockBar, &Node)>().iter(&world).filter_map(|(k, n)| match k { StockBar::GroupShield(id, _) => Some((*id, n.width)), _ => None }).collect();
        assert_eq!(shields, [(EntityId(1), Val::Px(36.0))], "half of 72 for the first tile; none without the key or shields");
    }

    /// The tiles of a group have the same bars as the single panel: under a Fleet Operations profile the shields
    /// green over the hull in blue, and the hull in both places on a unit without shields.
    #[test]
    fn group_tiles_take_the_fleet_operations_bar_colours() {
        use sta_content::Profile;
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        for i in 0..2 {
            cfg.rects.insert(format!("infoMultiShipIcon_{i}"), Rect { x: 10 + 80 * i, y: 30, w: 72, h: 40 });
            cfg.rects.insert(format!("infoMultiShipShield_{i}"), Rect { x: 10 + 80 * i, y: 72, w: 72, h: 7 });
            cfg.rects.insert(format!("infoMultiShipHull_{i}"), Rect { x: 10 + 80 * i, y: 80, w: 72, h: 7 });
        }
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let tiles = [(1, Some(1.0)), (2, None)].map(|(id, shield)| model::Tile { id: EntityId(id), name: String::new(), hull: 1.0, shield });
        let (green, blue) = (Color::srgb(0.0, 1.0, 0.0), Color::srgb(0.0, 0.0, 1.0));
        for (profile, want) in [(Profile::Fo4, vec![green, blue, blue, blue]), (Profile::Sta2Classic, vec![blue, green, green])] {
            let feed = HudFeed { content: Some(Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap())), ..Default::default() };
            let mut world = World::new();
            let root = world.spawn_empty().id();
            let mut queue = CommandQueue::default();
            spawn_group(&mut Commands::new(&mut queue, &world), root, &layout, &feed, &Theme::default(), Vec2::ZERO, 1, &tiles);
            queue.apply(&mut world);
            // By tile, the shield place over the hull place.
            let mut bars: Vec<(f32, f32, Color)> = world.query::<(&StockBar, &BackgroundColor, &ChildOf)>().iter(&world).map(|(_, c, track)| {
                let (Val::Px(x), Val::Px(y)) = world.get::<Node>(track.parent()).map(|n| (n.left, n.top)).unwrap() else { panic!("a placed bar") };
                (x, y, c.0)
            }).collect();
            bars.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap());
            assert_eq!(bars.into_iter().map(|b| b.2).collect::<Vec<_>>(), want, "{profile:?}");
        }
    }
}
