//! The Armada II family fleets and strike forces (planner part 4), on hand-built views, invented
//! plans and the fake content (made up for tests: no game data).

use std::sync::Arc;

use sta_content::{Aip, ContentDb, MapDef, Profile, StrategicMap as Settings};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TeamId, Tick, Vec3};
use sta_sim::command::{CommandKind, Order};
use sta_sim::setup::Controller;
use sta_sim::view::{PlayerView, Relation, UnitFlags, UnitView, WorldView};
use sta_sim::SimEvent;

use super::*;
use crate::skirmish::plan::Plan;
use crate::skirmish::{PERIOD, Params, SkirmishConfig};

const ME: PlayerId = PlayerId(0);
const FOE: PlayerId = PlayerId(1);

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

const BOUNDS: (Vec3, Vec3) = (
    Vec3 { x: Fixed::from_int(-4000), y: Fixed::from_int(-400), z: Fixed::from_int(-4000) },
    Vec3 { x: Fixed::from_int(4000), y: Fixed::from_int(400), z: Fixed::from_int(4000) },
);

/// The fake content in `profile`, with invented `shipType` letters: the frigate a combat ship,
/// the cruiser artillery, the miner a scout-letter class; the station a starbase.
fn content(profile: Profile) -> Arc<ContentDb> {
    content_with(profile, |_| {})
}

/// [`content`] with invented formation files.
fn content_with_formations(profile: Profile) -> Arc<ContentDb> {
    Arc::new((*content(profile)).clone().with_formations(sta_content::fake::formations()))
}

/// [`content`] with `edit` applied to every unit definition.
fn content_with(profile: Profile, edit: impl Fn(&mut sta_content::UnitDef)) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile);
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        u.attack_power = Some(n(2));
        u.stats.ship_type = match u.odf.as_str() {
            "fx_frigate" => Some("c".into()),
            "fx_cruiser" => Some("a".into()),
            _ => None,
        };
        if u.odf == "fx_station" {
            u.is_starbase = true;
        }
        edit(&mut u);
        b = b.unit(u);
    }
    let settings = Settings {
        threat_map_resolution: Some(2000), relaxation_coefficient: Some(Fixed::ZERO), relaxation_cycles: Some(0),
        death_map_resolution: Some(2000), empire_map_resolution: Some(2000), exploration_map_resolution: Some(2000),
        goal_map_resolution: Some(2000),
    };
    Arc::new(b.build().unwrap().with_strategic_map(settings))
}

/// `text` with every goal kind's evaluation and execution limits at a thousand.
fn plan(text: &str) -> Plan {
    let limits: String = GoalKind::ALL.iter().map(|k| format!("int MAX_EVAL_{0} = 1000;\nint MAX_EXEC_{0} = 1000;\n", k.suffix())).collect();
    let mut plan = Plan::new(None);
    plan.load(&Aip::parse("invented.aip", &format!("{limits}{text}")).0);
    plan
}

fn controller(db: &Arc<ContentDb>, text: &str, skirmish: bool) -> SkirmishController {
    let mut map = MapDef::empty();
    map.bounds = BOUNDS;
    let cfg = SkirmishConfig {
        player: ME, race: "fx".into(), content: Arc::clone(db), home: at(-3000, -3000), enemy_starts: vec![at(3000, 3000)],
        nodes: Vec::new(), map: Some(Arc::new(map)), seed: 3, params: Params::with_plan(plan(text)),
    };
    let mut ai = SkirmishController::with_period(cfg, PERIOD);
    ai.instant_action = skirmish;
    ai
}

type Placed<'a> = (u32, PlayerId, &'a str, Vec3);

fn view(db: &ContentDb, clock: Tick, units: &[Placed]) -> WorldView {
    let unit = |&(id, owner, def, pos): &Placed| UnitView {
        id: EntityId(id), def: db.key(def).unwrap(), owner, pos, heading: (Fixed::ONE, Fixed::ZERO), speed: Fixed::ZERO,
        hull: [n(300); 2], shields: [[n(150); 2]; 4], crew: None, energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    };
    let player = |id: PlayerId, other: PlayerId| PlayerView {
        crew: None, id, team: TeamId(id.0), resources: vec![Fixed::ZERO; 4], officers: [Fixed::ZERO; 2], eliminated: false,
        relations: vec![(other, Relation::Enemy)],
    };
    WorldView {
        tick: clock,
        clock,
        units: units.iter().map(unit).collect(),
        players: vec![player(ME, FOE), player(FOE, ME)],
        ..WorldView::default()
    }
}

/// Run one AI step of `ai`'s fleets on `units` at `clock`, with `events`; the orders given.
fn fleet_step(ai: &mut SkirmishController, db: &ContentDb, clock: Tick, units: &[Placed], events: &[SimEvent]) -> Vec<Order> {
    let v = view(db, clock, units);
    let mut out = Vec::new();
    ai.absorb(v.tick, events);
    ai.observe_fleets(&v, events, &mut out);
    ai.run_fleets(&v, &mut out);
    out.into_iter().filter_map(|c| match c.kind {
        CommandKind::Order(o) => Some(o),
        _ => None,
    }).collect()
}

/// A fleet of `kind` with `ships`, sent to `dest`.
fn found(ai: &mut SkirmishController, kind: FleetKind, ships: &[u32], dest: Vec3) {
    let fleets = ai.fleets.as_mut().unwrap();
    let ships: Vec<EntityId> = ships.iter().map(|&s| EntityId(s)).collect();
    let i = fleets.found(kind, &ships, false);
    fleets.fleets[i].dest = Some(dest);
}

/// Whether `o` orders `id`.
fn mentions(o: &Order, id: EntityId) -> bool {
    match o {
        Order::Move { units, .. } | Order::MoveWarp { units, .. } | Order::Attack { units, .. } | Order::AttackAny { units }
        | Order::Scout { units } | Order::SearchAndDestroy { units } | Order::Guard { units, .. } | Order::Formation { units, .. } => units.contains(&id),
        _ => false,
    }
}

fn stage(ai: &SkirmishController) -> Stage {
    ai.fleets().unwrap().fleets()[0].stage
}


#[test]
fn an_attack_fleet_waits_moves_in_fights_and_stands_down() {
    for (profile, wait) in [(Profile::Sta2Classic, ATTACK_RALLY_WAIT), (Profile::Fo3, ATTACK_RALLY_WAIT), (Profile::Fo4, 0)] {
        let db = content_with_formations(profile);
        let mut ai = controller(&db, "", false);
        let dest = at(2000, 0);
        found(&mut ai, FleetKind::Attack, &[1, 2, 3, 4, 5], dest);
        let mut ships = vec![(1, ME, "fx_frigate", at(0, 0)), (2, ME, "fx_frigate", at(0, 100)),
            (3, ME, "fx_frigate", at(0, 200)), (4, ME, "fx_frigate", at(0, 250)), (5, ME, "fx_miner", at(0, 300))];
        assert!(fleet_step(&mut ai, &db, 0, &ships, &[]).is_empty(), "{profile:?}: idle to rally gives no order");
        assert_eq!(stage(&ai), Stage::Rally);
        let mut clock = AI_STEP_TICKS;
        while clock < wait {
            assert!(fleet_step(&mut ai, &db, clock, &ships, &[]).is_empty(), "{profile:?}: waits where it stands");
            clock += AI_STEP_TICKS;
        }
        let sent = fleet_step(&mut ai, &db, clock, &ships, &[]);
        assert!(matches!(&sent[..], [Order::Formation { units: formed, .. }, Order::MoveWarp { units, to, mode: Some(MoveMode::Formation), .. }]
            if formed == units && units.len() == 5 && *to == dest), "{profile:?}: {sent:?}");
        assert_eq!(stage(&ai), Stage::MoveIn);
        // One ship close, the others near, but two of five beyond the distance: a quarter or more.
        ships[0].3 = at(1900, 0);
        ships[1].3 = at(1500, 0);
        ships[2].3 = at(1400, 0);
        clock += AI_STEP_TICKS;
        assert!(fleet_step(&mut ai, &db, clock, &ships, &[]).is_empty(), "{profile:?}");
        // One of five beyond: under a quarter.
        ships[3].3 = at(1400, 100);
        clock += AI_STEP_TICKS;
        let fight = fleet_step(&mut ai, &db, clock, &ships, &[]);
        // The miner cannot attack: it gets no attack order.
        assert!(matches!(&fight[..], [Order::AttackAny { units }] if units.len() == 4), "{profile:?}: {fight:?}");
        assert_eq!(stage(&ai), Stage::Attack);
        let began = clock;
        // A hit keeps the attack going past its minimum.
        let hit = [SimEvent::Hit { target: EntityId(2), by: EntityId(9), weapon: ContentKey::NONE, facing: 0, shield: n(1), hull: Fixed::ZERO, at: dest }];
        clock += AI_STEP_TICKS;
        fleet_step(&mut ai, &db, clock, &ships, &hit);
        let hit_at = clock;
        while clock < hit_at + ATTACK_HIT_WINDOW - AI_STEP_TICKS {
            clock += AI_STEP_TICKS;
            fleet_step(&mut ai, &db, clock, &ships, &[]);
            assert_eq!(stage(&ai), Stage::Attack, "{profile:?}: hit within the window at {clock}");
        }
        clock += AI_STEP_TICKS;
        fleet_step(&mut ai, &db, clock, &ships, &[]);
        assert!(clock - began > ATTACK_WAIT);
        assert_eq!(stage(&ai), Stage::Idle, "{profile:?}");
        assert_eq!(ai.fleets().unwrap().fleets()[0].dest, None);
    }
}

