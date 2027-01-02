//! The founded bases, on invented classes.

use std::sync::Arc;

use sta_content::{Aip, BuildItem, DefRef, MapDef, MapObject, MoveStats, NodeIncome, Profile, StationMining, UnitDef};
use sta_core::{PlayerId, TeamId};
use sta_sim::command::Order;
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

use super::super::strategic_map::Loss;
use super::super::{SkirmishConfig, station_sites};
use super::*;

const SEAT: PlayerId = PlayerId(0);

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// A seat with a rig beside its starbase, and `rows` as its build list.
fn setup(profile: Profile, rows: &[(&str, i64)]) -> (GameSetup, SkirmishController) {
    setup_on(profile, rows, &[])
}

/// [`setup`] with neutral `objects` on the map: `bs_field` and `bs_empty` (dilithium, the latter without any left),
/// `bs_ore` (metal) and `bs_planet`.
fn setup_on(profile: Profile, rows: &[(&str, i64)], objects: &[(&str, Vec3)]) -> (GameSetup, SkirmishController) {
    let station = |odf: &str, class: &str| {
        let mut def = UnitDef::new(odf, class);
        def.race = "test".into();
        def.hull = Fixed::from_int(100);
        def.radius = Fixed::from_int(40);
        def
    };
    let mut rig = UnitDef::new("bs_rig", "constructionrig");
    rig.race = "test".into();
    rig.hull = Fixed::from_int(100);
    rig.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
    rig.build.list = ["bs_sensor", "bs_mine", "bs_core", "bs_market"].map(DefRef::new).to_vec();
    // The mining stations take dilithium and metal.
    let miner = |odf: &str, class: &str| {
        let mut def = station(odf, class);
        def.station_mining = Some(StationMining { multiplier: None, can_handle: Some([true, false, true, false]) });
        def
    };
    let node = |odf: &str, class: &str, resource: u8, amount: i32| {
        let mut def = UnitDef::new(odf, class);
        def.resource = Some(resource);
        def.radius = Fixed::from_int(60);
        let mut income = NodeIncome::default();
        income.amounts[usize::from(resource)] = Some(Fixed::from_int(amount));
        def.node_income = Some(income);
        def
    };
    let content = ContentDb::builder().profile(profile).features(profile.features())
        .unit(rig).unit(station("bs_core", "starbase")).unit(miner("bs_mine", "mining")).unit(station("bs_sensor", "sensor"))
        .unit(miner("bs_market", "trading_station"))
        .unit(node("bs_field", "moon", 0, 1000)).unit(node("bs_empty", "moon", 0, 0)).unit(node("bs_ore", "moon", 2, 1000))
        .unit(node("bs_planet", "planet", 3, 0))
        .build().unwrap().with_strategic_map(sta_content::StrategicMap {
            threat_map_resolution: Some(500), death_map_resolution: Some(500), empire_map_resolution: Some(500),
            exploration_map_resolution: Some(500), goal_map_resolution: Some(500), relaxation_cycles: Some(0),
            ..Default::default()
        });
    let place = |odf: &str, pos| MapObject { odf: odf.into(), owner: Some(0), pos, heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None };
    let mut map = MapDef::empty();
    map.bounds = (Vec3::from_f32([-6000.0, -500.0, -6000.0]), Vec3::from_f32([6000.0, 500.0, 6000.0]));
    map.objects = vec![place("bs_core", v(100, 50)), place("bs_rig", v(350, 50))];
    map.objects.extend(objects.iter().map(|&(odf, pos)| MapObject { owner: None, ..place(odf, pos) }));
    let setup = GameSetup {
        seed: 7, content: Arc::new(content), map: Arc::new(map),
        players: vec![PlayerSetup { id: SEAT, team: TeamId(1), race: "test".into(), control: Control::Ai("skirmish".into()) }],
        options: GameOptions::default(),
    };
    let (plan, _) = Aip::parse("bases.aip", "double resource_distance_multiplier = 100000;\ndouble resource_health_multiplier = 1;\n\
        double resource_dilithium_tendency = 0.5;\ndouble resource_metal_tendency = 0.5;\n");
    let mut cfg = SkirmishConfig::from_setup(&setup, SEAT).unwrap().with_aip(&plan);
    cfg.params.miners = 0;
    cfg.params.build_list = rows.iter().map(|&(unit, base)| BuildItem {
        unit: unit.into(), count: Fixed::from_int(2), base: Some(base), max: None, tech_level: None,
    }).collect();
    (setup, SkirmishController::new(cfg))
}

