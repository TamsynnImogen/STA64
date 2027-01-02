//! The Stock look's weapon shots (#1041): a beam is a textured ribbon with its grow, full
//! and retract timeline, a pulse a textured streak, a torpedo-like shot an animated
//! camera-facing sprite. The Remaster look (`RenderProfile::Refit`) draws the recipe quads
//! of `weapons.rs`, unchanged.
//!
//! The rules and their grades (read from data: a key's presence; read from the executable,
//! static: what a key does; measured: on the original in a bench session):
//!
//! - **Which classes.** By ordnance class label: `phaser` and `warpcoreoverload` (Engine Overload, one beam per
//!   target from its hits, `a1.rs`) are ribbons, `pphaser` a streak,
//!   `photontorpedo`, `polerontorpedo`, `shieldremovingtorpedo`, `artillery`, `plasmacannon` and
//!   `chainpulsar` sprites (read from the executable, static); in the Armada II family the special-weapon ordnance
//!   the engine draws from its `Sprite` takes these paths too, each class with its own timeline, colour and ends
//!   ([`special_look`], [`class_path_in`]; #2334). Under the Fleet Operations hooks `unibeam` is drawn as
//!   `phaser`, flare included ([`drawing_class`]; read from the hooks, static), and the hooks' own torpedo class
//!   (`unitorpedo`) is drawn by [`hook_spec`]: its sprite when `Sprite` names an entry of the table, else its
//!   `shotGeometry` model at its own size facing its flight, sprite and emitter nodes included ([`pose_models`];
//!   read from the hooks, static; #2214); that sprite is drawn with its own blend, additive or not. Every other class, and a shot
//!   whose ordnance lacks the keys below or whose sprite is not an additive sprite of the
//!   table, keeps today's drawing in both looks. The switch is [`Effect::Shots`], registered as
//!   stock here and checked per class in `weapons::spawn_fx`; `Effect::Weapons` is not.
//! - **Sprite.** `Sprite` names a sprite of the whole sprite table (the includes followed); its
//!   rectangle and flipbook are the table's. The length `spriteDuration` sets is in that table already, or the
//!   sprite's own in STA64's content (`render/sprites/pace.rs`). All shots of one sprite show one flipbook frame, on the game
//!   clock, which stands while the game is paused (measured).
//! - **Material.** Unlit, texture times vertex colour, added to the frame exactly (the texture's
//!   alpha darkens nothing; measured), depth test on, depth write off (the test measured; the
//!   write off read from the executable, static), no fog, no lighting. White unless
//!   `NORMAL_WEAPON_TEAM_COLOR` is set, then the owner's team colour for phasers, pulses and
//!   photon, poleron and shield-removing torpedoes (read from the executable, static). The
//!   engine's own brightness factor is taken as 1 (INTERIM, not determined). Stock post FX
//!   draws at the stock brightness; the shots add no emphasis.
//! - **Geometry.** A ribbon's side vector is normalize((a - eye) x (b - eye)) and `Radius` is its
//!   FULL width (measured); the texture is stretched once from a to b, a tiled sprite repeats
//!   along the beam once per rectangle width (read from data and the executable, static). A
//!   pulse is the same ribbon from its head back along its path, min(`Length`, distance flown)
//!   long, its texture starting at the head (measured). A sprite is a screen-aligned square of
//!   half size `Radius`, never rotated (measured).
//! - **Beam timeline** (measured for the grow, full and retract times, no fade). Over
//!   `lifeSpan`: the end grows out of the muzzle over the first `travelTimeFraction`, the beam is
//!   full, the start retracts into the end over the last fraction. No brightness fade. The start
//!   is the firing hardpoint's node of the posed model, followed live: in the Armada II family the
//!   node the simulation fired from (`SimEvent::ShotNodes`, `sta_sim::combat::fire_node`); without
//!   the node the unit's centre (INTERIM).
//! - **Beam end**, per tick (measured): a planet's bounding sphere towards the muzzle; a craft with
//!   shields up whose ordnance does not `ignoreShield` the shield ellipsoid, found with the shield
//!   hit's own ellipsoid ([`Body::shield_frame`]); a craft otherwise the aim node the simulation chose
//!   (`SimEvent::ShotNodes`), else the node of the hit location's
//!   aim list nearest the muzzle at fire, first listed winning ties, the centre when the list names no
//!   node of the model (read from the executable, static; the lists per profile are
//!   `sta_content::target_hardpoints`: `hullTargetHardpoints` and `criticalTargetHardpoints` have no
//!   effect in stock Armada II and are ignored there on purpose). INTERIM: the original rolls the
//!   location when the shot is made and the sim's hit rolls its own when it lands, so the drawing
//!   rolls one from the shot's hash over the target's `*HitPercent` weights; the facing share of the
//!   roll is not drawn either (TODO: carry the sim's rolled location on the shot).
//! - **Early ends** (read from the executable, static): the owner gone ends a beam at once (a shot in
//!   flight flies on: the sim still delivers its hit); a
//!   target lost while `BEAM_MISS_LIFETIME` (counted from the shot) still runs moves the end to
//!   the weapon's range until it has run (INTERIM: that the end goes to full range for that time is
//!   established, along which line is not: the last aim line is taken; a target that reappears
//!   inside the time does not resume the beam); lost after that, the beam
//!   ends at once (read from the executable, static; not measured; under `beam_damage_at_end` a beam
//!   the sim loses because its target is gone or phased is drawn the same way, and stays lost; one it loses because
//!   its shooter is gone or dying, or its target is beyond twice the range, ends at once); a target further than twice the range ends it at once (this replaces an
//!   earlier reading of the factor as the square root of two; #1068). A planet blocking the path is not tested (no such information in the view).
//!   A target that is replaced hands its shots and beams to the unit that took its place (`SimEvent::Replaced`), as
//!   the sim does.
//! - **Flying shots at a shield** (Armada II family; read from the executable, static): a pulse, a bolt or a torpedo
//!   whose ordnance does not `ignoreShield` ends where its course to its aim node meets the raised shield shape
//!   ([`projectile_end`], [`rules::shots_stop_at_the_shield`]); from inside the shape it flies on to the node. A shot
//!   the sim flies itself is drawn where the sim has it. The shot that hit hands its end and its course to the impact
//!   effects ([`ShotEnds`]): its shield explosion stands there and faces along the course.
//! - **Misses** (Armada II family; read from the executable, static): a shot that missed its hit roll
//!   (`SimEvent::ShotMissed`) has no target. It is aimed one bounding radius beside the target's centre, in a random
//!   direction across the line of fire, led by the target's velocity when it has a speed; a flying shot goes straight
//!   on until its `lifeSpan` ends, a beam is drawn along that line to the weapon's range for `BEAM_MISS_LIFETIME`
//!   ([`StockShots::missed_end`], [`rules::missed_shots_fly_past`]; what is STA64's own there is said at the function).
//! - **Sim timing.** The sim applies a beam's damage on the fire tick (issue #1068); the original
//!   applies it at the end of `lifeSpan`. The beam is drawn for the data's `lifeSpan` from the
//!   fire event, whatever the sim's timing; a target the shot killed on the fire tick is held at
//!   its last place for the beam's life (INTERIM).
//! - **Flares** are `stock_flares.rs`: under the Stock look a beam weapon whose ordnance carries
//!   `flareSprite` gets its muzzle flare and a beam on the phaser's timeline that lands on a hull its impact flare;
//!   STA64's own muzzle flash stays only for point-defence shots without a stock drawing (Armada I; INTERIM), and
//!   a weapon whose class has no muzzle flare gets none ([`has_muzzle_flare`]).
//! - **Lights.** An ordnance that sets `lightColor` carries a point light at the shot's place while the shot is
//!   drawn: a sprite's centre, a pulse's head, a beam's start (the ordnance's own place, the firing hardpoint; read
//!   from the executable, static, in every game). [`collect_lights`] hands them to the Stock hulls' point lights
//!   (`render/stock/nebula_light.rs`, which has the falloff rule). `special_lights.rs` lights the ordnance not drawn here.

use std::collections::{BTreeMap, BTreeSet};

use bevy::asset::{AssetPath, RenderAssetUsages, embedded_asset};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, Face, PrimitiveTopology, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use sta_assets::a2fmt::spr::{Animation, Sprite, SpriteTable};
use sta_assets::spr_anim::{self, SpriteBlend};
use sta_sim::command::Target;
use sta_sim::{ContentKey, EntityId, SimEvent, TICK_HZ, Tick};

use super::stock_flares::{self, Anchor, Flare, FlareKind, FlareSpec, NodeParticles};
use super::stock_shield_hits::{self, BeamFractions, CapOrigin, CapRequest, ShieldCapQueue};
use super::weapons::{point, shifted};
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::profile::{Effect, ProfileEffects};
use crate::render::sprites::SpriteTables;
use crate::render::sprites::facing;
use crate::render::sprites::pace::own_shot_length;
use crate::render::units::to_bevy;
use crate::sim_link::{ContentRes, SimLink, SimMsg};

mod geometry;
mod rules;
mod shield_beams;
mod spawn;
mod spec;

pub use geometry::*;
pub use shield_beams::*;
pub use spawn::*;
pub use spec::*;

// ---------------------------------------------------------------------------------------------
// Sprites and flipbooks
// ---------------------------------------------------------------------------------------------

/// A shot sprite resolved against the table: the texture, the rectangle and the flipbook channels,
/// the first one's length replaced by the ordnance's `spriteDuration` in the games where that is the shots' own
/// ([`own_shot_length`]; in the others the table already has it).
#[derive(Debug, Clone)]
pub struct ShotSprite {
    pub texture: String,
    rect: [f32; 4],
    anims: Vec<Animation>,
    /// The sprite repeats along a beam, once per rectangle width.
    pub tile_u: bool,
    /// The rectangle's width in the table's texel space (the length of one repeat, which shows the whole page
    /// from the rectangle's left edge).
    pub rect_width: f32,
    /// How the sprite's material blends. Only a shot that draws with its own blend ([`StockShot::own_blend`]) uses
    /// it; every other drawing of the sprite adds.
    pub blend: SpriteBlend,
}

