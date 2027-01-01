//! Rule-condition queries (LUA-10) against fake content, a real sim and the
//! runtime's event path. Asset-free; not stock-mission tests.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, fake};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::WorldView;
use sta_sim::{Sim, SimEvent, WorldSource};

use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;

struct Scene {
    sim: Sim,
    view: WorldView,
    db: Arc<ContentDb>,
    /// Cruiser of player 0, cruiser of player 1, player-0 station, far player-1 frigate.
    ids: [EntityId; 4],
}

fn scene() -> Scene {
    // The fake station carries the native `is_starbase` flag.
    let fake_db = fake::db();
    let mut builder = ContentDb::builder().profile(fake_db.profile()).features(fake_db.features().clone());
    for unit in fake_db.units() {
        let mut unit = unit.clone();
        unit.is_starbase |= unit.odf == "fx_station";
        builder = builder.unit(unit);
    }
    // A map fixture outside the engine's Craft class tree.
    builder = builder.unit(sta_content::UnitDef::new("fx_backdrop", "background_obj"));
    for weapon in fake_db.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let db = Arc::new(builder.build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let spawn = |seq, odf: &str, player, x: f32| Command {
        player: PlayerId::SCRIPT,
        seq,
        kind: CommandKind::Edit(Edit::Spawn {
            odf: db.key(odf).expect("fake odf"),
            player: PlayerId(player),
            pos: Vec3::from_f32([x, 0.0, 0.0]),
            heading: (Fixed::ZERO, Fixed::ONE),
        }),
    };
    let out = sim.step(&[
        spawn(1, "fx_cruiser", 0, 0.0),
        spawn(2, "fx_cruiser", 1, 100.0),
        spawn(3, "fx_station", 0, 300.0),
        spawn(4, "fx_frigate", 1, 5000.0),
    ]);
    let at = |x: f32| out.view.units.iter().find(|u| u.pos == Vec3::from_f32([x, 0.0, 0.0])).unwrap().id;
    Scene { ids: [at(0.0), at(100.0), at(300.0), at(5000.0)], view: (*out.view).clone(), db, sim }
}

fn runtime(s: &Scene) -> MissionRuntime {
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some(s.view.clone()), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("cond.lua", "", 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt.eval::<()>(&format!("a, b, s, far = {}, {}, {}, {}", s.ids[0].0, s.ids[1].0, s.ids[2].0, s.ids[3].0)).unwrap();
    rt
}

fn eval<T: crate::runtime::EvalResult>(rt: &MissionRuntime, chunk: &str) -> T {
    rt.eval(chunk).unwrap_or_else(|e| panic!("{chunk}: {e}"))
}

#[test]
fn counts_follow_team_odf_radius_and_visibility() {
    let s = scene();
    let rt = runtime(&s);
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnits(-1, nil)"), 4);
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnits(0, 0)"), 2, "0 is the null pointer");
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnits(1, 'fx_cruiser')"), 1);
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnits(1, 'FX_CRUISER.ODF')"), 1);
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnitsNearObject(a, 150, -1, nil)"), 1);
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnitsNearObject(a, 400, 0, nil)"), 1, "the centre is not counted");
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnitsNearObject(a, 99999, 1, 0)"), 2);
    assert!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 1, false, nil)") <= 2);
    assert!(eval::<i64>(&rt, "return A2.CountVisibleUnitsNearObject(a, 99999, -1, true, nil)") <= 3);
    assert_eq!(eval::<i64>(&rt, "return A2.CountStations(0)"), 1);
    assert_eq!(eval::<i64>(&rt, "return A2.CountStations(1)"), 0);
    assert!(rt.unsupported().is_empty());
    // Strict arguments.
    for bad in [
        "A2.CountUnits(0)",
        "A2.CountUnits(0.5, nil)",
        "A2.CountUnits(300, nil)",
        "A2.CountUnits(0, true)",
        "A2.CountVisibleUnits(0, 1, 1, nil)",
    ] {
        assert!(rt.eval::<i64>(&format!("return {bad}")).is_err(), "{bad}");
    }
}

#[test]
fn counts_around_no_live_object_are_zero() {
    let rt = runtime(&scene());
    for dead in ["0", "999999"] {
        assert_eq!(eval::<i64>(&rt, &format!("return A2.CountUnitsNearObject({dead}, 99999, -1, nil)")), 0);
        assert_eq!(eval::<i64>(&rt, &format!("return A2.CountVisibleUnitsNearObject({dead}, 99999, -1, true, nil)")), 0);
    }
    assert!(rt.unsupported().is_empty());
}

#[test]
fn resources_time_crew_and_exploding_read_the_view() {
    let mut s = scene();
    let out = s.sim.step(&[Command {
        player: PlayerId::SCRIPT,
        seq: 5,
        kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), 0, Fixed::from_int(321))),
    }]);
    s.view = (*out.view).clone();
    let rt = runtime(&s);
    assert_eq!(eval::<i64>(&rt, "return A2.GetDilithium(0)"), 321);
    assert_eq!(eval::<i64>(&rt, "return A2.GetLatinum(1)"), 0);
    assert_eq!(eval::<i64>(&rt, "return A2.GetMetal(1)"), 0);
    assert!(rt.eval::<i64>("return A2.GetMetal(-1)").is_err());
    let now: f64 = eval(&rt, "return A2.GetTime()");
    assert!(now > 0.0);
    assert!(eval::<bool>(&rt, &format!("return A2.HasTimeElapsed({})", now - 0.01)));
    assert!(!eval::<bool>(&rt, &format!("return A2.HasTimeElapsed({})", now + 100.0)));
    assert!(!eval::<bool>(&rt, "return A2.IsExploding(a)"));
    assert!(!eval::<bool>(&rt, "return A2.IsExploding(123456)"), "a missing object is not exploding");
}

