//! The same Armada I starting choices in both setup layouts and the lobby.

use crate::shared::i18n::{Strings, tr, trf};
use sta_content::a1_start::{Choices, Start};
use sta_content::{ContentDb, Profile, StartingUnits};
use sta_sim::setup::GameOptions;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Dilithium,
    Crew,
    Officers,
    Units,
}

pub(super) const FIELDS: [Field; 4] = [Field::Dilithium, Field::Crew, Field::Officers, Field::Units];

pub(super) fn initial(db: &ContentDb) -> Option<Start> {
    (db.profile() == Profile::Sta1Classic).then(|| db.rules().a1_start_choices.initial())
}

fn next(values: &[i32], current: i32) -> i32 {
    // Duplicate rows are one effective choice. Do not stick on the first
    // duplicate or cycle back before a later distinct amount.
    let unique = values.iter().enumerate().filter(|(i, v)| !values[..*i].contains(v)).map(|(_, v)| *v);
    unique.skip_while(|&v| v != current).nth(1).unwrap_or(values[0])
}

impl Field {
    pub(super) fn change(self, db: &ContentDb, options: &mut GameOptions) {
        let Some(default) = initial(db) else { return };
        let current = options.armada_one_start.get_or_insert(default);
        if self != Self::Units && current.units == StartingUnits::Map {
            return;
        }
        let Choices { dilithium, crew, officers } = &db.rules().a1_start_choices;
        let stock = &mut current.stock;
        match self {
            Self::Dilithium => stock.dilithium = next(dilithium, stock.dilithium),
            Self::Crew => stock.crew = next(crew, stock.crew),
            Self::Officers => stock.officers = next(officers, stock.officers),
            Self::Units => {
                // Observed one-way coupling. Only entering Super Side sets
                // the seventh level. Neither leaving it nor a later tech
                // selection changes the other control.
                current.units = match current.units {
                    StartingUnits::Map => StartingUnits::Minimal,
                    StartingUnits::Minimal => StartingUnits::Standard,
                    StartingUnits::Standard => {
                        options.tech_level = 6;
                        StartingUnits::Super
                    }
                    StartingUnits::Super => StartingUnits::Map,
                };
            }
        }
    }
}

pub(super) struct Row {
    pub field: Field,
    pub caption: String,
    pub enabled: bool,
}

fn text(strings: Option<&Strings>, key: &str, fallback: &str) -> String {
    strings.and_then(|s| s.section_label("multiplayer_setup", key).map(|v| s.game_text(v)))
        .filter(|label| !label.trim().is_empty()).map(str::to_owned).unwrap_or_else(|| tr(fallback))
}

pub(super) fn units_caption(units: StartingUnits, strings: Option<&Strings>) -> String {
    let (key, fallback) = match units {
        StartingUnits::Map => ("default_units_map", "Map Units"),
        StartingUnits::Minimal => ("default_units_minimal", "Minimal Units"),
        StartingUnits::Standard => ("default_units_standard", "Standard Units"),
        StartingUnits::Super => ("default_units_super", "Super Side"),
    };
    text(strings, key, fallback)
}

pub(super) fn rows(db: &ContentDb, options: &GameOptions, strings: Option<&Strings>) -> Option<[Row; 4]> {
    let default = initial(db)?;
    let Start { stock, units } = options.armada_one_start.unwrap_or(default);
    Some(FIELDS.map(|field| {
        let (key, fallback, value) = match field {
            Field::Dilithium => ("starting_dilithium", "Dilithium", stock.dilithium),
            Field::Crew => ("starting_crew", "Crew", stock.crew),
            Field::Officers => ("max_officers", "Officers", stock.officers),
            Field::Units => return Row { field, caption: units_caption(units, strings), enabled: true },
        };
        let enabled = units != StartingUnits::Map;
        let amount = if enabled { value.to_string() } else { tr("Map") };
        let caption = trf("{0}  {1}", &[&text(strings, key, fallback), &amount]);
        Row { field, caption, enabled }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounted_labels_and_amounts_follow_the_active_profile() {
        let mut rules = sta_content::Rules::default();
        rules.a1_start_choices.crew = [4056, 4056, 4061, 4056, 4103];
        let db = ContentDb::builder().profile(Profile::Sta1Classic).build().unwrap().with_rules(rules);
        let labels = crate::shared::i18n::Strings::from_pairs("en", &[]).with_labels(
            "multiplayer_setup {\n+ starting_crew {Personnel}\n+ default_units_standard {Regular}\n}");
        let mut o = GameOptions::default();
        for value in [4056, 4061, 4103, 4056] {
            let menu = rows(&db, &o, Some(&labels)).unwrap();
            assert_eq!(menu[1].caption, format!("Personnel  {value}"));
            assert_eq!(menu[3].caption, "Regular");
            Field::Crew.change(&db, &mut o);
        }
        let other = sta_content::fake::db();
        let before = o.clone();
        Field::Units.change(&other, &mut o);
        assert_eq!(o, before);
        assert!(rows(&other, &o, Some(&labels)).is_none());
    }
}
