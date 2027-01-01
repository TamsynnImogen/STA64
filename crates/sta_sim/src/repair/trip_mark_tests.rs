//! The mark of a repair trip (`Repairs::trip_marked`): a computer player's ship that left for a yard by itself and
//! was called off its way by an order does not leave a second time, in the Armada II family.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, RaceBoarding};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
const SEAT: PlayerId = PlayerId(1);
const FOE: PlayerId = PlayerId(2);
const ARMADA_2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// A yard and a cruiser whose shields never recharge. Armada I's cruiser has the one pool of its game.
fn content(profile: Profile) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let boarding = RaceBoarding { retreat_strength: Fixed::from_f64(0.30), crew_retreat_ratio: Fixed::ZERO, ..RaceBoarding::default() };
    let rules = fake.rules().clone().with_race_boarding(vec![("fx".into(), boarding)]);
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        match u.odf.as_str() {
            "fx_yard" => u.repair.repair_facility = Some(true),
            "fx_cruiser" => {
                u.hull = Fixed::from_int(1000);
                u.shields.max = if profile == Profile::Sta1Classic { Fixed::ZERO } else { Fixed::from_int(200) };
                u.shields.recharge = Fixed::ZERO;
                u.crew = Fixed::from_int(100);
                u.race = "fx".into();
            }
            _ => {}
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap().with_rules(rules))
}

struct Scene {
    sim: Sim,
    db: Arc<ContentDb>,
    yard: EntityId,
    ship: EntityId,
    enemy: EntityId,
    /// The ship's shields and hull before it was hit.
    whole: ([Fixed; 4], Fixed),
}

fn attack(scene: &mut Scene) {
    let order = Order::Attack { units: vec![scene.ship], target: scene.enemy };
    scene.sim.step(&[Command { player: SEAT, seq: 1, kind: CommandKind::Order(order) }]);
}

fn hit(scene: &mut Scene) {
    let now = scene.sim.clock;
    scene.sim.alerts.stamp(scene.ship, now);
}

/// A computer player's cruiser that attacks, is hit below its retreat strength and has left for its yard.
fn on_its_trip(profile: Profile) -> Scene {
    let db = content(profile);
    let seat = |id: PlayerId, control| PlayerSetup { id, team: TeamId(id.0), race: "fx".into(), control };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 7,
        map: Arc::new(MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![seat(SEAT, Control::Ai(String::new())), seat(FOE, Control::Human)],
        options: GameOptions::default(),
    });
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), SEAT, v(0, 0), AHEAD).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), SEAT, v(0, 600), AHEAD).unwrap();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), FOE, v(0, 4000), AHEAD).unwrap();
    let unit = sim.unit(ship).unwrap();
    let whole = (unit.shields.now, unit.hull[0]);
    let mut scene = Scene { sim, db, yard, ship, enemy, whole };
    attack(&mut scene);
    // A fifth of each pool, whichever the game measures.
    let unit = scene.sim.unit_mut(ship).unwrap();
    unit.shields.now[0] = unit.shields.now[0].min(Fixed::from_int(40));
    unit.hull[0] = Fixed::from_int(200);
    hit(&mut scene);
    scene.sim.step_ai_retreat();
    assert_eq!(scene.sim.repairs().yard_of(ship), Some(yard), "{profile:?}: it leaves for the yard");
    scene
}

/// The same cruiser after an attack order, as its fleet gives one, has called it off its way.
fn called_off(profile: Profile) -> Scene {
    let mut scene = on_its_trip(profile);
    attack(&mut scene);
    scene
}

/// Stock Armada II, Fleet Operations 3 and 4, Roots: the ship that an order called off its way to the yard keeps the
/// mark, and neither a new hit in the attack nor standing idle sends it to the yard a second time. Before: it had no
/// mark and left again with the next hit.
#[test]
fn a_ship_called_off_its_repair_trip_does_not_leave_a_second_time() {
    for profile in ARMADA_2_FAMILY {
        let mut scene = on_its_trip(profile);
        let ship = scene.ship;
        assert!(scene.sim.repairs().trip_marked(ship), "{profile:?}: marked when it leaves");
        assert!(scene.sim.view().is_trip_marked(ship), "{profile:?}: the view shows the mark");

        attack(&mut scene);
        assert_eq!(scene.sim.repairs().yard_of(ship), None, "{profile:?}: the order takes it out of the line");
        assert!(scene.sim.repairs().trip_marked(ship), "{profile:?}: the mark stays");
        hit(&mut scene);
        scene.sim.step_ai_retreat();
        assert_eq!(scene.sim.repairs().yard_of(ship), None, "{profile:?}: hit again in its attack");

        // Standing idle, where an unmarked ship of a skirmish leaves without a hit.
        scene.sim.step(&[Command { player: SEAT, seq: 2, kind: CommandKind::Order(Order::Stop { units: vec![ship] }) }]);
        scene.sim.step_ai_retreat();
        assert_eq!(scene.sim.repairs().yard_of(ship), None, "{profile:?}: idle");
        assert!(scene.sim.repairs().trip_marked(ship), "{profile:?}");
    }
}

