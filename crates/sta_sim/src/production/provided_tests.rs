//! `buildItem#Provided`: a finished research station grants the research of its flagged slots
//! (invented names; the rule is read from the hooks, static).

use super::*;
use crate::command::{Command, CommandKind, Edit, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};
use sta_content::{ContentDb, DefRef, MapDef, ProvidedResearch, RepairAttachment, ResearchSlot, UnitDef};
use sta_core::TeamId;
use std::sync::Arc;

const HUMAN: PlayerId = PlayerId(0);
const COMPUTER: PlayerId = PlayerId(1);

fn game() -> Sim {
    let slot = |x: i32| ResearchSlot {
        node: format!("slot{x}"),
        reserved_for: None,
        pose: Some(RepairAttachment { origin: Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO }, axes: [Vec3::ZERO; 3] }),
    };
    let mut lab = UnitDef::new("fixture_lab", "research");
    lab.hull = Fixed::from_int(100);
    lab.build.ticks = 2;
    lab.build.list = vec![DefRef::new("fixture_pod_all"), DefRef::new("fixture_pod_ai")];
    lab.research_slots = vec![slot(10), slot(20), slot(30)];
    lab.stats.provided_research = vec![
        ProvidedResearch { item: "fixture_pod_ai".into(), ai_only: true },
        ProvidedResearch { item: "fixture_pod_all".into(), ai_only: false },
    ];
    let pod = |name: &str| {
        let mut pod = UnitDef::new(name, "pod");
        pod.hull = Fixed::from_int(100);
        pod
    };
    let mut yard = UnitDef::new("fixture_yard", "shipyard");
    yard.hull = Fixed::from_int(100);
    yard.build.list = vec![DefRef::new("fixture_lab")];
    let profile = sta_content::Profile::Fo3;
    let content = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .unit(lab).unit(pod("fixture_pod_all")).unit(pod("fixture_pod_ai")).unit(yard).build().unwrap());
    let seat = |id: PlayerId, control| PlayerSetup { id, team: TeamId(id.0), race: "fx".into(), control };
    Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content,
        players: vec![seat(HUMAN, Control::Human), seat(COMPUTER, Control::Ai("fixture".into()))],
        options: GameOptions::default(),
    })
}

fn key(sim: &Sim, name: &str) -> ContentKey {
    sim.content().unwrap().key(name).unwrap()
}

/// The pods `owner` holds after a yard of theirs builds a lab.
fn pods_after_building_a_lab(owner: PlayerId) -> (Vec<ContentKey>, EntityId, Sim) {
    let mut sim = game();
    let yard = sim.spawn_def(key(&sim, "fixture_yard"), owner, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Cargo(owner, 0, Fixed::from_int(100))) }]);
    let lab = key(&sim, "fixture_lab");
    sim.step(&[Command { player: owner, seq: 1, kind: CommandKind::Order(Order::Build { builder: yard, what: lab, at: None }) }]);
    let built = (0..10).find_map(|_| {
        sim.step(&[]).events.into_iter().find_map(|e| match e {
            SimEvent::Built { builder, id } if builder == yard => Some(id),
            _ => None,
        })
    }).expect("the lab was built");
    let mut pods: Vec<_> = sim.view().units.iter()
        .filter(|u| u.owner == owner && u.id != built && u.id != yard)
        .map(|u| u.def).collect();
    pods.sort();
    (pods, built, sim)
}

#[test]
fn a_finished_lab_grants_value_one_to_a_human_and_value_two_only_to_a_computer() {
    let (human, _, sim) = pods_after_building_a_lab(HUMAN);
    assert_eq!(human, vec![key(&sim, "fixture_pod_all")], "a person's lab: value 1 only");
    let (computer, lab, sim) = pods_after_building_a_lab(COMPUTER);
    let mut both = vec![key(&sim, "fixture_pod_all"), key(&sim, "fixture_pod_ai")];
    both.sort();
    assert_eq!(computer, both, "a computer's lab: values 1 and 2");
    // The grants are finished pods in the lab's slots, in grant order.
    let slots: Vec<_> = sim.production.research.iter().filter(|(_, link)| link.station == lab).map(|(_, link)| link.slot).collect();
    assert_eq!(slots.len(), 2);
    assert!(sim.view().units.iter().filter(|u| u.owner == COMPUTER && u.def != key(&sim, "fixture_yard")).all(|u| u.progress.is_none()));
}

#[test]
fn a_lab_placed_finished_grants_nothing() {
    let mut sim = game();
    let lab = sim.spawn_def(key(&sim, "fixture_lab"), COMPUTER, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.step(&[]);
    assert!(sim.view().units.iter().all(|u| u.id == lab), "only a finished construction grants");
}
