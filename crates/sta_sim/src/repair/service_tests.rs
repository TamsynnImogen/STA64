//! SIM-40: yard repair through the sim, on `fake::db()` with authored repair
//! keys. Expectations follow from the module's rules and the authored values.

use std::sync::Arc;

use sta_content::{ContentDb, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3, TICK_HZ};

use crate::command::{Command, CommandKind, Order, Subsystem};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// `fx_yard` repairs; `fx_cruiser` has 100 engine hit points repaired at 0.5 s
/// per point, hull 1000, shields 200 recharging 1 per tick, `healthRate` 2.
fn db(patch: impl Fn(&mut UnitDef)) -> Arc<ContentDb> {
    db_on(None, patch)
}

/// [`db`] under `profile` (the fake's own when `None`).
fn db_on(profile: Option<sta_content::Profile>, patch: impl Fn(&mut UnitDef)) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = match profile {
        Some(p) => ContentDb::builder().profile(p).features(p.features()),
        None => ContentDb::builder().profile(fake.profile()).features(fake.features().clone()),
    };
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
                u.shields.recharge = Fixed::ONE;
                u.system_hit_points[0] = Fixed::from_int(100);
                u.repair.system_times[0] = Some(Fixed::from_bits(1 << 31));
                u.stats.health_rate = Some(Fixed::from_int(2));
            }
            _ => {}
        }
        patch(&mut u);
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

struct W {
    sim: Sim,
    yard: EntityId,
    ship: EntityId,
}

fn world(db: Arc<ContentDb>, gap: i32) -> W {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db), players: vec![seat(1), seat(2)], options: GameOptions::default() });
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, gap), (Fixed::ZERO, Fixed::ONE)).unwrap();
    W { sim, yard, ship }
}

impl W {
    fn damage(&mut self, ship: EntityId) {
        let u = self.sim.units.get_mut(ship).unwrap();
        u.hull[0] = Fixed::from_int(600);
        u.shields.now = [Fixed::ZERO; 4];
        // In the Armada II family damage to zero takes the engines out, latched until whole. No
        // more than the engines' points, so none goes on to the hull.
        let hp = self.sim.content.as_deref().unwrap().unit(self.sim.units.get(ship).unwrap().def).unwrap().system_hit_points[0];
        assert!(self.sim.edit_subsystem_damage(ship, Subsystem::Engines, Fixed::from_int(100).min(hp)));
        // STA64 takes no repair order for a craft whose engines are off, so the switch goes back
        // on while the latch stays: the yard still mends a destroyed system and switches it on
        // only when whole. The tests move the ship to its yard themselves.
        let u = self.sim.units.get_mut(ship).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, false);
    }
    fn order(&mut self, units: Vec<EntityId>, yard: Option<EntityId>) -> Vec<SimEvent> {
        let c = Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(Order::Repair { units, yard }) };
        self.sim.step(&[c]).events
    }
    fn whole(&self, ship: EntityId) -> bool {
        let u = self.sim.unit(ship).unwrap();
        u.hull[0] == u.hull[1] && u.shields.now[0] == u.shields.max && self.sim.subsystem_state(ship, Subsystem::Engines).unwrap().1 == Fixed::ZERO
    }
    fn run(&mut self, secs: u32) {
        for _ in 0..secs * TICK_HZ {
            self.sim.step(&[]);
        }
    }
}

fn rejected(ev: &[SimEvent]) -> bool {
    ev.iter().any(|e| matches!(e, SimEvent::Rejected { seq: 9, .. }))
}

#[test]
fn a_damaged_ship_goes_to_the_yard_and_leaves_whole_at_the_rules_rates() {
    let mut w = world(db(|_| {}), 600);
    let (ship, yard) = (w.ship, w.yard);
    w.damage(ship);
    assert!(!rejected(&w.order(vec![ship], None)));
    assert_eq!(w.sim.repairs().yard_of(ship), Some(yard));
    // Engines dead (100 of 100 points) and off, as a hit leaves them; the ship is brought to the dock.
    let u = w.sim.units.get_mut(ship).unwrap();
    u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    u.pos = v(0, 20);
    // Hull 400 missing at 100 x 2 per second: 2 s; engines 100 points at 100 / 0.5 per second: 0.5 s;
    // shields 200 at 50 x 30 per second: under a second.
    w.run(3);
    assert!(w.whole(ship), "{:?}", w.sim.unit(ship));
    assert!(w.sim.repairs().yard_of(ship).is_none(), "it leaves the queue");
    assert!(!w.sim.unit(ship).unwrap().flags.contains(crate::view::UnitFlags::ENGINES_OFF), "a dead system repaired comes back on");
}

#[test]
fn the_hull_rate_defaults_to_a_fifth_of_the_shield_rate() {
    let mut w = world(db(|u| if u.odf == "fx_cruiser" { u.stats.health_rate = None }), 20);
    let ship = w.ship;
    w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(900);
    w.order(vec![ship], None);
    // shieldRate 30 per second, healthRate 6: 600 hull per second, so 100 missing take 1/6 s.
    let before = w.sim.unit(ship).unwrap().hull[0];
    w.sim.step(&[]);
    let gain = w.sim.unit(ship).unwrap().hull[0] - before;
    let want = Fixed::from_int(600) / Fixed::from_int(TICK_HZ as i32);
    // 0.2 is not exact in fixed point: a few raw bits short.
    assert!((gain - want).abs().to_bits() < 1 << 10, "{gain:?} vs {want:?}");
}

#[test]
fn refused_when_whole_not_a_yard_or_the_ship_may_not_use_one() {
    let mut w = world(db(|_| {}), 120);
    let (ship, yard) = (w.ship, w.yard);
    assert!(rejected(&w.order(vec![ship], None)), "nothing to repair");
    w.damage(ship);
    assert!(rejected(&w.order(vec![ship], Some(ship))), "a craft is no yard");
    let mut w2 = world(db(|u| if u.odf == "fx_yard" { u.repair.repair_facility = None }), 120);
    let s2 = w2.ship;
    w2.damage(s2);
    assert!(rejected(&w2.order(vec![s2], None)), "no repair facility");
    let mut w3 = world(db(|u| if u.odf == "fx_cruiser" { u.repair.can_shipyard_repair = Some(false) }), 120);
    let s3 = w3.ship;
    w3.damage(s3);
    assert!(rejected(&w3.order(vec![s3], None)), "canShipyardRepair = 0");
    let _ = yard;
}

