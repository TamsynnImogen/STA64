//! The cancel and capture commands of the Armada II family's palette and their command hotkey pairs (read from the
//! executable, static). Invented names throughout.

use std::sync::Arc;

use sta_content::{ContentDb, Profile, UnitDef};
use sta_sim::command::{BuildQueueId, CommandKind, Order};
use sta_sim::production::view::{ProductionJobView, ProductionView};
use sta_sim::view::{UnitFlags, UnitView};
use sta_sim::{EntityId, Fixed, PlayerId, Vec3 as SimVec3, WorldView};

use super::commands::NativeCommands;
use super::toggle_tests::{app, click, key, record};
use super::*;
use crate::input::input_map::{CancelControls, InputMap};
use crate::shared::keys::{Action, KeyBindings};
use crate::ui::hud::{HudState, model};

pub(super) const ME: PlayerId = PlayerId(1);
pub(super) const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// Invented keys: cancel on J, capture on Shift+L.
const MAP: &str = "zz_drop {\n+ keyboard J\n}\nzz_take {\n+ keyboard L\n+ keyboard Shift\n}\n";

/// Units 1 and 2 own yards, 3 an own rig, 4 an enemy yard, 5 an own boarding ship, 6 an own ship that cannot
/// board, 7 an own idle yard; `jobs` gives (builder, queue ids), an empty list a rig's site.
pub(super) fn feed(profile: Profile, selected: &[u32], jobs: &[(u32, &[u64])]) -> HudFeed {
    let ship = UnitDef::new("cc_ship", "craft");
    let mut boarder = UnitDef::new("cc_boarder", "craft");
    boarder.transport.welding_anim_speed = Some(Fixed::ZERO);
    boarder.raw = Arc::new(sta_odf::resolve("cc_boarder", &mut |_| Some("classLabel = \"craft\"\nassault = 1\n".to_owned())).unwrap());
    let mut yard = UnitDef::new("cc_yard", "shipyard");
    yard.build.list = vec![sta_content::DefRef::new("cc_ship")];
    let mut rig = UnitDef::new("cc_rig", "constructionrig");
    rig.build.list = vec![sta_content::DefRef::new("cc_yard")];
    let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship).unit(boarder).unit(yard).unit(rig).build().unwrap());
    let unit = |id: u32, odf: &str, owner: PlayerId| UnitView {
        id: EntityId(id), def: db.key(odf).unwrap(), owner,
        pos: SimVec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        crew: Some([Fixed::from_int(50), Fixed::from_int(100)]), energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    };
    let view = WorldView {
        units: vec![
            unit(1, "cc_yard", ME), unit(2, "cc_yard", ME), unit(3, "cc_rig", ME), unit(4, "cc_yard", PlayerId(2)),
            unit(5, "cc_boarder", ME), unit(6, "cc_ship", ME), unit(7, "cc_yard", ME),
        ],
        ..Default::default()
    };
    let what = db.key("cc_ship").unwrap();
    let job = |queue_id| ProductionJobView { queue_id, def: what, progress: Fixed::ZERO, paid: true, started: false };
    let production = jobs.iter().map(|&(builder, ids)| ProductionView {
        builder: EntityId(builder),
        jobs: if ids.is_empty() { vec![job(None)] } else { ids.iter().map(|&id| job(Some(BuildQueueId(id)))).collect() },
        site: None, portal: None, research: None, officer_upgrades: None,
    }).collect();
    HudFeed {
        view: Arc::new(view), player: ME, selected: selected.iter().copied().map(EntityId).collect(),
        content: Some(db), production, ..Default::default()
    }
}

