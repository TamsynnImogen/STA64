//! What a weapon draws: which ordnance classes have a stock drawing, on which path, and the sizes and times its data
//! gives (the parent module has the rules of each drawing).

use bevy::prelude::*;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_assets::spr_anim::{self, SpriteBlend};
use sta_content::WeaponDef;
use sta_sim::{TICK_HZ, Tick};

use super::rules::{a_commando_team_flies_as_its_model, special_classes_have_looks};
use super::ShieldBeam;
use crate::render::profile::RenderProfile;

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
    /// The beam ends on the target's shield shape whatever its shields' level and the ordnance's `ignoreShield`, with
    /// shield effects that stand at its ends.
    pub shield_beam: Option<ShieldBeam>,
    /// The ordnance, and with it its light, stays at the firing hardpoint while the special runs, after its ribbon is
    /// gone.
    pub light_stays: bool,
}

impl SpecialLook {
    pub(super) const fn new(path: ShotPath, timeline: BeamTimeline) -> SpecialLook {
        SpecialLook { path, timeline, colour: ShotColour::Sprite, fixed_end: false, skips_shield: false, shield_beam: None, light_stays: false }
    }
}

// The Armada II engine's special-weapon ordnance class labels with a sprite drawing of their own (read from the
// executable, static; the same code in FO 3.x, FO 4 and Roots, whose hooks patch none of it). Code constants only.
pub(super) const ULTRITIUM_BEAM_CLASS: &str = "utribeam";
pub(super) const POINT_DEFENCE_BEAM_CLASS: &str = "pdlbeam";
pub(super) const COLONY_BEAM_CLASS: &str = "colonybm";
pub(super) const PSIONIC_DISRUPTION_CLASS: &str = "psidisrupt";
pub(super) const CLAIRVOYANT_LINK_CLASS: &str = "cvoyantlink";
pub(super) const REMODULATION_CLASS: &str = "remodulation";
pub(super) const PSYCHONIC_BLAST_CLASS: &str = "psychonicblast";
pub(super) const ACCELERATOR_CANNON_CLASS: &str = "accelcannon";
pub(super) const ENERGY_SHIELD_CONVERTER_CLASS: &str = "esconverter";
pub(super) const SHIELD_INVERSION_CLASS: &str = "shieldinv";
pub(super) const ION_STORM_CLASS: &str = "ionstorm_tp";
pub(super) const NEBULA_FLUX_CLASS: &str = "nebulaflux";
pub(super) const OVERRIDE_CLASS: &str = "override";
pub(super) const SHIP_COPIER_CLASS: &str = "manheimeffect";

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
///     its target's shield fraction) and shield inversion (coloured from the shooter's own), both from the firing
///     hardpoint to the target's shield shape whatever the shields do ([`ShieldBeam`]);
/// - a pulse streak, as the pulse phaser's: the ion storm's and the nebula flux's shots and the repulsion field's;
/// - a screen-aligned square of half size `Radius` while it flies: the override shot, and the ship copier's. Only a
///   copier's shot that missed is drawn from here; the others have their row in the view (`a1.rs`).
pub fn special_look(profile: sta_content::Profile, class: &str) -> Option<SpecialLook> {
    use BeamTimeline::{Constant, Phaser, Toggled};
    if !special_classes_have_looks(profile) {
        return None;
    }
    let ribbon = |timeline| SpecialLook::new(ShotPath::Ribbon, timeline);
    Some(match class {
        REMODULATION_CLASS | PSYCHONIC_BLAST_CLASS => ribbon(Phaser),
        ULTRITIUM_BEAM_CLASS | POINT_DEFENCE_BEAM_CLASS => SpecialLook { fixed_end: true, ..ribbon(Constant) },
        COLONY_BEAM_CLASS => ribbon(Constant),
        PSIONIC_DISRUPTION_CLASS | CLAIRVOYANT_LINK_CLASS => SpecialLook { skips_shield: true, light_stays: true, ..ribbon(Constant) },
        ACCELERATOR_CANNON_CLASS => ribbon(Toggled),
        ENERGY_SHIELD_CONVERTER_CLASS => SpecialLook { colour: ShotColour::TargetShields, shield_beam: Some(ShieldBeam::Converter), ..ribbon(Toggled) },
        SHIELD_INVERSION_CLASS => SpecialLook { colour: ShotColour::OwnerShields, shield_beam: Some(ShieldBeam::Inversion), ..ribbon(Toggled) },
        REPULSION_FIELD_CLASS | ION_STORM_CLASS | NEBULA_FLUX_CLASS => SpecialLook::new(ShotPath::Streak, Phaser),
        OVERRIDE_CLASS | SHIP_COPIER_CLASS => SpecialLook::new(ShotPath::Sprite, Phaser),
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
/// and [`COMMANDO_CLASS`]), or `None` for any other class, a game outside the Armada II family (Armada I draws the
/// commando team the same way; read from the executable, static), or an ordnance without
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
///   flight, heading at its target's aim point each step at `shotSpeed` and stopped by a raised shield on the way, until
///   `lifeSpan` or the hit (read from the
///   executable, static); after the hit `commando_fall` draws it.
/// - **Transwarp drive** (`transwarpdrive`): its `shotGeometry` model at unit scale, `initialDistance` ahead of the
///   shooter, facing the destination, for `lifeSpan`. Under the Fleet Operations hooks the destination is the target
///   object's place when there is one, else the target point; stock Armada II faces the world origin for an object
///   launch (read from the executable and the hooks, static).
pub fn model_spec(profile: sta_content::Profile, def: &WeaponDef) -> Option<ShotSpec> {
    let class = drawing_class(def);
    let drawn = match class {
        COMMANDO_CLASS => a_commando_team_flies_as_its_model(profile),
        MICRO_CLASS | TRANSWARP_DRIVE_CLASS => special_classes_have_looks(profile),
        _ => false,
    };
    if !drawn {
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
pub(super) fn is_hook_torpedo(profile: sta_content::Profile, def: &WeaponDef) -> bool {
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
