//! Engine fields the Roots loader's names write and read back that no other state of STA64 holds
//! (`resources.crew` and `.officers` of a node, the colonist counters of a colony ship without an
//! order, `Planet.hasShields`, the hold of a storm no weapon made), with the two things a script
//! reads that a match must keep for them: the key of the goods each freighter took aboard and the
//! default rally point each yard took. All follow the loader's source and the engine fields it
//! reaches (read from the loader source and the executable, static).
//!
//! Saved, and in the digest once anything differs from what the match would work out anyway.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::Profile;
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

use crate::command::{ColonyCounter, ScriptObjectWrite};
use crate::view::UnitFlags;
use crate::world::{EntityKind, Fnv};
use crate::Sim;

/// The largest value kept for a script's write (STA64's bound).
const LIMIT: i32 = 1_000_000_000;
/// The class label of the engine's planets.
const PLANET_CLASS: &str = "planet";
/// The class label of the engine's colony ships.
const COLONY_CLASS: &str = "colony";

/// What scripts wrote, by unit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ScriptFields {
    /// A resource node's crew and officers.
    staff: BTreeMap<EntityId, [Fixed; 2]>,
    /// `colonists`, `initialColonists` and `initialPopulation` of a colony ship without an order.
    colony: BTreeMap<EntityId, [Fixed; 3]>,
    /// Planets whose shield flag a script set; `true` once the planet had people since.
    shields: BTreeMap<EntityId, bool>,
    /// The steps a storm no weapon made holds, in place of its class's.
    pub(crate) storm_holds: BTreeMap<EntityId, u64>,
}

/// The snapshot record: the written fields, the goods keys and the kept rally points.
pub(crate) type Rec = (ScriptFields, Vec<(EntityId, String)>, Vec<(EntityId, PlayerId, Vec3)>);

/// What scripts read of [`ScriptFields`] and the goods keys, each list ascending id.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptFieldsView {
    pub staff: Vec<(EntityId, [Fixed; 2])>,
    pub colony: Vec<(EntityId, [Fixed; 3])>,
    pub shields: Vec<EntityId>,
    /// The key of the goods in each freighter's hold.
    pub goods: Vec<(EntityId, String)>,
}

fn find<T>(rows: &[(EntityId, T)], id: EntityId) -> Option<&T> {
    rows.binary_search_by_key(&id, |r| r.0).ok().map(|i| &rows[i].1)
}

impl ScriptFieldsView {
    /// A node's written crew and officers.
    pub fn staff(&self, id: EntityId) -> Option<[Fixed; 2]> {
        find(&self.staff, id).copied()
    }

    /// The written colonist counters of a colony ship without an order.
    pub fn colony(&self, id: EntityId) -> Option<[Fixed; 3]> {
        find(&self.colony, id).copied()
    }

    pub fn shields(&self, id: EntityId) -> bool {
        self.shields.binary_search(&id).is_ok()
    }

    pub fn goods(&self, id: EntityId) -> Option<&str> {
        find(&self.goods, id).map(String::as_str)
    }
}

/// Whether a script of `profile` can ask for the goods a freighter hauls; where none can, no key is kept.
pub(crate) fn keeps_goods_keys(profile: Profile) -> bool {
    match profile {
        Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Native => false,
    }
}

impl ScriptFields {
    pub(crate) fn is_empty(&self) -> bool {
        self.staff.is_empty() && self.colony.is_empty() && self.shields.is_empty() && self.storm_holds.is_empty()
    }

    pub(crate) fn forget(&mut self, id: EntityId) {
        self.staff.remove(&id);
        self.colony.remove(&id);
        self.shields.remove(&id);
        self.storm_holds.remove(&id);
    }

    fn ids(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.staff.keys().chain(self.colony.keys()).chain(self.shields.keys()).chain(self.storm_holds.keys()).copied()
    }

    fn hash_into(&self, h: &mut Fnv) {
        h.u64(self.staff.len() as u64);
        for (id, v) in &self.staff {
            h.u64(u64::from(id.0));
            v.iter().for_each(|x| h.u64(x.to_bits() as u64));
        }
        h.u64(self.colony.len() as u64);
        for (id, v) in &self.colony {
            h.u64(u64::from(id.0));
            v.iter().for_each(|x| h.u64(x.to_bits() as u64));
        }
        h.u64(self.shields.len() as u64);
        for (id, had) in &self.shields {
            h.u64(u64::from(id.0));
            h.u64(u64::from(*had));
        }
        h.u64(self.storm_holds.len() as u64);
        for (id, hold) in &self.storm_holds {
            h.u64(u64::from(id.0));
            h.u64(*hold);
        }
    }
}

impl Sim {
    /// A live unit that is not dying, with its definition.
    fn field_unit(&self, id: EntityId) -> Option<&sta_content::UnitDef> {
        let u = self.units.get(id).filter(|u| !u.flags.contains(UnitFlags::DYING))?;
        self.content.as_deref()?.unit(u.def)
    }

