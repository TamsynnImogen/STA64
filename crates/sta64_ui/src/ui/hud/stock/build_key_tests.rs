//! Build keys of the install's input map (`hud::build_hotkeys`; read from the executables and the hooks, static),
//! through the systems a key press reaches. Invented names and keys throughout.

use std::sync::Arc;

use sta_content::build_availability::{AvailabilitySlot, SLOTS, flag};
use sta_content::{ContentDb, DefRef, Profile, TechTree, UnitDef};
use sta_sim::command::{CommandKind, LocalRouter, Order};
use sta_sim::view::{UnitFlags, UnitView};
use sta_sim::{EntityId, Fixed, PlayerId, Sim, Vec3 as SimVec3, WorldView};

use super::cancel_capture_tests::{FAMILY, ME};
use super::commands::{CommandHotkey, NativeCommands};
use super::toggle_tests::{app, record};
use super::*;
use crate::input::input_map::{InputMap, SpecialControls};
use crate::shared::keys::{BuildKeys, FunctionKeys, Action, KeyBindings};
use crate::input::orders::{Aim, order};
use crate::shared::selection::OrderTargets;
use crate::input::where_point::WherePoint;
use crate::shared::selection::WaypointPath;
use crate::sim_link::{CommandQueue, Selection, SimLink};
use crate::ui::hud::{Armed, ExternalFeed, HudPlugin, HudState, build_hotkeys};
use crate::ui::ingame_menu::PlayerPause;

/// J: a ship of both yards' lists and one that only the dock builds. K: a second ship of the yard. F10: a ship. L: one the technology
/// tree withholds. U: a station. S, B, F1: further ships of the yard on keys STA64 uses itself.
const MAP: &str = "bc_bk_scout {\n+ keyboard J\n- keyboard Shift\n}\nBC_BK_Barge.odf {\n+ keyboard J\n- keyboard Shift\n}\n\
    bc_bk_hauler {\n+ keyboard K\n}\nbc_bk_ten {\n+ keyboard F10\n}\nbc_bk_late {\n+ keyboard L\n}\nbc_bk_yard {\n+ keyboard U\n}\n\
    bc_bk_stop {\n+ keyboard S\n}\nbc_bk_menu {\n+ keyboard B\n}\nbc_bk_one {\n+ keyboard F1\n}\n";

const YARD: u32 = 1;
const YARD_TWO: u32 = 2;
const DOCK: u32 = 3;
const RIG: u32 = 4;
const SHIP: u32 = 5;
const MODULES: u32 = 6;
const LAB: u32 = 7;
const RIG_TWO: u32 = 8;
/// Classes that differ in the flags of the research and the evolve menu only.
const PLAIN_LAB: u32 = 9;
const FLAG_LAB: u32 = 10;
const FLAG_NEST: u32 = 11;

