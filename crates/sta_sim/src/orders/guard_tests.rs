//! LUA-39 guard order, on the SIM-36 stand-in ships (`approach_tests::db`: a
//! 140-impulse destroyer with a 400-range beam, a far-seeing copy `st_seer`
//! and an unarmed `st_target`). All numbers are authored.

use sta_content::Profile;
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use super::Job;
use crate::command::{Command, CommandKind, Edit, Order};
use crate::event::SimEvent;
use crate::movement::approach_tests;
use crate::{Sim, WorldSource};

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
const HZ: u32 = TICK_HZ;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}
fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}
fn flat(a: Vec3, b: Vec3) -> Fixed {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
}
fn pos(sim: &Sim, id: EntityId) -> Vec3 {
    sim.unit(id).unwrap().pos
}
fn order(player: u8, seq: u32, o: Order) -> Command {
    Command { player: PlayerId(player), seq, kind: CommandKind::Order(o) }
}

fn run(sim: &mut Sim, first: Vec<Command>, ticks: u32) -> Vec<SimEvent> {
    let mut out = Vec::new();
    for i in 0..ticks {
        let cmds = if i == 0 { first.clone() } else { Vec::new() };
        out.extend(WorldSource::step(sim, &cmds).events);
    }
    out
}

/// A guard (`st_seer`, seat 1), its ward (`st_target`, seat 1) and the sim.
fn pair() -> (Sim, std::sync::Arc<sta_content::ContentDb>, EntityId, EntityId) {
    pair_in(Profile::Sta2Classic)
}

fn pair_in(profile: Profile) -> (Sim, std::sync::Arc<sta_content::ContentDb>, EntityId, EntityId) {
    let sim = approach_tests::sim(approach_tests::db(profile, Some(1100)));
    let db = std::sync::Arc::clone(sim.content.as_ref().unwrap());
    let mut sim = sim;
    let ward = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let guard = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), v(250, 0), AHEAD).unwrap();
    (sim, db, guard, ward)
}

#[test]
fn a_guard_follows_a_moving_ward_and_keeps_its_station() {
    let (mut sim, _db, guard, ward) = pair();
    run(&mut sim, vec![order(1, 0, Order::Guard { units: vec![guard], ward })], 2);
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { ward: w, .. }) if *w == ward));
    // The ward flies a long way; the guard keeps within a few spacings of it.
    run(&mut sim, vec![order(1, 1, Order::Move { units: vec![ward], to: v(0, 3000), queue: false, mode: None })], 1);
    let mut worst = Fixed::ZERO;
    for tick in 0..(120 * HZ) {
        run(&mut sim, vec![], 1);
        if tick > 10 * HZ {
            worst = worst.max(flat(pos(&sim, guard), pos(&sim, ward)));
        }
    }
    assert!(pos(&sim, ward).z > n(1000), "the ward did not move: {:?}", pos(&sim, ward));
    assert!(worst < n(600), "the guard lagged {worst:?} behind");
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { .. })));
}

#[test]
fn a_guard_takes_the_wards_attacker_and_goes_back_when_it_is_dead() {
    let (mut sim, db, guard, ward) = pair();
    // On the guard's side: the Armada II family guard turns toward the attacker but does not
    // leave its far point (#2233), so the attacker comes into its reach.
    let foe = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(2), v(900, 0), AHEAD).unwrap();
    run(&mut sim, vec![order(1, 0, Order::Guard { units: vec![guard], ward })], 2);
    // The enemy attacks the ward; the guard answers it.
    let ev = run(&mut sim, vec![order(2, 0, Order::Attack { units: vec![foe], target: ward })], 40 * HZ);
    assert!(ev.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == guard)), "the guard never fired");
    assert!(sim.weapons.attack_of(guard).is_none_or(|t| t == foe));
    // Kill the attacker: the guard drops the fight and returns to the ward.
    run(&mut sim, vec![Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::Kill(foe)) }], 60 * HZ);
    assert!(sim.weapons.attack_of(guard).is_none());
    assert!(flat(pos(&sim, guard), pos(&sim, ward)) < n(400));
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { .. })));
}

