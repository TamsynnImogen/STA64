//! `GetHandle` on a label the map has and the load did not create (LUA-25).
//!
//! The host hands the runtime the map's unresolved labels
//! ([`crate::map_labels`]). A `GetHandle` that finds no object and names one of
//! them is a handle gap: it is listed in `unsupported()` under the binding's
//! name with the label and what the object is, and `Ctx::gap("GetHandle")` records
//! that handles may be missing because of a gap ([`super::taint`]), so a read
//! that later names a handle that never existed is tainted and a mission end after
//! such a read is held back (Armada II; Armada I has no end hold). A label in no
//! map object is no gap. The entries are kept apart from `Ctx::unsupported` so the
//! `A2` call wrapper does not also taint every read through the call.

use std::collections::BTreeMap;

use sta_core::EntityId;

use crate::map_labels::{LabelGap, LabelKind};

use super::Ctx;

/// Handles of labelled scenery props start here: far above real entity ids, below the
/// pending-spawn tokens. Such a handle names a place, not a unit.
const SCENERY_BASE: u32 = 0x3000_0000;

#[derive(Default)]
pub(crate) struct LabelGaps {
    /// Unresolved map labels by name.
    pub(super) by_label: BTreeMap<String, LabelGap>,
    /// Counted `unsupported()` entries made by lookups.
    pub(super) hits: BTreeMap<String, u32>,
}

impl LabelGaps {
    pub(crate) fn set(&mut self, gaps: Vec<LabelGap>) {
        self.by_label = gaps.into_iter().map(|g| (g.label.clone(), g)).collect();
    }

    pub(crate) fn hits(&self) -> impl Iterator<Item = (&String, &u32)> {
        self.hits.iter()
    }

    /// The handle of the prop labelled `label` (a key of `by_label`).
    fn scenery_handle(&self, label: &str) -> Option<EntityId> {
        let n = self.by_label.keys().position(|k| k == label)?;
        Some(EntityId(SCENERY_BASE + u32::try_from(n).ok()?))
    }

    /// Where the prop a scenery handle names stands.
    pub(crate) fn scenery_place(&self, handle: EntityId) -> Option<[f32; 3]> {
        let n = handle.0.checked_sub(SCENERY_BASE)?;
        self.by_label.values().nth(usize::try_from(n).ok()?).filter(|g| g.kind == LabelKind::Prop).map(|g| g.pos)
    }
}

impl Ctx {
    /// A `GetHandle(label)` of binding `api` (`A1`, `A2`) found no object: record the
    /// gap when the map has the label. `ignore_case` is set for A1, whose lookup also matches without case.
    ///
    /// Two A1 cases are no gap. A scenery prop's label gets a handle naming its place, which the
    /// camera can look at (the returned value): the original's openings look at suns, which are
    /// such props (measured). Other calls find no unit behind it. A scenery light's label is only
    /// used to switch the light (`EnableLight`; read from data), which changes nothing but the look.
    pub fn note_unresolved_label(&mut self, api: &str, label: &str, ignore_case: bool) -> Option<EntityId> {
        let found = self.label_gaps.by_label.get(label).or_else(|| {
            ignore_case.then(|| self.label_gaps.by_label.values().find(|g| g.label.eq_ignore_ascii_case(label))).flatten()
        });
        let g = found?;
        if api == "A1" {
            match g.kind {
                LabelKind::Light => return None,
                LabelKind::Prop => return self.label_gaps.scenery_handle(&g.label),
                _ => {}
            }
        }
        let why = match g.kind {
            LabelKind::Wormhole => "wormhole object, not placed".to_owned(),
            k => format!("{} `{}` is in the map, the load creates no labelled object", k.name(), g.odf),
        };
        let key = format!("{api}.GetHandle: label '{}': {why}", g.label);
        *self.label_gaps.hits.entry(key).or_default() += 1;
        self.gap("GetHandle", &[]);
        None
    }
}

#[cfg(test)]
mod tests;
