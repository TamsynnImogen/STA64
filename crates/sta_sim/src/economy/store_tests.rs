//! The maximum of a team's store ([`StoreLimit`]), one test per way in. Invented numbers.

use super::tests::{game_with_content, mine, spawn, v};
use super::*;
use crate::command::Edit;
use crate::view::Relation;
use crate::world::NEUTRAL;
use crate::{Sim, WorldSource};
use sta_content::{DestroyedCost, Rules};

const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const HEADER: &str = "int MAX_DILITHIUM = 500;\nint MAX_LATINUM = 400;\nint MAX_METAL = 300;\nint MAX_BIOMATTER = 200;\nint cfgMaxDilithium = 450;\n";
const OWNER: PlayerId = PlayerId(0);
const OTHER: PlayerId = PlayerId(1);

fn n(value: i32) -> Fixed {
    Fixed::from_int(value)
}

/// The fake content under `profile` with the rules of `header`.
fn content(profile: Profile, header: &str) -> ContentDb {
    let base = sta_content::fake::db();
    let mut builder = ContentDb::builder().profile(profile).features(base.features().clone());
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in base.units() {
        builder = builder.unit(unit.clone());
    }
    builder.build().unwrap().with_rules(Rules::from_header(header).0)
}

fn stock(economy: &Economy, player: PlayerId) -> [i64; RESOURCES] {
    let stock = economy.stock_of(player);
    std::array::from_fn(|i| stock[i].to_bits() >> 32)
}

#[test]
fn a_credit_stops_at_the_maximum_each_game_keeps() {
    let filled = |profile, header: &str| {
        let db = content(profile, header);
        let mut economy = Economy::default();
        economy.set_stock(OWNER, [n(150); RESOURCES]);
        for resource in 0..RESOURCES as u8 {
            economy.credit_stock(Some(&db), OWNER, resource, n(600));
        }
        stock(&economy, OWNER)
    };
    for profile in A2_FAMILY {
        assert_eq!(filled(profile, HEADER), [500, 400, 300, 200], "{profile:?}");
        // Interim: a resource the header has no entry for has no maximum.
        assert_eq!(filled(profile, "int MAX_METAL = 300;\n"), [750, 750, 300, 750], "{profile:?}");
    }
    assert_eq!(filled(Profile::Sta1Classic, HEADER), [450, 750, 750, 750]);
    assert_eq!(filled(Profile::Native, HEADER), [750; RESOURCES]);
}

/// The freighter unloads into the full store and what does not fit is gone; in Armada I it would wait with it
/// (`node_tests`).
#[test]
fn a_freighter_unloads_into_a_full_store_and_loses_the_rest() {
    for profile in A2_FAMILY {
        let mut sim = game_with_content(content(profile, HEADER));
        let miner = spawn(&mut sim, "fx_miner", OWNER, v(0, 0));
        spawn(&mut sim, "fx_station", OWNER, v(0, 0));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(100, 0));
        sim.economy.set_stock(OWNER, [n(480), n(0), n(0), n(0)]);
        assert!(mine(&mut sim, OWNER.0, miner, moon));
        let mut delivered = Fixed::ZERO;
        for _ in 0..3000 {
            for event in &sim.step(&[]).events {
                if let SimEvent::Delivered { amount, .. } = event {
                    delivered = delivered + *amount;
                }
            }
            if delivered > Fixed::ZERO {
                break;
            }
        }
        assert!(delivered > n(20), "{profile:?}: unloaded {delivered:?}");
        assert_eq!(stock(&sim.economy, OWNER), [500, 0, 0, 0], "{profile:?}");
        assert_eq!(sim.economy.cargo(miner), Some(Fixed::ZERO), "{profile:?}");
    }
}

#[test]
fn a_refund_for_a_destroyed_unit_stops_at_the_maximum() {
    for profile in A2_FAMILY {
        let db = content(profile, HEADER);
        let mut economy = Economy::default();
        economy.set_stock(OWNER, [n(480), n(100), n(100), n(100)]);
        let cost = DestroyedCost { resources: [n(-90), n(-90), n(40), n(400)], crew: Fixed::ZERO };
        economy.charge_destroyed(Some(&db), OWNER, &cost);
        assert_eq!(stock(&economy, OWNER), [500, 190, 60, 0], "{profile:?}");
    }
}

#[test]
fn a_gift_beyond_the_other_teams_maximum_is_lost() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim: Sim = game_with_content(content(profile, HEADER));
        for (from, to) in [(OWNER, OTHER), (OTHER, OWNER)] {
            assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::SetRelation { from, to, relation: Relation::Ally }));
        }
        sim.economy.set_stock(OWNER, [n(300), n(0), n(0), n(0)]);
        sim.economy.set_stock(OTHER, [n(420), n(0), n(0), n(0)]);
        assert!(sim.gift_resource(OWNER, OTHER, 0, n(200)), "{profile:?}");
        assert_eq!((stock(&sim.economy, OWNER)[0], stock(&sim.economy, OTHER)[0]), (100, 500), "{profile:?}");
    }
}
