//! The repair parts of the mission rows (#2028 batch R2): a yard's line and the ship it is
//! repairing, a repair ship's target. Made-up fixture names (the fake content); the queue state
//! is written by hand (the repair itself is tested in `service_tests`).

use std::collections::BTreeMap;
use std::sync::Arc;

use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::*;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::ProducerRow;

fn at(x: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO }
}

/// A yard at the origin and cruisers at `xs`, all of player 0 (fake content, its own profile).
fn world(xs: &[i32]) -> (Sim, EntityId, Vec<EntityId>) {
    let db = Arc::new(sta_content::fake::db());
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() });
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(0), at(0), ahead).unwrap();
    let ships = xs.iter().map(|&x| sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), at(x), ahead).unwrap()).collect();
    (sim, yard, ships)
}

fn rows(sim: &Sim) -> BTreeMap<EntityId, ProducerRow> {
    let mut rows = BTreeMap::new();
    sim.fill_repair_rows(sim.content.as_deref().unwrap(), &mut rows);
    rows
}

#[test]
fn the_ship_docked_at_the_repair_berth_is_the_one_being_repaired() {
    let (mut sim, yard, ships) = world(&[3000, 4000]);
    let [a, b] = ships[..] else { unreachable!() };
    sim.repairs.push(yard, a);
    sim.repairs.push(yard, b);
    sim.repairs.set_motion(a, yard, DockMotion::Aligning { start: at(3000), heading: (Fixed::ZERO, Fixed::ONE), t: Fixed::ZERO });
    let row = rows(&sim)[&yard].clone();
    assert_eq!((row.repairing, row.repair_line), (None, vec![a, b]), "still on its way in");
    sim.repairs.set_motion(a, yard, DockMotion::Docked);
    assert_eq!(rows(&sim)[&yard].repairing, Some(a));
}

#[test]
fn without_a_berth_the_head_within_the_dock_reach_is_repaired() {
    let (mut sim, yard, ships) = world(&[3000, 0]);
    let [far, near] = ships[..] else { unreachable!() };
    sim.repairs.push(yard, far);
    sim.repairs.push(yard, near);
    assert_eq!(rows(&sim)[&yard].repairing, None, "the head is far off; the next in line does not count");
    sim.repairs.end(far);
    assert_eq!(rows(&sim)[&yard].repairing, Some(near));
}

#[test]
fn a_repair_ship_row_names_its_target() {
    let (mut sim, _, ships) = world(&[3000, 4000]);
    sim.repairs.set_beam(ships[0], ships[1], false);
    assert_eq!(rows(&sim)[&ships[0]].repair_target, Some(ships[1]));
}
