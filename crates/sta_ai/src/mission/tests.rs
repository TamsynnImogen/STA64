//! AI-06: a mission seat is passive until a script loads an AIP, and a loaded
//! file overlays the seat's plan.

use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

use super::*;

const P0: PlayerId = PlayerId(0);

fn setup() -> GameSetup {
    let seat = |id: u8| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    GameSetup {
        seed: 3,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::new(sta_content::fake::db()),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    }
}

#[test]
fn armada_ii_defenders_answer_distress_with_the_strategy_disabled() {
    let mut setup = setup();
    let mut db = sta_content::ContentDb::builder().profile(sta_content::Profile::Sta2Classic);
    for def in setup.content.units() { db = db.unit(def.clone()); }
    for def in setup.content.weapons() { db = db.weapon(def.clone()); }
    setup.content = Arc::new(db.build().unwrap());
    let hub = MissionAiHub::new(library());
    let mut ai = hub.controller(&setup, P0);
    let mut sim = Sim::from_setup(&setup);
    let point = |x, z| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) };
    let mut spawn = |name, owner, x, z| sim.spawn_def(setup.content.key(name).unwrap(), owner, point(x, z), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let base = spawn("fx_station", P0, 100, -100);
    let near = spawn("fx_frigate", P0, 800, 600);
    let far = spawn("fx_frigate", P0, 1100, -100);
    let reserved = spawn("fx_frigate", P0, 400, 300);
    let attacker = spawn("fx_frigate", PlayerId(1), 200, -100);
    let second = spawn("fx_frigate", PlayerId(1), 250, -100);
    let mut view = (*sim.view()).clone();
    view.visibility.clear();
    view.attrs.special_forces = vec![reserved];
    let hit = |by| SimEvent::Hit { target: base, by, weapon: sta_core::ContentKey::NONE, facing: 0, shield: Fixed::ONE, hull: Fixed::ZERO, at: point(100, -100) };
    let range = AiRequest::DistressRange(P0, Fixed::from_int(850));
    hub.submit_requests([AiRequest::Load(P0, "build.aip".into()), AiRequest::Disable(P0), range]);
    let mut out = Vec::new();
    view.clock = 10;
    ai.think(&view, &[hit(attacker)], &mut out);
    // The empty plan does not check the technology, and the seat says so first.
    assert_eq!(tech_switches(&out), [true]);
    out.retain(|c| !matches!(c.kind, CommandKind::PlanSkipsTech(_)));
    assert!(matches!(out.as_slice(), [Command { kind: CommandKind::Order(sta_sim::command::Order::Attack { units, target }), .. }] if units == &[near] && target == &attacker), "{out:?}");
    out.clear();
    // A mission's calls from the same block wait thirty seconds (skirmish: ten).
    view.clock += 30 * u64::from(sta_core::TICK_HZ);
    ai.think(&view, &[hit(second)], &mut out);
    assert!(out.is_empty());
    hub.submit_requests([AiRequest::DistressRange(P0, Fixed::ZERO)]);
    view.clock += 1;
    ai.think(&view, &[hit(second)], &mut out);
    // The near ship still has a target (its attack on the first attacker, alive): it does not answer.
    assert!(matches!(out.as_slice(), [Command { kind: CommandKind::Order(sta_sim::command::Order::Attack { units, target }), .. }] if units == &[far] && target == &second), "{out:?}");
}

/// Armada II family (read from the executable, static): the engine runs its computer players before the mission's
/// script, and a craft takes the last order it got. What the seat orders a ship the script ordered in the same tick
/// is left out; the next tick is the seat's again.
#[test]
fn a_scripts_order_stands_against_the_seats_own_of_the_same_tick() {
    use sta_content::Profile;
    use sta_sim::command::Order;
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let setup = content_as(profile, None);
        let hub = MissionAiHub::new(library());
        let mut ai = hub.controller(&setup, P0);
        let mut sim = Sim::from_setup(&setup);
        let point = |x, z| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) };
        let mut spawn = |name, owner, x, z| sim.spawn_def(setup.content.key(name).unwrap(), owner, point(x, z), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let base = spawn("fx_station", P0, 100, -100);
        let ships = [spawn("fx_frigate", P0, 300, 200), spawn("fx_frigate", P0, 300, -200)];
        let attacker = spawn("fx_frigate", PlayerId(1), 200, -100);
        let mut view = (*sim.view()).clone();
        view.visibility.clear();
        view.clock = 10;
        let hit = SimEvent::Hit { target: base, by: attacker, weapon: sta_core::ContentKey::NONE, facing: 0, shield: Fixed::ONE, hull: Fixed::ZERO, at: point(100, -100) };
        hub.submit_requests([load("build.aip"), AiRequest::Disable(P0)]);
        let script = Command { player: P0, seq: 1, kind: CommandKind::ScriptOrder(Order::AttackPoint { units: vec![ships[0]], at: point(900, 900) }) };
        let mut out = vec![script.clone()];
        hub.submit_orders(&out);
        ai.think(&view, &[hit], &mut out);
        assert_eq!(out[0], script, "the script's own order stays");
        let answered: Vec<EntityId> = out[1..].iter().filter_map(|c| match &c.kind {
            CommandKind::Order(Order::Attack { units, .. }) => Some(units.clone()),
            _ => None,
        }).flatten().collect();
        assert_eq!(answered, [ships[1]], "{profile:?}: the distress call takes the other ship only: {out:?}");
        // Given for one tick.
        hub.submit_orders(&[]);
        assert!(lock(&hub.shared).seats[&P0].ordered.is_empty());
    }
}