/// Both commands with their pairs and the input map.
fn native() -> NativeCommands {
    let mut native = NativeCommands::default();
    native.commands.insert("zz_drop".into(), record("zz_drop", "CANCEL_BUILD", false, false));
    let mut capture = record("zz_take", "TRANSPORT_ATTACK", true, false);
    capture.source = vec!["assault".into()];
    native.commands.insert("zz_take".into(), capture);
    native.hotkeys = Some(["zz_drop", "zz_take"].map(|name| commands::CommandHotkey { label: name.into(), command: name.into() }).into());
    native.input_map = Some(InputMap::parse(MAP).0);
    native
}

fn cancel(builder: u32, job: u64) -> CommandKind {
    CommandKind::Order(Order::CancelBuild { builder: EntityId(builder), slot: 0, job: BuildQueueId(job) })
}

#[test]
fn the_cancel_pair_ends_the_current_build_of_every_selected_producer_and_nothing_more() {
    for profile in FAMILY {
        // Two yards with longer queues, an idle yard, a ship and an enemy's yard: one job each of the own two.
        let jobs: &[(u32, &[u64])] = &[(1, &[11, 12, 13]), (2, &[21, 22]), (4, &[41])];
        let mut yards = app(feed(profile, &[1, 2, 7, 6, 4], jobs), native());
        yards.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Rally);
        assert_eq!(key(&mut yards, KeyCode::KeyJ), [cancel(1, 11), cancel(2, 21)], "{profile:?}");
        assert_eq!(yards.world().resource::<HudState>().targeting, Some(TargetMode::Rally), "{profile:?}: the armed pick stays");
        // A rig's site is no queue entry: the rig stops.
        let mut rig = app(feed(profile, &[3], &[(3, &[])]), native());
        assert_eq!(key(&mut rig, KeyCode::KeyJ), [CommandKind::Order(Order::Stop { units: vec![EntityId(3)] })], "{profile:?}");
        // Nothing to build: nothing given, a moving rig keeps moving.
        let mut idle = app(feed(profile, &[3, 7, 6], &[]), native());
        assert!(key(&mut idle, KeyCode::KeyJ).is_empty(), "{profile:?}");
    }
}

#[test]
fn the_cancel_button_takes_one_build_and_is_greyed_without_one() {
    for profile in FAMILY {
        let mut yard = app(feed(profile, &[1], &[(1, &[11, 12])]), native());
        assert_eq!(click(&mut yard, Act::Cancel(EntityId(1))), [cancel(1, 11)], "{profile:?}");
        let look = |jobs| model::grid(&feed(profile, &[1], jobs), Page::Build).into_iter().find(|b| matches!(b.act, Act::Cancel(_))).unwrap().look;
        assert_eq!(look(&[(1, &[11])]), Look::Ready, "{profile:?}");
        assert_eq!(look(&[]), Look::Locked, "{profile:?}");
    }
    // Armada I and Native keep the button that drops the whole queue.
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let f = feed(profile, &[1], &[(1, &[11, 12])]);
        assert_eq!(model::command(&f, &Act::Cancel(EntityId(1))).unwrap().0, CommandKind::Order(Order::Stop { units: vec![EntityId(1)] }), "{profile:?}");
        assert!(model::press_commands(&f, &Act::CancelBuild).is_empty(), "{profile:?}");
    }
}

#[test]
fn armada_one_ignores_the_cancel_and_capture_pairs() {
    for (unit, held, now) in [(1, None, KeyCode::KeyJ), (5, Some(KeyCode::ShiftLeft), KeyCode::KeyL)] {
        let mut one = app(feed(Profile::Sta1Classic, &[unit], &[(1, &[11])]), native());
        one.world_mut().resource_mut::<StockState>().profile = Some(crate::shared::ui_profile::UiProfile::Armada1);
        if let Some(held) = held {
            one.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(held);
        }
        assert!(key(&mut one, now).is_empty());
        assert_eq!(one.world().resource::<HudState>().targeting, None);
        assert!(toggles::cancel_controls(Some(one.world().resource::<StockState>())).is_empty());
    }
}

