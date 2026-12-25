//! The Stock look's shield hit (#1041): a spherical cap model on the shield ellipsoid, coloured by the shield
//! level, drawn additively for the ordnance's `shieldDuration`. The Remaster look (`RenderProfile::Refit`)
//! draws the procedural ripple of `impacts.rs`, which also supplies shield hits under Stock when
//! the mounted files lack a usable cap ([`Effect::ShieldHits`]).
//!
//! The rules and their grades (read from data: a key's presence; read from the executable, static: what
//! the code does; measured: on the original in a bench session):
//!
//! - **One cap per hit.** No limit on their number, no merging, no pruning; they coexist, each with its own
//!   colour and life (read from the executable, static; measured).
//! - **When.** The target is a craft (not a planet), the ordnance does not set `ignoreShield`, and the target's
//!   shields are up (read from the executable, static; measured). With shields down the hull hit draws
//!   the impact flare instead (`stock_flares.rs`).
//! - **Explosion rings** raise none, whatever set them off: only ordnance asks for a cap (read from the executables,
//!   static). Their `Hit` names no weapon.
//! - **Torpedoes** (Armada II family): one that meets raised shields draws its cap whatever its damage does there, also
//!   with no damage at all or with damage for the hull only (`damageMode` 1, Fleet Operations hooks): the stock missile
//!   routine, which the hooks' own torpedo class runs unchanged, asks for the craft, `ignoreShield`, the shields and the
//!   contact only (read from the executable and the hooks, static; [`asks_only_for_raised_shields`]). Other projectiles
//!   the shield absorbs nothing of draw none here (not established).
//! - **Beams** (the classes `stock_shots.rs` draws): when the beam first reaches its target, once per beam,
//!   its pole at the beam's end; the pole follows the beam's end while the beam lives, then stays fixed in
//!   the target's frame; a cap shorter than the beam ends early and never comes back (measured; the following
//!   read from the executable, static, not measured on a moving target, so the moving-target pole is
//!   INTERIM). The beam's end on the shield is the shared ellipsoid rule of `stock_shots.rs`.
//! - **Every other hit with shields absorbing** (projectiles, and beams of a class with no stock drawing):
//!   at the `Hit` event, on impact (measured for torpedoes). The pole faces the side the shot came from: the
//!   reverse of a stock-drawn shot's flight direction; for a shot with no stock drawing, from the target
//!   toward the shooter (INTERIM, not established).
//! - **Armada I's single pool** counts as the shields, though the view holds it as hull: [`a1_pool_up`], [`a1_flash`].
//! - **The model** comes from the mounted files. Every Fleet Operations hook build chooses the unit's
//!   `ShieldHitCritical` at or below 20 percent and `ShieldHit` above it. Their generic cap is
//!   `shield_hit`, the hooks' name for the engine's first type ([`shield_types`]). Stock uses `xshldx01`. Caps use the finest available mesh detail and additive blending.
//! - **Frame** (read from the executable, static; the scale measured to about 2 percent): the target's
//!   transform, then the shield ellipsoid's axes divided by the model's database radius, then the rotation
//!   that turns the cap's pole toward the hit on the ellipsoid's unit sphere. The database radius is the
//!   largest vertex distance from the centre of the model's bounding box ([`database_radius`]). This places
//!   authored cap art slightly outside the model-fitted ellipsoid. The reconstructed ring sits on the same
//!   ellipsoid where the beam ends. The roll about the pole
//!   is not established (the shortest turn from the pole is taken, INTERIM). A craft drawn at a scale of its own (the
//!   strategic view's growth of a small craft, a wormhole transit's stretch, a colony ship's landing shrink;
//!   `render::units::DrawnScale`) has its caps drawn at that scale too, axis by axis of the cap, about the shield's
//!   centre ([`shield_draw_scale`]). Under Roots every craft's cap takes its `shieldScale` as well, whatever its drawn size
//!   ([`shield_collision_scale`]; read from the hook and executable, static); the key also moves where a beam ends, and
//!   the cap's pole follows that end radially. The Fleet
//!   Operations hooks also double the cap: FO 3.x always, FO 4 and Roots when `SHIELD_EFFECT_RESCALE` is 1
//!   (`ShotCfg::shield_hit_scale`; read from the executable, static).
//! - **Authored directional shields** (#2423): ordinary hits follow the impacted
//!   sector. The effect ends when the sector empties, even while another sector
//!   remains charged. See `shield_sectors` for the resolved-weapon rule.
//! - **Colour** (read from the executable, static; the gain measured on Armada II's frames): unlit, texel times [`GAIN`]
//!   times (1 - f, f, 0), where f is the shield fraction. In Armada II, Fleet Operations and Roots the product is of the stored
//!   numbers, clamped at full, not of linear light ([`shield_tint_style`]; Roots draws with the same unchanged engine
//!   routines, read from the executable, static; the gain is not measured in Armada I, Fleet Operations and Roots).
//!   Armada I (INTERIM) and Native content keep the linear product. Fleet Operations 4 and Roots use the mounted
//!   texture without a damage tint when `SHIELD_EFFECT_DAMAGE_COLORED` differs from 1.
//!   Projectiles take f after their damage: the view's pool after that tick. Beams take f before their
//!   damage (the original applies a beam's damage at the end of its life): under `beam_damage_at_end`, where the
//!   sim does the same, the view's pool of the side the beam lands on when the beam arrives
//!   ([`beam_side_fraction`], #1068); otherwise the view's pool plus the absorbed damage of that beam's `Hit`
//!   (INTERIM, for every profile without the switch). Stock Armada II refreshes the fraction
//!   from the whole shield pool while the beam remains attached (static); a detached cap keeps its last tint.
//! - **Blend.** Added exactly (the texture's alpha darkens nothing; measured), two-sided, depth test on
//!   (measured), depth write off (INTERIM: not established).
//! - **Layers.** Legacy meshes keep their own texture, UVs and animation. A model's sprite
//!   nodes play from the hit (hook trigger, static, sprite timing interim). Only native
//!   content can request the continuous reconstruction of the standard ring.
//! - **Animation and life.** The model's material names a texture flipbook (a sprite-table animation); its cell
//!   is picked from the game clock, frozen while the game is paused. In Armada I, Armada II and Native content it is the
//!   same for every cap and a new hit does not start at cell 0 (measured on shot sheets at one window size; the same evaluator for model-material flipbooks: read from the executable, static; the rule is [`flipbook_rect`]'s). Under every
//!   Fleet Operations hook each cap's flipbook starts at its hit ([`flipbook_starts_at_hit`]). A cap lives `shieldDuration` seconds ([`DEFAULT_DURATION`] without the key),
//!   a hard cut on the game clock in the original (measured). The reconstructed ring uses the hit's
//!   own age within this lifetime, fading as it reaches the rim.
//! - **Type.** An ordnance's `shieldGeometryName` picks the shield-effect type its hits draw, by name from the
//!   engine's list, letter case aside (Armada I every type but the last, the Armada II family eight, the Fleet
//!   Operations hooks with the first four renamed; [`shield_type`]); without the key, the plain hit. A name not in the
//!   list draws the target craft's `ShieldDown` model in Roots, else the plain hit (a deliberate deviation from the
//!   original's read outside its table).
//!   A type other than the plain hit draws that type's stock model, under a Fleet Operations hook the target craft's
//!   key for the type (`ShieldDown`, `ShieldAdd`, `ShieldSub`, `ShieldSpecial1` to `4`) when it has one (read from
//!   the executables and hooks, static). Colour and life are the plain hit's; a model that cannot be loaded as a cap
//!   draws the default cap (INTERIM), and the log names it once per mount.
//! - **Not drawn here**: the shields-down bands (they wait for the sim's zero-shield hold, issue #1101), the
//!   types a special raises as a whole-shield bubble (reflector, remodulation, gemini, clairvoyant link:
//!   `stock_bubbles.rs`, with the same per-craft model through [`special_type_model`]), the special weapons that raise
//!   the add or subtract type themselves, the cloak rule, a beam's refresh outside stock Armada II. A cap is drawn
//!   only while its target is visible.