impl ShotSprite {
    /// `name` in `table`; `duration` replaces the first animation's length (0 or `None`: as the table has it).
    pub fn resolve(table: &SpriteTable, name: &str, duration: Option<f32>) -> Option<ShotSprite> {
        let sprite: &Sprite = table.sprite(name)?;
        let rect = sprite.uv_rect().unwrap_or_else(|| {
            let rw = sprite.reference[0].unwrap_or(256.0).max(1.0);
            let rh = sprite.reference[1].unwrap_or(rw).max(1.0);
            [sprite.rect[0] / rw, sprite.rect[1] / rh, sprite.rect[2] / rw, sprite.rect[3] / rh]
        });
        let mut anims: Vec<Animation> = sprite.anims.iter().filter_map(|id| table.animation(id).cloned()).collect();
        if let (Some(d), Some(first)) = (duration.filter(|d| *d > 0.0), anims.first_mut()) {
            first.length = d;
        }
        Some(ShotSprite { texture: sprite.texture.clone(), rect, anims, tile_u: sprite.tile_u, rect_width: sprite.rect[2].max(1.0), blend: spr_anim::sprite_blend(&sprite.material) })
    }

    /// The texture rectangle `[u, v, w, h]` at game time `t` seconds, flipbook offsets added.
    pub fn rect_at(&self, t: f32) -> [f32; 4] {
        let mut off = [0.0f32; 2];
        for a in &self.anims {
            let o = spr_anim::offset_of(spr_anim::value(a, t, spr_anim::LOOP));
            off[0] += o[0];
            off[1] += o[1];
        }
        [self.rect[0] + off[0], self.rect[1] + off[1], self.rect[2], self.rect[3]]
    }
}

/// Every shot sprite of the content, resolved, by lower-case name.
#[derive(Resource, Default)]
pub struct ShotSprites {
    map: BTreeMap<String, ShotSprite>,
    flashes: BTreeMap<ContentKey, sta_content::weapon::MuzzleFlash>,
    stamp: (usize, usize),
}

impl ShotSprites {
    pub fn build(table: &SpriteTable, db: &sta_content::ContentDb) -> ShotSprites {
        let mut map = BTreeMap::new();
        // Resolve once per mount, including sprites referenced only by the extension.
        let mut flashes = BTreeMap::new();
        if db.rules().a2fo_muzzle_flashes() {
            for weapon in db.weapons() {
                if let Some(flash) = sta_content::weapon::MuzzleFlash::read(&weapon.raw) {
                    flashes.insert(weapon.key, flash);
                }
            }
        }
        // The shots' sprites, their muzzle flares', the impact flare's (the fixed one and the hooks' `explosionSprite`), the hull and repair sparks' and the transporters' (Armada I's
        // fixed one, the Armada II family's default and each race's own).
        let names = db
            .weapons()
            .flat_map(|w| [w.look.sprite.as_deref(), w.look.flare.as_ref().map(|f| f.sprite.as_str()), w.look.impact_sprite.as_deref()])
            .flatten()
            .chain(flashes.values().map(|f| f.sprite.as_str()))
            .chain(std::iter::once(stock_flares::IMPACT_SPRITE))
            .chain(stock_flares::SPARK_FAMILY)
            .chain(std::iter::once(super::repair_sparks::REPAIR_SPARK_SPRITE))
            .chain([super::stock_transport::SPRITE, sta_content::race::DEFAULT_TRANSPORT_SPRITE])
            .chain(db.rules().transport_sprites())
            // The chant glow's: whatever sprite its node names.
            .chain(table.sprite_node(super::stock_transport::CHANT_NODE).map(|n| n.sprite.as_str()))
            // The build sparks' (the class default and each object's own `weldingSpriteName`).
            .chain(std::iter::once(super::stock_weld_sparks::DEFAULT_SPRITE))
            .chain(db.units().filter_map(|u| u.raw.str("weldingSpriteName")));
        for name in names {
            let name = name.trim();
            let key = name.to_ascii_lowercase();
            if map.contains_key(&key) {
                continue;
            }
            if let Some(s) = ShotSprite::resolve(table, name, own_shot_length(db, name)) {
                map.insert(key, s);
            }
        }
        flashes.retain(|_, flash| map.contains_key(&flash.sprite));
        ShotSprites { map, flashes, stamp: (0, 0) }
    }

    pub(super) fn flash(&self, key: ContentKey) -> Option<&sta_content::weapon::MuzzleFlash> {
        self.flashes.get(&key)
    }

    pub fn get(&self, name: &str) -> Option<&ShotSprite> {
        self.map.get(&name.to_ascii_lowercase())
    }

    /// [`Self::get`] for a name already in lower case (no allocation).
    fn get_lower(&self, name: &str) -> Option<&ShotSprite> {
        self.map.get(name)
    }
}

// ---------------------------------------------------------------------------------------------
// The shot
// ---------------------------------------------------------------------------------------------

/// What a stock shot draws this frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Geom {
    #[default]
    None,
    /// A ribbon or streak from `a` (the texture's start) to `b`.
    Segment { a: Vec3, b: Vec3 },
    /// A sprite centred on `c`.
    Billboard { c: Vec3 },
    /// A model at `c` flying along `dir`.
    Model { c: Vec3, dir: Vec3 },
}

/// How an unbound [`ShotPath::Model`] shot moves during its life.
#[derive(Debug, Clone, Copy, PartialEq)]
enum ModelFlight {
    /// Lerps from `muzzle` to `to` over `life` (every model shot that is neither the micro drain nor the transwarp drive).
    TargetLerp,
    /// At `at` (drawn at `age` ticks), facing `dir` (`micro`): while it holds its target it turns to the target's aim
    /// point led by the target's velocity (from the aim point's last place, `last_to`) and moves `per_tick` units/tick
    /// along its front, and stops on the aim point once within a step of it; once `lost`, it flies straight on along
    /// `dir`. Until `life` (`lifeSpan`) or `Hit`.
    Seek { at: Vec3, dir: Vec3, age: f32, last_to: Option<Vec3>, lost: bool },
    /// Fixed at `at`, facing `dir`, for `life` (`lifeSpan`) (`transwarpdrive`).
    Fixed { at: Vec3, dir: Vec3 },
    /// At `at` (drawn at `age` ticks), facing `dir`, its last step toward the target's aim point at `per_tick` units/tick
    /// (`klingoncommandoteam`), until `life` (`lifeSpan`) or `Hit`.
    Homing { at: Vec3, dir: Vec3, age: f32 },
}

impl ModelFlight {
    /// A micro drain ([`ModelFlight::Seek`]) moved on to `age` ticks at `per_tick` units/tick, toward `to` while it holds
    /// its target (`None`: lost, for good).
    fn sought(self, to: Option<Vec3>, per_tick: f32, age: f32) -> ModelFlight {
        let ModelFlight::Seek { at, dir, age: was, last_to, lost } = self else { return self };
        let elapsed = (age - was).max(0.0);
        let age = age.max(was);
        match to.filter(|_| !lost) {
            None => ModelFlight::Seek { at: at + dir * (per_tick * elapsed), dir, age, last_to: None, lost: true },
            Some(to) if to.distance(at) < per_tick => ModelFlight::Seek { at: to, dir, age, last_to: Some(to), lost: false },
            Some(to) => {
                let velocity = match last_to {
                    Some(last) if elapsed > 0.0 => (to - last) / elapsed,
                    _ => Vec3::ZERO,
                };
                let dir = lead_direction(at, to, velocity, per_tick).unwrap_or(dir);
                ModelFlight::Seek { at: at + dir * (per_tick * elapsed), dir, age, last_to: Some(to), lost: false }
            }
        }
    }

    /// A homing shot moved on to `age` ticks toward `to` at `per_tick` units/tick: it steps straight at `to` and stops
    /// on it, its front along its step (kept while it does not move).
    fn homed(self, to: Vec3, per_tick: f32, age: f32) -> ModelFlight {
        let ModelFlight::Homing { at, dir, age: was } = self else { return self };
        let step = per_tick * (age - was).max(0.0);
        let delta = to - at;
        let length = delta.length();
        let dir = if length > 1e-4 { delta / length } else { dir };
        let at = if length <= step { to } else { at + dir * step };
        ModelFlight::Homing { at, dir, age: age.max(was) }
    }
}

/// The engine's lead for a shot at `at` flying `speed` units a tick at `to`, which moves `velocity` units a tick: the
/// course to `to` turned by the part of the velocity across it, as the sim's (read from the executable, static); `None`
/// on the point itself.
fn lead_direction(at: Vec3, to: Vec3, velocity: Vec3, speed: f32) -> Option<Vec3> {
    let course = (to - at).try_normalize()?;
    // The engine aims straight at a shot slower than a thousandth of a unit a second.
    if speed * (TICK_HZ as f32) < 0.001 {
        return Some(course);
    }
    let across = (velocity - course * course.dot(velocity)) / speed;
    let share = across.length_squared();
    // Across the course at nearly the shot's speed the engine's lead degenerates; the sim takes the course plus the
    // velocity (read from the executable, static).
    if share >= 0.99 {
        return (to - at + velocity).try_normalize().or(Some(course));
    }
    Some(course * (1.0 - share).sqrt() + across)
}

/// Whether a micro drain of `shooter` still holds `target` in `view`: present, not phase cloaked, and not hidden in a
/// hiding nebula while its live shooter is not (read from the executable, static; the sim's rule).
fn micro_holds_target(view: &sta_sim::WorldView, db: Option<&sta_content::ContentDb>, shooter: EntityId, target: EntityId) -> bool {
    let Some(t) = view.unit(target) else { return false };
    let phased = view.cloak_of(target).is_some_and(|row| row.phase == sta_sim::view::CloakPhase::Cloaked)
        && db.and_then(|db| Some((db, db.unit(t.def)?))).is_some_and(|(db, def)| sta_sim::specials::cloak_def(db, def).is_some_and(|c| c.phased));
    let tests = &view.target_tests;
    let hidden = tests.in_hiding_nebula(target) && !tests.in_hiding_nebula(shooter)
        && view.unit(shooter).is_some_and(|u| !u.flags.contains(sta_sim::view::UnitFlags::DYING));
    !phased && !hidden
}

