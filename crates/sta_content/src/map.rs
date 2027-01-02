//! Maps as the sim and the renderer see them (S6). The types are the seam;
//! [`MapDef::from_bzn`] (CON-07) fills them from a parsed BZN. JSON5 maps
//! (native format) deserialize into the same types.
//!
//! The sim spawns from `objects`, `starts` and `regions` only. `scenery` is
//! render-only, in floats, and never enters the sim or the digest.
//!
//! # BZN conversion
//!
//! Space is the BZN's own (left-handed, +Y up), so nothing is mirrored.
//!
//! - **Seats.** BZN team `t` (1..=8) is seat `t - 1`: an object of team `t`
//!   gets `owner: Some(t - 1)` and the start location at index `t` gets
//!   `slot: t - 1`. Team 0 is neutral (`owner: None`).
//! - **Objects.** An object whose ODF the content database defines as a unit
//!   becomes a [`MapObject`], except `asteroidfield` class objects (the
//!   blocking fields and rock belts), which become [`RegionKind::AsteroidField`]
//!   regions (a sphere of the ODF's `fieldRadius`).
//! - **ODFs the database does not define** need an ODF lookup
//!   ([`MapDef::from_bzn_with`]): `nebula_obj` class becomes a
//!   [`RegionKind::Nebula`] region (sphere of `effectRadius`), `background_obj`
//!   named `map_planet*` a [`SceneryPlanet`] (its `radius` is the ODF's
//!   `ScaleSOD`, a factor the renderer multiplies by the model's own radius),
//!   the hidden `background_obj` named `dlight` a [`SceneryLight`]
//!   (directional: `pos` is 30000 units back along the marker's front axis).
//!   Other `background_obj` props (ice dust, wrecks) and unknown ODFs are
//!   counted in [`Counts`] and named in the warnings, not carried: the
//!   simulation has no use for props, and the client's map view draws them
//!   from the BZN's own objects (`sta64::map`). A wormhole (`wormhole_obj`) whose
//!   ODF the database defines (an ODF with a `unitName`) is a [`MapObject`] (LUA-24),
//!   always neutral; its name buffer, when the map gives one, is a [`WormholeName`].
//! - **Starts.** A multiplayer map (`mission_type` starting `mp`) has its
//!   first `MPDStLoc` start locations; any other map (a mission) has every
//!   location not left at the default (the neutral entry's position, the
//!   map's centre). The BZN has no heading, so a start faces the map's centre.
//! - **Bounds** are `MPDMinExtent` and `MPDMinExtent + MPDSize`.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sta_core::{Fixed, Vec3};

use crate::{AiDifficulty, ContentDb, Warning};

/// A map: what is in it at tick 0, and what it looks like.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapDef {
    /// File stem (`a2_borg01`), or `empty` for the built-in map.
    pub name: String,
    /// Display name, when the map has one.
    pub label: Option<String>,
    /// Mission script, resolved as docs/MISSIONS.md describes.
    pub mission: Option<String>,
    /// Playable volume: minimum and maximum corners.
    pub bounds: (Vec3, Vec3),
    /// Start positions, one per player slot.
    pub starts: Vec<StartPos>,
    pub objects: Vec<MapObject>,
    pub regions: Vec<Region>,
    pub scenery: Scenery,
    /// The wormhole partners the map file names (#1480): one entry per wormhole whose partner the file
    /// gives, in file order. A wormhole with no entry is paired as the profile pairs a new wormhole.
    #[serde(default)]
    pub wormhole_links: Vec<WormholeLink>,
    /// The display names the map file gives its wormholes, one entry per named wormhole in file order.
    /// A wormhole with no entry has none ("").
    #[serde(default)]
    pub wormhole_names: Vec<WormholeName>,
    /// The names the map file gives its other objects, one entry per named object in file order.
    #[serde(default)]
    pub object_names: Vec<ObjectName>,
    /// Native or imported A2FOEDIT [current, maximum] by placement index, in fore/aft/port/starboard order.
    #[serde(default)]
    pub quad_shields: std::collections::BTreeMap<u32, [[Fixed; 2]; 4]>,
    /// The labels of mission-addressable regions, in map order. Armada I
    /// missions also locate asteroid fields as they move along their belts.
    #[serde(default)]
    pub region_labels: Vec<RegionLabel>,
    /// The Armada I asteroid-belt paths its moving asteroid fields follow (#1482), shared by the fields of
    /// one belt.
    #[serde(default)]
    pub belt_paths: Vec<BeltPath>,
    /// The asteroid fields that move along a belt path (#1482), in map order.
    #[serde(default)]
    pub belts: Vec<AsteroidBelt>,
    /// Multiplayer objective for race eligibility. Only stock Armada II runs the matching victory rules.
    #[serde(default)]
    pub objective: MapObjective,
    /// Armada I Map Units. Index by player slot, without the neutral team.
    #[serde(default)]
    pub a1_teams: Vec<crate::a1_start::Team>,
    /// The computer level a start location's kind fixes for its seat (Armada II family): the
    /// seat of the map's own computer teams and of fixed-level skirmish seats, whoever controls
    /// it. A seat with no entry takes its level from the lobby, or none.
    #[serde(default)]
    pub start_levels: Vec<(u8, AiDifficulty)>,
}

/// The computer level a start location of kind `kind` fixes, if any: the map's own scripted-mission
/// computer teams and the fixed easy and hard seats. The kind strings are the ones map data
/// writes; a `player` or `empty` location fixes none. The Armada II family engines compare the
/// string exactly as the map stores it, case by case and untrimmed (read from the executables,
/// static). Armada I and Native keep STA64's own reading, trimmed and in any case (not measured).
pub fn start_kind_level(profile: crate::Profile, kind: &str) -> Option<AiDifficulty> {
    let folded;
    let kind = if profile.is_armada2() {
        kind
    } else {
        folded = kind.trim().to_ascii_lowercase();
        folded.as_str()
    };
    match kind {
        "ai-mission" | "ai-medium" => Some(AiDifficulty::Medium),
        "ai-easy" => Some(AiDifficulty::Easy),
        "ai-hard" => Some(AiDifficulty::Hard),
        _ => None,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MapObjective {
    #[default]
    ToTheDeath,
    CollectLatinum { goal: Fixed },
    CaptureTheFlag,
    ColonizePlanets,
    DefendPlanet,
    /// Team 0 wins by surviving the authored duration. Start locks use BZN slots.
    Assault { duration: Fixed, starts: Vec<AssaultStart> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssaultStart {
    pub slot: u8,
    pub team: Option<u8>,
    pub race: Option<String>,
}

/// An Armada I asteroid-belt path (#1482): the points a moving asteroid field follows, its speed, and
/// per segment the curve's end tangents, worked out once at load.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeltPath {
    pub points: Vec<Vec3>,
    /// Per segment (points `i` to `i + 1`): the Hermite tangents at its two ends; `None` for a segment whose
    /// ends (almost) coincide, which stands at its first point.
    pub segments: Vec<Option<(Vec3, Vec3)>>,
    /// Path points per second (`asteroid_belt_speed`).
    pub speed: Fixed,
}

/// An asteroid field that moves along a belt path: indices into [`MapDef::regions`] and
/// [`MapDef::belt_paths`], its offset from the path and where on the path it starts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsteroidBelt {
    pub region: u32,
    pub path: u32,
    pub offset: Vec3,
    /// Path parameter: segment index plus the fraction along it.
    pub t: Fixed,
}

/// The `pathType` of an asteroid-belt path in an Armada I map (a format constant; read from data and
/// from the executable, static).
const BELT_PATH_TYPE: i32 = 3;
/// The attach scan's step in path parameter (read from the executable, static).
const ATTACH_STEP: f32 = 0.01;
/// A segment whose ends are closer than this (squared distance) stands at its first point (read from
/// the executable, static).
const COINCIDENT: f64 = 0.001;

impl BeltPath {
    /// The path through `points` (two or more) at `speed`.
    pub fn new(points: Vec<Vec3>, speed: Fixed) -> BeltPath {
        let f = |v: Vec3| [v.x, v.y, v.z].map(|c| c.to_bits() as f64 / (1u64 << 32) as f64);
        let p: Vec<[f64; 3]> = points.iter().map(|&v| f(v)).collect();
        let n = p.len();
        let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let len = |a: [f64; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        let scaled = |a: [f64; 3], l: f64| {
            let m = len(a);
            if m > 0.0 { [a[0] / m * l, a[1] / m * l, a[2] / m * l] } else { [0.0; 3] }
        };
        // The point before the first and after the last are mirrored.
        let at = |i: isize| -> [f64; 3] {
            if i < 0 {
                sub([2.0 * p[0][0], 2.0 * p[0][1], 2.0 * p[0][2]], p[1])
            } else if i as usize >= n {
                sub([2.0 * p[n - 1][0], 2.0 * p[n - 1][1], 2.0 * p[n - 1][2]], p[n - 2])
            } else {
                p[i as usize]
            }
        };
        let v = |a: [f64; 3]| Vec3 { x: Fixed::from_f64(a[0]), y: Fixed::from_f64(a[1]), z: Fixed::from_f64(a[2]) };
        let segments = (0..n.saturating_sub(1))
            .map(|i| {
                let d = sub(p[i + 1], p[i]);
                let l2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                if l2 < COINCIDENT {
                    return None;
                }
                let l = l2.sqrt();
                let i = i as isize;
                Some((v(scaled(sub(at(i + 1), at(i - 1)), l)), v(scaled(sub(at(i + 2), at(i)), l))))
            })
            .collect();
        BeltPath { points, segments, speed }
    }

    /// The point at parameter `t`: the first point before the start, the last at or past the end.
    pub fn at(&self, t: Fixed) -> Vec3 {
        let Some(&last) = self.points.last() else { return Vec3::ZERO };
        if t < Fixed::ZERO {
            return self.points[0];
        }
        let i = (t.to_bits() >> 32) as usize;
        if i + 1 >= self.points.len() {
            return last;
        }
        let p0 = self.points[i];
        let Some((m0, m1)) = self.segments[i] else { return p0 };
        let p1 = self.points[i + 1];
        let f = t - Fixed::from_int(i as i32);
        let (f2, one, two, three) = (f * f, Fixed::ONE, Fixed::from_int(2), Fixed::from_int(3));
        let f3 = f2 * f;
        let h00 = two * f3 - three * f2 + one;
        let h01 = three * f2 - two * f3;
        let h10 = f3 - two * f2 + f;
        let h11 = f3 - f2;
        let c = |a: Fixed, b: Fixed, ma: Fixed, mb: Fixed| h00 * a + h01 * b + h10 * ma + h11 * mb;
        Vec3 { x: c(p0.x, p1.x, m0.x, m1.x), y: c(p0.y, p1.y, m0.y, m1.y), z: c(p0.z, p1.z, m0.z, m1.z) }
    }

    /// Where a field at `pos` sits on the path: the parameter among 0, 0.01, 0.02, ... below the point
    /// count whose point is nearest to it (the first such), and its offset from that point.
    pub fn attach(&self, pos: Vec3) -> (Fixed, Vec3) {
        let mut best: Option<(i128, f32, Vec3)> = None;
        let mut t = 0.0f32;
        while t < self.points.len() as f32 {
            let p = self.at(Fixed::from_f64(f64::from(t)));
            let d = [pos.x - p.x, pos.y - p.y, pos.z - p.z].map(|v| i128::from(v.to_bits()));
            let d2 = d.iter().map(|v| v * v).sum::<i128>();
            if best.as_ref().is_none_or(|b| d2 < b.0) {
                best = Some((d2, t, p));
            }
            t += ATTACH_STEP;
        }
        let (_, t, p) = best.unwrap_or((0, 0.0, pos));
        (Fixed::from_f64(f64::from(t)), Vec3 { x: pos.x - p.x, y: pos.y - p.y, z: pos.z - p.z })
    }
}

/// A nebula's map label: `region` is an index into [`MapDef::regions`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionLabel {
    pub region: u32,
    pub label: String,
}

/// A wormhole's partner as the map file names it: indices into [`MapDef::objects`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WormholeLink {
    pub gate: u32,
    /// `None`: the file names no partner (a null reference).
    pub partner: Option<u32>,
}

/// A wormhole's display name as the map file gives it: `gate` is an index into [`MapDef::objects`].
/// The engine keeps the object's own 128-byte name buffer from the map (the editor sets it) and
/// shows and answers it as written, never through the string table (read from the executable,
/// static). The name is the buffer's bytes up to its NUL, as stored: not trimmed, not decoded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WormholeName {
    pub gate: u32,
    pub name: Vec<u8>,
}

