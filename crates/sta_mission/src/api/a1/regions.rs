//! Armada I handles for nebulae and asteroid fields.
//!
//! In the original a nebula is an object of the one object list `GetHandle` walks, with a handle that
//! `RemoveObject` and `SetPosition` accept and that `Exists` sees until it is removed (read from the
//! executable, static; measured on the original). Here `GetHandle(label)` answers, after the units, a
//! handle naming the first remaining region with that label. Nebula handles
//! accept movement and removal edits. Asteroid belt queries use the live centre.

use sta_content::{RegionKind, RegionShape};
use sta_core::{EntityId, Vec3};
use sta_sim::command::{CommandKind, Edit, RegionEdit};

use super::TOKEN_BASE;
use crate::api::Ctx;

/// Handles of the map's regions start here: above the scenery handles (`label_gap`), below the
/// pending-spawn tokens; the handle is this plus the index into `MapDef::regions`. The Lua API's
/// handles of the map's nebulae are the same numbers (`api::map_nebula`).
const REGION_BASE: u32 = sta_sim::present::MAP_REGION_HANDLE_BASE;
const _: () = assert!(sta_sim::present::MAP_REGION_HANDLE_END == TOKEN_BASE);

/// The index a region handle names.
pub(super) fn index(id: EntityId) -> Option<u32> {
    sta_sim::present::map_region_of(id)
}

/// The handle of the first region with the given exact label that is still there.
pub(super) fn find(c: &Ctx, label: &str) -> Option<EntityId> {
    c.region_labels
        .iter()
        .filter(|r| r.label == label && r.region < TOKEN_BASE - REGION_BASE)
        .find(|r| c.region_present(r.region))
        .map(|r| EntityId(REGION_BASE + r.region))
}

/// Whether `id` is a region handle and that region is still there.
pub(super) fn present(c: &Ctx, id: EntityId) -> Option<bool> {
    index(id).map(|i| c.region_present(i) && c.region_labels.iter().any(|r| r.region == i))
}

/// Which live handles accept the existing nebula edits.
pub(super) fn editable(c: &Ctx, id: EntityId, index: u32) -> bool {
    present(c, id) == Some(true)
        && c.regions.get(index as usize).is_none_or(|r| r.kind == RegionKind::Nebula)
}

pub(super) fn location(c: &Ctx, id: EntityId) -> Option<Vec3> {
    let i = index(id)?;
    if present(c, id) != Some(true) {
        return None;
    }
    region_location(c, i)
}

/// Where region `i` is for a script: a belt field's live centre, its latest queued move, where the sim
/// drew it after a move, else its authored centre.
pub(crate) fn region_location(c: &Ctx, i: u32) -> Option<Vec3> {
    if let Ok(row) = c.view.field_centres.binary_search_by_key(&i, |r| r.0) {
        return Some(c.view.field_centres[row].1);
    }
    if let Some(p) = c.commands.iter().rev().find_map(|cmd| match cmd.kind {
        CommandKind::Edit(Edit::Region(RegionEdit::Move(region, at))) if region == i => Some(at),
        _ => None,
    }) {
        return Some(p);
    }
    if let Ok(row) = c.view.region_rows.binary_search_by_key(&i, |r| r.0) {
        return Some(c.view.region_rows[row].1.drawn);
    }
    match c.regions.get(i as usize)?.shape {
        RegionShape::Sphere { centre, .. } => Some(centre),
        _ => None,
    }
}
