//! The nodes of a craft's model that follow its state: the parts under the system nodes and `crew`, and `lights`.
//!
//! [`mark`] finds them once, when the model is built, and leaves a [`StateNode`] on each; [`show_damage`] sets their
//! visibility when the unit's [`SystemsOff`] or [`CrewState`] changes. Rules and grades: [`StateNode`].

use bevy::prelude::*;
use sta_assets::model::Model;
use sta_content::{ContentDb, Profile};
use sta_sim::{EntityId, Fixed, UnitView, WorldView};

use super::SystemsOff;
use crate::render::construction::ConstructionDecor;
use crate::render::model_scene::SpawnStats;

/// What a node of a craft's model shows by. A node with a hidden node above it is hidden with it.
///
/// The `damage` node that the system nodes and `crew` usually sit in is none: what hangs directly under it is
/// always drawn (measured in Armada II, Fleet Operations 4 and Roots; Armada I read from the executable, static).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateNode {
    /// A part directly below a system node (`engines`, `target` for weapons, `shields`, `life`, `sensors`), by the
    /// system's bit in [`SystemsOff`]: shows while that system is offline, whatever the hull. The system node itself has
    /// no switch ([`Model::system_nodes`]): a hull part of that name is always drawn. Grade: measured on a ship for all five in
    /// Armada II, for engines and weapons in Fleet Operations 4 and for engines in Roots, all five on a derelict in
    /// Armada I and Fleet Operations 4; the rest read from the executables, static.
    System(u8),
    /// The part of `crew` with this number ([`crew_parts`]): shows by [`CrewState::part_shown`].
    CrewPart(u8),
    /// The `lights` node (running lights): hidden while the craft is derelict. Measured in Armada I and Fleet
    /// Operations 4; Armada II, Fleet Operations 3 and Roots read from the executables, static. The original also
    /// hides it at its lowest graphics detail, which STA64 does not have.
    Lights,
}

/// The crew of a unit as its model shows it. A root without it has a full crew.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct CrewState {
    /// Crew now over full crew, at most 1; 1 for a unit that counts as fully crewed ([`CrewRule`]).
    pub share: f32,
    /// The crew share the parts under `crew` count against: the `crewYellowStatus` of the unit's race, for a starbase
    /// a part of it ([`CrewRule`]).
    pub threshold: f64,
    /// Crew below one on a unit that has crew.
    pub derelict: bool,
}

/// `crewYellowStatus` of a race that does not set it (read from the executables, static).
const DEFAULT_CREW_YELLOW: f32 = 0.5;

/// How a game takes a unit's crew for the parts under `crew`. Read from the executables, static; not measured.
struct CrewRule {
    /// The part of `crewYellowStatus` a class with `classLabel` `starbase` counts against. The factor is fixed in the
    /// engine, for that class alone and for these parts alone: crew colours, reload and repair take the race's value.
    starbase: f64,
    /// Whether a class with `crewCost` 0 counts as fully crewed whatever its `maximumCrew`.
    asks_the_crew_cost: bool,
}

impl CrewRule {
    fn of(profile: Profile) -> CrewRule {
        match profile {
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => CrewRule { starbase: 0.19, asks_the_crew_cost: true },
            // Armada I has neither rule. Ours for Native: the same, by the crew maximum alone.
            Profile::Sta1Classic | Profile::Native => CrewRule { starbase: 1.0, asks_the_crew_cost: false },
        }
    }
}

impl Default for CrewState {
    fn default() -> Self {
        CrewState { share: 1.0, threshold: f64::from(DEFAULT_CREW_YELLOW), derelict: false }
    }
}

impl CrewState {
    pub fn of(view: &WorldView, content: Option<&ContentDb>, unit: &UnitView) -> CrewState {
        let class = content.and_then(|db| Some((CrewRule::of(db.profile()), db.unit(unit.def)?)));
        let share = match unit.crew {
            Some(_) if class.as_ref().is_some_and(|(rule, def)| rule.asks_the_crew_cost && def.crew == Fixed::ZERO) => 1.0,
            Some([now, max]) if max > Fixed::ZERO => (now.to_f32() / max.to_f32()).min(1.0),
            _ => 1.0,
        };
        let part = class.filter(|(_, def)| def.class.0 == "starbase").map_or(1.0, |(rule, _)| rule.starbase);
        CrewState { share, threshold: f64::from(crew_yellow(view, content, unit.id)) * part, derelict: crate::render::fx::stock_shields_down::derelict(unit) }
    }

