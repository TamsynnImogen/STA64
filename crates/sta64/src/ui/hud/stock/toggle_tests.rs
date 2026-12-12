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
use crate::input::keys::{Action, KeyBindings};
use crate::input::orders::OrderTargets;
use crate::sim_link::{CommandQueue, OrderIssued, Selection, SelectionChanged};
use crate::ui::hud::HudState;
use crate::ui::notices::Notice;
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

fn record(odf: &str, command: &str, needs_target: bool, is_toggle: bool) -> NativeCommand {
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

fn app(f: HudFeed, native: NativeCommands) -> App {
    let mut app = App::new();
    app.add_message::<OrderIssued>()
        .add_message::<Notice>()
        .add_message::<ButtonClicked>()
        .add_message::<SelectionChanged>()
        .insert_resource(f)
        .insert_resource(StockState { native, loaded: true, profile: Some(UiProfile::Armada2), ..Default::default() })
        .init_resource::<HudState>()
        .init_resource::<CommandQueue>()
        .init_resource::<OrderTargets>()
        .init_resource::<Selection>()
        .init_resource::<KeyBindings>()
        .init_resource::<ButtonInput<KeyCode>>();
    app
}

/// Press `key` once and run the HUD's press system.
fn key(app: &mut App, key: KeyCode) -> Vec<CommandKind> {
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
    app.world_mut().run_system_once(crate::ui::hud::press).unwrap();
    app.world().resource::<CommandQueue>().0.clone()
}

/// Click a palette button carrying `act` and run the HUD's press system.
fn click(app: &mut App, act: Act) -> Vec<CommandKind> {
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
    let state = StockState { native: native(true, false, None), loaded: true, profile: Some(UiProfile::Armada2), ..Default::default() };
    assert!(toggles::transport_active(Some(&state), &feed(Profile::Sta2Classic, &[1, 2], &[1], &[])), "any one transporting");
    assert!(!toggles::transport_active(Some(&state), &feed(Profile::Sta2Classic, &[1], &[], &[])));
    assert!(!toggles::transport_active(Some(&state), &feed(Profile::Sta1Classic, &[1], &[1], &[])), "Armada I keeps its own rule");
    assert!(!toggles::transport_active(None, &feed(Profile::Sta2Classic, &[1], &[1], &[])), "no stock palette");
}

#[test]
fn the_hotkey_table_resolves_known_labels_and_skips_the_rest() {
    let pairs = [("recrew", "tt_crew"), ("zz_unknown_label", "tt_fix"), ("repair", "tt_fix"), ("attack", "tt_hit"), ("transport", "tt_gone")];
    let state = StockState { native: native(false, false, Some(&pairs)), loaded: true, profile: Some(UiProfile::Armada2), ..Default::default() };
    assert_eq!(toggles::hotkey_acts(Some(&state)), Some(vec![
        (Action::Recrew, Act::Recrew),
        (Action::Repair, Act::NativeOrder("tt_fix".into())),
        (Action::Attack, Act::Target(TargetMode::Attack)),
    ]));
    let a1 = StockState { profile: Some(UiProfile::Armada1), ..state };
    assert_eq!(toggles::hotkey_acts(Some(&a1)), None);
    assert_eq!(toggles::hotkey_acts(None), None);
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
