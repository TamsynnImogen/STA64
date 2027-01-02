//! Toggle commands (`isToggle`) and the command hotkey table (`commandHotkeys`) of the Armada II family's palette.
//!
//! Rules, read from the executable, static; the same routines in every Armada II family profile, Armada I reads
//! neither key:
//! - A command button is drawn active by a rule per command, and only these commands have one: transport (while any
//!   selected unit that takes the command is transporting), recrew (while every station it acts on recrews), the
//!   alerts, the attack modes, both autonomy groups and priority repair (while every unit that takes the command is
//!   at it; `orders::Kind::active`). No other command button is ever active.
//! - A press (click or key) on a command that sets `isToggle` while its button is active passes at once, with no
//!   target, and gives the command with an "off" parameter: the running action stops. STA64 gives that as an "off"
//!   order per command ([`off_order`]); a toggle command STA64 has no off order for presses as usual.
//! - The command list's hotkey table pairs an input action label with a command. A key press runs every pair whose
//!   key is pressed through the same check a button press takes, so a command with no button in any menu can still
//!   be given by key. A pair whose command is unknown is skipped. With a table loaded, the table alone gives the
//!   palette commands' keys.
//! - A pair's label is a control of the install's input map (`input::input_map`), looked up with case ignored; a
//!   label the map lacks is never pressed. The control is pressed on the frame its chord becomes true, or, when the
//!   label is one of the engine's held controls (`input_map::HELD_CONTROLS`), on every frame its chord holds, so the
//!   pair's command is given again each frame (read from the executable, static); STA64 repeats only a map pick
//!   ([`Fire`]). STA64's
//!   own additions: where the player rebound the order key a label stands for, that key gives the pair instead; an
//!   install without an input map keeps STA64's own order keys for the labels it knows (and no key for the rest).
//!   The stop command also keeps them when the map gives its label no control STA64 can press.

use bevy::prelude::{ButtonInput, KeyCode, MouseButton};
use sta_sim::EntityId;
use sta_sim::command::{CommandKind, Order};

use super::commands::{CommandHotkey, NativeCommands};
use super::{StockState, UiProfile, metadata, orders};
use crate::input::input_map::{Control, DoubleClicks, InputMap, MapControls, OrderControls, StopControls};
use crate::input::map_keys::FileControls;
use crate::shared::keys::{Action, KeyBindings};
use crate::ui::hud::model::{Act, Page, TargetMode, UnitOrder};
use crate::ui::hud::{HudFeed, commands};

/// The input action labels of the original's controls table that stand for one of STA64's own order keys, with that
/// key's action (lookup names of the original's input map; read from the executable and data, static). They give
/// the player's rebinding of that key, and the key itself when the install has no input map.
fn label_action(label: &str) -> Option<Action> {
    Some(match label {
        "transport" => Action::Transport,
        "attack" => Action::Attack,
        "guard" => Action::Guard,
        "patrol" => Action::Patrol,
        "repair" => Action::Repair,
        "priorityRepair" => Action::PriorityRepair,
        "scout" => Action::Scout,
        "searchAndDestroy" => Action::Search,
        "decomm" => Action::Decommission,
        "recrew" => Action::Recrew,
        "stop" => Action::Stop,
        _ => return None,
    })
}

/// The HUD acts a command record can stand for, in the order a key looks them up (an immediate order before the
/// map pick of the same command).
fn shared_acts() -> [Act; 20] {
    [
        Act::Target(TargetMode::Move), Act::Target(TargetMode::Attack), Act::Target(TargetMode::Guard),
        Act::Target(TargetMode::Patrol), Act::Target(TargetMode::Mine), Act::Target(TargetMode::Rally),
        Act::Target(TargetMode::Colonize), Act::Target(TargetMode::Transport), Act::Target(TargetMode::TransportAttack),
        Act::Order(UnitOrder::Repair), Act::Order(UnitOrder::PriorityRepair), Act::Order(UnitOrder::Scout),
        Act::Order(UnitOrder::SearchAndDestroy), Act::Target(TargetMode::RepairOther), Act::Target(TargetMode::Decommission),
        Act::Target(TargetMode::TradeSource), Act::Target(TargetMode::TradeDestination), Act::Stop, Act::Recrew,
        Act::CancelBuild,
    ]
}