/// Native keeps STA64's authored guard: it answers an attacker from across the ward through an
/// ordinary attack order and goes back to its station.
#[test]
fn a_native_guard_attacks_the_wards_attacker_and_goes_back_when_it_is_dead() {
    let (mut sim, db, guard, ward) = pair_in(Profile::Native);
    let foe = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(2), v(0, 900), AHEAD).unwrap();
    run(&mut sim, vec![order(1, 0, Order::Guard { units: vec![guard], ward })], 2);
    let ev = run(&mut sim, vec![order(2, 0, Order::Attack { units: vec![foe], target: ward })], 40 * HZ);
    assert!(ev.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == guard)), "the guard never fired");
    run(&mut sim, vec![Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::Kill(foe)) }], 60 * HZ);
    assert!(sim.weapons.attack_of(guard).is_none());
    assert!(flat(pos(&sim, guard), pos(&sim, ward)) < n(400));
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { .. })));
}

#[test]
fn a_guard_stops_when_the_ward_dies() {
    let (mut sim, _db, guard, ward) = pair();
    run(&mut sim, vec![order(1, 0, Order::Guard { units: vec![guard], ward })], 2);
    run(&mut sim, vec![order(1, 1, Order::Move { units: vec![ward], to: v(0, 2000), queue: false, mode: None })], 30 * HZ);
    run(&mut sim, vec![Command { player: PlayerId::SCRIPT, seq: 2, kind: CommandKind::Edit(Edit::Kill(ward)) }], 5);
    assert!(sim.scripted.job(guard).is_none(), "the order outlived the ward");
    assert!(sim.unit(guard).unwrap().target.is_none());
    let at = pos(&sim, guard);
    run(&mut sim, vec![], 10 * HZ);
    assert!(flat(at, pos(&sim, guard)) < n(40), "the guard kept flying");
}

#[test]
fn armada_one_uses_a_starbase_as_a_guard_ward_and_preserves_it_on_load() {
    let source = approach_tests::db(Profile::Sta1Classic, None);
    let mut station = sta_content::UnitDef::new("base", "starbase");
    station.hull = n(1000);
    let db = sta_content::ContentDb::builder().profile(Profile::Sta1Classic)
        .unit(source.unit(source.key("st_target").unwrap()).unwrap().clone())
        .unit(station).build().unwrap();
    let guard_def = db.key("st_target").unwrap();
    let ward_def = db.key("base").unwrap();
    let mut sim = approach_tests::sim(db);
    let guard = sim.spawn_def(guard_def, PlayerId(1), v(300, 0), AHEAD).unwrap();
    let ward = sim.spawn_def(ward_def, PlayerId(1), v(0, 0), AHEAD).unwrap();
    sim.edit_alert(guard, crate::command::AlertState::Green);
    run(&mut sim, vec![order(1, 0, Order::Guard { units: vec![guard], ward })], 1);
    assert_eq!(sim.alert_of(guard), crate::command::AlertState::Red);
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { ward: current, .. }) if *current == ward));
    let loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(sim.digest(), loaded.digest());
}

