//! The build page of the command grid: its items, availability, prices, hotkeys and tips.

use sta_content::{Availability, ContentDb, ResourceModel, UnitDef, Unmet};
use sta_sim::production::view::ResearchBlock;
use sta_sim::world::EntityKind;
use sta_sim::{ContentKey, UnitView};

use super::grid::selected_special_weapon;
use super::super::commands;
use super::{Act, BACK_CELL, Button, CANCEL_CELL, HudFeed, Look, TargetMode, finished, producer_tech_state, resource_model, short, tech_state};
use crate::shared::craft_names;

/// One slot of a builder's list.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildItem {
    pub odf: String,
    pub key: ContentKey,
    pub look: Look,
    pub cost: Vec<f32>,
    /// Why it is locked.
    pub why: Option<String>,
    pub(super) requirements: Vec<Unmet>,
    /// The build cell it sits in, counted over the cells the page offers (the cancel and back
    /// cells are not counted). An item that cannot be built (withheld or not listed) and one a
    /// requirement hides have no button; the others move up (read from the executable and the
    /// Fleet Operations hooks, static). INTERIM: in a text tech tree an item that cannot be built
    /// leaves its cell empty and the others keep theirs.
    pub slot: usize,
}

/// A builder's build list: through CON-06's tech tree when the content has
/// one (what the sim will accept, SIM-09), else the def's list as it stands.
/// Buttons the tree hides are left out.
pub fn build_items(feed: &HudFeed, builder: &UnitView) -> Vec<BuildItem> {
    build_layout(feed, builder).0
}

/// The build cells with no item below the last listed cell. Text trees and
/// research upgrade slots may leave cells empty without moving later buttons.
pub(in crate::ui::hud) fn build_holes(feed: &HudFeed, builder: &UnitView) -> Vec<usize> {
    let (items, cells) = build_layout(feed, builder);
    (0..cells).filter(|c| !items.iter().any(|i| i.slot == *c)).collect()
}

