//! View rows for the Roots loader's freighter, resource node, field and orbital station names
//! (#2028 batch R3, part 2). The loader reads raw engine fields (its source and binary, read
//! statically); these rows give the state STA64 keeps for each. They are presentation of sim
//! state for mission scripts, outside the digest.

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed};

use crate::economy::RESOURCES;
use crate::Sim;

/// Everything below, each list ascending id.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MissionObjectsView {
    pub freighters: Vec<FreighterRow>,
    pub nodes: Vec<NodeRow>,
    pub fields: Vec<FieldRow>,
    pub orbitals: Vec<OrbitalRow>,
    /// How many holding beams hold each unit now.
    pub holding_beams: Vec<(EntityId, u32)>,
}

/// A mining freighter's hold and job (`Freighter`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreighterRow {
    pub id: EntityId,
    /// The stock slot the hold counts as (dilithium 0 to biomatter 3).
    pub resource: u8,
    pub amount: Fixed,
    /// Its hold for each stock slot, 0 for a resource it cannot carry.
    pub holds: [Fixed; RESOURCES],
    /// The resource node of its job.
    pub source: Option<EntityId>,
    /// The station whose berth it is bound for or waits at.
    pub station: Option<EntityId>,
    /// On its way to a station to unload, not yet in the station's line.
    pub dropping_off: bool,
}

/// A resource node (`ResourceInterface`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeRow {
    pub id: EntityId,
    /// Never depletes: the data's `infinite`, or what a mission wrote.
    pub infinite: bool,
    /// The freighter working it now.
    pub miner: Option<EntityId>,
    /// The finished orbital station on its orbit.
    pub orbital: Option<EntityId>,
}

/// What a field object is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldKind {
    IonStorm,
    UtritiumBall,
}

/// An ion storm or utritium ball a special weapon made (`IonStorm`, `UtritiumBall`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldRow {
    pub id: EntityId,
    pub kind: FieldKind,
    /// A storm's phase as the loader numbers it (`IonStorm.State`): Closing 1 while it shrinks,
    /// Open 2 while it holds, Opening 3 while it grows. 0 for a ball.
    pub state: u8,
    /// Seconds left: a storm's hold (all of it while it grows, 0 once it shrinks), a ball's life.
    pub time_left: Fixed,
}

/// A finished orbital station on its planet's orbit (`PlanetMiningBase`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrbitalRow {
    pub id: EntityId,
    pub planet: EntityId,
    /// Its bearing from the planet's centre, radians in (-pi, pi]: the position is the centre
    /// plus the orbit radius times (sin, cos) of it in X and Z.
    pub bearing: Fixed,
}

impl MissionObjectsView {
    pub fn freighter(&self, id: EntityId) -> Option<&FreighterRow> {
        self.freighters.binary_search_by_key(&id, |r| r.id).ok().map(|i| &self.freighters[i])
    }

    pub fn node(&self, id: EntityId) -> Option<&NodeRow> {
        self.nodes.binary_search_by_key(&id, |r| r.id).ok().map(|i| &self.nodes[i])
    }

    pub fn field(&self, id: EntityId) -> Option<&FieldRow> {
        self.fields.binary_search_by_key(&id, |r| r.id).ok().map(|i| &self.fields[i])
    }

    pub fn orbital(&self, id: EntityId) -> Option<&OrbitalRow> {
        self.orbitals.binary_search_by_key(&id, |r| r.id).ok().map(|i| &self.orbitals[i])
    }

    /// Live holding beams on `id`.
    pub fn holding_beams(&self, id: EntityId) -> u32 {
        self.holding_beams.binary_search_by_key(&id, |r| r.0).map_or(0, |i| self.holding_beams[i].1)
    }
}

impl Sim {
    pub(crate) fn mission_objects_view(&self) -> MissionObjectsView {
        let Some(db) = self.content.as_deref() else { return MissionObjectsView::default() };
        let orbitals = crate::production::orbit::orbital_rows(db, &self.units);
        let nodes = self.economy.node_script_rows(db, &self.units, &orbitals);
        MissionObjectsView {
            freighters: self.economy.freighter_rows(db, &self.units),
            nodes,
            fields: self.specials.field_rows(db, &self.units, self.clock),
            orbitals,
            holding_beams: self.specials.holding_beam_counts(&self.units),
        }
    }
}
