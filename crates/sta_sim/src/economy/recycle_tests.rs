//! SIM-45: decommissioning.

use std::sync::Arc;

use sta_content::{ContentDb, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// `fx_cruiser` costs 600 dilithium, 300 metal and 50 biomatter and takes 300 ticks to build;
/// `fx_yard` takes decommissioned ships (`patch` adjusts any unit).
fn db(patch: impl Fn(&mut UnitDef)) -> Arc<ContentDb> {
    db_profile(Profile::Native, patch)
}

fn db_profile(profile: Profile, patch: impl Fn(&mut UnitDef)) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let features = if profile == fake.profile() { fake.features().clone() } else { profile.features() };
    let mut b = ContentDb::builder().profile(profile).features(features);
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        match u.odf.as_str() {
            "fx_cruiser" => {
                u.build.cost = vec![Fixed::from_int(600), Fixed::ZERO, Fixed::from_int(300), Fixed::from_int(50)];
                u.build.ticks = 300;
            }
            "fx_yard" => u.repair.decommission_facility = Some(true),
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

fn world(d: Arc<ContentDb>, gap: i32) -> W {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 4, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&d), players: vec![seat(1), seat(2)], options: GameOptions::default() });
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let yard = sim.spawn_def(d.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), ahead).unwrap();
    let ship = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, gap), ahead).unwrap();
    W { sim, yard, ship }
}

impl W {
    fn order(&mut self, units: Vec<EntityId>, yard: Option<EntityId>) -> Vec<SimEvent> {
        let c = Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(Order::Decommission { units, yard }) };
        self.sim.step(&[c]).events
    }
    fn stock(&self, slot: usize) -> Fixed {
        self.sim.economy.stock_of(PlayerId(1)).get(slot).copied().unwrap_or(Fixed::ZERO)
    }
    fn run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.sim.step(&[]);
        }
    }
}

fn rejected(ev: &[SimEvent]) -> bool {
    ev.iter().any(|e| matches!(e, SimEvent::Rejected { seq: 9, .. }))
}

fn near(a: Fixed, b: f64) -> bool {
    (a.to_f32() as f64 - b).abs() < 1.0
}

#[test]
fn in_place_it_takes_the_deconstruct_share_of_build_time_and_returns_the_race_fraction() {
    let d = db(|u| if u.odf == "fx_cruiser" { u.repair.recycles_in_place = Some(true) });
    let mut w = world(d, 600);
    let (ship, before) = (w.ship, [w.stock(0), w.stock(2), w.stock(3)]);
    assert!(!rejected(&w.order(vec![ship], None)));
    // 300 build ticks x 0.67 (no header: stock A2's): 0.67 in fixed point is a hair less, so 200 whole ticks.
    w.run(195);
    assert!(w.sim.unit(ship).is_some(), "still recycling");
    let row = w.sim.recycle_view()[0];
    assert_eq!((row.unit, row.ticks), (ship, 200));
    assert!((1..=7).contains(&row.left), "{row:?}");
    w.run(10);
    assert!(w.sim.unit(ship).is_none(), "gone after the recycle time");
    // The race sets no fraction: the engine's 0.8; biomatter has no header fraction: 0.
    assert!(near(w.stock(0) - before[0], 480.0), "{:?}", w.stock(0) - before[0]);
    assert!(near(w.stock(2) - before[1], 240.0));
    assert!(near(w.stock(3) - before[2], 0.0));
}

#[test]
fn at_a_yard_it_flies_there_and_returns_the_yards_fraction() {
    let d = db(|u| if u.odf == "fx_yard" { u.repair.dilithium_recycling = Some(Fixed::from_bits(1 << 31)) });
    let mut w = world(d, 900);
    let (ship, yard) = (w.ship, w.yard);
    let before = (w.stock(0), w.stock(2));
    assert!(!rejected(&w.order(vec![ship], None)), "the sim picks the yard");
    assert_eq!(w.sim.recycles.job_of(ship).and_then(|j| j.yard), Some(yard));
    w.run(2);
    assert!(w.sim.recycles.job_of(ship).is_some_and(|j| j.left.is_none()), "travelling first");
    assert!(w.sim.recycle_view().is_empty(), "nothing comes apart on the way");
    assert!(w.sim.view().recycled_at_yard.is_empty(), "the yard has not started");
    while w.sim.recycles.job_of(ship).is_some_and(|j| j.left.is_none()) {
        w.run(1);
    }
    assert_eq!(w.sim.view().recycled_at_yard, [ship]);
    w.run(60 * 30);
    assert!(w.sim.view().recycled_at_yard.is_empty());
    assert!(w.sim.unit(ship).is_none(), "docked and recycled");
    assert!(near(w.stock(0) - before.0, 300.0), "the yard's 0.5 of 600: {:?}", w.stock(0) - before.0);
    assert!(near(w.stock(2) - before.1, 240.0), "metal: the race's 0.8");
}

#[test]
fn without_a_yard_banned_or_not_ones_own_it_is_refused() {
    let d = db(|u| if u.odf == "fx_yard" { u.repair.decommission_facility = None });
    let mut w = world(d, 600);
    assert!(rejected(&w.order(vec![w.ship], None)), "no decommission facility");
    let mut w = world(db(|_| {}), 600);
    let ship = w.ship;
    let ban = Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::Decommissionable(ship, false)) };
    w.sim.step(&[ban]);
    assert!(rejected(&w.order(vec![ship], None)), "a script forbade it");
    let mut w = world(db(|_| {}), 600);
    let d = w.sim.content.clone().unwrap();
    let foe = w.sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(2), v(300, 300), (Fixed::ZERO, Fixed::ONE)).unwrap();
    assert!(rejected(&w.order(vec![foe], None)), "not ours");
}