/// The items and the number of cells the list reaches, including empty cells.
fn build_layout(feed: &HudFeed, builder: &UnitView) -> (Vec<BuildItem>, usize) {
    let Some(db) = feed.content.as_deref() else { return (Vec::new(), 0) };
    let Some(def) = db.unit(builder.def) else { return (Vec::new(), 0) };
    let research = feed.production.iter().find(|row| row.builder == builder.id).and_then(|row| row.research.as_ref());
    let flagged = db.tech_tree().filter(|_| super::super::commands::rules::any_flagged_requirement_hides(db.profile()))
        .map(|tree| (tree, producer_tech_state(feed, db, def)));
    let item = |odf: &str, key: ContentKey, avail: Option<&Availability>, slot: usize| -> Option<BuildItem> {
        let u = db.unit(key)?;
        if flagged.as_ref().is_some_and(|(tree, state)| tree.hidden_by_unmet_requirement(odf, state)) {
            return None;
        }
        // What the player pays, as the sim charges it.
        let cost: Vec<f32> = feed.view.build_cost(feed.player, &u.build.cost).iter().map(|c| c.to_f32()).collect();
        let poor = sta_sim::production::afford::resource_short(db, &feed.view, feed.player, u).is_some();
        let (mut look, mut why) = match avail {
            None | Some(Availability::Available) => (if poor { Look::Poor } else { Look::Ready }, None),
            // No button, not a greyed one: what the tree withholds or does not list, and what an unmet requirement hides
            // (read from the executables and the Fleet Operations hooks, static).
            Some(Availability::Locked { hidden: true, .. } | Availability::Withheld | Availability::NotListed) => return None,
            Some(Availability::Locked { unmet, .. }) => (Look::Locked, Some(unmet.iter()
                .map(|u| super::super::stock::tooltip_text::requirement(u, &str::to_owned)).collect::<Vec<_>>().join(", "))),
        };
        let requirements = match avail {
            Some(Availability::Locked { unmet, .. }) => unmet.iter().cloned().map(|u| name_requirement(db, &feed.texts, u)).collect(),
            _ => Vec::new(),
        };
        if let Some(block) = research.and_then(|r| r.unavailable.iter().find(|(what, _)| *what == key).map(|(_, block)| block)) {
            let reason = match block {
                ResearchBlock::AlreadyResearched => "already researched",
                ResearchBlock::Queued => "research already queued",
                ResearchBlock::NoSlot => "no research slot available",
                ResearchBlock::Prerequisite => "research prerequisite unavailable",
            };
            look = Look::Locked;
            why = Some(why.map_or_else(|| reason.to_owned(), |existing| format!("{existing}, {reason}")));
        }
        if !sta_sim::tech::build_races_in_view(&feed.view, builder.owner, u) {
            look = Look::Locked;
            why.get_or_insert_with(|| "Owner or allied race requirement unmet".into());
        }
        Some(BuildItem { odf: odf.to_owned(), key, look, cost, why, requirements, slot })
    };
    let hidden = availability_filter(feed, db, def);
    if let Some(slots) = research.and_then(|r| r.build_slots.as_ref()) {
        let tree = db.tech_tree();
        let state = tree.map(|_| producer_tech_state(feed, db, def));
        let mut out = Vec::new();
        let mut cells = 0;
        for &(slot, key) in slots {
            cells = cells.max(slot.saturating_add(1));
            if hidden.as_ref().is_some_and(|hidden| hidden.slot(slot)) {
                continue;
            }
            let Some(product) = db.unit(key) else { continue };
            let availability = tree.zip(state.as_ref()).map(|(tree, state)| {
                tree.availability_for_builder(db, &product.odf, &def.odf, state, false)
            });
            if let Some(button) = item(&product.odf, key, availability.as_ref(), slot) {
                out.push(button);
            }
        }
        out.sort_by_key(|item| item.slot);
        return (out, cells);
    }
    match db.tech_tree() {
        Some(tree) => {
            let state = producer_tech_state(feed, db, def);
            let mut out: Vec<BuildItem> = Vec::new();
            let mut cells = 0;
            for (entry, o) in tree.build_options(db, &def.odf, &state, false).iter().enumerate() {
                // Hidden by its availability flags: its cell stays, empty.
                if hidden.as_ref().is_some_and(|hidden| hidden.entry(entry)) {
                    cells += 1;
                    continue;
                }
                if matches!(o.availability, Availability::Locked { hidden: true, .. }) {
                    continue;
                }
                // A text tree: what cannot be built keeps its cell, empty; the others keep theirs.
                if tree.is_text() && matches!(o.availability, Availability::Withheld | Availability::NotListed) {
                    cells += 1;
                    continue;
                }
                if let Some(b) = item(&o.def.odf, o.def.key, Some(&o.availability), cells) {
                    out.push(b);
                    cells += 1;
                }
            }
            (out, cells)
        }
        None => {
            let mut out = Vec::new();
            let mut cells = 0;
            for (entry, d) in def.build.list.iter().enumerate() {
                if hidden.as_ref().is_some_and(|hidden| hidden.entry(entry)) {
                    cells += 1;
                } else if let Some(b) = item(&d.odf, d.key, None, cells) {
                    out.push(b);
                    cells += 1;
                }
            }
            (out, cells)
        }
    }
}

/// The build slots a producer's `buildItem#Availability` flags hide from its owner (Fo3 and Native
/// read the keys; [`sta_content::build_availability`]). `None` when the producer sets no such key.
struct HiddenSlots {
    /// Per slot index.
    hidden: Vec<bool>,
    /// The slot of each `BuildDef::list` entry.
    list_slots: Vec<Option<usize>>,
}

impl HiddenSlots {
    fn slot(&self, slot: usize) -> bool {
        self.hidden.get(slot).copied().unwrap_or(false)
    }
    fn entry(&self, entry: usize) -> bool {
        self.list_slots.get(entry).copied().flatten().is_some_and(|slot| self.slot(slot))
    }
}