#[test]
fn under_attack_reads_the_sims_last_enemy_hit_strictly_and_is_false_for_a_dead_handle() {
    let s = scene();
    let mut rt = runtime(&s);
    assert!(!eval::<bool>(&rt, "return A2.UnderAttack(a, 1.0)"));
    let hz = sta_core::TICK_HZ as u64;
    let mut view = s.view.clone();
    let mut out = Vec::new();
    view.attrs.enemy_hit = vec![(s.ids[0], 100)];
    view.tick = 100 + hz - 1;
    rt.think(&view, &[], &mut out);
    assert!(eval::<bool>(&rt, "return A2.UnderAttack(a, 1.0)"));
    assert!(!eval::<bool>(&rt, "return A2.UnderAttack(b, 9.0)"), "another object was not hit");
    view.tick = 100 + hz;
    rt.think(&view, &[], &mut out);
    assert!(!eval::<bool>(&rt, "return A2.UnderAttack(a, 1.0)"), "exactly the window is not inside it (strict)");
    assert!(eval::<bool>(&rt, "return A2.UnderAttack(a, 9.0)"));
    // Hit events alone no longer count: the sim's stamp (enemy hits only) is the source.
    view.attrs.enemy_hit.clear();
    let hit = SimEvent::Hit { target: s.ids[0], by: s.ids[1], weapon: sta_content::ContentKey::NONE, facing: 0, shield: Fixed::ZERO, hull: Fixed::from_int(5), at: Vec3::ZERO };
    rt.think(&view, &[hit], &mut out);
    assert!(!eval::<bool>(&rt, "return A2.UnderAttack(a, 9.0)"));
    assert!(!eval::<bool>(&rt, "return A2.UnderAttack(123456, 1.0)"), "a handle that is gone is false");
}