/// The name the map file gives an object that is no wormhole: `object` is an index into
/// [`MapDef::objects`]. A craft or station takes it as it is placed (`sta_sim`'s spawn).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectName {
    pub object: u32,
    pub name: String,
}

/// A wormhole's map record carries its name buffer only above this file version; at or below it the
/// engine reads none and the wormhole has no name (read from the executable, static; that the
/// version compared is the map header's `version` is a structural reading).
const WORMHOLE_NAME_VERSION: u32 = 0x86a;

/// Where a player slot starts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StartPos {
    pub slot: u8,
    pub pos: Vec3,
    /// Unit vector in XZ, `(x, z)`.
    pub heading: (Fixed, Fixed),
}

impl StartPos {
    /// `n` places for a seat's starting units: a square grid `spacing` apart,
    /// centred on the start position and turned to its heading, each place
    /// facing the heading; the place nearest the centre comes first, so one
    /// unit stands on the start itself. Fixed-point only, so every peer gets
    /// the same places.
    pub fn spawn_points(&self, n: usize, spacing: Fixed) -> Vec<(Vec3, (Fixed, Fixed))> {
        let width = (1..).find(|w: &i32| (w * w) as usize >= n.max(1)).unwrap_or(1);
        let (hx, hz) = self.heading;
        // Doubled coordinates keep the grid centred for even widths.
        let mut cells: Vec<(i32, i32)> = (0..width * width).map(|i| (i % width * 2 - (width - 1), i / width * 2 - (width - 1))).collect();
        cells.sort_by_key(|&(a, b)| (a * a + b * b, b, a));
        let half = spacing / Fixed::from_int(2);
        cells
            .into_iter()
            .take(n)
            .map(|(a, b)| {
                // `a` runs to the right of the heading, `b` along it.
                let (right, along) = (Fixed::from_int(a) * half, Fixed::from_int(b) * half);
                let pos = Vec3 { x: self.pos.x + hz * right + hx * along, y: self.pos.y, z: self.pos.z - hx * right + hz * along };
                (pos, self.heading)
            })
            .collect()
    }
}

/// A thing the map places.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapObject {
    /// ODF name without extension; a key into the content database.
    pub odf: String,
    /// Owning player slot; `None` for neutral things (moons, scenery props).
    pub owner: Option<u8>,
    pub pos: Vec3,
    /// Unit vector in XZ, `(x, z)`.
    pub heading: (Fixed, Fixed),
    /// The map's label for it (missions find objects by label).
    pub label: Option<String>,
    /// The crew and hull the map gives it in place of its definition's, when the map stores
    /// them (Armada I mission maps: see [`InitialState`]).
    pub initial: Option<InitialState>,
}

/// What a placed craft or station starts with when the map says so.
///
/// Armada I mission maps store each craft's crew, health ratio and maximum health; the
/// original loads the maximum from the map, the health as `maximum x ratio` (a ratio above 1
/// is taken as 1) and the crew as stored, then runs its derelict check (read from the
/// executable, static). Their derelicts are stored with crew 0 and health 0, and load that way
/// in the original (measured).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InitialState {
    pub crew: Fixed,
    /// Current hull; may be 0.
    pub hull: Fixed,
    pub max_hull: Fixed,
}

impl InitialState {
    /// From an Armada I craft's stored values; `None` when the stored maximum health is not
    /// positive (no stock map has one).
    fn from_a1(s: &sta_bzn::a1::A1CraftState) -> Option<InitialState> {
        (s.max_health > 0.0).then(|| InitialState {
            crew: fx(s.crew.max(0.0)),
            hull: fx(s.max_health * s.health_ratio.clamp(0.0, 1.0)),
            max_hull: fx(s.max_health),
        })
    }
}

/// What a region does to things inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RegionKind {
    Nebula,
    AsteroidField,
}

/// The volume of a region.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RegionShape {
    Sphere { centre: Vec3, radius: Fixed },
    Box { min: Vec3, max: Vec3 },
}

/// A volume with rules: nebulae, asteroid fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub kind: RegionKind,
    /// The ODF that defines its effects (which nebula, which field).
    pub odf: String,
    pub shape: RegionShape,
}

/// How a map looks. Floats: render only.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Scenery {
    /// Skybox model (`BackgroundArt`).
    pub sky: Option<String>,
    /// Starfield ODF.
    pub starfield: Option<String>,
    /// Ambient light colour, linear 0..1.
    pub ambient: [f32; 3],
    pub planets: Vec<SceneryPlanet>,
    pub lights: Vec<SceneryLight>,
}

/// A planet or moon drawn as scenery (background planets, `sta_surface`
/// recipes); a moon that can be mined is a [`MapObject`] instead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneryPlanet {
    pub odf: String,
    pub pos: [f32; 3],
    pub radius: f32,
}

/// Whether an object of this ODF name is a light of the map: the engines make one for this name only (read from the
/// Armada II executable, static; the only such object the Armada I maps hold, read from data).
pub fn is_map_light(odf: &str) -> bool {
    odf.eq_ignore_ascii_case("dlight")
}

/// A map light.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneryLight {
    pub pos: [f32; 3],
    /// Linear RGB.
    pub colour: [f32; 3],
}

/// Resolves an ODF name to its resolved ODF, for the classes the content
/// database does not define (nebulae, background objects).
pub type OdfLookup<'a> = dyn FnMut(&str) -> Option<Arc<sta_odf::Odf>> + 'a;

/// What the conversion did with each BZN object. Every object lands in
/// exactly one count, so [`Counts::total`] equals the BZN's object count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    /// Became a [`MapObject`].
    pub objects: usize,
    /// [`MapObject`]s the resource markers make beside their moons: not objects of the BZN, so not in the total.
    pub companions: usize,
    /// Became a [`Region`].
    pub regions: usize,
    /// Became a [`SceneryPlanet`].
    pub planets: usize,
    /// Became a [`SceneryLight`].
    pub lights: usize,
    /// Background props: not carried, drawn from the BZN (see the module docs).
    pub props: usize,
    /// Not carried: ODF unknown, or a class with no place in [`MapDef`].
    pub skipped: usize,
}

impl Counts {
    pub fn total(&self) -> usize {
        self.objects + self.regions + self.planets + self.lights + self.props + self.skipped
    }
}

/// [`MapDef::convert_bzn`]'s result.
#[derive(Debug, Clone, PartialEq)]
pub struct Conversion {
    pub map: MapDef,
    pub warnings: Vec<Warning>,
    pub counts: Counts,
    /// For each object of the file, the entry of [`MapDef::objects`] it became, if it became one.
    /// The conversion may move an object (an orbital station), so its place does not find it again.
    pub placed: Vec<Option<usize>>,
}

fn fx(v: f32) -> Fixed {
    Fixed::from_f64(if v.is_finite() { v as f64 } else { 0.0 })
}

fn vec3(p: [f32; 3]) -> Vec3 {
    Vec3 { x: fx(p[0]), y: fx(p[1]), z: fx(p[2]) }
}

/// A unit vector in XZ from `(x, z)`; `(0, 1)` when there is no direction.
fn unit_xz(x: f32, z: f32) -> (Fixed, Fixed) {
    let (x, z) = (if x.is_finite() { x as f64 } else { 0.0 }, if z.is_finite() { z as f64 } else { 0.0 });
    let len = (x * x + z * z).sqrt();
    if len < 1e-6 { (Fixed::ZERO, Fixed::ONE) } else { (Fixed::from_f64(x / len), Fixed::from_f64(z / len)) }
}

