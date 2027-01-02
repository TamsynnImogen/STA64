use std::sync::Arc;

use sta_content::{DefRef, MapDef, MoveStats, TradeGood, UnitDef};
use sta_core::TeamId;

use super::*;
use crate::WorldSource;
use crate::command::{Command, CommandKind, Edit, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};

const HOME: PlayerId = PlayerId(0);
const AWAY: PlayerId = PlayerId(1);

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn game() -> (Sim, Arc<ContentDb>, EntityId, EntityId) {
    game_with(sta_content::Profile::Native)
}

fn game_with(profile: sta_content::Profile) -> (Sim, Arc<ContentDb>, EntityId, EntityId) {
    game_of(profile, false)
}

/// `gated`: the content also has a wormhole gate class, `portal`.
fn game_of(profile: sta_content::Profile, gated: bool) -> (Sim, Arc<ContentDb>, EntityId, EntityId) {
    let mut station = UnitDef::new("market", "trading_station");
    station.hull = n(1000);
    station.build.list = vec![DefRef::new("merchant")];
    station.repair.recycle_exchange_rate = Some(n(2) / n(3));
    station.trade_station = Some(TradeStationDef {
        transfer_rate: n(50),
        profit_share: n(1) / n(4),
        goods: vec![TradeGood {
            key: "goods".into(),
            value: n(2),
        }],
    });
    let mut cargo = UnitDef::new("merchant", "cargo_ship");
    cargo.hull = n(100);
    cargo.trade_cargo_capacity = Some(n(40));
    cargo.movement = MoveStats::from_f32(400.0, 1.0, 1.0, 1.0, 0.2);
    cargo.build.ticks = 4;
    let mut cover = UnitDef::new("cover", "shipyard");
    (cover.radius, cover.hull) = (n(360), n(1000));
    let mut content = ContentDb::builder().profile(profile).unit(station).unit(cargo).unit(cover);
    if gated {
        content = content.unit(UnitDef::new("portal", "wormhole_obj"));
    }
    let content = Arc::new(content.build().unwrap());
    let seat = |player: PlayerId| PlayerSetup {
        id: player,
        team: TeamId(player.0),
        race: String::new(),
        control: Control::Human,
    };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: content.clone(),
        players: vec![seat(HOME), seat(AWAY)],
        options: GameOptions::default(),
    });
    let a = spawn(&mut sim, "market", HOME, 0);
    let b = spawn(&mut sim, "market", AWAY, 4_000);
    sim.economy.set_stock(HOME, [n(100), n(143), n(100), n(0)]);
    sim.economy.set_stock(AWAY, [n(0); 4]);
    (sim, content, a, b)
}

fn spawn(sim: &mut Sim, name: &str, owner: PlayerId, x: i32) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(
        key,
        owner,
        Vec3 {
            x: n(x),
            ..Vec3::ZERO
        },
        (Fixed::ZERO, Fixed::ONE),
    )
    .unwrap()
}

fn issuing(sim: &mut Sim, player: PlayerId, kind: CommandKind) -> bool {
    let out = sim.step(&[Command {
        player,
        seq: 0,
        kind,
    }]);
    !out.events
        .iter()
        .any(|event| matches!(event, crate::SimEvent::Rejected { .. }))
}

fn command(sim: &mut Sim, station_or_ship: EntityId, action: TradeAction) -> bool {
    issuing(
        sim,
        HOME,
        CommandKind::Order(Order::Trade {
            units: vec![station_or_ship],
            action,
        }),
    )
}

fn until(sim: &mut Sim, pred: impl Fn(&Sim) -> bool) {
    for _ in 0..1800 {
        if pred(sim) {
            return;
        }
        sim.step(&[]);
    }
    panic!("trade did not advance: {:?}", sim.economy.trade_rows());
}

fn hold(sim: &Sim, id: EntityId) -> Option<Hold> {
    sim.economy.traders.get(id).and_then(|t| t.hold)
}

fn stock(sim: &Sim, player: PlayerId, resource: usize) -> Fixed {
    sim.economy.stock_of(player)[resource]
}

