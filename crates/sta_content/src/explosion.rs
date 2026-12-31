//! Explosion definitions (#1153, plan step R2): what the explosion ODFs a unit names through
//! `fireball` and `selfDestruct` say, and the chunk settings of `ART_CFG.h`, as typed data on
//! the content database. The Stock look's explosion (`sta64`, `render/fx/stock_explosions.rs`) reads
//! the explosion and shockwave definitions; the chunks are not drawn yet.
//!
//! Presentation only: not part of the content digest, because nothing in the sim reads this
//! table (ADR 0004 D10; the self-destruct blast damage keys are in the digest already, through
//! [`crate::SelfDestructBlast`]). Any explosion key the sim later reads enters the digest then
//! (ADR 0004 D10), with goldens regenerated and the `full-ci` label.
//!
//! A key that is absent stays `None` in the fields, which say what the ODF sets; the accessors
//! ([`ExplosionDef::life`], [`ShockwaveDef::growth`] and the others) apply the engine's value for an
//! absent key (read from the executable, static; the same in every game). The default explosion for a
//! unit that names none and the defaults for absent chunk keys are known at the same grade and are not
//! implemented yet.
//!
//! Evidence grades in the doc comments: "data" is a key the ODF class defines, "static" is read
//! from the executable, static; "inferred" and "not measured" are as stated. Profile rules
//! (ADR 0004 D4/D5) are those of every ODF consumer:
//! [`crate::odf::resolve_for_profile`], so includes and the first-assignment rule of the mounted
//! profile apply.

use std::collections::BTreeMap;

use sta_assets::cfg_h::CfgH;
use sta_core::Fixed;

use crate::odf::{resolve_for_profile, stem, words, Loader, Reader};
use crate::{Profile, Warning};

/// The explosion ODF a unit names: class `fireballexplode` and the other explosion classes.
///
/// The keys are read from every class; which classes use which key is established for
/// `fireballexplode` (static) and for the Fleet Operations hooks' `rumbleexplode`, which derives
/// from it ([`RumbleDef`]; read from the hooks, static).
#[derive(Debug, Clone, PartialEq)]
pub struct ExplosionDef {
    /// The ODF's name, lower case, no folder, no extension.
    pub name: String,
    /// `classLabel`, lower case; empty when the ODF has none.
    pub class: String,
    /// `explSound`: the sound played once at the explosion's first tick, whoever spawned it (read from the
    /// executable, static). The death and impact sounds are this key of the explosion they spawn.
    pub sound: Option<String>,
    /// `dbName`: the model of the sprite cluster the fireball plays (data; its use: static).
    pub model: Option<String>,
    /// `length`: seconds (data). The fireball lives this long (static).
    pub length: Option<Fixed>,
    /// `shockwave`: the shockwave ODF started after the delay (data; static). `null` is kept
    /// as written; [`ExplosionTable::shockwave`] resolves a real name.
    pub shockwave: Option<String>,
    /// `shockwaveDelay`: seconds after the start before the shockwave is made (static).
    pub shockwave_delay: Option<Fixed>,
    /// `shockwaveMinimum`: the size the craft's radius must exceed for a shockwave (static).
    pub shockwave_minimum: Option<Fixed>,
    /// The rumble keys of a `rumbleexplode` under the Fleet Operations hooks; `None` for every
    /// other class and in the profiles without the hooks, whose engines have no such class (read
    /// from the executables and the hooks, static).
    pub rumble: Option<RumbleDef>,
}

/// A rumble explosion's own keys (class `rumbleexplode`, Fleet Operations hooks; read from the
/// hooks, static). A key that is absent stays `None`; the accessors apply the hook's zero.
///
/// Presentation only: the camera shake draws on the client's own random numbers, never the sim's
/// (the hook calls the engine's non-synchronised generator), and nothing here enters the digest.
/// `createObject` (the object the hook builds at the explosion) is not read: that object is a
/// game object with its own weapons, a sim matter.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RumbleDef {
    /// `rumbleArea`: the distance over which the shake falls to nothing (world units).
    pub area: Option<Fixed>,
    /// `rumbleDuration`: seconds the shake lasts.
    pub duration: Option<Fixed>,
    /// `rumbleStrength`: an integer; each frame's step on an axis is drawn from `0..strength`.
    pub strength: Option<i32>,
    /// `rootNode`: nonzero places the explosion at the target's root, zero at the hit node.
    pub root_node: Option<bool>,
}

impl RumbleDef {
    /// `rumbleArea`, else zero.
    pub fn area(&self) -> Fixed {
        self.area.unwrap_or(Fixed::ZERO)
    }

    /// `rumbleDuration`, else zero.
    pub fn duration(&self) -> Fixed {
        self.duration.unwrap_or(Fixed::ZERO)
    }

    /// `rumbleStrength`, else zero.
    pub fn strength(&self) -> i32 {
        self.strength.unwrap_or(0)
    }

    /// `rootNode`, else off: the explosion goes to the hit node when there is one.
    pub fn at_root(&self) -> bool {
        self.root_node.unwrap_or(false)
    }

    /// Whether it shakes the camera at all: a positive strength and duration (read from the hooks, static).
    pub fn shakes(&self) -> bool {
        self.strength() > 0 && self.duration() > Fixed::ZERO
    }
}

/// A shockwave ODF (class `shockwavexplode`, or its omega and arc variants `omegaexplode` and
/// `shockwavecannon`) an explosion names through `shockwave`, or a special weapon builds (#1989).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShockwaveDef {
    /// The ODF's name, lower case, no folder, no extension.
    pub name: String,
    /// `classLabel`, lower case; empty when the ODF has none.
    pub class: String,
    /// `rays`: the number of rays of the ring (data; static).
    pub rays: Option<u32>,
    /// `color`: three components (data). Which slot of the ring it fills and whether scene
    /// light touches it is not measured; the gain applied to it was measured above one, its
    /// factor not separated.
    pub color: Option<[Fixed; 3]>,
    /// `texture`: the ring's texture name (data; static).
    pub texture: Option<String>,
    /// `radiusFactor`: the ring's end size as a multiple of the craft's radius (static).
    pub radius_factor: Option<Fixed>,
    /// `fadeFactor`: the share of the end size from which the ring fades (static). The fade
    /// shape at the end is unresolved (the reading and a measurement disagree; not resolved).
    pub fade_factor: Option<Fixed>,
    /// `rate`: growth in units per second (static; the outer edge measured once).
    pub rate: Option<Fixed>,
    /// `explSound`: the sound the ring plays once when it is made, at the explosion (read from the
    /// executable, static: every explosion class plays it on its first simulate).
    pub sound: Option<String>,
    /// `waveHeight`: the omega ring's height above and below its plane (class `omegaexplode` only;
    /// read from the executable, static).
    pub wave_height: Option<Fixed>,
    /// `topEdgeModifier`: the omega ring's outer edges as a multiple of its base radius (class
    /// `omegaexplode` only; read from the executable, static).
    pub top_edge: Option<Fixed>,
    /// `waveArc`: degrees the arc of a shockwave arc spans about its direction (class
    /// `shockwavecannon` only; read from the executable, static).
    pub arc: Option<Fixed>,
    /// The arc's rays follow the Armada II family's ray table ([`arc_ray_angles`]) instead of an even
    /// spread: set when the mounted profile is of that family (Armada I is not traced; Native keeps
    /// the even spread).
    pub arc_table: bool,
}

