//! The Armada II family skirmish posture (planner part 5): plan switching and the all-out attack,
//! on hand-built views, invented plans and the fake content (made up for tests: no game data).

use std::sync::Arc;

use sta_content::{Aip, ContentDb, MapDef, Profile, StrategicMap as Settings};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Tick, Vec3};
use sta_sim::command::{CommandKind, Order};
use sta_sim::setup::Controller;
use sta_sim::view::{PlayerView, Relation, UnitFlags, UnitView, WorldView};

use super::*;
use crate::skirmish::plan::Plan;
use crate::skirmish::{PERIOD, SkirmishConfig};

const ME: PlayerId = PlayerId(0);
const FOE: PlayerId = PlayerId(1);
const RACE: &str = "fx";

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

/// Every file the posture loads, each with its own invented `escort_priority`, so the plan in
/// force tells which file loaded last.
fn files_with_marks() -> Vec<(String, i32)> {
    let mut list: Vec<(String, i32)> = [
        files::EXPLORATION, files::HARD_EXPLORATION, files::DEFENSIVE, files::HARD_DEFENSIVE, files::AGGRESSIVE,
        files::HARD_AGGRESSIVE, files::VERY_AGGRESSIVE, files::ROOTS_EASY_AGGRESSIVE, files::ROOTS_MODIFIED_AGGRESSIVE,
    ].iter().map(|f| (f.to_string(), 0)).collect();
    for suffix in [files::INSTANT_ACTION_LIST, files::DEFENSIVE_LIST, files::OFFENSIVE_LIST, files::ENDGAME_LIST] {
        list.push((format!("{RACE}{suffix}"), 0));
    }
    for (i, entry) in list.iter_mut().enumerate() {
        entry.1 = 11 + i as i32;
    }
    list
}

fn mark(name: &str) -> i32 {
    files_with_marks().into_iter().find(|(f, _)| f == name).unwrap().1
}

/// The fake content in `profile`, its station a starbase, a strategic map, and the posture's plan
/// files (invented contents).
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
    let mut db = b.build().unwrap().with_strategic_map(settings);
    for (name, value) in files_with_marks() {
        db = db.with_plan_file(&name, Aip::parse(&name, &format!("int escort_priority = {value};\n")).0);
    }
    Arc::new(db)
}

const BOUNDS: (Vec3, Vec3) = (
    Vec3 { x: Fixed::from_int(-4000), y: Fixed::from_int(-400), z: Fixed::from_int(-4000) },
    Vec3 { x: Fixed::from_int(4000), y: Fixed::from_int(400), z: Fixed::from_int(4000) },
);

fn controller(db: &Arc<ContentDb>, difficulty: Difficulty, skirmish: bool) -> SkirmishController {
    let mut map = MapDef::empty();
    map.bounds = BOUNDS;
    let at = |x: i32, z: i32| Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) };
    let mut cfg = SkirmishConfig {
        player: ME, race: RACE.into(), content: Arc::clone(db), home: at(-3000, -3000), enemy_starts: vec![at(3000, 3000)],
        nodes: Vec::new(), map: Some(Arc::new(map)), seed: 3, params: Params::with_plan(Plan::new(None)),
    };
    cfg.params = SkirmishController::setup_params(&cfg, None);
    let mut ai = SkirmishController::with_period(cfg, PERIOD);
    ai.instant_action = skirmish;
    ai.difficulty = difficulty;
    ai
}

/// `(id, owner, class, maximum hull)`, all at the origin's side of their owner.
type Unit<'a> = (u32, PlayerId, &'a str, i32);

