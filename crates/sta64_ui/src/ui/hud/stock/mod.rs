//! CFG/SPR presentation of the shared HUD actions. No simulation policy lives here.
pub(in crate::ui::hud) mod a1;
pub mod buttons;
pub(in crate::ui::hud) mod commands;
pub(in crate::ui::hud) mod drift;
mod info;
pub(super) mod shield_ring;
mod fire_arc_preview;
pub(super) use fire_arc_preview::draw as draw_fire_arcs;
pub(super) mod range_rings;
mod selection_readouts;
pub(super) use selection_readouts::update as update_selection_readouts;
pub(super) use selection_readouts::update_race_icon;
pub(super) use window::apply_switch as apply_cinematic_switch;
pub(super) use info::update_backdrop_fallback;
pub(super) use info::tint_ammunition;
pub(super) use info::{magazine_caption, NO_RESOURCE, resource_colour, text as info_text};
mod weapon_icons;
mod effect_bar;
pub(super) use effect_bar::update as update_effect_bar;
pub(super) use effect_bar::update_visibility as update_effect_bar_visibility;
pub(super) use weapon_icons::update_visibility as update_weapon_icon_visibility;
pub(super) use weapon_icons::update_tint as update_weapon_icon_tint;
mod orders;
pub(super) mod infobar;
pub mod layout;
pub(in crate::ui) mod tooltip_text;
pub(crate) mod toggles;
mod window;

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

fn metadata<'a>(native: &'a NativeCommands, act: &Act) -> Option<&'a NativeCommand> {
    if let Act::NativeFormation(odf) | Act::NativeOrder(odf) = act {
        return native.commands.get(odf);
    }
    let (stem, code) = command_of(act)?;
    native.get(code).or_else(|| native.get(stem))
}

/// The stock command file stem and `commandName` a shared HUD action takes its command ODF from; `None` for an action
/// that has no command ODF (a build item, a special weapon, a page button).
fn command_of(act: &Act) -> Option<(&'static str, &'static str)> {
    Some(match act {
        Act::Target(TargetMode::Move) => ("move", "GO"),
        Act::Target(TargetMode::Attack) => ("attack", "ATTACK"),
        Act::Target(TargetMode::Guard) => ("guard", "GUARD"),
        Act::Target(TargetMode::Patrol) => ("patrol", "PATROL"),
        Act::Target(TargetMode::Mine) => ("harvest", "MINE"),
        Act::Target(TargetMode::Rally) => ("rally", "SET_RALLY_POINT"),
        Act::Target(TargetMode::Colonize) => ("colonize", "COLONIZE"),
        Act::Target(TargetMode::Transport) => ("transport", "TRANSPORT"),
        Act::Target(TargetMode::TransportAttack) => ("capture", "TRANSPORT_ATTACK"),
        Act::Target(TargetMode::Repair) => ("repair", "GET_REPAIR"),
        Act::Target(TargetMode::RepairOther) => ("repairOther", "REPAIR_OTHER"),
        Act::Target(TargetMode::Decommission) => ("decom", "DECOMMISSION"),
        Act::Target(TargetMode::TradeSource) => ("strade", "START_TRADE"),
        Act::Target(TargetMode::TradeDestination) => ("etrade", "END_TRADE"),
        Act::Order(model::UnitOrder::Repair) => ("repair", "GET_REPAIR"),
        Act::Order(model::UnitOrder::PriorityRepair) => ("superrepair", "GET_SUPER_REPAIR"),
        Act::Order(model::UnitOrder::Scout) => ("scout", "SCOUT"),
        Act::Order(model::UnitOrder::SearchAndDestroy) => ("sandd", "SEARCH_AND_DESTROY"),
        Act::Stop => ("stop", "STOP"),
        Act::Recrew => ("recrew", "RECREW"),
        Act::Cancel(_) | Act::CancelBuild => ("cancelbuild", "CANCEL_BUILD"),
        _ => return None,
    })
}

