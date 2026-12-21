//! Armada I skirmish stock. The menu reads three independent five-row
//! selectors from label.map. Peers and recordings receive the selected
//! **numbers**, so the language of their menus cannot change the start.
//! Map Units takes the per-seat BZN record instead.

use serde::{Deserialize, Serialize};

use crate::{Fixed, LabelMap, StartingUnits, Warning};

const MAX: i32 = 1_000_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stock {
    pub dilithium: i32,
    pub crew: i32,
    pub officers: i32,
}

impl Stock {
    pub fn valid(self) -> bool {
        [self.dilithium, self.crew, self.officers].into_iter().all(|n| (0..=MAX).contains(&n))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
    pub units: StartingUnits,
    pub stock: Stock,
}

/// The three selectors advance independently. The first row of each
/// and Standard Units are selected when opening a fresh setup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choices {
    pub dilithium: [i32; 5],
    pub crew: [i32; 5],
    pub officers: [i32; 5],
}

impl Default for Choices {
    fn default() -> Self {
        // Observed stock rows. Also usable by synthetic content without a shell.
        Self {
            dilithium: [3000, 4000, 5000, 7500, 10000],
            crew: [3500, 5000, 7500, 10000, 99999],
            officers: [100, 150, 200, 250, 999],
        }
    }
}

impl Choices {
    pub(crate) fn from_labels(labels: &LabelMap, warnings: &mut Vec<Warning>) -> Self {
        let mut rows = Self::default();
        for (prefix, values) in [
            ("sd", &mut rows.dilithium),
            ("sc", &mut rows.crew),
            ("mo", &mut rows.officers),
        ] {
            for (index, value) in values.iter_mut().enumerate() {
                let key = format!("{prefix}_value_{}", index + 1);
                let Some(raw) = labels.get_in("multiplayer_setup", &key).first() else { continue };
                match raw.trim().parse::<i32>() {
                    Ok(n) if (0..=MAX).contains(&n) => *value = n,
                    _ => warnings.push(Warning::new("label.map",
                        format!("multiplayer_setup {key} needs an integer from 0 through {MAX}, using {value}"))),
                }
            }
        }
        rows
    }

    pub fn initial(&self) -> Start {
        Start {
            units: StartingUnits::Standard,
            stock: Stock { dilithium: self.dilithium[0], crew: self.crew[0], officers: self.officers[0] },
        }
    }
}

/// Native team 1 is seat 0. Station gains already present on the map
/// contribute to this officer total. Newly placed stations add to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    pub stock: Stock,
    pub max_dilithium: Option<Fixed>,
    pub max_crew: i32,
}

impl From<sta_bzn::a1::A1TeamStart> for Team {
    fn from(row: sta_bzn::a1::A1TeamStart) -> Self {
        let whole = |v: f32| (v as i32).clamp(0, MAX);
        Self {
            stock: Stock {
                dilithium: whole(row.dilithium),
                crew: whole(row.crew),
                officers: row.officers.clamp(0, MAX),
            },
            max_dilithium: (row.max_dilithium.is_finite() && row.max_dilithium >= 0.0)
                .then(|| Fixed::from_f64(f64::from(row.max_dilithium.min(MAX as f32)))),
            max_crew: whole(row.max_crew),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_setup_rows_one_through_five_supply_values() {
        let labels = LabelMap::parse("elsewhere {\n+ sd_value_1 {500}\n}\nmultiPLAYER_setup {\n\
            + SD_value_1 {5234}\n+ sc_value_3 {4207}\n+ mo_value_5 {315}\n+ sd_value_0 {1}\n\
            + mo_value_6 {5}\n+ sc_value_1 {-2}\n+ mo_value_3 {unlimited}\n}");
        let mut warnings = Vec::new();
        let rows = Choices::from_labels(&labels, &mut warnings);
        assert_eq!(rows.initial().stock, Stock { dilithium: 5234, crew: 3500, officers: 100 });
        assert_eq!(rows.crew[2], 4207);
        assert_eq!(rows.officers, [100, 150, 200, 250, 315]);
        assert_eq!(warnings.len(), 2);
        assert!(warnings.iter().all(|w| w.file == "label.map"));
    }
}
