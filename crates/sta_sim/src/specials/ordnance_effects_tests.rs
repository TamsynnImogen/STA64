//! The effects of [`super`], each landed by hand: which weapon fires them is the launcher's matter.

use std::sync::Arc;

use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3, seconds_to_ticks};

use super::{Landing, MADE_OBJECTS, Shooter};
use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::{Sim, SimEvent, WorldSource};

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

const SHIP: &str = "classLabel = \"wingman\"\nunitName = \"Ship\"\nmaxHealth = 100\nmaxShields = 100\nshieldRate = 0\n\
    maxSpecialEnergy = 100\nspecialEnergyRate = 0\nphysicsFile = \"ship_phys\"\n";

fn files() -> Vec<(&'static str, String)> {
    let gun = |ordnance: &str| format!("classLabel = \"areamissile\"\nordName = \"{ordnance}\"\nrange = 200\nshotDelay = 1\n");
    vec![
        ("ship", format!("{SHIP}weapon1 = \"sing\"\nweapon2 = \"charge\"\nweapon3 = \"halt\"\nweapon4 = \"make\"\n")),
        // A craft takes orders only with a behaviour controller.
        ("mover", format!("{SHIP}aiName = \"{}\"\n", sta_content::Controller::Craft.ai_name())),
        ("ship_phys", "classLabel = \"physics\"\nimpulseSpeed = 100\ncombatSpeed = 100\n".to_owned()),
        ("ball", "classLabel = \"u_ball_obj\"\nlifeTimer = 1\n".to_owned()),
        // Objects as mods write them: no hull, no controller, out of harm's way, and gone soon.
        ("orb", "classLabel = \"u_ball_obj\"\ninvincible = 1\nmaxSpecialEnergy = 60\nspecialEnergyRate = 0\nlifeTimer = 1\n".to_owned()),
        ("mote", "classLabel = \"u_ball_obj\"\ninvincible = 1\nlifeTimer = 0.2\n".to_owned()),
        ("sing", gun("sing_o")),
        ("sing_o", "classLabel = \"deathchant\"\nDamageModifier = 2\nspecialValue = 1\n".to_owned()),
        ("hum", gun("hum_o")),
        ("hum_o", "classLabel = \"deathchant\"\nDamageModifier = 3\nspecialValue = 2\n".to_owned()),
        ("charge", gun("charge_o")),
        ("charge_o", "classLabel = \"esconverter\"\nspecialValue = 40\nlifeSpan = 1\n".to_owned()),
        ("halt", gun("halt_o")),
        ("halt_o", "classLabel = \"temporal\"\nRadius = 100\nlifeSpan = 90\n".to_owned()),
        ("stinger", format!("{SHIP}combat = 1\ncrewCost = 100\nrangeScan = 1000\naiName = \"{}\"\nweapon1 = \"sting\"\nweaponHardpoints1 = \"root\"\n", sta_content::Controller::Craft.ai_name())),
        ("sting", "classLabel = \"cannon\"\nordName = \"sting_o\"\nrange = 300\nshotDelay = 5\n".to_owned()),
        ("sting_o", "classLabel = \"myotron\"\nspecialValue = 10\nshotSpeed = 100\nlifeSpan = 9\n".to_owned()),
        ("ghost", format!("{SHIP}crewCost = 100\nweapon1 = \"veil\"\nweaponHardpoints1 = \"root\"\n")),
        ("veil", "classLabel = \"phasecloakdevice\"\nwpnName = \"Veil\"\n".to_owned()),
        ("make", gun("make_o")),
        ("make_o", "classLabel = \"utribeam\"\nobjectName = \"ball\"\n".to_owned()),
    ]
}

fn sim(profile: Profile) -> (Sim, Arc<ContentDb>) {
    let files = files();
    let stems: Vec<String> = ["ship", "mover", "ball", "orb", "mote", "sing", "hum", "charge", "halt", "make", "stinger", "ghost", "sting", "veil"].map(String::from).to_vec();
    let (db, _) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &stems, &mut |file, layer| {
        let name = file.trim_end_matches(".odf");
        files.iter().find(|(stem, _)| layer == 0 && stem.eq_ignore_ascii_case(name)).map(|(_, text)| text.clone())
    })
    .unwrap();
    let db = Arc::new(db);
    (sim_on(&db), db)
}