#[test]
fn playback_state_follows_media_calls_and_client_reports() {
    let s = scene();
    let rt = runtime(&s);
    assert!(!eval::<bool>(&rt, "return A2.IsMoviePlaying()"));
    assert!(eval::<bool>(&rt, "return A2.IsAudioMessageDone(77)"), "an id never started is done");
    eval::<()>(&rt, "id = Media:playSound('x.ogg'); Media:playMovie('m.bik')");
    assert!(eval::<bool>(&rt, "return A2.IsMoviePlaying()"));
    assert!(!eval::<bool>(&rt, "return A2.IsAudioMessageDone(id)"));
    eval::<()>(&rt, "A2.AudioMessageDone(id); A2.MovieDone()");
    assert!(eval::<bool>(&rt, "return A2.IsAudioMessageDone(id)"));
    assert!(!eval::<bool>(&rt, "return A2.IsMoviePlaying()"));
    eval::<()>(&rt, "id = Media:playSound('y.ogg'); Media:playMovie('m.bik')");
    eval::<()>(&rt, "Media:stopSounds(); Media:stopMovie()");
    assert!(eval::<bool>(&rt, "return A2.IsAudioMessageDone(id)") && !eval::<bool>(&rt, "return A2.IsMoviePlaying()"));
}

#[test]
fn path_distance_reads_host_paths_and_reports_a_missing_one() {
    let s = scene();
    let rt = runtime(&s);
    // The map lacks the path: the engine's lookup is null and the answer is the far constant (LUA-36).
    assert_eq!(eval::<f64>(&rt, "return A2.GetDistance(a, 'P', 0)"), crate::api::ABSENT_DISTANCE);
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    eval::<()>(&rt, "A2.paths.P = { {x=30,y=0,z=0}, {x=0,y=0,z=40} }");
    assert_eq!(eval::<f64>(&rt, "return A2.GetDistance(a, 'P', 0)"), 30.0);
    assert_eq!(eval::<f64>(&rt, "return A2.GetDistance(a, 'P', 1)"), 40.0);
    assert_eq!(eval::<f64>(&rt, "return A2.GetDistance(a, 'P', 2)"), 40.0, "the index is clamped (LUA-36)");
    assert_eq!(eval::<f64>(&rt, "return A2.GetDistance(a, b)"), 100.0, "the two-object overload is unchanged");
}

#[test]
fn calls_without_data_raise_and_are_counted_never_guessed() {
    let s = scene();
    let rt = runtime(&s);
    let error = rt.eval::<bool>("return A2.IsShipAliveAndOffMap(a)")
        .expect_err("the off-map condition should raise").to_string();
    assert!(error.contains("A2.IsShipAliveAndOffMap"), "{error}");
    let counted = rt.unsupported();
    assert_eq!(counted.len(), 1, "{counted:?}");
    assert!(counted.iter().all(|(_, n)| *n == 1));
}

#[test]
fn is_compromised_is_lost_to_the_expected_team() {
    let mut s = scene();
    let rt = runtime(&s);
    // The object belongs to the team named: not compromised. Any other
    // team, or an object that is gone: compromised (LUA-12).
    assert!(!eval::<bool>(&rt, "return A2.IsCompromised(a, 0)"));
    assert!(eval::<bool>(&rt, "return A2.IsCompromised(a, 1)"));
    assert!(!eval::<bool>(&rt, "return A2.IsCompromised(b, 1)"));
    assert!(!eval::<bool>(&rt, "return A2.IsCompromised(s, 0)"), "a station counts as a craft");
    assert!(eval::<bool>(&rt, "return A2.IsCompromised(123456, 0)"));
    assert!(rt.eval::<bool>("return A2.IsCompromised(a)").is_err());
    assert!(rt.unsupported().is_empty());
    // Crew under one with a positive maximum is the derelict state.
    let id = s.ids[0];
    s.view.units.iter_mut().find(|u| u.id == id).unwrap().crew = Some([Fixed::ZERO, Fixed::from_int(10)]);
    let rt = runtime(&s);
    assert!(eval::<bool>(&rt, "return A2.IsCompromised(a, 0)"));
    s.view.units.iter_mut().find(|u| u.id == id).unwrap().crew = Some([Fixed::from_int(3), Fixed::from_int(10)]);
    assert!(!eval::<bool>(&runtime(&s), "return A2.IsCompromised(a, 0)"));
}