use std::collections::{BTreeSet, HashMap};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sta_assets::model::{Model, NodeKind};
use sta_assets::spr_anim;
use sta_content::{A1SpecialKind, ContentDb, Profile, UnitDef, WeaponDef};
use sta_sim::command::Target;
use sta_sim::specials::StatusKind;
use sta_sim::{ContentKey, EntityId, SimEvent, TICK_HZ, Tick};

use super::impacts::facing_dir;
use super::shield_sectors::Sector;
use super::stock_shots::{ShotParams, ShotPath, StockShot, StockShotMaterial, StockShots, shield_tint_style, update_shots};
use super::weapons::{point, shifted};
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::profile::{Effect, ProfileEffects};
use crate::render::sprites::SpriteTables;
use crate::sim_link::{ContentRes, SimLink, SimMsg};

/// The shield-hit model STA64 looks up when an ordnance names no other type (no data key names this one; read from
/// the executable, static). A mod's mounted files may replace it.
pub const DEFAULT_MODEL: &str = "xshldx01";
const FLEET_OPS_HIT_KEYS: [&str; 2] = ["ShieldHit", "ShieldHitCritical"];

/// Every FO hook build picks a craft's `ShieldHit` / `ShieldHitCritical` model by the shield level
/// (read from the hooks, static); the default cap stays per game.
fn reads_cap_keys(profile: Profile) -> bool {
    profile.has_fo_hook()
}

/// The plain hit's model: the first entry of the game's type list ([`shield_types`]).
fn default_cap_model(profile: Profile) -> &'static str {
    shield_types(profile)[0]
}

/// Whether a cap's flipbook counts from its own hit instead of from the game clock: every Fleet Operations hook (FO 3.x,
/// FO 4, Roots) starts the animation of each shield effect it makes, which the stock engines do not (read from the hooks
/// and the executable, static; the shared clock of Armada II measured).
fn flipbook_starts_at_hit(profile: Profile) -> bool {
    profile.has_fo_hook()
}

/// The model `def` names with `key`, read as the engines read a string: the text between the first two quotes.
fn cap_model_name(def: &UnitDef, key: &str) -> Option<String> {
    let name = def.raw.quoted(key)?.trim();
    (!name.is_empty()).then(|| name.to_ascii_lowercase().trim_end_matches(".sod").to_owned())
}

/// The engine's shield-effect types after the plain hit (index 0, [`DEFAULT_MODEL`]), by their stock model names
/// (lookup names: an ordnance's `shieldGeometryName` picks a type by name; read from the executables, static).
/// Armada I knows every type but the last, the Armada II family all eight.
const SHIELD_TYPES: [&str; 8] = [
    DEFAULT_MODEL,
    super::stock_shields_down::MODEL,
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
const FLEET_OPS_SHIELD_TYPES: [&str; 8] = [
    "shield_hit",
    super::stock_shields_down::FLEET_OPS_MODEL,
    "shield_add",
    "shield_sub",
    "wcorbrfr",
    "wshldrmd",
    "wmanhiem",
    "WEclairlink1",
];

/// The game's shield-effect types by name: Armada I every stock type but the last, stock Armada II and Native the
/// stock eight, the Fleet Operations hooks their renamed list (read from the executables and hooks, static).
fn shield_types(profile: Profile) -> &'static [&'static str] {
    match profile {
        Profile::Sta1Classic => &SHIELD_TYPES[..SHIELD_TYPES.len() - 1],
        _ if profile.has_fo_hook() => &FLEET_OPS_SHIELD_TYPES,
        _ => &SHIELD_TYPES,
    }
}

/// The craft key each type after the plain hit takes its model from under a Fleet Operations hook (read from the
/// hooks, static); the plain hit's are [`FLEET_OPS_HIT_KEYS`].
const FLEET_OPS_TYPE_KEYS: [&str; 7] = ["ShieldDown", "ShieldAdd", "ShieldSub", "ShieldSpecial1", "ShieldSpecial2", "ShieldSpecial3", "ShieldSpecial4"];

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
fn unknown_type_draws_shield_down(profile: Profile) -> bool {
    profile == Profile::Fo4
}

/// The model of a hit of shield-effect type `ty` on a craft of `def` (`None`: the default cap): the plain hit's per
/// [`impact_model`]; another type's the craft's key for it under a Fleet Operations hook, else the type's stock model.
/// A name not in the list ([`shield_type`] `None`) draws per [`unknown_type_draws_shield_down`].
fn type_model(profile: Profile, def: Option<&UnitDef>, fraction: f32, ty: Option<usize>) -> Option<String> {
    let Some(ty) = ty else {
        let down = unknown_type_draws_shield_down(profile).then(|| def.and_then(|d| cap_model_name(d, FLEET_OPS_TYPE_KEYS[0]))).flatten();
        return down.or_else(|| impact_model(profile, def, fraction));
    };
    if ty == 0 {
        return impact_model(profile, def, fraction);
    }
    let own = reads_cap_keys(profile).then(|| def.and_then(|d| cap_model_name(d, FLEET_OPS_TYPE_KEYS[ty - 1]))).flatten();
    Some(own.unwrap_or_else(|| shield_types(profile)[ty].to_ascii_lowercase()))
}

/// The model of shield-effect type `ty` (after the plain hit) on a craft of `def` as a special's bubble draws it
/// (`stock_bubbles.rs`): under a Fleet Operations hook the craft's own key for the type, else the type's stock model, as
/// an ordnance's hit of that type ([`type_model`]). `None` for the plain hit or a type the game does not have.
pub(super) fn special_type_model(profile: Profile, def: Option<&UnitDef>, ty: usize) -> Option<String> {
    (ty > 0 && ty < shield_types(profile).len()).then(|| type_model(profile, def, 1.0, Some(ty))).flatten()
}

/// Every model a type other than the plain hit may draw, for the ordnance in `db`: the stock model of each type the
/// ordnance name, and under a Fleet Operations hook every craft's key for those types.
fn type_models(db: &ContentDb) -> BTreeSet<String> {
    let profile = db.profile();
    let named: Vec<Option<usize>> = db.weapons().filter(|w| w.look.shield_geometry.is_some()).map(|w| shield_type(profile, w)).collect();
    let types: BTreeSet<usize> = named.iter().flatten().copied().filter(|t| *t > 0).collect();
    let mut names: BTreeSet<String> = types.iter().map(|t| shield_types(profile)[*t].to_ascii_lowercase()).collect();
    if reads_cap_keys(profile) {
        names.extend(db.units().flat_map(|unit| types.iter().filter_map(|t| cap_model_name(unit, FLEET_OPS_TYPE_KEYS[t - 1]))));
    }
    if unknown_type_draws_shield_down(profile) && named.contains(&None) {
        names.extend(db.units().filter_map(|unit| cap_model_name(unit, FLEET_OPS_TYPE_KEYS[0])));
    }
    names
}

fn impact_model(profile: Profile, def: Option<&UnitDef>, fraction: f32) -> Option<String> {
    reads_cap_keys(profile).then_some(())?;
    // Roots: a class whose hit effects see full shields never shows its critical model.
    let fraction = if def.is_some_and(|d| d.hit_effects_see_full_shields(profile)) { 1.0 } else { fraction };
    // The original stores the fraction as a float and compares it to a
    // wider 0.2 constant. Widening here preserves the same boundary.
    let key = FLEET_OPS_HIT_KEYS[usize::from(f64::from(fraction) <= 0.2)];
    cap_model_name(def?, key)
}

