//! Distress calls of the Armada II family computer player (planner part 5), on hand-built views
//! and the fake content (made up for tests: no game data).

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, StrategicMap as Settings};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Tick};
use sta_sim::command::CommandKind;
use sta_sim::view::{PlayerView, UnitView, WarpPhase, WarpRow};

use super::*;
use crate::skirmish::plan::Plan;
use crate::skirmish::posture::Difficulty;
use crate::skirmish::{PERIOD, Params, SkirmishConfig};

const ME: PlayerId = PlayerId(0);
const FOE: PlayerId = PlayerId(1);
const STATION: u32 = 1;
const ATTACKER: u32 = 9;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

fn content(profile: Profile) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile);
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        if u.odf == "fx_station" {
            u.is_starbase = true;
        }
        b = b.unit(u);
    }
    let settings = Settings {
        threat_map_resolution: Some(2000), relaxation_coefficient: Some(Fixed::ZERO), relaxation_cycles: Some(0),
        death_map_resolution: Some(2000), empire_map_resolution: Some(2000), exploration_map_resolution: Some(2000),
        goal_map_resolution: Some(2000),
    };
    Arc::new(b.build().unwrap().with_strategic_map(settings))
}

/// A seat of `difficulty`; `skirmish` false: a mission's seat.
fn controller(db: &Arc<ContentDb>, difficulty: Difficulty, skirmish: bool) -> SkirmishController {
    let mut map = MapDef::empty();
    map.bounds = (Vec3 { x: n(-8000), y: n(-400), z: n(-8000) }, Vec3 { x: n(8000), y: n(400), z: n(8000) });
    let cfg = SkirmishConfig {
        player: ME, race: "fx".into(), content: Arc::clone(db), home: at(-3000, -3000), enemy_starts: vec![at(3000, 3000)],
        nodes: Vec::new(), map: Some(Arc::new(map)), seed: 3, params: Params::with_plan(Plan::new(None)),
    };
    let mut ai = SkirmishController::with_period(cfg, PERIOD);
    ai.instant_action = skirmish;
    ai.difficulty = difficulty;
    if skirmish { ai.enable_skirmish_distress() } else { ai.enable_campaign_distress() }
    ai
}

type Placed<'a> = (u32, PlayerId, &'a str, Vec3);

fn view(db: &ContentDb, clock: Tick, units: &[Placed]) -> WorldView {
    let unit = |&(id, owner, def, pos): &Placed| UnitView {
        id: EntityId(id), def: db.key(def).unwrap(), owner, pos, heading: (Fixed::ONE, Fixed::ZERO), speed: Fixed::ZERO,
        hull: [n(300); 2], shields: [[n(150); 2]; 4], crew: None, energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    };
    let player = |id: PlayerId, other: PlayerId| PlayerView {
        crew: None, id, team: TeamId(id.0), resources: vec![Fixed::ZERO; 4], officers: [Fixed::ZERO; 2], eliminated: false,
        relations: vec![(other, Relation::Enemy)],
    };
    let mut units: Vec<UnitView> = units.iter().map(unit).collect();
    units.sort_by_key(|u| u.id);
    WorldView {
        tick: clock,
        clock,
        units,
        players: vec![player(ME, FOE), player(FOE, ME)],
        ai_seats: vec![ME, FOE],
        ..WorldView::default()
    }
}

/// Our station at the origin, frigates 2 and 3 near it, 4 far off, and the attacker.
fn field() -> Vec<Placed<'static>> {
    vec![
        (STATION, ME, "fx_station", at(0, 0)),
        (2, ME, "fx_frigate", at(500, 0)),
        (3, ME, "fx_frigate", at(0, -1500)),
        (4, ME, "fx_frigate", at(4000, 0)),
        (ATTACKER, FOE, "fx_frigate", at(100, 100)),
    ]
}

fn hit(target: u32) -> SimEvent {
    SimEvent::Hit { target: EntityId(target), by: EntityId(ATTACKER), weapon: ContentKey::NONE, facing: 0, shield: Fixed::ONE, hull: Fixed::ZERO, at: at(0, 0) }
}

