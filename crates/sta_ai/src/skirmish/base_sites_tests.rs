//! The founded bases, on invented classes.

use std::sync::Arc;

use sta_content::{BuildItem, DefRef, MapDef, MapObject, MoveStats, Profile, UnitDef};
use sta_core::{PlayerId, TeamId};
use sta_sim::command::Order;
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

use super::super::SkirmishConfig;
use super::*;

const SEAT: PlayerId = PlayerId(0);

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

#[test]
fn an_order_makes_its_base_current_and_founds_it_when_it_is_not_there() {
    let mut bases = BaseSites::default();
    assert_eq!(bases.site(), None, "nothing founded yet");
    // An ordinary station founds only the very first base.
    bases.order(0, v(10, 0), None);
    assert_eq!(bases.site(), Some(v(10, 0)));
    bases.order(1, v(99, 9), None);
    assert_eq!(bases.site(), Some(v(10, 0)), "no base of that number: the current one stays");
    bases.order(1, v(99, 9), Some(v(500, 0)));
    assert_eq!(bases.site(), Some(v(500, 0)), "the latest founded");
    bases.order(0, v(99, 9), Some(v(700, 0)));
    assert_eq!(bases.site(), Some(v(10, 0)), "an order for the first base goes back to it and founds nothing");
    bases.order(1, v(99, 9), None);
    assert_eq!(bases.site(), Some(v(500, 0)));
    bases.order(NUMBERS, v(99, 9), Some(v(900, 0)));
    assert_eq!(bases.site(), Some(v(500, 0)), "numbers past the table found nothing");
}

/// A seat with two rigs beside its starbase, and `rows` as its build list.
fn setup(profile: Profile, rows: &[(&str, i64)]) -> (GameSetup, SkirmishController) {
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
    let content = ContentDb::builder().profile(profile).features(profile.features())
        .unit(rig).unit(station("bs_core", "starbase")).unit(station("bs_mine", "mining")).unit(station("bs_sensor", "sensor"))
        .unit(station("bs_market", "trading_station"))
        .build().unwrap();
    let place = |odf: &str, pos| MapObject { odf: odf.into(), owner: Some(0), pos, heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None };
    let mut map = MapDef::empty();
    map.bounds = (Vec3::from_f32([-6000.0, -500.0, -6000.0]), Vec3::from_f32([6000.0, 500.0, 6000.0]));
    map.objects = vec![place("bs_core", v(100, 50)), place("bs_rig", v(350, 50))];
    let setup = GameSetup {
        seed: 7, content: Arc::new(content), map: Arc::new(map),
        players: vec![PlayerSetup { id: SEAT, team: TeamId(1), race: "test".into(), control: Control::Ai("skirmish".into()) }],
        options: GameOptions::default(),
    };
    let mut cfg = SkirmishConfig::from_setup(&setup, SEAT).unwrap();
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

/// The planner reports its base with the first station it orders, in the same step, and the sim
/// takes the report: the starbase it starts with for an ordinary station, the new station's own
/// place for one that founds a base. Games without the hooks report nothing.
#[test]
fn a_skirmish_step_reports_the_base_its_station_order_is_for() {
    let start = v(100, 50);
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Sta2Classic] {
        for (row, founds) in [(("bs_sensor", 0), false), (("bs_mine", 0), true), (("bs_mine", 1), true), (("bs_core", 1), true), (("bs_market", 1), true)] {
            let (setup, mut ai) = setup(profile, &[row]);
            let (_, out) = plan_once(&setup, &mut ai);
            let at = out.iter().find_map(|c| match &c.kind {
                CommandKind::Order(Order::Build { at, .. }) => *at,
                _ => None,
            }).expect("a place");
            let expected = if founds { Vec3 { y: Fixed::ZERO, ..at } } else { start };
            let expected = if profile.has_fo_hook() { vec![expected] } else { Vec::new() };
            assert_eq!(sites(&out), expected, "{profile:?} {row:?}");
        }
    }
}

/// A base is founded under the build-list row's number, and a saved planner knows its bases: it does not report the same site again, and goes on as the
/// running one does.
#[test]
fn founded_bases_are_saved_with_the_planner() {
    let (setup, mut ai) = setup(Profile::Fo4, &[("bs_core", 1)]);
    plan_once(&setup, &mut ai);
    assert!(ai.base_sites.sent.is_some());
    assert!(ai.base_sites.founded.contains_key(&1), "founded under the row's base number");
    let mut back = SkirmishController::new(ai.cfg.clone());
    back.restore_state(&ai.save_state().unwrap()).unwrap();
    assert_eq!(back.base_sites, ai.base_sites);
}

/// A second mining station at a base that has one founds the next free base at its own place.
#[test]
fn a_mining_station_at_a_base_that_has_one_founds_another() {
    let (setup, mut ai) = setup(Profile::Fo4, &[]);
    let key = |odf: &str| setup.content.key(odf).unwrap();
    let unit = |id, odf: &str, pos| Own {
        id: EntityId(id), def: key(odf), pos, role: super::super::role_of(&setup.content, key(odf)), finished: true, welding: false,
    };
    let rig = unit(1, "bs_rig", v(350, 50));
    let mut own = vec![rig, unit(2, "bs_core", v(100, 50)), unit(3, "bs_core", v(3000, 0))];
    let mut out = Vec::new();
    ai.note_station_order(&own, &rig, key("bs_sensor"), 0, v(200, 0), &mut out);
    ai.note_station_order(&own, &rig, key("bs_mine"), 0, v(400, 50), &mut out);
    assert_eq!(sites(&out), [v(100, 50)], "the nearest starbase; the first mining station belongs to it");
    own.push(unit(4, "bs_mine", v(400, 50)));
    ai.note_station_order(&own, &rig, key("bs_mine"), 0, v(-900, 0), &mut out);
    assert_eq!(sites(&out), [v(100, 50), v(-900, 0)]);
    // Back at the first base.
    ai.note_station_order(&own, &rig, key("bs_sensor"), 0, v(200, 0), &mut out);
    assert_eq!(sites(&out), [v(100, 50), v(-900, 0), v(100, 50)]);
}

/// A trading station founds the base it is asked for, but is no mining station of a base: neither its
/// own order nor a later mining station's moves on to a free number for it (read from the executable,
/// static).
#[test]
fn a_trading_station_founds_a_base_and_does_not_count_as_its_mining_station() {
    let (setup, mut ai) = setup(Profile::Fo4, &[]);
    let key = |odf: &str| setup.content.key(odf).unwrap();
    let unit = |id, odf: &str, pos| Own {
        id: EntityId(id), def: key(odf), pos, role: super::super::role_of(&setup.content, key(odf)), finished: true, welding: false,
    };
    let rig = unit(1, "bs_rig", v(350, 50));
    let own = vec![rig, unit(2, "bs_core", v(100, 50)), unit(3, "bs_market", v(900, 0))];
    let mut out = Vec::new();
    ai.note_station_order(&own, &rig, key("bs_market"), 1, v(900, 0), &mut out);
    assert_eq!(sites(&out), [v(900, 0)]);
    ai.note_station_order(&own, &rig, key("bs_mine"), 1, v(950, 0), &mut out);
    assert_eq!(sites(&out), [v(900, 0)], "the base has no mining station yet");
}
