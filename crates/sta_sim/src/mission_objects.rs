//! View rows for the Roots loader's freighter, resource node, field, orbital station, nebula and
//! wormhole names (#2028 batch R3, part 2). The loader reads raw engine fields (its source and
//! binary, read statically); these rows give the state STA64 keeps for each. The rows are
//! presentation of sim state for mission scripts, outside the digest.
//!
//! [`ScriptObjects`] keeps engine fields a mission may write and read back: a wormhole's display
//! name (which the map file gives first), an orbital station's holding beam count, which stops its
//! orbiting while it is one or more ([`crate::production::orbit`]), and a nebula's building switch.
//! They are saved and hashed (once any is set), so a load reads them back.
//!
//! The building switch blocks and allows nothing: the engine copies it from the class
//! (`canWeBuildInHere`) into the object and asks the object's copy only while it registers the
//! new nebula's ground in the station grid, before any script holds the object. A later write is
//! read back and changes no building site (read from the executable, static).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed};

use crate::command::ScriptObjectWrite;
use crate::economy::RESOURCES;
use crate::view::UnitFlags;
use crate::world::{Entities, Fnv};
use crate::Sim;

/// The longest wormhole display name the engine's buffer keeps, bytes (read from the executable,
/// static).
pub const GATE_NAME_BYTES: usize = 127;

/// The largest holding beam count a script write keeps either way (STA64's bound).
const BEAM_LIMIT: i64 = 1_000_000_000;

/// The class label of the engine's wormhole gates, which carry the display name a script
/// writes (read from the executable and the Roots loader, static).
const WORMHOLE_CLASS: &str = "wormhole_obj";
/// The class label of the engine's nebula objects, which carry the building switch a script
/// writes (read from the executable and the Roots loader, static).
const NEBULA_CLASS: &str = "nebula_obj";

/// Which field of [`ScriptObjects`] a row is in.
#[derive(Clone, Copy)]
enum Field {
    GateName,
    HoldingBeams,
    AllowConstruction,
}

/// Whether a unit of `def` carries the engine field: a name on a wormhole, holding beams on an
/// orbital station, a building switch on a nebula.
fn carries(def: &sta_content::UnitDef, field: Field) -> bool {
    match field {
        Field::GateName => def.class.0.eq_ignore_ascii_case(WORMHOLE_CLASS),
        Field::HoldingBeams => crate::production::orbit::is_orbital(def),
        Field::AllowConstruction => def.class.0.eq_ignore_ascii_case(NEBULA_CLASS),
    }
}

/// The definition of a live unit that is not dying.
fn live_def<'a>(units: &Entities, db: &'a sta_content::ContentDb, id: EntityId) -> Option<&'a sta_content::UnitDef> {
    units.get(id).filter(|u| !u.flags.contains(UnitFlags::DYING)).and_then(|u| db.unit(u.def))
}

/// Engine fields missions wrote, by unit, each ascending id. A wormhole's name also starts as the
/// one its map gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ScriptObjects {
    gate_names: BTreeMap<EntityId, Vec<u8>>,
    /// The written holding beam count less the live beams at the write: later beams add to it.
    beam_offsets: BTreeMap<EntityId, i64>,
    /// Read back only: no building site asks it (see the module's head).
    nebula_build: BTreeMap<EntityId, bool>,
}

/// The snapshot record of [`ScriptObjects`].
pub(crate) type ScriptObjectRows = (Vec<(EntityId, Vec<u8>)>, Vec<(EntityId, i64)>, Vec<(EntityId, bool)>);

/// A wormhole name as the engine's buffer holds it: the bytes up to the first NUL (the engine copies a
/// C string), then at most [`GATE_NAME_BYTES`] of them, cut byte-exact, so a character split at the cut
/// stays split. The engine's copy has no bound and a longer name runs past its 128-byte buffer; STA64
/// keeps what fits (read from the loader source and the executable, static).
pub fn cut_bytes(name: &[u8]) -> Vec<u8> {
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len()).min(GATE_NAME_BYTES);
    name[..end].to_vec()
}

impl ScriptObjects {
    pub(crate) fn is_empty(&self) -> bool {
        self.gate_names.is_empty() && self.beam_offsets.is_empty() && self.nebula_build.is_empty()
    }

    /// Rows of units that are dying or gone go with them (at the end of each update, so a
    /// snapshot holds none).
    pub(crate) fn retain_live(&mut self, units: &Entities) {
        if self.is_empty() {
            return;
        }
        let live = |id: &EntityId| units.get(*id).is_some_and(|u| !u.flags.contains(UnitFlags::DYING));
        self.gate_names.retain(|id, _| live(id));
        self.beam_offsets.retain(|id, _| live(id));
        self.nebula_build.retain(|id, _| live(id));
    }

