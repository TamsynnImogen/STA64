//! Which model a shield hit draws: the shield-effect types by name, and the models crafts name for them. The rules and
//! their grades are in the parent module's text.

use std::collections::BTreeSet;

use sta_content::{ContentDb, Profile, UnitDef, WeaponDef};

use super::rules::ShieldDrawing;
use crate::render::fx::{stock_shields_down, stock_shots};

/// The shield-hit model STA64 looks up when an ordnance names no other type (no data key names this one; read from
/// the executable, static). A mod's mounted files may replace it.
pub const DEFAULT_MODEL: &str = "xshldx01";
/// The shield-effect types the engine raises by number for the shield beams (`stock_shots::ShieldBeam`), as indices into
/// [`shield_types`] (read from the executables, static).
pub(in crate::render::fx) const PLAIN_HIT: usize = 0;
pub(in crate::render::fx) const SHIELD_ADD: usize = 2;
pub(in crate::render::fx) const SHIELD_SUB: usize = 3;
pub(super) const FLEET_OPS_HIT_KEYS: [&str; 2] = ["ShieldHit", "ShieldHitCritical"];

/// Every FO hook build picks a craft's `ShieldHit` / `ShieldHitCritical` model by the shield level
/// (read from the hooks, static); the default cap stays per game.
pub(super) fn reads_cap_keys(profile: Profile) -> bool {
    ShieldDrawing::of(profile) == ShieldDrawing::Hooks
}

/// The plain hit's model: the first entry of the game's type list ([`shield_types`]).
pub(super) fn default_cap_model(profile: Profile) -> &'static str {
    shield_types(profile)[0]
}

/// Whether a cap's flipbook counts from its own hit instead of from the game clock: every Fleet Operations hook (FO 3.x,
/// FO 4, Roots) starts the animation of each shield effect it makes, which the stock engines do not (read from the hooks
/// and the executable, static; the shared clock of Armada II measured).
pub(super) fn flipbook_starts_at_hit(profile: Profile) -> bool {
    ShieldDrawing::of(profile) == ShieldDrawing::Hooks
}

/// The model `def` names with `key`, read as the engines read a string: the text between the first two quotes.
pub(super) fn cap_model_name(def: &UnitDef, key: &str) -> Option<String> {
    let name = def.raw.quoted(key)?.trim();
    (!name.is_empty()).then(|| name.to_ascii_lowercase().trim_end_matches(".sod").to_owned())
}

/// The engine's shield-effect types after the plain hit (index 0, [`DEFAULT_MODEL`]), by their stock model names
/// (lookup names: an ordnance's `shieldGeometryName` picks a type by name; read from the executables, static).
/// Armada I knows every type but the last, the Armada II family all eight.
pub(super) const SHIELD_TYPES: [&str; 8] = [
    DEFAULT_MODEL,
    stock_shields_down::MODEL,
    "wshldadd",
    "wshldsub",
    "wcorbrfr",
    "wshldrmd",
    "wmanhiem",
    "WEclairlink1",
];

/// The same list under every Fleet Operations hook (FO 3.x, FO 4, Roots): the hooks rename the first four types in
/// the engine's table, so these names pick them and load their models, and the stock names of those four are no
/// longer types (read from the hooks, static).
pub(super) const FLEET_OPS_SHIELD_TYPES: [&str; 8] = [
    "shield_hit",
    stock_shields_down::FLEET_OPS_MODEL,
    "shield_add",
    "shield_sub",
    "wcorbrfr",
    "wshldrmd",
    "wmanhiem",
    "WEclairlink1",
];

/// The game's shield-effect types by name: Armada I every stock type but the last, stock Armada II and Native the
/// stock eight, the Fleet Operations hooks their renamed list (read from the executables and hooks, static).
pub(super) fn shield_types(profile: Profile) -> &'static [&'static str] {
    ShieldDrawing::of(profile).types()
}

/// The craft key each type after the plain hit takes its model from under a Fleet Operations hook (read from the
/// hooks, static); the plain hit's are [`FLEET_OPS_HIT_KEYS`].
pub(super) const FLEET_OPS_TYPE_KEYS: [&str; 7] = ["ShieldDown", "ShieldAdd", "ShieldSub", "ShieldSpecial1", "ShieldSpecial2", "ShieldSpecial3", "ShieldSpecial4"];