fn sim_on(db: &Arc<ContentDb>) -> Sim {
    let seat = |id, team| PlayerSetup { id: PlayerId(id), team: TeamId(team), race: "st".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(db),
        players: vec![seat(1, 1), seat(2, 2), seat(3, 1)],
        options: GameOptions::default(),
    })
}

fn at(x: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO }
}

fn craft(sim: &mut Sim, db: &ContentDb, class: &str, player: u8, x: i32) -> EntityId {
    sim.spawn_def(db.key(class).unwrap(), PlayerId(player), at(x), (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn ship(sim: &mut Sim, db: &ContentDb, player: u8, x: i32) -> EntityId {
    craft(sim, db, "ship", player, x)
}

fn land(sim: &mut Sim, db: &ContentDb, weapon: &str, source: EntityId, landing: Landing) -> bool {
    let owner = sim.units.get(source).unwrap().owner;
    land_from(sim, db, weapon, Shooter { id: source, owner }, landing)
}

fn land_from(sim: &mut Sim, db: &ContentDb, weapon: &str, shooter: Shooter, landing: Landing) -> bool {
    sim.land_ordnance_effect(db, db.key(weapon).unwrap(), shooter, landing)
}

fn steps(sim: &mut Sim, n: u64) {
    for _ in 0..n {
        sim.step(&[]);
    }
}

fn balls(sim: &Sim, db: &ContentDb) -> Vec<EntityId> {
    let class = db.key("ball").unwrap();
    sim.units.iter().filter(|u| u.def == class).map(|u| u.id).collect()
}

fn reload(sim: &Sim, db: &Arc<ContentDb>) -> Sim {
    let back = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(db))).expect("loads");
    assert_eq!(back.digest(), sim.digest());
    back
}

#[test]
fn a_chant_needs_a_target_and_lasts_its_special_value() {
    for profile in FAMILY {
        let (mut sim, db) = sim(profile);
        let (a, b) = (ship(&mut sim, &db, 1, 0), ship(&mut sim, &db, 1, 50));
        assert!(!land(&mut sim, &db, "sing", a, Landing::At(at(50))), "{profile:?}: no target, no chant");
        assert!(land(&mut sim, &db, "sing", a, Landing::On(b)), "{profile:?}");
        let chanted = |sim: &Sim| match sim.specials.a2_chant(&db, b, sim.clock) {
            Some(sta_content::A2Effect::DeathChant { damage, .. }) => Some(damage),
            _ => None,
        };
        assert_eq!(chanted(&sim), Some(Fixed::from_int(2)), "{profile:?}");
        assert_eq!(chanted(&reload(&sim, &db)), Some(Fixed::from_int(2)), "{profile:?}: saved");
        steps(&mut sim, seconds_to_ticks(1.0) + 1);
        assert_eq!(chanted(&sim), None, "{profile:?}");
    }
}

/// Points move from the shooter's energy into the target's shields, past the ordnance's own life, until the energy is
/// gone.
#[test]
fn a_shield_charge_moves_energy_until_there_is_none() {
    for profile in FAMILY {
        let (mut sim, db) = sim(profile);
        let (a, b) = (ship(&mut sim, &db, 1, 0), ship(&mut sim, &db, 1, 50));
        assert!(!land(&mut sim, &db, "charge", a, Landing::On(b)), "{profile:?}: full shields take none");
        sim.units.get_mut(b).unwrap().shields.now[0] = Fixed::ZERO;
        let shields = |sim: &Sim| sim.units.get(b).unwrap().shields.now[0].to_f32();
        let energy = |sim: &Sim| sim.specials.energy_left(a, db.unit(db.key("ship").unwrap()).unwrap()).to_f32();
        let before = energy(&sim);
        assert!(land(&mut sim, &db, "charge", a, Landing::On(b)), "{profile:?}");
        steps(&mut sim, seconds_to_ticks(1.0));
        let mut sim = reload(&sim, &db);
        assert!((shields(&sim) - 40.0).abs() < 0.1 && (before - energy(&sim) - 40.0).abs() < 0.1, "{profile:?}: {}", shields(&sim));
        steps(&mut sim, seconds_to_ticks(1.0));
        assert!((shields(&sim) - 80.0).abs() < 0.1, "{profile:?}: {}", shields(&sim));
        steps(&mut sim, seconds_to_ticks(1.0));
        assert!((shields(&sim) - 100.0).abs() < 0.1, "{profile:?}: {}", shields(&sim));
        assert!(sim.specials.ordnance.is_empty(), "{profile:?}");
    }
}

#[test]
fn a_shield_charge_ends_with_its_shooter_and_out_of_reach() {
    for gone in [true, false] {
        let (mut sim, db) = sim(Profile::Fo4);
        let (a, b) = (ship(&mut sim, &db, 1, 0), ship(&mut sim, &db, 1, 50));
        sim.units.get_mut(b).unwrap().shields.now[0] = Fixed::ZERO;
        assert!(land(&mut sim, &db, "charge", a, Landing::On(b)));
        steps(&mut sim, 5);
        if gone {
            sim.despawn(a, None);
        } else {
            sim.units.get_mut(b).unwrap().pos = at(2000);
        }
        let had = sim.units.get(b).unwrap().shields.now[0];
        assert!(had > Fixed::ZERO);
        steps(&mut sim, 5);
        assert_eq!(sim.units.get(b).unwrap().shields.now[0], had, "gone: {gone}");
        assert!(sim.specials.ordnance.is_empty(), "gone: {gone}");
    }
}

/// A ship's regular disruptor flies, and does nothing to a craft that is held, phased or invulnerable when it arrives.
#[test]
fn a_ships_disruptor_flies_and_spares_a_protected_craft() {
    use crate::command::Subsystem::Weapons;
    for profile in FAMILY {
        for protection in ["none", "held", "phased", "invulnerable"] {
            let case = format!("{profile:?}, {protection}");
            let (mut sim, db) = sim(profile);
            let shooter = craft(&mut sim, &db, "stinger", 1, 0);
            let target = craft(&mut sim, &db, "ghost", 2, 200);
            let attack = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) };
            let mut orders = vec![attack];
            let fired = (0..400).any(|_| {
                let events = sim.step(&std::mem::take(&mut orders)).events;
                events.iter().any(|e| matches!(e, SimEvent::Fired { shooter: by, .. } if *by == shooter))
            });
            assert!(fired, "{case}: fires");
            let off = |sim: &Sim| sim.specials.a2_held(target, Weapons, sim.clock);
            assert!(!off(&sim), "{case}: not in the tick of the shot");
            let end = sim.clock + 200;
            match protection {
                "held" => sim.specials.a1.pause(target, end),
                "phased" => {
                    let u = sim.units.get_mut(target).unwrap();
                    u.flags = u.flags.with(UnitFlags::CLOAKED, true);
                    sim.specials.cloak.insert(target, crate::specials::CloakState::Cloaked);
                    assert!(sim.specials.phased(&db, sim.units.get(target).unwrap()), "{case}");
                }
                "invulnerable" => {
                    sim.specials.a2.protect(target, end);
                    assert!(sim.specials.a2_invulnerable(target, sim.clock), "{case}");
                }
                _ => {}
            }
            let went_off = (0..120).any(|_| {
                steps(&mut sim, 1);
                off(&sim)
            });
            assert_eq!(went_off, protection == "none", "{case}");
        }
    }
}