#[test]
fn ships_are_serviced_one_at_a_time_in_order_and_stop_takes_one_out() {
    let d = db(|_| {});
    let mut w = world(Arc::clone(&d), 20);
    let second = w.sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, -20), (Fixed::ZERO, Fixed::ONE)).unwrap();
    for s in [w.ship, second] {
        w.sim.units.get_mut(s).unwrap().hull[0] = Fixed::from_int(600);
    }
    w.order(vec![w.ship], None);
    w.order(vec![second], None);
    assert_eq!(w.sim.repairs().queue(w.yard), &[w.ship, second]);
    w.sim.step(&[]);
    assert!(w.sim.unit(w.ship).unwrap().hull[0] > Fixed::from_int(600));
    assert_eq!(w.sim.unit(second).unwrap().hull[0], Fixed::from_int(600), "the second waits");
    let stop = Command { player: PlayerId(1), seq: 10, kind: CommandKind::Order(Order::Stop { units: vec![w.ship] }) };
    w.sim.step(&[stop]);
    assert_eq!(w.sim.repairs().queue(w.yard), &[second]);
    w.run(3);
    assert!(w.sim.repairs().is_empty());
    assert_eq!(w.sim.unit(second).unwrap().hull[0], Fixed::from_int(1000));
}

/// A ship ordered to a far yard is in no queue on the way; in the yard's line within its waiting reach it is
/// (`WorldView::dock_queued`, for the mission `InQueue`); after the repair it is out again.
#[test]
fn the_view_lists_ships_in_a_yards_line_only_near_the_yard() {
    let d = db(|_| {});
    let mut w = world(Arc::clone(&d), 600);
    let ship = w.ship;
    w.damage(ship);
    w.order(vec![ship], None);
    assert_eq!(w.sim.repairs().yard_of(ship), Some(w.yard));
    assert!(!w.sim.view().in_dock_queue(ship), "still on its way");
    w.sim.units.get_mut(ship).unwrap().pos = v(0, 20);
    w.sim.step(&[]);
    assert!(w.sim.view().in_dock_queue(ship), "in the line");
    assert!(!w.sim.view().in_dock_queue(w.yard));
    w.run(5);
    assert!(w.sim.repairs().yard_of(ship).is_none());
    assert!(!w.sim.view().in_dock_queue(ship), "left the line");
}

#[test]
fn the_yards_loss_ends_the_queue() {
    let mut w = world(db(|_| {}), 120);
    let (ship, yard) = (w.ship, w.yard);
    w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(600);
    w.order(vec![ship], None);
    assert!(w.sim.despawn(yard, None));
    w.sim.step(&[]);
    assert!(w.sim.repairs().is_empty());
}

#[test]
fn a_snapshot_mid_repair_continues_alike() {
    let d = db(|_| {});
    let mut w = world(Arc::clone(&d), 400);
    let ship = w.ship;
    w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(300);
    w.order(vec![ship], None);
    for _ in 0..20 {
        w.sim.step(&[]);
    }
    let copy = Sim::from_snapshot(&w.sim.snapshot(), Some(d)).unwrap();
    assert_eq!(copy.digest(), w.sim.digest());
    let (mut a, mut b) = (w.sim, copy);
    for _ in 0..200 {
        a.step(&[]);
        b.step(&[]);
        assert_eq!(a.digest(), b.digest());
    }
    assert_eq!(a.unit(ship).unwrap().hull, b.unit(ship).unwrap().hull);
}

#[test]
fn the_record_refuses_bad_queues() {
    use super::service::{Repairs, RepairsRec};
    let ok = |q: Vec<(EntityId, Vec<EntityId>)>| Repairs::from_rec(RepairsRec { version: 2, queues: q, beams: Vec::new() }, |id| id.0 < 10).is_some();
    assert!(ok(vec![(EntityId(1), vec![EntityId(2), EntityId(3)])]));
    assert!(!ok(vec![(EntityId(1), vec![])]), "empty queue");
    assert!(!ok(vec![(EntityId(3), vec![EntityId(2)]), (EntityId(1), vec![EntityId(4)])]), "yards out of order");
    assert!(!ok(vec![(EntityId(1), vec![EntityId(2)]), (EntityId(3), vec![EntityId(2)])]), "a ship twice");
    assert!(!ok(vec![(EntityId(1), vec![EntityId(20)])]), "an unknown ship");
}

#[test]
fn roots_lets_a_ship_dock_fifty_further_out() {
    use super::service::{DOCK_REACH, ROOTS_EXTRA_REACH, reaches};
    let stock = sta_content::fake::db();
    assert_eq!(reaches(&stock).0, DOCK_REACH);
    let roots = ContentDb::builder().profile(sta_content::Profile::Fo4).features(sta_content::Profile::Fo4.features()).build().unwrap();
    assert_eq!(reaches(&roots), (DOCK_REACH + ROOTS_EXTRA_REACH, super::service::WAIT_REACH + ROOTS_EXTRA_REACH));
}

#[test]
fn roots_refills_special_energy_when_the_repair_ends() {
    for (profile, refilled) in [(Some(sta_content::Profile::Fo4), true), (None, false)] {
        let mut w = world(db_on(profile, |u| if u.odf == "fx_cruiser" {
            u.special_energy_max = Fixed::from_int(100);
            u.special_energy_rate = Fixed::ZERO;
        }), 600);
        let ship = w.ship;
        w.damage(ship);
        w.sim.step(&[]);
        let db = w.sim.content.clone().unwrap();
        assert!(w.sim.specials.set_energy(&w.sim.units, &db, ship, Fixed::from_int(10)));
        assert!(!rejected(&w.order(vec![ship], None)));
        w.sim.units.get_mut(ship).unwrap().pos = v(0, 20);
        w.run(3);
        assert!(w.sim.repairs().yard_of(ship).is_none(), "{profile:?}: repaired and gone");
        let energy = w.sim.specials.energy_of(ship);
        assert_eq!(energy, Some(if refilled { Fixed::from_int(100) } else { Fixed::from_int(10) }), "{profile:?}");
    }
}

#[test]
fn roots_keeps_a_queued_ships_place_on_a_second_repair_order() {
    for (profile, kept) in [(Some(sta_content::Profile::Fo4), true), (None, false)] {
        let d = db_on(profile, |_| {});
        let mut w = world(Arc::clone(&d), 600);
        let first = w.ship;
        let second = w.sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 700), (Fixed::ZERO, Fixed::ONE)).unwrap();
        w.damage(first);
        w.damage(second);
        assert!(!rejected(&w.order(vec![first, second], None)));
        let place = |w: &W| w.sim.repairs().queue(w.yard).iter().position(|s| *s == first);
        assert_eq!(place(&w), Some(0), "{profile:?}");
        assert!(!rejected(&w.order(vec![first], None)), "{profile:?}: a second order is accepted");
        assert_eq!(place(&w), Some(if kept { 0 } else { 1 }), "{profile:?}");
    }
}