/// The ships told to attack the attacker.
fn answered(ai: &mut SkirmishController, v: &WorldView, events: &[SimEvent]) -> Vec<u32> {
    let mut out = Vec::new();
    ai.answer_distress(v, events, &mut out);
    out.into_iter().filter_map(|c| match c.kind {
        CommandKind::Order(Order::Attack { units, target }) if target == EntityId(ATTACKER) => Some(units),
        _ => None,
    }).flatten().map(|id| id.0).collect()
}

/// A hit of a weapon with `registerTargetHit = 0` makes nobody call for help.
#[test]
fn a_hit_the_target_does_not_register_calls_no_help() {
    let db = content(Profile::Fo4);
    let mut quiet = db.weapons().next().unwrap().clone();
    quiet.fleet_policy.suppress_retaliation = true;
    let weapon = db.key(&quiet.odf).unwrap();
    let mut b = ContentDb::builder().profile(Profile::Fo4);
    for w in db.weapons() { b = b.weapon(if w.odf == quiet.odf { quiet.clone() } else { w.clone() }); }
    for u in db.units() { b = b.unit(u.clone()); }
    let silent = Arc::new(b.build().unwrap());
    assert_eq!(silent.key(&quiet.odf), Some(weapon));
    let SimEvent::Hit { target, by, facing, shield, hull, at, .. } = hit(STATION) else { unreachable!() };
    let hit = SimEvent::Hit { target, by, weapon, facing, shield, hull, at };
    for (db, calls) in [(&db, true), (&silent, false)] {
        let mut ai = controller(db, Difficulty::Normal, true);
        let v = view(db, 30, &field());
        answered(&mut ai, &v, std::slice::from_ref(&hit));
        assert_eq!(ai.forced_pass, calls);
    }
}

#[test]
fn a_station_call_forces_a_pass_and_sends_the_idle_strike_forces() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Normal, true);
    let mut units = field();
    units.push((5, ME, "fx_frigate", at(600, 0)));
    let strike = ai.fleets.as_mut().unwrap().found_strike_force(&[EntityId(5)]);
    let v = view(&db, 30, &units);
    assert_eq!(answered(&mut ai, &v, &[hit(STATION)]), [2, 3], "ships in the square answer; the strike-force ship and the far ship do not");
    assert!(ai.forced_pass, "a station's call forces the next pass");
    let fleet = &ai.fleets().unwrap().fleets()[strike];
    assert_eq!(fleet.dest, Some(at(0, 0)), "the idle strike force heads for the caller, not the attacker");
    assert_eq!(fleet.strike, Some(crate::skirmish::fleets::Strike { committed: true, priority: None }));
    // The forced pass: the map pass and the planning run off the team's slot, on the next AI step.
    assert!(!crate::skirmish::strategic_map::map_pass_due(33, ai.params().plan.values().recompute_strategy_period, ME));
    assert!(ai.forced_now(33));
    let (planned, _) = ai.run_goals(&view(&db, 33, &units));
    assert!(planned);
    ai.end_ai_step(33);
    assert!(!ai.forced_pass);
    // A craft's call forces nothing.
    let mut ai = controller(&db, Difficulty::Normal, true);
    assert_eq!(answered(&mut ai, &view(&db, 30, &field()), &[hit(2)]), [2, 3]);
    assert!(!ai.forced_pass);
}

/// A blast that names no shooter (a self-destruct, a latinum load, a mine) calls no help; an artillery round's, which
/// names its shooter and no weapon, does.
#[test]
fn only_a_blast_with_a_shooter_calls_help() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        for (by, calls) in [(EntityId(ATTACKER), true), (EntityId::NONE, false)] {
            let SimEvent::Hit { target, weapon, facing, shield, hull, at, .. } = hit(STATION) else { unreachable!() };
            assert_eq!(weapon, ContentKey::NONE);
            let ring = SimEvent::Hit { target, by, weapon, facing, shield, hull, at };
            let mut ai = controller(&db, Difficulty::Normal, true);
            answered(&mut ai, &view(&db, 30, &field()), &[ring]);
            assert_eq!(ai.forced_pass, calls, "{profile:?}");
        }
    }
}

#[test]
fn easy_skirmish_seats_never_call() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Easy, true);
    assert!(answered(&mut ai, &view(&db, 30, &field()), &[hit(STATION)]).is_empty());
    assert!(!ai.forced_pass);
}