/// How a shockwave ODF's ring is drawn, by its class (read from the executable, static).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingShape {
    /// `shockwavexplode`, and any other class: the plain ring.
    Ring,
    /// `omegaexplode`: four concentric rings, each a band up and a band down.
    Omega,
    /// `shockwavecannon`: the ring's rays spread over `waveArc` about its direction.
    Arc,
}

// The engine's values for an explosion or shockwave key the ODF (with its includes) does not set: the
// defaults the explosion classes' default prototype holds (read from the executable, static; the same in
// Armada I, Armada II and the engine every Fleet Operations build runs).

/// `length` when absent: seconds (read from the executable, static).
const DEFAULT_LENGTH: f64 = 1.0;
/// `dbName` when absent: the explosion model the engine falls back to, a file of the player's install
/// (read from the executable, static).
const DEFAULT_MODEL: &str = "xplode";
/// `rays` when absent (read from the executable, static).
pub(crate) const DEFAULT_RAYS: u32 = 10;
/// `color` when absent: each component (read from the executable, static).
const DEFAULT_COLOR: f64 = 0.5;
/// `texture` when absent: the ring texture the engine falls back to, a file of the player's install
/// (read from the executable, static).
const DEFAULT_TEXTURE: &str = "wselfdes";
/// `radiusFactor` when absent (read from the executable, static).
const DEFAULT_RADIUS_FACTOR: f64 = 4.0;
/// `fadeFactor` when absent (read from the executable, static).
const DEFAULT_FADE_FACTOR: f64 = 0.8;
/// `rate` when absent: units per second (read from the executable, static).
const DEFAULT_RATE: f64 = 10.0;
/// `waveHeight` of an omega ring when absent (read from the executable, static).
const DEFAULT_WAVE_HEIGHT: f64 = 30.0;
/// `topEdgeModifier` of an omega ring when absent (read from the executable, static).
const DEFAULT_TOP_EDGE: f64 = 1.0;
/// `waveArc` of a shockwave arc when absent, degrees (read from the executable, static).
const DEFAULT_ARC: f64 = 90.0;

impl ExplosionDef {
    /// How long the fireball lives, seconds: `length`, else the engine's 1.0 (read from the executable, static).
    pub fn life(&self) -> Fixed {
        self.length.unwrap_or_else(|| Fixed::from_f64(DEFAULT_LENGTH))
    }

    /// The fireball's model: `dbName`, else the engine's default model (read from the executable, static).
    pub fn model_name(&self) -> &str {
        self.model.as_deref().filter(|m| !m.trim().is_empty()).unwrap_or(DEFAULT_MODEL)
    }

    /// Whether it is a shockwave itself, of the plain, omega or arc class.
    pub fn is_ring(&self) -> bool {
        matches!(self.class.as_str(), "shockwavexplode" | "omegaexplode" | "shockwavecannon")
    }

    /// `shockwaveDelay`, else zero (read from the executable, static).
    pub fn delay(&self) -> Fixed {
        self.shockwave_delay.unwrap_or(Fixed::ZERO)
    }

    /// `shockwaveMinimum`, else zero (read from the executable, static).
    pub fn minimum(&self) -> Fixed {
        self.shockwave_minimum.unwrap_or(Fixed::ZERO)
    }
}

impl ShockwaveDef {
    /// `rays`, else the engine's 10 (read from the executable, static).
    pub fn ray_count(&self) -> u32 {
        self.rays.unwrap_or(DEFAULT_RAYS)
    }

    /// `color`, else the engine's mid grey (read from the executable, static).
    pub fn tint(&self) -> [Fixed; 3] {
        self.color.unwrap_or([Fixed::from_f64(DEFAULT_COLOR); 3])
    }

    /// `texture`, else the engine's default ring texture (read from the executable, static).
    pub fn texture_name(&self) -> &str {
        self.texture.as_deref().filter(|t| !t.trim().is_empty()).unwrap_or(DEFAULT_TEXTURE)
    }

    /// `radiusFactor`, else the engine's 4.0 (read from the executable, static).
    pub fn end_factor(&self) -> Fixed {
        self.radius_factor.unwrap_or_else(|| Fixed::from_f64(DEFAULT_RADIUS_FACTOR))
    }

    /// `fadeFactor`, else the engine's 0.8 (read from the executable, static).
    pub fn fade_from(&self) -> Fixed {
        self.fade_factor.unwrap_or_else(|| Fixed::from_f64(DEFAULT_FADE_FACTOR))
    }

    /// `rate`, else the engine's 10.0 units per second (read from the executable, static).
    pub fn growth(&self) -> Fixed {
        self.rate.unwrap_or_else(|| Fixed::from_f64(DEFAULT_RATE))
    }

    /// How the ring is drawn: by `classLabel`.
    pub fn shape(&self) -> RingShape {
        match self.class.as_str() {
            "omegaexplode" => RingShape::Omega,
            "shockwavecannon" => RingShape::Arc,
            _ => RingShape::Ring,
        }
    }

    /// `waveHeight`, else the engine's 30 (read from the executable, static).
    pub fn height(&self) -> Fixed {
        self.wave_height.unwrap_or_else(|| Fixed::from_f64(DEFAULT_WAVE_HEIGHT))
    }

    /// `topEdgeModifier`, else the engine's 1.0 (read from the executable, static).
    pub fn top_edge_factor(&self) -> Fixed {
        self.top_edge.unwrap_or_else(|| Fixed::from_f64(DEFAULT_TOP_EDGE))
    }

    /// `waveArc` in degrees, else the engine's 90 (read from the executable, static).
    pub fn arc_degrees(&self) -> Fixed {
        self.arc.unwrap_or_else(|| Fixed::from_f64(DEFAULT_ARC))
    }

    /// The arc's ray angles, degrees about its direction: the Armada II family's ray table where
    /// [`Self::arc_table`] is set and the table can be built, else `rays` rays spread evenly over the arc
    /// (STA64's).
    pub fn arc_ray_degrees(&self) -> Vec<f32> {
        let (arc, rays) = (self.arc_degrees().to_f32(), self.ray_count());
        if self.arc_table && let Some(angles) = arc_ray_angles(arc, rays) {
            return angles;
        }
        let n = rays.max(1);
        let step = if n > 1 { arc / (n - 1) as f32 } else { 0.0 };
        (0..n).map(|i| -arc / 2.0 + step * i as f32).collect()
    }
}