/// The factor Roots puts on the radii of a craft's shield ellipsoid where a shot meets it: its `shieldScale` when
/// positive, about the shield's centre (read from the executable, static: the Roots engine reads the key into the class
/// slot stock used for `upBuffer`, default 0; its ordnance collision tests and places the hit on the ellipsoid with the
/// radii times the key, so a beam ends there). The shield draw (caps, shields-down, special bubbles) takes it too
/// ([`shield_draw_scale`]). No other game reads the key:
/// 1 there.
///
/// A zero or negative value counts as absent (STA64's rule, #2490 review): the engine only skips an exact zero, so a
/// negative value would turn its ellipsoid and the caps inside out; no shipped data sets one.
pub fn shield_collision_scale(profile: Profile, def: Option<&UnitDef>) -> f32 {
    if profile != Profile::Fo4 {
        return 1.0;
    }
    match def.and_then(|d| d.raw.f32("shieldScale")) {
        Some(s) if s > 0.0 && s.is_finite() => s,
        _ => 1.0,
    }
}

/// The factor the shield draw puts on a craft's caps, its shields-down drawing and its special bubbles beyond the
/// ellipsoid fit, per axis of the drawing, given the scale effects the craft is drawn at this frame (`drawn`, `None`
/// at its own size; `render::units::shield_drawn_scale`): that vector or 1, and under Roots also the craft's
/// `shieldScale`
/// ([`shield_collision_scale`]), on every craft. Read from the Roots hook and executable, static: the hook drops the
/// "drawn scaled" gate of the shield draw and copies the craft's scale (or 1) into a fixed vector that the engine's
/// key patch then multiplies in place, so the key never compounds over several caps and never reaches the craft's
/// model. The hook's doubling by `SHIELD_EFFECT_RESCALE` is [`cap_scale`] and multiplies on top.
///
/// The vector multiplies the drawing's own per-axis scale component by component, as the engine multiplies a shield
/// drawing's scale by the craft's scale-effect vector (read from the executable, static): for a cap that is its own
/// axes (z its pole), whichever way the cap faces; an uneven effect (a wormhole transit's stretch) stretches every
/// cap along its pole.
pub fn shield_draw_scale(profile: Profile, def: Option<&UnitDef>, drawn: Option<Vec3>) -> Vec3 {
    drawn.unwrap_or(Vec3::ONE) * shield_collision_scale(profile, def)
}

/// The one factor the shield draw puts on every shield-hit drawing of a craft (caps, shields-down bands, special
/// bubbles): the hook's doubling ([`cap_scale`]) times [`shield_draw_scale`]. Read from the hook and executable,
/// static: they all go through the same draw. FO 3.x has its own patch of that draw, not measured for the other
/// drawings, so there only the caps double (docs/todo/odf-roots-shield-draw.md); Roots and FO 4 share it.
pub fn shield_shell_scale(profile: Profile, shots: &sta_content::rules::ShotCfg, def: Option<&UnitDef>, drawn: Option<Vec3>) -> Vec3 {
    let doubling = if profile.is_fleet_ops4_family() { cap_scale(profile, shots) } else { 1.0 };
    doubling * shield_draw_scale(profile, def, drawn)
}

/// Everything a cap's frame is multiplied by after the ellipsoid fit: the Fleet Operations hooks' doubling
/// ([`ShotCfg::shield_hit_scale`](sta_content::rules::ShotCfg::shield_hit_scale)).
pub fn cap_scale(profile: Profile, shots: &sta_content::rules::ShotCfg) -> f32 {
    shots.shield_hit_scale(profile)
}

/// A cap's life in seconds when the ordnance has no `shieldDuration` (read from the executable, static).
pub const DEFAULT_DURATION: f32 = 0.8;
/// The colour gain, times texel times (1 - f, f, 0) (measured on Armada II's frames, so on stored numbers; the static
/// reading had none).
pub const GAIN: f32 = 2.0;
/// The cap's pole in render space: the model's +z, mirrored with the rest of the model.
pub const POLE: Vec3 = Vec3::NEG_Z;
/// Ticks a beam's recorded shield level is kept for the cap that will ask for it (a beam lives a few seconds).
const FRACTION_KEEP: Tick = 10 * TICK_HZ as Tick;
/// How far from a beam's fire tick its recorded level may be (the hit and the shot meet in one frame).
const FRACTION_SLACK: Tick = 2;

// ---------------------------------------------------------------------------------------------
// Rules, pure
// ---------------------------------------------------------------------------------------------

/// The shield fraction f, 0 to 1, of a pool (`[now, max]` in the view).
pub fn shield_fraction(now: f32, max: f32) -> f32 {
    if max > 0.0 { (now / max).clamp(0.0, 1.0) } else { 0.0 }
}

/// Whether Armada I's single pool (`a1_compat`) is a shield on `unit` now, where `taken` is what a hit of this tick
/// took from it already: a craft or station whose pool is above zero and whose shields no Shield Disruptor holds off
/// (read from the executable, static; measured: an empty pool that recharges still flashes, red; a disrupted one
/// flashes for no hit). The view shows such a unit no shields: the pool is its hull.
pub fn a1_pool_up(db: &ContentDb, view: &sta_sim::WorldView, unit: &sta_sim::UnitView, taken: f32) -> bool {
    let a1_craft = db.unit(unit.def).is_some_and(|d| db.unit_features(d).a1_compat && !matches!(d.class.0.as_str(), "planet" | "planet_obj"));
    let disrupted = view.a1_specials.statuses.iter().any(|s| s.unit == unit.id && s.kind == StatusKind::ShieldsDisabled);
    a1_craft && !disrupted && unit.hull[0].to_f32() + taken > 0.0
}

/// Whether a hit of `weapon` on `unit` flashes Armada I's shield on the single pool, and so leaves no spark and no
/// flare: every weapon that does not ignore shields, beams and projectiles alike (measured), while the pool is up
/// ([`a1_pool_up`]). Of the special weapons only the chain pulsar, mines, Engine Overload and the Shield Disruptor do;
/// the disruptor's own hit flashes although it has just put the shields off (measured: red).
pub fn a1_flash(db: &ContentDb, view: &sta_sim::WorldView, unit: &sta_sim::UnitView, weapon: ContentKey, taken: f32) -> bool {
    let Some(def) = db.weapon(weapon).filter(|w| !w.base.ignore_shield.unwrap_or(false)) else { return false };
    match def.a1_special.map(|s| s.kind) {
        None | Some(A1SpecialKind::ChainPulsar | A1SpecialKind::Mines | A1SpecialKind::EngineOverload) => a1_pool_up(db, view, unit, taken),
        Some(A1SpecialKind::ShieldDisruptor) => db.unit(unit.def).is_some_and(|d| db.unit_features(d).a1_compat),
        Some(_) => false,
    }
}

/// The fraction of a unit as the view shows it: all its shield facings together, or on Armada I's single pool
/// (`a1_compat`, which the view holds in the hull and shows no shields for) the hull's (measured: green on a healthy
/// ship, red on an empty pool).
pub fn view_fraction(u: &sta_sim::UnitView, a1_compat: bool) -> f32 {
    let (now, max) = if a1_compat {
        (u.hull[0].to_f32(), u.hull[1].to_f32())
    } else {
        u.shields.iter().fold((0.0, 0.0), |a, s| (a.0 + s[0].to_f32(), a.1 + s[1].to_f32()))
    };
    shield_fraction(now, max)
}

/// A beam's fraction before its own damage: the pool the view shows after the tick plus what the beam's hit
/// took from it (INTERIM, for every profile where the sim does not apply a beam's damage at the end of its life: without
/// `beam_damage_at_end`, #1068).
pub fn beam_fraction_before(now: f32, absorbed: f32, max: f32) -> f32 {
    shield_fraction(now + absorbed.max(0.0), max)
}

/// The shield fraction of the side of `target` a beam from `shooter` lands on, in `view`: the side the sim names in the
/// beam's `Hit` (`combat::weapons::facing`, centre to centre). `None` when either is not in the view.
pub fn beam_side_fraction(view: &sta_sim::WorldView, shooter: EntityId, target: EntityId) -> Option<f32> {
    let (s, t) = (view.unit(shooter)?, view.unit(target)?);
    let side = usize::from(sta_sim::combat::weapons::facing(t.heading, t.pos, s.pos)).min(3);
    let [now, max] = t.shields[side].map(|v| v.to_f32());
    Some(shield_fraction(now, max))
}