/// Sprite name, tooltip key and verbose key of a menu opener. The engine fixes them per menu type in code,
/// not from the menu's key: the same in every Armada II family profile (read from the executable, static).
/// The sprite art itself is config, looked up by that name in the install's GUI sprite tables.
fn opener_table(menu: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match menu.to_ascii_lowercase().as_str() {
        "orders" => ("b_order", "GUI_CP_ORDER_TOOLTIP", "GUI_CP_ORDER_VTOOLTIP"),
        "build" => ("b_build", "GUI_CP_BUILD_TOOLTIP", "GUI_CP_BUILD_VTOOLTIP"),
        "research" => ("b_research", "GUI_CP_RESEARCH_TOOLTIP", "GUI_CP_RESEARCH_VTOOLTIP"),
        "evolve" => ("b_evolve", "GUI_CP_EVOLVE_TOOLTIP", "GUI_CP_EVOLVE_VTOOLTIP"),
        "trade" => ("b_trade", "GUI_CP_TRADE_MENU_TOOLTIP", "GUI_CP_TRADE_MENU_VTOOLTIP"),
        // The formations tooltip key has no `_TOOLTIP` suffix in the engine's table.
        "formations" => ("b_form", "GUI_CP_SET_FORMATION", "GUI_CP_SET_FORMATION_VTOOLTIP"),
        "ai" => ("b_aiMenu", "GUI_CP_AI_MENU_TOOLTIP", "GUI_CP_AI_MENU_VTOOLTIP"),
        _ => return None,
    })
}

fn menu_button(id: u32, name: &str) -> Button {
    let (sprite_names, tip, verbose) = match opener_table(name) {
        Some((sprite, tip, verbose)) => (vec![sprite.to_owned()], tip.to_owned(), Some(verbose.to_owned())),
        // A menu name the engine has no opener for: STA64's own guess (not measured).
        None => (vec![format!("b_{name}"), name.to_owned()], name.to_owned(), None),
    };
    Button {
        cell: 0,
        // The original draws nothing for an opener with a missing sprite, no face and no label; the cell stays and
        // can be clicked (`BlankWithoutArt`).
        label: if opener_table(name).is_some() { String::new() } else { name.to_uppercase() },
        act: Act::OpenNativeMenu(id),
        look: Look::Ready,
        tip,
        verbose,
        sprite_names,
        keep_label: false,
        requirements: Vec::new(),
    }
}