/// The ray angles, in degrees about the arc's direction, of a shockwave arc (class `shockwavecannon`, the
/// repulsion wave's explosion) as the Armada II family builds them (read from the executables, static; Fleet
/// Operations and Roots unchanged). The class first lays its `rays` rays round the full circle as the plain
/// ring does (ray `j` at `360 j / rays`); the arc then overwrites them from the first: it starts at minus half
/// of `waveArc` cut to a whole number, and each next angle is the previous one plus `waveArc / (rays - 1)`,
/// cut towards zero, while the angle stays within half the arc. An arc that makes fewer angles than rays
/// keeps the ring's angles in the rest; one that makes more keeps the first `rays`. The last ray sets the
/// arc's edges, which the wave's hit test uses ([`arc_edge_degrees`]); the rays shape its mesh.
///
/// `None` where the original never finishes building the class: a step below one degree (an arc of zero
/// included) holds the angle at zero for ever, and fewer than two rays divide by zero or step backwards.
pub fn arc_ray_angles(arc: f32, rays: u32) -> Option<Vec<f32>> {
    if rays < 2 {
        return None;
    }
    let step = arc / (rays - 1) as f32;
    if (step.is_nan() || step < 1.0) && arc >= 0.0 {
        return None;
    }
    let mut angles: Vec<f32> = (0..rays).map(|j| 360.0 * j as f32 / rays as f32).collect();
    let mut angle = (-0.5 * arc).trunc();
    let mut written = 0;
    while angle <= 0.5 * arc && written < angles.len() {
        angles[written] = angle;
        written += 1;
        angle = (angle + step).trunc();
    }
    Some(angles)
}

/// The half-angle, degrees, of the wedge a shockwave arc hits: the last ray's angle turned into
/// `-180..=180`, as an absolute value; the wave also needs the target in front of its direction,
/// so a last ray past the side mirrors back (an edge of `e` past 90 degrees hits as `180 - e`; read
/// from the executables, static). `None` where [`arc_ray_angles`] is.
pub fn arc_edge_degrees(arc: f32, rays: u32) -> Option<f32> {
    let last = *arc_ray_angles(arc, rays)?.last()?;
    let edge = ((last + 180.0).rem_euclid(360.0) - 180.0).abs();
    Some(if edge > 90.0 { 180.0 - edge } else { edge })
}

/// `radiusFactor` and `rate` of a shockwave ODF as the self-destruct blast reads them: the value the ODF sets,
/// else the engine's default (read from the executable, static).
pub(crate) fn blast_defaults(radius_factor: Option<Fixed>, rate: Option<Fixed>) -> (Fixed, Fixed) {
    (radius_factor.unwrap_or_else(|| Fixed::from_f64(DEFAULT_RADIUS_FACTOR)), rate.unwrap_or_else(|| Fixed::from_f64(DEFAULT_RATE)))
}

/// The chunk settings of `ART_CFG.h` (the pieces of a hull flying off a removed craft). A key
/// the file does not set stays `None`; applying the engine's default for it is not implemented
/// yet (the defaults are known at grade "read from the executable, static"). Every key is read
/// when present; the meaning of the values is static, except `density` and `max_lifetime`,
/// whose rule is not checked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChunkCfg {
    /// `ST3D_CHUNK_MANAGER_MAX_CHUNKS`: the cap on live chunks.
    pub max_chunks: Option<u32>,
    /// `ST3D_CHUNK_SIZE_FACTOR`.
    pub size_factor: Option<Fixed>,
    /// `ST3D_CHUNK_LIFETIME_AVG`: seconds.
    pub lifetime_average: Option<Fixed>,
    /// `ST3D_CHUNK_LIFETIME_DEVIATION`: seconds.
    pub lifetime_deviation: Option<Fixed>,
    /// `ST3D_CHUNK_MAX_ANGULAR_VELOCITY`: radians per second.
    pub max_angular_velocity: Option<Fixed>,
    /// `ST3D_CHUNK_MAX_VELOCITY`: units per second.
    pub max_velocity: Option<Fixed>,
    /// `ST3D_CHUNK_DENSITY`: read when present; its rule is not checked (not measured).
    pub density: Option<Fixed>,
    /// `ST3D_CHUNK_MAX_LIFETIME`: seconds, read when present; its rule is not checked (not measured).
    pub max_lifetime: Option<Fixed>,
}

impl ChunkCfg {
    /// The chunk keys of one `ART_CFG.h` (self-includes already expanded). A value that is
    /// not a number warns and stays unset.
    pub fn from_cfg(file: &str, cfg: &CfgH, warnings: &mut Vec<Warning>) -> ChunkCfg {
        let mut num = |key: &str| -> Option<f64> {
            let raw = cfg.raw(key)?;
            match cfg.f32(key) {
                Some(v) if v.is_finite() => Some(f64::from(v).clamp(0.0, 1.0e9)),
                _ => {
                    warnings.push(Warning::new(file, format!("{key} = {raw} is not a number; ignored")));
                    None
                }
            }
        };
        let mut fixed = |key: &str| num(key).map(Fixed::from_f64);
        let density = fixed("ST3D_CHUNK_DENSITY");
        let max_lifetime = fixed("ST3D_CHUNK_MAX_LIFETIME");
        let size_factor = fixed("ST3D_CHUNK_SIZE_FACTOR");
        let lifetime_average = fixed("ST3D_CHUNK_LIFETIME_AVG");
        let lifetime_deviation = fixed("ST3D_CHUNK_LIFETIME_DEVIATION");
        let max_angular_velocity = fixed("ST3D_CHUNK_MAX_ANGULAR_VELOCITY");
        let max_velocity = fixed("ST3D_CHUNK_MAX_VELOCITY");
        let max_chunks = num("ST3D_CHUNK_MANAGER_MAX_CHUNKS").map(|v| v.floor() as u32);
        ChunkCfg { max_chunks, size_factor, lifetime_average, lifetime_deviation, max_angular_velocity, max_velocity, density, max_lifetime }
    }
}

/// Every explosion and shockwave definition the mounted units name, and the chunk settings.
/// Keyed by lower-case ODF name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExplosionTable {
    explosions: BTreeMap<String, ExplosionDef>,
    shockwaves: BTreeMap<String, ShockwaveDef>,
    chunks: ChunkCfg,
}

impl ExplosionTable {
    /// A table of authored definitions (content built in code, tests).
    pub fn from_parts(explosions: impl IntoIterator<Item = ExplosionDef>, shockwaves: impl IntoIterator<Item = ShockwaveDef>, chunks: ChunkCfg) -> ExplosionTable {
        ExplosionTable {
            explosions: explosions.into_iter().map(|e| (stem(&e.name), e)).collect(),
            shockwaves: shockwaves.into_iter().map(|s| (stem(&s.name), s)).collect(),
            chunks,
        }
    }

