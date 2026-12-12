//! The Armada I control panel: twelve fixed slots, their commands placed by `game_cfg.h`.
//!
//! Slot rectangles are the cfg's `controlButton1..12` (panel-relative, read from data); which
//! command sits in which slot is `BUTTON_LOCATION_*` of `game_cfg.h` ([`ButtonSlots`], D9/D11).
//! A press goes through the shared [`Act`] path, exactly as an Armada II palette cell does
//! (`hud::press`), so an order here is the order there.
//!
//! Pages: the top page, the Orders page behind the Orders button (alerts, patrol, scout, search
//! and destroy, guard, decommission, self-destruct, back), and the build page (a builder's list
//! in the free slots, with cancel and back where the header puts them).
//!
//! The alert levels are offered to every craft and to armed stations; a station has the Orders
//! button and page too, an unarmed one without the levels (measured on the original).
//!
//! Stand Down sits on the main command page for mobile units under Armada I rules. Self-Destruct
//! is shown when a selected craft or station mounts that special; each unit toggles its own.
//! Not drawn: Transport Special, Upgrade and
//! Research Upgrade (later). Transport has no control-grid slot where the install's command data gives it none; it
//! sits on the speed rail ([`super::speed`]), whose buttons the same grid carries (cells from
//! `speed::RAIL_BASE`).
//!
//! Every button draws a border picture chosen by its kind ([`border`]), tinted by the shared button ODF's border
//! colours ([`crate::ui::hud::button_border`]).

use bevy::prelude::*;
use sta_content::{ButtonSlots, SlotCommand, button_slots::SLOTS};
use sta_sim::ContentKey;
use sta_sim::command::AlertState;

use super::super::{StockState, layout::StockLayout};
use super::{costs, speed};
use crate::ui::{
    i18n::{Strings, tr},
    hud::{
        HudState, commands,
        layout::R,
        model::{self, Act, Button, HudFeed, Look, Page, TargetMode, UnitOrder},
    },
    gui_sprites::GuiImage,
    theme::Theme,
};

/// The slot rectangles in screen units, index 0 for slot 1; `None` where the sheet has no key
/// (or a zero rectangle).
pub(in crate::ui::hud) fn cells(layout: &StockLayout) -> [Option<R>; SLOTS as usize] {
    let origin = layout.panel("control").map_or(Vec2::ZERO, |r| Vec2::new(r.x, r.y));
    std::array::from_fn(|i| layout.at(origin, &format!("controlButton{}", i + 1)))
}

fn button(slot: u8, label: &str, act: Act, look: Look, icons: &[&str]) -> Button {
    Button {
        cell: usize::from(slot - 1),
        label: label.to_uppercase(),
        act,
        look,
        tip: label.to_owned(),
        verbose: None,
        sprite_names: icons.iter().map(|s| (*s).to_owned()).collect(),
        keep_label: false,
        requirements: Vec::new(),
    }
}

fn put(out: &mut Vec<Button>, button: Button) {
    if !out.iter().any(|existing| existing.cell == button.cell) { out.push(button); }
}

