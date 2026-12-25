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
//!   rectangle and flipbook are the table's. `spriteDuration` above 0 replaces the length of the
//!   sprite's first animation channel (read from the executable, static). Which ordnance wins
//!   when several name one sprite is INTERIM: the last in content order (the original's class
//!   load order is not determined). All shots of one sprite show one flipbook frame, on the game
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
//!   (`render/stock/nebula_light.rs`, which has the falloff rule). A shot the Stock look does not draw has no light.

use std::collections::{BTreeMap, BTreeSet};

use bevy::asset::{AssetPath, RenderAssetUsages, embedded_asset};
use bevy::ecs::system::SystemParam;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, Face, PrimitiveTopology, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use sta_assets::a2fmt::spr::{Animation, Sprite, SpriteTable};
use sta_assets::spr_anim::{self, SpriteBlend};
use sta_content::WeaponDef;
use sta_sim::command::Target;
use sta_sim::{ContentKey, EntityId, SimEvent, TICK_HZ, Tick};

use super::stock_flares::{self, Anchor, Flare, FlareKind, FlareSpec, NodeParticles};
use super::stock_shield_hits::{self, BeamFractions, CapOrigin, CapRequest, ShieldCapQueue};
use super::weapons::{point, shifted, shot_seed, ShotRoll};
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
use crate::render::sprites::SpriteTables;
use crate::render::units::{SelectRadius, to_bevy};
use super::impacts::{ShieldHull, shield_ellipsoid, shield_ellipsoid_at_rotation};
use crate::sim_link::{ContentRes, SimEntities, SimLink, SimMsg};

// ---------------------------------------------------------------------------------------------
// Which classes
// ---------------------------------------------------------------------------------------------

/// How a stock shot is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotPath {
    /// A textured ribbon along a beam, timeline included.
    Ribbon,
    /// A textured streak from a pulse's head back along its path.
    Streak,
    /// A screen-aligned animated sprite at the shot.
    Sprite,
    /// The ordnance's `shotGeometry` model at the shot, facing its flight ([`hook_spec`]).
    Model,
}

/// The ordnance class labels with a stock drawing (read from the executable, static).
pub fn class_path(class: &str) -> Option<ShotPath> {
    match class {
        "phaser" | "warpcoreoverload" => Some(ShotPath::Ribbon),
        "pphaser" => Some(ShotPath::Streak),
        "photontorpedo" | "polerontorpedo" | "shieldremovingtorpedo" | "artillery" | "plasmacannon" | "chainpulsar" => Some(ShotPath::Sprite),
        _ => None,
    }
}

/// The classes that take the owner's team colour when `NORMAL_WEAPON_TEAM_COLOR` is set (read from
/// the executable, static).
pub fn takes_team_colour(class: &str) -> bool {
    matches!(class, "phaser" | "pphaser" | "photontorpedo" | "polerontorpedo" | "shieldremovingtorpedo")
}

/// The class whose stock drawing `def`'s shot uses: the engine class it is built on where that is not its ordnance's
/// class label (`ShotLook::drawn_as`: a Fleet Operations `unibeam` is drawn as a phaser; read from the hooks, static),
/// else the class label.
pub fn drawing_class(def: &WeaponDef) -> &str {
    def.look.drawn_as.as_deref().unwrap_or(&def.class.0)
}

/// Whether the original gives the class a muzzle flare (the phaser class only; read from the
/// executable, static). Under the Stock look no other weapon gets STA64's muzzle flash.
pub fn has_muzzle_flare(class: &str) -> bool {
    class == "phaser"
}

/// What a stock shot needs from its ordnance and the sprite table.
#[derive(Debug, Clone, PartialEq)]
pub struct ShotSpec {
    pub path: ShotPath,
    /// The sprite's name as the ordnance writes it.
    pub sprite: String,
    /// `Radius`: a ribbon's full width, a sprite's half size.
    pub radius: f32,
    /// `Length`: a pulse's streak length (0 for the others).
    pub length: f32,
    /// `lifeSpan` in seconds (beams).
    pub life: f32,
    /// `travelTimeFraction` (beams).
    pub travel: f32,
    /// The model a [`ShotPath::Model`] shot is drawn as: its `shotGeometry` (file stem, lower case), its front (SOD +z,
    /// render -z) along the flight. `None`: the shot draws nothing (its light still shines).
    pub model: Option<String>,
}

/// The stock drawing of `def`, if its class has one and its data carries what the drawing reads:
/// `Sprite` (an additive sprite of the table), `Radius`, and `Length` (pulses) or `lifeSpan` (beams).
pub fn shot_spec(def: &WeaponDef, table: &SpriteTable) -> Option<ShotSpec> {
    shot_spec_or_reason(def, table).ok()
}

/// [`shot_spec`], or why the class's shot keeps today's drawing.
pub fn shot_spec_or_reason(def: &WeaponDef, table: &SpriteTable) -> Result<ShotSpec, &'static str> {
    shot_spec_on(class_path(drawing_class(def)), def, table)
}

/// The ordnance class of the repulsion field's shot. The Armada II engine builds it on the pulse class and draws it in
/// flight as a pulse streak, its `Sprite`, `Radius` (full width) and `Length` as a pulse's, no colour of its own, its
/// light at the head (read from the executable, static; unchanged by FO 3.x, FO 4, Roots and their hooks). Armada I
/// has the class too, but its drawing was not read there (Armada I keeps today's drawing).
pub const REPULSION_FIELD_CLASS: &str = "rfield";

/// [`class_path`] in the game `profile`: the Armada II family also draws its special-weapon ordnance from its
/// `Sprite` ([`special_look`]).
pub fn class_path_in(profile: sta_content::Profile, class: &str) -> Option<ShotPath> {
    class_path(class).or_else(|| special_look(profile, class).map(|s| s.path))
}

/// How long a beam drawn as a ribbon stands, and how its ends move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeamTimeline {
    /// The phaser's: the end grows out over the first `travelTimeFraction` of `lifeSpan`, the start retracts over the
    /// last.
    Phaser,
    /// Full length at once for `lifeSpan`, no grow, no retract, no fade; a special that ends sooner ends it at once.
    Constant,
    /// Full length at once for as long as the special runs (a toggled beam); `lifeSpan` plays no part.
    Toggled,
}

/// What a special ribbon's colour follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotColour {
    /// The sprite's own colour: white (the class sets none).
    Sprite,
    /// (1 - s, s, 0) with s the target's shield fraction: green at full shields, red at none.
    TargetShields,
    /// The same from the shooter's shield fraction.
    OwnerShields,
}

/// How the Armada II engine draws a special-weapon ordnance class from its `Sprite` ([`special_look`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecialLook {
    pub path: ShotPath,
    pub timeline: BeamTimeline,
    pub colour: ShotColour,
    /// The beam ends where its target was when it was fired, not on the target as it moves.
    pub fixed_end: bool,
    /// The beam ends on the target's hull node whatever the shields do (the class tests no shield).
    pub skips_shield: bool,
    /// The beam ends on the target's shield shape whatever its shields' level and the ordnance's `ignoreShield`.
    pub end_on_shield: bool,
}

impl SpecialLook {
    const fn new(path: ShotPath, timeline: BeamTimeline) -> SpecialLook {
        SpecialLook { path, timeline, colour: ShotColour::Sprite, fixed_end: false, skips_shield: false, end_on_shield: false }
    }
}

// The Armada II engine's special-weapon ordnance class labels with a sprite drawing of their own (read from the
// executable, static; the same code in FO 3.x, FO 4 and Roots, whose hooks patch none of it). Code constants only.
const ULTRITIUM_BEAM_CLASS: &str = "utribeam";
const POINT_DEFENCE_BEAM_CLASS: &str = "pdlbeam";
const COLONY_BEAM_CLASS: &str = "colonybm";
const PSIONIC_DISRUPTION_CLASS: &str = "psidisrupt";
const CLAIRVOYANT_LINK_CLASS: &str = "cvoyantlink";
const REMODULATION_CLASS: &str = "remodulation";
const PSYCHONIC_BLAST_CLASS: &str = "psychonicblast";
const ACCELERATOR_CANNON_CLASS: &str = "accelcannon";
const ENERGY_SHIELD_CONVERTER_CLASS: &str = "esconverter";
const SHIELD_INVERSION_CLASS: &str = "shieldinv";
const ION_STORM_CLASS: &str = "ionstorm_tp";
const NEBULA_FLUX_CLASS: &str = "nebulaflux";
const OVERRIDE_CLASS: &str = "override";