#[test]
fn exchanges_use_fixed_lots_and_require_owner_and_funds() {
    let (mut sim, _, home, away) = game();
    assert!(!command(
        &mut sim,
        away,
        TradeAction::Buy(TradeResource::Dilithium)
    ));
    assert!(command(
        &mut sim,
        home,
        TradeAction::Buy(TradeResource::Dilithium)
    ));
    assert_eq!(stock(&sim, HOME, 0), n(200));
    assert_eq!(stock(&sim, HOME, 1), n(143) - BUY_PRICE);
    assert!(!command(
        &mut sim,
        home,
        TradeAction::Buy(TradeResource::Metal)
    ));
    assert!(!command(
        &mut sim,
        home,
        TradeAction::Sell(TradeResource::Crew)
    ));
    assert!(command(
        &mut sim,
        home,
        TradeAction::Sell(TradeResource::Metal)
    ));
    assert_eq!(stock(&sim, HOME, 2), n(0));
    assert_eq!(stock(&sim, HOME, 1), n(213) - BUY_PRICE);
    assert!(!command(
        &mut sim,
        home,
        TradeAction::Sell(TradeResource::Metal)
    ));
}

#[test]
fn built_cargo_ship_shuttles_and_pays_both_owners_after_reload() {
    let (mut sim, db, home, away) = game();
    let what = db.key("merchant").unwrap();
    assert!(issuing(
        &mut sim,
        HOME,
        CommandKind::Order(Order::Build {
            builder: home,
            what,
            at: None,
        })
    ));
    until(&mut sim, |sim| {
        sim.units
            .iter()
            .any(|u| u.def == what && u.progress.is_none())
    });
    let ship = sim.units.iter().find(|u| u.def == what).unwrap().id;
    assert!(command(&mut sim, ship, TradeAction::Auto(home)));
    assert!(!command(&mut sim, ship, TradeAction::Auto(home)));
    assert!(command(&mut sim, ship, TradeAction::Auto(away)));
    // A trading freighter aims itself: move-goal displacement leaves it alone.
    until(&mut sim, |sim| sim.unit(ship).unwrap().target.is_some());
    assert!(!sim.on_plain_move(sim.unit(ship).unwrap()));
    until(&mut sim, |sim| {
        hold(sim, ship).is_some_and(|h| h.amount < n(40))
    });
    // Only a loader that can ask for it keeps the goods' key.
    assert!(sim.economy.hauled_rows().is_empty());
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(sim.digest(), loaded.digest());
    for _ in 0..1800 {
        if stock(&sim, HOME, 1) == n(1543) {
            break;
        }
        sim.step(&[]);
        loaded.step(&[]);
        assert_eq!(sim.digest(), loaded.digest());
    }
    // 4000 distance, cargo value 2, 25% commission at the other player's port.
    assert_eq!(stock(&sim, AWAY, 1), n(200));
    assert_eq!(stock(&sim, HOME, 1), n(1543));
    assert!(hold(&sim, ship).is_none());
}

#[test]
fn shipment_loads_before_delivery_and_keeps_cargo_when_stopped_or_port_is_lost() {
    let (mut sim, _, home, away) = game();
    let ship = spawn(&mut sim, "merchant", HOME, 10);
    assert!(command(
        &mut sim,
        ship,
        TradeAction::Load(TradeResource::Dilithium)
    ));
    until(&mut sim, |sim| {
        hold(sim, ship).is_some_and(|h| h.amount == n(40))
    });
    assert_eq!(stock(&sim, HOME, 0), n(60));
    assert_eq!(stock(&sim, AWAY, 0), n(0));
    assert_eq!(sim.cargo_view()[0].resource, Some(0));
    assert!(!command(
        &mut sim,
        ship,
        TradeAction::Load(TradeResource::Metal)
    ));
    assert!(command(&mut sim, ship, TradeAction::Destination(away)));
    assert!(issuing(
        &mut sim,
        HOME,
        CommandKind::Order(Order::Stop { units: vec![ship] })
    ));
    assert_eq!(hold(&sim, ship).unwrap().amount, n(40));
    assert!(command(&mut sim, ship, TradeAction::Destination(away)));
    assert!(issuing(
        &mut sim,
        PlayerId::BENCH,
        CommandKind::Edit(Edit::Kill(away))
    ));
    assert_eq!(hold(&sim, ship).unwrap().amount, n(40));
    assert!(sim.economy.traders.get(ship).unwrap().route.is_none());

    let replacement = spawn(&mut sim, "market", AWAY, 4_000);
    assert!(command(
        &mut sim,
        ship,
        TradeAction::Destination(replacement)
    ));
    until(&mut sim, |sim| hold(sim, ship).is_none());
    assert_eq!(stock(&sim, HOME, 0), n(60));
    assert_eq!(stock(&sim, AWAY, 0), n(40));
    assert_eq!(stock(&sim, HOME, 1), n(143));
    assert!(sim.economy.traders.get(ship).unwrap().route.is_none());
    assert_eq!(sim.economy.traders.get(ship).unwrap().source, Some(home));
}