/// The first planning step of the seat in a real match: its commands and the match.
fn plan_once(setup: &GameSetup, ai: &mut SkirmishController) -> (Sim, Vec<Command>) {
    let mut sim = Sim::from_setup(setup);
    for _ in 0..60 {
        let mut out = Vec::new();
        ai.think(&sim.view(), &[], &mut out);
        let stepped = sim.step(&out);
        assert!(!stepped.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{out:?}");
        if out.iter().any(|c| matches!(c.kind, CommandKind::Order(Order::Build { .. }))) {
            return (sim, out);
        }
    }
    panic!("no station ordered");
}

fn sites(out: &[Command]) -> Vec<Vec3> {
    out.iter().filter_map(|c| match c.kind { CommandKind::BaseSite(at) => Some(at), _ => None }).collect()
}

/// One seat's planner at a table, asked for one station after another.
struct Planner {
    db: Arc<ContentDb>,
    ai: SkirmishController,
    view: WorldView,
    own: Vec<Own>,
    rules: BaseRules,
}

impl Planner {
    fn new(profile: Profile, objects: &[(&str, Vec3)]) -> Self {
        let (setup, ai) = setup_on(profile, &[], objects);
        let view = WorldView::clone(&Sim::from_setup(&setup).view());
        let db = Arc::clone(&setup.content);
        let own = view.units.iter().filter(|unit| unit.owner == SEAT).map(|unit| Own {
            id: unit.id, def: unit.def, pos: unit.pos, role: super::super::role_of(&db, unit.def), finished: true, welding: false,
        }).collect();
        Self { db, ai, view, own, rules: BaseRules::of(profile).unwrap() }
    }

    fn key(&self, odf: &str) -> ContentKey {
        self.db.key(odf).unwrap()
    }

    /// A station `odf` is ordered for base `number`: the base's own site and number afterwards.
    fn order(&mut self, odf: &str, number: usize) -> Option<(usize, Vec3)> {
        let rig = *self.own.iter().find(|own| own.def == self.db.key("bs_rig").unwrap()).unwrap();
        let what = self.key(odf);
        self.ai.choose_base(self.rules, &self.view, &self.own, &rig, what, number);
        self.ai.base_sites.site().map(|at| (self.ai.base_sites.current, at))
    }

    /// A finished station stands at `pos`.
    fn build(&mut self, odf: &str, pos: Vec3) {
        let def = self.key(odf);
        let id = EntityId(900 + self.own.len() as u32);
        self.own.push(Own { id, def, pos, role: super::super::role_of(&self.db, def), finished: true, welding: false });
    }

    /// The seat lost `shields` at `at`.
    fn lose(&mut self, at: Vec3, shields: i32) {
        self.ai.strategic.as_mut().expect("a strategic map").log_loss(at, Fixed::from_int(shields), Loss::Ours);
    }
}

const START: Vec3 = Vec3 { x: Fixed::from_int(100), y: Fixed::ZERO, z: Fixed::from_int(50) };

/// The first base is the starbase nearest the builder; an ordinary station founds no other.
#[test]
fn an_ordinary_station_goes_to_the_base_asked_for_or_stays_at_the_current_one() {
    let mut planner = Planner::new(Profile::Sta2Classic, &[("bs_field", v(2000, 0))]);
    planner.build("bs_core", v(3000, 0));
    assert_eq!(planner.order("bs_sensor", 1), Some((0, START)), "no base of that number is founded for it");
    assert_eq!(planner.order("bs_market", 1), Some((1, v(2000, 0))));
    assert_eq!(planner.order("bs_sensor", 5), Some((1, v(2000, 0))), "it stays at the current base");
    assert_eq!(planner.order("bs_sensor", 0), Some((0, START)));
    assert_eq!(planner.order("bs_sensor", 1), Some((1, v(2000, 0))));
}

/// A starbase founds its base beside the planet nearest the first base, as far from its surface as the rules say.
#[test]
fn a_starbase_founds_a_base_beside_the_nearest_planet() {
    let near = v(-2000, 0);
    let mut planner = Planner::new(Profile::Sta2Classic, &[("bs_planet", v(4000, 4000)), ("bs_planet", near), ("bs_field", v(500, 900))]);
    let (number, at) = planner.order("bs_core", 1).unwrap();
    assert_eq!(number, 1);
    let away = Fixed::from_int(60) + sta_content::CfgRules::DEFAULT_PLANET_BASE_BUILD_BUFFER;
    assert!((dist(at, near) - away).abs() < Fixed::ONE, "{at:?}");
    // The nearest planet now has a base; it came into the world after the other one, which is still seen.
    let (number, at) = planner.order("bs_core", 2).unwrap();
    assert_eq!(number, 2);
    assert!((dist(at, v(4000, 4000)) - away).abs() < Fixed::ONE, "{at:?}");
    // Both have one: a resource object.
    assert_eq!(planner.order("bs_core", 3), Some((2, at)), "this starbase handles no resource, so it founds nothing");
}

/// The search over the planets ends at the first one that has a base, in the order they came into the world.
#[test]
fn a_planet_with_a_base_hides_the_later_ones() {
    let mut planner = Planner::new(Profile::Sta2Classic, &[("bs_planet", v(-2000, 0)), ("bs_planet", v(4000, 4000))]);
    assert_eq!(planner.order("bs_core", 1).unwrap().0, 1);
    assert_eq!(planner.order("bs_core", 2).unwrap().0, 1, "no second base");
}

/// A mining station founds its base at the resource the team is shortest of, near base 0 rather than far, away from
/// the other bases, and only where something is left; Roots' takes an empty one.
#[test]
fn a_mining_station_founds_a_base_at_the_best_resource() {
    let field = v(2000, 0);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut planner = Planner::new(profile, &[("bs_field", v(5000, 5000)), ("bs_field", field), ("bs_field", v(2300, 0))]);
        assert_eq!(planner.order("bs_mine", 1), Some((1, field)), "{profile:?}");
        assert_eq!(planner.order("bs_mine", 2), Some((2, v(5000, 5000))), "{profile:?}: the third is too near the second base");
        assert_eq!(planner.order("bs_mine", 3), Some((2, v(5000, 5000))), "{profile:?}: nothing left to found one at");

        // Rich in dilithium, short of metal.
        let mut planner = Planner::new(profile, &[("bs_field", field), ("bs_ore", v(-4000, 0))]);
        let seat = planner.view.players.iter_mut().find(|player| player.id == SEAT).unwrap();
        seat.resources = [9000, 0, 0, 0].map(Fixed::from_int).to_vec();
        // Roots does not ask what the resource object holds: the nearer one scores higher.
        let founded = if profile == Profile::Fo4 { field } else { v(-4000, 0) };
        assert_eq!(planner.order("bs_mine", 1), Some((1, founded)), "{profile:?}");
    }
    let near_only_empty = [("bs_empty", field)];
    assert_eq!(Planner::new(Profile::Sta2Classic, &near_only_empty).order("bs_mine", 1), Some((0, START)));
    assert_eq!(Planner::new(Profile::Fo4, &near_only_empty).order("bs_mine", 1), Some((1, field)));
}