#[test]
fn the_capture_pair_starts_the_pick_only_for_craft_that_can_board() {
    let press = |profile, unit| {
        let mut app = app(feed(profile, &[unit], &[]), native());
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ShiftLeft);
        assert!(key(&mut app, KeyCode::KeyL).is_empty(), "{profile:?}: a pick, no order yet");
        app.world().resource::<HudState>().targeting
    };
    assert_eq!(press(Profile::Fo4, 5), Some(TargetMode::TransportAttack));
    assert_eq!(press(Profile::Fo4, 6), None, "a ship that cannot board");
    assert_eq!(press(Profile::Fo4, 1), None, "a yard");
    // STA64 has the attack form of the transport order in Roots only (the ASSAULT key's open bench item).
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        assert_eq!(press(profile, 5), None, "{profile:?}");
    }
    // The command's own source flags decide too: a boarding ship without the flag gets no command.
    let mut commands = native();
    commands.commands.get_mut("zz_take").unwrap().source = vec!["miner".into()];
    let mut app = app(feed(Profile::Fo4, &[5], &[]), commands);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ShiftLeft);
    key(&mut app, KeyCode::KeyL);
    assert_eq!(app.world().resource::<HudState>().targeting, None);
}

#[test]
fn a_rebound_order_key_wins_for_a_cancel_pair_under_its_label() {
    // A mod that puts cancel under the repair label: the player's repair key gives it, the map's key no more.
    let mut commands = native();
    commands.hotkeys = Some(vec![commands::CommandHotkey { label: "repair".into(), command: "zz_drop".into() }]);
    commands.input_map = Some(InputMap::parse("repair {\n+ keyboard J\n}\n").0);
    let press = |now| {
        let mut app = app(feed(Profile::Fo4, &[1], &[(1, &[11])]), commands.clone());
        app.world_mut().resource_mut::<KeyBindings>().rebind(Action::Repair, KeyCode::KeyK);
        key(&mut app, now)
    };
    assert!(press(KeyCode::KeyJ).is_empty());
    assert_eq!(press(KeyCode::KeyK), [cancel(1, 11)]);
}

#[test]
fn the_hud_hands_the_cancel_pairs_control_to_the_stop_key() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = app(feed(Profile::Fo4, &[1], &[]), native());
    app.init_resource::<crate::input::input_map::SpecialControls>().init_resource::<CancelControls>();
    app.world_mut().run_system_once(crate::ui::hud::special_hotkeys::sync_controls).unwrap();
    let labels: Vec<_> = app.world().resource::<CancelControls>().0.iter().map(|c| c.label.clone()).collect();
    assert_eq!(labels, ["zz_drop"], "the capture pair is not one");
}

#[test]
fn a_routed_yard_selection_cancels_in_the_first_longest_queue_only() {
    // A2FOMultiYardBuild: one yard takes the cancel, by key and by button.
    let mut routed = feed(Profile::Fo4, &[1, 2, 7], &[(1, &[11]), (2, &[21, 22])]);
    let db = routed.content.take().unwrap();
    let rules = db.rules().clone().with_a2fo_yard_routing(true);
    routed.content = Some(Arc::new((*db).clone().with_rules(rules)));
    assert_eq!(key(&mut app(routed.clone(), native()), KeyCode::KeyJ), [cancel(2, 21)]);
    assert_eq!(click(&mut app(routed, native()), Act::Cancel(EntityId(1))), [cancel(2, 21)]);
}

/// The key's next press, with nothing drained and no newer view.
fn again(app: &mut App, code: KeyCode) -> Vec<CommandKind> {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(code);
    keys.clear();
    // The helpers run the system afresh each time: it would read an earlier click again.
    app.world_mut().resource_mut::<Messages<crate::ui::theme::ButtonClicked>>().clear();
    key(app, code)
}

