//! Start stock from the map's team table (own-authored table values; no game assets): a bare
//! mission game, converted-mission numbering (Armada team n is seat n - 1), a human seat and an AI seat.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, fake};
use sta_core::{Fixed, PlayerId, TeamId};
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::WorldView;
use sta_sim::{Sim, WorldSource};

use super::*;
use crate::api::{MissionConfig, PlayerNumbering};
use crate::runtime::MissionRuntime;

fn bare(controls: [Control; 2]) -> (Sim, WorldView, Arc<ContentDb>) {
    let db = Arc::new(fake::db());
    let seat = |n: u8, control| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control };
    let [c0, c1] = controls;
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0, c0), seat(1, c1)], options: GameOptions::default() };
    let sim = Sim::from_setup(&setup);
    let view = (*sim.view()).clone();
    (sim, view, db)
}

fn table(human: [f32; 3], ai: [f32; 3]) -> Vec<sta_bzn::TeamStart> {
    let t = |v: [f32; 3], crew, officers| sta_bzn::TeamStart { dilithium: v[0], latinum: v[1], metal: v[2], biomatter: 77.0, crew, officers, colour: None };
    vec![t(human, 1717.0, 321), t(ai, 2828.0, 0)]
}

fn runtime(script: &str, view: &WorldView, db: &Arc<ContentDb>, start: Vec<SeatStart>) -> MissionRuntime {
    let cfg = MissionConfig { content: Some(db.clone()), view: Some(view.clone()), player_numbering: PlayerNumbering::ArmadaTeams, ..MissionConfig::default() };
    let src = script.as_bytes().to_vec();
    let rt = MissionRuntime::load_with_start("m.lua", 3, cfg, Vec::new(), StartStock { seats: start, refused: None }, move |p| (p == "m.lua").then(|| src.clone()));
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt
}

fn play(rt: &mut MissionRuntime, sim: &mut Sim, view: &mut WorldView, ticks: usize) -> Vec<Command> {
    let mut all = Vec::new();
    for _ in 0..ticks {
        let mut out = Vec::new();
        rt.think(view, &[], &mut out);
        all.extend(out.clone());
        *view = (*sim.step(&out).view).clone();
    }
    all
}

fn stock(view: &WorldView, seat: u8) -> Vec<i64> {
    view.player(PlayerId(seat)).unwrap().resources.iter().map(|v| v.to_f32().round() as i64).collect()
}

#[test]
fn the_human_seat_has_the_tables_stock_crew_and_officers_after_the_first_tick() {
    let (mut sim, mut view, db) = bare([Control::Human, Control::Idle]);
    assert!(view.player(PlayerId(0)).unwrap().resources.is_empty(), "a bare mission seat starts with nothing");
    let mut rt = runtime("", &view, &db, from_table(&table([1234.0, 56.0, 789.0], [4321.0, 65.0, 987.0])));
    play(&mut rt, &mut sim, &mut view, 2);
    assert_eq!(&stock(&view, 0)[..4], &[1234, 56, 789, 77], "biomatter is the fourth slot");
    assert_eq!(&stock(&view, 1)[..4], &[4321, 65, 987, 77]);
    let p = view.player(PlayerId(0)).unwrap();
    assert_eq!(p.crew, Some(Fixed::from_int(1717)));
    assert_eq!(p.officers[1], Fixed::from_int(321));
    assert_eq!(view.player(PlayerId(1)).unwrap().officers[1], Fixed::ZERO, "a table limit of 0 is not written");
}

#[test]
fn a_seat_the_table_does_not_cover_is_unchanged() {
    let (mut sim, mut view, db) = bare([Control::Human, Control::Idle]);
    let only_human = from_table(&table([1234.0, 56.0, 789.0], [1.0, 1.0, 1.0]))[..1].to_vec();
    let mut rt = runtime("", &view, &db, only_human);
    play(&mut rt, &mut sim, &mut view, 2);
    assert_eq!(&stock(&view, 0)[..3], &[1234, 56, 789]);
    assert!(view.player(PlayerId(1)).unwrap().resources.is_empty());
}