/// A hit of a weapon with `registerTargetHit = 0` is no attack for a fleet; one of the same weapon without it is.
#[test]
fn a_hit_the_target_does_not_register_is_no_attack_for_a_fleet() {
    for registers in [true, false] {
        let mut weapon = sta_content::WeaponDef::new("fx_quiet", "phaser", sta_content::WeaponKind::Beam);
        weapon.fleet_policy.suppress_retaliation = !registers;
        let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).weapon(weapon).build().unwrap());
        let mut ai = controller(&content(Profile::Fo4), "", false);
        let fleets = ai.fleets.as_mut().unwrap();
        let hit = SimEvent::Hit { target: EntityId(2), by: EntityId(9), weapon: db.key("fx_quiet").unwrap(), facing: 0, shield: n(1), hull: Fixed::ZERO, at: at(0, 0) };
        let units = [(2, ME, "fx_frigate", at(0, 0)), (9, FOE, "fx_frigate", at(200, 0))];
        fleets.note_hits(&db, &view(&content(Profile::Fo4), 10, &units), &[hit]);
        assert_eq!(fleets.under_attack(EntityId(2), 10, ATTACK_HIT_WINDOW), registers);
    }
}

/// Only an enemy's hit counts for a fleet. Of an attacker that is gone only an artillery ring counts (it names no
/// weapon), not a shot; a blast that names no attacker does not. A later hit that does not count leaves the enemy's in place. Before: every hit counted.
#[test]
fn only_an_enemys_hit_is_an_attack_for_a_fleet() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        let units = [(2, ME, "fx_frigate", at(0, 0)), (3, ME, "fx_frigate", at(100, 0)), (9, FOE, "fx_frigate", at(200, 0))];
        let shot = db.key("fx_beam").unwrap();
        let hit_with = |by: u32, weapon| SimEvent::Hit { target: EntityId(2), by: EntityId(by), weapon, facing: 0, shield: n(1), hull: Fixed::ZERO, at: at(0, 0) };
        let hit = |by: u32| hit_with(by, ContentKey::NONE);
        for (by, weapon, counts) in [
            (9, shot, true), (9, ContentKey::NONE, true), (3, shot, false), (3, ContentKey::NONE, false),
            (77, shot, false), (77, ContentKey::NONE, true), (EntityId::NONE.0, ContentKey::NONE, false),
        ] {
            let mut ai = controller(&db, "", false);
            let fleets = ai.fleets.as_mut().unwrap();
            fleets.note_hits(&db, &view(&db, 10, &units), &[hit_with(by, weapon)]);
            assert_eq!(fleets.under_attack(EntityId(2), 10, ATTACK_HIT_WINDOW), counts, "{profile:?}: by {by}, {weapon:?}");
        }
        let mut ai = controller(&db, "", false);
        let fleets = ai.fleets.as_mut().unwrap();
        fleets.note_hits(&db, &view(&db, 10, &units), &[hit(9), hit(3), hit(EntityId::NONE.0)]);
        assert_eq!(fleets.hits.get(&EntityId(2)), Some(&(10, EntityId(9))), "{profile:?}");
    }
}

#[test]
fn a_defend_fleet_rallies_defends_its_stations_and_moves_within_its_region() {
    // Roots changes no defend stage: the same steps in every Armada II profile.
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::Fo4] {
        defend_stages(profile);
    }
}

fn defend_stages(profile: Profile) {
    let db = content_with_formations(profile);
    let mut ai = controller(&db, "", false);
    let dest = at(0, 0);
    found(&mut ai, FleetKind::Defend, &[1, 2], dest);
    let mut units = vec![(1, ME, "fx_frigate", at(-3000, 0)), (2, ME, "fx_frigate", at(-2900, 0)),
        (3, ME, "fx_station", at(500, 500)), (4, ME, "fx_station", at(900, 0)), (9, FOE, "fx_frigate", at(600, 600))];
    let sent = fleet_step(&mut ai, &db, 0, &units, &[]);
    assert!(matches!(&sent[..], [Order::Formation { .. }, Order::MoveWarp { to, mode: Some(MoveMode::Formation), .. }] if *to == dest), "{sent:?}");
    // Still far: waits up to its rally time.
    let mut clock = AI_STEP_TICKS;
    while clock < DEFEND_MAX_RALLY_TIME {
        assert!(fleet_step(&mut ai, &db, clock, &units, &[]).is_empty());
        clock += AI_STEP_TICKS;
    }
    let fight = fleet_step(&mut ai, &db, clock, &units, &[]);
    assert!(matches!(&fight[..], [Order::AttackAny { .. }]), "{fight:?}");
    assert_eq!(stage(&ai), Stage::Defense);
    // Only the station inside the square is protected.
    assert_eq!(ai.fleets().unwrap().fleets()[0].listed, vec![EntityId(3)]);
    // The station is hit: the ships go after its attacker, once within the guard time.
    let hit = [SimEvent::Hit { target: EntityId(3), by: EntityId(9), weapon: ContentKey::NONE, facing: 0, shield: n(1), hull: Fixed::ZERO, at: units[2].3 }];
    clock += AI_STEP_TICKS;
    let answer = fleet_step(&mut ai, &db, clock, &units, &hit);
    assert!(matches!(&answer[..], [Order::Attack { units, target }] if units.len() == 2 && *target == EntityId(9)), "{answer:?}");
    clock += AI_STEP_TICKS;
    assert!(fleet_step(&mut ai, &db, clock, &units, &hit).is_empty(), "within the guard time");
    // Quiet for the wait time: a move to a point within the radius, kept on the map.
    units[4].3 = at(3500, 3500);
    let mut moved = None;
    for _ in 0..(DEFEND_WAIT + DEFEND_HIT_WINDOW) / AI_STEP_TICKS + 2 {
        clock += AI_STEP_TICKS;
        for o in fleet_step(&mut ai, &db, clock, &units, &[]) {
            if let Order::Move { to, mode, .. } = o {
                assert_eq!(mode, Some(MoveMode::Formation));
                moved = Some(to);
            }
        }
        if moved.is_some() {
            break;
        }
    }
    let to = moved.expect("the fleet moved within its region");
    let r = i128::from(n(DEFENSIVE_RADIUS).to_bits());
    assert!(distance2(to, dest) <= r * r, "{to:?}");
}