/// Own units as the constants number them, `selected` of them. The scout sets a `hotkeyLabel`.
fn feed(profile: Profile, selected: &[u32]) -> HudFeed {
    let ships = ["bk_scout", "bk_barge", "bk_hauler", "bk_ten", "bk_late", "bk_plain", "bk_stop", "bk_menu", "bk_one"];
    let list = |odfs: &[&str]| odfs.iter().map(|&odf| DefRef::new(odf)).collect::<Vec<_>>();
    let producer = |odf: &str, class: &str, items: &[&str]| {
        let mut unit = UnitDef::new(odf, class);
        unit.build.list = list(items);
        unit
    };
    let flagged = |odf: &str, class: &str, text: &str| {
        let mut unit = producer(odf, class, &["bk_scout"]);
        unit.raw = Arc::new(sta_odf::resolve(odf, &mut |_| Some(text.to_owned())).unwrap());
        unit
    };
    let yard = ["bk_scout", "bk_hauler", "bk_ten", "bk_late", "bk_plain", "bk_stop", "bk_menu", "bk_one"];
    let mut db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(producer("bk_yard", "shipyard", &yard)).unit(producer("bk_dock", "shipyard", &["bk_scout", "bk_barge"]))
        .unit(producer("bk_rig", "constructionrig", &["bk_yard"])).unit(producer("bk_modules", "buildyard", &["bk_scout"]))
        .unit(flagged("bk_lab", "research", "research = 1\n")).unit(flagged("bk_plain_lab", "research", ""))
        .unit(flagged("bk_flag_lab", "shipyard", "research = 1\n")).unit(flagged("bk_flag_nest", "shipyard", "evolve = 1\n"));
    for odf in ships {
        let mut ship = UnitDef::new(odf, "craft");
        if matches!(odf, "bk_scout" | "bk_plain") {
            ship.raw = Arc::new(sta_odf::resolve(odf, &mut |_| Some("hotkeyLabel = \"HOTKEY_P\"\n".to_owned())).unwrap());
        }
        db = db.unit(ship);
    }
    let open = ships.iter().filter(|&&odf| odf != "bk_late").chain(&["bk_yard", "bk_dock", "bk_rig", "bk_modules", "bk_lab", "bk_plain_lab", "bk_flag_lab", "bk_flag_nest"]);
    let tree = open.map(|odf| format!("{odf} 0\n")).chain(["bk_late 1 bk_missing\nbk_missing 0\n".to_owned()]).collect::<String>();
    let db = Arc::new(db.tech_tree(TechTree::parse("t.tt", &tree).0).build().unwrap());
    let unit = |id: u32, odf: &str| UnitView {
        id: EntityId(id), def: db.key(odf).unwrap(), owner: ME,
        pos: SimVec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        crew: Some([Fixed::from_int(50), Fixed::from_int(100)]), energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    };
    let view = WorldView {
        units: vec![
            unit(YARD, "bk_yard"), unit(YARD_TWO, "bk_yard"), unit(DOCK, "bk_dock"), unit(RIG, "bk_rig"),
            unit(SHIP, "bk_ten"), unit(MODULES, "bk_modules"), unit(LAB, "bk_lab"),
            unit(RIG_TWO, "bk_rig"),
            unit(PLAIN_LAB, "bk_plain_lab"), unit(FLAG_LAB, "bk_flag_lab"), unit(FLAG_NEST, "bk_flag_nest"),
        ],
        ..Default::default()
    };
    HudFeed { view: Arc::new(view), player: ME, selected: selected.iter().copied().map(EntityId).collect(), content: Some(db), ..Default::default() }
}

fn open_chat(world: &mut World) {
    world.insert_resource(crate::shared::text_entry::CheatInput { open: true, ..default() });
}

/// F10 presses STA64's own function key saw.
#[derive(Resource, Default)]
struct OwnTen(usize);

/// A match with the systems a key press reaches, on the palette's top page.
fn game_of(feed: HudFeed, native: NativeCommands) -> App {
    let mut link = SimLink::new(Box::new(Sim::new(1)), Box::new(LocalRouter::new()), ME);
    link.feed_with_production(feed.view.clone(), feed.production.clone());
    let content = crate::sim_link::ContentRes(feed.content.clone().unwrap());
    let selection = Selection(feed.selected.clone());
    let mut app = app(feed, native);
    app.insert_resource(link).insert_resource(content).insert_resource(selection)
        .init_resource::<OrderTargets>().init_resource::<Aim>().init_resource::<WherePoint>().init_resource::<WaypointPath>()
        .init_resource::<SpecialControls>().init_resource::<BuildKeys>().init_resource::<OwnTen>()
        .add_systems(Update, (
            build_hotkeys::release_keys, build_hotkeys::take_keys, order, crate::ui::hud::press,
            |keys: FunctionKeys, mut seen: ResMut<OwnTen>| seen.0 += usize::from(keys.just_pressed(KeyCode::F10)),
        ).chain());
    app
}

fn native(map: Option<&str>) -> NativeCommands {
    NativeCommands { input_map: map.map(|text| InputMap::parse(text).0), ..Default::default() }
}