#[test]
fn priority_repair_preserves_queue_position_and_ignores_orders_until_done() {
    let mut w = world(db(|_| {}), 20);
    let ship = w.ship;
    let yard = w.yard;
    w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(600);
    assert!(!rejected(&w.order(vec![ship], None)));
    let command = |order| Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(order) };
    let priority = command(Order::PriorityRepair { units: vec![ship], yard: None });
    assert!(!rejected(&w.sim.step(&[priority]).events));
    assert_eq!(w.sim.repairs().queue(yard), &[ship]);
    assert!(w.sim.repairs().is_priority(ship));

    let mut restored = Sim::from_snapshot(&w.sim.snapshot(), w.sim.content().cloned()).unwrap();
    assert_eq!(restored.digest(), w.sim.digest());
    let stop = command(Order::Stop { units: vec![ship] });
    assert!(rejected(&restored.step(std::slice::from_ref(&stop)).events));
    assert!(rejected(&w.sim.step(std::slice::from_ref(&stop)).events));
    assert_eq!(restored.digest(), w.sim.digest());

    w.run(3);
    assert!(!w.sim.repairs().is_priority(ship));
    assert!(!rejected(&w.sim.step(&[stop]).events));
}

/// Every FO hook build lets a confirmed ally repair at a yard once the yard has built its
/// `alliedRepairUpgrade`, and not before (read from the hooks, static). Stock Armada II takes the
/// same team only.
#[test]
fn every_fo_hook_admits_an_allys_upgraded_yard() {
    use crate::command::Edit;
    use crate::view::Relation;
    use sta_content::Profile;
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Sta2Classic] {
        let db = db_on(Some(profile), |u| if u.odf == "fx_yard" { u.repair.allied_upgrade = Some("fx_cruiser".into()) });
        let mut w = world(Arc::clone(&db), 600);
        let ship = w.sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, -600), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let rel = |from: u8, to: u8| Command { player: PlayerId::SCRIPT, seq: 0,
            kind: CommandKind::Edit(Edit::SetRelation { from: PlayerId(from), to: PlayerId(to), relation: Relation::Ally }) };
        w.sim.step(&[rel(1, 2), rel(2, 1)]);
        w.damage(ship);
        let order = |w: &mut W| {
            let c = Command { player: PlayerId(2), seq: 9, kind: CommandKind::Order(Order::Repair { units: vec![ship], yard: Some(w.yard) }) };
            w.sim.step(&[c]);
            w.sim.repairs().yard_of(ship)
        };
        assert_eq!(order(&mut w), None, "{profile:?}: no upgrade yet");
        w.sim.fleet_ops4.ally_yards.insert(w.yard);
        assert_eq!(order(&mut w), profile.has_fo_hook().then_some(w.yard), "{profile:?}");
    }
}

/// Every FO hook build admits a confirmed ally at an AI-owned yard whose class names an
/// `alliedRepairUpgrade`, even before the upgrade is built (read from the hooks, static).
#[test]
fn ai_owned_ally_yard_with_upgrade_key_admits_allies_before_upgrade_in_fo_hooks() {
    use crate::command::Edit;
    use crate::view::Relation;
    use sta_content::Profile;
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for control in [Control::Ai(String::new()), Control::RemoteAi(String::new())] {
            let db = db_on(Some(profile), |u| if u.odf == "fx_yard" { u.repair.allied_upgrade = Some("fx_cruiser".into()) });
            let players = vec![
                PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: control.clone() },
                PlayerSetup { id: PlayerId(2), team: TeamId(2), race: "fx".into(), control: Control::Human },
            ];
            let mut sim = Sim::from_setup(&GameSetup {
                seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db), players, options: GameOptions::default(),
            });
            let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
            let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, -600), (Fixed::ZERO, Fixed::ONE)).unwrap();
            let rel = |from: u8, to: u8| Command { player: PlayerId::SCRIPT, seq: 0,
                kind: CommandKind::Edit(Edit::SetRelation { from: PlayerId(from), to: PlayerId(to), relation: Relation::Ally }) };
            sim.step(&[rel(1, 2), rel(2, 1)]);
            let mut w = W { sim, yard, ship };
            w.damage(ship);
            assert!(crate::context::repair_yard_for(&db, &w.sim.view(), PlayerId(2), yard), "{profile:?} {control:?}: client view");
            let c = Command { player: PlayerId(2), seq: 9, kind: CommandKind::Order(Order::Repair { units: vec![ship], yard: Some(yard) }) };
            w.sim.step(&[c]);
            assert_eq!(w.sim.repairs().yard_of(ship), Some(yard), "{profile:?} {control:?}: sim");
        }
        // Without `alliedRepairUpgrade` on the yard class, an AI-owned ally yard is still refused.
        let db = db_on(Some(profile), |_| {});
        let players = vec![
            PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Ai(String::new()) },
            PlayerSetup { id: PlayerId(2), team: TeamId(2), race: "fx".into(), control: Control::Human },
        ];
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db), players, options: GameOptions::default(),
        });
        let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, -600), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let rel = |from: u8, to: u8| Command { player: PlayerId::SCRIPT, seq: 0,
            kind: CommandKind::Edit(Edit::SetRelation { from: PlayerId(from), to: PlayerId(to), relation: Relation::Ally }) };
        sim.step(&[rel(1, 2), rel(2, 1)]);
        let mut w = W { sim, yard, ship };
        w.damage(ship);
        assert!(!crate::context::repair_yard_for(&db, &w.sim.view(), PlayerId(2), yard), "{profile:?}: no key");
        let c = Command { player: PlayerId(2), seq: 9, kind: CommandKind::Order(Order::Repair { units: vec![ship], yard: Some(yard) }) };
        w.sim.step(&[c]);
        assert_eq!(w.sim.repairs().yard_of(ship), None, "{profile:?}: no key");
    }
}

/// A human-owned ally yard with `alliedRepairUpgrade` does not admit allies before the upgrade is
/// built (read from the hooks, static).
#[test]
fn human_owned_ally_yard_with_upgrade_key_requires_upgrade_in_fo_hooks() {
    use crate::command::Edit;
    use crate::view::Relation;
    use sta_content::Profile;
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = db_on(Some(profile), |u| if u.odf == "fx_yard" { u.repair.allied_upgrade = Some("fx_cruiser".into()) });
        let players = vec![
            PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Human },
            PlayerSetup { id: PlayerId(2), team: TeamId(2), race: "fx".into(), control: Control::Human },
        ];
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db), players, options: GameOptions::default(),
        });
        let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, -600), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let rel = |from: u8, to: u8| Command { player: PlayerId::SCRIPT, seq: 0,
            kind: CommandKind::Edit(Edit::SetRelation { from: PlayerId(from), to: PlayerId(to), relation: Relation::Ally }) };
        sim.step(&[rel(1, 2), rel(2, 1)]);
        let mut w = W { sim, yard, ship };
        w.damage(ship);
        assert!(!crate::context::repair_yard_for(&db, &w.sim.view(), PlayerId(2), yard), "{profile:?}: client view");
        let c = Command { player: PlayerId(2), seq: 9, kind: CommandKind::Order(Order::Repair { units: vec![ship], yard: Some(yard) }) };
        w.sim.step(&[c]);
        assert_eq!(w.sim.repairs().yard_of(ship), None, "{profile:?}: sim");
    }
}