#[test]
fn an_explore_fleet_rallies_waits_and_scouts_and_roots_hunts() {
    for (profile, roots) in [(Profile::Sta2Classic, false), (Profile::FleetOps4, false), (Profile::Fo4, true)] {
        let db = content(profile);
        let mut ai = controller(&db, "", false);
        let dest = at(1000, 0);
        found(&mut ai, FleetKind::Explore, &[1], dest);
        let mut units = vec![(1, ME, "fx_frigate", at(0, 0))];
        fleet_step(&mut ai, &db, 0, &units, &[]);
        units[0].3 = at(900, 0);
        let mut clock = AI_STEP_TICKS;
        fleet_step(&mut ai, &db, clock, &units, &[]);
        assert_eq!(stage(&ai), Stage::Wait, "{profile:?}: within the rally distance");
        let mut orders = Vec::new();
        while orders.is_empty() {
            clock += AI_STEP_TICKS;
            orders = fleet_step(&mut ai, &db, clock, &units, &[]);
        }
        assert!(clock - AI_STEP_TICKS > EXPLORE_WAIT);
        if roots {
            assert!(matches!(&orders[..], [Order::SearchAndDestroy { .. }]), "{orders:?}");
        } else {
            assert!(matches!(&orders[..], [Order::Scout { .. }]), "{profile:?}: {orders:?}");
        }
        clock += AI_STEP_TICKS;
        assert!(fleet_step(&mut ai, &db, clock, &units, &[]).is_empty(), "the order stands");
        // The game drops the order: it is given again.
        clock += AI_STEP_TICKS;
        let again = fleet_step(&mut ai, &db, clock, &units, &[SimEvent::OrderAbandoned { id: EntityId(1) }]);
        assert_eq!(again.len(), 1, "{profile:?}");
    }
}

#[test]
fn a_ship_that_finds_no_way_to_the_explore_rally_counts_a_failure_there() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, "", false);
    let dest = at(1000, 1000);
    found(&mut ai, FleetKind::Explore, &[1], dest);
    let units = [(1, ME, "fx_frigate", at(-3000, -3000))];
    fleet_step(&mut ai, &db, 0, &units, &[]);
    let before = ai.strategic_map().unwrap().exploration_failures_at(dest);
    fleet_step(&mut ai, &db, AI_STEP_TICKS, &units, &[SimEvent::OrderAbandoned { id: EntityId(1) }]);
    assert_eq!(ai.strategic_map().unwrap().exploration_failures_at(dest), before + 1);
}

#[test]
fn a_siege_fleet_rallies_out_takes_out_the_nearest_stations_and_spots_what_it_cannot_see() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, "", false);
    let dest = at(2000, 0);
    // 1 artillery (cruiser), 2 combat (frigate), 3 no letter (miner: non-combat).
    found(&mut ai, FleetKind::Siege, &[1, 2, 3], dest);
    let mut units = vec![(1, ME, "fx_cruiser", at(-2000, 0)), (2, ME, "fx_frigate", at(-2000, 100)),
        (3, ME, "fx_miner", at(-2000, 200)), (7, FOE, "fx_station", at(1000, 200)), (8, FOE, "fx_station", at(900, 0)),
        (6, FOE, "fx_station", at(3900, 3900))];
    units.sort_by_key(|u| u.0);
    let sent = fleet_step(&mut ai, &db, 0, &units, &[]);
    let rally = at(2000 - SIEGE_RALLY_DISTANCE, 0);
    // The content has no formation file 1: the ships keep the formation they have.
    assert!(matches!(&sent[..], [Order::MoveWarp { to, mode: Some(MoveMode::Formation), .. }] if *to == rally), "{sent:?}");
    for u in units.iter_mut().filter(|u| u.1 == ME) {
        u.3 = Vec3 { x: rally.x, ..u.3 };
    }
    let orders = fleet_step(&mut ai, &db, AI_STEP_TICKS, &units, &[]);
    assert_eq!(stage(&ai), Stage::Breach, "{orders:?}");
    // Nearest the rally point first; the far station is outside the square.
    assert_eq!(ai.fleets().unwrap().fleets()[0].listed, vec![EntityId(8), EntityId(7)]);
    let orders = fleet_step(&mut ai, &db, 2 * AI_STEP_TICKS, &units, &[]);
    // The view carries no visibility: every unit is seen, no spotter goes. Artillery first.
    assert!(matches!(&orders[..], [Order::Attack { units, target }] if units == &vec![EntityId(1)] && *target == EntityId(8)), "{orders:?}");
    assert!(fleet_step(&mut ai, &db, 3 * AI_STEP_TICKS, &units, &[]).is_empty(), "attack orders go once a target");
    // The first station falls: the next one, and a spotter when the team does not see it.
    units.retain(|u| u.0 != 8);
    fleet_step(&mut ai, &db, 4 * AI_STEP_TICKS, &units, &[]);
    let mut v = view(&db, 5 * AI_STEP_TICKS, &units);
    v.visibility = vec![(ME, vec![EntityId(1), EntityId(2), EntityId(3)])];
    v.sight = Some(Default::default());
    let mut out = Vec::new();
    ai.run_fleets(&v, &mut out);
    let orders: Vec<Order> = out.into_iter().filter_map(|c| match c.kind { CommandKind::Order(o) => Some(o), _ => None }).collect();
    assert!(orders.iter().any(|o| matches!(o, Order::Move { units, .. } if units == &vec![EntityId(3)])), "the non-combat ship spots: {orders:?}");
    assert!(orders.iter().any(|o| matches!(o, Order::Attack { units, target } if units == &vec![EntityId(1)] && *target == EntityId(7))), "{orders:?}");
}

/// An enemy station under construction is no defence: with nothing else in the square the fleet has none to take out.
#[test]
fn a_siege_fleet_lists_no_station_under_construction() {
    let db = content(Profile::Sta2Classic);
    let listed = |site: Option<u32>| {
        let mut ai = controller(&db, "", false);
        found(&mut ai, FleetKind::Siege, &[1, 2], at(2000, 0));
        let mut units = vec![(1, ME, "fx_cruiser", at(-2000, 0)), (2, ME, "fx_frigate", at(-2000, 100)),
            (7, FOE, "fx_station", at(1000, 200)), (8, FOE, "fx_station", at(900, 0))];
        fleet_step(&mut ai, &db, 0, &units, &[]);
        for u in units.iter_mut().filter(|u| u.1 == ME) {
            u.3 = Vec3 { x: at(2000 - SIEGE_RALLY_DISTANCE, 0).x, ..u.3 };
        }
        let mut v = view(&db, AI_STEP_TICKS, &units);
        for u in v.units.iter_mut().filter(|u| Some(u.id.0) == site) {
            u.progress = Some(Fixed::ONE / n(2));
        }
        ai.run_fleets(&v, &mut Vec::new());
        ai.fleets().unwrap().fleets()[0].listed.clone()
    };
    assert_eq!(listed(None), [EntityId(8), EntityId(7)]);
    assert_eq!(listed(Some(8)), [EntityId(7)]);
}

