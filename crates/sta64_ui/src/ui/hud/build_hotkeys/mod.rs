//! Build keys of the install's input map. The rules below are the Armada II family's (stock Armada II, Fleet Operations
//! 3.x, Fleet Operations 4, Roots); Armada I's follow them.
//!
//! Rules (read from the executables and the hooks, static; not seen in a running game). What differs between the games
//! is in [`rules`]:
//! - An item's key is an input map control whose label is [`BUILD_HOTKEY_PREFIX`] followed by the item's ODF name (case
//!   ignored). Nothing else gives it: an item without a control has no key, and the class's `hotkeyLabel` is only the
//!   text its tooltip shows. The control is pressed on the frame its chord becomes true, once.
//! - A press acts whatever menu is open, while the match runs. The first selected unit must be a producer that has the
//!   item on its build list, and the item must be one a click on its button could build: allowed by the technology tree
//!   and not hidden. What it costs is not asked; the queue deals with that, as after a click.
//! - Every selected producer that can build the item gets one. An item that needs a site starts the placement instead,
//!   and only when one unit is selected.
//! - No key excludes another: every item whose control the press fires is built, after the palette commands on the same
//!   key and before the special weapons.
//! - An open build menu stays open when the first unit is a yard; a construction ship's, an evolving craft's, and that of
//!   a class whose flags give it the research or the evolve menu, closes. So does any other menu of the palette but the AI menu ([`closes`]).
//!
//! Armada I (read from the executable, static; not seen in a running game): a build action of the input map builds, at
//! the selected producer, the first class of its build list whose `keymapLabel` is the action's own name, exact in case,
//! when that class has a button that is not greyed. A yard at work takes it into its queue; only one that is being
//! destroyed refuses. The original has a fixed list of
//! such actions; STA64 takes any control of the map whose label a class names. Whether a press closes a menu is not read:
//! it stays.
//!
//! STA64's own: a key the player bound to an action under Controls gives that action and no build; on any other key a
//! selected producer's item takes the key from STA64's own fixed keys ([`BuildKeys`]). Yard routing
//! (`A2FOMultiYardBuild`) sends the press to one yard, as it does a click. Without a loaded input map the build page's
//! keys come from `hotkeyLabel` (`model::build_item_hotkey`).

pub(crate) mod rules;

use bevy::prelude::*;
use sta_sim::UnitView;
use sta_sim::command::CommandKind;

use super::special_hotkeys::{named_controls, own_selection};
use super::stock::{StockState, toggles};
use super::{Act, HudFeed, Page, model, yard_routing};
use crate::input::input_map::{Control, DoubleClicks, InputMap};
use crate::shared::keys::{BuildKeys, KeyBindings};
use rules::{BuildKeyRules, MixedProducers};

/// The label prefix of an item's control in the input map; the rest of the label is the item's ODF name (lookup prefix
/// of the Armada II family's palette; read from the executable, static).
pub(crate) const BUILD_HOTKEY_PREFIX: &str = "bc_";

/// The input map that gives the build keys, and how its controls name the items.
pub(super) enum Source<'a> {
    /// By the item's ODF name, with the game's rules (Armada II family).
    Item(&'a InputMap, &'static BuildKeyRules),
    /// By the item's `keymapLabel` (Armada I).
    Label(&'a InputMap),
}

/// `None` where `hotkeyLabel` gives the build page's keys.
pub(super) fn source<'a>(stock: Option<&'a StockState>, feed: &HudFeed) -> Option<Source<'a>> {
    let profile = feed.content.as_deref()?.profile();
    if let Some(map) = toggles::a1_input_map(stock) {
        return rules::keymap_labels(profile).then_some(Source::Label(map));
    }
    Some(Source::Item(toggles::input_map(stock)?, BuildKeyRules::of(profile)?))
}

/// The state of the keys and buttons, and what the player bound.
pub(super) struct Input<'a> {
    pub keys: &'a ButtonInput<KeyCode>,
    pub mouse: &'a ButtonInput<MouseButton>,
    pub doubles: &'a DoubleClicks,
    pub bindings: &'a KeyBindings,
}

/// The plain keys of `control`'s chords that became true this frame, `None` when none did. A chord with a key the
/// player gave an action is that action's.
fn fired(control: &Control, feed: &HudFeed, input: &Input) -> Option<Vec<KeyCode>> {
    let profile = feed.content.as_deref()?.profile();
    let mut keys = None;
    for chord in control.pressed_chords(input.keys, input.mouse, input.doubles) {
        let plain: Vec<_> = crate::input::input_map::plain_keys(chord).collect();
        if !plain.iter().any(|&key| input.bindings.player_gave(key, profile, input.keys)) {
            keys.get_or_insert_with(Vec::new).extend(plain);
        }
    }
    keys
}

/// The items whose control became pressed this frame, in map order, each with the plain keys of the chords that did.
fn pressed(map: &InputMap, feed: &HudFeed, input: &Input) -> Vec<(String, Vec<KeyCode>)> {
    named_controls(map, BUILD_HOTKEY_PREFIX).into_iter()
        .filter_map(|(control, item)| Some((item, fired(control, feed, input)?))).collect()
}

