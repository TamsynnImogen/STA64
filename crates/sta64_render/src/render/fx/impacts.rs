//! Impact FX (RND-10): shield hits, hull sparks, explosions and damage smoke
//! from `SimEvent::{Hit, ShieldsDown, Destroyed}` and `HullShare`.
//!
//! Aligned with Armada II Refit's `effects` module (`render3d/mods/effects`): the
//! shield hit is `effects_shields.hlsl` ported to WGSL (`shield.wesl`: the implied
//! shell lit only about the hit, spot, ring, mist, Klingon rays, soft edge) with
//! `[Shields]`'s constants (`shield.rs`); the explosion is `effects_explosions.hlsl`
//! (`fire.wesl`: the ray-marched fireball and the shock ring) with `[Explosions]`'s
//! (`fire.rs`); the sparks are `sparks.rs`' streaks cooling along the black-body
//! ramp (`quad.wesl`, kind spark); the debris takes `[Debris]`'s timing and speed.
//!
//! - **Shield hit** (`Hit.shield > 0`): a shield ellipsoid around the target, lit about
//!   where the shot struck (`Hit.at`, else the facing: 0 fore, 1 aft, 2 port,
//!   3 starboard), in the faction colour of the target's ODF initial. The strength is
//!   `sqrt(damage / 60)` clamped to 0.6..1.8; a beam holds its spot for its duration
//!   and fades over 0.25 s, a shot's decays at once (Refit's `hit_now`). `ShieldsDown`
//!   is the strongest hit in the Remaster look; Refit's lightning (`down_ps`) is not ported. The Stock look
//!   draws `stock_shield_hits.rs`' cap instead ([`Effect::ShieldHits`]), and uses this ripple for shield hits only
//!   when the mount has no usable cap; it draws nothing for shields going down yet.
//! - **Hull impact** (`Hit.hull > 0`): `HitSparks` (6) streaks from `Hit.at`. Under the Stock look one node
//!   particle instead (`stock_hull_hits.rs`, [`Effect::HullHits`]).
//! - **Explosion** (`Destroyed`): the fireball and shock ring sized by the unit's
//!   `SelectRadius` (last seen, the unit is gone from the view; the stock explosion takes
//!   `stock_explosions::death_radius`): the radius
//!   at least `MinRadius` (25), growing over `Growth` of its 2.5 s, `BlastSparks` (14)
//!   streaks, and chunks of `Lifetime` 4 s +- 2 flying at up to `MaxVelocity` 90.
//! - **Damage smoke**: a [`SmokeEmitter`] is kept for each unit root whose
//!   [`HullShare`] is under [`SMOKE_LIGHT`] (one stream) or [`SMOKE_HEAVY`]
//!   (two); it detaches above the threshold, while cloaked, and with the root.
//!   Puffs already out run their course. Refit has no such rule (stock's damage
//!   vents come from the SOD's damage nodes); these thresholds are STA64's own. Under the Stock look
//!   the smoke is off ([`Effect::DamageSmoke`], D-02).
//!
//! The chunks and the smoke stay plain spheres: Refit's chunks break the unit's own
//! meshes (`chunks.rs`) and its smoke is the SOD emitters'.
//!
//! All time is [`AnimClock`]; FX are keyed by `(kind, unit, fired, idx)`.

use bevy::prelude::*;
use sta_assets::model::Model;
use sta_content::WeaponKind;
use sta_sim::{ContentKey, EntityId, SimEvent, TICK_HZ, Tick};
use std::collections::BTreeMap;

use super::fire::{self, FireFrame, FireMaterial, RingFrame};
use super::quad::{self, FxQuadMaterial, Look};
use super::shield::{self, Faction, ShieldFrame, ShieldMaterial};
use super::weapons::FxAlpha;
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
use crate::render::units::{Cloaked, HullShare, SelectRadius, to_bevy};
use crate::sim_link::{ContentRes, HitShields, SimEntities, SimEntity, SimLink, SimMsg};

/// Hull share under which a unit smokes lightly, and heavily.
pub const SMOKE_LIGHT: f32 = 0.5;
pub const SMOKE_HEAVY: f32 = 0.25;
pub(super) const DEFAULT_RADIUS: f32 = 30.0;
/// `[Sparks]` `HitSparks`, `BlastSparks`, `BurstTime` (s), `SparkSpeed` (times the
/// particle's size), `SparkSpread`, `SparkLife` (s), `SparkBrightness`; the drag and
/// the tail time are `sparks.rs`' literals.
pub const HIT_SPARKS: u8 = 6;
pub const BLAST_SPARKS: u8 = 14;
const SPARK_BURST: f32 = 0.15;
const SPARK_SPEED: f32 = 4.0;
const SPARK_SPREAD: f32 = 1.0;
const SPARK_LIFE: [f32; 2] = [0.3, 0.9];
const SPARK_BRIGHT: f32 = 2.5;
const SPARK_DRAG: f32 = 0.8;
const SPARK_TAIL: f32 = 0.04;
/// A spark's half width, world units (Refit: 1.4 px).
const SPARK_HALF_WIDTH: f32 = 0.5;
/// `[Debris]`: `Lifetime`, `LifetimeDeviation` (s), `MaxVelocity`.
const DEBRIS_LIFE: f32 = 4.0;
const DEBRIS_DEV: f32 = 2.0;
const DEBRIS_SPEED: f32 = 90.0;
const DEBRIS: u8 = 12;
/// The shock ring: how long it runs, how far out (times the fireball's radius), and
/// where it starts to fade. Refit reads these from the explosion's class.
const RING_LIFE: f32 = 1.0;
const RING_REACH: f32 = 3.0;
const RING_FADE: f32 = 0.5;
const RING_COLOUR: Vec3 = Vec3::new(1.0, 0.55, 0.2);
const PUFF_TICKS: f32 = 40.0;
/// The shield ellipsoid's semi-axes in unit radii, across, up and along the heading.
const ELLIPSOID: Vec3 = Vec3::new(1.2, 0.8, 1.5);
/// The camera's near plane the march starts at.
const NEAR: f32 = 0.5;

fn ticks(secs: f32) -> f32 {
    secs * TICK_HZ as f32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ImpactKind {
    Shield,
    Spark,
    /// The fireball.
    Fire,
    /// The shock ring.
    Ring,
    Debris,
    Puff,
}

/// One impact effect, positioned purely from its age.
#[derive(Component, Debug, Clone)]
pub struct ImpactFx {
    pub kind: ImpactKind,
    pub unit: EntityId,
    /// Which of a burst (the tests' key; nothing else reads it).
    pub idx: u8,
    pub fired: Tick,
    /// Ticks it lives, counted from `fired` (sparks start `delay` ticks late).
    pub life: f32,
    delay: f32,
    origin: Vec3,
    /// Units per second (sparks, debris, smoke).
    vel: Vec3,
    /// Render-space direction from the shield's centre to where it was hit.
    dir: Vec3,
    heading: Vec3,
    radius: f32,
    colour: Color,
    faction: Faction,
    strength: f32,
    /// A beam's hit: seconds it is held.
    held: Option<f32>,
    /// Per-effect seed, 0..1.
    seed: Vec3,
    look: Look,
}

/// Kept for a unit while it is damaged. `level` 1 light, 2 heavy.
#[derive(Component, Debug, Clone)]
pub struct SmokeEmitter {
    pub unit: EntityId,
    pub level: u8,
    last: Tick,
}

/// Last known place, heading, size and faction of each unit seen.
#[derive(Clone, Copy)]
struct SeenUnit {
    pos: Vec3,
    heading: Vec3,
    radius: f32,
    shield_hull: Option<ShieldHull>,
    faction: Faction,
    /// Its definition, for the explosion it names (#1153).
    def: Option<ContentKey>,
}

impl Default for SeenUnit {
    fn default() -> SeenUnit {
        SeenUnit { pos: Vec3::ZERO, heading: Vec3::NEG_Z, radius: DEFAULT_RADIUS, shield_hull: None, faction: Faction::of_odf(""), def: None }
    }
}

#[derive(Resource, Default)]
pub(super) struct Seen(BTreeMap<EntityId, SeenUnit>);

impl Seen {
    /// Where a unit the client draws was last seen, and its heading (render space).
    pub(super) fn place(&self, id: EntityId) -> Option<(Vec3, Vec3)> {
        self.0.get(&id).map(|u| (u.pos, u.heading))
    }
}

pub struct ImpactFxPlugin;

impl Plugin for ImpactFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((super::stock_explosions::StockExplosionsPlugin, super::stock_special_waves::SpecialWavesPlugin, super::stock_hull_hits::StockHullHitsPlugin, super::stock_chunks::StockHullPiecesPlugin, super::repair_sparks::RepairSparksPlugin));
        app.init_resource::<Seen>()
            .add_systems(OnEnter(crate::app::AppState::Loading), forget_units)
            .add_systems(OnExit(crate::app::AppState::InGame), forget_units)
            .add_systems(
            Update,
            (track, spawn_impacts.after(super::stock_shield_hits::load_assets), smoke_attach, emit_smoke, update_impacts, attach_visuals, apply_alpha, apply_shields, apply_fire, apply_quads)
                .chain()
                // The beams' hull ends of this frame (`HullHitPoints`) are written first.
                .after(super::stock_shots::update_shots)
                .in_set(GameSet::Interpolate)
                .distributive_run_if(resource_exists::<SimLink>),
        );
    }
}