/// The cap's colour factor: [`GAIN`] times (1 - f, f, 0).
pub fn cap_colour(f: f32) -> Vec3 {
    let f = f.clamp(0.0, 1.0);
    GAIN * Vec3::new(1.0 - f, f, 0.0)
}

/// The neutral tint preserves the mounted texture's colour at every shield level.
fn impact_colour(damage_tint: bool, fraction: f32) -> Vec3 {
    if damage_tint { cap_colour(fraction) } else { Vec3::splat(GAIN) }
}

/// A cap's life in ticks: the ordnance's `shieldDuration` (seconds), else the default.
pub fn cap_life_ticks(def: &WeaponDef) -> f32 {
    def.base.shield_duration.map_or(DEFAULT_DURATION, |d| d.to_f32()) * TICK_HZ as f32
}

/// Whether a cap born at `born` ticks of game time and living `life` ticks is still drawn at `now`: a hard
/// cut, no fade.
pub fn cap_live(now: f64, born: f64, life: f32) -> bool {
    now - born < f64::from(life)
}

/// The direction in the ellipsoid's unit-sphere space (the frame of `rot`, axes `axes`) of the world vector
/// `v` from the ellipsoid's centre: where on the ellipsoid a line along `v` leaves it.
pub fn dir_toward(rot: Quat, axes: Vec3, v: Vec3) -> Vec3 {
    ((rot.inverse() * v) / axes).try_normalize().unwrap_or(POLE)
}

/// The two transforms that place a cap: the ellipsoid frame (the centre, the rotation, the axes over the model's
/// database radius) and, as its child, the turn of the pole toward `dir` (unit-sphere space). The world
/// matrix is their product; it can shear, which a single transform cannot hold, hence two.
pub fn cap_frame(centre: Vec3, rot: Quat, axes: Vec3, r_db: f32, dir: Vec3) -> (Transform, Transform) {
    let frame = Transform { translation: centre, rotation: rot, scale: axes / r_db.max(1e-3) };
    (frame, Transform::from_rotation(Quat::from_rotation_arc(POLE, dir.try_normalize().unwrap_or(POLE))))
}

/// The flipbook's texture offset, as a material rectangle `(u, v, 1, 1)` added to the model's own
/// coordinates, at game time `t` seconds for the animation `anim` (its time offset `offset`), by the sprite table's
/// own evaluator (`spr_anim::value`), the one the shots use. No animation or an unknown one: the model's own
/// coordinates.
pub fn flipbook_rect(table: &sta_assets::a2fmt::spr::SpriteTable, anim: Option<(&str, f32)>, t: f32) -> Vec4 {
    cell_rect(anim.and_then(|(id, offset)| Some((table.animation(id)?, offset))), t)
}

/// [`flipbook_rect`] of an animation already looked up.
fn cell_rect(anim: Option<(&sta_assets::a2fmt::spr::Animation, f32)>, t: f32) -> Vec4 {
    let off = anim.map_or([0.0, 0.0], |(a, offset)| spr_anim::offset_of(spr_anim::value(a, t + offset, spr_anim::LOOP)));
    Vec4::new(off[0], off[1], 1.0, 1.0)
}

// ---------------------------------------------------------------------------------------------
// The model
// ---------------------------------------------------------------------------------------------

/// What the cap needs from its model.
pub struct CapGeometry {
    /// In render space (z mirrored, as every model's).
    pub mesh: Mesh,
    /// The first diffuse texture of its groups (a texture name).
    pub texture: Option<String>,
    /// The texture flipbook: the animation's id and its time offset.
    pub flipbook: Option<(String, f32)>,
    pub r_db: f32,
    /// Reconstruct the original expanding ring rather than enlarging its frames.
    pub(super) smooth_ripple: bool,
}

/// Keep the authored pole and rim angle, with enough sectors that the
/// silhouette stays curved when a station's shield fills the screen.
fn rounded_cap(radius: f32, rim: f32) -> (Vec<[f32; 3]>, Vec<u32>) {
    const SECTORS: u32 = 96;
    const RINGS: u32 = 24;
    let extent = (rim / radius).clamp(-1.0, 1.0).acos();
    let mut positions = vec![(POLE * radius).to_array()];
    let mut indices = Vec::new();
    for ring in 0..RINGS {
        let (radial, axial) = (extent * (ring + 1) as f32 / RINGS as f32).sin_cos();
        let start = 1 + ring * SECTORS;
        for sector in 0..SECTORS {
            let (y, x) = (std::f32::consts::TAU * sector as f32 / SECTORS as f32).sin_cos();
            positions.push((radius * Vec3::new(radial * x, radial * y, -axial)).to_array());
            let a = start + sector;
            let b = start + (sector + 1) % SECTORS;
            if ring == 0 {
                indices.extend([0, b, a]);
            } else {
                indices.extend([a - SECTORS, b - SECTORS, a, b - SECTORS, b, a]);
            }
        }
    }
    (positions, indices)
}

/// The database radius: the largest distance of any vertex of any mesh from the centre of the model's
/// bounding box (read from the executable, static; data: the model's vertices).
pub fn database_radius(model: &Model) -> Option<f32> {
    let (min, max) = model.bounds()?;
    let c = (Vec3::from(min) + Vec3::from(max)) * 0.5;
    let mut r2 = 0.0f32;
    for (i, n) in model.nodes.iter().enumerate() {
        if let Some(m) = n.mesh() {
            let w = model.model_transform(i);
            for p in &m.positions {
                r2 = r2.max((Vec3::from(w.transform_point(*p)) - c).length_squared());
            }
        }
    }
    Some(r2.sqrt())
}

/// The cap's geometry from `model`: its finest level of detail only (INTERIM: LOD by distance is not read).
#[cfg(test)]
pub fn cap_geometry(model: &Model) -> Option<CapGeometry> {
    cap_parts(model, Profile::Native).into_iter().next()
}

fn cap_parts(model: &Model, profile: Profile) -> Vec<CapGeometry> {
    let Some(r_db) = database_radius(model).filter(|r| *r > 0.0) else { return Vec::new() };
    // A node is hidden when it, or an ancestor, is a coarser level of detail.
    let coarse: BTreeSet<usize> = model.coarse_lods().into_iter().collect();
    let hidden = |mut i: usize| {
        for _ in 0..=model.nodes.len() {
            if coarse.contains(&i) {
                return true;
            }
            match model.nodes[i].parent {
                Some(p) => i = p,
                None => return false,
            }
        }
        false
    };
    let mut parts = Vec::new();
    for (i, n) in model.nodes.iter().enumerate() {
        let NodeKind::Mesh(m) = &n.kind else { continue };
        if hidden(i) { continue; }
        // A secondary surface can be a dark backing with its own UV range.
        // Never sample the impact atlas on it. Animation bindings are per node.
        let flipbook = model.flipbooks.iter().find(|(node, _, _)| node.eq_ignore_ascii_case(&n.name))
            .map(|(_, a, o)| (a.clone(), *o));
        let w = model.model_transform(i);
        for g in &m.groups {
            let (mut pos, mut uv, mut idx) = (Vec::new(), Vec::new(), Vec::new());
            let mut remap: HashMap<(u32, u32), u32> = HashMap::new();
            for face in &g.faces {
                let corners: Vec<Option<u32>> = face
                    .iter()
                    .map(|&(p, u)| {
                        let (pp, uu) = (m.positions.get(p as usize)?, m.uvs.get(u as usize)?);
                        Some(*remap.entry((p, u)).or_insert_with(|| {
                            let q = w.transform_point(*pp);
                            pos.push([q[0], q[1], -q[2]]);
                            uv.push(*uu);
                            (pos.len() - 1) as u32
                        }))
                    })
                    .collect();
                if let [Some(a), Some(b), Some(c)] = corners[..] {
                    idx.extend([a, b, c]);
                }
            }
            if !idx.is_empty() {
                parts.push(cap_surface(pos, uv, idx, g.maps.diffuse.clone(), flipbook.clone(), r_db, profile));
            }
        }
    }
    parts
}

