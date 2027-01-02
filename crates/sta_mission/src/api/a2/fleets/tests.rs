//! Script fleets: membership, every stage and transition of the four classes, the Roots rules,
//! and fleet scenarios (one on hand-made views, one on a running sim). Authored content, no game
//! files.

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, Profile, UnitDef, WeaponDef, WeaponKind, fake};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, MoveMode, Order};
use sta_sim::group::{FORM_BUILTIN_X, content_formation_kind};
use sta_sim::setup::Controller;
use sta_sim::view::{PlayerView, Relation, UnitView, WorldView};
use sta_sim::{SimEvent, WorldSource};

use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;

const HZ: u64 = sta_core::TICK_HZ as u64;

/// The fake content plus typed copies: `t_art` (A), `t_line` (B), `t_frig` (F), `t_scout` (S),
/// all cruisers or frigates underneath, `t_veil`, a `t_scout` with a cloaking device, and the
/// fake formations (ids 0 and 1).
fn db(profile: Profile) -> Arc<ContentDb> {
    let fake = fake::db();
    let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    b = b.weapon(WeaponDef::new("t_cloak", "cloakingdevice", WeaponKind::Beam));
    for (odf, from, letter) in [("t_art", "fx_cruiser", "A"), ("t_line", "fx_cruiser", "B"), ("t_frig", "fx_frigate", "F"), ("t_scout", "fx_frigate", "S"), ("t_veil", "fx_frigate", "S")] {
        let mut u: UnitDef = fake.unit(fake.key(from).unwrap()).unwrap().clone();
        u.odf = odf.into();
        if odf == "t_veil" {
            u.hardpoints.push(Hardpoint { weapon: DefRef::new("t_cloak"), node: "hp01".into(), arc: None });
        }
        u.stats.ship_type = Some(letter.into());
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap().with_formations(fake::formations()))
}

fn p(x: f32, z: f32) -> Vec3 {
    Vec3::from_f32([x, 0.0, z])
}

/// A hand-made world: players 0 and 1 are enemies, 2 is player 0's ally.
struct World {
    db: Arc<ContentDb>,
    rt: MissionRuntime,
    view: WorldView,
    events: Vec<SimEvent>,
}

impl World {
    fn new(profile: Profile, units: &[(&str, u8, Vec3)]) -> World {
        let db = db(profile);
        let mut view = WorldView::default();
        let rel = |me: u8, other: u8| match (me.min(other), me.max(other)) {
            (0, 2) => Relation::Ally,
            _ => Relation::Enemy,
        };
        view.players = (0..3u8)
            .map(|me| PlayerView {
                id: PlayerId(me),
                team: TeamId(me),
                resources: Vec::new(),
                officers: [Fixed::ZERO; 2],
                eliminated: false,
                relations: (0..3u8).filter(|o| *o != me).map(|o| (PlayerId(o), rel(me, o))).collect(),
                crew: None,
            })
            .collect();
        for (i, (odf, owner, at)) in units.iter().enumerate() {
            view.units.push(unit(&db, odf, i as u32 + 1, *owner, *at));
        }
        let cfg = MissionConfig { content: Some(db.clone()), view: Some(view.clone()), ..MissionConfig::default() };
        let rt = MissionRuntime::from_source_with("fleets.lua", "", 3, cfg);
        World { db, rt, view, events: Vec::new() }
    }

    fn run(&self, src: &str) {
        self.rt.eval::<()>(src).unwrap();
    }

    /// One mission tick; the orders it gave.
    fn tick(&mut self) -> Vec<(PlayerId, Order)> {
        self.view.tick += 1;
        self.view.clock += 1;
        let mut out = Vec::new();
        self.rt.think(&self.view, &std::mem::take(&mut self.events), &mut out);
        orders(out)
    }

    /// `n` ticks; every order given.
    fn ticks(&mut self, n: u64) -> Vec<(PlayerId, Order)> {
        (0..n).flat_map(|_| self.tick()).collect()
    }

    fn place(&mut self, id: u32, at: Vec3) {
        self.view.units.iter_mut().find(|u| u.id == EntityId(id)).unwrap().pos = at;
    }

    fn hit(&mut self, target: u32, by: u32) {
        self.hit_with(target, by, sta_core::ContentKey::NONE);
    }

    fn hit_with(&mut self, target: u32, by: u32, weapon: sta_core::ContentKey) {
        self.events.push(SimEvent::Hit { target: EntityId(target), by: EntityId(by), weapon, facing: 0, shield: Fixed::ONE, hull: Fixed::ZERO, at: Vec3::ZERO });
    }
}

fn unit(db: &ContentDb, odf: &str, id: u32, owner: u8, at: Vec3) -> UnitView {
    let def = db.unit(db.key(odf).unwrap()).unwrap();
    let mut e = sta_sim::world::Entity::from_def(def, db.features(), PlayerId(owner), at, (Fixed::ONE, Fixed::ZERO));
    e.id = EntityId(id);
    let mut v = e.view();
    v.autonomy = Some([1, 1]);
    v
}

fn orders(out: Vec<Command>) -> Vec<(PlayerId, Order)> {
    out.into_iter().filter_map(|c| match c.kind { CommandKind::Order(o) | CommandKind::ScriptOrder(o) => Some((c.player, o)), _ => None }).collect()
}

fn ids(v: &[u32]) -> Vec<EntityId> {
    v.iter().map(|n| EntityId(*n)).collect()
}

fn column() -> u8 {
    content_formation_kind(1).unwrap()
}

/// The move a send or form-up gave, `(units, to)`.
fn moves(orders: &[(PlayerId, Order)]) -> Vec<(Vec<EntityId>, Vec3)> {
    orders
        .iter()
        .filter_map(|(_, o)| match o {
            Order::Move { units, to, .. } | Order::MoveWarp { units, to, .. } => Some((units.clone(), *to)),
            _ => None,
        })
        .collect()
}

fn attacks(orders: &[(PlayerId, Order)]) -> Vec<(Vec<EntityId>, EntityId)> {
    orders.iter().filter_map(|(_, o)| match o { Order::Attack { units, target } => Some((units.clone(), *target)), _ => None }).collect()
}

fn near(a: Vec3, b: Vec3) -> bool {
    (a.x - b.x).abs() < Fixed::ONE && (a.y - b.y).abs() < Fixed::ONE && (a.z - b.z).abs() < Fixed::ONE
}

// ---- membership ----

#[test]
fn a_fleet_left_empty_is_deleted_on_the_next_tick_and_calls_on_it_do_nothing() {
    let mut w = World::new(Profile::Sta2Classic, &[("fx_cruiser", 0, p(0.0, 0.0))]);
    w.run("f = A2.CreateNewMoveFleet()");
    w.tick();
    w.run("f:AddShip(1); f:SetFleetDestination(Vector(3000, 0, 0))");
    assert!(w.ticks(3).is_empty(), "a deleted fleet orders nothing");
    w.run("g = A2.CreateNewMoveFleet(); g:AddShip(1); g:Disband(); g:SetFleetDestination(Vector(3000, 0, 0))");
    assert!(w.ticks(3).is_empty(), "a disbanded fleet is gone");
}

