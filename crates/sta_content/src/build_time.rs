//! Build time: the `buildTime` default and the game-setup build-time modifier.
//!
//! The Armada II family takes an item's build time from `buildTime` (seconds, a float), and the
//! root template gives an item without the key five seconds. The game setup carries a build-time
//! modifier: a factor the match agrees on before it starts, which scales the build time of every
//! item whose class sets `ship` or `evolve`, whoever builds it, except for one item that a fixed
//! lookup name exempts. Stock Armada II sets it with a slider of 1 to 59 steps of 0.05; the Fleet
//! Operations hooks with their own slider of 5 to 200 percent in steps of 5. Both start at 1.0.
//! Armada I has no such modifier. Read from the executables and hooks, static.
//!
//! A match keeps the modifier as a whole percent ([`normalize`]); [`modifier`] turns it into the
//! factor the profile's slider would have set, in single precision as the engines compute it.

use crate::Profile;

/// `buildTime` when the ODF has none, in the Armada II family: the root object template's 5.0
/// seconds (read from the executables, static). Armada I keeps STA64's zero (one tick).
pub const DEFAULT_SECONDS: f32 = 5.0;

/// The modifier a new game starts with, in percent (1.0; read from the executables and hooks,
/// static).
pub const DEFAULT_PERCENT: u16 = 100;

/// The one item the engine never scales: it compares the class's file name with this lookup
/// name before it applies the modifier (stock Armada II and every hook engine; read from the
/// executable, static). The hooks' recycle rule has no such exception. The engine compares case
/// by case; STA64 compares the lower-cased file name it loads by (interim).
pub const UNSCALED_FILE: &str = "8472_mothership.odf";

/// Where the profile offers the modifier: its slider as `(lowest, highest, step)` in percent, or
/// `None` where the game has none (Armada I).
///
/// - Stock Armada II and Native: 5 to 295 in steps of 5 (slider positions 1 to 59 times 0.05).
/// - The Fleet Operations hooks (3.x, Evolution, Roots): 5 to 200 in steps of 5.
pub fn range(profile: Profile) -> Option<(u16, u16, u16)> {
    match profile {
        Profile::Sta1Classic => None,
        Profile::Sta2Classic | Profile::Native => Some((5, 295, 5)),
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Some((5, 200, 5)),
    }
}

/// `percent` as the profile's slider can hold it: the nearest step, halves up, within the range;
/// [`DEFAULT_PERCENT`] where the profile has no modifier.
pub fn normalize(profile: Profile, percent: u16) -> u16 {
    let Some((low, high, step)) = range(profile) else { return DEFAULT_PERCENT };
    let snapped = (u32::from(percent) + u32::from(step) / 2) / u32::from(step) * u32::from(step);
    (snapped.clamp(u32::from(low), u32::from(high))) as u16
}

/// The factor a match with `percent` multiplies a scaled build time by, or `None` where the
/// profile has no modifier. Stock Armada II computes slider position × 0.05 in single
/// precision (read from the executable, static); the hooks set percent × 0.01 (read from the
/// hooks, static), here rounded once to single precision (the precision is inferred). Native
/// follows stock Armada II.
pub fn modifier(profile: Profile, percent: u16) -> Option<f32> {
    let percent = normalize(profile, percent);
    match profile {
        Profile::Sta1Classic => None,
        Profile::Sta2Classic | Profile::Native => Some(f32::from(percent / 5) * 0.05),
        // The hook form's Delphi code divides in extended precision and stores a single
        // (inferred from the form's types; the exact precision was not read): rounded once.
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Some((f64::from(percent) / 100.0) as f32),
    }
}

/// Which of an item's times the modifier scales, decided from its class flags when it loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SetupScale {
    /// Its build time: the class sets `ship` or `evolve`, and its file is not the exempt one.
    pub build: bool,
    /// Its recycle time. Stock Armada II and Native recycle for a share of the scaled build time,
    /// so the build rule applies. The hooks scale their own recycle time when the class sets
    /// `ship` or `trade_station` (they test the trade-station bit where the engine tests the
    /// evolve bit), with no exception (read from the hooks, static).
    pub recycle: bool,
}

impl SetupScale {
    /// The rule for an item of `profile` with the given class flags, loaded from `file` (the
    /// ODF's file name as the content names it).
    pub fn of(profile: Profile, file: &str, ship: bool, evolve: bool, trade_station: bool) -> SetupScale {
        if range(profile).is_none() {
            return SetupScale::default();
        }
        let build = (ship || evolve) && file != UNSCALED_FILE;
        let recycle = if profile.has_fo_hook() { ship || trade_station } else { build };
        SetupScale { build, recycle }
    }
}

/// `seconds` × `factor` in ticks, rounding half up, as the engine multiplies them (single
/// precision).
pub fn scaled_ticks(seconds: f32, factor: f32) -> sta_core::Tick {
    sta_core::seconds_to_ticks(f64::from(seconds.max(0.0) * factor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_profile_offers_its_own_slider() {
        assert_eq!(range(Profile::Sta1Classic), None);
        assert_eq!(range(Profile::Sta2Classic), Some((5, 295, 5)));
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(range(profile), Some((5, 200, 5)), "{profile:?}");
        }
        assert_eq!(normalize(Profile::Fo4, 295), 200);
        assert_eq!(normalize(Profile::Sta2Classic, 295), 295);
        assert_eq!(normalize(Profile::Sta2Classic, 0), 5);
        assert_eq!(normalize(Profile::Sta2Classic, 52), 50);
        assert_eq!(normalize(Profile::Sta2Classic, 53), 55);
        assert_eq!(normalize(Profile::Sta1Classic, 50), DEFAULT_PERCENT);
    }

    #[test]
    fn the_default_is_exactly_one_and_armada_one_has_none() {
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            assert_eq!(modifier(profile, DEFAULT_PERCENT), Some(1.0), "{profile:?}");
            assert_eq!(modifier(profile, 50), Some(0.5), "{profile:?}");
        }
        assert_eq!(modifier(Profile::Sta1Classic, 50), None);
        assert_eq!(scaled_ticks(20.0, 0.5), 300);
    }

    #[test]
    fn ships_and_evolve_items_scale_with_one_exception() {
        let engine = |file, ship, evolve, trade| SetupScale::of(Profile::Sta2Classic, file, ship, evolve, trade);
        assert_eq!(engine("ship.odf", true, false, false), SetupScale { build: true, recycle: true });
        assert_eq!(engine("evolve.odf", false, true, false), SetupScale { build: true, recycle: true });
        assert_eq!(engine("base.odf", false, false, true), SetupScale::default());
        assert_eq!(engine(UNSCALED_FILE, true, false, false), SetupScale::default());
        let hook = |file, ship, evolve, trade| SetupScale::of(Profile::Fo4, file, ship, evolve, trade);
        assert_eq!(hook("evolve.odf", false, true, false), SetupScale { build: true, recycle: false });
        assert_eq!(hook("trade.odf", false, false, true), SetupScale { build: false, recycle: true });
        assert_eq!(hook(UNSCALED_FILE, true, false, false), SetupScale { build: false, recycle: true });
        assert_eq!(SetupScale::of(Profile::Sta1Classic, "ship.odf", true, true, true), SetupScale::default());
    }
}
