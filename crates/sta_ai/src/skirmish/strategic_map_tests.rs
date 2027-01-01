//! The Armada II family strategic map (planner part 2), on hand-built units and views over the
//! fake content (made up for tests: no game data).

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, StrategicMap as Settings};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::SimEvent;
use sta_sim::setup::Controller;
use sta_sim::view::{CloakPhase, CloakRow, PlayerView, Relation, UnitFlags, UnitView, WorldView};

use super::*;
use crate::skirmish::plan::{MapConfig, Plan};
use crate::skirmish::{PERIOD, Params, SkirmishConfig};

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

/// An 8 by 8 map of 1000-unit cells from -4000 to 4000 in x and z.
const BOUNDS: (Vec3, Vec3) = (
    Vec3 { x: Fixed::from_int(-4000), y: Fixed::ZERO, z: Fixed::from_int(-4000) },
    Vec3 { x: Fixed::from_int(4000), y: Fixed::ZERO, z: Fixed::from_int(4000) },
);

/// 0.8.
const COEFFICIENT: Fixed = Fixed::from_bits(3_435_973_837);

fn config(cycles: i32) -> MapConfig {
    MapConfig {
        threat_resolution: 1000,
        death_resolution: 1000,
        empire_resolution: 1000,
        exploration_resolution: 1000,
        goal_resolution: 2000,
        relaxation_coefficient: COEFFICIENT,
        relaxation_cycles: cycles,
    }
}

fn map(cycles: i32) -> StrategicMap {
    StrategicMap::new(BOUNDS, &config(cycles)).unwrap()
}

fn unit(side: Side, pos: Vec3) -> MapUnit {
    MapUnit {
        side, pos, station: false, max_hull: n(100), max_shields: n(50), attack_power: n(2),
        intrinsic_value: n(3), hook_skips: false,
    }
}

#[test]
fn cells_count_rows_from_the_top_and_cut_toward_zero() {
    let grid = Grid::new(BOUNDS, 1000).unwrap();
    assert_eq!((grid.rows, grid.cols), (8, 8));
    // A part cell rounds the count up.
    let odd = Grid::new((at(0, 0), at(2500, 1200)), 1000).unwrap();
    assert_eq!((odd.rows, odd.cols), (2, 3));
    assert_eq!(grid.cell(at(-4000, 4000)), (0, 0));
    assert_eq!(grid.cell(at(-3001, 3001)), (0, 0));
    assert_eq!(grid.cell(at(3999, -3999)), (7, 7));
    // The position is cut to whole units first, and the quotient toward zero: just outside the
    // top edge is still row 0, just left of the first column still column 0.
    assert_eq!(grid.cell(Vec3 { x: n(-4000) - Fixed::from_bits(1), y: Fixed::ZERO, z: n(4000) + Fixed::from_bits(1 << 31) }), (0, 0));
    assert_eq!(grid.cell(at(-4500, 4500)), (0, 0));
    assert_eq!(grid.cell(at(-5000, 5000)), (-1, -1));
    assert_eq!(grid.centre(0, 0), at(-3500, 3500));
    assert_eq!(grid.centre(7, 2), at(-1500, -3500));
    // A cell width below one builds no grid (a missing settings entry).
    assert!(Grid::new(BOUNDS, -1).is_none() && Grid::new(BOUNDS, 0).is_none());
    // 8000 by 8000: 250 by 250 cells of 32 fit, cells of 31 and of 1 are widened by doubling.
    for (asked, width) in [(32, 32), (31, 62), (1, 32)] {
        let grid = Grid::new(BOUNDS, asked).unwrap();
        assert_eq!(grid.resolution, width, "asked for {asked}");
        assert!(grid.len() <= super::MAX_CELLS);
    }
    // Any bounds get a grid.
    let far = Fixed::from_bits(i64::MAX);
    let (low, high) = (Vec3 { x: Fixed::from_bits(i64::MIN), y: Fixed::ZERO, z: Fixed::from_bits(i64::MIN) }, Vec3 { x: far, y: Fixed::ZERO, z: far });
    assert!(Grid::new((low, high), 1).is_some_and(|grid| grid.len() <= super::MAX_CELLS));
    assert!(StrategicMap::new(BOUNDS, &MapConfig { death_resolution: -1, ..config(2) }).is_none());
}

