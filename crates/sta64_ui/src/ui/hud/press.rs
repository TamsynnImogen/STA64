//! Presses: clicks on the command grid and the group tiles, and the hotkeys that stand for them.

use bevy::prelude::*;
use sta_sim::EntityId;
use sta_sim::command::{CommandKind, Order};

use super::model::{Act, HudFeed, Page, TargetMode, UnitOrder};
use super::panels::{GridCell, GroupTile};
use super::pick::{clear_order_targets, target_mode_available};
use super::super::theme::{ButtonClicked, ButtonKeyed};
use super::{HudState, avatar, build_hotkeys, cancel, commands, model, special_hotkeys, stock, yard_routing};
use crate::shared::i18n::{tr, trf};
use crate::shared::notices::{Notice, Severity};
use crate::shared::selection::OrderTargets;
use crate::sim_link::{CommandQueue, OrderIssued, OrderKind, Selection, SelectionChanged};

pub(super) fn rotate_placement(feed: &HudFeed, state: &mut HudState, keys: &ButtonInput<KeyCode>) -> bool {
    if !keys.just_pressed(KeyCode::KeyR)
        || keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::AltLeft,
            KeyCode::AltRight, KeyCode::SuperLeft, KeyCode::SuperRight])
    {
        return false;
    }
    let Some(armed) = state.placing.as_mut() else { return false };
    let eligible = feed.content.as_deref().zip(feed.view.unit(armed.builder)).is_some_and(|(db, builder)| {
        sta_sim::production::site::can_rotate(db, builder.def, armed.what)
    });
    if eligible {
        let step = if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) { 3 } else { 1 };
        armed.turns = (armed.turns + step) % 4;
    }
    eligible
}

/// The act a build hotkey presses this frame: the build key opens the build page of a selected builder (or
/// leaves it) unless the key presses an item (`build_keys`), and on the build page an item's own key (its
/// `hotkeyLabel`) builds that item where no input map gives the build keys (`build_hotkeys`).
fn build_hotkey_act(
    feed: &HudFeed,
    stock: Option<&stock::StockState>,
    state: &HudState,
    keys: &ButtonInput<KeyCode>,
    bindings: &crate::shared::keys::KeyBindings,
    build_keys: Option<&crate::shared::keys::BuildKeys>,
) -> Option<Act> {
    use crate::shared::keys::Action;
    let profile = feed.content.as_deref()?.profile();
    let builder = model::builder(feed).filter(|_| commands::shared(feed).build)?;
    if !build_keys.is_some_and(|build| build.take(Action::BuildMenu, bindings, profile)) && bindings.game_just_pressed(Action::BuildMenu, profile, keys) {
        return Some(if state.page == Page::Build { Act::Back } else { Act::OpenBuild });
    }
    (state.page == Page::Build && crate::shared::keys::plain_modifiers(keys) && build_hotkeys::source(stock, feed).is_none())
        .then(|| model::build_item_hotkey(feed, builder, |key| keys.just_pressed(key)))
        .flatten()
}

/// The palette's menus whose controls of the input map were pressed (Armada II family, `toggle_<menu>`; lookup names,
/// read from the executable, static): the same key opens the menu and goes back. Only a menu whose button the
/// palette's first page shows opens.
fn menu_keys<'a>(
    stock: Option<&'a stock::StockState>,
    feed: &'a HudFeed,
    page: Page,
    bindings: &'a crate::shared::keys::KeyBindings,
    keys: &'a ButtonInput<KeyCode>,
    mouse: &'a ButtonInput<MouseButton>,
    doubles: &'a crate::input::input_map::DoubleClicks,
) -> impl Iterator<Item = Act> + 'a {
    let map = stock.zip(stock::toggles::input_map(stock));
    map.into_iter().flat_map(move |(stock, map)| {
        let profile = crate::input::rules::profile_of(feed.content.as_deref());
        let pressed = move |label: &str| map.control(label).is_some_and(|control| control.pressed_chords(keys, mouse, doubles)
            .any(|chord| !crate::input::input_map::plain_keys(chord).any(|key| bindings.player_gave(key, profile, keys))));
        let menus = ["orders", "ai", "trade"].into_iter().filter(move |name| pressed(&format!("toggle_{name}")))
            .filter_map(|name| stock.native.menu_id(name)).map(|id| (Act::OpenNativeMenu(id), Page::Native(id)));
        let formations = pressed("toggle_formations").then_some((Act::OpenFormations, Page::Formations));
        menus.chain(formations).filter_map(move |(open, to)| {
            if page == to { return Some(Act::Back); }
            stock::palette::buttons(feed, Page::Top, &stock.native).iter().any(|b| b.act == open && b.look == model::Look::Ready).then_some(open)
        })
    })
}

