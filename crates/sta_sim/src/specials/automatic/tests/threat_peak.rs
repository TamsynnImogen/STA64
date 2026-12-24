//! The temporal weapon's second location score, on the peak of its team's threat map
//! (`crate::threat_peak`).

use sta_content::{Aip, StrategicMap};

use super::*;

const ME: PlayerId = PlayerId(0);
const FOE: PlayerId = PlayerId(1);
const CELL: i64 = 500;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

/// The peak's place as a cast point: the test map reaches from 100 below to 300 above zero.
fn mid(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: n(100), z: n(z) }
}

/// [`temporal_scene`] on a map of threat cells, `edit` changing the enemies' class. Every unit has
/// 1000 hull and 1000 shields; the casters see 1000 units far and their weapon reaches 360.
fn scene_of(profile: Profile, control: Control, power: f64, edit: impl FnOnce(&mut UnitDef)) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    let edge = |y: i32, side: i32| Vec3 { x: n(5000 * side), y: n(y), z: n(5000 * side) };
    let mut map = MapDef::empty();
    map.bounds = (edge(-100, -1), edge(300, 1));
    let (mut sim, db, casters, foe) = scene_on(
        profile, control, true, growing_field(), A2Target::Point, temporal(Some(true)), |_, _| {},
        move |enemy, _| {
            enemy.attack_power = Some(Fixed::from_f64(power));
            edit(enemy);
        },
        map,
    );
    let settings = StrategicMap { threat_map_resolution: Some(CELL), ..StrategicMap::default() };
    let plan = Aip::parse("base.aip", "int recompute_strategy_period = 4;\n").0;
    let db = Arc::new((*db).clone().with_strategic_map(settings).with_base_plan(plan));
    sim.content = Some(db.clone());
    (sim, db, casters, foe)
}

fn peak_scene(profile: Profile, power: f64) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    scene_of(profile, Control::Ai("skirmish".into()), power, |_| {})
}

fn pass(seat: PlayerId) -> Command {
    Command { player: seat, seq: 1, kind: CommandKind::MapPass }
}

