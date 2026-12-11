//! The officer text keys of a race, read per game (Armada I, Armada II family).
//!
//! Evidence grade for every rule here: read from the executables, static. The string keys are lookups
//! into the install's string table; the race ODF (or, in Armada I, the race's GUI cfg) says which one.
//!
//! - `officerRes`: Armada I and the Armada II family both read it from the race ODF. It is the officer
//!   word of a cost (Armada I) or of the cost glyph and the "requires n ... to operate" text (Armada II
//!   family); default `GUI_CP_OFFICERS_RES`.
//! - `officerTooltip` / `officerVerboseTooltip`: the Armada II family reads them from the race ODF;
//!   Armada I reads them from the player race's GUI cfg and never from the race ODF.
//! - `officerOperate`: Armada I only, the "to operate" word of the requirement text.
//! - `officerName`: Armada I only, the label of its officer text widget (not drawn yet).

use sta_content::{ContentDb, Profile};

/// The officer word key a race without `officerRes` gets (lookup name; Armada I and II family).
pub(in crate::ui) const DEFAULT_RES_KEY: &str = "GUI_CP_OFFICERS_RES";
/// The short officer readout tooltip key a race without `officerTooltip` gets (lookup name).
const DEFAULT_TOOLTIP_KEY: &str = "GUI_RD_OFFICERS_TOOLTIP";
/// The verbose officer readout tooltip key a race without `officerVerboseTooltip` gets (lookup name).
const DEFAULT_VERBOSE_TOOLTIP_KEY: &str = "GUI_RD_OFFICERS_VTOOLTIP";
/// The "to operate" key a race without `officerOperate` gets, and the one Armada II family always uses
/// (lookup name).
const DEFAULT_OPERATE_KEY: &str = "GUI_SD_TEXT_OFF_OP";

fn is_a1(db: Option<&ContentDb>) -> bool {
    db.is_some_and(|db| db.profile() == Profile::Sta1Classic)
}

fn authored<'a>(db: Option<&'a ContentDb>, race: &str) -> Option<&'a sta_content::RaceOfficerText> {
    db?.race_officer_text(race)
}

/// The officer word key of `race`: its `officerRes`, else the default.
pub(in crate::ui) fn res_key(db: Option<&ContentDb>, race: &str) -> String {
    authored(db, race).and_then(|text| text.res.clone()).unwrap_or_else(|| DEFAULT_RES_KEY.to_owned())
}

/// The "to operate" key of the requirement text for an object of `race`: Armada I reads the race's
/// `officerOperate`; the Armada II family uses the fixed key.
pub(in crate::ui) fn operate_key(db: Option<&ContentDb>, race: &str) -> String {
    if is_a1(db) {
        authored(db, race).and_then(|text| text.operate.clone()).unwrap_or_else(|| DEFAULT_OPERATE_KEY.to_owned())
    } else {
        DEFAULT_OPERATE_KEY.to_owned()
    }
}

/// The short and verbose tooltip keys of the officer readout for the player's `race`. Armada I takes them
/// from `cfg_name` (the player race's GUI cfg, looked up by key); the Armada II family from the race ODF.
pub(in crate::ui) fn tooltip_keys(db: Option<&ContentDb>, race: &str, cfg_name: &dyn Fn(&str) -> Option<String>) -> (String, String) {
    let (short, verbose) = if is_a1(db) {
        (cfg_name("officerTooltip"), cfg_name("officerVerboseTooltip"))
    } else {
        let text = authored(db, race);
        (text.and_then(|t| t.tooltip.clone()), text.and_then(|t| t.verbose_tooltip.clone()))
    };
    (
        short.unwrap_or_else(|| DEFAULT_TOOLTIP_KEY.to_owned()),
        verbose.unwrap_or_else(|| DEFAULT_VERBOSE_TOOLTIP_KEY.to_owned()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::RaceOfficerText;

    fn db(profile: Profile) -> ContentDb {
        ContentDb::builder()
            .profile(profile)
            .build()
            .unwrap()
            .with_race_officer_text(vec![(
                "alpha".into(),
                RaceOfficerText {
                    res: Some("K_RES".into()),
                    tooltip: Some("K_TIP".into()),
                    verbose_tooltip: Some("K_VTIP".into()),
                    name: Some("K_NAME".into()),
                    operate: Some("K_OP".into()),
                },
            )])
    }

    #[test]
    fn the_officer_word_is_the_races_key_in_every_profile_else_the_default() {
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo4] {
            let db = db(profile);
            assert_eq!(res_key(Some(&db), "Alpha"), "K_RES");
            assert_eq!(res_key(Some(&db), "other"), DEFAULT_RES_KEY);
        }
        assert_eq!(res_key(None, "alpha"), DEFAULT_RES_KEY);
    }

    #[test]
    fn only_armada_one_reads_officer_operate() {
        assert_eq!(operate_key(Some(&db(Profile::Sta1Classic)), "alpha"), "K_OP");
        assert_eq!(operate_key(Some(&db(Profile::Sta1Classic)), "other"), DEFAULT_OPERATE_KEY);
        assert_eq!(operate_key(Some(&db(Profile::Fo3)), "alpha"), DEFAULT_OPERATE_KEY);
    }

    #[test]
    fn tooltip_keys_come_from_the_race_odf_except_in_armada_one_where_the_gui_cfg_gives_them() {
        let cfg = |key: &str| match key {
            "officerTooltip" => Some("C_TIP".to_owned()),
            "officerVerboseTooltip" => Some("C_VTIP".to_owned()),
            _ => None,
        };
        let none = |_: &str| None;
        assert_eq!(tooltip_keys(Some(&db(Profile::Sta2Classic)), "alpha", &none), ("K_TIP".into(), "K_VTIP".into()));
        assert_eq!(tooltip_keys(Some(&db(Profile::Sta2Classic)), "alpha", &cfg), ("K_TIP".into(), "K_VTIP".into()));
        assert_eq!(tooltip_keys(Some(&db(Profile::Sta1Classic)), "alpha", &cfg), ("C_TIP".into(), "C_VTIP".into()));
        assert_eq!(
            tooltip_keys(Some(&db(Profile::Sta1Classic)), "alpha", &none),
            (DEFAULT_TOOLTIP_KEY.into(), DEFAULT_VERBOSE_TOOLTIP_KEY.into()),
            "an Armada I race ODF's own tooltip key is not read"
        );
        assert_eq!(tooltip_keys(Some(&db(Profile::Fo4)), "other", &cfg), (DEFAULT_TOOLTIP_KEY.into(), DEFAULT_VERBOSE_TOOLTIP_KEY.into()));
    }
}