type Notes = std::collections::BTreeMap<(String, &'static str), usize>;

impl MapDef {
    /// Convert a parsed BZN with what the content database knows (CON-07).
    ///
    /// Without an ODF lookup only objects the database defines are placed;
    /// nebulae, planets and lights need [`MapDef::from_bzn_with`] or
    /// [`MapDef::from_bzn_in`].
    pub fn from_bzn(m: &sta_bzn::Map, db: &ContentDb) -> (MapDef, Vec<Warning>) {
        let c = MapDef::convert_bzn(m, db, &mut |_| None);
        (c.map, c.warnings)
    }

    /// [`MapDef::from_bzn`], looking up the ODFs the database lacks with `odfs`.
    pub fn from_bzn_with(m: &sta_bzn::Map, db: &ContentDb, odfs: &mut OdfLookup) -> (MapDef, Vec<Warning>) {
        let c = MapDef::convert_bzn(m, db, odfs);
        (c.map, c.warnings)
    }

    /// [`MapDef::from_bzn_with`] over an install: ODFs come from the index and
    /// the mounted files, layered as [`ContentDb::load`] reads them.
    pub fn from_bzn_in(m: &sta_bzn::Map, db: &ContentDb, vfs: &sta_vfs::Vfs, index: &crate::OdfIndex) -> (MapDef, Vec<Warning>) {
        let c = MapDef::convert_bzn_in(m, db, vfs, index);
        (c.map, c.warnings)
    }

    /// [`MapDef::from_bzn_in`] with its [`Counts`].
    pub fn convert_bzn_in(m: &sta_bzn::Map, db: &ContentDb, vfs: &sta_vfs::Vfs, index: &crate::OdfIndex) -> Conversion {
        Self::convert_bzn_in_context(m, None, db, vfs, index)
    }

    /// Convert the selected VFS map, using its stem relative to `bzn/` (without
    /// `.bzn`) for identity, diagnostics and A1's MDF companion. The internal
    /// BZN filename is never used for companion discovery. Existing unnamed
    /// conversion methods do not load companions.
    pub fn convert_bzn_named_in(m: &sta_bzn::Map, selected_stem: &str, db: &ContentDb, vfs: &sta_vfs::Vfs, index: &crate::OdfIndex) -> Conversion {
        Self::convert_bzn_in_context(m, Some(selected_stem), db, vfs, index)
    }

    fn convert_bzn_in_context(m: &sta_bzn::Map, selected_stem: Option<&str>, db: &ContentDb, vfs: &sta_vfs::Vfs, index: &crate::OdfIndex) -> Conversion {
        let mut cache: std::collections::HashMap<String, Option<Arc<sta_odf::Odf>>> = Default::default();
        let mut lookup = |name: &str| {
            let k = name.to_ascii_lowercase();
            cache.entry(k.clone()).or_insert_with(|| crate::odf::resolve_for_profile(&k, db.profile(), &mut |n, v| index.load(vfs, n, v)).ok().map(Arc::new)).clone()
        };
        let mut converted = Self::convert_bzn_context(m, selected_stem, db, &mut lookup);
        if matches!(converted.map.objective, MapObjective::CollectLatinum { .. })
            && !m.latinum_goal.is_some_and(|v| v.is_finite() && v > 0.0)
            && let Some(goal) = crate::layered::cfg_h(vfs, "RTS_CFG.h")
                .and_then(|cfg| cfg.f32("cfgLATINUM_COLLECT"))
                .filter(|goal| goal.is_finite() && *goal > 0.0)
        {
            converted.map.objective = MapObjective::CollectLatinum { goal: Fixed::from_f64(f64::from(goal)) };
        }
        if let MapObjective::Assault { duration, .. } = &mut converted.map.objective
            && !m.defend_time.is_some_and(|v| v.is_finite() && v >= 0.0)
            && let Some(seconds) = crate::layered::cfg_h(vfs, "RTS_CFG.h")
                .and_then(|cfg| cfg.f32("cfgDEFEND_TIME"))
                .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
        {
            *duration = Fixed::from_f64(f64::from(seconds));
        }
        if let (Some(a1), Some(name)) = (&m.a1, selected_stem) {
            // Camera paths alone do not make a campaign map a multiplayer map.
            converted.map.starts.clear();
            let companion = format!("bzn/{name}.mdf");
            let Some(bytes) = vfs.read(&companion) else { return converted };
            let bytes = match bytes {
                Ok(bytes) => bytes,
                Err(error) => {
                    converted.warnings.push(Warning::new(&companion, format!("A1 starts unavailable: {error}")));
                    return converted;
                }
            };
            // CON-42: the original reader never fails (bad count -> eight). STA64's
            // own choice, not a measured rule: a seat is offered only for a team
            // that has a `Camera_i` path, so only the leading run of existing
            // paths becomes seats (a team's native fallback point would stack
            // seats on the map centre; what the original does there is not measured).
            let (lo, size) = (m.min_extent, m.size);
            let centre = [(lo[0] + (lo[0] + size[0])) * 0.5, (lo[2] + (lo[2] + size[2])) * 0.5];
            let count = sta_bzn::a1::native_mdf_start_count(Some(&bytes));
            let found = (2..=count).rev().find_map(|k| sta_bzn::a1::player_start_positions(a1, k).ok());
            match found {
                Some(points) => {
                    if points.len() < usize::from(count) {
                        converted.warnings.push(Warning::new(
                            &companion,
                            format!("A1 start count {count}: only {} Camera_i paths usable; no seats for the rest", points.len()),
                        ));
                    }
                    converted.map.starts = points.into_iter().enumerate().map(|(i, pos)| StartPos {
                        slot: i as u8,
                        pos: vec3(pos),
                        heading: unit_xz(centre[0] - pos[0], centre[1] - pos[2]),
                    }).collect();
                }
                None => converted.warnings.push(Warning::new(&companion, format!("A1 starts unavailable: fewer than two usable Camera_i paths for count {count}"))),
            }
        }
        converted
    }

    /// The conversion with its [`Counts`].
    pub fn convert_bzn(m: &sta_bzn::Map, db: &ContentDb, odfs: &mut OdfLookup) -> Conversion {
        Self::convert_bzn_context(m, None, db, odfs)
    }

    fn convert_bzn_context(m: &sta_bzn::Map, selected_stem: Option<&str>, db: &ContentDb, odfs: &mut OdfLookup) -> Conversion {
        let mut warnings = Vec::new();
        let mut counts = Counts::default();
        let mut map = MapDef::empty();
        let file = m.file_name.trim();
        map.name = selected_stem.map(str::to_owned).unwrap_or_else(|| match file.len().checked_sub(4).filter(|&i| file.is_char_boundary(i) && file[i..].eq_ignore_ascii_case(".bzn")) {
            Some(i) => file[..i].to_owned(),
            None => file.to_owned(),
        });
        let text = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
        map.label = text(&m.description);
        map.mission = m.scripts.iter().find_map(|s| text(s));
        if db.profile() == crate::Profile::Sta1Classic && let Some(a1) = &m.a1 {
            match a1.team_values.len() {
                9 => map.a1_teams = a1.team_values.iter().skip(1).copied()
                    .map(sta_bzn::a1::A1TeamStart::from_words)
                    .map(crate::a1_start::Team::from)
                    .collect(),
                0 => {}
                n => warnings.push(Warning::new(&map.name, format!("expected 9 Armada I team records, found {n}. Ignoring the incomplete table"))),
            }
        }
        // The hooks share the Armada II race eligibility gate (static, #1793).
        // Assault has no race gate and also locks teams and starts in stock Armada II.
        let stock = db.profile() == crate::Profile::Sta2Classic;
        if stock || db.profile().has_fo_hook() {
            let kind = m.mission_type.trim();
            if kind.eq_ignore_ascii_case("mp-collect_latinum") {
                let authored = m.latinum_goal.filter(|v| v.is_finite() && *v > 0.0);
                let goal = Fixed::from_f64(f64::from(authored.unwrap_or(15_000.0)));
                if goal > Fixed::ZERO {
                    map.objective = MapObjective::CollectLatinum { goal };
                }
            } else if kind.eq_ignore_ascii_case("mp-ctf") {
                map.objective = MapObjective::CaptureTheFlag;
            } else if kind.eq_ignore_ascii_case("mp-colonize_planets") {
                map.objective = MapObjective::ColonizePlanets;
            } else if kind.eq_ignore_ascii_case("mp-defend_planet") {
                map.objective = MapObjective::DefendPlanet;
            } else if stock && kind.eq_ignore_ascii_case("mp-assault") {
                let duration = m.defend_time.filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(3600.0);
                let starts = m.start_locs.iter().skip(1).take(m.start_count.clamp(0, 8) as usize)
                    .enumerate().map(|(slot, start)| AssaultStart {
                        slot: slot as u8,
                        team: u8::try_from(start.team).ok().filter(|&team| team < 8),
                        race: text(&start.race).filter(|race| !race.eq_ignore_ascii_case("race-unspecified")),
                    }).collect();
                map.objective = MapObjective::Assault { duration: Fixed::from_f64(f64::from(duration)), starts };
            }
        }

        // Bounds: the extent vectors.
        let lo = m.min_extent;
        let hi = [lo[0] + m.size[0], lo[1] + m.size[1], lo[2] + m.size[2]];
        if m.size.iter().all(|v| v.is_finite() && *v > 0.0) && lo.iter().all(|v| v.is_finite()) {
            map.bounds = (vec3(lo), vec3(hi));
        } else {
            warnings.push(Warning::new(&map.name, "no usable map extent; the empty map's bounds stand"));
        }

        // Scenery that is plain data.
        map.scenery.sky = text(&m.background);
        map.scenery.starfield = text(&m.starfield_odf).map(|s| s.strip_suffix(".odf").or_else(|| s.strip_suffix(".ODF")).unwrap_or(&s).to_owned());
        map.scenery.ambient = m.ambient.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });

        // Objects. Warnings are grouped by (ODF, reason) and counted.
        let mut notes = Notes::new();
        // The belt paths the belts use, with their index among the map's paths (#1482).
        let mut belt_paths: Vec<(usize, BeltPath)> = Vec::new();
        // The `map.objects` index of each BZN object placed as a wormhole.
        let mut gates: Vec<Option<u32>> = vec![None; m.objects.len()];
        // The `map.objects` index of each BZN object placed as a unit.
        let mut placed: Vec<Option<usize>> = vec![None; m.objects.len()];
        // What the markers make beside their moons: after every object of the file, whose places the links and names count.
        let mut companions: Vec<MapObject> = Vec::new();
        for (index, o) in m.objects.iter().enumerate() {
            let t = &o.transform;
            let pos = vec3([t[9], t[10], t[11]]);
            let key = db.key(&o.odf).filter(|&k| db.unit(k).is_some());
            // A resource marker is placed as the moon the game swaps it for.
            let moon = key.and_then(|k| db.unit(k)).and_then(|d| {
                let variants = moon_variants(db, d, odfs);
                (!variants.is_empty()).then(|| variants[(o.entity_id as u64 % variants.len() as u64) as usize])
            });
            if let Some(def) = key.filter(|_| moon.is_some()).and_then(|k| db.unit(k)) {
                let heading = unit_xz(t[6], t[8]);
                companions.extend(marker_companions(db, def, o.entity_id as u64, odfs).into_iter().filter_map(|(k, offset)| Some(MapObject {
                    odf: db.unit(k)?.odf.clone(),
                    owner: None,
                    pos: crate::lifecycle::ReplaceClass::place(pos, heading, offset),
                    heading,
                    label: None,
                    initial: None,
                })));
            }
            let (key, placed_odf) = match moon.and_then(|k| db.unit(k)) {
                Some(m) => (moon, m.odf.clone()),
                None => (key, o.odf.clone()),
            };
            let (class, odf) = match key.and_then(|k| db.unit(k)) {
                Some(def) => (def.class.0.clone(), Some(Arc::clone(&def.raw))),
                None => {
                    let odf = odfs(&o.odf);
                    (odf.as_ref().and_then(|d| d.class_label()).unwrap_or("").trim().to_ascii_lowercase(), odf)
                }
            };
            let mut skip = |why: &'static str, n: &mut usize| {
                *n += 1;
                *notes.entry((o.odf.to_ascii_lowercase(), why)).or_default() += 1;
            };
            let Some(odf) = odf else {
                skip("no such ODF; not placed", &mut counts.skipped);
                continue;
            };
            match class.as_str() {
                "asteroidfield" => {
                    let radius = field_radius(&odf, db.profile());
                    if let Some(b) = belt_of(m, index, pos, &mut belt_paths, map.regions.len()) {
                        map.belts.push(b);
                    }
                    if db.profile() == crate::Profile::Sta1Classic
                        && let (Some(label), Ok(region)) = (text(&o.label), u32::try_from(map.regions.len()))
                    {
                        map.region_labels.push(RegionLabel { region, label });
                    }
                    map.regions.push(Region { kind: RegionKind::AsteroidField, odf: o.odf.clone(), shape: RegionShape::Sphere { centre: pos, radius: fx(radius) } });
                    counts.regions += 1;
                }
                "nebula_obj" => {
                    let radius = nebula_radius(&odf);
                    if let (Some(label), Ok(region)) = (text(&o.label), u32::try_from(map.regions.len())) {
                        map.region_labels.push(RegionLabel { region, label });
                    }
                    map.regions.push(Region { kind: RegionKind::Nebula, odf: o.odf.clone(), shape: RegionShape::Sphere { centre: pos, radius: fx(radius) } });
                    counts.regions += 1;
                }
                "background_obj" => {
                    let name = o.odf.to_ascii_lowercase();
                    if name.starts_with("map_planet") {
                        let radius = odf.f32("ScaleSOD").filter(|s| *s > 0.0).unwrap_or(1.0);
                        map.scenery.planets.push(SceneryPlanet { odf: o.odf.clone(), pos: [t[9], t[10], t[11]], radius });
                        counts.planets += 1;
                    } else if is_map_light(&name) && odf.i64("hidden").unwrap_or(0) != 0 {
                        let back = |v: f32| if v.is_finite() { -v * 30000.0 } else { 0.0 };
                        map.scenery.lights.push(SceneryLight { pos: [back(t[6]), back(t[7]), back(t[8])], colour: o.light_colour.unwrap_or([1.0; 3]) });
                        counts.lights += 1;
                    } else {
                        skip("background prop; only the map view draws it, the simulation does not carry it", &mut counts.props);
                    }
                }
                _ if key.is_some() => {
                    if class == "wormhole_obj" {
                        gates[index] = u32::try_from(map.objects.len()).ok();
                        let named = m.version > WORMHOLE_NAME_VERSION && !o.instance_name_raw.is_empty();
                        if let (Some(gate), true) = (gates[index], named) {
                            map.wormhole_names.push(WormholeName { gate, name: o.instance_name_raw.clone() });
                        }
                    } else if let (false, Ok(object)) = (o.instance_name.is_empty(), u32::try_from(map.objects.len())) {
                        map.object_names.push(ObjectName { object, name: object_name(o) });
                    }
                    if let Some(pools) = m.craft_overrides.get(&o.entity_id).and_then(|v| v.shields)
                        && let Ok(slot) = u32::try_from(map.objects.len())
                        && pools.iter().flatten().all(|v| v.is_finite() && (0.0..=1.0e9).contains(v))
                    {
                        map.quad_shields.insert(slot, pools.map(|pair| pair.map(|n| Fixed::from_f64(f64::from(n)))));
                    }
                    placed[index] = Some(map.objects.len());
                    map.objects.push(MapObject {
                        odf: placed_odf,
                        // A wormhole is never a seat's (its BZN team is not an owner; a few stock ones carry 1 or 4).
                        owner: if o.team > 0 && class != "wormhole_obj" { u8::try_from(o.team - 1).ok() } else { None },
                        pos,
                        heading: unit_xz(t[6], t[8]),
                        label: text(&o.label),
                        initial: o.a1_state.as_ref().and_then(InitialState::from_a1),
                    });
                    counts.objects += 1;
                }
                _ => skip("not a unit definition; not placed", &mut counts.skipped),
            }
        }
        counts.companions = companions.len();
        map.objects.append(&mut companions);
        for ((odf, why), n) in notes {
            warnings.push(Warning::new(&odf, format!("{}: {n} object(s): {why}", map.name)));
        }
        map.wormhole_links = wormhole_links(m, &gates, &mut warnings, &map.name);
        put_stations_in_orbit(m, db, &placed, &mut map.objects);
        map.belt_paths = belt_paths.into_iter().map(|(_, p)| p).collect();

        // Start locations: entry 0 is the neutral slot, entry n is seat n - 1.
        let multiplayer = m.mission_type.trim().to_ascii_lowercase().starts_with("mp");
        let default = m.start_locs.first().map(|l| l.pos);
        let limit = if multiplayer { m.start_count.max(0) as usize } else { usize::MAX };
        let centre = [(lo[0] + hi[0]) * 0.5, (lo[2] + hi[2]) * 0.5];
        for (i, loc) in m.start_locs.iter().enumerate().skip(1).take(limit.min(255)) {
            if let Some(level) = start_kind_level(db.profile(), &loc.kind) {
                map.start_levels.push(((i - 1) as u8, level));
            }
            let at_default = default.is_some_and(|d| d[0] == loc.pos[0] && d[2] == loc.pos[2]);
            if (!multiplayer && at_default) || !loc.pos.iter().all(|v| v.is_finite()) {
                continue;
            }
            map.starts.push(StartPos { slot: (i - 1) as u8, pos: vec3(loc.pos), heading: unit_xz(centre[0] - loc.pos[0], centre[1] - loc.pos[2]) });
        }
        if multiplayer && map.starts.len() < m.start_count.max(0) as usize {
            warnings.push(Warning::new(&map.name, format!("{} start location(s) announced, {} found", m.start_count, map.starts.len())));
        }
        Conversion { map, warnings, counts, placed }
    }

    pub fn assault_start(&self, slot: u8) -> Option<&AssaultStart> {
        let MapObjective::Assault { starts, .. } = &self.objective else { return None };
        starts.iter().find(|start| start.slot == slot)
    }

    /// The start position of seat `slot`, if the map has one.
    pub fn start_for(&self, slot: u8) -> Option<&StartPos> {
        self.starts.iter().find(|s| s.slot == slot)
    }

    /// The objects the map gives seat `slot` (a mission's starting forces).
    pub fn owned_by(&self, slot: u8) -> impl Iterator<Item = &MapObject> {
        self.objects.iter().filter(move |o| o.owner == Some(slot))
    }

    /// The bench's built-in empty map: nothing in it, a plain black sky.
    /// Bounds are 16384 across and 4096 high, about a stock 4-player map.
    pub fn empty() -> MapDef {
        let half = Vec3 { x: Fixed::from_int(8192), y: Fixed::from_int(2048), z: Fixed::from_int(8192) };
        MapDef {
            name: "empty".into(),
            label: None,
            mission: None,
            bounds: (Vec3 { x: -half.x, y: -half.y, z: -half.z }, half),
            starts: Vec::new(),
            objects: Vec::new(),
            regions: Vec::new(),
            scenery: Scenery::default(),
            wormhole_links: Vec::new(),
            wormhole_names: Vec::new(),
            object_names: Vec::new(),
            quad_shields: Default::default(),
            region_labels: Vec::new(),
            belt_paths: Vec::new(),
            belts: Vec::new(),
            objective: MapObjective::ToTheDeath,
            a1_teams: Vec::new(),
            start_levels: Vec::new(),
        }
    }
}