/// How the Armada II family draws special-weapon ordnance class `class` from its `Sprite`, or `None` (another class,
/// or Armada I and Native, where these drawings were not read and today's drawing stays). Read from the executable,
/// static; FO 3.x, FO 4 and Roots run the same drawing code and their hooks patch none of it:
///
/// - a ribbon of the sprite, `Radius` its full width, as the phaser's:
///   - with the phaser's grow, full and retract timeline and its impact flare: remodulation, the psychonic blast;
///   - full length for `lifeSpan`: the ultritium beam and the point-defence beam (both to the place their target had
///     when they fired), the colony beam (white; to the planet's sphere), the psionic disruption and the clairvoyant
///     link (to the target's hull node, no shield in the way; the special runs on after the ribbon is gone);
///   - full length while the toggled special runs: the accelerator cannon, the energy-shield converter (coloured from
///     its target's shield fraction) and shield inversion (coloured from the shooter's own, from the firing hardpoint
///     to the target's shield shape whatever the shields do);
/// - a pulse streak, as the pulse phaser's: the ion storm's and the nebula flux's shots and the repulsion field's;
/// - a screen-aligned square of half size `Radius` while it flies: the override shot.
pub fn special_look(profile: sta_content::Profile, class: &str) -> Option<SpecialLook> {
    use BeamTimeline::{Constant, Phaser, Toggled};
    if !profile.is_armada2() {
        return None;
    }
    let ribbon = |timeline| SpecialLook::new(ShotPath::Ribbon, timeline);
    Some(match class {
        REMODULATION_CLASS | PSYCHONIC_BLAST_CLASS => ribbon(Phaser),
        ULTRITIUM_BEAM_CLASS | POINT_DEFENCE_BEAM_CLASS => SpecialLook { fixed_end: true, ..ribbon(Constant) },
        COLONY_BEAM_CLASS => ribbon(Constant),
        PSIONIC_DISRUPTION_CLASS | CLAIRVOYANT_LINK_CLASS => SpecialLook { skips_shield: true, ..ribbon(Constant) },
        ACCELERATOR_CANNON_CLASS => ribbon(Toggled),
        ENERGY_SHIELD_CONVERTER_CLASS => SpecialLook { colour: ShotColour::TargetShields, ..ribbon(Toggled) },
        SHIELD_INVERSION_CLASS => SpecialLook { colour: ShotColour::OwnerShields, end_on_shield: true, ..ribbon(Toggled) },
        REPULSION_FIELD_CLASS | ION_STORM_CLASS | NEBULA_FLUX_CLASS => SpecialLook::new(ShotPath::Streak, Phaser),
        OVERRIDE_CLASS => SpecialLook::new(ShotPath::Sprite, Phaser),
        _ => return None,
    })
}

/// How many ticks a ribbon on `timeline` is drawn at most: a toggled beam for the weapon's `duration_ticks` (the
/// sim's own cap on the special's channel), without one while its special runs (`sustained`) and else for its
/// `life_span` seconds (INTERIM: a mod's launcher STA64 does not run as sustained); every other ribbon for its
/// `life_span`. A sustained ribbon also ends the moment its special stops.
pub fn ribbon_life(timeline: BeamTimeline, sustained: bool, duration_ticks: Tick, life_span: f32) -> f32 {
    match timeline {
        BeamTimeline::Toggled if duration_ticks > 0 => duration_ticks as f32,
        BeamTimeline::Toggled if sustained => f32::MAX,
        _ => (life_span * TICK_HZ as f32).max(1.0),
    }
}

/// A special ribbon's colour from a shield fraction `s` (0 to 1): (1 - s, s, 0). The engine counts a pool whose
/// maximum is below a hundredth as empty (read from the executable, static).
pub fn shield_colour(s: f32) -> Vec3 {
    let s = s.clamp(0.0, 1.0);
    Vec3::new(1.0 - s, s, 0.0)
}

/// A unit's shield fraction for [`shield_colour`]: its pools' sum over their maximum (one pool shows in every facing
/// without directional shields; INTERIM for directional shields, which the engine's fraction was not read for).
pub fn shield_fraction_of(shields: &[[f32; 2]; 4]) -> f32 {
    let (now, max) = shields.iter().fold((0.0, 0.0), |(n, m), [a, b]| (n + a, m + b));
    if max < 0.01 { 0.0 } else { (now / max).clamp(0.0, 1.0) }
}

/// [`shot_spec_or_reason`] for a shot drawn on `path` (`None`: the class has no stock drawing).
fn shot_spec_on(path: Option<ShotPath>, def: &WeaponDef, table: &SpriteTable) -> Result<ShotSpec, &'static str> {
    shot_spec_timed(path, BeamTimeline::Phaser, def, table)
}

/// [`shot_spec_on`] for a ribbon on `timeline`: only the phaser's reads `travelTimeFraction`, and a toggled beam needs
/// no `lifeSpan`.
fn shot_spec_timed(path: Option<ShotPath>, timeline: BeamTimeline, def: &WeaponDef, table: &SpriteTable) -> Result<ShotSpec, &'static str> {
    let path = path.ok_or("its class has no stock drawing")?;
    let look = &def.look;
    let name = look.sprite.as_deref().ok_or("no Sprite key")?;
    let sprite = table.sprite(name).ok_or("its Sprite is in no sprite table")?;
    if spr_anim::sprite_blend(&sprite.material) != SpriteBlend::Add {
        return Err("its sprite is not additive");
    }
    let radius = look.radius.filter(|r| *r > 0.0).ok_or("no Radius key")?;
    let (length, life, travel) = match path {
        ShotPath::Ribbon if timeline == BeamTimeline::Toggled => (0.0, look.life_span.filter(|l| *l > 0.0).unwrap_or(0.0), 0.0),
        ShotPath::Ribbon => (
            0.0,
            look.life_span.filter(|l| *l > 0.0).ok_or("no lifeSpan key")?,
            match timeline {
                BeamTimeline::Phaser => look.travel_time_fraction.unwrap_or(sta_content::ShotLook::DEFAULT_TRAVEL_TIME_FRACTION).clamp(0.0, 1.0),
                _ => 0.0,
            },
        ),
        ShotPath::Streak => (look.length.filter(|l| *l > 0.0).ok_or("no Length key")?, 0.0, 0.0),
        ShotPath::Sprite | ShotPath::Model => (0.0, 0.0, 0.0),
    };
    Ok(ShotSpec { path, sprite: name.to_owned(), radius, length, life, travel, model: None })
}

/// [`shot_spec`] under a look: the Remaster look (`Refit`) never takes the stock path.
pub fn stock_spec(look: RenderProfile, def: &WeaponDef, table: &SpriteTable) -> Option<ShotSpec> {
    (look == RenderProfile::Stock).then(|| shot_spec(def, table)).flatten()
}

/// [`stock_spec`] in the game `profile`: under the Fleet Operations hooks the hooks' own torpedo class is drawn by
/// [`hook_spec`], the Armada II family's model-drawn special ordnance by [`model_spec`], and every other class as
/// [`stock_spec`] says.
pub fn stock_spec_in(look: RenderProfile, profile: sta_content::Profile, def: &WeaponDef, table: &SpriteTable) -> Option<ShotSpec> {
    if look != RenderProfile::Stock {
        return None;
    }
    if let Some(spec) = hook_spec(profile, def, table) {
        return Some(spec);
    }
    if let Some(spec) = model_spec(profile, def) {
        return Some(spec);
    }
    let class = drawing_class(def);
    let timeline = special_look(profile, class).map_or(BeamTimeline::Phaser, |s| s.timeline);
    shot_spec_timed(class_path_in(profile, class), timeline, def, table).ok()
}

/// The Armada II family's in-flight special-weapon ordnance classes drawn as their `shotGeometry` model at unit scale
/// (read from the executable, static; the Fleet Operations engines and hooks keep all three and change only the
/// transwarp drive's destination lookup). Code constants only.
pub const MICRO_CLASS: &str = "micro";
pub const TRANSWARP_DRIVE_CLASS: &str = "transwarpdrive";
pub const COMMANDO_CLASS: &str = "klingoncommandoteam";

