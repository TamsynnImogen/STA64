//! The game setup's cost and computer-player sliders: the AI build-time slider, the AI
//! resource-cost slider and the unit cost modifier.
//!
//! The Armada II family's game setup carries three factors besides the build-time modifier
//! ([`crate::build_time`]), each 1.0 in a new game (read from the executables, static):
//!
//! - *AI build-time slider.* A computer team's build time is the item's `buildTime` times this
//!   slider times the level's speed handicap (`EASY_`, `MEDIUM_`, `HARD_AI_SPEED_HANDICAP`), in a
//!   scripted mission too.
//! - *AI resource-cost slider.* Outside a scripted mission, a computer team's build costs are
//!   scaled by this slider times the level's cost handicap (`EASY_`, `MEDIUM_`,
//!   `HARD_AI_COST_HANDICAP`); the slider and handicap product is rounded to single precision.
//! - *Unit cost modifier.* Every team's build costs are scaled by it, in a scripted mission too:
//!   the cost getters return the whole-number cost times the modifier times the team's computer
//!   factor above, truncated. The Fleet Operations hooks' destroyed-unit charges take the same
//!   product, rounded to single precision and not truncated. Crew and officers are never scaled.
//!
//! Stock Armada II sets them in its multiplayer advanced options: both AI sliders at positions
//! 0 to 20 times 0.1 (a value below 0.001 becomes the engine's floor of 0.01; its single-player
//! game settings carry the same two sliders), the unit cost modifier at positions 1 to 40 times
//! 0.05. The Fleet Operations hooks (3.x, Evolution, Roots) replace that dialog with their own
//! form: both AI sliders 5 to 200 percent in steps of 5, the unit cost modifier 0 to 500 percent
//! in steps of 25, each stored as percent / 100 in single precision. Read from the executables
//! and the hooks' forms, static. Armada I has none of the three; Native offers none.
//!
//! A match keeps each slider as a whole percent ([`normalize`]); [`factor`] turns it into the
//! single-precision factor the profile's control would have set.

use crate::Profile;

/// The three sliders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slider {
    /// A computer team's build-time factor (with the level's speed handicap).
    AiBuildTime,
    /// A computer team's build-cost factor outside a scripted mission (with the level's cost
    /// handicap).
    AiResourceCost,
    /// Every team's build-cost factor.
    UnitCost,
}

impl Slider {
    pub const ALL: [Slider; 3] = [Slider::AiBuildTime, Slider::AiResourceCost, Slider::UnitCost];

    /// The key a preset file writes.
    pub fn key(self) -> &'static str {
        match self {
            Slider::AiBuildTime => "ai_build_time_percent",
            Slider::AiResourceCost => "ai_resource_cost_percent",
            Slider::UnitCost => "unit_cost_percent",
        }
    }
}

/// Every slider's value in a new game, in percent (1.0; read from the executables, static).
pub const DEFAULT_PERCENT: u16 = 100;

/// Stock Armada II's AI slider step, 0.1 a position (the executable's single-precision constant;
/// read from the executable, static).
const STOCK_AI_STEP: f32 = 0.1;
/// Stock Armada II's floor for an AI slider value whose magnitude is below 0.001: 0.01 (read
/// from the executable, static).
const STOCK_AI_MINIMUM: f32 = 0.01;
/// Stock Armada II's unit cost step, 0.05 a position (read from the executable, static).
const STOCK_UNIT_COST_STEP: f32 = 0.05;

/// Where the profile offers `slider`: `(lowest, highest, step)` in percent, or `None`.
///
/// - Stock Armada II: the AI sliders 0 to 200 in steps of 10; the unit cost modifier 5 to 200 in
///   steps of 5.
/// - The Fleet Operations hooks: the AI sliders 5 to 200 in steps of 5; the unit cost modifier 0
///   to 500 in steps of 25.
/// - Armada I and Native: none.
pub fn range(profile: Profile, slider: Slider) -> Option<(u16, u16, u16)> {
    match (profile, slider) {
        (Profile::Sta1Classic | Profile::Native, _) => None,
        (Profile::Sta2Classic, Slider::AiBuildTime | Slider::AiResourceCost) => Some((0, 200, 10)),
        (Profile::Sta2Classic, Slider::UnitCost) => Some((5, 200, 5)),
        (Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4, Slider::AiBuildTime | Slider::AiResourceCost) => Some((5, 200, 5)),
        (Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4, Slider::UnitCost) => Some((0, 500, 25)),
    }
}

/// `percent` as the profile's control can hold it: the nearest step, halves up, within the
/// range; [`DEFAULT_PERCENT`] where the profile has no such slider.
pub fn normalize(profile: Profile, slider: Slider, percent: u16) -> u16 {
    let Some((low, high, step)) = range(profile, slider) else { return DEFAULT_PERCENT };
    let snapped = (u32::from(percent) + u32::from(step) / 2) / u32::from(step) * u32::from(step);
    snapped.clamp(u32::from(low), u32::from(high)) as u16
}