/// A yard still being built recycles nothing (as before), and neither does one that is being recycled itself; no
/// ship is sent to that one for repair by its own choice either. Before: a ship flew to a yard that was gone when it
/// arrived.
#[test]
fn a_yard_under_construction_or_being_recycled_takes_no_ship() {
    let d = db(|u| if u.odf == "fx_yard" { u.repair.repair_facility = Some(true) });
    let mut w = world(Arc::clone(&d), 600);
    let (ship, yard) = (w.ship, w.yard);
    w.sim.units.get_mut(yard).unwrap().progress = Some(Fixed::ONE / Fixed::from_int(2));
    assert!(rejected(&w.order(vec![ship], None)), "a building site");
    assert!(rejected(&w.order(vec![ship], Some(yard))), "named or not");

    let mut w = world(d, 600);
    let (ship, yard) = (w.ship, w.yard);
    assert!(!rejected(&w.order(vec![yard], None)), "the yard is recycled where it stands");
    assert!(w.sim.recycles.job_of(yard).is_some());
    assert!(rejected(&w.order(vec![ship], None)), "a yard being recycled");
    let hull = w.sim.units.get_mut(ship).unwrap();
    hull.hull[0] = hull.hull[1] / Fixed::from_int(2);
    let repair = Command { player: PlayerId(1), seq: 2, kind: CommandKind::Order(Order::Repair { units: vec![ship], yard: None }) };
    w.sim.step(&[repair]);
    assert_eq!(w.sim.repairs().yard_of(ship), None, "nor chosen for a repair");
}

/// #1445: a script may forbid decommissioning a station as well as a ship (the engine's stations
/// are crafts and carry the same flag); the edit is taken and the station's own order is refused.
#[test]
fn a_script_ban_on_a_station_is_taken_and_refuses_its_decommission() {
    let mut w = world(db(|_| {}), 600);
    let yard = w.yard;
    assert!(w.sim.apply_edit(PlayerId::SCRIPT, &Edit::Decommissionable(yard, false)), "a station takes the switch");
    assert!(w.sim.switches(yard).is_some_and(|s| s.no_decommission));
    assert!(rejected(&w.order(vec![yard], None)), "a script forbade it");
    assert!(w.sim.apply_edit(PlayerId::SCRIPT, &Edit::Decommissionable(yard, true)));
    assert!(!rejected(&w.order(vec![yard], None)), "allowed again");
}

/// #1433: the end of a decommission is no death (no `Destroyed`); a unit destroyed while its order runs
/// leaves `Decommissioned`, so the client throws no hull pieces; after the order is stopped it explodes.
#[test]
fn a_unit_destroyed_while_decommissioning_leaves_decommissioned_and_the_end_sends_no_destroyed() {
    let d = db(|u| if u.odf == "fx_cruiser" { u.repair.recycles_in_place = Some(true) });
    let causes = |events: &[SimEvent], id: EntityId| -> Vec<crate::Removal> {
        events.iter().filter_map(|e| match e { SimEvent::Destroyed { id: gone, cause, .. } if *gone == id => Some(*cause), _ => None }).collect()
    };
    let mut w = world(d.clone(), 600);
    let ship = w.ship;
    assert!(!rejected(&w.order(vec![ship], None)));
    let mut seen = Vec::new();
    for _ in 0..300 {
        seen.extend(causes(&w.sim.step(&[]).events, ship));
    }
    assert!(w.sim.unit(ship).is_none() && seen.is_empty(), "recycled without a Destroyed: {seen:?}");

    let mut w = world(d.clone(), 600);
    let ship = w.ship;
    assert!(!rejected(&w.order(vec![ship], None)));
    w.run(20);
    let kill = Command { player: PlayerId::SCRIPT, seq: 3, kind: CommandKind::Edit(Edit::Kill(ship)) };
    assert_eq!(causes(&w.sim.step(&[kill]).events, ship), [crate::Removal::Decommissioned]);

    let mut w = world(d, 600);
    let ship = w.ship;
    assert!(!rejected(&w.order(vec![ship], None)));
    let stop = Command { player: PlayerId(1), seq: 2, kind: CommandKind::Order(Order::Stop { units: vec![ship] }) };
    w.sim.step(&[stop]);
    let kill = Command { player: PlayerId::SCRIPT, seq: 3, kind: CommandKind::Edit(Edit::Kill(ship)) };
    assert_eq!(causes(&w.sim.step(&[kill]).events, ship), [crate::Removal::Exploded]);
}

#[test]
fn another_order_stops_it_and_nothing_is_returned() {
    let d = db(|u| if u.odf == "fx_cruiser" { u.repair.recycles_in_place = Some(true) });
    let mut w = world(d, 600);
    let ship = w.ship;
    let before = w.stock(0);
    assert!(!rejected(&w.order(vec![ship], None)));
    w.run(50);
    let stop = Command { player: PlayerId(1), seq: 2, kind: CommandKind::Order(Order::Stop { units: vec![ship] }) };
    w.sim.step(&[stop]);
    assert!(w.sim.recycles.job_of(ship).is_none());
    w.run(300);
    assert!(w.sim.unit(ship).is_some());
    assert_eq!(w.stock(0), before);
}