/// A mission's seats never switch plans by strength or time, nor attack all-out, with their
/// strategy on or off: only the script's loads change their plan (the engines' skirmish plan
/// choice returns at once in a mission).
#[test]
fn mission_seats_keep_the_scripts_plan_whatever_the_skirmish_posture_would_do() {
    use crate::skirmish::posture::files;
    let mut setup = setup();
    let mut db = sta_content::ContentDb::builder().profile(sta_content::Profile::Fo3);
    for def in setup.content.units() { db = db.unit(def.clone()); }
    for def in setup.content.weapons() { db = db.weapon(def.clone()); }
    let mut db = db.build().unwrap();
    for name in [files::EXPLORATION, files::DEFENSIVE, files::AGGRESSIVE, files::VERY_AGGRESSIVE] {
        db = db.with_plan_file(name, sta_content::Aip::parse(name, "int min_attack_force = 9;\nint escort_priority = 77;\n").0);
    }
    setup.content = Arc::new(db);
    for enabled in [false, true] {
        let hub = MissionAiHub::new(library());
        let mut ai = hub.scripted(&setup, P0).unwrap();
        let mut sim = world(&setup);
        let point = |x, z| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) };
        sim.spawn_def(setup.content.key("fx_frigate").unwrap(), PlayerId(1), point(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let mut requests = vec![AiRequest::Load(P0, "build.aip".into())];
        if !enabled { requests.push(AiRequest::Disable(P0)); }
        hub.submit_requests(requests);
        let mut view = (*sim.view()).clone();
        view.ai_seats = vec![P0, PlayerId(1)];
        let seconds = |s: u64| s * u64::from(sta_core::TICK_HZ);
        for clock in [0, seconds(601), seconds(1300), seconds(1801), seconds(2401)] {
            view.clock = clock;
            view.tick = clock;
            ai.think(&view, &[], &mut Vec::new());
        }
        assert_eq!(ai.ai.posture(), &crate::skirmish::posture::Posture::default(), "enabled {enabled}");
        assert_eq!(ai.ai.params(), ai.params(), "enabled {enabled}: the script's plan stays");
        assert_eq!(ai.ai.params().plan.values().min_attack_force, 3, "enabled {enabled}");
    }
}

fn library() -> AipLibrary {
    let files = [
        ("AI/AIPs/Build.aip", "int min_resource_force = 2;\nint min_attack_force = 3;\nint min_defense_force = 1;\n\
            Build_List_Element the_build_list[MAX_ELEMENTS] =\n{\n\"fx_miner\", 2,\n};\n"),
        ("AI/AIPs/aggressive.aip", "int min_attack_force = 7;\n"),
        ("AI/AIPs/other_list.aip", "Build_List_Element the_build_list[MAX_ELEMENTS] =\n{\n\"fx_frigate\", 1,\n};\n"),
    ];
    let names: Vec<String> = files.iter().map(|(n, _)| (*n).to_owned()).collect();
    AipLibrary::load(&names, &mut |n| files.iter().find(|(f, _)| *f == n).map(|(_, t)| (*t).to_owned()))
}

fn world(s: &GameSetup) -> Sim {
    let mut sim = Sim::from_setup(s);
    let key = |odf: &str| s.content.key(odf).unwrap();
    let mut batch = Vec::new();
    let mut seq = 0;
    for (i, st) in s.map.starts.iter().enumerate() {
        let p = PlayerId(i as u8);
        for (odf, dz) in [("fx_station", 0), ("fx_yard", 300)] {
            seq += 1;
            let pos = Vec3 { x: st.pos.x, y: st.pos.y, z: st.pos.z + Fixed::from_int(dz) };
            batch.push(Command { player: PlayerId::BENCH, seq, kind: CommandKind::Edit(Edit::Spawn { odf: key(odf), player: p, pos, heading: st.heading }) });
        }
        seq += 1;
        batch.push(Command { player: PlayerId::BENCH, seq, kind: CommandKind::Edit(Edit::Cargo(p, 0, Fixed::from_int(1000))) });
    }
    sim.step(&batch);
    sim
}

/// Commands the seat sent over `ticks`, loading `requests` (tick, file) as the script would.
fn run(requests: &[(u64, &str)], ticks: u64) -> (Vec<Command>, u64) {
    let s = setup();
    let hub = MissionAiHub::new(library());
    let mut ai = hub.controller(&s, P0);
    let mut sim = world(&s);
    let (mut events, mut sent) = (Vec::<SimEvent>::new(), Vec::new());
    for t in 0..ticks {
        hub.submit(requests.iter().filter(|(rt, _)| *rt == t).map(|(_, n)| (P0, (*n).to_owned())));
        let view = sim.view();
        let mut out = Vec::new();
        ai.think(&view, &events, &mut out);
        sent.extend(out.iter().cloned());
        events = sim.step(&out).events;
    }
    (sent, sim.digest())
}

#[test]
fn a_seat_does_nothing_until_its_first_load() {
    let (none, _) = run(&[], 900);
    assert!(none.is_empty());
    let (late, _) = run(&[(600, "build.aip")], 900);
    assert!(!late.is_empty(), "it plays once a plan is loaded");
    assert!(late.iter().all(|c| matches!(c.kind, CommandKind::Order(_)) && c.player == P0));
}