/// The act a press of the command `stem` gives: the one its button would carry.
fn command_act(native: &NativeCommands, stem: &str) -> Option<Act> {
    let record = native.commands.get(stem)?;
    if orders::Kind::read(record).is_some() {
        return Some(Act::NativeOrder(stem.to_owned()));
    }
    shared_acts().into_iter().find(|act| metadata(native, act).is_some_and(|meta| meta.odf == record.odf))
}

/// The stock palette's command data, when the HUD shows an Armada II family palette.
pub(super) fn palette(state: Option<&StockState>) -> Option<&StockState> {
    state.filter(|state| state.loaded && state.profile != Some(UiProfile::Armada1))
}

/// Whether the loaded palette's menu `id` is the AI menu.
pub(in crate::ui::hud) fn ai_menu(stock: &StockState, id: u32) -> bool {
    stock.native.menu_name(id).is_some_and(|name| name.eq_ignore_ascii_case("ai"))
}

/// The install's input map, when the HUD shows an Armada II family palette.
pub(in crate::ui::hud) fn input_map(state: Option<&StockState>) -> Option<&InputMap> {
    palette(state)?.native.input_map.as_ref()
}

/// The install's input map, when the HUD shows Armada I's palette.
pub(in crate::ui::hud) fn a1_input_map(state: Option<&StockState>) -> Option<&InputMap> {
    state.filter(|state| state.loaded && state.profile == Some(UiProfile::Armada1))?.native.input_map.as_ref()
}

/// What presses a pair of the command hotkey table.
#[derive(Debug, PartialEq)]
pub(in crate::ui::hud) enum Trigger<'a> {
    /// STA64's own key of an order action.
    Action(Action),
    /// The input map's control of the pair's label.
    Control(&'a Control),
}

/// One usable pair of the command hotkey table: the order action its label stands for (if any), what presses it and
/// the act it gives.
#[derive(Debug, PartialEq)]
pub(in crate::ui::hud) struct TableKey<'a> {
    pub action: Option<Action>,
    pub trigger: Trigger<'a>,
    pub act: Act,
}

impl TableKey<'_> {
    /// How the pair is pressed this frame: STA64's own key on its press; the input map's control as
    /// [`Control::fires`] gives it, a held control's later frames as [`Fire::Repeat`].
    pub(in crate::ui::hud) fn fires(&self, bindings: &KeyBindings, profile: sta_content::Profile, keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>, doubles: &DoubleClicks) -> Option<Fire> {
        match self.trigger {
            Trigger::Action(action) => bindings.game_just_pressed(action, profile, keys).then_some(Fire::Press),
            Trigger::Control(control) if control.just_pressed(keys, mouse, doubles) => Some(Fire::Press),
            Trigger::Control(control) => control.fires(keys, mouse, doubles).then_some(Fire::Repeat),
        }
    }
}

/// How a pair of the command hotkey table is pressed on a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui::hud) enum Fire {
    /// The frame its chord becomes true.
    Press,
    /// A later frame of a held control's chord. The original gives the command again on each; STA64 only re-arms a
    /// map pick then and gives no order and no toggle, so a held key does not send one sim command per drawn frame
    /// (STA64's own rule; [`Fire::repeats`]).
    Repeat,
}

impl Fire {
    /// Whether a repeat of a held pair still acts with `act`: only a map pick, armed again.
    pub(in crate::ui::hud) fn repeats(act: &Act) -> bool {
        matches!(act, Act::Target(_))
    }
}

/// The usable pairs of the install's command hotkey table, in file order. `None` when no table is loaded (no stock
/// palette, Armada I, or an install without a command list): the HUD's own key list applies then. The stop
/// command's pair is one of them only while the input map gives it a control STA64 can press and the player has not
/// rebound the stop key: else STA64's own stop keys give the stop (`hud::press`), so a press gives it once.
pub(in crate::ui::hud) fn hotkey_acts<'a>(state: Option<&'a StockState>, bindings: &KeyBindings) -> Option<Vec<TableKey<'a>>> {
    let native = &palette(state)?.native;
    let table = native.hotkeys.as_ref()?;
    Some(table.iter().filter_map(|pair| {
        let act = command_act(native, &pair.command)?;
        if act == Act::Stop {
            let control = usable_control(native, pair).filter(|_| !bindings.rebound(Action::Stop))?;
            return Some(TableKey { action: Some(Action::Stop), trigger: Trigger::Control(control), act });
        }
        let action = label_action(&pair.label);
        let trigger = match (action, &native.input_map) {
            (Some(action), _) if bindings.rebound(action) => Trigger::Action(action),
            (_, Some(map)) => Trigger::Control(map.control(&pair.label)?),
            (Some(action), None) => Trigger::Action(action),
            (None, None) => return None,
        };
        Some(TableKey { action, trigger, act })
    }).collect())
}