/// A ship being recycled that a yard takes for repair is repaired, not recycled, by a priority repair as by a plain
/// one. Before: the priority order left the recycling running beside the yard trip.
#[test]
fn a_priority_repair_stops_it_too() {
    let d = db(|u| match u.odf.as_str() {
        "fx_cruiser" => u.repair.recycles_in_place = Some(true),
        "fx_yard" => u.repair.repair_facility = Some(true),
        _ => {}
    });
    let mut w = world(d, 600);
    let (ship, yard) = (w.ship, w.yard);
    let hull = w.sim.units.get_mut(ship).unwrap();
    hull.hull[0] = hull.hull[1] / Fixed::from_int(2);
    assert!(!rejected(&w.order(vec![ship], None)));
    w.run(50);
    assert!(w.sim.recycles.job_of(ship).is_some());
    let repair = Command { player: PlayerId(1), seq: 2, kind: CommandKind::Order(Order::PriorityRepair { units: vec![ship], yard: None }) };
    w.sim.step(&[repair]);
    assert_eq!(w.sim.repairs().yard_of(ship), Some(yard), "the yard takes it");
    assert!(w.sim.recycles.job_of(ship).is_none(), "and the recycling is over");
}

#[test]
fn a_snapshot_mid_recycle_continues_alike_and_bad_records_are_refused() {
    let d = db(|u| if u.odf == "fx_cruiser" { u.repair.recycles_in_place = Some(true) });
    let mut w = world(d, 600);
    assert!(!rejected(&w.order(vec![w.ship], None)));
    w.run(40);
    assert!(!w.sim.flies_a_move(w.ship), "recycling aims it");
    let bytes = w.sim.snapshot();
    let mut copy = Sim::from_snapshot(&bytes, w.sim.content.clone()).unwrap();
    assert_eq!(copy.recycles, w.sim.recycles);
    for _ in 0..300 {
        w.sim.step(&[]);
        copy.step(&[]);
    }
    assert_eq!(copy.digest(), w.sim.digest());
    use super::recycle::{Job, Recycles, RecyclesRec};
    let ok = |jobs: Vec<(EntityId, Job)>| Recycles::from_rec(RecyclesRec { version: 1, jobs }, |id| id.0 < 10).is_some();
    let j = |yard: Option<u32>| Job { yard: yard.map(EntityId), left: None };
    assert!(ok(vec![(EntityId(1), j(Some(2))), (EntityId(3), j(None))]));
    assert!(!ok(vec![(EntityId(1), j(None)), (EntityId(1), j(None))]), "twice");
    assert!(!ok(vec![(EntityId(1), j(Some(1)))]), "its own yard");
    assert!(!ok(vec![(EntityId(1), j(Some(20)))]), "unknown yard");
}

#[test]
fn fo_recycle_amounts_and_time_replace_the_fractions_and_build_share() {
    let d = db(|u| {
        if u.odf == "fx_cruiser" {
            u.repair.recycles_in_place = Some(true);
            u.repair.recycle_amounts = Some([Fixed::from_int(273), Fixed::from_int(100), Fixed::ZERO, Fixed::from_int(9)]);
            u.repair.recycle_time = Some(Fixed::from_int(2));
        }
    });
    let mut w = world(d, 600);
    let ship = w.ship;
    let before: Vec<Fixed> = (0..4).map(|s| w.stock(s)).collect();
    assert!(!rejected(&w.order(vec![ship], None)));
    // recycleTime 2 s = 60 ticks, not 300 x 0.67.
    w.run(58);
    assert!(w.sim.unit(ship).is_some());
    w.run(4);
    assert!(w.sim.unit(ship).is_none());
    let got: Vec<f64> = (0..4).map(|s| (w.stock(s) - before[s]).to_f32() as f64).collect();
    assert!(near(w.stock(0) - before[0], 273.0) && near(w.stock(1) - before[1], 100.0) && near(w.stock(2) - before[2], 0.0) && near(w.stock(3) - before[3], 9.0), "{got:?}");
}

fn boarded_yard(profile: Profile) -> (W, EntityId) {
    boarded(profile, |w| w.yard, v(0, 100))
}

/// The shield of `pick`'s unit is down so the authored transport launches a real party from a carrier at `from`;
/// default content gives it a 30-tick flight. Both seats have different teams.
fn boarded(profile: Profile, pick: fn(&W) -> EntityId, from: Vec3) -> (W, EntityId) {
    let d = db_profile(profile, |u| if matches!(u.odf.as_str(), "fx_yard" | "fx_cruiser") { u.shields.recharge = Fixed::ZERO });
    let mut w = world(Arc::clone(&d), 600);
    let target = pick(&w);
    let carrier = w.sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(2), from, (Fixed::ZERO, Fixed::ONE)).unwrap();
    w.sim.units.get_mut(target).unwrap().shields.now = [Fixed::ZERO; 4];
    let transport = Command { player: PlayerId(2), seq: 1, kind: CommandKind::Order(Order::Transport { units: vec![carrier], target, attack: false }) };
    let events = w.sim.step(&[transport]).events;
    assert!(!events.iter().any(|e| matches!(e, SimEvent::Rejected { seq: 1, .. })));
    assert_eq!(w.sim.transports().incoming(target), 1, "a party launched on the order tick");
    let stop = Command { player: PlayerId(2), seq: 2, kind: CommandKind::Order(Order::Stop { units: vec![carrier] }) };
    w.sim.step(&[stop]);
    assert_eq!(w.sim.transports().incoming(target), 1, "stopping the carrier keeps its launched party");
    (w, carrier)
}

