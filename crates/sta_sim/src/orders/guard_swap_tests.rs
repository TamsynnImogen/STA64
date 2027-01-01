//! Guards of a ward that a replacement weapon turns into another craft. Class names here are
//! invented and the scenes are authored.

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, MapDef, Profile, UnitDef, WeaponDef, WeaponKind};

use super::Job;
use crate::command::{Command, CommandKind, Order, Target};
use crate::movement::approach_tests;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{EntityId, Fixed, PlayerId, Sim, TeamId, Vec3, WorldSource};

const OWNER: PlayerId = PlayerId(1);
const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const FOLLOWS: &str = "replacementRegisterAsNew = 0\n";

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// A station, or a craft that flies as the unarmed stand-in ship of the approach tests does.
fn class(profile: Profile, odf: &str, station: bool, weapon: Option<&str>) -> UnitDef {
    let mut def = if station {
        UnitDef::new(odf, "starbase")
    } else {
        let ships = approach_tests::db(profile, None);
        let mut def = ships.unit(ships.key("st_target").unwrap()).unwrap().clone();
        def.odf = odf.into();
        def
    };
    def.hull = Fixed::from_int(100);
    def.radius = Fixed::from_int(12);
    def.sensor = Fixed::from_int(6000);
    def.special_energy_max = Fixed::from_int(100);
    def.hardpoints = weapon.iter().map(|w| Hardpoint { weapon: DefRef::new(*w), node: "hp01".into(), arc: None }).collect();
    def
}