/// A temporary takeover keeps the owner it took the unit from as the true team: the unit is not
/// compromised for that team, and `GetRealTeam` answers it (read from the executable, static).
#[test]
fn a_temporary_takeover_keeps_the_true_team() {
    let mut s = scene();
    let a = s.ids[0];
    let original = s.view.unit(a).unwrap().owner;
    let taker = s.view.unit(s.ids[1]).unwrap().owner;
    assert_ne!(original, taker);
    s.view.units.iter_mut().find(|u| u.id == a).unwrap().owner = taker;
    s.view.real_owners = vec![(a, original)];
    let rt = runtime(&s);
    assert!(!eval::<bool>(&rt, "return A2.IsCompromised(a, 0)"), "still the original team's");
    assert!(eval::<bool>(&rt, "return A2.IsCompromised(a, 1)"), "not the taker's");
    assert_eq!(eval::<i64>(&rt, "return A2.GetRealTeam(a)"), 0);
}

#[test]
fn is_compromised_under_armada_teams_dying_crew_none_and_fixtures() {
    let mut s = scene();
    let mk = |s: &Scene| {
        let cfg = MissionConfig {
            content: Some(s.db.clone()),
            view: Some(s.view.clone()),
            player_numbering: crate::api::PlayerNumbering::ArmadaTeams,
            ..MissionConfig::default()
        };
        let rt = MissionRuntime::from_source_with("cond.lua", "", 3, cfg);
        rt.eval::<()>(&format!("a, b = {}, {}", s.ids[0].0, s.ids[1].0)).unwrap();
        rt
    };
    // Slot 0 is team 1 for converted missions.
    let rt = mk(&s);
    assert!(!eval::<bool>(&rt, "return A2.IsCompromised(a, 1)"));
    assert!(eval::<bool>(&rt, "return A2.IsCompromised(a, 0)"));
    assert!(!eval::<bool>(&rt, "return A2.IsCompromised(b, 2)"));
    // Crew unknown, or a zero maximum, is not a derelict; a dying unit is lost.
    let id = s.ids[0];
    s.view.units.iter_mut().find(|u| u.id == id).unwrap().crew = None;
    assert!(!eval::<bool>(&mk(&s), "return A2.IsCompromised(a, 1)"));
    s.view.units.iter_mut().find(|u| u.id == id).unwrap().crew = Some([Fixed::ZERO, Fixed::ZERO]);
    assert!(!eval::<bool>(&mk(&s), "return A2.IsCompromised(a, 1)"));
    let u = s.view.units.iter_mut().find(|u| u.id == id).unwrap();
    u.flags = u.flags.with(sta_sim::view::UnitFlags::DYING, true);
    assert!(eval::<bool>(&mk(&s), "return A2.IsCompromised(a, 1)"));
}