/// Native menus contain HUD actions with an explicit capability gate; ODF
/// metadata cannot bypass live Recrew eligibility.
pub(in crate::ui::hud) fn buttons(feed: &HudFeed, page: Page, native: &NativeCommands) -> Vec<Button> {
    let mut buttons = model::stock_grid(feed, page);
    if matches!(page, Page::Modules(_)) {
        return buttons;
    }
    let selected = feed.selected_units();
    // A shared action whose command the install's own list does not name has no button: the Armada II family loads
    // only the listed command ODFs (read from the executable, static). The stock lists leave out Move (a move is
    // the right-click order).
    buttons.retain(|b| native.listed.is_none() || command_of(&b.act).is_none() || metadata(native, &b.act).is_some());
    // The stock repair and decommission commands are immediate. A mod can
    // give either one a target, in which case it keeps the shared map picker.
    buttons.retain(|button| !matches!(button.act, Act::Target(TargetMode::Repair | TargetMode::Decommission))
        || metadata(native, &button.act).and_then(orders::Kind::read).is_none());
    // The stock HUD shows only what the original shows: TRANSPORT only where the install's command data
    // gives it a place (Armada I has none here: it puts it on its speed rail, `a1::speed`); the fallback
    // cell is for STA64's own layout.
    buttons.retain(|b| b.act != Act::Target(TargetMode::Transport) || metadata(native, &b.act).is_some_and(|m| m.preferred.is_some()));
    // Capture is an authored stock command in the trade palette. It has no LCARS
    // fallback cell: adding one would compete with the existing special slots.
    if matches!(page, Page::Top | Page::Native(_))
        && native.get("capture").is_some_and(|m| m.preferred.is_some() && m.command.eq_ignore_ascii_case("TRANSPORT_ATTACK"))
        && super::commands::shared(feed).transport_attack_ready
    {
        buttons.push(model::button(
            usize::MAX,
            &crate::shared::i18n::tr("Capture"),
            Act::Target(TargetMode::TransportAttack),
            &crate::shared::i18n::tooltip_key("Transport attack"),
        ));
    }
    if matches!(page, Page::Top | Page::Native(_)) {
        for mode in [TargetMode::Guard, TargetMode::Patrol, TargetMode::RepairOther] {
            let act = Act::Target(mode);
            if let Some(meta) = metadata(native, &act)
                && selected.iter().any(|u| super::target_user(feed, mode, u) && orders::source_allowed(feed, meta, u))
            {
                buttons.push(model::button(usize::MAX, &meta.button, act, &meta.button));
            }
        }
        if selected.iter().any(|unit| feed.cargo_ship(unit)) {
            for mode in [TargetMode::TradeSource, TargetMode::TradeDestination] {
                let act = Act::Target(mode);
                if let Some(meta) = metadata(native, &act).filter(|meta| meta.preferred.is_some()) {
                    buttons.push(model::button(usize::MAX, &meta.button, act, &meta.button));
                }
            }
        }
        for (odf, meta) in &native.commands {
            let Some(kind) = orders::Kind::read(meta) else { continue };
            if selected.iter().any(|u| kind.eligible(feed, meta, u)) {
                buttons.push(model::button(usize::MAX, &meta.button, Act::NativeOrder(odf.clone()), &meta.button));
            }
        }
    }
    // An authored formations opener uses Page::Native, but its SET_FORMATION
    // buttons still need the same mapping as the shared formations page.
    let native_formation_menu = match page {
        Page::Native(id) => native.menu_name(id).filter(|name| name.eq_ignore_ascii_case("formations")),
        _ => None,
    };
    let shared_formation_page = page == Page::Formations && buttons.iter().any(|b| matches!(b.act, Act::Formation(_)));
    let native_formation_page = native_formation_menu.is_some()
        && super::commands::shared(feed).move_order
        && feed.content.as_deref().is_none_or(|db| db.profile() != sta_content::Profile::Sta1Classic);
    if shared_formation_page || native_formation_page {
        let formations: Vec<_> = native
            .formations()
            .filter(|record| {
                native_formation_menu.is_none_or(|menu| {
                    record.menu.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(menu))
                        && selected.iter().any(|u| u.owner == feed.player && orders::source_allowed(feed, record, u))
                })
            })
            .collect();
        if !formations.is_empty() {
            buttons.retain(|b| !matches!(b.act, Act::Formation(_)));
            let content_formations = feed.content.as_deref().map(|db| db.formations());
            for (cell, record) in formations.into_iter().enumerate() {
                let stem = record.odf.trim_end_matches(".odf");
                // Stock SET_FORMATION command ODFs pass 1-based `param` (`m_formationID + 1`).
                // When no `.frm` file matches, `param == 3` and `param == 4` map to
                // `BuiltIn::X` and `BuiltIn::Sheet`.
                let mapped = content_formations.and_then(|fs| {
                    let param = record.param?;
                    if let Some(f) = param.checked_sub(1).and_then(|id| fs.by_id(id))
                        && let Some(kind) = f.id.and_then(sta_sim::group::content_formation_kind)
                    {
                        return Some((f.name.to_uppercase(), kind));
                    }
                    let built = match param {
                        3 => sta_content::BuiltIn::X,
                        4 => sta_content::BuiltIn::Sheet,
                        _ => return None,
                    };
                    let kind = sta_sim::group::built_in_formation_kind(built);
                    Some((stem.to_uppercase(), kind))
                });
                let (label, act, look) = match mapped {
                    Some((name, kind)) => (name, Act::Formation(kind), Look::Ready),
                    None => (stem.to_uppercase(), Act::NativeFormation(stem.to_owned()), Look::Locked),
                };
                buttons.push(Button {
                    cell,
                    label,
                    act,
                    look,
                    tip: record.tooltip.clone().unwrap_or_else(|| stem.to_owned()),
                    verbose: record.verbose.clone(),
                    sprite_names: record.formation_sprite_names(),
                    keep_label: false,
                    requirements: Vec::new(),
                });
            }
        }
    }
    let mut groups = Vec::new();
    buttons.retain(|button| {
        if matches!(page, Page::Build | Page::Formations)
            || native_formation_page && matches!(button.act, Act::Formation(_) | Act::NativeFormation(_))
        {
            return true;
        }
        let record = metadata(native, &button.act);
        if let Some(meta) = record
            && !matches!(button.act, Act::NativeOrder(_))
            && !selected.iter().any(|u| u.owner == feed.player && orders::source_allowed(feed, meta, u))
        {
            return false;
        }
        let group = record
            .and_then(|m| m.menu.as_deref())
            .filter(|m| !m.eq_ignore_ascii_case("normal"))
            .and_then(|m| native.menu_id(m));
        match page {
            Page::Native(id) => group == Some(id),
            _ => {
                if let Some(id) = group {
                    if !groups.contains(&id) {
                        groups.push(id);
                    }
                    false
                } else {
                    true
                }
            }
        }
    });
    // The orders, formations, AI and trade openers follow fixed rules of the engine, not the menu's contents.
    groups.retain(|&id| native.menu_name(id).and_then(|name| fixed_opener(feed, name)) != Some(false));
    if page == Page::Top {
        for (id, name) in native.groups.iter().enumerate() {
            let Ok(id) = u32::try_from(id) else { continue };
            if fixed_opener(feed, name) == Some(true) && !groups.contains(&id) {
                groups.push(id);
            }
        }
    }
    if !matches!(page, Page::Native(_)) {
        for id in groups {
            if let Some(name) = native.menu_name(id) {
                // The install's own formations menu is the one entry; the shared opener would add a second.
                if name.eq_ignore_ascii_case("formations") {
                    buttons.retain(|b| b.act != Act::OpenFormations);
                }
                buttons.push(menu_button(id, name));
            }
        }
    }
    for button in &mut buttons {
        if matches!(button.act, Act::OpenFormations | Act::OpenBuild) {
            button.label.clear();
        }
        let tooltip = match button.act {
            Act::OpenBuild if button.tip == "Build" => Some(("GUI_CP_BUILD_TOOLTIP", "GUI_CP_BUILD_VTOOLTIP")),
            Act::OpenFormations => opener_table("formations").map(|(_, tip, verbose)| (tip, verbose)),
            Act::Back => Some(("GUI_CP_BACK_TOOLTIP", "GUI_CP_BACK_VTOOLTIP")),
            _ => None,
        };
        if let Some((short, verbose)) = tooltip {
            button.tip = short.to_owned();
            button.verbose = Some(verbose.to_owned());
        }
        if let Some(meta) = metadata(native, &button.act) {
            button.sprite_names = if matches!(button.act, Act::NativeFormation(_)) {
                meta.formation_sprite_names()
            } else {
                meta.sprite_names()
            };
            if let Some(tip) = &meta.tooltip {
                button.tip = tip.clone();
            }
            if let Some(verbose) = &meta.verbose {
                button.verbose = Some(verbose.clone());
            }
        }
    }
    // The stock palette is a grid: a command sits at the cell its `preferredPosition` names, a menu opener at a
    // fixed cell (`menu_opener_key`), and the special weapons follow in special-list order. Empty cells are
    // compacted away (read from the executable, static; reproduces the stock Roots station and ship bars). The native command-type priority
    // (`command_rank`) only breaks ties between commands that share a cell.
    buttons.sort_by_key(|b| {
        if let Some(slot) = special_button_slot(feed, &b.act) {
            return (1, slot, 0, b.cell as i64);
        }
        let meta = metadata(native, &b.act);
        if meta.is_none()
            && let Some((row, col, tie)) = menu_opener_key(native, &b.act)
        {
            return (0, row, col, tie);
        }
        let rank = i64::from(meta.map_or(9, |m| command_rank(&m.command)));
        match meta.and_then(|m| m.preferred) {
            Some([col, row]) => (0, row as i64, col as i64, rank),
            None => (0, i64::MAX / 2, rank, b.cell as i64),
        }
    });
    // Back is navigation, so it follows every command in a native submenu.
    if matches!(page, Page::Native(_)) {
        buttons.push(Button {
            cell: usize::MAX,
            label: "BACK".into(),
            act: Act::Back,
            look: Look::Ready,
            tip: "GUI_CP_BACK_TOOLTIP".into(),
            verbose: Some("GUI_CP_BACK_VTOOLTIP".into()),
            sprite_names: vec!["b_back".into()],
            keep_label: false,
            requirements: Vec::new(),
        });
    }
    buttons
}