/// Armada I (#1482): the belt the asteroid field `index` of the map (at `pos`, to be region `region`)
/// moves along. Its class payload binds it to the first path with that label (labels compared
/// exactly). A path with fewer than two points or of a different type leaves the field unbound.
/// A zero-speed path reserves its lane in the planner while the field stays in place. Its place on the path is worked
/// out again here, as the original does at load ([`BeltPath::attach`]). Armada II and Fleet Operations
/// never move a field whatever their paths' belt speed says (their belt-move code has no caller; read
/// from the executable, static): their maps have no such binding here.
fn belt_of(m: &sta_bzn::Map, index: usize, pos: Vec3, paths: &mut Vec<(usize, BeltPath)>, region: usize) -> Option<AsteroidBelt> {
    let a1 = m.a1.as_ref()?;
    let binding = a1.belt_bindings.get(index)?.as_ref()?;
    let (at, path) = a1.paths.iter().enumerate().find(|(_, p)| p.label == binding.label)?;
    let speed = path.asteroid_belt_speed;
    if path.path_type != BELT_PATH_TYPE || !speed.is_finite() || path.points.len() < 2 {
        return None;
    }
    let slot = match paths.iter().position(|(i, _)| *i == at) {
        Some(slot) => slot,
        None => {
            paths.push((at, BeltPath::new(path.points.iter().map(|&p| vec3(p)).collect(), fx(speed))));
            paths.len() - 1
        }
    };
    let (t, offset) = paths[slot].1.attach(pos);
    Some(AsteroidBelt { region: u32::try_from(region).ok()?, path: u32::try_from(slot).ok()?, offset, t })
}

/// The partners a map file names for its placed wormholes (`gates`: the `map.objects` index of each
/// BZN object placed as one). A wormhole's class payload opens with its partner reference (the only wormhole
/// field a map save writes; read from the executable, static, and from data): a null
/// reference is no partner, the reference of another placed wormhole is that one. One-way references are
/// kept as they are. A reference to anything else is not carried (warned), so that wormhole keeps the
/// profile's pairing. Armada II uses the kind-8 pointer after the transform.
fn wormhole_links(m: &sta_bzn::Map, gates: &[Option<u32>], warnings: &mut Vec<Warning>, name: &str) -> Vec<WormholeLink> {
    let a1 = m.a1.as_ref().filter(|a| a.payload_refs.len() == m.objects.len() && a.object_refs.len() == m.objects.len());
    let addresses: std::collections::BTreeMap<_, _> = gates.iter().enumerate().filter_map(|(i, gate)| {
        let gate = (*gate)?;
        let address = if let Some(a1) = a1 { a1.object_refs[i] } else { m.objects[i].a2_references?.object };
        (address != 0).then_some((address, gate))
    }).collect();
    let mut links = Vec::new();
    for (i, gate) in gates.iter().enumerate() {
        let payload = if let Some(a1) = a1 { a1.payload_refs[i] } else { m.objects[i].a2_references.and_then(|r| r.payload) };
        let (Some(gate), Some(reference)) = (*gate, payload) else { continue };
        let partner = match reference {
            0 => None,
            r => match addresses.get(&r) {
                Some(&p) => Some(p),
                None => {
                    warnings.push(Warning::new(&m.objects[i].odf, format!("{name}: a wormhole's partner is not a placed wormhole; not linked")));
                    if a1.is_some() { continue; }
                    None
                }
            },
        };
        links.push(WormholeLink { gate, partner });
    }
    links
}

/// The newest map version without the planet of an orbital station (read from the executable, static).
const NO_STATION_PLANET_VERSION: u32 = 2064;

/// Puts each orbital station on the ring of the planet its map entry names, at its bearing from the planet,
/// from however far away (`placed`: the `objects` index of each BZN object). Rule (Armada II; read from the
/// executable, static): the station keeps that planet and stands on its ring from the first tick on. A station that
/// names no planet that takes one stays where the map has it; no such map can be loaded in the original.
fn put_stations_in_orbit(m: &sta_bzn::Map, db: &ContentDb, placed: &[Option<usize>], objects: &mut [MapObject]) {
    if m.version <= NO_STATION_PLANET_VERSION {
        return;
    }
    let def = |o: &MapObject| db.key(&o.odf).and_then(|k| db.unit(k));
    for (i, handle) in m.objects.iter().enumerate().filter_map(|(i, o)| Some((i, o.a2_class_handle?))) {
        let Some(station) = placed[i].filter(|&at| def(&objects[at]).is_some_and(|d| d.orbit_time.is_some())) else { continue };
        let planet = m.objects.iter().zip(placed).filter(|(o, _)| o.entity_id == handle).find_map(|(_, &at)| {
            let planet = &objects[at?];
            let d = def(planet).filter(|d| d.can_have_orbital_station)?;
            Some((planet.pos, d.class_radius()))
        });
        let Some((centre, radius)) = planet else { continue };
        let (pos, heading) = crate::orbital_income::on_orbit(centre, radius, objects[station].pos);
        (objects[station].pos, objects[station].heading) = (pos, heading);
    }
}

/// Class label of the weapon that swaps a marker for another object.
const REPLACE_CLASS: &str = "replaceweapon";

/// A nebula's effect radius, world units: `effectRadius` as written (through the parent chain), 0
/// without one. Rule (read from the executables, static; every game): no clamp; the nebula marks the
/// grid cells whose centre lies within the radius, so 0 covers only a cell centred exactly on it; the
/// class constructor writes no default, so a chain without the key leaves it 0 (inferred). A negative
/// radius is taken as 0 (STA64's).
pub fn nebula_radius(odf: &sta_odf::Odf) -> f32 {
    odf.f32("effectRadius").filter(|r| r.is_finite()).unwrap_or(0.0).max(0.0)
}

/// The size STA64 draws a nebula's gas and fades its puffs at, world units: its [`nebula_radius`],
/// or [`NEBULA_DRAW_RADIUS`] for one without an effect radius. The originals draw a nebula by its
/// model and never size the drawing by `effectRadius`, so this is STA64's own.
pub fn nebula_draw_radius(odf: &sta_odf::Odf) -> f32 {
    Some(nebula_radius(odf)).filter(|r| *r > 0.0).unwrap_or(NEBULA_DRAW_RADIUS)
}