/// A spotter that has a cloaking device cloaks and goes to green alert before it sets off; one without just goes.
#[test]
fn a_siege_fleets_spotter_cloaks_when_it_can() {
    for cloaks in [true, false] {
        let fake = sta_content::fake::db();
        let mut b = ContentDb::builder().profile(Profile::Sta2Classic);
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        b = b.weapon(sta_content::WeaponDef::new("fx_veil", "cloakingdevice", sta_content::WeaponKind::Beam));
        let plain = content(Profile::Sta2Classic);
        for u in plain.units() {
            let mut u = u.clone();
            if cloaks && u.odf == "fx_miner" {
                u.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("fx_veil"), node: "hp09".into(), arc: None });
            }
            b = b.unit(u);
        }
        let db = Arc::new(b.build().unwrap().with_strategic_map(*plain.strategic_map()));
        let mut ai = controller(&db, "", false);
        found(&mut ai, FleetKind::Siege, &[1, 3], at(2000, 0));
        let x = 2000 - SIEGE_RALLY_DISTANCE;
        let units = [(1, ME, "fx_cruiser", at(x, 0)), (3, ME, "fx_miner", at(x, 200)), (8, FOE, "fx_station", at(900, 0))];
        let mut spotter = Vec::new();
        for step in 0..4 {
            let mut v = view(&db, step * AI_STEP_TICKS, &units);
            v.visibility = vec![(ME, vec![EntityId(1), EntityId(3)])];
            v.sight = Some(Default::default());
            let mut out = Vec::new();
            ai.run_fleets(&v, &mut out);
            if stage(&ai) == Stage::Breach {
                spotter.extend(out.into_iter().filter_map(|c| match c.kind {
                    CommandKind::Order(o @ (Order::Cloak { .. } | Order::Alert { .. } | Order::Move { .. })) => Some(o),
                    _ => None,
                }));
            }
        }
        if cloaks {
            assert!(matches!(&spotter[..], [Order::Cloak { units, on: true }, Order::Alert { level: AlertState::Green, .. }, Order::Move { .. }]
                if units[..] == [EntityId(3)]), "{spotter:?}");
        } else {
            assert!(matches!(&spotter[..], [Order::Move { .. }]), "{spotter:?}");
        }
        // The target is gone and the role with it: a spotter that went to green alert for it goes back to red.
        // Before: it stayed at green and never fired again.
        let mut v = view(&db, 4 * AI_STEP_TICKS, &units[..2]);
        v.visibility = vec![(ME, vec![EntityId(1), EntityId(3)])];
        v.sight = Some(Default::default());
        let mut out = Vec::new();
        ai.run_fleets(&v, &mut out);
        let red: Vec<Vec<EntityId>> = out.iter().filter_map(|c| match &c.kind {
            CommandKind::Order(Order::Alert { units, level: AlertState::Red }) => Some(units.clone()),
            _ => None,
        }).collect();
        assert_eq!(red, if cloaks { vec![vec![EntityId(3)]] } else { Vec::new() }, "cloaks {cloaks}");
    }
}

/// The formation a fleet flies in is the content's file of the engine's number: 1 for a siege, 2 for the others;
/// content without formation files gets no formation order.
/// A ship on its own takes none.
#[test]
fn a_fleet_flies_in_the_formation_of_its_kind() {
    let numbers = [FleetKind::Siege, FleetKind::Attack, FleetKind::Defend, FleetKind::Explore].map(FleetKind::formation);
    assert_eq!(numbers, [1, 2, 2, 2]);
    let without_files = content(Profile::Sta2Classic);
    let with_files = content_with_formations(Profile::Sta2Classic);
    for (db, ships, formed) in [(&with_files, &[1u32][..], false), (&with_files, &[1, 2], true), (&without_files, &[1, 2], false)] {
        let mut ai = controller(db, "", false);
        found(&mut ai, FleetKind::Defend, ships, at(0, 0));
        let units = [(1, ME, "fx_frigate", at(-3000, 0)), (2, ME, "fx_frigate", at(-2900, 0))];
        let sent = fleet_step(&mut ai, db, 0, &units, &[]);
        assert_eq!(sent.iter().any(|o| matches!(o, Order::Formation { .. })), formed, "{sent:?}");
    }
}

/// A ship repairing another craft stays at it when its fleet answers an attack. One on its way to its own repair stays
/// on it under the Fleet Operations hooks and Roots; stock Armada II sends it to defend like the others.
#[test]
fn a_ship_repairing_another_is_not_sent_to_defend() {
    use sta_sim::attrs::OrderRow;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        let hooks = profile != Profile::Sta2Classic;
        let units = [(1, ME, "fx_frigate", at(0, 0)), (2, ME, "fx_frigate", at(50, 0)), (3, ME, "fx_frigate", at(200, 0)), (9, FOE, "fx_frigate", at(300, 0))];
        let hit = [SimEvent::Hit { target: EntityId(3), by: EntityId(9), weapon: ContentKey::NONE, facing: 0, shield: n(1), hull: Fixed::ZERO, at: at(200, 0) }];
        let both = vec![EntityId(1), EntityId(2)];
        for (repair, sent) in [
            (RepairJob::RepairingOther, vec![EntityId(2)]),
            (RepairJob::GettingRepaired, if hooks { vec![EntityId(2)] } else { both.clone() }),
            (RepairJob::None, both.clone()),
        ] {
            let mut ai = controller(&db, "", false);
            found(&mut ai, FleetKind::Attack, &[1, 2], at(0, 0));
            let mut v = view(&db, 0, &units);
            v.attrs.order_rows = vec![OrderRow { unit: EntityId(1), leader: None, attack: None, repair }];
            ai.observe_fleets(&v, &hit, &mut Vec::new());
            let (mut s, fleets) = ai.step(&v).unwrap();
            let mut fleet = fleets.fleets.swap_remove(0);
            send_defenders(&mut fleet, fleets, &[EntityId(1), EntityId(2)], EntityId(3), &mut s);
            let mut ordered: Vec<EntityId> = s.acts.iter().flat_map(|a| a.units.clone()).collect();
            ordered.sort_unstable();
            assert_eq!(ordered, sent, "{profile:?} {repair:?}");
        }
    }
}

/// Stock Armada II, Fleet Operations 3 and 4, Roots: a fleet's orders go to every ship it lists, also one on its way
/// to repair, which stays in the fleet. Before: the fleets left such a ship out of every order.
#[test]
fn a_fleets_orders_reach_a_ship_on_its_way_to_repair() {
    use sta_sim::attrs::OrderRow;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        let mut ai = controller(&db, "", false);
        {
            let fleets = ai.fleets.as_mut().unwrap();
            let i = fleets.found(FleetKind::Attack, &[EntityId(1), EntityId(2)], false);
            fleets.fleets[i].dest = Some(at(1000, 0));
            // Its wait at the rally is over at the clock below: it sets off.
            fleets.fleets[i].stage = Stage::Rally;
        }
        let units = [(1, ME, "fx_frigate", at(0, 0)), (2, ME, "fx_frigate", at(0, 100))];
        let mut v = view(&db, (ATTACK_RALLY_WAIT / AI_STEP_TICKS + 1) * AI_STEP_TICKS, &units);
        v.attrs.order_rows = vec![OrderRow { unit: EntityId(2), leader: None, attack: None, repair: RepairJob::GettingRepaired }];
        v.trip_marked = vec![EntityId(2)];
        let mut out = Vec::new();
        ai.run_fleets(&v, &mut out);
        let moved = |id| out.iter().any(|c| match &c.kind {
            CommandKind::Order(o) => matches!(o, Order::Move { .. } | Order::MoveWarp { .. }) && mentions(o, id),
            _ => false,
        });
        assert!(moved(EntityId(1)) && moved(EntityId(2)), "{profile:?}: both move in");
        assert_eq!(ai.fleets().unwrap().fleets()[0].ships, [EntityId(1), EntityId(2)], "{profile:?}: it stays in its fleet");
        assert!(!out.iter().any(|c| matches!(&c.kind, CommandKind::Order(Order::Repair { .. }))), "{profile:?}: no order to a yard");
    }
}