#[test]
fn fo4_station_with_hostile_party_in_flight_refuses_decommission_until_arrival() {
    let (mut w, carrier) = boarded_yard(Profile::Fo4);
    let yard = w.yard;
    assert!(w.sim.unit(carrier).is_some());
    assert!(rejected(&w.order(vec![yard], None)));
    assert!(w.sim.recycles.job_of(yard).is_none(), "refusal creates no recycle job");
    w.run(30);
    assert_eq!(w.sim.transports().incoming(yard), 0);
    assert_eq!(w.sim.unit(yard).unwrap().owner, PlayerId(1), "the strong station survives boarding");
    assert!(!rejected(&w.order(vec![yard], None)), "normal decommission follows arrival");
    assert!(w.sim.recycles.job_of(yard).is_some());
}

#[test]
fn a_ship_with_a_hostile_party_in_flight_refuses_decommission_in_roots_only() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut w, _) = boarded(profile, |w| w.ship, v(0, 700));
        let (ship, yard) = (w.ship, w.yard);
        let refused = profile == Profile::Fo4;
        assert_eq!(rejected(&w.order(vec![ship], Some(yard))), refused, "{profile:?}");
        assert_eq!(w.sim.recycles.job_of(ship).is_none(), refused, "{profile:?}");
    }
}

#[test]
fn classic_station_with_hostile_party_in_flight_still_decommissions() {
    let (mut w, _) = boarded_yard(Profile::Sta2Classic);
    let yard = w.yard;
    assert!(!rejected(&w.order(vec![yard], None)));
    assert!(w.sim.recycles.job_of(yard).is_some());
}

#[test]
fn fo4_transport_order_blocked_by_shields_does_not_block_station_decommission() {
    let d = db_profile(Profile::Fo4, |_| {});
    let mut w = world(Arc::clone(&d), 600);
    let carrier = w.sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 100), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let transport = Command { player: PlayerId(2), seq: 1, kind: CommandKind::Order(Order::Transport { units: vec![carrier], target: w.yard, attack: false }) };
    let events = w.sim.step(&[transport]).events;
    assert!(!events.iter().any(|e| matches!(e, SimEvent::Rejected { seq: 1, .. })), "the order passed admission");
    assert_eq!(w.sim.transports().incoming(w.yard), 0, "shields prevented a pulse");
    let yard = w.yard;
    assert!(!rejected(&w.order(vec![yard], None)));
    assert!(w.sim.recycles.job_of(yard).is_some());
}

#[test]
fn fractional_refunds_exclude_disabled_resources_even_with_a_positive_balance() {
    for profile in [Profile::FleetOps4, Profile::Fo4] {
        for disabled in [true, false] {
            for balance in [Fixed::ZERO, Fixed::from_int(47)] {
                let d = db_profile(profile, |u| {
                    if u.odf == "fx_cruiser" {
                        u.repair.recycles_in_place = Some(true);
                    }
                });
                // Restore reconstructs seat rules from the race in the content database.
                let rule = sta_content::SeatRaceRule {
                    unused: [false, false, disabled, false],
                    ..Default::default()
                };
                let rules =
                    sta_content::Rules::default().with_seat_races(vec![("fx".into(), rule)]);
                let mut w = world(Arc::new(Arc::unwrap_or_clone(d).with_rules(rules)), 200);
                w.sim
                    .economy
                    .set_stock(PlayerId(1), [balance; super::RESOURCES]);
                let cost = w
                    .sim
                    .economy
                    .scaled_cost(PlayerId(1), &[Fixed::from_int(300); super::RESOURCES]);
                assert_eq!(
                    cost[2],
                    if disabled {
                        Fixed::ZERO
                    } else {
                        Fixed::from_int(300)
                    }
                );
                assert_eq!(w.stock(2), balance);
                assert!(!rejected(&w.order(vec![w.ship], None)));
                w.run(40);
                let mut copy =
                    Sim::from_snapshot(&w.sim.snapshot(), w.sim.content.clone()).unwrap();
                for _ in 0..200 {
                    w.sim.step(&[]);
                    copy.step(&[]);
                }
                assert_eq!(w.sim.digest(), copy.digest());
                assert!(w.sim.unit(w.ship).is_none());
                assert!(near(w.stock(0) - balance, 480.0));
                let delta = w.stock(2) - balance;
                if disabled {
                    assert_eq!(delta, Fixed::ZERO, "{profile:?} {balance:?}");
                } else {
                    assert!(near(delta, 240.0), "{profile:?} {balance:?}");
                }
            }
        }
    }
}