#[test]
fn stock_threat_is_maximum_hull_times_attack_power_and_the_hooks_add_shields() {
    let units = [unit(Side::Other, at(-3500, 3500)), unit(Side::Neutral, at(-3500, 3500)), unit(Side::Own, at(-3500, 3500)),
        unit(Side::Ally, at(-3500, 3500))];
    let mut stock = map(0);
    stock.update(&units, &[], false, Fixed::ZERO);
    // The other seat and the neutral owner, 100 x 2 each; own and allied units add nothing.
    assert_eq!(stock.threat_at(at(-3500, 3500)), n(400));
    let mut hooks = map(0);
    hooks.update(&units, &[], true, Fixed::ZERO);
    assert_eq!(hooks.threat_at(at(-3500, 3500)), n(600), "(100 + 50) x 2, twice");
    assert_eq!(stock.overall_threat(), n(400));
}

#[test]
fn intrinsic_value_and_enemy_craft_count_other_seats_but_not_the_neutral_owner() {
    let mut station = unit(Side::Other, at(500, 500));
    station.station = true;
    let units = [unit(Side::Other, at(500, 500)), unit(Side::Other, at(900, 100)), station,
        unit(Side::Neutral, at(500, 500)), unit(Side::Ally, at(500, 500)), unit(Side::Own, at(500, 500))];
    let mut m = map(0);
    m.update(&units, &[], false, Fixed::ZERO);
    assert_eq!(m.intrinsic_value_at(at(500, 500)), n(9), "three units of the other seat, 3 each");
    assert_eq!(m.enemy_craft_at(at(500, 500)), 2, "the starbase is not a craft");
    assert_eq!(m.enemy_stations_at(at(500, 500)), 1);
    assert_eq!(m.intrinsic_value_at(at(1500, 500)), Fixed::ZERO);
}

#[test]
fn the_hooks_skip_cloaked_and_death_condition_free_units_except_in_the_own_station_count() {
    let mut hidden = unit(Side::Other, at(500, 500));
    hidden.hook_skips = true;
    let mut hidden_station = hidden;
    hidden_station.station = true;
    let mut own_hidden_station = unit(Side::Own, at(1500, 500));
    own_hidden_station.station = true;
    own_hidden_station.hook_skips = true;
    let units = [hidden, hidden_station, own_hidden_station];
    let mut hooks = map(0);
    hooks.update(&units, &[], true, Fixed::ZERO);
    assert_eq!((hooks.threat_at(at(500, 500)), hooks.intrinsic_value_at(at(500, 500))), (Fixed::ZERO, Fixed::ZERO));
    assert_eq!((hooks.enemy_craft_at(at(500, 500)), hooks.enemy_stations_at(at(500, 500))), (0, 0));
    assert_eq!(hooks.own_stations_at(at(1500, 500)), 1);
    // Stock Armada II has no such skip.
    let mut stock = map(0);
    stock.update(&units, &[], false, Fixed::ZERO);
    assert_eq!(stock.threat_at(at(500, 500)), n(400));
    assert_eq!((stock.enemy_craft_at(at(500, 500)), stock.enemy_stations_at(at(500, 500))), (1, 1));
}

#[test]
fn units_off_the_map_count_nowhere_and_edge_units_fall_into_the_edge_cell() {
    let mut m = map(0);
    m.update(&[unit(Side::Other, at(4001, 0)), unit(Side::Other, at(4000, 0))], &[], false, Fixed::ZERO);
    assert_eq!(m.threat_at(at(3500, 0)), n(200), "the unit on the edge is clamped into the last column");
    assert_eq!(m.overall_threat(), n(200));
}