/// The palette's menus whose controls of the input map were pressed (Armada II family, `toggle_<menu>`; lookup names,
/// read from the executable, static): the same key opens the menu and goes back. Only a menu whose button the
/// palette's first page shows opens.
pub(in crate::ui::hud) fn menu_keys<'a>(
    stock: Option<&'a StockState>,
    feed: &'a HudFeed,
    page: Page,
    bindings: &'a KeyBindings,
    keys: &'a ButtonInput<KeyCode>,
    mouse: &'a ButtonInput<MouseButton>,
    doubles: &'a DoubleClicks,
) -> impl Iterator<Item = Act> + 'a {
    let map = stock.zip(input_map(stock));
    map.into_iter().flat_map(move |(stock, map)| {
        let profile = crate::input::rules::profile_of(feed.content.as_deref());
        let pressed = move |label: &str| map.control(label).is_some_and(|control| control.pressed_chords(keys, mouse, doubles)
            .any(|chord| !crate::input::input_map::plain_keys(chord).any(|key| bindings.player_gave(key, profile, keys))));
        let menus = ["orders", "ai", "trade"].into_iter().filter(move |name| pressed(&format!("toggle_{name}")))
            .filter_map(|name| stock.native.menu_id(name)).map(|id| (Act::OpenNativeMenu(id), Page::Native(id)));
        let formations = pressed("toggle_formations").then_some((Act::OpenFormations, Page::Formations));
        menus.chain(formations).filter_map(move |(open, to)| {
            if page == to { return Some(Act::Back); }
            super::palette::buttons(feed, Page::Top, &stock.native).iter().any(|b| b.act == open && b.look == crate::ui::hud::model::Look::Ready).then_some(open)
        })
    })
}

/// Whether `page` is a menu of the palette, which a command can close. STA64's own pages (diplomacy, the vessel log, a
/// yard's modules) are none.
pub(in crate::ui::hud) fn palette_menu(page: Page) -> bool {
    match page {
        Page::Build | Page::Formations | Page::Orders | Page::Native(_) => true,
        Page::Top | Page::Modules(_) | Page::Communications(_) | Page::VesselLog => false,
    }
}

/// The palette's commands that leave an open menu open (engine command names; read from the executable, static).
const KEEP_THE_MENU: [&str; 13] = [
    "RED_ALERT", "YELLOW_ALERT", "GREEN_ALERT", "BUY_RESOURCE", "SELL_RESOURCE",
    "SPECIAL_WEAPON_AUTONOMY_NONE", "SPECIAL_WEAPON_AUTONOMY_MED", "SPECIAL_WEAPON_AUTONOMY_HIGH",
    "MOVE_LOW", "MOVE_MED", "MOVE_HIGH", "RECYCLE_METAL", "RECYCLE_DILITHIUM",
];

/// Whether giving `act`, by its key or its button, closes the palette's open menu (Armada II family: every command
/// but [`KEEP_THE_MENU`]; read from the executable, static). The cancel command has a rule of its own (`hud::cancel`);
/// what is no palette command (a page button, a build item, a special weapon) closes nothing here.
pub(in crate::ui::hud) fn closes_menu(state: Option<&StockState>, act: &Act, page: Page) -> bool {
    palette_menu(page) && !matches!(act, Act::Cancel(_) | Act::CancelBuild)
        && palette(state).and_then(|state| metadata(&state.native, act))
            .is_some_and(|command| !KEEP_THE_MENU.iter().any(|name| command.command.eq_ignore_ascii_case(name)))
}

/// The input map's control of `pair`'s label, when STA64 can press it.
fn usable_control<'a>(native: &'a NativeCommands, pair: &CommandHotkey) -> Option<&'a Control> {
    native.input_map.as_ref()?.control(&pair.label).filter(|control| control.usable())
}

/// The input map's controls that press the stop command through the command hotkey table.
fn native_stop_controls(native: &NativeCommands) -> Vec<Control> {
    native.hotkeys.iter().flatten().filter(|pair| command_act(native, &pair.command) == Some(Act::Stop))
        .filter_map(|pair| usable_control(native, pair).cloned())
        .collect()
}

/// [`native_stop_controls`] of the palette shown.
pub(in crate::ui::hud) fn stop_controls(state: Option<&StockState>) -> Vec<Control> {
    palette(state).map(|state| native_stop_controls(&state.native)).unwrap_or_default()
}

