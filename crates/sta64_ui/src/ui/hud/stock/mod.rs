//! CFG/SPR presentation of the shared HUD actions. No simulation policy lives here.
pub(crate) mod a1;
pub mod buttons;
pub(in crate::ui::hud) mod commands;
pub(in crate::ui::hud) mod drift;
mod info;
pub(super) mod shield_ring;
pub(super) mod shield_values;
mod fire_arc_preview;
pub(super) use fire_arc_preview::draw as draw_fire_arcs;
pub(super) mod range_rings;
mod selection_readouts;
pub(super) use selection_readouts::update as update_selection_readouts;
pub(super) use selection_readouts::update_race_icon;
pub(super) use window::apply_switch as apply_cinematic_switch;
pub use window::has_switch as has_cinematic_switch;
pub(super) use info::update_backdrop_fallback;
pub(super) use info::tint_ammunition;
pub(super) use info::{magazine_caption, NO_RESOURCE, resource_colour, text as info_text};
mod weapon_icons;
pub(super) mod avatar_box;
mod effect_bar;
pub(super) use effect_bar::update as update_effect_bar;
pub(super) use effect_bar::update_visibility as update_effect_bar_visibility;
pub(super) use weapon_icons::update_visibility as update_weapon_icon_visibility;
pub(super) use weapon_icons::update_tint as update_weapon_icon_tint;
mod orders;
pub(in crate::ui::hud) mod palette;
pub(super) mod infobar;
pub mod layout;
pub(in crate::ui) mod tooltip_text;
pub(crate) mod toggles;
mod window;

use super::commands::rules::{LitWhen, MergedLists};
use super::layout::R;
use super::{
    HudConfig, HudFeed, HudState,
    model::{self, Act, Button, Info, Look, Page, TargetMode},
    panels::{GridCell, HudBody, HudRoot},
};
use crate::ui::{notices::Tooltip, theme::{ButtonClicked, Theme}};
use crate::render::{
    gui_sprites::{GuiActive, GuiButton, GuiButtonColors, GuiButtonLabel},
    sprite_font::{SpriteTextStyle, sprite_text_styled}, stock_font::{StockCanvas, StockTextCanvas},
};
use crate::shared::{ui_profile::UiProfile, widgets::{UiButton, WidgetState}};
use crate::shared::mounted::Mounted;
use bevy::{picking::Pickable, prelude::*};
use commands::{NativeCommand, NativeCommands};
use layout::{PaletteLayout, StockLayout};
use palette::metadata;
pub(in crate::ui::hud) use palette::{buttons, place_buttons};
#[cfg(test)]
use palette::{OPENER_AI, OPENER_BUILD, OPENER_FORMATIONS, OPENER_ORDERS, PALETTE_WIDTH, fixed_opener, menu_opener_key};
use sta_content::{ButtonSlots, GuiLayout};

#[derive(Component)]
pub(super) struct StockBody;
#[derive(Component)]
pub(super) struct StockInfo;
#[derive(Component)]
pub(super) struct StockInfoBar;
#[derive(Component)]
pub(super) struct StockGrid;
#[derive(Component)]
pub(super) struct StockNav(i32);

#[derive(Resource, Default)]
pub(super) struct StockState {
    pub layout: Option<StockLayout>,
    pub solid: Vec<R>,
    cfg: Option<GuiLayout>,
    profile: Option<UiProfile>,
    native: NativeCommands,
    info_style: infobar::InfoStyle,
    info: Option<Info>,
    /// Armada I: the `game_cfg.h` slot map and the extra info values drawn (UI-19).
    slots: Option<ButtonSlots>,
    a1_shape: Vec<a1::info::Shape>,
    a1_networked: bool,
    grid: Vec<Button>,
    module_grid: Vec<([i32; 4], Button)>,
    page: Page,
    build_page: usize,
    loaded: bool,
    /// The mounted rules switch the cinematic window off ([`window::allowed`]).
    window_off: bool,
    /// The body was built with the Armada II window left out, for that reason or by the interface key.
    window_hidden: bool,
}

pub(super) fn enabled(profile: Option<&UiProfile>, config: &HudConfig) -> bool {
    profile.is_some_and(|p| p.is_stock()) && config.gui.is_some()
}

/// The separate resource panels of a GUI cfg without `resourcePanelArea` (prefix, readout id,
/// hide flag): dilithium 2, crew 0, officers 1.
pub(super) const SEPARATE_RESOURCES: [(&str, usize, &str); 3] =
    [("dilithium", 2, "noDilithium"), ("crew", 0, "noCrew"), ("officer", 1, "noOfficers")];

/// True when the cfg authors no `resourcePanelArea` key at all (a zero rectangle still counts
/// as authored and hides the strip).
pub(super) fn separate_resources(layout: &StockLayout) -> bool {
    layout.raw_rect("resourcePanelArea").is_none()
}

