//! A group move order with a goal height (the client's lifted order point): the group's goal carries the
//! order's height and every craft ends at that height plus its formation slot's own vertical offset (read
//! from the Armada II executable, static: the leader gets the point, the others their slot relative to it,
//! the slot's height included). Pins the sim as it is; it changes nothing in the group record.
//!
//! Authored data only (`fake::db_with_formations()` and a formation file written here; no game files,
//! ADR 0003).

use std::sync::Arc;

use sta_content::{Formations, MapDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, MoveMode, Order};
use sta_sim::group::content_formation_kind;
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

/// A three-slot formation with a vertical shape: the lead at the origin, one slot above and behind it, one
/// below and behind it.
const STACKED: &str = "char formationName[16] = \"FxStacked\";\nint m_formationID = 0;\nfloat m_shipRadius = 0.25;\n\
     Row formationSpec[64] =\n{\n\
     0,  0.0,  0.0,  0.0, 'A', 'B', '?', '-', '-', '-', '-',\n\
     1,  1.0,  1.0, -1.0, 'B', 'A', '?', '-', '-', '-', '-',\n\
     2, -1.0, -1.0, -1.0, 'B', 'A', '?', '-', '-', '-', '-',\n};\n";

fn order(seq: u32, o: Order) -> Command {
    Command { player: PlayerId(0), seq, kind: CommandKind::Order(o) }
}

#[test]
fn a_group_order_with_a_goal_height_lands_each_slot_at_that_height_plus_its_own() {
    let (formations, warnings) = Formations::from_texts([("ai/formations/fx_stacked.frm", STACKED)]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let db = Arc::new(sta_content::fake::db_with_formations().with_formations(formations));
    let seat = |id: u8| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    });
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let key = db.key("fx_cruiser").expect("unit defined");
    let ids: Vec<EntityId> = [-100, 0, 100]
        .into_iter()
        .map(|x| sim.spawn_def(key, PlayerId(0), Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO }, ahead).unwrap())
        .collect();
    let goal = Vec3 { x: Fixed::ZERO, y: Fixed::from_int(30), z: Fixed::from_int(1500) };
    sim.step(&[
        order(0, Order::Formation { units: ids.clone(), kind: content_formation_kind(0).unwrap() }),
        order(1, Order::Move { units: ids.clone(), to: goal, queue: false, mode: Some(MoveMode::Formation) }),
    ]);
    let g = sim.group_of(ids[0]).expect("one group").clone();
    assert_eq!(g.destination.y, goal.y, "the group's goal keeps the order's height");
    assert!(g.members.iter().any(|m| m.offset.y != g.leader_member().offset.y), "the formation has a vertical shape");
    for _ in 0..6000 {
        WorldSource::step(&mut sim, &[]);
    }
    let leader = sim.unit(g.leader).unwrap().pos;
    assert!((leader.y - goal.y - g.leader_member().offset.y).to_f32().abs() < 2.0, "the leader at the goal height: {leader:?}");
    for m in &g.members {
        let pos = sim.unit(m.entity).unwrap().pos;
        let want = goal.y + m.offset.y;
        assert!((pos.y - want).to_f32().abs() < 2.0, "{:?}: height {} against the goal height plus its slot's {}", m.entity, pos.y.to_f32(), want.to_f32());
    }
}
