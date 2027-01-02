//! The payment test a client shares with the sim (`afford::first_short`): the refactor of
//! `can_pay` answers as before, and `build_shortfall` names what is short. Authored numbers only.

use std::sync::Arc;

use sta_content::ContentDb;
use sta_core::{Fixed, PlayerId};

use super::afford::{Shortfall, build_shortfall, first_short};
use super::rules::PriceTest;
use super::{can_pay, pay};
use crate::economy::{Economy, RESOURCES};
use crate::view::{PlayerView, WorldView};

const P: PlayerId = PlayerId(3);

fn fx(v: f64) -> Fixed {
    Fixed::from_f64(v)
}

/// The fake content with `fx_station` costing `cost` and `officers`.
fn db(cost: [f64; 4], officers: f64) -> Arc<ContentDb> {
    db_in(sta_content::fake::db().profile(), cost, officers)
}

fn db_in(profile: sta_content::Profile, cost: [f64; 4], officers: f64) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        if u.odf == "fx_station" {
            u.build.cost = cost.iter().map(|c| fx(*c)).collect();
            u.build.officers = fx(officers);
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// The payment test as `can_pay` read before it shared `first_short`.
fn old_can_pay(have: &[Fixed], cost: &[Fixed]) -> bool {
    !cost.iter().enumerate().any(|(i, &c)| c > Fixed::ZERO && have.get(i).is_none_or(|&h| h < c))
}

#[test]
fn can_pay_answers_as_before_over_a_matrix_of_stock_and_cost() {
    let stocks = [[0.0; 4], [10.0, 0.0, 0.0, 0.0], [10.0, 5.0, 5.0, 5.0], [9.5, 40.0, 0.0, 1.0], [100.0, 100.0, 100.0, 100.0]];
    let costs = [[0.0; 4], [10.0, 0.0, 0.0, 0.0], [10.5, 0.0, 0.0, 0.0], [0.0, 6.0, 0.0, 0.0], [9.5, 40.0, 0.0, 1.0], [0.0, 0.0, 0.0, 0.5]];
    for stock in stocks {
        for cost in costs {
            let db = db(cost, 0.0);
            let mut eco = Economy::default();
            let mut s = [Fixed::ZERO; RESOURCES];
            for (i, v) in stock.iter().enumerate() {
                s[i] = fx(*v);
            }
            eco.set_stock(P, s);
            let key = db.key("fx_station").unwrap();
            let have = eco.stock_of(P);
            let scaled = eco.scaled_cost(P, &db.unit(key).unwrap().build.cost);
            assert_eq!(can_pay(&eco, &db, P, key), old_can_pay(&have, &scaled), "stock {stock:?} cost {cost:?}");
        }
    }
}

#[test]
fn first_short_is_the_first_resource_above_the_stock_and_ignores_zero_costs() {
    let have = [fx(10.0), fx(0.0)];
    assert_eq!(first_short(PriceTest::Exact, &have, &[fx(10.0), fx(0.0)]), None);
    assert_eq!(first_short(PriceTest::Exact, &have, &[fx(11.0), fx(1.0)]), Some(0));
    assert_eq!(first_short(PriceTest::Exact, &have, &[fx(0.0), fx(1.0)]), Some(1));
    assert_eq!(first_short(PriceTest::Exact, &have, &[fx(0.0), fx(0.0), fx(1.0)]), Some(2), "a slot the stock does not hold is short");
    assert_eq!(first_short(PriceTest::Exact, &have, &[fx(0.0), fx(0.0), fx(0.0)]), None);
}

/// The Armada II family starts a build that lacks up to half a unit of dilithium and takes what is there; every other
/// resource, and the other games, need the whole price. The client's answer is the same.
#[test]
fn a_build_may_lack_half_a_unit_of_dilithium_in_the_armada_two_family() {
    use sta_content::Profile;
    for profile in Profile::ALL {
        let db = db_in(profile, [20.0, 0.0, 6.0, 0.0], 0.0);
        let key = db.key("fx_station").unwrap();
        let dilithium_spare = profile.is_armada2();
        for (stock, starts) in [([19.5, 0.0, 6.0, 0.0], dilithium_spare), ([19.25, 0.0, 6.0, 0.0], false), ([20.0, 0.0, 5.75, 0.0], false)] {
            let mut eco = Economy::default();
            eco.set_stock(P, stock.map(fx));
            let label = format!("{profile:?} {stock:?}");
            assert_eq!(shortfall(&db, &view(stock, [0.0, 0.0]), key).is_none(), starts, "{label}");
            assert_eq!(can_pay(&eco, &db, P, key), starts, "{label}");
            let units = crate::world::Entities::default();
            assert_eq!(pay(&mut eco, &db, &units, P, key), starts, "{label}");
            let left = if starts { [0.0; 4] } else { stock };
            assert_eq!(eco.stock_of(P)[..4], left.map(fx), "{label}");
        }
    }
}

/// A race whose builds take no crew (`usesCrew = 0`) starts with an empty crew pool, pays none and gets none back; its
/// client answers the same.
#[test]
fn a_race_that_uses_no_crew_starts_without_any() {
    use sta_content::Profile;
    for profile in [Profile::FleetOps4, Profile::Fo4] {
        let db = db_in(profile, [20.0, 0.0, 0.0, 0.0], 0.0);
        let key = db.key("fx_station").unwrap();
        assert!(db.unit(key).unwrap().crew > Fixed::ZERO);
        for crew_free in [false, true] {
            let mut eco = Economy::default();
            eco.set_stock(P, [20.0, 0.0, 0.0, 0.0].map(fx));
            eco.set_personnel(P, Some(Fixed::ZERO), None);
            eco.set_seat_rule(P, sta_content::SeatRaceRule { crew_free, ..Default::default() });
            let seat = PlayerView { crew: Some(Fixed::ZERO), ..view([20.0, 0.0, 0.0, 0.0], [0.0, 0.0]) };
            let view = WorldView { players: vec![seat], cost_rules: eco.cost_rule_rows([P].into_iter()), ..WorldView::default() };
            let label = format!("{profile:?}, crew free {crew_free}");
            assert_eq!(build_shortfall(&db, &view, P, key), (!crew_free).then_some(Shortfall::Crew), "{label}");
            let units = crate::world::Entities::default();
            assert_eq!(pay(&mut eco, &db, &units, P, key), crew_free, "{label}");
            assert_eq!(eco.crew_of(P), Some(Fixed::ZERO), "{label}");
            if crew_free {
                super::refund(&mut eco, &db, &units, P, key);
                assert_eq!(eco.crew_of(P), Some(Fixed::ZERO), "{label}: nothing to give back");
            }
        }
    }
}

fn view(have: [f64; 4], officers: [f64; 2]) -> PlayerView {
    PlayerView {
        crew: None,
        id: P,
        team: sta_core::TeamId(1),
        resources: have.iter().map(|v| fx(*v)).collect(),
        officers: officers.map(fx),
        eliminated: false,
        relations: Vec::new(),
    }
}

/// [`build_shortfall`] for `p`, the one player of a view without cost rules.
fn shortfall(db: &ContentDb, p: &PlayerView, key: sta_core::ContentKey) -> Option<Shortfall> {
    build_shortfall(db, &WorldView { players: vec![p.clone()], ..WorldView::default() }, P, key)
}

/// A client's answer is the sim's at any price: the unit cost modifier, a computer seat's
/// handicap, a resource the race does not use and a race free of latinum.
#[test]
fn the_client_test_answers_as_the_sim_charges() {
    let free_of_latinum = sta_content::SeatRaceRule { latinum_scale: Fixed::ZERO, ..Default::default() };
    let no_metal = sta_content::SeatRaceRule { unused: [false, false, true, false], ..Default::default() };
    // Prices and stocks around them; the listed cost is 20 dilithium, 10 latinum, 6 metal.
    let cases = [
        (None, None, None, [20.0, 10.0, 6.0, 0.0], None),
        (Some(0.5f32), None, None, [10.0, 5.0, 3.0, 0.0], None),
        (Some(0.5), None, None, [9.0, 5.0, 3.0, 0.0], Some(Shortfall::Resource(0))),
        (Some(1.5), None, None, [20.0, 10.0, 6.0, 0.0], Some(Shortfall::Resource(0))),
        (Some(1.5), None, None, [30.0, 15.0, 9.0, 0.0], None),
        (Some(1.5), Some(0.5f32), None, [15.0, 7.0, 4.0, 0.0], None),
        (None, None, Some(free_of_latinum), [20.0, 0.0, 6.0, 0.0], None),
        (None, None, Some(no_metal), [20.0, 10.0, 0.0, 0.0], None),
    ];
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
        let db = db_in(profile, [20.0, 10.0, 6.0, 0.0], 0.0);
        let key = db.key("fx_station").unwrap();
        for (unit, handicap, rule, stock, want) in &cases {
            let mut eco = Economy::default();
            eco.set_stock(P, stock.map(fx));
            eco.set_unit_cost(unit.map(f32::to_bits));
            eco.set_ai_cost(handicap.iter().map(|h| (P, h.to_bits())).collect());
            if let Some(rule) = rule {
                eco.set_seat_rule(P, *rule);
            }
            let view = WorldView { players: vec![view(*stock, [0.0, 0.0])], cost_rules: eco.cost_rule_rows([P].into_iter()), ..WorldView::default() };
            let label = format!("{profile:?}: {unit:?} {handicap:?} {rule:?} {stock:?}");
            assert_eq!(build_shortfall(&db, &view, P, key), *want, "{label}");
            assert_eq!(can_pay(&eco, &db, P, key), want.is_none(), "{label}");
        }
    }
}