/// The resource strip's visible panels: the single one, or the separate ones.
pub(super) fn resource_panels(layout: &StockLayout) -> Vec<R> {
    if separate_resources(layout) {
        SEPARATE_RESOURCES.iter().filter_map(|(prefix, ..)| layout.panel(prefix)).collect()
    } else {
        layout.panel("resource").into_iter().collect()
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

/// Reuse the stock info panel's five authored wireframe layers for queue jobs.
pub(super) fn queue_wireframe(commands: &mut Commands, root: Entity, r: R, model: &str) {
    info::wireframe_layers(commands, root, r, model);
}

fn visible_cells(p: &PaletteLayout, hud: R) -> Vec<R> {
    let screen = Vec2::new(hud.right(), hud.bottom());
    // Iterate screen-derived bounds, not arbitrary mod dimensions.
    let cols = p
        .columns
        .min(((screen.x / p.cell.x.max(1.0)).ceil() as usize).saturating_add(1));
    let rows = p
        .rows
        .min(((screen.y / p.cell.y.max(1.0)).ceil() as usize).saturating_add(1));
    (0..rows)
        .flat_map(|row| (0..cols).map(move |col| p.cell_rect(col, row)))
        .filter(|r| r.x >= hud.x && r.y >= hud.y && r.right() <= screen.x + 0.5 && r.bottom() <= screen.y + 0.5)
        .collect()
}

/// The tint palette of a grid button: the shared button ODF's state colours, the same for every command, build item
/// and special weapon (one global set in every game, read from the executables, static). A state the file does not
/// colour keeps STA64's tint.
fn button_colors(native: &NativeCommands) -> GuiButtonColors {
    let mut colors = GuiButtonColors::default();
    let shared = &native.button_colors;
    colors.normal = shared.normal.unwrap_or(colors.normal);
    colors.hovered = shared.hovered.unwrap_or(colors.hovered);
    colors.pressed = shared.pressed.unwrap_or(colors.pressed);
    colors.disabled = shared.disabled.unwrap_or(colors.disabled);
    colors.active = shared.active.unwrap_or(colors.active);
    colors
}

/// Whether a special's button is lit: its units have it on ([`super::commands::special_on`]: a switch such as a
/// yard's repeat build, a toggled point defence, a channelled special), or its weapon starts toggled on
/// (`isToggledOn`, #2021). Stock Armada II needs every unit, the others any. In the Armada II family the craft a press
/// may order count, ready or not ([`super::commands::special_giver_members`]).
pub(in crate::ui::hud) fn special_lit(feed: &HudFeed, key: u8) -> bool {
    let rules = MergedLists::of_feed(feed);
    let members = if rules.is_some() {
        super::commands::palette_specials(feed).into_iter().find(|s| s.key == key)
            .map(|s| super::commands::special_giver_members(feed, &s)).unwrap_or_default()
    } else {
        super::commands::special_members(feed, key)
    };
    let on = |&(id, slot): &(sta_sim::EntityId, u8)| {
        // `isToggledOn` only lights the button (see below); the press does not read it.
        super::commands::special_on(feed, id, slot) || starts_toggled_on(feed, id, slot)
    };
    // Stock Armada II draws a button only some of whose givers have the weapon on like an enabled one, and lights
    // it when all of them have; the Fleet Operations hooks light it when any has (read from the executables and the
    // hooks, static).
    match rules.map(|rules| &rules.lit) {
        Some(LitWhen::AllOn) => !members.is_empty() && members.iter().all(on),
        Some(LitWhen::AnyOn) | None => members.iter().any(on),
    }
}

/// The Fleet Operations hooks copy `isToggledOn` into the weapon's toggle state as they build it. In the hooks the
/// state only lights the button: the weapon does not act on it, and nothing turns it off later (read from the
/// hooks, static), so STA64 keeps no toggle state for those weapons and the start state stays.
fn starts_toggled_on(feed: &HudFeed, id: sta_sim::EntityId, slot: u8) -> bool {
    let Some(db) = feed.content.as_deref() else { return false };
    feed.view.unit(id).and_then(|u| db.unit(u.def)).and_then(|d| sta_sim::specials::specials_indexed_in_view(db, d, &feed.view, id).nth(usize::from(slot)))
        .is_some_and(|(_, _, w)| w.starts_toggled_on)
}

/// The text of a palette button for which the content brings no picture (#2354).
#[derive(Component)]
pub(super) struct CellCaption;

/// Sprite fonts, mixed scripts and the TTF fallback have different line
/// heights. Fit the measured block, including wrapping, rather than counting
/// characters. Both nodes use physical pixels before transforms. Clipping
/// only the caption box protects the first layout without cropping button art.
pub(super) fn fit_cell_captions(
    mut labels: Query<(Ref<ComputedNode>, &ChildOf, &mut UiTransform), With<CellCaption>>,
    boxes: Query<Ref<ComputedNode>>,
) {
    for (run, parent, mut transform) in &mut labels {
        let Ok(area) = boxes.get(parent.parent()) else { continue };
        if !run.is_changed() && !area.is_changed() { continue; }
        let size = run.size();
        if size.min_element() <= 0.0 || area.size().min_element() <= 0.0 { continue; }
        let scale = (area.size() / size).min_element().min(1.0);
        let fit = Vec2::splat(scale);
        if transform.scale != fit { transform.scale = fit; }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_button(
    commands: &mut Commands,
    parent: Entity,
    theme: &Theme,
    rect: R,
    b: &Button,
    native: &NativeCommands,
    hud: &HudState,
    feed: Option<&HudFeed>,
    border: Option<&str>,
) {
    let state = if b.look == Look::Locked {
        WidgetState::Disabled
    } else {
        WidgetState::Normal
    };
    let colors = button_colors(native);
    let active = matches!(b.act, Act::Target(mode) if hud.targeting == Some(mode))
        || b.act == Act::Target(TargetMode::Transport) && feed.is_some_and(|f| super::commands::rail_transport(f).lit);
    let mut tip = Tooltip::new(b.tip.clone());
    if let Some(v) = &b.verbose {
        tip = tip.verbose(v.clone());
    }
    // The Armada II stock look composes a build item from its definition's keys and costs, and fills a
    // command's hotkey slot with the key bound for it where STA64 has a binding (interim: Stop only).
    match &b.act {
        Act::Build { what, .. } => {
            if let Some(parts) = feed.and_then(|f| model::build_tip_parts(f, *what, &b.requirements)) {
                tip = tip.stock_build(parts);
            }
        }
        Act::Stop => tip = tip.bound_to(crate::shared::keys::Action::Stop),
        act => tip.stock = feed.and_then(|f| model::special_tip(f, act)),
    }
    let button = commands.spawn((
        GridCell(b.act.clone()),
        UiButton,
        state,
        colors,
        crate::ui::hud::button_face::StandardFace,
        crate::render::gui_sprites::RechargeFill::default(),
        GuiActive(active),
        tip,
        GuiButton {
            names: b.sprite_names.clone(),
            keep_label: b.keep_label,
        },
        Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..node(rect)
        },
        BackgroundColor(theme.button),
        ChildOf(parent),
        children![(
            GuiButtonLabel,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                overflow: Overflow::clip(),
                ..default()
            },
            children![(
                CellCaption,
                sprite_text_styled(
                    b.label.clone(),
                    (rect.h * 0.22).clamp(18.0, 22.0),
                    theme.text,
                    SpriteTextStyle::default().centered().centered_in_box().wrapped(rect.w).stock_fallback(),
                ),
            )],
        )],
    )).id();
    if b.label.is_empty() {
        commands.entity(button).insert(crate::render::gui_sprites::BlankWithoutArt);
    }
    if let Some(name) = border {
        crate::ui::hud::button_border::attach(commands, button, name);
    }
    // A trade command's exchange rate and a recycle command's return, each in white, in the Default font, centred
    // across the button and bottom-aligned a few pixels above its lower edge (read from the executable, static).
    let record = metadata(native, &b.act);
    let labels = record.and_then(NativeCommand::trade_label).into_iter()
        .chain(record.zip(feed).and_then(|(record, feed)| recycle_label(feed, record)));
    for label in labels {
        commands.spawn((
            rate_label_node(),
            Pickable::IGNORE,
            ChildOf(button),
            children![sprite_text_styled(label, (rect.h * 0.22).clamp(18.0, 22.0), Color::WHITE, SpriteTextStyle::default().stock_label().centered())],
        ));
    }
}

/// How far above the button's lower edge a rate label's text box ends, in HUD pixels (read from the executable,
/// static).
const RATE_LABEL_LIFT: f32 = 4.0;

/// The box of a trade or recycle label: the button's width, its text centred, its foot [`RATE_LABEL_LIFT`] above the
/// button's lower edge.
fn rate_label_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(0.0),
        right: Val::Px(0.0),
        bottom: Val::Px(RATE_LABEL_LIFT),
        justify_content: JustifyContent::Center,
        ..default()
    }
}