fn availability_filter(feed: &HudFeed, db: &ContentDb, def: &UnitDef) -> Option<HiddenSlots> {
    use sta_content::build_availability::{list_slots, slot_visible, SeatTests};
    let slots = &def.build.availability;
    // The page of a yard built from modules shows every item: it never asks the keys (read from the 3.x hook, static).
    if slots.is_empty() || def.class.0 == "buildyard" {
        return None;
    }
    // The tests ask about the owning seat, not the producer's class: a captured station tests its
    // new owner's race (read from the executable, static).
    let seat_race = sta_sim::tech::producer_race_in_view(&feed.view, feed.player, def);
    let state = tech_state(feed, db, seat_race, feed.player);
    let living = sta_sim::tech::build_requires_living_ally(&feed.view);
    let allied_race = |race: &str| sta_sim::tech::required_ally_in_view(&feed.view, feed.player, race, living);
    let tests = SeatTests { db, builder: &def.odf, state: &state, seat_race, ai: false, allied_race: &allied_race };
    Some(HiddenSlots {
        hidden: (0..slots.len()).map(|slot| !slot_visible(slots, slot, &tests)).collect(),
        list_slots: list_slots(slots, &def.build.list),
    })
}

/// The menu a producer's items are in. The stock palettes have three, STA64 shows each as its build page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui::hud) enum ItemMenu {
    Build,
    Research,
    Evolve,
}

/// The item menu of a class, by its flags and not its class label: Evolve before Research before Build (measured, frame,
/// stock Armada II data; read from the executable, static).
pub(in crate::ui::hud) fn menu_of(def: &UnitDef) -> ItemMenu {
    let key = |k: &str| def.raw.bool(k) == Some(true);
    if def.is_evolver() || key("evolve") {
        ItemMenu::Evolve
    } else if key("research") {
        ItemMenu::Research
    } else {
        ItemMenu::Build
    }
}

/// The build buttons of a builder with the build cell (`BuildItem::slot`) each sits in; the
/// button's own `cell` is not set. The stock HUDs place them by that cell.
pub(in crate::ui::hud) fn build_item_buttons(feed: &HudFeed, b: &UnitView) -> Vec<(usize, Button)> {
    let items = build_items(feed, b);
    let names = resource_model(feed);
    let builder = feed.def(b);
    items
        .iter()
        .filter(|it| !(feed.view.allied_repair_yards.binary_search(&b.id).is_ok()
            && builder.and_then(|def| def.repair.allied_upgrade.as_deref()) == Some(it.odf.as_str())))
        .map(|it| {
            let definition = feed.content.as_deref().and_then(|db| db.unit(it.key));
            let site = needs_site(feed, b, &it.odf);
            let (crew, officers) = definition.map_or((0.0, 0.0), |d| (paid_crew(feed, d), d.build.officers.to_f32()));
            let cost = build_cost_text(&it.cost, &names, crew, officers);
            let verbose = match &it.why {
                Some(w) => format!("{}. Cost: {cost}", w),
                None => format!("Cost: {cost}"),
            };
            let btn = Button {
                cell: 0,
                label: short(&it.odf),
                act: Act::Build { builder: b.id, what: it.key, odf: it.odf.clone(), site },
                look: it.look,
                tip: definition.and_then(|d| d.raw.quoted("tooltip")).map(str::to_owned).unwrap_or_else(|| format!("Build {}", it.odf)),
                // A unit or weapon class reads `verboseTooltip` only; `verbose` is a command definition's key
                // (read from the executable, static).
                verbose: Some(definition.and_then(|d| d.raw.quoted("verboseTooltip")).map_or(verbose, str::to_owned)),
                requirements: it.requirements.clone(),
                sprite_names: definition.map_or_else(Vec::new, |def| build_sprite_names(&def.model, &it.odf)),
                keep_label: false,
            };
            (it.slot, btn)
        })
        .collect()
}

/// The key a build item's `hotkeyLabel` names (`HOTKEY_F1`, `HOTKEY_U`): a function key, a letter or a digit. STA64's
/// own stand-in where no input map gives the build keys (`build_hotkeys`): the originals only show the label.
/// A label naming any other key gives none (read from data: the class's `hotkeyLabel` key).
pub(in crate::ui::hud) fn hotkey_of_label(label: &str) -> Option<bevy::input::keyboard::KeyCode> {
    use bevy::input::keyboard::KeyCode::*;
    let name = label.trim().strip_prefix("HOTKEY_")?;
    const FUNCTION: [bevy::input::keyboard::KeyCode; 12] = [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12];
    const LETTERS: [bevy::input::keyboard::KeyCode; 26] = [KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM,
        KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ];
    const DIGITS: [bevy::input::keyboard::KeyCode; 10] = [Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9];
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<usize>().ok()) {
        return n.checked_sub(1).and_then(|i| FUNCTION.get(i)).copied();
    }
    let mut chars = name.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return None };
    match c {
        'A'..='Z' => Some(LETTERS[c as usize - 'A' as usize]),
        '0'..='9' => Some(DIGITS[c as usize - '0' as usize]),
        _ => None,
    }
}