/// One shot drawn the Stock way. Tests key on `(shooter, weapon, fired)`, never on the Bevy `Entity`.
#[derive(Component, Debug, Clone)]
pub struct StockShot {
    pub path: ShotPath,
    pub shooter: EntityId,
    pub weapon: ContentKey,
    pub target: Target,
    pub fired: Tick,
    /// Ticks it is drawn.
    pub life: f32,
    pub sprite: String,
    /// `Radius`.
    pub radius: f32,
    pub length: f32,
    /// Linear RGB the texture is multiplied with.
    pub colour: Vec3,
    /// The sprite is drawn with its own material's blend ([`ShotSprite::blend`]), not always added: the hooks'
    /// torpedo ([`hook_spec`]).
    pub own_blend: bool,
    /// The ordnance's point light (`lightColor`), if it has one.
    pub light: Option<sta_content::ShotLight>,
    /// A beam's start this frame (its ordnance's place: the light hangs there).
    origin: Vec3,
    travel: f32,
    range: f32,
    ignore_shield: bool,
    /// A flying shot ends where its course meets its target's raised shield ([`rules::shots_stop_at_the_shield`], and
    /// its ordnance does not set `ignoreShield`).
    stops_at_shield: bool,
    /// The shot missed its hit roll (`SimEvent::ShotMissed`) and is drawn past its target, at a point: a beam for
    /// the header's miss time only.
    missed: bool,
    /// The course a flying shot was last drawn on (its impact explosion faces along it).
    course: Vec3,
    /// The weapon's `beneficial` flag (a beam that helps its target draws no hull impact where no shield is up).
    beneficial: bool,
    /// `BEAM_MISS_LIFETIME` in ticks (`ShotCfg::miss_lifetime`).
    miss: Option<f32>,
    /// The firing hardpoint's node, and the target hardpoint chosen at fire, as entities of the posed
    /// models (found once, at fire; none where the model lacks the node).
    node: Option<Entity>,
    native_mount: Option<u8>,
    target_node: Option<Entity>,
    a1_attachment: Option<(sta_sim::view::BeamAttachment, Tick)>,
    /// Where it left, and the speed per tick (projectiles).
    muzzle: Vec3,
    per_tick: f32,
    /// The target's last place (projectiles) and body (beams), and the beam's last end.
    to: Vec3,
    last_body: Option<Body>,
    last_end: Vec3,
    /// Where the beam would end on the shield ellipsoid whatever the view shows (the shield cap's pole follows it).
    shield_end: Vec3,
    /// The target was already gone from the view when the shot was fired (the shot killed it).
    pinned: bool,
    /// The shooter was one the client did not draw at the fire (#1145), for the games that ask then
    /// ([`StockShots::shot_in_sight`]).
    hidden_shooter: bool,
    /// The muzzle flare this shot raises on its first frame (a beam of a class with one).
    muzzle_flare: Option<FlareSpec>,
    /// The impact flare's sprite and size, until the beam has reached its target (once per beam).
    impact_flare: Option<FlareSpec>,
    /// A beam has reached its target (once per beam): its flare or its shield cap was raised then.
    arrived: bool,
    /// A beam whose ordnance has a Fleet Operations `explosionHit` still to raise (once per beam).
    hook_explosion: bool,
    /// A projectile whose sim flies it by its own flight (`ordnance_flight`, #1068): it is drawn where the view's
    /// shot row says, not along the line to its target. `bound` is the row's shot number once it is found.
    flown: bool,
    bound: Option<u32>,
    /// A flown shot's drawing: how far it was from its target when found, how far along it is (0 to 1), where it left
    /// the hardpoint from the sim's own place, and where the aim point lies from the target's centre.
    start_distance: f32,
    progress: f32,
    muzzle_offset: Vec3,
    aim_offset: Vec3,
    /// A flown shot the view never showed a row for (a view without rows): drawn as without the switch.
    unbound_fallback: bool,
    /// A flown shot's end height: the target's aim point (the sim keeps a shot at its shooter's height).
    end_height: Option<f32>,
    /// The sim lost this beam mid-life (latched: a target that comes back does not resume it).
    sim_lost: bool,
    /// What a special ribbon's colour follows ([`ShotColour`]).
    colour_from: ShotColour,
    /// The beam ends where its target was at fire ([`SpecialLook::fixed_end`]).
    fixed_end: bool,
    /// The beam ends on the target's shield shape ([`SpecialLook::shield_beam`]).
    shield_beam: Option<ShieldBeam>,
    /// Its standing shield effects were decided (once per beam, on its first frame).
    standing_raised: bool,
    /// The special slot of a sustained special beam: the beam ends the moment that special stops.
    sustained_slot: Option<u8>,
    /// How a [`ShotPath::Model`] shot moves when it is not bound to a sim shot row.
    model_flight: ModelFlight,
    pub geom: Geom,
}

impl StockShot {
    /// Where the shot's point light is this frame, and the light: the ordnance's place while the shot is drawn (a
    /// sprite's centre, a pulse's head, a beam's start). `None` without `lightColor` or while nothing is drawn.
    pub fn light_at(&self) -> Option<(Vec3, &sta_content::ShotLight)> {
        let light = self.light.as_ref()?;
        let at = match self.geom {
            Geom::None => return None,
            Geom::Billboard { c } | Geom::Model { c, .. } => c,
            Geom::Segment { .. } if self.path == ShotPath::Ribbon => self.origin,
            Geom::Segment { a, .. } => a,
        };
        Some((at, light))
    }

    /// The light this ribbon leaves at its hardpoint when it has stood its time and its special runs on
    /// ([`SpecialLook::light_stays`]).
    fn light_that_stays(&self, db: &sta_content::ContentDb) -> Option<super::special_lights::RestingLight> {
        let (light, slot) = (self.light.clone()?, self.sustained_slot?);
        let def = db.weapon(self.weapon)?;
        special_look(db.profile(), drawing_class(def)).filter(|look| look.light_stays)?;
        Some(super::special_lights::RestingLight {
            light,
            shooter: self.shooter,
            hidden_shooter: self.hidden_shooter,
            at: self.origin,
            mount: Some(super::special_lights::Mount { node: self.node, native: self.native_mount }),
            slot: Some(slot),
            ends: None,
        })
    }

    /// A shot's direction of flight, from its muzzle to the target's last place (projectiles).
    pub(super) fn flight_dir(&self) -> Vec3 {
        (self.to - self.muzzle).normalize_or(Vec3::Z)
    }

    /// Where a beam ends now (its last end while the target is live).
    pub(super) fn beam_end_now(&self) -> Vec3 {
        self.shield_end
    }

    /// Where a projectile at `body` is aimed: the hull node chosen for the shot (the centre where the model has none,
    /// a planet's sphere point towards the muzzle), whatever the shields do, so the flight never changes line (read
    /// from the executable, static: the shot is aimed at the node). The hull-hit spark is drawn at this point.
    pub(super) fn aim(&self, body: &Body) -> Vec3 {
        beam_end(self.muzzle, body, true)
    }

    /// Where a projectile drawn along the straight line from its muzzle ends at `body`: at [`Self::aim`], or sooner
    /// where that line meets the raised shield ([`projectile_end`]; Armada II family, read from the executable,
    /// static: the flying ordnance classes test the shield ellipsoid on their way and land the hit there). A shot the
    /// sim flies by its own flight is drawn where the sim has it, and the sim ends it on the shield itself.
    pub(super) fn end(&self, body: &Body) -> Vec3 {
        projectile_end(self.muzzle, body, self.stops_at_shield)
    }

    /// Whether the shot is drawn along the straight line from its muzzle to its end: not one the sim flies by its own
    /// flight and the view shows, and not a model shot with a flight of its own.
    pub(super) fn straight(&self) -> bool {
        self.bound.is_none() && matches!(self.model_flight, ModelFlight::TargetLerp)
    }

    /// Whether the shot ends where it is drawn to: one on a straight line, and a commando team, which flies at its end
    /// each step.
    fn ends_as_drawn(&self) -> bool {
        self.straight() || self.bound.is_none() && matches!(self.model_flight, ModelFlight::Homing { .. })
    }

    /// Where a beam ends on the hull of its target whatever the shields show: the chosen hardpoint, the centre where
    /// the model has none, a planet's sphere towards the muzzle. `None` before the target has been seen.
    pub(super) fn hull_end(&self) -> Option<Vec3> {
        self.last_body.as_ref().map(|b| beam_end(self.muzzle, b, true))
    }
}

/// A flying shot that hit this frame, as it was drawn: `(shooter, weapon, target)`, where its drawing ended (`None`
/// for a shot drawn where the sim flew it: the hit event's own place is its end) and the course it was last drawn on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShotEnd {
    pub by: EntityId,
    pub weapon: ContentKey,
    pub target: EntityId,
    pub at: Option<Vec3>,
    pub course: Vec3,
}

/// This frame's [`ShotEnd`]s. Written by [`update_shots`], read by `impacts::spawn_impacts` (which runs after it):
/// a shot's shield explosion stands where the shot ended and faces along its course. Emptied at the start of every
/// `update_shots`.
#[derive(Resource, Default, Debug)]
pub struct ShotEnds(pub Vec<ShotEnd>);

impl ShotEnds {
    /// The shot of `by` with `weapon` that hit `target` this frame, if the Stock look drew it.
    pub fn of(&self, by: EntityId, weapon: ContentKey, target: EntityId) -> Option<ShotEnd> {
        self.0.iter().find(|end| end.by == by && end.weapon == weapon && end.target == target).copied()
    }
}

/// Ticks of slack between the sim's view and the drawing's clock when the drawing asks whether the sim still holds
/// a beam (`beam_damage_at_end`, #1068): STA64's own, so a beam is not dropped at the first or last tick of its life.
const BEAM_VIEW_SLACK: f32 = 2.0;

/// Ticks a flown shot may wait for its row in the view before it is drawn as without the switch: STA64's own.
const SHOT_ROW_SLACK: f32 = 3.0;

/// The squared distance beyond which a beam of `range` is lost: twice the range (the sim's own factor,
/// measured, repeated; also read from the executable, static), squared.
pub(super) fn break_distance_squared(range: f32) -> f32 {
    let reach = sta_sim::combat::weapons::BEAM_BREAK_RANGE_FACTOR as f32 * range;
    reach * reach
}

fn model_rotation(link: &SimLink, id: EntityId, alpha: f32) -> Option<Quat> {
    use crate::render::units::{flight_rotation, interpolated_attitude};
    let attitude = interpolated_attitude(link, id, alpha)?;
    let (_, heading) = link.interpolate(id, alpha)?;
    Some(flight_rotation(heading, attitude))
}

fn beam_offset(local: sta_core::Vec3, link: &SimLink, id: EntityId, alpha: f32) -> Vec3 {
    if let Some(rotation) = model_rotation(link, id, alpha) {
        return rotation * to_bevy(local.to_f32());
    }
    beam_offset_at_tick(local, link.curr(), id)
}

