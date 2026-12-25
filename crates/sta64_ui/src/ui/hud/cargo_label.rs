//! The cargo text of a selected freighter or cargo ship, as the Armada II family writes it.
//!
//! Rules (read from the executables, static; not seen in a running game):
//! - The information panel of one selected freighter or cargo ship writes its hold into `infoSingleCaptainTextArea`: the
//!   string-table name of the resource, a colon and the whole units aboard, or one string for an empty hold. The bar
//!   beside it (`infoSingleDilithiumBarArea`) carries no text.
//! - It has the colour of the resource readout; an empty hold keeps the colour of the resource last carried.
//! - Roots writes biomatter under its other name when the local player's race says so
//!   ([`ContentDb::race_alternative_biomatter`](sta_content::ContentDb::race_alternative_biomatter)).
//!
//! - Whose craft it is is not asked: another player's visible freighter shows its hold too. Its build queue stays private.
//!
//! STA64's own: mission goods are called "Cargo", and a craft with a captain's name keeps that name in the area, so its
//! cargo text stays in the bar.

use sta_content::Profile;
use sta_sim::Fixed;

use super::model::HudFeed;
use super::status::CargoStatus;
use super::stock::magazine_caption;

/// String-table keys of the hold's resources, by resource slot, with STA64's words for a table without them (lookup
/// names of the Armada II family; read from the executables, static).
const RESOURCE_KEYS: [(&str, &str); 4] = [
    ("GUI_SD_CARGO_DILITHIUM", "Dilithium"),
    ("GUI_SD_CARGO_LATINUM", "Latinum"),
    ("GUI_SD_CARGO_METAL", "Metal"),
    ("GUI_SD_CARGO_BIOMATTER", "Biomatter"),
];
/// The key of traded crew, with STA64's word (read from the executables, static).
const CREW_KEY: (&str, &str) = ("GUI_SD_CARGO_CREW", "Crew");
/// The slot of [`RESOURCE_KEYS`] that Roots may name otherwise, and its other key (read from the executable, static).
const BIOMATTER: u8 = 3;
const OTHER_BIOMATTER_KEY: &str = "GUI_SD_CARGO_BIOMA_ALT";
/// The string for an empty hold (read from the executables, static).
const EMPTY_KEY: &str = "GUI_SD_CARGO_EMPTY";

/// Whether the game writes the cargo text. Armada I's panel has none of these strings.
pub(super) fn written(profile: Profile) -> bool {
    match profile {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Native => false,
    }
}

/// Whether the panel shows the hold of every player's craft: a rule of the panel that writes the text. Armada I was not
/// measured, so there, as in STA64's own content, only the player's own craft show theirs.
pub(super) fn shows_every_owner(profile: Profile) -> bool {
    written(profile)
}

/// The text for `cargo`, `None` in a game that writes none.
pub(super) fn text(feed: &HudFeed, cargo: &CargoStatus) -> Option<String> {
    if !written(feed.content.as_deref()?.profile()) {
        return None;
    }
    if cargo.amount == Fixed::ZERO {
        return Some(magazine_caption(feed, EMPTY_KEY, "Empty"));
    }
    let name = match cargo.resource {
        None if cargo.crew => magazine_caption(feed, CREW_KEY.0, CREW_KEY.1),
        Some(BIOMATTER) if feed.alternative_biomatter() => magazine_caption(feed, OTHER_BIOMATTER_KEY, RESOURCE_KEYS[usize::from(BIOMATTER)].1),
        Some(slot) if usize::from(slot) < RESOURCE_KEYS.len() => {
            let (key, word) = RESOURCE_KEYS[usize::from(slot)];
            magazine_caption(feed, key, word)
        }
        _ => crate::shared::i18n::tr("Cargo"),
    };
    Some(format!("{name}: {}", cargo.amount.to_bits() / Fixed::ONE.to_bits()))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::{ContentDb, strings::StringTable};

    use super::*;

    fn cargo(resource: Option<u8>, amount: Fixed) -> CargoStatus {
        CargoStatus { amount, capacity: Fixed::from_int(100), resource, carried: resource, crew: false, fraction: 0.0 }
    }

    /// A player of race `alphan`, which calls biomatter by its other name when `other`.
    fn feed(profile: Profile, texts: &str, other: bool) -> HudFeed {
        let races = if other { vec!["alphan".to_owned()] } else { Vec::new() };
        let db = ContentDb::builder().profile(profile).features(profile.features()).build().unwrap().with_alternative_biomatter(races);
        let mut feed = HudFeed { content: Some(Arc::new(db)), texts: StringTable::parse(texts).into(), ..Default::default() };
        Arc::make_mut(&mut feed.view).attrs.seats.push(sta_sim::attrs::SeatView { player: feed.player, race: Some("alphan".into()), ..Default::default() });
        feed
    }

    const TEXTS: &str = "\"GUI_SD_CARGO_CREW\", \"Zed hands\" \"GUI_SD_CARGO_METAL\", \"Zed ore\" \"GUI_SD_CARGO_BIOMATTER\", \"Zed moss\" \"GUI_SD_CARGO_BIOMA_ALT\", \"Zed parts\" \"GUI_SD_CARGO_EMPTY\", \"Nothing aboard\"";

    #[test]
    fn the_family_writes_the_tables_name_and_whole_units_and_the_others_nothing() {
        let half = Fixed::from_int(7) + Fixed::ONE / Fixed::from_int(2);
        for profile in Profile::ALL {
            let feed = feed(profile, TEXTS, false);
            let shown = |resource, amount| text(&feed, &cargo(resource, amount));
            let some = |value: &str| written(profile).then(|| value.to_owned());
            assert_eq!(shown(Some(2), half), some("Zed ore: 7"), "{profile:?}");
            assert_eq!(shown(Some(3), half), some("Zed moss: 7"), "{profile:?}");
            assert_eq!(shown(None, Fixed::ZERO), some("Nothing aboard"), "{profile:?}");
            assert_eq!(shown(Some(0), half), some("Dilithium: 7"), "{profile:?}: a table without the key");
            assert_eq!(shown(None, half), some("Cargo: 7"), "{profile:?}: mission goods");
            let crew = CargoStatus { crew: true, ..cargo(None, half) };
            assert_eq!(text(&feed, &crew), some("Zed hands: 7"), "{profile:?}: traded crew");
        }
        assert!(!written(Profile::Sta1Classic) && written(Profile::Sta2Classic));
    }

    #[test]
    fn a_race_with_the_other_name_reads_it_for_biomatter_only() {
        let feed = feed(Profile::Fo4, TEXTS, true);
        assert_eq!(text(&feed, &cargo(Some(3), Fixed::from_int(4))).unwrap(), "Zed parts: 4");
        assert_eq!(text(&feed, &cargo(Some(2), Fixed::from_int(4))).unwrap(), "Zed ore: 4");
    }
}
