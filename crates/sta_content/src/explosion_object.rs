//! The explosion keys the sim reads (the rest of the explosion table, [`crate::ExplosionTable`], is
//! presentation only and never digested):
//!
//! - **`createObject`** (class `rumbleexplode`, the Fleet Operations hooks). On its first frame the
//!   hooks' rumble explosion builds the ODF its `createObject` names at the explosion (read from the
//!   hooks, static; every Fleet Operations build alike). That object is a game object with its own
//!   weapons and lifetime. Armada I and stock Armada II have no such class, and Native keeps its own
//!   explosions, so nothing is read there.
//! - **`blameTheExploder`** (every explosion class, the Armada II family; default off). A craft that
//!   self-destructs, or a freighter that explodes over its latinum load, goes with its `selfDestruct`
//!   explosion; with the key set on that explosion, the kills of the ring it spawns are the exploding
//!   craft's (read from the executables, static; Fleet Operations and Roots unchanged). Armada I has
//!   no reader; Native keeps crediting the exploding craft.
//! - **`blameTheShooter`** (class `fireballexplode` and what derives from it, the Armada II family; default
//!   off), and a `selfDestruct` that names a shockwave directly: without `blameTheExploder` the ring's kills
//!   are the last attacker's of the exploding craft (read from the executables, static).
//! - **The shockwave of a unit's `fireball`** ([`DeathRing`]; the Armada II family).
//!
//! All enter the content digest.

use std::collections::{BTreeMap, BTreeSet};

use sta_core::{ContentKey, Fixed};

use crate::odf::{resolve_for_profile, stem, Loader};
use crate::{ContentDb, SelfDestructBlast, Warning};

/// The shockwave a death explosion (a unit's `fireball`) starts, and when (read from the executables, static).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeathRing {
    pub blast: SelfDestructBlast,
    /// `shockwaveDelay`, seconds: it starts once the fireball is older; zero for a `fireball` that is a shockwave itself.
    pub delay: Fixed,
    /// `shockwaveMinimum`: only a unit with a larger radius starts it.
    pub minimum: Fixed,
}

/// What the sim takes from the explosion ODFs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SimExplosions {
    /// The unit each rumble explosion builds, by explosion name.
    pub(crate) objects: BTreeMap<String, ContentKey>,
    /// The explosions with `blameTheExploder` set (Armada II family only).
    pub(crate) exploder_blamed: BTreeSet<String>,
    /// The explosions whose ring carries the exploding craft's last attacker (Armada II family only).
    pub(crate) attacker_blamed: BTreeSet<String>,
    /// The shockwave of each `fireball` that starts one that hurts (Armada II family only).
    pub(crate) death_rings: BTreeMap<String, DeathRing>,
}

/// Read the sim's explosion keys of every explosion among `names` (units' `fireball` and
/// `selfDestruct`, weapons' impact explosions). A `createObject` that is not a unit warns and builds
/// nothing; an empty value or `null` builds nothing.
pub(crate) fn read<'a>(
    names: impl IntoIterator<Item = &'a str>,
    db: &ContentDb,
    loader: &mut Loader<'_>,
    warnings: &mut Vec<Warning>,
) -> SimExplosions {
    let profile = db.profile();
    let mut out = SimExplosions::default();
    if !profile.is_armada2() {
        return out;
    }
    let mut seen = BTreeSet::new();
    for name in names {
        let key = stem(name);
        if key.is_empty() || key == "null" || !seen.insert(key.clone()) {
            continue;
        }
        let Ok(odf) = resolve_for_profile(&key, profile, loader) else { continue };
        if odf.i64("blameTheExploder").is_some_and(|v| v != 0) {
            out.exploder_blamed.insert(key.clone());
        }
        if odf.i64("blameTheShooter").is_some_and(|v| v != 0) || odf.class_label().is_some_and(|c| c.trim().eq_ignore_ascii_case(SHOCKWAVE_CLASS)) {
            out.attacker_blamed.insert(key.clone());
        }
        if !profile.has_fo_hook() || !odf.class_label().is_some_and(|c| c.trim().eq_ignore_ascii_case(RUMBLE_CLASS)) {
            continue;
        }
        let Some(object) = odf.str("createObject").map(|s| stem(s.trim())).filter(|s| !s.is_empty() && s != "null") else {
            continue;
        };
        match db.key(&object).filter(|k| db.unit(*k).is_some()) {
            Some(unit) => {
                out.objects.insert(key, unit);
            }
            None => warnings.push(Warning::new(
                format!("{key}.odf"),
                format!("createObject {object} is not a defined unit; the explosion builds nothing"),
            )),
        }
    }
    let fireballs: BTreeSet<String> = db.units().filter_map(|unit| unit.fx.explosion.as_deref()).map(stem).collect();
    for name in fireballs {
        let Ok(odf) = resolve_for_profile(&name, profile, loader) else { continue };
        let Some(blast) = crate::odf::explosion_blast(&name, profile, true, loader, warnings) else { continue };
        let itself = odf.class_label().is_some_and(|c| c.trim().eq_ignore_ascii_case(SHOCKWAVE_CLASS));
        let key = |key: &str| if itself { Fixed::ZERO } else { odf.f32(key).filter(|v| v.is_finite()).map_or(Fixed::ZERO, |v| Fixed::from_f64(f64::from(v))) };
        out.death_rings.insert(name, DeathRing { blast, delay: key("shockwaveDelay").max(Fixed::ZERO), minimum: key("shockwaveMinimum") });
    }
    out
}