/// Stock Armada II ignores `alliedRepairUpgrade` and never admits an ally's yard, even when
/// AI-owned (read from the executable, static).
#[test]
fn stock_a2_never_admits_ai_owned_ally_yard() {
    use crate::command::Edit;
    use crate::view::Relation;
    use sta_content::Profile;
    let db = db_on(Some(Profile::Sta2Classic), |u| if u.odf == "fx_yard" { u.repair.allied_upgrade = Some("fx_cruiser".into()) });
    let players = vec![
        PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Ai(String::new()) },
        PlayerSetup { id: PlayerId(2), team: TeamId(2), race: "fx".into(), control: Control::Human },
    ];
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db), players, options: GameOptions::default(),
    });
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, -600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let rel = |from: u8, to: u8| Command { player: PlayerId::SCRIPT, seq: 0,
        kind: CommandKind::Edit(Edit::SetRelation { from: PlayerId(from), to: PlayerId(to), relation: Relation::Ally }) };
    sim.step(&[rel(1, 2), rel(2, 1)]);
    let mut w = W { sim, yard, ship };
    w.damage(ship);
    let c = Command { player: PlayerId(2), seq: 9, kind: CommandKind::Order(Order::Repair { units: vec![ship], yard: Some(yard) }) };
    w.sim.step(&[c]);
    assert_eq!(w.sim.repairs().yard_of(ship), None);
}

#[test]
fn stock_armada_two_repairs_only_at_the_ships_own_yards() {
    use sta_content::Profile;
    for (profile, team_mate_yard) in [(Some(Profile::Sta2Classic), false), (None, true)] {
        let db = db_on(profile, |_| {});
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(1), race: "fx".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup { seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db), players: vec![seat(1), seat(2)], options: GameOptions::default() });
        let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let mut w = W { sim, yard, ship };
        w.damage(ship);
        let c = Command { player: PlayerId(2), seq: 9, kind: CommandKind::Order(Order::Repair { units: vec![ship], yard: None }) };
        w.sim.step(&[c]);
        assert_eq!(w.sim.repairs().yard_of(ship), team_mate_yard.then_some(yard), "{profile:?}");
    }
}

/// What the pointer offers is what the sim takes: stock Armada II a ship's own yards only, STA64's own profile a team
/// mate's too.
#[test]
fn a_team_mates_yard_is_offered_only_where_it_takes_the_ship() {
    use sta_content::Profile;
    for (profile, taken) in [(Profile::Sta2Classic, false), (Profile::Native, true)] {
        let db = db_on(Some(profile), |_| {});
        let seat = |id, team| PlayerSetup { id: PlayerId(id), team: TeamId(team), race: "fx".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup { seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db), players: vec![seat(1, 1), seat(2, 1), seat(3, 2)], options: GameOptions::default() });
        let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let offered = |to| crate::context::repair_yard_for(&db, &sim.view(), PlayerId(to), yard);
        assert_eq!([1, 2, 3].map(offered), [true, taken, false], "{profile:?}: owner, team mate, stranger");
        assert_eq!(sim.repair_yard_ok(&db, yard, PlayerId(2)), taken, "{profile:?}");
    }
}

#[test]
fn the_fleet_operations_hooks_weigh_a_yards_queue_two_seconds_a_ship() {
    use sta_content::Profile;
    // The far yard is 3.5 s further away; the near one has one ship queued. Stock adds 5 s for it
    // and sends the ship to the far yard, the FO hooks add 2 s and keep it near.
    for (profile, near) in [(Profile::Sta2Classic, false), (Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, true)] {
        let db = db_on(Some(profile), |_| {});
        let mut w = world(Arc::clone(&db), 600);
        let first = w.ship;
        let speed = w.sim.unit(first).unwrap().stats.max_speed;
        let far_z = Fixed::from_int(-1200) - Fixed::from_f64(3.5) * speed;
        let far = w.sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: far_z }, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let second = w.sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, -600), (Fixed::ZERO, Fixed::ONE)).unwrap();
        // `second` sits 600 from the near yard and 600 + 3.5 s of travel short of the far one.
        w.damage(first);
        w.damage(second);
        let near_yard = w.yard;
        w.order(vec![first], Some(near_yard));
        assert_eq!(w.sim.repairs().yard_of(first), Some(near_yard), "{profile:?}");
        w.order(vec![second], None);
        assert_eq!(w.sim.repairs().yard_of(second), Some(if near { near_yard } else { far }), "{profile:?}");
    }
}

/// #1765: Armada I's `RepairTime` is the whole system's time, so a yard repairs a 100-point
/// system with a time of 50 at 0.5 s a point; the Armada II family reads 50 s a point.
#[test]
fn armada_one_yards_read_repair_time_for_the_whole_system() {
    let mut lost = Vec::new();
    for profile in [sta_content::Profile::Sta1Classic, sta_content::Profile::Sta2Classic] {
        let mut w = world(db_on(Some(profile), |u| if u.odf == "fx_cruiser" { u.repair.system_times[0] = Some(Fixed::from_int(50)) }), 20);
        let ship = w.ship;
        w.damage(ship);
        assert!(!rejected(&w.order(vec![ship], None)), "{profile:?}");
        w.sim.units.get_mut(ship).unwrap().pos = v(0, 20);
        w.run(1);
        let left = w.sim.subsystem_state(ship, Subsystem::Engines).unwrap().1;
        lost.push((Fixed::from_int(100) - left).to_f32());
    }
    // 100 / 0.5 = 200 points a second (capped at the 100 missing) against 100 / 50 = 2.
    assert!(lost[0] == 100.0 && lost[1] < 3.0, "{lost:?}");
}

#[test]
fn a_rotated_armada_one_repair_queue_uses_its_own_buffer_and_exit() {
    let db = db_on(Some(sta_content::Profile::Sta1Classic), |u| {
        if u.odf == "fx_yard" {
            u.radius = Fixed::from_int(75);
            u.scale = Fixed::ONE;
            u.stats.docking_buffer = Some(Fixed::from_int(20));
            u.repair_attachment = Some(sta_content::repair_geometry::RepairAttachment {
                origin: v(0, 35), axes: [v(1, 0), Vec3 { y: Fixed::ONE, ..Vec3::ZERO }, v(0, 1)],
            });
        }
    });
    let mut w = world(db, 0);
    let (ship, yard) = (w.ship, w.yard);
    w.sim.units.get_mut(yard).unwrap().heading = (Fixed::ONE, Fixed::ZERO);
    let craft = w.sim.units.get_mut(ship).unwrap();
    craft.pos = v(-200, 0);
    craft.heading = (Fixed::ONE, Fixed::ZERO);
    craft.hull[0] = Fixed::from_int(600);
    assert!(!rejected(&w.order(vec![ship], Some(yard))));
    let mut at_berth = false;
    for _ in 0..1800 {
        w.sim.step(&[]);
        let u = w.sim.unit(ship).unwrap();
        if w.sim.repairs.guided(ship) && u.pos == v(15, 0) {
            at_berth = true;
            assert_eq!(u.heading, (Fixed::ONE, Fixed::ZERO));
        }
        if at_berth && !w.sim.repairs.guided(ship) {
            assert!(u.pos.x > Fixed::from_int(75));
            assert!(w.whole(ship));
            return;
        }
    }
    panic!("repair did not complete, at berth {at_berth}");
}