/// The command a slot key stands for on the top and Orders pages: label, icon names, and the
/// act, `None` when the selection cannot have it. Icons are `gui_global.spr` names.
fn command(c: SlotCommand, feed: &HudFeed) -> Option<(&'static str, &'static [&'static str], Act, Look)> {
    let caps = commands::shared(feed);
    let builder = caps.build.then(|| model::builder(feed)).flatten();
    let mobile = caps.move_order;
    let ready = Look::Ready;
    let alert = || !commands::alert_units(feed, &feed.own_selection()).is_empty();
    Some(match c {
        SlotCommand::Move if mobile => ("Move", &["b_move"], Act::Target(TargetMode::Move), ready),
        SlotCommand::Attack if caps.attack => ("Attack", &["b_attack"], Act::Target(TargetMode::Attack), ready),
        SlotCommand::Stop if caps.stop => ("Stop", &["b_stop"], Act::Stop, ready),
        SlotCommand::Orders if mobile || commands::stations_only(feed) => ("Orders", &["b_order"], Act::OpenOrders, ready),
        SlotCommand::Harvest if caps.mine => ("Harvest", &["b_harvest"], Act::Target(TargetMode::Mine), ready),
        SlotCommand::Recrew if caps.recrew => {
            ("Recrew", &["b_recrew"], Act::Recrew, if caps.recrew_ready { ready } else { Look::Locked })
        }
        SlotCommand::Build if builder.is_some() => ("Build", &["b_build"], Act::OpenBuild, ready),
        SlotCommand::RallyPoint if caps.rally => ("Rally point", &["b_rally"], Act::Target(TargetMode::Rally), ready),
        SlotCommand::Repair if caps.repair => ("Repair", &["b_repair"], Act::Order(UnitOrder::Repair), ready),
        SlotCommand::StandDown if mobile => {
            let supported = feed.content.as_deref().is_some_and(|db| db.features().a1_compat);
            ("Stand down", &["b_standdown"], Act::Order(UnitOrder::StandDown), if supported { ready } else { Look::Locked })
        }
        SlotCommand::GreenAlert if alert() => ("Green alert", &["b_galert"], Act::Alert(AlertState::Green), ready),
        SlotCommand::YellowAlert if alert() => ("Yellow alert", &["b_yalert"], Act::Alert(AlertState::Yellow), ready),
        SlotCommand::RedAlert if alert() => ("Red alert", &["b_ralert"], Act::Alert(AlertState::Red), ready),
        SlotCommand::Patrol if mobile => ("Patrol", &["b_patrol"], Act::Target(TargetMode::Patrol), ready),
        SlotCommand::Guard if mobile => ("Guard", &["b_guard"], Act::Target(TargetMode::Guard), ready),
        SlotCommand::Decommission if mobile => ("Decommission", &["b_decom"], Act::Target(TargetMode::Decommission), Look::Ready),
        // Shown when a selected unit, craft or station, mounts a self-destruct for this page;
        // pressed again during a countdown it cancels it (measured on the original).
        SlotCommand::SelfDestruct if !commands::self_destruct_units(feed).is_empty() => {
            let ready = !model::press_commands(feed, &Act::SelfDestruct).is_empty();
            ("Self destruct", &["b_gselfdes"], Act::SelfDestruct, if ready { Look::Ready } else { Look::Locked })
        }
        SlotCommand::Scout if mobile => ("Scout", &["b_scout"], Act::Order(UnitOrder::Scout), ready),
        SlotCommand::SearchAndDestroy if caps.attack && mobile => {
            ("Search and destroy", &["b_sandd"], Act::Order(UnitOrder::SearchAndDestroy), ready)
        }
        _ => return None,
    })
}

/// The selected A1 starbase's officer quarter, when its own queue view can admit another.
/// The ordinary build-list membership remains the command path's authority.
fn officer_upgrade_key(feed: &HudFeed) -> Option<ContentKey> {
    let db = feed.content.as_deref()?;
    if !db.a1_officers() { return None; }
    let base = model::builder(feed)?;
    let policy = db.unit(base.def)?.a1_base_officers.as_ref()?;
    let key = policy.upgrade?;
    if db.unit(key)?.a1_officer_upgrade_gain.is_none()
        || !db.unit(base.def)?.build.list.iter().any(|item| item.key == key)
    {
        return None;
    }
    Some(key)
}

fn officer_upgrade(feed: &HudFeed) -> Option<(ContentKey, u32)> {
    let db = feed.content.as_deref()?;
    let base = model::builder(feed)?;
    let key = officer_upgrade_key(feed)?;
    let policy = db.unit(base.def)?.a1_base_officers.as_ref()?;
    let state = feed.production.iter().find(|row| row.builder == base.id)?.officer_upgrades.as_ref()?;
    (state.completed < policy.maximum_upgrades).then_some((key, state.remaining))
}

/// The buttons of a page, one per slot (cell = slot - 1).
pub(in crate::ui::hud) fn buttons(feed: &HudFeed, page: Page, slots: &ButtonSlots, strings: Option<&Strings>) -> Vec<Button> {
    if let Page::Communications(recipient) = page {
        return model::a1_communications(feed, recipient, usize::from(SLOTS));
    }
    if feed.own_selection().is_empty() {
        return Vec::new();
    }
    let mut out: Vec<Button> = Vec::new();
    match page {
        Page::Build => {
            let cancel = slots.slot(SlotCommand::Cancel);
            let back = slots.slot(SlotCommand::Back);
            let free = (1..=SLOTS).filter(|s| Some(*s) != cancel && Some(*s) != back);
            // A build item sits in the free slot its build cell counts (`BuildItem::slot`): an item a
            // text tree leaves out leaves its slot empty and the others keep theirs.
            let upgrade = officer_upgrade_key(feed);
            let items = model::build_buttons_by_slot(feed);
            let skipped = items.iter().find(|(_, item)| matches!(item.act, Act::Build { what, .. } if Some(what) == upgrade)).map(|(slot, _)| *slot);
            for (cell, mut item) in items {
                if matches!(item.act, Act::Build { what, .. } if Some(what) == upgrade) { continue; }
                let cell = cell - usize::from(skipped.is_some_and(|slot| slot < cell));
                let Some(slot) = free.clone().nth(cell) else { continue };
                item.cell = usize::from(slot - 1);
                annotate(&mut item, feed, strings);
                put(&mut out, item);
            }
            // TODO(UI-19): a build list longer than the free slots needs paging; the original's
            // rule is not measured.
            if let (Some(slot), Some(builder)) = (cancel, model::builder(feed)) {
                put(&mut out, button(slot, &tr("Cancel"), Act::Cancel(builder.id), Look::Ready, &["b_cancel"]));
            }
            if let Some(slot) = back {
                put(&mut out, button(slot, &tr("Back"), Act::Back, Look::Ready, &["b_back"]));
            }
        }
        Page::Orders => {
            for (slot, c) in slots.page(true) {
                if let Some((label, icons, act, look)) = command(c, feed) {
                    put(&mut out, button(slot, &tr(label), act, look, icons));
                }
            }
            if let Some(slot) = slots.slot(SlotCommand::Back) {
                put(&mut out, button(slot, &tr("Back"), Act::Back, Look::Ready, &["b_back"]));
            }
        }
        _ => {
            for (slot, c) in slots.page(false) {
                if let Some((label, icons, act, look)) = command(c, feed) {
                    put(&mut out, button(slot, &tr(label), act, look, icons));
                }
            }
            // A1Compat's separate root command is the tenth logical cell. An
            // ordinary command in that cell takes the first free cell, as the
            // shared grid already does for an extra Evolve command.
            if page == Page::Top
                && let Some((key, remaining)) = officer_upgrade(feed)
                && let Some((_, mut item)) = model::build_buttons_by_slot(feed).into_iter()
                    .find(|(_, item)| matches!(item.act, Act::Build { what, .. } if what == key))
            {
                let occupant = out.iter().position(|b| b.cell == 9);
                let free = (0..usize::from(SLOTS)).find(|cell| !out.iter().any(|b| b.cell == *cell));
                if occupant.is_none() || free.is_some() {
                    if let (Some(index), Some(cell)) = (occupant, free) { out[index].cell = cell; }
                    item.cell = 9;
                    if let Act::Build { site, .. } = &mut item.act { *site = false; }
                    if remaining == 0 { item.look = Look::Locked; }
                    if costs::crew_shortfall(feed, key) && item.look == Look::Ready { item.look = Look::Poor; }
                    annotate(&mut item, feed, strings);
                    out.push(item);
                }
            }
        }
    }
    out.sort_by_key(|b| b.cell);
    out
}

/// A build or research button's tooltips with its `needs:` line (UI-42): the short one reads
/// `Name (needs: ...)` (the game's own bracket words), the verbose one gets the line on its own
/// row. Content only; the tooltip widget and its placement are unchanged.
fn annotate(button: &mut Button, feed: &HudFeed, strings: Option<&Strings>) {
    let Act::Build { what, .. } = &button.act else { return };
    let Some(db) = feed.content.as_deref() else { return };
    let Some(needs) = costs::needs(db, *what) else { return };
    let mut line = costs::line(strings, &model::resource_model(feed), &needs, costs::shortfall(feed, *what));
    if costs::shortfall(feed, *what).is_none() && costs::crew_shortfall(feed, *what) {
        line.push_str(&format!(" ({})", crate::ui::i18n::trf("short of: {0}", &[&tr("crew")])));
    }
    // The game's hotkey marker (`^Build`) is not shown in this composed text.
    let resolve = |t: &str| strings.map_or(t, |s| s.tooltip_text(t)).replace('^', "");
    if !line.is_empty() {
        let open = resolve("GUI_CP_START_EXTRA");
        let close = resolve("GUI_CP_END_EXTRA");
        let (open, close) = if open == "GUI_CP_START_EXTRA" || close == "GUI_CP_END_EXTRA" { ("(", ")") } else { (&*open, &*close) };
        button.tip = format!("{} {open}{line}{close}", resolve(&button.tip));
        button.verbose = Some(match button.verbose.as_deref() {
            Some(v) => format!("{}\n{line}", resolve(v)),
            None => line,
        });
    }
    if !button.requirements.is_empty() {
        let mut verbose = resolve(button.verbose.as_deref().unwrap_or(&button.tip));
        for unmet in &button.requirements {
            verbose.push('\n');
            verbose.push_str(&super::super::tooltip_text::requirement(unmet, &resolve));
        }
        button.verbose = Some(verbose);
    }
}

/// Border pictures of the Armada I control buttons: fixed lookup names of the engine (read from the executable,
/// static); the install's global sprite table defines them, a mod may too.
const BORDER_BUILD: &str = "bb_build";
const BORDER_RESEARCH: &str = "bb_research";
const BORDER_WEAPON: &str = "bb_weapon";
const BORDER_DEFENSIVE_WEAPON: &str = "bb_dweapon";

/// The class label of a research pod (the engine's research pod class; read from the executable, static).
const POD_CLASS: &str = "pod";

/// The border picture of a weapon's button by its `buttonBorder`: 0 none, 1 the offensive border, 2 the defensive
/// one; any other value none (read from the executable, static). A weapon that does not set the key (nor any ODF
/// it includes) has none (INTERIM: the engine keeps the class's start value, inferred zero).
fn weapon_border(weapon: &sta_content::WeaponDef) -> Option<&'static str> {
    match weapon.raw.i64("buttonBorder") {
        Some(1) => Some(BORDER_WEAPON),
        Some(2) => Some(BORDER_DEFENSIVE_WEAPON),
        _ => None,
    }
}

