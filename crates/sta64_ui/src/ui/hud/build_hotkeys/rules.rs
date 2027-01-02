//! What the games' build keys do differently (ADR 0017).

use sta_content::Profile::{self, *};

/// The build keys of one game; a game without them has none ([`BuildKeyRules::of`]).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BuildKeyRules {
    pub mixed: MixedProducers,
    /// Whether a yard that builds from chosen modules (class `buildyard`) answers to build keys.
    pub module_yards: bool,
}

/// What a build key does while the selected units are not all of the first one's class.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum MixedProducers {
    /// Nothing (read from the executable, static).
    Refused,
    /// The first unit's class is asked for the item; when it does not build it and is no research station, the class
    /// of the last selected producer of another class is asked. Every selected producer of the item then builds one
    /// (read from the executable, static).
    FirstThenLastOther,
}

/// Stock Armada II.
const ARMADA_2: BuildKeyRules = BuildKeyRules { mixed: MixedProducers::Refused, module_yards: true };
/// The Fleet Operations hooks refuse the key of a module yard (read from the hooks, static).
const FLEET_OPS: BuildKeyRules = BuildKeyRules { module_yards: false, ..ARMADA_2 };
const ROOTS: BuildKeyRules = BuildKeyRules { mixed: MixedProducers::FirstThenLastOther, ..FLEET_OPS };

impl BuildKeyRules {
    /// The rules of `profile`'s game. Armada I's input map names no items ([`keymap_labels`]), and
    /// STA64's own content has no input map: `None`.
    pub(crate) fn of(profile: Profile) -> Option<&'static BuildKeyRules> {
        match profile {
            Sta2Classic => Some(&ARMADA_2),
            Fo3 | FleetOps4 => Some(&FLEET_OPS),
            Fo4 => Some(&ROOTS),
            Sta1Classic | Native => None,
        }
    }
}

/// Whether the game's build keys name an item by its `keymapLabel`: Armada I alone reads the key (read from the
/// executables, static).
pub(crate) fn keymap_labels(profile: Profile) -> bool {
    match profile {
        Sta1Classic => true,
        Sta2Classic | Fo3 | FleetOps4 | Fo4 | Native => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_game_gets_its_build_key_rules() {
        let rules = Profile::ALL.map(|profile| BuildKeyRules::of(profile).map(|rules| (rules.mixed == MixedProducers::Refused, rules.module_yards)));
        for (profile, rules) in Profile::ALL.into_iter().zip(rules) {
            let expected = match profile {
                Sta1Classic | Native => None,
                Sta2Classic => Some((true, true)),
                Fo3 | FleetOps4 => Some((true, false)),
                Fo4 => Some((false, false)),
            };
            assert_eq!(rules, expected, "{profile:?}");
            assert_eq!(keymap_labels(profile), profile == Sta1Classic, "{profile:?}");
        }
    }
}