/// Armada I: the items the selected producer builds for the controls pressed this frame, in map order: the first class
/// of its build list whose `keymapLabel` is the control's label.
fn labelled<'a>(map: &InputMap, feed: &'a HudFeed, input: &Input) -> Vec<(&'a UnitView, &'a str, Vec<KeyCode>)> {
    let Some((db, producer)) = feed.content.as_deref().zip(model::builder(feed)) else { return Vec::new() };
    let Some(def) = feed.def(producer) else { return Vec::new() };
    map.controls().iter().filter_map(|control| {
        let keys = fired(control, feed, input)?;
        let item = def.build.list.iter().map(|item| item.odf.as_str())
            .find(|&odf| db.key(odf).and_then(|key| db.unit(key)).and_then(|item| item.raw.quoted("keymapLabel")) == Some(control.label.as_str()))?;
        Some((producer, item, keys))
    }).collect()
}

/// The selected producer whose class a press for `item` asks, `None` when the press does nothing whatever the item's
/// state: also for an item that needs a site while several units are selected.
fn asked<'a>(feed: &'a HudFeed, rules: &BuildKeyRules, item: &str) -> Option<&'a UnitView> {
    let own = own_selection(feed);
    let first = *own.first()?;
    if !model::produces(feed, first) {
        return None;
    }
    let other = own.iter().copied().rfind(|unit| unit.def != first.def && model::produces(feed, unit));
    let mixed = own.iter().any(|unit| unit.def != first.def);
    let research = feed.def(first).is_some_and(|def| def.class.0 == "research");
    let unit = match rules.mixed {
        MixedProducers::Refused if mixed => return None,
        MixedProducers::FirstThenLastOther if !research && !model::lists_item(feed, first, item) => other?,
        _ => first,
    };
    if own.len() > 1 && model::needs_site(feed, unit, item) {
        return None;
    }
    (model::lists_item(feed, unit, item) && has_keys(feed, rules, unit)).then_some(unit)
}

fn has_keys(feed: &HudFeed, rules: &BuildKeyRules, unit: &UnitView) -> bool {
    rules.module_yards || feed.def(unit).is_none_or(|def| def.class.0 != "buildyard")
}

/// The builds a press gives, each as a click on the item's button at that producer, in map and selection order.
/// `queued`: the commands not yet handed to the sim.
pub(super) fn presses(stock: Option<&StockState>, feed: &HudFeed, input: &Input, queued: &[CommandKind]) -> Vec<Act> {
    let (map, rules) = match source(stock, feed) {
        Some(Source::Item(map, rules)) => (map, rules),
        Some(Source::Label(map)) => return labelled(map, feed, input).into_iter()
            .filter_map(|(producer, item, _)| model::ready_item(feed, producer, item)).collect(),
        None => return Vec::new(),
    };
    let mut acts = Vec::new();
    for (item, _) in pressed(map, feed, input) {
        let Some(asked) = asked(feed, rules, &item) else { continue };
        let Some(act) = model::ready_item(feed, asked, &item) else { continue };
        if matches!(act, Act::Build { site: true, .. }) || yard_routing::routes(feed, queued) {
            acts.push(act);
        } else {
            acts.extend(own_selection(feed).into_iter().filter(|unit| has_keys(feed, rules, unit))
                .filter_map(|unit| model::ready_item(feed, unit, &item))
                .filter(|act| matches!(act, Act::Build { site: false, .. })));
        }
    }
    acts
}

/// Whether a press closes the open `page`. STA64's own pages (diplomacy, the vessel log, a yard's modules) stay.
pub(super) fn closes(stock: Option<&StockState>, feed: &HudFeed, page: Page, site: bool) -> bool {
    if !matches!(source(stock, feed), Some(Source::Item(..))) {
        return false;
    }
    match page {
        Page::Build => site || model::builder(feed).and_then(|first| feed.def(first))
            .is_some_and(|def| model::menu_of(def) != model::ItemMenu::Build),
        Page::Formations | Page::Orders => true,
        Page::Native(id) => !stock.is_some_and(|stock| toggles::ai_menu(stock, id)),
        Page::Top | Page::Refit(_) | Page::Modules(_) | Page::Communications(_) | Page::VesselLog => false,
    }
}

/// Forget the keys of the frame before.
pub(super) fn release_keys(mut taken: ResMut<BuildKeys>) {
    if !taken.0.is_empty() {
        taken.0.clear();
    }
}

/// Keep [`BuildKeys`] to the keys that, this frame, press an item of the selected producers. An item that cannot be
/// built now takes its key too.
#[allow(clippy::too_many_arguments)] // Bevy injects these system parameters.
pub(super) fn take_keys(
    feed: Res<HudFeed>,
    stock: Option<Res<StockState>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    doubles: Option<Res<DoubleClicks>>,
    bindings: Option<Res<KeyBindings>>,
    capture: Option<Res<crate::ui::theme::KitCapture>>,
    paused: Option<Res<crate::ui::ingame_menu::PlayerPause>>,
    mut taken: ResMut<BuildKeys>,
) {
    let (Some(keys), Some(bindings)) = (keys, bindings) else { return };
    if keys.get_just_pressed().next().is_none() || capture.is_some_and(|capture| capture.keyboard) || paused.is_some_and(|paused| paused.0) {
        return;
    }
    let Some(source) = source(stock.as_deref(), &feed) else { return };
    let (no_mouse, no_doubles) = Default::default();
    let input = Input { keys: &keys, mouse: mouse.as_deref().unwrap_or(&no_mouse), doubles: doubles.as_deref().unwrap_or(&no_doubles), bindings: &bindings };
    match source {
        Source::Item(map, rules) => for (item, keys) in pressed(map, &feed, &input) {
            if asked(&feed, rules, &item).is_some() {
                taken.0.extend(keys);
            }
        },
        Source::Label(map) => labelled(map, &feed, &input).into_iter().for_each(|(_, _, keys)| taken.0.extend(keys)),
    }
}