/// Where an impact explosion goes and which way it faces (read from the hooks, static): a Fleet Operations rumble
/// explosion with `rootNode` set at the target's root, in the target's frame; a hull explosion at the shot's aimed
/// node on the target (`node`; the event's place when the drawing gives none); a shot's shield explosion at the
/// shot where it struck, along its flight (the caller passes the drawn shot's end as `node`, none for a shot the sim
/// flew to the event's place, and the shot's course as `dir`: `stock_shots::ShotEnds`).
pub(super) fn impact_place(def: &sta_content::ExplosionDef, root: Vec3, heading: Vec3, node: Option<Vec3>, at: Vec3, dir: Vec3) -> (Vec3, Vec3) {
    if def.rumble.is_some_and(|r| r.at_root()) {
        return (root, heading);
    }
    (node.unwrap_or(at), dir)
}

/// Whether and where an impact explosion keeps to the unit it struck: only a Fleet Operations rumble explosion, at
/// the unit's root with `rootNode`, else at `spot` in the unit's frame now (read from the hooks, static).
pub(super) fn impact_follow(def: &sta_content::ExplosionDef, unit: EntityId, frame: Option<&Transform>, spot: Vec3) -> Option<super::stock_explosions::Follow> {
    let rumble = def.rumble?;
    let frame = frame?;
    let local = if rumble.at_root() { Vec3::ZERO } else { frame.rotation.inverse() * (spot - frame.translation) };
    Some(super::stock_explosions::Follow { unit, local })
}

/// splitmix64 to a float in `[0, 1)`; one stream per `(unit, tick, idx, salt)`.
pub(super) fn rand(unit: EntityId, tick: Tick, idx: u8, salt: u8) -> f32 {
    let mut z = ((unit.0 as u64) << 40) ^ (tick << 8) ^ idx as u64 ^ ((salt as u64) << 32);
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 40) as f32 / (1u64 << 24) as f32
}

fn unit_dir(r: impl Fn(u8) -> f32) -> Vec3 {
    let (y, a) = (r(0) * 2.0 - 1.0, r(1) * std::f32::consts::TAU);
    let s = (1.0 - y * y).sqrt();
    Vec3::new(s * a.cos(), y, s * a.sin())
}

pub(super) fn facing_dir(heading: Vec3, facing: u8) -> Vec3 {
    let right = heading.cross(Vec3::Y).normalize_or(Vec3::X);
    match facing {
        0 => heading,
        1 => -heading,
        2 => -right,
        _ => right,
    }
}

/// Refit's `weldfx::heat_colour`: a spark's colour as it cools, 1 white-hot to 0.
pub(super) fn heat_colour(k: f32) -> Vec3 {
    let k = k.clamp(0.0, 1.0);
    if k > 0.66 {
        let f = (k - 0.66) / 0.34;
        Vec3::new(1.0, 0.62 + 0.33 * f, 0.22 + 0.58 * f)
    } else if k > 0.33 {
        let f = (k - 0.33) / 0.33;
        Vec3::new(1.0, 0.30 + 0.32 * f, 0.06 + 0.16 * f)
    } else {
        let f = k / 0.33;
        Vec3::new(0.55 + 0.45 * f, 0.08 + 0.22 * f, 0.02 + 0.04 * f)
    }
}

/// Refit's `weldfx::spark_at`: tail and head of a spark `age` seconds into `life`,
/// and its heat (1 down to 0).
pub(super) fn spark_at(from: Vec3, dir: Vec3, speed: f32, age: f32, life: f32) -> Option<(Vec3, Vec3, f32)> {
    if age <= 0.0 || age >= life {
        return None;
    }
    let travel = |t: f32| speed * t * (1.0 - 0.5 * SPARK_DRAG * t / life);
    let tail_t = if age > SPARK_TAIL { age - SPARK_TAIL } else { 0.0 };
    Some((from + dir * travel(tail_t), from + dir * travel(age), 1.0 - age / life))
}

/// Whether the Refit shield shell is drawn for shield hits and shields down: under the Remaster look (or
/// without the profile resources, as in the windowless tests) yes; under Stock the stock cap
/// (`stock_shield_hits.rs`) takes its place. Hull sparks, explosions and smoke do not ask.
pub(super) fn refit_shield_shell(profile: Option<&RenderProfile>, effects: Option<&ProfileEffects>) -> bool {
    match (profile, effects) {
        (Some(p), Some(e)) => e.implementation(*p, Effect::ShieldHits) == RenderProfile::Refit,
        _ => true,
    }
}

/// A mission or match starting or ending: the next sim's ids begin again, so what was seen of the last
/// one must not answer for them.
fn forget_units(mut seen: ResMut<Seen>) {
    seen.0.clear();
}

fn track(
    link: Res<SimLink>, content: Option<Res<ContentRes>>, ents: Option<Res<SimEntities>>,
    geometry: Query<(Option<&SelectRadius>, Option<&ShieldHull>)>, mut seen: ResMut<Seen>,
    fog: Option<Res<crate::render::fog::FogState>>,
) {
    for u in &link.curr().units {
        // #1145: hits and explosions are drawn only for units the client draws; the layers no longer cover them
        // over unseen ground.
        if !super::client_draws(ents.as_deref(), fog.is_some(), u.id) {
            // Out of sight, or never seen: no record of where it was, so nothing happens at a stale place when it
            // dies out of sight (a unit that dies while drawn is gone from the view that frame, keeping its record).
            seen.0.remove(&u.id);
            continue;
        }
        let (radius, shield_hull) = ents.as_ref().and_then(|m| m.0.get(&u.id)).and_then(|e| geometry.get(*e).ok()).unwrap_or_default();
        let radius = radius.map_or(DEFAULT_RADIUS, |r| r.0);
        let heading = Vec3::new(u.heading.0.to_f32(), 0.0, -u.heading.1.to_f32()).normalize_or(Vec3::NEG_Z);
        let faction = content.as_ref().and_then(|c| c.0.unit(u.def)).map_or(Faction::of_odf(""), |d| Faction::of_odf(&d.odf));
        seen.0.insert(u.id, SeenUnit { pos: to_bevy(u.pos.to_f32()), heading, radius, shield_hull: shield_hull.copied(), faction, def: Some(u.def) });
    }
}