#[test]
fn unknown_files_change_nothing_and_are_listed() {
    let s = setup();
    let hub = MissionAiHub::new(library());
    let mut ai = hub.controller(&s, P0);
    hub.submit([(P0, "nope.aip".to_owned())]);
    let mut out = Vec::new();
    ai.think(&world(&s).view(), &[], &mut out);
    assert!(out.is_empty());
    assert_eq!(hub.unresolved(), [(P0, "nope.aip".to_owned())]);
}

#[test]
fn files_are_found_by_name_without_case_or_path() {
    let lib = library();
    assert!(lib.get("BUILD.AIP").is_some());
    assert!(lib.get("ai\\aips\\aggressive.aip").is_some());
    assert!(lib.get("missing.aip").is_none());
    assert_eq!(lib.len(), 3);
}

#[test]
fn a_loaded_file_overlays_and_a_list_replaces_only_when_present() {
    let s = setup();
    let hub = MissionAiHub::new(library());
    let mut seat = ScriptedAi {
        seat: P0,
        hub: hub.clone(),
        params: SkirmishConfig::from_setup(&s, P0).unwrap().params,
        ai: SkirmishController::new(SkirmishConfig::from_setup(&s, P0).unwrap()),
        loaded: false,
        replan: false,
    };
    let view = world(&s).view();
    lock(&hub.shared).seats.entry(P0).or_default().flags = Some(Flags { ai: true, enabled: false });
    hub.submit([(P0, "build.aip".into()), (P0, "aggressive.aip".into())]);
    seat.think(&view, &[], &mut Vec::new());
    let p = seat.params().clone();
    assert_eq!((p.miners, p.min_attack, p.defence), (2, 7, 1), "only the key the second file sets changed");
    assert_eq!(p.build_list.len(), 1);
    assert_eq!(p.build_list[0].unit, "fx_miner");
    hub.submit([(P0, "other_list.aip".into())]);
    seat.think(&view, &[], &mut Vec::new());
    assert_eq!(seat.params().build_list[0].unit, "fx_frigate");
    assert_eq!(seat.params().min_attack, 7, "the keys stay");
    assert!(seat.has_plan());
}

#[test]
fn requests_for_seats_without_ai_are_reported_not_applied() {
    let s = setup();
    let hub = MissionAiHub::new(library());
    let mut ai = hub.controller(&s, P0);
    hub.submit([(PlayerId(1), "build.aip".to_owned())]);
    let mut out = Vec::new();
    ai.think(&world(&s).view(), &[], &mut out);
    assert!(out.is_empty());
    assert_eq!(hub.unresolved(), [(PlayerId(1), "build.aip".to_owned())]);
}

#[test]
fn same_requests_give_the_same_game() {
    let a = run(&[(30, "build.aip"), (300, "aggressive.aip")], 1500);
    let b = run(&[(30, "build.aip"), (300, "aggressive.aip")], 1500);
    assert!(!a.0.is_empty());
    assert_eq!(a.1, b.1);
    assert_eq!(format!("{:?}", a.0), format!("{:?}", b.0));
}

#[test]
fn seats_without_ai_are_reported_and_never_queue() {
    let s = setup();
    let hub = MissionAiHub::new(library());
    let _ai = hub.controller(&s, P0);
    hub.submit([(PlayerId(1), "build.aip".to_owned()), (PlayerId(9), "build.aip".to_owned())]);
    assert_eq!(hub.unresolved().len(), 2, "no AI controller was made for seat 1 or 9");
}

#[test]
fn includes_resolve_by_name_in_the_including_folder_first() {
    let files = [
        ("AI/AIPs/base.aip", "int min_attack_force = 5;\n"),
        ("AI/AIPs/sub/base.aip", "int min_attack_force = 8;\n"),
        ("AI/AIPs/child.aip", "#include \"base.aip\"\nint min_resource_force = 3;\n"),
        ("AI/AIPs/sub/child2.aip", "#include \"base.aip\"\n"),
    ];
    let names: Vec<String> = files.iter().map(|(n, _)| (*n).to_owned()).collect();
    let lib = AipLibrary::load(&names, &mut |n| files.iter().find(|(f, _)| *f == n).map(|(_, t)| (*t).to_owned()));
    assert_eq!(lib.get("child.aip").unwrap().int("min_attack_force"), Some(5));
    assert_eq!(lib.get("child2.aip").unwrap().int("min_attack_force"), Some(8));
}

#[test]
fn a_max_below_the_min_does_not_panic_and_seq_stays_clear() {
    let s = setup();
    let mut c = SkirmishController::new(SkirmishConfig::from_setup(&s, P0).unwrap());
    c.set_params(Params { min_attack: 5, max_attack: 2, ..Params::default() });
    assert_eq!(c.params().max_attack, 5);
    let hub = MissionAiHub::new(library());
    let mut ai = hub.controller(&s, P0);
    hub.submit([(P0, "build.aip".to_owned())]);
    let (mut sim, mut out) = (world(&s), Vec::new());
    for _ in 0..60 {
        out.clear();
        ai.think(&sim.view(), &[], &mut out);
        sim.step(&out);
        if !out.is_empty() {
            break;
        }
    }
    assert!(!out.is_empty() && out.iter().all(|c| c.seq >= AI_SEQ_BASE));
}

// ---- LUA-20: the AI switches ----

const P1: PlayerId = PlayerId(1);