    /// The rows of a unit that is removed go with it.
    pub(crate) fn forget(&mut self, id: EntityId) {
        self.gate_names.remove(&id);
        self.beam_offsets.remove(&id);
        self.nebula_build.remove(&id);
    }

    pub(crate) fn rows(&self) -> ScriptObjectRows {
        let ScriptObjects { gate_names, beam_offsets, nebula_build } = self;
        (
            gate_names.iter().map(|(&id, n)| (id, n.clone())).collect(),
            beam_offsets.iter().map(|(&id, &n)| (id, n)).collect(),
            nebula_build.iter().map(|(&id, &on)| (id, on)).collect(),
        )
    }

    /// Restore [`ScriptObjects::rows`]; `None` for rows out of order, of a unit that is gone,
    /// dying or of a class without the field, or for a name or count past what is kept.
    pub(crate) fn restore(rows: ScriptObjectRows, units: &Entities, db: Option<&sta_content::ContentDb>) -> Option<ScriptObjects> {
        let (names, beams, build) = rows;
        let ordered = |ids: &mut dyn Iterator<Item = EntityId>, field: Field| {
            let ids: Vec<EntityId> = ids.collect();
            ids.windows(2).all(|w| w[0] < w[1])
                && ids.iter().all(|&id| db.and_then(|db| live_def(units, db, id)).is_some_and(|def| carries(def, field)))
        };
        let valid = ordered(&mut names.iter().map(|r| r.0), Field::GateName)
            && ordered(&mut beams.iter().map(|r| r.0), Field::HoldingBeams)
            && ordered(&mut build.iter().map(|r| r.0), Field::AllowConstruction)
            && names.iter().all(|r| r.1.len() <= GATE_NAME_BYTES && !r.1.contains(&0))
            && beams.iter().all(|r| r.1.abs() <= 2 * BEAM_LIMIT);
        valid.then(|| ScriptObjects {
            gate_names: names.into_iter().collect(),
            beam_offsets: beams.into_iter().collect(),
            nebula_build: build.into_iter().collect(),
        })
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("script-objects-v1");
        h.u64(self.gate_names.len() as u64);
        for (id, name) in &self.gate_names {
            h.u64(u64::from(id.0));
            h.bytes(name);
        }
        h.u64(self.beam_offsets.len() as u64);
        for (id, n) in &self.beam_offsets {
            h.u64(u64::from(id.0));
            h.u64(*n as u64);
        }
        h.u64(self.nebula_build.len() as u64);
        for (id, on) in &self.nebula_build {
            h.u64(u64::from(id.0));
            h.u64(u64::from(*on));
        }
    }
}

/// Everything below, each list ascending id.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MissionObjectsView {
    pub freighters: Vec<FreighterRow>,
    pub nodes: Vec<NodeRow>,
    pub fields: Vec<FieldRow>,
    pub orbitals: Vec<OrbitalRow>,
    /// The holding beam count scripts read on each unit: the live beams, plus what a script's
    /// write set it to less the beams live at the write.
    pub holding_beams: Vec<(EntityId, i64)>,
    /// Wormhole display names, bytes as stored: the map's, or what a script wrote over it. A
    /// wormhole with no row has none ("").
    #[serde(default)]
    pub gate_names: Vec<(EntityId, Vec<u8>)>,
    /// Nebula building switches scripts wrote.
    #[serde(default)]
    pub nebula_build: Vec<(EntityId, bool)>,
    /// The race each planet last lived under (`colony::last_race`): its holder's, or the one before while that
    /// one's people leave. A planet nobody ever held has no row.
    #[serde(default)]
    pub last_races: Vec<(EntityId, String)>,
    /// Fields scripts wrote that nothing else holds (`script_fields`).
    #[serde(default)]
    pub script: crate::script_fields::ScriptFieldsView,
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