#[test]
fn threat_spreads_by_the_larger_value_and_wipes_weak_neighbours() {
    // One cycle: a cell of 200 offers 200 x 0.8 to its sides and that over 1.41 to its corners
    // (0.8 as the settings hold it in fixed point).
    let side = n(200) * COEFFICIENT;
    let mut one = map(1);
    one.update(&[unit(Side::Other, at(500, 500)), MapUnit { max_hull: n(10), attack_power: Fixed::ONE, ..unit(Side::Other, at(-1500, 500)) }],
        &[], false, Fixed::ZERO);
    assert_eq!(one.threat_at(at(500, 500)), n(200));
    assert_eq!(one.threat_at(at(1500, 500)), side);
    assert_eq!(one.threat_at(at(1500, 1500)), side / DIAGONAL_DIVISOR);
    // A weak cell two columns away is offered nothing in one cycle and keeps its value.
    assert_eq!(one.threat_at(at(-1500, 500)), n(10));

    // A source of 30 offers 24 to its sides: below the floor, so a side neighbour holding 10 is
    // wiped to zero, and the corners (24 / 1.41) are zero too.
    let weak = MapUnit { max_hull: n(15), attack_power: n(2), ..unit(Side::Other, at(500, 500)) };
    let neighbour = MapUnit { max_hull: n(10), attack_power: Fixed::ONE, ..unit(Side::Other, at(1500, 500)) };
    let mut wiped = map(1);
    wiped.update(&[weak, neighbour], &[], false, Fixed::ZERO);
    assert_eq!(wiped.threat_at(at(500, 500)), n(30));
    assert_eq!(wiped.threat_at(at(1500, 500)), Fixed::ZERO);
    // A source at the floor exactly does not spread.
    let mut floor = map(1);
    floor.update(&[MapUnit { max_hull: n(25), attack_power: Fixed::ONE, ..neighbour }, MapUnit { max_hull: n(10), attack_power: Fixed::ONE, ..unit(Side::Other, at(2500, 500)) }],
        &[], false, Fixed::ZERO);
    assert_eq!(floor.threat_at(at(2500, 500)), n(10));

    // Two cycles: the second reads the first's result, so the spread reaches two cells.
    let mut two = map(2);
    two.update(&[unit(Side::Other, at(500, 500))], &[], false, Fixed::ZERO);
    assert_eq!(two.threat_at(at(1500, 500)), side);
    assert_eq!(two.threat_at(at(2500, 500)), side * COEFFICIENT);
    // Spread never sums: the source keeps its own value.
    assert_eq!(two.threat_at(at(500, 500)), n(200));
}

#[test]
fn distances_count_eight_neighbour_steps_capped_at_the_longer_side() {
    let mut station = unit(Side::Own, at(-3500, 3500));
    station.station = true;
    let mut m = map(0);
    m.update(&[], &[], false, Fixed::ZERO);
    assert_eq!(m.distance_to_own_empire(at(0, 0)), 8, "no station: the longer side");
    assert_eq!(m.distance_to_enemy_empire(at(0, 0)), 8);
    m.update(&[station], &[], false, Fixed::ZERO);
    assert_eq!(m.distance_to_own_empire(at(-3500, 3500)), 0);
    assert_eq!(m.distance_to_own_empire(at(-1500, 2500)), 2, "two columns, one row: two steps");
    assert_eq!(m.distance_to_own_empire(at(3500, -3500)), 7);
    assert_eq!(m.own_stations_at(at(-3500, 3500)), 1);
}

#[test]
fn losses_weigh_maximum_shields_and_decay_toward_zero_each_pass() {
    let mut m = map(0);
    m.log_loss(at(500, 500), n(300), Loss::Ours);
    m.log_loss(at(1500, 500), n(40), Loss::Theirs);
    m.log_loss(at(1500, 500), n(25), Loss::Theirs);
    m.log_loss(at(9000, 500), n(25), Loss::Theirs);
    assert_eq!(m.death_differential_at(at(500, 500)), n(-300));
    assert_eq!(m.death_differential_at(at(1500, 500)), n(65));
    m.update(&[], &[], false, n(50));
    assert_eq!(m.death_differential_at(at(500, 500)), n(-250));
    assert_eq!(m.death_differential_at(at(1500, 500)), n(15));
    m.update(&[], &[], false, n(50));
    assert_eq!(m.death_differential_at(at(1500, 500)), Fixed::ZERO, "within one step of zero: zero");
}

