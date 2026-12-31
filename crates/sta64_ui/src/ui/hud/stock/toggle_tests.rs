//! Toggle commands (`isToggle`) and the command hotkey table (`commandHotkeys`) of the Armada II family's palette
//! (read from the executable, static). Invented names throughout.

use std::sync::Arc;

use bevy::ecs::system::RunSystemOnce;
use sta_content::{ContentDb, Profile, UnitDef};
use sta_sim::command::{CommandKind, Order};
use sta_sim::view::{UnitFlags, UnitView};
use sta_sim::{EntityId, Fixed, PlayerId, Vec3 as SimVec3, WorldView};

use super::commands::{CommandHotkey, NativeCommand, NativeCommands};
use super::*;
use crate::input::input_map::InputMap;
use crate::shared::keys::{Action, KeyBindings};
use crate::shared::selection::OrderTargets;
use crate::sim_link::{CommandQueue, OrderIssued, Selection, SelectionChanged};
use crate::ui::hud::HudState;
use crate::shared::notices::Notice;
use crate::ui::theme::ButtonClicked;

const ME: PlayerId = PlayerId(1);

/// Unit 1 an own ship, 2 an own station that recrews (50 of 100 crew), 3 an enemy ship; `transporting` carriers
/// beam to unit 3, `recrewing` stations recrew.
fn feed(profile: Profile, selected: &[u32], transporting: &[u32], recrewing: &[u32]) -> HudFeed {
    let fake = sta_content::fake::db();
    let mut station = UnitDef::new("tt_station", "starbase");
    station.facility = Some(true);
    station.has_crew = Some(true);
    let mut builder = ContentDb::builder().profile(profile).features(profile.features()).unit(station);
    for weapon in fake.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in fake.units() {
        builder = builder.unit(unit.clone());
    }
    let db = Arc::new(builder.build().unwrap());
    let unit = |id: u32, odf: &str, owner: PlayerId| UnitView {
        id: EntityId(id), def: db.key(odf).unwrap(), owner,
        pos: SimVec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        crew: Some([Fixed::from_int(50), Fixed::from_int(100)]), energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    };
    let view = WorldView {
        units: vec![unit(1, "fx_cruiser", ME), unit(2, "tt_station", ME), unit(3, "fx_cruiser", PlayerId(2))],
        transport_rows: transporting.iter().map(|&id| (EntityId(id), EntityId(3))).collect(),
        recrewing: recrewing.iter().copied().map(EntityId).collect(),
        ..Default::default()
    };
    HudFeed { view: Arc::new(view), player: ME, selected: selected.iter().copied().map(EntityId).collect(), content: Some(db), ..Default::default() }
}

pub(super) fn record(odf: &str, command: &str, needs_target: bool, is_toggle: bool) -> NativeCommand {
    NativeCommand { odf: format!("{odf}.odf"), command: command.into(), button: odf.into(), needs_target, is_toggle, ..Default::default() }
}

/// Invented command records: a transport, a recrew, a repair and an attack command; `hotkeys` pairs (label, stem).
fn native(transport_toggle: bool, recrew_toggle: bool, hotkeys: Option<&[(&str, &str)]>) -> NativeCommands {
    let mut native = NativeCommands::default();
    for (stem, record) in [
        ("tt_beam", record("tt_beam", "TRANSPORT", true, transport_toggle)),
        ("tt_crew", record("tt_crew", "RECREW", false, recrew_toggle)),
        ("tt_fix", record("tt_fix", "GET_REPAIR", false, false)),
        ("tt_hit", record("tt_hit", "ATTACK", true, false)),
    ] {
        native.commands.insert(stem.into(), record);
    }
    native.hotkeys = hotkeys.map(|pairs| pairs.iter().map(|(label, command)| CommandHotkey { label: (*label).into(), command: (*command).into() }).collect());
    native
}

pub(super) fn app(f: HudFeed, native: NativeCommands) -> App {
    let mut app = App::new();
    app.add_message::<OrderIssued>()
        .add_message::<Notice>()
        .add_message::<ButtonClicked>()
        .add_message::<SelectionChanged>()
        .insert_resource(f)
        .insert_resource(StockState { native, loaded: true, profile: Some(crate::shared::ui_profile::UiProfile::Armada2), ..Default::default() })
        .init_resource::<HudState>()
        .init_resource::<CommandQueue>()
        .init_resource::<OrderTargets>()
        .init_resource::<Selection>()
        .init_resource::<KeyBindings>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>();
    app
}