/// Script reads of sight leave another team's unit out in the tick after it first appears
/// (the sensors have not scanned it); the viewer's own seat and its mutual confirmed allies
/// count at once, and a unit that leaves sight and returns is counted at once.
#[test]
fn visible_counts_skip_the_unit_that_just_appeared() {
    let mut s = scene();
    let mut rt = runtime(&s);
    let mut out = Vec::new();
    // The world the mission starts in is seen as it stands (the cruiser at 100 is in range).
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 1, false, nil)"), 1);
    rt.think(&s.view, &[], &mut out);
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 1, false, nil)"), 1, "already there");
    let spawn = |seq, player, x: f32| Command {
        player: PlayerId::SCRIPT,
        seq,
        kind: CommandKind::Edit(Edit::Spawn {
            odf: s.db.key("fx_cruiser").expect("fake odf"),
            player: PlayerId(player),
            pos: Vec3::from_f32([x, 0.0, 0.0]),
            heading: (Fixed::ZERO, Fixed::ONE),
        }),
    };
    let step = s.sim.step(&[spawn(10, 1, 150.0), spawn(11, 0, 60.0)]);
    rt.think(&step.view, &step.events, &mut out);
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 1, false, nil)"), 1, "new in range, not scanned yet");
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 0, false, nil)"), 3, "own units count at once");
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnitsNearObject(a, 99999, 1, true, nil)"), 1);
    // The other sight reads agree in the same tick.
    let fresh_enemy = step.view.units.iter().find(|u| u.owner == PlayerId(1) && u.pos == Vec3::from_f32([150.0, 0.0, 0.0])).unwrap().id;
    assert!(!eval::<bool>(&rt, &format!("return A2.IsVisibleToTeam({}, 0)", fresh_enemy.0)));
    assert!(eval::<bool>(&rt, &format!("return A2.IsVisibleToTeam({}, 1)", fresh_enemy.0)), "its own seat");
    let step = s.sim.step(&[]);
    rt.think(&step.view, &step.events, &mut out);
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 1, false, nil)"), 2, "one tick later");
    assert!(eval::<bool>(&rt, &format!("return A2.IsVisibleToTeam({}, 0)", fresh_enemy.0)));

    // A unit that left sight and comes back is counted at once: it is no longer new.
    let mut hidden = (*step.view).clone();
    for (p, seen) in &mut hidden.scanned {
        if *p == PlayerId(0) {
            seen.retain(|id| *id != fresh_enemy);
        }
    }
    rt.think(&hidden, &[], &mut out);
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 1, false, nil)"), 1, "out of sight");
    rt.think(&step.view, &[], &mut out);
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 1, false, nil)"), 2, "back in sight at once");
}

/// A confirmed ally's sight is not the viewer's: the script sight reads answer from the viewing
/// team's own scan (read from the executable, static), while the sim shares the allies' sight.
#[test]
fn an_allys_sight_does_not_count_for_a_script_sight_read() {
    let mut s = scene();
    let mut rt = runtime(&s);
    let mut out = Vec::new();
    rt.think(&s.view, &[], &mut out);
    rt.eval::<()>("A2.SetRelation(0, 1, 2); A2.SetRelation(1, 0, 2)").unwrap();
    let relations = rt.take_commands();
    let step = s.sim.step(&relations);
    rt.think(&step.view, &step.events, &mut out);
    let far = s.ids[3];
    assert!(step.view.visible_to(PlayerId(0)).iter().any(|u| u.id == far), "the allied view holds it");
    assert!(!eval::<bool>(&rt, "return A2.IsVisibleToTeam(far, 0)"));
    assert!(eval::<bool>(&rt, "return A2.IsVisibleToTeam(far, 1)"), "its own team");
    let entity = |player: u8| format!("for _, e in ipairs(EntityFinder():find()) do if e.id == far then return e:canPlayerSee({player}) end end");
    assert!(!eval::<bool>(&rt, &entity(0)), "the entity method reads the same scan");
    assert!(eval::<bool>(&rt, &entity(1)));
    // Team 1's other cruiser is next to team 0's, the far frigate is out of every team-0 range.
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 1, false, nil)"), 1);
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnitsNearObject(a, 99999, 1, true, nil)"), 1);
    let nearest = "return A2.GetNearestObjectNearPosition(Vector(5000, 0, 0), -1, -1, nil, 0, false, 0)";
    assert_ne!(eval::<i64>(&rt, nearest), i64::from(far.0));
    // A team-0 unit within sensor range of it: now its own scan holds it.
    let step = s.sim.step(&[Command {
        player: PlayerId::SCRIPT,
        seq: 20,
        kind: CommandKind::Edit(Edit::Spawn {
            odf: s.db.key("fx_cruiser").expect("fake odf"),
            player: PlayerId(0),
            pos: Vec3::from_f32([4900.0, 0.0, 0.0]),
            heading: (Fixed::ZERO, Fixed::ONE),
        }),
    }]);
    rt.think(&step.view, &step.events, &mut out);
    assert!(eval::<bool>(&rt, "return A2.IsVisibleToTeam(far, 0)"));
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 1, false, nil)"), 2);
    assert_eq!(eval::<i64>(&rt, nearest), i64::from(far.0));
}