/// A view at `clock` with `units`; `seen`: whether the seat sees the enemy's units.
fn view(db: &ContentDb, clock: Tick, units: &[Unit], seen: bool) -> WorldView {
    let unit = |&(id, owner, def, hull): &Unit| UnitView {
        id: EntityId(id), def: db.key(def).unwrap(), owner,
        pos: Vec3 { x: n(if owner == ME { -2000 } else { 2000 }), y: Fixed::ZERO, z: n(id as i32 * 10) },
        heading: (Fixed::ONE, Fixed::ZERO), speed: Fixed::ZERO, hull: [n(hull); 2], shields: [[n(10); 2]; 4],
        crew: None, energy: None, autonomy: None, flags: UnitFlags::SELECTABLE, progress: None,
    };
    let player = |id: PlayerId, other: PlayerId| PlayerView {
        crew: None, id, team: TeamId(id.0), resources: vec![Fixed::ZERO; 4], officers: [Fixed::ZERO; 2], eliminated: false,
        relations: vec![(other, Relation::Enemy)],
    };
    let own: Vec<EntityId> = units.iter().filter(|u| u.1 == ME).map(|u| EntityId(u.0)).collect();
    WorldView {
        tick: clock,
        clock,
        units: units.iter().map(unit).collect(),
        players: vec![player(ME, FOE), player(FOE, ME)],
        ai_seats: vec![ME, FOE],
        visibility: if seen { Vec::new() } else { vec![(ME, own), (FOE, Vec::new())] },
        ..WorldView::default()
    }
}

/// One posture step at `clock`: the orders given.
fn step(ai: &mut SkirmishController, db: &ContentDb, clock: Tick, units: &[Unit], seen: bool) -> Vec<Order> {
    let mut out = Vec::new();
    ai.posture_step(&view(db, clock, units, seen), &mut out);
    out.into_iter().filter_map(|c| match c.kind {
        CommandKind::Order(o) => Some(o),
        _ => None,
    }).collect()
}

/// Our strength `mine` in one frigate and the foe's `theirs`.
fn sides(mine: i32, theirs: i32) -> [Unit<'static>; 2] {
    [(1, ME, "fx_frigate", mine), (9, FOE, "fx_frigate", theirs)]
}

fn list(suffix: &str) -> String {
    format!("{RACE}{suffix}")
}

#[test]
fn skirmish_setup_lays_the_exploration_personality_over_the_base_plan() {
    let db = content(Profile::Sta2Classic);
    let ai = controller(&db, Difficulty::Normal, true);
    assert_eq!(ai.params().plan.values().escort_priority, mark(files::EXPLORATION));
}

#[test]
fn a_normal_seat_takes_its_stance_from_its_share_of_the_computer_mean() {
    let db = content(Profile::Sta2Classic);
    // (ours, theirs): the share of the mean is 2 x ours / (ours + theirs).
    let cases = [
        ((500, 500), Stance::Aggressive, files::AGGRESSIVE),
        ((450, 550), Stance::Aggressive, files::AGGRESSIVE), // exactly the strong share
        ((300, 500), Stance::Exploring, files::EXPLORATION),
        ((325, 675), Stance::Defensive, files::DEFENSIVE), // exactly the weak share
        ((100, 900), Stance::Defensive, files::DEFENSIVE),
    ];
    for ((mine, theirs), stance, personality) in cases {
        let mut ai = controller(&db, Difficulty::Normal, true);
        step(&mut ai, &db, 0, &sides(mine, theirs), true);
        assert_eq!(ai.posture().stance, Some(stance), "{mine}/{theirs}");
        assert_eq!(ai.posture().loaded, [list(files::INSTANT_ACTION_LIST), personality.to_string()], "{mine}/{theirs}");
        assert_eq!(ai.params().plan.values().escort_priority, mark(personality));
        // Staying in the stance loads nothing more.
        step(&mut ai, &db, AI_STEP_TICKS, &sides(mine, theirs), true);
        assert_eq!(ai.posture().loaded.len(), 2);
    }
}

#[test]
fn a_hard_seat_loads_its_stance_lists_and_hard_personalities() {
    let db = content(Profile::Fo3);
    let cases = [
        ((500, 500), files::OFFENSIVE_LIST, files::HARD_AGGRESSIVE),
        ((300, 500), files::INSTANT_ACTION_LIST, files::HARD_EXPLORATION),
        ((100, 900), files::DEFENSIVE_LIST, files::HARD_DEFENSIVE),
    ];
    for ((mine, theirs), suffix, personality) in cases {
        let mut ai = controller(&db, Difficulty::Hard, true);
        step(&mut ai, &db, 0, &sides(mine, theirs), true);
        assert_eq!(ai.posture().loaded, [list(suffix), personality.to_string()], "{mine}/{theirs}");
    }
}