/// Press `key` once and run the HUD's press system.
pub(super) fn key(app: &mut App, key: KeyCode) -> Vec<CommandKind> {
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
    app.world_mut().run_system_once(crate::ui::hud::press).unwrap();
    app.world().resource::<CommandQueue>().0.clone()
}

/// Click a palette button carrying `act` and run the HUD's press system.
pub(super) fn click(app: &mut App, act: Act) -> Vec<CommandKind> {
    let button = app.world_mut().spawn(GridCell(act)).id();
    app.world_mut().write_message(ButtonClicked(button));
    app.world_mut().run_system_once(crate::ui::hud::press).unwrap();
    app.world().resource::<CommandQueue>().0.clone()
}

fn stop_transport(units: &[u32]) -> CommandKind {
    CommandKind::Order(Order::StopTransport { units: units.iter().copied().map(EntityId).collect() })
}

#[test]
fn a_toggle_command_pressed_while_active_gives_its_off_order() {
    // Button and key alike: the running transport stops and nothing is armed.
    let mut by_key = app(feed(Profile::Sta2Classic, &[1], &[1], &[]), native(true, false, None));
    assert_eq!(key(&mut by_key, KeyCode::KeyT), [stop_transport(&[1])]);
    assert_eq!(by_key.world().resource::<HudState>().targeting, None);
    let mut by_click = app(feed(Profile::Fo4, &[1], &[1], &[]), native(true, false, None));
    assert_eq!(click(&mut by_click, Act::Target(TargetMode::Transport)), [stop_transport(&[1])]);

    // The same command without the key does not stop: the press takes its usual path.
    let mut plain = app(feed(Profile::Sta2Classic, &[1], &[1], &[]), native(false, false, None));
    assert!(!key(&mut plain, KeyCode::KeyT).contains(&stop_transport(&[1])));

    // Not active (nothing transports): no off order.
    let mut idle = app(feed(Profile::Sta2Classic, &[1], &[], &[]), native(true, false, None));
    assert!(!key(&mut idle, KeyCode::KeyT).contains(&stop_transport(&[1])));

    // A toggle recrew command whose button is lit sets the stations' recrew off.
    let mut recrew = app(feed(Profile::Fo3, &[2], &[], &[2]), native(false, true, None));
    assert_eq!(click(&mut recrew, Act::Recrew), [CommandKind::Order(Order::Recrew { units: vec![EntityId(2)], on: Some(false) })]);
}

#[test]
fn the_transport_button_is_active_while_a_selected_unit_transports_in_the_armada_two_family() {
    let state = StockState { native: native(true, false, None), loaded: true, profile: Some(crate::shared::ui_profile::UiProfile::Armada2), ..Default::default() };
    assert!(toggles::transport_active(Some(&state), &feed(Profile::Sta2Classic, &[1, 2], &[1], &[])), "any one transporting");
    assert!(!toggles::transport_active(Some(&state), &feed(Profile::Sta2Classic, &[1], &[], &[])));
    assert!(!toggles::transport_active(Some(&state), &feed(Profile::Sta1Classic, &[1], &[1], &[])), "Armada I keeps its own rule");
    assert!(!toggles::transport_active(None, &feed(Profile::Sta2Classic, &[1], &[1], &[])), "no stock palette");
}

#[test]
fn the_hotkey_table_resolves_known_labels_and_skips_the_rest() {
    let pairs = [("recrew", "tt_crew"), ("zz_unknown_label", "tt_fix"), ("repair", "tt_fix"), ("attack", "tt_hit"), ("transport", "tt_gone")];
    let state = StockState { native: native(false, false, Some(&pairs)), loaded: true, profile: Some(crate::shared::ui_profile::UiProfile::Armada2), ..Default::default() };
    let bindings = KeyBindings::default();
    let key = |action, act| toggles::TableKey { action: Some(action), trigger: toggles::Trigger::Action(action), act };
    assert_eq!(toggles::hotkey_acts(Some(&state), &bindings), Some(vec![
        key(Action::Recrew, Act::Recrew),
        key(Action::Repair, Act::NativeOrder("tt_fix".into())),
        key(Action::Attack, Act::Target(TargetMode::Attack)),
    ]));
    let a1 = StockState { profile: Some(crate::shared::ui_profile::UiProfile::Armada1), ..state };
    assert_eq!(toggles::hotkey_acts(Some(&a1), &bindings), None);
    assert_eq!(toggles::hotkey_acts(None, &bindings), None);
}

