//! Cloak detectors under the Fleet Operations hooks: a ship makes an invisible object again and again, whose launcher
//! marks the cloaked enemies around it. Who sees them, where and for how long. Invented data.

use std::sync::Arc;

use sta_content::def::AreaVolley;
use sta_content::lifecycle::{ReplaceClass, ReplaceDef, ReplaceEntry, ReplaceOptions};
use sta_content::weapon::OrdnanceEffect;
use sta_content::{ClassLabel, ContentDb, DefRef, Hardpoint, MapDef, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order};
use crate::event::{SimEvent, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::{Sim, WorldSource};

const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// How often the ship makes its object, and how long a mark lasts.
const CYCLE: u64 = 60;
const MARK: u64 = 64;
const SIGHT: i32 = 1000;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn carrier(name: &str, sensor: i32, weapons: &[&str]) -> UnitDef {
    let mut u = UnitDef::new(name, "craft");
    (u.hull, u.sensor) = (n(10_000), n(sensor));
    u.hardpoints = weapons.iter().map(|w| Hardpoint { weapon: DefRef::new(*w), node: "hp01".into(), arc: None }).collect();
    u
}

/// `scout` makes `drone` every [`CYCLE`] ticks; the drone's launcher reaches 300 and its ordnance has no speed.
fn content(profile: Profile) -> Arc<ContentDb> {
    let mut maker = WeaponDef::new("maker", "replaceweapon", WeaponKind::Beam);
    maker.base.special = Some(true);
    let class = ReplaceClass { odf: "drone".into(), weight: 1, offset: [Fixed::ZERO; 3] };
    maker.replace = Some(ReplaceDef {
        instant: [true, true, false], delay: 1, mode: 0, required_officers: None,
        entries: vec![ReplaceEntry { condition: None, classes: vec![class] }],
        options: ReplaceOptions { concurrent_children: 1, cycle: CYCLE, keep_owner: true, ignore_tech_tree: true, ignore_fleet_cap: true, ..Default::default() },
    });

    let mut mark = WeaponDef::new("mark", "cloakdetector", WeaponKind::Projectile);
    mark.launcher = ClassLabel::new("areamissile");
    (mark.range, mark.refire) = (n(300), 100);
    mark.initial_shot_delay_modifier = Some(Fixed::ZERO);
    mark.ignore_shot_delay_effects = true;
    mark.area_launcher = true;
    mark.area_volley = Some(AreaVolley { max_targets: 20, hit_condition: 2 });
    mark.ordnance_effect = Some(OrdnanceEffect::RevealCloak { duration: MARK });

    let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
    gun.launcher = ClassLabel::new("cannon");
    (gun.range, gun.damage, gun.refire) = (n(500), n(1), 10);

    let mut drone = UnitDef::new("drone", "u_ball_obj");
    (drone.life, drone.clears_fog, drone.hidden) = (Some(3), false, true);
    drone.hardpoints = vec![Hardpoint { weapon: DefRef::new("mark"), node: "root".into(), arc: None }];

    Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .unit(carrier("scout", SIGHT, &["maker", "gun"])).unit(carrier("blind", 0, &["maker"]))
        .unit(carrier("plain", SIGHT, &[])).unit(drone)
        .weapon(maker).weapon(mark).weapon(gun).build().unwrap())
}

/// Seats 0 and 1 are enemies, seat 2 is seat 0's ally, seat 3 is everybody's enemy.
fn sim(content: Arc<ContentDb>, control: Control) -> Sim {
    let seat = |p, team, control| PlayerSetup { id: PlayerId(p), team: TeamId(team), race: "test".into(), control };
    Sim::from_setup(&GameSetup {
        seed: 5, content, map: Arc::new(MapDef::empty()), options: GameOptions::default(),
        players: vec![seat(0, 0, control), seat(1, 1, Control::Idle), seat(2, 0, Control::Idle), seat(3, 2, Control::Idle)],
    })
}