fn beam_offset_at_tick(local: sta_core::Vec3, view: &sta_sim::WorldView, id: EntityId) -> Vec3 {
    let Some(u) = view.unit(id) else { return Vec3::ZERO };
    if let Some(attitude) = view.appearance.attitude(id) {
        let heading = [u.heading.0.to_f32(), u.heading.1.to_f32()];
        return crate::render::units::flight_rotation(heading, attitude.map(|a| a.to_f32())) * to_bevy(local.to_f32());
    }
    to_bevy(sta_sim::group::rotate_offset(local, u.heading).to_f32())
}

/// Advance every stock shot to this frame: its ends, its timeline, its end of life.
#[allow(clippy::too_many_arguments)]
pub(super) fn update_shots(
    mut cmds: Commands,
    offsets: Option<Res<crate::render::mining::VisualOffsets>>,
    mut msgs: MessageReader<SimMsg>,
    clock: Res<AnimClock>,
    link: Res<SimLink>,
    ctx: StockShots,
    mut store: ResMut<NodeParticles>,
    mut caps: ResMut<ShieldCapQueue>,
    fractions: Res<BeamFractions>,
    mut points: ResMut<super::stock_hull_hits::HullHitPoints>,
    mut ends: ResMut<ShotEnds>,
    mut q: Query<(Entity, &mut StockShot)>,
    (mut explosions, mut built): (Option<ResMut<super::stock_explosions::ExplosionQueue>>, MessageWriter<super::stock_explosions::BeamImpactBuilt>),
) {
    let alpha = clock.alpha();
    let now_ticks = clock.now() * TICK_HZ as f64;
    points.0.clear();
    ends.0.clear();
    let mut hull_hits = Vec::new();
    let mut matched: Vec<Entity> = Vec::new();
    let events: Vec<&SimEvent> = msgs.read().map(|m| &m.0).collect();
    // A replacement takes the shots and beams in flight at the unit it replaces, as the sim's do
    // (`Weapons::retarget_replacement_shots`): the drawing follows the new unit, aimed at its centre until a node of
    // its model is chosen again (it is not: INTERIM).
    for ev in &events {
        if let SimEvent::Replaced { old, new, .. } = ev {
            for (_, mut s) in &mut q {
                if s.target == Target::Entity(*old) {
                    s.target = Target::Entity(*new);
                    s.target_node = None;
                }
            }
        }
    }
    // The earliest matching shot in flight has arrived (one hit takes one shot: a shot already matched this frame is
    // not matched again).
    for ev in events {
        if let SimEvent::Hit { target, by, weapon, hull, .. } = ev {
            if hull.to_f32() > 0.0 {
                hull_hits.push((*by, *weapon, *target));
            }
            // A flown shot bound to a row is matched by its row: the shot that hit is the one whose row is gone from this
            // view (a later torpedo may arrive first, so the earliest fired is not the one). Only a shot with no row
            // (not flown, or not yet bound) is matched as before, the earliest fired.
            let same = |e: &Entity, s: &StockShot| {
                !matched.contains(e)
                    && s.path != ShotPath::Ribbon
                    && !matches!(s.model_flight, ModelFlight::Fixed { .. })
                    && s.shooter == *by
                    && s.weapon == *weapon
                    && s.target == Target::Entity(*target)
            };
            let hit = q
                .iter()
                .filter(|(e, s)| same(e, s) && s.bound.is_some_and(|id| link.real_curr().shot_row(id).is_none()))
                .min_by_key(|(_, s)| s.fired)
                .or_else(|| q.iter().filter(|(e, s)| same(e, s) && s.bound.is_none()).min_by_key(|(_, s)| s.fired))
                .map(|(e, _)| e);
            if let Some(e) = hit {
                matched.push(e);
                // A projectile that took damage past the shields struck the hull node it was aimed at (the target
                // hardpoint chosen for the shot, the centre where the model has none; read from the executable, static;
                // the choice per shot is INTERIM): the hull-hit spark is drawn there (`stock_hull_hits`).
                if let Ok((_, s)) = q.get(e) {
                    let body = ctx.body(&link, *target, alpha, &offsets, s.target_node);
                    if hull.to_f32() > 0.0
                        && let Some(body) = body.as_ref()
                    {
                        points.0.push((*by, *weapon, *target, s.aim(body)));
                    }
                    // Where the shot was drawn to end and the course it came on, for its shield explosion. The view
                    // of the hit's own tick may show the shields this hit emptied as down: the shot still ended on
                    // them, where it was last drawn to end.
                    let at = s.ends_as_drawn().then(|| match body.as_ref() {
                        Some(body) if body.shields_up => s.end(body),
                        _ => s.to,
                    });
                    ends.0.push(ShotEnd { by: *by, weapon: *weapon, target: *target, at, course: s.course });
                }
                cmds.entity(e).try_despawn();
            }
        }
    }
    // A flown shot finds its row in the view: the lowest shot number of its shooter, weapon and target that no
    // other drawn shot holds, earliest fired first (the sim numbers its shots in the order they fire).
    let mut rows_taken: BTreeSet<u32> = q.iter().filter_map(|(_, s)| s.bound).collect();
    let mut waiting: Vec<(Tick, Entity)> = q.iter().filter(|(_, s)| s.flown && s.bound.is_none() && !s.unbound_fallback).map(|(e, s)| (s.fired, e)).collect();
    waiting.sort();
    let mut found: BTreeMap<Entity, u32> = BTreeMap::new();
    for (_, e) in waiting {
        let Ok((_, s)) = q.get(e) else { continue };
        // An artillery round flies at a point; its row has no target.
        let target = match s.target {
            Target::Entity(target) => target,
            Target::Point(_) => EntityId::NONE,
            _ => continue,
        };
        if let Some(row) = link.real_curr().shot_rows.iter().find(|r| !rows_taken.contains(&r.id) && r.shooter == s.shooter && r.weapon == s.weapon && r.target == target) {
            rows_taken.insert(row.id);
            found.insert(e, row.id);
        }
    }
    for (e, mut s) in &mut q {
        let age = (now_ticks - s.fired as f64) as f32;
        if let Some(id) = found.get(&e) {
            s.bound = Some(*id);
        }
        // A flown shot lives as long as the sim holds it (its row), whatever the straight line would take.
        if s.flown && s.bound.is_none() && !s.unbound_fallback && age >= SHOT_ROW_SLACK {
            s.unbound_fallback = true;
        }
        if age >= s.life && s.bound.is_none() && !(s.flown && !s.unbound_fallback) {
            if let Some(light) = ctx.content.as_ref().and_then(|c| s.light_that_stays(&c.0)) {
                cmds.spawn(light);
            }
            cmds.entity(e).try_despawn();
            continue;
        }
        // A special beam ends the moment its special stops (a toggled one is drawn for no longer; one drawn for its
        // `lifeSpan` ends sooner when the special does; read from the executable, static).
        if s.sustained_slot.is_some_and(|slot| !sta_sim::specials::a1_special_active(link.curr(), s.shooter, slot)) {
            cmds.entity(e).try_despawn();
            continue;
        }
        // A beam that missed is drawn for the header's miss time and no longer (read from the executable, static).
        // INTERIM: without that time in the header it is not drawn, as a beam that loses its target ends at once
        // then; the engine's own default time is not read.
        if s.missed && s.path == ShotPath::Ribbon && !s.miss.is_some_and(|m| age < m) {
            cmds.entity(e).try_despawn();
            continue;
        }
        // The owner gone ends a beam at once; a shot in flight flies on (the sim still delivers its hit).
        let start = if s.path == ShotPath::Ribbon {
            let Some(shooter_at) = point(&link, s.shooter, alpha) else {
                cmds.entity(e).try_despawn();
                continue;
            };
            let muzzle = if let Some((at, _)) = s.a1_attachment {
                beam_offset(at.muzzle, &link, s.shooter, alpha)
            } else {
                s.node.and_then(|n| ctx.node_offset(s.shooter, n)).unwrap_or(Vec3::ZERO)
            };
            let at = s.native_mount.and_then(|slot| ctx.native_muzzle(&link, s.shooter, slot))
                .unwrap_or(shooter_at + muzzle);
            at + shifted(&offsets, s.shooter)
        } else {
            s.muzzle
        };
        // The muzzle flare begins with the shot, at the hardpoint, in the shot's colour.
        if let Some(spec) = s.muzzle_flare.take() {
            let flare = Flare {
                kind: FlareKind::Muzzle,
                object: s.shooter,
                sprite: spec.sprite,
                half: spec.half,
                colour: s.colour,
                born: s.fired as f64,
                life: spec.life,
                anchor: s.native_mount.map_or(Anchor::Node(s.node), Anchor::NativeMount),
                at: start,
                shown: true,
            };
            store.spawn(&mut cmds, flare);
        }
        if s.path == ShotPath::Ribbon {
            let live = match s.target {
                _ if s.fixed_end => None,
                Target::Entity(id) => ctx.body(&link, id, alpha, &offsets, s.target_node).map(|mut body| {
                    if let Some((at, _)) = s.a1_attachment && link.curr().unit(id).is_some() {
                        body.hardpoint = Some(body.centre + beam_offset(at.target, &link, id, alpha));
                    }
                    body
                }),
                // A beam that missed keeps its direction: its start is its hardpoint every frame and its end the
                // weapon's range along that direction from there (read from the executable, static).
                Target::Point(_) if s.missed => Some(Body::point(missed_beam_end(start, s.course, s.range))),
                Target::Point(p) => Some(Body::point(to_bevy(p.to_f32()))),
                _ => None,
            };
            // Under `beam_damage_at_end` the sim holds the beam until its life ends and drops it when it is lost
            // (shooter or target gone, the shooter dying, the target phased, out of range): the drawing follows the
            // sim, so the beam drawn and the damage that lands agree (#1068). The view and the drawing's clock may
            // differ by a couple of ticks at the ends of the life, so a beam is judged lost only between them; once
            // lost it stays lost (a target that comes back does not resume it: not established). The cause is read
            // from the view, as the sim's own rule reads it. A shooter that is gone or dying, or a target beyond
            // twice the range, ends the beam at once, as without the switch (read from the executable, static); a
            // target that is gone or phased is a lost target below: drawn on while the miss timer runs, then ended.
            // Every other beam is read as before.
            let at_end_life = ctx.content.as_ref().and_then(|c| c.0.weapon(s.weapon)).filter(|w| ctx.lands_at_end(w)).map(|w| w.duration as f32);
            if let (Some(life), Target::Entity(id)) = (at_end_life, s.target)
                && age >= BEAM_VIEW_SLACK
                && age < life - BEAM_VIEW_SLACK
                && !link.real_curr().beams_at(s.shooter, s.weapon, id).any(|beam| {
                    s.a1_attachment.is_none_or(|(at, ends)| beam.ends == ends
                        && beam.attachment.is_some_and(|row| row.mount == at.mount))
                })
            {
                s.sim_lost = true;
            }
            if s.sim_lost
                && let Target::Entity(id) = s.target
            {
                let view = link.real_curr();
                let shooter_ends = view.unit(s.shooter).is_none_or(|u| u.flags.contains(sta_sim::view::UnitFlags::DYING));
                let beyond = match (view.unit(s.shooter), view.unit(id)) {
                    (Some(a), Some(b)) => {
                        let (ac, bc) = (to_bevy(a.pos.to_f32()), to_bevy(b.pos.to_f32()));
                        let delta = if let Some((at, _)) = s.a1_attachment {
                            (ac + beam_offset_at_tick(at.muzzle, view, a.id)) - (bc + beam_offset_at_tick(at.target, view, b.id))
                        } else {
                            (ac - bc).with_y(0.0)
                        };
                        s.range > 0.0 && delta.length_squared() > break_distance_squared(s.range)
                    }
                    _ => false,
                };
                if shooter_ends || beyond {
                    cmds.entity(e).try_despawn();
                    continue;
                }
            }
            // A target the shot itself killed on the fire tick is held where it was for the beam's life.
            let lost = s.sim_lost || (live.is_none() && !s.pinned);
            if let Some(b) = live {
                s.last_body = Some(b);
            }
            let end = if lost {
                // A target lost while the miss timer runs: the end goes to the weapon's range; lost after it, or with
                // no timer, the beam ends (read from the executable, static; not measured). INTERIM: that the end goes
                // to full range for that time is established, along which line is not: the last aim line is taken. A
                // target that reappears inside the time does not resume the beam (not established).
                if !s.miss.is_some_and(|m| age < m) {
                    cmds.entity(e).try_despawn();
                    continue;
                }
                start + (s.last_end - start).try_normalize().unwrap_or(Vec3::Y) * s.range
            } else {
                let body = s.last_body.clone().expect("a live or held body");
                // Further than twice the range: ends at once (read from the executable, static; the factor
                // replaces an earlier reading of the square root of two).
                // (Under `beam_damage_at_end` the sim's own break distance decides, above.)
                if at_end_life.is_none() && s.range > 0.0 && start.distance_squared(body.centre) > break_distance_squared(s.range) {
                    cmds.entity(e).try_despawn();
                    continue;
                }
                // The converter and shield inversion end on the target's shield shape every tick, whatever its shields'
                // level and `ignoreShield` (read from the executable, static, Roots too); their start stays on the
                // firing hardpoint.
                if s.shield_beam.is_some() && !body.planet {
                    shield_beam_end(start, &body)
                } else {
                    beam_end(start, &body, s.ignore_shield)
                }
            };
            if !lost {
                s.last_end = end;
                if let Some(b) = s.last_body.as_ref() {
                    s.shield_end = beam_end(start, &Body { shields_up: true, ..b.clone() }, false);
                }
            }
            s.origin = start;
            if !lost && !s.pinned && !s.standing_raised
                && let (Some(kind), Target::Entity(id), Some(content)) = (s.shield_beam, s.target, ctx.content.as_ref())
            {
                s.standing_raised = true;
                let view = link.curr();
                let target = view.unit(id).filter(|u| ctx.is_craft(u.def));
                let effects = target.zip(content.0.weapon(s.weapon))
                    .and_then(|(u, def)| Some(kind.effects(content.0.profile(), def, u, content.0.unit(u.def)?)))
                    .unwrap_or_default();
                for (end, ty) in effects {
                    let at = match end {
                        BeamEnd::Target => id,
                        BeamEnd::Owner => s.shooter,
                    };
                    let Some(dir) = ctx.body(&link, at, alpha, &offsets, None).and_then(|body| s.standing_dir(end, &body)) else { continue };
                    caps.0.push(CapRequest {
                        target: at,
                        shooter: s.shooter,
                        weapon: s.weapon,
                        dir,
                        born: now_ticks,
                        origin: CapOrigin::Standing { beam: e, end, ty },
                        fraction: view.unit(at).map(|u| stock_shield_hits::view_fraction(u, false)),
                    });
                }
            }
            // The beam first reaches its target after the grow, once: a hull hit raises the impact flare, any
            // other hit (shields up) the stock shield cap (`stock_shield_hits`), its pole at the beam's end.
            if !lost && !s.pinned && !s.arrived && age >= s.travel * s.life {
                s.arrived = true;
                let spec = s.impact_flare.take();
                if let (Target::Entity(id), Some(body)) = (s.target, s.last_body.as_ref()) {
                    // Under `beam_damage_at_end` the sim has not applied the beam's damage yet, so the view's shield state at
                    // arrival is the state the original draws it on: the view decides (#1068).
                    // Otherwise (INTERIM): the beam's own `Hit` says whether the shield absorbed it. The sim applies a beam's
                    // damage on the fire tick, so a beam that emptied the shield finds it down at arrival; in the original its
                    // damage lands at the end of its life and the shield is still up: an absorbed beam makes a cap, not the
                    // impact flare. No record (no `Hit` delivered): the view decides, as before.
                    let absorbed = at_end_life.is_none() && !body.planet && !s.ignore_shield && ctx.shield_hits_stock() && fractions.before(s.shooter, s.weapon, id, s.fired).is_some();
                    let flash = ctx.shield_hits_stock() && ctx.content.as_ref().zip(link.curr().unit(id)).is_some_and(|(c, u)| stock_shield_hits::a1_flash(&c.0, link.curr(), u, s.weapon, 0.0));
                    if !absorbed && !flash && stock_flares::hull_hit(body, s.ignore_shield) {
                        let helps = ctx.content.as_ref().is_some_and(|c| stock_flares::beneficial_skips_impact(c.0.profile(), s.beneficial, body));
                        if let Some(spec) = spec.filter(|_| !helps) {
                            let flare = Flare {
                                kind: FlareKind::Impact,
                                object: id,
                                sprite: spec.sprite,
                                half: spec.half,
                                colour: Vec3::ONE,
                                born: now_ticks,
                                life: spec.life,
                                anchor: Anchor::Frame(stock_flares::unit_frame(&link, id, alpha, shifted(&offsets, id))
                                    .map_or(Vec3::ZERO, |frame| frame.rotation.inverse() * (end - body.centre))),
                                at: end,
                                shown: true,
                            };
                            store.spawn(&mut cmds, flare);
                        }
                    } else if ctx.shield_hits_stock() {
                        let (centre, rot, axes) = body.shield_frame();
                        caps.0.push(CapRequest {
                            target: id,
                            weapon: s.weapon,
                            shooter: s.shooter,
                            dir: stock_shield_hits::dir_toward(rot, axes, s.shield_end - centre),
                            born: now_ticks,
                            origin: CapOrigin::Beam { fired: s.fired },
                            fraction: None,
                        });
                    }
                }
            }
            // Fleet Operations hooks (read from the hooks, static): in place of the hull impact particle, a beam whose
            // ordnance has an `explosionHit` builds that explosion once, on the first update from its arrival on at
            // which the target's shields are down (the beam's own damage lands at its end) or the ordnance ignores
            // them; never on a planet, never its `explosionShieldHit`, and the Roots shield buffer plays no part.
            if s.hook_explosion && !lost && !s.pinned && s.arrived
                && let (Target::Entity(id), Some(body)) = (s.target, s.last_body.clone())
                && stock_flares::hook_beam_explosion_due(&body, s.ignore_shield)
            {
                s.hook_explosion = false;
                let helps = ctx.content.as_ref().is_some_and(|c| stock_flares::beneficial_skips_impact(c.0.profile(), s.beneficial, &body));
                if let (false, Some(c), Some(queue)) = (helps, ctx.content.as_ref(), explosions.as_mut())
                    && let Some(gun) = c.0.weapon(s.weapon)
                    && let Some(definition) = gun.hull_impact.as_deref().and_then(|name| c.0.explosions().explosion(name))
                {
                    let (spot, facing) = super::impacts::impact_place(definition, body.centre, body.heading, Some(end), end, (end - start).normalize_or(body.heading));
                    if let Some(mut request) = super::stock_explosions::with_definition(&c.0, definition, id, spot, facing, gun.impact_radius(), now_ticks) {
                        let frame = stock_flares::unit_frame(&link, id, alpha, shifted(&offsets, id));
                        request.follow = super::impacts::impact_follow(definition, id, frame.as_ref(), spot);
                        queue.0.push(request);
                        built.write(super::stock_explosions::BeamImpactBuilt { target: id, weapon: s.weapon, at: sta_sim::Vec3::from_f32([spot.x, spot.y, -spot.z]) });
                    }
                }
            }
            // A ribbon coloured from a shield fraction follows it every frame (read from the executable, static); a
            // target that is no craft leaves the sprite's colour.
            let fraction_of = |id: EntityId| {
                link.curr().unit(id).filter(|u| ctx.is_craft(u.def)).map(|u| shield_fraction_of(&u.shields.map(|[a, b]| [a.to_f32(), b.to_f32()])))
            };
            let fraction = match (s.colour_from, s.target) {
                (ShotColour::TargetShields, Target::Entity(id)) => fraction_of(id),
                (ShotColour::OwnerShields, _) => fraction_of(s.shooter),
                _ => None,
            };
            if let Some(f) = fraction {
                s.colour = shield_colour(f);
            }
            let (a, b) = beam_segment(start, end, age, s.life, s.travel);
            s.geom = Geom::Segment { a, b };
        } else {
            // Straight at the aim point on the target's live body, as the other shots fly (the sim hits on arrival): the
            // hull node chosen for the shot, where its hull-hit spark is drawn (`StockShot::aim`), or sooner on the
            // raised shield when the shot is drawn along that straight line (`StockShot::end`).
            let to = match s.target {
                Target::Entity(id) => match ctx.body(&link, id, alpha, &offsets, s.target_node) {
                    Some(body) if s.ends_as_drawn() => Some(s.end(&body)),
                    Some(body) => Some(s.aim(&body)),
                    None => point(&link, id, alpha).map(|p| p + shifted(&offsets, id)),
                },
                Target::Point(p) => Some(to_bevy(p.to_f32())),
                _ => None,
            };
            if let Some(t) = to {
                s.to = t;
            }
            let (pos, dir) = match s.bound {
                // Follow the simulated path. Profiles with horizontal flight blend the
                // displayed endpoints to the rendered muzzle and target hardpoints.
                Some(id) => {
                    let Some(row) = link.real_curr().shot_row(id) else {
                        // The sim no longer holds the shot and no hit came for it: it expired (or was lost with
                        // its shooter's shot-down): it vanishes with no hit effect.
                        cmds.entity(e).try_despawn();
                        continue;
                    };
                    let now = to_bevy(row.pos.to_f32());
                    let before = link.prev().shot_row(id).map(|r| to_bevy(r.pos.to_f32()));
                    let sim_at = before.map_or(now, |b| b.lerp(now, alpha));
                    let target_at = match s.target {
                        Target::Entity(t) => point(&link, t, alpha).map(|p| p + shifted(&offsets, t)),
                        Target::Point(p) => Some(to_bevy(p.to_f32())),
                        _ => None,
                    };
                    if s.start_distance == 0.0 {
                        s.start_distance = target_at.map_or(1.0, |c| (sim_at - c).with_y(0.0).length()).max(1.0);
                        s.muzzle_offset = s.muzzle - now;
                    }
                    if let Some(c) = target_at {
                        s.progress = (1.0 - (sim_at - c).with_y(0.0).length() / s.start_distance).clamp(0.0, 1.0);
                        if let Target::Entity(t) = s.target && let Some(body) = ctx.body(&link, t, alpha, &offsets, s.target_node) {
                            s.aim_offset = s.aim(&body) - body.centre;
                            s.end_height = Some(s.aim(&body).y);
                        }
                    }
                    let spatial_flight = ctx.content.as_ref().is_some_and(|content| {
                        content.0.profile().is_stock_armada()
                    });
                    let pos = if spatial_flight || s.native_mount.is_some() {
                        sim_at
                    } else {
                        let mut pos = sim_at + s.muzzle_offset * (1.0 - s.progress) + s.aim_offset * s.progress;
                        if let Some(end) = s.end_height {
                            pos.y = (sim_at.y + s.muzzle_offset.y) * (1.0 - s.progress) + end * s.progress;
                        }
                        pos
                    };
                    (pos, Vec3::new(row.heading.0.to_f32(), row.heading_y.to_f32(), -row.heading.1.to_f32()).normalize_or(Vec3::Z))
                }
                // A flown shot waits for its row hidden (up to the slack, then the old line is drawn): INTERIM, STA64's own,
                // so it does not jump from the straight line to the row's place when it binds.
                None if s.flown && !s.unbound_fallback => {
                    s.geom = Geom::None;
                    continue;
                }
                None => match s.model_flight {
                    ModelFlight::Seek { .. } => {
                        let held = match s.target {
                            Target::Entity(id) => micro_holds_target(link.real_curr(), ctx.content.as_ref().map(|c| &*c.0), s.shooter, id),
                            _ => false,
                        };
                        let flight = s.model_flight.sought(held.then_some(s.to), s.per_tick, age);
                        s.model_flight = flight;
                        if let ModelFlight::Seek { at, dir, .. } = flight { (at, dir) } else { (s.muzzle, s.flight_dir()) }
                    }
                    ModelFlight::Fixed { at, dir } => (at, dir),
                    ModelFlight::Homing { .. } => {
                        let flight = s.model_flight.homed(s.to, s.per_tick, age);
                        s.model_flight = flight;
                        if let ModelFlight::Homing { at, dir, .. } = flight { (at, dir) } else { (s.muzzle, s.flight_dir()) }
                    }
                    ModelFlight::TargetLerp => (s.muzzle.lerp(s.to, (age / s.life).clamp(0.0, 1.0)), (s.to - s.muzzle).normalize_or(Vec3::Z)),
                },
            };
            s.course = dir;
            s.geom = match s.path {
                ShotPath::Sprite => Geom::Billboard { c: pos },
                ShotPath::Model => Geom::Model { c: pos, dir },
                _ => {
                    let (head, tail) = streak_ends(s.muzzle, dir, pos + dir * s.per_tick, s.length);
                    Geom::Segment { a: head, b: tail }
                }
            };
        }
        // #1145: what the player may not see is not drawn. The shot's own place is where a beam starts and where a
        // pulse or torpedo is now.
        let head = match s.geom {
            Geom::Billboard { c } | Geom::Model { c, .. } => c,
            Geom::Segment { a, .. } if s.path != ShotPath::Ribbon => a,
            _ => s.muzzle,
        };
        if !ctx.shot_in_sight(&link, s.shooter, &s.target, s.hidden_shooter, head) {
            s.geom = Geom::None;
        }
    }
    // Where each beam's hull hit struck: its end on the hull (the hull-hit spark is drawn there, `stock_hull_hits`).
    for (by, weapon, target) in hull_hits {
        let end = q
            .iter()
            .filter(|(_, s)| s.path == ShotPath::Ribbon && s.shooter == by && s.weapon == weapon && s.target == Target::Entity(target))
            .max_by_key(|(_, s)| s.fired)
            .and_then(|(_, s)| s.hull_end());
        if let Some(end) = end {
            points.0.push((by, weapon, target, end));
        }
    }
}