/// The class label of an explosion that is a shockwave itself.
pub(crate) const SHOCKWAVE_CLASS: &str = "shockwavexplode";

/// The hooks' rumble explosion class label (read from the hooks, static).
const RUMBLE_CLASS: &str = "rumbleexplode";

#[cfg(test)]
mod tests {
    use crate::odf::load_with;
    use crate::{Overrides, Profile};

    fn load(profile: Profile, files: &[(&str, &str)]) -> (crate::ContentDb, Vec<crate::Warning>) {
        let stems = ["ship".to_owned(), "pod".to_owned()];
        load_with(profile, &Overrides::default(), &stems, &mut |name, version| {
            (version == 0).then(|| files.iter().find(|(f, _)| f.eq_ignore_ascii_case(name.trim_end_matches(".odf"))).map(|(_, t)| (*t).to_owned())).flatten()
        })
        .unwrap()
    }

    const FILES: &[(&str, &str)] = &[
        ("ship", "classLabel = \"wingman\"\nunitName = \"Ship\"\nfireball = \"boom\"\nselfDestruct = \"sboom\"\n"),
        ("pod", "classLabel = \"pod\"\nunitName = \"Pod\"\n"),
        ("boom", "classLabel = \"rumbleexplode\"\nlength = 1.0\ncreateObject = \"pod\"\n"),
        ("sboom", "classLabel = \"fireballexplode\"\nblameTheExploder = 1\n"),
    ];