type ImpactContext<'w, 's> = (
    Local<'s, bool>, Option<Res<'w, SimLink>>, Option<Res<'w, HitShields>>,
    Option<Res<'w, crate::render::mining::VisualOffsets>>, Option<Res<'w, super::stock_shots::ShotEnds>>,
);

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_impacts(
    mut cmds: Commands,
    mut msgs: MessageReader<SimMsg>,
    clock: Res<AnimClock>,
    content: Option<Res<ContentRes>>,
    mut seen: ResMut<Seen>,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    stock_cap: Option<Res<super::stock_shield_hits::CapLoadState>>,
    fog: Option<Res<crate::render::fog::FogState>>,
    mut explosions: Option<ResMut<super::stock_explosions::ExplosionQueue>>,
    mut store: Option<ResMut<super::stock_flares::NodeParticles>>,
    sprites: Option<Res<super::stock_shots::ShotSprites>>,
    mut dying: ResMut<super::stock_hull_hits::DyingUnits>,
    points: Option<Res<super::stock_hull_hits::HullHitPoints>>,
    // One parameter: the system is at Bevy's limit of sixteen.
    (mut logged, link, hit_shields, offsets, shot_ends): ImpactContext<'_, '_>,
) {
    let tick = clock.tick();
    let shell = refit_shield_shell(profile.as_deref(), effects.as_deref());
    // The Stock look falls back to the Refit ripple for shield hits when the mount has no usable cap.
    let ripple = shell || stock_cap.is_some_and(|cap| cap.unavailable());
    // #1153: under Stock the explosion of a unit whose definition resolves is `stock_explosions.rs`', and the hull hit
    // is `stock_hull_hits.rs`' spark (Refit's streaks are not drawn then).
    let stock = super::stock_explosions::stock_explosions(profile.as_deref(), effects.as_deref());
    let stock_hits = super::stock_hull_hits::stock_hull_hits(profile.as_deref(), effects.as_deref());
    let is_armour = |id| content.as_ref().zip(link.as_ref()).is_some_and(|(content, link)| {
        link.curr().unit(id).or_else(|| link.prev().unit(id))
            .and_then(|unit| content.0.unit(unit.def)).is_some_and(|def| def.shields_as_armour)
    });
    let mut last = None;
    for (SimMsg(ev), id) in msgs.read_with_id() {
        let previous = last.replace(ev);
        match ev {
            SimEvent::GroundImpact { weapon, at } | SimEvent::InfestationExplosion { weapon, at } => {
                let Some(db) = content.as_ref().map(|c| &*c.0) else { continue };
                let Some((name, radius)) = db.impact_explosion(*weapon, matches!(ev, SimEvent::InfestationExplosion { .. })) else { continue };
                if let (Some(queue), Some(definition)) = (explosions.as_mut(), db.explosions().explosion(name))
                    && let Some(request) = super::stock_explosions::with_definition(db, definition, EntityId::NONE,
                        to_bevy(at.to_f32()), Vec3::Z, radius.to_f32(), clock.now() * TICK_HZ as f64)
                {
                    queue.0.push(request);
                }
            }
            SimEvent::Dying { id, .. } => {
                dying.0.insert(*id);
            }
            SimEvent::Hit { target, by, weapon, facing, shield, hull, at, .. } => {
                // A unit the client does not draw (no record: `track`) gets no shield shell and no sparks.
                let known = seen.0.get(target).copied();
                if known.is_none() && fog.is_some() {
                    continue;
                }
                let s = known.unwrap_or_default();
                let at = to_bevy(at.to_f32());
                let dir = (at - s.pos).try_normalize().unwrap_or_else(|| facing_dir(s.heading, *facing));
                let mk = |kind, idx, life, origin, vel, colour| {
                    (
                        ImpactFx {
                            kind,
                            unit: *target,
                            idx,
                            fired: tick,
                            life,
                            delay: 0.0,
                            origin,
                            vel,
                            dir,
                            heading: s.heading,
                            radius: s.radius,
                            colour,
                            faction: s.faction,
                            strength: 1.0,
                            held: None,
                            seed: Vec3::ZERO,
                            look: Look::new(quad::K_SPARK, Vec3::ONE),
                        },
                        FxAlpha(1.0),
                        Transform::from_translation(origin),
                    )
                };
                let armour = is_armour(*target);
                // Under the Stock look a ring's hit (it names no weapon) draws nothing on the craft: the engines give
                // its damage no hit node, which their spark needs, and raise no shield flash for it (read from the
                // executables, static). The Remaster look keeps its own effects.
                if *weapon == sta_sim::ContentKey::NONE && stock_hits {
                    continue;
                }
                if !armour && ripple && shield.to_f32() > 0.0 {
                    let held = content.as_ref().and_then(|c| c.0.weapon(*weapon)).filter(|d| d.kind == WeaponKind::Beam).map(|d| d.duration as f32 / TICK_HZ as f32);
                    let secs = held.map_or(shield::keep_time(), |h| h + shield::FADE_OUT);
                    let (mut b, a, t) = mk(ImpactKind::Shield, 0, ticks(secs), s.pos, Vec3::ZERO, Color::WHITE);
                    b.strength = shield::strength(shield.to_f32());
                    b.held = held;
                    b.seed = Vec3::splat(rand(*target, tick, 0, 20));
                    let sector = content.as_ref().zip(link.as_ref()).and_then(|(c, link)| {
                        super::shield_sectors::Sector::hit(&c.0, link.curr(), *target, *by, *weapon, *facing)
                    });
                    let mut impact = cmds.spawn((b, a, t));
                    if let Some(sector) = sector {
                        impact.insert(sector);
                    }
                }
                // The hit that flashes the shield instead (`a1_flash`) leaves no spark. A unit gone with this hit is
                // judged as it was before it.
                let flashes = !ripple && content.as_ref().zip(link.as_ref()).is_some_and(|(c, link)| {
                    let now = link.curr().unit(*target).map(|u| (link.curr(), u, hull.to_f32()));
                    let seen = now.or_else(|| link.prev().unit(*target).map(|u| (link.prev(), u, 0.0)));
                    seen.is_some_and(|(view, u, taken)| super::stock_shield_hits::a1_flash(&c.0, view, u, *weapon, taken))
                });
                let authored_fx = content.as_ref().and_then(|c| {
                    let db = &*c.0;
                    // A drawn beam raises its hull explosion from its own update (`stock_shots.rs`), never at its hit.
                    let gun = db.weapon(*weapon).filter(|g| g.kind != WeaponKind::Beam)?;
                    // The pool after this hit and before the later ones of its tick (`HitShields`). Direct bench
                    // messages bypass the link and have only the current view.
                    let raised = hit_shields.as_ref().and_then(|samples| samples.get(id)).unwrap_or_else(|| {
                        HitShields::raised(Some(db), link.as_ref().and_then(|link| link.curr().unit(*target)), *facing)
                    });
                    let impact = gun.impact_explosion(raised)?;
                    let definition = db.explosions().explosion(impact)?;
                    let radius = gun.impact_radius();
                    // The shot as the Stock look drew it: its shield explosion stands where it ended and faces along the
                    // course it came on. A shot it did not draw: the event's place, facing from the shooter to it.
                    let shot = shot_ends.as_ref().and_then(|ends| ends.of(*by, *weapon, *target));
                    let node = if raised { shot.and_then(|shot| shot.at) } else { points.as_ref().and_then(|p| p.of(*by, *weapon, *target)) };
                    let flight = shot.map(|shot| shot.course).or_else(|| seen.0.get(by).map(|shooter| at - shooter.pos).and_then(Vec3::try_normalize)).unwrap_or(dir);
                    let (spot, facing) = impact_place(definition, s.pos, s.heading, node, at, if raised { flight } else { dir });
                    let mut request = super::stock_explosions::with_definition(db, definition, *target, spot, facing, radius, clock.now() * TICK_HZ as f64)?;
                    let frame = link.as_deref().and_then(|link| super::stock_flares::unit_frame(link, *target, clock.alpha(), super::weapons::shifted(&offsets, *target)));
                    request.follow = impact_follow(definition, *target, frame.as_ref(), spot);
                    Some(request)
                });
                if let (Some(queue), Some(request)) = (explosions.as_mut(), authored_fx) {
                    queue.0.push(request);
                    continue;
                }
                if armour && (*shield > sta_sim::Fixed::ZERO || *hull > sta_sim::Fixed::ZERO) {
                    let size = (s.radius * 0.14).max(4.0);
                    for i in 0..HIT_SPARKS {
                        cmds.spawn(spark(*target, tick, i, at, dir, size, s));
                    }
                } else if hull.to_f32() > 0.0 && stock_hits && !flashes {
                    // A hit on a unit already dying draws none; the lethal hit itself does (`Dying` follows it).
                    if !dying.0.contains(target)
                        && let (Some(store), Some(sprites)) = (store.as_mut(), sprites.as_ref())
                    {
                        // Where the stock beam drawing says its end on the hull is; else the event's place (the target's
                        // centre). INTERIM against the original's hit node.
                        let node = points.as_ref().and_then(|p| p.of(*by, *weapon, *target));
                        let Some(frame) = link.as_deref().and_then(|link| super::stock_flares::unit_frame(
                            link, *target, clock.alpha(), super::weapons::shifted(&offsets, *target),
                        )) else { continue };
                        let local = super::stock_flares::hit_local(&frame, node, at - s.pos);
                        let profile = content.as_ref().map_or(sta_content::Profile::Native, |c| c.0.profile());
                        let radius = super::stock_flares::spark_radius(profile, s.shield_hull, s.radius);
                        super::stock_hull_hits::raise_hit_spark(&mut cmds, store, sprites, &mut logged, *target, radius, local, rand(*target, tick, 0, 70), clock.now() * TICK_HZ as f64);
                    }
                } else if hull.to_f32() > 0.0 && !stock_hits {
                    let size = (s.radius * 0.14).max(4.0);
                    for i in 0..HIT_SPARKS {
                        cmds.spawn(spark(*target, tick, i, at, dir, size, s));
                    }
                }
            }
            // Stock handles the same event with its lasting bands in stock_shields_down.
            SimEvent::ShieldsDown { id, facing } if shell && !is_armour(*id) => {
                if content.as_ref().zip(link.as_ref()).is_some_and(|(c, link)| {
                    super::shield_sectors::paired_down(previous, &c.0, link.curr(), *id, *facing)
                }) {
                    continue;
                }
                let known = seen.0.get(id).copied();
                if known.is_none() && fog.is_some() {
                    continue;
                }
                let s = known.unwrap_or_default();
                let dir = facing_dir(s.heading, *facing);
                cmds.spawn((
                    ImpactFx {
                        kind: ImpactKind::Shield,
                        unit: *id,
                        idx: 1,
                        fired: tick,
                        life: ticks(shield::keep_time()),
                        delay: 0.0,
                        origin: s.pos,
                        vel: Vec3::ZERO,
                        dir,
                        heading: s.heading,
                        radius: s.radius,
                        colour: Color::WHITE,
                        faction: s.faction,
                        strength: 1.8,
                        held: None,
                        seed: Vec3::splat(rand(*id, tick, 1, 20)),
                        look: Look::new(quad::K_SPARK, Vec3::ONE),
                    },
                    FxAlpha(1.0),
                    Transform::from_translation(s.pos),
                ));
            }
            SimEvent::Destroyed { id, by, cause } => {
                dying.0.remove(id);
                let Some(s) = seen.0.remove(id) else { continue };
                if matches!(cause, sta_sim::Removal::YardFragmented | sta_sim::Removal::YardDisassembled | sta_sim::Removal::BlackHole { .. }) { continue; }
                // A mine array goes off at its target's place.
                let p = match cause {
                    sta_sim::Removal::Detonated { at, .. } => to_bevy(at.to_f32()),
                    _ => s.pos,
                };
                let born = clock.now() * TICK_HZ as f64;
                let self_destruct = |db: &sta_content::ContentDb, def| {
                    let view = link.as_ref()?.prev();
                    super::stock_explosions::self_explosion_radius(db, view, db.unit(def)?, *id, *by, *cause)
                };
                if stock
                    && let (Some(queue), Some(content), Some(def)) = (explosions.as_mut(), content.as_ref(), s.def)
                    && let Some(req) = match self_destruct(&content.0, def) {
                        Some(radius) => super::stock_explosions::self_destruct_request(&content.0, def, *id, p, s.heading, radius, born),
                        None => super::stock_explosions::request(&content.0, def, *id, p, s.heading, super::stock_explosions::death_radius(&content.0, def, s.radius), born),
                    }
                {
                    queue.0.push(req);
                    continue;
                }
                let mk = |kind, idx, life, vel, colour| {
                    (
                        ImpactFx {
                            kind,
                            unit: *id,
                            idx,
                            fired: tick,
                            life,
                            delay: 0.0,
                            origin: p,
                            vel,
                            dir: Vec3::Y,
                            heading: s.heading,
                            radius: s.radius,
                            colour,
                            faction: s.faction,
                            strength: 1.0,
                            held: None,
                            seed: Vec3::new(rand(*id, tick, 0, 10), rand(*id, tick, 0, 11), rand(*id, tick, 0, 12)),
                            look: Look::new(quad::K_SPARK, Vec3::ONE),
                        },
                        FxAlpha(1.0),
                        Transform::from_translation(p),
                    )
                };
                cmds.spawn(mk(ImpactKind::Fire, 0, ticks(fire::DEFAULT_LIFE), Vec3::ZERO, Color::WHITE));
                cmds.spawn(mk(ImpactKind::Ring, 0, ticks(RING_LIFE), Vec3::ZERO, Color::WHITE));
                let size = (s.radius * 0.14).max(4.0);
                for i in 0..BLAST_SPARKS {
                    let out = unit_dir(|k| rand(*id, tick, i, 30 + k));
                    cmds.spawn(spark(*id, tick, i, p, out, size, s));
                }
                for i in 0..DEBRIS {
                    let v = unit_dir(|k| rand(*id, tick, i, k)) * DEBRIS_SPEED * (0.25 + 0.75 * rand(*id, tick, i, 2));
                    let life = ticks(DEBRIS_LIFE + DEBRIS_DEV * (2.0 * rand(*id, tick, i, 6) - 1.0));
                    cmds.spawn(mk(ImpactKind::Debris, i, life, v, Color::srgb(1.0, 0.4, 0.1)));
                }
            }
            _ => {}
        }
    }
}