/// #1445: latinum a ship unloads at another team's station is tallied for `GetLatinumTraded`, from
/// the ship's team toward the station's; another resource is not. The tally is in the view, the
/// digest and the snapshot.
#[test]
fn a_latinum_shipment_is_tallied_from_the_ships_team_to_the_stations() {
    let (mut sim, content, _, away) = game();
    let ship = spawn(&mut sim, "merchant", HOME, 10);
    assert!(command(&mut sim, ship, TradeAction::Load(TradeResource::Latinum)));
    until(&mut sim, |sim| hold(sim, ship).is_some_and(|h| h.amount == n(40)));
    assert!(sim.economy.latinum_traded_rows().is_empty(), "loading at home is no trade");
    assert!(command(&mut sim, ship, TradeAction::Destination(away)));
    until(&mut sim, |sim| hold(sim, ship).is_none());
    assert_eq!(sim.economy.latinum_traded_rows(), [(HOME, AWAY, n(40))]);
    assert_eq!(sim.view().attrs.latinum_traded, [(HOME, AWAY, n(40))]);
    // The tally is in the digest: the same sim without it hashes differently.
    let mut without = sim.clone();
    without.economy.latinum_traded.clear();
    assert_ne!(without.digest(), sim.digest());
    let back = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
    assert_eq!(back.economy.latinum_traded_rows(), [(HOME, AWAY, n(40))]);
    assert_eq!(back.digest(), sim.digest());

    // Dilithium delivered the same way adds nothing to the tally.
    let (mut sim, _, _, away) = game();
    let ship = spawn(&mut sim, "merchant", HOME, 10);
    assert!(command(&mut sim, ship, TradeAction::Load(TradeResource::Dilithium)));
    until(&mut sim, |sim| hold(sim, ship).is_some_and(|h| h.amount == n(40)));
    assert!(command(&mut sim, ship, TradeAction::Destination(away)));
    until(&mut sim, |sim| hold(sim, ship).is_none());
    assert!(sim.economy.latinum_traded_rows().is_empty());
}

#[test]
fn stock_trade_display_tracks_all_resource_shipments_even_before_it_is_opened() {
    let (mut sim, content, _, away) = game_with(sta_content::Profile::Sta2Classic);
    for resource in [TradeResource::Dilithium, TradeResource::Latinum, TradeResource::Metal] {
        let ship = spawn(&mut sim, "merchant", HOME, 10);
        assert!(command(&mut sim, ship, TradeAction::Load(resource)));
        until(&mut sim, |sim| hold(sim, ship).is_some_and(|h| h.amount == n(40)));
        assert!(command(&mut sim, ship, TradeAction::Destination(away)));
        until(&mut sim, |sim| hold(sim, ship).is_none());
    }
    assert!(sim.view().trade_display.is_none());
    let show = |sim: &mut Sim, to| {
        assert!(issuing(sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::ShowTradesTo(to))));
    };
    show(&mut sim, Some(AWAY));
    let view = sim.view();
    let display = view.trade_display.as_ref().unwrap();
    assert_eq!(display.to, AWAY);
    assert_eq!(display.sent[usize::from(HOME.0)], [n(40); 3]);
    assert_eq!(display.sent[usize::from(AWAY.0)], [n(0); 3]);
    let mut back = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
    assert_eq!(back.view().trade_display, view.trade_display);
    assert_eq!(back.digest(), sim.digest());
    show(&mut back, None);
    assert!(back.view().trade_display.is_none());
    show(&mut back, Some(AWAY));
    assert_eq!(back.view().trade_display, view.trade_display);
}