/// A recycle command's label: the whole percentage a recycle returns, `100 / recycleExchangeRate` rounded, taken from
/// the first selected own recycling station (read from the executable, static). `None` for other commands and when
/// no such station is selected.
fn recycle_label(feed: &HudFeed, record: &NativeCommand) -> Option<String> {
    if !matches!(orders::Kind::read(record), Some(orders::Kind::Recycle(_))) {
        return None;
    }
    let rate = feed.selected_units().into_iter()
        .filter(|u| u.owner == feed.player && u.hull[0] > sta_sim::Fixed::ZERO && !u.flags.contains(sta_sim::view::UnitFlags::DYING))
        .find_map(|u| feed.def(u).and_then(|def| def.repair.recycle_exchange_rate))?;
    Some(((100.0 / f64::from(rate.to_f32())) + 0.5).floor().to_string())
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn refresh(
    mut commands: Commands,
    config: Res<HudConfig>,
    profile: Option<Res<UiProfile>>,
    theme: Res<Theme>,
    feed: Res<HudFeed>,
    mut hud: ResMut<HudState>,
    mounted: Option<Res<Mounted>>,
    strings: Option<Res<crate::shared::i18n::Strings>>,
    (action, more, net, networked, hidden): (
        Option<Res<crate::render::action_camera::ActionView>>,
        Res<buttons::ShowMore>,
        Option<Res<crate::shared::run::NetGameRunning>>,
        Option<Res<crate::ui::ingame_menu::NetworkedMatch>>,
        Option<Res<crate::input::view_keys::HudHidden>>,
    ),
    roots: Query<Entity, With<HudRoot>>,
    bodies: Query<Entity, With<StockBody>>,
    legacy: Query<Entity, With<HudBody>>,
    infos: Query<Entity, With<StockInfo>>,
    info_bars: Query<Entity, With<StockInfoBar>>,
    grids: Query<Entity, With<StockGrid>>,
    mut state: ResMut<StockState>,
) {
    if !enabled(profile.as_deref(), &config) {
        for entity in &bodies {
            commands.entity(entity).despawn();
        }
        if state.cfg.is_some() {
            commands.insert_resource(crate::render::overlays::GaugeStyle::default());
            commands.insert_resource(crate::render::overlays::SystemIconStyle::default());
            commands.insert_resource(StockTextCanvas::default());
        }
        state.layout = None;
        state.loaded = false;
        state.solid.clear();
        state.cfg = None;
        state.info = None;
        state.grid.clear();
        if matches!(hud.page, Page::Native(_)) {
            hud.page = Page::Top;
        }
        return;
    }
    let Ok(root) = roots.single() else { return };
    for entity in &legacy {
        commands.entity(entity).despawn();
    }
    let mount_changed = mounted.as_ref().is_some_and(|m| m.is_changed());
    if !state.loaded || mount_changed {
        state.info_style = mounted.as_ref().map_or_else(infobar::InfoStyle::default, |m| infobar::InfoStyle::load(&m.0));
        state.native = mounted
            .as_ref()
            .map_or_else(NativeCommands::default, |m| NativeCommands::load(&m.0));
        state.window_off = mounted.as_ref().is_some_and(|m| !window::allowed(&m.0));
        state.loaded = true;
    }
    if mount_changed {
        state.slots = None;
    }
    let a1 = a1::is_a1(profile.as_deref());
    if a1 && state.slots.is_none() && let Some(m) = mounted.as_ref() {
        // The inherited A2/FO header of an A1Compat mod can omit Armada I's keys.
        let loaded = if sta_content::profile::a1_compat(&m.0) {
            ButtonSlots::load_a1_compat(&m.0)
        } else {
            ButtonSlots::load(&m.0)
        };
        state.slots = Some(match loaded {
            Ok((slots, warnings)) => {
                for w in &warnings {
                    warn!("hud: {}: {}", w.file, w.message);
                }
                slots
            }
            Err(error) => {
                warn!("hud: game_cfg.h: {error}");
                ButtonSlots::default()
            }
        });
    }
    let a1_networked = a1 && (net.is_some() || networked.is_some());
    if a1 && !a1_networked && matches!(hud.page, Page::Communications(_)) {
        hud.page = Page::Top;
    }
    let fo_hook = feed.content.as_deref().is_some_and(|db| db.profile().has_fo_hook());
    let window_hidden = fo_hook && state.window_off || hidden.is_some_and(|hidden| hidden.window());
    let changed = (config.is_changed() && state.cfg.as_ref() != config.gui.as_ref())
        || state.profile != profile.as_deref().copied()
        || state.a1_networked != a1_networked
        || state.window_hidden != window_hidden
        || state
            .layout
            .as_ref()
            .is_none_or(|l| (l.screen.x - super::layout::SCREEN_H * config.aspect).abs() > 0.1 || l.fit != config.fit)
        || theme.is_changed()
        || mount_changed;
    let replaced = changed || bodies.is_empty();
    let body = if replaced {
        for entity in &bodies {
            commands.entity(entity).despawn();
        }
        state.cfg = config.gui.clone();
        state.profile = profile.as_deref().copied();
        state.a1_networked = a1_networked;
        state.window_hidden = window_hidden;
        state.layout = config
            .gui
            .as_ref()
            .map(|cfg| StockLayout::for_aspect_fit(cfg, config.aspect, config.fit)
                .with_info_profile(profile.as_deref().copied().unwrap_or_default()));
        commands.insert_resource(StockTextCanvas(state.layout.as_ref().map(|l| StockCanvas {
            hud: Vec2::new(l.hud.w, l.hud.h),
            window: l.screen,
            sheet: state.cfg.as_ref().map_or(crate::render::stock_font::STOCK_SPACE, |cfg| Vec2::new(cfg.canvas.0.max(1) as f32, cfg.canvas.1.max(1) as f32)),
            fit: l.fit,
        })));
        let gauge = |key| state.layout.as_ref().and_then(|layout| layout.number(key));
        let authored = (gauge("selectionGaugeHeight"), gauge("selectionGaugeGap"));
        commands.insert_resource(match (authored, state.layout.as_ref(), state.cfg.as_ref()) {
            ((None, None), Some(layout), Some(cfg)) if profile.as_deref() == Some(&UiProfile::FleetOps) => {
                crate::render::overlays::GaugeStyle::fleet_ops(layout.screen.y / cfg.canvas.1.max(1) as f32)
            }
            ((height, gap), ..) => crate::render::overlays::GaugeStyle::from_cfg(height, gap),
        });
        let icon_rect = |n: usize| state.layout.as_ref()?.raw_rect(&format!("selectSystem_{n}"))
            .map(|r| Rect::new(r.x as f32, r.y as f32, (r.x + r.w) as f32, (r.y + r.h) as f32));
        let icon_colour = |key| state.layout.as_ref()?.colour(key);
        commands.insert_resource(crate::render::overlays::SystemIconStyle::from_cfg(
            state.layout.as_ref().and_then(|layout| layout.name("selectSystem")),
            std::array::from_fn(icon_rect),
            icon_colour("systemIconCriticalColor"),
            icon_colour("systemIconDisabledColor"),
        ));
        state.info = None;
        state.grid.clear();
        commands
            .spawn((
                StockBody,
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                ChildOf(root),
            ))
            .id()
    } else {
        bodies.single().unwrap()
    };
    let layout = state.layout.take().unwrap();
    if a1 && replaced {
        a1::spawn_frames(&mut commands, body, &layout);
        a1::action::spawn(&mut commands, body, &layout, &theme, strings.as_deref(), action.as_deref(), a1_networked);
    }
    if !a1 && replaced {
        buttons::spawn(&mut commands, body, &layout, &theme, more.0, fo_hook);
        // #1073: the cinematic window, when the mounted layout declares one (nothing otherwise).
        if !window_hidden {
            window::spawn_a2(&mut commands, body, &layout, action.as_deref());
        }
    }
    let now = model::info(&feed);
    let variant = layout.info_variant(&now);
    let a1_shape = if a1 { a1::info::shapes(&feed, &state.info_style) } else { Vec::new() };
    let structural = state
        .info
        .as_ref()
        .is_none_or(|old| !super::panels::same_info(old, &now))
        || state.a1_shape != a1_shape;
    if structural {
        if !replaced {
            for entity in &infos {
                commands.entity(entity).despawn();
            }
            for entity in &info_bars {
                commands.entity(entity).despawn();
            }
        }
        let parent = commands
            .spawn((StockInfo, Pickable::IGNORE, Node::default(), ChildOf(body)))
            .id();
        let bar = commands.spawn((StockInfoBar, Pickable::IGNORE, Node::default(), ChildOf(body))).id();
        if a1 {
            a1::info::spawn(&mut commands, parent, &layout, &feed, &theme, &state.info_style, strings.as_deref());
        } else {
            info::spawn(&mut commands, parent, &layout, &feed, &theme, &now, variant);
            infobar::spawn(&mut commands, bar, &layout, &theme, variant);
        }
    }
    state.info = Some(now.clone());
    state.a1_shape = a1_shape;
    if a1 {
        let settled = a1::control::settle_page(&feed, hud.page);
        if settled != hud.page {
            hud.page = settled;
        }
    }
    let mut next = if a1 {
        state.slots.as_ref().map_or_else(Vec::new, |slots| a1::control::buttons(&feed, hud.page, slots, strings.as_deref()))
    } else {
        buttons(&feed, hud.page, &state.native)
    };
    if a1 {
        // The speed rail is on every page: the transport button is not a control slot.
        next.extend(a1::speed::buttons(&feed, strings.as_deref()));
    }
    if !a1 && matches!(hud.page, Page::Native(_)) && next.iter().all(|b| b.act == Act::Back) {
        hud.page = Page::Top;
        next = buttons(&feed, hud.page, &state.native);
    }
    let module_state = match hud.page {
        Page::Modules(page) if !a1 => model::module_yard::authored_buttons(&feed, page),
        _ => Vec::new(),
    };
    if a1 {
        // Armada I keeps its buttons trading places; the Armada II family's panels drift ([`drift`]).
        model::scramble_buttons(&feed, &mut next);
    }
    if state.page != hud.page {
        state.build_page = 0;
    }
    // Active-state changes patch the existing GuiActive components below.
    let rebuild = changed || structural || state.page != hud.page || state.grid != next
        || state.module_grid != module_state || grids.is_empty();
    let module_rect = |[x, y, w, h]: [i32; 4]| {
        R::new(layout.hud.x + x as f32 * layout.scale_x, layout.hud.y + y as f32 * layout.scale,
            w as f32 * layout.scale_x, h as f32 * layout.scale)
    };
    state.solid = resource_panels(&layout);
    state.solid.extend(layout.panel("minimap"));
    if !a1 {
        state.solid.extend(layout.info_area(variant));
        state.solid.extend(infobar::solid(&layout, variant));
        // The window's art takes the pointer like the other panels (none when the layout or the rules switch it off).
        state.solid.extend(layout.panel("cinematic").filter(|_| !window_hidden));
        // The button group is placed like every other panel; its solid rectangles come from the same rect.
        state.solid.extend(buttons::solid(&layout, more.0, profile.as_deref().copied()));
    }
    if a1 {
        if rebuild {
            if !replaced {
                for entity in &grids {
                    commands.entity(entity).despawn();
                }
            }
            let parent = commands.spawn((StockGrid, Pickable::IGNORE, Node::default(), ChildOf(body))).id();
            a1::control::spawn_grid(&mut commands, parent, &theme, &layout, &next, &state, &hud, &feed);
        }
        state.solid.extend(a1::solid(&layout));
    } else if let Some(palette) = layout.palette() {
        let cells = visible_cells(&palette, layout.hud);
        let capacity = cells.len();
        let holes = if hud.page == Page::Build { model::build_holes_of(&feed) } else { Vec::new() };
        let place = place_buttons(&next, capacity, state.build_page, &holes);
        state.build_page = place.page;
        let (paged, pages) = (place.paged, place.pages);
        let shown = place.shown;
        state.solid.extend(module_state.iter().map(|(rect, _)| module_rect(*rect)));
        state.solid.extend(shown.iter().map(|(i, _)| cells[*i]));
        if paged {
            state.solid.extend_from_slice(&cells[capacity - 2..]);
        }
        if rebuild {
            if !replaced {
                for entity in &grids {
                    commands.entity(entity).despawn();
                }
            }
            let parent = commands
                .spawn((StockGrid, Pickable::IGNORE, Node::default(), ChildOf(body)))
                .id();
            for (index, button) in &shown {
                spawn_button(
                    &mut commands,
                    parent,
                    &theme,
                    cells[*index],
                    button,
                    &state.native,
                    &hud,
                    Some(&feed),
                    // The Armada II family's command and build buttons have no border picture (read from the
                    // executable, static).
                    None,
                );
            }
            for (rect, button) in &module_state {
                spawn_button(&mut commands, parent, &theme, module_rect(*rect), button, &state.native, &hud, Some(&feed), None);
            }
            if paged {
                for (index, delta, label) in [(capacity - 2, -1, "PREV"), (capacity - 1, 1, "NEXT")] {
                    commands.spawn((
                        StockNav(delta),
                        UiButton,
                        if (delta < 0 && state.build_page == 0) || (delta > 0 && state.build_page + 1 == pages) {
                            WidgetState::Disabled
                        } else {
                            WidgetState::Normal
                        },
                        node(cells[index]),
                        BackgroundColor(theme.button),
                        ChildOf(parent),
                        children![(
                            // Where the TTF label sat before: top left, unwrapped.
                            sprite_text_styled(label, 18.0, theme.text, SpriteTextStyle::default().stock_fallback()),
                        )],
                    ));
                }
            }
        }
    }
    // A sheet rectangle may start left of the canvas (FO's minimap panel at x = -1): the
    // pointer-solid part never reaches into the margin, which belongs to the world. The art
    // is not clipped.
    let hud_rect = layout.hud;
    for r in &mut state.solid {
        let (left, right) = (r.x.max(hud_rect.x), r.right().min(hud_rect.right()));
        *r = R::new(left, r.y, (right - left).max(0.0), r.h);
    }
    state.solid.retain(|r| r.w > 0.0);
    state.grid = next;
    state.module_grid = module_state;
    state.page = hud.page;
    state.layout = Some(layout);
}

/// The Recrew button is lit while the toggle is on for every selected station it would act on (Armada II family: read
/// from the executable, static).
fn recrew_lit(view: &sta_sim::view::WorldView, stations: &[sta_sim::EntityId]) -> bool {
    !stations.is_empty() && stations.iter().all(|&id| view.is_recrewing(id))
}

pub(super) fn active(
    hud: Res<HudState>,
    feed: Res<HudFeed>,
    state: Res<StockState>,
    mut buttons: Query<(&GridCell, &mut GuiActive)>,
) {
    for (cell, mut active) in &mut buttons {
        let next = match &cell.0 {
            Act::NativeOrder(odf) => state.native.commands.get(odf)
                .and_then(|record| orders::Kind::read(record).map(|kind| kind.active(&feed, record)))
                .unwrap_or(false),
            Act::Target(TargetMode::Transport) => hud.targeting == Some(TargetMode::Transport) || super::commands::rail_transport(&feed).lit
                || toggles::transport_active(Some(&*state), &feed),
            Act::Target(mode) => hud.targeting == Some(*mode),
            Act::Recrew => recrew_lit(&feed.view, &super::commands::recrew_stations(&feed, &feed.own_selection())),
            // Lit when every selected unit that takes a level is at this one.
            Act::Alert(level) => {
                let units = super::commands::alert_units(&feed, &feed.own_selection());
                !units.is_empty() && units.into_iter().all(|id| super::commands::alert_level(&feed, id) == *level)
            }
            // Pressed while every selected unit that mounts one counts down (read from the
            // executable, static).
            Act::SelfDestruct => {
                let units = super::commands::self_destruct_units(&feed);
                !units.is_empty() && units.into_iter().all(|(id, slot)| sta_sim::specials::a1_special_active(&feed.view, id, slot))
            }
            Act::RailSpecial(position) => a1::speed::special_active(&feed, *position),
            Act::Special(slot) if state.profile.is_some() => special_lit(&feed, *slot),
            _ => false,
        };
        if active.0 != next {
            active.0 = next;
        }
    }
}

impl StockState {
    pub(super) fn command(&self, feed: &HudFeed, odf: &str) -> Option<(sta_sim::command::CommandKind, Vec<sta_sim::EntityId>)> {
        let record = self.native.commands.get(odf)?;
        orders::Kind::read(record)?.command(feed, record)
    }
}

fn selected_feed(feed: &HudFeed, selected: Vec<sta_sim::EntityId>) -> HudFeed {
    HudFeed { selected, ..feed.clone() }
}

/// Apply the displayed command's ODF mask to its recipients at issue time.
pub(super) fn action_feed<'a>(state: Option<&StockState>, feed: &'a HudFeed, act: &Act) -> std::borrow::Cow<'a, HudFeed> {
    use std::borrow::Cow;
    let Some(meta) = toggles::palette(state).and_then(|state| metadata(&state.native, act)) else {
        return Cow::Borrowed(feed);
    };
    if meta.source.is_empty() && meta.source_not.is_empty() && !meta.source_any {
        return Cow::Borrowed(feed);
    }
    let mut selected: Vec<_> = feed.selected_units().into_iter()
        .filter(|u| u.owner == feed.player && orders::source_allowed(feed, meta, u))
        .map(|u| u.id)
        .collect();
    // The source flags only decide whether the command exists: one selected unit that has them is enough, and every
    // own selected craft then gets it (Armada II family; read from the executable, static). Done for the stop only:
    // the other commands still go to the units with the flags (`docs/todo/odf-stop-key-input-map.md`).
    if *act == Act::Stop && !selected.is_empty() && feed.content.as_deref().is_some_and(|db| db.profile().is_armada2()) {
        selected = feed.own_selection();
    }
    if selected == feed.selected { Cow::Borrowed(feed) } else { Cow::Owned(selected_feed(feed, selected)) }
}