/// Presses: grid cells and group tiles.
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // group related resources within Bevy's parameter limit
pub(super) fn press(
    mut clicks: MessageReader<ButtonClicked>,
    cells: Query<&GridCell>,
    tiles: Query<&GroupTile>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    bindings: Option<Res<crate::shared::keys::KeyBindings>>,
    (menu, mission_window, scene, profile, windows, capture, doubles): (
        Option<Res<crate::shared::run::InGameMenu>>,
        Option<Res<crate::shared::run::MissionWindow>>,
        Option<Res<crate::shared::run::MenuSceneOpen>>,
        Option<Res<crate::shared::ui_profile::UiProfile>>,
        Query<&Window, With<bevy::window::PrimaryWindow>>,
        Option<Res<crate::ui::theme::KitCapture>>,
        Option<Res<crate::input::input_map::DoubleClicks>>,
    ),
    (feed, stock, avatar, mouse, hovered, paused, build_keys): (
        Res<HudFeed>,
        Option<Res<stock::StockState>>,
        Option<Res<avatar::ChoiceState>>,
        Option<Res<ButtonInput<MouseButton>>>,
        Option<Res<crate::shared::selection::HoveredUnit>>,
        Option<Res<crate::ui::ingame_menu::PlayerPause>>,
        Option<Res<crate::shared::keys::BuildKeys>>,
    ),
    mut state: ResMut<HudState>,
    mut queue: ResMut<CommandQueue>,
    (mut issued, clicked_by_key): (MessageWriter<OrderIssued>, Option<ResMut<Messages<ButtonKeyed>>>),
    mut selection: ResMut<Selection>,
    mut changed: MessageWriter<SelectionChanged>,
    mut notices: MessageWriter<Notice>,
    mut targets: ResMut<OrderTargets>,
    mut cheat: Option<ResMut<crate::shared::text_entry::CheatInput>>,
) {
    if avatar.is_some_and(|state| state.is_open()) || cheat.as_deref().is_some_and(|c| c.open || c.blocked_this_frame) {
        clicks.read().for_each(drop);
        return;
    }
    use crate::shared::keys::Action;
    let command_profile = feed.content.as_deref().map_or(sta_content::Profile::Native, |db| db.profile());
    let nothing_over = crate::shared::run::menu_closed(menu, mission_window);
    let hotkeys = (scene.is_none() && nothing_over)
        .then_some(keys.as_deref().zip(bindings.as_deref())).flatten();
    // One of STA64's own keys that presses an item of the selected producers gives only that (`build_hotkeys`).
    let builds = |action: Action| build_keys.as_deref().zip(bindings.as_deref()).is_some_and(|(build, bindings)| build.take(action, bindings, command_profile));
    let pd_hotkey_slot = hotkeys.is_some_and(|(keys, bindings)| !builds(Action::PointDefence) && bindings.game_just_pressed(Action::PointDefence, command_profile, keys))
        .then(|| commands::shared(&feed).specials.into_iter()
            .find(|(_, kind)| *kind == sta_sim::specials::SpecialKind::PointDefence)
            .map(|(slot, _)| slot))
        .flatten();
    let mut clicked_pd_slot = None;
    let mut clicked_rail_position = None;
    let mut clicked_order = false;
    let rotated = hotkeys.is_some_and(|(keys, _)| {
        windows.single().ok().is_none_or(|window| window.focused)
            && capture.as_ref().is_none_or(|capture| !capture.keyboard)
            && rotate_placement(&feed, &mut state, keys)
    });
    // A build hotkey is pressed through the path a click on that button takes.
    let key_act = hotkeys.filter(|_| !rotated).and_then(|(keys, bindings)| build_hotkey_act(&feed, stock.as_deref(), &state, keys, bindings, build_keys.as_deref()));
    let no_mouse = ButtonInput::<MouseButton>::default();
    let no_doubles = crate::input::input_map::DoubleClicks::default();
    let doubles = doubles.as_deref().unwrap_or(&no_doubles);
    // Armada I's input map: the orders its words name this frame, and the buttons on the page the player sees.
    let a1_map = stock::toggles::a1_input_map(stock.as_deref()).filter(|_| crate::input::rules::page_words(command_profile));
    let a1_keys = hotkeys.zip(a1_map).zip(stock.as_deref()).map(|(((keys, bindings), map), stock)| {
        let input = stock::a1::keys::Input { keys, mouse: mouse.as_deref().unwrap_or(&no_mouse), doubles, bindings, profile: command_profile };
        (stock::a1::keys::presses(map, &input), stock::a1::keys::shown(stock, &feed, state.page))
    });
    // The build key goes to the page's own way back where the two share it.
    let key_act = key_act.filter(|act| *act != Act::OpenBuild
        || !a1_keys.as_ref().is_some_and(|(words, shown)| words.contains(&Act::Back) && shown.contains(&Act::Back)));
    // A key that gives a command clicks as its button does (read from the executable, static).
    let mut keyed = key_act.is_some();
    let presses: Vec<Option<Entity>> = clicks.read().map(|ButtonClicked(e)| Some(*e)).chain(key_act.is_some().then_some(None)).collect();
    for press in presses {
        let act = match &press {
            Some(e) => {
                if let Ok(GroupTile(id)) = tiles.get(*e) {
                    let shift = keys
                        .as_ref()
                        .is_some_and(|k| k.pressed(KeyCode::ShiftLeft) || k.pressed(KeyCode::ShiftRight));
                    selection.0 = if shift {
                        selection.0.iter().copied().filter(|s| s != id).collect()
                    } else {
                        vec![*id]
                    };
                    changed.write(SelectionChanged);
                    continue;
                }
                let Ok(GridCell(act)) = cells.get(*e) else {
                    continue;
                };
                act
            }
            None => key_act.as_ref().expect("a keyed press carries its act"),
        };
        clicked_order |= matches!(act, Act::Order(_) | Act::Target(_) | Act::NativeOrder(_));
        let closes = stock::toggles::closes_menu(stock.as_deref(), act, state.page);
        let (given, picking) = (queue.0.len(), state.targeting);
        if let Act::RailSpecial(position) | Act::Target(TargetMode::RailSpecial(position)) = act {
            clicked_rail_position = Some(*position);
        }
        match act {
            Act::OpenBuild => state.page = model::open_build_page(&feed),
            Act::Communications(to) => state.page = Page::Communications(*to),
            Act::ChatTarget(target) => {
                if let Some(input) = cheat.as_deref_mut() {
                    input.chat_target = *target;
                }
            }
            Act::VesselLog => state.page = Page::VesselLog,
            Act::LogVessel(unit) => {
                if feed.view.unit(*unit).is_some_and(|u| u.owner == feed.player && u.flags.contains(sta_sim::view::UnitFlags::SELECTABLE)) {
                    selection.0 = vec![*unit];
                    changed.write(SelectionChanged);
                }
            }
            Act::ConfigureModules(page) if model::module_page_current(&feed, *page) => state.page = Page::Modules(*page),
            Act::OpenNativeMenu(id) => state.page = Page::Native(*id),
            Act::OpenOrders => state.page = Page::Orders,
            Act::OpenFormations if commands::shared(&feed).move_order => state.page = Page::Formations,
            Act::Back => {
                state.page = Page::Top;
                state.placing = None;
                state.targeting = None;
            }
            // A toggle command pressed while its button is active gives its "off" order (stops a running transport)
            // instead of arming a new pick.
            act if let Some(order) = stock::toggles::toggle_off(stock.as_deref(), &feed, act) => {
                state.targeting = None;
                issue_command(order, &mut queue, &mut issued, &mut targets);
            }
            Act::Target(mode) if target_mode_available(&stock::action_feed(stock.as_deref(), &feed, act), *mode) => {
                state.aim(&feed, *mode, false);
                say_armed(&mut notices, *mode);
            }
            Act::Target(TargetMode::Transport) => {
                // Greyed button pressed (or the selection changed): say why nothing was armed.
                let why = if commands::shared(&feed).transport_family { "Cannot transport: no crew to spare" } else { "Transporters are not available in this game yet" };
                notices.write(Notice::new(Severity::Warn, tr(why)));
            }
            Act::Target(TargetMode::TransportAttack) => {
                notices.write(Notice::new(Severity::Warn, tr("Cannot transport attack: no eligible crew to spare")));
            }
            Act::Build {
                builder,
                what,
                odf,
                site: true,
            } => {
                if !commands::shared(&feed).build
                    || model::builder(&feed).is_none_or(|u| u.id != *builder)
                {
                    continue;
                }
                state.arm_placement(*builder, *what, odf.clone());
            }
            Act::NativeOrder(odf) => {
                if let Some(order) = stock.as_deref().and_then(|stock| stock.command(&feed, odf)) {
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                }
            }
            act @ (Act::Cancel(_) | Act::CancelBuild) if cancel::one_at_a_time(&feed) => {
                for order in cancel::press(&feed, stock.as_deref(), act, &mut state, &queue.0) {
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                }
            }
            Act::Stop if cancel::one_at_a_time(&feed) => {
                let orders = cancel::stop(&feed, stock.as_deref(), false, &mut state);
                issue_stop(orders, &feed.selected, true, &mut queue, &mut issued, &mut targets);
            }
            other => {
                if let Act::Special(slot) = other
                    && Some(*slot) == pd_hotkey_slot
                {
                    clicked_pd_slot = Some(*slot);
                }
                let sources = stock::action_feed(stock.as_deref(), &feed, other);
                // Shift with a special's button switches the weapon on (Armada II family; read from the executables
                // and the hooks, static).
                let shift = keys.as_ref().is_some_and(|k| k.pressed(KeyCode::ShiftLeft) || k.pressed(KeyCode::ShiftRight));
                let orders = match other {
                    Act::Special(key) if shift && press.is_some() && commands::shared(&sources).specials.iter().any(|s| s.0 == *key) =>
                        model::special_press(&sources, *key, commands::SpecialPress::SwitchOn),
                    _ => model::press_commands(&sources, other),
                };
                issued.write_batch(kept_on(&orders));
                for mut order in orders {
                    if sources.selected == feed.selected {
                        yard_routing::route(&feed, other, &queue.0, &mut state.last_build_yard, &mut order);
                    }
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                }
            }
        }
        if closes && (queue.0.len() > given || state.targeting.is_some() && state.targeting != picking) {
            state.page = Page::Top;
        }
    }
    if !clicked_order && !rotated && let Some((keys, bindings)) = hotkeys {
        let actions = [
            (Action::Move, Act::Target(TargetMode::Move)),
            (Action::OrdersMenu, Act::OpenOrders),
            (Action::StandDown, Act::Order(UnitOrder::StandDown)),
            (Action::Repair, Act::Order(UnitOrder::Repair)),
            (Action::PriorityRepair, Act::Order(UnitOrder::PriorityRepair)),
            (Action::Attack, Act::Target(TargetMode::Attack)),
            (Action::Guard, Act::Target(TargetMode::Guard)),
            (Action::Patrol, Act::Target(TargetMode::Patrol)),
            (Action::Scout, Act::Order(UnitOrder::Scout)),
            (Action::Search, Act::Order(UnitOrder::SearchAndDestroy)),
            (Action::Transport, Act::Target(TargetMode::Transport)),
            (Action::HeroTransport, Act::Target(TargetMode::HeroTransport)),
            (Action::Colonize, Act::Target(TargetMode::Colonize)),
            (Action::Decommission, Act::Target(TargetMode::Decommission)),
        ];
        // An Armada II family palette with a command hotkey table takes the palette commands' keys from it; the
        // HUD's own list keeps the rest.
        let table = stock::toggles::hotkey_acts(stock.as_deref(), bindings);
        let has_table = table.is_some();
        // The stop key of the Armada II family gives the palette's stop command, whether the map or the player names it
        // (`cancel::stop`); elsewhere the orders system gives a plain stop.
        let own_stop = cancel::one_at_a_time(&feed) && !table.iter().flatten().any(|key| key.act == Act::Stop);
        let own = actions.into_iter().filter(|(action, _)| !has_table || !action.command_table())
            .map(|(action, act)| (Some(action), (!builds(action) && bindings.game_just_pressed(action, command_profile, keys)).then_some(stock::toggles::Fire::Press), act))
            .chain(own_stop.then(|| (Some(Action::Stop), (!builds(Action::Stop) && bindings.game_just_pressed(Action::Stop, command_profile, keys)).then_some(stock::toggles::Fire::Press), Act::Stop)));
        let listed = table.into_iter().flatten()
            .map(|key| (key.action, key.fires(bindings, command_profile, keys, mouse.as_deref().unwrap_or(&no_mouse), doubles), key.act))
            // A held control's later frames only re-arm a map pick: no order, no toggle (`toggles::Fire`).
            .filter(|(_, fire, act)| *fire != Some(stock::toggles::Fire::Repeat) || stock::toggles::Fire::repeats(act));
        let mut pressed: Vec<(Option<Action>, Act, stock::toggles::Fire)> = Vec::new();
        for (action, fire, act) in own.chain(listed) {
            if let Some(fire) = fire && !pressed.iter().any(|(_, seen, _)| *seen == act) {
                pressed.push((action, act, fire));
            }
        }
        if let Some((words, shown)) = &a1_keys {
            for act in words {
                if !pressed.iter().any(|(_, seen, _)| seen == act) {
                    pressed.push((None, act.clone(), stock::toggles::Fire::Press));
                }
            }
            let stop = bindings.game_just_pressed(Action::Stop, command_profile, keys);
            let given = stock::a1::keys::given(pressed.iter().map(|(_, act, _)| act), stop, shown);
            pressed.retain(|(_, act, _)| given.contains(act));
        }
        pressed.extend(menu_keys(stock.as_deref(), &feed, state.page, bindings, keys, mouse.as_deref().unwrap_or(&no_mouse), doubles)
            .map(|act| (None, act, stock::toggles::Fire::Press)));
        // Every command the key names is tried, as a press of its button; the selection decides which take.
        let mut gave = false;
        // Whether a stop of this frame's keys was answered already.
        let mut stop_said = false;
        let cancels = pressed.iter().any(|(_, act, fire)| *act == Act::CancelBuild && *fire == stock::toggles::Fire::Press);
        for (_, act, fire) in &pressed {
            let repeat = *fire == stock::toggles::Fire::Repeat;
            // A yard has no patrol: the patrol key sets its rally point (STA64's own; the originals give rally its
            // own label on the same key).
            let act = match act {
                Act::Target(TargetMode::Patrol) if !target_mode_available(&feed, TargetMode::Patrol) => Act::Target(TargetMode::Rally),
                act => act.clone(),
            };
            let closes = !repeat && stock::toggles::closes_menu(stock.as_deref(), &act, state.page);
            let gave_before = std::mem::replace(&mut gave, false);
            match act {
                Act::OpenOrders => {
                    state.page = Page::Orders;
                    gave = true;
                }
                Act::Back => {
                    state.page = Page::Top;
                    state.placing = None;
                    state.targeting = None;
                    gave = true;
                }
                Act::OpenNativeMenu(id) => {
                    state.page = Page::Native(id);
                    gave = true;
                }
                Act::OpenFormations => {
                    state.page = Page::Formations;
                    gave = true;
                }
                act if !repeat && let Some(order) = stock::toggles::toggle_off(stock.as_deref(), &feed, &act) => {
                    state.targeting = None;
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                    gave = true;
                }
                Act::Target(mode) if target_mode_available(&stock::action_feed(stock.as_deref(), &feed, &Act::Target(mode)), mode) => {
                    // The pick is armed quietly: `place_on_click` gives the order at once or announces the pick.
                    state.aim(&feed, mode, true);
                    gave = true;
                }
                // A held pair's later frame that cannot re-arm its pick does nothing.
                _ if repeat => {}
                // A cancel ends a build only: an armed pick or placement stays (`cancel`).
                Act::CancelBuild => {
                    for order in cancel::press(&feed, stock.as_deref(), &Act::CancelBuild, &mut state, &queue.0) {
                        // A rig's cancel is a stop: with the stop of the same key it is one press, answered once.
                        if is_stop(&order.0) && std::mem::replace(&mut stop_said, true) {
                            queue_command(order, &mut queue, &mut targets);
                        } else {
                            issue_command(order, &mut queue, &mut issued, &mut targets);
                        }
                        gave = true;
                    }
                }
                // So does a stop; a producer whose build the same press cancels takes the cancel only.
                Act::Stop if cancel::one_at_a_time(&feed) => {
                    let orders = cancel::stop(&feed, stock.as_deref(), cancels, &mut state);
                    gave |= !orders.is_empty();
                    let say = !stop_said;
                    stop_said |= orders.iter().any(|order| is_stop(&order.0));
                    issue_stop(orders, &feed.selected, say, &mut queue, &mut issued, &mut targets);
                }
                Act::NativeOrder(odf) => {
                    if let Some(order) = stock.as_deref().and_then(|stock| stock.command(&feed, &odf)) {
                        state.placing = None;
                        state.targeting = None;
                        issue_command(order, &mut queue, &mut issued, &mut targets);
                        gave = true;
                    }
                }
                other => {
                    let orders = model::press_commands(&stock::action_feed(stock.as_deref(), &feed, &other), &other);
                    if !orders.is_empty() {
                        state.placing = None;
                        state.targeting = None;
                        gave = true;
                    }
                    for order in orders {
                        issue_command(order, &mut queue, &mut issued, &mut targets);
                    }
                }
            }
            if closes && gave {
                state.page = Page::Top;
            }
            gave |= gave_before;
        }
        // The input map's build controls, while the match runs (`build_hotkeys`).
        if !paused.as_deref().is_some_and(|p| p.0) && capture.as_ref().is_none_or(|capture| !capture.keyboard) {
            let input = build_hotkeys::Input { keys, mouse: mouse.as_deref().unwrap_or(&no_mouse), doubles, bindings };
            for act in build_hotkeys::presses(stock.as_deref(), &feed, &input, &queue.0) {
                let Act::Build { builder, what, odf, site } = &act else { continue };
                gave = true;
                if *site {
                    state.arm_placement(*builder, *what, odf.clone());
                }
                if build_hotkeys::closes(stock.as_deref(), &feed, state.page, *site) {
                    state.page = Page::Top;
                }
                if *site {
                    continue;
                }
                let alone = HudFeed { selected: vec![*builder], ..feed.clone() };
                for mut order in model::press_commands(&alone, &act) {
                    yard_routing::route(&feed, &act, &queue.0, &mut state.last_build_yard, &mut order);
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                }
            }
        }
        // The input map's special-weapon controls, while the match runs (Armada II family; `special_hotkeys`).
        let mut special_keys = Vec::new();
        if !paused.as_deref().is_some_and(|p| p.0)
            && let Some(map) = stock::toggles::input_map(stock.as_deref())
        {
            let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
            let hovered = hovered.as_deref().and_then(|h| h.0);
            for (control, stem) in special_hotkeys::special_controls(map) {
                if control.just_pressed(keys, mouse.as_deref().unwrap_or(&no_mouse), doubles) {
                    special_keys.extend(special_hotkeys::special_hotkey(&feed, &stem, hovered, shift));
                }
            }
        }
        for press in special_keys {
            state.placing = None;
            gave = true;
            match press {
                special_hotkeys::SpecialHotkey::Orders(orders) => {
                    state.targeting = None;
                    issued.write_batch(kept_on(&orders));
                    for order in orders {
                        issue_command(order, &mut queue, &mut issued, &mut targets);
                    }
                }
                special_hotkeys::SpecialHotkey::Pick(mode) => {
                    state.aim(&feed, mode, true);
                }
            }
        }
        keyed |= gave;
        if !gave && pressed.iter().any(|(action, _, fire)| *fire == stock::toggles::Fire::Press && matches!(action, Some(Action::Repair | Action::PriorityRepair))) {
            notices.write(Notice::new(Severity::Warn, tr("Select a ship that can be repaired")));
        }
    }
    if let Some(slot) = pd_hotkey_slot
        && clicked_pd_slot != Some(slot)
    {
        for order in model::press_commands(&feed, &Act::Special(slot)) {
            keyed = true;
            issue_command(order, &mut queue, &mut issued, &mut targets);
        }
    }
    if (command_profile == sta_content::Profile::Sta1Classic || profile.as_deref() == Some(&crate::shared::ui_profile::UiProfile::Armada1))
        && scene.is_none() && nothing_over
        && let Some(keys) = keys.as_deref()
    {
        let hotkeys = [KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4, KeyCode::F5];
        for (index, key) in hotkeys.into_iter().enumerate() {
            let mapped = a1_map.zip(bindings.as_deref()).and_then(|(map, bindings)| stock::a1::keys::pressed(map, &format!("fire_special_{}", index + 1),
                &stock::a1::keys::Input { keys, mouse: mouse.as_deref().unwrap_or(&no_mouse), doubles, bindings, profile: command_profile }));
            let own = || crate::shared::keys::plain_modifiers(keys) && keys.just_pressed(key) && !build_keys.as_deref().is_some_and(|build| build.0.contains(&key));
            if !mapped.unwrap_or_else(own) { continue; }
            let Some(button) = stock::a1::speed::buttons(&feed, None).into_iter()
                .find(|b| b.cell == stock::a1::speed::RAIL_BASE + index && b.look == model::Look::Ready) else { continue };
            let position = match button.act {
                Act::RailSpecial(position) | Act::Target(TargetMode::RailSpecial(position)) => position,
                _ => continue,
            };
            if clicked_rail_position == Some(position) { continue; }
            keyed = true;
            match button.act {
                Act::Target(mode) => {
                    state.aim(&feed, mode, false);
                }
                act => for order in model::press_commands(&feed, &act) {
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                },
            }
        }
    }
    if keyed && let Some(mut clicks) = clicked_by_key {
        clicks.write(ButtonKeyed);
    }
}

