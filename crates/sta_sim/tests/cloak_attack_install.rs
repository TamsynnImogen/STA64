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

/// With Fleet Operations' own device (`cloakingdeviceimp`) a ship drops its cloak for an attack order when the device
/// holds its weapons, and keeps it when it leaves them on (`disableWeapons = 0`) (read from the hooks, static).
#[test]
fn an_attack_order_decloaks_ships_whose_fleet_operations_device_holds_the_weapons() {
    let Some(vfs) = sta_testkit::install_with_mod(Kind::Any).and_then(|found| found.mount()) else { return };
    let (index, _) = OdfIndex::build(&vfs);
    let db = Arc::new(ContentDb::load(&vfs, &index).unwrap().0);
    let (mut checked, mut wrong) = (0, Vec::new());
    for def in db.units().filter(|def| def.movement.max_speed > Fixed::ZERO && def.stats.avoidance_class != Some(FIRES_FROM_CLOAK)) {
        let weapons: Vec<_> = def.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key)).collect();
        // A second device beside it may change what the first does.
        let devices: Vec<_> = weapons.iter().filter(|w| w.class.0.starts_with("cloakingdevice") || w.class.0 == "phasecloakdevice").collect();
        let [device] = devices[..] else { continue };
        if device.class.0 != "cloakingdeviceimp" || !weapons.iter().any(|w| sta_sim::combat::weapons::attacks_units(w) && w.damage > Fixed::ZERO) {
            continue;
        }
        let Some(stays) = stays_cloaked(&db, def.key) else { continue };
        checked += 1;
        if stays == device.disable_weapons {
            wrong.push((def.odf.clone(), stays));
        }
    }
    if checked == 0 {
        return sta_testkit::skip("the install has no armed ship with a Fleet Operations cloak");
    }
    assert!(wrong.is_empty(), "of {checked}: {wrong:?}");
}

/// Ordered to attack from three and a half ranges away, every ship flies in under its cloak and starts to drop it at
/// weapon range between the hulls, one radius of the other ship earlier. Stock ships fire once the cloak is gone, Roots
/// ships while it goes: where they would without a cloak. (Measured on both games with one ship each.)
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
            let radius = def.class_radius().to_f32();
            let Some(way) = way_in(&db, key, (range * 3.5) as i32, true) else { continue };
            let open = way_in(&db, key, (range * 3.5) as i32, false).unwrap();
            checked += 1;
            let at = range + 3.0 * radius;
            let fine = way.starts.is_some_and(|gap| (at - 30.0..=at + 15.0).contains(&gap))
                && way.shot.zip(open.shot).is_some_and(|((tick, gap), (_, bare))| if fires_at_once {
                    (gap - bare).abs() <= 30.0
                } else {
                    Some(tick) >= way.gone
                });
            if !fine {
                wrong.push((def.odf.clone(), at, way, open));
            }
        }
        assert!(checked > 0 && wrong.is_empty(), "{profile:?}, of {checked}: {wrong:?}");
    }
}

/// What a ship does on its way to the target of its attack order; distances between the middles of the two.
#[derive(Debug, Default)]
struct WayIn {
    /// Where its cloak starts to go.
    starts: Option<f32>,
    /// The tick and place of its first shot.
    shot: Option<(u32, f32)>,
    /// The tick at which the cloak is gone.
    gone: Option<u32>,
}

/// A ship of `key`, cloaked or not, attacks another `gap` ahead that holds still. `None`: it cannot cloak.
fn way_in(db: &Arc<ContentDb>, key: ContentKey, gap: i32, cloak: bool) -> Option<WayIn> {
    let (mut sim, ship, foe) = before_an_enemy(db, key, gap, cloak)?;
    let mut way = WayIn::default();
    for tick in 0..120 * TICK_HZ {
        let (Some(u), Some(t)) = (sim.unit(ship), sim.unit(foe)) else { break };
        let gap = (u.pos.x - t.pos.x).to_f32().abs();
        for event in sim.step(&[]).events {
            match event {
                SimEvent::CloakStarted { id, on: false, .. } if id == ship => way.starts = way.starts.or(Some(gap)),
                SimEvent::Fired { shooter, .. } if shooter == ship => way.shot = way.shot.or(Some((tick, gap))),
                _ => {}
            }
        }
        if way.starts.is_some() && way.gone.is_none() && sim.view().cloak_of(ship).is_none() {
            way.gone = Some(tick);
        }
        if way.shot.is_some() && (way.gone.is_some() || !cloak) {
            break;
        }
    }
    Some(way)
}

/// The ODF and `avoidanceClass` of a ship that stays cloaked.
type Stays = (String, Option<i32>);

/// The content of the install, without a mod, and its armed ships with a stock cloaking device. A mod on Roots may give
/// its ships the Fleet Operations device instead, or have none of the class that fires from its cloak.
fn cloaking_ships(kind: Kind, profile: Profile) -> Option<(Arc<ContentDb>, Vec<ContentKey>)> {
    let vfs = sta_vfs::Vfs::mount_install(&sta_testkit::install(kind)?, None).ok()?;
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), profile);
    let ships = db.units().filter(|def| {
        let weapons: Vec<_> = def.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key)).collect();
        def.movement.max_speed > Fixed::ZERO
            && weapons.iter().any(|w| matches!(w.class.0.as_str(), "cloakingdevice" | "phasecloakdevice"))
            && (weapons.iter().any(|w| sta_sim::combat::weapons::attacks_units(w) && w.damage > Fixed::ZERO)
                || def.stats.avoidance_class == Some(FIRES_FROM_CLOAK)) // armed with artillery alone
    }).map(|def| def.key).collect();
    Some((Arc::new(db), ships))
}

/// A ship of `key`, fully cloaked with `cloak`, that a player ordered to attack another of its kind `gap` ahead. `None`: it
/// cannot cloak.
fn before_an_enemy(db: &Arc<ContentDb>, key: ContentKey, gap: i32, cloak: bool) -> Option<(Sim, EntityId, EntityId)> {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: String::new(), control: Control::Human };
    let setup = GameSetup {
        seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let heading = (Fixed::ONE, Fixed::ZERO);
    let ship = sim.spawn_def(key, PlayerId(0), Vec3::ZERO, heading).unwrap();
    let foe = sim.spawn_def(key, PlayerId(1), Vec3 { x: Fixed::from_int(gap), ..Vec3::ZERO }, heading).unwrap();
    if cloak {
        sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::ImmediateCloak(ship)) }]);
        if !cloaked(&sim, ship) {
            return None;
        }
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
        let Some(stays) = stays_cloaked(&db, key) else { continue };
        checked += 1;
        if stays {
            let def = db.unit(key).unwrap();
            stay.push((def.odf.clone(), def.stats.avoidance_class));
        }
    }
    Some((checked, stay))
}

/// Whether a ship of `key` is still cloaked after a player's attack order on a near target. `None`: it cannot cloak.
fn stays_cloaked(db: &Arc<ContentDb>, key: ContentKey) -> Option<bool> {
    let (mut sim, ship, _) = before_an_enemy(db, key, 600, true)?;
    // Long enough for a ship with a short range to close in under its cloak.
    for _ in 0..30 * TICK_HZ {
        if !cloaked(&sim, ship) {
            break;
        }
        sim.step(&[]);
    }
    Some(cloaked(&sim, ship))
}