#[test]
fn a_seat_that_already_has_a_loadout_is_left_alone() {
    let seat = from_table(&table([1234.0, 56.0, 789.0], [0.0; 3]))[0].clone();
    assert!(seat.edits(true).is_empty(), "a skirmish start (crew or officers placed) takes nothing from the table");
    assert!(matches!(seat.edits(false)[..], [Edit::Cargo(..), Edit::Cargo(..), Edit::Cargo(..), Edit::Cargo(..), Edit::TeamCrew(..), Edit::MaxOfficers(..)]));
}

#[test]
fn a_seat_with_a_loadout_in_the_view_gets_no_edit() {
    let (mut sim, mut view, db) = bare([Control::Human, Control::Idle]);
    // A skirmish-like seat: crew already there.
    let p = view.players.iter_mut().find(|p| p.id == PlayerId(0)).unwrap();
    p.crew = Some(Fixed::from_int(750));
    p.resources = vec![Fixed::from_int(9); 4];
    let mut rt = runtime("", &view, &db, from_table(&table([1234.0, 56.0, 789.0], [4321.0, 65.0, 987.0]))[..1].to_vec());
    let sent = play(&mut rt, &mut sim, &mut view, 2);
    assert!(sent.is_empty(), "{sent:?}");
}

#[test]
fn a_script_that_sets_stock_while_it_loads_is_not_overwritten() {
    // Armada team 1 is seat 0; the call runs at load, before any think.
    let (mut sim, mut view, db) = bare([Control::Human, Control::Idle]);
    let mut rt = runtime("A2.SetDilithium(1, 555)\nA2.AddMetal(1, 11)", &view, &db, from_table(&table([1234.0, 56.0, 789.0], [4321.0, 65.0, 987.0])));
    play(&mut rt, &mut sim, &mut view, 3);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert_eq!(&stock(&view, 0)[..3], &[555, 56, 800], "Set wins and Add builds on the start value");
}

#[test]
fn a_script_write_on_the_first_step_follows_the_start_values() {
    // Armada team 2 is seat 1 (a Set wins), team 1 is seat 0 (an Add builds on the start value).
    let (mut sim, mut view, db) = bare([Control::Human, Control::Idle]);
    let script = "DONE = false\nMMM.register(function(t) if not DONE then DONE = true; A2.SetDilithium(2, 777); A2.AddMetal(1, 500) end end)";
    let mut rt = runtime(script, &view, &db, from_table(&table([1234.0, 56.0, 789.0], [4321.0, 65.0, 987.0])));
    let sent = play(&mut rt, &mut sim, &mut view, 3);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert_eq!(&stock(&view, 1)[..3], &[777, 65, 987], "the script's SetDilithium wins");
    assert_eq!(&stock(&view, 0)[..3], &[1234, 56, 1289], "AddMetal adds to the start value");
    let cargo: Vec<_> = sent.iter().filter_map(|c| match &c.kind { CommandKind::Edit(Edit::Cargo(p, r, _)) => Some((p.0, *r)), _ => None }).collect();
    let first_script = cargo.iter().position(|&(p, r)| (p, r) == (1, 0)).unwrap();
    assert!(cargo[..first_script].contains(&(0, 2)), "the start values are sent before the script's own writes");
}

#[test]
fn the_start_values_are_ordinary_script_commands_a_replay_carries() {
    let (mut sim, mut view, db) = bare([Control::Human, Control::Idle]);
    let mut rt = runtime("", &view, &db, from_table(&table([1234.0, 56.0, 789.0], [4321.0, 65.0, 987.0])));
    let sent = play(&mut rt, &mut sim, &mut view, 3);
    assert!(sent.iter().all(|c| c.player == PlayerId::SCRIPT && matches!(c.kind, CommandKind::Edit(_))));
    assert_eq!(sent.len(), 4 + 1 + 1 + 4 + 1, "4 cargo + crew + officers for seat 0, 4 cargo + crew for seat 1, once");
}

