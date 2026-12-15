//! The seeking-mine keys of the Armada II engine's `minearray` craft class (read from the
//! executable, static; the Fleet Operations engines and Roots carry the same class). Armada I has
//! no such class, and no other class reads these keys.

use sta_core::Fixed;

use crate::odf::Reader;
use crate::{MineArray, Profile};

/// `detectRange` when absent (the engine's default; read from the executable, static).
const DETECT_RANGE: f64 = 500.0;
/// `acceleration` when absent (the engine's default; read from the executable, static).
const ACCELERATION: f64 = 1.0;
/// `drag` when absent (the engine's default; read from the executable, static).
const DRAG: f64 = 1.0;
/// `returnSpeed` when absent (the engine's default; read from the executable, static).
const RETURN_SPEED: f64 = 50.0;
/// `slowdownDist` when absent (the engine's default; read from the executable, static).
const SLOWDOWN_DIST: f64 = 50.0;
/// `accelCont` when absent (the engine's default; read from the executable, static).
const ACCEL_CONT: f64 = 25.0;

/// The mine keys of a unit of `class` under `profile`; `None` unless it is an Armada II family
/// `minearray`.
///
/// `destructRadius` falls back to the class prototype's `acceleration` (1.0), not to the
/// prototype's own radius: the engine's reader passes that slot as the default (read from the
/// executable, static; kept as the engine has it).
pub(crate) fn read(class: &str, r: &mut Reader, profile: Profile) -> Option<MineArray> {
    if !profile.is_armada2() || class != "minearray" {
        return None;
    }
    let mut num = |key: &str, default: f64| Fixed::from_f64(r.num(key).unwrap_or(default));
    Some(MineArray {
        detect_range: num("detectRange", DETECT_RANGE),
        drag: num("drag", DRAG),
        acceleration: num("acceleration", ACCELERATION),
        destruct_radius: num("destructRadius", ACCELERATION),
        return_speed: num("returnSpeed", RETURN_SPEED),
        slowdown_dist: num("slowdownDist", SLOWDOWN_DIST),
        accel_cont: num("accelCont", ACCEL_CONT),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ContentDb, Overrides};

    fn mine(profile: Profile, class: &str, body: &str) -> Option<MineArray> {
        let text = format!("classLabel = \"{class}\"\n{body}");
        let mut read = |name: &str, _| (name == "mine.odf").then(|| text.clone());
        let db: ContentDb = crate::odf::load_with(profile, &Overrides::default(), &["mine".to_owned()], &mut read).unwrap().0;
        db.key("mine").and_then(|key| db.unit(key)).and_then(|unit| unit.mine_array)
    }

    #[test]
    fn absent_keys_take_the_engine_defaults() {
        let m = mine(Profile::Sta2Classic, "minearray", "").unwrap();
        let f = |v: f64| Fixed::from_f64(v);
        assert_eq!(
            (m.detect_range, m.acceleration, m.accel_cont, m.drag, m.return_speed, m.slowdown_dist),
            (f(500.0), f(1.0), f(25.0), f(1.0), f(50.0), f(50.0))
        );
        assert_eq!(m.destruct_radius, f(1.0), "the reader's default is the prototype's acceleration");
    }

    #[test]
    fn the_keys_are_read_in_every_armada_two_family_profile() {
        let body = "detectRange = 300\nacceleration = 2000\naccelCont = 10\ndrag = 0.5\ndestructRadius = 120\nreturnSpeed = 40\nslowdownDist = 80\n";
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let m = mine(profile, "minearray", body).unwrap();
            assert_eq!(m.acceleration, Fixed::from_int(2000));
            assert_eq!((m.accel_cont, m.drag, m.destruct_radius), (Fixed::from_int(10), Fixed::from_f64(0.5), Fixed::from_int(120)));
            assert_eq!((m.detect_range, m.return_speed, m.slowdown_dist), (Fixed::from_int(300), Fixed::from_int(40), Fixed::from_int(80)));
        }
    }

    #[test]
    fn armada_one_and_other_classes_have_no_mine_array() {
        // Armada I has no mine array class: the file creates no object at all.
        assert_eq!(mine(Profile::Sta1Classic, "minearray", "acceleration = 5\n"), None);
        assert_eq!(mine(Profile::Sta2Classic, "craft", "acceleration = 5\nreturnSpeed = 9\n"), None);
    }
}