/// The charge reaches one and a half times its range between the class radii, not the hull circles.
#[test]
fn a_shield_charge_reaches_by_the_class_radii() {
    for profile in FAMILY {
        let (_, db) = sim(profile);
        let mut wide = db.unit(db.key("ship").unwrap()).unwrap().clone();
        wide.odf = "wide".into();
        wide.build_radius = wide.radius + Fixed::from_int(100);
        let mut b = ContentDb::builder().profile(profile).features(profile.features());
        for w in db.weapons() { b = b.weapon(w.clone()); }
        for u in db.units() { b = b.unit(u.clone()); }
        let db = Arc::new(b.unit(wide.clone()).build().unwrap());
        let (reach, own) = (db.weapon(db.key("charge").unwrap()).unwrap().range * Fixed::from_f64(1.5), wide.class_radius());
        for (beyond, holds) in [(-2, true), (2, false)] {
            let mut sim = sim_on(&db);
            let place = |x: Fixed| Vec3 { x, y: Fixed::ZERO, z: Fixed::ZERO };
            let a = sim.spawn_def(db.key("wide").unwrap(), PlayerId(1), place(Fixed::ZERO), (Fixed::ZERO, Fixed::ONE)).unwrap();
            let t = sim.spawn_def(db.key("wide").unwrap(), PlayerId(1), place(reach + own + own + Fixed::from_int(beyond)), (Fixed::ZERO, Fixed::ONE)).unwrap();
            sim.units.get_mut(t).unwrap().shields.now[0] = Fixed::ZERO;
            assert_eq!(land(&mut sim, &db, "charge", a, Landing::On(t)), holds, "{profile:?}, {beyond} beyond");
            steps(&mut sim, 5);
            assert_eq!(sim.specials.ordnance.is_empty(), !holds, "{profile:?}, {beyond} beyond");
        }
    }
}