/// #2028 S1: the Roots loader's `getAmountTraded` reads crew, dilithium and metal deliveries per
/// pair of teams, which every Armada II family game tallies (read from the executables, static).
#[test]
fn every_armada_two_game_tallies_crew_dilithium_and_metal_deliveries() {
    for (profile, tallied) in [(sta_content::Profile::Fo4, true), (sta_content::Profile::Fo3, true), (sta_content::Profile::Native, false)] {
        let (mut sim, content, _, away) = game_with(profile);
        sim.economy.set_personnel(HOME, Some(n(100)), None);
        for resource in [TradeResource::Crew, TradeResource::Dilithium, TradeResource::Metal] {
            let ship = spawn(&mut sim, "merchant", HOME, 10);
            assert!(command(&mut sim, ship, TradeAction::Load(resource)));
            until(&mut sim, |sim| hold(sim, ship).is_some_and(|h| h.amount == n(40)));
            let shown = sim.cargo_view().into_iter().find(|row| row.entity == ship).unwrap();
            assert_eq!((shown.crew, shown.resource), (resource == TradeResource::Crew, resource.stock_slot()));
            assert!(command(&mut sim, ship, TradeAction::Destination(away)));
            until(&mut sim, |sim| hold(sim, ship).is_none());
        }
        let reads = &sim.view().script_reads;
        let want = if tallied { [n(40); 3] } else { [n(0); 3] };
        assert_eq!((reads.traded(HOME, AWAY), reads.traded(AWAY, HOME)), (want, [n(0); 3]), "{profile:?}");
        if !tallied {
            continue;
        }
        // Saved and hashed: the crew tally in its own record.
        let mut without = sim.clone();
        without.economy.crew_traded.clear();
        assert_ne!(without.digest(), sim.digest());
        let back = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
        assert_eq!(back.view().script_reads.traded, sim.view().script_reads.traded);
        assert_eq!(back.digest(), sim.digest());
    }
}

#[test]
fn a_crew_tally_record_is_checked_on_load() {
    let mut economy = Economy::default();
    let row = |f: u8, t: u8, a: i32| (PlayerId(f), PlayerId(t), n(a));
    assert!(economy.restore_crew_traded(vec![row(0, 1, 5), row(1, 0, 2)], true).is_some());
    assert_eq!(economy.crew_traded_rows(), [row(0, 1, 5), row(1, 0, 2)]);
    for bad in [vec![row(1, 0, 2), row(0, 1, 5)], vec![row(0, 1, 0)], vec![row(0, 0, -1)], vec![(PlayerId::SCRIPT, PlayerId(1), n(1))]] {
        assert!(Economy::default().restore_crew_traded(bad.clone(), true).is_none(), "{bad:?}");
    }
    assert!(Economy::default().restore_crew_traded(vec![row(0, 1, 5)], false).is_none(), "outside the Armada II family");
    assert!(Economy::default().restore_crew_traded(Vec::new(), false).is_some());
}

#[test]
fn a_scripted_cargo_route_uses_the_named_station_and_preserves_an_active_load() {
    let (mut sim, content, home, away) = game_with(sta_content::Profile::Sta2Classic);
    let ship = spawn(&mut sim, "merchant", HOME, 10);
    assert!(command(&mut sim, ship, TradeAction::LoadAt { station: away, resource: TradeResource::Metal }));
    assert!(command(&mut sim, ship, TradeAction::LoadAt { station: home, resource: TradeResource::Dilithium }));
    assert_eq!(sim.economy.traders.get(ship).unwrap().source, Some(away));
    until(&mut sim, |s| hold(s, ship).is_some_and(|h| h.amount == n(40)));
    assert_eq!(stock(&sim, HOME, 2), n(60));
    assert_eq!(hold(&sim, ship).unwrap().cargo, Cargo::Resource(TradeResource::Metal));
    let destination = spawn(&mut sim, "market", AWAY, 4500);
    assert!(command(&mut sim, ship, TradeAction::Destination(destination)));
    let mut sim = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
    until(&mut sim, |s| hold(s, ship).is_none());
    assert_eq!(stock(&sim, AWAY, 2), n(40));
}

/// The lot is paid for in full and only what fits arrives, for a trade and for a yard's exchange.
#[test]
fn a_bought_lot_stops_at_the_teams_maximum() {
    let (mut sim, content, home, _) = game_with(sta_content::Profile::Sta2Classic);
    let rules = sta_content::Rules::from_header("int MAX_METAL = 160;\nint MAX_DILITHIUM = 170;\n").0;
    sim.content = Some(Arc::new((*content).clone().with_rules(rules)));
    assert!(command(&mut sim, home, TradeAction::Buy(TradeResource::Metal)));
    assert_eq!(stock(&sim, HOME, 2), n(160));
    assert_eq!(stock(&sim, HOME, 1), n(143) - BUY_PRICE);
    // The exchange takes about 150 metal for a lot of dilithium.
    assert!(sim.recycle_resources(HOME, &[home], TradeResource::Metal));
    assert_eq!(stock(&sim, HOME, 0), n(170));
    assert!(stock(&sim, HOME, 2) < n(11));
}

