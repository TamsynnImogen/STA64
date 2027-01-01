//! Mission-side references to existing entities and queued spawn requests.

use std::cell::{Cell, OnceCell};
use std::rc::Rc;

use sta_core::{EntityId, Tick};
use sta_sim::view::UnitView;

#[derive(Debug, Clone)]
pub(crate) enum EntityRef {
    Existing(EntityId),
    /// A script handle's reference to a unit, shared by every handle of that unit (the loader's
    /// per-unit reference): when the engine replaces the unit, all of them follow the successor
    /// ([`UnitRefs::follow`]).
    Unit(Rc<Cell<EntityId>>),
    Spawn(Rc<SpawnHandle>),
}

/// The shared references of the script's unit handles, by the unit they name now.
#[derive(Default)]
pub(crate) struct UnitRefs {
    refs: std::collections::BTreeMap<EntityId, Vec<std::rc::Weak<Cell<EntityId>>>>,
}

impl UnitRefs {
    /// The reference every handle of `id` shares, made on first use.
    pub fn get(&mut self, id: EntityId) -> EntityRef {
        EntityRef::Unit(self.shared(id))
    }

    fn shared(&mut self, id: EntityId) -> Rc<Cell<EntityId>> {
        let list = self.refs.entry(id).or_default();
        list.retain(|w| w.strong_count() > 0);
        if let Some(cell) = list.iter().find_map(std::rc::Weak::upgrade) {
            return cell;
        }
        let cell = Rc::new(Cell::new(id));
        list.push(Rc::downgrade(&cell));
        cell
    }

    /// Every handle of `old` names `new` from now on.
    pub fn follow(&mut self, old: EntityId, new: EntityId) {
        let Some(moved) = self.refs.remove(&old) else { return };
        let moved: Vec<_> = moved.into_iter().filter(|w| w.upgrade().is_some_and(|c| {
            c.set(new);
            true
        })).collect();
        self.refs.entry(new).or_default().extend(moved);
    }

    /// Drop the references no handle holds any more (once per update pass), so a long mission's
    /// dead units leave no entries behind.
    pub fn prune(&mut self) {
        self.refs.retain(|_, list| {
            list.retain(|w| w.strong_count() > 0);
            !list.is_empty()
        });
    }

    /// How many units have a live shared reference.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.refs.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpawnStatus {
    Queued,
    Submitted(Tick),
    Resolved(EntityId),
    Failed,
}

#[derive(Debug)]
pub(crate) struct SpawnHandle {
    pub request: u64,
    pub seq: u32,
    pub hint: UnitView,
    /// Updated only by the host's command/receipt lifecycle, never by Lua.
    pub state: Cell<SpawnStatus>,
    /// The removed entity this spawn replaces (the remove-then-add idiom) and its map label, carried
    /// over to the new entity when its receipt arrives; the old id gives it up then.
    pub inherit_label: Option<(EntityId, String)>,
    /// The spawned unit's shared reference once the receipt came, so this handle follows the unit
    /// through a replacement as every other handle of it does ([`UnitRefs::follow`]).
    pub unit: OnceCell<Rc<Cell<EntityId>>>,
}

impl SpawnHandle {
    /// The receipt named the unit `id`.
    pub fn resolve(&self, id: EntityId, refs: &mut UnitRefs) {
        self.state.set(SpawnStatus::Resolved(id));
        self.unit.get_or_init(|| refs.shared(id));
    }
}

impl EntityRef {
    /// Returns an actual entity ID once this reference has resolved.
    pub fn id(&self) -> Option<EntityId> {
        match self {
            Self::Existing(id) => Some(*id),
            Self::Unit(cell) => Some(cell.get()),
            Self::Spawn(handle) => match handle.state.get() {
                SpawnStatus::Resolved(id) => Some(handle.unit.get().map_or(id, |unit| unit.get())),
                SpawnStatus::Queued | SpawnStatus::Submitted(_) | SpawnStatus::Failed => None,
            },
        }
    }

    /// Whether a spawn request is still waiting for a host receipt.
    pub fn pending(&self) -> bool {
        matches!(
            self,
            Self::Spawn(handle)
                if matches!(handle.state.get(), SpawnStatus::Queued | SpawnStatus::Submitted(_))
        )
    }

    /// Returns uncommitted request data while a spawn is queued or submitted.
    /// The hint's `id` is not an actual entity ID and must never be exposed as one.
    pub fn hint(&self) -> Option<&UnitView> {
        match self {
            Self::Spawn(handle) if matches!(handle.state.get(), SpawnStatus::Queued | SpawnStatus::Submitted(_)) => {
                Some(&handle.hint)
            }
            Self::Existing(_) | Self::Unit(_) | Self::Spawn(_) => None,
        }
    }

    /// Compares actual IDs when available, otherwise the identity of the request handle.
    pub fn same_entity(&self, other: &Self) -> bool {
        match (self.id(), other.id()) {
            (Some(left), Some(right)) => left == right,
            (None, None) => match (self, other) {
                (Self::Spawn(left), Self::Spawn(right)) => Rc::ptr_eq(left, right),
                _ => false,
            },
            _ => false,
        }
    }
}
