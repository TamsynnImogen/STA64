//! The buttons of the stock command palette: which command each one stands for, and where it goes.

use super::commands::{NativeCommand, NativeCommands};
use super::orders;
use crate::ui::hud::commands::rules::{MergedLists, has_formations_menu};
use crate::ui::hud::model::{self, Act, Button, HudFeed, Look, Page, TargetMode};

pub(super) fn metadata<'a>(native: &'a NativeCommands, act: &Act) -> Option<&'a NativeCommand> {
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
    if matches!(page, Page::Modules(_) | Page::Refit(_)) {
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
        && crate::ui::hud::commands::shared(feed).transport_attack_ready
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
                && selected.iter().any(|u| crate::ui::hud::target_user(feed, mode, u) && orders::source_allowed(feed, meta, u))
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
        && crate::ui::hud::commands::shared(feed).move_order
        && feed.profile().is_none_or(has_formations_menu);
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
        // Extension navigation takes a free control after all authored commands and specials.
        if matches!(b.act, Act::OpenRefit(_)) { return (2, 0, 0, 0); }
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
/// when any selected unit that is no planet and no mine field has `ship` or `facility`, the formations menu when the first one has `ship`, the AI menu
/// when any has `alert`, the trade menu when the player's race can trade (`canTrade`) and any selected unit is of the
/// class `cargo_ship` or `trading_station` (read from the executables, static; the same in every Armada II family
/// profile). `None` for a menu that opens by its contents: one the engine has no such rule for, and the trade menu
/// outside the Armada II family.
pub(super) fn fixed_opener(feed: &HudFeed, name: &str) -> Option<bool> {
    let own: Vec<_> = feed.selected_units().into_iter().filter(|u| u.owner == feed.player).collect();
    let any = |key: &str| own.iter().any(|u| orders::has_flag(feed, u, key));
    Some(match name.to_ascii_lowercase().as_str() {
        "orders" => own.iter().any(|u| (orders::has_flag(feed, u, "ship") || orders::has_flag(feed, u, "facility"))
            && feed.def(u).is_some_and(|def| def.planet_role.is_none() && def.class.0 != "minearray")),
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
    if MergedLists::of_feed(feed).is_some() {
        return Some(i64::from(*slot));
    }
    Some(model::selected_special_weapon(feed, *slot).and_then(|w| w.raw.i64("buttonSlot")).unwrap_or(i64::MAX))
}

/// Palette width the opener indices below are linear in (index = row * width + column). Read from data
/// (the install's palette config key `paletteWidth`, 3 in the profiles that carry it) and from the executable, static.
pub(super) const PALETTE_WIDTH: i64 = 3;
/// Linear palette index of the orders menu opener. Fixed in the engine's palette update; read from the executable, static.
pub(super) const OPENER_ORDERS: i64 = 5;
/// Linear index shared by the build, research, evolve and trade openers (one applies per selection). Read from the executable, static.
pub(super) const OPENER_BUILD: i64 = 7;
/// Linear index of the formations menu opener. Read from the executable, static.
pub(super) const OPENER_FORMATIONS: i64 = 8;
/// Linear index of the AI menu opener. Read from the executable, static.
pub(super) const OPENER_AI: i64 = 9;
/// Cell of a menu opener for a menu name the engine's table does not place; follows the AI opener (not measured).
const OPENER_UNPLACED: i64 = OPENER_AI + 1;

/// Grid cell (row, column, tie) of a menu opener on the stock bar: the engine binds each menu button to a fixed
/// linear palette index and the active buttons are compacted in ascending index (read from the executable, static).
/// No key in the install's data moves them. Back (index 19, 20) follows every command, as the bar pushes it last.
pub(super) fn menu_opener_key(native: &NativeCommands, act: &Act) -> Option<(i64, i64, i64)> {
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
