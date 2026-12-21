//! A scene refuses objects whose content does not resolve (TESTBENCH,
//! "Scenes", `AllowMissing=`).
//!
//! The loader only warns about a unit whose weapon file is missing in this
//! install, or whose model names a texture the install lacks; the unit then
//! plays unarmed or draws white, and the bench reports a bug that is a hole in
//! the install. [`check_object`] turns what the loader said about the object's
//! own ODF chain (kept in [`RunConfig::content_warnings`]) and what the model
//! needs ([`RunConfig::model_check`]) into named refusals. `AllowMissing=` on
//! the scene or the object keeps a kind of reference out of the check, for
//! tests *of* broken content.

use std::sync::Arc;

use super::RunConfig;
use crate::parse::scene::{AllowMissing, SceneObject};

/// The kind of reference that did not resolve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefKind {
    Weapon,
    Ordnance,
    Model,
    Texture,
}

impl RefKind {
    pub fn name(self) -> &'static str {
        match self {
            RefKind::Weapon => "weapon",
            RefKind::Ordnance => "ordnance",
            RefKind::Model => "model",
            RefKind::Texture => "texture",
        }
    }

    fn allowed(self, a: AllowMissing) -> bool {
        match self {
            RefKind::Weapon => a.weapons,
            RefKind::Ordnance => a.ordnance,
            RefKind::Model => a.models,
            RefKind::Texture => a.textures,
        }
    }
}

/// What the model of a unit needs and the mounted install lacks, for a model
/// name: the model file itself or the textures it names.
pub type ModelCheck = Arc<dyn Fn(&str) -> Vec<(RefKind, String)> + Send + Sync>;

fn stem(name: &str) -> String {
    let n = name.trim().trim_matches('"').to_ascii_lowercase();
    n.strip_suffix(".odf").map(str::to_owned).unwrap_or(n)
}

/// The text between `after` and `before` in `s`.
fn between<'a>(s: &'a str, after: &str, before: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(after)?;
    Some(&rest[..rest.find(before)?])
}

/// What the loader's warnings say about this unit's ODF, as `(kind, name)`:
/// weapons it names that are not defined, and ordnance its weapons name that
/// has no ODF.
fn from_warnings(cfg: &RunConfig, unit: &str, weapons: &[String]) -> Vec<(RefKind, String)> {
    let warnings = &cfg.content_warnings;
    let mut out = Vec::new();
    let unit_file = format!("{unit}.odf");
    let mut named: Vec<String> = weapons.to_vec();
    for w in warnings.iter().filter(|w| w.file.eq_ignore_ascii_case(&unit_file)) {
        if let Some(name) = between(&w.message, "weapon ", " is not a defined weapon") {
            out.push((RefKind::Weapon, stem(name)));
            named.push(stem(name));
        }
    }
    for w in warnings {
        let file = stem(&w.file);
        if named.contains(&file)
            && let Some(name) = between(&w.message, "Ordnance ODF unavailable: ", ".odf")
        {
            // Guide p. 255 (#2382): a ranged object affector can operate
            // without a shot. Keep the unresolved reference in diagnostics,
            // but check the inherited launcher class before refusing a scene.
            if cfg.content.profile().is_armada2()
                && cfg.content.key(&file).and_then(|key| cfg.content.weapon(key))
                    .and_then(|w| w.raw.class_label()).is_some_and(|class| class.trim().eq_ignore_ascii_case("rangedobjectaffector"))
            {
                continue;
            }
            out.push((RefKind::Ordnance, stem(name)));
        }
    }
    out.sort_by(|a, b| (a.0 as u8, &a.1).cmp(&(b.0 as u8, &b.1)));
    out.dedup();
    out
}

/// The refusal lines for one scene object (empty: it resolves, or what is
/// missing is allowed). `scene_allow` is the `[Scene]` key.
pub fn check_object(cfg: &RunConfig, o: &SceneObject, scene_allow: AllowMissing) -> Vec<String> {
    let allow = scene_allow.union(o.allow_missing);
    let here = |kind: RefKind, name: &str| format!("scene: [Object.{}] Odf={}: {} \"{name}\" not found", o.name, o.odf, kind.name());
    let Some(unit) = cfg.key_of(&o.odf).and_then(|k| cfg.content.unit(k)) else {
        return Vec::new();
    };
    let weapons: Vec<String> = unit.hardpoints.iter().map(|h| stem(&h.weapon.odf)).collect();
    let mut missing = from_warnings(cfg, &stem(&unit.odf), &weapons);
    if let Some(check) = &cfg.model_check {
        missing.extend(check(&unit.model));
    }
    missing.into_iter().filter(|(k, _)| !k.allowed(allow)).map(|(k, n)| here(k, &n)).collect()
}

/// Every refusal of a scene's objects, in file order.
pub fn check_scene(cfg: &RunConfig, scene: &crate::parse::SceneFile) -> Vec<String> {
    scene.objects.iter().flat_map(|o| check_object(cfg, o, scene.scene.allow_missing)).collect()
}

/// Why an ODF the scene names is not in the content database, from the
/// loader's warnings (a missing `#include` skips the whole definition).
pub fn why_absent(cfg: &RunConfig, odf: &str) -> Option<String> {
    let name = cfg.aliases.get(&odf.to_ascii_lowercase()).map_or(odf, String::as_str);
    let file = format!("{}.odf", stem(name));
    cfg.content_warnings
        .iter()
        .find(|w| w.file.eq_ignore_ascii_case(&file))
        .map(|w| w.message.clone())
}