fn recycling_db(disabled: bool, explicit: bool) -> Arc<ContentDb> {
    let d = db_profile(Profile::Fo4, |u| match u.odf.as_str() {
        "fx_yard" => u.repair.metal_recycling = Some(Fixed::ZERO),
        "fx_station" => {
            u.repair.decommission_facility = Some(true);
            u.repair.metal_recycling = Some(Fixed::ONE);
        }
        "fx_cruiser" if explicit => {
            u.repair.recycles_in_place = Some(true);
            u.repair.recycle_amounts =
                Some([Fixed::ZERO, Fixed::ZERO, Fixed::from_int(17), Fixed::ZERO]);
        }
        _ => {}
    });
    let rule = sta_content::SeatRaceRule {
        unused: [false, false, disabled, false],
        ..Default::default()
    };
    let rules = sta_content::Rules::default().with_seat_races(vec![("fx".into(), rule)]);
    Arc::new(Arc::unwrap_or_clone(d).with_rules(rules))
}

#[test]
fn a_higher_metal_fraction_only_outweighs_distance_for_a_seat_that_pays_metal() {
    for disabled in [false, true] {
        let d = recycling_db(disabled, false);
        let mut w = world(d.clone(), 600);
        let far = w
            .sim
            .spawn_def(
                d.key("fx_station").unwrap(),
                PlayerId(1),
                v(0, 1600),
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        assert!(!rejected(&w.order(vec![w.ship], None)));
        assert_eq!(
            w.sim.recycles.job_of(w.ship).unwrap().yard,
            Some(if disabled { w.yard } else { far })
        );
    }
}

#[test]
fn explicit_recycle_amount_is_independent_of_disabled_cost() {
    let mut w = world(recycling_db(true, true), 600);
    let before = w.stock(2);
    assert!(!rejected(&w.order(vec![w.ship], None)));
    w.run(240);
    assert_eq!(w.stock(2) - before, Fixed::from_int(17));
}

#[test]
fn restoring_an_earlier_fractional_refund_keeps_its_original_cost_basis() {
    let d = recycling_db(true, false);
    let entries = d
        .older_entries()
        .filter(|e| e.key != "content:scaled-recycle-cost")
        .collect();
    let hash = sta_content::ContentDigest::from_entries(entries).hash64();
    assert_ne!(hash, d.hash());
    let old = d.with_legacy_feature_rules(hash).unwrap();
    let mut w = world(Arc::new(old), 600);
    let before = w.stock(2);
    let far = w
        .sim
        .spawn_def(
            d.key("fx_station").unwrap(),
            PlayerId(1),
            v(0, 1600),
            (Fixed::ZERO, Fixed::ONE),
        )
        .unwrap();
    assert!(!rejected(&w.order(vec![w.ship], None)));
    assert_eq!(w.sim.recycles.job_of(w.ship).unwrap().yard, Some(far));
    w.run(35);
    let mut resumed = Sim::from_snapshot(&w.sim.snapshot(), Some(d)).unwrap();
    for _ in 0..1800 {
        w.sim.step(&[]);
        resumed.step(&[]);
    }
    assert_eq!(w.sim.digest(), resumed.digest());
    assert_eq!(w.stock(2) - before, Fixed::from_int(300));
}

/// A decommission never reaches the hooks' destroy routine: it returns the recycle share and the
/// owner pays no `destroyed*Cost` (read from the hooks, static).
#[test]
fn a_decommission_charges_no_destroyed_cost() {
    let gained = |cost: Option<sta_content::DestroyedCost>| {
        let d = db_profile(Profile::Fo4, move |u| if u.odf == "fx_cruiser" {
            u.repair.recycles_in_place = Some(true);
            u.destroyed_cost = cost;
        });
        let mut w = world(d, 600);
        let (ship, before) = (w.ship, w.stock(0));
        assert!(!rejected(&w.order(vec![ship], None)));
        w.run(60 * 30);
        assert!(w.sim.unit(ship).is_none(), "recycled");
        w.stock(0) - before
    };
    let cost = sta_content::DestroyedCost { resources: [Fixed::from_int(200), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO], crew: Fixed::ZERO };
    assert_eq!(gained(Some(cost)), gained(None));
}

/// Ticks an in-place recycle of `fx_cruiser` (300 build ticks) takes in a match of `profile` with
/// the build-time modifier at `percent`.
fn recycle_ticks(profile: Profile, percent: u16, patch: impl Fn(&mut UnitDef)) -> u32 {
    let d = db_profile(profile, |u| {
        if u.odf == "fx_cruiser" {
            u.repair.recycles_in_place = Some(true);
            patch(u);
        }
    });
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let options = GameOptions { build_time_percent: percent, ..GameOptions::default() };
    let mut sim = Sim::from_setup(&GameSetup { seed: 4, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&d), players: vec![seat(1), seat(2)], options });
    let ship = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let c = Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(Order::Decommission { units: vec![ship], yard: None }) };
    assert!(!rejected(&sim.step(&[c]).events));
    (1..2000).find(|_| {
        sim.step(&[]);
        sim.unit(ship).is_none()
    }).expect("the recycle ends")
}

/// Stock Armada II recycles for a share of the scaled build time: a ship or evolve item recycles
/// in half the time at 50 %; anything else does not change.
#[test]
fn stock_recycle_takes_its_share_of_the_scaled_build_time() {
    let ship = |u: &mut UnitDef| u.build.setup_scale = sta_content::build_time::SetupScale { build: true, recycle: true };
    let full = recycle_ticks(Profile::Sta2Classic, 100, ship);
    let half = recycle_ticks(Profile::Sta2Classic, 50, ship);
    assert!(full.abs_diff(2 * half) <= 2, "{full} vs {half}");
    assert_eq!(recycle_ticks(Profile::Sta2Classic, 50, |_| {}), full, "not a ship or evolve item");
    assert_eq!(recycle_ticks(Profile::Sta1Classic, 50, ship), recycle_ticks(Profile::Sta1Classic, 100, ship), "Armada I has no modifier");
}

