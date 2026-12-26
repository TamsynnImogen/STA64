//! What the games' command buttons do differently (ADR 0017).

use sta_content::Profile::{self, *};

use crate::ui::hud::model::HudFeed;

/// The special weapons of the selected ships as buttons, where a game merges the ships' own lists: a press orders the
/// ships that take the order, ready or not (read from the executables and the hooks, static). The other games have no
/// such lists: a button is a special every selected unit has at the same slot, and a press orders them all.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MergedLists {
    /// Places in a ship's own list.
    pub ship_places: usize,
    /// Places in the palette's list, into which it merges the ships' lists.
    pub palette_places: usize,
    /// Whether two weapons share a button only with the same `buttonSlot`.
    pub same_slot: bool,
    pub tree: TreeGate,
    pub lit: LitWhen,
}

/// What the owner's technology tree has to say before a special weapon gets a button.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TreeGate {
    /// It names the weapon, not withheld, and nothing behind it is marked as impossible
    /// ([`sta_content::TechTree::possible`]). Research does not enter: an unresearched special has its button greyed.
    Possible,
    /// It lists the weapon as an entry of its own, not withheld, and no requirement of that entry flagged
    /// `buttonHideUnavailable` is unmet for the owning seat.
    ListedAndMet,
}

/// When a special's button is lit, counting the ships that may fire the weapon now.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LitWhen {
    /// All of them have it on.
    AllOn,
    /// Any of them has it on.
    AnyOn,
}

/// Stock Armada II (read from the executable, static).
const ARMADA_2: MergedLists = MergedLists { ship_places: 7, palette_places: 12, same_slot: false, tree: TreeGate::Possible, lit: LitWhen::AllOn };
/// The Fleet Operations 3.x hook builds the palette itself and keeps the stock tree (read from the hook, static).
const FLEET_OPS_3: MergedLists = MergedLists { palette_places: 55, same_slot: true, lit: LitWhen::AnyOn, ..ARMADA_2 };
/// Evolution's hook brings its own tree (read from the hook, static).
const EVOLUTION: MergedLists = MergedLists { tree: TreeGate::ListedAndMet, ..FLEET_OPS_3 };
/// Mounted and authored Roots panels show nine usable places and one hidden (measured, #2432).
const ROOTS: MergedLists = MergedLists { ship_places: 10, ..EVOLUTION };

impl MergedLists {
    /// The lists of `profile`'s game, `None` where the selected units share slots instead.
    pub(crate) fn of(profile: Profile) -> Option<&'static MergedLists> {
        match profile {
            Native | Sta1Classic => None,
            Sta2Classic => Some(&ARMADA_2),
            Fo3 => Some(&FLEET_OPS_3),
            FleetOps4 => Some(&EVOLUTION),
            Fo4 => Some(&ROOTS),
        }
    }

    /// [`MergedLists::of`] the game `feed` shows; `None` without content.
    pub(crate) fn of_feed(feed: &HudFeed) -> Option<&'static MergedLists> {
        MergedLists::of(feed.profile()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_game_gets_its_special_lists() {
        let expected = |profile| match profile {
            Native | Sta1Classic => None,
            Sta2Classic => Some((7, 12, false, TreeGate::Possible, LitWhen::AllOn)),
            Fo3 => Some((7, 55, true, TreeGate::Possible, LitWhen::AnyOn)),
            FleetOps4 => Some((7, 55, true, TreeGate::ListedAndMet, LitWhen::AnyOn)),
            Fo4 => Some((10, 55, true, TreeGate::ListedAndMet, LitWhen::AnyOn)),
        };
        for profile in Profile::ALL {
            let lists = expected(profile).map(|(ship_places, palette_places, same_slot, tree, lit)| MergedLists { ship_places, palette_places, same_slot, tree, lit });
            assert_eq!(MergedLists::of(profile), lists.as_ref(), "{profile:?}");
        }
    }
}