/// One spark of a burst, as Refit's `sparks.rs` draws them: a random start inside the
/// burst, a life of 0.3 to 0.9 s, a direction spread about `out`, a speed in `size`s.
fn spark(unit: EntityId, tick: Tick, i: u8, origin: Vec3, out: Vec3, size: f32, s: SeenUnit) -> impl Bundle {
    let te = rand(unit, tick, i, 40) * SPARK_BURST;
    let life = SPARK_LIFE[0] + (SPARK_LIFE[1] - SPARK_LIFE[0]) * rand(unit, tick, i, 41);
    let dir = (out + unit_dir(|k| rand(unit, tick, i, 42 + k)) * SPARK_SPREAD).normalize_or(out);
    let speed = SPARK_SPEED * size * (0.3 + 0.7 * rand(unit, tick, i, 45));
    (
        ImpactFx {
            kind: ImpactKind::Spark,
            unit,
            idx: i,
            fired: tick,
            life: ticks(te + life),
            delay: ticks(te),
            origin,
            vel: dir * speed,
            dir,
            heading: s.heading,
            radius: s.radius,
            colour: Color::WHITE,
            faction: s.faction,
            strength: 1.0,
            held: None,
            seed: Vec3::ZERO,
            look: Look::new(quad::K_SPARK, Vec3::ONE),
        },
        FxAlpha(0.0),
        Transform::from_translation(origin),
    )
}