    /// The explosion definition of an ODF name (any case, with or without `.odf`).
    pub fn explosion(&self, name: &str) -> Option<&ExplosionDef> {
        self.explosions.get(&stem(name))
    }

    /// The ring `explosion` starts: itself at once when it is a shockwave ([`ExplosionDef::is_ring`]), else the one
    /// it names, after its delay.
    pub fn ring_of(&self, explosion: &ExplosionDef) -> Option<&ShockwaveDef> {
        if let Some(own) = Some(explosion).filter(|x| x.is_ring()).and_then(|x| self.shockwave(&x.name)) {
            return Some(own);
        }
        let named = explosion.shockwave.as_deref().map(str::trim).filter(|w| !w.is_empty() && !w.eq_ignore_ascii_case("null"))?;
        self.shockwave(named)
    }

    /// The shockwave definition of an ODF name.
    pub fn shockwave(&self, name: &str) -> Option<&ShockwaveDef> {
        self.shockwaves.get(&stem(name))
    }

    /// Every explosion definition, in name order.
    pub fn explosions(&self) -> impl Iterator<Item = &ExplosionDef> {
        self.explosions.values()
    }

    /// Every shockwave definition, in name order.
    pub fn shockwaves(&self) -> impl Iterator<Item = &ShockwaveDef> {
        self.shockwaves.values()
    }

    /// The `ART_CFG.h` chunk settings.
    pub fn chunks(&self) -> &ChunkCfg {
        &self.chunks
    }

    pub fn is_empty(&self) -> bool {
        self.explosions.is_empty() && self.shockwaves.is_empty()
    }

    pub(crate) fn set_chunks(&mut self, chunks: ChunkCfg) {
        self.chunks = chunks;
    }

    /// Read the definitions of `names` (a unit's `fireball` or `selfDestruct`) and the
    /// shockwaves they name. A name that does not resolve is skipped here: the unit loader
    /// already warns for it. A shockwave that does not resolve warns.
    pub(crate) fn read<'a>(
        names: impl IntoIterator<Item = &'a str>,
        profile: Profile,
        loader: &mut Loader<'_>,
        warnings: &mut Vec<Warning>,
    ) -> ExplosionTable {
        let mut table = ExplosionTable::default();
        for name in names {
            let key = stem(name);
            if key.is_empty() || key == "null" || table.explosions.contains_key(&key) {
                continue;
            }
            let Ok(odf) = resolve_for_profile(&key, profile, loader) else { continue };
            let file = format!("{key}.odf");
            let mut r = Reader { odf: &odf, file: &file, warnings };
            let def = ExplosionDef {
                class: odf.class_label().unwrap_or("").trim().to_ascii_lowercase(),
                sound: explosion_sound(&odf, profile),
                model: r.text("dbName"),
                length: nonneg(&mut r, "length"),
                shockwave: r.text("shockwave"),
                shockwave_delay: nonneg(&mut r, "shockwaveDelay"),
                shockwave_minimum: nonneg(&mut r, "shockwaveMinimum"),
                rumble: rumble(&mut r, odf.class_label(), profile),
                name: key.clone(),
            };
            let wave = def.shockwave.as_deref().map(stem).filter(|w| !w.is_empty() && w != "null");
            // The Armada II family builds an explosion by its own class, so a shockwave named directly is its own
            // ring (read from the executables, static). Armada I is not traced.
            if def.is_ring() && profile.is_armada2() {
                table.shockwaves.entry(key.clone()).or_insert_with(|| shockwave_def(&key, &odf, profile, warnings));
            }
            table.explosions.insert(key.clone(), def);
            let Some(wave) = wave else { continue };
            if table.shockwaves.contains_key(&wave) {
                continue;
            }
            match resolve_for_profile(&wave, profile, loader) {
                Ok(odf) => {
                    let def = shockwave_def(&wave, &odf, profile, warnings);
                    table.shockwaves.insert(wave, def);
                }
                Err(e) => warnings.push(Warning::new(format!("{key}.odf"), format!("Shockwave ODF unavailable: {wave}.odf (shockwave). {e}"))),
            }
        }
        table
    }

    /// Read the shockwave ODFs special weapons build (`SpecialWave`) that are not in the table yet. A name
    /// that does not resolve warns, naming the weapon.
    pub(crate) fn add_waves<'a>(
        &mut self,
        waves: impl IntoIterator<Item = (&'a str, &'a str)>,
        profile: Profile,
        loader: &mut Loader<'_>,
        warnings: &mut Vec<Warning>,
    ) {
        for (weapon, name) in waves {
            let wave = stem(name);
            if wave.is_empty() || wave == "null" || self.shockwaves.contains_key(&wave) {
                continue;
            }
            match resolve_for_profile(&wave, profile, loader) {
                Ok(odf) => {
                    let def = shockwave_def(&wave, &odf, profile, warnings);
                    self.shockwaves.insert(wave, def);
                }
                Err(e) => warnings.push(Warning::new(format!("{weapon}.odf"), format!("Special-weapon wave ODF unavailable: {wave}.odf. {e}"))),
            }
        }
    }
}

/// A shockwave ODF's keys. The omega keys are read for its class only, and so is the arc.
fn shockwave_def(wave: &str, odf: &sta_odf::Odf, profile: Profile, warnings: &mut Vec<Warning>) -> ShockwaveDef {
    let file = format!("{wave}.odf");
    let mut r = Reader { odf, file: &file, warnings };
    let mut def = ShockwaveDef {
        class: odf.class_label().unwrap_or("").trim().to_ascii_lowercase(),
        rays: r.num("rays").map(|v| v.max(0.0).floor().min(1.0e6) as u32),
        color: color(&mut r),
        texture: r.text("texture"),
        radius_factor: nonneg(&mut r, "radiusFactor"),
        fade_factor: nonneg(&mut r, "fadeFactor"),
        rate: nonneg(&mut r, "rate"),
        sound: explosion_sound(odf, profile),
        name: wave.to_owned(),
        ..ShockwaveDef::default()
    };
    match def.shape() {
        RingShape::Omega => {
            def.wave_height = r.num("waveHeight").map(Fixed::from_f64);
            def.top_edge = nonneg(&mut r, "topEdgeModifier");
        }
        RingShape::Arc => {
            // The Armada II family builds its ray table from `waveArc` as written: a negative arc keeps the
            // ring's angles, one past 360 builds a table as any other (read from the executables, static).
            // The bound of a million degrees is STA64's.
            let bounds = if profile.is_armada2() { (-1.0e6, 1.0e6) } else { (0.0, 360.0) };
            def.arc = r.num("waveArc").map(|v| Fixed::from_f64(v.clamp(bounds.0, bounds.1)));
            def.arc_table = profile.is_armada2();
        }
        RingShape::Ring => {}
    }
    def
}