/// The shield-effect type an ordnance's hits draw: the index of its `shieldGeometryName` in the game's type list
/// ([`shield_types`]), 0 (the plain hit) without the key, `None` for a name not in the list. Armada I and the Armada II
/// family compare the name without regard to letter case (read from the executables, static); Native compares it
/// exactly.
pub fn shield_type(profile: Profile, def: &WeaponDef) -> Option<usize> {
    let legacy = profile.is_original_game();
    let same = |t: &str, name: &str| if legacy { t.eq_ignore_ascii_case(name) } else { t == name };
    match def.look.shield_geometry.as_deref() {
        None => Some(0),
        Some(name) => shield_types(profile).iter().position(|t| same(t, name)),
    }
}

/// Whether a name not in the type list draws the target craft's `ShieldDown` model: Roots' hook takes that key for such
/// a type (read from the hooks, static). Elsewhere, and on a craft without the key, the original reads outside its
/// type table (expected to fail, a bench question); STA64 draws the plain hit there instead, a deliberate deviation.
pub(super) fn unknown_type_draws_shield_down(profile: Profile) -> bool {
    profile == Profile::Fo4
}

/// The model of a hit of shield-effect type `ty` on a craft of `def` (`None`: the default cap): the plain hit's per
/// [`impact_model`]; another type's the craft's key for it under a Fleet Operations hook, else the type's stock model.
/// A name not in the list ([`shield_type`] `None`) draws per [`unknown_type_draws_shield_down`].
pub(super) fn type_model(profile: Profile, def: Option<&UnitDef>, fraction: f32, ty: Option<usize>) -> Option<String> {
    let Some(ty) = ty else {
        let down = unknown_type_draws_shield_down(profile).then(|| def.and_then(|d| cap_model_name(d, FLEET_OPS_TYPE_KEYS[0]))).flatten();
        return down.or_else(|| impact_model(profile, def, fraction));
    };
    if ty == 0 {
        return impact_model(profile, def, fraction);
    }
    let own = def.and_then(|d| ShieldDrawing::of(profile).craft_model(d, FLEET_OPS_TYPE_KEYS[ty - 1]));
    Some(own.unwrap_or_else(|| shield_types(profile)[ty].to_ascii_lowercase()))
}

/// The model of shield-effect type `ty` (after the plain hit) on a craft of `def` as a special's bubble draws it
/// (`stock_bubbles.rs`): under a Fleet Operations hook the craft's own key for the type, else the type's stock model, as
/// an ordnance's hit of that type ([`type_model`]). `None` for the plain hit or a type the game does not have.
pub(in crate::render::fx) fn special_type_model(profile: Profile, def: Option<&UnitDef>, ty: usize) -> Option<String> {
    (ty > 0 && ty < shield_types(profile).len()).then(|| type_model(profile, def, 1.0, Some(ty))).flatten()
}

/// Every model a type other than the plain hit may draw, for the ordnance in `db`: the stock model of each type the
/// ordnance name or a shield beam raises, and under a Fleet Operations hook every craft's key for those types.
pub(super) fn type_models(db: &ContentDb) -> BTreeSet<String> {
    let profile = db.profile();
    let named: Vec<Option<usize>> = db.weapons().filter(|w| w.look.shield_geometry.is_some()).map(|w| shield_type(profile, w)).collect();
    let beams = db.weapons()
        .filter_map(|w| stock_shots::special_look(profile, stock_shots::drawing_class(w))?.shield_beam)
        .flat_map(|beam| beam.types().iter().copied());
    let types: BTreeSet<usize> = named.iter().flatten().copied().filter(|t| *t > 0).chain(beams).collect();
    let mut names: BTreeSet<String> = types.iter().map(|t| shield_types(profile)[*t].to_ascii_lowercase()).collect();
    if reads_cap_keys(profile) {
        names.extend(db.units().flat_map(|unit| types.iter().filter_map(|t| cap_model_name(unit, FLEET_OPS_TYPE_KEYS[t - 1]))));
    }
    if unknown_type_draws_shield_down(profile) && named.contains(&None) {
        names.extend(db.units().filter_map(|unit| cap_model_name(unit, FLEET_OPS_TYPE_KEYS[0])));
    }
    names
}

pub(super) fn impact_model(profile: Profile, def: Option<&UnitDef>, fraction: f32) -> Option<String> {
    // Roots: a class whose hit effects see full shields never shows its critical model.
    let fraction = if def.is_some_and(|d| d.hit_effects_see_full_shields(profile)) { 1.0 } else { fraction };
    // The original stores the fraction as a float and compares it to a
    // wider 0.2 constant. Widening here preserves the same boundary.
    let key = FLEET_OPS_HIT_KEYS[usize::from(f64::from(fraction) <= 0.2)];
    ShieldDrawing::of(profile).craft_model(def?, key)
}