#[test]
fn is_ship_alive_and_off_map_reads_the_map_bounds_the_host_passes() {
    let s = scene();
    let b = |v: f32| Vec3::from_f32([v, -v, v]);
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some(s.view.clone()), map_bounds: Some((b(-1000.0), b(1000.0))), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("cond.lua", "", 3, cfg);
    rt.eval::<()>(&format!("a, s, far = {}, {}, {}", s.ids[0].0, s.ids[2].0, s.ids[3].0)).unwrap();
    assert!(!eval::<bool>(&rt, "return A2.IsShipAliveAndOffMap(a)"), "a craft inside the map");
    assert!(eval::<bool>(&rt, "return A2.IsShipAliveAndOffMap(far)"), "a craft at x 5000, outside");
    assert!(!eval::<bool>(&rt, "return A2.IsShipAliveAndOffMap(999999)"), "no such object");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    // The map's west edge through the craft at x 0: on the edge is off the map.
    let edge = (Vec3::from_f32([0.0, -1000.0, -1000.0]), Vec3::from_f32([1000.0, 1000.0, 1000.0]));
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some(s.view.clone()), map_bounds: Some(edge), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("cond.lua", "", 3, cfg);
    assert!(eval::<bool>(&rt, &format!("return A2.IsShipAliveAndOffMap({})", s.ids[0].0)), "strictly inside only");
}

/// The engine's guard asks for a live object only, not for a ship.
#[test]
fn is_ship_alive_and_off_map_answers_for_a_station_too() {
    let s = scene();
    let station = s.view.unit(s.ids[2]).expect("the station").pos;
    for (west, want) in [(station.x, true), (station.x - Fixed::ONE, false)] {
        let bounds = (Vec3 { x: west, ..Vec3::from_f32([0.0, -9000.0, -9000.0]) }, Vec3::from_f32([9000.0; 3]));
        let cfg = MissionConfig { content: Some(s.db.clone()), view: Some(s.view.clone()), map_bounds: Some(bounds), ..MissionConfig::default() };
        let rt = MissionRuntime::from_source_with("cond.lua", "", 3, cfg);
        assert_eq!(eval::<bool>(&rt, &format!("return A2.IsShipAliveAndOffMap({})", s.ids[2].0)), want);
    }
}

#[test]
fn count_capital_ships_counts_ship_types_a_to_d_and_f() {
    let s = scene();
    let rt = runtime(&s);
    // The fake content has no `shipType`: no capital ships.
    assert_eq!(eval::<i64>(&rt, "return A2.CountCapitalShips(0)"), 0);
    let fake_db = fake::db();
    for (ty, want) in [("A", 1), ("c", 1), ("F", 1), ("E", 0), ("X", 0)] {
        let mut b = ContentDb::builder().profile(fake_db.profile()).features(fake_db.features().clone());
        for u in s.db.units() {
            let mut u = u.clone();
            if u.odf == "fx_cruiser" || u.odf == "fx_station" {
                u.stats.ship_type = Some(ty.to_ascii_lowercase());
            }
            b = b.unit(u);
        }
        for w in s.db.weapons() {
            b = b.weapon(w.clone());
        }
        let cfg = MissionConfig { content: Some(Arc::new(b.build().unwrap())), view: Some(s.view.clone()), ..MissionConfig::default() };
        let rt = MissionRuntime::from_source_with("cond.lua", "", 3, cfg);
        // Player 0 has one cruiser and one station: only the craft counts.
        assert_eq!(eval::<i64>(&rt, "return A2.CountCapitalShips(0)"), want, "shipType {ty}");
    }
}