/// The legacy lookup keeps the first 15 characters including the extension (Armada I and II
/// static, Fleet Operations derived). Keep a whole character when the decoded name is UTF-8.
pub(crate) fn explosion_sound(odf: &sta_odf::Odf, profile: Profile) -> Option<String> {
    let name = odf.str("explSound").map(str::trim).filter(|s| !s.is_empty())?;
    Some(if profile == Profile::Native { name.to_owned() } else { name.chars().take(15).collect() })
}

/// The rumble keys of a `rumbleexplode` under the Fleet Operations hooks (read from the hooks, static); none for any
/// other class or profile.
fn rumble(r: &mut Reader<'_>, class: Option<&str>, profile: Profile) -> Option<RumbleDef> {
    if !profile.has_fo_hook() || !class.is_some_and(|c| c.trim().eq_ignore_ascii_case("rumbleexplode")) {
        return None;
    }
    let num = |r: &mut Reader<'_>, key: &str| r.num(key).map(|v| Fixed::from_f64(v.clamp(-1.0e9, 1.0e9)));
    Some(RumbleDef {
        area: num(r, "rumbleArea"),
        duration: num(r, "rumbleDuration"),
        strength: r.num("rumbleStrength").map(|v| v.clamp(i32::MIN as f64, i32::MAX as f64) as i32),
        root_node: r.num("rootNode").map(|v| v as i64 != 0),
    })
}

/// A non-negative number, `None` when the key is absent or not a number (the latter warns).
fn nonneg(r: &mut Reader<'_>, key: &str) -> Option<Fixed> {
    r.num(key).map(|v| Fixed::from_f64(v.clamp(0.0, 1.0e9)))
}