    /// Whether the crew part numbered `part` shows: hidden while the crew share over [`Self::threshold`],
    /// plus a step of 0.2 per part before it, reaches 1. With 0.5 the parts appear below 50, 40, 30, 20 and 10 % crew;
    /// a sixth never does. Summed up step by step in single precision, as the original does, so the last bit falls
    /// the same way. With a threshold of 0 no part shows until the crew is gone, then every one does.
    /// Grade: measured in Armada I and Fleet Operations 4, a value of 0 read from the Armada II executable, static;
    /// the other games read from the executables, static.
    pub fn part_shown(&self, part: u8) -> bool {
        const STEP: f32 = 0.2;
        let sum = (0..part).fold((f64::from(self.share) / self.threshold) as f32, |sum, _| sum + STEP);
        // 0 / 0 is no number and hides nothing.
        sum < 1.0 || sum.is_nan()
    }
}

/// `crewYellowStatus` of the unit's own race (not its owner's: a captured ship keeps its race).
fn crew_yellow(view: &WorldView, content: Option<&ContentDb>, id: EntityId) -> f32 {
    content
        .and_then(|db| db.rules().race_repair_of(crate::render::race_colours::unit_race(view, db, id)?)?.crew_yellow_status)
        .map_or(DEFAULT_CREW_YELLOW, Fixed::to_f32)
}

/// The system a model's system node stands for, as an index into the view's system
/// order (engines, weapons, shields, life support, sensors).
fn node_system(name: &str) -> Option<u8> {
    const NODES: [(&str, u8); 5] = [("engines", 0), ("target", 1), ("shields", 2), ("life", 3), ("sensors", 4)];
    NODES.iter().find(|(n, _)| name.eq_ignore_ascii_case(n)).map(|&(_, i)| i)
}

/// The nodes under `crew` with their numbers in the order they appear as crew is lost.
///
/// - Armada II, Fleet Operations and Roots: [`Model::crew_parts`], from 0. The Native profile follows by STA64's own
///   choice.
/// - Armada I counts the `crew` node itself as 0, so everything appears one step later and a fifth part never does.
///   The original switches only the first child of each node, and its files are chains; that parts side by side share a
///   number there is STA64's own rule (not measured).
fn crew_parts(profile: Profile, model: &Model) -> Vec<(usize, u8)> {
    let number = |n: usize| u8::try_from(n).unwrap_or(u8::MAX);
    match profile {
        Profile::Sta1Classic => model.crew_node().map(|node| (node, 0)).into_iter().chain(model.crew_depths().into_iter().map(|(node, depth)| (node, number(depth)))).collect(),
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native => {
            model.crew_parts().into_iter().enumerate().map(|(part, node)| (node, number(part))).collect()
        }
    }
}

/// Leave a [`StateNode`] on each node of a craft's new model that has one (`spawned`: what spawning it returned).
/// For a model spawned with [`crate::render::model_scene::DamageNodes::Live`] only. The parts of `crew` start hidden and take no part in a
/// building's reveal; `lights` starts shown and does.
pub fn mark(commands: &mut Commands, profile: Profile, model: &Model, spawned: &SpawnStats) {
    let entity = |node: usize| spawned.nodes.get(node).copied().flatten();
    for node in model.system_nodes() {
        let Some(bit) = node_system(&model.nodes[node].name) else { continue };
        for part in model.nodes[node].children.iter().filter_map(|&n| entity(n)) {
            commands.entity(part).insert(StateNode::System(bit));
        }
    }
    for (e, part) in crew_parts(profile, model).into_iter().filter_map(|(n, part)| Some((entity(n)?, part))) {
        commands.entity(e).insert((StateNode::CrewPart(part), Visibility::Hidden)).remove::<ConstructionDecor>();
    }
    if let Some(lights) = model.lights_node().and_then(entity) {
        commands.entity(lights).insert(StateNode::Lights);
    }
}

/// Whether `node` shows on a unit with these systems offline and this crew. A node that follows no state always does.
pub fn shown(node: Option<&StateNode>, off: Option<&SystemsOff>, crew: Option<&CrewState>) -> bool {
    match node {
        None => true,
        Some(&StateNode::System(bit)) => off.is_some_and(|off| off.0 & (1 << bit) != 0),
        Some(&StateNode::CrewPart(part)) => crew.is_some_and(|crew| crew.part_shown(part)),
        Some(StateNode::Lights) => !crew.is_some_and(|crew| crew.derelict),
    }
}

/// Show and hide the [`StateNode`]s of each unit whose systems, crew or model changed.
#[allow(clippy::type_complexity)]
pub fn show_damage(
    units: Query<(Entity, Option<&SystemsOff>, Option<&CrewState>), Or<(Changed<SystemsOff>, Changed<CrewState>, Changed<Children>)>>,
    children: Query<&Children>,
    mut nodes: Query<(&StateNode, &mut Visibility)>,
) {
    for (unit, off, crew) in &units {
        for d in children.iter_descendants(unit) {
            let Ok((node, mut visibility)) = nodes.get_mut(d) else { continue };
            visibility.set_if_neq(if shown(Some(node), off, crew) { Visibility::Inherited } else { Visibility::Hidden });
        }
    }
}