/// Whether a command key pressed with the cursor over `target` (`None`: empty space) gives its order at once
/// rather than waiting for a click: when the install's command ODF for `act` passes `orders::executes_at_once` for
/// every selected unit the command goes to. False without the stock HUD's command
/// data, where the key arms the pick as before.
pub(super) fn key_executes_at_once(state: Option<&StockState>, feed: &HudFeed, act: &Act, target: Option<sta_sim::EntityId>) -> bool {
    let Some(meta) = toggles::palette(state).and_then(|state| metadata(&state.native, act)) else {
        return false;
    };
    let target = target.and_then(|id| feed.view.unit(id));
    let units: Vec<_> = feed.selected_units().into_iter()
        .filter(|u| u.owner == feed.player && orders::source_allowed(feed, meta, u))
        .collect();
    !units.is_empty() && units.iter().all(|u| orders::executes_at_once(feed, meta, u, target))
}

pub(super) fn navigate(mut clicks: MessageReader<ButtonClicked>, nav: Query<&StockNav>, mut state: ResMut<StockState>, cheat: Option<Res<crate::shared::text_entry::CheatInput>>) {
    if cheat.is_some_and(|c| c.open || c.blocked_this_frame) {
        clicks.read().for_each(drop);
        return;
    }
    for ButtonClicked(entity) in clicks.read() {
        if let Ok(nav) = nav.get(*entity) {
            state.build_page = state.build_page.saturating_add_signed(nav.0 as isize);
            // Force only the palette to redraw on the next frame.
            state.grid.clear();
        }
    }
}