#[test]
fn calls_near_a_recent_one_wait_out_the_cooldown() {
    let db = content(Profile::Fo4);
    for (skirmish, cooldown) in [(true, SKIRMISH_COOLDOWN), (false, MISSION_COOLDOWN)] {
        let mut ai = controller(&db, Difficulty::Normal, skirmish);
        let mut units = field();
        // A second station one distress cell from the first: inside the block the first call writes.
        units.push((5, ME, "fx_station", at(0, -1500)));
        // A second station off the map.
        units.push((6, ME, "fx_station", at(9000, 0)));
        let call = |ai: &mut SkirmishController, clock: Tick, caller: u32| {
            ai.forced_pass = false;
            ai.answer_distress(&view(&db, clock, &units), &[hit(caller)], &mut Vec::new());
            ai.forced_pass
        };
        assert!(call(&mut ai, 30, STATION));
        assert!(!call(&mut ai, 30 + cooldown, 5), "skirmish {skirmish}");
        assert!(call(&mut ai, 31 + cooldown, 5), "skirmish {skirmish}");
        // A call from off the map never goes out.
        assert!(!call(&mut ai, 10 * cooldown, 6), "skirmish {skirmish}");
    }
}

#[test]
fn in_a_mission_the_ships_goal_kind_decides_who_answers() {
    let db = content(Profile::Sta2Classic);
    let mut units = field();
    let kinds = [(5, GoalKind::Defend), (6, GoalKind::Resource), (7, GoalKind::Attack), (8, GoalKind::AttackBase),
        (10, GoalKind::Escort), (11, GoalKind::Explore)];
    for (id, _) in kinds {
        units.push((id, ME, "fx_frigate", at(300, 300)));
    }
    for (skirmish, expect) in [(false, vec![2, 3, 5, 6]), (true, vec![2, 3, 5, 6, 7, 8, 10, 11])] {
        let mut ai = controller(&db, Difficulty::Normal, skirmish);
        for (id, kind) in kinds {
            ai.goals.as_mut().unwrap().set_tag(EntityId(id), kind);
        }
        assert_eq!(answered(&mut ai, &view(&db, 30, &units), &[hit(STATION)]), expect, "skirmish {skirmish}");
    }
    // A hard mission seat: attack kinds answer a caller of their own kind within half the range.
    let mut ai = controller(&db, Difficulty::Hard, false);
    let goals = ai.goals.as_mut().unwrap();
    goals.set_tag(EntityId(2), GoalKind::Attack);
    goals.set_tag(EntityId(7), GoalKind::Attack);
    goals.set_tag(EntityId(8), GoalKind::AttackBase);
    let near: Vec<Placed> = vec![(2, ME, "fx_frigate", at(0, 0)), (7, ME, "fx_frigate", at(300, 300)),
        (8, ME, "fx_frigate", at(300, 300)), (ATTACKER, FOE, "fx_frigate", at(100, 100))];
    assert_eq!(answered(&mut ai, &view(&db, 30, &near), &[hit(2)]), [2, 7]);
}

#[test]
fn ships_with_a_target_on_their_way_to_repair_or_warping_under_the_hooks_do_not_answer() {
    for profile in [Profile::Sta2Classic, Profile::Fo3] {
        let db = content(profile);
        let mut ai = controller(&db, Difficulty::Normal, true);
        let mut v = view(&db, 30, &field());
        v.warp_rows = vec![WarpRow { id: EntityId(3), phase: WarpPhase::AtWarp, ramp_start: 0, ramp_len: 0, stretch: Fixed::ONE }];
        let fired = SimEvent::Fired { shooter: EntityId(2), weapon: ContentKey::NONE, hardpoint: 0, target: sta_sim::command::Target::Entity(EntityId(ATTACKER)) };
        let expect: &[u32] = if profile.has_fo_hook() { &[] } else { &[3] };
        assert_eq!(answered(&mut ai, &v, &[fired.clone(), hit(STATION)]), expect, "{profile:?}");
        // The firing memo lapses after its window.
        let mut ai = controller(&db, Difficulty::Normal, true);
        ai.answer_distress(&view(&db, 0, &field()), &[fired], &mut Vec::new());
        assert_eq!(answered(&mut ai, &view(&db, ENGAGED_WINDOW, &field()), &[hit(STATION)]), [2, 3], "{profile:?}");
        // A ship on its way to repair.
        let mut ai = controller(&db, Difficulty::Normal, true);
        let mut v = view(&db, 30, &field());
        v.ai_retreating = vec![EntityId(2)];
        assert_eq!(answered(&mut ai, &v, &[hit(STATION)]), [3], "{profile:?}");
    }
}

