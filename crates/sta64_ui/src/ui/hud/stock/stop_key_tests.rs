//! The stop command's key (`commandHotkeys`): the input map's in the Armada II family until the player rebinds it, with
//! the same rules whichever key it is (read from the executable, static); STA64's own elsewhere. Through both systems
//! that can give a stop. Invented names and keys throughout.

use sta_content::Profile;
use sta_sim::command::{BuildQueueId, CommandKind, LocalRouter, Order};
use sta_sim::{EntityId, Sim, Vec3 as SimVec3};

use super::cancel_capture_tests::{FAMILY, ME, feed};
use super::commands::{CommandHotkey, NativeCommands};
use super::toggle_tests::{app, record};
use crate::ui::hud::HudState;
use super::*;
use crate::input::input_map::{InputMap, SpecialControls, StopControls};
use crate::shared::keys::{Action, KeyBindings};
use crate::input::orders::{Aim, order};
use crate::shared::selection::OrderTargets;
use crate::input::where_point::WherePoint;
use crate::shared::selection::WaypointPath;
use crate::sim_link::{CommandQueue, OrderIssued, OrderKind, Selection, SimLink};

const STOP_ON_N: &str = "STOP {\n+ keyboard N\n- keyboard Shift\n}\n";
const SHARED: &str = "stop {\n+ keyboard N\n}\nzz_drop {\n+ keyboard N\n}\n";

/// A stop command for ships and the cancel command, with their pairs; `map` is the input map's text.
fn native(map: Option<&str>) -> NativeCommands {
    let mut native = NativeCommands::default();
    let mut halt = record("zz_halt", "STOP", false, false);
    halt.source = vec!["ship".into()];
    native.commands.insert("zz_halt".into(), halt);
    native.commands.insert("zz_drop".into(), record("zz_drop", "CANCEL_BUILD", false, false));
    native.hotkeys = Some([("stop", "zz_halt"), ("zz_drop", "zz_drop")].map(|(label, command)| CommandHotkey { label: label.into(), command: command.into() }).into());
    native.input_map = map.map(|text| InputMap::parse(text).0);
    native
}

/// A match with the orders system and the HUD's press system; units as [`feed`] numbers them (1 and 2 yards, 4 an
/// enemy's, 3 a rig, 6 a ship), each with an order line.
fn game(profile: Profile, native: NativeCommands, selected: &[u32], jobs: &[(u32, &[u64])]) -> App {
    let feed = feed(profile, selected, jobs);
    let mut link = SimLink::new(Box::new(Sim::new(1)), Box::new(LocalRouter::new()), ME);
    link.feed_with_production(feed.view.clone(), feed.production.clone());
    let content = crate::sim_link::ContentRes(feed.content.clone().unwrap());
    let mut app = app(feed, native);
    app.insert_resource(link).insert_resource(content)
        .insert_resource(Selection(selected.iter().copied().map(EntityId).collect()))
        .insert_resource(OrderTargets((1..=7).map(|id| (EntityId(id), SimVec3::ZERO)).collect()))
        .init_resource::<Aim>().init_resource::<WherePoint>().init_resource::<WaypointPath>()
        .init_resource::<SpecialControls>().init_resource::<StopControls>()
        .add_systems(Update, (crate::ui::hud::special_hotkeys::sync_controls, order, crate::ui::hud::press).chain());
    if profile == Profile::Sta1Classic {
        app.world_mut().resource_mut::<StockState>().profile = Some(crate::shared::ui_profile::UiProfile::Armada1);
    }
    app
}

/// What a frame gives on which `key` goes down while `held` are.
fn press(app: &mut App, held: &[KeyCode], key: KeyCode) -> Vec<CommandKind> {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    held.iter().for_each(|&key| keys.press(key));
    keys.clear();
    keys.press(key);
    app.world_mut().resource_mut::<CommandQueue>().0.clear();
    app.update();
    app.world().resource::<CommandQueue>().0.clone()
}

fn stop(units: &[u32]) -> CommandKind {
    CommandKind::Order(Order::Stop { units: units.iter().copied().map(EntityId).collect() })
}

/// What a producer with a build gets besides its cancel.
fn halt(units: &[u32]) -> CommandKind {
    CommandKind::Order(Order::StopKeepingQueue { units: units.iter().copied().map(EntityId).collect() })
}