#[test]
fn add_ship_ignores_what_is_no_live_craft_moves_ships_between_fleets_and_takes_the_ship_team() {
    let mut w = World::new(Profile::Sta2Classic, &[("fx_cruiser", 0, p(0.0, 0.0)), ("fx_cruiser", 1, p(100.0, 0.0)), ("fx_station", 0, p(300.0, 0.0))]);
    w.run("f = A2.CreateNewMoveFleet(); g = A2.CreateNewMoveFleet(); f:AddShip(99999); f:AddShip(-4); f:AddShip(1.5); f:AddShip(1); \
           g:AddShip(2); g:AddShip(1); g:RemoveShip(2); g:AddShip(2); g:AddShip(1); \
           f:SetFleetDestination(Vector(3000, 0, 0)); g:SetFleetDestination(Vector(3000, 0, 0))");
    // `f` lost ship 1 to `g` and is deleted; `g` took ship 2's team, then ship 1's: ship 2 is
    // weeded as off-team before the send.
    let sent = moves(&w.tick());
    assert_eq!(sent, [(ids(&[1]), p(3000.0, 0.0))]);
    let err = w.rt.eval::<()>("A2.CreateNewMoveFleet():AddShip('x')").unwrap_err().to_string();
    assert!(err.contains("requires a handle"), "{err}");
    assert!(w.rt.eval::<()>("A2.CreateNewSiegeFleet(1)").is_err());
    assert!(w.rt.eval::<()>("A2.CreateNewSiegeFleet():SetFleetDestination(1)").is_err());
}

#[test]
fn a_member_that_dies_or_changes_team_leaves_the_fleet() {
    let mut w = World::new(Profile::Sta2Classic, &[("fx_cruiser", 0, p(0.0, 0.0)), ("fx_cruiser", 0, p(100.0, 0.0)), ("fx_cruiser", 0, p(200.0, 0.0))]);
    w.run("f = A2.CreateNewMoveFleet(); f:AddShip(1); f:AddShip(2); f:AddShip(3); f:SetFleetDestination(Vector(3000, 0, 0))");
    w.view.units[0].flags = w.view.units[0].flags.with(sta_sim::view::UnitFlags::DYING, true);
    w.view.units[1].owner = PlayerId(1);
    assert_eq!(moves(&w.tick()), [(ids(&[3]), p(3000.0, 0.0))]);
}

/// No removal test of the script fleets reads the derelict state.
#[test]
fn a_member_without_crew_stays_in_the_fleet() {
    let mut w = World::new(Profile::Sta2Classic, &[("fx_cruiser", 0, p(0.0, 0.0)), ("fx_cruiser", 0, p(100.0, 0.0))]);
    w.view.units[1].crew = Some([Fixed::ZERO, Fixed::from_int(100)]);
    assert!(crate::api::a2::conditions::derelict::latched(&w.view.units[1]));
    w.run("f = A2.CreateNewMoveFleet(); f:AddShip(1); f:AddShip(2); f:SetFleetDestination(Vector(3000, 0, 0))");
    assert_eq!(moves(&w.tick()), [(ids(&[1, 2]), p(3000.0, 0.0))]);
}

#[test]
fn the_fleet_methods_follow_the_engine_slots() {
    let w = World::new(Profile::Sta2Classic, &[]);
    w.run("m = A2.CreateNewMoveFleet(); s = A2.CreateNewSiegeFleet(); a = A2.CreateNewAttackFleet(); d = A2.CreateNewDefendFleet(); \
           assert(m.SetFormation and not s.SetFormation and not a.SetFormation and not d.SetFormation); \
           assert(m:IsFusingFleet() == false and s:IsBiopulseFleet() == false and a:ReplaceLeader() == nil and d:ProcessFleetAI() == nil and m:GetFactory() == nil and s:GetDebugString() == nil and a:SplitDamage() == false)");
    assert!(w.rt.unsupported().is_empty(), "{:?}", w.rt.unsupported());
}

fn two_seats(db: &Arc<ContentDb>) -> sta_sim::setup::GameSetup {
    sta_sim::setup::GameSetup {
        seed: 3,
        map: Arc::new(sta_content::MapDef::empty()),
        content: db.clone(),
        players: (0..2).map(|n| sta_sim::setup::PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: sta_sim::setup::Control::Idle }).collect(),
        options: sta_sim::setup::GameOptions::default(),
    }
}