/// The border picture of a control button (read from the executable, static): a build item takes the research
/// border when it is a research pod and the build border otherwise; a special weapon's button (the speed rail, Self
/// Destruct) its weapon's [`weapon_border`]; every command button the standard border (the engine's command table
/// gives each command it). `None`: no border.
pub(in crate::ui::hud) fn border(feed: &HudFeed, act: &Act) -> Option<&'static str> {
    let db = feed.content.as_deref();
    match act {
        Act::Build { what, .. } => {
            let pod = db.and_then(|db| db.unit(*what)).is_some_and(|def| def.class.0 == POD_CLASS);
            Some(if pod { BORDER_RESEARCH } else { BORDER_BUILD })
        }
        Act::RailSpecial(position) | Act::Target(TargetMode::RailSpecial(position)) => speed::special_weapon(feed, *position).and_then(weapon_border),
        Act::SelfDestruct => {
            let db = db?;
            let (id, slot) = *commands::self_destruct_units(feed).first()?;
            let unit = feed.view.unit(id)?;
            let def = db.unit(unit.def)?;
            sta_sim::specials::specials_in_view(db, def, &feed.view, id).nth(usize::from(slot)).and_then(|(_, weapon)| weapon_border(weapon))
        }
        _ => Some(crate::ui::hud::button_border::STANDARD),
    }
}