#[test]
fn build_shortfall_names_resources_first_then_officers_outside_the_armada_two_family() {
    let db = db([20.0, 0.0, 3.0, 0.0], 4.0);
    let key = db.key("fx_station").unwrap();
    assert_eq!(shortfall(&db, &view([20.0, 0.0, 3.0, 0.0], [0.0, 0.0]), key), None);
    assert_eq!(shortfall(&db, &view([19.0, 0.0, 0.0, 0.0], [0.0, 0.0]), key), Some(Shortfall::Resource(0)));
    assert_eq!(shortfall(&db, &view([20.0, 0.0, 2.0, 0.0], [0.0, 0.0]), key), Some(Shortfall::Resource(2)));
    assert_eq!(shortfall(&db, &view([20.0, 0.0, 3.0, 0.0], [2.0, 5.0]), key), Some(Shortfall::Officers), "2 + 4 is over 5");
    assert_eq!(shortfall(&db, &view([20.0, 0.0, 3.0, 0.0], [1.0, 5.0]), key), None, "1 + 4 fits 5");
    assert_eq!(shortfall(&db, &view([20.0, 0.0, 3.0, 0.0], [9.0, 0.0]), key), None, "a limit of 0 is no cap");
}

/// The Armada II family names what its start tests first: dilithium, officers, crew, then the other
/// resources, as the refused start does ([`super::afford::start_shortfall`]).
#[test]
fn build_shortfall_names_what_the_start_lacks_first_in_the_armada_two_family() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = db_in(profile, [20.0, 5.0, 3.0, 2.0], 4.0);
        let key = db.key("fx_station").unwrap();
        let need = f64::from(db.unit(key).unwrap().crew.to_f32());
        let ask = |have, officers, crew| shortfall(&db, &PlayerView { crew: Some(fx(crew)), ..view(have, officers) }, key);
        let (full, few) = ([0.0, 9.0], [2.0, 5.0]);
        assert_eq!(ask([19.0, 0.0, 0.0, 0.0], few, need - 1.0), Some(Shortfall::Resource(0)), "{profile:?}");
        assert_eq!(ask([20.0, 0.0, 0.0, 0.0], few, need - 1.0), Some(Shortfall::Officers), "{profile:?}");
        assert_eq!(ask([20.0, 0.0, 0.0, 0.0], full, need - 1.0), Some(Shortfall::Crew), "{profile:?}");
        assert_eq!(ask([20.0, 0.0, 0.0, 0.0], full, need), Some(Shortfall::Resource(1)), "{profile:?}");
        assert_eq!(ask([20.0, 5.0, 0.0, 0.0], full, need), Some(Shortfall::Resource(2)), "{profile:?}");
        assert_eq!(ask([20.0, 5.0, 3.0, 0.0], full, need), Some(Shortfall::Resource(3)), "{profile:?}");
        assert_eq!(ask([20.0, 5.0, 3.0, 2.0], full, need), None, "{profile:?}");
    }
    let db = db_in(Profile::Sta1Classic, [20.0, 0.0, 3.0, 0.0], 4.0);
    let key = db.key("fx_station").unwrap();
    assert_eq!(shortfall(&db, &view([20.0, 0.0, 0.0, 0.0], [2.0, 5.0]), key), Some(Shortfall::Resource(2)), "Armada I keeps its order");
}