/// Place each model shot's model where the shot is this frame, its front along its flight (the hooks' torpedo is the
/// engine's guided missile, which flies along its own front and is drawn at its own transform; read from the hooks and
/// the executable, static), and show it only while the shot is drawn. Its `team*` groups take the renderer's shared
/// team colour, as every ordnance model's (`render::shared_team_colour`; the hooks' torpedo draws its model with no
/// colour of its own: read from the hooks, static).
pub(super) fn pose_models(mut q: Query<(&StockShot, &mut Transform, &mut Visibility), With<super::a1::OrdnanceModel>>) {
    for (s, mut tf, mut vis) in &mut q {
        let shown = match s.geom {
            Geom::Model { c, dir } => {
                tf.translation = c;
                tf.rotation = model_facing(dir, tf.rotation);
                Visibility::Inherited
            }
            _ => Visibility::Hidden,
        };
        if *vis != shown {
            *vis = shown;
        }
    }
}

/// The entities [`clear`] drops: shots, flares and the lights ordnance leaves.
type OfTheMatch = Or<(With<StockShot>, With<Flare>, With<super::special_lights::RestingLight>)>;

/// Leaving the match drops every shot (its model with it) and flare: none of them outlives its match.
fn clear(mut cmds: Commands, q: Query<Entity, OfTheMatch>) {
    for e in &q {
        cmds.entity(e).try_despawn();
    }
}