/// Whether the trade menu goes by the selected units and the player's race instead of its contents. Armada I has no
/// trade menu.
fn trade_menu_needs_a_trader(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Native => false,
    }
}

/// Whether the engine shows the opener of the menu `name` for the selection, by its fixed rule: the orders menu
/// when any selected unit has `ship` or `facility`, the formations menu when the first one has `ship`, the AI menu
/// when any has `alert`, the trade menu when the player's race can trade (`canTrade`) and any selected unit is of the
/// class `cargo_ship` or `trading_station` (read from the executables, static; the same in every Armada II family
/// profile). `None` for a menu that opens by its contents: one the engine has no such rule for, and the trade menu
/// outside the Armada II family.
fn fixed_opener(feed: &HudFeed, name: &str) -> Option<bool> {
    let own: Vec<_> = feed.selected_units().into_iter().filter(|u| u.owner == feed.player).collect();
    let any = |key: &str| own.iter().any(|u| orders::has_flag(feed, u, key));
    Some(match name.to_ascii_lowercase().as_str() {
        "orders" => any("ship") || any("facility"),
        "formations" => own.first().is_some_and(|u| orders::has_flag(feed, u, "ship")),
        "ai" => any("alert"),
        // The classes count here, not the flags of the same purpose, which only gate the menu's commands.
        "trade" if feed.content.as_deref().is_some_and(|db| trade_menu_needs_a_trader(db.profile())) => feed.player_race_trades()
            && own.iter().any(|u| feed.def(u).is_some_and(|def| def.trade_cargo_capacity.is_some() || def.trade_station.is_some())),
        _ => return None,
    })
}