/// Says what the armed pick waits for.
pub(super) fn say_armed(notices: &mut MessageWriter<Notice>, mode: TargetMode) {
    let text = match mode {
        TargetMode::Repair => tr("Repair: click a repair yard, or click empty space to choose a yard"),
        TargetMode::HeroTransport => tr("Click a destination for special transport"),
        _ => trf("{0}: click the map", &[&tr(&format!("{mode:?}"))]),
    };
    notices.write(Notice::new(Severity::Info, text));
}

/// What a Shift press on a special that all its craft have on already tells the voices: it orders nothing new, but it is
/// a command to switch the weapon on, so the craft answer it as one (Armada II family; read from the executables,
/// static). `None` for a press that gives an `Order::Special`, which speaks for itself.
fn kept_on(orders: &[(CommandKind, Vec<EntityId>)]) -> Option<OrderIssued> {
    if orders.iter().any(|(kind, _)| matches!(kind, CommandKind::Order(Order::Special { .. }))) {
        return None;
    }
    orders.iter().find_map(|(kind, _)| match kind {
        CommandKind::Order(Order::SpecialPressed { units, slot }) => {
            Some(OrderIssued { units: units.clone(), kind: OrderKind::Special { slot: *slot, activate: true }, to: None })
        }
        _ => None,
    })
}