#[test]
fn strength_is_summed_every_two_hundred_ai_steps_and_the_human_seats_do_not_count() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Normal, true);
    step(&mut ai, &db, 0, &sides(500, 500), true);
    assert_eq!(ai.posture().stance, Some(Stance::Aggressive));
    // Between sums a change of strength changes nothing.
    step(&mut ai, &db, 199 * AI_STEP_TICKS, &sides(100, 900), true);
    assert_eq!(ai.posture().stance, Some(Stance::Aggressive));
    step(&mut ai, &db, 200 * AI_STEP_TICKS, &sides(100, 900), true);
    assert_eq!(ai.posture().stance, Some(Stance::Defensive));
    // A foe that is no computer seat leaves the mean to the seat alone: always aggressive.
    let mut ai = controller(&db, Difficulty::Normal, true);
    let mut v = view(&db, 0, &sides(100, 900), true);
    v.ai_seats = vec![ME];
    ai.posture_step(&v, &mut Vec::new());
    assert_eq!(ai.posture().stance, Some(Stance::Aggressive));
}

#[test]
fn an_easy_seat_stays_aggressive_and_roots_moves_it_to_its_own_file() {
    for (profile, later) in [(Profile::Sta2Classic, files::AGGRESSIVE), (Profile::Fo4, files::ROOTS_EASY_AGGRESSIVE)] {
        let db = content(profile);
        let mut ai = controller(&db, Difficulty::Easy, true);
        step(&mut ai, &db, 0, &sides(100, 900), true);
        assert_eq!(ai.posture().loaded, [files::AGGRESSIVE], "{profile:?}: aggressive at the start, whatever its strength");
        step(&mut ai, &db, posture_secs(9), &sides(100, 900), true);
        assert_eq!(ai.posture().loaded.last().map(String::as_str), Some(later), "{profile:?}");
    }
}

fn posture_secs(s: u64) -> Tick {
    s * u64::from(sta_core::TICK_HZ)
}

#[test]
fn the_endgame_plan_loads_once_late_and_roots_comes_sooner() {
    let after = |t: Tick| t + AI_STEP_TICKS;
    for (profile, late) in [(Profile::Sta2Classic, LATE), (Profile::Fo4, ROOTS_LATE)] {
        let db = content(profile);
        let mut ai = controller(&db, Difficulty::Normal, true);
        step(&mut ai, &db, late, &sides(500, 500), true);
        assert_eq!(ai.posture().stance, Some(Stance::Aggressive), "{profile:?}: not yet at the very time");
        step(&mut ai, &db, after(late), &sides(500, 500), true);
        assert_eq!(ai.posture().stance, Some(Stance::Endgame));
        assert_eq!(ai.posture().loaded[2..], [list(files::ENDGAME_LIST), files::VERY_AGGRESSIVE.to_string()], "{profile:?}");
        step(&mut ai, &db, after(after(late)), &sides(500, 500), true);
        assert_eq!(ai.posture().loaded.len(), 4, "{profile:?}: once");
        // Easy seats: nothing in stock, Roots' modified personality.
        let mut ai = controller(&db, Difficulty::Easy, true);
        step(&mut ai, &db, after(late), &sides(500, 500), true);
        let expect: &[&str] = if profile == Profile::Fo4 { &[files::ROOTS_MODIFIED_AGGRESSIVE] } else { &[] };
        assert_eq!(ai.posture().loaded, expect, "{profile:?}");
    }
}