/// Ticks and commands of seat 0 over `ticks`, applying `requests` (tick, request) before the
/// seat thinks on that tick, as the hosts do (script first, then the seats).
fn run_requests(requests: &[(u64, AiRequest)], ticks: u64) -> (Vec<(u64, Command)>, u64) {
    let s = setup();
    let hub = MissionAiHub::new(library());
    let mut ai = hub.controller(&s, P0);
    let mut sim = world(&s);
    let (mut events, mut sent) = (Vec::<SimEvent>::new(), Vec::new());
    for t in 0..ticks {
        hub.submit_requests(requests.iter().filter(|(rt, _)| *rt == t).map(|(_, r)| r.clone()));
        let view = sim.view();
        let mut out = Vec::new();
        ai.think(&view, &events, &mut out);
        sent.extend(out.iter().map(|c| (t, c.clone())));
        events = sim.step(&out).events;
    }
    (sent, sim.digest())
}

fn load(file: &str) -> AiRequest {
    AiRequest::Load(P0, file.to_owned())
}

#[test]
fn flags_start_ai_and_disabled_and_a_load_enables() {
    let s = setup();
    let hub = MissionAiHub::new(library());
    let _a = hub.controller(&s, P0);
    let _b = hub.controller(&s, P1);
    assert!([P0, P1].iter().all(|&p| hub.is_ai(p) && !hub.is_enabled(p)));
    hub.submit_requests([load("build.aip")]);
    assert!(hub.is_enabled(P0) && !hub.is_enabled(P1), "the load enabled its own seat only");
    hub.submit_requests([AiRequest::Disable(P0), AiRequest::Enable(P1)]);
    assert!(!hub.is_enabled(P0) && hub.is_enabled(P1), "per seat; Enable needs no plan");
    hub.submit_requests([AiRequest::EnableAll]);
    assert!(hub.is_enabled(P0) && hub.is_enabled(P1));
    hub.submit_requests([AiRequest::DisableAll]);
    assert!(!hub.is_enabled(P0) && !hub.is_enabled(P1));
    assert!(hub.unresolved().is_empty());
}

#[test]
fn the_human_seat_is_never_touched_by_a_switch() {
    let s = setup();
    let hub = MissionAiHub::new(library());
    let _ai = hub.controller(&s, P0); // seat 1 is the human's: no controller
    hub.submit_requests([AiRequest::Enable(P1), AiRequest::EnableAll, AiRequest::SetAi(P1, true), AiRequest::Replan]);
    assert!(!hub.is_ai(P1) && !hub.is_enabled(P1), "no AI flag appears on the human seat");
    assert!(hub.is_enabled(P0), "EnableAll reached the computer seat");
    hub.submit_requests([AiRequest::Disable(P1), AiRequest::DisableAll, AiRequest::SetAi(P1, false)]);
    assert!(!hub.is_ai(P1) && !hub.is_enabled(P1));
    assert!(hub.unresolved().is_empty(), "switches on it are the original's no-ops, not unresolved loads");
    // A plan load for it is still reported, as before.
    hub.submit_requests([AiRequest::Load(P1, "build.aip".into())]);
    assert_eq!(hub.unresolved().len(), 1);
}

#[test]
fn set_ai_on_a_computer_seat_is_forced_back() {
    let s = setup();
    let hub = MissionAiHub::new(library());
    let _ai = hub.controller(&s, P0);
    hub.submit_requests([load("build.aip"), AiRequest::SetAi(P0, false)]);
    assert!(hub.is_ai(P0) && hub.is_enabled(P0));
    let plain = run_requests(&[(0, load("build.aip"))], 600);
    let forced = run_requests(&[(0, load("build.aip")), (0, AiRequest::SetAi(P0, false)), (300, AiRequest::SetAi(P0, true))], 600);
    assert!(!plain.0.is_empty());
    assert_eq!(format!("{:?}", plain.0), format!("{:?}", forced.0));
    assert_eq!(plain.1, forced.1);
}

#[test]
fn seat_ai_off_stops_the_seat_and_keeps_it_off_until_switched_on() {
    let s = setup();
    let hub = MissionAiHub::new(library());
    let _ai = hub.controller(&s, P0);
    hub.submit_requests([load("build.aip"), AiRequest::SeatAi(P0, false), AiRequest::SetAi(P0, true), AiRequest::SetAi(P0, false), AiRequest::Enable(P0)]);
    assert!(!hub.is_ai(P0) && !hub.is_enabled(P0), "no flag-back once the lobby kind is human; Enable needs an AI team");
    assert!(hub.runs(P0), "the seat keeps its controller");
    hub.submit_requests([AiRequest::SeatAi(P0, true)]);
    assert!(hub.is_ai(P0) && hub.is_enabled(P0), "both flags on");
    // The human seat has no AI here: the write changes nothing.
    hub.submit_requests([AiRequest::SeatAi(P1, true)]);
    assert!(!hub.is_ai(P1) && !hub.runs(P1));

    let (off, _) = run_requests(&[(0, load("build.aip")), (0, AiRequest::SeatAi(P0, false))], 600);
    assert!(off.is_empty(), "nothing of the seat's AI runs: {off:?}");
    let (back, _) = run_requests(&[(0, load("build.aip")), (0, AiRequest::SeatAi(P0, false)), (300, AiRequest::SeatAi(P0, true))], 600);
    assert!(!back.is_empty() && back.iter().all(|(t, _)| *t >= 300), "runs again from the switch: {:?}", back.first());
}