fn cap_surface(
    mut pos: Vec<[f32; 3]>, mut uv: Vec<[f32; 2]>, mut idx: Vec<u32>,
    texture: Option<String>, flipbook: Option<(String, f32)>, r_db: f32, profile: Profile,
) -> CapGeometry {
    let axial = |p: &[f32; 3]| Vec3::from(*p).dot(POLE);
    let (mut rim, mut pole) = pos.iter().map(axial).fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
    let smooth_ripple = profile == Profile::Native && pole > 0.0 && rim > 0.0 && pole - rim > 1e-4
        && texture.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(DEFAULT_MODEL))
        && flipbook.as_ref().is_some_and(|(name, _)| name.eq_ignore_ascii_case("tex4x4"));
    if smooth_ripple {
        rim *= r_db / pole;
        pole = r_db;
        (pos, idx) = rounded_cap(pole, rim);
        // The shared additive material's vertex layout still carries UVs.
        uv = vec![[0.0; 2]; pos.len()];
    }
    let depth = pole - rim;
    let falloff: Vec<[f32; 4]> = pos.iter().map(|p| {
        let from_rim = if depth > 1e-4 { ((axial(p) - rim) / depth).clamp(0.0, 1.0) } else { 1.0 };
        if profile == Profile::Native { [from_rim, 1.0, 1.0, 1.0] } else { [1.0; 4] }
    }).collect();
    let normals: Vec<[f32; 3]> = pos.iter().map(|p| Vec3::from(*p).normalize_or(POLE).to_array()).collect();
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, falloff)
        .with_inserted_indices(Indices::U32(idx));
    CapGeometry { mesh, texture, flipbook, r_db, smooth_ripple }
}

/// The cap's mesh, texture and flipbook, once loaded (or, in the tests, authored).
#[derive(Resource, Clone)]
pub struct ShieldCapAssets {
    pub mesh: Handle<Mesh>,
    pub texture: Handle<Image>,
    pub flipbook: Option<(String, f32)>,
    pub r_db: f32,
    pub(super) smooth_ripple: bool,
    pub(super) extras: CapExtras,
}

type CapLayer = (Handle<Mesh>, Handle<Image>, Option<(String, f32)>);

#[derive(Clone, Default)]
pub(super) struct CapExtras {
    layers: Vec<CapLayer>,
    sprites: Vec<super::stock_explosions::ClusterNode>,
    quad: Option<Handle<Mesh>>,
    legacy: bool,
    /// A legacy cap's `flags.y` ([`shield_tint_style`]).
    tint_style: f32,
    /// [`flipbook_starts_at_hit`].
    from_hit: bool,
}

#[derive(Component)]
pub(super) struct CapSurface {
    root: Entity,
    layer: usize,
}

#[derive(Component)]
pub(super) struct SpriteStart(pub f64);

// ---------------------------------------------------------------------------------------------
// Caps
// ---------------------------------------------------------------------------------------------

/// Where a cap came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapOrigin {
    /// A stock-drawn beam, fired at this tick: one cap per beam; its pole follows the beam's end while it lives.
    Beam { fired: Tick },
    /// A `Hit` event: at the event, the pole fixed.
    Event { facing: u8 },
}

/// A cap to make, from the two places that decide it (the beam's arrival in `stock_shots.rs`, the hit event here).
#[derive(Debug, Clone, PartialEq)]
pub struct CapRequest {
    pub target: EntityId,
    pub shooter: EntityId,
    pub weapon: ContentKey,
    /// The pole, in the ellipsoid's unit-sphere space.
    pub dir: Vec3,
    /// Game time in ticks.
    pub born: f64,
    pub origin: CapOrigin,
    /// The shield fraction; a beam's is looked up from its recorded `Hit`.
    pub fraction: Option<f32>,
}

#[derive(Resource, Default, Debug)]
pub struct ShieldCapQueue(pub Vec<CapRequest>);

/// Damage can precede arrival. Preserve the sector even for a hull hit
/// through a gap. The other charged sectors must not light up that gap.
#[derive(Debug)]
struct BeamHit {
    shooter: EntityId,
    weapon: ContentKey,
    target: EntityId,
    tick: Tick,
    before: Option<f32>,
    sector: Option<Sector>,
    /// Damage arrived before the graphic. Do not start the old hit if the
    /// shield regenerates during the beam's travel.
    depleted: bool,
}

#[derive(Resource, Default, Debug)]
pub struct BeamFractions(Vec<BeamHit>);

impl BeamFractions {
    fn hit(&self, shooter: EntityId, weapon: ContentKey, target: EntityId, fired: Tick) -> Option<&BeamHit> {
        self.0.iter()
            .filter(|r| r.shooter == shooter && r.weapon == weapon && r.target == target && r.tick.abs_diff(fired) <= FRACTION_SLACK)
            .min_by_key(|r| r.tick.abs_diff(fired))
    }

    /// The level recorded for a beam that the shield absorbed.
    pub fn before(&self, shooter: EntityId, weapon: ContentKey, target: EntityId, fired: Tick) -> Option<f32> {
        self.hit(shooter, weapon, target, fired).and_then(|r| r.before)
    }
}

/// One shield hit. Tests key on `(target, weapon, born)`, never on the Bevy `Entity`.
#[derive(Component, Debug, Clone)]
pub struct ShieldCap {
    pub target: EntityId,
    pub shooter: EntityId,
    pub weapon: ContentKey,
    /// A stock beam's fire tick while its end moves the pole.
    pub follows: Option<Tick>,
    /// Ordinary directional impacts track the struck pool after beam detachment too.
    sector: Option<Sector>,
    /// Game time it began, in ticks.
    pub born: f64,
    /// Ticks it lives.
    pub life: f32,
    /// Chosen when the cap is created. Damage-tint updates keep this model.
    pub model: Option<String>,
    /// The last sampled shield fraction. Attached stock Armada II beams can refresh it.
    pub fraction: f32,
    /// RGB factor multiplied by the shield texture: by its stored numbers, or by its linear light in Native content.
    pub colour: Vec3,
    /// The pole, in the ellipsoid's unit-sphere space (the target's frame).
    pub dir: Vec3,
    /// Its target is visible: only then it is drawn.
    pub shown: bool,
    /// The target's scale effects this frame, on the cap's own axes (z its pole): [`shield_draw_scale`] without the
    /// doubling. Set by `update_caps`; [`Vec3::ONE`] until then.
    pub drawn: Vec3,
}

/// Mounted Fleet Operations impact caps indexed by resolved model stem.
#[derive(Resource, Default)]
pub(super) struct ShieldCapModels(HashMap<String, ShieldCapAssets>);

fn assets_for_cap<'a>(default: &'a ShieldCapAssets, models: Option<&'a ShieldCapModels>, cap: &ShieldCap) -> &'a ShieldCapAssets {
    models.and_then(|models| models.0.get(cap.model.as_deref()?)).unwrap_or(default)
}

/// The visual child of a cap and the material it was given.
#[derive(Component)]
pub struct CapMesh;

#[derive(Component)]
pub struct CapVisual(pub Entity);

/// Whether `def` is a torpedo of the Armada II family. Its cap asks only whether the shields are up where it lands, not
/// what they absorb (read from the executable and the hooks, static).
fn asks_only_for_raised_shields(profile: Profile, def: &WeaponDef) -> bool {
    profile.is_armada2() && sta_content::weapon::flies_as_torpedo(profile, &def.class.0)
}