#[test]
fn a_scouting_caller_sends_no_strike_forces() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Normal, true);
    let mut units = field();
    units.push((5, ME, "fx_frigate", at(600, 0)));
    let strike = ai.fleets.as_mut().unwrap().found_strike_force(&[EntityId(5)]);
    ai.orders.insert(EntityId(2), OrderKey::Scout);
    assert_eq!(answered(&mut ai, &view(&db, 30, &units), &[hit(2)]), [2, 3], "the caller answers too");
    assert_eq!(ai.fleets().unwrap().fleets()[strike].dest, None);
}

#[test]
fn a_skirmish_craft_without_crew_calls_the_strike_forces_to_itself() {
    let db = content(Profile::Fo4);
    for skirmish in [true, false] {
        let mut ai = controller(&db, Difficulty::Hard, skirmish);
        let mut units = field();
        units.push((5, ME, "fx_frigate", at(600, 0)));
        let strike = ai.fleets.as_mut().unwrap().found_strike_force(&[EntityId(5)]);
        let mut v = view(&db, 30, &units);
        v.target_tests.derelicts = vec![EntityId(4)];
        ai.answer_distress(&v, &[], &mut Vec::new());
        let expect = skirmish.then_some(at(4000, 0));
        assert_eq!(ai.fleets().unwrap().fleets()[strike].dest, expect, "skirmish {skirmish}");
    }
}

#[test]
fn the_seats_distress_state_is_saved() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Normal, true);
    let fired = SimEvent::Fired { shooter: EntityId(2), weapon: ContentKey::NONE, hardpoint: 0, target: sta_sim::command::Target::Entity(EntityId(ATTACKER)) };
    answered(&mut ai, &view(&db, 30, &field()), &[fired, hit(STATION)]);
    let saved = sta_sim::setup::Controller::save_state(&ai).unwrap();
    let mut restored = controller(&db, Difficulty::Normal, true);
    sta_sim::setup::Controller::restore_state(&mut restored, &saved).unwrap();
    assert!(restored.forced_pass);
    assert_eq!(restored.engaged, ai.engaged);
    let later = 30 + u64::from(TICK_HZ);
    assert_eq!(answered(&mut restored, &view(&db, later, &field()), &[hit(4)]), answered(&mut ai, &view(&db, later, &field()), &[hit(4)]));
}

/// The seat tells the sim of each map pass, on its plan's slot and forced by a call, when the content
/// aims a weapon by the threat peak, and only then (`sta_sim::threat_peak`).
#[test]
fn a_map_pass_is_reported_where_a_weapon_is_aimed_at_the_threat_peak() {
    let plain = content(Profile::Fo4);
    let mut weapon = plain.weapons().next().unwrap().clone();
    weapon.odf = "fx_peak_launcher".into();
    weapon.a1_special = Some(sta_content::A1SpecialDef::new(sta_content::A1SpecialKind::Stasis));
    weapon.base.targets.ai_location = Some(true);
    let mut b = ContentDb::builder().profile(Profile::Fo4).weapon(weapon);
    for w in plain.weapons() {
        b = b.weapon(w.clone());
    }
    for u in plain.units() {
        b = b.unit(u.clone());
    }
    let aimed = Arc::new(b.build().unwrap().with_strategic_map(*plain.strategic_map()));
    for (db, reports) in [(plain, false), (aimed, true)] {
        let mut ai = controller(&db, Difficulty::Hard, true);
        let slot = AI_STEP_TICKS;
        assert!(crate::skirmish::strategic_map::map_pass_due(slot, ai.cfg.params.plan.values().recompute_strategy_period, ME));
        let passes = |ai: &mut SkirmishController, clock| {
            let mut out = Vec::new();
            ai.observe_strategic_map(&view(&db, clock, &field()), &[], &mut out);
            out.iter().filter(|c| c.player == ME && c.kind == CommandKind::MapPass).count()
        };
        assert_eq!(passes(&mut ai, slot), usize::from(reports));
        assert_eq!(passes(&mut ai, 2 * slot), 0);
        // A strategy reset in step 2: step 3 is step 0 of the cycle, and the team's slot is the step after it.
        let mut reset = controller(&db, Difficulty::Hard, true);
        assert!(reset.reset_strategy_cycle(2 * slot + 1));
        assert_eq!([3, 4, 5].map(|step| passes(&mut reset, step * slot)), [0, usize::from(reports), 0]);
        answered(&mut ai, &view(&db, 2 * slot, &field()), &[hit(STATION)]);
        assert_eq!(passes(&mut ai, 3 * slot), usize::from(reports), "forced");
    }
}