#[test]
fn stock_armada_two_accepts_the_mission_repair_switch_on_stations() {
    let (mut sim, _, home, _) = game_with(sta_content::Profile::Sta2Classic);
    assert!(issuing(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::CraftCanRepair(home, false))));
    assert!(sim.switches(home).unwrap().no_repair);
    assert!(issuing(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::CraftCanRepair(home, true))));
    assert!(sim.switches(home).is_none_or(|s| !s.no_repair));
}

#[test]
fn crew_shipment_does_not_change_officer_limit() {
    let (mut sim, _, _, away) = game();
    sim.economy.set_personnel(HOME, Some(n(20)), Some(n(5)));
    sim.economy.set_personnel(AWAY, Some(n(10)), Some(n(2)));
    let ship = spawn(&mut sim, "merchant", HOME, 10);
    assert!(command(
        &mut sim,
        ship,
        TradeAction::Load(TradeResource::Crew)
    ));
    assert!(command(&mut sim, ship, TradeAction::Destination(away)));
    until(&mut sim, |sim| sim.economy.crew_of(AWAY) == Some(n(30)));
    assert_eq!(sim.economy.crew_of(HOME), Some(n(0)));
    assert_eq!(sim.economy.officer_base(HOME), Some(n(5)));
    assert_eq!(sim.economy.officer_base(AWAY), Some(n(2)));
}

#[test]
fn cargo_ships_queue_for_a_single_berth() {
    let (mut sim, db, home, _) = game();
    let first = spawn(&mut sim, "merchant", HOME, 0);
    let second = spawn(&mut sim, "merchant", HOME, 18);
    assert!(issuing(
        &mut sim,
        HOME,
        CommandKind::Order(Order::Trade {
            units: vec![second, first],
            action: TradeAction::Load(TradeResource::Dilithium),
        })
    ));
    assert_eq!(sim.economy.trade_dock_of(first), Some(home));
    assert!(hold(&sim, first).is_some());
    assert!(hold(&sim, second).is_none());
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    until(&mut loaded, |sim| {
        hold(sim, first).is_some_and(|h| h.amount == n(40))
    });
    assert!(hold(&loaded, second).is_none());
    until(&mut loaded, |sim| {
        hold(sim, second).is_some_and(|h| h.amount == n(40))
    });
    assert_eq!(stock(&loaded, HOME, 0), n(20));
}

/// What a mission script reads of a visit: its end shows for one update, with the trader still at
/// the berth, and a load in that update reads the same.
#[test]
fn a_trade_visit_reads_exit_for_one_update() {
    let (mut sim, db, home, _) = game_with(sta_content::Profile::Fo4);
    let ship = spawn(&mut sim, "merchant", HOME, 0);
    assert!(command(&mut sim, ship, TradeAction::Load(TradeResource::Dilithium)));
    let read = |sim: &Sim| sim.view().producer(home).map_or((0, None), |row| (row.docking_state, row.docked));
    until(&mut sim, |sim| read(sim).0 == 3);
    assert_eq!(read(&sim), (3, Some(ship)));
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!((read(&loaded), loaded.digest()), (read(&sim), sim.digest()));
    for sim in [&mut sim, &mut loaded] {
        sim.step(&[]);
        assert_eq!(read(sim), (0, None), "the berth reads empty from the next update");
    }
}

/// A station over the waiting place of a dock line: a cargo ship that comes from its far side joins the line there.
#[test]
fn a_cargo_ship_joins_the_line_beside_a_station_over_its_place() {
    use sta_content::Profile;
    for profile in [Profile::Native, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, _, home, _) = game_with(profile);
        let load = TradeAction::Load(TradeResource::Dilithium);
        let first = spawn(&mut sim, "merchant", HOME, 0);
        assert!(command(&mut sim, first, load));
        until(&mut sim, |sim| sim.economy.trade_berths().any(|s| s == home));
        let docked = *sim.economy.traders.get(first).unwrap();
        let at = |z| Vec3 { z: n(z), ..Vec3::ZERO };
        let mut put = |name: &str, z| {
            let key = sim.content().unwrap().key(name).unwrap();
            sim.spawn_def(key, HOME, at(z), (Fixed::ZERO, Fixed::ONE)).unwrap()
        };
        put("cover", -450);
        let second = put("merchant", -1500);
        assert!(command(&mut sim, second, load));
        let waits = (0..1800).any(|_| {
            // The first ship never finishes.
            sim.economy.traders.insert(first, docked);
            sim.step(&[]);
            sim.economy.traders.get(second).unwrap().dock.is_some_and(|d| d.joined.is_some())
                && sim.units.get(second).unwrap().target.is_none()
        });
        assert!(waits, "{profile:?}: at {:?}", sim.units.get(second).unwrap().pos.to_f32());
    }
}