fn spawn(sim: &mut Sim, name: &str, owner: u8, x: i32) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(owner), Vec3 { x: n(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

fn cloaked(sim: &mut Sim, name: &str, owner: u8, x: i32) -> EntityId {
    let id = spawn(sim, name, owner, x);
    let unit = sim.units.get_mut(id).unwrap();
    unit.flags = unit.flags | UnitFlags::CLOAKED;
    id
}

/// The seats that see `id` after `ticks` more ticks.
fn seen_by(sim: &mut Sim, id: EntityId, ticks: u64) -> Vec<u8> {
    let mut view = None;
    for _ in 0..ticks {
        view = Some(sim.step(&[]).view);
    }
    let view = view.expect("a tick");
    assert!(view.unit(id).unwrap().flags.contains(UnitFlags::CLOAKED), "a mark does not end the cloak");
    (0..4).filter(|&p| view.visible_to(PlayerId(p)).iter().any(|u| u.id == id)).collect()
}

/// For a player's ship and a computer player's alike: its team and the allies see the cloaked ship in the detector's
/// reach, without a gap between two marks; other enemies of its owner do not, and the mark runs out with the scout gone.
#[test]
fn a_scouts_detector_shows_a_cloaked_ship_to_its_team_and_allies() {
    for profile in HOOKS {
        for control in [Control::Human, Control::Ai("any".into())] {
            let name = format!("{profile:?} {control:?}");
            let mut sim = sim(content(profile), control);
            let near = cloaked(&mut sim, "plain", 1, 200);
            let far = cloaked(&mut sim, "plain", 1, -600);
            spawn(&mut sim, "plain", 3, 250);
            assert_eq!(seen_by(&mut sim, near, 5), [1], "{name}: hidden without a detector");
            let scout = spawn(&mut sim, "scout", 0, 0);
            seen_by(&mut sim, near, 10);
            for tick in 0..3 * CYCLE {
                assert_eq!(seen_by(&mut sim, near, 1), [0, 1, 2], "{name}: tick {tick}");
            }
            assert_eq!(seen_by(&mut sim, far, 1), [1], "{name}: out of the detector's reach");

            sim.units.get_mut(scout).unwrap().pos.z = n(50_000);
            spawn(&mut sim, "plain", 0, 100);
            assert_eq!(seen_by(&mut sim, near, 1), [0, 1, 2], "{name}: the mark is on the ship");
            assert_eq!(seen_by(&mut sim, near, MARK + 2), [1], "{name}: and runs out");
        }
    }
}

/// The mark only takes the cloak off: the ship is seen where the marking team's own sensors reach, an ally's do not do.
#[test]
fn a_marked_ship_is_seen_only_where_the_marking_team_has_sight() {
    for profile in HOOKS {
        let mut sim = sim(content(profile), Control::Human);
        let target = cloaked(&mut sim, "plain", 1, 200);
        spawn(&mut sim, "blind", 0, 0);
        spawn(&mut sim, "plain", 2, 100);
        assert_eq!(seen_by(&mut sim, target, 30), [1], "{profile:?}: no sight of its own");
        spawn(&mut sim, "plain", 0, 100);
        assert_eq!(seen_by(&mut sim, target, 1), [0, 1, 2], "{profile:?}: with a ship that sees");
    }
}

/// What the team sees it can shoot at, by order.
#[test]
fn a_marked_ship_can_be_attacked() {
    for profile in HOOKS {
        let mut sim = sim(content(profile), Control::Human);
        let target = cloaked(&mut sim, "plain", 1, 200);
        let scout = spawn(&mut sim, "scout", 0, 0);
        seen_by(&mut sim, target, 10);
        let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![scout], target }) };
        let mut events = sim.step(&[order]).events;
        for _ in 0..90 {
            events.extend(sim.step(&[]).events);
        }
        let gun = sim.content().unwrap().key("gun").unwrap();
        assert!(events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, weapon, target: Target::Entity(t), .. }
            if *shooter == scout && *weapon == gun && *t == target)), "{profile:?}");
    }
}

/// A saved match goes on with its marks.
#[test]
fn a_mark_survives_a_save() {
    for profile in HOOKS {
        let content = content(profile);
        let mut sim = sim(Arc::clone(&content), Control::Human);
        let target = cloaked(&mut sim, "plain", 1, 200);
        spawn(&mut sim, "scout", 0, 0);
        seen_by(&mut sim, target, 10);
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
        for _ in 0..2 * CYCLE {
            assert_eq!(loaded.step(&[]).view.digest, sim.step(&[]).view.digest, "{profile:?}");
        }
        assert_eq!(seen_by(&mut loaded, target, 1), [0, 1, 2], "{profile:?}");
    }
}