/// A class's `hotkeyLabel` key. Armada I has no such key (read from the executable, static), so
/// under its profile no class has a hotkey label.
pub(super) fn hotkey_label<'a>(db: &ContentDb, def: &'a UnitDef) -> Option<&'a str> {
    (db.profile() != sta_content::Profile::Sta1Classic).then(|| def.raw.quoted("hotkeyLabel")).flatten()
}

/// Whether `unit` is a producer: a finished unit with something on its build list.
pub(in crate::ui::hud) fn produces(feed: &HudFeed, unit: &UnitView) -> bool {
    finished(unit) && feed.def(unit).is_some_and(|def| !def.build.list.is_empty() || !def.research_build.is_empty())
}

/// Whether the item `odf` is on `producer`'s build list, a research station's upgrades included, buildable now or not.
pub(in crate::ui::hud) fn lists_item(feed: &HudFeed, producer: &UnitView, odf: &str) -> bool {
    let research = feed.production.iter().find(|row| row.builder == producer.id)
        .and_then(|row| row.research.as_ref()).and_then(|research| research.build_slots.as_ref());
    feed.def(producer).is_some_and(|def| def.build.list.iter().any(|item| item.odf.eq_ignore_ascii_case(odf)))
        || research.zip(feed.content.as_deref()).is_some_and(|(slots, db)| slots.iter()
            .any(|&(_, key)| db.unit(key).is_some_and(|item| item.odf.eq_ignore_ascii_case(odf))))
}

/// Whether `producer` builds the item `odf` on a site the player picks.
pub(in crate::ui::hud) fn needs_site(feed: &HudFeed, producer: &UnitView, odf: &str) -> bool {
    let item = feed.content.as_deref().and_then(|db| db.unit(db.key(odf)?));
    feed.def(producer).zip(item).is_some_and(|(builder, item)| EntityKind::build_requires_site(builder, item))
}

/// What a click on `producer`'s button for the item `odf` gives, whatever page is open; `None` when the item has no
/// button or a greyed one, or the producer is busy welding.
pub(in crate::ui::hud) fn ready_item(feed: &HudFeed, producer: &UnitView, odf: &str) -> Option<Act> {
    if producer.flags.contains(sta_sim::view::UnitFlags::BUILDING) {
        return None;
    }
    build_item_buttons(feed, producer).into_iter().map(|(_, button)| button)
        .find(|button| button.look != Look::Locked && matches!(&button.act, Act::Build { odf: item, .. } if item.eq_ignore_ascii_case(odf)))
        .map(|button| button.act)
}

/// How the stock look composes the tooltip of a special-weapon button: with the weapon's `hotkeyLabel` when it sets
/// one (read from the executable, static). Only in the games with build keys
/// ([`BuildKeyRules`](super::super::build_hotkeys::rules::BuildKeyRules)): the same input map names both.
pub(in crate::ui::hud) fn special_tip(feed: &HudFeed, act: &Act) -> Option<super::super::stock::tooltip_text::StockTip> {
    let (Act::Special(key) | Act::Target(TargetMode::Special(key))) = act else { return None };
    super::super::build_hotkeys::rules::BuildKeyRules::of(feed.content.as_deref()?.profile())?;
    let weapon = selected_special_weapon(feed, *key)?;
    let label = weapon.raw.quoted("hotkeyLabel").map(str::trim).filter(|label| !label.is_empty());
    let hotkey = label.map(str::to_owned);
    Some(super::super::stock::tooltip_text::StockTip::Special { hotkey, requirements: weapon_requirements(feed, weapon), cost: replacement_cost(feed, weapon) })
}