#[test]
fn a_refused_table_is_listed_once_and_grants_nothing() {
    let (mut sim, mut view, db) = bare([Control::Human, Control::Idle]);
    let cfg = MissionConfig { content: Some(db.clone()), view: Some(view.clone()), ..MissionConfig::default() };
    let start = StartStock { seats: Vec::new(), refused: Some("map team table refused (block runs [9]): no start values".into()) };
    let mut rt = MissionRuntime::load_with_start("m.lua", 3, cfg, Vec::new(), start, |_| Some(Vec::new()));
    let sent = play(&mut rt, &mut sim, &mut view, 2);
    assert!(sent.is_empty());
    let listed: Vec<_> = rt.unsupported().into_iter().filter(|(n, _)| n.contains("team table")).collect();
    assert_eq!(listed.len(), 1, "{listed:?}");
}

// A header that carries one start for every team (own-authored values, not any install's).
const HEADER: &str = "int cfgMaxOfficers = 41;\nint cfgMaxCrew = 9000;\nint cfgStartingDilithium = 1313;\nint cfgStartingCrew = 777;\n";

fn header_db() -> Arc<ContentDb> {
    Arc::new(fake::db().with_rules(sta_content::Rules::from_header(HEADER).0))
}

#[test]
fn a_map_without_a_table_gives_every_seat_the_headers_start_and_the_script_overrides_it() {
    let (mut sim, mut view, _) = bare([Control::Human, Control::Idle]);
    let db = header_db();
    let start = StartStock::default().or_header(db.rules(), [PlayerId(0), PlayerId(1)]);
    let script = "A2.SetDilithium(1, 555)";
    let mut rt = runtime(script, &view, &db, start.seats);
    play(&mut rt, &mut sim, &mut view, 3);
    assert_eq!(stock(&view, 0)[0], 555, "the script's own call wins over the header start");
    assert_eq!(stock(&view, 1)[0], 1313, "a seat the script does not touch keeps the header's dilithium");
    for seat in [0, 1] {
        let p = view.player(PlayerId(seat)).unwrap();
        assert_eq!(p.crew, Some(Fixed::from_int(777)));
        assert_eq!(p.officers[1], Fixed::from_int(41));
    }
    assert_eq!(view.player(PlayerId(0)).unwrap().resources.get(1).copied().unwrap_or(Fixed::ZERO), Fixed::ZERO, "latinum is not in the header");
}

#[test]
fn a_header_without_the_keys_and_a_table_or_refused_map_are_unchanged() {
    let plain = Arc::new(fake::db().with_rules(sta_content::Rules::from_header("int SINGLE_PLAYER_OFFICER_LIMIT = 600;\nint STARTING_CREW_CAPACITY = 250;\n").0));
    assert!(StartStock::default().or_header(plain.rules(), [PlayerId(0)]).seats.is_empty(), "no cfgStarting*/cfgMaxOfficers: nothing is invented");
    let db = header_db();
    let with_table = StartStock { seats: from_table(&table([1.0, 2.0, 3.0], [4.0, 5.0, 6.0])), refused: None };
    assert_eq!(with_table.clone().or_header(db.rules(), [PlayerId(0)]), with_table, "a map's own table wins");
    let refused = StartStock { seats: Vec::new(), refused: Some("x".into()) };
    assert_eq!(refused.clone().or_header(db.rules(), [PlayerId(0)]), refused, "a refused table grants nothing");
}

/// Armada II family: the header's `STARTING_*` stocks for every seat, an absent one as zero, their sum as
/// biomatter; the officer limit is the single-player one.
#[test]
fn a_mission_map_without_a_table_takes_the_headers_starting_stocks() {
    let header = "int STARTING_DILITHIUM = 300;\nint STARTING_METAL = 20;\nint STARTING_CREW = 7;\nint SINGLE_PLAYER_OFFICER_LIMIT = 60;\n";
    let rules = sta_content::Rules::from_header(header).0;
    let start = StartStock::default().or_header(&rules, [PlayerId(0), PlayerId(1)]);
    assert_eq!(start.seats.iter().map(|s| s.seat).collect::<Vec<_>>(), [PlayerId(0), PlayerId(1)]);
    for s in &start.seats {
        assert_eq!((s.dilithium, s.latinum, s.metal, s.biomatter), (Some(300), Some(0), Some(20), Some(327)));
        assert_eq!((s.crew, s.officers, s.crew_capacity, s.colour), (Some(7), Some(60), None, None));
    }
    let table = StartStock { seats: from_table(&table([1.0, 2.0, 3.0], [4.0, 5.0, 6.0])), refused: None };
    assert_eq!(table.clone().or_header(&rules, [PlayerId(0)]), table, "a map's own table wins");
}

