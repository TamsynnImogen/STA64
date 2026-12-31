//! The Armada I info panel (`infoSingle*` and `infoMulti*` keys, read from data).
//!
//! Drawn for one selected unit: the race icon (a bar and the race's emblem, read from the
//! player's sprite table at run time, never shipped), the class and name labels, the wireframe,
//! the shield bar (the hull fraction when the unit has no shields: not measured), the
//! construction bar while the unit is being built or else the energy bar, and the crew readout
//! with its dot, coloured by the race's `crewYellowStatus` and `crewRedStatus`.
//! The sprite bars are drawn clipped to their fill, so the art is the game's own.
//!
//! The resource bar follows the shared node feed. The system icons (`infoSystem*`) are a later
//! package.
//!
//! Drawn for several selected units: one tile per unit in selection order, eight at most, each
//! with its wireframe, shield bar (craft and stations), energy bar (units with special energy)
//! and crew dot (crewed units), and no text. Clicking is the shared `GroupTile` press: the unit
//! alone, or out of the selection with Shift. Evidence: read from the executable (static);
//! grid, bars, tooltips and clicks also measured.

use bevy::{picking::Pickable, prelude::*};
use sta_sim::{EntityId, Fixed, view::UnitView};

use super::super::{
    infobar::InfoStyle,
    layout::StockLayout,
};
use crate::ui::hud::readouts::{self, Readout};
use super::super::info::{StockBar, bar_colours, node, picture, place, readout, text, wireframe_layers_of};
use super::super::super::panels::GroupTile;
use crate::ui::{hud::{layout::R, model::{self, HudFeed, Info, Single, Tile}}, notices::Tooltip, theme::Theme};
use crate::render::gui_sprites::{GuiImage, GuiImageSampling};
use crate::shared::widgets::{UiButton, WidgetState};
use crate::shared::team_colours::{MapTeamColours, TeamColours, owner_hull_colour};

/// What the panel shows besides [`Single`]: values the shared model does not carry.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Extra {
    /// Energy as 0..1.
    pub energy: Option<f32>,
    /// Whole crew aboard, whole maximum crew and the crew's fraction of the maximum.
    pub crew: Option<(i64, i64, f32)>,
    /// The unit's race name from its definition (empty when unknown).
    pub race: String,
}

/// The crew readout: current and maximum crew as `now/max`. Interim: the stock separator and
/// spacing are not established (TODO.md has the check); the natural form is used.
pub(in crate::ui::hud) fn crew_readout(now: i64, max: i64) -> String {
    format!("{now}/{max}")
}

/// The crew readout's text, patched in place as the crew changes.
#[derive(Component)]
pub(in crate::ui::hud) struct CrewText;

/// The native race icon and shield bar read these colours from the selected object on draw.
#[derive(Component, Clone, Copy)]
pub(in crate::ui::hud) enum LiveTint {
    Race(EntityId),
    Shield(EntityId),
}

// Armada I shield bar: the filled sprite blends from red at zero to green at full
// strength (read from the executable, static). Use the existing hull display for shieldless units.
fn shield_tint(fraction: f32) -> Color {
    Color::srgb(1.0 - fraction, fraction, 0.0)
}

pub(in crate::ui::hud) fn update_tints(
    feed: Res<HudFeed>,
    palette: Option<Res<TeamColours>>,
    map: Option<Res<MapTeamColours>>,
    mut pictures: Query<(&LiveTint, &mut GuiImage)>,
) {
    for (tint, mut image) in &mut pictures {
        let colour = match *tint {
            LiveTint::Race(id) => feed
                .view
                .unit(id)
                .and_then(|unit| owner_hull_colour(palette.as_deref(), map.as_deref(), unit.owner)),
            LiveTint::Shield(id) => feed.view.unit(id).map(|unit| {
                shield_tint(model::shield_frac(unit).unwrap_or_else(|| model::frac(unit.hull)))
            }),
        }
        .unwrap_or(Color::WHITE);
        if image.color != colour {
            image.color = colour;
        }
    }
}