#[test]
fn a_hard_seat_acts_tough_when_left_alone_and_drops_it_when_beaten_back() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Hard, true);
    let both = |mine: i32, theirs: i32| -> Vec<Unit<'static>> {
        vec![(1, ME, "fx_frigate", mine), (9, FOE, "fx_frigate", theirs)]
    };
    step(&mut ai, &db, 0, &both(300, 500), true);
    assert_eq!(ai.posture().stance, Some(Stance::Exploring));
    // Both grow by half: the share stays, the seat is above its entry strength by more than the
    // tough factor.
    step(&mut ai, &db, 200 * AI_STEP_TICKS, &both(450, 750), true);
    assert_eq!(ai.posture().loaded[2..], [list(files::OFFENSIVE_LIST), files::HARD_AGGRESSIVE.to_string()]);
    assert_eq!(ai.posture().stance, Some(Stance::Exploring), "it still counts as exploring");
    // Beaten back to its entry strength, now more than the tough factor below its peak: it chooses
    // afresh on the next step.
    step(&mut ai, &db, 400 * AI_STEP_TICKS, &both(300, 500), true);
    assert_eq!(ai.posture().stance, None);
    step(&mut ai, &db, 401 * AI_STEP_TICKS, &both(300, 500), true);
    assert_eq!(ai.posture().loaded[4..], [list(files::INSTANT_ACTION_LIST), files::HARD_EXPLORATION.to_string()]);
    // A normal seat never acts tough.
    let mut ai = controller(&db, Difficulty::Normal, true);
    step(&mut ai, &db, 0, &both(300, 500), true);
    step(&mut ai, &db, 200 * AI_STEP_TICKS, &both(450, 750), true);
    assert_eq!(ai.posture().loaded.len(), 2);
}

/// Our station and two frigates against theirs.
fn armies(mine: i32, theirs: i32) -> Vec<Unit<'static>> {
    vec![
        (1, ME, "fx_station", mine), (2, ME, "fx_frigate", mine), (3, ME, "fx_frigate", mine),
        (10, FOE, "fx_frigate", theirs), (11, FOE, "fx_frigate", theirs), (12, FOE, "fx_station", theirs),
    ]
}

fn attackers(orders: &[Order]) -> Vec<EntityId> {
    orders.iter().flat_map(|o| match o {
        Order::Attack { units, .. } | Order::AttackPoint { units, .. } => units.clone(),
        _ => Vec::new(),
    }).collect()
}

#[test]
fn all_out_attacks_come_by_time_and_strength_and_draw_a_seen_target_per_ship() {
    let db = content(Profile::Sta2Classic);
    // Broken (a fifth of the mean) past the early time: every armed own craft, no station.
    let mut ai = controller(&db, Difficulty::Normal, true);
    let orders = step(&mut ai, &db, posture_secs(601), &armies(100, 900), true);
    assert_eq!(attackers(&orders), [EntityId(2), EntityId(3)]);
    for o in &orders {
        let Order::Attack { target, .. } = o else { panic!("{o:?}") };
        assert!([10, 11, 12].contains(&target.0), "{o:?}");
    }
    // Not again until the interval has passed.
    assert!(attackers(&step(&mut ai, &db, posture_secs(1000), &armies(100, 900), true)).is_empty());
    assert_eq!(attackers(&step(&mut ai, &db, posture_secs(1022), &armies(100, 900), true)).len(), 2);
    // An even seat waits for the late time.
    let mut ai = controller(&db, Difficulty::Normal, true);
    assert!(attackers(&step(&mut ai, &db, posture_secs(1300), &armies(500, 500), true)).is_empty());
    assert_eq!(attackers(&step(&mut ai, &db, posture_secs(1801), &armies(500, 500), true)).len(), 2);
    // Roots: a little later.
    let roots = content(Profile::Fo4);
    let mut ai = controller(&roots, Difficulty::Normal, true);
    assert!(attackers(&step(&mut ai, &roots, posture_secs(1801), &armies(500, 500), true)).is_empty());
    assert_eq!(attackers(&step(&mut ai, &roots, posture_secs(1809), &armies(500, 500), true)).len(), 2);
}

#[test]
fn with_no_enemy_in_sight_an_all_out_attack_goes_for_the_main_base_and_leaves_the_planner() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Normal, true);
    let orders = step(&mut ai, &db, posture_secs(1801), &armies(500, 500), false);
    assert!(orders.iter().all(|o| matches!(o, Order::AttackPoint { .. })), "{orders:?}");
    assert_eq!(attackers(&orders), [EntityId(2), EntityId(3)]);
    assert!(ai.posture().sent_all_out(EntityId(2)) && ai.posture().sent_all_out(EntityId(3)));
}