/// A second mining station at a base that has one founds the next free base.
#[test]
fn a_mining_station_at_a_base_that_has_one_founds_another() {
    let mut planner = Planner::new(Profile::Fo4, &[("bs_field", v(2000, 0))]);
    planner.order("bs_sensor", 0);
    assert_eq!(planner.order("bs_mine", 0), Some((0, START)), "the first belongs to the first base");
    planner.build("bs_mine", v(400, 50));
    assert_eq!(planner.order("bs_mine", 0), Some((1, v(2000, 0))));
    assert_eq!(planner.order("bs_sensor", 0), Some((0, START)));
}

/// A trading station founds the base it is asked for, but is no mining station of a base: neither its
/// own order nor a later mining station's moves on to a free number for it (read from the executable,
/// static).
#[test]
fn a_trading_station_founds_a_base_and_does_not_count_as_its_mining_station() {
    let mut planner = Planner::new(Profile::Fo4, &[("bs_field", v(2000, 0)), ("bs_field", v(-3000, 0))]);
    assert_eq!(planner.order("bs_market", 1), Some((1, v(2000, 0))));
    planner.build("bs_market", v(2000, 0));
    assert_eq!(planner.order("bs_mine", 1), Some((1, v(2000, 0))), "the base has no mining station yet");
}