#[test]
fn the_order_is_validated_and_replaced_like_the_other_orders() {
    let (mut sim, db, guard, ward) = pair();
    let foe = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(900, 900), AHEAD).unwrap();
    let take = |sim: &mut Sim, c: Command| WorldSource::step(sim, &[c]).events;
    // Self-guard, an unknown ward and a dead id are refused: no row.
    for (seq, w) in [(0, guard), (1, EntityId(9999))] {
        let ev = take(&mut sim, order(1, seq, Order::Guard { units: vec![guard], ward: w }));
        assert!(sim.scripted.job(guard).is_none());
        assert!(ev.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "no rejection for ward {w:?}");
    }
    // Nor may a player give the order to another seat's craft.
    take(&mut sim, order(2, 0, Order::Guard { units: vec![guard], ward: foe }));
    assert!(sim.scripted.job(guard).is_none());
    // The script seat may.
    take(&mut sim, order(PlayerId::SCRIPT.0, 0, Order::Guard { units: vec![guard], ward: foe }));
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { ward: w, .. }) if *w == foe));
    // The ward itself in the list is skipped; the rest take it.
    let other = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), v(-250, 0), AHEAD).unwrap();
    take(&mut sim, order(1, 3, Order::Guard { units: vec![ward, other], ward }));
    assert!(sim.scripted.job(ward).is_none());
    assert!(matches!(sim.scripted.job(other), Some(Job::Guard { .. })));
    // A new move replaces it.
    take(&mut sim, order(1, 4, Order::Move { units: vec![other], to: v(-600, 0), queue: false, mode: None }));
    assert!(sim.scripted.job(other).is_none());
}

#[test]
fn a_guard_order_survives_a_snapshot_byte_for_byte_and_the_loader_refuses_forged_rows() {
    let (mut sim, cdb, guard, ward) = pair();
    run(&mut sim, vec![order(1, 0, Order::Guard { units: vec![guard], ward })], 2);
    run(&mut sim, vec![order(1, 1, Order::Move { units: vec![ward], to: v(0, 700), queue: false, mode: None })], 5 * HZ);
    let db = sim.content.clone();
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), db.clone()).unwrap();
    assert_eq!(loaded.digest(), sim.digest());
    assert_eq!(loaded.snapshot(), sim.snapshot(), "save, load, save");
    for _ in 0..(20 * HZ) {
        assert_eq!(WorldSource::step(&mut sim, &[]).view.digest, WorldSource::step(&mut loaded, &[]).view.digest);
    }
    assert_eq!(loaded.snapshot(), sim.snapshot());
    // Self-guard, an unknown ward and a ward that is neither craft nor station are refused on load.
    let other = sim.spawn_def(cdb.key("st_target").unwrap(), PlayerId(1), v(900, 0), AHEAD).unwrap();
    let prop = sim.unit_mut(other).unwrap();
    prop.kind = crate::world::EntityKind::Prop;
    prop.crew = None;
    for bad in [guard, EntityId(9999), other] {
        let mut forged = Sim::from_snapshot(&sim.snapshot(), db.clone()).unwrap();
        forged.scripted.rows.insert(guard, Job::Guard { ward: bad, offset: Vec3::ZERO });
        assert!(Sim::from_snapshot(&forged.snapshot(), db.clone()).is_err(), "ward {bad:?} accepted");
    }
}

#[test]
fn a_guard_changes_the_digest_and_ending_it_leaves_no_row() {
    let (mut a, _db, guard, ward) = pair();
    let (mut b, ..) = pair();
    run(&mut a, vec![], 30);
    run(&mut b, vec![order(1, 0, Order::Guard { units: vec![guard], ward })], 30);
    assert_ne!(a.digest(), b.digest());
    // Ending the guard again leaves a state without rows hashing as before.
    run(&mut b, vec![order(1, 1, Order::Stop { units: vec![guard] })], 1);
    assert!(b.scripted.job(guard).is_none() && b.scripted.is_empty());
}

/// A pinned whole-state digest sample that contains a guard row (LUA-39). A change of
/// the guard's rules, or of anything the digest covers, moves it on purpose.
#[test]
fn a_whole_state_digest_with_a_guard_is_pinned() {
    let (mut sim, _db, guard, ward) = pair();
    run(&mut sim, vec![order(1, 0, Order::Guard { units: vec![guard], ward })], 2);
    run(&mut sim, vec![order(1, 1, Order::Move { units: vec![ward], to: v(0, 900), queue: false, mode: None })], 20 * HZ);
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { .. })));
    assert_eq!(sim.digest(), PINNED_DIGEST);
}