fn smoke_level(share: f32) -> u8 {
    if share < SMOKE_HEAVY {
        2
    } else if share < SMOKE_LIGHT {
        1
    } else {
        0
    }
}

/// Attach, retune and detach emitters as `HullShare` crosses the thresholds. Under the Stock look STA64's smoke is
/// off (D-02: the original's damage look is the model's damage nodes): every emitter detaches and none is made.
fn smoke_attach(
    mut cmds: Commands,
    clock: Res<AnimClock>,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    units: Query<(&SimEntity, &HullShare, Has<Cloaked>)>,
    mut emitters: Query<(Entity, &mut SmokeEmitter)>,
) {
    let on = super::stock_hull_hits::damage_smoke(profile.as_deref(), effects.as_deref());
    let want: BTreeMap<EntityId, u8> = units.iter().map(|(u, h, cloaked)| (u.0, if cloaked || !on { 0 } else { smoke_level(h.0) })).collect();
    for (e, mut s) in &mut emitters {
        match want.get(&s.unit).copied().unwrap_or(0) {
            0 => cmds.entity(e).try_despawn(),
            l if l != s.level => s.level = l,
            _ => {}
        }
    }
    let have: Vec<EntityId> = emitters.iter().map(|(_, s)| s.unit).collect();
    for (id, level) in want {
        if level > 0 && !have.contains(&id) {
            cmds.spawn(SmokeEmitter { unit: id, level, last: clock.tick() });
        }
    }
}

fn emit_smoke(mut cmds: Commands, clock: Res<AnimClock>, seen: Res<Seen>, mut emitters: Query<&mut SmokeEmitter>) {
    let tick = clock.tick();
    for mut s in &mut emitters {
        let every = if s.level >= 2 { 3 } else { 6 };
        if tick < s.last + every {
            continue;
        }
        s.last = tick;
        let Some(&u) = seen.0.get(&s.unit) else { continue };
        let (p, radius) = (u.pos, u.radius);
        for i in 0..s.level {
            let r = |salt| rand(s.unit, tick, i, salt) - 0.5;
            let origin = p + Vec3::new(r(3), 0.0, r(4)) * radius * 0.8;
            cmds.spawn((
                ImpactFx {
                    kind: ImpactKind::Puff,
                    unit: s.unit,
                    idx: i,
                    fired: tick,
                    life: PUFF_TICKS,
                    delay: 0.0,
                    origin,
                    vel: Vec3::new(r(5) * 6.0, 10.0 + 6.0 * (r(6) + 0.5), r(7) * 6.0),
                    dir: Vec3::Y,
                    heading: u.heading,
                    radius,
                    colour: Color::srgb(0.25, 0.25, 0.25),
                    faction: u.faction,
                    strength: 1.0,
                    held: None,
                    seed: Vec3::ZERO,
                    look: Look::new(quad::K_SPARK, Vec3::ONE),
                },
                FxAlpha(1.0),
                Transform::from_translation(origin),
            ));
        }
    }
}

/// Age of an effect in seconds, from its fire tick.
fn age_secs(clock: &AnimClock, fx: &ImpactFx) -> f32 {
    ((clock.now() * TICK_HZ as f64 - fx.fired as f64) as f32 - fx.delay) / TICK_HZ as f32
}

/// The fallback for units without model geometry, shared with the stock beams.
pub(super) fn shield_axes(heading: Vec3, radius: f32) -> (Quat, Vec3) {
    (Transform::IDENTITY.looking_to(heading, Vec3::Y).rotation, ELLIPSOID * radius)
}

/// Shield geometry centred on the model's bounds, in local render coordinates.
/// A2's `InitShieldMatrices` scales all axes by the greatest distance of a
/// vertex in normalized bounds, then applies `shieldPad` to the largest axis.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ShieldHull {
    centre: Vec3,
    axes: Vec3,
}

impl ShieldHull {
    /// The fitted centre and semi-axes in scaled unit-root coordinates.
    pub(crate) fn local_frame(self) -> (Vec3, Vec3) {
        (self.centre, self.axes)
    }

    pub(crate) fn from_geometry(shape: sta_content::def::ShieldGeometry) -> Self {
        Self { centre: to_bevy(shape.centre.to_f32()), axes: Vec3::from(shape.axes.to_f32()) }
    }

    pub(crate) fn from_model(model: &Model, (lo, hi): ([f32; 3], [f32; 3])) -> Option<Self> {
        let points = model.nodes.iter().enumerate().filter_map(|(i, node)| {
            let mesh = node.mesh()?;
            let transform = model.model_transform(i);
            Some(mesh.positions.iter().map(move |&p| transform.transform_point(p)))
        }).flatten();
        let hull = sta_assets::a2fmt::math::Ellipsoid::fit(lo, hi, points)?;
        Some(Self { centre: to_bevy(hull.centre), axes: Vec3::from(hull.axes) })
    }

    /// Both originals default to a half-unit pad when the ODF omits `shieldPad`.
    pub(crate) fn placed(self, scale: f32, pad: Option<f32>, default_padding: bool) -> Self {
        self.scaled(scale, if default_padding { pad } else { pad.or(Some(0.0)) })
    }

    /// The radius of the sphere about the ellipsoid's centre that holds it: its largest semi-axis.
    pub(crate) fn bounding_radius(self) -> f32 {
        self.axes.max_element()
    }

    pub(crate) fn scaled(self, scale: f32, pad: Option<f32>) -> Self {
        use sta_assets::a2fmt::math::Ellipsoid;
        let hull = Ellipsoid { centre: self.centre.to_array(), axes: self.axes.to_array() };
        let hull = hull.scaled(scale, pad.unwrap_or(Ellipsoid::DEFAULT_SHIELD_PAD));
        Self { centre: Vec3::from(hull.centre), axes: Vec3::from(hull.axes) }
    }
}

pub(super) fn shield_ellipsoid(centre: Vec3, heading: Vec3, radius: f32, hull: Option<ShieldHull>) -> (Vec3, Quat, Vec3) {
    let (rot, _) = shield_axes(heading, radius);
    shield_ellipsoid_at_rotation(centre, rot, radius, hull)
}

pub(super) fn shield_ellipsoid_at_rotation(centre: Vec3, rot: Quat, radius: f32, hull: Option<ShieldHull>) -> (Vec3, Quat, Vec3) {
    hull.map_or((centre, rot, ELLIPSOID * radius), |hull| {
        let (offset, axes) = hull.local_frame();
        (centre + rot * offset, rot, axes)
    })
}

/// The shield's place now: centre (the unit's, live), heading, ellipsoid.
fn shield_frame(fx: &ImpactFx, centre: Vec3, hull: Option<ShieldHull>) -> (Vec3, Quat, Vec3, Vec3) {
    let (centre, rot, scale) = shield_ellipsoid(centre, fx.heading, fx.radius, hull);
    // Where the hit struck, on the unit sphere of the ellipsoid.
    let local = (rot.inverse() * fx.dir) / scale;
    (centre, rot, scale, local.normalize_or(Vec3::NEG_Z))
}