#[test]
fn the_input_maps_key_stops_once_and_the_own_keys_do_not() {
    for profile in FAMILY {
        let mut app = game(profile, native(Some(STOP_ON_N)), &[3, 6, 4], &[]);
        for own in [KeyCode::KeyS, KeyCode::Space] {
            assert!(press(&mut app, &[], own).is_empty(), "{profile:?} {own:?}");
        }
        assert!(press(&mut app, &[KeyCode::ShiftRight], KeyCode::KeyN).is_empty(), "{profile:?}: a `-` key held");
        app.world_mut().resource_mut::<Messages<OrderIssued>>().clear();
        assert_eq!(press(&mut app, &[], KeyCode::KeyN), [stop(&[3, 6])], "{profile:?}: one order, own craft only");
        let issued: Vec<_> = app.world_mut().resource_mut::<Messages<OrderIssued>>().drain().map(|m| (m.kind, m.units)).collect();
        assert_eq!(issued, [(OrderKind::Stop, vec![EntityId(3), EntityId(6)])], "{profile:?}: acknowledged once");
        let lines: Vec<_> = app.world().resource::<OrderTargets>().0.keys().map(|id| id.0).collect();
        assert!(!lines.contains(&3) && !lines.contains(&6) && lines.contains(&4), "{profile:?}: {lines:?}");
    }
}

/// One press is answered once, by the units it stops in the order of the selection, also when ships and yards get
/// orders of their own. Before: each order was answered, and two units spoke at once.
#[test]
fn a_stop_of_ships_and_yards_is_acknowledged_once() {
    let jobs: &[(u32, &[u64])] = &[(1, &[11, 12]), (4, &[41])];
    for profile in FAMILY {
        let mut app = game(profile, native(Some(STOP_ON_N)), &[1, 2, 6, 4], jobs);
        app.world_mut().resource_mut::<Messages<OrderIssued>>().clear();
        assert_eq!(press(&mut app, &[], KeyCode::KeyN).len(), 3, "{profile:?}: ships, the yard, its build");
        let issued: Vec<_> = app.world_mut().resource_mut::<Messages<OrderIssued>>().drain().map(|m| (m.kind, m.units)).collect();
        assert_eq!(issued, [(OrderKind::Stop, vec![EntityId(1), EntityId(2), EntityId(6)])], "{profile:?}");
        let lines: Vec<_> = app.world().resource::<OrderTargets>().0.keys().map(|id| id.0).collect();
        assert!([1, 2, 6].iter().all(|id| !lines.contains(id)) && lines.contains(&4), "{profile:?}: {lines:?}");
    }
}

/// One selected unit with the command's source flags is enough: every own selected unit then gets the stop, a yard
/// losing its current build only and stopping whatever else it does. By the map's key, the player's and the button.
#[test]
fn a_ship_in_the_selection_stops_the_yards_too_and_yards_alone_take_no_stop() {
    let cancel = |yard, job| CommandKind::Order(Order::CancelBuild { builder: EntityId(yard), slot: 0, job: BuildQueueId(job) });
    let jobs: &[(u32, &[u64])] = &[(1, &[11, 12]), (4, &[41])];
    for profile in FAMILY {
        for (selected, given) in [
            (&[1, 2, 6, 4][..], vec![stop(&[2, 6]), halt(&[1]), cancel(1, 11)]),
            (&[1, 2][..], Vec::new()),
        ] {
            let mut by_key = game(profile, native(Some(STOP_ON_N)), selected, jobs);
            assert_eq!(press(&mut by_key, &[], KeyCode::KeyN), given, "{profile:?} {selected:?}");
            let mut by_own_key = game(profile, native(Some(STOP_ON_N)), selected, jobs);
            by_own_key.world_mut().resource_mut::<KeyBindings>().rebind(Action::Stop, KeyCode::KeyK);
            assert_eq!(press(&mut by_own_key, &[], KeyCode::KeyK), given, "{profile:?} {selected:?}: rebound");
            assert!(press(&mut by_own_key, &[], KeyCode::KeyN).is_empty(), "{profile:?}");
            let mut no_map = game(profile, native(None), selected, jobs);
            assert_eq!(press(&mut no_map, &[], KeyCode::KeyS), given, "{profile:?} {selected:?}: no input map");
            let mut by_button = game(profile, native(Some(STOP_ON_N)), selected, jobs);
            assert_eq!(super::toggle_tests::click(&mut by_button, Act::Stop), given, "{profile:?} {selected:?}: button");
        }
        // A second quick press takes the next build; a rig's site is dropped by its stop.
        let mut again = game(profile, native(Some(STOP_ON_N)), &[1, 6], jobs);
        press(&mut again, &[], KeyCode::KeyN);
        assert_eq!(press(&mut again, &[], KeyCode::KeyN), [stop(&[6]), halt(&[1]), cancel(1, 12)], "{profile:?}");
        let mut rig = game(profile, native(Some(STOP_ON_N)), &[3], &[(3, &[])]);
        assert_eq!(press(&mut rig, &[], KeyCode::KeyN), [stop(&[3])], "{profile:?}");
    }
}