/// The rotation that turns a model's front (SOD +z, render -z) along `dir` (render space), else `last`.
pub fn model_facing(dir: Vec3, last: Quat) -> Quat {
    super::a1::facing(Vec3::ZERO, dir, last)
}

/// This frame's shot lights ([`StockShot::light_at`]) for the Stock hulls' point lights.
pub(super) fn collect_lights(shots: Query<&StockShot>, mut lights: ResMut<crate::render::stock::nebula_light::PointLights>) {
    let now: Vec<_> = shots.iter().filter_map(|s| s.light_at()).map(|(at, l)| crate::render::stock::nebula_light::StockPointLight::new(at, l)).collect();
    if lights.shots != now {
        lights.shots = now;
    }
}

// ---------------------------------------------------------------------------------------------
// Material
// ---------------------------------------------------------------------------------------------

/// `flags.y` of a drawing whose tint multiplies the texture's stored (sRGB) numbers and is clamped at full, as the
/// original engines multiply colours; every other tint multiplies linear light.
pub const STORED_TINT: f32 = 3.0;

/// `flags.y` of a shield drawing with the engine's gain: [`STORED_TINT`] where the product of stored numbers is measured
/// (Armada II) or its unchanged draw routines are used (Fleet Operations and Roots, static), else the plain linear
/// product (Armada I, not measured: INTERIM; Native, STA64's own).
pub(super) fn shield_tint_style(profile: sta_content::Profile) -> f32 {
    if profile.is_armada2() { STORED_TINT } else { 0.0 }
}

#[derive(Clone, Copy, ShaderType, Debug, PartialEq)]
pub struct ShotParams {
    /// The texture rectangle `u, v, w, h`.
    pub rect: Vec4,
    /// x: the sprite repeats in u. y: 1 for a textured cap, 2 for a smooth ripple, [`STORED_TINT`] for an original
    /// game's shield effect.
    /// z: the ripple's elapsed fraction of its life.
    pub flags: Vec4,
    /// Multiplies the texture and the vertex colour (rgb): white for the shots, the shield cap's colour and gain.
    pub tint: Vec4,
}

impl Default for ShotParams {
    fn default() -> ShotParams {
        ShotParams { rect: Vec4::ZERO, flags: Vec4::ZERO, tint: Vec4::ONE }
    }
}

/// One shot sprite's page: texture times vertex colour, added to the frame.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct StockShotMaterial {
    #[uniform(0)]
    pub params: ShotParams,
    #[texture(1)]
    #[sampler(2)]
    pub texture: Handle<Image>,
}

/// Depth test as the pipeline has it, depth write off, no culling, and the blend source ONE, destination ONE minus the
/// source's alpha. The shader's additive drawings output alpha 0, which makes this exactly the stock additive blend
/// (source ONE, destination ONE: the texture's alpha darkens nothing); a shot sprite whose material blends or cuts out
/// outputs its colour premultiplied by its alpha ([`ShotSprite::blend`]).
pub fn additive_state(d: &mut RenderPipelineDescriptor) {
    d.primitive.cull_mode = None::<Face>;
    if let Some(ds) = d.depth_stencil.as_mut() {
        ds.depth_write_enabled = Some(false);
    }
    let over = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::OneMinusSrcAlpha, operation: BlendOperation::Add };
    if let Some(f) = d.fragment.as_mut() {
        for t in f.targets.iter_mut().flatten() {
            t.blend = Some(BlendState { color: over, alpha: over });
        }
    }
}

/// The shader's blend code (`flags.w` of [`ShotParams`]) for a sprite of `blend`: 0 additive, 1 blended by its picture's
/// alpha (a fixed half, or a solid one's full alpha, is in the picture, `Loader::sprite`), 2 cut out at half alpha.
pub fn blend_code(blend: SpriteBlend) -> f32 {
    match blend {
        SpriteBlend::Add => 0.0,
        SpriteBlend::Alpha | SpriteBlend::Half | SpriteBlend::Solid => 1.0,
        SpriteBlend::Cut => 2.0,
    }
}