/// The hooks scale their recycle time (`recycleTime` here) by their own class test: ship or trade
/// station, not evolve.
#[test]
fn hook_recycle_scales_ships_and_trade_stations_not_evolve_items() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let scaled = |build, recycle| move |u: &mut UnitDef| {
            u.repair.recycle_time = Some(Fixed::from_int(2));
            u.build.setup_scale = sta_content::build_time::SetupScale { build, recycle };
        };
        let full = recycle_ticks(profile, 100, scaled(true, true));
        assert!(full.abs_diff(60) <= 2, "{profile:?}: recycleTime 2 s, {full}");
        let half = recycle_ticks(profile, 50, scaled(true, true));
        assert!(half.abs_diff(30) <= 2, "{profile:?}: {half}");
        assert_eq!(recycle_ticks(profile, 50, scaled(true, false)), full, "{profile:?}: an evolve item is not scaled");
        assert!(recycle_ticks(profile, 50, scaled(false, true)).abs_diff(30) <= 2, "{profile:?}: a trade station is");
    }
}

/// A world whose seat 1 is a human or a computer seat of the hard level, with an invented hard cost
/// factor of 0.3 and the unit cost option at `unit_percent`; the cruiser recycles in place and
/// returns `amounts` where given.
fn cost_factor_world(profile: Profile, computer: bool, unit_percent: u16, amounts: Option<[Fixed; 4]>) -> W {
    let d = db_profile(profile, |u| {
        if u.odf == "fx_cruiser" {
            u.repair.recycles_in_place = Some(true);
            u.repair.recycle_amounts = amounts;
        }
    });
    let (rules, warnings) = sta_content::Rules::from_header("float HARD_AI_COST_HANDICAP = 0.3;\n");
    assert!(warnings.is_empty(), "{warnings:?}");
    let d = Arc::new((*d).clone().with_rules(rules));
    let control = if computer { Control::Ai(crate::ai_handicap::SKIRMISH_HARD.into()) } else { Control::Idle };
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let mut sim = Sim::from_setup(&GameSetup { seed: 4, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&d), players: vec![seat(1, control), seat(2, Control::Idle)], options: GameOptions { unit_cost_percent: unit_percent, ..GameOptions::default() } });
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let yard = sim.spawn_def(d.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), ahead).unwrap();
    let ship = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), ahead).unwrap();
    W { sim, yard, ship }
}

/// What recycling the ship of `w` adds to seat 1's stock, per resource id.
fn refund(mut w: W) -> [f32; 4] {
    let ship = w.ship;
    let before: Vec<Fixed> = (0..4).map(|s| w.stock(s)).collect();
    assert!(!rejected(&w.order(vec![ship], None)));
    w.run(260);
    assert!(w.sim.unit(ship).is_none(), "recycled");
    std::array::from_fn(|s| (w.stock(s) - before[s]).to_f32())
}

/// The fractions are paid of what the owner pays for a build: 0.8 of 600 dilithium and 300 metal
/// under the unit cost option and a computer seat's handicap. The Fleet Operations 3
/// hook has no fractions: a unit without amounts of its own returns no resources.
#[test]
fn a_fractional_refund_is_a_share_of_the_price_the_owner_pays() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (computer, percent, factor) in [(false, 100, 1.0), (false, 50, 0.5), (false, 150, 1.5), (true, 100, 0.3), (true, 50, 0.15)] {
            let factor = if profile == Profile::Fo3 { 0.0 } else { factor };
            let got = refund(cost_factor_world(profile, computer, percent, None));
            // A truncated cost is up to one whole unit below the exact product.
            assert!((got[0] - 480.0 * factor).abs() < 1.0 && (got[2] - 240.0 * factor).abs() < 1.0, "{profile:?} computer {computer} {percent}: {got:?}");
        }
    }
}

/// The three hooks scale a unit's own recycle amounts by the same factor, without truncating.
#[test]
fn the_hooks_recycle_amounts_take_the_owners_cost_factor() {
    let amounts = [273, 101, 0, 9].map(Fixed::from_int);
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (computer, percent, factor) in [(false, 100, 1.0), (false, 50, 0.5), (false, 150, 1.5), (true, 100, 0.3), (true, 50, 0.15)] {
            let got = refund(cost_factor_world(profile, computer, percent, Some(amounts)));
            for (got, listed) in got.iter().zip([273.0, 101.0, 0.0, 9.0]) {
                assert!((got - listed * factor).abs() < 0.01, "{profile:?} computer {computer} {percent}: {got} of {listed}");
            }
        }
    }
}

/// The yard's own fraction weighs what the owner pays: when everything is free, the nearer yard wins
/// over the one that pays metal back.
#[test]
fn the_yard_choice_weighs_the_price_the_owner_pays() {
    for (unit, takes_far) in [(None, true), (Some(0.0f32), false)] {
        let d = recycling_db(false, false);
        let mut w = world(d.clone(), 600);
        w.sim.economy.set_unit_cost(unit.map(f32::to_bits));
        let far = w.sim.spawn_def(d.key("fx_station").unwrap(), PlayerId(1), v(0, 1600), (Fixed::ZERO, Fixed::ONE)).unwrap();
        assert!(!rejected(&w.order(vec![w.ship], None)));
        assert_eq!(w.sim.recycles.job_of(w.ship).unwrap().yard, Some(if takes_far { far } else { w.yard }), "{unit:?}");
    }
}