/// What a replacement weapon's button lists as its cost in Fleet Operations 4 and Roots: per entry the
/// amount the player must have (`required*`) where it is above zero, else the cost, in the hooks' order
/// (read from the hooks, static). The four resources, required or cost, are shown times the player's cost
/// multiplier; crew and officers as written (the same). The other games list none.
fn replacement_cost(feed: &HudFeed, weapon: &sta_content::WeaponDef) -> Vec<crate::ui::hud::stock::tooltip_text::CostPart> {
    use crate::ui::hud::stock::tooltip_text::{CostPart, Shown};
    use sta_content::Profile;
    let listed = feed.content.as_deref().is_some_and(|db| match db.profile() {
        Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::Native => false,
    });
    let Some(replace) = weapon.replace.as_ref().filter(|_| listed) else { return Vec::new() };
    let options = &replace.options;
    let names = resource_model(feed);
    let first = |required: f32, cost: f32| if required > 0.0 { required } else { cost };
    let (required, cost) = (feed.view.build_cost(feed.player, &options.required), feed.view.build_cost(feed.player, &options.cost));
    let resource = |slot: usize, key: &'static str| (key, names.name(slot).to_lowercase(), first(required[slot].to_f32(), cost[slot].to_f32()));
    [
        resource(0, "GUI_CP_DILITHIUM_RES"),
        resource(1, "GUI_CP_LATINUM_RES"),
        resource(2, "GUI_CP_METAL_RES"),
        resource(3, "GUI_CP_BIOMATTER_RES"),
        ("GUI_CP_CREW_RES", "crew".into(), first(options.required_crew as f32, options.crew_cost.to_f32())),
        ("GUI_CP_OFFICER_RES", "officers".into(), replace.required_officers.unwrap_or(0).max(0) as f32),
    ]
    .into_iter()
    .filter(|(_, _, amount)| *amount != 0.0)
    .map(|(key, fallback, amount)| CostPart { compact: None, key: key.into(), fallback, amount, shown: Shown::NonZero })
    .collect()
}

/// The fleet limit `def` counts against, for its tooltip: a cap file with a limit above zero and a text
/// (read from the hook, static).
fn fleet_cap_line(feed: &HudFeed, db: &ContentDb, def: &UnitDef, race: &str) -> Option<crate::ui::hud::stock::tooltip_text::FleetCapLine> {
    let cap = db.tech_tree()?.own_fleet_cap(def).filter(|cap| cap.max > 0)?;
    let sums = cap.fleet_cap_use(&tech_state(feed, db, race, feed.player), &def.odf.to_ascii_lowercase());
    let text = cap.text_for(&sums);
    (!text.is_empty()).then(|| crate::ui::hud::stock::tooltip_text::FleetCapLine { text: text.to_owned(), sums })
}

/// What the player's technology still lacks for `weapon`, by the technology tree.
fn weapon_requirements(feed: &HudFeed, weapon: &sta_content::WeaponDef) -> Vec<Unmet> {
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    let race = feed.selected_units().first().and_then(|unit| feed.def(unit)).map_or("", |def| def.race.as_str());
    match db.tech_tree().map(|tree| tree.availability(&weapon.odf, &tech_state(feed, db, race, feed.player))) {
        Some(Availability::Locked { unmet, .. }) => unmet.into_iter().map(|unmet| name_requirement(db, &feed.texts, unmet)).collect(),
        _ => Vec::new(),
    }
}

/// Index of the first build item that is not locked whose hotkey label names a key `pressed` reports.
pub(in crate::ui::hud) fn build_item_for_key<'a>(
    items: impl IntoIterator<Item = (Look, Option<&'a str>)>,
    pressed: impl Fn(bevy::input::keyboard::KeyCode) -> bool,
) -> Option<usize> {
    items.into_iter().position(|(look, label)| look != Look::Locked && label.and_then(hotkey_of_label).is_some_and(&pressed))
}

/// The build item of `builder` that the hotkey press selects: the same [`Act::Build`] a click on its button gives.
pub(in crate::ui::hud) fn build_item_hotkey(feed: &HudFeed, builder: &UnitView, pressed: impl Fn(bevy::input::keyboard::KeyCode) -> bool) -> Option<Act> {
    let buttons = build_item_buttons(feed, builder);
    let db = feed.content.as_deref()?;
    let labels = buttons.iter().map(|(_, b)| {
        let label = match &b.act {
            Act::Build { what, .. } => db.unit(*what).and_then(|d| hotkey_label(db, d)),
            _ => None,
        };
        (b.look, label)
    });
    build_item_for_key(labels, pressed).map(|i| buttons[i].1.act.clone())
}