/// What decides whether the card must be rebuilt: which fields exist, the race and the crew dot's
/// colour. The values themselves (energy, crew count) are patched in place by `info::update`, so
/// the buttons of the grid are not respawned when they change.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Shape {
    pub energy: bool,
    pub crew: bool,
    pub race: String,
    pub dot: Option<Color>,
}

impl Extra {
    pub(in crate::ui::hud) fn shape(&self, style: &InfoStyle) -> Shape {
        Shape {
            energy: self.energy.is_some(),
            crew: self.crew.is_some(),
            race: self.race.clone(),
            dot: self.crew.map(|(_, _, ratio)| style.color(&self.race, Some(ratio))),
        }
    }
}

/// Tiles of the multi-selection panel: the original makes eight and fills them from the first
/// eight of the selection (read from the executable, static).
const GROUP_SLOTS: usize = 8;

fn pool_frac(v: [Fixed; 2]) -> f32 {
    if v[1] > Fixed::ZERO { (v[0].to_f32() / v[1].to_f32()).clamp(0.0, 1.0) } else { 0.0 }
}

fn extra_of(feed: &HudFeed, u: &UnitView) -> Extra {
    Extra {
        energy: u.energy.map(pool_frac),
        crew: u.crew.map(|c| (c[0].to_f32() as i64, c[1].to_f32() as i64, pool_frac(c))),
        race: feed.content.as_deref().and_then(|db| db.unit(u.def)).map(|d| d.race.clone()).unwrap_or_default(),
    }
}

/// The extra values of a single selection, `None` for any other selection.
pub(in crate::ui::hud) fn extra(feed: &HudFeed) -> Option<Extra> {
    let sel = feed.selected_units();
    let [u] = sel.as_slice() else { return None };
    Some(extra_of(feed, u))
}

/// The shapes of the units the panel draws: the one selected unit, or the group's tiles.
pub(in crate::ui::hud) fn shapes(feed: &HudFeed, style: &InfoStyle) -> Vec<Shape> {
    feed.selected_units().into_iter().take(GROUP_SLOTS).map(|u| extra_of(feed, u).shape(style)).collect()
}

/// Emblem sprite candidates for a race name or stem (`federation`, `fed`, ...).
pub(in crate::ui::hud) fn emblem_names(race: &str) -> Vec<String> {
    let race = race.trim().to_ascii_lowercase();
    let mut names = Vec::new();
    if !race.is_empty() {
        names.push(format!("{race}_icon"));
        for full in ["federation", "klingon", "romulan", "borg"] {
            let name = format!("{full}_icon");
            if race.get(..3).is_some_and(|p| full.starts_with(p)) && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

fn key_rect(layout: &StockLayout, origin: Vec2, keys: &[&str]) -> Option<R> {
    keys.iter().find_map(|k| layout.at(origin, k))
}

/// Armada I's bar draws a tinted track and a clipped fill using the same sprite.
fn sprite_bar(
    commands: &mut Commands,
    root: Entity,
    r: R,
    sprite: &str,
    value: f32,
    (track, fill): (Color, Color),
    kind: StockBar,
) -> Entity {
    let track = commands
        .spawn((
            node(r),
            GuiImage::new(sprite).with_color(track).with_sampling(GuiImageSampling::Linear),
            Pickable::IGNORE,
            ChildOf(root),
        ))
        .id();
    let clip = commands
        .spawn((
            Node { width: Val::Px(r.w * value.clamp(0.0, 1.0)), height: Val::Percent(100.0), overflow: Overflow::clip(), ..default() },
            Pickable::IGNORE,
            kind,
            ChildOf(track),
        ))
        .id();
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Px(r.w), height: Val::Px(r.h), ..default() },
            Pickable::IGNORE,
            GuiImage::new(sprite).with_color(fill).with_sampling(GuiImageSampling::Linear),
            ChildOf(clip),
        ))
        .id()
}

