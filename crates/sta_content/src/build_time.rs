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

/// Significand bits the Armada II family engines compute with during a game step: they set the
/// x87 precision control to 64 bits there (read from the executables, static).
const EXTENDED_BITS: u32 = 64;

/// `factor` × `seconds` as the Armada II family engines store it in a single: the product
/// rounded to the x87's extended precision ([`EXTENDED_BITS`]), then to single precision, both
/// to nearest, ties to even. `factor` is a product of two singles (exact in a double), so this is
/// the engines' single × single × single kept in a register and stored once. A non-finite or
/// zero operand, and a result outside the normal single range (no build time comes near it),
/// take the double product rounded to a single (STA64's choice).
pub fn extended_product(factor: f64, seconds: f32) -> f32 {
    let plain = (factor * f64::from(seconds)) as f32;
    if !factor.is_finite() || !seconds.is_finite() || factor == 0.0 || seconds == 0.0 {
        return plain;
    }
    // The exact product as an integer times a power of two.
    let parts = |x: f64| {
        let bits = x.to_bits();
        let exp = ((bits >> 52) & 0x7ff) as i32;
        let frac = bits & ((1 << 52) - 1);
        if exp == 0 { (frac, -1074) } else { (frac | (1 << 52), exp - 1075) }
    };
    let ((ma, ea), (mb, eb)) = (parts(factor), parts(f64::from(seconds)));
    let (mut m, mut e) = (u128::from(ma) * u128::from(mb), ea + eb);
    for keep in [EXTENDED_BITS, f32::MANTISSA_DIGITS] {
        let width = 128 - m.leading_zeros();
        if width > keep {
            let shift = width - keep;
            let (rest, half) = (m & ((1 << shift) - 1), 1u128 << (shift - 1));
            m >>= shift;
            if rest > half || (rest == half && m & 1 == 1) {
                m += 1;
            }
            e += shift as i32;
        }
    }
    // `m` now fits a single's significand (or is a power of two one bit wider).
    let Some(scale) = (-1022..=1023).contains(&e).then(|| f64::from_bits(((e + 1023) as u64) << 52)) else { return plain };
    let magnitude = m as f64 * scale;
    let single = magnitude as f32;
    if !single.is_normal() || f64::from(single) != magnitude {
        return plain;
    }
    if (factor < 0.0) != (seconds < 0.0) { -single } else { single }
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

    /// The three singles are multiplied together and rounded once: rounding the first product
    /// to a single on its own (STA64's earlier reading) lands one unit lower here.
    #[test]
    fn the_extended_product_rounds_the_three_factors_once() {
        let (slider, handicap, seconds) = (0.1f32, 0.75f32, 22.0f32);
        let once = extended_product(f64::from(slider) * f64::from(handicap), seconds);
        assert_eq!(once, 1.65f32);
        assert_eq!((slider * handicap) * seconds, f32::from_bits(1.65f32.to_bits() + 1));
        assert_eq!(sta_core::seconds_to_ticks(f64::from(once)), 49);
        // Exact products stay exact; signs and the edge cases pass through.
        assert_eq!(extended_product(0.5 * 0.75, 20.0), 7.5);
        assert_eq!(extended_product(-2.0, 3.0), -6.0);
        assert_eq!(extended_product(0.0, 3.0), 0.0);
        assert!(extended_product(f64::NAN, 3.0).is_nan());
        assert_eq!(extended_product(f64::INFINITY, 3.0), f32::INFINITY);
    }

    /// The register keeps 64 bits, not a double's 53: a product whose tail a double would round
    /// to an exact half rounds up in the register (an invented operand pair).
    #[test]
    fn the_extended_product_keeps_sixty_four_bits() {
        let (factor, seconds) = (f64::from_bits(0x4164_71c5_5555_6000), f32::from_bits(0x3f80_0003));
        assert_eq!(extended_product(factor, seconds), 10_718_767.0);
        assert_eq!((factor * f64::from(seconds)) as f32, 10_718_766.0);
    }
}