/// A yard whose model lacks the repair node takes ships 1.5 of its radii ahead of its origin, and the waiting line
/// begins the docking buffer behind that.
#[test]
fn an_armada_one_yard_without_a_repair_node_repairs_ahead_of_itself() {
    let db = db_on(Some(sta_content::Profile::Sta1Classic), |u| {
        if u.odf == "fx_yard" {
            u.radius = Fixed::from_int(80);
            u.stats.docking_buffer = Some(Fixed::from_int(20));
            u.repair_attachment = None;
        }
    });
    let (bay, craft) = (db.unit(db.key("fx_yard").unwrap()).unwrap(), db.unit(db.key("fx_cruiser").unwrap()).unwrap());
    let ahead = bay.class_radius() * Fixed::from_f64(1.5) - Fixed::from_int(20);
    assert!(ahead > Fixed::ZERO);
    let mut w = world(Arc::clone(&db), -200);
    let frame = super::dock::DockFrame::new(db.profile(), w.sim.unit(w.yard).unwrap(), bay, craft, Fixed::ZERO).expect("a berth without the node");
    assert_eq!((frame.point, frame.heading), (Vec3 { z: ahead, ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)));

    let ship = w.ship;
    w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::ONE;
    assert!(!rejected(&w.order(vec![ship], Some(w.yard))));
    let reached = (0..3000).any(|_| {
        w.sim.step(&[]);
        w.sim.repairs.guided(ship) && w.sim.unit(ship).unwrap().pos == frame.point
    });
    assert!(reached, "{:?}", w.sim.unit(ship).unwrap().pos);
}

#[test]
fn a_derelict_on_approach_releases_the_repair_queue() {
    let db = db_on(Some(sta_content::Profile::Sta1Classic), |u| {
        if u.odf == "fx_cruiser" {
            u.crew = Fixed::from_int(80);
            u.maximum_crew = Some(u.crew);
        }
    });
    let mut w = world(db.clone(), 500);
    let next = w.sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(100, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    for ship in [w.ship, next] {
        w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(600);
    }
    assert!(!rejected(&w.order(vec![w.ship, next], Some(w.yard))));
    assert_eq!(w.sim.repairs.queue(w.yard), &[w.ship, next]);
    w.sim.step(&[Command {
        player: PlayerId::SCRIPT,
        seq: 0,
        kind: CommandKind::Edit(crate::command::Edit::UnitCrew(w.ship, Fixed::ZERO)),
    }]);
    w.sim.step(&[]);
    assert_eq!(w.sim.is_derelict(w.ship), Some(true));
    assert_eq!(w.sim.repairs.queue(w.yard), &[next]);
}

/// The yard of the test below, under stock Armada II: an invented outline, centred behind the
/// model origin and long along the dock axis, that covers the queue's entry.
fn outline_yard_db() -> Arc<ContentDb> {
    db_on(Some(sta_content::Profile::Sta2Classic), |u| match u.odf.as_str() {
        "fx_yard" => {
            u.radius = Fixed::from_int(200);
            u.shield_geometry = Some(sta_content::def::ShieldGeometry {
                centre: Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(-100) },
                axes: Vec3::from_f32([150.0, 80.0, 330.0]),
            });
        }
        "fx_cruiser" => u.radius = Fixed::from_int(60),
        _ => {}
    })
}

/// A ship waiting behind the head keeps its place a queue spacing behind the head's entry, also
/// where the outline pushed that entry back: the two do not step to the same clear point.
#[test]
fn a_queue_behind_an_outline_keeps_its_spacing() {
    let db = outline_yard_db();
    let w = world(Arc::clone(&db), -1500);
    let y = w.sim.units.get(w.yard).unwrap();
    let (bay, craft) = (db.unit(y.def).unwrap(), db.unit(db.key("fx_cruiser").unwrap()).unwrap());
    // The spacing the queue gives a ship of this size (twice its radius).
    let spacing = Fixed::from_int(120);
    let head = super::service::dock_frame(&db, y, bay, craft, Fixed::ZERO).unwrap().entry;
    let next = super::service::dock_frame(&db, y, bay, craft, spacing).unwrap().entry;
    let shape = w.sim.obstacles().into_iter().find(|o| o.source == Some(w.yard)).unwrap().shape();
    // The head's entry did step: the outline covered where the queue first put it.
    let unstepped = super::dock::DockFrame::new(db.profile(), y, bay, craft, Fixed::ZERO).unwrap().entry;
    assert!(crate::spatial::push_from_shape(unstepped, Fixed::from_int(45), &shape) != (Fixed::ZERO, Fixed::ZERO));
    let gap = ((next.x - head.x) * (next.x - head.x) + (next.z - head.z) * (next.z - head.z)).sqrt();
    assert!((gap - spacing).abs() < Fixed::from_f64(0.01), "the waiting ship is {gap:?} behind the head's entry");
}

/// Stock Armada II with a yard whose shield outline (invented: centred behind the model origin,
/// long along the dock axis) covers the queue's approach entry: the ship still reaches the entry,
/// docks and is repaired, and leaves.
#[test]
fn a_ship_docks_where_the_yards_shield_outline_reaches_past_the_old_entry() {
    let db = outline_yard_db();
    let mut w = world(Arc::clone(&db), -1500);
    let (ship, yard) = (w.ship, w.yard);
    // The setting is the one under test: the entry as the queue placed it before lies inside the
    // outline a craft of this size is pushed off.
    let old_entry = {
        let y = w.sim.units.get(yard).unwrap();
        let (bay, craft) = (db.unit(y.def).unwrap(), db.unit(db.key("fx_cruiser").unwrap()).unwrap());
        super::dock::DockFrame::new(db.profile(), y, bay, craft, Fixed::ZERO).unwrap().entry
    };
    let shape = w.sim.obstacles().into_iter().find(|o| o.source == Some(yard)).unwrap().shape();
    let (px, pz) = crate::spatial::push_from_shape(old_entry, Fixed::from_int(45), &shape);
    assert!(px != Fixed::ZERO || pz != Fixed::ZERO, "the outline does not cover the old entry");
    w.damage(ship);
    assert!(!rejected(&w.order(vec![ship], None)));
    let mut docked = false;
    for _ in 0..60 * TICK_HZ {
        w.sim.step(&[]);
        let on_dock = w.sim.repairs().docked_yards().contains(&yard);
        docked |= on_dock;
        let row = crate::view::DockedCraft { station: yard, for_repairs: true, craft: ship };
        assert_eq!(w.sim.view().docked_craft, if on_dock { vec![row] } else { Vec::new() });
        if w.whole(ship) && w.sim.repairs().yard_of(ship).is_none() {
            break;
        }
    }
    assert!(docked, "never docked: at {:?}", w.sim.unit(ship).unwrap().pos.to_f32());
    assert!(w.whole(ship), "not repaired");
}

