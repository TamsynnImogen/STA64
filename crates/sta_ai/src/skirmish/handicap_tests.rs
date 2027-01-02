//! A computer seat's cost handicap in the planner's affordability check, over the fake content
//! (made up for tests: no game data).

use sta_content::{BuildItem, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Order};
use sta_sim::view::{CostRule, PlayerView, UnitFlags, UnitView, WorldView};

use super::{Params, SkirmishConfig, SkirmishController};

const ME: PlayerId = PlayerId(0);

/// What the seat orders built when it holds `dilithium`, and its cost handicap is `factor` (none: 1).
fn builds(dilithium: i32, factor: Option<f32>) -> Vec<sta_core::ContentKey> {
    let rule = factor.map(|f| CostRule { factor: Some(f.to_bits()), ..plain_rule() });
    builds_in(Profile::Sta2Classic, dilithium, None, rule, None)
}

/// The cost rule of a seat that pays every class's own price.
fn plain_rule() -> CostRule {
    CostRule { player: ME, latinum_scale: Fixed::ONE, unused: vec![false; 4], factor: None, unit_cost: None, crew_free: false }
}

/// What the seat orders built when it holds `dilithium` and `crew` (none: no crew pool) under `rule`.
fn builds_in(profile: Profile, dilithium: i32, crew: Option<i32>, rule: Option<CostRule>, extra_credits: Option<(i32, i32)>) -> Vec<sta_core::ContentKey> {
    let fake = sta_content::fake::db();
    let mut b = sta_content::ContentDb::builder().profile(profile).features(fake.features().clone());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut unit = u.clone();
        if unit.odf == "fx_frigate"
            && let Some((price, _)) = extra_credits {
            unit.build.cost.resize(8, Fixed::ZERO);
            unit.build.cost[6] = Fixed::from_int(price);
        }
        b = b.unit(unit);
    }
    let db = std::sync::Arc::new(b.build().unwrap());
    let yard = db.key("fx_yard").unwrap();
    // The fake frigate costs 250 dilithium.
    let params = Params {
        build_list: vec![BuildItem { unit: "fx_frigate".into(), count: Fixed::ONE, base: None, max: None, tech_level: None }],
        ..Params::default()
    };
    let cfg = SkirmishConfig {
        player: ME, race: "fx".into(), content: db, home: Vec3::ZERO, enemy_starts: Vec::new(),
        nodes: Vec::new(), map: None, seed: 1, params,
    };
    let mut resources = vec![Fixed::from_int(dilithium), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO];
    if let Some((_, have)) = extra_credits {
        resources.extend([Fixed::ZERO, Fixed::ZERO, Fixed::from_int(have), Fixed::ZERO]);
    }
    let me = PlayerView {
        crew: crew.map(Fixed::from_int), id: ME, team: TeamId(0),
        resources,
        officers: [Fixed::ZERO; 2], eliminated: false, relations: Vec::new(),
    };
    let unit = UnitView {
        id: EntityId(1), def: yard, owner: ME, pos: Vec3::ZERO, heading: (Fixed::ONE, Fixed::ZERO),
        speed: Fixed::ZERO, hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None,
        autonomy: None, flags: UnitFlags::SELECTABLE, progress: None,
    };
    let rows: Vec<CostRule> = rule.into_iter().collect();
    let view = WorldView { units: vec![unit], cost_rules: rows, ..WorldView::default() };
    let mut ai = SkirmishController::new(cfg);
    let mut out: Vec<Command> = Vec::new();
    ai.plan(&view, &me, &mut out, true);
    out.iter().filter_map(|c| match &c.kind {
        CommandKind::Order(Order::Build { what, .. }) => Some(*what),
        _ => None,
    }).collect()
}

#[test]
fn a_seat_with_a_cost_handicap_below_one_orders_what_its_handicapped_cost_covers() {
    // 150 covers half of 250 but not 250.
    assert!(builds(150, None).is_empty(), "unscaled, the frigate is out of reach");
    assert_eq!(builds(150, Some(0.5)).len(), 1, "at half cost the frigate is affordable");
}

#[test]
fn a_seat_with_a_cost_handicap_above_one_waits_for_its_handicapped_cost() {
    assert_eq!(builds(300, None).len(), 1);
    assert!(builds(300, Some(2.0)).is_empty(), "at double cost 300 is not enough");
}

#[test]
fn a_seat_whose_race_pays_no_crew_builds_with_an_empty_crew_pool() {
    let free = CostRule { crew_free: true, ..plain_rule() };
    for profile in [Profile::FleetOps4, Profile::Fo4] {
        assert!(builds_in(profile, 300, Some(0), None, None).is_empty(), "{profile:?}: no crew for the frigate");
        assert_eq!(builds_in(profile, 300, Some(0), Some(free.clone()), None).len(), 1, "{profile:?}");
    }
}

#[test]
fn a_seat_orders_the_ship_only_when_its_independent_credits_cover_the_price() {
    let builds = |credits| builds_in(Profile::FleetOps4, 300, None, None, Some((7, credits)));
    assert!(builds(6).is_empty());
    assert_eq!(builds(7).len(), 1);
}
