//! What each game gets. What a rule does in a running match is tested beside the code that asks for it.

use sta_content::Profile::{self, *};

use super::*;

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

const ARMADA_2_FAMILY: [Profile; 4] = [Fo4, FleetOps4, Fo3, Sta2Classic];
const FLEET_OPS_HOOKS: [Profile; 3] = [Fo4, FleetOps4, Fo3];

#[test]
fn each_game_gets_what_works_under_a_cloak() {
    let under = |test: fn(&UnderCloak) -> bool| games(|p| test(&UnderCloak::of(p)));
    assert_eq!(under(|r| r.point_defence_ignores_the_hold), ARMADA_2_FAMILY);
    assert_eq!(under(|r| r.point_defence_asks_the_gate), ARMADA_2_FAMILY);
    assert_eq!(under(|r| r.boosts_and_auras_run_on), ARMADA_2_FAMILY);
    assert_eq!(under(|r| r.engage_switches_off), ARMADA_2_FAMILY);
    assert_eq!(under(|r| r.hold_is_renewed), ARMADA_2_FAMILY);
    assert_eq!(under(|r| r.destroyed_weapons_wait_for_whole), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_what_ends_an_engage() {
    assert_eq!(games(|p| EndsAnEngage::of(p).a_decloak_order), FLEET_OPS_HOOKS);
    // Armada I and Native: a nebula ends an engage that a decloak order does not (docs/todo/odf-cloak-sweep.md).
    assert_eq!(games(|p| EndsAnEngage::of(p).a_nebula), games(|p| p != Sta2Classic));
}

#[test]
fn each_game_gets_its_other_cloak_rules() {
    assert_eq!(games(mines_skip_a_changing_cloak), ARMADA_2_FAMILY);
    assert_eq!(games(a_stepless_cloak_engages_at_once), [Fo4]);
    assert_eq!(games(|p| fire_from_cloak_class(p).is_some()), [Fo4]);
    assert_eq!(games(a_free_attack_decloaks), [Fo4]);
    assert_eq!(games(a_computers_full_cloak_skips_the_recloak_wait), FLEET_OPS_HOOKS);
}

#[test]
fn each_game_gets_its_computers_cloak() {
    assert_eq!(games(|p| computer_cloak(p).is_some()), ARMADA_2_FAMILY);
    assert_eq!(games(|p| computer_cloak(p).is_some_and(|rule| rule.shows_itself_for_allies)), [Fo4]);
    assert_eq!(games(|p| computer_cloak(p).is_some_and(|rule| rule.quiet == 3 * u64::from(sta_core::TICK_HZ))), [Fo4]);
}

/// A rule without a class lets no unit fire, not even one without the key.
#[test]
fn a_unit_fires_from_a_full_cloak_only_by_its_class() {
    let mut def = UnitDef::new("ship", "cruiser");
    for (key, class, fires) in [(None, None, false), (Some(7), None, false), (None, Some(7), false), (Some(8), Some(7), false), (Some(7), Some(7), true)] {
        def.stats.avoidance_class = key;
        assert_eq!(is_of_class(&def, class), fires, "{key:?} {class:?}");
    }
}

#[test]
fn each_game_shows_its_cloak_holds_and_recordings_of_the_earlier_armada_1_rule_do_not() {
    let db = |profile, cloak_enable| {
        let mut spy = sta_content::WeaponDef::new("spy", "spyweapon", sta_content::WeaponKind::Beam);
        spy.a2_special = Some(sta_content::A2SpecialDef {
            effect: sta_content::A2Effect::Stock(sta_content::stock_special::StockSpecial::RomulanSpy),
            target: sta_content::A2Target::Entity,
            duration: 0, flight: 0, max_targets: 0, hit_condition: 0, projectile: false,
        });
        spy.base.cloak_enable = cloak_enable;
        ContentDb::builder().profile(profile).weapon(spy).build().unwrap()
    };
    assert_eq!(games(|p| the_view_names_cloak_holds(&db(p, Some(true)))), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert!(games(|p| the_hold_lifts_over_dead_weapons(&db(p, Some(true)))).is_empty());
    let earlier = db(Sta1Classic, Some(true)).with_legacy_a1_cloaked_specials(db(Sta1Classic, None).hash()).unwrap();
    assert!(!the_view_names_cloak_holds(&earlier));
    assert!(the_hold_lifts_over_dead_weapons(&earlier));
}