    /// Under the Fleet Operations hooks a rumble explosion's `createObject` names the unit it builds; the
    /// engines without the hooks have no such class, and Native keeps its own explosions.
    #[test]
    fn a_rumble_explosion_builds_its_create_object_under_the_hooks_only() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (db, _) = load(profile, FILES);
            assert_eq!(db.explosion_object("boom"), db.key("pod"), "{profile:?}");
        }
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Native] {
            let (db, _) = load(profile, FILES);
            assert_eq!(db.explosion_object("boom"), None, "{profile:?}");
        }
    }

    /// Another explosion class does not build its `createObject`, and an unknown object warns.
    #[test]
    fn only_the_rumble_class_builds_and_an_unknown_object_warns() {
        let mut files = FILES.to_vec();
        files[2] = ("boom", "classLabel = \"fireballexplode\"\ncreateObject = \"pod\"\n");
        let (db, _) = load(Profile::Fo4, &files);
        assert_eq!(db.explosion_object("boom"), None);
        files[2] = ("boom", "classLabel = \"rumbleexplode\"\ncreateObject = \"nothing\"\n");
        let (db, warnings) = load(Profile::Fo4, &files);
        assert_eq!(db.explosion_object("boom"), None);
        assert!(warnings.iter().any(|w| w.message.contains("createObject nothing")), "{warnings:?}");
    }

    /// `blameTheExploder` is read in the Armada II family on any explosion class; Armada I has no reader
    /// and Native keeps its own rule.
    #[test]
    fn blame_the_exploder_is_read_in_the_armada_two_family() {
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (db, _) = load(profile, FILES);
            assert!(db.explosion_blames_exploder("sboom") && !db.explosion_blames_exploder("boom"), "{profile:?}");
        }
        for profile in [Profile::Sta1Classic, Profile::Native] {
            let (db, _) = load(profile, FILES);
            assert!(!db.explosion_blames_exploder("sboom"), "{profile:?}");
        }
        // Read as the engine's integer reader takes it: the whole part.
        for (value, on) in [("1.0", true), ("0.5", false)] {
            let mut files = FILES.to_vec();
            let text = format!("classLabel = \"fireballexplode\"\nblameTheExploder = {value}\n");
            files[3] = ("sboom", &text);
            let (db, _) = load(Profile::Fo4, &files);
            assert_eq!(db.explosion_blames_exploder("sboom"), on, "{value}");
        }
    }

    /// A ring carries the exploding craft's last attacker with `blameTheShooter`, or when the explosion is a
    /// shockwave itself; the Armada II family only.
    #[test]
    fn blame_the_shooter_and_a_direct_shockwave_blame_the_last_attacker() {
        let mut files = FILES.to_vec();
        for (text, blamed) in [
            ("classLabel = \"fireballexplode\"\nblameTheShooter = 1\n", true),
            ("classLabel = \"shockwavexplode\"\n", true),
            ("classLabel = \"fireballexplode\"\n", false),
        ] {
            files[3] = ("sboom", text);
            for profile in Profile::ALL {
                let (db, _) = load(profile, &files);
                assert_eq!(db.explosion_blames_attacker("sboom"), blamed && profile.is_armada2(), "{profile:?}: {text}");
            }
        }
    }

    /// A `fireball`'s shockwave with its delay and minimum, or the `fireball` itself when it is one; none
    /// without damage, and none in Armada I and Native.
    #[test]
    fn a_fireballs_shockwave_is_the_death_ring() {
        let ring = "classLabel = \"shockwavexplode\"\ndamageBase = 40\nradiusFactor = 2\nrate = 100\nshockwaveDelay = 9\n";
        let boom = "classLabel = \"fireballexplode\"\nshockwave = \"ring\"\nshockwaveDelay = 0.5\nshockwaveMinimum = 30\n";
        let mut files = FILES.to_vec();
        files.push(("ring", ring));
        for (text, delay, minimum) in [(boom, 0.5, 30.0), (ring, 0.0, 0.0)] {
            files[2] = ("boom", text);
            for profile in Profile::ALL {
                let (db, _) = load(profile, &files);
                let found = db.death_ring(db.unit(db.key("ship").unwrap()).unwrap()).map(|r| {
                    (r.blast.damage.to_f32(), r.blast.radius_factor.to_f32(), r.delay.to_f32(), r.minimum.to_f32())
                });
                assert_eq!(found, profile.is_armada2().then_some((40.0, 2.0, delay, minimum)), "{profile:?}: {text}");
            }
        }
        files[2] = ("boom", boom);
        files[4] = ("ring", "classLabel = \"shockwavexplode\"\ndamageBase = 0\n");
        let (db, _) = load(Profile::Fo4, &files);
        assert!(db.death_ring(db.unit(db.key("ship").unwrap()).unwrap()).is_none(), "a ring that hurts nobody is only drawn");
    }

    /// The keys enter the content digest.
    #[test]
    fn the_sim_explosion_keys_enter_the_digest() {
        let (a, _) = load(Profile::Fo4, FILES);
        let mut files = FILES.to_vec();
        files[2] = ("boom", "classLabel = \"rumbleexplode\"\nlength = 1.0\n");
        let (b, _) = load(Profile::Fo4, &files);
        assert_ne!(a.digest(), b.digest());
        files = FILES.to_vec();
        files[3] = ("sboom", "classLabel = \"fireballexplode\"\n");
        let (c, _) = load(Profile::Fo4, &files);
        assert_ne!(a.digest(), c.digest());
        files = FILES.to_vec();
        files[3] = ("sboom", "classLabel = \"fireballexplode\"\nblameTheExploder = 1\nblameTheShooter = 1\n");
        let (d, _) = load(Profile::Fo4, &files);
        assert_ne!(a.digest(), d.digest());
        files = FILES.to_vec();
        files.push(("ring", "classLabel = \"shockwavexplode\"\ndamageBase = 40\n"));
        files[2] = ("boom", "classLabel = \"rumbleexplode\"\nlength = 1.0\ncreateObject = \"pod\"\nshockwave = \"ring\"\n");
        let (e, _) = load(Profile::Fo4, &files);
        assert_ne!(a.digest(), e.digest());
        files[2] = ("boom", "classLabel = \"rumbleexplode\"\nlength = 1.0\ncreateObject = \"pod\"\nshockwave = \"ring\"\nshockwaveDelay = 1.0\n");
        let (f, _) = load(Profile::Fo4, &files);
        assert_ne!(e.digest(), f.digest());
    }
}