#[test]
fn a_table_key_presses_its_command_like_its_button_and_the_selection_decides() {
    let table: &[(&str, &str)] = &[("recrew", "tt_crew"), ("repair", "tt_fix")];
    // One key for both commands: a station recrews, a ship goes for repair, each once.
    let mut station = app(feed(Profile::Sta2Classic, &[2], &[], &[]), native(false, false, Some(table)));
    assert_eq!(key(&mut station, KeyCode::KeyR), [CommandKind::Order(Order::Recrew { units: vec![EntityId(2)], on: None })]);
    let mut ship = app(feed(Profile::Sta2Classic, &[1], &[], &[]), native(false, false, Some(table)));
    assert_eq!(key(&mut ship, KeyCode::KeyR), [CommandKind::Order(Order::Repair { units: vec![EntityId(1)], yard: None })]);

    // Roots' table names only the repair command on that key: one order, not the HUD's own repair key as well.
    let mut roots = app(feed(Profile::Fo4, &[1], &[], &[]), native(false, false, Some(&[("repair", "tt_fix")])));
    assert_eq!(key(&mut roots, KeyCode::KeyR).len(), 1);
    let mut roots_station = app(feed(Profile::Fo4, &[2], &[], &[]), native(false, false, Some(&[("repair", "tt_fix"), ("recrew", "tt_crew")])));
    assert!(key(&mut roots_station, KeyCode::KeyR).is_empty(), "Roots binds the recrew key elsewhere");
    assert_eq!(key(&mut roots_station, KeyCode::KeyQ).len(), 1);
}

#[test]
fn with_a_table_a_palette_command_without_a_pair_takes_no_key() {
    let mut with_pair = app(feed(Profile::Sta2Classic, &[1], &[], &[]), native(false, false, Some(&[("attack", "tt_hit")])));
    key(&mut with_pair, KeyCode::KeyA);
    assert_eq!(with_pair.world().resource::<HudState>().targeting, Some(TargetMode::Attack));
    let mut without = app(feed(Profile::Sta2Classic, &[1], &[], &[]), native(false, false, Some(&[])));
    key(&mut without, KeyCode::KeyA);
    assert_eq!(without.world().resource::<HudState>().targeting, None);
    // No table loaded: the HUD's own keys stay.
    let mut fallback = app(feed(Profile::Sta2Classic, &[1], &[], &[]), native(false, false, None));
    key(&mut fallback, KeyCode::KeyA);
    assert_eq!(fallback.world().resource::<HudState>().targeting, Some(TargetMode::Attack));
}

/// The invented records plus a red alert and a stop command, the `pairs` table and the input map `map`.
fn mapped(pairs: &[(&str, &str)], map: &str) -> NativeCommands {
    let mut native = native(false, false, Some(pairs));
    native.commands.insert("tt_red".into(), record("tt_red", "RED_ALERT", false, false));
    native.commands.insert("tt_halt".into(), record("tt_halt", "STOP", false, false));
    native.input_map = Some(InputMap::parse(map).0);
    native
}

/// Invented labels and keys: the map binds the alert label to Shift+J, the repair label to L and the stop label to
/// N; the attack label is not in it.
const MAP: &str = "zz_alert {\n+ keyboard J\n+ keyboard Shift\n}\nREPAIR {\n+ keyboard L\n- keyboard Control\n}\nzz_stop {\n+ keyboard N\n}\n";

fn mapped_app(profile: Profile) -> App {
    let pairs = [("zz_alert", "tt_red"), ("repair", "tt_fix"), ("attack", "tt_hit"), ("zz_stop", "tt_halt")];
    app(feed(profile, &[1], &[], &[]), mapped(&pairs, MAP))
}