/// What the Armada II stock tooltip of a build item is made of: the class's `tooltip`, `verboseTooltip`
/// (never `verbose`, a command definition's key) and `hotkeyLabel` keys and its costs in the fixed order dilithium, metal, latinum, biomatter, crew,
/// officers (keys `GUI_CP_*_RES`; read from the executable, static; the composition measured at one window
/// size). The officer word is the text of the player's race's `officerRes` key.
///
/// Roots (read from the executable, static): the five costs before the officers are listed when they are
/// not zero, so negative costs show; the officer cost stays listed only above zero. Its build-tooltip mode
/// ([`sta_content::BuildTimeTooltip`], the `cfgBUILDTIME_TOOLTIP` entry) adds a build-time entry with the
/// item's build time for the user's team, scaled by the game-setup modifier where the item's class takes it
/// and truncated to whole seconds (listed in the short form when the time as read is not zero, in the
/// verbose form when it is not below [`ROOTS_VERBOSE_BUILD_TIME_MIN`]), or shows the officer cost times the
/// game-setup modifier, truncated (no class test, exempt name or computer factor). STA64's own: the
/// build-time entry follows the officer entry in the cost line's form (not measured).
pub(in crate::ui::hud) fn build_tip_parts(feed: &HudFeed, what: ContentKey, requirements: &[Unmet]) -> Option<crate::ui::hud::stock::tooltip_text::BuildTipParts> {
    use crate::ui::hud::stock::tooltip_text::{BuildTipParts, CostPart, Shown};
    use sta_content::BuildTimeTooltip;
    let db = feed.content.as_deref()?;
    let def = db.unit(what)?;
    let names = resource_model(feed);
    let key = |k: &str| def.raw.quoted(k).map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned);
    // The officer word is the user team's race's `officerRes`, not the builder's (read from the executable, static).
    let player_race = feed.view.attrs.seats.iter().find(|s| s.player == feed.player).and_then(|s| s.race.as_deref()).unwrap_or("");
    let officers = crate::ui::hud::officer_text::res_key(Some(db), player_race);
    // Roots: the user team's race may call biomatter by its other name (read from the executable, static).
    let biomatter = if feed.alternative_biomatter() { "GUI_CP_BIOMA_ALT_RES" } else { "GUI_CP_BIOMATTER_RES" };
    let roots = db.profile() == sta_content::Profile::Fo4;
    let cost_shown = if roots { Shown::NonZero } else { Shown::AboveZero };
    // The resource and crew costs are the user team's, from the same getters a build is charged by;
    // officers are the class's own (read from the executable and the hooks, static).
    let paid = feed.view.build_cost(feed.player, &def.build.cost);
    let slot = |slot: usize, key: &'static str| CostPart {
        compact: None,
        key: key.into(),
        fallback: names.name(slot).to_lowercase(),
        amount: paid.get(slot).map_or(0.0, |c| c.to_f32()),
        shown: cost_shown,
    };
    let build_seconds = if db.rules().a2fo_build_tooltips() {
        let hz = u64::from(sta_core::TICK_HZ);
        u32::try_from(def.build.ticks.saturating_add(hz / 2) / hz).ok()
    } else {
        None
    };
    let mode = db.rules().build_time_tooltip(db.profile());
    // The engine's modifier is 1 where the match leaves it at the default.
    let setup = feed.view.attrs.build_time_factor.unwrap_or(1.0);
    let raw_officers = def.build.officers.to_f32();
    let officer_part = CostPart {
        compact: None,
        key: officers.into(),
        fallback: "officers".into() /* STA64's own fallback word */,
        amount: if mode == BuildTimeTooltip::ScaledOfficers { (f64::from(raw_officers) * f64::from(setup)).trunc() as f32 } else { raw_officers },
        shown: Shown::Forms { short: raw_officers > 0.0, verbose: raw_officers > 0.0 },
    };
    let mut cost = vec![
        slot(0, "GUI_CP_DILITHIUM_RES"),
        slot(2, "GUI_CP_METAL_RES"),
        slot(1, "GUI_CP_LATINUM_RES"),
        slot(3, biomatter),
        CostPart { compact: None, key: "GUI_CP_CREW_RES".into(), fallback: "crew".into(), amount: paid_crew(feed, def), shown: cost_shown },
        officer_part,
    ];
    if let Some(extra) = db.extra_resources() {
        // Cost order differs from the panel's. Native names and compact icons are also race-specific.
        for (part, panel) in cost.iter_mut().zip([2, 4, 3, 5, 0, 1]) {
            let text = extra.text(player_race, panel);
            if let Some(name) = text.and_then(|t| t.name.as_ref()) {
                part.key = name.clone().into();
                part.fallback.clone_from(name);
            }
            part.compact = text.and_then(|t| t.icon.clone()).or_else(|| sta_content::resources::extra::ICONS[panel].map(str::to_owned));
        }
        if db.rules().a2fo_build_tooltips() {
            for (index, default) in sta_content::resources::extra::NAMES.iter().enumerate() {
                let panel = 6 + index;
                let text = extra.text(player_race, panel);
                let name = text.and_then(|t| t.name.as_deref()).unwrap_or(default);
                let icon = text.and_then(|t| t.icon.as_deref()).or(sta_content::resources::extra::ICONS[panel]);
                cost.push(CostPart { key: name.to_owned().into(), fallback: name.to_owned(), compact: icon.map(str::to_owned),
                    amount: paid.get(4 + index).map_or(0.0, |c| c.to_f32()), shown: Shown::AboveZero });
            }
        }
    }
    if mode == BuildTimeTooltip::BuildTime {
        let raw = def.build.seconds().unwrap_or(def.build.ticks as f32 / sta_core::TICK_HZ as f32);
        let raw_is_zero = def.build.seconds_bits.map_or(def.build.ticks == 0, |bits| bits == 0);
        // The user's team is never a computer team, so only the game-setup modifier applies.
        let scaled = if def.build.setup_scale.build { raw * setup } else { raw };
        cost.push(CostPart {
            compact: None,
            key: ROOTS_BUILD_TIME_KEY.into(),
            fallback: "build time".into() /* STA64's own fallback word */,
            amount: scaled.trunc(),
            shown: Shown::Forms { short: !raw_is_zero, verbose: raw >= ROOTS_VERBOSE_BUILD_TIME_MIN },
        });
    }
    // The limit's own text says what its "full" line would; another list's line stays.
    let fleet_cap = fleet_cap_line(feed, db, def, player_race);
    let told = def.fleet_cap.as_ref().filter(|_| fleet_cap.is_some()).map(|cap| cap.name.as_str());
    let requirements = requirements.iter().filter(|unmet| !matches!(unmet, Unmet::CapacityFull(name) if told == Some(name.as_str()))).cloned().collect();
    Some(BuildTipParts {
        tooltip: key("tooltip").unwrap_or_else(|| format!("Build {}", def.odf)),
        verbose: key("verboseTooltip"),
        hotkey: hotkey_label(db, def).map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned),
        requirements,
        build_seconds,
        cost,
        fleet_cap,
    })
}