/// An enemy station seen once stays a target out of sight, also in a restored seat; an enemy ship does not.
#[test]
fn an_all_out_attack_also_takes_the_enemy_stations_seen_before() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Normal, true);
    step(&mut ai, &db, posture_secs(5), &armies(500, 500), true);
    let mut restored = controller(&db, Difficulty::Normal, true);
    restored.restore_state(&ai.save_state().unwrap()).unwrap();
    for ai in [&mut ai, &mut restored] {
        let orders = step(ai, &db, posture_secs(1801), &armies(500, 500), false);
        assert_eq!(attackers(&orders), [EntityId(2), EntityId(3)]);
        assert!(orders.iter().all(|o| matches!(o, Order::Attack { target: EntityId(12), .. })), "{orders:?}");
        // Gone: nothing is left but the main base.
        let left: Vec<Unit> = armies(500, 500).into_iter().filter(|u| u.0 != 12).collect();
        let orders = step(ai, &db, posture_secs(3000), &left, false);
        assert!(orders.iter().all(|o| matches!(o, Order::AttackPoint { .. })), "{orders:?}");
    }
}

/// With only a station under construction in sight, an all-out attack goes for the main base: the site takes no attack
/// order.
#[test]
fn an_all_out_attack_passes_over_a_station_under_construction() {
    let db = content(Profile::Sta2Classic);
    for built in [true, false] {
        let mut ai = controller(&db, Difficulty::Normal, true);
        let mut v = view(&db, posture_secs(1801), &armies(500, 500), false);
        v.visibility[0].1.push(EntityId(12));
        v.units.iter_mut().find(|u| u.id == EntityId(12)).unwrap().progress = (!built).then_some(Fixed::ONE / n(2));
        let mut out = Vec::new();
        ai.posture_step(&v, &mut out);
        let orders: Vec<Order> = out.into_iter().filter_map(|c| match c.kind { CommandKind::Order(o) => Some(o), _ => None }).collect();
        assert_eq!(attackers(&orders), [EntityId(2), EntityId(3)]);
        assert!(orders.iter().all(|o| matches!(o, Order::Attack { .. }) == built), "{built}: {orders:?}");
        assert_eq!(ai.seen_stations.contains(&EntityId(12)), built, "a site seen is no station seen");
    }
}

/// Stock Armada II and Fleet Operations blow up the craft that cannot join an all-out attack, armed or not; Roots
/// leaves them alone. Dead weapons keep none back.
#[test]
fn an_all_out_attack_scuttles_the_craft_that_cannot_join_it() {
    use sta_sim::appearance::SystemAppearance;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        for broken in 0..5 {
            let mut ai = controller(&db, Difficulty::Normal, true);
            let mut v = view(&db, posture_secs(1901), &armies(500, 500), true);
            let mut row = [Some(SystemAppearance { enabled: true, health: [n(1); 2] }); 5];
            row[broken].as_mut().unwrap().enabled = false;
            v.appearance.systems = vec![(EntityId(1), row), (EntityId(2), row)];
            let mut out = Vec::new();
            ai.posture_step(&v, &mut out);
            let scuttled: Vec<EntityId> = out.iter().filter_map(|c| match c.kind { CommandKind::Scuttle(id) => Some(id), _ => None }).collect();
            let orders: Vec<Order> = out.into_iter().filter_map(|c| match c.kind { CommandKind::Order(o) => Some(o), _ => None }).collect();
            let unfit = matches!(broken, 0 | 3);
            assert_eq!(scuttled, if unfit && profile != Profile::Fo4 { vec![EntityId(2)] } else { vec![] }, "{profile:?} system {broken}");
            assert_eq!(attackers(&orders), if unfit { vec![EntityId(3)] } else { vec![EntityId(2), EntityId(3)] }, "{profile:?} system {broken}");
        }
        let mut ai = controller(&db, Difficulty::Normal, true);
        let mut v = view(&db, posture_secs(1901), &armies(500, 500), true);
        v.target_tests.derelicts = vec![EntityId(3)];
        let mut out = Vec::new();
        ai.posture_step(&v, &mut out);
        let scuttled = out.iter().any(|c| c.kind == CommandKind::Scuttle(EntityId(3)));
        assert_eq!(scuttled, profile != Profile::Fo4, "{profile:?}: a derelict");
    }
}

