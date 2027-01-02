//! SOD texture materials: a mesh group's `blend` name picks how its Bevy
//! material is set up (docs/WORKPLAN.md RND-04). Table driven; names not in the
//! table fall back to opaque and are logged once.
//!
//! Depth writing follows from the alpha mode in Bevy (`Opaque`/`Mask` write,
//! `Blend`/`Add` do not), so it is not a separate column.

use std::collections::HashSet;
use std::sync::Mutex;

use bevy::prelude::AlphaMode;

/// How one blend name is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialSpec {
    pub alpha_mode: AlphaMode,
    /// Ignores scene lighting (glows, beams).
    pub unlit: bool,
    /// Specular strength (Bevy `reflectance`); 0 for purely diffuse.
    pub reflectance: f32,
}

const fn spec(alpha_mode: AlphaMode, unlit: bool, reflectance: f32) -> MaterialSpec {
    MaterialSpec { alpha_mode, unlit, reflectance }
}

const OPAQUE: MaterialSpec = spec(AlphaMode::Opaque, false, 0.3);
const BLEND: MaterialSpec = spec(AlphaMode::Blend, false, 0.3);
/// Additive glow, e.g. engine and shield effects. Under the Stock look an `additive` group is lit as the hull is
/// (`hulls::HullBlend`); this is the Refit look's and the skies'.
const GLOW: MaterialSpec = spec(AlphaMode::Add, true, 0.0);

/// Lower-case blend name to setup: the names the original engine builds in (read from the executables, static; the
/// common ones measured on Armada I, Armada II, Fleet Operations 4 and Roots). A file cannot define a name, so any
/// other one is drawn solid, as the engine draws it. `lambert`, `phong` and `phon` are such names: solid, with a
/// highlight strength of STA64's own outside the Stock look.
const TABLE: &[(&str, MaterialSpec)] = &[
    ("", OPAQUE),
    // Cut out at half alpha where the picture's file has an alpha channel: `default_cut`.
    ("default", OPAQUE),
    ("opaque", OPAQUE),
    ("lambert", spec(AlphaMode::Opaque, false, 0.0)),
    ("phong", spec(AlphaMode::Opaque, false, 0.5)),
    ("phon", spec(AlphaMode::Opaque, false, 0.5)),
    ("alpha", BLEND),
    // Half the picture's alpha under the Stock look (`hulls::HullBlend::Half`); the picture's alpha elsewhere.
    ("translucent", BLEND),
    // Planet shells: a cloud layer over the ground sphere, blended by the texture's alpha (mostly clear) and lit.
    ("atmosphere", BLEND),
    // Blended by the picture's alpha and lit like any blended group.
    ("wormhole", BLEND),
    // A table entry of a file before 1.7 that blends: the Stock look also drops its texels under half alpha.
    (sta_assets::model::BLEND_TESTED, BLEND),
    ("alphathreshold", spec(AlphaMode::Mask(0.5), false, 0.3)),
    ("additive", GLOW),
    // The engine's other names, which no model of the five supported games uses: each draws as the common name with
    // the same blend. Their point filtering and the wire frame are not drawn.
    ("default_persp", OPAQUE),
    ("nofilter", OPAQUE),
    ("self_illuminating", OPAQUE),
    ("wireframe", OPAQUE),
    ("add_nomipf", GLOW),
    ("cloaked", GLOW),
    ("alpha_nof", BLEND),
    // Armada I builds `interface` solid and alpha-tested instead (read from its executable, static): not told apart.
    ("interface", BLEND),
    ("bink", OPAQUE),
    ("font", BLEND),
    // Three tenths of the picture's alpha under the Stock look (`hulls::HullBlend::Fog`); the picture's alpha elsewhere.
    ("fog", BLEND),
];

/// A group named `default` is cut out at half alpha when its picture's file has an alpha channel
/// (`sta_assets::file_has_alpha`) and the model file is of version 1.7 or later: the engine swaps the material when it
/// reads the mesh, by that exact name and the first picture alone (measured on Armada I, Armada II, Fleet Operations 4
/// and Roots; Fleet Operations 3.x read from the executable, static). A glowing mesh and a part drawn with relief are
/// not cut; the caller and `hulls::hull_material` see to those.
pub fn default_cut(blend: &str, version: f32, picture_has_alpha: bool) -> bool {
    picture_has_alpha && version >= 1.7 && blend.eq_ignore_ascii_case("default")
}