/// Armada I has no such mark (not read): its ship leaves again, as before.
#[test]
fn an_armada_one_ship_called_off_its_repair_trip_leaves_again() {
    let mut scene = called_off(Profile::Sta1Classic);
    let (ship, yard) = (scene.ship, scene.yard);
    assert!(!scene.sim.repairs().trip_marked(ship));
    hit(&mut scene);
    scene.sim.step_ai_retreat();
    assert_eq!(scene.sim.repairs().yard_of(ship), Some(yard));
    assert!(!scene.sim.view().is_trip_marked(ship));
}

/// What ends the mark of a ship that was called off: a change of sides, a script that clears its special-forces flag
/// (the engine's mark is that flag), and an order to a yard, which is how a computer player frees a marked ship whose
/// fleet has ended.
#[test]
fn a_change_of_sides_a_script_or_an_order_to_a_yard_ends_the_mark() {
    for profile in ARMADA_2_FAMILY {
        let mut scene = called_off(profile);
        assert!(scene.sim.apply_edit(PlayerId::SCRIPT, &Edit::Team(scene.ship, FOE)), "{profile:?}");
        assert!(!scene.sim.repairs().trip_marked(scene.ship), "{profile:?}: other side");

        let mut scene = called_off(profile);
        // Setting the flag changes nothing for the mark; clearing it ends the mark.
        assert!(scene.sim.apply_edit(PlayerId::SCRIPT, &Edit::SpecialForces(scene.ship, true)), "{profile:?}");
        assert!(scene.sim.repairs().trip_marked(scene.ship), "{profile:?}: flag set");
        assert!(scene.sim.apply_edit(PlayerId::SCRIPT, &Edit::SpecialForces(scene.ship, false)), "{profile:?}");
        assert!(!scene.sim.repairs().trip_marked(scene.ship), "{profile:?}: flag cleared");

        let mut scene = called_off(profile);
        let (ship, yard) = (scene.ship, scene.yard);
        scene.sim.step(&[Command { player: SEAT, seq: 3, kind: CommandKind::Order(Order::Repair { units: vec![ship], yard: None }) }]);
        assert_eq!(scene.sim.repairs().yard_of(ship), Some(yard), "{profile:?}: the ordered trip");
        assert!(!scene.sim.repairs().trip_marked(ship), "{profile:?}: ordered to a yard");
    }
}

/// A trip that ends without an order ends the mark with it: the ship needs no repair any more (so also when the yard
/// has finished it), the stuck-order watch took it out of the line, or the yard is gone.
#[test]
fn a_trip_that_ends_without_an_order_ends_the_mark() {
    for profile in ARMADA_2_FAMILY {
        let mut scene = on_its_trip(profile);
        let ship = scene.ship;
        let (shields, hull) = scene.whole;
        let unit = scene.sim.unit_mut(ship).unwrap();
        unit.shields.now = shields;
        unit.hull[0] = hull;
        scene.sim.step(&[]);
        assert_eq!(scene.sim.repairs().yard_of(ship), None, "{profile:?}: whole again");
        assert!(!scene.sim.repairs().trip_marked(ship), "{profile:?}: whole again");

        let mut scene = on_its_trip(profile);
        scene.sim.end_repair_trip(scene.ship);
        assert!(!scene.sim.repairs().trip_marked(scene.ship), "{profile:?}: the watch ended the trip");

        let mut scene = on_its_trip(profile);
        scene.sim.step(&[Command { player: PlayerId::SCRIPT, seq: 4, kind: CommandKind::Edit(Edit::Remove(scene.yard)) }]);
        assert_eq!(scene.sim.repairs().yard_of(scene.ship), None, "{profile:?}: the yard is gone");
        assert!(!scene.sim.repairs().trip_marked(scene.ship), "{profile:?}: the yard is gone");
    }
}

/// The mark is state: a snapshot carries it and the combat section's digest tells a marked ship from an unmarked one.
#[test]
fn the_mark_is_saved_and_in_the_digest() {
    for profile in ARMADA_2_FAMILY {
        let scene = called_off(profile);
        let mut restored = Sim::from_snapshot(&scene.sim.snapshot(), Some(Arc::clone(&scene.db))).unwrap_or_else(|e| panic!("{profile:?}: {e:?}"));
        assert!(restored.repairs().trip_marked(scene.ship), "{profile:?}");
        assert_eq!(restored.digest(), scene.sim.digest(), "{profile:?}");
        // The yard lines and what goes with them are in the combat section, not in the full digest
        // ([`crate::digest`]).
        assert_eq!(restored.section_digests(), scene.sim.section_digests(), "{profile:?}");
        restored.repairs.unmark_trip(scene.ship);
        assert_eq!(restored.section_digests().differing(&scene.sim.section_digests()), ["combat"], "{profile:?}: the digest reads the mark");
    }
}