/// Where the special weapon a button fires sorts among the specials: in the Armada II family its place in the
/// palette's special-weapon list, which the button's key is (`commands::palette_specials`: the selected craft's
/// lists united, each entry at its `buttonSlot` place or the highest free one; read from the executable, static);
/// in Native its `buttonSlot`, `i64::MAX` when the weapon names none, so that it follows
/// the numbered ones.
fn special_button_slot(feed: &HudFeed, act: &Act) -> Option<i64> {
    let (Act::Special(slot) | Act::Target(TargetMode::Special(slot))) = act else { return None };
    if feed.content.as_deref().is_some_and(|db| db.profile().is_armada2()) {
        return Some(i64::from(*slot));
    }
    Some(model::selected_special_weapon(feed, *slot).and_then(|w| w.raw.i64("buttonSlot")).unwrap_or(i64::MAX))
}

/// Palette width the opener indices below are linear in (index = row * width + column). Read from data
/// (the install's palette config key `paletteWidth`, 3 in the profiles that carry it) and from the executable, static.
const PALETTE_WIDTH: i64 = 3;
/// Linear palette index of the orders menu opener. Fixed in the engine's palette update; read from the executable, static.
const OPENER_ORDERS: i64 = 5;
/// Linear index shared by the build, research, evolve and trade openers (one applies per selection). Read from the executable, static.
const OPENER_BUILD: i64 = 7;
/// Linear index of the formations menu opener. Read from the executable, static.
const OPENER_FORMATIONS: i64 = 8;
/// Linear index of the AI menu opener. Read from the executable, static.
const OPENER_AI: i64 = 9;
/// Cell of a menu opener for a menu name the engine's table does not place; follows the AI opener (not measured).
const OPENER_UNPLACED: i64 = OPENER_AI + 1;