/// A building under construction is not yet an object of its ODF: the named counts report it only
/// once the build is complete (stated by a player; stock A2 read from the executable, static).
#[test]
fn a_building_under_construction_is_not_counted_by_name_until_complete() {
    let mut s = scene();
    let station = s.ids[2];
    let set = |s: &mut Scene, p: Option<Fixed>| s.view.units.iter_mut().find(|u| u.id == station).unwrap().progress = p;

    set(&mut s, Some(Fixed::from_int(1) / Fixed::from_int(2)));
    let rt = runtime(&s);
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnits(0, 'fx_station')"), 0);
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnitsNearObject(a, 400, 0, 'fx_station')"), 0);
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnitsNearObject(a, 99999, 0, true, 'fx_station')"), 0);
    assert_eq!(eval::<i64>(&rt, "return A2.CountStations(0)"), 0);
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnits(0, nil)"), 2, "a search with no ODF still sees the object");
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnits(1, 'fx_cruiser')"), 1, "finished units are unchanged");

    set(&mut s, None);
    let rt = runtime(&s);
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnits(0, 'fx_station')"), 1);
    assert_eq!(eval::<i64>(&rt, "return A2.CountUnitsNearObject(a, 400, 0, 'fx_station')"), 1);
    assert_eq!(eval::<i64>(&rt, "return A2.CountStations(0)"), 1);
}

// Query fidelity (#2028). Every rule below is read from the Armada II executable, static.

fn with_unit(s: &mut Scene, i: usize, f: impl FnOnce(&mut sta_sim::view::UnitView)) {
    let id = s.ids[i];
    f(s.view.units.iter_mut().find(|u| u.id == id).unwrap());
}

fn derelict(u: &mut sta_sim::view::UnitView) {
    u.crew = Some([Fixed::ZERO, Fixed::from_int(10)]);
}

#[test]
fn has_time_elapsed_is_strictly_past_the_time() {
    let rt = runtime(&scene());
    let now: f64 = eval(&rt, "return A2.GetTime()");
    assert!(!eval::<bool>(&rt, &format!("return A2.HasTimeElapsed({now})")), "exactly now has not elapsed");
    assert!(eval::<bool>(&rt, &format!("return A2.HasTimeElapsed({})", now / 2.0)));
}

#[test]
fn get_distance_ignores_height_in_both_forms() {
    let mut s = scene();
    with_unit(&mut s, 1, |u| u.pos = Vec3::from_f32([100.0, 50.0, 0.0]));
    let rt = runtime(&s);
    assert_eq!(eval::<f64>(&rt, "return A2.GetDistance(a, b)"), 100.0);
    eval::<()>(&rt, "A2.paths.Q = { {x=30,y=40,z=0} }");
    assert_eq!(eval::<f64>(&rt, "return A2.GetDistance(a, 'Q', 0)"), 30.0);
}

#[test]
fn count_visible_units_reads_the_real_or_perceived_team_and_skips_derelicts() {
    let mut s = scene();
    s.view.perceived_owners = vec![(s.ids[1], PlayerId(0))];
    let rt = runtime(&s);
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 1, false, nil)"), 1, "real team");
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 1, true, nil)"), 0, "it poses as team 0");
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 0, true, 'fx_cruiser')"), 2);
    s.view.perceived_owners.clear();
    with_unit(&mut s, 1, derelict);
    let rt = runtime(&s);
    assert_eq!(eval::<i64>(&rt, "return A2.CountVisibleUnits(0, 1, false, nil)"), 0, "a derelict is not counted");
}