#[test]
fn a_stock_computer_seat_is_refunded_a_share_of_its_handicapped_truncated_cost() {
    for (computer, dilithium, metal) in [(true, 144.0, 72.0), (false, 480.0, 240.0)] {
        let mut w = cost_factor_world(Profile::Sta2Classic, computer, 100, None);
        let (ship, before) = (w.ship, [w.stock(0), w.stock(2)]);
        assert!(!rejected(&w.order(vec![ship], None)));
        w.run(260);
        assert!(w.sim.unit(ship).is_none());
        // 600 x 0.3 = 180 and 300 x 0.3 = 90, each times the engine's 0.8 fraction.
        assert!(near(w.stock(0) - before[0], dilithium), "{computer}: {:?}", w.stock(0) - before[0]);
        assert!(near(w.stock(2) - before[1], metal), "{computer}: {:?}", w.stock(2) - before[1]);
    }
}

/// Ticks an in-place recycle of `fx_cruiser` takes for seat 1 run by `control`, in a match of
/// `profile` whose invented header gives the hard level a speed factor of 0.5 and whose build-time
/// modifier is `percent`.
fn recycle_ticks_for(profile: Profile, control: Control, percent: u16, patch: impl Fn(&mut UnitDef)) -> u32 {
    let d = db_profile(profile, |u| {
        if u.odf == "fx_cruiser" {
            u.repair.recycles_in_place = Some(true);
            patch(u);
        }
    });
    let (rules, warnings) = sta_content::Rules::from_header("float HARD_AI_SPEED_HANDICAP = 0.5;\n");
    assert!(warnings.is_empty(), "{warnings:?}");
    let d = Arc::new((*d).clone().with_rules(rules));
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let options = GameOptions { build_time_percent: percent, ..GameOptions::default() };
    let mut sim = Sim::from_setup(&GameSetup { seed: 4, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&d), players: vec![seat(1, control), seat(2, Control::Idle)], options });
    let ship = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let c = Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(Order::Decommission { units: vec![ship], yard: None }) };
    assert!(!rejected(&sim.step(&[c]).events));
    (1..2000).find(|_| {
        sim.step(&[]);
        sim.unit(ship).is_none()
    }).expect("the recycle ends")
}

/// The hooks multiply the recycle duration by the owner's computer factor, `recycleTime` or the
/// build-time share alike, before the setup modifier, for any class; a human seat's is unchanged.
#[test]
fn hook_recycle_takes_the_owners_computer_factor() {
    let hard = || Control::Ai(crate::ai_handicap::SKIRMISH_HARD.into());
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let timed = |u: &mut UnitDef| u.repair.recycle_time = Some(Fixed::from_int(10));
        assert!(recycle_ticks_for(profile, Control::Human, 100, timed).abs_diff(300) <= 2, "{profile:?}: human");
        assert!(recycle_ticks_for(profile, hard(), 100, timed).abs_diff(150) <= 2, "{profile:?}: hard computer");
        // Without `recycleTime`: the same factor on the build-time share.
        let human = recycle_ticks_for(profile, Control::Human, 100, |_| {});
        let computer = recycle_ticks_for(profile, hard(), 100, |_| {});
        assert!(human.abs_diff(2 * computer) <= 2, "{profile:?}: {human} vs {computer}");
        // The setup modifier follows the computer factor where the class takes it; a class the
        // modifier skips is still scaled by the computer factor.
        let ship = |u: &mut UnitDef| {
            timed(u);
            u.build.setup_scale = sta_content::build_time::SetupScale { build: true, recycle: true };
        };
        assert!(recycle_ticks_for(profile, hard(), 50, ship).abs_diff(75) <= 2, "{profile:?}: both factors");
        let station = |u: &mut UnitDef| {
            timed(u);
            u.build.setup_scale = sta_content::build_time::SetupScale { build: false, recycle: false };
        };
        assert!(recycle_ticks_for(profile, hard(), 50, station).abs_diff(150) <= 2, "{profile:?}: computer factor only");
    }
}

/// The unit places round a yard a test sends its ship from.
const SIDES: [(i32, i32); 8] = [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)];

/// Armada II family: a yard whose shield outline lies off its origin, its class radius (the longest half axis) above and
/// below the hull circle, takes a ship from every side, a nimble one and one that turns so slowly that steering ends its
/// approach far outside the gap.
#[test]
fn a_yard_with_an_offset_outline_takes_a_ship_from_every_side() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (hull, axes) in [(260, [90.0, 60.0, 200.0]), (120, [90.0, 60.0, 200.0])] {
            for turn in [2.0, 0.15] {
                let d = db_profile(profile, |u| match u.odf.as_str() {
                    "fx_yard" => {
                        (u.radius, u.build_radius) = (Fixed::from_int(hull), Fixed::from_int(200));
                        u.shield_geometry = Some(sta_content::def::ShieldGeometry {
                            centre: Vec3 { x: Fixed::from_int(40), y: Fixed::ZERO, z: Fixed::from_int(-60) },
                            axes: Vec3::from_f32(axes),
                        });
                    }
                    "fx_cruiser" => {
                        (u.radius, u.build_radius) = (Fixed::from_int(60), Fixed::from_int(45));
                        u.movement = sta_content::MoveStats::from_f32(100.0, 1.0, turn, 1.0, 0.2);
                    }
                    _ => {}
                });
                for (x, z) in SIDES {
                    let mut w = world(Arc::clone(&d), 1200);
                    w.sim.units.get_mut(w.ship).unwrap().pos = v(1200 * x, 1200 * z);
                    let yard = w.yard;
                    assert!(!rejected(&w.order(vec![w.ship], Some(yard))));
                    let taken = (0..90 * sta_core::TICK_HZ).any(|_| {
                        w.sim.step(&[]);
                        w.sim.unit(w.ship).is_none()
                    });
                    assert!(taken, "{profile:?}, hull {hull}, turn {turn}, from ({x}, {z}): at {:?}", w.sim.unit(w.ship).map(|u| u.pos.to_f32()));
                }
            }
        }
    }
}