/// The vertex attributes the material's fragment stage reads (its inputs: world position, normal, uv and the colour at
/// location 5): the ones a mesh drawn with [`StockShotMaterial`] must carry, or its pipeline cannot be built (the
/// validation error ends the game, #1418). Names of the ones a mesh lacks; empty when it is complete.
///
/// Every mesh a stock effect hands to the material, by where it is built (the table test of each module checks them):
/// shots, flares, hull-hit and death sparks, impact flares (one batch mesh per sprite, [`fill_batch_mesh`]); shield caps
/// (`stock_shield_hits`); shields-down bands (`stock_shields_down`); explosion ring and cluster quad
/// (`stock_explosions`). The other users of the unit quad (the warp flash, the sprite nodes of models, the special
/// effects) draw it with other materials, whose shaders do not need a vertex colour.
#[cfg(test)]
pub(super) fn missing_attributes(mesh: &Mesh) -> Vec<&'static str> {
    [
        ("position", Mesh::ATTRIBUTE_POSITION.id),
        ("normal", Mesh::ATTRIBUTE_NORMAL.id),
        ("uv", Mesh::ATTRIBUTE_UV_0.id),
        ("colour", Mesh::ATTRIBUTE_COLOR.id),
    ]
    .into_iter()
    .filter(|(_, id)| mesh.try_attribute_option(*id).ok().flatten().is_none())
    .map(|(name, _)| name)
    .collect()
}

#[cfg(test)]
mod batch_tests {
    use super::*;

    /// Every shot, flare and spark of every sprite is drawn from a batch mesh filled by one function: it has all four.
    #[test]
    fn a_batch_mesh_carries_the_attributes_the_material_reads() {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        assert_eq!(missing_attributes(&m).len(), 4, "a new batch mesh is empty (and hidden until filled)");
        fill_batch_mesh(&mut m, vec![[0.0; 3]; 3], vec![[0.0; 2]; 3], vec![[1.0; 4]; 3], vec![0, 1, 2], Facing::default());
        assert!(missing_attributes(&m).is_empty());
    }
}

impl Material for StockShotMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(AssetPath::parse("embedded://sta64_render/render/fx/stock_shots.wesl").into_owned())
    }
    /// Shots, flares and cluster boards face the view that draws them ([`facing`]); every other mesh of this
    /// material goes through Bevy's own statements there.
    fn vertex_shader() -> ShaderRef {
        facing::vertex_shader()
    }
    /// A blended pass (drawn after the opaque ones, never writing depth); the blend itself is set in
    /// [`additive_state`].
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        additive_state(descriptor);
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------------------------

/// A sprite's mesh, material and entity.
struct Batch {
    mesh: Handle<Mesh>,
    material: Handle<StockShotMaterial>,
    entity: Entity,
}

/// A stock sprite at a place another module moves every frame (the Armada I special ordnance of `a1.rs`): a
/// screen-aligned square of half size `half`, batched with the shots of its sprite.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct PoseSprite {
    /// The sprite's name, lower case.
    pub sprite: String,
    pub at: Vec3,
    pub half: f32,
    /// Linear RGB the texture is multiplied with.
    pub colour: Vec3,
    /// Its own flipbook time in seconds (a build spark's); `None` shows the frame every shot of the sprite shares.
    pub anim: Option<f32>,
}

/// The batch of the posed sprites of `sprite` that run their own flipbook clock: their frames are in their vertices'
/// texture coordinates, so the batch's rectangle is the whole texture.
fn own_clock_key(sprite: &str) -> String {
    format!("{sprite}{OWN_CLOCK}")
}

const OWN_CLOCK: char = '\u{1}';

/// The batch of the shots of `sprite` drawn with its own `blend` ([`StockShot::own_blend`]): an additive one shares
/// the sprite's batch, any other blend has a batch of its own, as the blend is the batch material's.
fn blend_key(sprite: &str, blend: SpriteBlend) -> String {
    match blend {
        SpriteBlend::Add => sprite.to_owned(),
        SpriteBlend::Alpha => format!("{sprite}{BLENDED}"),
        SpriteBlend::Cut => format!("{sprite}{CUT_OUT}"),
        SpriteBlend::Half => format!("{sprite}{HALF}"),
        SpriteBlend::Solid => format!("{sprite}{SOLID}"),
    }
}

/// A batch key's sprite name and the blend its shots are drawn with ([`blend_key`]).
fn split_blend_key(key: &str) -> (&str, SpriteBlend) {
    if let Some(name) = key.strip_suffix(BLENDED) {
        (name, SpriteBlend::Alpha)
    } else if let Some(name) = key.strip_suffix(CUT_OUT) {
        (name, SpriteBlend::Cut)
    } else if let Some(name) = key.strip_suffix(HALF) {
        (name, SpriteBlend::Half)
    } else if let Some(name) = key.strip_suffix(SOLID) {
        (name, SpriteBlend::Solid)
    } else {
        (key, SpriteBlend::Add)
    }
}

const BLENDED: char = '\u{2}';
const CUT_OUT: char = '\u{3}';
const HALF: char = '\u{4}';
const SOLID: char = '\u{5}';

/// One batch per sprite: all its live shots in one mesh, rebuilt every frame.
#[derive(Resource, Default)]
pub struct ShotBatches {
    map: BTreeMap<String, Batch>,
}

#[derive(Default)]
struct Geo {
    /// The corners as the map camera sees them.
    pos: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
    /// How each corner faces the camera, for the views that are not the map's (`sprites::facing`): the point it is
    /// laid out from with its kind, the ribbon's direction, and the offset from that point.
    lay: Vec<[f32; 4]>,
    along: Vec<[f32; 3]>,
    off: Vec<[f32; 2]>,
}

impl Geo {
    fn quad(&mut self, corners: [Vec3; 4], u_end: f32, colour: Vec3) {
        self.quad_in(corners, [0.0, 0.0, u_end, 1.0], colour);
    }

    /// A ribbon from `a` to `b` ([`ribbon_corners`]): every view lays it across its own line of sight.
    fn ribbon(&mut self, eye: Vec3, a: Vec3, b: Vec3, width: f32, u_end: f32, colour: Vec3) {
        self.quad(ribbon_corners(eye, a, b, width), u_end, colour);
        let (n, h) = (self.lay.len() - 4, width * 0.5);
        for (k, (end, side)) in [(a, h), (b, h), (b, -h), (a, -h)].into_iter().enumerate() {
            self.lay[n + k] = [end.x, end.y, end.z, facing::RIBBON];
            self.along[n + k] = (b - a).to_array();
            self.off[n + k] = [side, 0.0];
        }
    }

    /// A screen-aligned square about `c` ([`billboard_corners`]), its texture spanning `rect`: every view aligns it
    /// to its own screen.
    fn board(&mut self, c: Vec3, right: Vec3, up: Vec3, half: f32, rect: [f32; 4], colour: Vec3) {
        self.quad_in(billboard_corners(c, right, up, half), rect, colour);
        let n = self.lay.len() - 4;
        for (k, off) in [[-half, half], [half, half], [half, -half], [-half, -half]].into_iter().enumerate() {
            self.lay[n + k] = [c.x, c.y, c.z, facing::BATCH_BOARD];
            self.off[n + k] = off;
        }
    }

    /// The batch's centroid, and its corners and the points they are laid out from relative to it.
    fn about_centre(&self) -> (Vec3, Vec<[f32; 3]>, Vec<[f32; 4]>) {
        let centre = self.pos.iter().fold(Vec3::ZERO, |a, p| a + Vec3::from(*p)) / self.pos.len() as f32;
        let pos = self.pos.iter().map(|p| (Vec3::from(*p) - centre).to_array()).collect();
        let lay = self.lay.iter().map(|l| if l[3] == 0.0 { *l } else { [l[0] - centre.x, l[1] - centre.y, l[2] - centre.z, l[3]] }).collect();
        (centre, pos, lay)
    }

    /// A quad whose texture coordinates span `[u, v, width, height]`, drawn where its corners are in every view.
    fn quad_in(&mut self, corners: [Vec3; 4], [u, v, w, h]: [f32; 4], colour: Vec3) {
        let base = self.pos.len() as u32;
        self.lay.extend([[0.0; 4]; 4]);
        self.along.extend([[0.0, 0.0, 1.0]; 4]);
        self.off.extend([[0.0; 2]; 4]);
        let uvs = [[u, v], [u + w, v], [u + w, v + h], [u, v + h]];
        for (c, uv) in corners.iter().zip(uvs) {
            self.pos.push(c.to_array());
            self.uv.push(uv);
            self.col.push([colour.x, colour.y, colour.z, 1.0]);
        }
        self.idx.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
    }
}

/// Resolve the sprites again when the table or the content is a different one.
fn refresh_sprites(tables: Option<Res<SpriteTables>>, content: Option<Res<ContentRes>>, mut sprites: ResMut<ShotSprites>) {
    let (Some(t), Some(c)) = (tables, content) else { return };
    let stamp = (std::sync::Arc::as_ptr(&t.0) as usize, std::sync::Arc::as_ptr(&c.0) as usize);
    if sprites.stamp != stamp {
        *sprites = ShotSprites::build(&t.0, &c.0);
        sprites.stamp = stamp;
    }
}

/// A posed sprite that is not drawn while its picture is missing, where others are drawn plain.
#[derive(Component)]
pub(super) struct OnlyWithPicture;

/// The end of the batch key of such sprites.
const ONLY_WITH_PICTURE: &str = "\u{1}picture";

/// How far `u` runs along a drawn edge `edge` long: once, or for a tiled sprite once per width of its rectangle.
fn repeats(sprite: &ShotSprite, edge: f32) -> f32 {
    if sprite.tile_u { edge / sprite.rect_width } else { 1.0 }
}