#[test]
fn a_pause_spares_the_shooter_its_allies_and_who_is_outside() {
    for profile in FAMILY {
        let (mut sim, db) = sim(profile);
        let shooter = ship(&mut sim, &db, 1, 0);
        let ally = ship(&mut sim, &db, 3, 20);
        let enemy = ship(&mut sim, &db, 2, 40);
        let far = ship(&mut sim, &db, 2, 400);
        assert!(land(&mut sim, &db, "halt", shooter, Landing::At(at(0))), "{profile:?}");
        let paused = [shooter, ally, enemy, far].map(|id| sim.specials.stasis(id, sim.clock));
        assert_eq!(paused, [false, false, true, false], "{profile:?}");
        assert!(reload(&sim, &db).specials.stasis(enemy, sim.clock), "{profile:?}: saved");
    }
}

/// An object without a hull is a shooter like any other. Its charge draws on its own energy and ends with its life; a
/// chant and a pause outlast it.
#[test]
fn a_short_lived_object_without_a_hull_lands_every_effect() {
    for profile in FAMILY {
        let (mut sim, db) = sim(profile);
        let friend = ship(&mut sim, &db, 1, 50);
        let enemy = ship(&mut sim, &db, 2, 60);
        sim.units.get_mut(friend).unwrap().shields.now[0] = Fixed::ZERO;
        let orb = craft(&mut sim, &db, "orb", 1, 0);
        let mote = craft(&mut sim, &db, "mote", 1, 10);
        assert_eq!(sim.units.get(mote).unwrap().hull[0], Fixed::ZERO, "{profile:?}");
        assert!(!land(&mut sim, &db, "charge", mote, Landing::On(friend)), "{profile:?}: no energy, no charge");
        assert!(land(&mut sim, &db, "sing", mote, Landing::On(friend)), "{profile:?}");
        assert!(land(&mut sim, &db, "halt", mote, Landing::At(at(10))), "{profile:?}");
        assert!(land(&mut sim, &db, "make", mote, Landing::At(at(20))), "{profile:?}");
        assert!(land(&mut sim, &db, "charge", orb, Landing::On(friend)), "{profile:?}");
        steps(&mut sim, seconds_to_ticks(0.5));
        assert!(sim.units.get(mote).is_none() && sim.units.get(orb).is_some(), "{profile:?}: lives");
        let mut sim = reload(&sim, &db);
        assert!(sim.specials.a2_chant(&db, friend, sim.clock).is_some(), "{profile:?}: the chant holds on");
        assert!(sim.specials.stasis(enemy, sim.clock) && !sim.specials.stasis(friend, sim.clock), "{profile:?}: the pause holds on");
        let left = sim.specials.energy_left(orb, db.unit(db.key("orb").unwrap()).unwrap()).to_f32();
        let shields = |sim: &Sim| sim.units.get(friend).unwrap().shields.now[0].to_f32();
        assert!((left - 40.0).abs() < 2.0 && (shields(&sim) + left - 60.0).abs() < 0.1, "{profile:?}: {left}");
        steps(&mut sim, seconds_to_ticks(1.0));
        assert!(sim.units.get(orb).is_none(), "{profile:?}");
        assert!((shields(&sim) - 40.0).abs() < 2.0, "{profile:?}: ended with the orb, at {}", shields(&sim));
    }
}