#[test]
fn load_then_disable_idles_the_seat_and_disable_then_load_does_not() {
    let (a, _) = run_requests(&[(0, load("build.aip")), (0, AiRequest::Disable(P0))], 900);
    assert!(a.is_empty(), "loaded but disabled: no building, no waves: {a:?}");
    let (b, _) = run_requests(&[(0, AiRequest::Disable(P0)), (0, load("build.aip"))], 900);
    assert!(!b.is_empty(), "a load re-enables, so the later load wins");
    // The same through DisableAll, and a later Enable brings the plan back.
    let (c, _) = run_requests(&[(0, AiRequest::DisableAll), (0, load("build.aip")), (0, AiRequest::DisableAll), (450, AiRequest::EnableAll)], 900);
    assert!(!c.is_empty() && c.iter().all(|(t, _)| *t >= 450), "idle until the Enable at 450: {:?}", c.first());
}

#[test]
fn a_load_before_any_switch_keeps_its_old_behaviour() {
    let a = run(&[(0, "build.aip")], 600);
    let (b, digest) = run_requests(&[(0, load("build.aip"))], 600);
    assert_eq!(format!("{:?}", a.0), format!("{:?}", b.iter().map(|(_, c)| c.clone()).collect::<Vec<_>>()));
    assert_eq!(a.1, digest);
}

#[test]
fn replan_only_moves_the_next_plan_earlier() {
    // Loop tick 20 is not a period tick (the world's own first step puts the view one ahead, so
    // the 15th-tick plans are on loop ticks 14, 29, ...): the load at 20 plans at 29 without a
    // reset and at 20 with one.
    let (slow, _) = run_requests(&[(20, load("build.aip"))], 400);
    let (fast, _) = run_requests(&[(20, load("build.aip")), (20, AiRequest::Replan)], 400);
    assert_eq!(slow.first().map(|(t, _)| *t), Some(29));
    assert_eq!(fast.first().map(|(t, _)| *t), Some(20));
    // A reset with nothing to plan changes nothing, and it is used up by one think.
    let (none, _) = run_requests(&[(0, AiRequest::Replan)], 100);
    assert!(none.is_empty());
    let (once, _) = run_requests(&[(20, load("build.aip")), (20, AiRequest::Replan)], 21);
    let (again, _) = run_requests(&[(20, load("build.aip")), (20, AiRequest::Replan)], 29);
    assert_eq!(once.len(), again.len(), "no further off-period plan after the reset's own");
}

#[test]
fn a_reset_while_the_seat_is_off_waits_for_it_to_be_on_again() {
    // Off from the start with a plan loaded; the reset at 10 comes while it is off, and the seat is
    // switched on at 20, which is no period tick: kept, the reset plans at 20, else at 29.
    let off = [(0, load("build.aip")), (0, AiRequest::SeatAi(P0, false)), (20, AiRequest::SeatAi(P0, true))];
    let (plain, _) = run_requests(&off, 400);
    let mut with_reset = off.to_vec();
    with_reset.push((10, AiRequest::Replan));
    let (kept, _) = run_requests(&with_reset, 400);
    assert_eq!(plain.first().map(|(t, _)| *t), Some(29));
    assert_eq!(kept.first().map(|(t, _)| *t), Some(20));
}

#[test]
fn the_same_requests_give_the_same_commands_and_game() {
    let reqs = [
        (0, AiRequest::DisableAll),
        (10, load("build.aip")),
        (40, AiRequest::DisableAll),
        (200, AiRequest::EnableAll),
        (201, AiRequest::Replan),
        (300, load("aggressive.aip")),
        (500, AiRequest::Disable(P0)),
        (700, AiRequest::Enable(P0)),
    ];
    let a = run_requests(&reqs, 1500);
    let b = run_requests(&reqs, 1500);
    assert!(!a.0.is_empty());
    assert_eq!(format!("{:?}", a.0), format!("{:?}", b.0));
    assert_eq!(a.1, b.1);
}

#[test]
fn requests_apply_when_submitted_and_the_seat_sees_them_on_its_next_think() {
    // The hosts submit after the script thought and before the seats think. A request made
    // after the seat's think of a tick is seen from its next think. The twin run without the
    // DisableAll shows the seat would have planned at tick 30: the silence is the switch's.
    let s = setup();
    let planned_at_30 = |disable: bool| {
        let hub = MissionAiHub::new(library());
        let mut ai = hub.controller(&s, P0);
        let sim = world(&s);
        let mut view = sim.view();
        std::sync::Arc::make_mut(&mut view).tick = 15;
        hub.submit_requests([load("build.aip")]);
        let mut out = Vec::new();
        ai.think(&view, &[], &mut out);
        assert!(!out.is_empty(), "submitted before the think: acts in that think");
        if disable {
            hub.submit_requests([AiRequest::DisableAll]);
            assert!(!hub.is_enabled(P0), "applied at the submit");
        }
        std::sync::Arc::make_mut(&mut view).tick = 30;
        let mut out = Vec::new();
        ai.think(&view, &[], &mut out);
        !out.is_empty()
    };
    assert!(planned_at_30(false), "without the switch the seat plans again at tick 30");
    assert!(!planned_at_30(true), "submitted after the think: seen by the next one");
}

// ---- LUA-20 follow-up ----