/// The table entry for a blend name, if it has one.
pub fn known(blend: &str) -> Option<MaterialSpec> {
    TABLE.iter().find(|(n, _)| n.eq_ignore_ascii_case(blend)).map(|(_, s)| *s)
}

/// The setup for a blend name; unknown names draw opaque and are logged once.
pub fn lookup(blend: &str) -> MaterialSpec {
    known(blend).unwrap_or_else(|| {
        static SEEN: Mutex<Option<HashSet<String>>> = Mutex::new(None);
        let key = blend.to_ascii_lowercase();
        if let Ok(mut seen) = SEEN.lock()
            && seen.get_or_insert_with(HashSet::new).insert(key.clone())
        {
            bevy::log::warn!("unknown SOD blend `{key}`: drawing opaque");
        }
        OPAQUE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_surveyed_name_is_mapped() {
        let names: Vec<&str> =
            include_str!("blend_names.txt").lines().map(str::trim).filter(|l| !l.starts_with('#') && !l.is_empty()).collect();
        assert!(names.len() >= 15);
        for n in names.into_iter().chain([""]) {
            assert!(known(n).is_some(), "blend `{n}` falls back");
        }
    }

    #[test]
    fn names_are_case_insensitive_and_unique() {
        assert_eq!(known("Additive"), known("additive"));
        let set: HashSet<_> = TABLE.iter().map(|(n, _)| *n).collect();
        assert_eq!(set.len(), TABLE.len());
    }

    #[test]
    fn mappings_have_expected_properties() {
        assert_eq!(lookup("alphathreshold").alpha_mode, AlphaMode::Mask(0.5));
        assert_eq!(lookup("lambert").reflectance, 0.0);
        assert!(lookup("phong").reflectance > lookup("lambert").reflectance);
        assert_eq!(lookup("atmosphere").alpha_mode, AlphaMode::Blend);
        let wormhole = lookup("wormhole");
        assert_eq!((wormhole.alpha_mode, wormhole.unlit), (AlphaMode::Blend, false), "blended by alpha and lit");
        assert_eq!(lookup(sta_assets::model::BLEND_TESTED).alpha_mode, AlphaMode::Blend);
    }

    /// The engine's rarely used names draw as the common name with the same blend.
    #[test]
    fn the_rare_built_in_names_draw_as_their_common_twins() {
        for (rare, common) in [
            ("default_persp", "opaque"),
            ("nofilter", "opaque"),
            ("self_illuminating", "opaque"),
            ("wireframe", "opaque"),
            ("add_nomipf", "additive"),
            ("cloaked", "additive"),
            ("alpha_nof", "alpha"),
            ("interface", "alpha"),
            ("bink", "opaque"),
            ("font", "alpha"),
            ("fog", "alpha"),
        ] {
            assert_eq!(known(rare), known(common), "{rare}");
        }
    }

    /// A name the engine does not build in is solid, whatever it sounds like: a file cannot define one.
    #[test]
    fn names_the_engine_does_not_know_are_solid() {
        for name in ["wtractor", "transparent", "glow", "nonesuch"] {
            assert!(known(name).is_none(), "{name}");
            assert_eq!(lookup(name), OPAQUE, "{name}");
        }
    }

    /// `default` alone is cut, by the file's alpha channel, from version 1.7 on.
    #[test]
    fn default_is_cut_by_the_pictures_file_from_version_1_7() {
        assert!(default_cut("default", 1.7, true) && default_cut("Default", 1.93, true));
        assert!(!default_cut("default", 1.7, false), "a picture without an alpha channel");
        assert!(!default_cut("default", 1.6, true), "the file's own table decides before 1.7");
        for name in ["opaque", "default_persp", "phong", "nonesuch", "alpha", ""] {
            assert!(!default_cut(name, 1.93, true), "{name}");
        }
    }

    #[test]
    fn unknown_falls_back_opaque() {
        assert!(known("nonesuch").is_none());
        assert_eq!(lookup("nonesuch"), OPAQUE);
    }
}
