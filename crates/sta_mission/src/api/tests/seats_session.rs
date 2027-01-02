//! Roots mission Lua batch L2 (#2028): seats, orders and session values. Each follows MMM's
//! loader (`mmm_loader.dll`, read from its source) or the engine (read from the executable,
//! static), as the binding's comment says.

use super::*;
use sta_content::{ContentDb, MapDef, Profile, Rules};

fn edits(rt: &mut MissionRuntime) -> Vec<Edit> {
    rt.take_commands().into_iter().filter_map(|c| match c.kind {
        CommandKind::Edit(e) => Some(e),
        _ => None,
    }).collect()
}

/// A setup with one seat of each lobby kind STA64 has, on seats 0 to 5.
fn lobby() -> GameSetup {
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: Arc::new(sta_content::fake::db()),
        players: vec![
            seat(0, Control::Human),
            seat(1, Control::Remote),
            seat(2, Control::Ai(sta_ai::SKIRMISH_EASY.into())),
            seat(3, Control::RemoteAi(sta_ai::SKIRMISH.into())),
            seat(4, Control::Ai(sta_ai::SKIRMISH_HARD.into())),
            seat(5, Control::Idle),
        ],
        options: GameOptions::default(),
    }
}

const SLOT_TYPES: &str = "local out = {}; for i = 0, 7 do out[#out + 1] = Player(i).slotType end; return out";

#[test]
fn slot_type_is_the_lobby_kind_and_the_same_whichever_seat_is_local() {
    let mut setup = lobby();
    let mut map = MapDef::empty();
    map.start_levels = vec![(0, sta_content::AiDifficulty::Hard), (5, sta_content::AiDifficulty::Medium), (7, sta_content::AiDifficulty::Easy)];
    setup.map = Arc::new(map);
    for id in [6, 7] {
        setup.players.push(PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle });
    }
    let answers: Vec<Vec<i64>> = [PlayerId(0), PlayerId(1), PlayerId(4)].into_iter().map(|local| {
        let cfg = MissionConfig { seat: Some(local), slot_kinds: super::super::slot_kinds(&setup), ..MissionConfig::default() };
        MissionRuntime::from_source_with("missions/T.lua", "", 1, cfg).eval(SLOT_TYPES).unwrap()
    }).collect();
    // Human, human on another peer, easy, normal (remote), hard, then seats the mission runs: on a
    // start location for a mission's computer, on one that fixes no computer, on an easy one.
    assert_eq!(answers[0], [1, 1, 3, 4, 5, 4, 4, 3]);
    assert!(answers.iter().all(|a| *a == answers[0]), "every peer reads the same: {answers:?}");
    let constants: Vec<i64> = MissionRuntime::from_source("missions/T.lua", "", 1).eval(
        "local T = SlotType; return { T.None, T.Human, T.Observer, T.AI_Easy, T.AI_Normal, T.AI_Hard, T.AI_Neural }",
    ).unwrap();
    assert_eq!(constants, [0, 1, 2, 3, 4, 5, 6], "the loader's numbers, which slotType answers");
    let cfg = MissionConfig { slot_kinds: super::super::slot_kinds(&setup), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("missions/T.lua", "", 1, cfg);
    assert!(rt.eval::<bool>("return Player(1).slotType == SlotType.Human and Player(4).slotType == SlotType.AI_Hard").unwrap());
}

