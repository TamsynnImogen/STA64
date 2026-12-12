//! Toggle commands (`isToggle`) and the command hotkey table (`commandHotkeys`) of the Armada II family's palette.
//!
//! Rules, read from the executable, static; the same routines in every Armada II family profile, Armada I reads
//! neither key:
//! - A command button is drawn active by a rule per command. The transport button is active while any selected
//!   unit that takes the command is transporting; the recrew button while every station it acts on recrews.
//! - A press (click or key) on a command that sets `isToggle` while its button is active passes at once, with no
//!   target, and gives the command with an "off" parameter: the running action stops. STA64 gives that as an "off"
//!   order per command ([`off_order`]); a toggle command STA64 has no off order for presses as usual (INTERIM: which
//!   other commands the original treats as active is not measured).
//! - The command list's hotkey table pairs an input action label with a command. A key press runs every pair whose
//!   key is pressed through the same check a button press takes, so a command with no button in any menu can still
//!   be given by key. A pair with an unknown label or command is skipped. With a table loaded, the table alone gives
//!   the palette commands' keys.

use sta_sim::EntityId;
use sta_sim::command::{CommandKind, Order};

use super::commands::NativeCommands;
use super::{StockState, UiProfile, metadata, orders};
use crate::input::keys::Action;
use crate::ui::hud::model::{Act, TargetMode, UnitOrder};
use crate::ui::hud::{HudFeed, commands};

/// The input action labels of the original's controls table that STA64 binds to a key of its own, with that key's
/// action (lookup names of the original's input map; read from the executable and data, static). Labels STA64 has
/// no key action for yet are skipped like unknown ones. The stop label is left out: STA64's own stop key
/// (`input::orders`) already gives it.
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
        _ => return None,
    })
}

/// The key actions whose commands come from the hotkey table when the install has one.
pub(in crate::ui::hud) fn table_action(action: Action) -> bool {
    matches!(action, Action::Transport | Action::Attack | Action::Guard | Action::Patrol | Action::Repair
        | Action::PriorityRepair | Action::Scout | Action::Search | Action::Decommission | Action::Recrew)
}

/// The HUD acts a command record can stand for, in the order a key looks them up (an immediate order before the
/// map pick of the same command).
fn shared_acts() -> [Act; 19] {
    [
        Act::Target(TargetMode::Move), Act::Target(TargetMode::Attack), Act::Target(TargetMode::Guard),
        Act::Target(TargetMode::Patrol), Act::Target(TargetMode::Mine), Act::Target(TargetMode::Rally),
        Act::Target(TargetMode::Colonize), Act::Target(TargetMode::Transport), Act::Target(TargetMode::TransportAttack),
        Act::Order(UnitOrder::Repair), Act::Order(UnitOrder::PriorityRepair), Act::Order(UnitOrder::Scout),
        Act::Order(UnitOrder::SearchAndDestroy), Act::Target(TargetMode::RepairOther), Act::Target(TargetMode::Decommission),
        Act::Target(TargetMode::TradeSource), Act::Target(TargetMode::TradeDestination), Act::Stop, Act::Recrew,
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
fn palette(state: Option<&StockState>) -> Option<&StockState> {
    state.filter(|state| state.loaded && state.profile != Some(UiProfile::Armada1))
}

/// The key actions and acts of the install's command hotkey table, in file order. `None` when no table is loaded (no
/// stock palette, Armada I, or an install without a command list): the HUD's own key list applies then.
pub(in crate::ui::hud) fn hotkey_acts(state: Option<&StockState>) -> Option<Vec<(Action, Act)>> {
    let native = &palette(state)?.native;
    let table = native.hotkeys.as_ref()?;
    Some(table.iter().filter_map(|pair| Some((label_action(&pair.label)?, command_act(native, &pair.command)?))).collect())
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
        feed.content.as_deref().is_some_and(|db| db.profile() != sta_content::Profile::Sta1Classic)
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