fn game(profile: Profile, selected: &[u32]) -> App {
    game_of(feed(profile, selected), native(Some(MAP)))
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

/// The (producer, item) of each build; panics on any other command.
fn builds(app: &App, given: &[CommandKind]) -> Vec<(u32, String)> {
    let db = app.world().resource::<HudFeed>().content.clone().unwrap();
    given.iter().map(|kind| match kind {
        CommandKind::Order(Order::Build { builder, what, at: None }) => (builder.0, db.unit(*what).unwrap().odf.clone()),
        other => panic!("{other:?}"),
    }).collect()
}

fn built(app: &mut App, held: &[KeyCode], key: KeyCode) -> Vec<(u32, String)> {
    let given = press(app, held, key);
    builds(app, &given)
}

fn one(unit: u32, odf: &str) -> (u32, String) {
    (unit, odf.to_owned())
}

#[test]
fn an_items_key_builds_it_whatever_page_is_open_once_per_press() {
    for profile in FAMILY {
        for page in [Page::Top, Page::Build, Page::VesselLog] {
            let mut app = game(profile, &[YARD]);
            app.world_mut().resource_mut::<HudState>().page = page;
            assert_eq!(built(&mut app, &[], KeyCode::KeyJ), [one(YARD, "bk_scout")], "{profile:?} {page:?}: the yard has no barge");
            assert_eq!(app.world().resource::<HudState>().page, page, "{profile:?}: a yard's menu stays");
            // The key stays down.
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
            app.world_mut().resource_mut::<CommandQueue>().0.clear();
            app.update();
            assert!(app.world().resource::<CommandQueue>().0.is_empty(), "{profile:?}: no repeat");
            assert!(press(&mut app, &[KeyCode::ShiftLeft], KeyCode::KeyJ).is_empty(), "{profile:?}: a `-` key held");
            assert_eq!(built(&mut app, &[KeyCode::ShiftLeft], KeyCode::KeyK), [one(YARD, "bk_hauler")], "{profile:?}: Shift means nothing itself");
        }
    }
}

#[test]
fn two_items_on_one_key_are_both_built() {
    for profile in FAMILY {
        assert_eq!(built(&mut game(profile, &[DOCK]), &[], KeyCode::KeyJ), [one(DOCK, "bk_scout"), one(DOCK, "bk_barge")], "{profile:?}");
    }
}

#[test]
fn an_item_without_a_control_or_not_buildable_has_no_key() {
    for profile in FAMILY {
        let mut app = game(profile, &[YARD]);
        app.world_mut().resource_mut::<HudState>().page = Page::Build;
        // Its class sets a `hotkeyLabel`, which is only text while a map is loaded.
        assert!(press(&mut app, &[], KeyCode::KeyP).is_empty(), "{profile:?}");
        assert!(press(&mut app, &[], KeyCode::KeyL).is_empty(), "{profile:?}: the technology tree withholds it");
        // A ship first in the selection: no producer is asked.
        assert!(press(&mut game(profile, &[SHIP, YARD]), &[], KeyCode::KeyK).is_empty(), "{profile:?}");
    }
}

#[test]
fn a_hidden_item_has_no_key() {
    // Fleet Operations 3.x hides the button by the producer's availability flags.
    let hidden = |flags| {
        let mut feed = feed(Profile::Fo3, &[YARD]);
        let old = feed.content.take().unwrap();
        let mut db = ContentDb::builder().profile(Profile::Fo3).features(Profile::Fo3.features());
        for unit in old.units() {
            let mut unit = unit.clone();
            if unit.odf == "bk_yard" {
                unit.build.availability = (0..SLOTS).map(|slot| AvailabilitySlot {
                    item: unit.build.list.get(slot).cloned(), flags: if slot == 1 { flags } else { 0 }, parent: slot as i64,
                }).collect();
            }
            db = db.unit(unit);
        }
        feed.content = Some(Arc::new(db.build().unwrap()));
        built(&mut game_of(feed, native(Some(MAP))), &[], KeyCode::KeyK)
    };
    assert_eq!(hidden(flag::CAP_ROOM), [one(YARD, "bk_hauler")]);
    assert!(hidden(flag::CAP_FULL).is_empty());
}

#[test]
fn every_yard_of_the_class_builds_one_and_a_routed_selection_one_in_all() {
    for profile in FAMILY {
        let selection = feed(profile, &[YARD, YARD_TWO]);
        let mut both = game_of(selection.clone(), native(Some(MAP)));
        assert_eq!(built(&mut both, &[], KeyCode::KeyK), [one(YARD, "bk_hauler"), one(YARD_TWO, "bk_hauler")], "{profile:?}");
        let mut routed = selection;
        let db = routed.content.take().unwrap();
        let rules = db.rules().clone().with_a2fo_yard_routing(true);
        routed.content = Some(Arc::new((*db).clone().with_rules(rules)));
        let mut routed = game_of(routed, native(Some(MAP)));
        assert_eq!(built(&mut routed, &[], KeyCode::KeyK), [one(YARD, "bk_hauler")], "{profile:?}");
        assert_eq!(built(&mut routed, &[], KeyCode::KeyK), [one(YARD_TWO, "bk_hauler")], "{profile:?}: the other one next");
    }
}

#[test]
fn a_mixed_selection_builds_in_roots_only() {
    let barge = "bc_bk_barge {\n+ keyboard J\n}\nbc_bk_scout {\n+ keyboard K\n}\nbc_bk_yard {\n+ keyboard U\n}\n";
    let given = |profile, selected: &[u32], key| built(&mut game_of(feed(profile, selected), native(Some(barge))), &[], key);
    for profile in FAMILY {
        let roots = profile == Profile::Fo4;
        let when_roots = |builds: &[(u32, String)]| if roots { builds.to_vec() } else { Vec::new() };
        assert_eq!(given(profile, &[YARD, DOCK], KeyCode::KeyJ), when_roots(&[one(DOCK, "bk_barge")]), "{profile:?}: the other class is asked");
        assert_eq!(given(profile, &[YARD, DOCK], KeyCode::KeyK), when_roots(&[one(YARD, "bk_scout"), one(DOCK, "bk_scout")]), "{profile:?}: each its own");
        assert_eq!(given(profile, &[YARD, SHIP], KeyCode::KeyK), when_roots(&[one(YARD, "bk_scout")]), "{profile:?}: a ship beside");
        assert!(given(profile, &[YARD, DOCK, RIG], KeyCode::KeyJ).is_empty(), "{profile:?}: only the last other class is asked");
        assert!(given(profile, &[LAB, DOCK], KeyCode::KeyJ).is_empty(), "{profile:?}: not after a research station");
        assert!(given(profile, &[YARD, RIG], KeyCode::KeyU).is_empty(), "{profile:?}: a site needs a single unit");
    }
}

#[test]
fn a_module_yard_has_no_build_keys_under_the_hooks() {
    for profile in FAMILY {
        let given = built(&mut game(profile, &[MODULES]), &[], KeyCode::KeyJ);
        assert_eq!(given.is_empty(), profile != Profile::Sta2Classic, "{profile:?}");
    }
}

#[test]
fn a_rigs_key_starts_the_placement_and_closes_the_build_menu() {
    for profile in FAMILY {
        for page in [Page::Top, Page::Build] {
            let mut app = game(profile, &[RIG]);
            let mut state = app.world_mut().resource_mut::<HudState>();
            (state.page, state.targeting) = (page, Some(TargetMode::Move));
            assert!(press(&mut app, &[], KeyCode::KeyU).is_empty(), "{profile:?}: no order before the site");
            let state = app.world().resource::<HudState>();
            assert!(matches!(&state.placing, Some(Armed { builder: EntityId(RIG), odf, .. }) if odf == "bk_yard"), "{profile:?}");
            assert_eq!((state.targeting, state.page), (None, Page::Top), "{profile:?}");
        }
    }
}

#[test]
fn a_press_closes_the_palettes_other_menus_but_the_ai_menu() {
    for profile in FAMILY {
        for (unit, page, after) in [
            (YARD, Page::Formations, Page::Top), (YARD, Page::Native(1), Page::Top), (YARD, Page::Native(2), Page::Native(2)),
            (LAB, Page::Build, Page::Top), (YARD, Page::Build, Page::Build), (PLAIN_LAB, Page::Build, Page::Build),
            (FLAG_LAB, Page::Build, Page::Top), (FLAG_NEST, Page::Build, Page::Top),
        ] {
            let mut native = native(Some(MAP));
            native.groups = vec!["normal".into(), "orders".into(), "ai".into()];
            let mut app = game_of(feed(profile, &[unit]), native);
            app.world_mut().resource_mut::<HudState>().page = page;
            assert_eq!(built(&mut app, &[], KeyCode::KeyJ), [one(unit, "bk_scout")], "{profile:?} {page:?}");
            assert_eq!(app.world().resource::<HudState>().page, after, "{profile:?} {page:?}");
            // A key without an item closes nothing.
            app.world_mut().resource_mut::<HudState>().page = page;
            press(&mut app, &[], KeyCode::KeyQ);
            assert_eq!(app.world().resource::<HudState>().page, page, "{profile:?} {page:?}");
        }
    }
}

#[test]
fn a_command_on_the_same_key_acts_too_and_first() {
    for profile in FAMILY {
        let mut native = native(Some("stop {\n+ keyboard K\n}\nbc_bk_hauler {\n+ keyboard K\n}\n"));
        native.commands.insert("zz_halt".into(), record("zz_halt", "STOP", false, false));
        native.hotkeys = Some(vec![CommandHotkey { label: "stop".into(), command: "zz_halt".into() }]);
        let mut app = game_of(feed(profile, &[YARD]), native);
        let given = press(&mut app, &[], KeyCode::KeyK);
        assert!(matches!(given[0], CommandKind::Order(Order::Stop { .. })), "{profile:?}: {given:?}");
        assert_eq!(builds(&app, &given[1..]), [one(YARD, "bk_hauler")], "{profile:?}");
    }
}

#[test]
fn an_item_takes_its_key_from_sta64s_own_fixed_keys_only_while_its_producer_is_selected() {
    for profile in FAMILY {
        let mut yard = game(profile, &[YARD]);
        // The own stop key would drop the queue, the formation key set one, the build key open the page, F10 leave.
        for (key, odf) in [(KeyCode::KeyS, "bk_stop"), (KeyCode::F1, "bk_one"), (KeyCode::KeyB, "bk_menu"), (KeyCode::F10, "bk_ten")] {
            assert_eq!(built(&mut yard, &[], key), [one(YARD, odf)], "{profile:?} {key:?}");
        }
        assert_eq!(yard.world().resource::<HudState>().page, Page::Top, "{profile:?}");
        assert_eq!(yard.world().resource::<OwnTen>().0, 0, "{profile:?}");

        let mut ship = game(profile, &[SHIP]);
        assert!(matches!(press(&mut ship, &[], KeyCode::KeyS)[..], [CommandKind::Order(Order::Stop { .. })]), "{profile:?}");
        assert!(matches!(press(&mut ship, &[], KeyCode::F1)[..], [CommandKind::Order(Order::Formation { .. })]), "{profile:?}");
        press(&mut ship, &[], KeyCode::F10);
        assert_eq!(ship.world().resource::<OwnTen>().0, 1, "{profile:?}");
    }
    // Paused, nothing is built and the own key acts.
    let mut paused = game(Profile::Fo4, &[YARD]);
    paused.insert_resource(PlayerPause(true));
    assert!(press(&mut paused, &[], KeyCode::F10).is_empty());
    assert_eq!(paused.world().resource::<OwnTen>().0, 1);
    // An item that cannot be built now keeps its key all the same.
    let mut late = game_of(feed(Profile::Fo4, &[YARD]), native(Some("bc_bk_late {\n+ keyboard F10\n}\n")));
    assert!(press(&mut late, &[], KeyCode::F10).is_empty());
    assert_eq!(late.world().resource::<OwnTen>().0, 0);
}

#[test]
fn a_station_leaves_its_key_alone_while_several_units_are_selected() {
    for profile in FAMILY {
        // Two construction ships, and one with a ship beside it.
        for beside in [RIG_TWO, SHIP] {
            let mut app = game_of(feed(profile, &[RIG, beside]), native(Some("bc_bk_yard {\n+ keyboard F1\n}\n")));
            let given = press(&mut app, &[], KeyCode::F1);
            assert!(matches!(given[..], [CommandKind::Order(Order::Formation { .. })]), "{profile:?} {beside}: {given:?}");
            assert!(app.world().resource::<HudState>().placing.is_none(), "{profile:?} {beside}");
        }
        let mut alone = game_of(feed(profile, &[RIG]), native(Some("bc_bk_yard {\n+ keyboard F1\n}\n")));
        assert!(press(&mut alone, &[], KeyCode::F1).is_empty(), "{profile:?}");
        assert!(alone.world().resource::<HudState>().placing.is_some(), "{profile:?}");
    }
}

/// The key goes down as the window reports it, through [`HudPlugin`]'s own schedule: the item takes it before any
/// `Update` system reads it, and only while the match takes keys.
#[test]
fn the_plugin_takes_an_items_key_before_the_games_own_keys_and_only_in_play() {
    use bevy::input::{ButtonState, keyboard::{Key, KeyboardInput, NativeKey}};
    // The builds F10 gives and how often STA64's own F10 key saw it, after `set` changed the match.
    let ten = |set: &dyn Fn(&mut World)| {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::input::InputPlugin));
        crate::app::configure_sets(&mut app);
        app.insert_resource(crate::shared::ui_profile::UiProfile::Armada2).insert_resource(super::tests::config()).insert_resource(feed(Profile::Sta2Classic, &[YARD]))
            .insert_resource(ExternalFeed).insert_resource(Selection(vec![EntityId(YARD)]))
            .init_resource::<KeyBindings>().init_resource::<OwnTen>()
            .add_plugins(HudPlugin)
            .add_systems(Update, |keys: FunctionKeys, mut seen: ResMut<OwnTen>| seen.0 += usize::from(keys.just_pressed(KeyCode::F10)));
        app.update();
        app.world_mut().resource_mut::<StockState>().native = native(Some(MAP));
        set(app.world_mut());
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::F10, logical_key: Key::Unidentified(NativeKey::Unidentified), state: ButtonState::Pressed,
            text: None, repeat: false, window: Entity::PLACEHOLDER,
        });
        app.update();
        let given = app.world().resource::<CommandQueue>().0.clone();
        // Held on, the key is nobody's press.
        app.update();
        assert!(app.world().resource::<BuildKeys>().0.is_empty());
        (builds(&app, &given), app.world().resource::<OwnTen>().0)
    };
    assert_eq!(ten(&|_| {}), (vec![one(YARD, "bk_ten")], 0));
    type Change<'a> = (&'a str, &'a dyn Fn(&mut World));
    let closed: [Change; 5] = [
        ("in-game menu", &|w| w.insert_resource(crate::shared::run::InGameMenu { open: true, ..Default::default() })),
        ("chat", &|w| open_chat(w)),
        ("pause", &|w| w.insert_resource(PlayerPause(true))),
        ("cutscene", &|w| w.insert_resource(crate::shared::run::CineractiveState { on: true, ..Default::default() })),
        ("editor", &|w| w.insert_resource(crate::shared::run::EditorOpen)),
    ];
    for (name, set) in closed {
        assert_eq!(ten(set), (Vec::new(), 1), "{name}");
    }
}

