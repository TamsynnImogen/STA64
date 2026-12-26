//! Original Armada I side controls (#2459). The original setup selects by
//! race name even when the ODF stem, caption and catalogue position disagree.
//! The extension module has a separate policy based on interface definitions.

use super::{RaceDef, Races};
use crate::LabelMap;

const KEYS: [&str; 4] = ["federation", "borg", "romulan", "klingon"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Sides {
    pub(super) rows: [usize; 4],
    captions: [String; 4],
    random: String,
}

impl Sides {
    pub(super) fn load(vfs: &sta_vfs::Vfs, races: &mut [RaceDef]) -> Option<Self> {
        // Do not replace a custom or incomplete roster with a partial list.
        // Prefer a slotted declaration when aliases share the same unit key.
        let mut rows = [0; 4];
        for (row, key) in rows.iter_mut().zip(KEYS) {
            *row = races
                .iter()
                .enumerate()
                .filter(|(_, r)| r.name == key)
                .min_by_key(|(_, r)| r.slot.is_none())?
                .0;
        }
        let labels = LabelMap::load_labels(vfs, true);
        let label = |key| {
            labels
                .get_in("multiplayer_setup", key)
                .first()
                .map(String::as_str)
        };
        if KEYS.iter().all(|key| label(key).is_none()) && label("random").is_none() {
            return None;
        }

        // An original control with no interfaceConfiguration is still
        // selectable. Keep the existing slots and explicit aliases intact.
        let mut next = races
            .iter()
            .filter_map(|r| r.slot)
            .max()
            .map_or(0, |n| n + 1);
        for row in rows {
            if races[row].slot.is_none() {
                races[row].slot = Some(next);
                next += 1;
            }
        }

        // Measured with omitted, empty and repeated keys. A missing key
        // keeps the preceding caption. An explicitly blank key clears it.
        let mut previous = label("kick").unwrap_or_default();
        let captions = KEYS.map(|key| {
            previous = label(key).unwrap_or(previous);
            previous.to_owned()
        });
        let random = label("random").unwrap_or(previous).to_owned();
        Some(Self {
            rows,
            captions,
            random,
        })
    }
}

impl Races {
    /// The mounted original setup caption, independent of the race's ODF
    /// display name. Captions never become player, AI or network identifiers.
    pub fn original_side_caption(&self, id: &str) -> Option<&str> {
        let sides = self.original_sides.as_ref()?;
        let i = KEYS.iter().position(|key| key.eq_ignore_ascii_case(id))?;
        Some(&sides.captions[i])
    }

    /// When present, Random follows the named sides in the original list.
    pub fn original_random_caption(&self) -> Option<&str> {
        self.original_sides
            .as_ref()
            .map(|sides| sides.random.as_str())
    }
}