#[test]
fn count_stations_compares_the_team_exactly_and_skips_derelicts() {
    let mut s = scene();
    let rt = runtime(&s);
    assert_eq!(eval::<i64>(&rt, "return A2.CountStations(-1)"), 0, "-1 is no team");
    assert!(eval::<bool>(&rt, "return A2.AllStationsDestroyed(-1)"));
    with_unit(&mut s, 2, derelict);
    let rt = runtime(&s);
    assert_eq!(eval::<i64>(&rt, "return A2.CountStations(0)"), 0, "a derelict station");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn nearest_object_searches_skip_derelict_craft() {
    let mut s = scene();
    with_unit(&mut s, 1, derelict);
    let rt = runtime(&s);
    let far = i64::from(s.ids[3].0);
    assert_eq!(eval::<i64>(&rt, "return A2.GetNearestObjectNearMe(a, -1, 1, nil, -1, false)"), far);
    assert_eq!(eval::<i64>(&rt, "return A2.GetNearestObjectNearPosition(Vector(100, 0, 0), -1, 1, nil, -1, false, 0)"), far);
}

#[test]
fn the_craft_walk_does_not_skip_a_dying_craft() {
    let mut s = scene();
    with_unit(&mut s, 0, |u| u.flags = u.flags.with(sta_sim::view::UnitFlags::DYING, true));
    with_unit(&mut s, 1, |u| u.flags = u.flags.with(sta_sim::view::UnitFlags::DYING, true));
    let rt = runtime(&s);
    let mut ids = s.ids;
    ids.sort();
    assert_eq!(eval::<i64>(&rt, "return A2.GetFirstCraft()"), i64::from(ids[0].0));
    assert_eq!(eval::<i64>(&rt, "return A2.GetNextCraft()"), i64::from(ids[1].0));
}

/// `ExplodeNow` and `GetNearestEnemy` test the engine's craft type bit (read from the executable,
/// static): every class of the Craft tree has it, stations and the `planet` class included; a
/// background object does not.
#[test]
fn explode_now_and_nearest_enemy_take_craft_only() {
    let mut s = scene();
    let backdrop = s.db.key("fx_backdrop").expect("test backdrop");
    with_unit(&mut s, 1, |u| u.def = backdrop);
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.ExplodeNow(b)").unwrap();
    assert!(rt.take_commands().is_empty(), "a background object is not exploded");
    assert_ne!(eval::<i64>(&rt, "return A2.GetNearestEnemy(a, 10000)"), i64::from(s.ids[1].0), "a background object is no enemy craft");
    rt.eval::<()>("A2.ExplodeNow(s)").unwrap();
    assert_eq!(rt.take_commands().len(), 1, "a station is a craft");

    let mut s = scene();
    let moon = s.db.key("fx_moon").expect("fake moon");
    with_unit(&mut s, 1, |u| u.def = moon);
    let mut rt = runtime(&s);
    assert_eq!(eval::<i64>(&rt, "return A2.GetNearestEnemy(a, 10000)"), i64::from(s.ids[1].0), "a planet-class object is a craft");
    rt.eval::<()>("A2.ExplodeNow(b)").unwrap();
    assert_eq!(rt.take_commands().len(), 1, "a planet-class object is a craft");
}

#[test]
fn setters_on_a_handle_that_names_nothing_live_do_nothing() {
    let s = scene();
    let mut rt = runtime(&s);
    for call in [
        "A2.SetShieldPercent(999999, 0.5)",
        "A2.SetMaxShields(999999, 10)",
        "A2.DamageEngines(999999, 5)",
        "A2.DisableSensors(999999, true)",
        "A2.SetRealTeam(999999, 1)",
        "A2.SetForceOntoMap(999999, true)",
    ] {
        rt.eval::<()>(call).unwrap_or_else(|e| panic!("{call}: {e}"));
    }
    assert!(rt.take_commands().is_empty());
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}