#[test]
fn a_stop_leaves_an_armed_pick_and_placement() {
    for profile in FAMILY {
        let mut app = game(profile, native(Some(STOP_ON_N)), &[6], &[]);
        let what = app.world().resource::<HudFeed>().content.as_deref().unwrap().key("cc_yard").unwrap();
        let mut state = app.world_mut().resource_mut::<HudState>();
        state.targeting = Some(TargetMode::Rally);
        state.placing = Some(crate::ui::hud::Armed { turns: 0, builder: EntityId(3), what, odf: "cc_yard".into() });
        assert_eq!(press(&mut app, &[], KeyCode::KeyN), [stop(&[6])], "{profile:?}");
        let state = app.world().resource::<HudState>();
        assert!(state.targeting == Some(TargetMode::Rally) && state.placing.is_some(), "{profile:?}");
    }
}

/// A command closes the palette's open menu, by key and by button; an alert command and a press that gives nothing leave
/// it, and STA64's own pages stay.
#[test]
fn a_command_closes_the_open_menu() {
    for profile in FAMILY {
        for (page, after) in [
            (Page::Build, Page::Top), (Page::Formations, Page::Top), (Page::Native(0), Page::Top), (Page::VesselLog, Page::VesselLog),
        ] {
            for by_key in [true, false] {
                let mut app = game(profile, native(Some(STOP_ON_N)), &[6], &[]);
                app.world_mut().resource_mut::<HudState>().page = page;
                if by_key { press(&mut app, &[], KeyCode::KeyN) } else { super::toggle_tests::click(&mut app, Act::Stop) };
                assert_eq!(app.world().resource::<HudState>().page, after, "{profile:?} {page:?} key {by_key}");
            }
        }
        let mut nothing = game(profile, native(Some(STOP_ON_N)), &[1], &[]);
        nothing.world_mut().resource_mut::<HudState>().page = Page::Build;
        assert!(press(&mut nothing, &[], KeyCode::KeyN).is_empty());
        assert_eq!(nothing.world().resource::<HudState>().page, Page::Build, "{profile:?}: yards alone take no stop");
        let state = StockState {
            native: NativeCommands {
                commands: [("zz_calm".to_owned(), record("zz_calm", "GREEN_ALERT", false, false)), ("zz_look".to_owned(), record("zz_look", "SCOUT", false, false))].into(),
                ..Default::default()
            },
            loaded: true, profile: Some(crate::shared::ui_profile::UiProfile::Armada2), ..Default::default()
        };
        let closes = |stem: &str| toggles::closes_menu(Some(&state), &Act::NativeOrder(stem.into()), Page::Native(0));
        assert_eq!((closes("zz_calm"), closes("zz_look")), (false, true));
    }
}

#[test]
fn a_map_that_moves_stop_onto_an_own_key_or_a_chord_is_followed() {
    for profile in FAMILY {
        let mut plain = game(profile, native(Some("stop {\n+ keyboard S\n}\n")), &[6], &[]);
        assert_eq!(press(&mut plain, &[], KeyCode::KeyS), [stop(&[6])], "{profile:?}: once, though both have the key");
        assert!(press(&mut plain, &[], KeyCode::Space).is_empty(), "{profile:?}");
        let mut chord = game(profile, native(Some("stop {\n+ keyboard J\n+ keyboard Control\n}\n")), &[6], &[]);
        assert!(press(&mut chord, &[], KeyCode::KeyJ).is_empty(), "{profile:?}");
        assert_eq!(press(&mut chord, &[KeyCode::ControlLeft], KeyCode::KeyJ), [stop(&[6])], "{profile:?}");
    }
}

#[test]
fn a_players_rebinding_wins_over_the_maps_stop() {
    for profile in FAMILY {
        let mut app = game(profile, native(Some(STOP_ON_N)), &[6], &[]);
        app.world_mut().resource_mut::<KeyBindings>().rebind(Action::Stop, KeyCode::KeyK);
        assert!(press(&mut app, &[], KeyCode::KeyN).is_empty(), "{profile:?}");
        assert_eq!(press(&mut app, &[], KeyCode::KeyK), [stop(&[6])], "{profile:?}");
    }
}

#[test]
fn without_a_usable_stop_control_and_outside_the_family_the_own_keys_stop() {
    let own_keys = |mut app: App, what: &str| {
        for key in [KeyCode::KeyS, KeyCode::Space] {
            assert_eq!(press(&mut app, &[], key), [stop(&[6])], "{what} {key:?}");
        }
        assert!(press(&mut app, &[], KeyCode::KeyN).is_empty(), "{what}");
    };
    for profile in FAMILY {
        // No map, a map without the label, a control of a key STA64 has no input for.
        for map in [None, Some("zz_other {\n+ keyboard N\n}\n"), Some("stop {\n+ keyboard F24\n}\n")] {
            own_keys(game(profile, native(map), &[6], &[]), &format!("{profile:?} {map:?}"));
        }
    }
    own_keys(game(Profile::Sta1Classic, native(Some(STOP_ON_N)), &[6], &[]), "Armada I");
    own_keys(game(Profile::Native, NativeCommands::default(), &[6], &[]), "Native");
}

