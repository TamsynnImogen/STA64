//! The display names and companion texts of single objects, by entity id.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::Resource;
use sta_sim::EntityId;

/// Entity id to authored display identity. Companion maps distinguish an absent override (inherit the ODF)
/// from a present empty string (show nothing). Written by `map` (a map's own names, read by
/// `ui::hud::instance_names`) and by `editor`.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct InstanceNames {
    names: Arc<HashMap<EntityId, String>>,
    captains: Arc<HashMap<EntityId, String>>,
    registries: Arc<HashMap<EntityId, String>>,
}

impl InstanceNames {
    pub fn from_names(names: HashMap<EntityId, String>) -> InstanceNames {
        InstanceNames { names: Arc::new(names), ..Default::default() }
    }

    pub fn get(&self, id: EntityId) -> Option<&str> {
        self.names.get(&id).map(String::as_str)
    }

    /// Replace authored identity fields for one live object. `None` for the name
    /// preserves its map-provided value; `None` for companions restores the ODF.
    pub fn set_overrides(
        &mut self,
        id: EntityId,
        name: Option<&str>,
        captain: Option<&str>,
        registry: Option<&str>,
    ) {
        if let Some(name) = name {
            let names = Arc::make_mut(&mut self.names);
            if name.trim().is_empty() {
                names.remove(&id);
            } else {
                names.insert(id, name.trim().to_owned());
            }
        }
        set_companion(&mut self.captains, id, captain);
        set_companion(&mut self.registries, id, registry);
    }

    pub fn captain_override(&self, id: EntityId) -> Option<&str> {
        self.captains.get(&id).map(String::as_str)
    }

    pub fn registry_override(&self, id: EntityId) -> Option<&str> {
        self.registries.get(&id).map(String::as_str)
    }

    /// Whether no object has a name, captain or registry of its own (for tests).
    pub fn is_empty(&self) -> bool {
        self.names.is_empty() && self.captains.is_empty() && self.registries.is_empty()
    }
}

fn set_companion(map: &mut Arc<HashMap<EntityId, String>>, id: EntityId, value: Option<&str>) {
    let map = Arc::make_mut(map);
    match value {
        Some(value) => {
            map.insert(id, value.to_owned());
        }
        None => {
            map.remove(&id);
        }
    }
}