pub(super) use info::update as update_values;
pub(super) use info::update_hull_tints;
pub(super) use info::tint_resource_icons;
pub(super) use a1::info::update_tints as update_a1_tints;

#[cfg(test)]
mod gpu;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod palette_flags_tests;
#[cfg(test)]
mod toggle_tests;
#[cfg(test)]
mod cancel_capture_tests;
#[cfg(test)]
mod stop_key_tests;
#[cfg(test)]
mod build_key_tests;

#[cfg(test)]
mod recrew_tests {
    use std::sync::Arc;

    use sta_content::{ContentDb, UnitDef};
    use sta_sim::view::{UnitFlags, UnitView};
    use sta_sim::{EntityId, Fixed, PlayerId, Vec3, WorldView};

    use super::*;

    #[test]
    fn authored_recrew_menu_preserves_live_look_art_and_tooltips() {
        let db = Arc::new(ContentDb::builder().unit(UnitDef::new("station", "starbase")).build().unwrap());
        let unit = UnitView {
            id: EntityId(1), def: db.key("station").unwrap(), owner: PlayerId(1),
            pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
            crew: Some([Fixed::from_int(50), Fixed::from_int(100)]), energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        let mut feed = HudFeed {
            view: Arc::new(WorldView { units: vec![unit], ..Default::default() }),
            player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db), ..Default::default()
        };
        let mut native = NativeCommands::default();
        native.groups.push("orders".into());
        native.commands.insert("recrew".into(), NativeCommand {
            odf: "recrew.odf".into(), command: "RECREW".into(), button: "recrew".into(),
            preferred: Some([0, 1]), menu: Some("Orders".into()),
            source: Vec::new(), param: None,
            tooltip: Some("GUI_CP_RECREW_TOOLTIP".into()),
            verbose: Some("GUI_CP_RECREW_VTOOLTIP".into()),
            ..Default::default()
        });
        let root = buttons(&feed, Page::Top, &native);
        assert!(root.iter().any(|b| b.act == Act::OpenNativeMenu(0)));
        assert!(!root.iter().any(|b| b.act == Act::Recrew));
        let in_menu = buttons(&feed, Page::Native(0), &native);
        let recrew = in_menu.iter().find(|b| b.act == Act::Recrew).unwrap();
        assert_eq!(recrew.look, Look::Ready);
        assert_eq!(recrew.sprite_names, ["b_recrew", "recrew"]);
        assert_eq!(recrew.tip, "GUI_CP_RECREW_TOOLTIP");
        assert_eq!(recrew.verbose.as_deref(), Some("GUI_CP_RECREW_VTOOLTIP"));
        Arc::make_mut(&mut feed.view).units[0].crew = Some([Fixed::from_int(100); 2]);
        assert_eq!(buttons(&feed, Page::Native(0), &native).iter().find(|b| b.act == Act::Recrew).unwrap().look, Look::Locked);
    }
}

