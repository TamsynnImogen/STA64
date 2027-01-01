//! An attack order brings the cloaked ships of installed Armada II data out of their cloak. See docs/GATED_TESTS.md.

use std::collections::BTreeSet;
use std::sync::Arc;

use sta_content::{ContentDb, ContentKey, MapDef, OdfIndex, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};
use sta_sim::{Sim, SimEvent, WorldSource};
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

/// The `avoidanceClass` whose units Roots lets fire from their cloak (the rule's constant).
const FIRES_FROM_CLOAK: i32 = 151;

/// Only the units of that class keep their cloak, and there are some.
#[test]
fn an_attack_order_decloaks_the_roots_ships_but_one_class() {
    let Some((checked, stay)) = cloaked_after_an_attack_order(Kind::ModFamily, Profile::Fo4) else { return };
    let classes: BTreeSet<Option<i32>> = stay.iter().map(|(_, class)| *class).collect();
    assert!(stay.len() < checked && classes == BTreeSet::from([Some(FIRES_FROM_CLOAK)]), "of {checked}: {stay:?}");
}

/// Ordered to attack from three and a half ranges away, every ship flies in under its cloak and starts to drop it at
/// weapon range between the hulls, one radius of the other ship earlier. Stock ships fire once the cloak is gone, Roots
/// ships as it starts to go. (Measured on both games with one ship each.)
#[test]
fn ships_close_in_under_their_cloak_and_then_fire() {
    for (kind, profile, fires_at_once) in [(Kind::StockSecond, Profile::Sta2Classic, false), (Kind::ModFamily, Profile::Fo4, true)] {
        let Some((db, ships)) = cloaking_ships(kind, profile) else { continue };
        let (mut checked, mut wrong) = (0, Vec::new());
        for &key in &ships {
            let def = db.unit(key).unwrap();
            if profile == Profile::Fo4 && def.stats.avoidance_class == Some(FIRES_FROM_CLOAK) {
                continue;
            }
            let guns = def.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key))
                .filter(|w| sta_sim::combat::weapons::attacks_units(w) && w.resource.is_none() && w.status_match.button_slot != 9999);
            let range = guns.map(|w| w.range).max().unwrap().to_f32();
            let Some((mut sim, ship, foe)) = cloaked_before(&db, key, (range * 3.5) as i32) else { continue };
            // The target holds still and its fire does not matter.
            let gap = |sim: &Sim| Some((sim.unit(ship)?.pos.x - sim.unit(foe)?.pos.x).to_f32().abs());
            let (mut starts, mut shot, mut gone) = (None, None, None);
            for tick in 0..120 * TICK_HZ {
                let before = gap(&sim);
                let events = sim.step(&[]).events;
                for event in &events {
                    match event {
                        SimEvent::CloakStarted { id, on: false, .. } if *id == ship => starts = starts.or(before.map(|gap| (tick, gap))),
                        SimEvent::Fired { shooter, .. } if *shooter == ship => shot = shot.or(Some(tick)),
                        _ => {}
                    }
                }
                if starts.is_some() && gone.is_none() && sim.view().cloak_of(ship).is_none() {
                    gone = Some(tick);
                }
                if shot.is_some() && gone.is_some() {
                    break;
                }
            }
            checked += 1;
            let at = range + 3.0 * def.class_radius().to_f32();
            let fine = starts.is_some_and(|(tick, gap)| (at - 30.0..=at + 5.0).contains(&gap)
                && shot.is_some_and(|shot| if fires_at_once { shot < tick + TICK_HZ } else { Some(shot) >= gone }));
            if !fine {
                wrong.push((def.odf.clone(), at, starts, shot, gone));
            }
        }
        assert!(checked > 0 && wrong.is_empty(), "{profile:?}, of {checked}: {wrong:?}");
    }
}

/// The ODF and `avoidanceClass` of a ship that stays cloaked.
type Stays = (String, Option<i32>);

/// The content of the install and its armed ships with a stock cloaking device.
fn cloaking_ships(kind: Kind, profile: Profile) -> Option<(Arc<ContentDb>, Vec<ContentKey>)> {
    let vfs = sta_testkit::install_with_mod(kind)?.mount()?;
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), profile);
    let ships = db.units().filter(|def| {
        let weapons: Vec<_> = def.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key)).collect();
        def.movement.max_speed > Fixed::ZERO
            && weapons.iter().any(|w| matches!(w.class.0.as_str(), "cloakingdevice" | "phasecloakdevice"))
            && weapons.iter().any(|w| sta_sim::combat::weapons::attacks_units(w) && w.damage > Fixed::ZERO)
    }).map(|def| def.key).collect();
    Some((Arc::new(db), ships))
}

/// A fully cloaked ship of `key` that a player ordered to attack another of its kind `gap` ahead. `None`: it cannot cloak.
fn cloaked_before(db: &Arc<ContentDb>, key: ContentKey, gap: i32) -> Option<(Sim, EntityId, EntityId)> {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: String::new(), control: Control::Human };
    let setup = GameSetup {
        seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let heading = (Fixed::ONE, Fixed::ZERO);
    let ship = sim.spawn_def(key, PlayerId(0), Vec3::ZERO, heading).unwrap();
    let foe = sim.spawn_def(key, PlayerId(1), Vec3 { x: Fixed::from_int(gap), ..Vec3::ZERO }, heading).unwrap();
    sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::ImmediateCloak(ship)) }]);
    if !cloaked(&sim, ship) {
        return None;
    }
    sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Attack { units: vec![ship], target: foe }) }]);
    Some((sim, ship, foe))
}

fn cloaked(sim: &Sim, ship: EntityId) -> bool {
    sim.unit(ship).is_some_and(|u| u.flags.contains(UnitFlags::CLOAKED))
}

/// The number of those ships, and the ones a player's attack order leaves cloaked near their target.
fn cloaked_after_an_attack_order(kind: Kind, profile: Profile) -> Option<(usize, Vec<Stays>)> {
    let (db, ships) = cloaking_ships(kind, profile)?;
    let (mut checked, mut stay) = (0, Vec::new());
    for key in ships {
        let Some((mut sim, ship, _)) = cloaked_before(&db, key, 600) else { continue };
        // Long enough for a ship with a short range to close in under its cloak.
        for _ in 0..30 * TICK_HZ {
            if !cloaked(&sim, ship) {
                break;
            }
            sim.step(&[]);
        }
        checked += 1;
        if cloaked(&sim, ship) {
            let def = db.unit(key).unwrap();
            stay.push((def.odf.clone(), def.stats.avoidance_class));
        }
    }
    Some((checked, stay))
}
