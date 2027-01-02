//! #2221: an enemy craft that comes out of a wormhole where none of the AI's
//! sensors reach is not known to the skirmish AI: no attack order, no move
//! towards it and no automatic fire, although it sits inside the AI's defence
//! radius. The same arrival inside sensor range is defended against.
//!
//! The rule pinned here is STA64's (the AI knows what `WorldView::visible_to`
//! gives its seat, recomputed each tick from sensor ranges; no memory of
//! positions it never saw). In Armada II a computer player's single units test
//! the team's sight when they pick a target; only its strategic map does not
//! (read from the executable, static). See #2221.
//! Fake content and an authored scene: two labelled map gates form a pair under
//! the Armada II family's travel rules.

use std::sync::Arc;

use sta_content::{ContentDb, MapObject, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

use crate::Registry;

const AI: PlayerId = PlayerId(0);
const ENEMY: PlayerId = PlayerId(1);

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// The fake content under a profile whose craft travel through paired gates, plus a gate.
fn content() -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(sta_content::Profile::Fo4).features(fake.features().clone());
    for w in fake.weapons().cloned() {
        b = b.weapon(w);
    }
    for u in fake.units().cloned() {
        b = b.unit(u);
    }
    Arc::new(b.unit(UnitDef::new("fx_gate", "wormhole_obj")).build().unwrap())
}

/// What the AI did about the intruder after it came out of the gate at `exit`.
#[derive(Debug, Default)]
struct Reaction {
    /// Ticks after the exit on which the AI's seat saw the intruder.
    seen: usize,
    attacks: usize,
    /// Move orders to a point within 600 of the intruder.
    moves_towards: usize,
    /// The intruder's hull lost to fire.
    hull_lost: Fixed,
}

fn arrival(exit: Vec3) -> Reaction {
    let mut map = sta_content::fake::two_bases();
    let h = (Fixed::ONE, Fixed::ZERO);
    let entry = v(2500, -1700);
    for (label, pos) in [("gate_in", entry), ("gate_out", exit)] {
        map.objects.push(MapObject { odf: "fx_gate".into(), owner: None, pos, heading: h, label: Some(label.into()), initial: None });
    }
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 11,
        map: Arc::new(map),
        content: content(),
        players: vec![seat(0, Control::Ai(super::SKIRMISH.into())), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let db = Arc::clone(&setup.content);
    let mut sim = Sim::from_setup(&setup);
    let mut seq = 0;
    let mut bench = |e: Edit| {
        seq += 1;
        Command { player: PlayerId::BENCH, seq, kind: CommandKind::Edit(e) }
    };
    let home = setup.map.starts[0].pos;
    let at = |dx: i32, dz: i32| Vec3 { x: home.x + Fixed::from_int(dx), y: home.y, z: home.z + Fixed::from_int(dz) };
    let mut batch = vec![
        bench(Edit::Spawn { odf: db.key("fx_station").unwrap(), player: AI, pos: home, heading: h }),
        bench(Edit::Cargo(AI, 0, Fixed::from_int(5000))),
    ];
    // A standing fleet, so the AI has warships to send from the first plan on.
    for dz in [150, 300, 450] {
        batch.push(bench(Edit::Spawn { odf: db.key("fx_cruiser").unwrap(), player: AI, pos: at(200, dz), heading: h }));
    }
    sim.step(&batch);
    let intruder: EntityId = sim.spawn_def(db.key("fx_cruiser").unwrap(), ENEMY, v(3200, -1700), (-Fixed::ONE, Fixed::ZERO)).unwrap();
    let hull = sim.units.get(intruder).unwrap().hull[1];
    let travel = Command { player: ENEMY, seq: 1, kind: CommandKind::Order(Order::Move { units: vec![intruder], to: entry, queue: false, mode: None }) };

    let mut ctl = Registry::builtin().create_for_seat(super::SKIRMISH, &setup, AI).unwrap();
    let (mut events, mut out) = (Vec::<SimEvent>::new(), Vec::new());
    let mut reaction = Reaction::default();
    let mut emerged = false;
    for tick in 0..4 * 60 * u64::from(TICK_HZ) {
        let view = sim.view();
        out.clear();
        ctl.think(&view, &events, &mut out);
        // Destroyed by the defenders (the visible case).
        let Some(pos) = view.unit(intruder).map(|u| u.pos) else { break };
        emerged |= (pos.x - exit.x).abs() < Fixed::from_int(300) && (pos.z - exit.z).abs() < Fixed::from_int(300);
        if emerged {
            reaction.seen += usize::from(view.visible_to(AI).iter().any(|u| u.id == intruder));
            for c in &out {
                match &c.kind {
                    CommandKind::Order(Order::Attack { target, .. }) if *target == intruder => reaction.attacks += 1,
                    CommandKind::Order(Order::Move { to, .. })
                        if (to.x - pos.x).abs() < Fixed::from_int(600) && (to.z - pos.z).abs() < Fixed::from_int(600) =>
                    {
                        reaction.moves_towards += 1
                    }
                    _ => {}
                }
            }
        }
        if tick == 0 {
            out.push(travel.clone());
        }
        events = sim.step(&out).events;
    }
    assert!(emerged, "the intruder came out of the partner gate");
    reaction.hull_lost = hull - sim.units.get(intruder).map_or(Fixed::ZERO, |u| u.hull[1]);
    reaction
}

#[test]
fn an_arrival_outside_every_sensor_is_unknown_to_the_ai() {
    // 1700 from the station (inside the 1800 defence radius, outside its 1500
    // sensor) and beyond the fleet's 1000 from the guard and rally points.
    let r = arrival(v(-4000, -1700));
    assert_eq!((r.attacks, r.moves_towards), (0, 0), "no order aims at the unseen craft: {r:?}");
    assert_eq!(r.seen, 0, "and it stays unseen for the whole run (nothing went to look): {r:?}");
    assert_eq!(r.hull_lost, Fixed::ZERO, "no automatic fire on an unseen craft: {r:?}");
}

#[test]
fn the_same_arrival_inside_sensor_range_is_defended_against() {
    let r = arrival(v(-4000, -1300));
    assert!(r.seen > 0, "{r:?}");
    assert!(r.attacks > 0, "the AI defends against a seen intruder by its base: {r:?}");
}