/// Grid cell (row, column, tie) of a menu opener on the stock bar: the engine binds each menu button to a fixed
/// linear palette index and the active buttons are compacted in ascending index (read from the executable, static).
/// No key in the install's data moves them. Back (index 19, 20) follows every command, as the bar pushes it last.
fn menu_opener_key(native: &NativeCommands, act: &Act) -> Option<(i64, i64, i64)> {
    let cell = |index: i64, tie: i64| Some((index / PALETTE_WIDTH, index % PALETTE_WIDTH, tie));
    match act {
        Act::OpenNativeMenu(id) => {
            let name = native.menu_name(*id).map(str::to_ascii_lowercase);
            match name.as_deref() {
                Some("orders") => cell(OPENER_ORDERS, 0),
                Some("ai") => cell(OPENER_AI, 0),
                Some("formations") => cell(OPENER_FORMATIONS, 0),
                Some("build" | "research" | "evolve" | "trade") => cell(OPENER_BUILD, 0),
                _ => cell(OPENER_UNPLACED, i64::from(*id)),
            }
        }
        Act::OpenFormations => cell(OPENER_FORMATIONS, 0),
        Act::OpenBuild => cell(OPENER_BUILD, 0),
        _ => None,
    }
}

/// Twice the native static command priority (read from the stock A2 command-name
/// table and priority routine; static evidence).
fn command_rank(command: &str) -> u8 {
    match command.to_ascii_uppercase().as_str() {
        "NONE" => 0,
        "GO" | "GO_SINGLE" | "WORMHOLE" | "GO_WARP" | "GO_WARP_SINGLE" => 2,
        "QUEUE" | "FOLLOW" => 4,
        "TRANSPORT" | "TRANSPORT_SPECIAL" => 6,
        "START_TRADE" | "END_TRADE" => 8,
        "MINE" => 9,
        "COLONIZE" => 10,
        "REPAIR_OTHER" => 12,
        "ATTACK" | "ANCHORED_ATTACK" | "TRANSPORT_ATTACK" => 14,
        "SPECIAL_ATTACK" => 16,
        _ => 5,
    }
}

/// What a palette shows: the buttons with the cell index each takes, whether the list is paged
/// and how many pages there are.
pub(in crate::ui::hud) struct Placed<'a> {
    pub shown: Vec<(usize, &'a Button)>,
    pub paged: bool,
    pub pages: usize,
    pub page: usize,
}

