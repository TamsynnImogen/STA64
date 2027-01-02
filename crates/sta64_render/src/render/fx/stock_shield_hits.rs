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
//!   contact only (read from the executable and the hooks, static; [`asks_only_for_raised_shields`]). The pulses and
//!   bolts of that family ask the same (read from the executable, static). A class STA64 does not fly as one of
//!   these draws none when the shield absorbs nothing of its hit.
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
//!   (`ShotCfg::shield_hit_scale`; read from the executable, static), and with it the shields-down bands and the
//!   special bubbles, which go through the same draw ([`shield_shell_scale`]; read from the hooks, static).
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
//! - **Shield beams.** The energy-shield converter and shield inversion keep effects of the add and subtract types at
//!   their beams' ends for as long as the beam stands (`stock_shots::ShieldBeam`, [`CapOrigin::Standing`]).
//! - **Not drawn here**: the shields-down bands (they wait for the sim's zero-shield hold, issue #1101), the
//!   types a special raises as a whole-shield bubble (reflector, remodulation, gemini, clairvoyant link:
//!   `stock_bubbles.rs`, with the same per-craft model through [`special_type_model`]), the cloak rule, a beam's
//!   refresh outside stock Armada II. A cap is drawn only while its target is visible.

mod cap;
mod models;
mod rules;

use std::collections::{BTreeSet, HashMap};

use bevy::prelude::*;
use sta_content::{A1SpecialKind, ContentDb, Profile, WeaponDef};
use sta_sim::command::Target;
use sta_sim::specials::StatusKind;
use sta_sim::{ContentKey, EntityId, SimEvent, TICK_HZ, Tick};

use self::cap::*;
use self::models::*;
pub(super) use self::rules::ShieldDrawing;
pub use self::cap::{
    CapGeometry, DEFAULT_DURATION, GAIN, POLE, cap_colour, cap_frame, cap_life_ticks, cap_live, cap_scale, database_radius, dir_toward,
    flipbook_rect, shield_collision_scale, shield_draw_scale, shield_shell_scale,
};
#[cfg(test)]
pub use self::cap::cap_geometry;
pub use self::models::{DEFAULT_MODEL, shield_type};
pub(super) use self::models::{PLAIN_HIT, SHIELD_ADD, SHIELD_SUB, special_type_model};
use super::impacts::facing_dir;
use super::shield_sectors::Sector;
use super::stock_shots::{BeamEnd, ShotParams, ShotPath, StockShot, StockShotMaterial, StockShots, shield_tint_style, update_shots};
use super::weapons::{point, shifted};
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::profile::{Effect, ProfileEffects};
use crate::render::sprites::SpriteTables;
use crate::sim_link::{ContentRes, SimLink, SimMsg};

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
    quad: Option<super::stock_explosions::ClusterQuads>,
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
    /// A shield beam's standing effect of shield-effect type `ty` at one of its ends (`stock_shots::ShieldBeam`): it
    /// lives as long as the drawing `beam` and turns with it.
    Standing { beam: Entity, end: BeamEnd, ty: usize },
}