/// Every command of the seats in `seats` over `ticks`, thinking them in the given order each tick
/// and stepping the sim with the commands sorted by (player, seq), as the hosts' routers do.
fn run_seats(requests: &[(u64, AiRequest)], ticks: u64, seats: [PlayerId; 2]) -> (Vec<(u64, Command)>, u64) {
    let s = setup();
    let hub = MissionAiHub::new(library());
    let mut ctl: Vec<_> = seats.iter().map(|&p| hub.controller(&s, p)).collect();
    let mut sim = world(&s);
    let (mut events, mut sent) = (Vec::<SimEvent>::new(), Vec::new());
    for t in 0..ticks {
        hub.submit_requests(requests.iter().filter(|(rt, _)| *rt == t).map(|(_, r)| r.clone()));
        let view = sim.view();
        let mut out = Vec::new();
        for c in &mut ctl {
            c.think(&view, &events, &mut out);
        }
        out.sort_by_key(|c| (c.player, c.seq));
        sent.extend(out.iter().map(|c| (t, c.clone())));
        events = sim.step(&out).events;
    }
    (sent, sim.digest())
}

#[test]
fn two_seats_give_the_same_commands_and_game_in_either_seat_order() {
    let reqs = [
        (0, AiRequest::Load(P0, "build.aip".into())),
        (0, AiRequest::Load(P1, "build.aip".into())),
        (200, AiRequest::Disable(P0)),
        (300, AiRequest::DisableAll),
        (400, AiRequest::Enable(P0)),
        (450, AiRequest::Replan),
        (600, AiRequest::EnableAll),
        (700, AiRequest::Load(P1, "aggressive.aip".into())),
    ];
    let a = run_seats(&reqs, 1200, [P0, P1]);
    let b = run_seats(&reqs, 1200, [P1, P0]);
    assert!(a.0.iter().any(|(_, c)| c.player == P0) && a.0.iter().any(|(_, c)| c.player == P1), "both seats played");
    assert_eq!(format!("{:?}", a.0), format!("{:?}", b.0), "the seat order changes no command");
    assert_eq!(a.1, b.1);
}

#[test]
fn a_reset_reaches_every_seat_in_the_same_think() {
    // The original staggers the replans (team t on the t-th tick after the call); here both seats
    // plan off-period in the think that follows the reset.
    let reqs = [(20, AiRequest::Load(P0, "build.aip".into())), (20, AiRequest::Load(P1, "build.aip".into())), (20, AiRequest::Replan)];
    let (sent, _) = run_seats(&reqs, 28, [P0, P1]);
    for p in [P0, P1] {
        let first = sent.iter().find(|(_, c)| c.player == p).map(|(t, _)| *t);
        assert_eq!(first, Some(20), "seat {p:?}");
    }
}

#[test]
fn a_reset_is_used_up_by_a_seat_that_is_disabled_or_has_no_plan() {
    // Without a reset the plan after a load at 20 waits for loop tick 29 (see the replan test).
    // A disabled seat consumes the reset, so the Enable one tick later brings no off-period plan.
    let (a, _) = run_requests(&[(5, load("build.aip")), (5, AiRequest::Disable(P0)), (20, AiRequest::Replan), (21, AiRequest::Enable(P0))], 60);
    assert_eq!(a.first().map(|(t, _)| *t), Some(29), "{:?}", a.first());
    // A seat with no plan consumes it as well: the later load plans on the period tick.
    let (b, _) = run_requests(&[(20, AiRequest::Replan), (21, load("build.aip"))], 60);
    assert_eq!(b.first().map(|(t, _)| *t), Some(29), "{:?}", b.first());
    // The same two with the reset after the enable / load do plan at once.
    let (c, _) = run_requests(&[(5, load("build.aip")), (5, AiRequest::Disable(P0)), (21, AiRequest::Enable(P0)), (21, AiRequest::Replan)], 60);
    assert_eq!(c.first().map(|(t, _)| *t), Some(21));
}

/// The specials fixture with a PD weapon on `fx_cloaker` (as the AI-04 tests have it).
fn pd_content() -> sta_content::ContentDb {
    use sta_content::{ContentDb, DefRef, Hardpoint};
    let base = sta_sim::specials::fixture::db();
    let mut features = base.features().clone();
    features.pd_energy = true;
    let mut b = ContentDb::builder().profile(base.profile()).features(features);
    for mut w in base.weapons().cloned() {
        if w.odf == "fx_pd" {
            w.energy_cost = Fixed::from_int(20);
        }
        b = b.weapon(w);
    }
    for mut u in base.units().cloned() {
        if u.odf == "fx_cloaker" {
            u.hardpoints[0] = Hardpoint { weapon: DefRef::new("fx_pd"), node: "hp01".into(), arc: None };
        }
        b = b.unit(u);
    }
    b.build().unwrap()
}