/// The factor a match with `percent` on `slider` sets: one where the profile has no such
/// slider.
///
/// Stock Armada II stores position × step in single precision, and an AI slider value below
/// 0.001 as 0.01 (read from the executable, static). The 3.x hook divides the position by 100
/// and the Evolution and Roots hooks multiply it by 0.01, both in extended precision, and store
/// a single (read from the hooks, static).
pub fn factor(profile: Profile, slider: Slider, percent: u16) -> f32 {
    let percent = normalize(profile, slider, percent);
    match (profile, slider) {
        (Profile::Sta1Classic | Profile::Native, _) => 1.0,
        (Profile::Sta2Classic, Slider::AiBuildTime | Slider::AiResourceCost) => {
            let v = f32::from(percent / 10) * STOCK_AI_STEP;
            if v.abs() < 0.001 { STOCK_AI_MINIMUM } else { v }
        }
        (Profile::Sta2Classic, Slider::UnitCost) => f32::from(percent / 5) * STOCK_UNIT_COST_STEP,
        (Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4, _) => (f64::from(percent) / 100.0) as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

    #[test]
    fn each_profile_offers_its_own_ranges() {
        for slider in Slider::ALL {
            assert_eq!(range(Profile::Sta1Classic, slider), None);
            assert_eq!(range(Profile::Native, slider), None);
        }
        assert_eq!(range(Profile::Sta2Classic, Slider::AiBuildTime), Some((0, 200, 10)));
        assert_eq!(range(Profile::Sta2Classic, Slider::AiResourceCost), Some((0, 200, 10)));
        assert_eq!(range(Profile::Sta2Classic, Slider::UnitCost), Some((5, 200, 5)));
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(range(profile, Slider::AiBuildTime), Some((5, 200, 5)), "{profile:?}");
            assert_eq!(range(profile, Slider::AiResourceCost), Some((5, 200, 5)), "{profile:?}");
            assert_eq!(range(profile, Slider::UnitCost), Some((0, 500, 25)), "{profile:?}");
        }
        assert_eq!(normalize(Profile::Sta2Classic, Slider::AiBuildTime, 14), 10);
        assert_eq!(normalize(Profile::Sta2Classic, Slider::AiBuildTime, 15), 20);
        assert_eq!(normalize(Profile::Sta2Classic, Slider::AiBuildTime, 300), 200);
        assert_eq!(normalize(Profile::Sta2Classic, Slider::UnitCost, 0), 5);
        assert_eq!(normalize(Profile::Fo4, Slider::UnitCost, 0), 0);
        assert_eq!(normalize(Profile::Fo4, Slider::UnitCost, 140), 150);
        assert_eq!(normalize(Profile::Fo4, Slider::UnitCost, 900), 500);
        assert_eq!(normalize(Profile::Fo3, Slider::AiResourceCost, 0), 5);
        assert_eq!(normalize(Profile::Sta1Classic, Slider::UnitCost, 50), DEFAULT_PERCENT);
    }

    #[test]
    fn the_default_is_exactly_one_everywhere() {
        for profile in FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
            for slider in Slider::ALL {
                assert_eq!(factor(profile, slider, DEFAULT_PERCENT), 1.0, "{profile:?} {slider:?}");
                assert_eq!(normalize(profile, slider, DEFAULT_PERCENT), DEFAULT_PERCENT, "{profile:?} {slider:?}");
            }
        }
        for slider in Slider::ALL {
            assert_eq!(factor(Profile::Sta1Classic, slider, 50), 1.0);
            assert_eq!(factor(Profile::Native, slider, 50), 1.0);
        }
    }

    #[test]
    fn the_factors_follow_each_engines_arithmetic() {
        // Stock: position times the single-precision step; an AI slider at zero takes the floor.
        assert_eq!(factor(Profile::Sta2Classic, Slider::AiBuildTime, 0), 0.01);
        assert_eq!(factor(Profile::Sta2Classic, Slider::AiResourceCost, 0), 0.01);
        assert_eq!(factor(Profile::Sta2Classic, Slider::AiResourceCost, 30), 3.0 * 0.1f32);
        assert_eq!(factor(Profile::Sta2Classic, Slider::AiBuildTime, 200), 20.0 * 0.1f32);
        assert_eq!(factor(Profile::Sta2Classic, Slider::UnitCost, 5), 0.05);
        assert_eq!(factor(Profile::Sta2Classic, Slider::UnitCost, 150), 30.0 * 0.05f32);
        // The hooks: percent / 100 rounded once; their unit cost may reach zero.
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(factor(profile, Slider::AiBuildTime, 5), 0.05, "{profile:?}");
            assert_eq!(factor(profile, Slider::AiResourceCost, 35), 0.35, "{profile:?}");
            assert_eq!(factor(profile, Slider::UnitCost, 0), 0.0, "{profile:?}");
            assert_eq!(factor(profile, Slider::UnitCost, 500), 5.0, "{profile:?}");
        }
    }
}