/// `color`: three numbers separated by white space. Native: anything else warns and stays unset.
/// The classic engines scan up to three leading numbers into a black colour, so a component
/// that does not parse, and every one after it, is zero (a quoted value is black); a fourth
/// number is ignored (read from the executables, static).
fn color(r: &mut Reader<'_>) -> Option<[Fixed; 3]> {
    let odf = r.odf;
    if odf.value_rules() == sta_odf::ValueRules::Classic {
        let raw = odf.raw("color")?;
        let mut rest = raw;
        let mut out = [Fixed::ZERO; 3];
        let mut parsed = 0;
        for slot in &mut out {
            let Some((text, used)) = sta_odf::leading_number(rest) else { break };
            let value = text.parse::<f32>().ok().filter(|v| v.is_finite()).map_or(0.0, f64::from);
            *slot = Fixed::from_f64(value.clamp(0.0, 1.0e9));
            rest = &rest[used..];
            parsed += 1;
        }
        if parsed < 3 {
            r.warnings.push(Warning::new(r.file, format!("color = {raw} is not three numbers; the engines read the missing ones as 0")));
        }
        return Some(out);
    }
    let raw = odf.str("color")?;
    let parts: Vec<Option<f64>> = words(raw).iter().map(|w| w.parse::<f64>().ok().filter(|v| v.is_finite())).collect();
    match parts.as_slice() {
        [Some(a), Some(b), Some(c)] => Some([a, b, c].map(|v| Fixed::from_f64(v.clamp(0.0, 1.0e9)))),
        _ => {
            r.warnings.push(Warning::new(r.file, format!("color = {raw} is not three numbers; ignored")));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn table(files: &[(&str, &str)], names: &[&str]) -> (ExplosionTable, Vec<Warning>) {
        let map: HashMap<String, String> = files.iter().map(|(n, t)| (n.to_ascii_lowercase(), (*t).to_owned())).collect();
        let mut loader = move |n: &str, v: usize| -> Option<String> {
            if v > 0 {
                return None;
            }
            let k = n.to_ascii_lowercase();
            map.get(k.strip_suffix(".odf").unwrap_or(&k)).cloned()
        };
        let mut warnings = Vec::new();
        let t = ExplosionTable::read(names.iter().copied(), Profile::Sta2Classic, &mut loader, &mut warnings);
        (t, warnings)
    }

    fn fx(v: f64) -> Fixed {
        Fixed::from_f64(v)
    }

    #[test]
    fn explosion_and_shockwave_keys_are_read_through_includes() {
        let (t, w) = table(
            &[
                ("base", "classLabel = \"fireballexplode\"\nexplSound = \"boom.wav\"\ndbName = \"cluster\"\nlength = 2.5\n"),
                ("boom", "#include \"base.odf\"\nshockwave = \"ring\"\nshockwaveDelay = 0.5\nshockwaveMinimum = 30.0\n"),
                ("ring", "classLabel = \"shockwavexplode\"\nrate = 100\ntexture = \"tex\"\ncolor =\t1.0\t0.5\t0.0\nradiusFactor = 8.0\nfadeFactor = 0.25\nrays = 12\nexplSound = \"ring_boom.wav\"\n"),
            ],
            &["Boom.odf"],
        );
        assert!(w.is_empty(), "{w:?}");
        let e = t.explosion("boom").unwrap();
        assert_eq!(e.class, "fireballexplode");
        assert_eq!((e.sound.as_deref(), e.model.as_deref(), e.length), (Some("boom.wav"), Some("cluster"), Some(fx(2.5))));
        assert_eq!((e.shockwave.as_deref(), e.shockwave_delay, e.shockwave_minimum), (Some("ring"), Some(fx(0.5)), Some(fx(30.0))));
        let s = t.shockwave("RING.odf").unwrap();
        assert_eq!((s.class.as_str(), s.rays, s.texture.as_deref()), ("shockwavexplode", Some(12), Some("tex")));
        assert_eq!(s.color, Some([fx(1.0), fx(0.5), fx(0.0)]));
        assert_eq!((s.radius_factor, s.fade_factor, s.rate), (Some(fx(8.0)), Some(fx(0.25)), Some(fx(100.0))));
        assert_eq!(s.sound.as_deref(), Some("ring_boom.wav"), "a shockwave ODF is an explosion: its explSound is read");
        assert_eq!(t.explosions().count(), 1);
        assert_eq!(t.shockwaves().count(), 1);
    }

    #[test]
    fn the_first_assignment_of_a_key_wins_under_the_classic_profile() {
        let (t, _) = table(&[("boom", "classLabel = \"fireballexplode\"\nlength = 1.5\nlength = 9.0\n")], &["boom"]);
        assert_eq!(t.explosion("boom").unwrap().length, Some(fx(1.5)));
    }

    #[test]
    fn absent_keys_stay_unset_and_null_or_missing_names_are_skipped() {
        let (t, w) = table(&[("plain", "classLabel = \"fireballexplode\"\nshockwave = \"null\"\n")], &["plain", "null", "", "missing"]);
        let e = t.explosion("plain").unwrap();
        assert_eq!((e.sound.as_ref(), e.model.as_ref(), e.length, e.shockwave_delay, e.shockwave_minimum), (None, None, None, None, None));
        assert_eq!(t.shockwaves().count(), 0);
        assert!(t.explosion("missing").is_none() && w.is_empty(), "{w:?}");
        assert_eq!(t.explosions().count(), 1);
    }

    #[test]
    fn absent_keys_resolve_to_the_engine_defaults_and_set_keys_win() {
        let (t, w) = table(
            &[
                ("plain", "classLabel = \"fireballexplode\"\ndbName = \"cluster\"\nshockwave = \"bare\"\n"),
                ("bare", "classLabel = \"shockwavexplode\"\n"),
                ("set", "classLabel = \"fireballexplode\"\nlength = 2.5\nshockwaveDelay = 0.5\nshockwaveMinimum = 30\n"),
            ],
            &["plain", "set"],
        );
        assert!(w.is_empty(), "{w:?}");
        let e = t.explosion("plain").unwrap();
        assert_eq!((e.length, e.life(), e.delay(), e.minimum(), e.model_name()), (None, fx(1.0), Fixed::ZERO, Fixed::ZERO, "cluster"));
        let s = t.shockwave("bare").unwrap();
        assert_eq!((s.ray_count(), s.tint(), s.end_factor(), s.fade_from(), s.growth()), (10, [fx(0.5); 3], fx(4.0), fx(0.8), fx(10.0)));
        assert!(!s.texture_name().is_empty());
        let set = t.explosion("set").unwrap();
        assert_eq!((set.life(), set.delay(), set.minimum()), (fx(2.5), fx(0.5), fx(30.0)));
        let unnamed = ExplosionDef { model: None, ..e.clone() };
        assert!(!unnamed.model_name().is_empty() && unnamed.model_name() != "cluster", "no dbName: the engine's default model");
    }

    #[test]
    /// Classic value rules (#1728): a word reads as 0 and a colour keeps the numbers it starts
    /// with, the rest 0; each warns.
    fn malformed_values_warn_and_read_as_the_engines_do() {
        let (t, w) = table(
            &[
                ("boom", "classLabel = \"fireballexplode\"\nlength = long\nshockwave = \"ring\"\nshockwaveDelay = -2\n"),
                ("ring", "classLabel = \"shockwavexplode\"\ncolor = 1.0 red 0.0\nrays = many\nrate = 1e30\n"),
            ],
            &["boom"],
        );
        let e = t.explosion("boom").unwrap();
        assert_eq!((e.length, e.shockwave_delay), (Some(Fixed::ZERO), Some(Fixed::ZERO)));
        let s = t.shockwave("ring").unwrap();
        assert_eq!((s.color, s.rays), (Some([Fixed::ONE, Fixed::ZERO, Fixed::ZERO]), Some(0)));
        assert_eq!(s.rate, Some(fx(1.0e9)), "a huge value is clamped to the same ceiling as colour and chunk values");
        let text = format!("{w:?}");
        assert!(text.contains("length") && text.contains("color") && text.contains("rays"), "{text}");
    }

    #[test]
    fn a_shockwave_that_does_not_resolve_warns() {
        let (t, w) = table(&[("boom", "classLabel = \"fireballexplode\"\nshockwave = \"gone\"\n")], &["boom"]);
        assert!(t.shockwave("gone").is_none());
        assert!(w.iter().any(|w| w.file == "boom.odf" && w.message.contains("gone.odf")), "{w:?}");
    }

    #[test]
    fn chunk_keys_are_read_and_unset_keys_stay_none() {
        let cfg = CfgH::parse("int ST3D_CHUNK_MANAGER_MAX_CHUNKS = 100;\nfloat ST3D_CHUNK_SIZE_FACTOR = 0.25;\nfloat ST3D_CHUNK_LIFETIME_AVG = 2.0;\nfloat ST3D_CHUNK_MAX_VELOCITY = 50.0;\nfloat ST3D_CHUNK_DENSITY = 0.5;\n");
        let mut w = Vec::new();
        let c = ChunkCfg::from_cfg("ART_CFG.h", &cfg, &mut w);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!((c.max_chunks, c.size_factor, c.lifetime_average, c.max_velocity, c.density), (Some(100), Some(fx(0.25)), Some(fx(2.0)), Some(fx(50.0)), Some(fx(0.5))));
        assert_eq!((c.lifetime_deviation, c.max_angular_velocity, c.max_lifetime), (None, None, None));
        assert_eq!(ChunkCfg::from_cfg("ART_CFG.h", &CfgH::parse(""), &mut Vec::new()), ChunkCfg::default());
    }

    #[test]
    fn explosion_sound_limit_applies_to_inherited_fireballs_and_rings_in_legacy_profiles() {
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            for (name, prefix) in [
                ("0123456789.wav", "0123456789.wav"),
                ("01234567890.wav", "01234567890.wav"),
                ("012345678901.wav", "012345678901.wa"),
                ("01234567890123éx", "01234567890123é"),
            ] {
                let files = [
                    ("ship", "classLabel = \"wingman\"\nunitName = \"Ship\"\nfireball = \"burst\"\n".to_owned()),
                    ("base", format!("explSound = \"{name}\"\n")),
                    ("burst", "#include \"base.odf\"\nclassLabel = \"fireballexplode\"\nshockwave = \"ring\"\n".to_owned()),
                    ("ring", format!("classLabel = \"shockwavexplode\"\nexplSound = \"{name}\"\n")),
                ];
                let (db, _) = crate::odf::load_with(profile, &crate::Overrides::default(), &["ship".into()], &mut |file, version| {
                    if version != 0 {
                        return None;
                    }
                    files.iter().find(|(key, _)| *key == file.trim_end_matches(".odf")).map(|(_, body)| body.clone())
                }).unwrap();
                let ship = db.unit(db.key("ship").unwrap()).unwrap();
                let want = Some(if profile == Profile::Native { name } else { prefix });
                assert_eq!(ship.sounds.explode.as_deref(), want, "{profile:?} unit");
                assert_eq!(db.explosion_of(ship).unwrap().sound.as_deref(), want, "{profile:?} explosion");
                assert_eq!(db.explosions().shockwave("ring").unwrap().sound.as_deref(), want, "{profile:?} ring");
            }
        }
    }

    /// A rumble explosion's `explSound` is the death sound of the unit that names it, like a fireball's, under the
    /// Fleet Operations hooks (their rumble class is built on the fireball class; read from the hooks, static).
    #[test]
    fn a_rumble_fireball_gives_its_unit_its_death_sound_under_the_hooks() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let files = [
                ("ship", "classLabel = \"wingman\"\nunitName = \"Ship\"\nfireball = \"quake\"\n"),
                ("quake", "classLabel = \"rumbleexplode\"\nexplSound = \"quake.wav\"\nrumbleStrength = 3\n"),
            ];
            let (db, _) = crate::odf::load_with(profile, &crate::Overrides::default(), &["ship".into()], &mut |file, version| {
                (version == 0).then(|| files.iter().find(|(key, _)| *key == file.trim_end_matches(".odf")).map(|(_, body)| (*body).to_owned())).flatten()
            }).unwrap();
            let ship = db.unit(db.key("ship").unwrap()).unwrap();
            assert_eq!(ship.sounds.explode.as_deref(), Some("quake.wav"), "{profile:?}");
            assert!(db.explosion_of(ship).is_some_and(|x| x.rumble.is_some()), "{profile:?}: read as a rumble explosion");
        }
    }

    fn loaded(length: &str) -> crate::ContentDb {
        let files = [
            ("ship", "classLabel = \"wingman\"\nunitName = \"Ship\"\nfireball = \"boom\"\nselfDestruct = \"selfboom\"\n".to_owned()),
            ("bare", "classLabel = \"wingman\"\nunitName = \"Bare\"\n".to_owned()),
            ("boom", format!("classLabel = \"fireballexplode\"\nlength = {length}\nshockwave = \"ring\"\n")),
            ("selfboom", "classLabel = \"fireballexplode\"\n".to_owned()),
            ("ring", "classLabel = \"shockwavexplode\"\nrays = 4\n".to_owned()),
        ];
        let stems: Vec<String> = ["ship", "bare"].map(String::from).to_vec();
        let (db, w) = crate::odf::load_with(Profile::Sta2Classic, &crate::Overrides::default(), &stems, &mut |name, version| {
            (version == 0).then(|| files.iter().find(|(f, _)| f.eq_ignore_ascii_case(name.trim_end_matches(".odf"))).map(|(_, t)| t.clone())).flatten()
        })
        .unwrap();
        assert!(w.is_empty(), "{w:?}");
        db
    }

    #[test]
    fn the_database_resolves_a_units_fireball_and_self_destruct_and_the_digest_ignores_them() {
        let db = loaded("2.5");
        let ship = db.unit(db.key("ship").unwrap()).unwrap();
        assert_eq!(db.explosion_of(ship).map(|e| e.name.as_str()), Some("boom"));
        assert_eq!(db.self_destruct_explosion_of(ship).map(|e| e.name.as_str()), Some("selfboom"));
        assert_eq!(db.explosions().shockwave("ring").unwrap().rays, Some(4));
        let bare = db.unit(db.key("bare").unwrap()).unwrap();
        assert!(db.explosion_of(bare).is_none() && db.self_destruct_explosion_of(bare).is_none());
        // Presentation only (ADR 0004 D10): another length does not change the content digest.
        assert_eq!(db.digest(), loaded("9.5").digest());
        assert_eq!(loaded("2.5").explosions().explosion("boom").unwrap().length, Some(fx(2.5)));
        assert_ne!(loaded("9.5").explosions().explosion("boom").unwrap().length, Some(fx(2.5)));
    }

    #[test]
    fn the_omega_and_arc_keys_are_read_for_their_classes_only() {
        let (t, w) = table(
            &[
                ("boom", "classLabel = \"fireballexplode\"\nshockwave = \"omega\"\n"),
                ("boom2", "classLabel = \"fireballexplode\"\nshockwave = \"plain\"\n"),
                ("omega", "classLabel = \"omegaexplode\"\nwaveHeight = 100.0;\ntopEdgeModifier = 0.5\nwaveArc = 45\n"),
                ("plain", "classLabel = \"shockwavexplode\"\nwaveHeight = 100.0\ntopEdgeModifier = 0.5\nwaveArc = 45\n"),
            ],
            &["boom", "boom2"],
        );
        assert!(w.is_empty(), "{w:?}");
        let omega = t.shockwave("omega").unwrap();
        assert_eq!((omega.shape(), omega.height(), omega.top_edge_factor(), omega.arc), (RingShape::Omega, fx(100.0), fx(0.5), None));
        let plain = t.shockwave("plain").unwrap();
        assert_eq!((plain.shape(), plain.wave_height, plain.top_edge, plain.arc), (RingShape::Ring, None, None, None));
        let bare = ShockwaveDef { class: "omegaexplode".into(), ..ShockwaveDef::default() };
        assert_eq!((bare.height(), bare.top_edge_factor()), (fx(30.0), fx(1.0)));
        let arc = ShockwaveDef { class: "shockwavecannon".into(), ..ShockwaveDef::default() };
        assert_eq!((arc.shape(), arc.arc_degrees()), (RingShape::Arc, fx(90.0)));
    }

    /// The arc's ray table: whole-degree angles a step of `waveArc / (rays - 1)` apart from minus half the arc,
    /// cut towards zero, within half the arc; rays the arc does not reach keep the ring's angles; no table where
    /// the original never finishes building it (read from the executables, static).
    #[test]
    fn the_arc_ray_table_follows_the_engines_whole_degree_steps() {
        assert_eq!(arc_ray_angles(90.0, 5), Some(vec![-45.0, -22.0, 0.0, 22.0, 44.0]));
        assert_eq!(arc_edge_degrees(90.0, 5), Some(44.0));
        assert_eq!(arc_ray_angles(60.0, 10).unwrap().last(), Some(&28.0));
        // Fewer angles than rays: the rest keep the ring's, so the edge is the ring's last ray.
        assert_eq!(arc_ray_angles(5.0, 5), Some(vec![-2.0, 0.0, 1.0, 2.0, 288.0]));
        assert_eq!(arc_edge_degrees(5.0, 5), Some(72.0));
        let short = arc_ray_angles(45.0, 4).unwrap();
        assert_eq!(short, vec![-22.0, -7.0, 8.0, 270.0]);
        assert_eq!(arc_edge_degrees(45.0, 4), Some(90.0), "the ring's last ray");
        // A last ray past the side mirrors back: the wave also needs the target in front.
        assert_eq!(arc_edge_degrees(270.0, 2), Some(45.0));
        assert_eq!(arc_edge_degrees(360.0, 10), Some(0.0));
        assert_eq!(arc_edge_degrees(1.0, 2), Some(0.0));
        // A negative arc builds no angle of its own: the ring's angles stay.
        assert_eq!(arc_ray_angles(-90.0, 4), Some(vec![0.0, 90.0, 180.0, 270.0]));
        assert_eq!(arc_edge_degrees(-90.0, 4), Some(90.0));
        // More angles than rays: the first `rays` of them.
        assert_eq!(arc_ray_angles(10.0, 8).unwrap().len(), 8);
        // The original never finishes: a step below one degree, no arc, fewer than two rays.
        for (arc, rays) in [(10.0, 20), (0.0, 4), (90.0, 1), (90.0, 0)] {
            assert_eq!(arc_ray_angles(arc, rays), None, "{arc} {rays}");
        }
    }

    /// #883: two launchers sharing one repulsion ordnance without `segments` warn once for it.
    #[test]
    fn a_shared_incomplete_repulsion_ordnance_warns_once() {
        let files = [
            ("one", "classLabel = \"cannon\"\nspecial = 1\nordName = \"pushord\"\n"),
            ("two", "classLabel = \"cannon\"\nspecial = 1\nordName = \"pushord\"\n"),
            ("pushord", "classLabel = \"repulsionwave\"\n"),
        ];
        let stems: Vec<String> = ["one", "two"].map(String::from).to_vec();
        let (_, w) = crate::odf::load_with(Profile::Sta2Classic, &crate::Overrides::default(), &stems, &mut |name, version| {
            (version == 0).then(|| files.iter().find(|(f, _)| f.eq_ignore_ascii_case(name.trim_end_matches(".odf"))).map(|(_, t)| (*t).to_owned())).flatten()
        })
        .unwrap();
        let segments: Vec<_> = w.iter().filter(|w| w.message.starts_with("segments")).collect();
        assert_eq!(segments.len(), 1, "{w:?}");
        assert_eq!(segments[0].file, "pushord.odf");
    }

    #[test]
    fn the_database_loads_the_waves_special_weapons_build() {
        let files = [
            ("ship", "classLabel = \"wingman\"\nunitName = \"Ship\"\nweapon0 = \"pulser\"\nweapon1 = \"pusher\"\n"),
            ("pulser", "classLabel = \"areacannon\"\nspecial = 1\nrange = 500\nwaveEffect = 1\nwaveName = \"pulse\"\n"),
            ("pusher", "classLabel = \"cannon\"\nspecial = 1\nrange = 500\nordName = \"pushord\"\n"),
            ("pushord", "classLabel = \"repulsionwave\"\nexplosionRadius = 800\nsegments = 4\n"),
            ("pulse", "classLabel = \"shockwavexplode\"\nrays = 8\n"),
            ("wrwave", "classLabel = \"shockwavecannon\"\nwaveArc = 60\n"),
        ];
        let stems: Vec<String> = ["ship", "pulser", "pusher"].map(String::from).to_vec();
        let (db, w) = crate::odf::load_with(Profile::Sta2Classic, &crate::Overrides::default(), &stems, &mut |name, version| {
            (version == 0).then(|| files.iter().find(|(f, _)| f.eq_ignore_ascii_case(name.trim_end_matches(".odf"))).map(|(_, t)| (*t).to_owned())).flatten()
        })
        .unwrap();
        assert!(!w.iter().any(|w| w.message.contains("wave")), "{w:?}");
        let pulser = db.weapon(db.key("pulser").unwrap()).unwrap();
        assert_eq!(pulser.special_wave.as_ref().map(|w| (w.wave.as_str(), w.radius)), Some(("pulse", fx(500.0))));
        assert_eq!(db.explosions().shockwave("pulse").unwrap().rays, Some(8));
        let pusher = db.weapon(db.key("pusher").unwrap()).unwrap();
        assert_eq!(pusher.special_wave.as_ref().map(|w| w.radius), Some(fx(800.0)));
        assert_eq!(db.explosions().shockwave("wrwave").unwrap().arc_degrees(), fx(60.0));
    }

    #[test]
    fn a_malformed_chunk_value_warns() {
        let cfg = CfgH::parse("float ST3D_CHUNK_SIZE_FACTOR = big;\n");
        let mut w = Vec::new();
        let c = ChunkCfg::from_cfg("ART_CFG.h", &cfg, &mut w);
        assert_eq!(c.size_factor, None);
        assert!(w.iter().any(|w| w.message.contains("ST3D_CHUNK_SIZE_FACTOR")), "{w:?}");
    }

    /// The rumble keys are read for a `rumbleexplode` under the Fleet Operations hooks only: the other engines have
    /// no such class (read from the executables and the hooks, static). Absent keys are the hook's zero: no shake.
    #[test]
    fn rumble_keys_are_read_for_the_hooks_rumble_class_only() {
        let files = [
            ("quake", "classLabel = \"rumbleexplode\"\ndbName = \"cluster\"\nrumbleArea = 900\nrumbleDuration = 2.5\nrumbleStrength = 4\nrootNode = 1\n"),
            ("calm", "classLabel = \"rumbleexplode\"\n"),
            ("plain", "classLabel = \"fireballexplode\"\nrumbleStrength = 4\nrumbleDuration = 1\n"),
        ];
        let map: HashMap<String, String> = files.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect();
        let read = |profile: Profile| {
            let map = map.clone();
            let mut loader = move |n: &str, v: usize| -> Option<String> { (v == 0).then(|| map.get(n.trim_end_matches(".odf")).cloned()).flatten() };
            ExplosionTable::read(["quake", "calm", "plain"], profile, &mut loader, &mut Vec::new())
        };
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let t = read(profile);
            let q = t.explosion("quake").unwrap().rumble.expect("read under the hooks");
            assert_eq!((q.area(), q.duration(), q.strength(), q.at_root()), (fx(900.0), fx(2.5), 4, true), "{profile:?}");
            assert!(q.shakes());
            let calm = t.explosion("calm").unwrap().rumble.expect("the class, keys absent");
            assert_eq!((calm.area(), calm.duration(), calm.strength(), calm.at_root()), (Fixed::ZERO, Fixed::ZERO, 0, false));
            assert!(!calm.shakes(), "no strength, no duration: no shake");
            assert_eq!(t.explosion("plain").unwrap().rumble, None, "another class does not rumble");
        }
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Native] {
            assert_eq!(read(profile).explosion("quake").unwrap().rumble, None, "{profile:?}: no rumble class there");
        }
        // A strength without a duration, or a duration without strength, does not shake.
        assert!(!RumbleDef { strength: Some(3), ..RumbleDef::default() }.shakes());
        assert!(!RumbleDef { duration: Some(fx(1.0)), ..RumbleDef::default() }.shakes());
    }

    /// The Armada II family's explosion that is a shockwave ODF itself is its own ring; a fireball's ring is the one it
    /// names. Armada I and Native keep no ring for the former.
    #[test]
    fn a_shockwave_named_directly_is_its_own_ring() {
        let files = [
            ("ship", "classLabel = \"craft\"\nfireball = \"boom\"\nselfDestruct = \"ring\"\n"),
            ("boom", "classLabel = \"fireballexplode\"\nshockwave = \"other\"\n"),
            ("ring", "classLabel = \"shockwavexplode\"\nrays = 4\n"),
            ("other", "classLabel = \"shockwavexplode\"\nrays = 8\n"),
        ];
        let stems: Vec<_> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        for profile in Profile::ALL {
            let mut read = |name: &str, _: usize| {
                let name = name.to_ascii_lowercase();
                files.iter().find(|(stem, _)| name == format!("{stem}.odf")).map(|(_, body)| (*body).to_owned())
            };
            let (db, _) = crate::odf::load_with(profile, &crate::Overrides::default(), &stems, &mut read).unwrap();
            let rays = |name: &str| db.explosions().explosion(name).and_then(|x| db.explosions().ring_of(x)).and_then(|w| w.rays);
            assert_eq!(rays("boom"), Some(8), "{profile:?}");
            assert_eq!(rays("ring"), profile.is_armada2().then_some(4), "{profile:?}");
        }
    }
}