const PINNED_DIGEST: u64 = 0x551b_dadb_c7d2_95ef;

// ---- Armada I (#1474): the rule measured on the original; the numbers are authored.

/// Armada I's stand-in ships: an armed `a1_ship`, an unarmed `a1_hull` and a station `a1_base`.
fn a1_db() -> std::sync::Arc<sta_content::ContentDb> {
    use sta_content::{ContentDb, DefRef, Hardpoint, MoveStats, UnitDef, WeaponDef, WeaponKind};
    let mut gun = WeaponDef::new("a1_gun", "phaser", WeaponKind::Beam);
    gun.range = n(400);
    gun.damage = n(1);
    gun.refire = 30;
    gun.duration = 5;
    let mut ship = UnitDef::new("a1_ship", "craft");
    ship.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 1.0);
    ship.movement.combat_speed = n(70);
    ship.radius = n(12);
    ship.sensor = n(6000);
    ship.hull = n(100_000);
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("a1_gun"), node: "hp01".into(), arc: None }];
    let mut hull = ship.clone();
    hull.odf = "a1_hull".into();
    hull.hardpoints.clear();
    let mut base = UnitDef::new("a1_base", "starbase");
    base.radius = n(60);
    base.hull = n(100_000);
    base.sensor = n(6000);
    let profile = Profile::Sta1Classic;
    std::sync::Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .weapon(gun).unit(ship).unit(hull).unit(base).build().unwrap())
}

fn a1_sim() -> (Sim, std::sync::Arc<sta_content::ContentDb>) {
    let db = a1_db();
    (approach_tests::sim_with(std::sync::Arc::clone(&db)), db)
}

fn spawn(sim: &mut Sim, db: &sta_content::ContentDb, def: &str, player: u8, at: Vec3) -> EntityId {
    sim.spawn_def(db.key(def).unwrap(), PlayerId(player), at, AHEAD).unwrap()
}

#[test]
fn armada_one_guard_settles_a_fixed_distance_from_a_moved_ward() {
    let (mut sim, db) = a1_sim();
    let ward = spawn(&mut sim, &db, "a1_hull", 1, v(0, 0));
    let guard = spawn(&mut sim, &db, "a1_ship", 1, v(250, 0));
    run(&mut sim, vec![order(1, 0, Order::Guard { units: vec![guard], ward })], 2);
    run(&mut sim, vec![order(1, 1, Order::Move { units: vec![ward], to: v(0, 700), queue: false, mode: None })], 60 * HZ);
    assert!(pos(&sim, ward).z > n(650), "the ward did not get there: {:?}", pos(&sim, ward));
    let d = flat(pos(&sim, guard), pos(&sim, ward));
    assert!((d - n(super::guard::A1_SPACING)).abs() <= n(6), "the guard settled {d:?} from the ward");
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { .. })));
}

/// A player may set a guard beside an enemy's craft in every game; STA64's own content keeps to friends.
#[test]
fn a_player_may_guard_an_enemy_craft_except_in_native() {
    for profile in Profile::ALL {
        let (mut sim, db, guard, _) = pair_in(profile);
        let foe = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(900, 900), AHEAD).unwrap();
        run(&mut sim, vec![order(1, 0, Order::Guard { units: vec![guard], ward: foe })], 1);
        let taken = matches!(sim.scripted.job(guard), Some(Job::Guard { ward, .. }) if *ward == foe);
        assert_eq!(taken, profile != Profile::Native, "{profile:?}");
    }
}