fn foe_at(sim: &mut Sim, db: &ContentDb, x: i32, z: i32) -> EntityId {
    sim.spawn_def(db.key("target").unwrap(), FOE, at(x, z), (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn threat(sim: &Sim) -> Option<(Fixed, Fixed, Fixed)> {
    sim.threat_peaks.of(ME).map(|peak| (peak.threat, peak.x, peak.z))
}

/// Out of fire the weapon is cast at the peak's unit, at the map's middle height, scored by the peak:
/// hull times `attackPower` in stock, hull and shields in the Fleet Operations hook games.
#[test]
fn a_temporal_location_special_out_of_fire_is_cast_at_the_threat_peak() {
    for profile in ARMADA_TWO {
        let (mut sim, db, [first, second], _) = peak_scene(profile, 4.0);
        assert!(point_casts(&sim.step(&[])).is_empty(), "{profile:?}: no pass yet");
        let cast = point_casts(&sim.step(&[pass(ME)]));
        assert_eq!(cast, [(first, mid(0, 200)), (second, mid(0, 200))], "{profile:?}");
        let value = if profile == Profile::Sta2Classic { 4000 } else { 8000 };
        assert_eq!(threat(&sim), Some((n(value), n(0), n(200))), "{profile:?}");
        let score = n(value) / n(2000);
        assert_eq!(temporal_utility_of(&sim, &db, first), Some((score, Target::Point(mid(0, 200)))), "{profile:?}");
    }
}

#[test]
fn the_first_temporal_branch_wins_over_the_threat_peak() {
    for profile in ARMADA_TWO {
        let (mut sim, db, [first, second], _) = peak_scene(profile, 4.0);
        foe_at(&mut sim, &db, 60, 240);
        for caster in [first, second] {
            sim.alerts.stamp(caster, sim.clock);
        }
        let mean = Vec3 { x: n(30), y: Fixed::ZERO, z: n(220) };
        assert_eq!(point_casts(&sim.step(&[pass(ME)])), [(first, mean), (second, mean)], "{profile:?}");
        assert!(threat(&sim).is_some(), "{profile:?}: both apply");
    }
}

#[test]
fn a_threat_peak_below_the_minimum_scores_nothing() {
    for (profile, below, enough) in [(Profile::Sta2Classic, 1.25, 1.5), (Profile::Fo4, 0.5, 0.75)] {
        for (power, casts) in [(below, 0), (enough, 2)] {
            let (mut sim, _, _, _) = peak_scene(profile, power);
            assert_eq!(point_casts(&sim.step(&[pass(ME)])).len(), casts, "{profile:?} {power}");
            assert!(threat(&sim).is_some(), "{profile:?} {power}");
        }
    }
}

/// The reach test on the nearest enemy comes first, for this branch too; the peak itself stays where
/// the last pass left it.
#[test]
fn a_threat_peak_draws_no_cast_without_an_enemy_in_reach() {
    let (mut sim, db, [first, _], foe) = peak_scene(Profile::Fo4, 4.0);
    sim.report_map_pass(ME);
    sim.units.get_mut(foe).unwrap().pos = at(0, 300);
    assert_eq!(temporal_utility_of(&sim, &db, first).map(|(_, to)| to), Some(Target::Point(mid(0, 200))), "the last pass");
    // Beyond the weapon's range, but near enough for a ship on high autonomy to look for a cast.
    sim.units.get_mut(foe).unwrap().pos = at(0, 600);
    assert_eq!(temporal_utility_of(&sim, &db, first), None, "out of reach");
    assert!(point_casts(&sim.step(&[])).is_empty(), "out of reach");
    assert!(sim.despawn(foe, None));
    assert_eq!(temporal_utility_of(&sim, &db, first), None, "no enemy");
    assert!(point_casts(&sim.step(&[])).is_empty(), "no enemy");
    assert_eq!(threat(&sim), Some((n(8000), n(0), n(200))));
}

#[test]
fn the_first_of_two_equal_threat_cells_keeps_the_peak() {
    let (mut sim, db, _, _) = peak_scene(Profile::Sta2Classic, 4.0);
    foe_at(&mut sim, &db, 0, 700);
    foe_at(&mut sim, &db, -600, 200);
    sim.report_map_pass(ME);
    assert_eq!(threat(&sim), Some((n(4000), n(0), n(200))));
}

/// Two enemies in a far cell outweigh the near one; the peak is the place of the second, which
/// brought the cell over the others, and the cast flies beyond the weapon's range.
#[test]
fn a_threat_peak_beyond_the_range_is_cast_at() {
    for profile in ARMADA_TWO {
        let (mut sim, db, [first, second], _) = peak_scene(profile, 4.0);
        foe_at(&mut sim, &db, 20, 900);
        foe_at(&mut sim, &db, 40, 940);
        let cast = point_casts(&sim.step(&[pass(ME)]));
        assert_eq!(cast, [(first, mid(40, 940)), (second, mid(40, 940))], "{profile:?}");
    }
}

/// A unit out of the team's sight adds to its cell but never takes the peak.
#[test]
fn an_unseen_unit_raises_its_cell_without_taking_the_peak() {
    let (mut sim, db, _, _) = peak_scene(Profile::Sta2Classic, 4.0);
    foe_at(&mut sim, &db, 0, 950);
    foe_at(&mut sim, &db, 450, 999);
    sim.report_map_pass(ME);
    assert_eq!(threat(&sim), Some((n(4000), n(0), n(200))), "the unseen one comes last");
    let (mut sim, db, _, _) = peak_scene(Profile::Sta2Classic, 4.0);
    foe_at(&mut sim, &db, 450, 999);
    foe_at(&mut sim, &db, 0, 950);
    sim.report_map_pass(ME);
    assert_eq!(threat(&sim), Some((n(8000), n(0), n(950))), "the seen one after it finds the higher sum");
}

/// The Fleet Operations hooks leave a unit in any cloak state, and a class that does not count for
/// victory, out of the pass; stock counts both. The neutral owner's units count everywhere.
#[test]
fn the_hook_games_leave_cloaking_and_uncounted_units_out_of_the_threat() {
    for profile in ARMADA_TWO {
        let stock = profile == Profile::Sta2Classic;
        let (mut sim, _, _, foe) = peak_scene(profile, 4.0);
        sim.specials.cloak.insert(foe, crate::specials::CloakState::Engaging(5));
        sim.report_map_pass(ME);
        assert_eq!(threat(&sim).is_some(), stock, "{profile:?}: cloaking");
        let (mut sim, _, _, _) = scene_of(profile, Control::Ai("skirmish".into()), 4.0, |enemy| enemy.fleet_policy.excluded_from_victory = true);
        sim.report_map_pass(ME);
        assert_eq!(threat(&sim).is_some(), stock, "{profile:?}: uncounted");
        let (mut sim, _, _, foe) = peak_scene(profile, 4.0);
        sim.units.get_mut(foe).unwrap().owner = crate::world::NEUTRAL;
        sim.report_map_pass(ME);
        assert!(threat(&sim).is_some(), "{profile:?}: neutral");
    }
}

/// A human player's team takes its pass on the base plan's slot, and its ships with raised autonomy
/// use it; the seat cannot call for a pass itself.
#[test]
fn a_human_team_takes_its_pass_on_the_base_plans_slot() {
    let (mut sim, _, casters, _) = scene_of(Profile::Fo4, Control::Human, 4.0, |_| {});
    let raise = Command { player: ME, seq: 1, kind: CommandKind::Order(Order::Autonomy {
        units: casters.to_vec(), kind: AutonomyKind::SpecialWeapon, level: AutonomyLevel::High,
    }) };
    assert!(point_casts(&sim.step(&[raise, pass(ME)])).is_empty());
    let mut cast = Vec::new();
    while cast.is_empty() && sim.clock < 30 {
        assert_eq!(threat(&sim), None);
        cast = point_casts(&sim.step(&[]));
    }
    // One AI step is three ticks; seat 0's slot is the second step.
    assert_eq!((sim.clock, cast.len()), (4, 2));
}

/// A computer player that reports its passes has no other; once a script makes the seat human, the
/// base plan's slot counts again.
#[test]
fn a_reporting_computer_team_leaves_the_base_plans_slot() {
    let (mut sim, _, _, foe) = peak_scene(Profile::Fo4, 4.0);
    sim.step(&[pass(ME)]);
    sim.units.get_mut(foe).unwrap().pos = at(0, 300);
    let place = |sim: &Sim| threat(sim).map(|(_, _, z)| z);
    for _ in 0..24 {
        sim.step(&[]);
    }
    assert_eq!(place(&sim), Some(n(200)), "no pass of its own");
    assert!(sim.edit_ai_team(ME, false, true));
    for _ in 0..24 {
        sim.step(&[]);
    }
    assert_eq!(place(&sim), Some(n(300)));
}

/// No peak is kept for content without such a weapon, so its digest does not move.
#[test]
fn content_without_the_weapon_keeps_no_peak() {
    for (profile, flagged) in [(Profile::Fo4, None), (Profile::Sta1Classic, Some(true)), (Profile::Native, Some(true))] {
        let (mut sim, db, _, _) = temporal_scene(profile, true, flagged, 4.0);
        assert!(!db.reads_threat_peak(), "{profile:?}");
        sim.content = Some(Arc::new((*db).clone().with_strategic_map(StrategicMap { threat_map_resolution: Some(CELL), ..StrategicMap::default() })));
        sim.step(&[pass(ME)]);
        assert!(sim.threat_peaks.is_empty(), "{profile:?}");
    }
}

/// The same seed gives the same game, and the peaks are in the digest, the snapshot and a restored
/// game's next steps.
#[test]
fn threat_peaks_are_deterministic_digested_and_saved() {
    let run = || {
        let (mut sim, db, _, _) = peak_scene(Profile::Fo4, 4.0);
        foe_at(&mut sim, &db, 20, 900);
        let digests: Vec<_> = (0..40).map(|i| sim.step(if i == 5 { &[Command { player: PlayerId(0), seq: 1, kind: CommandKind::MapPass }] } else { &[] }).view.digest).collect();
        (sim, db, digests)
    };
    let (mut sim, db, digests) = run();
    assert_eq!(run().2, digests);
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(restored.threat_peaks, sim.threat_peaks);
    assert_eq!(restored.step(&[]).view.digest, sim.step(&[]).view.digest);
    let mut without = sim.clone();
    without.threat_peaks = Default::default();
    assert_ne!(without.digest(), sim.digest());
}

/// A saved peak is refused where the content reads none, for a seat the match does not have and for a
/// report from a seat no computer player runs.
#[test]
fn bad_threat_peak_rows_are_refused() {
    let (mut sim, _, _, _) = peak_scene(Profile::Fo4, 4.0);
    sim.report_map_pass(ME);
    let rows = sim.threat_peaks.rows();
    let load = |rows, valid: &dyn Fn(PlayerId, bool) -> bool| crate::threat_peak::Peaks::from_rows(rows, valid);
    assert_eq!(load(rows.clone(), &|_, _| true), Some(sim.threat_peaks.clone()));
    assert_eq!(load(rows.clone(), &|_, reported| !reported), None);
    assert_eq!(load([rows.clone(), rows].concat(), &|_, _| true), None, "twice the same seat");
    let mut human = scene_of(Profile::Fo4, Control::Human, 4.0, |_| {}).0;
    human.threat_peaks = sim.threat_peaks.clone();
    assert!(Sim::from_snapshot(&human.snapshot(), human.content.clone()).is_err(), "a human seat's report");
}

/// The growing-field cannon's score has a random part from the sim's stream, up to a quarter, drawn
/// only for a weapon ready to fire.
#[test]
fn a_growing_field_score_adds_a_random_part_up_to_a_quarter() {
    let build = || {
        let (mut sim, db, casters, foe) = scene_with_weapon(
            Profile::Fo4, Control::Ai("skirmish".into()), true, growing_field(), A2Target::Point, located(Some(true)),
        );
        sim.step(&[]);
        crowd(&mut sim, &db, foe, [[0.0, 260.0], [60.0, 230.0]]);
        (sim, db, casters)
    };
    let (mut sim, db, [first, _]) = build();
    // Three enemies of the default power at Roots' weight.
    let base = Fixed::from_f64(0.5) * n(3) * Fixed::from_f64(0.2);
    let mut parts = std::collections::BTreeSet::new();
    for _ in 0..200 {
        let part = utility_of(&sim, &db, first).unwrap().0 - base;
        assert!(part >= -Fixed::from_f64(0.001) && part <= Fixed::from_f64(0.251), "{part:?}");
        parts.insert(part);
        sim.rng.next_u64();
    }
    assert!(parts.len() > 150);
    assert!(*parts.first().unwrap() < Fixed::from_f64(0.02) && *parts.last().unwrap() > Fixed::from_f64(0.23));
    // The draws of one choice of `first`: how far the stream moved.
    let choose = |sim: &Sim| {
        let unit = sim.units.get(first).unwrap();
        let situation = Situation {
            caster: unit, enemies: sim.units.iter().filter(|u| u.owner == FOE && u.kind == EntityKind::Craft).collect(),
            allies: Vec::new(), scan: n(1000),
        };
        let mut rng = sim.rng.clone();
        let choice = sim.select_automatic_special(&db, db.unit(unit.def).unwrap(), &situation, Diplomacy::new(&sim.players, &sim.relations), &mut rng);
        (choice.is_some(), rng.next_u64())
    };
    let next = |sim: &Sim, skip: usize| {
        let mut rng = sim.rng.clone();
        (0..=skip).map(|_| rng.next_u64()).last().unwrap()
    };
    let (mut sim, _, _) = build();
    assert_eq!(choose(&sim), (true, next(&sim, 1)), "one draw");
    assert!(point_casts(&sim.step(&[])).iter().any(|(caster, _)| *caster == first));
    assert_eq!(choose(&sim), (false, next(&sim, 0)), "none while the weapon reloads");
}

/// A saved peak is refused by a whole snapshot too: for content without such a weapon, and for a seat
/// the match does not have.
#[test]
fn a_snapshot_with_a_peak_the_match_cannot_have_is_refused() {
    let (mut sim, _, _, _) = peak_scene(Profile::Fo4, 4.0);
    sim.report_map_pass(ME);
    let load = |sim: &Sim| Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).map(|_| ()).map_err(|e| format!("{e:?}"));
    assert_eq!(load(&sim), Ok(()));
    let refused = |sim: &Sim| load(sim).is_err_and(|why| why.contains("threat peaks"));
    let (mut without, db, _, _) = temporal_scene(Profile::Fo4, true, None, 4.0);
    assert!(!db.reads_threat_peak());
    assert_eq!(load(&without), Ok(()));
    without.threat_peaks = sim.threat_peaks.clone();
    assert!(refused(&without), "no such weapon");
    let [(_, row)] = sim.threat_peaks.rows()[..] else { panic!("one row") };
    sim.threat_peaks = crate::threat_peak::Peaks::from_rows(vec![(PlayerId(7), row)], |_, _| true).unwrap();
    assert!(refused(&sim), "no such seat");
}

/// The base plan's period is in the content digest where a weapon reads the peak, and only there.
#[test]
fn the_base_plans_period_is_digested_with_a_weapon_that_reads_the_peak() {
    for profile in ARMADA_TWO {
        for flagged in [None, Some(true)] {
            let db = temporal_scene(profile, true, flagged, 4.0).1;
            let of = |period: i32| {
                let plan = Aip::parse("base.aip", &format!("int recompute_strategy_period = {period};\n")).0;
                (*db).clone().with_base_plan(plan).digest().hash64()
            };
            assert_eq!(of(4) != of(5), flagged.is_some(), "{profile:?} {flagged:?}");
        }
    }
}

/// Without `AItargetLocation` the growing-field cannon is scored once per unit candidate in reach, and
/// draws its random part each time.
#[test]
fn a_growing_field_without_the_location_key_draws_once_per_unit_candidate() {
    let (mut sim, db, [first, _], foe) = scene_with_weapon(
        Profile::Fo4, Control::Ai("skirmish".into()), true, growing_field(), A2Target::Point, located(None),
    );
    crowd(&mut sim, &db, foe, [[0.0, 260.0], [60.0, 230.0]]);
    let unit = sim.units.get(first).unwrap();
    let situation = Situation {
        caster: unit, enemies: sim.units.iter().filter(|u| u.owner == FOE && u.kind == EntityKind::Craft).collect(),
        allies: Vec::new(), scan: n(1000),
    };
    let candidates = situation.enemy_candidates_where(&db, |_| true).into_iter().flatten().count();
    assert!(candidates > 1);
    let (mut rng, mut expected) = (sim.rng.clone(), sim.rng.clone());
    assert!(sim.select_automatic_special(&db, db.unit(unit.def).unwrap(), &situation, Diplomacy::new(&sim.players, &sim.relations), &mut rng).is_some());
    for _ in 0..candidates {
        expected.next_u64();
    }
    assert_eq!(rng.next_u64(), expected.next_u64());
}