#[test]
fn on_a_key_shared_with_cancel_a_building_yard_cancels_and_the_ships_stop() {
    let cancel = CommandKind::Order(Order::CancelBuild { builder: EntityId(1), slot: 0, job: BuildQueueId(11) });
    for profile in FAMILY {
        for (selected, given) in [(&[1, 3, 6][..], true), (&[1], false)] {
            // Also with a stop command that yards take: the stop would drop the whole queue.
            for source in [vec!["ship".to_owned()], Vec::new()] {
                let given = match (given, source.is_empty()) {
                    (true, _) => vec![stop(&[3, 6]), halt(&[1]), cancel.clone()],
                    (false, true) => vec![halt(&[1]), cancel.clone()],
                    // A yard alone lacks the stop command's flags: the cancel only.
                    (false, false) => vec![cancel.clone()],
                };
                let mut commands = native(Some(SHARED));
                commands.commands.get_mut("zz_halt").unwrap().source = source.clone();
                let mut app = game(profile, commands, selected, &[(1, &[11, 12])]);
                assert_eq!(press(&mut app, &[], KeyCode::KeyN), given, "{profile:?} {selected:?} {source:?}");
            }
        }
    }
}

#[test]
fn the_stop_keys_name_and_plain_key_follow_the_map() {
    let shown = |map: &str| {
        let stop = StopControls(InputMap::parse(map).0.controls().to_vec());
        (crate::input::input_map::chords_text(&stop.0), stop.plain_key())
    };
    assert_eq!(shown(STOP_ON_N), (Some("KeyN".into()), Some(KeyCode::KeyN)));
    assert_eq!(shown("stop {\n+ keyboard Shift\n+ keyboard N\n}\nstop {\n+ mouse MiddleBtn\n}\n"), (Some("Shift+KeyN, MouseMiddle".into()), None));
    assert_eq!(shown(""), (None, None));
}

/// Armada I: the map gives one key to an order of each page; the one on the page shown is given, and nothing else.
#[test]
fn armada_1_gives_a_shared_key_to_the_button_shown() {
    const HEADER: &str = "int BUTTON_LOCATION_STOP = 1;\nint BUTTON_LOCATION_ORDERS = 2;\nint BUTTON_LOCATION_BACK = 5;\nint BUTTON_LOCATION_ORDER_SCOUT = 3;\n";
    let map = "stop {\n+ keyboard N\n}\nscout {\n+ keyboard N\n}\norders {\n+ keyboard L\n}\nback {\n+ keyboard L\n}\n";
    let mut app = game(Profile::Sta1Classic, native(Some(map)), &[6], &[]);
    app.world_mut().resource_mut::<StockState>().slots = Some(sta_content::ButtonSlots::from_header(HEADER).0);
    let page = |app: &App| app.world().resource::<crate::ui::hud::HudState>().page;
    assert!(press(&mut app, &[], KeyCode::KeyS).is_empty(), "STA64's own key gives way to the map's");
    assert_eq!(press(&mut app, &[], KeyCode::KeyN), [stop(&[6])]);
    press(&mut app, &[], KeyCode::KeyL);
    assert_eq!(page(&app), Page::Orders);
    let given = press(&mut app, &[], KeyCode::KeyN);
    assert!(!given.is_empty() && !given.contains(&stop(&[6])), "{given:?}");
    press(&mut app, &[], KeyCode::KeyL);
    assert_eq!(page(&app), Page::Top);
    // The player's key wins over the map's.
    app.world_mut().resource_mut::<KeyBindings>().rebind(Action::Stop, KeyCode::KeyK);
    assert_eq!(press(&mut app, &[], KeyCode::KeyK), [stop(&[6])]);
    assert!(!press(&mut app, &[], KeyCode::KeyN).contains(&stop(&[6])));
}

/// The palette's page keys open a page whose button is there and go back.
#[test]
fn a_page_key_of_the_map_opens_the_page_and_goes_back() {
    let map = "toggle_formations {\n+ keyboard J\n}\n";
    for profile in FAMILY {
        let page = |app: &App| app.world().resource::<crate::ui::hud::HudState>().page;
        let mut ship = game(profile, native(Some(map)), &[6], &[]);
        press(&mut ship, &[], KeyCode::KeyJ);
        assert_eq!(page(&ship), Page::Formations, "{profile:?}");
        press(&mut ship, &[], KeyCode::KeyJ);
        assert_eq!(page(&ship), Page::Top, "{profile:?}");
        let mut yard = game(profile, native(Some(map)), &[1], &[]);
        press(&mut yard, &[], KeyCode::KeyJ);
        assert_eq!(page(&yard), Page::Top, "{profile:?}: no such button");
    }
}