/// A field over the place where the way into the berth starts, or across the way out of it: the ship is repaired all
/// the same and flies on to the rally point.
#[test]
fn a_field_at_a_repair_yard_keeps_no_ship_there() {
    use sta_content::{Profile, Region, RegionKind, RegionShape};
    use crate::command::Target;

    let n = Fixed::from_int;
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo4] {
        let db = db_on(Some(profile), |u| match u.odf.as_str() {
            "fx_yard" => {
                u.radius = n(120);
                u.repair_attachment = Some(sta_content::repair_geometry::RepairAttachment {
                    origin: Vec3::ZERO,
                    axes: [
                        Vec3 { x: Fixed::ONE, ..Vec3::ZERO }, Vec3 { y: Fixed::ONE, ..Vec3::ZERO }, Vec3 { z: Fixed::ONE, ..Vec3::ZERO },
                    ],
                });
            }
            "fx_cruiser" => {
                u.radius = n(30);
                // So much damage that it does not mend on its own before it is at the yard.
                u.hull = n(10_000);
                u.shields.recharge = Fixed::from_f64(0.1);
            }
            _ => {}
        });
        for (at_the_exit, reach) in [(false, 100), (true, 100)] {
            let what = format!("{profile:?}, at the exit {at_the_exit}");
            let mut w = world(Arc::clone(&db), -900);
            let (y, u) = (w.sim.units.get(w.yard).unwrap(), w.sim.units.get(w.ship).unwrap());
            let frame = super::service::dock_frame(&db, y, db.unit(y.def).unwrap(), db.unit(u.def).unwrap(), Fixed::ZERO).expect("a berth");
            let (point, ahead) = if at_the_exit { (frame.exit, reach) } else { (frame.entry, -reach) };
            let centre = Vec3 { x: point.x + frame.heading.0 * n(ahead), y: Fixed::ZERO, z: point.z + frame.heading.1 * n(ahead) };
            w.sim.regions = vec![Region { kind: RegionKind::AsteroidField, odf: String::new(), shape: RegionShape::Sphere { centre, radius: n(130) } }];
            w.sim.units.get_mut(w.ship).unwrap().hull[0] = n(5000);
            let rally = v(0, 1800);
            let command = Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(Order::Rally { builders: vec![w.yard], at: Target::Point(rally) }) };
            assert!(!rejected(&w.sim.step(&[command]).events), "{what}");
            assert!(!rejected(&w.order(vec![w.ship], Some(w.yard))), "{what}");
            let mut docked = false;
            for _ in 0..180 * TICK_HZ {
                w.sim.step(&[]);
                docked |= w.sim.repairs().dock_motions().iter().any(|m| m.0 == w.ship && m.2 == super::dock::DockMotion::Docked);
            }
            assert!(docked, "{what}: never at the berth, at {:?}", w.sim.unit(w.ship).unwrap().pos.to_f32());
            assert!(!w.sim.repairs().guided(w.ship) && w.sim.repairs().yard_of(w.ship).is_none(), "{what}: still at the yard");
            let at = w.sim.unit(w.ship).unwrap();
            assert_eq!(at.hull[0], at.hull[1], "{what}");
            assert!(crate::group::dist_sq_xz(at.pos, rally) < u128::from(n(150).to_bits().unsigned_abs()).pow(2), "{what}: at {:?}", at.pos.to_f32());
        }
    }
}

/// A velocity-controlled ship can approach on a diagonal even when its nose
/// points along the berth. Repair owns the motion through the output plane.
/// Steering must start there with the outgoing motion, not the approach.
#[test]
fn a_repaired_ship_leaves_straight_from_either_approach_and_after_restore() {
    use sta_content::{BorgFlight, BorgLinear, FlightControl, MoveStats, Profile};
    use crate::command::Target;
    use super::dock::DockMotion;

    let n = Fixed::from_int;
    let db = db_on(Some(Profile::Sta2Classic), |u| match u.odf.as_str() {
        "fx_yard" => u.radius = n(120),
        "fx_cruiser" => {
            u.radius = n(30);
            let linear = BorgLinear { braccel_control_stiffness: n(4), front_back_inertia: n(5), too_slow_to_turn: n(4) };
            u.movement = MoveStats {
                combat_speed: n(50), too_close_to_turn: n(40), path_lead: n(120),
                control: FlightControl::Borg,
                borg: Some(BorgFlight {
                    sets: [linear; 2], max_rotation_speed: Fixed::from_f64(0.6),
                    rotation_acceleration: n(2), rotation_stiffness: n(2),
                }),
                ..MoveStats::from_f32(80.0, 1.0, 1.0, 1.0, 1.0)
            };
        }
        _ => {}
    });
    for (x, z) in [(0, 1), (1, 0)] {
        for offset in [-300, 300] {
            let mut w = world(Arc::clone(&db), -650);
            let (ship, yard) = (w.ship, w.yard);
            let at = |side: i32, ahead: i32| v(z * side + x * ahead, z * ahead - x * side);
            w.sim.units.get_mut(yard).unwrap().heading = (n(x), n(z));
            let u = w.sim.units.get_mut(ship).unwrap();
            u.pos = at(offset, -650);
            u.heading = (n(x), n(z));
            u.hull[0] = n(900);
            let rally = Order::Rally { builders: vec![yard], at: Target::Point(at(0, 1800)) };
            let command = Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(rally) };
            assert!(!rejected(&w.sim.step(&[command]).events));
            assert!(!rejected(&w.order(vec![ship], Some(yard))));
            let mut copy = None;
            let mut docked = false;
            for _ in 0..60 * TICK_HZ {
                w.sim.step(&[]);
                let motion = w.sim.repairs().dock_motions().iter().find(|m| m.0 == ship).map(|m| m.2);
                docked |= motion == Some(DockMotion::Docked);
                if motion == Some(DockMotion::Leaving) {
                    copy = Some(Sim::from_snapshot(&w.sim.snapshot(), Some(Arc::clone(&db))).unwrap());
                    break;
                }
            }
            assert!(docked);
            let mut copy = copy.expect("the repaired ship enters guided departure");
            let side = |p: Vec3| p.x * n(z) - p.z * n(x);
            let mut free_ticks = 0;
            for _ in 0..10 * TICK_HZ {
                let guided = w.sim.repairs().guided(ship);
                let before = w.sim.unit(ship).unwrap().pos;
                assert_eq!(w.sim.step(&[]).view.digest, copy.step(&[]).view.digest);
                let u = w.sim.unit(ship).unwrap();
                assert_eq!(side(u.pos), side(before), "approach {offset}, guided {guided}, free tick {free_ticks}");
                if !guided {
                    assert!(u.pos.x * n(x) + u.pos.z * n(z) > before.x * n(x) + before.z * n(z));
                    free_ticks += 1;
                    if free_ticks == 12 { break; }
                }
            }
            assert_eq!(free_ticks, 12);
        }
    }
}