/// The ships of an all-out attack that sees no enemy become special forces and leave the build totals; a drawn scout
/// among them stays in. With an enemy in sight none is reserved.
#[test]
fn an_all_out_attack_that_sees_no_enemy_reserves_its_ships() {
    let db = content(Profile::Sta2Classic);
    for seen in [false, true] {
        let mut ai = controller(&db, Difficulty::Normal, true);
        ai.scout_draws.insert(EntityId(3), true);
        let mut out = Vec::new();
        ai.posture_step(&view(&db, posture_secs(1801), &armies(500, 500), seen), &mut out);
        let reserved: Vec<EntityId> = out.iter().filter_map(|c| match c.kind { CommandKind::Reserve(id) => Some(id), _ => None }).collect();
        assert_eq!(reserved, if seen { vec![] } else { vec![EntityId(2), EntityId(3)] });
        assert_eq!([2, 3].map(|id| ai.reserved_ship_counts(EntityId(id))), [false, true]);
    }
}

/// The next all-out attack takes the ships an earlier one reserved.
#[test]
fn a_later_all_out_attack_takes_the_reserved_ships_again() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Normal, true);
    assert_eq!(attackers(&step(&mut ai, &db, posture_secs(1801), &armies(500, 500), false)).len(), 2);
    let mut later = view(&db, posture_secs(3700), &armies(500, 500), false);
    later.attrs.special_forces = vec![EntityId(2), EntityId(3)];
    let mut out = Vec::new();
    ai.posture_step(&later, &mut out);
    assert!(out.iter().all(|c| !matches!(c.kind, CommandKind::Reserve(_))), "already reserved");
    let orders: Vec<Order> = out.into_iter().filter_map(|c| match c.kind { CommandKind::Order(o) => Some(o), _ => None }).collect();
    assert_eq!(attackers(&orders), [EntityId(2), EntityId(3)]);
}

/// A ship that changes hands and comes back is the planner's again.
#[test]
fn a_ship_taken_from_an_all_out_attack_returns_to_the_planner() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Normal, true);
    let mut units = armies(500, 500);
    step(&mut ai, &db, posture_secs(1801), &units, false);
    units[1].1 = FOE;
    step(&mut ai, &db, posture_secs(1802), &units, false);
    units[1].1 = ME;
    step(&mut ai, &db, posture_secs(1803), &units, false);
    assert_eq!([2, 3].map(|id| ai.posture().sent_all_out(EntityId(id))), [false, true]);
}

#[test]
fn mission_seats_never_switch_plans_or_attack_all_out() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Normal, false);
    let before = ai.params().clone();
    for clock in [0, posture_secs(601), posture_secs(1801), posture_secs(2401)] {
        assert!(step(&mut ai, &db, clock, &armies(100, 900), true).is_empty());
    }
    assert_eq!(ai.posture(), &Posture::default());
    assert_eq!(ai.params(), &before);
}