/// The input map's controls of the table's other pairs that stand for one of STA64's own order keys, by action.
fn native_order_controls(native: &NativeCommands) -> OrderControls {
    let mut orders: Vec<(Action, Vec<Control>)> = Vec::new();
    for pair in native.hotkeys.iter().flatten() {
        let Some(action) = label_action(&pair.label).filter(|&action| action != Action::Stop) else { continue };
        let Some(control) = usable_control(native, pair).filter(|_| command_act(native, &pair.command).is_some()) else { continue };
        match orders.iter_mut().find(|(a, _)| *a == action) {
            Some((_, controls)) if controls.contains(control) => {}
            Some((_, controls)) => controls.push(control.clone()),
            None => orders.push((action, vec![control.clone()])),
        }
    }
    OrderControls(orders)
}

/// [`native_order_controls`] of the palette shown.
pub(in crate::ui::hud) fn order_controls(state: Option<&StockState>) -> OrderControls {
    palette(state).map(|state| native_order_controls(&state.native)).unwrap_or_default()
}

/// The controls a match on `vfs` would have, for the front end's Controls page (no HUD is loaded there yet).
pub(crate) fn installed_map_controls(vfs: &sta_vfs::Vfs, profile: Option<UiProfile>) -> MapControls {
    let Some(profile) = profile.filter(|profile| profile.is_stock()) else { return MapControls::default() };
    let native = NativeCommands::load(vfs);
    let file = native.input_map.as_ref().map(|map| FileControls::of(map, sta_content::Profile::detect(vfs))).unwrap_or_default();
    if profile == UiProfile::Armada1 {
        return MapControls { file, ..MapControls::default() };
    }
    let specials = native.input_map.as_ref().map(super::super::special_hotkeys::controls_of).unwrap_or_default();
    MapControls { stop: StopControls(native_stop_controls(&native)), orders: native_order_controls(&native), specials, file }
}

/// The own selected units that are transporting.
fn transporting(feed: &HudFeed) -> Vec<EntityId> {
    feed.own_selection().into_iter()
        .filter(|id| feed.view.transport_rows.binary_search_by_key(id, |row| row.0).is_ok())
        .collect()
}

/// Whether the Armada II family palette draws the transport button active: some selected unit the command takes is
/// transporting. INTERIM: the engine also asks each unit whether the command is enabled for it, which STA64 does not
/// model here.
pub(in crate::ui::hud) fn transport_active(state: Option<&StockState>, feed: &HudFeed) -> bool {
    palette(state).is_some_and(|state| {
        feed.content.is_some() && !commands::rules::TransportCommand::is_rail(feed)
            && !transporting(&super::action_feed(Some(state), feed, &Act::Target(TargetMode::Transport))).is_empty()
    })
}

/// The order a toggle command gives when pressed while its button is active, by command name (the engine's command
/// names). The original gives the command itself with an "off" parameter; these are STA64's orders for that.
fn off_order(feed: &HudFeed, command: &str) -> Option<(CommandKind, Vec<EntityId>)> {
    let units = match command.to_ascii_uppercase().as_str() {
        "TRANSPORT" => transporting(feed),
        "RECREW" => {
            let stations = commands::recrew_stations(feed, &feed.own_selection());
            if !super::recrew_lit(&feed.view, &stations) { return None }
            return Some((CommandKind::Order(Order::Recrew { units: stations.clone(), on: Some(false) }), stations));
        }
        _ => return None,
    };
    (!units.is_empty()).then(|| (CommandKind::Order(Order::StopTransport { units: units.clone() }), units))
}

/// The "off" order of a press on `act`, when its command is a toggle whose button is active. Armada I has no command
/// data: its transport button stops a running transport by its own rule (`commands::rail_transport`, measured).
pub(in crate::ui::hud) fn toggle_off(state: Option<&StockState>, feed: &HudFeed, act: &Act) -> Option<(CommandKind, Vec<EntityId>)> {
    if *act == Act::Target(TargetMode::Transport) {
        let stop = commands::rail_transport(feed).stop;
        if !stop.is_empty() {
            return Some((CommandKind::Order(Order::StopTransport { units: stop.clone() }), stop));
        }
    }
    let state = palette(state)?;
    let record = metadata(&state.native, act).filter(|record| record.is_toggle)?;
    off_order(&super::action_feed(Some(state), feed, act), &record.command)
}