/// STA64's own, an accepted difference: a ship that carries the mark of a repair trip and has nothing to do, whose
/// fleet has ended (it stands idle with nowhere to go, or only marked ships are left in it) or which is in none,
/// leaves the fleet and is ordered to a yard, which ends the mark. The engines leave it where it stands for the rest
/// of the match.
#[test]
fn a_marked_ship_whose_fleet_has_ended_is_sent_to_a_yard() {
    use sta_sim::attrs::OrderRow;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        let units = [(1, ME, "fx_frigate", at(0, 0)), (2, ME, "fx_frigate", at(0, 100))];
        // `fleet`: the destination and whether it is a strike force. The ships sent to a yard, and whether ship 2
        // is in no fleet afterwards.
        let run = |fleet: Option<(Option<Vec3>, bool)>, edit: &dyn Fn(&mut WorldView)| {
            let mut ai = controller(&db, "", false);
            if let Some((dest, strike)) = fleet {
                let fleets = ai.fleets.as_mut().unwrap();
                let i = fleets.found(FleetKind::Attack, &[EntityId(1), EntityId(2)], strike);
                fleets.fleets[i].dest = dest;
                if strike {
                    fleets.strike_members.extend([EntityId(1), EntityId(2)]);
                }
            }
            let mut v = view(&db, AI_STEP_TICKS, &units);
            v.trip_marked = vec![EntityId(2)];
            edit(&mut v);
            let mut out = Vec::new();
            ai.run_fleets(&v, &mut out);
            let sent: Vec<Vec<EntityId>> = out.iter().filter_map(|c| match &c.kind {
                CommandKind::Order(Order::Repair { units, yard: None }) => Some(units.clone()),
                _ => None,
            }).collect();
            (sent, ai.fleets().unwrap().fleet_of(EntityId(2)).is_none())
        };
        let ended = Some((None, false));
        let none: Vec<Vec<EntityId>> = Vec::new();
        assert_eq!(run(ended, &|_: &mut WorldView| {}), (vec![vec![EntityId(2)]], true), "{profile:?}: its fleet has ended");
        assert_eq!(run(None, &|_: &mut WorldView| {}), (vec![vec![EntityId(2)]], true), "{profile:?}: in no fleet");
        assert_eq!(run(Some((Some(at(1000, 0)), false)), &|_: &mut WorldView| {}), (none.clone(), false), "{profile:?}: a fleet at work");
        let both_marked = |v: &mut WorldView| v.trip_marked = vec![EntityId(1), EntityId(2)];
        assert_eq!(run(Some((Some(at(1000, 0)), false)), &both_marked), (vec![vec![EntityId(1)], vec![EntityId(2)]], true), "{profile:?}: only marked ships are left");
        assert_eq!(run(Some((None, true)), &|_: &mut WorldView| {}), (none.clone(), false), "{profile:?}: an idle strike force");
        assert_eq!(run(Some((Some(at(1000, 0)), true)), &both_marked), (none.clone(), false), "{profile:?}: a strike force of marked ships");
        assert_eq!(run(ended, &|v: &mut WorldView| v.trip_marked.clear()), (none.clone(), false), "{profile:?}: no mark");
        assert_eq!(run(ended, &|v: &mut WorldView| v.attrs.under_way = vec![EntityId(2)]), (none.clone(), false), "{profile:?}: under way");
        let on_its_trip = |v: &mut WorldView| {
            v.attrs.order_rows = vec![OrderRow { unit: EntityId(2), leader: None, attack: None, repair: RepairJob::GettingRepaired }];
        };
        assert_eq!(run(ended, &on_its_trip), (none.clone(), false), "{profile:?}: still on its trip");
        // A script's ship: it leaves the fleet, as every ship a mission flags, and gets no order from the seat.
        let flagged = |v: &mut WorldView| v.attrs.special_forces = vec![EntityId(2)];
        assert_eq!(run(ended, &flagged), (none.clone(), true), "{profile:?}: special forces, its fleet has ended");
        assert_eq!(run(None, &flagged), (none.clone(), true), "{profile:?}: special forces, in no fleet");
    }
}

/// A large station can be seen by its edge while the ground under its middle, which artillery fires at, is not in sight.
#[test]
fn a_siege_fleet_that_sees_only_the_edge_of_its_target_sends_a_spotter() {
    use sta_sim::sensors::{SightDisc, SightMap};
    for (range, spots) in [(300, true), (600, false)] {
        let db = content(Profile::Sta2Classic);
        let mut ai = controller(&db, "", false);
        found(&mut ai, FleetKind::Siege, &[1, 3], at(2000, 0));
        let x = 2000 - SIEGE_RALLY_DISTANCE;
        let units = [(1, ME, "fx_cruiser", at(x, 0)), (3, ME, "fx_miner", at(x, 200)), (8, FOE, "fx_station", at(900, 0))];
        let mut moved = false;
        for step in 0..4 {
            let mut v = view(&db, step * AI_STEP_TICKS, &units);
            // The station itself is seen all along; the disc ends 400 short of its middle, or covers it.
            v.visibility = vec![(ME, vec![EntityId(1), EntityId(3), EntityId(8)])];
            v.sight = Some(SightMap {
                own: vec![(ME, vec![SightDisc { x: Fixed::from_int(400), z: Fixed::ZERO, range: Fixed::from_int(range) }])],
                shares: vec![(ME, vec![ME])], ..Default::default()
            });
            let mut out = Vec::new();
            ai.run_fleets(&v, &mut out);
            if stage(&ai) == Stage::Breach {
                moved |= out.iter().any(|c| matches!(&c.kind, CommandKind::Order(Order::Move { units, .. }) if units == &vec![EntityId(3)]));
            }
        }
        assert_eq!(moved, spots, "sight of {range}");
    }
}

#[test]
fn strike_forces_are_sent_again_only_to_a_goal_well_above_their_own() {
    assert!(below_retask(None, 1));
    assert!(!below_retask(None, 0), "the smallest positive number is above zero");
    assert!(below_retask(Some(799), 1000));
    assert!(!below_retask(Some(800), 1000), "strictly below four fifths");
    assert!(!below_retask(Some(-5), -10));
}

#[test]
fn craft_draw_for_the_strike_forces_when_first_finished_outside_missions() {
    let db = content(Profile::Sta2Classic);
    for (skirmish, ratio, joins) in [(true, "1.0", true), (true, "0", false), (false, "1.0", false)] {
        let mut ai = controller(&db, &format!("double fleetAIRatio = {ratio};\n"), skirmish);
        let mut units: Vec<Placed> = (1..=17).map(|i| (i, ME, "fx_frigate", at(-3000, -3000))).collect();
        // A station and a miner (no warship) never join; the draw is taken for them all.
        units.push((20, ME, "fx_station", at(-3000, -3000)));
        units.push((21, ME, "fx_miner", at(-3000, -3000)));
        let rng = ai.rng;
        fleet_step(&mut ai, &db, 0, &units, &[]);
        let fleets = ai.fleets().unwrap();
        let members: Vec<usize> = fleets.fleets().iter().filter(|f| f.strike.is_some()).map(|f| f.ships.len()).collect();
        if joins {
            assert_eq!(members, vec![STRIKE_FORCE_SIZE, 1], "a force holds at most its size");
            assert!(fleets.in_strike_force(EntityId(1)) && !fleets.in_strike_force(EntityId(20)) && !fleets.in_strike_force(EntityId(21)));
        } else {
            assert!(members.is_empty());
        }
        assert_eq!(ai.rng != rng, skirmish, "every craft draws, outside missions only");
    }
}