#[test]
fn a_restored_posture_reloads_its_plans_and_continues_alike() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Hard, true);
    step(&mut ai, &db, 0, &armies(300, 500), true);
    step(&mut ai, &db, 200 * AI_STEP_TICKS, &armies(450, 750), true);
    let saved = ai.save_state().unwrap();
    let tail = postcard::to_allocvec(&(&ai.posture, ai.forced_pass, &ai.engaged)).unwrap().len()
        + postcard::to_allocvec(&ai.scout_plan_sent).unwrap().len()
        + postcard::to_allocvec(&ai.tech_skip_sent).unwrap().len()
        + postcard::to_allocvec(&ai.base_sites).unwrap().len()
        + postcard::to_allocvec(&ai.seen_stations).unwrap().len();
    let mut restored = controller(&db, Difficulty::Hard, true);
    restored.restore_state(&saved).unwrap();
    assert_eq!(restored.posture(), ai.posture());
    assert_eq!(restored.params(), ai.params(), "the loads are laid over the setup plan again");
    for clock in [posture_secs(601), posture_secs(1300), posture_secs(2401)] {
        assert_eq!(step(&mut restored, &db, clock, &armies(100, 900), true), step(&mut ai, &db, clock, &armies(100, 900), true));
    }
    assert_eq!(restored.posture(), ai.posture());
    // A record from before the posture starts it afresh.
    let mut old = saved;
    old.data.truncate(old.data.len() - tail);
    old.version = 9;
    let mut fresh = controller(&db, Difficulty::Hard, true);
    fresh.restore_state(&old).unwrap();
    assert_eq!(fresh.posture(), &Posture::default());
}

/// Armada II family: a skirmish seat's computer player tells the sim whether the plan it holds
/// now skips the tech test, as its stance loads plans over the setup plan: each plan
/// that sets `checkTechnologyAvailable` decides it, one that leaves it out keeps it. The state is
/// saved. Armada I's plans have no such key, so it sends nothing.
#[test]
fn a_skirmish_seats_stance_decides_its_plans_tech_switch() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        let mut db = (*db).clone();
        for (name, check) in [(files::AGGRESSIVE, 1), (files::DEFENSIVE, 0)] {
            db = db.with_plan_file(name, Aip::parse(name, &format!("int escort_priority = {};\nint checkTechnologyAvailable = {check};\n", mark(name))).0);
        }
        let db = Arc::new(db);
        let mut ai = controller(&db, Difficulty::Normal, true);
        // The strengths are summed anew every so many AI steps.
        let sum = |k: u64| k * STRENGTH_STEPS * AI_STEP_TICKS;
        let switches = |ai: &mut SkirmishController, clock, mine, theirs| {
            step(ai, &db, clock, &sides(mine, theirs), true);
            let mut out = Vec::new();
            ai.report_plan_tech(true, &mut out);
            out.into_iter().map(|c| c.kind).collect::<Vec<_>>()
        };
        let expect = |skips: Option<bool>| -> Vec<CommandKind> {
            skips.map(CommandKind::PlanSkipsTech).into_iter().collect()
        };
        // Aggressive: its personality checks.
        assert_eq!(switches(&mut ai, 0, 500, 500), expect(None), "{profile:?}: the setup plan checked nothing yet: no report");
        // Defensive: its personality skips.
        assert_eq!(switches(&mut ai, sum(1), 100, 900), expect(Some(true)), "{profile:?}");
        let saved = ai.save_state().unwrap();
        // Exploring: its personality leaves the key out, so the defensive value stays.
        assert_eq!(switches(&mut ai, sum(2), 300, 500), expect(None), "{profile:?}");
        assert_eq!(switches(&mut ai, sum(3), 500, 500), expect(Some(false)), "{profile:?}");
        // A restored seat knows what it last reported.
        let mut restored = controller(&db, Difficulty::Normal, true);
        restored.restore_state(&saved).unwrap();
        assert_eq!(restored.tech_skip_sent, Some(true), "{profile:?}");
        assert_eq!(switches(&mut restored, sum(2), 300, 500), expect(None), "{profile:?}");
    }
}

/// The all-out attack asks the real owner: a disguise does not spare a unit from it.
#[test]
fn an_all_out_attack_takes_a_disguised_enemy_too() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, Difficulty::Normal, true);
    let mut v = view(&db, posture_secs(1801), &sides(500, 500), true);
    v.perceived_owners = vec![(EntityId(9), ME)];
    let mut out = Vec::new();
    ai.posture_step(&v, &mut out);
    assert!(out.iter().any(|c| matches!(c.kind, CommandKind::Order(Order::Attack { target: EntityId(9), .. }))), "{out:?}");
}