#[cfg(test)]
mod capture_tests {
    use super::*;
    use std::sync::Arc;
    use sta_sim::{EntityId, Fixed, PlayerId, Vec3, WorldView};
    use sta_sim::view::{UnitFlags, UnitView};

    /// Capture in the trade menu is reached as the menu is: through the opener, which needs a cargo ship or a trading
    /// station in the selection and a race that trades. A carrier alone has neither the opener nor a Capture button.
    #[test]
    fn authored_capture_stays_in_trade_menu_and_uses_localized_keys() {
        let mut carrier = sta_content::UnitDef::new("ui_carrier", "craft");
        carrier.transport.assault = true;
        let mut freight = sta_content::UnitDef::new("ui_freight", "cargo_ship");
        freight.trade_cargo_capacity = Some(Fixed::from_int(10));
        let db = Arc::new(sta_content::ContentDb::builder()
            .profile(sta_content::Profile::Fo4)
            .features(sta_content::Profile::Fo4.features())
            .unit(carrier).unit(freight).build().unwrap());
        let unit = UnitView {
            id: EntityId(1), def: db.key("ui_carrier").unwrap(), owner: PlayerId(1),
            pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
            crew: Some([Fixed::from_int(40), Fixed::from_int(50)]), energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        let hauler = UnitView { id: EntityId(2), def: db.key("ui_freight").unwrap(), ..unit.clone() };
        let mut view = WorldView { units: vec![unit, hauler], ..Default::default() };
        view.attrs.seats = vec![sta_sim::attrs::SeatView { player: PlayerId(1), race: Some("alphan".into()), ..Default::default() }];
        let mut feed = HudFeed {
            view: Arc::new(view),
            player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db.clone()), ..Default::default()
        };
        let mut native = NativeCommands::default();
        native.groups.push("trade".into());
        native.commands.insert("capture".into(), NativeCommand {
            odf: "capture.odf".into(), command: "TRANSPORT_ATTACK".into(), button: "capture".into(),
            preferred: Some([0, 10]), menu: Some("trade".into()),
            source: Vec::new(), param: None,
            tooltip: Some("GUI_CP_TRANSPORT_ATTACK_TOOLTIP".into()),
            verbose: Some("GUI_CP_TRANSPORT_ATTACK_VTOOLTIP".into()),
            ..Default::default()
        });
        let capture_or_menu = |b: &Button| matches!(b.act, Act::OpenNativeMenu(0) | Act::Target(TargetMode::TransportAttack));
        assert!(!buttons(&feed, Page::Top, &native).iter().any(capture_or_menu), "a carrier alone");
        feed.selected = vec![EntityId(1), EntityId(2)];
        let denied = db.rules().clone().with_trade_denied(vec!["alphan".into()]);
        let no_trade = HudFeed { content: Some(Arc::new((*db).clone().with_rules(denied))), ..feed.clone() };
        assert!(!buttons(&no_trade, Page::Top, &native).iter().any(capture_or_menu), "a race that cannot trade");
        let top = buttons(&feed, Page::Top, &native);
        assert!(top.iter().any(|b| b.act == Act::OpenNativeMenu(0)));
        assert!(!top.iter().any(|b| b.act == Act::Target(TargetMode::TransportAttack)));
        for page in [Page::Build, Page::Formations] {
            assert!(!buttons(&feed, page, &native).iter().any(|b| b.act == Act::Target(TargetMode::TransportAttack)));
        }
        let trade = buttons(&feed, Page::Native(0), &native);
        let capture = trade.iter().find(|b| b.act == Act::Target(TargetMode::TransportAttack)).unwrap();
        assert_eq!(capture.sprite_names, ["b_capture", "capture"]);
        assert_eq!(capture.tip, "GUI_CP_TRANSPORT_ATTACK_TOOLTIP");
        assert_eq!(capture.verbose.as_deref(), Some("GUI_CP_TRANSPORT_ATTACK_VTOOLTIP"));
        native.commands.clear();
        assert!(!buttons(&feed, Page::Top, &native).iter().any(|b| b.act == Act::Target(TargetMode::TransportAttack)));
    }