/// STA64's drawing size for a nebula without an effect radius ([`nebula_draw_radius`]).
pub const NEBULA_DRAW_RADIUS: f32 = 300.0;

/// An asteroid field's radius, world units; the one reading, shared like [`nebula_radius`]. Armada II family:
/// `fieldRadius`, else [`DEFAULT_FIELD_RADIUS`], an authored value kept as it is (STA64 reads a negative one as zero).
/// Armada I (its own default is not established) and Native: a positive `fieldRadius`, else [`NATIVE_FIELD_RADIUS`].
pub fn field_radius(odf: &sta_odf::Odf, profile: crate::Profile) -> f32 {
    let authored = odf.f32("fieldRadius").filter(|r| r.is_finite());
    if profile.is_armada2() {
        authored.map_or(DEFAULT_FIELD_RADIUS, |r| r.max(0.0))
    } else {
        authored.filter(|r| *r > 0.0).unwrap_or(NATIVE_FIELD_RADIUS)
    }
}

/// `fieldRadius` of an asteroid field whose ODF has none (Armada II family; read from the executables, static).
pub const DEFAULT_FIELD_RADIUS: f32 = 100.0;

/// STA64's own field radius where no game's default applies: Native, Armada I (not established) and a field whose
/// ODF cannot be read.
pub const NATIVE_FIELD_RADIUS: f32 = 200.0;

/// The moon definitions a resource marker (`trigger_dilithium`, ...) is swapped for when
/// the map starts in the Fleet Operations profiles (and Native): for each of its weapons that is a `replaceweapon`, the
/// `replacement0class<N>` ODFs (N from 0 up, until one is missing) that the database defines
/// as resource nodes. Empty for anything that is not a marker. The sim places the moon, so
/// the node is a resource whatever the marker's own class says.
pub fn moon_variants(db: &ContentDb, def: &crate::UnitDef, odfs: &mut OdfLookup) -> Vec<crate::ContentKey> {
    let mut out = Vec::new();
    for weapon in replace_weapons(db, def, odfs) {
        for n in 0.. {
            let Some(name) = weapon.str(&format!("replacement0class{n}")) else { break };
            if let Some(k) = db.key(name.trim())
                && db.unit(k).is_some_and(|u| u.resource.is_some())
                && !out.contains(&k)
            {
                out.push(k);
            }
        }
    }
    out
}

/// What a resource marker's `replaceweapon`s make beside its moon, with the offset from the marker: one object for each
/// further entry (`replacement<N>class*`, N from 1) of a weapon in `replacementMode` 0, which makes every entry
/// ([`crate::lifecycle::ReplaceDef::chosen`]). Fleet Operations data puts a hidden craft on each moon this way, for weapons
/// to find. Read from the hooks, static. `id`, the marker's own, picks among an entry's classes as it picks the moon, where
/// the original draws by weight.
pub fn marker_companions(db: &ContentDb, def: &crate::UnitDef, id: u64, odfs: &mut OdfLookup) -> Vec<(crate::ContentKey, [Fixed; 3])> {
    let mut out = Vec::new();
    for weapon in replace_weapons(db, def, odfs) {
        let Some(replace) = crate::lifecycle::replace_def(&weapon).filter(|r| r.mode == 0) else { continue };
        for entry in replace.chosen("", &def.odf).into_iter().skip(1) {
            let class = &entry.classes[(id % entry.classes.len() as u64) as usize];
            out.extend(db.key(&class.odf).filter(|&k| db.unit(k).is_some()).map(|k| (k, class.offset)));
        }
    }
    out
}

/// The `replaceweapon`s among a unit's weapons, in slot order. The swap is the Fleet Operations hooks' own: Armada I and
/// stock Armada II have no such class and place a marker as its own class (read from the executables and hooks, static).
fn replace_weapons(db: &ContentDb, def: &crate::UnitDef, odfs: &mut OdfLookup) -> Vec<Arc<sta_odf::Odf>> {
    if db.profile().is_stock_armada() {
        return Vec::new();
    }
    // The weapon is read from the unit's own ODF keys: the database does not define
    // `replaceweapon`s, so they are not among its hardpoints.
    (1..=8)
        .filter_map(|n| odfs(def.raw.str(&format!("weapon{n}"))?.trim()))
        .filter(|weapon| weapon.class_label().is_some_and(|c| c.trim().eq_ignore_ascii_case(REPLACE_CLASS)))
        .collect()
}

/// The name the map gives `o`, its bytes read as the class files are
/// ([`crate::strings::decode_text`]), so that it meets the same entry of the class's name list. A
/// name edited since the map was read no longer goes with its bytes and is taken as it is.
fn object_name(o: &sta_bzn::MapObject) -> String {
    if String::from_utf8_lossy(&o.instance_name_raw).trim() != o.instance_name {
        return o.instance_name.clone();
    }
    crate::strings::decode_text(&o.instance_name_raw).trim().to_owned()
}