/// One quad per live shot, shown flare and posed sprite, by sprite: the shots' own geometry (a ribbon or streak
/// from its texture's start to its end, a screen-aligned square for a sprite, a flare or a posed sprite).
fn lay_out<'a>(shots: impl Iterator<Item = &'a StockShot>, flares: impl Iterator<Item = &'a Flare>, poses: impl Iterator<Item = &'a PoseSprite>, sprites: &ShotSprites, eye: Vec3, right: Vec3, up: Vec3) -> BTreeMap<String, Geo> {
    let mut geo: BTreeMap<String, Geo> = BTreeMap::new();
    for s in shots {
        let Some(sprite) = sprites.get_lower(&s.sprite) else { continue };
        let key = if s.own_blend { blend_key(&s.sprite, sprite.blend) } else { s.sprite.clone() };
        let g = geo.entry(key).or_default();
        match s.geom {
            Geom::Segment { a, b } => g.ribbon(eye, a, b, s.radius, repeats(sprite, a.distance(b)), s.colour),
            Geom::Billboard { c } => g.board(c, right, up, s.radius, [0.0, 0.0, repeats(sprite, 2.0 * s.radius), 1.0], s.colour),
            Geom::Model { .. } | Geom::None => {}
        }
    }
    for f in flares.filter(|f| f.shown) {
        if let Some(sprite) = sprites.get_lower(&f.sprite) {
            geo.entry(f.sprite.clone()).or_default().board(f.at, right, up, f.half, [0.0, 0.0, repeats(sprite, 2.0 * f.half), 1.0], f.colour);
        }
    }
    for p in poses {
        let Some(sprite) = sprites.get_lower(&p.sprite) else { continue };
        match p.anim {
            Some(t) => {
                let [u, v, w, h] = sprite.rect_at(t);
                let w = if sprite.tile_u { repeats(sprite, 2.0 * p.half) } else { w };
                geo.entry(own_clock_key(&p.sprite)).or_default().board(p.at, right, up, p.half, [u, v, w, h], p.colour);
            }
            None => geo.entry(p.sprite.clone()).or_default().board(p.at, right, up, p.half, [0.0, 0.0, repeats(sprite, 2.0 * p.half), 1.0], p.colour),
        }
    }
    geo
}

/// The probes' streaks ([`super::probes`]), each in its sprite's own blend.
fn lay_out_probes(geo: &mut BTreeMap<String, Geo>, probes: &[super::probes::Streak], sprites: &ShotSprites, eye: Vec3) {
    for p in probes {
        let Some(sprite) = sprites.get_lower(&p.sprite) else { continue };
        geo.entry(blend_key(&p.sprite, sprite.blend)).or_default()
            .ribbon(eye, p.head, p.tail, p.width, repeats(sprite, p.head.distance(p.tail)), Vec3::ONE);
    }
}

/// Lay the frame's shots out in their sprites' meshes.
#[allow(clippy::too_many_arguments)]
fn draw_shots(
    mut cmds: Commands,
    clock: crate::render::sprites::SpriteClock,
    sprites: Res<ShotSprites>,
    camera: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    shots: Query<&StockShot>,
    flares: Query<&Flare>,
    poses: Query<(&PoseSprite, Has<OnlyWithPicture>)>,
    probes: super::probes::ProbeStreaks,
    mut batches: ResMut<ShotBatches>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StockShotMaterial>>,
    mut loader: crate::render::textures::LoaderParams,
    mut missing: Local<BTreeSet<String>>,
) {
    let Ok(cam) = camera.single() else { return };
    let (eye, right, up) = (cam.translation(), cam.right().as_vec3(), cam.up().as_vec3());
    let t = clock.shot_seconds();
    let posed = |only: bool| poses.iter().filter(move |(_, o)| *o == only).map(|(p, _)| p);
    let mut geo = lay_out(shots.iter(), flares.iter(), posed(false), &sprites, eye, right, up);
    lay_out_probes(&mut geo, &probes.now(), &sprites, eye);
    for (key, g) in lay_out(std::iter::empty(), std::iter::empty(), posed(true), &sprites, eye, right, up) {
        geo.insert(format!("{key}{ONLY_WITH_PICTURE}"), g);
    }
    for k in batches.map.keys().cloned().collect::<Vec<_>>() {
        geo.entry(k).or_default();
    }
    for (key, g) in geo {
        let base = key.trim_end_matches(ONLY_WITH_PICTURE);
        let own_clock = base.ends_with(OWN_CLOCK);
        let (name, blend) = split_blend_key(base.trim_end_matches(OWN_CLOCK));
        let Some(sprite) = sprites.get(name) else { continue };
        if !batches.map.contains_key(&key) {
            if g.idx.is_empty() {
                continue;
            }
            // Without its picture the shot is still drawn, in its plain colour: the original binds no texture, which
            // reads white (all five games; read from the executables, static). The default handle is white. A sprite
            // marked `OnlyWithPicture` is left out instead.
            let picture = loader.loader().sprite(&sprite.texture, blend);
            if picture.is_none() && missing.insert(key.clone()) {
                warn!("stock shot sprite {name}: its texture is not in the mounted files");
            }
            let Some(texture) = picture.or_else(|| (!key.ends_with(ONLY_WITH_PICTURE)).then(Handle::default)) else { continue };
            let material = mats.add(StockShotMaterial { params: ShotParams::default(), texture });
            let mesh = meshes.add(Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()));
            let entity = cmds
                .spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), Transform::IDENTITY, bevy::camera::visibility::NoFrustumCulling, Visibility::Hidden))
                .id();
            batches.map.insert(key.clone(), Batch { mesh, material, entity });
        }
        let b = &batches.map[&key];
        // The flipbook frame is the sprite's, shared by every shot of it, on the sprites' clock.
        // Sprites on their own clock carry their frame in their vertices.
        let params = if own_clock {
            ShotParams { rect: Vec4::new(0.0, 0.0, 1.0, 1.0), flags: Vec4::new(f32::from(sprite.tile_u), 0.0, 0.0, 0.0), tint: Vec4::ONE }
        } else {
            ShotParams { rect: Vec4::from(sprite.rect_at(t)), flags: Vec4::new(f32::from(sprite.tile_u), 0.0, 0.0, blend_code(blend)), tint: Vec4::ONE }
        };
        if mats.get(&b.material).is_some_and(|m| m.params != params)
            && let Some(mut m) = mats.get_mut(&b.material)
        {
            m.params = params;
        }
        if g.idx.is_empty() {
            cmds.entity(b.entity).try_insert(Visibility::Hidden);
            continue;
        }
        // The batch sorts among the blended things at its centroid; its vertices are relative to it.
        let (centre, pos, lay) = g.about_centre();
        cmds.entity(b.entity).try_insert((Visibility::Inherited, Transform::from_translation(centre)));
        if let Some(mut m) = meshes.get_mut(&b.mesh) {
            fill_batch_mesh(&mut m, pos, g.uv, g.col, g.idx, Facing { lay, along: g.along, off: g.off });
        }
    }
}

/// How a batch's corners face the camera (`sprites::facing`), one entry per vertex: the tangent (the point a corner
/// is laid out from, and its kind), the normal (a ribbon's direction) and the second uv (the offset).
#[derive(Default)]
struct Facing {
    lay: Vec<[f32; 4]>,
    along: Vec<[f32; 3]>,
    off: Vec<[f32; 2]>,
}

/// Give a batch's mesh everything the material's stages read (position, normal, uv, colour, and how it faces the
/// camera) and its indices. Without `facing` the corners are drawn where they are in every view.
fn fill_batch_mesh(m: &mut Mesh, pos: Vec<[f32; 3]>, uv: Vec<[f32; 2]>, col: Vec<[f32; 4]>, idx: Vec<u32>, facing: Facing) {
    let n = pos.len();
    let fit = |len: usize| len == n;
    let Facing { lay, along, off } = if fit(facing.lay.len()) && fit(facing.along.len()) && fit(facing.off.len()) {
        facing
    } else {
        Facing { lay: vec![[0.0; 4]; n], along: vec![[0.0, 0.0, 1.0]; n], off: vec![[0.0; 2]; n] }
    };
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, along);
    m.insert_attribute(Mesh::ATTRIBUTE_TANGENT, lay);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_1, off);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.insert_indices(Indices::U32(idx));
}

pub struct StockShotsPlugin;

impl Plugin for StockShotsPlugin {
    fn build(&self, app: &mut App) {
        // Debug builds and tests: every scene that draws a stock effect checks its meshes (#1418).
        crate::render::safe_mode::register_mesh_guard(app);
        app.init_resource::<ProfileEffects>();
        app.world_mut().resource_mut::<ProfileEffects>().register_stock(Effect::Shots);
        app.init_resource::<ShieldCapQueue>().init_resource::<super::stock_hull_hits::HullHitPoints>().init_resource::<ShotEnds>();
        app.add_message::<super::stock_explosions::BeamImpactBuilt>();
        app.init_resource::<ShotSprites>().init_resource::<ShotBatches>().init_resource::<NodeParticles>();
        app.init_resource::<super::stock_transport::GlowRadii>().init_resource::<super::stock_transport::TransporterSlots>();
        app.add_systems(
            Update,
            super::stock_transport::update
                .before(update_shots)
                .after(super::weapons::update_fx)
                .in_set(GameSet::Interpolate)
                .distributive_run_if(resource_exists::<SimLink>)
                .distributive_run_if(resource_exists::<ContentRes>),
        );
        app.add_systems(
            Update,
            stock_flares::update_flares
                .before(update_shots)
                .after(super::weapons::update_fx)
                .in_set(GameSet::Interpolate)
                .distributive_run_if(resource_exists::<SimLink>)
                .distributive_run_if(resource_exists::<ContentRes>),
        );
        app.add_systems(
            Update,
            update_shots.after(super::weapons::update_fx).in_set(GameSet::Interpolate).distributive_run_if(resource_exists::<SimLink>).distributive_run_if(resource_exists::<ContentRes>),
        );
        app.add_systems(
            Update,
            refresh_sprites.before(super::weapons::spawn_fx).in_set(GameSet::Interpolate),
        );
        app.init_resource::<crate::render::stock::nebula_light::PointLights>();
        app.add_systems(Update, collect_lights.after(update_shots).in_set(GameSet::Interpolate));
        super::special_lights::register(app);
        app.add_systems(Update, pose_models.after(update_shots).in_set(GameSet::Interpolate));
        app.add_systems(OnExit(crate::app::AppState::InGame), clear);
        app.add_systems(
            Update,
            draw_shots
                .after(update_shots)
                .in_set(GameSet::Interpolate)
                .distributive_run_if(resource_exists::<Assets<StockShotMaterial>>)
                .distributive_run_if(resource_exists::<Assets<Mesh>>)
                .distributive_run_if(resource_exists::<crate::shared::mounted::Mounted>)
                .distributive_run_if(resource_exists::<crate::render::textures::TextureCache>),
        );
    }
}

/// Adds the stock shot shader and material; the windowless tests leave it out.
pub struct StockShotsMaterialPlugin;

impl Plugin for StockShotsMaterialPlugin {
    fn build(&self, app: &mut App) {
        crate::render::safe_mode::register_mesh_guard(app);
        embedded_asset!(app, "stock_shots.wesl");
        facing::register(app);
        app.add_plugins(MaterialPlugin::<StockShotMaterial>::default());
    }
}

#[cfg(test)]
#[path = "stock_shots_tests.rs"]
mod tests;
#[cfg(test)]
mod rules_tests;
