//! The Roots loader's on-screen script text, chat prompt, background and nebula spin calls
//! (#2028 batch H1). Invented texts and values.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{CommandKind, Edit};
use sta_sim::present::{Arg, Presentation};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;

fn presented(rt: &mut MissionRuntime) -> Vec<Presentation> {
    rt.take_commands()
        .into_iter()
        .map(|c| match c.kind {
            CommandKind::Edit(Edit::Present(p)) => {
                assert_eq!(c.player, PlayerId::SCRIPT);
                p
            }
            other => panic!("{other:?}"),
        })
        .collect()
}

fn line(id: u32, text: &str, row: i32) -> Presentation {
    Presentation::Message { id, text: text.into(), x: 50, y: 50 + 30 * row, justify: 0, rgb: [Fixed::ONE; 3], fade: false, seconds: None }
}

#[test]
fn add_message_places_the_text_in_its_colour_and_answers_the_overlay_id() {
    let mut rt = MissionRuntime::from_source("m.lua", "", 1);
    let ids: (u32, u32) = rt
        .eval("return UI:addMessage('Hold the line', 320, 7.9, UI.Justify.Center, Color(2, 0.5, -1), true, 4.5), UI:addMessage('Go', -3, 0, 0, Color(), false, 1e6)")
        .unwrap();
    assert_eq!(ids, (1, 2));
    assert_eq!(
        presented(&mut rt),
        vec![
            Presentation::Message {
                id: 1,
                text: "Hold the line".into(),
                x: 320,
                y: 7,
                justify: 10,
                rgb: [Fixed::from_int(2), Fixed::from_f64(0.5), Fixed::from_int(-1)],
                fade: true,
                seconds: Some(Fixed::from_f64(4.5)),
            },
            Presentation::Message { id: 2, text: "Go".into(), x: -3, y: 0, justify: 0, rgb: [Fixed::ZERO; 3], fade: false, seconds: Some(Fixed::from_int(1_000_000)) },
        ],
        "the colour is unclamped and a position is cut to a whole number"
    );
    assert!(rt.unsupported().iter().all(|(k, _)| !k.contains("addMessage")), "{:?}", rt.unsupported());
}

#[test]
fn add_message_with_wrong_arguments_raises_and_takes_no_id() {
    let mut rt = MissionRuntime::from_source("m.lua", "", 1);
    for bad in [
        "UI:addMessage('a', 1, 2, 0, Color(1, 1, 1), false)",
        "UI:addMessage(5, 1, 2, 0, Color(1, 1, 1), false, 3)",
        "UI:addMessage('a', 1, 2, 0, 'red', false, 3)",
        "UI:addMessage('a', math.huge, 2, 0, Color(1, 1, 1), false, 3)",
        "UI:addMessage('a', 1, 2, -1, Color(1, 1, 1), false, 3)",
    ] {
        assert!(rt.eval::<()>(bad).is_err(), "{bad}");
    }
    assert!(presented(&mut rt).is_empty());
    let id: u32 = rt.eval("return UI:addMessage('a', 1, 2, 0, Color(1, 1, 1), false, 1e300)").unwrap();
    assert_eq!(id, 1);
    assert!(matches!(presented(&mut rt)[..], [Presentation::Message { seconds: None, .. }]), "a time past what the match can count keeps the text");
}

/// A runtime on the Roots profile, whose loader shows `print` on screen.
fn roots_rt() -> MissionRuntime {
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).build().unwrap());
    MissionRuntime::from_source_with("m.lua", "", 1, MissionConfig { content: Some(db), ..MissionConfig::default() })
}

#[test]
fn print_lines_run_down_the_left_until_cleared_and_a_full_list_clears_first() {
    let mut rt = roots_rt();
    rt.eval::<()>("print('one'); print('two', 3)").unwrap();
    assert_eq!(presented(&mut rt), vec![line(1, "one", 0), line(2, "two\t3", 1)]);
    rt.eval::<()>("clearPrint(); clearPrint(); print('again')").unwrap();
    assert_eq!(
        presented(&mut rt),
        vec![Presentation::RemoveMessage { id: 1 }, line(3, "again", 0), Presentation::RemoveMessage { id: 2 }],
        "a second clear has nothing more to take down; the next line is the top one"
    );
    // Twenty more prints in one tick: the 21st clears all twenty and takes the top line, so the
    // clients are sent only the change.
    rt.eval::<()>("for i = 2, 21 do print('n' .. i) end").unwrap();
    assert_eq!(presented(&mut rt), [Presentation::RemoveMessage { id: 3 }, line(23, "n21", 0)]);
    // An overlay message and a print share the overlay ids.
    let id: u32 = rt.eval("return UI:addMessage('x', 0, 0, 0, Color(), false, 1)").unwrap();
    assert_eq!(id, 24);
}

#[test]
fn a_tick_sends_at_most_the_line_count_of_print_lines() {
    let mut rt = roots_rt();
    rt.eval::<()>("for i = 1, 1000 do print('p' .. i) end").unwrap();
    let out = presented(&mut rt);
    let lines = out.iter().filter(|p| matches!(p, Presentation::Message { .. })).count();
    assert_eq!((lines, out.len()), (20, 20), "the last full list only");
    assert_eq!(out[0], line(981, "p981", 0));
}