#[test]
fn recycler_debits_the_authored_cost_once_and_rejects_an_unaffordable_lot() {
    let (mut sim, _, home, away) = game();
    let from = TradeResource::Metal;
    let order = |units| CommandKind::Order(Order::RecycleResources { units, from });
    assert!(!issuing(&mut sim, HOME, order(vec![away])));
    assert!(!issuing(&mut sim, HOME, order(vec![home])));
    assert_eq!(stock(&sim, HOME, 2), n(100));
    sim.economy.set_stock(HOME, [n(100), n(143), n(200), n(0)]);
    assert!(issuing(&mut sim, HOME, order(vec![home, home])));
    assert_eq!(stock(&sim, HOME, 2), n(200) - n(100) / (n(2) / n(3)));
    assert_eq!(stock(&sim, HOME, 0), n(200));
    assert_eq!(stock(&sim, HOME, 1), n(143));
}

#[test]
fn a_trader_uses_the_port_rally_after_loading_and_resumes_its_route() {
    let (mut sim, db, home, away) = game();
    let ship = spawn(&mut sim, "merchant", HOME, 10);
    let goal = Vec3 { z: n(300), ..Vec3::ZERO };
    assert!(issuing(&mut sim, HOME, CommandKind::Order(Order::Rally {
        builders: vec![home],
        at: crate::command::Target::Point(goal),
    })));
    assert!(command(&mut sim, ship, TradeAction::Load(TradeResource::Dilithium)));
    assert!(command(&mut sim, ship, TradeAction::Destination(away)));
    until(&mut sim, |sim| {
        sim.economy.traders.get(ship).and_then(|t| t.dock).and_then(|dock| dock.phase)
            == Some(Phase::Depart(goal))
    });
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    restored.step(&[]);
    assert_eq!(restored.units.get(ship).unwrap().target, Some(goal));
    until(&mut restored, |sim| stock(sim, AWAY, 0) == n(40));
    assert!(restored.units.get(ship).unwrap().pos.x >= n(4000) - super::super::reach());
}

/// Rocks cover the port's rally point: the trader goes on with its route from beside them.
#[test]
fn a_trader_whose_rally_point_rocks_cover_resumes_its_route() {
    let (mut sim, _, home, away) = game();
    let ship = spawn(&mut sim, "merchant", HOME, 10);
    let goal = Vec3 { z: n(900), ..Vec3::ZERO };
    sim.regions.push(sta_content::Region {
        kind: sta_content::RegionKind::AsteroidField, odf: "fx_rocks".into(),
        shape: sta_content::RegionShape::Sphere { centre: goal, radius: n(400) },
    });
    assert!(issuing(&mut sim, HOME, CommandKind::Order(Order::Rally { builders: vec![home], at: crate::command::Target::Point(goal) })));
    assert!(command(&mut sim, ship, TradeAction::Load(TradeResource::Dilithium)));
    assert!(command(&mut sim, ship, TradeAction::Destination(away)));
    until(&mut sim, |sim| sim.economy.traders.get(ship).and_then(|t| t.dock).and_then(|dock| dock.phase) == Some(Phase::Depart(goal)));
    let left = |sim: &Sim| sim.economy.traders.get(ship).is_some_and(|t| t.dock.is_none());
    until(&mut sim, left);
    assert!(sim.units.get(ship).unwrap().pos.z > n(300), "it flew to the rocks first");
    until(&mut sim, |sim| stock(sim, AWAY, 0) == n(40));
}