/// What the hits in `later` took from the pool that a hit on `target`'s side `facing` meets: the view shows the pool
/// after all of them. Without directional shields every side is the one pool.
fn taken_later(later: &[&SimEvent], target: EntityId, facing: u8, directional: bool) -> f32 {
    later.iter().filter_map(|event| match event {
        SimEvent::Hit { target: t, facing: f, shield, .. } if *t == target && (!directional || *f == facing) => Some(shield.to_f32().max(0.0)),
        _ => None,
    }).sum()
}

/// Record each beam's shield level and make the caps of the hits the beam's arrival does not make.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_hits(
    mut msgs: MessageReader<SimMsg>,
    clock: Res<AnimClock>,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    ctx: StockShots,
    offsets: Option<Res<crate::render::mining::VisualOffsets>>,
    shots: Query<(Entity, &StockShot)>,
    mut fractions: ResMut<BeamFractions>,
    mut queue: ResMut<ShieldCapQueue>,
) {
    let tick = clock.tick();
    let alpha = clock.alpha();
    fractions.0.retain(|r| r.tick + FRACTION_KEEP > tick);
    let mut used: BTreeSet<Entity> = BTreeSet::new();
    let hits: Vec<&SimEvent> = msgs.read().map(|m| &m.0).filter(|e| matches!(e, SimEvent::Hit { .. })).collect();
    // What every hit of this batch (one sim tick when the game runs at its speed) took from each pool: in the original
    // none of the beams has landed yet, so the level before is the pool plus ALL of it, not only the beam's own.
    // INTERIM with #1068; a frame that runs several ticks adds back the earlier ticks' hits too.
    let mut taken: std::collections::BTreeMap<(EntityId, u8), f32> = std::collections::BTreeMap::new();
    let mut pool_taken: std::collections::BTreeMap<EntityId, f32> = std::collections::BTreeMap::new();
    for ev in &hits {
        if let SimEvent::Hit { target, facing, shield, hull, .. } = ev {
            *taken.entry((*target, (*facing).min(3))).or_default() += shield.to_f32().max(0.0);
            *pool_taken.entry(*target).or_default() += hull.to_f32().max(0.0);
        }
    }
    for (index, ev) in hits.iter().enumerate() {
        let SimEvent::Hit { target, by, weapon, facing, shield, hull, .. } = ev else { continue };
        let absorbed = shield.to_f32();
        if !ctx.shield_hits_stock() {
            continue;
        }
        let Some(def) = content.0.weapon(*weapon) else { continue };
        if def.base.ignore_shield.unwrap_or(false) {
            continue;
        }
        let Some(unit) = link.curr().unit(*target) else { continue };
        // No cap for a craft that is dying: its shield drawing ends when the explosion starts.
        if unit.flags.contains(sta_sim::view::UnitFlags::DYING) {
            continue;
        }
        let unit_features = content.0.unit(unit.def).map(|d| content.0.unit_features(d));
        let a1 = unit_features.is_some_and(|f| f.a1_compat);
        let flash = a1_flash(&content.0, link.curr(), unit, *weapon, hull.to_f32());
        let absorbed_hit = absorbed > 0.0 || flash;
        let timeline = ctx.stock_path(def) == Some(ShotPath::Ribbon) && ctx.phaser_timeline(def);
        let sector = timeline.then(|| Sector::hit(&content.0, link.curr(), *target, *by, *weapon, *facing)).flatten();
        let [now, max] = unit.shields[usize::from(*facing).min(3)].map(|v| v.to_f32());
        // Only matters for a hit that took nothing from the pool: the level it met is then the one after it.
        let met_shield = asks_only_for_raised_shields(content.0.profile(), def)
            && now + taken_later(&hits[index + 1..], *target, *facing, unit_features.is_some_and(|f| f.directional_shields)) > 0.0;
        if !absorbed_hit && !met_shield && sector.is_none() {
            continue;
        }
        let Some(body) = ctx.body(&link, *target, alpha, &offsets, None) else { continue };
        if body.planet {
            continue;
        }
        if timeline {
            // Made when the beam reaches its target (`stock_shots.rs`; a special ribbon off the phaser's timeline raises
            // none on arrival, so its hits make their caps here as a shot's do). Under `beam_damage_at_end` this hit comes at the
            // end of the beam's life, long after the cap took its level from the view (`spawn_caps`): nothing to record
            // (#1068). Otherwise its level is what this hit left plus what it took (INTERIM).
            if ctx.lands_at_end(def) {
                continue;
            }
            let before = if a1 {
                // The same on Armada I's one pool, which the view and the hit hold as hull (measured: the cap has the
                // level from before the beam's damage).
                beam_fraction_before(unit.hull[0].to_f32(), pool_taken[target], unit.hull[1].to_f32())
            } else {
                beam_fraction_before(now, taken[&(*target, (*facing).min(3))], max)
            };
            fractions.0.push(BeamHit {
                shooter: *by, weapon: *weapon, target: *target, tick,
                before: absorbed_hit.then_some(before), sector,
                depleted: sector.is_some_and(|s| s.fraction(unit).is_none()),
            });
            continue;
        }
        // The side the shot came from: the reverse of a stock-drawn shot's flight, else toward the shooter (INTERIM).
        let shot = shots
            .iter()
            .filter(|(e, s)| !used.contains(e) && s.path != ShotPath::Ribbon && s.shooter == *by && s.weapon == *weapon && s.target == Target::Entity(*target))
            .min_by_key(|(_, s)| s.fired);
        let (centre, rot, axes) = body.shield_frame();
        let toward = match shot {
            Some((e, s)) => {
                used.insert(e);
                Some(-s.flight_dir())
            }
            None => point(&link, *by, alpha).map(|p| p + shifted(&offsets, *by) - centre),
        };
        let toward = toward.filter(|v| v.length_squared() > 1e-6).unwrap_or_else(|| facing_dir(body.heading, *facing));
        queue.0.push(CapRequest {
            target: *target,
            shooter: *by,
            weapon: *weapon,
            dir: dir_toward(rot, axes, toward),
            born: clock.now() * TICK_HZ as f64,
            origin: CapOrigin::Event { facing: *facing },
            fraction: Some(if flash { view_fraction(unit, true) } else { shield_fraction(now, max) }),
        });
    }
}

/// Turn the queued requests into caps.
pub(super) fn spawn_caps(mut cmds: Commands, mut queue: ResMut<ShieldCapQueue>, fractions: Res<BeamFractions>, content: Res<ContentRes>, link: Res<SimLink>, state: Res<CapLoadState>) {
    if state.unavailable() {
        queue.0.clear();
        return;
    }
    for r in queue.0.drain(..) {
        let Some(def) = content.0.weapon(r.weapon) else { continue };
        let at_end = sta_sim::combat::weapons::lands_at_end(content.0.profile(), content.0.features(), def);
        let a1 = link.curr().unit(r.target).and_then(|u| content.0.unit(u.def)).is_some_and(|d| content.0.unit_features(d).a1_compat);
        let record = match r.origin {
            CapOrigin::Beam { fired } if !at_end => fractions.hit(r.shooter, r.weapon, r.target, fired),
            _ => None,
        };
        if record.is_some_and(|hit| hit.depleted) {
            continue;
        }
        let sector = match r.origin {
            CapOrigin::Event { facing } => Sector::hit(&content.0, link.curr(), r.target, r.shooter, r.weapon, facing),
            CapOrigin::Beam { .. } if at_end => Sector::incoming(&content.0, link.real_curr(), r.target, r.shooter, r.weapon),
            CapOrigin::Beam { .. } => record.and_then(|hit| hit.sector),
        };
        let current = if let Some(side) = sector {
            let Some(level) = link.curr().unit(r.target).and_then(|u| side.fraction(u)) else { continue };
            Some(level)
        } else {
            None
        };
        let f = current.or(r.fraction)
            .or_else(|| match r.origin {
                // Under `beam_damage_at_end` the sim has not applied the beam's damage when the cap is made: the pool of
                // the side the hit will land on, as the view shows it now, is the level before it (#1068).
                CapOrigin::Beam { .. } if at_end && !a1 => beam_side_fraction(link.real_curr(), r.shooter, r.target),
                CapOrigin::Beam { .. } | CapOrigin::Event { .. } => record.and_then(|hit| hit.before),
            })
            // No record of the beam's hit (it was not delivered): the pool as the view shows it.
            .unwrap_or_else(|| {
                link.curr().unit(r.target).map_or(0.0, |u| view_fraction(u, a1))
            });
        let target = link.curr().unit(r.target).and_then(|u| content.0.unit(u.def));
        cmds.spawn((
            ShieldCap {
                target: r.target,
                shooter: r.shooter,
                weapon: r.weapon,
                follows: match r.origin {
                    CapOrigin::Beam { fired } => Some(fired),
                    CapOrigin::Event { .. } => None,
                },
                sector,
                born: r.born,
                life: cap_life_ticks(def),
                model: type_model(content.0.profile(), target, f, shield_type(content.0.profile(), def)),
                fraction: f,
                colour: impact_colour(content.0.rules().shots.shield_damage_tint(content.0.profile()), f),
                dir: r.dir,
                shown: true,
                drawn: Vec3::ONE,
            },
            Transform::IDENTITY,
            Visibility::Hidden,
        ));
    }
}