/// The stuck-order watch leaves a paused ship alone, however long the pause, and the ship goes on afterwards.
#[test]
fn a_paused_ship_keeps_its_order_and_goes_on() {
    for profile in FAMILY {
        let (mut sim, db) = sim(profile);
        let shooter = ship(&mut sim, &db, 1, 0);
        let mover = craft(&mut sim, &db, "mover", 2, 40);
        sim.step(&[Command { player: PlayerId(2), seq: 0, kind: CommandKind::Order(Order::Move {
            units: vec![mover], to: at(3000), queue: false, mode: None,
        }) }]);
        // Under way, so that the pause stops a moving ship.
        steps(&mut sim, seconds_to_ticks(3.0));
        let unit = sim.units.get(mover).unwrap();
        assert!(unit.target.is_some() && unit.speed > Fixed::ZERO, "{profile:?}: the order was not taken");
        let (held, speed) = (unit.pos, unit.speed);
        assert!(land(&mut sim, &db, "halt", shooter, Landing::At(held)), "{profile:?}");
        for _ in 0..seconds_to_ticks(90.0) - 1 {
            let events = sim.step(&[]).events;
            assert!(!events.iter().any(|e| matches!(e, SimEvent::OrderAbandoned { .. })), "{profile:?}: the order ended");
        }
        let unit = sim.units.get(mover).unwrap();
        assert_eq!(unit.pos, held, "{profile:?}: moved while paused");
        assert!(unit.target.is_some(), "{profile:?}: lost its order");
        assert_eq!(unit.speed, speed, "{profile:?}: lost its speed");
        let mut sim = reload(&sim, &db);
        steps(&mut sim, 2);
        let went = (sim.units.get(mover).unwrap().pos.x - held.x).to_f32();
        assert!(went > speed.to_f32() / 60.0, "{profile:?}: from rest: {went}");
    }
}

/// A craft drifting with its engines off stands still while it is paused too, and drifts on afterwards.
#[test]
fn a_pause_holds_a_drifting_craft() {
    for profile in FAMILY {
        let (mut sim, db) = sim(profile);
        let shooter = ship(&mut sim, &db, 1, 0);
        let drifter = craft(&mut sim, &db, "mover", 2, 40);
        let unit = sim.units.get_mut(drifter).unwrap();
        unit.flags = unit.flags.with(UnitFlags::ENGINES_OFF, true);
        unit.speed = Fixed::from_int(50);
        let place = |sim: &Sim| sim.units.get(drifter).unwrap().pos;
        let start = place(&sim);
        steps(&mut sim, 5);
        let held = place(&sim);
        assert_ne!(held, start, "{profile:?}: it drifts");
        assert!(land(&mut sim, &db, "halt", shooter, Landing::At(held)), "{profile:?}");
        steps(&mut sim, 20);
        assert_eq!(place(&sim), held, "{profile:?}: moved while paused");
        steps(&mut sim, seconds_to_ticks(90.0));
        assert_ne!(place(&sim), held, "{profile:?}: did not drift on");
    }
}

/// Several chants on one craft each run their own time and the oldest gives the factors; one of another weapon between
/// two of the same stays between them.
#[test]
fn the_oldest_of_several_chants_counts() {
    for profile in FAMILY {
        let (mut sim, db) = sim(profile);
        let (a, b) = (ship(&mut sim, &db, 1, 0), ship(&mut sim, &db, 1, 50));
        let factor = |sim: &Sim| match sim.specials.a2_chant(&db, b, sim.clock) {
            Some(sta_content::A2Effect::DeathChant { damage, .. }) => damage.to_f32(),
            _ => 1.0,
        };
        // Until 1.0 s, until 2.5 s and until 3.0 s.
        assert!(land(&mut sim, &db, "sing", a, Landing::On(b)), "{profile:?}");
        steps(&mut sim, seconds_to_ticks(0.5));
        assert!(land(&mut sim, &db, "hum", a, Landing::On(b)), "{profile:?}");
        steps(&mut sim, seconds_to_ticks(0.25));
        assert!(land(&mut sim, &db, "sing", a, Landing::On(b)), "{profile:?}");
        assert_eq!(factor(&sim), 2.0, "{profile:?}: the first");
        let mut sim = reload(&sim, &db);
        steps(&mut sim, seconds_to_ticks(0.5));
        assert_eq!(factor(&sim), 3.0, "{profile:?}: the second, though the first weapon hit again");
        steps(&mut sim, seconds_to_ticks(2.0));
        assert_eq!(factor(&sim), 1.0, "{profile:?}: none");
    }
}

