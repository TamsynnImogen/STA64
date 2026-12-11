//! Asteroid field rules the original engine applies to its `asteroidfield` ODFs (render only: the
//! rocks' motion runs only while a field is on screen, so none of this touches the sim).

/// Rocks a field makes when its ODF has no `minAsteroids` (rule: read from the executable, static).
pub const DEFAULT_MIN_ASTEROIDS: i64 = 7;

/// Rocks a field makes when its ODF has no `maxAsteroids` (rule: read from the executable, static).
pub const DEFAULT_MAX_ASTEROIDS: i64 = 10;

/// How many rocks a field with `odf` makes, `roll` in [0, 1): `minAsteroids` plus a uniform draw
/// over `0..=maxAsteroids - minAsteroids` (rule: read from the executable, static). A maximum below
/// the minimum gives the minimum (our choice; not measured).
pub fn asteroid_count(odf: &sta_odf::Odf, roll: f32) -> i64 {
    let lo = odf.i64("minAsteroids").unwrap_or(DEFAULT_MIN_ASTEROIDS).max(0);
    let hi = odf.i64("maxAsteroids").unwrap_or(DEFAULT_MAX_ASTEROIDS).max(lo);
    lo + (((hi - lo + 1) as f32 * roll) as i64).min(hi - lo)
}

/// How fast the whole field turns about its centre, rad/s: none. `orbitingSpeed` is not a field
/// spin in the original (rule: read from the executable, static) but the strength of the forces
/// between its rocks, which also set each rock's starting speed. Interim: that force model is not
/// implemented yet, so the key moves nothing.
pub fn field_spin(_odf: &sta_odf::Odf) -> f32 {
    0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn odf(text: &str) -> sta_odf::Odf {
        sta_odf::resolve("field.odf", &mut |_| Some(text.to_owned())).unwrap()
    }

    #[test]
    fn counts_default_to_the_engine_range() {
        let f = odf("classLabel = \"asteroidfield\"\n");
        assert_eq!(asteroid_count(&f, 0.0), DEFAULT_MIN_ASTEROIDS);
        assert_eq!(asteroid_count(&f, 0.999_999), DEFAULT_MAX_ASTEROIDS);
        for i in 0..100 {
            let n = asteroid_count(&f, i as f32 / 100.0);
            assert!((DEFAULT_MIN_ASTEROIDS..=DEFAULT_MAX_ASTEROIDS).contains(&n), "{n}");
        }
    }

    #[test]
    fn counts_follow_the_odf_keys() {
        let f = odf("minAsteroids = 2\nmaxAsteroids = 4\n");
        assert_eq!(asteroid_count(&f, 0.0), 2);
        assert_eq!(asteroid_count(&f, 0.999_999), 4);
        let g = odf("minAsteroids = 5\nmaxAsteroids = 1\n");
        assert_eq!(asteroid_count(&g, 0.5), 5);
    }

    /// `orbitingSpeed` is not degrees per second of a field turn: a field with it set stands still.
    #[test]
    fn orbiting_speed_does_not_spin_the_field() {
        assert_eq!(field_spin(&odf("orbitingSpeed = 3.0\n")), 0.0);
        assert_eq!(field_spin(&odf("orbitingSpeed = 90\n")), 0.0);
    }
}