#[test]
fn the_main_enemy_base_is_the_first_cell_with_the_most_enemy_stations() {
    let station = |x, z| MapUnit { station: true, ..unit(Side::Other, at(x, z)) };
    let mut m = map(0);
    m.update(&[], &[], false, Fixed::ZERO);
    assert_eq!(m.main_enemy_base(), (at(-3500, 3500), 0), "none: the first cell");
    m.update(&[station(2500, -2500), station(-500, 1500), station(2500, -2500), station(-500, 1500)], &[], false, Fixed::ZERO);
    // Two cells hold two each; row 2 comes before row 6.
    assert_eq!(m.main_enemy_base(), (at(-500, 1500), 2));
}

#[test]
fn explored_ground_and_the_cells_to_explore_next() {
    let mut m = map(0);
    m.mark_explored(at(-3500, 3500));
    m.mark_explored(at(9000, 0));
    m.update(&[], &[], false, Fixed::ZERO);
    assert!(m.is_explored(at(-3500, 3500)));
    assert!(m.must_explore(at(-2500, 2500)), "an unexplored neighbour");
    assert!(!m.must_explore(at(-1500, 3500)) && !m.must_explore(at(-3500, 3500)));
    m.add_exploration_failure(at(-2500, 3500));
    assert_eq!(m.exploration_failures_at(at(-2500, 3500)), 1);
}

#[test]
fn resources_count_objects_with_anything_left() {
    let mut m = map(0);
    m.update(&[], &[at(500, 500), at(600, 600), at(9000, 0)], false, Fixed::ZERO);
    assert_eq!(m.resources_at(at(500, 500)), 2);
    assert_eq!(m.resources_at(at(3500, 500)), 0);
}

#[test]
fn the_pass_falls_on_the_team_slot_of_each_period_in_ai_steps() {
    let me = PlayerId(0);
    // Team 1 (seat 0) with a period of 100 steps: steps 1, 101, ...
    assert!(map_pass_due(AI_STEP_TICKS, 100, me));
    assert!(!map_pass_due(AI_STEP_TICKS + 1, 100, me), "only the step's first tick");
    assert!(map_pass_due(101 * AI_STEP_TICKS, 100, me));
    assert!(!map_pass_due(2 * AI_STEP_TICKS, 100, me));
    assert!(map_pass_due(2 * AI_STEP_TICKS, 100, PlayerId(1)), "the next team one step later");
    assert!(map_pass_due(AI_STEP_TICKS, -100, me), "a negative period acts as its size");
    assert!(!(0..1000).any(|clock| map_pass_due(clock, 0, me)));
}

// The controller: content under a profile, a map with bounds, strategic map settings.

const ME: PlayerId = PlayerId(0);
const FOE: PlayerId = PlayerId(1);
const FRIEND: PlayerId = PlayerId(2);

fn content(profile: Profile, settings: Settings) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile);
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        if u.odf == "fx_frigate" {
            u.attack_power = Some(n(2));
            u.stats.intrinsic_value = Some(n(7));
            let mut marker = u.clone();
            marker.odf = "fx_marker".into();
            marker.fleet_policy.excluded_from_victory = true;
            b = b.unit(marker);
        }
        b = b.unit(u);
    }
    for (odf, class, controlled) in [("fx_pod", "pod", true), ("fx_dumb_pod", "pod", false), ("fx_base", "starbase", true), ("fx_dumb_base", "starbase", false)] {
        let mut u = sta_content::UnitDef::new(odf, class);
        u.controller = controlled.then_some(sta_content::Controller::Starbase);
        u.orders_refused = !controlled;
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap().with_strategic_map(settings))
}

fn settings() -> Settings {
    Settings {
        threat_map_resolution: Some(1000), relaxation_coefficient: Some(Fixed::ZERO), relaxation_cycles: Some(0),
        death_map_resolution: Some(1000), empire_map_resolution: Some(1000), exploration_map_resolution: Some(1000),
        goal_map_resolution: Some(1000),
    }
}

fn controller(db: &Arc<ContentDb>) -> SkirmishController {
    let mut map = MapDef::empty();
    map.bounds = BOUNDS;
    let cfg = SkirmishConfig {
        player: ME, race: "fx".into(), content: Arc::clone(db), home: at(-3500, 3500), enemy_starts: vec![at(3500, -3500)],
        nodes: Vec::new(), map: Some(Arc::new(map)), seed: 3, params: Params::with_plan(Plan::default()),
    };
    SkirmishController::with_period(cfg, PERIOD)
}