/// How the Armada II family draws its model-only special-weapon ordnance ([`MICRO_CLASS`], [`TRANSWARP_DRIVE_CLASS`]
/// and [`COMMANDO_CLASS`]), or `None` for any other class, a game outside the Armada II family, or an ordnance without
/// `shotGeometry` (or, for the transwarp drive, without a positive `lifeSpan`):
///
/// - **Micro drain** (`micro`): its `shotGeometry` model at unit scale, leaving the firing hardpoint at `shotSpeed`,
///   turning every tick to its target's aim point led by the target's velocity while it holds the target, and flying
///   straight on along its last front once the target is gone, phase cloaked or hidden in a hiding nebula from a live
///   shooter outside one (lost for good); shown until `lifeSpan` or the hit; without `lifeSpan` until the hit, or with
///   a lost target for as long as the match runs (the class default is a time no match reaches), and a `lifeSpan`
///   that gives no tick expires the shot before it is drawn: nothing, model or not (read from the executable,
///   static). Its `life` is then [`f32::INFINITY`] and zero.
/// - **Commando team** (`klingoncommandoteam`) in flight: its `shotGeometry` model at unit scale, front along its
///   flight, heading at its target's aim point each step at `shotSpeed`, until `lifeSpan` or the hit (read from the
///   executable, static); after the hit `commando_fall` draws it.
/// - **Transwarp drive** (`transwarpdrive`): its `shotGeometry` model at unit scale, `initialDistance` ahead of the
///   shooter, facing the destination, for `lifeSpan`. Under the Fleet Operations hooks the destination is the target
///   object's place when there is one, else the target point; stock Armada II faces the world origin for an object
///   launch (read from the executable and the hooks, static).
pub fn model_spec(profile: sta_content::Profile, def: &WeaponDef) -> Option<ShotSpec> {
    if !profile.is_armada2() {
        return None;
    }
    let class = drawing_class(def);
    if class != MICRO_CLASS && class != TRANSWARP_DRIVE_CLASS && class != COMMANDO_CLASS {
        return None;
    }
    if class == MICRO_CLASS {
        match def.look.life_span {
            None => {
                let model = model_stem(def.look.geometry.as_deref())?;
                return Some(ShotSpec { path: ShotPath::Model, sprite: String::new(), radius: 0.0, length: 0.0, life: f32::INFINITY, travel: 0.0, model: Some(model) });
            }
            // The sim's own rounding: a life that gives no tick expires the shot at its first update.
            Some(l) if sta_core::seconds_to_ticks(f64::from(l)) == 0 => {
                return Some(ShotSpec { path: ShotPath::Model, sprite: String::new(), radius: 0.0, length: 0.0, life: 0.0, travel: 0.0, model: None });
            }
            Some(_) => {}
        }
    }
    let model = model_stem(def.look.geometry.as_deref())?;
    let life = def.look.life_span.filter(|l| *l > 0.0).unwrap_or(0.0);
    if class == TRANSWARP_DRIVE_CLASS && life <= 0.0 {
        return None;
    }
    Some(ShotSpec { path: ShotPath::Model, sprite: String::new(), radius: 0.0, length: 0.0, life, travel: 0.0, model: Some(model) })
}

/// The ordnance class label of the Fleet Operations hooks' torpedo (every hook build: FO 3.x, FO 4, Roots; read from
/// the hooks, static). It is built on the engine's guided missile.
pub const UNI_TORPEDO_CLASS: &str = "unitorpedo";

/// The hooks' torpedo's `Radius` when its ordnance leaves the key out: the engine's ordnance class default, which the
/// hooks' class keeps (read from the executable and the hooks, static).
pub const UNI_TORPEDO_DEFAULT_RADIUS: f32 = 0.05;

/// Whether `def` is the Fleet Operations hooks' torpedo ([`UNI_TORPEDO_CLASS`]) in a game that runs the hooks.
fn is_hook_torpedo(profile: sta_content::Profile, def: &WeaponDef) -> bool {
    profile.has_fo_hook() && def.class.0 == UNI_TORPEDO_CLASS
}

/// How the Fleet Operations hooks draw their torpedo class ([`UNI_TORPEDO_CLASS`]), or `None` for any other class or
/// a game without the hooks (read from the hooks, static, the same code in FO 3.x, FO 4 and Roots):
///
/// - its `Sprite` names an entry of the sprite table: that sprite, a screen-aligned square of half size `Radius`,
///   always white (the hooks set white; `shotColor` is not read); without `Radius` the engine's default
///   ([`UNI_TORPEDO_DEFAULT_RADIUS`]). The hooks draw the sprite with its own material whatever its blend, so a sprite
///   that blends or cuts out is drawn so too (the blend of each material name is STA64's reading, as for sprite
///   nodes: `render::sprites`);
/// - else (no `Sprite`, or one the table lacks): its `shotGeometry` model at the shot, the model's own size, facing
///   its flight, the model's sprite and emitter nodes with it;
/// - neither: nothing (the engine draws an instance without a model; INTERIM for a model the files lack, which the
///   engine cannot load either: also nothing).
pub fn hook_spec(profile: sta_content::Profile, def: &WeaponDef, table: &SpriteTable) -> Option<ShotSpec> {
    if !is_hook_torpedo(profile, def) {
        return None;
    }
    let look = &def.look;
    let sprite = look.sprite.as_deref().filter(|name| table.sprite(name).is_some());
    Some(match sprite {
        Some(name) => {
            let radius = look.radius.unwrap_or(UNI_TORPEDO_DEFAULT_RADIUS);
            if radius <= 0.0 {
                // A square of no size shows nothing.
                ShotSpec { path: ShotPath::Model, sprite: String::new(), radius: 0.0, length: 0.0, life: 0.0, travel: 0.0, model: None }
            } else {
                ShotSpec { path: ShotPath::Sprite, sprite: name.to_owned(), radius, length: 0.0, life: 0.0, travel: 0.0, model: None }
            }
        }
        None => ShotSpec { path: ShotPath::Model, sprite: String::new(), radius: 0.0, length: 0.0, life: 0.0, travel: 0.0, model: model_stem(look.geometry.as_deref()) },
    })
}

/// The file stem of a `shotGeometry` value, lower case; `None` for an empty one.
pub fn model_stem(geometry: Option<&str>) -> Option<String> {
    let name = geometry?.trim().to_ascii_lowercase();
    let stem = name.strip_suffix(".sod").unwrap_or(&name);
    (!stem.is_empty()).then(|| stem.to_owned())
}

// ---------------------------------------------------------------------------------------------
// Sprites and flipbooks
// ---------------------------------------------------------------------------------------------

/// A shot sprite resolved against the table: the texture, the rectangle and the flipbook channels,
/// the first one's length replaced by the ordnance's `spriteDuration` where it has one.
#[derive(Debug, Clone)]
pub struct ShotSprite {
    pub texture: String,
    rect: [f32; 4],
    anims: Vec<Animation>,
    /// The sprite repeats along a beam, once per rectangle width.
    pub tile_u: bool,
    /// The rectangle's width in the table's texel space (the length of one repeat).
    pub rect_width: f32,
    /// How the sprite's material blends. Only a shot that draws with its own blend ([`StockShot::own_blend`]) uses
    /// it; every other drawing of the sprite adds.
    pub blend: SpriteBlend,
}