/// The table holds ten bases, Roots' eleven.
#[test]
fn numbers_past_the_table_found_nothing() {
    for (profile, slots) in [(Profile::Sta2Classic, 10), (Profile::Fo3, 10), (Profile::FleetOps4, 10), (Profile::Fo4, 11)] {
        let mut planner = Planner::new(profile, &[("bs_field", v(2000, 0))]);
        assert_eq!(planner.order("bs_mine", slots), Some((0, START)), "{profile:?}");
        assert_eq!(planner.order("bs_mine", slots - 1), Some((slots - 1, v(2000, 0))), "{profile:?}");
    }
}

/// A base where the seat lost more than it can bear is given up while a resource elsewhere is safe; the first base
/// bears more; without any resource object on the map every danger is borne.
#[test]
fn a_base_in_danger_is_given_up() {
    let (field, other) = (v(2000, 0), v(-4000, 0));
    let mut planner = Planner::new(Profile::Sta2Classic, &[("bs_field", field), ("bs_field", other)]);
    assert_eq!(planner.order("bs_mine", 1), Some((1, field)));
    planner.lose(field, 5000);
    assert_eq!(planner.order("bs_sensor", 1), Some((1, field)), "two and a half in danger: it bears that");
    planner.lose(field, 75_000);
    assert_eq!(planner.order("bs_sensor", 1), None, "the lost base was the current one, and nothing founds another");
    assert_eq!(planner.order("bs_mine", 1), Some((1, other)), "a mining station founds it in a safe place");
    planner.lose(START, 90_000);
    assert_eq!(planner.order("bs_sensor", 0), Some((0, START)), "the first base bears that");
    planner.lose(START, 20_000);
    planner.order("bs_sensor", 1);
    assert!(!planner.ai.base_sites.founded.contains_key(&0));

    let mut alone = Planner::new(Profile::Sta2Classic, &[]);
    alone.order("bs_sensor", 0);
    alone.lose(START, 1_000_000);
    assert_eq!(alone.order("bs_sensor", 0), Some((0, START)));
}

/// A side whose every base was given up founds its first base again with the next station order, in danger or not, so
/// it goes on building.
#[test]
fn a_side_without_a_base_founds_the_first_again() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut planner = Planner::new(profile, &[("bs_field", v(-4000, 0))]);
        let (builder, sensor) = (planner.own.iter().find(|own| own.def == planner.key("bs_rig")).unwrap().id, planner.key("bs_sensor"));
        assert_eq!(planner.order("bs_sensor", 0), Some((0, START)), "{profile:?}");
        planner.lose(START, 110_000);
        for _ in 0..3 {
            assert_eq!(planner.order("bs_sensor", 0), None, "{profile:?}: given up");
            assert_eq!(planner.ai.take_base_site(&planner.view, builder, sensor), None, "{profile:?}");
            assert_eq!(planner.order("bs_sensor", 3), Some((0, START)), "{profile:?}: founded again");
            assert!(planner.ai.take_base_site(&planner.view, builder, sensor).is_some(), "{profile:?}");
        }
    }
}

/// With every base given up a mining station still founds the base it is asked for at a resource, base 0 too.
#[test]
fn a_mining_station_founds_base_0_anew_at_a_resource() {
    let field = v(-4000, 0);
    let mut planner = Planner::new(Profile::Sta2Classic, &[("bs_field", field)]);
    planner.order("bs_sensor", 0);
    planner.lose(START, 110_000);
    assert_eq!(planner.order("bs_sensor", 0), None, "given up");
    assert_eq!(planner.order("bs_mine", 0), Some((0, field)));
}

/// A row asks for its `units_to_build`; a higher `m_buildMAX` asks for no more, a lower one for less.
#[test]
fn a_rows_maximum_asks_for_no_more_stations() {
    for (count, max, wanted) in [(1, Some(3), 1), (3, Some(1), 1), (2, Some(-1), 2), (2, None, 2), (2, Some(0), 0)] {
        for standing in 0..3 {
            let (mut setup, mut ai) = setup(Profile::Sta2Classic, &[("bs_sensor", 0)]);
            let row = &mut ai.cfg.params.build_list[0];
            (row.count, row.max) = (Fixed::from_int(count), max);
            let map = Arc::make_mut(&mut setup.map);
            let core = map.objects[0].clone();
            let places = [v(100, 500), v(100, -400)];
            map.objects.extend(places[..standing].iter().map(|&pos| MapObject { odf: "bs_sensor".into(), pos, ..core.clone() }));
            let mut sim = Sim::from_setup(&setup);
            let ordered = (0..60).any(|_| {
                let mut out = Vec::new();
                ai.think(&sim.view(), &[], &mut out);
                sim.step(&out);
                out.iter().any(|c| matches!(c.kind, CommandKind::Order(Order::Build { .. })))
            });
            assert_eq!(ordered, standing < wanted, "count {count} max {max:?} with {standing}");
        }
    }
}