// An Armada I style profile (own-authored header and table values): a limit is derived for every seat.
fn a1_db() -> Arc<ContentDb> {
    let profile = sta_content::Profile::Sta1Classic;
    let db = ContentDb::builder().profile(profile).features(profile.features()).build().unwrap();
    Arc::new(db.with_rules(sta_content::Rules::from_header(HEADER).0))
}

fn a1_bare() -> (Sim, WorldView, Arc<ContentDb>) {
    let db = a1_db();
    let seat = |n: u8| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: if n == 0 { Control::Human } else { Control::Idle } };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() };
    let sim = Sim::from_setup(&setup);
    let view = (*sim.view()).clone();
    (sim, view, db)
}

fn a1_table() -> Vec<sta_bzn::a1::A1TeamStart> {
    vec![
        sta_bzn::a1::A1TeamStart { dilithium: 2468.0, max_dilithium: 3000.0, crew: 3131.0, max_crew: 5000.0, officers: 262 },
        sta_bzn::a1::A1TeamStart { dilithium: 1357.0, max_dilithium: 0.0, crew: 0.0, max_crew: 0.0, officers: 0 },
    ]
}

#[test]
fn an_armada_i_seat_derives_a_limit_but_has_no_written_loadout() {
    let (mut sim, view, _) = a1_bare();
    let p = view.player(PlayerId(0)).unwrap();
    assert!(p.officers[1] > Fixed::ZERO, "the precondition: a derived limit exists for a bare seat");
    assert_eq!(p.crew, None);
    assert!(view.attrs.seats.iter().all(|s| s.officer_base.is_none()), "nothing is written");
    assert!(!placed_loadout(&view, p));
    // A written limit or crew is a placed loadout.
    let write = |kind| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(kind) };
    let after = (*sim.step(&[write(Edit::MaxOfficers(PlayerId(0), Fixed::from_int(5)))]).view).clone();
    assert!(placed_loadout(&after, after.player(PlayerId(0)).unwrap()));
    assert!(!placed_loadout(&after, after.player(PlayerId(1)).unwrap()));
    let after = (*sim.step(&[write(Edit::TeamCrew(PlayerId(1), Fixed::from_int(9)))]).view).clone();
    assert!(placed_loadout(&after, after.player(PlayerId(1)).unwrap()));
}

#[test]
fn an_armada_i_mission_seat_gets_the_maps_crew_officer_limit_and_dilithium() {
    let (mut sim, mut view, db) = a1_bare();
    let mut rt = runtime("", &view, &db, from_a1_table(&a1_table()));
    play(&mut rt, &mut sim, &mut view, 2);
    let p = view.player(PlayerId(0)).unwrap();
    assert_eq!(p.crew, Some(Fixed::from_int(3131)));
    assert_eq!(p.officers[1], Fixed::from_int(262), "the map's limit, not the header's");
    assert_eq!(stock(&view, 0)[0], 2468);
    let q = view.player(PlayerId(1)).unwrap();
    assert_eq!(q.crew, Some(Fixed::ZERO), "a table crew of 0 is an empty stock");
    assert_eq!(stock(&view, 1)[0], 1357);
    assert_eq!(stock(&view, 0).get(1).copied().unwrap_or(0), 0, "the table has no latinum");
}