/// Places a page's buttons on a palette of `capacity` cells. The buttons are packed in list
/// order, except that the build page leaves a cell empty for each of `holes` (the build cells of
/// items a text tree does not offer, `BuildItem::slot`); with no holes the placement is the
/// plain list order. A list longer than the palette is paged, Back and Cancel stay on every page.
pub(in crate::ui::hud) fn place_buttons<'a>(next: &'a [Button], capacity: usize, build_page: usize, holes: &[usize]) -> Placed<'a> {
    // The cell index of each button: its place in the list plus an offset that counts the empty
    // build cells before it. The list is sorted by command rank and position, so Cancel, Back and
    // other buttons may sit anywhere among the build buttons. Invariant: the offset only changes
    // at a build button (to the number of empty cells below its build cell) and never goes down
    // along the list, so the indices strictly increase and no two buttons share a cell, whatever
    // the sort order. A button that is not a build item keeps the offset of the build button
    // before it; empty cells after the last build item push nothing (interim: whether the
    // original pushes Cancel and Back along is not measured).
    let index = |content: &[&Button]| -> Vec<usize> {
        let mut offset = 0;
        content
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if matches!(b.act, Act::Build { .. }) {
                    offset = offset.max(model::holes_before(b, holes));
                }
                i + offset
            })
            .collect()
    };
    let all: Vec<&Button> = next.iter().collect();
    let all_index = index(&all);
    let pinned: Vec<&Button> = next.iter().filter(|b| matches!(b.act, Act::Back | Act::Cancel(_))).collect();
    let total = all_index.last().map_or(0, |i| i + 1);
    let paged = total.max(next.len()) > capacity && capacity >= pinned.len() + 3;
    let slots = if paged { capacity - 2 - pinned.len() } else { capacity };
    let content: Vec<&Button> = next.iter().filter(|b| !paged || !matches!(b.act, Act::Back | Act::Cancel(_))).collect();
    let content_index = index(&content);
    let total = content_index.last().map_or(0, |i| i + 1);
    let pages = total.div_ceil(slots.max(1)).max(1);
    let page = build_page.min(pages - 1);
    let start = page * slots;
    let mut shown: Vec<(usize, &Button)> = content
        .iter()
        .zip(&content_index)
        .filter(|(_, i)| **i >= start && **i < start + slots)
        .map(|(b, i)| (i - start, *b))
        .collect();
    if paged {
        shown.extend(pinned.iter().enumerate().map(|(i, b)| (slots + i, *b)));
    }
    Placed { shown, paged, pages, page }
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
/// (`isToggledOn`, #2021). Stock Armada II needs every unit, the others any. In the Armada II family only the craft
/// that may fire the weapon now count ([`super::commands::special_ready_members`]).
pub(in crate::ui::hud) fn special_lit(feed: &HudFeed, key: u8) -> bool {
    let members = if feed.content.as_deref().is_some_and(|db| db.profile().is_armada2()) {
        super::commands::palette_specials(feed).into_iter().find(|s| s.key == key)
            .map(|s| super::commands::special_ready_members(feed, &s)).unwrap_or_default()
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
    if feed.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta2Classic) {
        !members.is_empty() && members.iter().all(on)
    } else {
        members.iter().any(on)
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

/// Interim text shown when a stock palette sprite is unavailable (#2354).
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
    (action, more, net, networked): (
        Option<Res<crate::render::action_camera::ActionView>>,
        Res<buttons::ShowMore>,
        Option<Res<crate::shared::run::NetGameRunning>>,
        Option<Res<crate::ui::ingame_menu::NetworkedMatch>>,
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
    let changed = (config.is_changed() && state.cfg.as_ref() != config.gui.as_ref())
        || state.profile != profile.as_deref().copied()
        || state.a1_networked != a1_networked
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
        state.layout = config
            .gui
            .as_ref()
            .map(|cfg| StockLayout::for_aspect_fit(cfg, config.aspect, config.fit)
                .with_info_profile(profile.as_deref().copied().unwrap_or_default()));
        commands.insert_resource(StockTextCanvas(state.layout.as_ref().map(|l| StockCanvas {
            hud: Vec2::new(l.hud.w, l.hud.h),
            window: l.screen,
            fit: l.fit,
        })));
        commands.insert_resource(crate::render::overlays::GaugeStyle::from_cfg(
            state.layout.as_ref().and_then(|layout| layout.number("selectionGaugeHeight")),
            state.layout.as_ref().and_then(|layout| layout.number("selectionGaugeGap")),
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
        buttons::spawn(&mut commands, body, &layout, &theme, more.0, feed.content.as_deref().is_some_and(|db| db.profile().has_fo_hook()));
        // #1073: the cinematic window, when the mounted layout declares one (nothing otherwise).
        window::spawn_a2(&mut commands, body, &layout, action.as_deref());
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
        // The window's art takes the pointer like the other panels (none when the layout declares it off).
        state.solid.extend(layout.panel("cinematic"));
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

/// The Recrew button is lit while the toggle is on for every selected station it would act on.
/// INTERIM (not established): whether the original lights a mixed selection only when all are on.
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
    let Some(meta) = state.filter(|state| state.loaded && state.profile != Some(UiProfile::Armada1))
        .and_then(|state| metadata(&state.native, act)) else {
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
    let Some(meta) = state.filter(|state| state.loaded && state.profile != Some(UiProfile::Armada1))
        .and_then(|state| metadata(&state.native, act)) else {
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
        carrier.transport.welding_anim_speed = Some(Fixed::ZERO);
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