#[test]
fn a_players_rebinding_wins_over_an_item() {
    for profile in FAMILY {
        let mut app = game(profile, &[YARD]);
        app.world_mut().resource_mut::<KeyBindings>().rebind(Action::BuildMenu, KeyCode::KeyK);
        assert!(press(&mut app, &[], KeyCode::KeyK).is_empty(), "{profile:?}");
        assert_eq!(app.world().resource::<HudState>().page, Page::Build, "{profile:?}: the player's build key");
        assert_eq!(built(&mut app, &[], KeyCode::KeyB), [one(YARD, "bk_menu")], "{profile:?}: the key it left");
    }
}

#[test]
fn nothing_is_built_while_paused_typing_or_in_the_menu() {
    for profile in FAMILY {
        let mut paused = game(profile, &[YARD]);
        paused.insert_resource(PlayerPause(true));
        assert!(press(&mut paused, &[], KeyCode::KeyK).is_empty(), "{profile:?}");
        let mut menu = game(profile, &[YARD]);
        menu.insert_resource(crate::shared::run::InGameMenu { open: true, ..Default::default() });
        assert!(press(&mut menu, &[], KeyCode::KeyK).is_empty(), "{profile:?}");
        let mut chat = game(profile, &[YARD]);
        open_chat(chat.world_mut());
        assert!(press(&mut chat, &[], KeyCode::KeyK).is_empty(), "{profile:?}");
        let mut field = game(profile, &[YARD]);
        field.insert_resource(crate::ui::theme::KitCapture { keyboard: true, ..Default::default() });
        assert!(press(&mut field, &[], KeyCode::KeyK).is_empty(), "{profile:?}");
    }
}