/// Armada II family: a ship is repaired at a yard whose outline lies off its origin, its class radius above and below
/// the hull circle, whichever side it comes from, and the frame is laid out by both class radii.
#[test]
fn a_yard_with_an_offset_outline_repairs_a_ship_from_every_side() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for hull in [330, 120] {
            let db = db_on(Some(profile), |u| match u.odf.as_str() {
                "fx_yard" => {
                    (u.radius, u.build_radius) = (Fixed::from_int(hull), Fixed::from_int(200));
                    u.shield_geometry = Some(sta_content::def::ShieldGeometry {
                        centre: Vec3 { x: Fixed::from_int(40), y: Fixed::ZERO, z: Fixed::from_int(-60) },
                        axes: Vec3::from_f32([90.0, 60.0, 200.0]),
                    });
                }
                "fx_cruiser" => (u.radius, u.build_radius) = (Fixed::from_int(60), Fixed::from_int(45)),
                _ => {}
            });
            for (x, z) in [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)] {
                let mut w = world(Arc::clone(&db), 1200);
                let (ship, yard) = (w.ship, w.yard);
                w.sim.units.get_mut(ship).unwrap().pos = v(1200 * x, 1200 * z);
                w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(600);
                assert!(!rejected(&w.order(vec![ship], Some(yard))));
                let done = (0..120 * TICK_HZ).any(|_| {
                    w.sim.step(&[]);
                    w.whole(ship) && w.sim.repairs().yard_of(ship).is_none()
                });
                assert!(done, "{profile:?}, hull {hull}, from ({x}, {z}): at {:?}", w.sim.unit(ship).unwrap().pos.to_f32());
            }
            let w = world(Arc::clone(&db), 1200);
            let y = w.sim.units.get(w.yard).unwrap();
            let (bay, craft) = (db.unit(y.def).unwrap(), db.unit(db.key("fx_cruiser").unwrap()).unwrap());
            // No node: the berth's origin is 1.5 class radii ahead, the exit 1.1 times both beyond it.
            let frame = super::dock::DockFrame::new(db.profile(), y, bay, craft, Fixed::ZERO).unwrap();
            let exit = 200.0 * 1.5 + 245.0 * 1.1;
            assert!((frame.exit.z.to_f32() - exit).abs() < 0.1 && frame.exit.x.to_f32().abs() < 0.1, "{profile:?}: {:?}", frame.exit.to_f32());
        }
    }
}

/// A ship on its way to a yard or under repair, or the yard, changes sides.
#[test]
fn a_ship_under_repair_or_its_yard_changes_sides() {
    use crate::snapshot::hand_over::Scene;
    for (what, gap) in [("on the way", 600), ("under repair", 20)] {
        for profile in [None, Some(sta_content::Profile::Fo4)] {
            let mut w = world(db_on(profile, |_| {}), gap);
            let (ship, yard) = (w.ship, w.yard);
            w.damage(ship);
            assert!(!rejected(&w.order(vec![ship], Some(yard))));
            let queued = |s: &Sim| s.repairs().yard_of(ship) == Some(yard);
            Scene { what: &format!("{what}, {profile:?}"), units: &[ship, yard], state: &queued, ticks: [1, 60], after: 3 }.hand_over(w.sim);
        }
    }
}

/// Armada I: a yard regenerates a craft's one pool at 15 times its `shieldRate`, whatever its `healthRate` says and
/// whether its shield generator works or not. An empty pool waits out `shieldDelay` first, which runs down as fast.
#[test]
fn an_armada_one_yard_regenerates_the_pool_by_shield_rate() {
    let mut w = world(db_on(Some(sta_content::Profile::Sta1Classic), |u| if u.odf == "fx_cruiser" {
        u.shields.max = Fixed::ZERO;
        u.system_hit_points = [Fixed::from_int(100); 5];
        u.stats.health_rate = Some(Fixed::from_int(1000));
        u.transport.shield_delay = Some(Fixed::from_int(10));
    }), 20);
    let ship = w.ship;
    let hull = |w: &W| w.sim.unit(ship).unwrap().hull[0];
    w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(500);
    // The generator is off, so the craft does not regenerate on its own.
    assert!(w.sim.edit_subsystem_switch(ship, Subsystem::Shields, false));
    let db = w.sim.content.clone().unwrap();
    w.sim.service(&db, ship);
    assert_eq!(hull(&w), Fixed::from_int(515), "15 ticks of `shieldRate` in one");

    // An empty pool with 40 ticks to wait: two ticks of the yard's work take 30, the third the last 10 and gains 5.
    w.sim.units.get_mut(ship).unwrap().hull[0] = crate::combat::casualty::A1_HEALTH_ZERO;
    w.sim.zero_shield_holds.hold(ship, 0, w.sim.clock + 40);
    for _ in 0..2 {
        w.sim.service(&db, ship);
        assert_eq!(hull(&w), crate::combat::casualty::A1_HEALTH_ZERO, "still waiting");
    }
    w.sim.service(&db, ship);
    assert_eq!(hull(&w), Fixed::from_int(5) + crate::combat::casualty::A1_HEALTH_ZERO);
    assert_eq!(w.sim.zero_shield_holds.until(ship, 0), 0, "the wait is over");
}

/// A craft that leaves a yard repaired is no longer special forces in the Armada II family.
#[test]
fn a_finished_yard_repair_ends_special_forces_in_the_armada_two_family() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut w = world(db_on(Some(profile), |u| u.radius = Fixed::from_int(30)), -400);
        let (ship, yard) = (w.ship, w.yard);
        w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(600);
        w.sim.switches.edit(ship, |s| s.special_forces = true);
        assert!(!rejected(&w.order(vec![ship], Some(yard))));
        let mut ticks = 0;
        while w.sim.repairs().yard_of(ship).is_some() || w.sim.repairs.guided(ship) {
            assert!(w.sim.switches.get(ship).special_forces, "{profile:?}: not before it has left");
            w.sim.step(&[]);
            ticks += 1;
            assert!(ticks < 120 * TICK_HZ, "{profile:?}: never left the yard");
        }
        assert!(!w.sim.switches.get(ship).special_forces, "{profile:?}");
    }
}