#[test]
fn the_strike_pass_sends_forces_to_the_top_attack_goals_until_stronger_than_needed() {
    let db = content(Profile::Sta2Classic);
    let text = "double fleetAIRatio = 1.0;\nint attack_enemy_base_priority = 1000;\nint attack_troops_priority = 10;\n\
        double max_matching_force_ratio = 1.0;\nint min_attack_force = 1;\n";
    let mut ai = controller(&db, text, true);
    // Twenty frigates: two strike forces of sixteen and four.
    let mut units: Vec<Placed> = (1..=20).map(|i| (i, ME, "fx_frigate", at(-3000, -3000))).collect();
    units.push((30, ME, "fx_frigate", at(-1000, -1000)));
    units.push((40, FOE, "fx_station", at(3000, 3000)));
    units.push((41, FOE, "fx_frigate", at(1000, 3000)));
    let mut out = Vec::new();
    for clock in 0..=3 * AI_STEP_TICKS {
        let v = view(&db, clock, &units);
        ai.think(&v, &[], &mut out);
    }
    // Explore the whole map so the goals apply, then run a planning pass.
    let map = ai.strategic.as_mut().unwrap();
    for x in (-3000..=3000).step_by(2000) {
        for z in (-3000..=3000).step_by(2000) {
            map.mark_explored(at(x, z));
        }
    }
    let period = ai.cfg.params.plan.values().recompute_strategy_period as u64;
    let slot = (period + 1) * AI_STEP_TICKS;
    ai.think(&view(&db, slot, &units), &[], &mut out);
    let forces: Vec<&Fleet> = ai.fleets().unwrap().fleets().iter().filter(|f| f.strike.is_some()).collect();
    assert_eq!(forces.len(), 2);
    let goals = ai.goals().unwrap();
    let top = goals.kept().filter_map(|g| goals.goal(g)).find(|g| matches!(g.kind, GoalKind::AttackBase | GoalKind::Attack)).unwrap();
    assert!(forces.iter().all(|f| f.strike.unwrap().committed));
    assert_eq!(forces[0].strike.unwrap().priority, Some(top.priority()));
    assert_eq!(forces[0].dest, Some(top.pos));
}

#[test]
fn carried_out_goals_make_new_fleets_at_a_drawn_height_kept_on_the_map() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, "", false);
    let units = [(1, ME, "fx_frigate", at(0, 0)), (2, ME, "fx_frigate", at(0, 0)), (5, ME, "fx_miner", at(100, 0))];
    let v = view(&db, 0, &units);
    let mut out = Vec::new();
    // A centre past the map's edge.
    let past = Vec3 { x: n(5000), y: Fixed::ZERO, z: n(-4500) };
    let exec = |goal, kind, ships: &[u32], escorted| Execution {
        goal, kind, to: past, escorted, ships: ships.iter().map(|&s| EntityId(s)).collect(), clock: 0,
    };
    ai.carry_out(&v, &[exec(0, GoalKind::Attack, &[1, 2], None)], &mut out);
    ai.carry_out(&v, &[exec(1, GoalKind::Resource, &[2], None)], &mut out);
    let fleets = ai.fleets().unwrap().fleets();
    assert_eq!(fleets.iter().map(|f| (f.kind, f.ships.clone())).collect::<Vec<_>>(),
        vec![(FleetKind::Attack, vec![EntityId(1)]), (FleetKind::Defend, vec![EntityId(2)])], "a ship leaves its old fleet");
    let (lo, hi) = ai.fleets.as_ref().map(|_| ()).map(|()| {
        let (floor, ceiling) = db.rules().overview.combat_height_band(sta_content::MapDepth::Normal);
        (BOUNDS.0.y.max(floor), BOUNDS.1.y.min(ceiling))
    }).unwrap();
    for f in fleets {
        let dest = f.dest.unwrap();
        assert_eq!((dest.x, dest.z), (n(4000), n(-4000)), "kept on the map");
        let quarter = (hi - lo) / n(4);
        assert!(dest.y >= lo + quarter && dest.y <= hi - quarter, "{dest:?}");
    }
    // An escort goal makes no fleet: its ship leaves its fleet and flies to where the craft is.
    out.clear();
    ai.carry_out(&v, &[exec(2, GoalKind::Escort, &[1], Some(EntityId(5)))], &mut out);
    let sent_to = |out: &[Command]| match out {
        [Command { kind: CommandKind::Order(Order::Move { units, to, .. }), .. }] if units[..] == [EntityId(1)] => Some(*to),
        _ => None,
    };
    assert_eq!(sent_to(&out), Some(at(100, 0)), "{out:?}");
    // The order stands while the craft stays there; it is sent after it once it has moved.
    out.clear();
    ai.carry_out(&v, &[exec(2, GoalKind::Escort, &[1], Some(EntityId(5)))], &mut out);
    assert!(out.is_empty(), "{out:?}");
    let moved = [units[0], units[1], (5, ME, "fx_miner", at(900, 0))];
    ai.carry_out(&view(&db, AI_STEP_TICKS, &moved), &[exec(2, GoalKind::Escort, &[1], Some(EntityId(5)))], &mut out);
    assert_eq!(sent_to(&out), Some(at(900, 0)), "{out:?}");
    assert!(ai.fleets().unwrap().fleet_of(EntityId(1)).is_none());
}

/// The heights new fleets are drawn between follow the map depth the match counts (the view's), each depth its
/// own band; the plain band when the view says normal.
#[test]
fn the_height_a_fleet_is_drawn_at_follows_the_match_map_depth() {
    let plain = content(Profile::Sta2Classic);
    let header = "float SKINNY_SHIP_COMBAT_FLOOR = -100.0;\nfloat SKINNY_SHIP_COMBAT_CEILING = 100.0;\n";
    let db = Arc::new(ContentDb::clone(&plain).with_rules(sta_content::Rules::from_header(header).0));
    let past = Vec3 { x: n(5000), y: Fixed::ZERO, z: n(-4500) };
    let heights = |depth: sta_content::MapDepth| {
        let mut ai = controller(&db, "", false);
        let units = [(1, ME, "fx_frigate", at(0, 0))];
        let mut v = view(&db, 0, &units);
        v.attrs.map_depth = depth;
        let mut out = Vec::new();
        let exec = Execution { goal: 0, kind: GoalKind::Attack, to: past, escorted: None, ships: vec![EntityId(1)], clock: 0 };
        ai.carry_out(&v, &[exec], &mut out);
        ai.fleets().unwrap().fleets()[0].dest.unwrap().y
    };
    // Shallow: the header's entries, a quarter of the band in from each end. Normal and deep: the executable's
    // own bands for entries the header omits, both wider than the map's own heights here.
    let skinny = heights(sta_content::MapDepth::Skinny);
    assert!(skinny >= n(-50) && skinny <= n(50), "{skinny:?}");
    for depth in [sta_content::MapDepth::Normal, sta_content::MapDepth::Deep] {
        let y = heights(depth);
        assert!(y >= n(-300) && y <= n(300), "{depth:?} {y:?}");
    }
}

#[test]
fn a_planner_seat_sends_no_waves_and_its_executions_become_fleets() {
    let db = content(Profile::Sta2Classic);
    let text = "int exploration_priority = 100;\nint min_exploration_force = 1;\n";
    let mut ai = controller(&db, text, false);
    let units = [(1, ME, "fx_frigate", at(-3000, -3000)), (2, ME, "fx_frigate", at(-2900, -3000)),
        (3, ME, "fx_station", at(-3500, -3500)), (9, FOE, "fx_station", at(3000, 3000))];
    let mut orders = Vec::new();
    for clock in 0..=40 * AI_STEP_TICKS {
        let mut out = Vec::new();
        ai.think(&view(&db, clock, &units), &[], &mut out);
        orders.extend(out);
    }
    assert!(ai.waves.is_empty(), "no waves");
    let fleets = ai.fleets().unwrap().fleets();
    assert!(fleets.iter().any(|f| f.kind == FleetKind::Explore), "{fleets:?}");
    assert!(orders.iter().any(|c| matches!(&c.kind, CommandKind::Order(Order::MoveWarp { .. }))), "{orders:?}");
    let goals = ai.goals().unwrap();
    assert_eq!(goals.tag(EntityId(1)), Some(GoalKind::Explore), "ships carry their goal's kind");
}