    /// `ScriptObjectWrite::NodeStaff` and `PlanetShields`.
    pub(crate) fn edit_script_field(&mut self, id: EntityId, write: &ScriptObjectWrite) -> bool {
        let Some(def) = self.field_unit(id) else { return false };
        match *write {
            ScriptObjectWrite::NodeStaff { officers, amount } if EntityKind::mineable_def(def) => {
                let row = self.script_fields.staff.entry(id).or_default();
                row[usize::from(officers)] = amount.max(Fixed::ZERO).min(Fixed::from_int(LIMIT));
            }
            ScriptObjectWrite::PlanetShields(on) if def.class.0.eq_ignore_ascii_case(PLANET_CLASS) => {
                if on {
                    self.script_fields.shields.insert(id, self.planet_peopled(id));
                } else {
                    self.script_fields.shields.remove(&id);
                }
            }
            _ => return false,
        }
        true
    }

    /// `Edit::ColonyShip`: the counter of the ship's order, or the ship's own field while it has none.
    pub(crate) fn edit_colony_counter(&mut self, id: EntityId, counter: ColonyCounter, value: Fixed) -> bool {
        if self.colonies.edit_ship(id, counter, value) {
            return true;
        }
        if !self.field_unit(id).is_some_and(|d| d.class.0.eq_ignore_ascii_case(COLONY_CLASS)) {
            return false;
        }
        let limit = Fixed::from_int(LIMIT);
        let (slot, kept) = match counter {
            ColonyCounter::Colonists => (0, value.max(Fixed::ZERO).min(limit)),
            ColonyCounter::InitialColonists => (1, value.max(Fixed::ZERO).min(limit)),
            ColonyCounter::InitialPopulation => (2, value.max(-limit).min(limit)),
        };
        self.script_fields.colony.entry(id).or_default()[slot] = kept;
        true
    }

    fn planet_peopled(&self, id: EntityId) -> bool {
        self.colonies.row(id).is_some_and(|r| r.population > Fixed::ZERO)
    }

    /// At the end of each update: rows of units that are dying or gone go with them, an order takes
    /// over a ship's counters, and a planet that loses its last people loses its shield flag (the
    /// engine clears it as it sets the population to nothing). Yards that have no rally point kept
    /// for their owner take one.
    pub(crate) fn settle_script_fields(&mut self) {
        if !self.script_fields.is_empty() {
            let units = &self.units;
            let gone: Vec<EntityId> = self.script_fields.ids().filter(|&id| !units.get(id).is_some_and(|u| !u.flags.contains(UnitFlags::DYING))).collect();
            gone.into_iter().for_each(|id| self.script_fields.forget(id));
            let ordered: Vec<EntityId> = self.colonies.ship_views().iter().map(|r| r.id).collect();
            self.script_fields.colony.retain(|id, _| !ordered.contains(id));
            let planets: Vec<(EntityId, bool)> = self.script_fields.shields.iter().map(|(&id, &had)| (id, had)).collect();
            for (id, had) in planets {
                if self.planet_peopled(id) {
                    self.script_fields.shields.insert(id, true);
                } else if had {
                    self.script_fields.shields.remove(&id);
                }
            }
        }
        if let Some(db) = self.content.clone() {
            self.economy.retain_hauled(&self.units);
            self.production.keep_rallies(&db, &self.units, self.bounds);
        }
    }

    pub(crate) fn script_fields_view(&self) -> ScriptFieldsView {
        ScriptFieldsView {
            staff: self.script_fields.staff.iter().map(|(&id, &v)| (id, v)).collect(),
            colony: self.script_fields.colony.iter().map(|(&id, &v)| (id, v)).collect(),
            shields: self.script_fields.shields.keys().copied().collect(),
            goods: self.economy.hauled_rows(),
        }
    }

    /// Nothing is hashed until a script writes, a freighter takes goods aboard under a loader that
    /// can ask for them, or a yard's kept rally point is no longer the one it would take now.
    pub(crate) fn hash_script_fields(&self, h: &mut Fnv) {
        let goods = self.economy.hauled_rows();
        let moved = match self.content.as_deref() {
            Some(db) => self.production.moved_rallies(db, &self.units, self.bounds),
            None => Vec::new(),
        };
        if self.script_fields.is_empty() && goods.is_empty() && moved.is_empty() {
            return;
        }
        h.str("script-fields-v1");
        self.script_fields.hash_into(h);
        h.u64(goods.len() as u64);
        for (id, key) in goods {
            h.u64(u64::from(id.0));
            h.str(&key);
        }
        h.u64(moved.len() as u64);
        for (id, _, at) in moved {
            h.u64(u64::from(id.0));
            [at.x, at.y, at.z].iter().for_each(|v| h.u64(v.to_bits() as u64));
        }
    }

    pub(crate) fn script_fields_rec(&self) -> Rec {
        (self.script_fields.clone(), self.economy.hauled_rows(), self.production.kept_rally_rows())
    }

    /// `None` for a row of a unit that is gone, rows out of order, or an empty goods key.
    pub(crate) fn restore_script_fields(&mut self, rec: Rec) -> Option<()> {
        let (fields, goods, rallies) = rec;
        let live = |id: EntityId| self.units.contains(id);
        let ordered = |ids: Vec<EntityId>| ids.windows(2).all(|w| w[0] < w[1]) && ids.into_iter().all(live);
        let valid = fields.ids().all(live)
            && ordered(goods.iter().map(|r| r.0).collect())
            && ordered(rallies.iter().map(|r| r.0).collect())
            && goods.iter().all(|r| !r.1.is_empty());
        if !valid {
            return None;
        }
        self.script_fields = fields;
        self.economy.restore_hauled(goods);
        self.production.restore_kept_rallies(rallies);
        Some(())
    }
}

#[cfg(test)]
#[path = "script_fields_tests.rs"]
mod tests;