#[test]
fn an_armada_i_mission_applies_its_dilithium_cap_before_script_writes() {
    let (mut sim, mut view, db) = a1_bare();
    let script = r#"
        assert(A1.GetDilithium(1) == 2468)
        assert(A1.GetMaxDilithium(1) == 3000)
        assert(A1.AddDilithium(1, 900) == 3000)
        assert(A1.GetDilithium(1) == 3000)
        assert(A1.AddDilithium(1, -7) == 2993)
        assert(A1.GetMaxDilithium(2) == 0)
        assert(A1.SetDilithium(2, 5) == 0)
        assert(A1.AddDilithium(2, -3) == -3)
    "#;
    let mut rt = runtime(script, &view, &db, from_a1_table(&a1_table()));
    play(&mut rt, &mut sim, &mut view, 2);
    let restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(restored.view().digest, sim.view().digest);
    assert_eq!(restored.view().attrs.seats, view.attrs.seats);
    assert_eq!((stock(&view, 0)[0], stock(&view, 1)[0]), (2993, -3));
}

/// #1553: a script setting a team's crew is clamped to the team's capacity, which
/// is the map's maximum, else `cfgMaxCrew`; it must not come out as no crew.
#[test]
fn an_armada_i_script_sets_crew_up_to_the_maps_maximum_else_the_headers() {
    let (mut sim, mut view, db) = a1_bare();
    let script = "A1.SetTeamCrew(1, 6000) A1.SetTeamCrew(2, 20000)";
    let mut rt = runtime(script, &view, &db, from_a1_table(&a1_table()));
    play(&mut rt, &mut sim, &mut view, 3);
    assert_eq!(view.player(PlayerId(0)).unwrap().crew, Some(Fixed::from_int(5000)), "the map's maximum");
    assert_eq!(view.player(PlayerId(1)).unwrap().crew, Some(Fixed::from_int(9000)), "no maximum in the table: cfgMaxCrew");
}

#[test]
fn an_armada_i_seat_with_a_placed_loadout_is_left_alone() {
    let (mut sim, _, db) = a1_bare();
    let write = |seq, kind| Command { player: PlayerId::SCRIPT, seq, kind: CommandKind::Edit(kind) };
    let mut view = (*sim.step(&[write(0, Edit::MaxOfficers(PlayerId(0), Fixed::from_int(55))), write(1, Edit::TeamCrew(PlayerId(0), Fixed::from_int(66)))]).view).clone();
    let mut rt = runtime("", &view, &db, from_a1_table(&a1_table()));
    play(&mut rt, &mut sim, &mut view, 2);
    let p = view.player(PlayerId(0)).unwrap();
    assert_eq!((p.crew, p.officers[1]), (Some(Fixed::from_int(66)), Fixed::from_int(55)));
    assert_eq!(view.player(PlayerId(1)).unwrap().crew, Some(Fixed::ZERO), "the bare seat still gets its own start");
    assert_eq!(stock(&view, 1)[0], 1357);
}

#[test]
fn an_armada_i_map_without_a_table_falls_back_to_the_header_and_the_script_runs_after() {
    let (mut sim, mut view, db) = a1_bare();
    let start = StartStock::default().or_header(db.rules(), [PlayerId(0), PlayerId(1)]);
    let mut rt = runtime("A2.SetDilithium(1, 555)", &view, &db, start.seats);
    play(&mut rt, &mut sim, &mut view, 3);
    assert_eq!(stock(&view, 0)[0], 555);
    let q = view.player(PlayerId(1)).unwrap();
    assert_eq!((q.crew, q.officers[1]), (Some(Fixed::from_int(777)), Fixed::from_int(41)));
    assert_eq!(stock(&view, 1)[0], 1313);
}

#[test]
fn a_table_that_gives_a_seat_values_is_never_topped_up_from_the_header() {
    let (_, _, db) = a1_bare();
    let with_table = StartStock { seats: from_a1_table(&a1_table()), refused: None };
    assert_eq!(with_table.clone().or_header(db.rules(), [PlayerId(0), PlayerId(1)]), with_table);
    assert_eq!(with_table.seats[1].crew, Some(0), "the table's 0 holds even though the header has a crew value");
}