/// The string-table key of the Roots build-time entry's name (read from the executable, static).
pub(super) const ROOTS_BUILD_TIME_KEY: &str = "GUI_CP_BUILDTIME_RES";

/// The Roots verbose build tooltip lists the build-time entry only for a build time, as read, not below
/// this many seconds (read from the executable, static).
const ROOTS_VERBOSE_BUILD_TIME_MIN: f32 = 0.2;

fn name_requirement(db: &ContentDb, texts: &sta_content::strings::StringTable, mut requirement: Unmet) -> Unmet {
    if let Unmet::Missing(odf) | Unmet::Unobtainable(odf) | Unmet::Forbidden(odf) = &mut requirement
        && let Some(caption) = db.key(odf).and_then(|key| db.unit(key))
            .and_then(|def| craft_names::unit_name(def).map(|name| texts.get_or_key(name)).or_else(|| def.raw.quoted("tooltip")))
            .map(str::trim).filter(|caption| !caption.is_empty())
    {
        *odf = caption.to_owned();
    }
    requirement
}

pub(super) fn cost_text(cost: &[f32], names: &ResourceModel) -> String {
    let parts: Vec<String> = cost.iter().enumerate().filter(|(_, c)| **c > 0.0).map(|(i, c)| format!("{} {}", *c as i64, names.material_name(i))).collect();
    if parts.is_empty() { "free".into() } else { parts.join(", ") }
}