#[test]
fn without_a_map_the_build_pages_labels_give_the_keys_and_armada_one_has_none() {
    let on_page = |profile, page, map| {
        let mut app = game_of(feed(profile, &[YARD]), native(map));
        if profile == Profile::Sta1Classic {
            app.world_mut().resource_mut::<StockState>().profile = Some(crate::shared::ui_profile::UiProfile::Armada1);
        }
        app.world_mut().resource_mut::<HudState>().page = page;
        built(&mut app, &[], KeyCode::KeyP)
    };
    for profile in FAMILY {
        assert_eq!(on_page(profile, Page::Build, None), [one(YARD, "bk_scout")], "{profile:?}");
        assert!(on_page(profile, Page::Top, None).is_empty(), "{profile:?}");
    }
    assert!(on_page(Profile::Sta1Classic, Page::Build, Some("bc_bk_scout {\n+ keyboard P\n}\n")).is_empty());
}

#[test]
fn an_enemys_yard_builds_nothing() {
    let mut foreign = feed(Profile::Fo4, &[YARD]);
    Arc::make_mut(&mut foreign.view).units[0].owner = PlayerId(2);
    assert!(press(&mut game_of(foreign, native(Some(MAP))), &[], KeyCode::KeyK).is_empty());
}

/// Armada I: a control builds the first class of the build list whose `keymapLabel` is the control's name, exact in case.
#[test]
fn armada_one_builds_by_the_keymap_label() {
    let label = |odf: &str| match odf {
        "bk_scout" | "bk_hauler" => Some("zz_scout"),
        "bk_late" => Some("zz_late"),
        "bk_yard" => Some("zz_yard"),
        _ => None,
    };
    let game = |profile, ui, selected: &[u32]| {
        let mut feed = feed(profile, selected);
        let old = feed.content.take().unwrap();
        let mut db = ContentDb::builder().profile(profile).features(profile.features());
        for unit in old.units() {
            let mut unit = unit.clone();
            if let Some(label) = label(&unit.odf) {
                unit.raw = Arc::new(sta_odf::resolve(&unit.odf, &mut |_| Some(format!("keymapLabel = \"{label}\"\n"))).unwrap());
            }
            db = db.unit(unit);
        }
        let tree = old.units().map(|unit| if unit.odf == "bk_late" { "bk_late 1 bk_missing\nbk_missing 0\n".to_owned() } else { format!("{} 0\n", unit.odf) }).collect::<String>();
        feed.content = Some(Arc::new(db.tech_tree(TechTree::parse("t.tt", &tree).0).build().unwrap()));
        let map = "zz_scout {\n+ keyboard J\n}\nZZ_LATE {\n+ keyboard K\n}\nzz_yard {\n+ keyboard U\n}\nzz_nobody {\n+ keyboard L\n}\n";
        let mut app = game_of(feed, native(Some(map)));
        app.world_mut().resource_mut::<StockState>().profile = Some(ui);
        app
    };
    use crate::shared::ui_profile::UiProfile;
    let mut yard = game(Profile::Sta1Classic, UiProfile::Armada1, &[YARD]);
    assert_eq!(built(&mut yard, &[], KeyCode::KeyJ), [one(YARD, "bk_scout")], "the first of the two on the list, one press one ship");
    for key in [KeyCode::KeyK, KeyCode::KeyL, KeyCode::KeyU] {
        assert!(press(&mut yard, &[], key).is_empty(), "{key:?}: another case, no class, not on the list");
    }
    // A rig's station waits for its place.
    let mut rig = game(Profile::Sta1Classic, UiProfile::Armada1, &[RIG]);
    assert!(press(&mut rig, &[], KeyCode::KeyU).is_empty());
    assert!(matches!(&rig.world().resource::<HudState>().placing, Some(Armed { builder: EntityId(RIG), odf, .. }) if odf == "bk_yard"));
    // A ship builds nothing, and the other games do not read the key.
    assert!(press(&mut game(Profile::Sta1Classic, UiProfile::Armada1, &[SHIP]), &[], KeyCode::KeyJ).is_empty());
    for profile in FAMILY {
        assert!(press(&mut game(profile, UiProfile::Armada2, &[YARD]), &[], KeyCode::KeyJ).is_empty(), "{profile:?}");
    }
}