/// A trader that loses its engines on its way out keeps the dock and flies on once they work again.
#[test]
fn a_leaving_trader_without_engines_has_not_left() {
    let (mut sim, _, home, away) = game();
    let ship = spawn(&mut sim, "merchant", HOME, 10);
    let goal = Vec3 { z: n(900), ..Vec3::ZERO };
    assert!(issuing(&mut sim, HOME, CommandKind::Order(Order::Rally { builders: vec![home], at: crate::command::Target::Point(goal) })));
    assert!(command(&mut sim, ship, TradeAction::Load(TradeResource::Dilithium)));
    assert!(command(&mut sim, ship, TradeAction::Destination(away)));
    let phase = |sim: &Sim| sim.economy.traders.get(ship).and_then(|t| t.dock).and_then(|dock| dock.phase);
    until(&mut sim, |sim| phase(sim) == Some(Phase::Depart(goal)));
    assert!(issuing(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::Engines(ship, false))));
    for _ in 0..30 {
        sim.step(&[]);
        assert_eq!(phase(&sim), Some(Phase::Depart(goal)));
    }
    assert!(issuing(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::Engines(ship, true))));
    until(&mut sim, |sim| phase(sim) != Some(Phase::Depart(goal)));
    assert!(sim.units.get(ship).unwrap().pos.z > n(700), "it left before its goal");
}

#[test]
fn the_cargo_ship_rows_show_the_route_and_the_goods_held() {
    let (mut sim, _, home, away) = game();
    let ship = spawn(&mut sim, "merchant", HOME, 100);
    let row = |sim: &Sim| sim.view().mission_cargo.cargo_ship(ship).copied().unwrap();
    assert_eq!((row(&sim).start, row(&sim).trading, row(&sim).hold), (None, false, None), "a ship with no route");
    assert!(command(&mut sim, ship, TradeAction::Auto(home)));
    assert!(command(&mut sim, ship, TradeAction::Auto(away)));
    until(&mut sim, |sim| hold(sim, ship).is_some_and(|h| h.amount > Fixed::ZERO));
    let r = row(&sim);
    assert_eq!((r.start, r.goal, r.trading, r.next), (Some(home), Some(away), true, None));
    let h = r.hold.unwrap();
    assert_eq!((h.resource, h.goods), (None, Some((home, n(2)))), "goods loaded at the home station, of its goods' value");
    assert!(h.amount > Fixed::ZERO);
}