/// The Armada II family names a crew shortfall after dilithium: the station's `crewCost` above
/// the team crew, a team below zero even for a cost of 0. Native and a seat without a crew pool
/// are not tested.
#[test]
fn build_shortfall_names_the_crew_in_the_armada_two_family() {
    let with_crew = |crew: Option<f64>| PlayerView { crew: crew.map(fx), ..view([20.0, 0.0, 0.0, 0.0], [0.0, 0.0]) };
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
        let db = db_in(profile, [20.0, 0.0, 0.0, 0.0], 0.0);
        let key = db.key("fx_station").unwrap();
        let crew = f64::from(db.unit(key).unwrap().crew.to_f32());
        assert_eq!(shortfall(&db, &with_crew(Some(crew)), key), None, "{profile:?}");
        assert_eq!(shortfall(&db, &with_crew(Some(crew - 1.0)), key), Some(Shortfall::Crew), "{profile:?}");
        assert_eq!(shortfall(&db, &with_crew(None), key), None, "{profile:?}");
        let short = PlayerView { crew: Some(fx(crew - 1.0)), ..view([19.0, 0.0, 0.0, 0.0], [0.0, 0.0]) };
        assert_eq!(shortfall(&db, &short, key), Some(Shortfall::Resource(0)), "{profile:?}: dilithium first");
    }
    let db = db([20.0, 0.0, 0.0, 0.0], 0.0);
    assert_eq!(shortfall(&db, &with_crew(Some(0.0)), db.key("fx_station").unwrap()), None, "Native");
}