/// The call asks the owner the attacker shows: a disguised enemy's fire brings nobody.
#[test]
fn an_attacker_in_our_colours_is_not_answered() {
    let db = content(Profile::Sta2Classic);
    for (shown, answer) in [(FOE, vec![2, 3]), (ME, vec![])] {
        let mut ai = controller(&db, Difficulty::Normal, true);
        let mut v = view(&db, 30, &field());
        v.perceived_owners = vec![(EntityId(ATTACKER), shown)];
        assert_eq!(answered(&mut ai, &v, &[hit(STATION)]), answer);
    }
}

/// A change to one unit class.
type ClassEdit<'a> = &'a dyn Fn(&mut sta_content::UnitDef);

/// The content with one more craft class for each change to the frigate.
fn with_classes(profile: Profile, classes: &[(&str, ClassEdit<'_>)]) -> Arc<ContentDb> {
    let db = content(profile);
    let mut b = ContentDb::builder().profile(profile);
    for w in db.weapons() { b = b.weapon(w.clone()); }
    for u in db.units() { b = b.unit(u.clone()); }
    for (name, change) in classes {
        let mut def = db.unit(db.key("fx_frigate").unwrap()).unwrap().clone();
        def.odf = (*name).into();
        change(&mut def);
        b = b.unit(def);
    }
    Arc::new(b.build().unwrap())
}

/// Any armed craft that takes an attack order answers, one the planner builds no fleets of too; freighters,
/// construction ships and craft without the COMBAT type bit do not.
#[test]
fn every_armed_craft_but_freighters_and_rigs_answers() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = with_classes(profile, &[
            ("fx_passive", &|d| d.stats.can_attack = Some(false)),
            ("fx_hauler", &|d| d.class = sta_content::ClassLabel::new("freighter")),
            ("fx_builder", &|d| d.class = sta_content::ClassLabel::new("constructionrig")),
            ("fx_refuser", &|d| d.combat_orders_refused = true),
        ]);
        let mut units = field();
        for (id, class) in [(5, "fx_passive"), (6, "fx_hauler"), (7, "fx_builder"), (8, "fx_refuser")] {
            units.push((id, ME, class, at(200, 200)));
        }
        let mut ai = controller(&db, Difficulty::Normal, true);
        assert_eq!(answered(&mut ai, &view(&db, 30, &units), &[hit(STATION)]), [2, 3, 5], "{profile:?}");
        // The planner counts none of them as a warship.
        for class in ["fx_passive", "fx_refuser"] {
            assert_eq!(crate::skirmish::role_of(&db, db.key(class).unwrap()), crate::skirmish::Role::Other, "{profile:?} {class}");
        }
    }
}

/// Outside missions a caller that is transporting stops, also within the cooldown of an earlier call.
#[test]
fn a_transporting_caller_stops_its_transport_in_a_skirmish() {
    let db = content(Profile::Sta2Classic);
    for skirmish in [true, false] {
        let mut ai = controller(&db, Difficulty::Normal, skirmish);
        for clock in [30, 60] {
            let mut v = view(&db, clock, &field());
            v.transport_rows = vec![(EntityId(2), EntityId(3))];
            let mut out = Vec::new();
            ai.answer_distress(&v, &[hit(2), hit(2), hit(3)], &mut out);
            let stops: Vec<_> = out.iter().filter_map(|c| match &c.kind {
                CommandKind::Order(Order::StopTransport { units }) => Some(units.clone()),
                _ => None,
            }).collect();
            assert_eq!(stops, if skirmish { vec![vec![EntityId(2)]] } else { vec![] }, "skirmish {skirmish} at {clock}");
        }
    }
}