/// [`game`] with an AI hub that runs seat 1.
fn game_with_hub() -> (Game, sta_ai::MissionAiHub, Box<dyn Controller>) {
    let g = game("");
    let hub = sta_ai::MissionAiHub::new(sta_ai::AipLibrary::default());
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 3,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::new(sta_content::fake::db()),
        players: vec![seat(0, Control::Human), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let ai = hub.controller(&setup, PlayerId(1));
    g.rt.attach_ai_hub(hub.clone());
    (g, hub, ai)
}

#[test]
fn a_stock_ai_switch_after_is_ai_false_answers_as_the_hub_will_apply_it() {
    let (g, hub, _ai) = game_with_hub();
    let ai_flag = |g: &Game| g.rt.eval::<bool>("return EntityFinder():findOne('foe').aiControlled").unwrap();
    g.rt.eval::<()>("Player(1).isAI = false; A2.SetIsAITeam(1, true)").unwrap();
    assert!(ai_flag(&g), "the seat is human in the lobby now: the switch sets its flag, no flag-back");
    hub.submit_requests(g.rt.take_ai_requests());
    assert!(ai_flag(&g) && hub.is_ai(PlayerId(1)), "the same once applied");
    g.rt.eval::<()>("A2.SetIsAITeam(1, false)").unwrap();
    assert!(!ai_flag(&g), "an applied human lobby kind counts too");
}

#[test]
fn is_ai_is_an_enabled_ai_seat_and_setting_it_switches_both_flags() {
    let (g, hub, _ai) = game_with_hub();
    let read = |g: &Game| g.rt.eval::<(bool, bool)>("return Player(0).isAI, Player(1).isAI").unwrap();
    assert_eq!(read(&g), (false, false), "an AI seat whose AI is not switched on yet is not AI");
    hub.submit_requests([sta_ai::AiRequest::Enable(PlayerId(1))]);
    assert_eq!(read(&g), (false, true));

    g.rt.eval::<()>("Player(1).isAI = false").unwrap();
    assert_eq!(read(&g), (false, false), "the queued write answers at once");
    let requests = g.rt.take_ai_requests();
    assert_eq!(requests.last(), Some(&sta_ai::AiRequest::SeatAi(PlayerId(1), false)));
    hub.submit_requests(requests);
    assert!(!hub.is_ai(PlayerId(1)) && !hub.is_enabled(PlayerId(1)), "both flags off");
    // The stock switch cannot bring it back once the seat's lobby kind is human, and `Enable` needs
    // an AI team.
    hub.submit_requests([sta_ai::AiRequest::Enable(PlayerId(1))]);
    assert_eq!(read(&g), (false, false));

    g.rt.eval::<()>("Player(1).isAI = true").unwrap();
    hub.submit_requests(g.rt.take_ai_requests());
    assert_eq!(read(&g), (false, true), "both flags on again");

    g.rt.eval::<()>("Player(0).isAI = true").unwrap();
    assert!(g.rt.unsupported().iter().any(|(k, _)| k.contains("Player.isAI = true on a seat without an AI")), "{:?}", g.rt.unsupported());
    hub.submit_requests(g.rt.take_ai_requests());
    assert_eq!(read(&g), (false, true), "the human seat stays the player's");
    assert!(g.rt.eval::<()>("Player(1).isAI = 1").is_err(), "a boolean only");
}

fn rules_db(header: &str, profile: Profile) -> Arc<ContentDb> {
    Arc::new(ContentDb::builder().profile(profile).build().unwrap().with_rules(Rules::from_header(header).0))
}

fn runtime_on(db: Arc<ContentDb>, cfg: MissionConfig) -> MissionRuntime {
    MissionRuntime::from_source_with("missions/T.lua", "", 1, MissionConfig { content: Some(db), ..cfg })
}

#[test]
fn game_speed_answers_the_profile_default_setting() {
    let header = "int cfgDEFAULT_GAMESPEED = 7;\nfloat GAMESPEED_SCALING = 0.25;\n";
    let speed = |db| runtime_on(db, MissionConfig::default()).eval::<i64>("return Game.gameSpeed").unwrap();
    assert_eq!(speed(rules_db(header, Profile::Fo4)), 7, "Roots reads the header");
    assert_eq!(speed(rules_db("", Profile::Fo4)), 3, "the compiled default where the header leaves it out");
    assert_eq!(speed(rules_db(header, Profile::Sta2Classic)), 3, "other engines have no reader");
    assert_eq!(MissionRuntime::from_source("missions/T.lua", "", 1).eval::<i64>("return Game.gameSpeed").unwrap(), 3);

}

#[test]
fn a_script_sets_the_session_speed_through_the_sim() {
    use sta_sim::command::CommandKind;
    use sta_sim::setup::{GameOptions, GameSetup};
    use sta_sim::Sim;
    let header = "int cfgDEFAULT_GAMESPEED = 7;\n";
    let mut rt = runtime_on(rules_db(header, Profile::Fo4), MissionConfig::default());
    rt.eval::<()>("Game.gameSpeed = 0; Game.gameSpeed = -2").unwrap();
    assert!(rt.take_commands().is_empty(), "the loader ignores a setting below one");
    assert_eq!(rt.eval::<i64>("return Game.gameSpeed").unwrap(), 7);
    assert!(rt.eval::<()>("Game.gameSpeed = 'fast'").is_err());
    rt.eval::<()>("Game.gameSpeed = 9.7").unwrap();
    assert_eq!(rt.eval::<i64>("return Game.gameSpeed").unwrap(), 9, "the queued setting reads back at once");
    let commands = rt.take_commands();
    assert_eq!(commands.iter().map(|c| (c.player, c.kind.clone())).collect::<Vec<_>>(), [(PlayerId::SCRIPT, CommandKind::GameSpeed(9))]);
    assert_eq!(rt.eval::<i64>("return Game.gameSpeed").unwrap(), 9, "still read back after the queue is taken, before the sim applies it");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());

    // The sim keeps it, and a script that starts from that world reads it.
    let db = Arc::new(sta_content::fake::db());
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: Vec::new(), options: GameOptions::default() });
    let view = (*sim.step(&commands).view).clone();
    assert_eq!(view.attrs.game_speed, Some(9));
    let later = runtime_on(rules_db(header, Profile::Fo4), MissionConfig { view: Some(view), ..MissionConfig::default() });
    assert_eq!(later.eval::<i64>("return Game.gameSpeed").unwrap(), 9);
}