/// The panel's dynamic content: the resource strip, and the selected unit's card or the group's
/// tiles.
pub(in crate::ui::hud) fn spawn(commands: &mut Commands, root: Entity, layout: &StockLayout, feed: &HudFeed, theme: &Theme, style: &InfoStyle, strings: Option<&crate::shared::i18n::Strings>) {
    super::super::info::spawn_resource(commands, root, layout, feed, theme);
    let Some(area) = layout.panel("info") else { return };
    let origin = Vec2::new(area.x, area.y);
    match model::info(feed) {
        Info::None => {}
        Info::Single(single) => {
            let extra = extra(feed).unwrap_or_default();
            single_card(commands, root, layout, feed, theme, style, origin, &single, &extra, strings);
        }
        Info::Group(tiles) => {
            for (slot, tile) in tiles.iter().take(GROUP_SLOTS).enumerate() {
                group_tile(commands, root, layout, feed, style, origin, slot, tile);
            }
        }
    }
}

/// One tile: `infoMultiShipIcon_<slot>` in the panel, its parts placed from the tile's corner.
/// The sprite names used when the sheet's keys are absent are the original's own defaults (read
/// from the executable, static).
#[allow(clippy::too_many_arguments)]
fn group_tile(
    commands: &mut Commands,
    root: Entity,
    layout: &StockLayout,
    feed: &HudFeed,
    style: &InfoStyle,
    origin: Vec2,
    slot: usize,
    tile: &Tile,
) {
    let cell_key = format!("infoMultiShipIcon_{slot}");
    let Some(cell) = layout.at(origin, &cell_key) else { return };
    let Some(unit) = feed.view.unit(tile.id) else { return };
    let def = feed.content.as_deref().and_then(|db| db.unit(unit.def));
    let extra = extra_of(feed, unit);
    let mut tip = Tooltip::new(tile.name.clone());
    if let Some(details) = def.and_then(|d| d.raw.quoted("verboseTooltip")) {
        tip = tip.verbose(details).stock_class_details();
    }
    let hit = commands.spawn((GroupTile(tile.id), UiButton, WidgetState::Normal, tip, node(cell), ChildOf(root))).id();
    // Without this the widget painter would fill the hit area.
    commands.entity(hit).remove::<BackgroundColor>();
    let within = |key: &str| {
        layout.at_within(origin, &cell_key, key).map(|r| R::new(r.x - cell.x, r.y - cell.y, r.w, r.h))
    };
    if let (Some(def), Some(r)) = (def, within("infoMultiWireframeIconArea")) {
        wireframe_layers_of(commands, hit, r, &def.model, Some(tile.id), None, None);
    }
    // Craft and stations have the bar; a mineable node does not.
    if def.is_none_or(|d| crate::ui::hud::status::node_slot(d).is_none())
        && let Some(r) = within("infoMultiShieldBarArea")
    {
        let name = layout.name("infoMultiShieldBar").unwrap_or("small_shield_bar");
        // As on the single card: the hull fraction stands in when the unit has no shields.
        let (value, kind, readout) = match tile.shield {
            Some(s) => (s, StockBar::GroupShield(tile.id, r.w), Readout::Shields),
            None => (tile.hull, StockBar::Group(tile.id, r.w), Readout::Hull),
        };
        let colours = bar_colours(layout, &["infoMultiShieldBarDisableColor"], &["infoMultiShieldBarColor"], shield_tint(value));
        let bar = sprite_bar(commands, hit, r, name, value, colours, kind);
        readouts::at(commands, hit, r, tile.id, readout);
        if layout.colour("infoMultiShieldBarColor").is_none() {
            commands.entity(bar).insert(LiveTint::Shield(tile.id));
        }
    }
    if unit.energy.is_some_and(|e| e[1] > Fixed::ZERO)
        && let (Some(energy), Some(r)) = (extra.energy, within("infoMultiEnergyBarArea"))
    {
        let name = layout.name("infoMultiEnergyBar").unwrap_or("small_energy_bar");
        let colours = bar_colours(layout, &["infoMultiEnergyBarDisableColor"], &["infoMultiEnergyBarColor"], Color::WHITE);
        sprite_bar(commands, hit, r, name, energy, colours, StockBar::GroupEnergy(tile.id, r.w));
        readouts::at(commands, hit, r, tile.id, Readout::Energy);
    }
    if unit.crew.is_some_and(|c| c[1] > Fixed::ZERO)
        && let (Some((_, _, ratio)), Some(r)) = (extra.crew, within("infoMultiCrewDotArea"))
    {
        let name = layout.name("infoMultiCrewDot").unwrap_or("small_crew_dot");
        let colour = style.color(&extra.race, Some(ratio));
        // No tooltip of its own: over the dot the tile's shows (measured).
        commands.entity(hit).with_child((node(r), Pickable::IGNORE, GuiImage::new(name).with_color(colour)));
    }
}