#[test]
fn a_loaded_but_disabled_seat_still_switches_point_defence_on_when_attacked() {
    use sta_sim::command::Order;
    let seat = |id: u8| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let s = GameSetup {
        seed: 9,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::new(pd_content()),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    };
    let db = Arc::clone(&s.content);
    let hub = MissionAiHub::new(library());
    let mut ai = hub.controller(&s, P0);
    let mut sim = Sim::from_setup(&s);
    let v = |x: i32, z: i32| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) };
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let ship = sim.spawn_def(db.key("fx_cloaker").unwrap(), P0, v(2000, 2800), ahead).unwrap();
    let boat = sim.spawn_def(db.key("fx_cruiser").unwrap(), P1, v(2000, 2000), ahead).unwrap();
    hub.submit_requests([load("build.aip"), AiRequest::Disable(P0)]);
    assert!(hub.is_ai(P0) && !hub.is_enabled(P0));
    let (mut events, mut mine) = (Vec::<SimEvent>::new(), Vec::new());
    for t in 0..120u64 {
        let view = sim.view();
        let mut out = Vec::new();
        ai.think(&view, &events, &mut out);
        mine.extend(out.iter().filter(|c| c.player == P0).cloned());
        if t == 0 {
            out.push(Command { player: PlayerId::BENCH, seq: 9, kind: CommandKind::Edit(Edit::Engines(ship, false)) });
            out.push(Command { player: P1, seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![boat], target: ship }) });
        }
        events = sim.step(&out).events;
    }
    let specials = mine.iter().filter(|c| matches!(&c.kind, CommandKind::Order(Order::Special { units, .. }) if units == &[ship])).count();
    assert!(specials >= 1, "the unit-level AI of a disabled seat still defends itself: {mine:?}");
    assert!(
        mine.iter().all(|c| matches!(&c.kind, CommandKind::Order(Order::Special { .. }))),
        "and nothing else (no build, no wave, no mining): {mine:?}"
    );
}

/// #1634: a mission seat with a loaded AIP waits until its minimum wave has gathered at the rally
/// point and then sends it out together. A warship still far from the rally point (fresh from an
/// outlying yard, as a mission's spread-out base has them) does not count toward the wave and is
/// not sent at the enemy on its own. Under STA64's own rules and the Roots profile alike.
#[test]
fn a_mission_seat_sends_its_wave_together_once_it_has_gathered() {
    use sta_content::{ContentDb, Profile};
    use sta_core::EntityId;
    use sta_sim::command::Order;
    let files = [("AI/AIPs/wave.aip", "int min_attack_force = 3;\nint max_attack_force = 3;\nint min_defense_force = 0;\n")];
    let names: Vec<String> = files.iter().map(|(n, _)| (*n).to_owned()).collect();
    let v = |x: i32, z: i32| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) };
    // Seat 0 starts at x = -4000, the enemy at x = 4000; the rally point lies 900 toward the
    // enemy (the skirmish AI's rule), and a wave leaves for the enemy's side (x > 0).
    let rally = (-3100.0f32, 0.0f32);
    for profile in [Profile::Native, Profile::Fo4] {
        let fake = sta_content::fake::db();
        let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for u in fake.units() {
            b = b.unit(u.clone());
        }
        let mut s = setup();
        s.content = Arc::new(b.build().unwrap());
        let db = Arc::clone(&s.content);
        let library = AipLibrary::load(&names, &mut |n| files.iter().find(|(f, _)| *f == n).map(|(_, t)| (*t).to_owned()));
        let hub = MissionAiHub::new(library);
        let mut ai = hub.controller(&s, P0);
        let mut sim = Sim::from_setup(&s);
        let ahead = (Fixed::ONE, Fixed::ZERO);
        let key = |odf: &str| db.key(odf).unwrap();
        sim.spawn_def(key("fx_station"), P0, v(-4000, 0), ahead).unwrap();
        sim.spawn_def(key("fx_station"), PlayerId(1), v(4000, 0), ahead).unwrap();
        let ships = [v(-3150, 60), v(-3050, -60), v(-3100, 2600)].map(|p| sim.spawn_def(key("fx_cruiser"), P0, p, ahead).unwrap());
        hub.submit_requests([load("wave.aip")]);
        let mut events = Vec::<SimEvent>::new();
        // Tick and position of each ship when it was first sent at the enemy.
        let mut sent: BTreeMap<EntityId, (u64, Vec3)> = BTreeMap::new();
        for t in 0..3600u64 {
            let view = sim.view();
            let mut out = Vec::new();
            ai.think(&view, &events, &mut out);
            for c in &out {
                let units = match &c.kind {
                    CommandKind::Order(Order::Attack { units, .. }) => units,
                    CommandKind::Order(Order::Move { units, to, .. }) if to.x > Fixed::ZERO => units,
                    _ => continue,
                };
                for id in units {
                    let pos = view.units.iter().find(|u| u.id == *id).map(|u| u.pos).unwrap();
                    sent.entry(*id).or_insert((t, pos));
                }
            }
            events = sim.step(&out).events;
            if ships.iter().all(|id| sent.contains_key(id)) {
                break;
            }
        }
        assert!(ships.iter().all(|id| sent.contains_key(id)), "{profile:?}: the wave of three never went out: {sent:?}");
        let ticks: std::collections::BTreeSet<u64> = ships.iter().map(|id| sent[id].0).collect();
        assert_eq!(ticks.len(), 1, "{profile:?}: the three leave in the same think, not one by one: {sent:?}");
        for id in ships {
            let p = sent[&id].1;
            let d = (p.x.to_f32() - rally.0).hypot(p.z.to_f32() - rally.1);
            assert!(d <= 800.0, "{profile:?}: {id:?} was sent at the enemy {d} from the rally point");
        }
    }
}