/// The crew the player's team pays for a build of `def`: its class's `crewCost`, or none when the team's race pays no
/// crew (`usesCrew`).
fn paid_crew(feed: &HudFeed, def: &sta_content::UnitDef) -> f32 {
    if feed.view.uses_crew(feed.player) { def.crew.to_f32() } else { 0.0 }
}

pub(super) fn build_cost_text(cost: &[f32], names: &ResourceModel, crew: f32, officers: f32) -> String {
    let resources = cost_text(cost, names);
    let mut parts = Vec::new();
    if resources != "free" {
        parts.push(resources);
    }
    if crew > 0.0 {
        parts.push(format!("{} crew", crew as i64));
    }
    if officers > 0.0 {
        parts.push(format!("{} officers", officers as i64));
    }
    if parts.is_empty() { "free".into() } else { parts.join(", ") }
}

/// A build icon follows the resolved model basename before the ODF stem.
pub(in crate::ui::hud) fn build_sprite_names(model: &str, odf: &str) -> Vec<String> {
    let mut names = Vec::new();
    for source in [model, odf] {
        let basename = source.rsplit(['/', '\\']).next().unwrap_or(source).trim();
        let stem = match basename.rsplit_once('.') {
            Some((stem, ext)) if ["sod", "odf", "glb", "gltf", "m3d"].iter().any(|known| ext.eq_ignore_ascii_case(known)) => stem,
            _ => basename,
        };
        if !stem.is_empty() {
            let name = format!("b_{stem}");
            if !names.iter().any(|old: &String| old.eq_ignore_ascii_case(&name)) {
                names.push(name);
            }
        }
    }
    names
}

/// The first selected own unit that can build: the grid's builder.
pub fn builder(feed: &HudFeed) -> Option<&UnitView> {
    feed.selected_units().into_iter().find(|u| u.owner == feed.player && finished(u) && feed.def(u).is_some_and(|d| !d.build.list.is_empty() || !d.research_build.is_empty()))
}

pub(super) fn build_enabled(feed: &HudFeed, caps: &commands::Capabilities) -> bool {
    if caps.build { return true; }
    let own: Vec<_> = feed.selected_units().into_iter().filter(|u| u.owner == feed.player).collect();
    !own.is_empty() && own.iter().all(|u| {
        finished(u) && !u.flags.contains(sta_sim::view::UnitFlags::BUILDING)
            && feed.def(u).is_some_and(|d| !d.build.list.is_empty() || !d.research_build.is_empty())
    })
}

/// The build buttons of the selected builder with the build cell each sits in (`BuildItem::slot`),
/// the buttons' own `cell` unset: the stock HUDs place them themselves.
pub(in crate::ui::hud) fn build_buttons_by_slot(feed: &HudFeed) -> Vec<(usize, Button)> {
    if feed.own_selection().is_empty() {
        return Vec::new();
    }
    let builder = build_enabled(feed, &commands::shared(feed)).then(|| builder(feed)).flatten();
    builder.map(|b| build_item_buttons(feed, b)).unwrap_or_default()
}

/// The empty build cells of the selected builder's page (a text tree's unbuildable items).
pub(in crate::ui::hud) fn build_holes_of(feed: &HudFeed) -> Vec<usize> {
    if feed.own_selection().is_empty() {
        return Vec::new();
    }
    let builder = build_enabled(feed, &commands::shared(feed)).then(|| builder(feed)).flatten();
    builder.map(|b| build_holes(feed, b)).unwrap_or_default()
}

/// How many empty build cells lie below a build button's own cell, given the empty cells
/// (`holes`): a stock palette that packs its buttons adds this to the button's place in the list.
/// A build button is found by its cell in the full-capacity grid. Zero for any other button.
pub(in crate::ui::hud) fn holes_before(button: &Button, holes: &[usize]) -> usize {
    let Act::Build { .. } = button.act else { return 0 };
    let slot = button.cell - usize::from(button.cell > CANCEL_CELL) - usize::from(button.cell > BACK_CELL);
    holes.iter().filter(|h| **h < slot).count()
}