// A seat that starts with finished gain-giving stations (own-authored: gain 20 per station).
fn a1_world(stations: usize) -> (Sim, WorldView, Arc<ContentDb>, Vec<sta_core::EntityId>) {
    let profile = sta_content::Profile::Sta1Classic;
    let mut sb = sta_content::UnitDef::new("sb", "starbase");
    sb.race = "fx".into();
    sb.hull = Fixed::from_int(100);
    sb.a1_base_officers = Some(sta_content::A1BaseOfficers { gain: 20, maximum_upgrades: 0, upgrade: None });
    let db = ContentDb::builder().profile(profile).features(profile.features()).unit(sb).build().unwrap();
    let db = Arc::new(db.with_rules(sta_content::Rules::from_header(HEADER).0));
    let seat = |n: u8| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: if n == 0 { Control::Human } else { Control::Idle } };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let ids = (0..stations).map(|i| spawn_station(&mut sim, &db, i as i32)).collect();
    let view = (*sim.step(&[]).view).clone();
    (sim, view, db, ids)
}

fn spawn_station(sim: &mut Sim, db: &ContentDb, x: i32) -> sta_core::EntityId {
    let at = sta_core::Vec3 { x: Fixed::from_int(x * 50), y: Fixed::ZERO, z: Fixed::ZERO };
    sim.spawn_def(db.key("sb").unwrap(), PlayerId(0), at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn cap(view: &WorldView, seat: u8) -> Fixed {
    view.player(PlayerId(seat)).unwrap().officers[1]
}

fn base_of(view: &WorldView, seat: u8) -> Option<Fixed> {
    view.attrs.seats.iter().find(|s| s.player == PlayerId(seat)).and_then(|s| s.officer_base)
}

#[test]
fn the_map_record_is_the_cap_at_the_start_of_a_seat_with_a_finished_station() {
    let (mut sim, mut view, db, ids) = a1_world(1);
    assert_eq!(cap(&view, 0), Fixed::from_int(41 + 20), "the derived cap before the grant: header base plus the station's gain");
    let mut rt = runtime("", &view, &db, from_a1_table(&a1_table()));
    play(&mut rt, &mut sim, &mut view, 2);
    assert_eq!(cap(&view, 0), Fixed::from_int(262), "the cap at the start equals the record");
    assert_eq!(base_of(&view, 0), Some(Fixed::from_int(242)), "the base is the record less the station's gain");
    // A further station finishing adds its gain; losing one takes it away again.
    spawn_station(&mut sim, &db, 5);
    view = (*sim.step(&[]).view).clone();
    assert_eq!(cap(&view, 0), Fixed::from_int(282));
    let kill = Command { player: PlayerId::SCRIPT, seq: 9, kind: CommandKind::Edit(Edit::Kill(ids[0])) };
    sim.step(&[kill]);
    view = (*sim.step(&[]).view).clone();
    assert_eq!(cap(&view, 0), Fixed::from_int(262), "one station lost: one gain less");
}

#[test]
fn a_seat_without_a_station_gets_the_record_as_its_base() {
    let (mut sim, mut view, db, _) = a1_world(0);
    let mut rt = runtime("", &view, &db, from_a1_table(&a1_table()));
    play(&mut rt, &mut sim, &mut view, 2);
    assert_eq!(cap(&view, 0), Fixed::from_int(262));
    assert_eq!(base_of(&view, 0), Some(Fixed::from_int(262)));
}

#[test]
fn a_base_that_would_be_negative_is_clamped_at_zero() {
    let (mut sim, mut view, db, _) = a1_world(3);
    let table = vec![sta_bzn::a1::A1TeamStart { dilithium: 1.0, max_dilithium: 200.0, crew: 5.0, max_crew: 0.0, officers: 30 }];
    let mut rt = runtime("", &view, &db, from_a1_table(&table));
    play(&mut rt, &mut sim, &mut view, 2);
    assert_eq!(base_of(&view, 0), Some(Fixed::ZERO), "three gains of 20 exceed the record of 30");
    assert_eq!(cap(&view, 0), Fixed::from_int(60), "the cap is then the gains alone");
}

#[test]
fn the_header_fallback_still_writes_its_value_as_the_base() {
    let (mut sim, mut view, db, _) = a1_world(1);
    let start = StartStock::default().or_header(db.rules(), [PlayerId(0)]);
    let mut rt = runtime("", &view, &db, start.seats);
    play(&mut rt, &mut sim, &mut view, 2);
    assert_eq!(base_of(&view, 0), Some(Fixed::from_int(41)), "the header value is unchanged by the station rule");
}

/// A map that is there and cannot be read is not a map without a team table: it is refused, so the
/// install header's start is not granted in its place, and the runtime lists it once.
#[test]
fn an_unreadable_map_is_refused_and_does_not_fall_back_to_the_header() {
    let db = header_db();
    let failed = from_read("m.bzn", Some(Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))));
    assert!(failed.seats.is_empty());
    let why = failed.refused.as_deref().expect("refused");
    assert!(why.contains("m.bzn") && why.contains("could not be read"), "{why}");
    assert_eq!(failed.clone().or_header(db.rules(), [PlayerId(0)]), failed, "no header start for a map that was not read");
    // A map that was read and has no table, and one that is not in the file system, take the header's start.
    for read in [Some(Ok(Vec::new())), None] {
        let start = from_read("m.bzn", read);
        assert_eq!(start, StartStock::default());
        assert!(!start.or_header(db.rules(), [PlayerId(0)]).seats.is_empty());
    }

    // Through the runtime: nothing is sent and the refusal is listed once.
    let (mut sim, mut view, db) = bare([Control::Human, Control::Idle]);
    let cfg = MissionConfig { content: Some(db.clone()), view: Some(view.clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::load_with_start("m.lua", 3, cfg, Vec::new(), failed, |_| Some(Vec::new()));
    assert!(play(&mut rt, &mut sim, &mut view, 2).is_empty());
    let listed: Vec<_> = rt.unsupported().into_iter().filter(|(n, _)| n.contains("could not be read")).collect();
    assert_eq!(listed.len(), 1, "{listed:?}");
}

/// `fake::db()` with an own-authored colour table: entry 1 and entry 2 differ, entry 3 is not set.
fn palette_db() -> Arc<ContentDb> {
    let entries = sta_content::team_palette::parse("empty = 0.375 0.375 0.375\nfirst = 0.25 0.5 1\nsecond = 1 0.75 0\n");
    let palette = sta_content::TeamPalette::from_entries(&entries, sta_content::Profile::Native, Some("odf/other/teamcolor.odf"));
    Arc::new(fake::db().with_team_palette(palette))
}

fn palette_bare(db: &Arc<ContentDb>) -> (Sim, WorldView) {
    let seat = |n: u8, control| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0, Control::Human), seat(1, Control::Idle)], options: GameOptions::default() };
    let sim = Sim::from_setup(&setup);
    let view = (*sim.view()).clone();
    (sim, view)
}