/// Spawn the grid's buttons into `parent`, one per slot rectangle the sheet has.
#[allow(clippy::too_many_arguments)]
pub(in crate::ui::hud) fn spawn_grid(
    commands: &mut Commands,
    parent: Entity,
    theme: &Theme,
    layout: &StockLayout,
    buttons: &[Button],
    state: &StockState,
    hud: &HudState,
    feed: &HudFeed,
) -> Vec<R> {
    let rects = cells(layout);
    let mut solid = Vec::new();
    let mut separator_drawn = false;
    for b in buttons {
        let rect = if b.cell >= speed::RAIL_BASE {
            // A speed rail position: the stock sheet places it, and its separator goes with it.
            let Some(rect) = speed::rect(layout, b.cell - speed::RAIL_BASE) else { continue };
            if !separator_drawn && let Some((r, name)) = speed::separator(layout) {
                commands.spawn((super::node(r), bevy::picking::Pickable::IGNORE, GuiImage::new(name), ChildOf(parent)));
                separator_drawn = true;
            }
            Some(rect)
        } else {
            rects.get(b.cell).copied().flatten()
        };
        let Some(rect) = rect else { continue };
        solid.push(rect);
        super::super::spawn_button(commands, parent, theme, rect, b, &state.native, hud, None, border(feed, &b.act));
    }
    solid
}

/// Orders the page back to the top when its selection is gone or cannot take orders.
pub(in crate::ui::hud) fn settle_page(feed: &HudFeed, page: Page) -> Page {
    match page {
        Page::Orders if !commands::shared(feed).move_order && !commands::stations_only(feed) => Page::Top,
        Page::Build if !commands::shared(feed).build || model::builder(feed).is_none() => Page::Top,
        Page::Formations | Page::Native(_) => Page::Top,
        other => other,
    }
}