#[test]
fn armada_one_guard_takes_a_station_and_an_enemy_craft_as_ward() {
    let (mut sim, db) = a1_sim();
    let base = spawn(&mut sim, &db, "a1_base", 1, v(0, 0));
    let guard = spawn(&mut sim, &db, "a1_ship", 1, v(400, 0));
    let foe = spawn(&mut sim, &db, "a1_hull", 2, v(-900, 900));
    run(&mut sim, vec![order(1, 0, Order::Guard { units: vec![guard], ward: base })], 30 * HZ);
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { ward, .. }) if *ward == base));
    let d = flat(pos(&sim, guard), pos(&sim, base));
    assert!(d <= n(120) && d >= n(60), "the guard keeps by the station: {d:?}");
    // The save keeps a station ward.
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    for _ in 0..HZ {
        assert_eq!(WorldSource::step(&mut sim, &[]).view.digest, WorldSource::step(&mut loaded, &[]).view.digest);
    }
    run(&mut sim, vec![order(1, 1, Order::Guard { units: vec![guard], ward: foe })], 2);
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { ward, .. }) if *ward == foe), "an enemy craft is a ward in Armada I");
}

#[test]
fn armada_one_guard_at_green_fires_at_the_wards_attacker_without_leaving() {
    let (mut sim, db) = a1_sim();
    let ward = spawn(&mut sim, &db, "a1_hull", 1, v(0, 0));
    let guard = spawn(&mut sim, &db, "a1_ship", 1, v(100, 0));
    let foe = spawn(&mut sim, &db, "a1_ship", 2, v(0, 330));
    run(&mut sim, vec![
        order(1, 0, Order::Guard { units: vec![guard], ward }),
        order(1, 1, Order::Alert { units: vec![guard], level: crate::command::AlertState::Green }),
    ], 2);
    let ev = run(&mut sim, vec![order(2, 0, Order::Attack { units: vec![foe], target: ward })], 20 * HZ);
    assert!(ev.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == ward || *shooter == foe)), "the foe never fired");
    assert!(ev.iter().any(|e| matches!(e, SimEvent::Hit { target, by, .. } if *target == foe && *by == guard)), "the guard never hit the attacker");
    assert!(sim.weapons.attack_of(guard).is_none(), "no attack order: no chase");
    assert!(flat(pos(&sim, guard), pos(&sim, ward)) <= n(110), "the guard left its place");
    // The ward gone: the guard stops.
    run(&mut sim, vec![Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::Kill(ward)) }], 3);
    assert!(sim.scripted.job(guard).is_none());
}

#[test]
fn armada_one_patrol_keeps_its_loop_firing_at_red_and_under_fire_at_green() {
    use crate::command::AlertState;
    for (level, fires) in [(AlertState::Red, true), (AlertState::Green, false)] {
        let (mut sim, db) = a1_sim();
        let ship = spawn(&mut sim, &db, "a1_ship", 1, v(0, 0));
        let foe = spawn(&mut sim, &db, "a1_ship", 2, v(250, 400));
        run(&mut sim, vec![order(1, 0, Order::Alert { units: vec![ship], level })], 1);
        let ev = run(&mut sim, vec![order(1, 1, Order::Patrol { units: vec![ship], points: vec![v(0, 0), v(0, 900)] })], 12 * HZ);
        assert_eq!(ev.iter().any(|e| matches!(e, SimEvent::Hit { target, by, .. } if *target == foe && *by == ship)), fires, "{level:?}");
        assert!(ev.iter().any(|e| matches!(e, SimEvent::Hit { target, by, .. } if *target == ship && *by == foe)), "{level:?}: the foe fired at it");
        assert!(matches!(sim.scripted.job(ship), Some(Job::Patrol { .. })), "{level:?}: the patrol goes on");
        assert!(sim.weapons.attack_of(ship).is_none(), "{level:?}: no halt to fight");
        let z: Vec<Fixed> = (0..20 * HZ).map(|_| { run(&mut sim, vec![], 1); pos(&sim, ship).z }).collect();
        assert!(z.iter().any(|z| *z > n(800)) && z.iter().any(|z| *z < n(100)), "{level:?}: it flies the whole loop");
    }
}