/// An ion storm a special weapon made or a utritium ball (`IonStorm`, `UtritiumBall`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldRow {
    pub id: EntityId,
    pub kind: FieldKind,
    /// A storm's phase as the loader numbers it (`IonStorm.State`): Closing 1 while it shrinks,
    /// Open 2 while it holds, Opening 3 while it grows. 0 for a ball.
    pub state: u8,
    /// Seconds left: a storm's hold (all of it while it grows, 0 once it shrinks), a ball's life.
    pub time_left: Fixed,
    /// A ball's owner: the live ship whose weapon made it, traced back through balls (the Roots
    /// loader's `UtritiumBall.owner`; read from the executable, static). `None` for a storm,
    /// for a ball no weapon made, and when that ship is gone.
    #[serde(default)]
    pub owner: Option<EntityId>,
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

    /// The holding beam count of `id` as scripts read it.
    pub fn holding_beams(&self, id: EntityId) -> i64 {
        self.holding_beams.binary_search_by_key(&id, |r| r.0).map_or(0, |i| self.holding_beams[i].1)
    }

    /// The display name of the wormhole `id`: the map's, or what a script wrote over it.
    pub fn gate_name(&self, id: EntityId) -> Option<&[u8]> {
        self.gate_names.binary_search_by_key(&id, |r| r.0).ok().map(|i| self.gate_names[i].1.as_slice())
    }

    /// The building switch a script wrote on the nebula `id`.
    pub fn nebula_build(&self, id: EntityId) -> Option<bool> {
        self.nebula_build.binary_search_by_key(&id, |r| r.0).ok().map(|i| self.nebula_build[i].1)
    }

    /// The race the planet `id` last lived under.
    pub fn last_race(&self, id: EntityId) -> Option<&str> {
        self.last_races.binary_search_by_key(&id, |r| r.0).ok().map(|i| self.last_races[i].1.as_str())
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
            fields: self.mission_field_rows(db),
            orbitals,
            holding_beams: self.holding_beam_rows(),
            gate_names: self.script_objects.gate_names.iter().map(|(&id, n)| (id, n.clone())).collect(),
            nebula_build: self.script_objects.nebula_build.iter().map(|(&id, &on)| (id, on)).collect(),
            last_races: self.last_races.races(),
            script: self.script_fields_view(),
        }
    }

    /// Live holding beams plus the written offsets, ascending id.
    fn holding_beam_rows(&self) -> Vec<(EntityId, i64)> {
        let mut rows: BTreeMap<EntityId, i64> = self.specials.holding_beam_counts(&self.units).into_iter().map(|(id, n)| (id, i64::from(n))).collect();
        for (&id, &offset) in &self.script_objects.beam_offsets {
            *rows.entry(id).or_insert(0) += offset;
        }
        rows.into_iter().collect()
    }

    /// The units whose holding beam count is one or more, live beams and a script's write together,
    /// ascending id.
    pub(crate) fn held_by_beams(&self) -> Vec<EntityId> {
        self.holding_beam_rows().into_iter().filter(|r| r.1 >= 1).map(|r| r.0).collect()
    }

    /// The display names the map gives its wormholes (`MapDef::wormhole_names`); `placed` is the
    /// entity each map object became. The engine keeps one name buffer per wormhole: the map
    /// file's, which a script write replaces; no class or string-table name stands in for a
    /// missing one (read from the executable and the Roots loader source, static).
    pub(crate) fn name_map_wormholes(&mut self, names: &[sta_content::WormholeName], placed: &[Option<EntityId>]) {
        let Some(db) = self.content.clone() else { return };
        for n in names {
            let Some(id) = placed.get(n.gate as usize).copied().flatten() else { continue };
            if live_def(&self.units, &db, id).is_some_and(|def| carries(def, Field::GateName)) {
                self.script_objects.gate_names.insert(id, cut_bytes(&n.name));
            }
        }
    }

    /// `Edit::ScriptObject`: a wormhole's display name (cut to what the engine keeps), an
    /// orbital station's holding beam count, a nebula's building switch. False for a live unit
    /// of another class and for anything gone or dying.
    pub(crate) fn edit_script_object(&mut self, id: EntityId, write: &ScriptObjectWrite) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let Some(def) = live_def(&self.units, &db, id) else { return false };
        match write {
            ScriptObjectWrite::GateName(name) if carries(def, Field::GateName) => {
                self.script_objects.gate_names.insert(id, cut_bytes(name));
            }
            ScriptObjectWrite::HoldingBeams(count) if carries(def, Field::HoldingBeams) => {
                let live = i64::from(self.specials.holding_beam_counts(&self.units).iter().find(|r| r.0 == id).map_or(0, |r| r.1));
                self.script_objects.beam_offsets.insert(id, (*count).clamp(-BEAM_LIMIT, BEAM_LIMIT) - live);
            }
            ScriptObjectWrite::AllowConstruction(on) if carries(def, Field::AllowConstruction) => {
                self.script_objects.nebula_build.insert(id, *on);
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
#[path = "mission_objects_tests.rs"]
mod tests;