fn coloured(colours: [Option<u32>; 2]) -> Vec<SeatStart> {
    let mut t = table([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]);
    t[0].colour = colours[0];
    t[1].colour = colours[1];
    from_table(&t)
}

fn rgb(c: [f64; 3]) -> [Fixed; 3] {
    c.map(Fixed::from_f64)
}

const FIRST: [f64; 3] = [0.25, 0.5, 1.0];
const SECOND: [f64; 3] = [1.0, 0.75, 0.0];

/// Records each seat's colour as the script's first step reads it (Armada team n is seat n - 1).
const READ_FIRST: &str = "DONE = false
MMM.register(function()
    if DONE then return end
    DONE = true
    local a, b = Player(1).color, Player(2).color
    BEFORE = { a.r, a.g, a.b, b.r, b.g, b.b }
end)";

fn before(rt: &MissionRuntime) -> Vec<f64> {
    rt.eval::<(f64, f64, f64, f64, f64, f64)>("return table.unpack(BEFORE)").map(|t| vec![t.0, t.1, t.2, t.3, t.4, t.5]).unwrap()
}

#[test]
fn each_mission_seat_reads_its_map_colour_before_a_script_writes_one() {
    let db = palette_db();
    let (mut sim, mut view) = palette_bare(&db);
    let mut rt = runtime(READ_FIRST, &view, &db, coloured([Some(2), Some(1)]));
    play(&mut rt, &mut sim, &mut view, 3);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert_eq!(before(&rt), [SECOND, FIRST].concat(), "the first step reads each seat's map entry, not white");
    assert_eq!(view.appearance.seat_colours, [(PlayerId(0), rgb(SECOND)), (PlayerId(1), rgb(FIRST))], "simulation state");
    let later: (f64, f64, f64) = rt.eval("local c = Player(2).color; return c.r, c.g, c.b").unwrap();
    assert_eq!(later, (FIRST[0], FIRST[1], FIRST[2]), "from the view");
}