#[test]
fn a_second_quick_cancel_takes_the_next_build() {
    for profile in FAMILY {
        let mut yard = app(feed(profile, &[1], &[(1, &[11, 12, 13])]), native());
        key(&mut yard, KeyCode::KeyJ);
        assert_eq!(again(&mut yard, KeyCode::KeyJ), [cancel(1, 11), cancel(1, 12)], "{profile:?}: before the view shows the first");
        assert_eq!(click(&mut yard, Act::Cancel(EntityId(1))).last(), Some(&cancel(1, 13)), "{profile:?}: the button too");
        assert_eq!(again(&mut yard, KeyCode::KeyJ).len(), 3, "{profile:?}: nothing left");
        // Still shown a second later: the sim refused it, so it is the head again.
        std::sync::Arc::make_mut(&mut yard.world_mut().resource_mut::<HudFeed>().view).tick += 30;
        assert_eq!(again(&mut yard, KeyCode::KeyJ).last(), Some(&cancel(1, 11)), "{profile:?}");
    }
    // A build whose class refuses the cancel stays the head: the next press names it again.
    let mut locked = feed(Profile::Fo4, &[1], &[(1, &[11, 12])]);
    let db = locked.content.take().unwrap();
    let content = db.units().fold(ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features()), |b, u| {
        let mut u = u.clone();
        u.fleet_policy.lock_queue = u.odf == "cc_ship";
        b.unit(u)
    }).build().unwrap();
    locked.content = Some(Arc::new(content));
    let mut yard = app(locked, native());
    key(&mut yard, KeyCode::KeyJ);
    assert_eq!(again(&mut yard, KeyCode::KeyJ), [cancel(1, 11), cancel(1, 11)]);
}

#[test]
fn a_cancel_closes_the_build_menu_unless_the_first_producer_had_more_queued() {
    for profile in FAMILY {
        for (jobs, page) in [
            (&[(1, &[11][..]), (2, &[21, 22][..])][..], Page::Top),
            (&[(1, &[11, 12][..]), (2, &[21][..])][..], Page::Build),
            (&[][..], Page::Build),
        ] {
            for by_key in [true, false] {
                let mut app = app(feed(profile, &[1, 2], jobs), native());
                app.world_mut().resource_mut::<HudState>().page = Page::Build;
                if by_key { key(&mut app, KeyCode::KeyJ) } else { click(&mut app, Act::Cancel(EntityId(1))) };
                assert_eq!(app.world().resource::<HudState>().page, page, "{profile:?} {jobs:?} key {by_key}");
            }
        }
        // Another menu stays open.
        let mut app = app(feed(profile, &[1], &[(1, &[11])]), native());
        app.world_mut().resource_mut::<HudState>().page = Page::Orders;
        key(&mut app, KeyCode::KeyJ);
        assert_eq!(app.world().resource::<HudState>().page, Page::Orders, "{profile:?}");
    }
}

/// A stop the orders system left to the cancel key is honoured also on a frame whose key press the HUD does not
/// read itself: the cancel for a producer with a build, the stop for one that has none any more.
#[test]
fn a_producer_left_to_the_cancel_gets_it_or_the_stop() {
    use crate::input::input_map::WithheldStop;
    use crate::sim_link::CommandQueue;
    use bevy::ecs::system::RunSystemOnce;
    let stop = CommandKind::Order(Order::Stop { units: vec![EntityId(7)] });
    for profile in FAMILY {
        let withheld = || {
            let mut app = app(feed(profile, &[1, 7], &[(1, &[11, 12])]), native());
            app.insert_resource(WithheldStop(vec![EntityId(1), EntityId(7)]));
            app
        };
        let mut unread = withheld();
        unread.world_mut().run_system_once(crate::ui::hud::press).unwrap();
        assert_eq!(unread.world().resource::<CommandQueue>().0, [cancel(1, 11), stop.clone()], "{profile:?}");
        assert!(unread.world().resource::<WithheldStop>().0.is_empty(), "{profile:?}");
        assert_eq!(key(&mut withheld(), KeyCode::KeyJ), [cancel(1, 11), stop.clone()], "{profile:?}: once each");
    }
}