#[cfg(test)]
mod tests {
    /// The one reading of the radius keys: the region conversion uses it (the values the sim has
    /// always had), the map view and the minimap too.
    #[test]
    fn the_nebula_and_belt_radius_keys_have_one_reading() {
        let odf = |text: &str| sta_odf::resolve("t", &mut |_| Some(text.to_owned())).unwrap();
        assert_eq!(nebula_radius(&odf("effectRadius = 450\n")), 450.0);
        assert_eq!(nebula_radius(&odf("")), 0.0, "no key: no effect");
        assert_eq!(nebula_radius(&odf("effectRadius = 5\n")), 5.0, "no clamp");
        assert_eq!(nebula_radius(&odf("effectRadius = 9000\n")), 9000.0, "no clamp");
        assert_eq!(nebula_radius(&odf("effectRadius = -40\n")), 0.0);
        assert_eq!(nebula_draw_radius(&odf("")), NEBULA_DRAW_RADIUS);
        assert_eq!(nebula_draw_radius(&odf("effectRadius = 9000\n")), 9000.0);
        use crate::Profile;
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(field_radius(&odf("fieldRadius = 125\n"), profile), 125.0);
            assert_eq!(field_radius(&odf(""), profile), DEFAULT_FIELD_RADIUS, "{profile:?}: no key, the engine's default");
            assert_eq!(field_radius(&odf("fieldRadius = 0\n"), profile), 0.0, "{profile:?}: an authored zero stays zero");
            assert_eq!(field_radius(&odf("fieldRadius = -4\n"), profile), 0.0);
        }
        for profile in [Profile::Sta1Classic, Profile::Native] {
            assert_eq!(field_radius(&odf("fieldRadius = 125\n"), profile), 125.0);
            assert_eq!(field_radius(&odf(""), profile), NATIVE_FIELD_RADIUS, "{profile:?}");
            assert_eq!(field_radius(&odf("fieldRadius = 0\n"), profile), NATIVE_FIELD_RADIUS, "{profile:?}");
        }
    }

    use super::*;

    #[test]
    fn empty_map_is_empty() {
        let m = MapDef::empty();
        assert!(m.starts.is_empty() && m.objects.is_empty() && m.regions.is_empty());
        assert!(m.bounds.0.x < m.bounds.1.x && m.bounds.0.y < m.bounds.1.y && m.bounds.0.z < m.bounds.1.z);
    }

    fn obj(odf: &str, team: i32, label: &str, at: [f32; 3], front: [f32; 3]) -> sta_bzn::MapObject {
        let mut t = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, front[0], front[1], front[2], at[0], at[1], at[2]];
        t[6..9].copy_from_slice(&front);
        sta_bzn::MapObject { odf: odf.into(), team, label: label.into(), transform: t, ..Default::default() }
    }

    fn loc(x: f32, z: f32) -> sta_bzn::StartLoc {
        sta_bzn::StartLoc { pos: [x, 0.0, z], kind: "player".into(), team: -1, race: String::new() }
    }

    /// ODFs by name for the lookups, as text.
    fn lookup<'a>(odfs: &'a [(&'a str, &'a str)]) -> impl FnMut(&str) -> Option<Arc<sta_odf::Odf>> {
        move |name| {
            let load = &mut |n: &str| odfs.iter().find(|(k, _)| k.eq_ignore_ascii_case(n.trim_end_matches(".odf"))).map(|(_, v)| (*v).to_owned());
            sta_odf::resolve(name, load).ok().map(Arc::new)
        }
    }

    const ODFS: &[(&str, &str)] = &[
        ("fx_nebula", "[GameObjectClass]\nclassLabel = \"nebula_obj\"\neffectRadius = 450\n"),
        ("fx_field", "[GameObjectClass]\nclassLabel = \"asteroidfield\"\nfieldRadius = 125\n"),
        ("map_planet_x", "[GameObjectClass]\nclassLabel = \"background_obj\"\nScaleSOD = 0.6\n"),
        ("dlight", "[GameObjectClass]\nclassLabel = \"background_obj\"\nhidden = 1\n"),
        ("map_dust", "[GameObjectClass]\nclassLabel = \"background_obj\"\n"),
        ("map_wormhole", "[GameObjectClass]\nclassLabel = \"wormhole_obj\"\n"),
    ];

    fn sample() -> sta_bzn::Map {
        sta_bzn::Map {
            file_name: "Sample.BZN".into(),
            description: "A Sample".into(),
            mission_type: "mp-regular".into(),
            scripts: vec!["sample.lua".into()],
            min_extent: [0.0, -500.0, 0.0],
            size: [10000.0, 1000.0, 10000.0],
            ambient: [0.25, 0.5, 2.0],
            background: "env_blue".into(),
            starfield_odf: "stars_default.odf".into(),
            start_count: 2,
            start_locs: vec![loc(5000.0, 5000.0), loc(1000.0, 5000.0), loc(9000.0, 5000.0), loc(5000.0, 5000.0)],
            team_colours: Vec::new(),
            objects: vec![
                obj("fx_moon", 0, "moon", [10.0, 0.0, 20.0], [0.0, 0.0, 1.0]),
                obj("fx_station", 2, "", [30.0, 5.0, 40.0], [3.0, 0.0, 4.0]),
                obj("fx_nebula", 0, "", [100.0, 0.0, 200.0], [0.0, 0.0, 1.0]),
                obj("fx_field", 0, "", [300.0, 0.0, 400.0], [0.0, 0.0, 1.0]),
                obj("map_planet_x", 0, "", [20000.0, -3000.0, 15000.0], [0.0, 0.0, 1.0]),
                obj("dlight", 0, "", [0.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
                obj("map_dust", 0, "", [1.0, 2.0, 3.0], [0.0, 0.0, 1.0]),
                obj("map_wormhole", 0, "", [1.0, 2.0, 3.0], [0.0, 0.0, 1.0]),
                obj("nonesuch", 0, "", [1.0, 2.0, 3.0], [0.0, 0.0, 1.0]),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn a_wormhole_the_database_defines_is_placed_with_its_label() {
        let fake = crate::fake::db();
        let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for w in fake.weapons().cloned() {
            b = b.weapon(w);
        }
        for u in fake.units().cloned() {
            b = b.unit(u);
        }
        let db = b.unit(crate::UnitDef::new("fx_gate", "wormhole_obj")).build().unwrap();
        let m = sta_bzn::Map {
            min_extent: [0.0, -500.0, 0.0],
            size: [10000.0, 1000.0, 10000.0],
            objects: vec![obj("fx_gate", 2, "WormholeEntrance1", [10.0, 0.0, 20.0], [0.0, 0.0, 1.0])],
            ..Default::default()
        };
        let c = MapDef::convert_bzn(&m, &db, &mut lookup(ODFS));
        assert_eq!(c.counts, Counts { objects: 1, ..Default::default() });
        assert_eq!(c.map.objects.iter().map(|o| (o.odf.as_str(), o.owner, o.label.as_deref())).collect::<Vec<_>>(), [("fx_gate", None, Some("WormholeEntrance1"))]);
    }

    /// #1482: an Armada I asteroid field bound to an asteroid-belt path with a speed gets a belt: its place on
    /// the path worked out at load; fields of one path share it. A zero-speed binding keeps its
    /// path for the planner. A path of another type, an unknown label and no binding are skipped.
    #[test]
    fn an_armada_one_field_bound_to_a_belt_path_moves_on_it() {
        let db = crate::fake::db();
        let field = |x: f32, z: f32| obj("fx_field", 0, "", [x, 0.0, z], [0.0, 0.0, 1.0]);
        let mut m = sta_bzn::Map {
            min_extent: [0.0, -500.0, 0.0],
            size: [10000.0, 1000.0, 10000.0],
            objects: vec![field(110.0, 10.0), field(0.0, 0.0), field(5.0, 5.0), field(6.0, 6.0), field(7.0, 7.0), field(8.0, 8.0)],
            ..Default::default()
        };
        let bind = |label: &str| Some(sta_bzn::a1::BeltBinding { label: label.into(), offset: [0.0; 3], closest_t: 0.0, time: 0.0, speed: 0.0 });
        let path = |label: &str, path_type: i32, speed: f32| sta_bzn::a1::AiPath {
            reference: 0,
            label: label.into(),
            points: vec![[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [200.0, 0.0, 0.0]],
            path_type,
            asteroid_belt_speed: speed,
        };
        m.a1 = Some(sta_bzn::a1::MapData {
            header: sta_bzn::a1::Header { version: 2051, save_game_desc: [0; 128], binary_save: true, metadata_offset: 0 },
            terrain_name: String::new(),
            source_bounds: ([0.0; 3], [100.0; 3]),
            resized: false,
            declared_object_count: 6,
            object_refs: vec![1, 2, 3, 4, 5, 6],
            payload_refs: Vec::new(),
            belt_bindings: vec![bind("belt"), bind("belt"), bind("still"), bind("route"), bind("nowhere"), None],
            initial_positions: vec![[0.0; 3]; 6],
            mission_title: [0; 64],
            mission_reference: 0,
            team_values: Vec::new(),
            paths: vec![path("route", 0, 0.1), path("still", 3, 0.0), path("belt", 3, 0.1), path("belt", 3, 0.5)],
            areas: Vec::new(),
        });
        let c = MapDef::convert_bzn(&m, &db, &mut lookup(ODFS));
        assert_eq!(c.map.regions.len(), 6);
        assert_eq!(c.map.belt_paths.len(), 2, "the two belt fields share the first path of that label, beside the stopped path");
        assert_eq!(c.map.belt_paths[0].speed, Fixed::from_f64(f64::from(0.1f32)));
        assert_eq!(c.map.belt_paths[1].speed, Fixed::ZERO);
        let near = |a: Fixed, b: f64| (a.to_f32() as f64 - b).abs() < 1e-3;
        let b = &c.map.belts;
        assert_eq!(b.iter().map(|b| (b.region, b.path)).collect::<Vec<_>>(), [(0, 0), (1, 0), (2, 1)]);
        assert!(near(b[0].t, 1.1) && near(b[0].offset.x, 0.0) && near(b[0].offset.z, 10.0), "{:?}", b[0]);
        assert!(near(b[1].t, 0.0) && b[1].offset == Vec3::ZERO, "{:?}", b[1]);
        // Without the Armada I body (an Armada II map) nothing moves.
        m.a1 = None;
        assert!(MapDef::convert_bzn(&m, &db, &mut lookup(ODFS)).map.belts.is_empty());
    }

    /// #1482: the path position: per segment a Hermite curve through the points (a straight, evenly spaced
    /// path stays straight), the first point before the start, the last at or past the end, a segment with
    /// coincident ends at its first point.
    #[test]
    fn a_belt_path_is_a_hermite_curve_through_its_points() {
        let v = |x: i32, z: i32| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) };
        let close = |a: Vec3, b: Vec3| [a.x - b.x, a.y - b.y, a.z - b.z].iter().all(|d| d.abs() < Fixed::from_f64(1e-3));
        let line = BeltPath::new(vec![v(0, 0), v(100, 0), v(200, 0)], Fixed::ONE);
        assert!(close(line.at(Fixed::from_f64(0.25)), v(25, 0)));
        assert!(close(line.at(Fixed::from_f64(1.5)), v(150, 0)));
        assert_eq!(line.at(Fixed::from_int(-1)), v(0, 0));
        assert_eq!(line.at(Fixed::from_int(2)), v(200, 0));
        assert_eq!(line.at(Fixed::from_int(7)), v(200, 0));
        // A right-angle corner: the tangents are the unit chords round each end scaled by the segment's
        // length (100): at the first point from the mirrored point before it, (100, 0, 0); at the second
        // from the first point to the third, (100, 0, 100) / |..| * 100. Halfway (h00 = h01 = 0.5,
        // h10 = 0.125, h11 = -0.125): x = 50 + 12.5 - 0.125 m, z = -0.125 m.
        let corner = BeltPath::new(vec![v(0, 0), v(100, 0), v(100, 100)], Fixed::ONE);
        let m = 100.0 / 2f64.sqrt();
        let mid = corner.at(Fixed::from_f64(0.5));
        let want = Vec3 { x: Fixed::from_f64(62.5 - 0.125 * m), y: Fixed::ZERO, z: Fixed::from_f64(-0.125 * m) };
        assert!(close(mid, want), "{mid:?} {want:?}");
        // Coincident ends.
        let still = BeltPath::new(vec![v(0, 0), v(0, 0), v(50, 0)], Fixed::ONE);
        assert_eq!(still.at(Fixed::from_f64(0.5)), v(0, 0));
    }

    #[test]
    fn an_armada_one_map_carries_the_partners_its_wormholes_name() {
        let fake = crate::fake::db();
        let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for w in fake.weapons().cloned() {
            b = b.weapon(w);
        }
        for u in fake.units().cloned() {
            b = b.unit(u);
        }
        let db = b.unit(crate::UnitDef::new("fx_gate", "wormhole_obj")).build().unwrap();
        let gate = |x: f32| obj("fx_gate", 0, "", [x, 0.0, 0.0], [0.0, 0.0, 1.0]);
        // BZN order: gate, moon, gate, gate, unknown ODF, gate (map.objects: 0 gate, 1 moon, 2, 3, 4 gates).
        let mut m = sta_bzn::Map {
            min_extent: [0.0, -500.0, 0.0],
            size: [10000.0, 1000.0, 10000.0],
            objects: vec![gate(1.0), obj("fx_moon", 0, "", [5.0, 0.0, 0.0], [0.0, 0.0, 1.0]), gate(2.0), gate(3.0), obj("nonesuch", 0, "", [6.0, 0.0, 0.0], [0.0, 0.0, 1.0]), gate(4.0)],
            ..Default::default()
        };
        m.a1 = Some(sta_bzn::a1::MapData {
            header: sta_bzn::a1::Header { version: 2051, save_game_desc: [0; 128], binary_save: true, metadata_offset: 0 },
            terrain_name: String::new(),
            source_bounds: ([0.0; 3], [100.0; 3]),
            resized: false,
            declared_object_count: 6,
            object_refs: vec![0x10, 0x20, 0x30, 0x40, 0x50, 0x60],
            // The first names the fourth BZN object (not its neighbour), which names it back; the
            // third has a null partner; the sixth names the unknown object and is not linked.
            payload_refs: vec![Some(0x40), Some(0), Some(0), Some(0x10), None, Some(0x50)],
            belt_bindings: Vec::new(),
            initial_positions: vec![[0.0; 3]; 6],
            mission_title: [0; 64],
            mission_reference: 0,
            team_values: Vec::new(),
            paths: Vec::new(),
            areas: Vec::new(),
        });
        let c = MapDef::convert_bzn(&m, &db, &mut lookup(ODFS));
        assert_eq!(c.map.objects.iter().map(|o| o.odf.as_str()).collect::<Vec<_>>(), ["fx_gate", "fx_moon", "fx_gate", "fx_gate", "fx_gate"]);
        assert_eq!(
            c.map.wormhole_links,
            [WormholeLink { gate: 0, partner: Some(3) }, WormholeLink { gate: 2, partner: None }, WormholeLink { gate: 3, partner: Some(0) }]
        );
        assert!(c.warnings.iter().any(|w| w.message.contains("partner is not a placed wormhole")), "{:?}", c.warnings);
        // A map without the Armada I body names no partners.
        m.a1 = None;
        assert!(MapDef::convert_bzn(&m, &db, &mut lookup(ODFS)).map.wormhole_links.is_empty());
        for (i, object, payload) in [(0, 0x10, 0x40), (2, 0x30, 0), (3, 0x40, 0x10), (5, 0x60, 0x50)] {
            m.objects[i].a2_references = Some(sta_bzn::A2ObjectReferences { object, payload: Some(payload) });
        }
        assert_eq!(MapDef::convert_bzn(&m, &db, &mut lookup(ODFS)).map.wormhole_links,
            [WormholeLink { gate: 0, partner: Some(3) }, WormholeLink { gate: 2, partner: None },
                WormholeLink { gate: 3, partner: Some(0) }, WormholeLink { gate: 4, partner: None }]);
    }

    /// An orbital station stands on the ring of the planet its map entry names, however far off the map has it and
    /// though another planet is nearer.
    #[test]
    fn a_map_puts_an_orbital_station_on_the_ring_of_its_planet() {
        let mut planet = crate::UnitDef::new("fx_world", "planet");
        (planet.radius, planet.build_radius, planet.can_have_orbital_station) = (Fixed::from_int(90), Fixed::from_int(125), true);
        let mut station = crate::UnitDef::new("fx_orbital", "p_mining");
        station.orbit_time = Some(Fixed::from_int(100));
        let rock = crate::UnitDef::new("fx_rock", "planet");
        let db = ContentDb::builder().profile(crate::Profile::Sta2Classic).unit(planet).unit(station).unit(rock).build().unwrap();
        let handle = |n: i32| i32::MIN + n;
        let thing = |odf: &str, id: i32, names: Option<i32>, at: [f32; 3]| sta_bzn::MapObject {
            entity_id: handle(id), a2_class_handle: names.map(handle), ..obj(odf, 1, "", at, [1.0, 0.0, 0.0])
        };
        let mut m = sta_bzn::Map {
            version: NO_STATION_PLANET_VERSION + 1,
            min_extent: [0.0, -500.0, 0.0],
            size: [10000.0, 1000.0, 10000.0],
            objects: vec![
                // Two planets, then stations: far from the one it names and near the other, one that names a rock,
                // one that names nothing.
                thing("fx_world", 1, None, [1000.0, 40.0, 1000.0]),
                thing("fx_world", 2, None, [2000.0, 0.0, 1000.0]),
                thing("fx_orbital", 3, Some(1), [1000.0, 0.0, 1900.0]),
                thing("fx_rock", 4, None, [5000.0, 0.0, 5000.0]),
                thing("fx_orbital", 5, Some(4), [5000.0, 0.0, 5300.0]),
                thing("fx_orbital", 6, None, [2000.0, 0.0, 1700.0]),
            ],
            ..Default::default()
        };
        let place = |m: &sta_bzn::Map, i: usize| {
            let map = MapDef::convert_bzn(m, &db, &mut lookup(&[])).map;
            (map.objects[i].pos.to_f32(), map.objects[i].heading)
        };
        // Class radius 125 and 75 above it, at the planet's height, facing outward.
        assert_eq!(place(&m, 2), ([1000.0, 40.0, 1200.0], (Fixed::ZERO, Fixed::ONE)));
        let east = (Fixed::ONE, Fixed::ZERO);
        assert_eq!(place(&m, 4), ([5000.0, 0.0, 5300.0], east), "a rock takes no station");
        assert_eq!(place(&m, 5), ([2000.0, 0.0, 1700.0], east), "no planet named");
        // An older map has no such entry.
        m.version = NO_STATION_PLANET_VERSION;
        assert_eq!(place(&m, 2), ([1000.0, 0.0, 1900.0], east));
    }

    #[test]
    fn a_map_carries_the_names_it_gives_its_wormholes() {
        let fake = crate::fake::db();
        let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for w in fake.weapons().cloned() {
            b = b.weapon(w);
        }
        for u in fake.units().cloned() {
            b = b.unit(u);
        }
        let db = b.unit(crate::UnitDef::new("fx_gate", "wormhole_obj")).build().unwrap();
        let named = |odf: &str, x: f32, name: &[u8]| {
            let mut o = obj(odf, 0, "", [x, 0.0, 0.0], [0.0, 0.0, 1.0]);
            o.instance_name = String::from_utf8_lossy(name).trim().to_owned();
            o.instance_name_raw = name.to_vec();
            o
        };
        // BZN order: a named moon, an unknown ODF, a named gate, an unnamed gate, a named gate
        // (map.objects: 0 moon, 1, 2, 3 gates).
        let mut m = sta_bzn::Map {
            version: WORMHOLE_NAME_VERSION + 1,
            min_extent: [0.0, -500.0, 0.0],
            size: [10000.0, 1000.0, 10000.0],
            objects: vec![
                named("fx_moon", 1.0, b"Mo\xF6n Name "),
                named("nonesuch", 2.0, b"Lost"),
                named("fx_gate", 3.0, b"Quux Rift"),
                named("fx_gate", 4.0, b""),
                named("fx_gate", 5.0, b" Corge\xFF "),
            ],
            ..Default::default()
        };
        let c = MapDef::convert_bzn(&m, &db, &mut lookup(ODFS));
        assert_eq!(c.map.objects.iter().map(|o| o.odf.as_str()).collect::<Vec<_>>(), ["fx_moon", "fx_gate", "fx_gate", "fx_gate"]);
        // The bytes as stored: blanks kept, a byte that is no UTF-8 unchanged.
        assert_eq!(
            c.map.wormhole_names,
            [WormholeName { gate: 1, name: b"Quux Rift".to_vec() }, WormholeName { gate: 3, name: b" Corge\xFF ".to_vec() }]
        );
        assert_eq!(c.map.object_names, [ObjectName { object: 0, name: "Moön Name".into() }]);
        // A name edited since wins over the stored bytes.
        m.objects[0].instance_name = "Edited".into();
        assert_eq!(MapDef::convert_bzn(&m, &db, &mut lookup(ODFS)).map.object_names[0].name, "Edited");
        // At or below the version that added the buffer, the engine reads no name.
        m.version = WORMHOLE_NAME_VERSION;
        assert!(MapDef::convert_bzn(&m, &db, &mut lookup(ODFS)).map.wormhole_names.is_empty());
    }

    #[test]
    fn from_bzn_sorts_objects_regions_and_scenery() {
        let db = crate::fake::db();
        let c = MapDef::convert_bzn(&sample(), &db, &mut lookup(ODFS));
        let m = &c.map;
        assert_eq!((m.name.as_str(), m.label.as_deref(), m.mission.as_deref()), ("Sample", Some("A Sample"), Some("sample.lua")));
        assert_eq!(m.bounds.1, Vec3 { x: Fixed::from_int(10000), y: Fixed::from_int(500), z: Fixed::from_int(10000) });
        assert_eq!(c.counts, Counts { objects: 2, companions: 0, regions: 2, planets: 1, lights: 1, props: 1, skipped: 2 });
        assert_eq!(c.counts.total(), 9);
        // Objects in map order; team 2 is seat 1; team 0 is neutral.
        assert_eq!(m.objects.iter().map(|o| (o.odf.as_str(), o.owner, o.label.as_deref())).collect::<Vec<_>>(), [("fx_moon", None, Some("moon")), ("fx_station", Some(1), None)]);
        assert_eq!(m.objects[1].heading, (Fixed::from_f64(0.6), Fixed::from_f64(0.8)));
        assert_eq!(m.objects[1].pos.y, Fixed::from_int(5));
        assert_eq!(m.regions[0].kind, RegionKind::Nebula);
        assert_eq!(m.regions[0].shape, RegionShape::Sphere { centre: Vec3 { x: Fixed::from_int(100), y: Fixed::ZERO, z: Fixed::from_int(200) }, radius: Fixed::from_int(450) });
        assert_eq!(m.regions[1].kind, RegionKind::AsteroidField);
        assert!(matches!(m.regions[1].shape, RegionShape::Sphere { radius, .. } if radius == Fixed::from_int(125)));
        // Scenery.
        assert_eq!(m.scenery.sky.as_deref(), Some("env_blue"));
        assert_eq!(m.scenery.starfield.as_deref(), Some("stars_default"));
        assert_eq!(m.scenery.ambient, [0.25, 0.5, 1.0]);
        assert_eq!(m.scenery.planets, [SceneryPlanet { odf: "map_planet_x".into(), pos: [20000.0, -3000.0, 15000.0], radius: 0.6 }]);
        assert_eq!(m.scenery.lights, [SceneryLight { pos: [0.0, 30000.0, 0.0], colour: [1.0; 3] }]);
        // A stored colour is the light's.
        let mut bzn = sample();
        bzn.objects.iter_mut().find(|o| o.odf == "dlight").unwrap().light_colour = Some([0.5, 0.25, 0.0]);
        assert_eq!(MapDef::convert_bzn(&bzn, &db, &mut lookup(ODFS)).map.scenery.lights[0].colour, [0.5, 0.25, 0.0]);
        assert!(is_map_light("DLight") && !is_map_light("zz_lightship"));
        // The props, the wormhole and the unknown ODF are named.
        let notes: Vec<String> = c.warnings.iter().map(|w| w.to_string()).collect();
        assert_eq!(notes.len(), 3, "{notes:?}");
        assert!(notes.iter().any(|n| n.starts_with("map_dust:") && n.contains("prop")));
        assert!(notes.iter().any(|n| n.starts_with("nonesuch:") && n.contains("no such ODF")));
    }

    /// A labelled nebula keeps its label, by its index among the regions (#1485); an unlabelled one and an
    /// asteroid field get none.
    #[test]
    fn a_labelled_nebula_keeps_its_label() {
        let db = crate::fake::db();
        let mut m = sample();
        m.objects.push(obj("fx_nebula", 0, " Cloud2 ", [500.0, 0.0, 600.0], [0.0, 0.0, 1.0]));
        m.objects[3].label = "rocks".into();
        let c = MapDef::convert_bzn(&m, &db, &mut lookup(ODFS));
        assert_eq!(c.map.regions.len(), 3);
        assert_eq!(c.map.region_labels, [RegionLabel { region: 2, label: "Cloud2".into() }]);
    }

    /// A map places `trigger_dilithium` (a craft-class marker); the game swaps it for one of
    /// its moons (class `scrap`, with a `resource`), so the map places the moon, by the object's id.
    #[test]
    fn a_resource_marker_is_placed_as_its_moon() {
        use crate::UnitDef;
        let mut marker = UnitDef::new("trigger_dilithium", "craft");
        marker.raw = Arc::new(sta_odf::resolve("trigger_dilithium", &mut |_| Some("weapon1 = \"triggerW_dilithium\"\nclassLabel = \"craft\"\n".to_owned())).unwrap());
        let mut moons = [UnitDef::new("map_dilithium_moon1", "scrap"), UnitDef::new("map_dilithium_moon2", "scrap")];
        moons.iter_mut().for_each(|m| m.resource = Some(0));
        let [m1, m2] = moons;
        let units = [marker, m1, m2];
        let db_for = |profile| units.iter().cloned().fold(ContentDb::builder().profile(profile), |b, u| b.unit(u)).build().unwrap();
        let db = db_for(crate::Profile::Fo4);
        const W: &[(&str, &str)] = &[(
            "triggerW_dilithium",
            "classLabel = \"replaceweapon\"\nreplacement0class0 = \"map_dilithium_moon1\"\nreplacement0class1 = \"map_dilithium_moon2\"\n",
        )];
        let mut o0 = obj("trigger_dilithium", 0, "", [10.0, 0.0, 20.0], [0.0, 0.0, 1.0]);
        let mut o1 = o0.clone();
        (o0.entity_id, o1.entity_id) = (4, 7);
        let map = sta_bzn::Map { file_name: "m.bzn".into(), objects: vec![o0, o1], ..Default::default() };
        let c = MapDef::convert_bzn(&map, &db, &mut lookup(W));
        let placed: Vec<_> = c.map.objects.iter().map(|o| o.odf.as_str()).collect();
        assert_eq!(placed, ["map_dilithium_moon1", "map_dilithium_moon2"]);
        // Armada I and stock Armada II have no replace weapon: the marker is placed as itself.
        for profile in [crate::Profile::Sta1Classic, crate::Profile::Sta2Classic] {
            let c = MapDef::convert_bzn(&map, &db_for(profile), &mut lookup(W));
            let placed: Vec<_> = c.map.objects.iter().map(|o| o.odf.as_str()).collect();
            assert_eq!(placed, ["trigger_dilithium", "trigger_dilithium"], "{profile:?}");
        }
    }

    /// A marker's further replacement entries stand beside its moon, unowned, after every object of the file, whatever
    /// condition they carry and turned with the marker; those of a weapon that makes a single entry do not.
    #[test]
    fn a_resource_marker_places_what_its_weapon_makes_beside_the_moon() {
        use crate::{Profile, UnitDef};
        let mut marker = UnitDef::new("marker", "craft");
        marker.raw = Arc::new(sta_odf::resolve("marker", &mut |_| Some("weapon1 = \"swap\"\nclassLabel = \"craft\"\n".to_owned())).unwrap());
        let mut moon = UnitDef::new("moon", "scrap");
        moon.resource = Some(0);
        let units = [marker, moon, UnitDef::new("beacon", "craft"), UnitDef::new("other", "craft")];
        let db_for = |profile| units.iter().cloned().fold(ContentDb::builder().profile(profile), |b, u| b.unit(u)).build().unwrap();
        let mut placed_marker = obj("marker", 0, "", [10.0, 0.0, 20.0], [1.0, 0.0, 0.0]);
        placed_marker.team = 1;
        let map = sta_bzn::Map { file_name: "m.bzn".into(), objects: vec![placed_marker, obj("other", 0, "", [50.0, 0.0, 0.0], [0.0, 0.0, 1.0])], ..Default::default() };
        let rows = "classLabel = \"replaceweapon\"\nreplacement0class0 = \"moon\"\nreplacement1class0 = \"beacon\"\nreplacement1class0position = \"5,0,-5\"\n\
            replacement2class0 = \"other\"\nreplacement2condition = \"stranger\"\n";
        let first_only = format!("{rows}replacementMode = 2\n");
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            for (weapon, wanted) in [(rows, &["moon", "other", "beacon", "other"][..]), (&first_only, &["moon", "other"])] {
                let c = MapDef::convert_bzn(&map, &db_for(profile), &mut lookup(&[("swap", weapon)]));
                assert_eq!(c.map.objects.iter().map(|o| o.odf.as_str()).collect::<Vec<_>>(), wanted, "{profile:?}");
                if let Some(beacon) = c.map.objects.get(2) {
                    assert_eq!((beacon.owner, beacon.pos), (None, Vec3::from_f32([5.0, 0.0, 15.0])), "{profile:?}");
                }
            }
        }
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
            let c = MapDef::convert_bzn(&map, &db_for(profile), &mut lookup(&[("swap", rows)]));
            assert_eq!(c.map.objects.len(), 2, "{profile:?}");
        }
    }

    #[test]
    fn from_bzn_without_a_lookup_places_the_database_units_only() {
        let db = crate::fake::db();
        let (m, w) = MapDef::from_bzn(&sample(), &db);
        assert_eq!(m.objects.len(), 2);
        assert!(m.regions.is_empty() && m.scenery.planets.is_empty());
        assert_eq!(w.len(), 7, "{w:?}");
        assert_eq!(MapDef::from_bzn(&sta_bzn::Map { file_name: "x.bzn".into(), ..Default::default() }, &db).0.name, "x");
    }

    #[test]
    fn armada_one_teams_skip_the_neutral_block_and_refuse_partial_tables() {
        let mut bzn = sample();
        bzn.objects.clear();
        bzn.a1 = Some(sta_bzn::a1::MapData {
            header: sta_bzn::a1::Header { version: 2051, save_game_desc: [0; 128], binary_save: true, metadata_offset: 0 },
            terrain_name: String::new(), source_bounds: ([0.0; 3], [100.0; 3]), resized: false,
            declared_object_count: 0, object_refs: Vec::new(), payload_refs: Vec::new(), belt_bindings: Vec::new(),
            initial_positions: Vec::new(), mission_title: [0; 64], mission_reference: 0,
            team_values: (0..9).map(|i| [
                (1010.0 + i as f32).to_bits(), 2020f32.to_bits(), 128 + i,
                (3000.0 + i as f32).to_bits(), 5001f32.to_bits(),
            ]).collect(),
            paths: Vec::new(), areas: Vec::new(),
        });
        let db = ContentDb::builder().profile(crate::Profile::Sta1Classic).build().unwrap();
        let (map, _) = MapDef::from_bzn(&bzn, &db);
        assert_eq!(map.a1_teams.len(), 8);
        assert_eq!(map.a1_teams[0].stock, crate::a1_start::Stock { dilithium: 1011, crew: 3001, officers: 129 });
        assert_eq!(map.a1_teams[7].stock.officers, 136);
        assert_eq!(map.a1_teams[7].max_dilithium, Some(Fixed::from_int(2020)));
        assert_eq!(map.a1_teams[7].max_crew, 5001);
        assert!(MapDef::from_bzn(&bzn, &crate::fake::db()).0.a1_teams.is_empty());
        bzn.a1.as_mut().unwrap().team_values.pop();
        let (map, warnings) = MapDef::from_bzn(&bzn, &db);
        assert!(map.a1_teams.is_empty());
        assert!(warnings.iter().any(|w| w.message.contains("incomplete table")));
    }

    /// Entry 0 is neutral; entry n is seat n - 1. A multiplayer map takes the
    /// announced count, and each start faces the map's centre.
    #[test]
    fn multiplayer_starts_follow_the_count() {
        let db = crate::fake::db();
        let m = MapDef::from_bzn(&sample(), &db).0;
        assert_eq!(m.starts.len(), 2);
        assert_eq!((m.starts[0].slot, m.starts[1].slot), (0, 1));
        assert_eq!(m.starts[0].pos.x, Fixed::from_int(1000));
        assert_eq!(m.starts[0].heading, (Fixed::ONE, Fixed::ZERO));
        assert_eq!(m.starts[1].heading, (-Fixed::ONE, Fixed::ZERO));
        assert_eq!(m.start_for(1).map(|s| s.pos.x), Some(Fixed::from_int(9000)));
        assert!(m.start_for(2).is_none());
        // Announced more than there are: a warning.
        let mut b = sample();
        b.start_count = 5;
        let (m, w) = MapDef::from_bzn(&b, &db);
        assert_eq!(m.starts.len(), 3);
        assert!(w.iter().any(|w| w.message.contains("5 start location(s) announced, 3 found")));
    }

    /// A mission has no useful count: every entry off the default is a start.
    #[test]
    fn mission_starts_skip_the_default_position() {
        let db = crate::fake::db();
        let mut b = sample();
        b.mission_type = "mission".into();
        b.start_count = 1;
        let m = MapDef::from_bzn(&b, &db).0;
        assert_eq!(m.starts.iter().map(|s| s.slot).collect::<Vec<_>>(), [0, 1]);
        b.start_locs.clear();
        assert!(MapDef::from_bzn(&b, &db).0.starts.is_empty());
    }

    /// A start location's kind fixes a computer level, also where the location sits on the default
    /// position (an unused slot of a mission map).
    #[test]
    fn start_location_kinds_fix_computer_levels() {
        let db = crate::fake::db();
        let mut b = sample();
        b.mission_type = "mission".into();
        for (loc, kind) in b.start_locs.iter_mut().skip(1).zip(["ai-mission", "ai-easy", "ai-hard"]) {
            loc.kind = kind.into();
        }
        b.start_locs.push(loc(100.0, 100.0));
        b.start_locs[4].kind = "ai-medium".into();
        b.start_locs.push(loc(200.0, 100.0));
        b.start_locs[5].kind = "empty".into();
        let m = MapDef::from_bzn(&b, &db).0;
        assert_eq!(m.start_levels, [(0, AiDifficulty::Medium), (1, AiDifficulty::Easy), (2, AiDifficulty::Hard), (3, AiDifficulty::Medium)]);
        assert_eq!(start_kind_level(db.profile(), "player"), None);
    }

    /// The Armada II family compares a start location's kind exactly: another case or a blank
    /// around it fixes no level there; Armada I and Native fold case and trim.
    #[test]
    fn start_location_kinds_match_exactly_in_the_armada_two_family() {
        use crate::Profile;
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(start_kind_level(profile, "ai-easy"), Some(AiDifficulty::Easy), "{profile:?}");
            assert_eq!(start_kind_level(profile, "AI-EASY"), None, "{profile:?}");
            assert_eq!(start_kind_level(profile, " ai-hard"), None, "{profile:?}");
            assert_eq!(start_kind_level(profile, "ai-mission "), None, "{profile:?}");
        }
        for profile in [Profile::Sta1Classic, Profile::Native] {
            assert_eq!(start_kind_level(profile, " AI-Easy "), Some(AiDifficulty::Easy), "{profile:?}");
        }
        let db = ContentDb::builder().profile(Profile::Fo4).build().unwrap();
        let mut b = sample();
        b.mission_type = "mission".into();
        b.start_locs[1].kind = "AI-Hard".into();
        b.start_locs[2].kind = "ai-hard".into();
        assert_eq!(MapDef::from_bzn(&b, &db).0.start_levels, [(1, AiDifficulty::Hard)]);
    }

    /// #1484: an Armada I craft's stored crew and health become the object's initial state:
    /// health = maximum x ratio, a ratio above 1 taken as 1; nothing for an object without them.
    #[test]
    fn an_armada_one_craft_carries_its_stored_crew_and_health() {
        let db = crate::fake::db();
        let mut b = sample();
        let craft = |crew, health_ratio, max_health| Some(sta_bzn::a1::A1CraftState { crew, health_ratio, max_health });
        b.objects[1].a1_state = craft(0.0, 0.0, 250.0);
        let station = |m: &MapDef| m.objects.iter().find(|o| o.odf == "fx_station").unwrap().initial;
        let at = |c: i32, h: i32, m: i32| Some(InitialState { crew: Fixed::from_int(c), hull: Fixed::from_int(h), max_hull: Fixed::from_int(m) });
        assert_eq!(station(&MapDef::from_bzn(&b, &db).0), at(0, 0, 250));
        b.objects[1].a1_state = craft(30.0, 0.5, 250.0);
        assert_eq!(station(&MapDef::from_bzn(&b, &db).0), Some(InitialState { crew: Fixed::from_int(30), hull: fx(125.0), max_hull: Fixed::from_int(250) }));
        b.objects[1].a1_state = craft(30.0, 3.0, 250.0);
        assert_eq!(station(&MapDef::from_bzn(&b, &db).0), at(30, 250, 250));
        b.objects[1].a1_state = craft(30.0, 1.0, 0.0);
        assert_eq!(station(&MapDef::from_bzn(&b, &db).0), None, "no positive maximum");
        assert_eq!(station(&MapDef::from_bzn(&sample(), &db).0), None);
    }

    #[test]
    fn owned_objects_by_seat() {
        let db = crate::fake::db();
        let m = MapDef::from_bzn(&sample(), &db).0;
        assert_eq!(m.owned_by(1).map(|o| o.odf.as_str()).collect::<Vec<_>>(), ["fx_station"]);
        assert_eq!(m.owned_by(0).count(), 0);
    }

    #[test]
    fn spawn_points_form_a_grid_around_the_start() {
        let s = StartPos { slot: 0, pos: Vec3 { x: Fixed::from_int(100), y: Fixed::from_int(2), z: Fixed::from_int(50) }, heading: (Fixed::ZERO, Fixed::ONE) };
        let one = s.spawn_points(1, Fixed::from_int(40));
        assert_eq!(one, [(s.pos, s.heading)]);
        let four = s.spawn_points(4, Fixed::from_int(40));
        assert_eq!(four.len(), 4);
        // Facing +z: right is +x. Two across, two along, 40 apart.
        let xs: Vec<i32> = four.iter().map(|p| p.0.x.to_f32().round() as i32).collect();
        let zs: Vec<i32> = four.iter().map(|p| p.0.z.to_f32().round() as i32).collect();
        assert_eq!(xs.iter().min(), Some(&80));
        assert_eq!(xs.iter().max(), Some(&120));
        assert_eq!(zs.iter().min(), Some(&30));
        assert_eq!(zs.iter().max(), Some(&70));
        assert!(four.iter().all(|p| p.0.y == s.pos.y && p.1 == s.heading));
        // Nine: the first is the centre.
        let nine = s.spawn_points(9, Fixed::from_int(40));
        assert_eq!(nine[0].0, s.pos);
        assert_eq!(nine.len(), 9);
        assert!(s.spawn_points(0, Fixed::ONE).is_empty());
    }

    /// Native maps are JSON5 with plain numbers where the sim has `Fixed`.
    #[test]
    fn deserializes_from_json5() {
        let text = r#"{
            name: "tiny", label: null, mission: null,
            bounds: [{x: -100, y: -10, z: -100}, {x: 100, y: 10, z: 100}],
            starts: [{slot: 0, pos: {x: 50.5, y: 0, z: 0}, heading: [0, 1]}],
            objects: [], regions: [],
            scenery: {sky: null, starfield: null, ambient: [0, 0, 0], planets: [], lights: []},
        }"#;
        let m: MapDef = json5::from_str(text).unwrap();
        assert_eq!(m.starts[0].pos.x, Fixed::from_f64(50.5));
        assert_eq!(m.starts[0].heading, (Fixed::ZERO, Fixed::ONE));
    }
}