/// Under the hooks a yard does not ask for full shields while their points are on record; stock Armada II asks. What
/// the pointer offers follows it.
#[test]
fn shields_on_record_need_no_yard_under_the_hooks() {
    use sta_content::Profile;
    for (profile, needs) in [(Profile::Sta2Classic, true), (Profile::Fo3, false), (Profile::FleetOps4, false), (Profile::Fo4, false)] {
        let db = db_on(Some(profile), |_| {});
        let offered = |w: &W| crate::context::context_order(Some(&db), &w.sim.view(), PlayerId(1), &[w.ship], w.yard).is_some();
        // A nebula or a cloak takes the shields down.
        let mut w = world(Arc::clone(&db), 600);
        w.sim.take_shields_down(&db, w.ship);
        assert_eq!((w.sim.needs_repair(&db, w.ship), offered(&w)), (needs, needs), "{profile:?}: recorded");
        w.sim.units.get_mut(w.ship).unwrap().hull[0] = Fixed::from_int(600);
        assert!(offered(&w), "{profile:?}: the hull is damaged as well");
        // A timed effect does.
        let mut w = world(Arc::clone(&db), 600);
        w.sim.specials.hold_a2_for_test(w.ship, Subsystem::Shields, w.sim.clock + 100);
        assert_eq!((w.sim.needs_repair(&db, w.ship), offered(&w)), (needs, needs), "{profile:?}: a timed effect");
        // Shields shot down are damage everywhere.
        let mut w = world(Arc::clone(&db), 600);
        w.sim.units.get_mut(w.ship).unwrap().shields.now[0] = Fixed::ZERO;
        assert!(offered(&w), "{profile:?}: shot down");
    }
}

/// A timed effect on the engines does not keep a yard from taking the ship, so the pointer offers it.
#[test]
fn a_yard_is_offered_to_a_ship_whose_engines_an_effect_holds() {
    let db = db_on(Some(sta_content::Profile::Sta2Classic), |_| {});
    let mut w = world(Arc::clone(&db), 600);
    w.sim.units.get_mut(w.ship).unwrap().hull[0] = Fixed::from_int(600);
    w.sim.specials.hold_a2_for_test(w.ship, Subsystem::Engines, w.sim.clock + 100);
    let order = crate::context::context_order(Some(&db), &w.sim.view(), PlayerId(1), &[w.ship], w.yard);
    assert!(matches!(order, Some(Order::Repair { .. })), "{order:?}");
    assert_eq!(crate::context::takers(Some(&db), &w.sim.view(), &order.unwrap()), [w.ship]);
    assert!(!rejected(&w.order(vec![w.ship], Some(w.yard))));
}

/// Armada I: a repair yard without `dockingBuffer` keeps its berth 90 behind the hardpoint.
#[test]
fn an_armada_one_yard_without_a_docking_buffer_uses_the_engines() {
    let berth = |buffer: Option<i32>| {
        let db = db_on(Some(sta_content::Profile::Sta1Classic), |u| if u.odf == "fx_yard" {
            u.stats.docking_buffer = buffer.map(Fixed::from_int);
            u.repair_attachment = Some(sta_content::repair_geometry::RepairAttachment {
                origin: Vec3::ZERO, axes: [v(1, 0), Vec3 { y: Fixed::ONE, ..Vec3::ZERO }, v(0, 1)],
            });
        });
        let w = world(Arc::clone(&db), 600);
        let yard = w.sim.units.get(w.yard).unwrap();
        let (bay, craft) = (db.unit(yard.def).unwrap(), db.unit(db.key("fx_cruiser").unwrap()).unwrap());
        super::dock::DockFrame::new(db.profile(), yard, bay, craft, Fixed::ZERO).unwrap().point
    };
    assert_eq!(berth(None), berth(Some(90)));
    assert_ne!(berth(None), berth(Some(0)));
}

/// `alwaysRecomputeRallyPoint`: the yard works its rally point out again as the repaired ship
/// leaves, so the one that was set is gone.
#[test]
fn a_repaired_ship_ends_a_rally_point_its_yard_always_recomputes() {
    for always in [false, true] {
        let db = db_on(Some(sta_content::Profile::Sta2Classic), |u| match u.odf.as_str() {
            "fx_yard" => {
                u.radius = Fixed::from_int(120);
                u.always_recompute_rally = always;
            }
            "fx_cruiser" => u.radius = Fixed::from_int(30),
            _ => {}
        });
        let mut w = world(db, -650);
        let (ship, yard) = (w.ship, w.yard);
        let rally = Order::Rally { builders: vec![yard], at: crate::command::Target::Point(v(0, 1800)) };
        assert!(!rejected(&w.sim.step(&[Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(rally) }]).events));
        w.damage(ship);
        assert!(!rejected(&w.order(vec![ship], Some(yard))));
        assert!(w.sim.production.rally_for_test(yard).is_some(), "it holds until a ship leaves");
        for _ in 0..60 * TICK_HZ {
            w.sim.step(&[]);
            // Mended and clear of the berth: the yard works its point out as the departure ends.
            let leaving = w.sim.repairs().dock_motions().iter().any(|m| m.0 == ship);
            if w.whole(ship) && w.sim.repairs().yard_of(ship).is_none() && !leaving {
                break;
            }
        }
        assert!(w.whole(ship), "not repaired");
        assert_eq!(w.sim.production.rally_for_test(yard).is_none(), always);
    }
}

/// The view lists the systems a yard mends while the ship is at its berth, whatever `CraftCanRepair` says of the crew,
/// and not on the way there.
#[test]
fn the_view_lists_the_systems_a_yard_mends() {
    let mut w = world(db(|u| if u.odf == "fx_cruiser" { u.repair.system_times[0] = Some(Fixed::from_int(500)) }), 600);
    let ship = w.ship;
    w.damage(ship);
    w.sim.switches.edit(ship, |s| s.no_repair = true);
    assert!(!rejected(&w.order(vec![ship], None)));
    let shown = |w: &W| w.sim.view().attrs.mending_systems.clone();
    assert!(shown(&w).is_empty(), "on its way");
    w.sim.units.get_mut(ship).unwrap().pos = v(0, 20);
    for _ in 0..3 * TICK_HZ {
        w.sim.step(&[]);
        if !shown(&w).is_empty() {
            break;
        }
    }
    assert_eq!(shown(&w), [(ship, 1)], "at the berth");
    // The yard's step, which also runs the repair sparks' timer.
    assert_eq!(w.sim.view().attrs.service_pace, [(ship, Fixed::from_int(100))]);
}