#[allow(clippy::type_complexity)]
fn update_impacts(
    mut cmds: Commands,
    clock: Res<AnimClock>,
    seen: Res<Seen>,
    link: Res<SimLink>,
    mut q: Query<(Entity, &mut ImpactFx, &mut Transform, &mut FxAlpha, Option<&super::shield_sectors::Sector>)>,
    camera: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
) {
    let alpha = clock.alpha();
    let eye = camera.single().ok().map(|c| c.translation());
    for (e, mut fx, mut tf, mut a, sector) in &mut q {
        let age = age_secs(&clock, &fx);
        let ticks_age = age * TICK_HZ as f32 + fx.delay;
        if ticks_age >= fx.life || sector.is_some_and(|s| link.curr().unit(fx.unit).and_then(|u| s.fraction(u)).is_none()) {
            cmds.entity(e).try_despawn();
            continue;
        }
        let k = (ticks_age / fx.life).clamp(0.0, 1.0);
        let secs = age.max(0.0);
        let at = fx.origin + fx.vel * secs;
        let r = fx.radius;
        match fx.kind {
            ImpactKind::Shield => {
                let centre = link.interpolate(fx.unit, alpha).map(|(p, _)| to_bevy(p)).or_else(|| seen.0.get(&fx.unit).map(|s| s.pos)).unwrap_or(fx.origin);
                let (centre, rot, scale, _) = shield_frame(&fx, centre, seen.0.get(&fx.unit).and_then(|s| s.shield_hull));
                *tf = Transform { translation: centre, rotation: rot, scale };
                // The glow's share of its strength: down from 1 as the hit fades.
                let (_, _, _, glow) = shield::hit_now(fx.strength, secs, fx.held);
                a.0 = glow / fx.strength;
            }
            ImpactKind::Spark => {
                // Not yet started: nothing to draw.
                match spark_at(fx.origin, fx.dir, fx.vel.length(), age, (fx.life - fx.delay) / TICK_HZ as f32) {
                    Some((tail, head, kh)) => {
                        *tf = quad::ribbon(eye, tail, head, SPARK_HALF_WIDTH, SPARK_HALF_WIDTH);
                        fx.look.col = heat_colour(kh);
                        fx.look.len = (head - tail).length() / SPARK_HALF_WIDTH;
                        a.0 = kh;
                    }
                    None => {
                        *tf = Transform::from_translation(fx.origin).with_scale(Vec3::ZERO);
                        a.0 = 0.0;
                    }
                }
            }
            ImpactKind::Fire => {
                let rf = fire::full_radius(r);
                let life = fx.life / TICK_HZ as f32;
                let rn = fire::radius_now(rf, (secs / life).min(1.0));
                *tf = Transform::from_translation(at).with_scale(Vec3::splat(fire::cover_radius(rf, rn, secs)));
                a.0 = 1.0 - k;
            }
            ImpactKind::Ring => {
                let mx = fire::full_radius(r) * RING_REACH;
                let rr = mx * k;
                *tf = Transform::from_translation(at).with_scale(Vec3::splat((rr * 1.03).max(0.01)));
                a.0 = 1.0 - k;
            }
            ImpactKind::Debris => {
                *tf = Transform::from_translation(at).with_scale(Vec3::splat((r * 0.08).max(1.0) * (1.0 - k)));
                a.0 = 1.0 - k;
            }
            ImpactKind::Puff => {
                *tf = Transform::from_translation(at).with_scale(Vec3::splat((r * 0.1).max(1.5) * (1.0 + 2.0 * k)));
                a.0 = 0.5 * (1.0 - k);
            }
        }
    }
}

/// Mesh and material for new effects, when render assets exist.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn attach_visuals(
    mut cmds: Commands,
    meshes: Option<ResMut<Assets<Mesh>>>,
    std_mats: Option<ResMut<Assets<StandardMaterial>>>,
    shield_mats: Option<ResMut<Assets<ShieldMaterial>>>,
    fire_mats: Option<ResMut<Assets<FireMaterial>>>,
    quad_mats: Option<ResMut<Assets<FxQuadMaterial>>>,
    mut handles: Local<Option<(Handle<Mesh>, Handle<Mesh>)>>,
    new: Query<(Entity, &ImpactFx), Added<ImpactFx>>,
) {
    let (Some(mut meshes), Some(mut std_mats), Some(mut shield_mats), Some(mut fire_mats), Some(mut quad_mats)) = (meshes, std_mats, shield_mats, fire_mats, quad_mats) else { return };
    if new.is_empty() {
        return;
    }
    let (ball, rect) = handles.get_or_insert_with(|| (meshes.add(Sphere::new(1.0)), meshes.add(quad::rectangle()))).clone();
    for (e, fx) in &new {
        match fx.kind {
            ImpactKind::Shield => {
                cmds.entity(e).try_insert((Mesh3d(ball.clone()), MeshMaterial3d(shield_mats.add(ShieldMaterial { params: default() }))));
            }
            ImpactKind::Fire | ImpactKind::Ring => {
                cmds.entity(e).try_insert((Mesh3d(ball.clone()), MeshMaterial3d(fire_mats.add(FireMaterial { params: default() }))));
            }
            ImpactKind::Spark => {
                cmds.entity(e).try_insert((Mesh3d(rect.clone()), MeshMaterial3d(quad_mats.add(quad::material(&fx.look)))));
            }
            ImpactKind::Debris | ImpactKind::Puff => {
                let blend = if fx.kind == ImpactKind::Puff { AlphaMode::Blend } else { AlphaMode::Add };
                let material = std_mats.add(StandardMaterial { base_color: fx.colour, emissive: fx.colour.to_linear() * 3.0, unlit: true, alpha_mode: blend, ..default() });
                cmds.entity(e).try_insert((Mesh3d(ball.clone()), MeshMaterial3d(material)));
            }
        }
    }
}

/// The chunks' and the smoke's plain materials.
fn apply_alpha(mats: Option<ResMut<Assets<StandardMaterial>>>, q: Query<(&ImpactFx, &FxAlpha, &MeshMaterial3d<StandardMaterial>), Changed<FxAlpha>>) {
    let Some(mut mats) = mats else { return };
    for (fx, a, m) in &q {
        if let Some(mut mat) = mats.get_mut(&m.0) {
            mat.base_color = fx.colour.with_alpha(a.0);
            if fx.kind != ImpactKind::Puff {
                mat.emissive = fx.colour.to_linear() * (3.0 * a.0);
            }
        }
    }
}

fn apply_shields(
    clock: Res<AnimClock>,
    seen: Res<Seen>,
    link: Res<SimLink>,
    camera: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    mats: Option<ResMut<Assets<ShieldMaterial>>>,
    q: Query<(&ImpactFx, &MeshMaterial3d<ShieldMaterial>)>,
) {
    let (Some(mut mats), Ok(cam)) = (mats, camera.single()) else { return };
    let alpha = clock.alpha();
    for (fx, m) in &q {
        let centre = link.interpolate(fx.unit, alpha).map(|(p, _)| to_bevy(p)).or_else(|| seen.0.get(&fx.unit).map(|s| s.pos)).unwrap_or(fx.origin);
        let (centre, rot, scale, unit) = shield_frame(fx, centre, seen.0.get(&fx.unit).and_then(|s| s.shield_hull));
        let frame = ShieldFrame {
            eye: cam.translation(),
            clock: clock.now(),
            faction: fx.faction,
            centre,
            rot,
            scale,
            unit,
            seed: fx.seed.x,
            now: shield::hit_now(fx.strength, age_secs(&clock, fx), fx.held),
            brightness: 1.0,
        };
        let params = frame.params();
        if mats.get(&m.0).is_some_and(|x| x.params != params)
            && let Some(mut x) = mats.get_mut(&m.0)
        {
            x.params = params;
        }
    }
}

fn apply_fire(
    clock: Res<AnimClock>,
    camera: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    mats: Option<ResMut<Assets<FireMaterial>>>,
    q: Query<(&ImpactFx, &MeshMaterial3d<FireMaterial>)>,
) {
    let (Some(mut mats), Ok(cam)) = (mats, camera.single()) else { return };
    for (fx, m) in &q {
        let age = age_secs(&clock, fx).max(0.0);
        let life = fx.life / TICK_HZ as f32;
        let params = match fx.kind {
            ImpactKind::Fire => FireFrame { eye: cam.translation(), forward: cam.forward().as_vec3(), near: NEAR, centre: fx.origin, rf: fire::full_radius(fx.radius), age, life, seed: fx.seed }.params(),
            _ => {
                let mx = fire::full_radius(fx.radius) * RING_REACH;
                RingFrame {
                    eye: cam.translation(),
                    forward: cam.forward().as_vec3(),
                    near: NEAR,
                    centre: fx.origin,
                    up: Vec3::Y,
                    radius: mx * (age / life).min(1.0),
                    max: mx,
                    age,
                    colour: RING_COLOUR,
                    seed: fx.seed.x,
                    fade: RING_FADE,
                }
                .params()
            }
        };
        if mats.get(&m.0).is_some_and(|x| x.params != params)
            && let Some(mut x) = mats.get_mut(&m.0)
        {
            x.params = params;
        }
    }
}

