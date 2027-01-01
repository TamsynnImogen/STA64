//! `TeamKamikaze` on authored scenes (fake content, two seats); no installed game data.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, fake};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::{UnitFlags, WorldView};
use sta_sim::{Sim, WorldSource};

use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;

/// Seat 1: two cruisers, a frigate the test may cripple, a miner and a station. Seat 0: one
/// station, the base the charge goes for. Ids in that order.
fn scene() -> (Arc<ContentDb>, WorldView, Vec<EntityId>) {
    let fake_db = fake::db();
    let mut builder = ContentDb::builder().profile(fake_db.profile()).features(fake_db.features().clone());
    for unit in fake_db.units() {
        let mut unit = unit.clone();
        unit.is_starbase |= unit.odf == "fx_station";
        builder = builder.unit(unit);
    }
    for weapon in fake_db.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let db = Arc::new(builder.build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    });
    let placed = [("fx_cruiser", 1, 0.0), ("fx_cruiser", 1, 50.0), ("fx_frigate", 1, 100.0), ("fx_miner", 1, 150.0), ("fx_station", 1, 200.0), ("fx_station", 0, 700.0)];
    let spawns: Vec<Command> = placed
        .iter()
        .enumerate()
        .map(|(i, &(odf, player, x))| Command {
            player: PlayerId::SCRIPT,
            seq: i as u32 + 1,
            kind: CommandKind::Edit(Edit::Spawn {
                odf: db.key(odf).expect("fake odf"),
                player: PlayerId(player),
                pos: Vec3::from_f32([x, 0.0, 0.0]),
                heading: (Fixed::ZERO, Fixed::ONE),
            }),
        })
        .collect();
    let view = sim.step(&spawns).view;
    let ids: Vec<EntityId> = placed.iter().map(|&(_, _, x)| view.units.iter().find(|u| u.pos == Vec3::from_f32([x, 0.0, 0.0])).unwrap().id).collect();
    (db, (*view).clone(), ids)
}

fn runtime(db: &Arc<ContentDb>, view: &WorldView) -> MissionRuntime {
    let cfg = MissionConfig {
        content: Some(db.clone()),
        view: Some(view.clone()),
        map_bounds: Some((Vec3::from_f32([-800.0, -500.0, -800.0]), Vec3::from_f32([800.0, 500.0, 800.0]))),
        ..MissionConfig::default()
    };
    let rt = MissionRuntime::from_source_with("charge.lua", "", 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt
}

fn sorted(mut ids: Vec<EntityId>) -> Vec<EntityId> {
    ids.sort();
    ids
}

#[test]
fn the_teams_able_ships_charge_the_main_enemy_base_and_the_rest_blow_up() {
    let (db, mut view, ids) = scene();
    // The frigate's engines are out.
    let frigate = view.units.iter_mut().find(|u| u.id == ids[2]).unwrap();
    frigate.flags = frigate.flags.with(UnitFlags::ENGINES_OFF, true);
    let mut rt = runtime(&db, &view);
    let base: (f64, f64, f64) = rt.eval("local p = A2.GetMainEnemyBaseLocation(1); return p.x, p.y, p.z").unwrap();
    rt.eval::<()>("A2.TeamKamikaze(1)").unwrap();
    let commands = rt.take_commands();
    let at = Vec3::from_f32([base.0 as f32, base.1 as f32, base.2 as f32]);
    let charges: Vec<_> = commands.iter().filter_map(|c| match &c.kind {
        CommandKind::Order(Order::AttackPoint { units, at }) | CommandKind::ScriptOrder(Order::AttackPoint { units, at }) => Some((c.player, units.clone(), *at)),
        _ => None,
    }).collect();
    assert_eq!(charges, [(PlayerId(1), vec![ids[0]], at), (PlayerId(1), vec![ids[1]], at)], "the two cruisers, each as its owner");
    let killed: Vec<_> = commands.iter().filter_map(|c| match &c.kind { CommandKind::Edit(Edit::Kill(id)) => Some(*id), _ => None }).collect();
    assert_eq!(sorted(killed), [ids[2], ids[3], ids[4]], "the crippled frigate, the freighter and the starbase");
    let flagged: Vec<_> = commands.iter().filter_map(|c| match &c.kind { CommandKind::Edit(Edit::SpecialForces(id, true)) => Some(*id), _ => None }).collect();
    assert!(ids[..4].iter().all(|id| flagged.contains(id)), "every craft of the team is special forces: {flagged:?}");
    assert!(!commands.iter().any(|c| matches!(&c.kind, CommandKind::Edit(Edit::Kill(id) | Edit::SpecialForces(id, _)) if *id == ids[5])), "the other team is left alone");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn a_derelict_blows_up_and_a_team_nobody_has_does_nothing() {
    let (db, mut view, ids) = scene();
    view.target_tests.derelicts = vec![ids[0]];
    let mut rt = runtime(&db, &view);
    rt.eval::<()>("A2.TeamKamikaze(7); A2.TeamKamikaze(-1)").unwrap();
    assert!(rt.take_commands().is_empty());
    rt.eval::<()>("A2.TeamKamikaze(1)").unwrap();
    let commands = rt.take_commands();
    assert!(commands.iter().any(|c| matches!(&c.kind, CommandKind::Edit(Edit::Kill(id)) if *id == ids[0])));
    assert!(!commands.iter().any(|c| matches!(&c.kind, CommandKind::Order(Order::AttackPoint { units, .. }) | CommandKind::ScriptOrder(Order::AttackPoint { units, .. }) if units.contains(&ids[0]))));
    assert!(rt.eval::<()>("A2.TeamKamikaze()").is_err());
}

/// The charge stands when the team's computer player answers a distress call with the same ships in the same update
/// (the engine runs its computer players before the script; read from the executable, static).
#[test]
fn the_charge_stands_against_the_computer_players_orders_of_the_same_update() {
    use sta_ai::AiRequest;
    use sta_sim::SimEvent;
    let (fake_db, view, ids) = scene();
    let mut builder = ContentDb::builder().profile(sta_content::Profile::Sta2Classic);
    for unit in fake_db.units() {
        builder = builder.unit(unit.clone());
    }
    for weapon in fake_db.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let db = Arc::new(builder.build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() };
    let mut view = view;
    view.visibility.clear();
    view.clock = 10;
    let hit = SimEvent::Hit {
        target: ids[4], by: ids[5], weapon: sta_core::ContentKey::NONE, facing: 0, shield: Fixed::ONE, hull: Fixed::ZERO, at: Vec3::ZERO,
    };
    let answers = |charge: bool| {
        let mut rt = runtime(&db, &view);
        let hub = sta_ai::MissionAiHub::new(sta_ai::AipLibrary::default());
        let mut ai = hub.controller(&setup, PlayerId(1));
        hub.submit_requests([AiRequest::Disable(PlayerId(1))]);
        if charge {
            rt.eval::<()>("A2.TeamKamikaze(1)").unwrap();
        }
        let mut out = rt.take_commands();
        hub.submit_orders(&out);
        let first = out.len();
        ai.think(&view, std::slice::from_ref(&hit), &mut out);
        let mut ordered: Vec<EntityId> = out[first..].iter().filter_map(|c| match c.kind.order() {
            Some(Order::Attack { units, .. }) => Some(units.clone()),
            _ => None,
        }).flatten().filter(|id| ids[..2].contains(id)).collect();
        ordered.sort();
        ordered
    };
    assert_eq!(answers(false), sorted(ids[..2].to_vec()), "without the charge both cruisers answer the call");
    assert_eq!(answers(true), []);
}