impl ShotSprite {
    /// `name` in `table`; `duration` is `spriteDuration` (0 or `None`: no override).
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

/// `spriteDuration` for `sprite` over all ordnance naming it: the last in content order wins
/// (INTERIM: the original's load order is not determined). 0 counts as no override.
pub fn duration_override<'a>(weapons: impl Iterator<Item = &'a WeaponDef>, sprite: &str) -> Option<f32> {
    weapons
        .filter(|w| w.look.sprite.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(sprite)))
        .filter_map(|w| w.look.sprite_duration.filter(|d| *d > 0.0))
        .last()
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
            // The build sparks' (the class default and each object's own `weldingSpriteName`).
            .chain(std::iter::once(super::stock_weld_sparks::DEFAULT_SPRITE))
            .chain(db.units().filter_map(|u| u.raw.str("weldingSpriteName")));
        for name in names {
            let name = name.trim();
            let key = name.to_ascii_lowercase();
            if map.contains_key(&key) {
                continue;
            }
            if let Some(s) = ShotSprite::resolve(table, name, duration_override(db.weapons(), name)) {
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
// Geometry
// ---------------------------------------------------------------------------------------------

/// The corners of a ribbon from `a` to `b`: a + s, b + s, b - s, a - s, with s the half width along
/// normalize((a - eye) x (b - eye)). Texture u runs from a to b, v across (0 on the + s side).
pub fn ribbon_corners(eye: Vec3, a: Vec3, b: Vec3, width: f32) -> [Vec3; 4] {
    let side = (a - eye).cross(b - eye).try_normalize().unwrap_or_else(|| (b - a).try_normalize().unwrap_or(Vec3::X).any_orthonormal_vector());
    let s = side * (width * 0.5);
    [a + s, b + s, b - s, a - s]
}

/// A screen-aligned square about `c`, half size `half`: the corners top left, top right, bottom right,
/// bottom left of the view, never rotated.
pub fn billboard_corners(c: Vec3, right: Vec3, up: Vec3, half: f32) -> [Vec3; 4] {
    let (r, u) = (right * half, up * half);
    [c - r + u, c + r + u, c + r - u, c - r - u]
}

/// A pulse's streak: its end at the head and its other end back along the path, min(length, distance
/// flown from the muzzle) long. Returns `(head, tail)`.
pub fn streak_ends(muzzle: Vec3, dir: Vec3, head: Vec3, length: f32) -> (Vec3, Vec3) {
    let flown = (head - muzzle).dot(dir).max(0.0);
    (head, head - dir * length.min(flown))
}

/// The beam's two ends at `age` of `life` ticks, from the full `start` and `end`: the end grows out of
/// the start over the first `travel` of the life, the start retracts into the end over the last.
pub fn beam_segment(start: Vec3, end: Vec3, age: f32, life: f32, travel: f32) -> (Vec3, Vec3) {
    let f = if life > 0.0 { ((life - age) / life).clamp(0.0, 1.0) } else { 0.0 };
    let (mut a, mut b) = (start, end);
    if travel > 0.0 {
        if f > 1.0 - travel {
            b = a + (end - a) * ((1.0 - f) / travel);
        }
        if f < travel {
            a = b + (a - b) * (f / travel);
        }
    }
    (a, b)
}

// ---------------------------------------------------------------------------------------------
// Where a beam ends
// ---------------------------------------------------------------------------------------------

/// The target as a beam sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub centre: Vec3,
    /// Unit heading in render space, the shield ellipsoid's long axis.
    pub heading: Vec3,
    /// Full model orientation for an Armada I craft in three-dimensional combat.
    pub a1_rotation: Option<Quat>,
    /// Selection radius for planets and for craft whose model is unavailable.
    pub radius: f32,
    pub shield_hull: Option<ShieldHull>,
    pub shields_up: bool,
    pub planet: bool,
    /// The chosen hull hardpoint, where the model has it.
    pub hardpoint: Option<Vec3>,
    /// The factor on the shield ellipsoid's radii where a beam ends on it: Roots' `shieldScale`, else 1
    /// ([`super::stock_shield_hits::shield_collision_scale`]).
    pub shield_scale: f32,
}

impl Body {
    /// A bare point (a shot at a place): the beam ends there.
    pub fn point(at: Vec3) -> Body {
        Body { centre: at, heading: Vec3::NEG_Z, a1_rotation: None, radius: 0.0, shield_hull: None, shields_up: false, planet: false, hardpoint: None, shield_scale: 1.0 }
    }

    pub(super) fn shield_frame(&self) -> (Vec3, Quat, Vec3) {
        if let Some(rotation) = self.a1_rotation {
            return shield_ellipsoid_at_rotation(self.centre, rotation, self.radius, self.shield_hull);
        }
        shield_ellipsoid(self.centre, self.heading, self.radius, self.shield_hull)
    }
}

/// Where a beam from `start` ends on `body` (measured): a planet's bounding sphere towards the muzzle;
/// a craft with shields up and ordnance that does not ignore shields, the shield ellipsoid (the shield
/// hit's, INTERIM); else the chosen hardpoint, the centre without one.
pub fn beam_end(start: Vec3, body: &Body, ignore_shield: bool) -> Vec3 {
    if body.planet {
        return body.centre + (start - body.centre).try_normalize().unwrap_or(Vec3::Y) * body.radius;
    }
    if body.shields_up && !ignore_shield && body.radius > 0.0 {
        let (centre, rot, scale) = body.shield_frame();
        let scale = scale * body.shield_scale;
        // On the line to the centre the hit is the ellipsoid's surface point in the direction of the start.
        let p = (rot.inverse() * (start - centre)) / scale;
        let n = p.length();
        // A muzzle inside the ellipsoid has nothing to cross: the beam is as short as it can be.
        return if n <= 1.0 { start } else { centre + rot * (p / n * scale) };
    }
    body.hardpoint.unwrap_or(body.centre)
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
    /// The weapon's `beneficial` flag (a beam that helps its target draws no hull impact where no shield is up).
    beneficial: bool,
    /// `BEAM_MISS_LIFETIME` in ticks, when the header sets it.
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
    /// The shooter is one the client does not draw (#1145): the shot is drawn only while it is over ground in sight
    /// (a beam: where it starts; a pulse or torpedo: where it is now). Interim: the original's rule is not established.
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
    /// The beam ends on the target's shield shape ([`SpecialLook::end_on_shield`]).
    end_on_shield: bool,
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

    /// A shot's direction of flight, from its muzzle to the target's last place (projectiles).
    pub(super) fn flight_dir(&self) -> Vec3 {
        (self.to - self.muzzle).normalize_or(Vec3::Z)
    }

    /// Where a beam ends now (its last end while the target is live).
    pub(super) fn beam_end_now(&self) -> Vec3 {
        self.shield_end
    }

    /// Where a projectile at `body` is aimed and ends: the hull node chosen for the shot (the centre where the model
    /// has none, a planet's sphere point towards the muzzle), whatever the shields do, so the flight never changes
    /// line (read from the executable, static: the shot is aimed at the node). With shields up and ordnance that does
    /// not ignore them the original lands the hit on the shield shape on its way there; that crossing is not
    /// computed: the shot is drawn on to the node (INTERIM). The hull-hit spark is drawn at the same point.
    pub(super) fn aim(&self, body: &Body) -> Vec3 {
        beam_end(self.muzzle, body, true)
    }

    /// Where a beam ends on the hull of its target whatever the shields show: the chosen hardpoint, the centre where
    /// the model has none, a planet's sphere towards the muzzle. `None` before the target has been seen.
    pub(super) fn hull_end(&self) -> Option<Vec3> {
        self.last_body.as_ref().map(|b| beam_end(self.muzzle, b, true))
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

/// The nodes and bodies of the render side, for the systems of this module.
#[derive(SystemParam)]
pub struct StockShots<'w, 's> {
    profile: Option<Res<'w, RenderProfile>>,
    effects: Option<Res<'w, ProfileEffects>>,
    tables: Option<Res<'w, SpriteTables>>,
    content: Option<Res<'w, ContentRes>>,
    ents: Option<Res<'w, SimEntities>>,
    fog: Option<Res<'w, crate::render::fog::FogState>>,
    teams: Option<Res<'w, crate::shared::team_colours::TeamColours>>,
    map_teams: Option<Res<'w, crate::shared::team_colours::MapTeamColours>>,
    children: Query<'w, 's, &'static Children>,
    named: Query<'w, 's, (&'static Name, &'static GlobalTransform)>,
    transforms: Query<'w, 's, &'static GlobalTransform>,
    geometry: Query<'w, 's, (Option<&'static SelectRadius>, Option<&'static ShieldHull>)>,
    drawn: Query<'w, 's, &'static crate::render::units::DrawnScale>,
}

/// Take the closest model node eligible for this firing event, skipping the
/// previous node unless it is the only one available. Authored order breaks ties.
fn choose_cannon_muzzle(
    candidates: impl Iterator<Item = (Entity, Vec3)>, direction: Vec3, previous: Option<Entity>,
) -> Option<(Entity, Vec3)> {
    let mut fallback = None;
    let mut best = None;
    let mut best_distance = f32::INFINITY;
    for (node, offset) in candidates {
        let distance = offset.distance_squared(direction);
        if Some(node) == previous {
            fallback = Some((node, offset));
        } else if distance < best_distance {
            best = Some((node, offset));
            best_distance = distance;
        }
    }
    best.or(fallback)
}

impl StockShots<'_, '_> {
    /// The look the shots are drawn in: the Stock one only where the profile says so and this effect
    /// has a stock version registered. Without the profile resources (windowless tests) Refit's.
    pub fn look(&self) -> RenderProfile {
        match (self.profile.as_deref(), self.effects.as_deref()) {
            (Some(p), Some(e)) => e.implementation(*p, Effect::Shots),
            _ => RenderProfile::Refit,
        }
    }

    /// The entity of node `node` in unit `unit`'s posed model.
    pub(super) fn find_node(&self, unit: EntityId, node: &str) -> Option<Entity> {
        let root = *self.ents.as_ref()?.0.get(&unit)?;
        self.children.iter_descendants(root).find(|e| self.named.get(*e).is_ok_and(|(name, _)| name.as_str().eq_ignore_ascii_case(node)))
    }

    /// Where a node found by [`Self::find_node`] is now, from the unit's own origin (render space).
    pub(super) fn node_offset(&self, unit: EntityId, node: Entity) -> Option<Vec3> {
        let root = *self.ents.as_ref()?.0.get(&unit)?;
        let base = self.transforms.get(root).ok()?.translation();
        Some(self.transforms.get(node).ok()?.translation() - base)
    }

    /// Whether the client draws unit `id`: with a fog grid, only a unit that has an entity (the units the local
    /// player's side sees, #1145: the layers no longer hide what is drawn over unseen ground); without one, every
    /// unit.
    pub(super) fn client_draws(&self, id: EntityId) -> bool {
        super::client_draws(self.ents.as_deref(), self.fog.is_some(), id)
    }

    /// Whether the ground under the render-space point is in sight now (without a grid: yes).
    pub(super) fn ground_in_sight(&self, at: Vec3) -> bool {
        self.fog.as_deref().is_none_or(|f| f.grid.visible_at(at.x, -at.z))
    }

    /// Whether `object`'s model is visible (no model known: yes, unless the client does not draw the unit).
    pub(super) fn object_visible(&self, object: EntityId, visibility: &Query<&InheritedVisibility>) -> bool {
        if !self.client_draws(object) {
            return false;
        }
        self.ents.as_ref().and_then(|m| m.0.get(&object)).and_then(|e| visibility.get(*e).ok()).is_none_or(|v| v.get())
    }

    /// How `def` is drawn under the Stock look, or `None`: the Refit look, or a class without a stock drawing.
    pub(super) fn stock_path(&self, def: &WeaponDef) -> Option<ShotPath> {
        let tables = self.tables.as_deref()?;
        match self.content.as_deref() {
            Some(content) => stock_spec_in(self.look(), content.0.profile(), def, &tables.0),
            None => stock_spec(self.look(), def, &tables.0),
        }
        .map(|s| s.path)
    }

    /// Whether `def`'s ribbon runs the phaser's timeline (every ribbon but the special ones [`special_look`] times
    /// otherwise): only such a ribbon raises its impact flare or shield cap when it arrives.
    pub(super) fn phaser_timeline(&self, def: &WeaponDef) -> bool {
        self.content.as_deref().and_then(|c| special_look(c.0.profile(), drawing_class(def))).is_none_or(|s| s.timeline == BeamTimeline::Phaser)
    }

    /// A beam of `def` under `beam_damage_at_end` (#1068): the sim keeps it in flight and applies its damage when
    /// its life ends (`sta_sim::combat::weapons::lands_at_end`). `false` under every other profile and for every
    /// other weapon: the drawing then reads the beam as it always did.
    pub(super) fn lands_at_end(&self, def: &WeaponDef) -> bool {
        self.content.as_ref().is_some_and(|c| sta_sim::combat::weapons::lands_at_end(c.0.profile(), c.0.features(), def))
    }

    /// Whether the stock Armada I special weapons (`Effect::SpecialWeapons`, `a1.rs`) are the ones drawing.
    pub(super) fn special_weapons_stock(&self) -> bool {
        matches!((self.profile.as_deref(), self.effects.as_deref()), (Some(p), Some(e)) if e.implementation(*p, Effect::SpecialWeapons) == RenderProfile::Stock)
    }

    /// The hardpoint of `shooter` mounting `def` whose node is nearest `target` now, else the first mounting it, else 0.
    pub(super) fn nearest_hardpoint(&self, link: &SimLink, shooter: EntityId, def: &WeaponDef, target: EntityId, alpha: f32) -> u8 {
        let Some(hardpoints) = self.content.as_deref().and_then(|c| link.curr().unit(shooter).and_then(|u| c.0.unit(u.def))).map(|d| &d.hardpoints) else { return 0 };
        let mounting = || hardpoints.iter().enumerate().filter(|(_, h)| h.weapon.odf.eq_ignore_ascii_case(&def.odf));
        let (from, to) = (point(link, shooter, alpha), point(link, target, alpha));
        let nearest = mounting()
            .filter_map(|(i, h)| {
                let node = self.find_node(shooter, &h.node)?;
                Some((i, (from? + self.node_offset(shooter, node)?).distance_squared(to?)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        nearest.or_else(|| mounting().next().map(|(i, _)| i)).and_then(|i| u8::try_from(i).ok()).unwrap_or(0)
    }

    /// Whether the stock shield hit (`Effect::ShieldHits`) is the one drawing.
    pub(super) fn shield_hits_stock(&self) -> bool {
        matches!((self.profile.as_deref(), self.effects.as_deref()), (Some(p), Some(e)) if e.implementation(*p, Effect::ShieldHits) == RenderProfile::Stock)
    }

    /// The firing node of mount `slot`: its hardpoint's node, or for a weapon gained in play (a
    /// slot past the authored ones) the extra-weapon node (`sta_content::target_hardpoints::weapon_node`).
    pub(super) fn muzzle_offset(&self, unit: EntityId, def: &sta_content::UnitDef, slot: u8) -> Option<(Entity, Vec3)> {
        let profile = self.content.as_deref().map_or(sta_content::Profile::Native, |c| c.0.profile());
        let name = sta_content::target_hardpoints::weapon_node(def, profile, usize::from(slot))?;
        let node = self.find_node(unit, name)?;
        Some((node, self.node_offset(unit, node)?))
    }

    /// Node `index` of `names` on `unit`, counting only the names its model has (`root` always
    /// counts), as the simulation's resolved lists count them, and where it is now. `None` for
    /// `root` (the unit's origin) or a name the drawn model lacks.
    pub(super) fn listed_node(&self, unit: EntityId, names: &[&str], index: u16) -> Option<(Entity, Vec3)> {
        let name = names.iter().filter(|name| !name.is_empty())
            .filter(|name| name.eq_ignore_ascii_case("root") || self.find_node(unit, name).is_some())
            .nth(usize::from(index))?;
        let node = self.find_node(unit, name)?;
        Some((node, self.node_offset(unit, node)?))
    }

    /// The node the simulation fired mount `slot` from (`SimEvent::ShotNodes`): `index` of the
    /// slot's resolved list (`sta_content::target_hardpoints::weapon_nodes`).
    pub(super) fn firing_muzzle(&self, unit: EntityId, def: &sta_content::UnitDef, slot: u8, index: u16) -> Option<(Entity, Vec3)> {
        let profile = self.content.as_deref().map_or(sta_content::Profile::Native, |c| c.0.profile());
        self.listed_node(unit, &sta_content::target_hardpoints::weapon_nodes(def, profile, usize::from(slot)), index)
    }

    pub(super) fn cannon_muzzle(
        &self, unit: EntityId, def: &sta_content::UnitDef, slot: u8, direction: Vec3, previous: Option<Entity>,
    ) -> Option<(Entity, Vec3)> {
        // Only Evolution draws a cannon alternating over its slot's list for now (the other
        // Fleet Operations builds have the same rule: a todo line of #1959).
        let evolution = self.content.as_deref().is_some_and(|c| c.0.profile() == sta_content::Profile::FleetOps4);
        let Some((_, nodes)) = def.mount_nodes.iter().find(|(index, _)| *index == u32::from(slot)).filter(|_| evolution) else {
            return self.muzzle_offset(unit, def, slot);
        };
        let candidates = nodes.iter().filter_map(|name| {
            let node = self.find_node(unit, name)?;
            Some((node, self.node_offset(unit, node)?))
        });
        choose_cannon_muzzle(candidates, direction, previous)
    }

    /// Whether a unit of `def` is a craft for a shield-fraction colour: not a planet (STA64's units are craft or
    /// stations otherwise; INTERIM: the engine's object-kind flag is not mapped further).
    pub(super) fn is_craft(&self, def: ContentKey) -> bool {
        self.content.as_ref().and_then(|c| c.0.unit(def)).is_some_and(|d| !matches!(d.class.0.as_str(), "planet" | "planet_obj"))
    }

    /// Whether a flare may name `sprite`: it is an additive sprite of the table (the drawing is additive).
    fn flare_sprite_usable(&self, sprite: &str) -> bool {
        self.tables.as_ref().and_then(|t| t.0.sprite(sprite)).is_some_and(|s| spr_anim::sprite_blend(&s.material) == SpriteBlend::Add)
    }

    pub(super) fn sprite_table(&self) -> Option<&SpriteTable> {
        self.tables.as_deref().map(|t| &*t.0)
    }

    pub(super) fn body(&self, link: &SimLink, id: EntityId, alpha: f32, offsets: &Option<Res<crate::render::mining::VisualOffsets>>, hardpoint: Option<Entity>) -> Option<Body> {
        let u = link.curr().unit(id)?;
        let centre = point(link, id, alpha)? + shifted(offsets, id);
        let heading = Vec3::new(u.heading.0.to_f32(), 0.0, -u.heading.1.to_f32()).normalize_or(Vec3::NEG_Z);
        let a1_rotation = model_rotation(link, id, alpha);
        let (radius, shield_hull) = self.ents.as_ref().and_then(|m| m.0.get(&id)).and_then(|e| self.geometry.get(*e).ok()).unwrap_or_default();
        let radius = radius.map_or(super::impacts::DEFAULT_RADIUS, |r| r.0);
        let planet = self.content.as_ref().and_then(|c| c.0.unit(u.def)).is_some_and(|d| matches!(d.class.0.as_str(), "planet" | "planet_obj"));
        let hardpoint = hardpoint.and_then(|n| self.node_offset(id, n)).map(|o| centre + o);
        // Armada I's single pool is its shields (`a1_pool_up`): beams end on the ellipsoid and raise no flare.
        let shields_up = u.shields.iter().any(|s| s[0].to_f32() > 0.0) || self.content.as_ref().is_some_and(|c| stock_shield_hits::a1_pool_up(&c.0, link.curr(), u, 0.0));
        let shield_scale = self.content.as_ref().map_or(1.0, |c| stock_shield_hits::shield_collision_scale(c.0.profile(), c.0.unit(u.def)));
        Some(Body { centre, heading, a1_rotation, radius, shield_hull: shield_hull.copied(), shields_up, planet, hardpoint, shield_scale })
    }

    /// Every scale effect `id` is drawn at this frame, per axis (`render::units::shield_drawn_scale`).
    fn shield_drawn_scale(&self, id: EntityId) -> Option<Vec3> {
        self.ents.as_ref().and_then(|m| m.0.get(&id)).and_then(|e| crate::render::units::shield_drawn_scale(self.drawn.get(*e).ok()))
    }

    /// The factor on `id`'s shield caps beyond the ellipsoid fit, per cap axis, from the scale effects it is drawn at
    /// this frame ([`super::stock_shield_hits::shield_draw_scale`]).
    pub(super) fn shield_draw_scale(&self, link: &SimLink, id: EntityId) -> Vec3 {
        let drawn = self.shield_drawn_scale(id);
        let Some(content) = self.content.as_ref() else { return drawn.unwrap_or(Vec3::ONE) };
        let def = link.curr().unit(id).and_then(|u| content.0.unit(u.def));
        super::stock_shield_hits::shield_draw_scale(content.0.profile(), def, drawn)
    }

    /// The factor on `id`'s shields-down bands and special bubbles: the same shell as its caps
    /// ([`super::stock_shield_hits::shield_shell_scale`]).
    pub(super) fn shield_shell_scale(&self, link: &SimLink, id: EntityId) -> Vec3 {
        let drawn = self.shield_drawn_scale(id);
        let Some(content) = self.content.as_ref() else { return drawn.unwrap_or(Vec3::ONE) };
        let def = link.curr().unit(id).and_then(|u| content.0.unit(u.def));
        super::stock_shield_hits::shield_shell_scale(content.0.profile(), &content.0.rules().shots, def, drawn)
    }

    pub(super) fn native_muzzle(&self, link: &SimLink, shooter: EntityId, slot: u8) -> Option<Vec3> {
        let content = self.content.as_deref()?;
        sta_sim::combat::muzzle::in_view(&content.0, link.real_curr(), shooter, slot)
            .map(|at| to_bevy(at.to_f32()))
    }

    /// Resolve the target hardpoint node for a shot at `target` (the simulation's `roll.aim` if present, else the
    /// listed node of the rolled hit location nearest to `muzzle`). Shared by stock shots and tractor model beams.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn resolve_target_node(
        &self,
        link: &SimLink,
        content: &sta_content::ContentDb,
        target: &Target,
        to: Vec3,
        muzzle: Vec3,
        seed: f32,
        roll: ShotRoll,
    ) -> Option<Entity> {
        let Target::Entity(id) = target else { return None };
        let d = link.curr().unit(*id).or_else(|| link.prev().unit(*id)).and_then(|u| content.unit(u.def))?;
        use sta_content::target_hardpoints::{aim_names, location_by_weights, AimLocation};
        // The location the sim rolled when the shot was made; without one (no casualty
        // model for this shot) the shot hash stands in for a roll (0 to 100).
        let at = roll.location.and_then(AimLocation::from_index).unwrap_or_else(|| {
            location_by_weights(d, f64::from(seed) / 10.24 * 100.0)
        });
        let names = aim_names(&d.stats, content.profile(), at);
        // The aim node the simulation chose; without it the one nearest the muzzle.
        if let Some(aim) = roll.aim {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            return self.listed_node(*id, &names, aim).map(|(node, _)| node);
        }
        names
            .iter()
            .filter(|n| !n.is_empty())
            .filter_map(|name| {
                let node = self.find_node(*id, name)?;
                Some((node, (to + self.node_offset(*id, node)?).distance_squared(muzzle)))
            })
            .fold(None, |best: Option<(Entity, f32)>, next| match best {
                Some(best) if best.1 <= next.1 => Some(best),
                _ => Some(next),
            })
            .map(|(node, _)| node)
    }

    /// Spawn the stock drawing of a shot, if its weapon has one under this look. False: the caller
    /// draws what it draws today.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn try_spawn(
        &self,
        cmds: &mut Commands,
        link: &SimLink,
        clock: &AnimClock,
        offsets: &Option<Res<crate::render::mining::VisualOffsets>>,
        def: &WeaponDef,
        shooter: EntityId,
        weapon: ContentKey,
        hardpoint: u8,
        target: &Target,
        chosen_muzzle: Option<(Entity, Vec3)>,
        roll: ShotRoll,
    ) -> bool {
        let (Some(tables), Some(content)) = (self.tables.as_deref(), self.content.as_deref()) else { return false };
        let Some(spec) = stock_spec_in(self.look(), content.0.profile(), def, &tables.0) else { return false };
        let class = drawing_class(def);
        let special = special_look(content.0.profile(), class);
        let timeline = special.map_or(BeamTimeline::Phaser, |s| s.timeline);
        let sustained_slot = super::weapons::sustained_slot(&content.0, link, def, shooter, hardpoint);
        let alpha = clock.alpha();
        // A shot at nothing in particular has no end to reach: today's drawing.
        let (to, pinned) = match target {
            Target::Entity(id) => match point(link, *id, alpha) {
                Some(p) => (p + shifted(offsets, *id), false),
                None => match link.prev().unit(*id) {
                    Some(u) => (to_bevy(u.pos.to_f32()), true),
                    None => return false,
                },
            },
            Target::Point(p) => (to_bevy(p.to_f32()), false),
            _ => return false,
        };
        let Some(shooter_view) = link.curr().unit(shooter) else { return false };
        let Some(from) = point(link, shooter, alpha).map(|p| p + shifted(offsets, shooter)) else { return false };
        let a1_attachment = match target {
            Target::Entity(id) if spec.path == ShotPath::Ribbon => {
                link.real_curr().beams_at(shooter, weapon, *id)
                    .filter_map(|beam| beam.attachment.filter(|at| at.mount == hardpoint).map(|at| (at, beam.ends)))
                    .min_by_key(|&(_, ends)| ends.saturating_sub(def.duration).abs_diff(clock.tick()))
            }
            _ => None,
        };
        let muzzle_node = chosen_muzzle.or_else(|| content.0.unit(shooter_view.def)
            .and_then(|unit| self.muzzle_offset(shooter, unit, hardpoint)));
        let (node, offset) = muzzle_node.map_or((None, Vec3::ZERO), |(node, offset)| (Some(node), offset));
        let native_muzzle = self.native_muzzle(link, shooter, hardpoint);
        let muzzle = native_muzzle.map_or_else(
            || from + a1_attachment.map_or(offset, |(at, _)| beam_offset(at.muzzle, link, shooter, alpha)),
            |at| at + shifted(offsets, shooter),
        );
        let seed = shot_seed(shooter, weapon, clock.tick());
        let target_node = if a1_attachment.is_none() {
            self.resolve_target_node(link, &content.0, target, to, muzzle, seed, roll)
        } else {
            None
        };
        let colour = if content.0.rules().shots.team_colour() && takes_team_colour(class) {
            crate::shared::team_colours::owner_hull_colour(self.teams.as_deref(), self.map_teams.as_deref(), shooter_view.owner).map_or(Vec3::ONE, |c| {
                let l = c.to_linear();
                Vec3::new(l.red, l.green, l.blue)
            })
        } else {
            Vec3::ONE
        };
        // A micro drain whose `lifeSpan` gives no tick expires before it is drawn ([`model_spec`]).
        if class == MICRO_CLASS && spec.path == ShotPath::Model && spec.life <= 0.0 {
            return true;
        }
        let per_tick = def.shot_speed.to_f32() / TICK_HZ as f32;
        let flight = if per_tick > 0.0 { (muzzle.distance(to) / per_tick).ceil().max(1.0) } else { 1.0 };
        let model_flight = match class {
            MICRO_CLASS if spec.path == ShotPath::Model => {
                let aim = match target {
                    Target::Entity(id) => self.body(link, *id, alpha, offsets, target_node).map_or(to, |b| b.hardpoint.unwrap_or(b.centre)),
                    _ => to,
                };
                ModelFlight::Seek { at: muzzle, dir: (aim - muzzle).normalize_or(Vec3::Z), age: 0.0, last_to: None, lost: false }
            }
            TRANSWARP_DRIVE_CLASS if spec.path == ShotPath::Model => {
                let initial = match def.a2_special.map(|s| s.effect) {
                    Some(sta_content::A2Effect::TranswarpDrive { initial }) => initial.to_f32(),
                    _ => 0.0,
                };
                let forward = model_rotation(link, shooter, alpha)
                    .map(|rot| rot * Vec3::NEG_Z)
                    .unwrap_or_else(|| Vec3::new(shooter_view.heading.0.to_f32(), 0.0, -shooter_view.heading.1.to_f32()).normalize_or(Vec3::NEG_Z));
                let at = from + forward * initial;
                // Under the Fleet Operations hooks the destination is the target object's place when there is one,
                // else the target point; stock Armada II uses the target point only, which an object launch leaves
                // at the world origin (read from the executable and hooks, static).
                let dest = match target {
                    Target::Point(_) => Some(to),
                    Target::Entity(_) if content.0.profile().has_fo_hook() => Some(to),
                    Target::Entity(_) => Some(to_bevy([0.0; 3])),
                    _ => None,
                };
                let dir = dest.and_then(|d| (d - at).try_normalize()).unwrap_or(forward);
                ModelFlight::Fixed { at, dir }
            }
            COMMANDO_CLASS if spec.path == ShotPath::Model => ModelFlight::Homing { at: muzzle, dir: (to - muzzle).normalize_or(Vec3::NEG_Z), age: 0.0 },
            _ => ModelFlight::TargetLerp,
        };
        let life = match spec.path {
            ShotPath::Ribbon => ribbon_life(timeline, sustained_slot.is_some(), def.duration, spec.life),
            ShotPath::Model if !matches!(model_flight, ModelFlight::TargetLerp) && spec.life > 0.0 => (spec.life * TICK_HZ as f32).max(1.0),
            _ => flight,
        };
        let miss = content.0.rules().shots.beam_miss_lifetime.map(|m| m.to_f32() * TICK_HZ as f32);
        let ribbon = spec.path == ShotPath::Ribbon;
        // A beam's flares (`stock_flares`): the muzzle flare of a class that carries `flareSprite`, the impact flare.
        let muzzle_flare = def
            .look
            .flare
            .as_ref()
            .filter(|f| ribbon && has_muzzle_flare(drawing_class(def)) && self.flare_sprite_usable(&f.sprite))
            .map(|f| FlareSpec { sprite: f.sprite.to_ascii_lowercase(), half: spec.radius * f.radius_multiplier, life: stock_flares::muzzle_life(spec.life, spec.travel) * TICK_HZ as f32 });
        // Only the beams on the phaser's timeline raise an impact flare or a shield cap when they arrive (read from the
        // executable, static): the other special ribbons arrive with nothing.
        let phaser_timeline = timeline == BeamTimeline::Phaser;
        let impact_flare = (ribbon && phaser_timeline).then(|| stock_flares::impact_spec(def, spec.radius)).flatten().filter(|f| self.flare_sprite_usable(&f.sprite));
        // A beam that ends where its target was is drawn to that place, whatever the target does next.
        let fixed_end = special.is_some_and(|s| s.fixed_end);
        let mut shot = cmds.spawn(StockShot {
            path: spec.path,
            shooter,
            weapon,
            target: *target,
            fired: clock.tick(),
            life,
            sprite: spec.sprite.to_ascii_lowercase(),
            radius: spec.radius,
            length: spec.length,
            colour,
            own_blend: spec.path == ShotPath::Sprite && is_hook_torpedo(content.0.profile(), def),
            light: def.look.light.clone(),
            origin: muzzle,
            travel: spec.travel,
            range: def.range.to_f32(),
            ignore_shield: def.base.ignore_shield.unwrap_or(false) || special.is_some_and(|s| s.skips_shield),
            beneficial: def.base.beneficial == Some(true),
            miss,
            node,
            native_mount: native_muzzle.map(|_| hardpoint),
            target_node,
            a1_attachment,
            muzzle,
            per_tick,
            to,
            last_body: (pinned || fixed_end).then(|| Body::point(to)),
            last_end: to,
            shield_end: to,
            pinned: pinned || fixed_end,
            muzzle_flare,
            impact_flare,
            arrived: !phaser_timeline,
            hook_explosion: spec.path == ShotPath::Ribbon && phaser_timeline && def.look.impact_duration.is_some() && def.hull_impact.is_some(),
            flown: spec.path != ShotPath::Ribbon && (sta_sim::combat::flight::flies(content.0.profile(), content.0.weapon_features(def), def)
                    || def.ground_ordnance.is_some() && matches!(target, Target::Point(_)) && sta_sim::specials::follows_artillery(content.0.profile())),
            bound: None,
            start_distance: 0.0,
            progress: 0.0,
            muzzle_offset: Vec3::ZERO,
            aim_offset: Vec3::ZERO,
            unbound_fallback: false,
            end_height: None,
            sim_lost: false,
            colour_from: special.map_or(ShotColour::Sprite, |s| s.colour),
            fixed_end,
            end_on_shield: special.is_some_and(|s| s.end_on_shield),
            sustained_slot: sustained_slot.filter(|_| ribbon && !phaser_timeline),
            model_flight,
            geom: Geom::None,
            hidden_shooter: !self.client_draws(shooter),
        });
        // A model shot carries its model (spawned by `a1::attach_models`, the units' model code), placed and shown by
        // [`pose_models`].
        if let Some(name) = spec.model {
            let spawn_at = match model_flight {
                ModelFlight::Fixed { at, .. } => at,
                _ => muzzle,
            };
            shot.insert((super::a1::OrdnanceModel { name, field: None }, Transform::from_translation(spawn_at), Visibility::Hidden));
        }
        true
    }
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
    mut q: Query<(Entity, &mut StockShot)>,
    (mut explosions, mut built): (Option<ResMut<super::stock_explosions::ExplosionQueue>>, MessageWriter<super::stock_explosions::BeamImpactBuilt>),
) {
    let alpha = clock.alpha();
    let now_ticks = clock.now() * TICK_HZ as f64;
    points.0.clear();
    let mut hull_hits = Vec::new();
    let mut matched: Vec<Entity> = Vec::new();
    // The earliest matching shot in flight has arrived (one hit takes one shot: a shot already matched this frame is
    // not matched again).
    for ev in msgs.read().map(|m| &m.0) {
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
                if hull.to_f32() > 0.0
                    && let Ok((_, s)) = q.get(e)
                    && let Some(body) = ctx.body(&link, *target, alpha, &offsets, s.target_node)
                {
                    points.0.push((*by, *weapon, *target, s.aim(&body)));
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
            cmds.entity(e).try_despawn();
            continue;
        }
        // A special beam ends the moment its special stops (a toggled one is drawn for no longer; one drawn for its
        // `lifeSpan` ends sooner when the special does; read from the executable, static).
        if s.sustained_slot.is_some_and(|slot| !sta_sim::specials::a1_special_active(link.curr(), s.shooter, slot)) {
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
                // Shield inversion ends on the target's shield shape every tick, whatever its shields' level and
                // `ignoreShield` (read from the executable, static); its start stays on the firing hardpoint.
                if s.end_on_shield {
                    beam_end(start, &Body { shields_up: true, ..body }, false)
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
            s.origin = start;
            s.geom = Geom::Segment { a, b };
        } else {
            // Straight at the aim point on the target's live body, as the other shots fly (the sim hits on arrival): the
            // hull node chosen for the shot, so the shot ends where its hull-hit spark is drawn (`StockShot::aim`).
            let to = match s.target {
                Target::Entity(id) => match ctx.body(&link, id, alpha, &offsets, s.target_node) {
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
            s.geom = match s.path {
                ShotPath::Sprite => Geom::Billboard { c: pos },
                ShotPath::Model => Geom::Model { c: pos, dir },
                _ => {
                    let (head, tail) = streak_ends(s.muzzle, dir, pos + dir * s.per_tick, s.length);
                    Geom::Segment { a: head, b: tail }
                }
            };
        }
        // #1145: a shot of a shooter the client does not draw is drawn only while it is over ground in sight.
        if s.hidden_shooter {
            let head = match s.geom {
                Geom::Billboard { c } | Geom::Model { c, .. } => c,
                Geom::Segment { a, .. } if s.path != ShotPath::Ribbon => a,
                _ => s.muzzle,
            };
            if !ctx.ground_in_sight(head) {
                s.geom = Geom::None;
            }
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

/// The entities [`clear`] drops: shots and flares.
type OfTheMatch = Or<(With<StockShot>, With<Flare>)>;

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
    if profile == sta_content::Profile::Sta2Classic || profile.has_fo_hook() { STORED_TINT } else { 0.0 }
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

/// The shader's blend code (`flags.w` of [`ShotParams`]) for a sprite of `blend`: 0 additive, 1 alpha blended, 2 cut
/// out at half alpha.
pub fn blend_code(blend: SpriteBlend) -> f32 {
    match blend {
        SpriteBlend::Add => 0.0,
        SpriteBlend::Alpha => 1.0,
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
        fill_batch_mesh(&mut m, vec![[0.0; 3]; 3], vec![[0.0; 2]; 3], vec![[1.0; 4]; 3], vec![0, 1, 2]);
        assert!(missing_attributes(&m).is_empty());
    }
}

impl Material for StockShotMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(AssetPath::parse("embedded://sta64_render/render/fx/stock_shots.wesl").into_owned())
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
/// screen-aligned square of half size `half`, white, batched with the shots of its sprite.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct PoseSprite {
    /// The sprite's name, lower case.
    pub sprite: String,
    pub at: Vec3,
    pub half: f32,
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
    }
}

/// A batch key's sprite name and the blend its shots are drawn with ([`blend_key`]).
fn split_blend_key(key: &str) -> (&str, SpriteBlend) {
    if let Some(name) = key.strip_suffix(BLENDED) {
        (name, SpriteBlend::Alpha)
    } else if let Some(name) = key.strip_suffix(CUT_OUT) {
        (name, SpriteBlend::Cut)
    } else {
        (key, SpriteBlend::Add)
    }
}

const BLENDED: char = '\u{2}';
const CUT_OUT: char = '\u{3}';

/// One batch per sprite: all its live shots in one mesh, rebuilt every frame.
#[derive(Resource, Default)]
pub struct ShotBatches {
    map: BTreeMap<String, Batch>,
}

#[derive(Default)]
struct Geo {
    pos: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Geo {
    fn quad(&mut self, corners: [Vec3; 4], u_end: f32, colour: Vec3) {
        self.quad_in(corners, [0.0, 0.0, u_end, 1.0], colour);
    }

    /// A quad whose texture coordinates span `[u, v, width, height]`.
    fn quad_in(&mut self, corners: [Vec3; 4], [u, v, w, h]: [f32; 4], colour: Vec3) {
        let base = self.pos.len() as u32;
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

/// One quad per live shot, shown flare and posed sprite, by sprite: the shots' own geometry (a ribbon or streak
/// from its texture's start to its end, a screen-aligned square for a sprite, a flare or a posed sprite).
fn lay_out<'a>(shots: impl Iterator<Item = &'a StockShot>, flares: impl Iterator<Item = &'a Flare>, poses: impl Iterator<Item = &'a PoseSprite>, sprites: &ShotSprites, eye: Vec3, right: Vec3, up: Vec3) -> BTreeMap<String, Geo> {
    let mut geo: BTreeMap<String, Geo> = BTreeMap::new();
    for s in shots {
        let Some(sprite) = sprites.get_lower(&s.sprite) else { continue };
        let key = if s.own_blend { blend_key(&s.sprite, sprite.blend) } else { s.sprite.clone() };
        let g = geo.entry(key).or_default();
        match s.geom {
            Geom::Segment { a, b } => {
                let u_end = if s.path == ShotPath::Ribbon && sprite.tile_u { a.distance(b) / sprite.rect_width } else { 1.0 };
                g.quad(ribbon_corners(eye, a, b, s.radius), u_end, s.colour);
            }
            Geom::Billboard { c } => g.quad(billboard_corners(c, right, up, s.radius), 1.0, s.colour),
            Geom::Model { .. } | Geom::None => {}
        }
    }
    for f in flares.filter(|f| f.shown) {
        if sprites.get_lower(&f.sprite).is_some() {
            geo.entry(f.sprite.clone()).or_default().quad(billboard_corners(f.at, right, up, f.half), 1.0, f.colour);
        }
    }
    for p in poses {
        let Some(sprite) = sprites.get_lower(&p.sprite) else { continue };
        let corners = billboard_corners(p.at, right, up, p.half);
        match p.anim {
            Some(t) => geo.entry(own_clock_key(&p.sprite)).or_default().quad_in(corners, sprite.rect_at(t), Vec3::ONE),
            None => geo.entry(p.sprite.clone()).or_default().quad(corners, 1.0, Vec3::ONE),
        }
    }
    geo
}

/// Lay the frame's shots out in their sprites' meshes.
#[allow(clippy::too_many_arguments)]
fn draw_shots(
    mut cmds: Commands,
    clock: Res<AnimClock>,
    sprites: Res<ShotSprites>,
    camera: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    shots: Query<&StockShot>,
    flares: Query<&Flare>,
    poses: Query<&PoseSprite>,
    mut batches: ResMut<ShotBatches>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StockShotMaterial>>,
    mut loader: crate::render::textures::LoaderParams,
    mut missing: Local<BTreeSet<String>>,
) {
    let Ok(cam) = camera.single() else { return };
    let (eye, right, up) = (cam.translation(), cam.right().as_vec3(), cam.up().as_vec3());
    let t = clock.now() as f32;
    let mut geo = lay_out(shots.iter(), flares.iter(), poses.iter(), &sprites, eye, right, up);
    for k in batches.map.keys().cloned().collect::<Vec<_>>() {
        geo.entry(k).or_default();
    }
    for (key, g) in geo {
        let own_clock = key.ends_with(OWN_CLOCK);
        let (name, blend) = split_blend_key(key.trim_end_matches(OWN_CLOCK));
        let Some(sprite) = sprites.get(name) else { continue };
        if !batches.map.contains_key(&key) {
            if g.idx.is_empty() {
                continue;
            }
            let Some(texture) = loader.loader().colour(&sprite.texture, false) else {
                if missing.insert(key.clone()) {
                    warn!("stock shot sprite {key}: its texture is not in the mounted files");
                }
                continue;
            };
            let material = mats.add(StockShotMaterial { params: ShotParams::default(), texture });
            let mesh = meshes.add(Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()));
            let entity = cmds
                .spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), Transform::IDENTITY, bevy::camera::visibility::NoFrustumCulling, Visibility::Hidden))
                .id();
            batches.map.insert(key.clone(), Batch { mesh, material, entity });
        }
        let b = &batches.map[&key];
        // The flipbook frame is the sprite's, shared by every shot of it, on the game clock.
        // Sprites on their own clock carry their frame in their vertices.
        let params = if own_clock {
            ShotParams { rect: Vec4::new(0.0, 0.0, 1.0, 1.0), flags: Vec4::ZERO, tint: Vec4::ONE }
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
        let centre = g.pos.iter().fold(Vec3::ZERO, |a, p| a + Vec3::from(*p)) / g.pos.len() as f32;
        let pos: Vec<[f32; 3]> = g.pos.iter().map(|p| (Vec3::from(*p) - centre).to_array()).collect();
        cmds.entity(b.entity).try_insert((Visibility::Inherited, Transform::from_translation(centre)));
        if let Some(mut m) = meshes.get_mut(&b.mesh) {
            fill_batch_mesh(&mut m, pos, g.uv, g.col, g.idx);
        }
    }
}

/// Give a batch's mesh everything the material's fragment stage reads (position, normal, uv, colour) and its indices.
fn fill_batch_mesh(m: &mut Mesh, pos: Vec<[f32; 3]>, uv: Vec<[f32; 2]>, col: Vec<[f32; 4]>, idx: Vec<u32>) {
    let normals = vec![[0.0, 0.0, 1.0]; pos.len()];
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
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
        app.init_resource::<ShieldCapQueue>().init_resource::<super::stock_hull_hits::HullHitPoints>();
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
        app.add_plugins(MaterialPlugin::<StockShotMaterial>::default());
    }
}

#[cfg(test)]
#[path = "stock_shots_tests.rs"]
mod tests;
#[cfg(test)]
mod rules_tests;