#[test]
fn a_map_colour_past_the_table_or_unset_writes_nothing() {
    let db = palette_db();
    let (mut sim, mut view) = palette_bare(&db);
    let mut rt = runtime(READ_FIRST, &view, &db, coloured([Some(3), None]));
    let sent = play(&mut rt, &mut sim, &mut view, 2);
    assert!(!sent.iter().any(|c| matches!(c.kind, CommandKind::Edit(Edit::SeatColour(..)))));
    assert!(view.appearance.seat_colours.is_empty());
    assert_eq!(before(&rt), [1.0; 6], "white, as before");
}

#[test]
fn a_script_write_on_the_first_step_wins_over_the_map_colour() {
    let db = palette_db();
    let (mut sim, mut view) = palette_bare(&db);
    let script = "DONE = false
    MMM.register(function()
        if DONE then return end
        DONE = true
        Player(2).color = Color(0.125, 0.25, 0.375)
    end)";
    let mut rt = runtime(script, &view, &db, coloured([Some(1), Some(2)]));
    play(&mut rt, &mut sim, &mut view, 3);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert_eq!(view.appearance.seat_colours, [(PlayerId(0), rgb(FIRST)), (PlayerId(1), rgb([0.125, 0.25, 0.375]))]);
}

#[test]
fn map_colours_survive_a_save_and_a_replay_of_the_commands() {
    let db = palette_db();
    let (mut sim, mut view) = palette_bare(&db);
    let mut rt = runtime("", &view, &db, coloured([Some(1), Some(2)]));
    let mut ticks = Vec::new();
    for _ in 0..3 {
        let mut out = Vec::new();
        rt.think(&view, &[], &mut out);
        ticks.push(out.clone());
        view = (*sim.step(&out).view).clone();
    }
    let want = [(PlayerId(0), rgb(FIRST)), (PlayerId(1), rgb(SECOND))];
    assert_eq!(view.appearance.seat_colours, want);
    let restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
    assert_eq!(restored.view().appearance.seat_colours, want, "saved and restored");
    assert_eq!(restored.view().digest, sim.view().digest);
    // A second peer (or a replay) steps the same commands without running the script.
    let (mut peer, _) = palette_bare(&db);
    let mut last = None;
    for out in &ticks {
        last = Some(peer.step(out).view.clone());
    }
    let last = last.unwrap();
    assert_eq!(last.appearance.seat_colours, want, "the same on a second peer");
    assert_eq!(last.digest, sim.view().digest);
}

#[test]
fn a_game_without_a_mission_keeps_no_seat_colour() {
    let db = palette_db();
    let (mut sim, _) = palette_bare(&db);
    let view = sim.step(&[]).view.clone();
    assert!(view.appearance.seat_colours.is_empty(), "only a mission's start writes map colours");
}

#[test]
fn content_without_a_colour_file_gives_no_seat_colour() {
    let db = Arc::new(fake::db());
    assert_eq!(db.team_palette().entry(1), None, "content holds no colour of its own");
    let (mut sim, mut view) = palette_bare(&db);
    let mut rt = runtime(READ_FIRST, &view, &db, coloured([Some(1), Some(2)]));
    let sent = play(&mut rt, &mut sim, &mut view, 2);
    assert!(!sent.iter().any(|c| matches!(c.kind, CommandKind::Edit(Edit::SeatColour(..)))));
    assert!(view.appearance.seat_colours.is_empty());
    assert_eq!(before(&rt), [1.0; 6]);
}