#[test]
fn a_member_still_being_built_joins_the_send_once_built_and_a_failed_one_is_dropped() {
    let db = db(Profile::Sta2Classic);
    let src = "A2.paths.Q = { {x=40,y=0,z=0} }; f = A2.CreateNewMoveFleet(); \
               f:AddShip(A2.BuildObject('fx_cruiser', 1, 'Q', 0)); f:SetFleetDestination(Vector(3000, 0, 0))";
    // Built: the member is in the first send.
    let mut sim = sta_sim::Sim::from_setup(&two_seats(&db));
    let cfg = MissionConfig { content: Some(db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("built.lua", src, 3, cfg);
    let out = sim.step(&rt.take_commands());
    let id = out.events.iter().find_map(|e| match e { SimEvent::ScriptSpawned { id, .. } => Some(*id), _ => None }).unwrap();
    let mut sent = Vec::new();
    rt.think(&out.view, &out.events, &mut sent);
    assert_eq!(moves(&orders(sent)), [(vec![id], p(3000.0, 0.0))]);
    // Failed (a sim without content rejects the spawn): the fleet is left empty and deleted.
    let mut sim = sta_sim::Sim::new(3);
    let cfg = MissionConfig { content: Some(db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("failed.lua", src, 3, cfg);
    let out = sim.step(&rt.take_commands());
    let mut sent = Vec::new();
    rt.think(&out.view, &out.events, &mut sent);
    assert!(orders(sent).is_empty());
}

// ---- move fleet ----

#[test]
fn a_move_fleet_sends_on_the_next_tick_in_its_formation_and_mode() {
    let mut w = World::new(Profile::Sta2Classic, &[("fx_cruiser", 0, p(0.0, 0.0)), ("fx_cruiser", 0, p(100.0, 0.0))]);
    w.run("f = A2.CreateNewMoveFleet(); f:AddShip(1); f:AddShip(2); f:SetFleetDestination(Vector(3000, 0, 0))");
    assert!(w.rt.take_commands().is_empty(), "the setter gives no order");
    let o = w.tick();
    assert_eq!(o, [
        (PlayerId(0), Order::Formation { units: ids(&[1, 2]), kind: column() }),
        (PlayerId(0), Order::MoveWarp { units: ids(&[1, 2]), to: p(3000.0, 0.0), queue: false, mode: Some(MoveMode::Formation) }),
    ]);
    // At warp too, each ship at its own pace when it need not stay in formation.
    let mut w = World::new(Profile::Sta2Classic, &[("fx_cruiser", 0, p(0.0, 0.0)), ("fx_cruiser", 0, p(100.0, 0.0))]);
    w.run("f = A2.CreateNewMoveFleet(); f:SetStayInFormationWhileMoving(false); f:AddShip(1); f:AddShip(2); f:SetFleetDestination(Vector(3000, 0, 0))");
    assert!(matches!(w.tick().last(), Some((_, Order::MoveWarp { mode: Some(MoveMode::Group), .. }))));
    let mut w = World::new(Profile::Sta2Classic, &[("fx_cruiser", 0, p(0.0, 0.0))]);
    w.run("f = A2.CreateNewMoveFleet(); f:TryToWarp(false); f:SetStayInFormationWhileMoving(false); f:SetFormation(0); f:AddShip(1); \
           f:SetFleetDestination(Vector(3000, 0, 0))");
    assert_eq!(w.tick(), [
        (PlayerId(0), Order::Formation { units: ids(&[1]), kind: content_formation_kind(0).unwrap() }),
        (PlayerId(0), Order::Move { units: ids(&[1]), to: p(3000.0, 0.0), queue: false, mode: Some(MoveMode::Group) }),
    ]);
}

#[test]
fn a_move_fleet_sends_a_new_destination_only_after_arrival_or_its_time_out() {
    let mut w = World::new(Profile::Sta2Classic, &[("fx_cruiser", 0, p(0.0, 0.0)), ("fx_cruiser", 0, p(100.0, 0.0))]);
    w.run("f = A2.CreateNewMoveFleet(); f:AddShip(1); f:AddShip(2); f:SetFleetDestination(Vector(3000, 0, 0))");
    assert_eq!(moves(&w.tick()).len(), 1);
    w.run("f:SetFleetDestination(Vector(6000, 0, 0))");
    assert!(w.ticks(5).is_empty(), "in transit");
    // The arrival test already measures against the new destination; one ship short is not there.
    w.place(1, p(5300.0, 0.0));
    w.place(2, p(5000.0, 0.0));
    assert!(w.tick().is_empty());
    w.place(2, p(5300.0, 0.0));
    assert!(w.tick().is_empty(), "arrived: idle this tick");
    assert_eq!(moves(&w.tick()), [(ids(&[1, 2]), p(6000.0, 0.0))]);
    // The time-out ends a transit that never arrives.
    w.run("f:SetFleetDestination(Vector(-9000, 0, 0))");
    assert!(moves(&w.ticks(60 * HZ - 1)).is_empty());
    let o = w.ticks(3);
    assert_eq!(moves(&o), [(ids(&[1, 2]), p(-9000.0, 0.0))]);
}

// ---- siege fleet ----

/// A siege fleet of artillery (1), line (2) and frigate (3) ships of player 0 east of the
/// destination at 0, and an enemy armed station (4) near the rally point.
fn siege(profile: Profile, station: Vec3) -> World {
    let w = World::new(profile, &[("t_art", 0, p(3000.0, 0.0)), ("t_line", 0, p(3100.0, 0.0)), ("t_frig", 0, p(3200.0, 0.0)), ("fx_station", 1, station)]);
    w.run("f = A2.CreateNewSiegeFleet(); f:AddShip(1); f:AddShip(2); f:AddShip(3); f:SetFleetDestination(Vector(0, 0, 0))");
    w
}

fn gathered(w: &mut World) {
    for (id, x) in [(1, 1400.0), (2, 1500.0), (3, 1300.0)] {
        w.place(id, p(x, 0.0));
    }
}

#[test]
fn a_siege_fleet_gathers_in_column_short_of_the_destination_toward_its_first_member() {
    let mut w = siege(Profile::Sta2Classic, p(9000.0, 9000.0));
    let o = w.tick();
    assert_eq!(o[0].1, Order::Formation { units: ids(&[1, 2, 3]), kind: column() });
    assert_eq!(moves(&o), [(ids(&[1, 2, 3]), p(1400.0, 0.0))]);
}

#[test]
fn a_gathered_siege_fleet_forms_up_and_its_artillery_breaks_through_the_defence_in_the_rally_square() {
    // 1700 east of the rally point along x and 3100 from the destination: inside the square.
    let mut w = siege(Profile::Sta2Classic, p(3100.0, 0.0));
    w.tick();
    gathered(&mut w);
    let o = w.tick();
    assert_eq!(o[0].1, Order::Formation { units: ids(&[1, 2, 3]), kind: column() }, "form up in place");
    assert_eq!(moves(&o).len(), 1);
    let o = w.tick();
    assert_eq!(attacks(&o), [(ids(&[1]), EntityId(4))], "only the artillery assaults");
    assert!(attacks(&w.ticks(5)).is_empty(), "once per defence");
}

/// A station under construction is no defence; it becomes one when the list is made again after it is finished.
#[test]
fn a_siege_fleet_passes_over_a_station_under_construction() {
    let mut w = siege(Profile::Sta2Classic, p(3100.0, 0.0));
    let set = |w: &mut World, progress| w.view.units.iter_mut().find(|u| u.id == EntityId(4)).unwrap().progress = progress;
    set(&mut w, Some(Fixed::ONE / Fixed::from_int(2)));
    w.tick();
    gathered(&mut w);
    let o = w.ticks(3);
    assert!(attacks(&o).is_empty());
    assert!(moves(&o).contains(&(ids(&[1, 2, 3]), p(0.0, 0.0))), "on to the destination: {o:?}");
    set(&mut w, None);
    assert_eq!(attacks(&w.ticks(31 * HZ)), [(ids(&[1]), EntityId(4))]);
}

#[test]
fn without_artillery_the_line_ships_assault_and_without_either_the_fleet_gathers_again() {
    let mut w = World::new(Profile::Sta2Classic, &[("t_line", 0, p(3000.0, 0.0)), ("t_frig", 0, p(3100.0, 0.0)), ("fx_station", 1, p(3100.0, 0.0))]);
    w.run("f = A2.CreateNewSiegeFleet(); f:AddShip(1); f:AddShip(2); f:SetFleetDestination(Vector(0, 0, 0))");
    w.tick();
    w.place(1, p(1400.0, 0.0));
    w.place(2, p(1400.0, 0.0));
    w.tick();
    assert_eq!(attacks(&w.tick()), [(ids(&[1]), EntityId(3))]);
    // Only frigates: breach, defence, gather again, every few ticks, never at the destination.
    let mut w = World::new(Profile::Sta2Classic, &[("t_frig", 0, p(3000.0, 0.0)), ("fx_station", 1, p(3100.0, 0.0))]);
    w.run("f = A2.CreateNewSiegeFleet(); f:AddShip(1); f:SetFleetDestination(Vector(0, 0, 0))");
    w.tick();
    w.place(1, p(1400.0, 0.0));
    w.tick();
    let o = w.ticks(3);
    assert!(attacks(&o).is_empty());
    assert!(moves(&o).iter().any(|(_, to)| near(*to, p(1400.0, 0.0))), "back to the rally point: {o:?}");
}

#[test]
fn with_no_defence_left_the_siege_fleet_moves_to_the_destination_and_stays_in_its_attack_stage() {
    // Outside the square around the rally point: not a defence.
    let mut w = siege(Profile::Sta2Classic, p(3500.0, 0.0));
    w.tick();
    gathered(&mut w);
    w.tick();
    let o = w.tick();
    assert_eq!(moves(&o), [(ids(&[1, 2, 3]), p(0.0, 0.0))]);
    // A defence that appears later is attacked from the attack stage (list rebuilt on its timer).
    w.view.units.push(unit(&w.db.clone(), "fx_station", 5, 1, p(1000.0, 0.0)));
    let o = w.ticks(31 * HZ);
    assert_eq!(attacks(&o), [(ids(&[1]), EntityId(5))]);
    assert!(moves(&o).is_empty(), "the attack stage never ends");
}

#[test]
fn a_defence_the_fleet_cannot_see_gets_a_spotter() {
    let mut w = World::new(Profile::Sta2Classic, &[("t_art", 0, p(3000.0, 0.0)), ("t_scout", 0, p(3100.0, 0.0)), ("fx_station", 1, p(3100.0, 0.0))]);
    w.view.visibility = vec![(PlayerId(0), ids(&[1, 2])), (PlayerId(1), ids(&[3]))];
    w.view.sight = Some(Default::default());
    w.run("f = A2.CreateNewSiegeFleet(); f:AddShip(1); f:AddShip(2); f:SetFleetDestination(Vector(0, 0, 0))");
    w.tick();
    w.place(1, p(1400.0, 0.0));
    w.place(2, p(1400.0, 0.0));
    w.tick();
    let o = w.tick();
    assert!(o.contains(&(PlayerId(0), Order::Cloak { units: ids(&[2]), on: true })), "{o:?}");
    // The scout stops inside its sensor range (1200, less the buffer) of the station.
    assert_eq!(moves(&o), [(ids(&[2]), p(1950.0, 0.0))]);
    assert_eq!(attacks(&o), [(ids(&[1]), EntityId(3))], "the spotter does not attack");
}

/// A spotter with a cloaking device goes to green alert after the cloak call, before it flies;
/// one without keeps its alert.
#[test]
fn a_cloaking_spotter_goes_to_green_alert() {
    use sta_sim::command::{AlertState, Edit};
    for (scout, green) in [("t_veil", true), ("t_scout", false)] {
        let mut w = World::new(Profile::Sta2Classic, &[("t_art", 0, p(3000.0, 0.0)), (scout, 0, p(3100.0, 0.0)), ("fx_station", 1, p(3100.0, 0.0))]);
        w.view.visibility = vec![(PlayerId(0), ids(&[1, 2])), (PlayerId(1), ids(&[3]))];
        w.view.sight = Some(Default::default());
        w.run("f = A2.CreateNewSiegeFleet(); f:AddShip(1); f:AddShip(2); f:SetFleetDestination(Vector(0, 0, 0))");
        w.tick();
        w.place(1, p(1400.0, 0.0));
        w.place(2, p(1400.0, 0.0));
        w.tick();
        let out = w.raw_tick();
        let cloak = out.iter().position(|c| matches!(c.kind.order(), Some(Order::Cloak { on: true, .. }))).expect("the cloak call");
        let alerts: Vec<usize> = (0..out.len()).filter(|&i| out[i].kind == CommandKind::Edit(Edit::Alert(EntityId(2), AlertState::Green))).collect();
        assert_eq!(alerts, if green { vec![cloak + 1] } else { vec![] }, "{scout}: {out:?}");
    }
}

/// A large defence seen by its edge alone still gets one: artillery fires at the ground under its middle.
#[test]
fn a_defence_seen_only_by_its_edge_gets_a_spotter() {
    use sta_sim::sensors::{SightDisc, SightMap};
    for (range, spots) in [(500, true), (700, false)] {
        let mut w = World::new(Profile::Sta2Classic, &[("t_art", 0, p(1400.0, 0.0)), ("t_scout", 0, p(1400.0, 0.0)), ("fx_station", 1, p(3100.0, 0.0))]);
        w.view.visibility = vec![(PlayerId(0), ids(&[1, 2, 3])), (PlayerId(1), ids(&[3]))];
        w.view.sight = Some(SightMap {
            own: vec![(PlayerId(0), vec![SightDisc { x: Fixed::from_int(2500), z: Fixed::ZERO, range: Fixed::from_int(range) }])],
            shares: vec![(PlayerId(0), vec![PlayerId(0)])], ..Default::default()
        });
        w.run("f = A2.CreateNewSiegeFleet(); f:AddShip(1); f:AddShip(2); f:SetFleetDestination(Vector(0, 0, 0))");
        let o = w.ticks(3);
        assert_eq!(moves(&o).iter().any(|(units, _)| *units == ids(&[2])), spots, "sight of {range}: {o:?}");
    }
}

#[test]
fn a_hit_member_calls_the_line_ships_once_per_throttle_period() {
    let mut w = World::new(Profile::Sta2Classic, &[("t_art", 0, p(1400.0, 0.0)), ("t_line", 0, p(1400.0, 0.0)), ("t_scout", 0, p(1400.0, 0.0)), ("fx_cruiser", 1, p(1600.0, 0.0)), ("fx_station", 1, p(2000.0, 0.0))]);
    w.run("f = A2.CreateNewSiegeFleet(); f:AddShip(1); f:AddShip(2); f:AddShip(3); f:SetFleetDestination(Vector(0, 0, 0))");
    w.ticks(3);
    w.hit(1, 4);
    assert_eq!(attacks(&w.tick()), [(ids(&[2]), EntityId(4))]);
    w.hit(1, 4);
    assert!(attacks(&w.ticks(4 * HZ)).is_empty(), "same victim within the throttle period");
    w.hit(1, 4);
    assert_eq!(attacks(&w.ticks(2 * HZ)), [(ids(&[2]), EntityId(4))]);
    // A line ship on low movement autonomy does not answer.
    w.view.units[1].autonomy = Some([0, 1]);
    w.ticks(6 * HZ);
    w.hit(3, 4);
    assert!(attacks(&w.tick()).is_empty());
}

// ---- Roots ----

#[test]
fn roots_breaches_when_the_last_member_arrives_and_without_forming_up() {
    let mut w = siege(Profile::Fo4, p(3100.0, 0.0));
    w.tick();
    w.place(3, p(1300.0, 0.0)); // the last ship added is near; the others are still far
    let o = w.tick();
    assert!(o.is_empty(), "no form-up order on arrival: {o:?}");
    let o = w.tick();
    assert_eq!(attacks(&o), [(ids(&[1, 2, 3]), EntityId(4))], "every member assaults");
    // Stock waits for all of them.
    let mut w = siege(Profile::Sta2Classic, p(3100.0, 0.0));
    w.tick();
    w.place(3, p(1300.0, 0.0));
    assert!(w.ticks(3).is_empty());
}

#[test]
fn the_rally_time_out_is_shorter_in_roots_and_ends_with_a_form_up() {
    for (profile, seconds) in [(Profile::Fo4, 15), (Profile::Sta2Classic, 60), (Profile::Fo3, 60)] {
        let mut w = siege(profile, p(9000.0, 9000.0));
        w.tick();
        assert!(w.ticks(seconds * HZ - 1).is_empty(), "{profile:?}");
        let o = w.ticks(2);
        assert!(o.iter().any(|(_, o)| matches!(o, Order::Formation { .. })), "{profile:?}: {o:?}");
    }
}

/// The form-up goes to where the centre ship stands, the member nearest the fleet's middle, not
/// to the middle itself.
#[test]
fn a_fleet_forms_up_on_its_centre_ship() {
    let mut w = siege(Profile::Sta2Classic, p(9000.0, 9000.0));
    w.tick();
    // Middle at x 1420; the second ship is nearest.
    for (id, x) in [(1, 1300.0), (2, 1440.0), (3, 1520.0)] {
        w.place(id, p(x, 0.0));
    }
    assert_eq!(moves(&w.tick()), [(ids(&[1, 2, 3]), p(1440.0, 0.0))]);
}

/// Members that stand apart at the rally time-out form up as the clusters a group move makes of
/// them, each on its own centre ship.
#[test]
fn a_scattered_fleet_forms_up_cluster_by_cluster() {
    let mut w = siege(Profile::Sta2Classic, p(9000.0, 9000.0));
    w.tick();
    w.ticks(60 * HZ - 1);
    for (id, x) in [(1, 1400.0), (2, 1500.0), (3, 6000.0)] {
        w.place(id, p(x, 0.0));
    }
    let o = w.tick();
    assert_eq!(moves(&o), [(ids(&[1, 2]), p(1400.0, 0.0)), (ids(&[3]), p(6000.0, 0.0))]);
    let formed: Vec<_> = o.iter().filter_map(|(_, o)| match o { Order::Formation { units, .. } => Some(units.clone()), _ => None }).collect();
    assert_eq!(formed, [ids(&[1, 2]), ids(&[3])]);
}

#[test]
fn roots_frigates_assault_and_a_hit_scout_calls_no_defenders() {
    let mut w = World::new(Profile::Fo4, &[("t_frig", 0, p(3000.0, 0.0)), ("fx_station", 1, p(3100.0, 0.0))]);
    w.run("f = A2.CreateNewSiegeFleet(); f:AddShip(1); f:SetFleetDestination(Vector(0, 0, 0))");
    w.tick();
    w.place(1, p(1400.0, 0.0));
    w.tick();
    assert_eq!(attacks(&w.tick()), [(ids(&[1]), EntityId(2))]);
    for (profile, answered) in [(Profile::Fo4, false), (Profile::Sta2Classic, true)] {
        let mut w = World::new(profile, &[("t_line", 0, p(1400.0, 0.0)), ("t_scout", 0, p(1400.0, 0.0)), ("fx_cruiser", 1, p(1600.0, 0.0))]);
        w.run("f = A2.CreateNewSiegeFleet(); f:AddShip(1); f:AddShip(2); f:SetFleetDestination(Vector(0, 0, 0))");
        w.ticks(4);
        w.hit(2, 3);
        assert_eq!(!attacks(&w.tick()).is_empty(), answered, "{profile:?}");
    }
}

// ---- attack fleet ----

/// An attack fleet of five cruisers of player 0 near 0, sent to 5000 east.
fn attack(profile: Profile) -> World {
    let units: Vec<_> = (0..5).map(|i| ("fx_cruiser", 0, p(0.0, 100.0 * i as f32))).collect();
    let w = World::new(profile, &units);
    w.run("f = A2.CreateNewAttackFleet(); for i = 1, 5 do f:AddShip(i) end; f:SetFleetDestination(Vector(5000, 0, 0))");
    w
}

#[test]
fn an_attack_fleet_waits_then_moves_in_the_x_formation() {
    for (profile, wait) in [(Profile::Sta2Classic, 4 * HZ), (Profile::Fo4, 0)] {
        let mut w = attack(profile);
        w.tick();
        assert!(w.ticks(wait.saturating_sub(1)).is_empty(), "{profile:?}");
        let o = w.ticks(1);
        assert_eq!(o[0].1, Order::Formation { units: ids(&[1, 2, 3, 4, 5]), kind: FORM_BUILTIN_X }, "{profile:?}");
        assert_eq!(moves(&o), [(ids(&[1, 2, 3, 4, 5]), p(5000.0, 0.0))]);
    }
}

#[test]
fn an_attack_fleet_attacks_once_under_a_quarter_is_far_and_one_is_close_then_forms_up_when_quiet() {
    let mut w = attack(Profile::Sta2Classic);
    w.ticks(4 * HZ + 1);
    // One of five far is under a quarter, but nobody is close yet.
    for id in 1..=4 {
        w.place(id, p(4400.0, 0.0));
    }
    assert!(w.ticks(3).is_empty());
    // Two far are too many.
    w.place(1, p(4800.0, 0.0));
    w.place(3, p(0.0, 0.0));
    assert!(w.ticks(3).is_empty(), "too many far, however close one is");
    w.place(3, p(4400.0, 0.0));
    assert_eq!(w.tick(), [(PlayerId(0), Order::AttackAny { units: ids(&[1, 2, 3, 4, 5]) })]);
    // A hit keeps it attacking; after the quiet period it forms up in place and goes idle.
    w.hit(2, 99);
    assert!(w.ticks(20 * HZ).is_empty());
    let o = w.ticks(2);
    // The fifth ship still stands apart: it is a cluster of its own.
    let formed: Vec<_> = o.iter().filter_map(|(_, o)| match o { Order::Formation { units, kind } => Some((units.clone(), *kind)), _ => None }).collect();
    let none = content_formation_kind(0).unwrap();
    assert_eq!(formed, [(ids(&[1, 2, 3, 4]), none), (ids(&[5]), none)]);
    // Idle with the flag cleared: nothing more.
    assert!(w.ticks(10 * HZ).is_empty());
}

/// Only an enemy's hit keeps an attack fleet fighting. A blast that names no shooter is nobody's hit, and of a shooter
/// that is gone only an artillery ring counts, which names no weapon. Before: every
/// hit did.
#[test]
fn an_attack_fleet_counts_only_enemy_hits() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (by, shot, counts) in [(6, true, true), (6, false, true), (1, true, false), (99, true, false), (99, false, true), (EntityId::NONE.0, false, false)] {
            let mut w = attack(profile);
            let enemy = unit(&w.db.clone(), "fx_cruiser", 6, 1, p(9000.0, 0.0));
            w.view.units.push(enemy);
            w.ticks(4 * HZ + 1);
            for id in 1..=5 {
                w.place(id, p(4800.0, 0.0));
            }
            assert!(attacks_any(&w.ticks(3)), "{profile:?}: fighting");
            // Without a hit it forms up once its shortest attack is over; one that counts keeps it on longer.
            assert!(!w.ticks(5 * HZ).iter().any(|(_, o)| matches!(o, Order::Formation { .. })), "{profile:?}: too early");
            let weapon = if shot { w.db.key("fx_beam").unwrap() } else { sta_core::ContentKey::NONE };
            w.hit_with(2, by, weapon);
            let formed = w.ticks(13 * HZ).iter().any(|(_, o)| matches!(o, Order::Formation { .. }));
            assert_eq!(!formed, counts, "{profile:?}: by {by}, a shot: {shot}");
        }
    }
}

fn attacks_any(orders: &[(PlayerId, Order)]) -> bool {
    orders.iter().any(|(_, o)| matches!(o, Order::AttackAny { .. }))
}

// ---- defend fleet ----

#[test]
fn a_defend_fleet_gathers_guards_and_moves_about_when_quiet_never_by_warp() {
    let mut w = World::new(Profile::Sta2Classic, &[("fx_cruiser", 0, p(0.0, 0.0)), ("fx_station", 2, p(500.0, 0.0)), ("fx_cruiser", 1, p(900.0, 0.0))]);
    w.run("f = A2.CreateNewDefendFleet(); f:AddShip(1); f:SetFleetDestination(Vector(400, 0, 0))");
    assert_eq!(moves(&w.tick()), [(ids(&[1]), p(400.0, 0.0))]);
    let o = w.tick();
    assert!(o.contains(&(PlayerId(0), Order::AttackAny { units: ids(&[1]) })), "gathered: guarding {o:?}");
    // The allied station is hit: every member answers.
    w.hit(2, 3);
    assert_eq!(attacks(&w.tick()), [(ids(&[1]), EntityId(3))]);
    let o = w.ticks(21 * HZ);
    let moved = moves(&o);
    assert_eq!(moved.len(), 1, "{o:?}");
    assert!(o.iter().all(|(_, o)| !matches!(o, Order::MoveWarp { .. })));
    let to = moved[0].1;
    let d = ((to.x.to_f32() - 400.0).powi(2) + to.y.to_f32().powi(2) + to.z.to_f32().powi(2)).sqrt();
    assert!(d < 750.0, "{to:?}");
}

/// The random point stays inside the map less its edge buffer on x and z; its height is free.
#[test]
fn a_defend_fleet_keeps_off_the_map_edge_when_it_moves_about() {
    let mut w = World::new(Profile::Sta2Classic, &[("fx_cruiser", 0, p(0.0, 0.0))]);
    let edge = w.db.rules().cfg.map_edge_margin();
    assert!(edge > Fixed::ZERO);
    // A map of two buffers and one unit more on x and z: every draw ends within that unit.
    let half = edge + Fixed::from_f64(0.5);
    let bounds = (Vec3 { x: -half, y: Fixed::ZERO, z: -half }, Vec3 { x: half, y: Fixed::ZERO, z: half });
    let cfg = MissionConfig { content: Some(w.db.clone()), view: Some(w.view.clone()), map_bounds: Some(bounds), ..MissionConfig::default() };
    w.rt = MissionRuntime::from_source_with("fleets.lua", "", 3, cfg);
    w.run("f = A2.CreateNewDefendFleet(); f:AddShip(1); f:SetFleetDestination(Vector(0, 0, 0))");
    w.ticks(2);
    let to: Vec<Vec3> = moves(&w.ticks(90 * HZ)).into_iter().map(|(_, to)| to).collect();
    assert!(to.len() > 1, "{to:?}");
    assert!(to.iter().all(|p| p.x.to_f32().abs() < 0.6 && p.z.to_f32().abs() < 0.6), "{to:?}");
    assert!(to.iter().any(|p| p.y.to_f32().abs() > 1.0), "the height is not clamped: {to:?}");
}

// ---- scenarios ----

/// A siege fleet through every stage on hand-moved ships: gathering, breaking through one
/// defence, moving on when it is destroyed, the attack stage, and answering an attack there.
#[test]
fn a_siege_fleet_goes_through_its_stages() {
    let mut w = siege(Profile::Sta2Classic, p(2000.0, 0.0));
    w.view.units.push(unit(&w.db.clone(), "fx_cruiser", 5, 1, p(-500.0, 0.0)));
    assert_eq!(moves(&w.tick()), [(ids(&[1, 2, 3]), p(1400.0, 0.0))], "gathering");
    assert!(w.ticks(10).is_empty());
    gathered(&mut w);
    assert_eq!(moves(&w.tick()).len(), 1, "column formed in place");
    assert_eq!(attacks(&w.tick()), [(ids(&[1]), EntityId(4))], "breaking through");
    w.view.units.retain(|u| u.id != EntityId(4));
    assert!(w.ticks(2).is_empty(), "on to the next defence, then a rebuilt list");
    assert_eq!(moves(&w.tick()), [(ids(&[1, 2, 3]), p(0.0, 0.0))], "on to the destination");
    for (id, x) in [(1, 0.0), (2, 100.0), (3, -100.0)] {
        w.place(id, p(x, 0.0));
    }
    w.hit(3, 5);
    assert_eq!(attacks(&w.tick()), [(ids(&[2]), EntityId(5))], "the line ship defends the frigate");
    assert!(w.ticks(5 * HZ).iter().all(|(_, o)| !matches!(o, Order::Move { .. } | Order::MoveWarp { .. })), "it stays");
}

/// A move fleet on a running sim: one group move, the members arrive, and the next destination
/// goes out after they do.
#[test]
fn a_move_fleet_moves_as_one_group_on_the_sim() {
    let db = Arc::new(fake::db_with_formations());
    let mut sim = sta_sim::Sim::from_setup(&two_seats(&db));
    let spawn = |seq, x| Command {
        player: PlayerId::SCRIPT,
        seq,
        kind: CommandKind::Edit(sta_sim::command::Edit::Spawn { odf: db.key("fx_cruiser").unwrap(), player: PlayerId(0), pos: p(x, 0.0), heading: (Fixed::ZERO, Fixed::ONE) }),
    };
    let mut out = sim.step(&[spawn(1, 0.0), spawn(2, 150.0)]);
    let ships: Vec<u32> = out.view.units.iter().map(|u| u.id.0).collect();
    let cfg = MissionConfig { content: Some(db.clone()), view: Some((*out.view).clone()), ..MissionConfig::default() };
    let src = format!("f = A2.CreateNewMoveFleet(); f:TryToWarp(false); f:AddShip({}); f:AddShip({}); f:SetFleetDestination(Vector(0, 0, 1500))", ships[0], ships[1]);
    let mut rt = MissionRuntime::from_source_with("move.lua", &src, 3, cfg);
    let mut grouped = false;
    let mut second = None;
    for tick in 0..(40 * HZ) {
        let mut cmds = Vec::new();
        rt.think(&out.view, &out.events, &mut cmds);
        if second.is_none() && cmds.iter().any(|c| matches!(c.kind.order(), Some(Order::Move { to, .. }) if *to == p(600.0, 1500.0))) {
            second = Some(tick);
        }
        out = sim.step(&cmds);
        grouped |= sim.groups().iter().any(|g| g.members.len() == 2);
        if tick == 2 {
            rt.eval::<()>("f:SetFleetDestination(Vector(600, 0, 1500))").unwrap();
        }
    }
    assert!(grouped, "the members moved as one group");
    assert!(second.is_some(), "the second destination went out after arrival");
    assert!(out.view.units.iter().all(|u| (u.pos.x.to_f32() - 600.0).abs() < 400.0 && (u.pos.z.to_f32() - 1500.0).abs() < 400.0), "{:?}", out.view.units.iter().map(|u| u.pos).collect::<Vec<_>>());
}

#[test]
fn roots_rebuilds_the_defence_list_far_more_often() {
    for (profile, seen) in [(Profile::Fo4, true), (Profile::Sta2Classic, false)] {
        let mut w = siege(profile, p(3500.0, 0.0));
        w.tick();
        gathered(&mut w);
        w.ticks(3);
        w.view.units.push(unit(&w.db.clone(), "fx_station", 5, 1, p(1000.0, 0.0)));
        assert_eq!(!attacks(&w.ticks(3 * HZ)).is_empty(), seen, "{profile:?}");
    }
}

// ---- B1b: leaving on orders, drop-outs, defender skip, leader loss ----

use sta_sim::OrderedKind;
use sta_sim::attrs::{OrderRow, RepairJob};

impl World {
    /// The sim's order rows for these units: `(unit, group leader, attack target, repair job)`.
    fn rows(&mut self, rows: &[(u32, Option<u32>, Option<u32>, RepairJob)]) {
        let mut rows: Vec<OrderRow> = rows
            .iter()
            .map(|&(unit, leader, attack, repair)| OrderRow { unit: EntityId(unit), leader: leader.map(EntityId), attack: attack.map(EntityId), repair })
            .collect();
        rows.sort_by_key(|r| r.unit);
        self.view.attrs.order_rows = rows;
    }

    /// The sim's report of an accepted order: the seat's player's own, or (`by_script`) one the
    /// mission gave in the seat's name.
    fn ordered(&mut self, unit: u32, player: u8, seq: u32, kind: OrderedKind, by_script: bool) {
        self.events.push(SimEvent::Ordered { units: vec![EntityId(unit)], player: PlayerId(player), seq, kind, by_script });
    }

    /// One mission tick; every command it gave.
    fn raw_tick(&mut self) -> Vec<Command> {
        self.view.tick += 1;
        self.view.clock += 1;
        let mut out = Vec::new();
        self.rt.think(&self.view, &std::mem::take(&mut self.events), &mut out);
        out
    }
}

/// A move fleet of three cruisers of player 0 (the mission's own seat) sent 3000 east; then all
/// three are put at the destination so the transit ends, and a new destination shows who is left.
fn members_after(w: &mut World) -> Vec<EntityId> {
    for id in 1..=3 {
        w.place(id, p(3000.0, 0.0));
    }
    w.tick();
    w.run("f:SetFleetDestination(Vector(0, 0, 0))");
    moves(&w.tick()).into_iter().next().map_or_else(Vec::new, |(units, _)| units)
}

fn three(profile: Profile) -> World {
    let w = World::new(profile, &[("fx_cruiser", 0, p(0.0, 0.0)), ("fx_cruiser", 0, p(100.0, 0.0)), ("fx_cruiser", 0, p(200.0, 0.0))]);
    w.run("f = A2.CreateNewMoveFleet(); f:AddShip(1); f:AddShip(2); f:AddShip(3); f:SetFleetDestination(Vector(3000, 0, 0))");
    w
}

#[test]
fn a_member_the_player_moves_alone_leaves_the_fleet_and_a_script_move_or_computer_order_does_not() {
    let mut w = three(Profile::Sta2Classic);
    w.tick();
    w.ordered(2, 0, 900, OrderedKind::MoveWarp, false);
    w.ordered(3, 1, 901, OrderedKind::Move, false);
    assert_eq!(members_after(&mut w), ids(&[1, 3]), "the player's single warp move takes 2 out; a computer seat's move does not");
    // The host's own one-ship move (a fleet of one) goes in marked as the script's and does not
    // take its ship out.
    let mut w = World::new(Profile::Sta2Classic, &[("fx_cruiser", 0, p(0.0, 0.0))]);
    w.run("g = A2.CreateNewMoveFleet(); g:AddShip(1); g:SetFleetDestination(Vector(3000, 0, 0))");
    let own = w.raw_tick().into_iter().find(|c| matches!(c.kind, CommandKind::ScriptOrder(Order::MoveWarp { .. }))).unwrap();
    w.ordered(1, own.player.0, own.seq, OrderedKind::MoveWarp, true);
    w.place(1, p(3000.0, 0.0));
    w.tick();
    w.run("g:SetFleetDestination(Vector(0, 0, 0))");
    assert_eq!(moves(&w.tick()), [(ids(&[1]), p(0.0, 0.0))], "still in its fleet");
}

#[test]
fn a_player_move_and_a_script_move_with_the_same_seat_and_seq_are_told_apart() {
    // Fleet f has 1 to 3; fleet g is ship 4 alone, so its send is a one-ship move of seat 0.
    let mut w = World::new(Profile::Sta2Classic, &[("fx_cruiser", 0, p(0.0, 0.0)), ("fx_cruiser", 0, p(100.0, 0.0)), ("fx_cruiser", 0, p(200.0, 0.0)), ("fx_cruiser", 0, p(300.0, 0.0))]);
    w.run("f = A2.CreateNewMoveFleet(); f:AddShip(1); f:AddShip(2); f:AddShip(3); f:SetFleetDestination(Vector(3000, 0, 0))");
    w.run("g = A2.CreateNewMoveFleet(); g:AddShip(4); g:SetFleetDestination(Vector(3000, 0, 0))");
    let own = w.raw_tick().into_iter().find(|c| c.kind.order().is_some_and(|o| matches!(o, Order::MoveWarp { units, .. } | Order::Move { units, .. } if *units == ids(&[4])))).unwrap();
    assert_eq!(own.player, PlayerId(0));
    // The player's client numbers its own commands for seat 0: one of them shares the script's seq.
    w.ordered(4, 0, own.seq, OrderedKind::MoveWarp, true);
    w.ordered(2, 0, own.seq, OrderedKind::Move, false);
    for id in 1..=4 {
        w.place(id, p(3000.0, 0.0));
    }
    w.tick();
    w.run("f:SetFleetDestination(Vector(0, 0, 0)); g:SetFleetDestination(Vector(0, 0, 0))");
    let mut sent = moves(&w.tick());
    sent.sort_by_key(|(units, _)| units.clone());
    assert_eq!(sent, [(ids(&[1, 3]), p(0.0, 0.0)), (ids(&[4]), p(0.0, 0.0))], "the player's move takes 2 out; the script's keeps 4 in");
}

#[test]
fn roots_also_takes_a_ship_out_on_work_orders() {
    for (profile, left) in [(Profile::Fo4, true), (Profile::Sta2Classic, false), (Profile::Fo3, false)] {
        let mut w = three(profile);
        w.tick();
        w.ordered(2, 1, 5, OrderedKind::Mine, false);
        w.ordered(3, 1, 6, OrderedKind::Scout, false);
        // Ship 3 is the mission player's own: a scout order takes it out too.
        let want = if left { ids(&[1]) } else { ids(&[1, 2, 3]) };
        assert_eq!(members_after(&mut w), want, "{profile:?}");
        // The order into a wormhole, whoever gives it.
        let mut w = three(profile);
        w.tick();
        w.ordered(2, 1, 5, OrderedKind::Wormhole, false);
        let want = if left { ids(&[1, 3]) } else { ids(&[1, 2, 3]) };
        assert_eq!(members_after(&mut w), want, "{profile:?}: into a wormhole");
    }
}

#[test]
fn a_member_attacking_another_target_than_its_leader_leaves_on_the_second_check() {
    for (profile, autonomy, left) in [(Profile::Sta2Classic, 1, true), (Profile::Sta2Classic, 2, false), (Profile::Fo4, 1, false), (Profile::Fo4, 0, true)] {
        let mut w = three(profile);
        for u in &mut w.view.units {
            u.autonomy = Some([autonomy, 1]);
        }
        w.tick();
        let apart = [(1, Some(1), Some(7), RepairJob::None), (2, Some(1), Some(7), RepairJob::None), (3, Some(1), Some(8), RepairJob::None)];
        let together = [(1, Some(1), Some(7), RepairJob::None), (2, Some(1), Some(7), RepairJob::None), (3, Some(1), Some(7), RepairJob::None)];
        // One failed check, then a passed one, then one more failed: never two in a row.
        for rows in [&apart, &together, &apart] {
            w.rows(rows);
            w.tick();
        }
        w.rows(&[]);
        assert_eq!(members_after(&mut w), ids(&[1, 2, 3]), "{profile:?} at autonomy {autonomy}: one failed check keeps it");
        // Two failed checks in a row.
        let mut w = three(profile);
        for u in &mut w.view.units {
            u.autonomy = Some([autonomy, 1]);
        }
        w.tick();
        w.rows(&apart);
        w.tick();
        w.tick();
        w.rows(&[]);
        let want = if left { ids(&[1, 2]) } else { ids(&[1, 2, 3]) };
        assert_eq!(members_after(&mut w), want, "{profile:?} at autonomy {autonomy}: two in a row");
    }
}

#[test]
fn a_line_ship_busy_with_a_repair_is_not_sent_to_defend() {
    for (profile, job, answers) in [
        (Profile::Sta2Classic, RepairJob::GettingRepaired, true),
        (Profile::Fo3, RepairJob::GettingRepaired, false),
        (Profile::FleetOps4, RepairJob::GettingRepaired, false),
        (Profile::Sta2Classic, RepairJob::RepairingOther, false),
        (Profile::Sta2Classic, RepairJob::None, true),
    ] {
        let mut w = World::new(profile, &[("t_art", 0, p(1400.0, 0.0)), ("t_line", 0, p(1400.0, 0.0)), ("fx_cruiser", 1, p(1600.0, 0.0))]);
        w.run("f = A2.CreateNewSiegeFleet(); f:AddShip(1); f:AddShip(2); f:SetFleetDestination(Vector(0, 0, 0))");
        w.ticks(3);
        w.rows(&[(2, None, None, job)]);
        w.hit(1, 3);
        assert_eq!(attacks(&w.tick()) == [(ids(&[2]), EntityId(3))], answers, "{profile:?} {job:?}");
    }
}

#[test]
fn losing_the_leader_halts_a_stay_in_formation_send_on_the_new_leader() {
    for stay in [true, false] {
        let mut w = three(Profile::Sta2Classic);
        w.run(&format!("f:SetStayInFormationWhileMoving({stay})"));
        w.tick();
        w.rows(&[(1, Some(1), None, RepairJob::None), (2, Some(1), None, RepairJob::None), (3, Some(1), None, RepairJob::None)]);
        w.tick();
        w.place(2, p(900.0, 0.0));
        w.view.units[0].flags = w.view.units[0].flags.with(sta_sim::view::UnitFlags::DYING, true);
        // The sim's group took the lowest-rank survivor as its leader.
        w.rows(&[(2, Some(2), None, RepairJob::None), (3, Some(2), None, RepairJob::None)]);
        let o = w.tick();
        let halt: Vec<_> = o.iter().filter(|(_, o)| matches!(o, Order::Move { mode: Some(MoveMode::Formation), .. })).collect();
        if stay {
            assert_eq!(moves(&o), [(ids(&[2, 3]), p(900.0, 0.0))], "the fleet stops on its new leader");
            assert_eq!(halt.len(), 1);
        } else {
            assert!(moves(&o).is_empty(), "followers on their own paths go on");
        }
    }
}

#[test]
fn a_fleet_send_marks_its_group_as_a_script_fleet() {
    let mut w = three(Profile::Sta2Classic);
    let edits: Vec<_> = w.raw_tick().into_iter().filter_map(|c| match c.kind { CommandKind::Edit(sta_sim::command::Edit::ScriptFleet { units }) => Some((c.player, units)), _ => None }).collect();
    assert_eq!(edits, [(PlayerId::SCRIPT, ids(&[1, 2, 3]))]);
}
