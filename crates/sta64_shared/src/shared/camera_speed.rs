//! How much faster or slower than usual the camera scrolls, turns and zooms under a mod.
//!
//! STA64 keeps its own camera speeds in every game. A mod's `RTS_CFG.h` counts against the same file of the game it
//! is built on: twice the value there is twice STA64's speed here, the same value changes nothing
//! (decision: Cedric, 2027-01-02). The player's own settings multiply on top.
//!
//! What each entry governs is read from the executable, static (Armada II and its descendants):
//! - scrolling goes at `SCROLL_ACCELERATION` times `MAX_SCROLL_SPEED` once it has gathered speed. STA64's starts at
//!   full speed, so `INITIAL_SCROLL_SPEED`, where the gathering starts, has nothing to act on;
//! - `KEYBOARD_SCROLL_RATE` is the first value of the player's keyboard scroll speed;
//! - `ROTATION_SCROLL_COEFFICIENT` and `ZOOM_SCROLL_COEFFICIENT` are for a drag with both mouse buttons, and
//!   `CINEMATIC_ROTATION_COEFFECIENT` turns the tactical camera. STA64 takes them for all its ways to turn and zoom.

use bevy::prelude::*;
use sta_assets::cfg_h::CfgH;

/// A mod cannot make the camera slower or faster than this.
const RANGE: (f32, f32) = (0.25, 4.0);

/// Factors on STA64's camera speeds; 1 is STA64's own speed.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct CameraSpeed {
    /// Scrolling at the window's edge.
    pub edge: f32,
    /// Scrolling by key.
    pub keys: f32,
    /// Turning in the overview, and by a drag in the tactical view.
    pub turn: f32,
    /// Turning the tactical camera by key.
    pub tactical_turn: f32,
    pub zoom: f32,
}

impl Default for CameraSpeed {
    fn default() -> Self {
        CameraSpeed { edge: 1.0, keys: 1.0, turn: 1.0, tactical_turn: 1.0, zoom: 1.0 }
    }
}

impl CameraSpeed {
    /// The factors of `active` against `base`, the file of the game the mod is built on.
    pub fn of(active: Option<&CfgH>, base: Option<&CfgH>) -> Self {
        let (Some(active), Some(base)) = (active, base) else { return Self::default() };
        // An entry that is missing, zero, negative or no number in either file changes nothing.
        let value = |cfg: &CfgH, name| cfg.f32(name).filter(|v| v.is_finite() && *v > 0.0);
        let ratio = |name| value(active, name).zip(value(base, name)).map_or(1.0, |(active, base)| active / base);
        let within = |factor: f32| factor.clamp(RANGE.0, RANGE.1);
        let scroll = ratio("SCROLL_ACCELERATION") * ratio("MAX_SCROLL_SPEED");
        CameraSpeed {
            edge: within(scroll),
            keys: within(scroll * ratio("KEYBOARD_SCROLL_RATE")),
            turn: within(ratio("ROTATION_SCROLL_COEFFICIENT")),
            tactical_turn: within(ratio("CINEMATIC_ROTATION_COEFFECIENT")),
            zoom: within(ratio("ZOOM_SCROLL_COEFFICIENT")),
        }
    }

    /// The factors of the mounted mod.
    pub fn mounted(vfs: &sta_vfs::Vfs) -> Self {
        Self::of(sta_content::layered::cfg_h(vfs, "RTS_CFG.h").as_ref(), sta_content::layered::base_cfg_h(vfs, "RTS_CFG.h").as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRIES: [&str; 6] = ["SCROLL_ACCELERATION", "MAX_SCROLL_SPEED", "KEYBOARD_SCROLL_RATE", "ROTATION_SCROLL_COEFFICIENT", "CINEMATIC_ROTATION_COEFFECIENT", "ZOOM_SCROLL_COEFFICIENT"];

    /// Each entry's own value in a file where the rest are 8.
    fn file(entry: &str, value: &str) -> CfgH {
        CfgH::parse(&ENTRIES.iter().map(|name| format!("float {name} = {};\n", if *name == entry { value } else { "8.0" })).collect::<String>())
    }

    fn factors(entry: &str, value: &str) -> [f32; 5] {
        let s = CameraSpeed::of(Some(&file(entry, value)), Some(&file("", "")));
        [s.edge, s.keys, s.turn, s.tactical_turn, s.zoom]
    }

    #[test]
    fn the_same_values_change_nothing() {
        let base = file("", "");
        assert_eq!(CameraSpeed::of(Some(&base), Some(&base)), CameraSpeed::default());
        assert_eq!(CameraSpeed::of(Some(&file("MAX_SCROLL_SPEED", "16.0")), None), CameraSpeed::default());
        assert_eq!(CameraSpeed::of(None, Some(&base)), CameraSpeed::default());
    }

    #[test]
    fn each_entry_acts_on_its_own_speed() {
        assert_eq!(factors("SCROLL_ACCELERATION", "16"), [2.0, 2.0, 1.0, 1.0, 1.0]);
        assert_eq!(factors("MAX_SCROLL_SPEED", "4.0"), [0.5, 0.5, 1.0, 1.0, 1.0]);
        assert_eq!(factors("KEYBOARD_SCROLL_RATE", "16.0"), [1.0, 2.0, 1.0, 1.0, 1.0]);
        assert_eq!(factors("ROTATION_SCROLL_COEFFICIENT", "12.0"), [1.0, 1.0, 1.5, 1.0, 1.0]);
        assert_eq!(factors("CINEMATIC_ROTATION_COEFFECIENT", "12.0"), [1.0, 1.0, 1.0, 1.5, 1.0]);
        assert_eq!(factors("ZOOM_SCROLL_COEFFICIENT", "12.0"), [1.0, 1.0, 1.0, 1.0, 1.5]);
    }

    #[test]
    fn broken_values_change_nothing_and_wild_ones_are_held() {
        for broken in ["0.0", "-8.0", "fast", "inf", "NaN"] {
            for entry in ENTRIES {
                assert_eq!(factors(entry, broken), [1.0; 5], "{entry} = {broken}");
            }
        }
        assert_eq!(factors("ZOOM_SCROLL_COEFFICIENT", "8000.0")[4], 4.0);
        assert_eq!(factors("ZOOM_SCROLL_COEFFICIENT", "0.008")[4], 0.25);
    }
}