#[test]
fn outside_roots_print_writes_the_log_only() {
    let mut rt = MissionRuntime::from_source("m.lua", "", 1);
    rt.eval::<()>("print('log me'); clearPrint()").unwrap();
    assert_eq!(presented(&mut rt), []);
    assert!(rt.log().iter().any(|l| l == "log me"), "{:?}", rt.log());
    // The overlay ids are untouched.
    let id: u32 = rt.eval("return UI:addMessage('x', 0, 0, 0, Color(), false, 1)").unwrap();
    assert_eq!(id, 1);
}

#[test]
fn team_text_reads_back_what_was_written_and_armada_two_writes_the_same_line() {
    let mut rt = MissionRuntime::from_source("m.lua", "", 1);
    let read: (String, String) = rt.eval("local a = UI.teamText; UI.teamText = 'Shields up'; return a, UI.teamText").unwrap();
    assert_eq!(read, (String::new(), "Shields up".into()));
    rt.eval::<()>("A2.SetTeamText('TXT_KEY'); UI.teamText = ''").unwrap();
    assert_eq!(
        presented(&mut rt),
        ["Shields up", "TXT_KEY", ""].map(|text| Presentation::TeamText { text: text.into() })
    );
    assert!(rt.eval::<()>("UI.teamText = 5").is_err());
    let read: String = rt.eval("A2.SetTeamText('Later'); return UI.teamText").unwrap();
    assert_eq!(read, "Later");
}

#[test]
fn the_chat_prompt_is_a_request_to_the_clients_and_reads_empty() {
    let mut rt = MissionRuntime::from_source("m.lua", "", 1);
    let read: String = rt.eval("TextInput.prompt = 'Code word:'; return TextInput.prompt").unwrap();
    assert_eq!(read, "");
    assert_eq!(presented(&mut rt), [Presentation::ChatPrompt { text: "Code word:".into() }]);
    assert!(rt.eval::<()>("TextInput.prompt = {}").is_err());
}

#[test]
fn load_starfield_is_the_engine_background_call_and_the_visibility_numbers_are_on_the_class() {
    let mut rt = MissionRuntime::from_source("m.lua", "", 1);
    rt.eval::<()>("Map:loadStarfield('sky_a.sod', ''); Map:loadStarfield('sky_b.sod', 'stars_b')").unwrap();
    assert_eq!(
        presented(&mut rt),
        [
            Presentation::Call { name: "A2.Starfield_Load_Background_Geometry".into(), args: vec![Arg::Text("sky_a.sod".into())] },
            Presentation::Call { name: "A2.Starfield_Load_New_Background_Geometry".into(), args: vec![Arg::Text("sky_b.sod".into()), Arg::Text("stars_b".into())] },
        ]
    );
    assert!(rt.eval::<()>("Map:loadStarfield('sky_a.sod')").is_err());
    let read: (bool, i64, i64, i64) =
        rt.eval("return Map.Visibility == nil, Map_.Visibility.Shrouded, Map_.Visibility.Fogged, Map_.Visibility.Visible").unwrap();
    assert_eq!(read, (true, 0, 1, 2));
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

/// A nebula and a moon on a Roots-profile map; their ids.
fn nebula_scene() -> (MissionRuntime, EntityId, EntityId) {
    let unit = |name: &str, class: &str| {
        let mut d = UnitDef::new(name, class);
        d.hull = Fixed::from_int(100);
        d.radius = Fixed::from_int(10);
        d
    };
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).unit(unit("h_cloud", "nebula_obj")).unit(unit("h_rock", "moon")).build().unwrap());
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "zeta".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let [cloud, rock] = ["h_cloud", "h_rock"].map(|odf| {
        let key = db.key(odf).unwrap();
        sim.spawn_def(key, sta_sim::world::NEUTRAL, Vec3::from_f32([key.0 as f32 * 500.0, 0.0, 0.0]), (Fixed::ONE, Fixed::ZERO)).unwrap()
    });
    let cfg = MissionConfig { content: Some(db), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with(
        "missions/T.lua",
        "function U(odf) return EntityFinder(function(e) return e.odf == odf .. '.odf' end):findOne() end",
        1,
        cfg,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    (rt, cloud, rock)
}

#[test]
fn a_nebula_keeps_its_spin_weights_and_sends_all_three_to_the_clients() {
    let (mut rt, cloud, _) = nebula_scene();
    let read: (f64, f64, f64) = rt
        .eval("local before = U('h_cloud').deltaYaw; U('h_cloud').deltaRoll = 0.5; U('h_cloud').deltaYaw = -2; local n = U('h_cloud'); return before, n.deltaRoll, n.deltaYaw")
        .unwrap();
    assert_eq!(read, (0.0, 0.5, -2.0), "every handle of the nebula reads its weights; none written reads zero");
    let half = Fixed::from_f64(0.5);
    assert_eq!(
        presented(&mut rt),
        [
            Presentation::NebulaSpin { nebula: cloud, axes: [half, Fixed::ZERO, Fixed::ZERO] },
            Presentation::NebulaSpin { nebula: cloud, axes: [half, Fixed::ZERO, Fixed::from_int(-2)] },
        ]
    );
    assert!(rt.eval::<()>("U('h_cloud').deltaPitch = 'fast'").is_err());
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn on_anything_but_a_nebula_the_spin_names_are_handle_fields() {
    let (mut rt, _, _) = nebula_scene();
    let read: (f64, bool) = rt.eval("local r = U('h_rock'); r.deltaPitch = 3; return r.deltaPitch, U('h_rock').deltaPitch == nil").unwrap();
    assert_eq!(read, (3.0, true), "stored on the handle that wrote it");
    assert!(presented(&mut rt).is_empty());
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}