/// The gap to a station is measured from the middle of its outline, less both class radii.
#[test]
fn the_gap_to_a_station_is_measured_from_its_outlines_middle() {
    let d = db_profile(Profile::Sta2Classic, |u| match u.odf.as_str() {
        "fx_yard" => {
            (u.radius, u.build_radius) = (Fixed::from_int(260), Fixed::from_int(200));
            u.shield_geometry = Some(sta_content::def::ShieldGeometry {
                centre: Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(-60) }, axes: Vec3::from_f32([90.0, 60.0, 200.0]),
            });
        }
        "fx_cruiser" => (u.radius, u.build_radius) = (Fixed::from_int(60), Fixed::from_int(45)),
        _ => {}
    });
    for (z, gap) in [(1000, 1060 - 245), (-1000, 940 - 245)] {
        let w = world(Arc::clone(&d), z);
        let (ship, yard) = (w.sim.units.get(w.ship).unwrap(), w.sim.units.get(w.yard).unwrap());
        assert!((crate::avoid::surface_gap(&d, ship, yard) - Fixed::from_int(gap)).abs() < Fixed::from_f64(0.01), "{z}");
    }
}

/// A craft whose `tooCloseToTurn` is larger than its turning circle stops that far from the outline: it has arrived there.
#[test]
fn a_craft_that_stopped_short_of_a_long_station_has_reached_it() {
    let d = db_profile(Profile::Sta2Classic, |u| match u.odf.as_str() {
        "fx_yard" => {
            (u.radius, u.build_radius) = (Fixed::from_int(260), Fixed::from_int(60));
            u.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: Vec3::ZERO, axes: Vec3::from_f32([90.0, 60.0, 200.0]) });
        }
        "fx_cruiser" => {
            (u.radius, u.build_radius) = (Fixed::from_int(60), Fixed::from_int(45));
            u.movement = sta_content::MoveStats::from_f32(100.0, 1.0, 2.0, 1.0, 0.2);
            u.movement.too_close_to_turn = Fixed::from_int(110);
        }
        _ => {}
    });
    let mut w = world(Arc::clone(&d), 1200);
    // The outline, three quarters of the craft's radius and the margin steering keeps.
    let beside = 90 + 45 + 12;
    for (short, there) in [(0, true), (100, true), (130, false)] {
        w.sim.units.get_mut(w.ship).unwrap().pos = v(beside + short, 0);
        let (ship, yard) = (w.sim.units.get(w.ship).unwrap(), w.sim.units.get(w.yard).unwrap());
        assert_eq!(crate::avoid::has_reached_station(&d, ship, yard, super::recycle::DOCK_GAP), there, "{short} short");
    }
}

/// A ship already at a yard when the yard itself is ordered recycled keeps its place and goes on coming apart while
/// the yard stands. Before: its recycling ended without a word on the next tick, and it stood at the dock.
#[test]
fn a_ship_already_at_a_yard_goes_on_when_the_yard_is_recycled() {
    let mut w = world(db(|_| {}), 900);
    let (ship, yard) = (w.ship, w.yard);
    assert!(!rejected(&w.order(vec![ship], None)));
    while w.sim.recycles.job_of(ship).is_some_and(|j| j.left.is_none()) {
        w.run(1);
    }
    let left = w.sim.recycles.job_of(ship).and_then(|j| j.left).expect("docked and coming apart");
    assert!(!rejected(&w.order(vec![yard], None)), "the yard is recycled where it stands");
    w.run(2);
    assert!(w.sim.recycles.job_of(yard).is_some());
    let now = w.sim.recycles.job_of(ship).and_then(|j| j.left).expect("still at it");
    assert!(now < left, "{now} of {left} ticks left");
}

/// One order to a ship and the only yard: the yard is recycled, the ship stays, whichever of the two has the lower
/// id. Before: a ship with the lower id was sent to the yard that the same order took apart.
#[test]
fn a_yard_and_a_ship_of_one_order_do_not_depend_on_their_ids() {
    let d = db(|_| {});
    let mut w = world(Arc::clone(&d), 900);
    let (ship, first) = (w.ship, w.yard);
    assert!(w.sim.despawn(first, None));
    let yard = w.sim.spawn_def(d.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    assert!(ship < yard);
    assert!(!rejected(&w.order(vec![ship, yard], None)));
    assert!(w.sim.recycles.job_of(yard).is_some(), "the yard goes");
    assert!(w.sim.recycles.job_of(ship).is_none(), "the ship is not sent to it");
}