/// Each row of a station asks for its own number of them, at its own base.
#[test]
fn a_later_row_of_the_same_station_goes_to_its_own_base() {
    let field = v(2000, 0);
    let (mut setup, mut ai) = setup_on(Profile::Sta2Classic, &[("bs_market", 0), ("bs_market", 1)], &[("bs_field", field)]);
    let map = Arc::make_mut(&mut setup.map);
    let core = map.objects[0].clone();
    // The first row's two stand already.
    map.objects.extend([v(100, 500), v(100, -400)].map(|pos| MapObject { odf: "bs_market".into(), pos, ..core.clone() }));
    let (_, out) = plan_once(&setup, &mut ai);
    let at = out.iter().find_map(|c| match &c.kind {
        CommandKind::Order(Order::Build { at, .. }) => *at,
        _ => None,
    }).expect("a place");
    assert!(dist(at, field) < Fixed::from_int(600), "{at:?}");
    assert!(ai.base_sites.founded.contains_key(&1), "under the second row's number");
}

/// With no free point on the current base's grid the station goes to the next base's; with none anywhere, nowhere.
#[test]
fn a_full_base_passes_the_station_on_to_the_next() {
    let field = v(2000, 0);
    let mut planner = Planner::new(Profile::Sta2Classic, &[("bs_field", field)]);
    let (builder, sensor) = (planner.own.iter().find(|own| own.def == planner.key("bs_rig")).unwrap().id, planner.key("bs_sensor"));
    planner.order("bs_mine", 1);
    planner.order("bs_sensor", 0);
    let fill = |planner: &mut Planner, number: usize| {
        let points = &mut planner.ai.base_sites.founded.get_mut(&number).unwrap().points;
        (0..station_sites::CELLS).for_each(|n| points.take(n));
    };
    fill(&mut planner, 0);
    let at = planner.ai.take_base_site(&planner.view, builder, sensor).expect("a point at the next base");
    assert!(dist(at, field) < dist(at, START), "{at:?}");
    assert_eq!(planner.ai.base_sites.current, 1);
    fill(&mut planner, 0);
    fill(&mut planner, 1);
    assert_eq!(planner.ai.take_base_site(&planner.view, builder, sensor), None);
}

/// The planner reports its base with the first station it orders, in the same step, and the sim
/// takes the report; the station goes up round that base. Games without the hooks report nothing.
#[test]
fn a_skirmish_step_reports_the_base_its_station_order_is_for() {
    let field = v(2000, 0);
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Sta2Classic] {
        for (row, base) in [(("bs_sensor", 0), START), (("bs_mine", 0), field), (("bs_mine", 1), field), (("bs_market", 1), field)] {
            let (setup, mut ai) = setup_on(profile, &[row], &[("bs_field", field)]);
            let (_, out) = plan_once(&setup, &mut ai);
            let at = out.iter().find_map(|c| match &c.kind {
                CommandKind::Order(Order::Build { at, .. }) => *at,
                _ => None,
            }).expect("a place");
            assert!(dist(at, base) < Fixed::from_int(600), "{profile:?} {row:?}: {at:?}");
            let expected = if profile.has_fo_hook() { vec![base] } else { Vec::new() };
            assert_eq!(sites(&out), expected, "{profile:?} {row:?}");
        }
    }
}

/// A base is founded under the build-list row's number, and a saved planner knows its bases: it does not report the
/// same site again, and goes on as the running one does.
#[test]
fn founded_bases_are_saved_with_the_planner() {
    let (setup, mut ai) = setup_on(Profile::Fo4, &[("bs_mine", 1)], &[("bs_field", v(2000, 0))]);
    plan_once(&setup, &mut ai);
    assert!(ai.base_sites.sent.is_some());
    assert!(ai.base_sites.founded.contains_key(&1), "founded under the row's base number");
    let mut back = SkirmishController::new(ai.cfg.clone());
    back.restore_state(&ai.save_state().unwrap()).unwrap();
    assert_eq!(back.base_sites, ai.base_sites);
}