/// A cap that stands at one end of a shield beam's drawing ([`CapOrigin::Standing`]).
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct StandingCap {
    beam: Entity,
    end: BeamEnd,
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

/// Whether `def` is a flying shot of the Armada II family: a torpedo, or a class the engine flies as a pulse or a bolt
/// ([`super::stock_shots::class_path`]). Its cap asks only whether the shields are up where it lands, not what they
/// absorb (read from the executable and the hooks, static).
fn asks_only_for_raised_shields(profile: Profile, def: &WeaponDef) -> bool {
    use super::stock_shots::{class_path, drawing_class};
    profile.is_armada2()
        && (sta_content::weapon::flies_as_torpedo(profile, &def.class.0)
            || matches!(class_path(drawing_class(def)), Some(ShotPath::Streak | ShotPath::Sprite)))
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
            CapOrigin::Standing { .. } => None,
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
                CapOrigin::Beam { .. } | CapOrigin::Event { .. } | CapOrigin::Standing { .. } => record.and_then(|hit| hit.before),
            })
            // No record of the beam's hit (it was not delivered): the pool as the view shows it.
            .unwrap_or_else(|| {
                link.curr().unit(r.target).map_or(0.0, |u| view_fraction(u, a1))
            });
        let target = link.curr().unit(r.target).and_then(|u| content.0.unit(u.def));
        let (life, ty) = match r.origin {
            CapOrigin::Standing { ty, .. } => (f32::INFINITY, Some(ty)),
            CapOrigin::Beam { .. } | CapOrigin::Event { .. } => (cap_life_ticks(def), shield_type(content.0.profile(), def)),
        };
        let mut cap = cmds.spawn((
            ShieldCap {
                target: r.target,
                shooter: r.shooter,
                weapon: r.weapon,
                follows: match r.origin {
                    CapOrigin::Beam { fired } => Some(fired),
                    CapOrigin::Event { .. } | CapOrigin::Standing { .. } => None,
                },
                sector,
                born: r.born,
                life,
                model: type_model(content.0.profile(), target, f, ty),
                fraction: f,
                colour: impact_colour(content.0.rules().shots.shield_damage_tint(content.0.profile()), f),
                dir: r.dir,
                shown: true,
                drawn: Vec3::ONE,
            },
            Transform::IDENTITY,
            Visibility::Hidden,
        ));
        if let CapOrigin::Standing { beam, end, .. } = r.origin {
            cap.insert(StandingCap { beam, end });
        }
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
    mut caps: Query<(Entity, &mut ShieldCap, &mut Transform, &mut Visibility, Option<&CapVisual>, Option<&StandingCap>), Without<CapMesh>>,
    mut turns: Query<&mut Transform, With<CapMesh>>,
    warp: super::warp_flash::WarpStretch,
) {
    let now = clock.now() * TICK_HZ as f64;
    let alpha = clock.alpha();
    for (e, mut cap, mut tf, mut vis, visual, standing) in &mut caps {
        // Its target gone, or its life run out (a hard cut): it ends.
        let dying = link.curr().unit(cap.target).is_some_and(|u| u.flags.contains(sta_sim::view::UnitFlags::DYING));
        let body = ctx.body(&link, cap.target, alpha, &offsets, None).filter(|_| cap_live(now, cap.born, cap.life) && !dying);
        let Some(body) = body else {
            cmds.entity(e).try_despawn();
            continue;
        };
        if let Some(standing) = standing {
            let Ok(beam) = shots.get(standing.beam) else {
                cmds.entity(e).try_despawn();
                continue;
            };
            if let Some(dir) = beam.standing_dir(standing.end, &body) {
                cap.dir = dir;
            }
            if let Some(unit) = link.curr().unit(cap.target) {
                cap.fraction = view_fraction(unit, false);
                cap.colour = impact_colour(content.0.rules().shots.shield_damage_tint(content.0.profile()), cap.fraction);
            }
        }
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

/// The parts whose texture `find` gives; one that is named but not found goes into `problems` and has the texture
/// `plain`, where there is one (the original games bind none: the part shows its colour alone).
fn textured<T: Clone>(parts: Vec<CapGeometry>, mut find: impl FnMut(&str) -> Option<T>, plain: Option<&T>, problems: &mut BTreeSet<String>) -> Vec<(CapGeometry, T)> {
    let mut found = Vec::new();
    for part in parts {
        let Some(name) = part.texture.clone() else { continue };
        match find(&name) {
            Some(texture) => found.push((part, texture)),
            None => {
                problems.insert(format!("the texture {} is missing or unreadable; the part of a shield hit model that names it is {}", name.to_ascii_lowercase(), if plain.is_some() { "drawn plain" } else { "not drawn" }));
                found.extend(plain.map(|plain| (part, plain.clone())));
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
    let plain = crate::render::textures::rules::plain_bands(profile).then(Handle::default);
    let mut load = |name: &str, problems: &mut BTreeSet<String>| {
        let (_, model) = super::mining_beam::load_named_model(&vfs.0, name, "shield hit model")?;
        let mut parts = textured(cap_parts(&model, profile), |texture| loader.loader().colour(texture, false), plain.as_ref(), problems).into_iter();
        let (geo, texture) = parts.next()?;
        let layers = parts.map(|(g, t)| (meshes.add(g.mesh), t, g.flipbook)).collect();
        let sprites = tables.as_ref().filter(|_| ShieldDrawing::of(profile).cap_sprites()).map_or_else(Vec::new, |tables| {
            super::stock_explosions::cluster(&model, &tables.0, &mut sprite_cache, &mut loader)
        });
        let quad = (!sprites.is_empty()).then(|| quad.get_or_insert_with(|| super::stock_explosions::ClusterQuads::new(&mut meshes)).clone());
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