/// Place every cap on its target, move a beam's cap with the beam's end, end the old ones, hide those of a hidden target.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_caps(
    mut cmds: Commands,
    offsets: Option<Res<crate::render::mining::VisualOffsets>>,
    clock: Res<AnimClock>,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    ctx: StockShots,
    assets: Option<Res<ShieldCapAssets>>,
    models: Option<Res<ShieldCapModels>>,
    visibility: Query<&InheritedVisibility>,
    shots: Query<&StockShot>,
    mut caps: Query<(Entity, &mut ShieldCap, &mut Transform, &mut Visibility, Option<&CapVisual>), Without<CapMesh>>,
    mut turns: Query<&mut Transform, With<CapMesh>>,
    warp: super::warp_flash::WarpStretch,
) {
    let now = clock.now() * TICK_HZ as f64;
    let alpha = clock.alpha();
    for (e, mut cap, mut tf, mut vis, visual) in &mut caps {
        // Its target gone, or its life run out (a hard cut): it ends.
        let dying = link.curr().unit(cap.target).is_some_and(|u| u.flags.contains(sta_sim::view::UnitFlags::DYING));
        let body = ctx.body(&link, cap.target, alpha, &offsets, None).filter(|_| cap_live(now, cap.born, cap.life) && !dying);
        let Some(body) = body else {
            cmds.entity(e).try_despawn();
            continue;
        };
        let (centre, rot, axes) = body.shield_frame();
        if let Some(side) = cap.sector {
            let Some(level) = link.curr().unit(cap.target).and_then(|u| side.fraction(u)) else {
                cmds.entity(e).try_despawn();
                continue;
            };
            cap.fraction = level;
            cap.colour = impact_colour(content.0.rules().shots.shield_damage_tint(content.0.profile()), level);
        }
        if let Some(fired) = cap.follows {
            let beam = shots.iter().find(|s| s.path == ShotPath::Ribbon && s.shooter == cap.shooter && s.weapon == cap.weapon && s.fired == fired && s.target == Target::Entity(cap.target));
            if let Some(b) = beam {
                cap.dir = dir_toward(rot, axes, b.beam_end_now() - centre);
                let view = link.real_curr();
                if cap.sector.is_none() && content.0.profile() == sta_content::Profile::Sta2Classic
                    && view.beams_at(cap.shooter, cap.weapon, cap.target).next().is_some()
                    && let Some(target) = view.unit(cap.target)
                {
                    cap.fraction = view_fraction(target, false);
                    cap.colour = cap_colour(cap.fraction);
                }
            }
        }
        cap.shown = ctx.object_visible(cap.target, &visibility);
        let want = if cap.shown { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            *vis = want;
        }
        let Some(default) = assets.as_deref() else { continue };
        let r_db = assets_for_cap(default, models.as_deref(), &cap).r_db;
        // A craft in warp: the cap stretches with the hull along its motion (read from the executable, static; INTERIM:
        // the hull's uniform stretch).
        let (mut frame, mut turn) = cap_frame(centre, rot, Vec3::new(axes.x, axes.y, axes.z * warp.of_stock(cap.target)), r_db, cap.dir);
        // The hooks' doubling is uniform and goes on the ellipsoid frame; the scale effects go on the cap's own axes
        // (its turned child), as the engine multiplies the cap's per-axis scale by the craft's scale vector.
        frame.scale *= cap_scale(content.0.profile(), &content.0.rules().shots);
        cap.drawn = ctx.shield_draw_scale(&link, cap.target);
        turn.scale = cap.drawn;
        *tf = frame;
        if let Some(CapVisual(child)) = visual
            && let Ok(mut t) = turns.get_mut(*child)
        {
            *t = turn;
        }
    }
}

/// Give each cap its mesh, a material of its own colour and its texture.
pub(super) fn attach_visuals(
    mut cmds: Commands,
    assets: Res<ShieldCapAssets>,
    models: Option<Res<ShieldCapModels>>,
    caps: Query<(Entity, &ShieldCap), Without<CapVisual>>,
    mut mats: ResMut<Assets<StockShotMaterial>>,
) {
    for (e, cap) in &caps {
        let assets = assets_for_cap(&assets, models.as_deref(), cap);
        let style = if assets.extras.legacy { assets.extras.tint_style } else if assets.smooth_ripple { 2.0 } else { 1.0 };
        let params = ShotParams { rect: Vec4::new(0.0, 0.0, 1.0, 1.0), flags: Vec4::Y * style, tint: cap.colour.extend(1.0) };
        let material = mats.add(StockShotMaterial { params, texture: assets.texture.clone() });
        // The update system ran before this child existed. Face the incoming shot on its first frame too.
        let turn = Transform { scale: cap.drawn, ..Transform::from_rotation(Quat::from_rotation_arc(POLE, cap.dir.try_normalize().unwrap_or(POLE))) };
        let child = cmds.spawn((CapMesh, CapSurface { root: e, layer: 0 }, Mesh3d(assets.mesh.clone()), MeshMaterial3d(material),
            turn, bevy::camera::visibility::NoFrustumCulling, ChildOf(e))).id();
        for (index, (mesh, texture, _)) in assets.extras.layers.iter().enumerate() {
            let material = mats.add(StockShotMaterial { params, texture: texture.clone() });
            cmds.spawn((CapSurface { root: e, layer: index + 1 }, Mesh3d(mesh.clone()), MeshMaterial3d(material),
                Transform::IDENTITY, bevy::camera::visibility::NoFrustumCulling, ChildOf(child)));
        }
        if let Some(quad) = &assets.extras.quad {
            cmds.entity(child).insert(SpriteStart(cap.born));
            super::stock_explosions::spawn_cluster(&mut cmds, child, &assets.extras.sprites, quad, &mut mats);
        }
        cmds.entity(e).insert(CapVisual(child));
    }
}