fn is_stop(kind: &CommandKind) -> bool {
    matches!(kind, CommandKind::Order(Order::Stop { .. } | Order::StopKeepingQueue { .. } | Order::StandDown { .. }))
}

fn issue_command(
    (kind, units): (CommandKind, Vec<EntityId>),
    queue: &mut CommandQueue,
    issued: &mut MessageWriter<OrderIssued>,
    targets: &mut OrderTargets,
) {
    if let CommandKind::Order(o) = &kind
        && let Some(k) = OrderKind::of(o)
    {
        issued.write(OrderIssued { units: units.clone(), kind: k, to: OrderKind::destination(o) });
    }
    queue_command((kind, units), queue, targets);
}

/// [`issue_command`] without the word to the player.
fn queue_command((kind, units): (CommandKind, Vec<EntityId>), queue: &mut CommandQueue, targets: &mut OrderTargets) {
    if is_stop(&kind) { clear_order_targets(targets, &units); }
    queue.0.push(kind);
}

/// The orders of one stop press ([`cancel::stop`]): ships and producers get orders of their own, but it is one
/// command, answered once (`say`) for every unit it stops, in the order of the selection `selected`, so that the
/// unit that answers a plain stop answers this one. Before: each order was answered, two lines at once.
fn issue_stop(
    orders: Vec<(CommandKind, Vec<EntityId>)>,
    selected: &[EntityId],
    say: bool,
    queue: &mut CommandQueue,
    issued: &mut MessageWriter<OrderIssued>,
    targets: &mut OrderTargets,
) {
    let stopped: Vec<EntityId> = orders.iter().filter(|(kind, _)| is_stop(kind)).flat_map(|(_, units)| units.iter().copied()).collect();
    let units: Vec<EntityId> = selected.iter().copied().filter(|id| stopped.contains(id))
        .chain(stopped.iter().copied().filter(|id| !selected.contains(id))).collect();
    if say && !units.is_empty() {
        issued.write(OrderIssued { units, kind: OrderKind::Stop, to: None });
    }
    for order in orders {
        queue_command(order, queue, targets);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Shift press all of whose craft have the special on is answered as an order to switch it on; a press that gives
    /// an order for the weapon has that order's word only.
    #[test]
    fn a_press_that_leaves_every_craft_as_it_is_still_asks_for_a_word() {
        let units = vec![EntityId(1), EntityId(2)];
        let pressed = (CommandKind::Order(Order::SpecialPressed { units: units.clone(), slot: 3 }), units.clone());
        let fired = (CommandKind::Order(Order::Special { units: vec![EntityId(4)], slot: 3, target: sta_sim::command::Target::None }), vec![EntityId(4)]);
        let word = kept_on(std::slice::from_ref(&pressed)).expect("a word");
        assert_eq!((word.units, word.kind), (units, OrderKind::Special { slot: 3, activate: true }));
        assert!(kept_on(&[fired, pressed]).is_none());
        assert!(kept_on(&[]).is_none());
    }
}