fn player(id: PlayerId, relations: Vec<(PlayerId, Relation)>) -> PlayerView {
    PlayerView { crew: None, id, team: TeamId(id.0), resources: vec![Fixed::ZERO; 4], officers: [Fixed::ZERO; 2], eliminated: false, relations }
}

fn view(db: &ContentDb, clock: u64, units: &[(u32, PlayerId, &str, Vec3)]) -> WorldView {
    let unit = |&(id, owner, def, pos): &(u32, PlayerId, &str, Vec3)| UnitView {
        id: EntityId(id), def: db.key(def).unwrap(), owner, pos, heading: (Fixed::ONE, Fixed::ZERO), speed: Fixed::ZERO,
        hull: [n(300); 2], shields: [[n(150); 2]; 4], crew: None, energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    };
    WorldView {
        tick: clock,
        clock,
        units: units.iter().map(unit).collect(),
        players: vec![
            player(ME, vec![(FOE, Relation::Enemy), (FRIEND, Relation::Ally)]),
            player(FOE, vec![(ME, Relation::Enemy), (FRIEND, Relation::Enemy)]),
            player(FRIEND, vec![(ME, Relation::Ally), (FOE, Relation::Enemy)]),
        ],
        // The seat sees only its own units: the map pass counts the rest anyway.
        visibility: vec![(ME, vec![EntityId(1)])],
        ..WorldView::default()
    }
}

/// The first tick of team 1's slot with the plan's initial period of 100 steps.
const SLOT: u64 = AI_STEP_TICKS;

#[test]
fn only_armada_two_family_seats_keep_a_strategic_map() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert!(controller(&content(profile, settings())).strategic_map().is_some(), "{profile:?}");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert!(controller(&content(profile, settings())).strategic_map().is_none(), "{profile:?}");
    }
    // Without the settings file every cell width is missing: no map.
    assert!(controller(&content(Profile::Sta2Classic, Settings::default())).strategic_map().is_none());
}

#[test]
fn the_map_counts_unseen_enemies_on_the_team_slot() {
    let db = content(Profile::Sta2Classic, settings());
    let mut ai = controller(&db);
    let units = [(1, ME, "fx_frigate", at(-3500, 3500)), (2, FOE, "fx_frigate", at(2500, -2500)),
        (3, FRIEND, "fx_frigate", at(500, 500))];
    let mut out = Vec::new();
    ai.think(&view(&db, SLOT - 1, &units), &[], &mut out);
    assert_eq!(ai.strategic_map().unwrap().threat_at(at(2500, -2500)), Fixed::ZERO, "before the slot");
    ai.think(&view(&db, SLOT, &units), &[], &mut out);
    let m = ai.strategic_map().unwrap();
    assert_eq!(m.threat_at(at(2500, -2500)), n(600), "maximum hull 300 x attackPower 2, unseen");
    assert_eq!(m.intrinsic_value_at(at(2500, -2500)), n(7));
    assert_eq!(m.threat_at(at(500, 500)), Fixed::ZERO, "an ally adds nothing");
    // Own and allied craft explore the ground under them.
    assert!(m.is_explored(at(-3500, 3500)) && m.is_explored(at(500, 500)) && !m.is_explored(at(2500, -2500)));
}