/// Press `keys` together (in order, the last one new this frame) and run the HUD's press system.
fn chord(app: &mut App, held: &[KeyCode], key_now: KeyCode) -> Vec<CommandKind> {
    {
        let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        for &key in held {
            input.press(key);
        }
        input.clear();
        input.press(key_now);
    }
    app.world_mut().run_system_once(crate::ui::hud::press).unwrap();
    app.world().resource::<CommandQueue>().0.clone()
}

/// A key that gives a palette command asks for the button's click once; one nothing takes is silent.
#[test]
fn a_command_key_clicks_once_and_a_refused_one_not_at_all() {
    use crate::ui::theme::ButtonKeyed;
    let clicks = |app: &mut App| app.world_mut().resource_mut::<Messages<ButtonKeyed>>().drain().count();
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut repair = mapped_app(profile);
        repair.add_message::<ButtonKeyed>();
        assert_eq!(key(&mut repair, KeyCode::KeyL).len(), 1, "{profile:?}");
        assert_eq!(clicks(&mut repair), 1, "{profile:?}");
        // The same key with nothing selected: the button is not there.
        let pairs = [("repair", "tt_fix")];
        let mut none = app(feed(profile, &[], &[], &[]), mapped(&pairs, MAP));
        none.add_message::<ButtonKeyed>();
        assert!(key(&mut none, KeyCode::KeyL).is_empty(), "{profile:?}");
        assert_eq!(clicks(&mut none), 0, "{profile:?}");
    }
}

#[test]
fn table_labels_take_their_keys_from_the_input_map_in_every_armada_two_family_profile() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        // A label STA64 has no order key for is pressed by its control's chord, with its modifiers.
        let mut alert = mapped_app(profile);
        assert!(chord(&mut alert, &[], KeyCode::KeyJ).is_empty(), "{profile:?}: Shift is part of the chord");
        let mut alert = mapped_app(profile);
        assert_eq!(chord(&mut alert, &[KeyCode::ShiftLeft], KeyCode::KeyJ).len(), 1, "{profile:?}");

        // A label STA64 knows takes the map's key, case ignored, not STA64's own.
        let mut repair = mapped_app(profile);
        assert_eq!(key(&mut repair, KeyCode::KeyL), [CommandKind::Order(Order::Repair { units: vec![EntityId(1)], yard: None })], "{profile:?}");
        let mut repair = mapped_app(profile);
        assert!(key(&mut repair, KeyCode::KeyR).is_empty(), "{profile:?}: the own repair key gives nothing");
        let mut held = mapped_app(profile);
        assert!(chord(&mut held, &[KeyCode::ControlRight], KeyCode::KeyL).is_empty(), "{profile:?}: a `-` key held");

        // A label the map lacks is never pressed.
        let mut attack = mapped_app(profile);
        key(&mut attack, KeyCode::KeyA);
        assert_eq!(attack.world().resource::<HudState>().targeting, None, "{profile:?}");

        // The stop pair too (`stop_key_tests` runs it beside STA64's own stop key).
        let mut stop = mapped_app(profile);
        assert_eq!(key(&mut stop, KeyCode::KeyN), [CommandKind::Order(Order::Stop { units: vec![EntityId(1)] })], "{profile:?}");
    }
}

#[test]
fn a_player_rebinding_overrides_the_input_map() {
    let mut app = mapped_app(Profile::Fo4);
    app.world_mut().resource_mut::<KeyBindings>().rebind(Action::Repair, KeyCode::KeyK);
    assert!(key(&mut app, KeyCode::KeyL).is_empty(), "the map's key no longer gives it");
    let mut app = mapped_app(Profile::Fo4);
    app.world_mut().resource_mut::<KeyBindings>().rebind(Action::Repair, KeyCode::KeyK);
    assert_eq!(key(&mut app, KeyCode::KeyK).len(), 1);
}

