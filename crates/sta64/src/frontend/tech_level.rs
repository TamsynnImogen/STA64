//! Shared Instant Action and lobby technology choices.

use crate::shared::i18n::{Strings, trf};
use sta_content::Profile;

// Lobby section and ordered label keys (Fleet Operations hook and Armada I and II executables, static).
// Armada I numbers the captions from one, even though the option starts at zero.
const SECTION: &str = "multiplayer_setup";
const LABELS: [&str; 8] = [
    "tech_level_zero",
    "tech_level_one",
    "tech_level_two",
    "tech_level_three",
    "tech_level_four",
    "tech_level_five",
    "tech_level_six",
    "tech_level_seven",
];

// The original hook menu includes every slot, even one with no
// corresponding file entry (measured, #1961).
pub(super) use sta_content::tech_level::tech_levels as count;

fn mounted_name(profile: Profile, level: u32, strings: Option<&Strings>) -> Option<String> {
    let offset = usize::from(profile == Profile::Sta1Classic);
    LABELS
        .get(level as usize + offset)
        .and_then(|key| {
            let strings = strings?;
            strings
                .section_label(SECTION, key)
                .or_else(|| strings.native_text(key))
                .or_else(|| strings.native_label(key))
                .map(|text| strings.game_text(text))
        })
        .filter(|label| !label.trim().is_empty())
        .map(str::to_owned)
}

fn with_heading(label: String) -> String {
    trf("Tech level: {0}", &[&label])
}

pub(super) fn caption(profile: Profile, level: u32, strings: Option<&Strings>) -> String {
    with_heading(mounted_name(profile, level, strings).unwrap_or_else(|| level.to_string()))
}

// The narrow Armada I setup column shows just the selected name.
// An untranslated numeric fallback still needs the control's name.
pub(super) fn armada_one_choice(level: u32, strings: Option<&Strings>) -> String {
    mounted_name(Profile::Sta1Classic, level, strings).unwrap_or_else(|| with_heading(level.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_use_the_mounted_list_and_profile_numbering() {
        let labels = format!(
            "+ {} {{Indigo}}\n+ {} {{Quartz}}\n+ {} {{Jade}}",
            LABELS[0], LABELS[1], LABELS[7]
        );
        let strings = crate::shared::i18n::Strings::from_pairs("en", &[]).with_labels(&labels);
        assert!(caption(Profile::Sta2Classic, 0, Some(&strings)).ends_with("Indigo"));
        assert!(caption(Profile::Sta1Classic, 0, Some(&strings)).ends_with("Quartz"));
        assert!(caption(Profile::Sta1Classic, 6, Some(&strings)).ends_with("Jade"));
        assert_eq!(armada_one_choice(0, Some(&strings)), "Quartz");
        assert_eq!(armada_one_choice(6, Some(&strings)), "Jade");
        assert_eq!(armada_one_choice(6, None), caption(Profile::Sta1Classic, 6, None));
        assert!(caption(Profile::Native, 2, Some(&strings)).ends_with('2'));
        assert_eq!(count(Profile::Sta1Classic), 7);
        for p in [
            Profile::Native,
            Profile::Sta2Classic,
            Profile::Fo3,
            Profile::FleetOps4,
            Profile::Fo4,
        ] {
            assert_eq!(count(p), 6);
        }
    }
}