#[test]
fn map_corners_take_the_combat_floor_and_ceiling_as_y() {
    let header = "float SHIP_COMBAT_FLOOR = -35;\nfloat SHIP_COMBAT_CEILING = 120;\n";
    let lo = Vec3::from_f32([-800.0, -50.0, -600.0]);
    let hi = Vec3::from_f32([900.0, 50.0, 700.0]);
    let rt = runtime_on(rules_db(header, Profile::Fo4), MissionConfig { map_bounds: Some((lo, hi)), ..MissionConfig::default() });
    let read: [f64; 6] = rt.eval("local a, b = Map.min, Map.max; return { a.x, a.y, a.z, b.x, b.y, b.z }").map(|v: Vec<f64>| v.try_into().unwrap()).unwrap();
    assert_eq!(read, [-800.0, -35.0, -600.0, 900.0, 120.0, 700.0]);
    // A scripted mission counts the normal map depth: the shallow and deep entries are not used, and a header
    // without the plain pair gives the executable's own values in the Armada II family.
    let header = "float SKINNY_SHIP_COMBAT_FLOOR = -5;\nfloat SKINNY_SHIP_COMBAT_CEILING = 5;\nfloat DEEP_SPACE_SHIP_COMBAT_FLOOR = -900;\nfloat DEEP_SPACE_SHIP_COMBAT_CEILING = 900;\n";
    let rt = runtime_on(rules_db(header, Profile::Fo4), MissionConfig { map_bounds: Some((lo, hi)), ..MissionConfig::default() });
    let read: [f64; 2] = rt.eval("return { Map.min.y, Map.max.y }").map(|v: Vec<f64>| v.try_into().unwrap()).unwrap();
    assert_eq!(read, [-1250.0, 1250.0]);
}

#[test]
fn max_officers_reads_back_the_whole_number_as_written() {
    let mut g = game("Player(0).maxOfficers = -12.75");
    // The write goes out on the first update and the script sees the world after it on the next.
    g.run(2);
    assert_eq!(g.rt.eval::<f64>("return Player(0).maxOfficers").unwrap(), -12.0, "the fraction dropped, the sign kept");
    assert!(g.rt.eval::<()>("Player(0).maxOfficers = 0/0").is_err(), "NaN stays rejected");
    g.rt.eval::<()>("Player(0).maxOfficers = 7.9").unwrap();
    assert_eq!(edits(&mut g.rt), [Edit::MaxOfficers(PlayerId(0), Fixed::from_int(7))]);
}

#[test]
fn go_without_a_target_gives_no_order_and_is_counted() {
    let mut g = game("EntityFinder():findOne('hero'):giveOrder(Order.Go, nil)");
    assert!(g.rt.take_commands().is_empty(), "no order");
    assert_eq!(g.rt.unsupported(), [("giveOrder Go: no point".to_owned(), 1)]);
    assert!(g.rt.errors().is_empty());
}

#[test]
fn forward_ignores_the_vertical_component() {
    let mut g = game("EntityFinder():findOne('hero').forward = Vector(3, 40, -4)");
    assert_eq!(edits(&mut g.rt), [Edit::Heading(HERO, (Fixed::from_f64(0.75), Fixed::from_f64(-1.0)))], "level, along x and z only");
}

#[test]
fn shields_value_above_the_maximum_fills_the_shields() {
    let mut g = game("H = EntityFinder():findOne('hero'); FULL = H.shieldsValue; H.shieldsValue = 100; H.shieldsValue = FULL * 3");
    let full: f64 = g.global("FULL");
    g.run(2);
    assert_eq!(g.rt.eval::<f64>("return H.shieldsValue").unwrap(), full, "kept within the maximum");
}

#[test]
fn text_input_draft_and_open_state_are_fixed() {
    let rt = MissionRuntime::from_source("missions/T.lua", "", 1);
    assert_eq!(rt.eval::<(String, bool)>("return TextInput.text, TextInput.active").unwrap(), (String::new(), false));
    assert!(rt.unsupported().is_empty());
}
