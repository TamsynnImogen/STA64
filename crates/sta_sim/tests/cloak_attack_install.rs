//! An attack order brings the cloaked ships of installed Armada II data out of their cloak. See docs/GATED_TESTS.md.

use std::collections::BTreeSet;
use std::sync::Arc;

use sta_content::{ContentDb, MapDef, OdfIndex, Profile};
use sta_core::{Fixed, PlayerId, TICK_HZ, TeamId, Vec3};
use sta_sim::{Sim, WorldSource};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::UnitFlags;
use sta_testkit::Kind;

#[test]
fn an_attack_order_decloaks_every_stock_ship() {
    let Some((checked, stay)) = cloaked_after_an_attack_order(Kind::StockSecond, Profile::Sta2Classic) else { return };
    assert!(checked > 0);
    assert!(stay.is_empty(), "of {checked}: {stay:?}");
}

/// Only the units of one `avoidanceClass` keep their cloak.
#[test]
fn an_attack_order_decloaks_the_roots_ships_but_one_class() {
    let Some((checked, stay)) = cloaked_after_an_attack_order(Kind::ModFamily, Profile::Fo4) else { return };
    let classes: BTreeSet<Option<i32>> = stay.iter().map(|(_, class)| *class).collect();
    assert!(stay.len() < checked && classes.len() <= 1 && !classes.contains(&None), "of {checked}: {stay:?}");
}

/// The ODF and `avoidanceClass` of a ship that stays cloaked.
type Stays = (String, Option<i32>);

/// The number of armed ships with a stock cloaking device, and those a player's attack order leaves cloaked.
fn cloaked_after_an_attack_order(kind: Kind, profile: Profile) -> Option<(usize, Vec<Stays>)> {
    let vfs = sta_testkit::install_with_mod(kind)?.mount()?;
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), profile);
    let db = Arc::new(db);
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: String::new(), control: Control::Human };
    let setup = GameSetup {
        seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default(),
    };
    let weapons = |def: &sta_content::UnitDef| def.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key)).collect::<Vec<_>>();
    let ships = db.units().filter(|def| {
        let weapons = weapons(def);
        def.movement.max_speed > Fixed::ZERO
            && weapons.iter().any(|w| matches!(w.class.0.as_str(), "cloakingdevice" | "phasecloakdevice"))
            && weapons.iter().any(|w| sta_sim::combat::weapons::attacks_units(w) && w.damage > Fixed::ZERO)
    });
    let (mut checked, mut stay) = (0, Vec::new());
    for def in ships {
        let mut sim = Sim::from_setup(&setup);
        let heading = (Fixed::ONE, Fixed::ZERO);
        let ship = sim.spawn_def(def.key, PlayerId(0), Vec3::ZERO, heading).unwrap();
        let foe = sim.spawn_def(def.key, PlayerId(1), Vec3 { x: Fixed::from_int(600), ..Vec3::ZERO }, heading).unwrap();
        let cloaked = |sim: &Sim| sim.unit(ship).is_some_and(|u| u.flags.contains(UnitFlags::CLOAKED));
        sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::ImmediateCloak(ship)) }]);
        if !cloaked(&sim) {
            continue;
        }
        sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Attack { units: vec![ship], target: foe }) }]);
        for _ in 0..TICK_HZ {
            sim.step(&[]);
        }
        checked += 1;
        if cloaked(&sim) {
            stay.push((def.odf.clone(), def.stats.avoidance_class));
        }
    }
    Some((checked, stay))
}