/// `gs_first` turns into `gs_second` and a `gs_other`, `gs_second` into `gs_third`, and the station
/// `gs_base` into `gs_base_b`. Each weapon has `keys`.
fn world(profile: Profile, keys: &str) -> (Arc<ContentDb>, Sim) {
    let mut b = ContentDb::builder().profile(profile).features(profile.features())
        .unit(class(profile, "gs_guard", false, None))
        .unit(class(profile, "gs_first", false, Some("gs_swap_1")))
        .unit(class(profile, "gs_second", false, Some("gs_swap_2")))
        .unit(class(profile, "gs_third", false, None))
        .unit(class(profile, "gs_other", false, None))
        .unit(class(profile, "gs_base", true, Some("gs_swap_3")))
        .unit(class(profile, "gs_base_b", true, None));
    for (name, results) in [("gs_swap_1", &["gs_second", "gs_other"][..]), ("gs_swap_2", &["gs_third"]), ("gs_swap_3", &["gs_base_b"])] {
        let classes: String = results.iter().enumerate().map(|(i, r)| format!("replacement{i}Class0 = {r}\n")).collect();
        let raw = sta_odf::resolve(name, &mut |_| Some(format!("classLabel = replaceweapon\n{classes}{keys}"))).unwrap();
        let mut weapon = WeaponDef::new(name, "replaceweapon", WeaponKind::Beam);
        weapon.replace = sta_content::lifecycle::replace_def(&raw);
        weapon.replacement_keeps_log = raw.bool("replacementRegisterAsNew") == Some(false);
        b = b.weapon(weapon);
    }
    let db = Arc::new(b.build().unwrap());
    let sim = Sim::from_setup(&GameSetup {
        seed: 7,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    (db, sim)
}

fn spawn(db: &ContentDb, sim: &mut Sim, odf: &str, pos: Vec3) -> EntityId {
    sim.spawn_def(db.key(odf).unwrap(), OWNER, pos, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn give(orders: impl IntoIterator<Item = Order>) -> Vec<Command> {
    orders.into_iter().enumerate().map(|(i, o)| Command { player: OWNER, seq: i as u32, kind: CommandKind::Order(o) }).collect()
}

fn swap(id: EntityId) -> Order {
    Order::Special { units: vec![id], slot: 0, target: Target::None }
}

fn guard(id: EntityId, ward: EntityId) -> Order {
    Order::Guard { units: vec![id], ward }
}

/// The ward of `id` and its stored offset.
fn job(sim: &Sim, id: EntityId) -> Option<(EntityId, Vec3)> {
    match sim.scripted.job(id) {
        Some(Job::Guard { ward, offset }) => Some((*ward, *offset)),
        _ => None,
    }
}

fn find(db: &ContentDb, sim: &Sim, odf: &str) -> EntityId {
    sim.units.iter().find(|u| Some(u.def) == db.key(odf)).unwrap().id
}

#[test]
fn guards_go_on_with_the_first_result_of_every_swap_at_the_offset_they_had() {
    for profile in HOOKS {
        let (db, mut sim) = world(profile, FOLLOWS);
        let first = spawn(&db, &mut sim, "gs_first", at(0, 0));
        let g = spawn(&db, &mut sim, "gs_guard", at(300, -200));
        sim.step(&give([guard(g, first)]));
        let offset = job(&sim, g).unwrap().1;
        sim.step(&give([swap(first)]));
        let second = find(&db, &sim, "gs_second");
        assert!(sim.unit(first).is_none());
        assert_eq!(job(&sim, g), Some((second, offset)), "{profile:?}: not the second result");
        sim.step(&[]);
        assert_eq!(job(&sim, g), Some((second, offset)), "{profile:?}: the order holds on the next tick");
        sim.step(&give([swap(second)]));
        let third = find(&db, &sim, "gs_third");
        assert_eq!(job(&sim, g), Some((third, offset)), "{profile:?}");
        // The guard comes along when the last ship of the line flies off.
        sim.step(&give([Order::Move { units: vec![third], to: at(0, 3000), queue: false, mode: None }]));
        for _ in 0..90 * sta_core::TICK_HZ {
            sim.step(&[]);
        }
        let (a, b) = (sim.unit(g).unwrap().pos, sim.unit(third).unwrap().pos);
        assert!(b.z > Fixed::from_int(2500) && (a.z - b.z).abs() < Fixed::from_int(600), "{profile:?}: {a:?} {b:?}");
    }
}

/// The original matches the first ship of a line only and drops this guard (docs/DIFFERENCES.md).
#[test]
fn a_guard_ordered_onto_a_ship_that_was_swapped_before_follows_the_next_swap_too() {
    for profile in HOOKS {
        let (db, mut sim) = world(profile, FOLLOWS);
        let first = spawn(&db, &mut sim, "gs_first", at(0, 0));
        let g = spawn(&db, &mut sim, "gs_guard", at(300, -200));
        sim.step(&give([swap(first)]));
        let second = find(&db, &sim, "gs_second");
        sim.step(&give([guard(g, second)]));
        sim.step(&give([swap(second)]));
        assert_eq!(job(&sim, g).map(|j| j.0), Some(find(&db, &sim, "gs_third")), "{profile:?}");
    }
}

#[test]
fn guards_stop_when_the_new_ship_opens_a_log_entry_of_its_own() {
    for profile in HOOKS {
        for keys in ["", "replacementRegisterAsNew = 1\n"] {
            let (db, mut sim) = world(profile, keys);
            let first = spawn(&db, &mut sim, "gs_first", at(0, 0));
            let g = spawn(&db, &mut sim, "gs_guard", at(300, -200));
            sim.step(&give([guard(g, first)]));
            assert!(job(&sim, g).is_some());
            sim.step(&give([swap(first)]));
            assert_eq!(job(&sim, g), None, "{profile:?} {keys:?}");
            assert_eq!(sim.unit(g).unwrap().target, None);
        }
    }
}

#[test]
fn a_ward_that_outlives_its_replacement_keeps_its_guards_until_it_is_gone() {
    for profile in HOOKS {
        let (db, mut sim) = world(profile, "replacementRegisterAsNew = 0\nreplacementKeepOwner = 1\n");
        let first = spawn(&db, &mut sim, "gs_first", at(0, 0));
        let g = spawn(&db, &mut sim, "gs_guard", at(300, -200));
        sim.step(&give([guard(g, first)]));
        sim.step(&give([swap(first)]));
        let second = find(&db, &sim, "gs_second");
        // The new ship guards the one it came from.
        sim.step(&give([guard(second, first)]));
        assert_eq!(job(&sim, g).map(|j| j.0), Some(first), "{profile:?}");
        sim.retire(first);
        assert_eq!(job(&sim, g).map(|j| j.0), Some(second), "{profile:?}");
        assert_eq!(job(&sim, second), None, "{profile:?}: no ship guards itself");
    }
}

#[test]
fn an_order_given_on_the_tick_of_a_swap_or_after_it_finds_the_new_ward() {
    for profile in HOOKS {
        for (late, class, result) in [(false, "gs_first", "gs_second"), (true, "gs_first", "gs_second"), (false, "gs_base", "gs_base_b"), (true, "gs_base", "gs_base_b")] {
            let (db, mut sim) = world(profile, FOLLOWS);
            let ward = spawn(&db, &mut sim, class, at(0, 0));
            let g = spawn(&db, &mut sim, "gs_guard", at(300, -200));
            if late {
                sim.step(&give([swap(ward)]));
                sim.step(&give([guard(g, ward)]));
            } else {
                sim.step(&give([guard(g, ward), swap(ward)]));
            }
            let next = find(&db, &sim, result);
            let (of, offset) = job(&sim, g).unwrap_or_else(|| panic!("{profile:?} {class} late {late}: no order"));
            assert_eq!(of, next, "{profile:?} {class} late {late}");
            assert!(offset != Vec3::ZERO);
            sim.step(&[]);
            assert_eq!(job(&sim, g), Some((next, offset)), "{profile:?} {class} late {late}");
        }
    }
}

/// A starbase that an instant replacement turns into another at once, as it stands on the map.
#[test]
fn a_guard_of_a_station_swapped_on_the_first_ticks_keeps_its_station() {
    for profile in HOOKS {
        for wait in 0..5 {
            let (db, mut sim) = world(profile, "replacementRegisterAsNew = 0\nreplacementInstantPlayer = 1\nreplacementInstantAI = 1\n");
            let ward = spawn(&db, &mut sim, "gs_base", at(0, 0));
            let g = spawn(&db, &mut sim, "gs_guard", at(0, -3000));
            for _ in 0..wait {
                sim.step(&[]);
            }
            sim.step(&give([guard(g, ward)]));
            for _ in 0..60 * sta_core::TICK_HZ {
                sim.step(&[]);
            }
            let next = find(&db, &sim, "gs_base_b");
            assert_eq!(job(&sim, g).map(|j| j.0), Some(next), "{profile:?} order on tick {wait}");
            let p = sim.unit(g).unwrap().pos;
            assert!((p.x * p.x + p.z * p.z).sqrt() < Fixed::from_int(1000), "{profile:?} order on tick {wait}: {p:?}");
        }
    }
}

#[test]
fn a_mission_script_that_exchanges_the_ward_keeps_its_guards() {
    for profile in HOOKS {
        let (db, mut sim) = world(profile, "");
        let first = spawn(&db, &mut sim, "gs_first", at(0, 0));
        let g = spawn(&db, &mut sim, "gs_guard", at(300, -200));
        sim.step(&give([guard(g, first)]));
        assert!(sim.script_replace(1, first, db.key("gs_third").unwrap()));
        assert_eq!(job(&sim, g).map(|j| j.0), Some(find(&db, &sim, "gs_third")), "{profile:?}");
    }
}

/// A change of class by rank and one by a new owner, of a ship and of a station.
#[test]
fn guards_go_on_with_a_ward_that_changes_class_by_rank_or_owner() {
    for profile in HOOKS {
        for (class, next) in [("gs_first", "gs_third"), ("gs_base", "gs_base_b")] {
            for by_owner in [false, true] {
                let (db, mut sim) = world(profile, "");
                let ward = spawn(&db, &mut sim, class, at(0, 0));
                let g = spawn(&db, &mut sim, "gs_guard", at(300, -200));
                sim.step(&give([guard(g, ward)]));
                let offset = job(&sim, g).unwrap().1;
                let key = db.key(next).unwrap();
                let new = if by_owner { sim.swap_owner_class(&db, ward, key) } else { sim.promote_vessel(&db, ward, key) }.unwrap();
                assert_eq!(job(&sim, g), Some((new, offset)), "{profile:?} {class} by owner {by_owner}");
            }
        }
    }
}

#[test]
fn a_guard_that_changed_its_ward_goes_on_the_same_after_a_load() {
    let (db, mut sim) = world(Profile::Fo4, FOLLOWS);
    let first = spawn(&db, &mut sim, "gs_first", at(0, 0));
    let g = spawn(&db, &mut sim, "gs_guard", at(300, -200));
    sim.step(&give([guard(g, first)]));
    sim.step(&give([swap(first)]));
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    let second = find(&db, &sim, "gs_second");
    for s in [&mut sim, &mut loaded] {
        s.step(&give([swap(second)]));
        s.step(&[]);
        assert!(job(s, g).is_some());
    }
    assert_eq!(sim.digest(), loaded.digest());
}

/// A script's go command after a ship goes on with its successor as a guard does, and ends where a guard's ends.
#[test]
fn followers_of_a_ship_go_on_with_the_first_result_of_a_swap() {
    for profile in HOOKS {
        for (keys, goes_on) in [(FOLLOWS, true), ("", false)] {
            let (db, mut sim) = world(profile, keys);
            let first = spawn(&db, &mut sim, "gs_first", at(0, 0));
            let f = spawn(&db, &mut sim, "gs_guard", at(300, -200));
            let go = CommandKind::ScriptOrder(Order::Follow { units: vec![f], target: first, warp: false });
            sim.step(&[Command { player: OWNER, seq: 0, kind: go }]);
            sim.step(&give([swap(first)]));
            let after = match sim.scripted.job(f) {
                Some(Job::Follow { target, .. }) => Some(*target),
                _ => None,
            };
            assert_eq!(after, goes_on.then(|| find(&db, &sim, "gs_second")), "{profile:?}");
        }
    }
}