/// The renderer's glow follows the view's chant rows: one per chant, with its weapon and its own end, also where one
/// weapon chants twice, and none after the last end.
#[test]
fn every_chant_on_a_craft_has_a_view_row_of_its_own() {
    use crate::specials::StatusKind;
    for profile in FAMILY.into_iter().chain([Profile::Sta1Classic]) {
        let (mut sim, db) = sim(profile);
        let (a, b) = (ship(&mut sim, &db, 1, 0), ship(&mut sim, &db, 1, 50));
        let (sing, start, second) = (db.key("sing").unwrap(), sim.clock, seconds_to_ticks(1.0));
        let rows = |sim: &Sim| -> Vec<(EntityId, sta_core::ContentKey, sta_core::Tick)> {
            sim.view().a1_specials.statuses.iter().filter_map(|s| match s.kind {
                StatusKind::Chant { weapon, ends } => Some((s.unit, weapon, ends)),
                _ => None,
            }).collect()
        };
        sim.specials.begin_chant(b, a, sing, start + second);
        steps(&mut sim, second / 2);
        sim.specials.begin_chant(b, a, sing, start + 2 * second);
        steps(&mut sim, 1);
        assert_eq!(rows(&sim), [(b, sing, start + second), (b, sing, start + 2 * second)], "{profile:?}: both, on the target only");
        steps(&mut sim, second / 2);
        assert_eq!(rows(&sim), [(b, sing, start + 2 * second)], "{profile:?}: the second runs on");
        steps(&mut sim, second);
        assert_eq!(rows(&sim), [], "{profile:?}: none");
    }
}

/// A pause, a chant and a made object need the shooter's team, not the shooter.
#[test]
fn a_shot_lands_after_its_shooter_is_gone() {
    for profile in FAMILY {
        let (mut sim, db) = sim(profile);
        let (friend, enemy) = (ship(&mut sim, &db, 1, 50), ship(&mut sim, &db, 2, 60));
        let mote = craft(&mut sim, &db, "mote", 1, 0);
        sim.despawn(mote, None);
        let gone = Shooter { id: mote, owner: PlayerId(1) };
        assert!(land_from(&mut sim, &db, "sing", gone, Landing::On(friend)), "{profile:?}");
        assert!(land_from(&mut sim, &db, "halt", gone, Landing::At(at(40))), "{profile:?}");
        assert!(land_from(&mut sim, &db, "make", gone, Landing::At(at(20))), "{profile:?}");
        assert!(!land_from(&mut sim, &db, "charge", gone, Landing::On(friend)), "{profile:?}: nobody's energy");
        assert_eq!([friend, enemy].map(|id| sim.specials.stasis(id, sim.clock)), [false, true], "{profile:?}");
        assert_eq!(sim.units.get(balls(&sim, &db)[0]).unwrap().owner, PlayerId(1), "{profile:?}");
        reload(&sim, &db);
    }
}

/// A saved charge of a weapon that charges nothing is refused.
#[test]
fn a_bad_saved_charge_is_refused() {
    let (mut sim, db) = sim(Profile::Fo4);
    let (a, b) = (ship(&mut sim, &db, 1, 0), ship(&mut sim, &db, 1, 50));
    let charge = |weapon: &str| super::Charge { source: a, target: b, weapon: db.key(weapon).unwrap() };
    assert!(super::State::from_rows(vec![charge("charge")], Some(&db)).is_some());
    assert!(super::State::from_rows(vec![charge("sing")], Some(&db)).is_none());
}

/// An object made by an object belongs to the same team, also after a load; each goes when its own life ends.
#[test]
fn a_chain_of_objects_keeps_its_team() {
    for profile in FAMILY {
        let (mut sim, db) = sim(profile);
        let a = ship(&mut sim, &db, 1, 0);
        assert!(land(&mut sim, &db, "make", a, Landing::At(at(80))), "{profile:?}");
        let first = balls(&sim, &db)[0];
        assert!(land(&mut sim, &db, "make", first, Landing::At(at(90))), "{profile:?}");
        let mut sim = reload(&sim, &db);
        let made = balls(&sim, &db);
        assert_eq!(made.len(), 2, "{profile:?}");
        assert!(made.iter().all(|&id| sim.units.get(id).unwrap().owner == PlayerId(1)), "{profile:?}");
        steps(&mut sim, seconds_to_ticks(1.0) + 1);
        assert!(balls(&sim, &db).is_empty(), "{profile:?}");
    }
}

/// Data that makes objects without end stops at the limit, and making goes on once some are gone.
#[test]
fn objects_without_end_stop_at_the_limit() {
    let (mut sim, db) = sim(Profile::Fo4);
    let a = ship(&mut sim, &db, 1, 0);
    let made = (0..MADE_OBJECTS + 5).filter(|_| land(&mut sim, &db, "make", a, Landing::At(at(80)))).count();
    assert_eq!(made, MADE_OBJECTS);
    assert_eq!(balls(&sim, &db).len(), MADE_OBJECTS);
    steps(&mut sim, seconds_to_ticks(1.0) + 2);
    assert!(land(&mut sim, &db, "make", a, Landing::At(at(80))));
}