/// A cargo ship of a team that may route through gates is moved past a gate pair; it goes through.
/// Roots sends it back to its trade route as it leaves the exit queue; the other engines resume
/// the move (read from the executables, static).
#[test]
fn roots_sends_a_cargo_ship_back_to_its_route_after_a_gate() {
    use crate::command::WormholeEdit;
    for (profile, trades) in [(sta_content::Profile::Fo4, true), (sta_content::Profile::FleetOps4, false), (sta_content::Profile::Sta2Classic, false)] {
        let (mut sim, _, home, away) = game_of(profile, true);
        let ship = spawn(&mut sim, "merchant", HOME, 10);
        assert!(command(&mut sim, ship, TradeAction::Auto(home)));
        assert!(command(&mut sim, ship, TradeAction::Auto(away)));
        let portal = sim.content().unwrap().key("portal").unwrap();
        let near = sim.spawn_def(portal, PlayerId(255), Vec3 { z: n(500), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let far = sim.spawn_def(portal, PlayerId(255), Vec3 { z: n(5500), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap();
        for edit in [WormholeEdit::Link(near, far), WormholeEdit::Travel(HOME, true)] {
            assert!(issuing(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::Wormhole(edit))));
        }
        let goal = Vec3 { z: n(6000), ..Vec3::ZERO };
        assert!(issuing(&mut sim, HOME, CommandKind::Order(Order::move_to(vec![ship], goal, false))));
        assert!(sim.economy.traders.get(ship).is_some_and(|t| t.route.is_none()), "{profile:?}: the move suspends the route");
        until(&mut sim, |sim| sim.wormhole_transit.going_into(ship).is_none() && !sim.wormhole_transit.in_transit(ship)
            && sim.units.get(ship).is_some_and(|u| u.pos.z > n(5000)));
        sim.step(&[]);
        let route = sim.economy.traders.get(ship).and_then(|t| t.route);
        let target = sim.units.get(ship).unwrap().target;
        assert_eq!(route.is_some(), trades, "{profile:?}: {route:?}");
        assert_eq!(target == Some(goal), !trades, "{profile:?}: {target:?}");
    }
}

/// On its trade route a Roots cargo ship takes a gate pair that shortens the way, with its team's travel switch off, and
/// delivers on the far side; one whose class may take no automatic way through a gate, and the other games', fly straight.
#[test]
fn a_roots_cargo_ship_trades_through_a_gate_pair() {
    use crate::command::WormholeEdit;
    use sta_content::Profile;
    for (profile, refused, through) in [(Profile::Fo4, false, true), (Profile::Fo4, true, false), (Profile::FleetOps4, false, false), (Profile::Sta2Classic, false, false)] {
        let (mut sim, db, home, away) = game_of(profile, true);
        if refused {
            let mut content = ContentDb::builder().profile(profile);
            for unit in db.units() {
                let mut unit = unit.clone();
                unit.stats.gate_routes_refused = unit.odf == "merchant";
                content = content.unit(unit);
            }
            sim.content = Some(Arc::new(content.build().unwrap()));
        }
        let ship = spawn(&mut sim, "merchant", HOME, 10);
        let portal = sim.content().unwrap().key("portal").unwrap();
        let mut gate = |x| sim.spawn_def(portal, PlayerId(255), Vec3 { x: n(x), z: n(400), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let (near, far) = (gate(400), gate(3600));
        assert!(issuing(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::Wormhole(WormholeEdit::Link(near, far)))));
        assert!(command(&mut sim, ship, TradeAction::Auto(home)));
        assert!(command(&mut sim, ship, TradeAction::Auto(away)));
        let mut passed = false;
        for _ in 0..3600 {
            passed |= sim.step(&[]).events.iter().any(|e| matches!(e, crate::SimEvent::WormholeTransported { craft, .. } if *craft == ship));
            if stock(&sim, AWAY, 1) > Fixed::ZERO {
                break;
            }
        }
        assert!(stock(&sim, AWAY, 1) > Fixed::ZERO, "{profile:?}, refused {refused}: the goods arrive");
        assert_eq!(passed, through, "{profile:?}, refused {refused}");
    }
}

/// A cargo ship on its way or at a dock, or a station of its route, changes sides.
#[test]
fn a_trading_ship_or_its_station_changes_sides() {
    let (mut sim, _, home, away) = game_with(sta_content::Profile::Fo4);
    let ship = spawn(&mut sim, "merchant", HOME, 100);
    assert!(command(&mut sim, ship, TradeAction::Auto(home)));
    assert!(command(&mut sim, ship, TradeAction::Auto(away)));
    let docked = |s: &Sim| s.economy.traders.get(ship).is_some_and(|t| t.dock.is_some_and(|d| d.phase.is_some()));
    crate::snapshot::hand_over::Scene { what: "trade", units: &[ship, home, away], state: &docked, ticks: [1800, 60], after: 3 }.hand_over(sim);
}

/// A Roots match keeps the key of the goods a freighter took aboard, over a save.
#[test]
fn the_goods_aboard_keep_their_key_for_scripts() {
    let (mut sim, db, home, away) = game_with(sta_content::Profile::Fo4);
    let ship = spawn(&mut sim, "merchant", HOME, 10);
    assert!(command(&mut sim, ship, TradeAction::Auto(home)));
    assert!(command(&mut sim, ship, TradeAction::Auto(away)));
    until(&mut sim, |sim| hold(sim, ship).is_some_and(|h| h.amount > Fixed::ZERO));
    assert_eq!(sim.view().mission_objects.script.goods(ship), Some("goods"));
    let back = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(back.digest(), sim.digest());
    assert_eq!(back.economy.hauled_rows(), sim.economy.hauled_rows());
}

/// The view names the trader at a station's berth while it loads or unloads, and not on its way.
#[test]
fn the_view_names_a_trader_at_its_berth() {
    let (mut sim, _, home, away) = game_with(sta_content::Profile::Fo4);
    let ship = spawn(&mut sim, "merchant", HOME, 100);
    assert!(command(&mut sim, ship, TradeAction::Auto(home)));
    assert!(command(&mut sim, ship, TradeAction::Auto(away)));
    let mut stations = std::collections::BTreeSet::new();
    let mut empty = 0;
    for _ in 0..1800 {
        sim.step(&[]);
        let rows = sim.view().docked_craft.clone();
        empty += usize::from(rows.is_empty());
        for row in rows {
            assert_eq!((row.craft, row.for_repairs), (ship, false));
            stations.insert(row.station);
        }
    }
    assert!(empty > 0 && !stations.is_empty(), "{empty} ticks without, at {stations:?}");
}