#[test]
fn a_mouse_bound_pair_fires_on_the_button_press() {
    let pairs = [("zz_alert", "tt_red"), ("zz_stop", "tt_halt")];
    let map = "zz_alert {\n+ mouse RightBtn\n- keyboard Control\n}\nzz_stop {\n+ mouse HorizPos\n}\n";
    let press = |button: MouseButton, held: &[KeyCode]| {
        let mut app = app(feed(Profile::Fo4, &[1], &[], &[]), mapped(&pairs, map));
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            for &key in held {
                keys.press(key);
            }
            keys.clear();
        }
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(button);
        app.world_mut().run_system_once(crate::ui::hud::press).unwrap();
        app.world().resource::<CommandQueue>().0.len()
    };
    assert_eq!(press(MouseButton::Right, &[]), 1, "the bound button gives its command");
    assert_eq!(press(MouseButton::Left, &[]), 0, "another button gives nothing");
    assert_eq!(press(MouseButton::Right, &[KeyCode::ControlLeft]), 0, "a `-` key held");
}

#[test]
fn a_map_key_that_is_also_a_fixed_key_fires_both() {
    // The map binds the alert label to the key of STA64's tactical toggle, a fixed key outside the command table.
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let mut app = app(feed(profile, &[1], &[], &[]), mapped(&[("zz_alert", "tt_red")], "zz_alert {\n+ keyboard CAPSLock\n}\n"));
        assert_eq!(key(&mut app, KeyCode::CapsLock).len(), 1, "{profile:?}: the command fires");
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert!(app.world().resource::<KeyBindings>().game_just_pressed(Action::ToggleTactical, profile, keys), "{profile:?}: so does the fixed key");
    }
}

#[test]
fn a_held_engine_control_pair_gives_its_order_once_and_re_arms_its_pick_while_held() {
    // The first of the engine's held controls, and `zz_alert`, a label the map adds.
    let held = crate::input::input_map::HELD_CONTROLS[0];
    let still_held = |app: &mut App| {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        app.world_mut().run_system_once(crate::ui::hud::press).unwrap();
    };
    // An order: given on the press only, however long the chord holds.
    for label in [held, "zz_alert"] {
        let map = format!("{label} {{\n+ keyboard J\n}}\n");
        let mut app = app(feed(Profile::Fo4, &[1], &[], &[]), mapped(&[(label, "tt_red")], &map));
        chord(&mut app, &[], KeyCode::KeyJ);
        for _ in 0..4 {
            still_held(&mut app);
        }
        assert_eq!(app.world().resource::<CommandQueue>().0.len(), 1, "{label}: one order");
    }
    // A map pick: armed again on every frame a held control's chord holds; an added label arms it once.
    for (label, re_arms) in [(held, true), ("zz_alert", false)] {
        let map = format!("{label} {{\n+ keyboard J\n}}\n");
        let mut app = app(feed(Profile::Fo4, &[1], &[], &[]), mapped(&[(label, "tt_hit")], &map));
        chord(&mut app, &[], KeyCode::KeyJ);
        assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Attack), "{label}: the press arms it");
        app.world_mut().resource_mut::<HudState>().targeting = None;
        still_held(&mut app);
        let armed = app.world().resource::<HudState>().targeting == Some(TargetMode::Attack);
        assert_eq!(armed, re_arms, "{label}: the next frame, still held");
        assert!(app.world().resource::<CommandQueue>().0.is_empty(), "{label}: no order");
    }
}

#[test]
fn a_pair_bound_to_a_double_click_fires_on_the_second_click() {
    let pairs = [("zz_alert", "tt_red")];
    let mut app = app(feed(Profile::Fo4, &[1], &[], &[]), mapped(&pairs, "zz_alert {\n+ mouse LeftBtnDblClk\n}\n"));
    app.init_resource::<crate::input::input_map::DoubleClicks>();
    let frame = |app: &mut App, press: bool, at: f64| {
        {
            let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            buttons.clear();
            if press { buttons.press(MouseButton::Left) } else { buttons.release(MouseButton::Left) }
        }
        let world = app.world_mut();
        let buttons = world.resource::<ButtonInput<MouseButton>>().clone();
        world.resource_mut::<crate::input::input_map::DoubleClicks>().update(&buttons, at);
        world.resource_mut::<CommandQueue>().0.clear();
        world.run_system_once(crate::ui::hud::press).unwrap();
        world.resource::<CommandQueue>().0.len()
    };
    assert_eq!(frame(&mut app, true, 1.0), 0, "one click");
    assert_eq!(frame(&mut app, false, 1.1), 0);
    assert_eq!(frame(&mut app, true, 1.2), 1, "the double click");
}