#[allow(clippy::too_many_arguments)]
fn single_card(
    commands: &mut Commands,
    root: Entity,
    layout: &StockLayout,
    feed: &HudFeed,
    theme: &Theme,
    style: &InfoStyle,
    origin: Vec2,
    single: &Single,
    extra: &Extra,
    strings: Option<&crate::shared::i18n::Strings>,
) {
    let pic = |commands: &mut Commands, key: &str, area: &str| {
        if let (Some(name), Some(r)) = (layout.name(key), layout.at(origin, area)) {
            picture(commands, root, r, name, 0);
        }
    };
    // The class caption sits on the first piece of A1's inner identity panel.
    for piece in layout.pieces_in("info", "infoSingleBackground") {
        picture(commands, root, place(origin, piece.rect), &piece.name, piece.frame);
    }
    // The native race icon draws both layers in the selected owner's colour. A1Compat restores
    // the bar in Roots, where the native insignia and team palette are still available.
    if let Some(r) = layout.at(origin, "infoSingleRaceIconArea") {
        let sprite = layout.name("infoSingleRaceIconBackground")
            .or_else(|| layout.name("infoSingleRaceIcon"))
            .unwrap_or("race_icon_bar");
        commands.entity(root).with_child((node(r), Pickable::IGNORE, GuiImage::new(sprite), LiveTint::Race(single.id)));
    }
    if let Some(r) = layout.at(origin, "infoSingleRaceIconDisplayArea") {
        let mut image = GuiImage::new("").with_sampling(GuiImageSampling::Linear);
        image.names = emblem_names(&extra.race);
        commands.entity(root).with_child((node(r), Pickable::IGNORE, image, LiveTint::Race(single.id)));
    }
    pic(commands, "infoSingleNameTextBackground", "infoSingleNameTextBackgroundArea");
    // The native GUI colour lookup gives a caption with no *TextColor key black (read from the
    // executable, static). The artwork under these captions is light.
    let colour = |key: &str| layout.colour(key).unwrap_or(Color::BLACK);
    if let Some(r) = key_rect(layout, origin, &["infoSingleNameTextInformationArea", "infoSingleNameTextArea"]) {
        text(commands, root, r, single.name.clone(), colour("infoSingleNameTextColor"), theme.micro_size, None);
    }
    if let Some(r) = key_rect(layout, origin, &["infoSingleClassTextInformationArea", "infoSingleClassTextArea"]) {
        text(commands, root, r, single.class.clone(), colour("infoSingleClassTextColor"), theme.micro_size, None);
    }
    if let Some(r) = layout.at(origin, "infoSingleWireframeIconArea")
        && let Some(unit) = feed.view.unit(single.id)
        && let Some(def) = feed.content.as_deref().and_then(|db| db.unit(unit.def))
    {
        wireframe_layers_of(commands, root, r, &def.model, Some(unit.id), None, Some((&single.name, def.raw.quoted("verboseTooltip"))));
    }
    // Bars. The shield bar shows the hull fraction when the unit has no shields.
    let def = feed.view.unit(single.id).and_then(|u| feed.content.as_deref().and_then(|db| db.unit(u.def)));
    let node_def = def.filter(|d| crate::ui::hud::status::node_slot(d).is_some());
    let shield_rect = layout.at(origin, "infoSingleShieldBarArea");
    if let Some(def) = node_def {
        super::super::info::spawn_node_bar(commands, root, layout, origin, def, shield_rect, theme, single.id, false);
    } else if let Some(r) = shield_rect {
        let name = layout.name("infoSingleShieldBar").unwrap_or("large_shield_bar");
        let (value, kind) = match single.shield {
            Some(s) => (s, StockBar::Shield(r.w)),
            None => (single.hull, StockBar::Hull(r.w)),
        };
        let colours = bar_colours(layout, &["infoSingleShieldBarDisableColor"], &["infoSingleShieldBarColor"], shield_tint(value));
        let bar = sprite_bar(commands, root, r, name, value, colours, kind);
        let readout = if single.shield.is_some() { Readout::Shields } else { Readout::Hull };
        readouts::at(commands, root, r, single.id, readout);
        if layout.colour("infoSingleShieldBarColor").is_none() {
            commands.entity(bar).insert(LiveTint::Shield(single.id));
        }
    }
    if let Some(progress) = single.progress {
        if let Some(r) = layout.at(origin, "infoSingleConstructionBarArea") {
            let name = layout.name("infoSingleConstructionBar").unwrap_or_default();
            let colours = bar_colours(layout, &["infoSingleConstructionBarDisableColor"], &["infoSingleConstructionBarColor"], Color::WHITE);
            sprite_bar(commands, root, r, name, progress, colours, StockBar::Progress(r.w));
            readouts::at(commands, root, r, single.id, Readout::Construction);
        }
    } else if let (Some(energy), Some(r)) = (extra.energy, layout.at(origin, "infoSingleEnergyBarArea")) {
        let name = layout.name("infoSingleEnergyBar").unwrap_or("large_energy_bar");
        let colours = bar_colours(layout, &["infoSingleEnergyBarDisableColor"], &["infoSingleEnergyBarColor"], Color::WHITE);
        sprite_bar(commands, root, r, name, energy, colours, StockBar::Energy(r.w));
        readouts::at(commands, root, r, single.id, Readout::Energy);
    }
    // Crew: label bar, label, value and the dot.
    if let Some((now, max, ratio)) = extra.crew {
        pic(commands, "infoSingleCrewTextBackground", "infoSingleCrewTextBackgroundArea");
        let crew_colour = colour("infoSingleCrewTextColor");
        // UI-48: the label on its bar, a string-table key (`GUI_SD_TEXT_CREW_LABEL` in stock).
        if let (Some(key), Some(r)) = (layout.name("infoSingleCrewTextLabel"), layout.at(origin, "infoSingleCrewTextLabelArea")) {
            let label = strings.map(|s| s.game_text(key)).filter(|t| *t != key).unwrap_or("CREW").to_owned();
            // Centred both ways in its cfg rectangle, which clears the dot's socket (measured on
            // the original, two race HUDs at one window size).
            readout(commands, root, r, label, crew_colour, theme.micro_size, None);
            readouts::at(commands, root, r, single.id, Readout::Crew);
        }
        if let Some(r) = layout.at(origin, "infoSingleCrewTextInformationArea") {
            // The compatibility renderer keeps the live crew amount green.
            let entity = text(commands, root, r, crew_readout(now, max), Color::srgb(0.0, 1.0, 0.0), theme.micro_size, None);
            commands.entity(entity).insert(CrewText);
            readouts::at(commands, root, r, single.id, Readout::Crew);
        }
        if let (Some(name), Some(r)) = (layout.name("infoSingleCrewDot"), layout.at(origin, "infoSingleCrewDotArea")) {
            let colour = style.color(&extra.race, Some(ratio));
            commands.entity(root).with_child((node(r), readouts::bind(single.id, Readout::Crew), GuiImage::new(name).with_color(colour)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crew_readout_shows_now_and_max() {
        assert_eq!(crew_readout(7, 12), "7/12");
        assert_eq!(crew_readout(0, 0), "0/0");
    }
}