/// Authored flipbooks use the game clock, or the cap's own age ([`flipbook_starts_at_hit`]). The continuous ripple
/// expands from its own impact.
pub(super) fn animate_caps(
    clock: Res<AnimClock>, tables: Option<Res<SpriteTables>>, assets: Res<ShieldCapAssets>,
    models: Option<Res<ShieldCapModels>>,
    caps: Query<&ShieldCap>, visuals: Query<(&MeshMaterial3d<StockShotMaterial>, &CapSurface)>,
    mut mats: ResMut<Assets<StockShotMaterial>>,
) {
    let now = clock.now();
    // The animations of the caps' surfaces, by model and layer: looked up by name once a frame.
    let mut animations = HashMap::new();
    for (h, surface) in &visuals {
        let Ok(cap) = caps.get(surface.root) else { continue };
        let Some(material) = mats.get(&h.0) else { continue };
        let model = models.as_ref().and_then(|models| models.0.get_key_value(cap.model.as_deref()?));
        let assets = model.map_or(assets.as_ref(), |(_, assets)| assets);
        let mut params = material.params;
        params.tint = cap.colour.extend(1.0);
        let age = now - cap.born / TICK_HZ as f64;
        if surface.layer == 0 && assets.smooth_ripple {
            params.flags.z = ((age * TICK_HZ as f64) as f32 / cap.life).clamp(0.0, 1.0);
        } else if let Some(tables) = &tables {
            let flipbook = match surface.layer {
                0 => &assets.flipbook,
                n => match assets.extras.layers.get(n - 1) {
                    Some((_, _, flipbook)) => flipbook,
                    None => continue,
                },
            };
            let animation = *animations.entry((model.map(|(name, _)| name.as_str()), surface.layer)).or_insert_with(|| {
                flipbook.as_ref().and_then(|(id, offset)| Some((tables.0.animation(id)?, *offset)))
            });
            let time = if assets.extras.from_hit { age.max(0.0) } else { now };
            params.rect = cell_rect(animation, time as f32);
        }
        if params != material.params && let Some(mut material) = mats.get_mut(&h.0) {
            material.params = params;
        }
    }
}

/// Whether the model load was tried for the mounted files.
#[derive(Resource, Default)]
pub struct CapLoadState {
    pub tried: bool,
    pub loaded: bool,
}

impl CapLoadState {
    pub(super) fn unavailable(&self) -> bool {
        self.tried && !self.loaded
    }
}

/// The mounted game or mod changed: the cap of the old files goes and the load may be tried again, a failed one too.
pub(super) fn reset_on_remount(mut cmds: Commands, mut state: ResMut<CapLoadState>) {
    *state = CapLoadState::default();
    cmds.remove_resource::<ShieldCapAssets>();
    cmds.remove_resource::<ShieldCapModels>();
}

/// The parts whose texture `find` gives; one that is named but not found goes into `problems`.
fn textured<T>(parts: Vec<CapGeometry>, mut find: impl FnMut(&str) -> Option<T>, problems: &mut BTreeSet<String>) -> Vec<(CapGeometry, T)> {
    let mut found = Vec::new();
    for part in parts {
        let Some(name) = part.texture.clone() else { continue };
        match find(&name) {
            Some(texture) => found.push((part, texture)),
            None => {
                problems.insert(format!("the texture {} is missing or unreadable; the part of a shield hit model that names it is not drawn", name.to_ascii_lowercase()));
            }
        }
    }
    found
}

/// The caps `load` gives for the models the crafts and ordnance name; one that gives none goes into `problems`.
fn named_caps<A>(names: BTreeSet<String>, default: &str, problems: &mut BTreeSet<String>, mut load: impl FnMut(&str, &mut BTreeSet<String>) -> Option<A>) -> HashMap<String, A> {
    let mut caps = HashMap::new();
    for name in names {
        match load(&name, problems) {
            Some(cap) => {
                caps.insert(name, cap);
            }
            None => {
                problems.insert(format!("the model {name} is missing or cannot be drawn; the hits that name it draw the default {default}"));
            }
        }
    }
    caps
}

fn report(problems: &BTreeSet<String>) {
    for problem in problems {
        warn!("shield hits: {problem}");
    }
}

/// Resolve the cap once per mount, before the first hit needs a visual.
pub(super) fn load_assets(
    mut cmds: Commands,
    vfs: Res<crate::shared::mounted::Mounted>,
    content: Res<ContentRes>,
    mut loader: crate::render::textures::LoaderParams,
    mut meshes: ResMut<Assets<Mesh>>,
    mut state: ResMut<CapLoadState>,
    tables: Option<Res<SpriteTables>>,
) {
    state.tried = true;
    let profile = content.0.profile();
    let default = default_cap_model(profile);
    let mut sprite_cache = super::stock_explosions::ExplosionAssets::default();
    let mut quad = None;
    // One message for each name, however many crafts use it.
    let mut problems = BTreeSet::new();
    let mut load = |name: &str, problems: &mut BTreeSet<String>| {
        let (_, model) = super::mining_beam::load_named_model(&vfs.0, name, "shield hit model")?;
        let mut parts = textured(cap_parts(&model, profile), |texture| loader.loader().colour(texture, false), problems).into_iter();
        let (geo, texture) = parts.next()?;
        let layers = parts.map(|(g, t)| (meshes.add(g.mesh), t, g.flipbook)).collect();
        let sprites = tables.as_ref().filter(|_| profile.has_fo_hook()).map_or_else(Vec::new, |tables| {
            super::stock_explosions::cluster(&model, &tables.0, &mut sprite_cache, &mut loader)
        });
        let quad = (!sprites.is_empty()).then(|| quad.get_or_insert_with(|| meshes.add(super::stock_explosions::cluster_quad())).clone());
        Some(ShieldCapAssets {
            mesh: meshes.add(geo.mesh), texture, flipbook: geo.flipbook,
            r_db: geo.r_db, smooth_ripple: geo.smooth_ripple,
            extras: CapExtras { layers, sprites, quad, legacy: profile.is_original_game(), tint_style: shield_tint_style(profile), from_hit: flipbook_starts_at_hit(profile) },
        })
    };
    let Some(assets) = load(default, &mut problems) else {
        report(&problems);
        debug!("stock shield hits: no usable {default} cap; using the procedural ripple");
        return;
    };
    state.loaded = true;
    cmds.insert_resource(assets);
    let mut names = type_models(&content.0);
    if reads_cap_keys(profile) {
        names.extend(content.0.units().flat_map(|unit| FLEET_OPS_HIT_KEYS.into_iter().filter_map(|key| cap_model_name(unit, key))));
    }
    names.remove(default);
    let models = named_caps(names, default, &mut problems, load);
    report(&problems);
    cmds.insert_resource(ShieldCapModels(models));
}

pub struct StockShieldHitsPlugin;

impl Plugin for StockShieldHitsPlugin {
    fn build(&self, app: &mut App) {
        crate::render::safe_mode::register_mesh_guard(app);
        app.init_resource::<ProfileEffects>();
        app.world_mut().resource_mut::<ProfileEffects>().register_stock(Effect::ShieldHits);
        app.init_resource::<ShieldCapQueue>().init_resource::<BeamFractions>().init_resource::<CapLoadState>();
        // A new mount drops the cap of the old files; `.chain()` below runs the reload after it.
        app.add_systems(Update, reset_on_remount.run_if(resource_exists_and_changed::<crate::shared::mounted::Mounted>).before(load_assets).in_set(GameSet::Interpolate));
        app.add_systems(
            Update,
            (
                collect_hits.before(update_shots),
                (spawn_caps, update_caps).chain().after(update_shots).after(load_assets),
                load_assets
                    .run_if(|state: Res<CapLoadState>| !state.tried)
                    .run_if(resource_exists::<crate::shared::mounted::Mounted>)
                    .run_if(resource_exists::<crate::render::textures::TextureCache>)
                    .run_if(resource_exists::<Assets<Mesh>>)
                    .run_if(resource_exists::<Assets<Image>>),
                (
                    attach_visuals.run_if(resource_exists::<ShieldCapAssets>).run_if(resource_exists::<Assets<StockShotMaterial>>),
                    animate_caps.run_if(resource_exists::<ShieldCapAssets>).run_if(resource_exists::<Assets<StockShotMaterial>>),
                )
                    .chain()
                    .after(update_caps),
            )
                .in_set(GameSet::Interpolate)
                .distributive_run_if(resource_exists::<SimLink>)
                .distributive_run_if(resource_exists::<ContentRes>),
        );
    }
}

#[cfg(test)]
#[path = "stock_shield_hits_tests.rs"]
mod tests;
#[cfg(test)]
mod rules_tests;
