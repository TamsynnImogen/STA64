//! Armada I handles of the map's nebulae (#1485).
//!
//! In the original a nebula is an object of the one object list `GetHandle` walks, with a handle that
//! `RemoveObject` and `SetPosition` accept and that `Exists` sees until it is removed (read from the
//! executable, static; measured on the original). Here `GetHandle(label)` answers, after the units, a
//! handle naming the first nebula of the map with that label that is still there; `RemoveObject` and
//! `SetPosition` on it send `Edit::Region` (the sim's rules: `sta_sim` `regions::state`). No other call
//! finds a unit behind it.

use sta_core::EntityId;

use super::TOKEN_BASE;
use crate::api::Ctx;

/// Handles of the map's nebulae start here: above the scenery handles (`label_gap`), below the
/// pending-spawn tokens; the handle is this plus the index into `MapDef::regions`.
const REGION_BASE: u32 = 0x3800_0000;

/// The region index a nebula handle names.
pub(super) fn index(id: EntityId) -> Option<u32> {
    (REGION_BASE..TOKEN_BASE).contains(&id.0).then(|| id.0 - REGION_BASE)
}

/// The handle of the first nebula labelled `label` (exact case) that is still there.
pub(super) fn find(c: &Ctx, label: &str) -> Option<EntityId> {
    c.region_labels
        .iter()
        .filter(|r| r.label == label && r.region < TOKEN_BASE - REGION_BASE)
        .find(|r| c.region_present(r.region))
        .map(|r| EntityId(REGION_BASE + r.region))
}

/// Whether `id` is a nebula handle and that nebula is still there.
pub(super) fn present(c: &Ctx, id: EntityId) -> Option<bool> {
    index(id).map(|i| c.region_present(i) && c.region_labels.iter().any(|r| r.region == i))
}