#[test]
fn saved_fleets_restore_and_continue_as_before() {
    let db = content(Profile::Fo3);
    let text = "int exploration_priority = 100;\nint min_exploration_force = 1;\ndouble fleetAIRatio = 0.5;\n";
    let mut ai = controller(&db, text, true);
    let units = [(1, ME, "fx_frigate", at(-3000, -3000)), (2, ME, "fx_frigate", at(-2500, -3000)),
        (3, ME, "fx_frigate", at(-2000, -3000)), (4, FOE, "fx_frigate", at(3000, 3000))];
    for clock in 0..=8 * AI_STEP_TICKS {
        ai.think(&view(&db, clock, &units), &[], &mut Vec::new());
    }
    assert!(!ai.fleets().unwrap().fleets().is_empty(), "fleets before the save");
    let saved = ai.save_state().unwrap();
    let mut restored = controller(&db, text, true);
    restored.restore_state(&saved).unwrap();
    assert_eq!(restored.fleets(), ai.fleets());
    for clock in 8 * AI_STEP_TICKS + 1..=120 * AI_STEP_TICKS {
        let v = view(&db, clock, &units);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        ai.think(&v, &[], &mut a);
        restored.think(&v, &[], &mut b);
        assert_eq!(a, b, "clock {clock}");
    }
    assert_eq!(restored.fleets(), ai.fleets());
}

#[test]
fn roots_sieges_rally_shorter_and_closer_and_recheck_their_list_more_often() {
    for (profile, roots) in [(Profile::Sta2Classic, false), (Profile::Fo4, true)] {
        // A ship that stays far from the rally point: the rally ends by time.
        let db = content(profile);
        let mut ai = controller(&db, "", false);
        let dest = at(2000, 0);
        found(&mut ai, FleetKind::Siege, &[1], dest);
        let far = [(1, ME, "fx_cruiser", at(-3000, 0))];
        fleet_step(&mut ai, &db, 0, &far, &[]);
        let mut clock = 0;
        while stage(&ai) == Stage::Rally {
            clock += AI_STEP_TICKS;
            fleet_step(&mut ai, &db, clock, &far, &[]);
        }
        let limit = if roots { ROOTS_SIEGE_MAX_RALLY_TIME } else { SIEGE_MAX_RALLY_TIME };
        assert!(clock >= limit && clock < limit + AI_STEP_TICKS, "{profile:?}: rally ended at {clock}");

        // A ship between the two arrival distances: arrived in stock, not yet in Roots.
        let mut ai = controller(&db, "", false);
        found(&mut ai, FleetKind::Siege, &[1], dest);
        let start = [(1, ME, "fx_cruiser", at(-3000, 0))];
        fleet_step(&mut ai, &db, 0, &start, &[]);
        let rally = ai.fleets().unwrap().fleets()[0].rally;
        let between = (ROOTS_SIEGE_MAX_RALLY_DISTANCE + SIEGE_MAX_RALLY_DISTANCE) / 2;
        let mut units = vec![(1, ME, "fx_cruiser", Vec3 { x: rally.x - n(between), ..rally })];
        fleet_step(&mut ai, &db, AI_STEP_TICKS, &units, &[]);
        assert_eq!(stage(&ai) == Stage::Breach, !roots, "{profile:?}");
        if roots {
            units[0].3 = rally;
            fleet_step(&mut ai, &db, 2 * AI_STEP_TICKS, &units, &[]);
            assert_eq!(stage(&ai), Stage::Breach);
        }

        // A station appears inside the square: Roots lists it after its short recheck.
        let listed_at = ai.fleets().unwrap().fleets()[0].listed_at;
        units.push((7, FOE, "fx_station", Vec3 { x: rally.x + n(500), ..rally }));
        let mut clock = listed_at + ROOTS_SIEGE_RECHECK + AI_STEP_TICKS;
        clock -= clock % AI_STEP_TICKS;
        fleet_step(&mut ai, &db, clock, &units, &[]);
        let listed = ai.fleets().unwrap().fleets()[0].listed.clone();
        assert_eq!(listed.contains(&EntityId(7)), roots, "{profile:?}: {listed:?}");
    }
}

/// A mission's special-forces ship leaves its fleet. A strike force's ships are special forces themselves: they stay
/// and get its orders.
#[test]
fn a_special_forces_ship_leaves_its_fleet_but_not_its_strike_force() {
    let db = content(Profile::Sta2Classic);
    for strike in [false, true] {
        let mut ai = controller(&db, "", false);
        {
            let fleets = ai.fleets.as_mut().unwrap();
            let i = fleets.found(FleetKind::Attack, &[EntityId(1), EntityId(2)], strike);
            fleets.fleets[i].dest = Some(at(1000, 0));
            // Its wait at the rally is over at the clock below: it sets off.
            fleets.fleets[i].stage = Stage::Rally;
            if strike {
                fleets.strike_members.extend([EntityId(1), EntityId(2)]);
            }
        }
        let units = [(1, ME, "fx_frigate", at(0, 0)), (2, ME, "fx_frigate", at(0, 100))];
        let mut v = view(&db, (ATTACK_RALLY_WAIT / AI_STEP_TICKS + 1) * AI_STEP_TICKS, &units);
        v.attrs.special_forces = vec![EntityId(2)];
        let mut out = Vec::new();
        ai.run_fleets(&v, &mut out);
        let ordered = |id| out.iter().any(|c| matches!(&c.kind, CommandKind::Order(o) if mentions(o, id)));
        assert!(ordered(EntityId(1)), "strike force: {strike}");
        assert_eq!(ordered(EntityId(2)), strike, "strike force: {strike}");
        let fleets = ai.fleets().unwrap();
        let expected = if strike { vec![EntityId(1), EntityId(2)] } else { vec![EntityId(1)] };
        assert_eq!(fleets.fleets()[0].ships, expected);
        assert_eq!(fleets.in_strike_force(EntityId(2)), strike);
        assert_eq!(ai.reserved_ship_counts(EntityId(2)), strike, "strike-force ships stay in the build totals");
    }
}

/// The craft that joins a strike force is reserved, once.
#[test]
fn a_craft_that_joins_a_strike_force_is_reserved() {
    let db = content(Profile::Sta2Classic);
    for ratio in ["1.0", "0"] {
        let mut ai = controller(&db, &format!("double fleetAIRatio = {ratio};\n"), true);
        let v = view(&db, 0, &[(1, ME, "fx_frigate", at(-3000, -3000)), (2, ME, "fx_station", at(-3000, -3000))]);
        let mut out = Vec::new();
        ai.first_finished(&v, EntityId(1), &mut out);
        ai.first_finished(&v, EntityId(2), &mut out);
        let reserved: Vec<EntityId> = out.iter().filter_map(|c| match c.kind { CommandKind::Reserve(id) => Some(id), _ => None }).collect();
        assert_eq!(reserved, if ratio == "0" { vec![] } else { vec![EntityId(1)] });
    }
}