/// Every ship and station of the installed games that makes a detecting object by itself shows a cloaked enemy beside
/// it, and so does every detecting object put beside one.
///
/// Install-gated (docs/GATED_TESTS.md), over every Fleet Operations game that is set.
#[test]
fn installed_cloak_detectors_show_a_cloaked_ship_beside_them() {
    use crate::world::EntityKind;
    use sta_testkit::Kind;
    for (kind, profile) in [(Kind::DominionWar, Profile::Fo3), (Kind::Evolution, Profile::FleetOps4), (Kind::ModFamily, Profile::Fo4)] {
        let Some(vfs) = sta_testkit::install_with_mod(kind).and_then(|found| found.mount()) else { continue };
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        assert_eq!(db.profile(), profile);
        // Researched: some of the games' detectors ask for it.
        let free: String = db.units().map(|u| &u.odf).chain(db.weapons().map(|w| &w.odf)).map(|odf| format!("{odf}.odf 0\n")).collect();
        let db = Arc::new(db.with_tech_tree(sta_content::TechTree::parse("fixture.tt", &free).0));
        let marks = |def: &UnitDef| def.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key))
            .find(|w| matches!(w.ordnance_effect, Some(OrdnanceEffect::RevealCloak { .. })) && super::fires(&db, def, w));
        let object = |def: &UnitDef| def.life.is_some_and(|life| life > 1).then(|| marks(def)).flatten();
        // By themselves: an instant replacement weapon of a player's craft whose first class is such an object.
        let made = |def: &UnitDef| def.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key)?.replace.as_ref())
            .filter(|r| r.instant[0] && r.options.cycle > 0 && r.options.concurrent_children > 0)
            .flat_map(|r| &r.entries).flat_map(|e| &e.classes).filter_map(|c| db.unit(db.key(&c.odf)?)).find_map(object);
        let detectors: Vec<_> = db.units().filter_map(|u| {
            let carrier = matches!(EntityKind::of_def(u), EntityKind::Craft | EntityKind::Station);
            Some((u.key, object(u).or_else(|| carrier.then(|| made(u)).flatten())?))
        }).collect();
        if detectors.is_empty() {
            sta_testkit::skip(&format!("{profile:?}: nothing detects by itself"));
            continue;
        }
        let eyes = db.units().filter(|u| EntityKind::of_def(u) == EntityKind::Craft && !u.hidden && u.hardpoints.is_empty())
            .max_by_key(|u| (u.sensor, u.key)).expect("an unarmed craft").key;
        let mut blind = Vec::new();
        for &(key, weapon) in &detectors {
            let victim = db.units().find(|u| EntityKind::of_def(u) == EntityKind::Craft && !u.hidden && u.hull > Fixed::ZERO
                && weapon.valid_targets.as_ref().is_none_or(|t| t.row(&u.odf).unwrap_or(t.base) == Fixed::ONE)).expect("a target").key;
            let mut sim = sim(Arc::clone(&db), Control::Human);
            let place = |x| Vec3 { x: n(x), ..Vec3::ZERO };
            let ahead = (Fixed::ZERO, Fixed::ONE);
            sim.spawn_def(eyes, PlayerId(0), place(-60), ahead).unwrap();
            let target = sim.spawn_def(victim, PlayerId(1), place(60), ahead).unwrap();
            sim.spawn_def(key, PlayerId(0), Vec3::ZERO, ahead).unwrap();
            let shown = (0..300).any(|_| {
                let Some(unit) = sim.units.get_mut(target) else { return false };
                unit.flags = unit.flags | UnitFlags::CLOAKED;
                sim.step(&[]).view.visible_to(PlayerId(0)).iter().any(|u| u.id == target && u.flags.contains(UnitFlags::CLOAKED))
            });
            if !shown {
                blind.push(db.unit(key).unwrap().odf.clone());
            }
        }
        eprintln!("{profile:?}: {} detectors, blind: {blind:?}", detectors.len());
        assert!(blind.is_empty(), "{profile:?}: {blind:?}");
    }
}