/// Mission saves keep the script's AI requests in the controller trace, postcard-encoded, where a
/// variant is its index: new variants go last and existing ones never move.
#[test]
fn ai_request_tags_are_pinned_for_saved_traces() {
    let tags: Vec<u8> = [
        AiRequest::Load(P0, String::new()),
        AiRequest::Enable(P0),
        AiRequest::Disable(P0),
        AiRequest::EnableAll,
        AiRequest::DisableAll,
        AiRequest::SetAi(P0, true),
        AiRequest::Replan,
        AiRequest::DistressRange(P0, Fixed::ONE),
        AiRequest::SeatAi(P0, false),
    ]
    .iter()
    .map(|r| postcard::to_allocvec(r).unwrap()[0])
    .collect();
    assert_eq!(tags, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
    let back: AiRequest = postcard::from_bytes(&postcard::to_allocvec(&AiRequest::SeatAi(P1, true)).unwrap()).unwrap();
    assert_eq!(back, AiRequest::SeatAi(P1, true));
}

/// The fixture's content under `profile` (the fake content, with its base plan if `base` sets one).
fn content_as(profile: sta_content::Profile, base: Option<&str>) -> GameSetup {
    let mut setup = setup();
    let mut db = sta_content::ContentDb::builder().profile(profile);
    for def in setup.content.units() { db = db.unit(def.clone()); }
    for def in setup.content.weapons() { db = db.weapon(def.clone()); }
    let mut db = db.build().unwrap();
    if let Some(text) = base {
        db = db.with_base_plan(sta_content::Aip::parse("base.aip", text).0);
    }
    setup.content = Arc::new(db);
    setup
}

/// The tech switches a seat's computer player sent, in order.
fn tech_switches(out: &[Command]) -> Vec<bool> {
    out.iter().filter_map(|c| match c.kind { CommandKind::PlanSkipsTech(skips) => Some(skips), _ => None }).collect()
}

/// Armada II family: a mission seat's computer player tells the sim whether its current plan
/// skips the tech test, from its base plan on, after each plan the script loads, and
/// no when the script switches the computer player off (yes again when switched back on, with
/// the plan it had). Only on a change; no other game sends it.
#[test]
fn a_mission_seat_reports_its_current_plans_tech_switch() {
    let files = [
        ("AI/AIPs/check.aip", "int checkTechnologyAvailable = 1;\n"),
        ("AI/AIPs/skip.aip", "int checkTechnologyAvailable = 0;\n"),
        ("AI/AIPs/silent.aip", "int min_attack_force = 4;\n"),
    ];
    let names: Vec<String> = files.iter().map(|(n, _)| (*n).to_owned()).collect();
    let library = || AipLibrary::load(&names, &mut |n| files.iter().find(|(f, _)| *f == n).map(|(_, t)| (*t).to_owned()));
    let steps = [
        vec![],
        vec![load("check.aip")],
        // A file without the key keeps the value.
        vec![load("silent.aip")],
        vec![load("skip.aip")],
        vec![AiRequest::Disable(P0)],
        vec![AiRequest::SeatAi(P0, false)],
        vec![AiRequest::SeatAi(P0, true)],
        vec![load("check.aip")],
    ];
    let run = |profile, base| {
        let setup = content_as(profile, base);
        let hub = MissionAiHub::new(library());
        let mut ai = hub.controller(&setup, P0);
        let sim = world(&setup);
        steps.iter().map(|requests| {
            hub.submit_requests(requests.iter().cloned());
            let mut out = Vec::new();
            ai.think(&sim.view(), &[], &mut out);
            tech_switches(&out)
        }).collect::<Vec<_>>()
    };
    use sta_content::Profile;
    // No base plan: the plan starts at 0, so the seat skips from the start. A disabled strategy
    // still skips; a seat that is no computer player does not.
    let none: Vec<bool> = vec![];
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(run(profile, None), [vec![true], vec![false], none.clone(), vec![true], none.clone(), vec![false], vec![true], vec![false]], "{profile:?}");
    }
    // A base plan that checks: nothing to report until a plan skips.
    let checking = Some("int checkTechnologyAvailable = 1;\n");
    assert_eq!(run(Profile::FleetOps4, checking)[..4], [none.clone(), none.clone(), none.clone(), vec![true]]);
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert!(run(profile, None).iter().all(Vec::is_empty), "{profile:?}");
    }
}

/// Armada II family: a mission seat tells the sim what its plan asks of each resource as a skirmish seat does, from the
/// first plan the script loads.
#[test]
fn a_mission_seat_sends_what_its_plan_asks_of_each_resource() {
    use sta_content::Profile;
    let asked = |profile, tick, requests: Vec<AiRequest>| {
        let setup = content_as(profile, None);
        let hub = MissionAiHub::new(library());
        let mut ai = hub.controller(&setup, P0);
        hub.submit_requests(requests);
        let mut view = (*world(&setup).view()).clone();
        view.tick = tick;
        let mut out = Vec::new();
        ai.think(&view, &[], &mut out);
        out.iter().find_map(|c| match c.kind { CommandKind::ResourcePlan(plan) => Some(plan.costs[0]), _ => None })
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(asked(profile, 15, vec![]), None, "{profile:?}: no plan yet");
        // Two freighters of 400 each.
        assert_eq!(asked(profile, 15, vec![load("build.aip")]), Some(Fixed::from_int(800)), "{profile:?}");
        // A strategy reset starts the cycle again; nobody plans at once.
        assert_eq!(asked(profile, 16, vec![load("build.aip"), AiRequest::Replan]), None, "{profile:?}");
    }
    assert_eq!(asked(Profile::Sta1Classic, 15, vec![load("build.aip"), AiRequest::Replan]), None);
}