fn apply_quads(clock: Res<AnimClock>, mats: Option<ResMut<Assets<FxQuadMaterial>>>, q: Query<(&ImpactFx, &FxAlpha, &MeshMaterial3d<FxQuadMaterial>)>) {
    let Some(mut mats) = mats else { return };
    let t = quad::shader_clock(clock.now());
    for (fx, a, m) in &q {
        // Refit's spark: bright with its heat, more than linearly.
        quad::drive(&mut mats, &m.0, &fx.look, SPARK_BRIGHT * a.0 * (0.5 + 0.5 * a.0), t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_default_shield_padding_adds_half_a_unit_to_the_longest_axis() {
        let hull = ShieldHull { centre: Vec3::X, axes: Vec3::new(10.0, 5.0, 20.0) };
        assert_eq!(hull.placed(2.0, None, false), ShieldHull { centre: Vec3::X * 2.0, axes: Vec3::new(20.0, 10.0, 40.0) });
        assert!((hull.placed(2.0, None, true).axes.z - 40.5).abs() < 0.0001);
        assert_eq!(hull.placed(2.0, Some(1.0), false), hull.placed(2.0, Some(1.0), true));
    }

    /// #1981: a unit's sparks are sized by its bounding sphere, the padded shield ellipsoid's largest semi-axis, in the
    /// Armada II family (and Native); Armada I keeps the selection radius. Invented values.
    #[test]
    fn sparks_are_sized_by_the_padded_shield_radius() {
        use super::super::stock_flares::{SPARK_SIZE_FACTOR, spark_half, spark_radius};
        use sta_content::Profile;
        let hull = ShieldHull { centre: Vec3::ZERO, axes: Vec3::new(30.0, 10.0, 50.0) };
        let (bare, padded) = (hull.placed(1.0, Some(0.0), true), hull.placed(1.0, Some(10.0), true));
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            assert_eq!(spark_radius(profile, Some(bare), 99.0), 50.0, "{profile:?}");
            let grown = spark_half(spark_radius(profile, Some(padded), 99.0)) - spark_half(spark_radius(profile, Some(bare), 99.0));
            assert!((grown - 10.0 * SPARK_SIZE_FACTOR).abs() < 1e-4, "{profile:?}: {grown}");
        }
        assert_eq!(spark_radius(Profile::Sta1Classic, Some(padded), 99.0), 99.0);
        assert_eq!(spark_radius(Profile::Sta2Classic, None, 99.0), 99.0);
        // A small unit's hull-hit spark keeps the floor.
        assert_eq!(spark_half(spark_radius(Profile::Sta2Classic, Some(ShieldHull { centre: Vec3::ZERO, axes: Vec3::ONE }), 99.0)), super::super::stock_flares::SPARK_MIN_HALF);
    }

    /// #1783: the impact explosion follows the target's shields after the hit, not the hit's shield damage: the hit
    /// that empties them takes the hull explosion, a hit that passes raised shields the shield one. Invented values.
    #[test]
    fn the_impact_explosion_follows_the_shields_left_after_the_hit() {
        use sta_sim::Fixed;
        let mut gun = sta_content::WeaponDef::new("w", "photontorpedo", WeaponKind::Projectile);
        (gun.hull_impact, gun.shield_impact) = (Some("hullboom".into()), Some("shieldboom".into()));
        let mut u = sta_sim::world::Entity::new(sta_sim::world::EntityKind::Craft, ContentKey::NONE, sta_sim::PlayerId(1), sta_sim::Vec3::ZERO,
            (Fixed::ZERO, Fixed::ONE), sta_content::MoveStats::default()).view();
        u.shields = [[Fixed::from_int(5), Fixed::from_int(50)], [Fixed::ZERO, Fixed::from_int(50)], [Fixed::from_int(5), Fixed::from_int(50)], [Fixed::ZERO, Fixed::from_int(50)]];
        // Shields left on the facing hit: the shield explosion, whatever the hit did to them.
        assert_eq!(gun.impact_explosion(HitShields::raised(None, Some(&u), 0)), Some("shieldboom"));
        // Before: a hit that did shield damage took the shield explosion even when it emptied them.
        assert_eq!(gun.impact_explosion(HitShields::raised(None, Some(&u), 1)), Some("hullboom"));
        assert_eq!(gun.impact_explosion(HitShields::raised(None, None, 0)), Some("hullboom"), "a unit gone with the hit");
        assert!(!HitShields::raised(None, Some(&u), 9));
    }

    /// `rootNode` puts a rumble explosion at the target's root in its frame; without it, or for another class, the
    /// explosion goes to the hit node, else the event's place (read from the hooks, static). Invented values.
    #[test]
    fn a_root_node_rumble_explosion_sits_at_the_target_root() {
        let def = |root: Option<bool>, rumble: bool| sta_content::ExplosionDef {
            name: "boom".into(), class: "rumbleexplode".into(), sound: None, model: None, length: None, shockwave: None,
            shockwave_delay: None, shockwave_minimum: None,
            rumble: rumble.then_some(sta_content::RumbleDef { root_node: root, ..sta_content::RumbleDef::default() }),
        };
        let (root, heading, node, at, dir) = (Vec3::new(1.0, 2.0, 3.0), Vec3::X, Some(Vec3::new(9.0, 0.0, 0.0)), Vec3::splat(5.0), Vec3::Z);
        assert_eq!(impact_place(&def(Some(true), true), root, heading, node, at, dir), (root, heading));
        assert_eq!(impact_place(&def(Some(false), true), root, heading, node, at, dir), (node.unwrap(), dir));
        assert_eq!(impact_place(&def(None, true), root, heading, None, at, dir), (at, dir), "absent: the hit, no node: the event's place");
        assert_eq!(impact_place(&def(None, false), root, heading, node, at, dir), (node.unwrap(), dir), "no rumble keys (another profile)");
        // The hooks attach a rumble explosion to the struck unit: at its root with `rootNode`, else at the spot in its
        // frame; any other explosion stays put. Before: every one stayed put.
        let frame = Transform::from_translation(root).with_rotation(Quat::from_rotation_y(1.0));
        let spot = Vec3::new(4.0, 2.0, 3.0);
        let id = EntityId(7);
        assert_eq!(impact_follow(&def(Some(true), true), id, Some(&frame), spot).map(|f| f.local), Some(Vec3::ZERO));
        let follow = impact_follow(&def(None, true), id, Some(&frame), spot).unwrap();
        assert!(super::super::stock_explosions::followed_at(&follow, &frame).distance(spot) < 1e-4);
        let moved = Transform::from_translation(root + Vec3::X * 10.0).with_rotation(frame.rotation);
        assert!(super::super::stock_explosions::followed_at(&follow, &moved).distance(spot + Vec3::X * 10.0) < 1e-4);
        assert_eq!(impact_follow(&def(None, false), id, Some(&frame), spot), None);
    }
    use crate::app::configure_sets;
    use crate::sim_link::{ContentRes, SimLinkPlugin};
    use bevy::time::TimeUpdateStrategy;
    use sta_sim::PlayerId;
    use sta_sim::command::LocalRouter;
    use sta_sim::fake::ScriptedSource;
    use std::time::Duration;

    type Row = ((ImpactKind, u32, Tick, u8), [u32; 3], [u32; 3], u32);

    fn timeline(db: &sta_content::ContentDb) -> String {
        let torp = db.key("fx_torpedo").unwrap().0;
        let hit = |at: u32, facing: u8, shield: u32, hull: u32| {
            format!("{{ at: {at}, event: {{ Hit: {{ target: 2, by: 1, weapon: {torp}, facing: {facing}, shield: {shield}, hull: {hull}, at: {{ x: 0, y: 0, z: 590 }} }} }} }},")
        };
        let ev = hit(20, 0, 30, 0) + &hit(40, 2, 30, 0) + &hit(60, 1, 10, 20) + &hit(100, 3, 0, 40) + "{ at: 80, event: { ShieldsDown: { id: 2, facing: 1 } } },";
        format!(
            "{{ units: [
                {{ id: 1, def: \"fx_cruiser\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
                {{ id: 2, def: \"fx_frigate\", owner: 1, hull: 400, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 600 }} }}, {{ at: 300, pos: {{ x: 30, y: 0, z: 600 }} }}], until: 200 }},
            ], events: [{ev}] }}"
        )
    }

    /// Frames of FX rows, and per frame the emitter levels.
    fn run() -> (Vec<Vec<Row>>, Vec<Vec<u8>>) {
        run_with(false, 0..u32::MAX)
    }

    /// `fog`: a fog grid exists (so units the client does not draw get no effects); `drawn`: the frames in which
    /// the unit 2 has an entity (the client draws it).
    fn run_with(fog: bool, drawn: std::ops::Range<u32>) -> (Vec<Vec<Row>>, Vec<Vec<u8>>) {
        let db = sta_content::fake::db();
        let src = ScriptedSource::from_json5(&timeline(&db), &db).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 45.0)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(ContentRes(std::sync::Arc::new(db)))
            .insert_resource(SimLink::new(Box::new(src), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_plugins(ImpactFxPlugin);
        configure_sets(&mut app);
        if fog {
            app.insert_resource(crate::render::fog::FogState { grid: crate::render::fog::FogGrid::new([-1000.0, -1000.0], [1000.0, 1000.0]), updates: 1 });
        }
        let mut root: Option<Entity> = None;
        let (mut frames, mut smoke) = (Vec::new(), Vec::new());
        for f in 0..900 {
            if drawn.contains(&f) && root.is_none() && app.world().resource::<SimLink>().curr().unit(EntityId(2)).is_some() {
                let e = app.world_mut().spawn((SimEntity(EntityId(2)), HullShare(1.0))).id();
                app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(2), e);
                root = Some(e);
            }
            if !drawn.contains(&f)
                && let Some(r) = root.take()
            {
                app.world_mut().entity_mut(r).despawn();
                app.world_mut().resource_mut::<SimEntities>().0.remove(&EntityId(2));
            }
            // Stand-in for the unit view: share falls with time, root goes with the unit.
            if let Some(root) = root.filter(|r| app.world().get_entity(*r).is_ok()) {
                if app.world().resource::<SimLink>().curr().unit(EntityId(2)).is_none() && f > 10 {
                    app.world_mut().entity_mut(root).despawn();
                } else {
                    let share = match f {
                        0..=80 => 1.0,
                        81..=120 => 0.4,
                        121..=150 => 0.2,
                        151..=170 => 0.4,
                        171..=180 => 0.8,
                        _ => 0.2,
                    };
                    app.world_mut().entity_mut(root).insert(HullShare(share));
                }
            }
            app.update();
            let mut q = app.world_mut().query::<(&ImpactFx, &Transform, &FxAlpha)>();
            let mut rows: Vec<Row> = q
                .iter(app.world())
                .map(|(f, t, a)| {
                    let b = |v: Vec3| v.to_array().map(f32::to_bits);
                    ((f.kind, f.unit.0, f.fired, f.idx), b(t.translation), b(t.scale), a.0.to_bits())
                })
                .collect();
            rows.sort_by_key(|r| r.0);
            frames.push(rows);
            let mut e = app.world_mut().query::<&SmokeEmitter>();
            smoke.push(e.iter(app.world()).map(|s| s.level).collect());
        }
        (frames, smoke)
    }

    #[test]
    fn impact_timeline_is_identical_across_runs_and_cleans_up() {
        let ((a, sa), (b, sb)) = (run(), run());
        assert_eq!(a, b);
        assert_eq!(sa, sb);
        let count = |k: ImpactKind| a.iter().flatten().filter(|r| r.0.0 == k).map(|r| (r.0.2, r.0.3)).collect::<std::collections::BTreeSet<_>>().len();
        // Shield hits at 20, 40, 60 plus the shields-down pulse; sparks from the two hull hits.
        assert_eq!(count(ImpactKind::Shield), 4);
        assert_eq!(count(ImpactKind::Spark), 2 * HIT_SPARKS as usize + BLAST_SPARKS as usize);
        assert_eq!(count(ImpactKind::Fire), 1);
        assert_eq!(count(ImpactKind::Ring), 1);
        assert_eq!(count(ImpactKind::Debris), DEBRIS as usize);
        assert!(count(ImpactKind::Puff) > 5);
        // A shield shell fades monotonically.
        let first = a.iter().flatten().find(|r| r.0.0 == ImpactKind::Shield).map(|r| r.0).unwrap();
        let alphas: Vec<f32> = a.iter().flatten().filter(|r| r.0 == first).map(|r| f32::from_bits(r.3)).collect();
        assert!(alphas.len() > 5 && alphas.windows(2).all(|w| w[1] <= w[0]));
        // Smoke: none, light, heavy, light, none, then heavy until the unit dies, then gone.
        let mut levels: Vec<u8> = sa.iter().map(|v| v.first().copied().unwrap_or(0)).collect();
        levels.dedup();
        assert_eq!(levels, vec![0, 1, 2, 1, 0, 2, 0]);
        // Everything drains after the destruction.
        assert!(a.last().unwrap().is_empty(), "FX left: {:?}", a.last());
        assert!(sa.last().unwrap().is_empty());
    }

    fn kinds(frames: &[Vec<Row>]) -> std::collections::BTreeMap<String, usize> {
        let mut out = std::collections::BTreeMap::new();
        let mut seen = std::collections::BTreeSet::new();
        for r in frames.iter().flatten() {
            if seen.insert(r.0) {
                *out.entry(format!("{:?}", r.0.0)).or_insert(0) += 1;
            }
        }
        out
    }

    /// #1145 (H1): with a fog grid, hits and shields-down on a unit the client does not draw spawn no effect (no
    /// shield shell, no sparks); drawn they do, and without a grid everything is as before.
    #[test]
    fn hits_on_a_unit_the_client_does_not_draw_spawn_no_effects() {
        let (drawn, _) = run_with(true, 0..u32::MAX);
        let (hidden, _) = run_with(true, 0..0);
        let (no_grid, _) = run_with(false, 0..0);
        let (k_drawn, k_hidden, k_no_grid) = (kinds(&drawn), kinds(&hidden), kinds(&no_grid));
        assert_eq!(k_drawn.get("Shield"), Some(&4), "{k_drawn:?}");
        assert!(k_drawn.get("Spark").is_some_and(|n| *n > 0));
        assert!(k_hidden.is_empty(), "nothing for a unit the client does not draw: {k_hidden:?}");
        assert_eq!(k_no_grid.get("Shield"), Some(&4), "without a grid every unit counts as drawn: {k_no_grid:?}");
    }

    /// #1145 (H2): a unit that leaves sight and then dies explodes nowhere (it has no record of a place); a unit
    /// that dies drawn explodes where it was.
    #[test]
    fn a_unit_that_dies_out_of_sight_does_not_explode_at_its_last_drawn_place() {
        let (drawn, _) = run_with(true, 0..u32::MAX);
        assert_eq!(kinds(&drawn).get("Fire"), Some(&1), "dies drawn: one fireball");
        // Drawn for the first 150 frames, out of sight before it dies (at tick 200).
        let (left, _) = run_with(true, 0..150);
        let k = kinds(&left);
        assert_eq!(k.get("Fire"), None, "no fireball at a stale place: {k:?}");
        assert_eq!(k.get("Ring"), None);
        assert_eq!(k.get("Debris"), None);
    }
}