/// A damaged ship of an explore fleet that the sim sends to repair reaches the yard and is
/// repaired: a fleet in its scouting stage does not send its order again to a ship on its way to repair.
#[test]
fn a_damaged_explore_ship_sent_to_repair_reaches_the_yard() {
    use sta_content::RaceBoarding;
    use sta_sim::command::{Command, Edit};
    use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use sta_sim::{Sim, WorldSource};
    let fake = sta_content::fake::db();
    let rules = fake.rules().clone()
        .with_race_boarding(vec![("fx".into(), RaceBoarding { retreat_strength: Fixed::from_f64(0.50), ..RaceBoarding::default() })]);
    let mut b = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        match u.odf.as_str() {
            "fx_yard" => u.repair.repair_facility = Some(true),
            "fx_cruiser" => {
                u.hull = Fixed::from_int(1000);
                u.shields.max = Fixed::from_int(200);
                u.shields.recharge = Fixed::from_f64(0.1);
                u.stats.health_rate = Some(Fixed::from_int(2));
                u.stats.ship_type = Some("c".into());
                u.race = "fx".into();
            }
            _ => {}
        }
        b = b.unit(u);
    }
    let settings = Settings {
        threat_map_resolution: Some(1000), relaxation_coefficient: Some(Fixed::from_f64(0.5)), relaxation_cycles: Some(1),
        death_map_resolution: Some(1000), empire_map_resolution: Some(1000), exploration_map_resolution: Some(1000),
        goal_map_resolution: Some(1000),
    };
    let db = Arc::new(b.build().unwrap().with_rules(rules).with_strategic_map(settings));
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 5,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::clone(&db),
        players: vec![seat(0, Control::Ai(crate::skirmish::SKIRMISH.into())), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), ME, Vec3 { x: n(-3000), y: Fixed::ZERO, z: n(0) }, ahead).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), ME, Vec3 { x: n(-2400), y: Fixed::ZERO, z: n(0) }, ahead).unwrap();
    let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&setup, ME).unwrap());
    {
        let fleets = ai.fleets.as_mut().unwrap();
        let i = fleets.found(FleetKind::Explore, &[ship], false);
        fleets.fleets[i].dest = Some(at(3000, 3000));
        fleets.fleets[i].stage = Stage::Scout;
    }
    // Damage it below the retreat strength: the sim queues it at the yard before the fleet has
    // given it its scout order, so the fleet would give it now.
    sim.step(&[
        Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::ShieldPercent(ship, Fixed::from_f64(0.10))) },
        Command { player: PlayerId::SCRIPT, seq: 2, kind: CommandKind::Edit(Edit::Damage(ship, Fixed::from_int(300))) },
    ]);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship), Some(yard), "queued at the yard");
    let mut events = Vec::new();
    let mut repaired = false;
    for _ in 0..60 * u64::from(sta_core::TICK_HZ) {
        let view = sim.view();
        let retreating = view.is_retreating(ship);
        let mut out = Vec::new();
        ai.think(&view, &events, &mut out);
        if retreating {
            for c in &out {
                if let CommandKind::Order(o) = &c.kind {
                    assert!(!mentions(o, ship), "no order while it retreats: {o:?}");
                }
            }
        }
        events = sim.step(&out).events;
        if sim.unit(ship).is_some_and(|u| u.hull[0] >= u.hull[1] && u.shields.now[0] >= u.shields.max) {
            repaired = true;
            break;
        }
    }
    assert!(repaired, "the ship reached the yard and was repaired");
}

/// Roots: a colony ship of a fleet that takes a colonize order leaves the fleet, and the fleet's
/// next send leaves it alone; every other Armada II-family profile keeps it in the fleet. A ship
/// of another controller ordered the same way stays in every profile.
#[test]
fn roots_takes_a_colony_ship_out_of_its_fleet_on_a_colonize_order() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content_with(profile, |u| {
            if u.odf == "fx_cruiser" {
                u.controller = Some(sta_content::Controller::ColonyShip);
            }
        });
        let mut ai = controller(&db, "", false);
        let dest = at(1000, 0);
        found(&mut ai, FleetKind::Attack, &[1, 2], dest);
        let units = [(1, ME, "fx_cruiser", at(0, 0)), (2, ME, "fx_frigate", at(0, 100))];
        let ordered = SimEvent::Ordered {
            units: vec![EntityId(1), EntityId(2)],
            player: ME,
            seq: 0,
            kind: sta_sim::OrderedKind::Colonize,
            by_script: true,
        };
        let orders = fleet_step(&mut ai, &db, AI_STEP_TICKS, &units, &[ordered]);
        let roots = profile == Profile::Fo4;
        let ships = ai.fleets().unwrap().fleets()[0].ships.clone();
        let expected = if roots { vec![EntityId(2)] } else { vec![EntityId(1), EntityId(2)] };
        assert_eq!(ships, expected, "{profile:?}");
        if roots {
            assert!(orders.iter().all(|o| !mentions(o, EntityId(1))), "{profile:?}: {orders:?}");
        }
    }
}

/// Which owner a fleet asks of a disguised enemy: the shown one of an attacker, the real one of a
/// station it besieges.
#[test]
fn a_disguise_covers_an_attacker_but_not_a_besieged_station() {
    let db = content(Profile::Sta2Classic);
    let units = [(1, ME, "fx_frigate", at(0, 0)), (3, ME, "fx_frigate", at(200, 0)), (8, FOE, "fx_station", at(900, 0)),
        (9, FOE, "fx_frigate", at(300, 0))];
    let hit = [SimEvent::Hit { target: EntityId(3), by: EntityId(9), weapon: ContentKey::NONE, facing: 0, shield: n(1), hull: Fixed::ZERO, at: at(200, 0) }];
    for (shown, sent) in [(FOE, true), (ME, false)] {
        let mut ai = controller(&db, "", false);
        found(&mut ai, FleetKind::Siege, &[1], at(0, 0));
        let mut v = view(&db, 0, &units);
        v.perceived_owners = vec![(EntityId(8), shown), (EntityId(9), shown)];
        ai.observe_fleets(&v, &hit, &mut Vec::new());
        let (mut s, fleets) = ai.step(&v).unwrap();
        let mut fleet = fleets.fleets.swap_remove(0);
        assert!(send_defenders(&mut fleet, fleets, &[EntityId(1)], EntityId(3), &mut s));
        assert_eq!(!s.acts.is_empty(), sent, "shown {shown:?}");
        list_defences(&mut fleet, &mut s, true);
        assert_eq!(fleet.listed, [EntityId(8)], "shown {shown:?}");
    }
}

/// A computer's ship whose fleet sends it at an enemy it cannot get at: once the sim has ended that
/// attack, neither the planner nor the ship itself starts it again and again.
#[test]
fn a_fleet_does_not_start_an_attack_it_cannot_carry_out_over_and_over() {
    use sta_content::{Region, RegionKind, RegionShape};
    use sta_sim::command::{AlertState, Command, Edit};
    use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use sta_sim::{Sim, WorldSource};
    const MINUTE: u64 = 60 * sta_core::TICK_HZ as u64;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        let mut map = MapDef::empty();
        map.bounds = BOUNDS;
        // The enemy stands in the middle of a field wider than the guns reach.
        map.regions = vec![Region { kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Sphere { centre: at(0, 0), radius: n(900) } }];
        let seat = |id: PlayerId, control| PlayerSetup { id, team: TeamId(id.0), race: "fx".into(), control };
        let setup = GameSetup {
            seed: 5, map: Arc::new(map), content: Arc::clone(&db),
            players: vec![seat(ME, Control::Ai(crate::skirmish::SKIRMISH.into())), seat(FOE, Control::Idle)],
            options: GameOptions::default(),
        };
        let mut sim = Sim::from_setup(&setup);
        let ahead = (Fixed::ONE, Fixed::ZERO);
        let ship = sim.spawn_def(db.key("fx_frigate").unwrap(), ME, at(-1100, 0), ahead).unwrap();
        let foe = sim.spawn_def(db.key("fx_miner").unwrap(), FOE, at(0, 0), ahead).unwrap();
        sim.step(&[Edit::Alert(ship, AlertState::Red), Edit::Engines(foe, false)]
            .map(|edit| Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(edit) }));
        let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&setup, ME).unwrap());
        found(&mut ai, FleetKind::Attack, &[ship.0], at(-1100, 0));
        ai.fleets.as_mut().unwrap().fleets[0].stage = Stage::MoveIn;
        let (mut events, mut orders, mut attacked) = (Vec::new(), Vec::new(), Vec::new());
        for tick in 0..8 * MINUTE {
            let view = sim.view();
            let mut out = Vec::new();
            ai.think(&view, &events, &mut out);
            orders.extend(out.iter().filter_map(|c| match &c.kind {
                CommandKind::Order(o @ (Order::Attack { .. } | Order::AttackAny { .. })) if mentions(o, ship) => Some(tick),
                _ => None,
            }));
            events = sim.step(&out).events;
            if view.attrs.order_rows.iter().any(|row| row.unit == ship && row.attack.is_some()) {
                attacked.push(tick);
            }
        }
        let starts = attacked.windows(2).filter(|w| w[1] != w[0] + 1).count() + 1;
        assert!(!orders.is_empty() && !attacked.is_empty(), "{profile:?}: the fleet attacks");
        assert!(starts <= orders.len(), "{profile:?}: {starts} attacks on {} orders", orders.len());
        assert!(attacked.last().is_some_and(|&t| t < 3 * MINUTE), "{profile:?}: attacks still at {:?}", attacked.last());
    }
}