#[test]
fn fleet_operations_seats_weigh_shields_and_skip_cloaked_and_death_condition_free_units() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile, settings());
        let mut ai = controller(&db);
        let units = [(1, ME, "fx_frigate", at(-3500, 3500)), (2, FOE, "fx_frigate", at(2500, -2500)),
            (3, FOE, "fx_frigate", at(500, 500)), (4, FOE, "fx_marker", at(-1500, -1500))];
        let mut v = view(&db, SLOT, &units);
        v.cloak_rows = vec![CloakRow { id: EntityId(3), phase: CloakPhase::Engaging, left: 5, total: 10 }];
        ai.think(&v, &[], &mut Vec::new());
        let m = ai.strategic_map().unwrap();
        assert_eq!(m.threat_at(at(2500, -2500)), n(900), "{profile:?}: (300 + 150) x 2");
        assert_eq!(m.threat_at(at(500, 500)), Fixed::ZERO, "{profile:?}: cloaking");
        assert_eq!(m.intrinsic_value_at(at(500, 500)), Fixed::ZERO, "{profile:?}");
        assert_eq!(m.threat_at(at(-1500, -1500)), Fixed::ZERO, "{profile:?}: IamGameToTheDeathCondition = 0");
    }
    // Stock Armada II: hull only, and nothing skipped.
    let db = content(Profile::Sta2Classic, settings());
    let mut ai = controller(&db);
    let mut v = view(&db, SLOT, &[(3, FOE, "fx_frigate", at(500, 500))]);
    v.cloak_rows = vec![CloakRow { id: EntityId(3), phase: CloakPhase::Cloaked, left: 0, total: 10 }];
    ai.think(&v, &[], &mut Vec::new());
    assert_eq!(ai.strategic_map().unwrap().threat_at(at(500, 500)), n(600));
}

#[test]
fn losses_of_the_seat_and_its_allies_count_against_and_enemy_losses_for() {
    let db = content(Profile::Sta2Classic, settings());
    let mut ai = controller(&db);
    let lost = |id, owner, pos| SimEvent::Lost { id: EntityId(id), owner, at: pos, max_shields: n(150) };
    let events = [lost(5, ME, at(500, 500)), lost(6, FRIEND, at(500, 500)), lost(7, FOE, at(1500, 500)),
        lost(8, sta_sim::world::NEUTRAL, at(2500, 500))];
    ai.think(&view(&db, SLOT - 1, &[]), &events, &mut Vec::new());
    let m = ai.strategic_map().unwrap();
    assert_eq!(m.death_differential_at(at(500, 500)), n(-300));
    assert_eq!(m.death_differential_at(at(1500, 500)), n(150));
    assert_eq!(m.death_differential_at(at(2500, 500)), Fixed::ZERO);
}

#[test]
fn a_saved_strategic_map_restores_and_continues_as_before() {
    let db = content(Profile::Fo4, settings());
    let mut ai = controller(&db);
    let units = [(1, ME, "fx_frigate", at(-3500, 3500)), (2, FOE, "fx_frigate", at(2500, -2500))];
    ai.think(&view(&db, SLOT, &units), &[SimEvent::Lost { id: EntityId(9), owner: FOE, at: at(500, 500), max_shields: n(80) }], &mut Vec::new());
    let saved = ai.save_state().unwrap();
    let mut restored = controller(&db);
    restored.restore_state(&saved).unwrap();
    assert_eq!(restored.strategic_map(), ai.strategic_map());
    for clock in SLOT + 1..=SLOT + 100 * AI_STEP_TICKS {
        let v = view(&db, clock, &units);
        ai.think(&v, &[], &mut Vec::new());
        restored.think(&v, &[], &mut Vec::new());
    }
    assert_eq!(restored.strategic_map(), ai.strategic_map());
    // A map of another size does not take the record.
    let mut other = controller(&content(Profile::Fo4, Settings { threat_map_resolution: Some(500), ..settings() }));
    assert!(other.restore_state(&saved).is_err());
}

/// Whatever runs a controller marks the ground under it: a pod and a station too, but none without a controller, and no
/// enemy's.
#[test]
fn everything_with_a_controller_explores_the_ground_under_it() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile, settings());
        let mut ai = controller(&db);
        let units = [(1, ME, "fx_pod", at(-3500, 3500)), (2, ME, "fx_base", at(500, 500)), (3, FRIEND, "fx_pod", at(1500, 500)),
            (4, ME, "fx_dumb_pod", at(-2500, -2500)), (5, ME, "fx_dumb_base", at(-500, -2500)), (6, FOE, "fx_pod", at(2500, -2500))];
        ai.think(&view(&db, 1, &units), &[], &mut Vec::new());
        let m = ai.strategic_map().unwrap();
        assert_eq!(units.map(|(_, _, _, pos)| m.is_explored(pos)), [true, true, true, false, false, false], "{profile:?}");
    }
}