    /// The mod family's stock HUD (Fleet Operations) takes the stock palette's menu button rules of the Armada II
    /// frames (INTERIM, not measured for that profile; a later measurement changes this deliberately): builder + evolve
    /// shows one menu button, Evolve.
    #[test]
    fn the_mod_familys_stock_palette_follows_the_stock_menu_button_rules_interim() {
        let mut def = sta_content::UnitDef::new("ui_menu", "station");
        def.build.list = vec![sta_content::DefRef::new("ui_menu")];
        def.raw = Arc::new(sta_odf::resolve("ui_menu", &mut |_| Some("builder_facility = 1\nevolve = 1\n".to_owned())).unwrap());
        let db = Arc::new(sta_content::ContentDb::builder()
            .profile(sta_content::Profile::Fo4)
            .features(sta_content::Profile::Fo4.features())
            .unit(def).build().unwrap());
        let unit = UnitView {
            id: EntityId(1), def: db.key("ui_menu").unwrap(), owner: PlayerId(1),
            pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
            crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        let feed = HudFeed {
            view: Arc::new(WorldView { units: vec![unit], ..Default::default() }),
            player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db), ..Default::default()
        };
        let openers: Vec<_> = buttons(&feed, Page::Top, &NativeCommands::default()).into_iter().filter(|b| b.act == Act::OpenBuild).map(|b| b.sprite_names).collect();
        assert_eq!(openers, [vec!["b_evolve".to_string()]]);
    }
}