/// Armada I: a build key on one of the speed rail's keys builds and leaves the rail's special alone.
#[test]
fn armada_one_build_key_wins_over_the_rail() {
    let mut weapon = sta_content::WeaponDef::new("bk_mine", "special", sta_content::WeaponKind::Beam);
    weapon.a1_special = Some(sta_content::A1SpecialDef::new(sta_content::A1SpecialKind::Mines));
    weapon.raw = Arc::new(sta_odf::resolve("bk_mine", &mut |_| Some("buttonSlot = 2\n".to_owned())).unwrap());
    let mut db = ContentDb::builder().profile(Profile::Sta1Classic).features(Profile::Sta1Classic.features()).weapon(weapon);
    let mut feed = feed(Profile::Sta1Classic, &[RIG]);
    for unit in feed.content.take().unwrap().units() {
        let mut unit = unit.clone();
        match unit.odf.as_str() {
            "bk_rig" => unit.hardpoints.push(sta_content::Hardpoint { weapon: DefRef::new("bk_mine"), node: String::new(), arc: None }),
            "bk_yard" => unit.raw = Arc::new(sta_odf::resolve("bk_yard", &mut |_| Some("keymapLabel = \"zz_yard\"\n".to_owned())).unwrap()),
            _ => {}
        }
        db = db.unit(unit);
    }
    feed.content = Some(Arc::new(db.build().unwrap()));
    // The ids may have moved with the weapon.
    let content = feed.content.clone().unwrap();
    for (unit, odf) in Arc::make_mut(&mut feed.view).units.iter_mut().zip(["bk_yard", "bk_yard", "bk_dock", "bk_rig", "bk_ten", "bk_modules", "bk_lab", "bk_rig", "bk_plain_lab", "bk_flag_lab", "bk_flag_nest"]) {
        unit.def = content.key(odf).unwrap();
    }
    let game = |map| {
        let mut app = game_of(feed.clone(), native(map));
        app.world_mut().resource_mut::<StockState>().profile = Some(crate::shared::ui_profile::UiProfile::Armada1);
        app
    };
    let mut rail = game(None);
    assert!(matches!(press(&mut rail, &[], KeyCode::F2).as_slice(), [CommandKind::Order(Order::Special { .. })]), "without a build key");
    let mut rig = game(Some("zz_yard {\n+ keyboard F2\n}\n"));
    assert!(press(&mut rig, &[], KeyCode::F2).is_empty(), "no special");
    assert!(rig.world().resource::<HudState>().placing.is_some(), "the station waits for its place");
}
