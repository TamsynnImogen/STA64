//! The map backdrop and planet bodies, built the way the original engine builds
//! them (geometry as Armada II Refit documents it, `render3d/src/mods/sky` and
//! `mods/world/planets.rs`, MIT):
//!
//! - **Sky faces**: a background named by prefix is six quads at +-100 about the
//!   camera, face `i` showing `<prefix><i>` (or `<prefix>.<i+1>`), clamped, unlit.
//! - **Starfield**: the map's starfield ODF lists star sprites (`bstar.<N> = <count>`) and
//!   their scales (`mstar.<N>.scale`). The Stock look draws them as the engine does
//!   ([`starfield_shell`]: three layers, each with its own size and distance row, the count cut
//!   by the detail row, a shell fixed in the world about the map centre). The Remaster look keeps
//!   its own sky ([`starfield`]: a lattice on a sphere about the camera, sheets drawn larger).
//! - **Planets**: two hemispheres textured `<ground>1` and `<ground>2`, plus a cloud
//!   shell (`atmosphereTextureName`, else `PA_ECFR0`) just above, with the engine's
//!   gore UV layout (`GroundMesh::mSetUVs`).
//!
//! All geometry is generated in the files' left-handed space and mirrored on Z
//! like everything else.

use crate::render::textures::Loader;
use crate::shared::camera::BACKDROP_LAYER;
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::Indices;
use bevy::prelude::*;
use bevy::render::render_resource::PrimitiveTopology;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_assets::spr_anim::{SpriteBlend, sprite_blend};
use std::collections::BTreeMap;
use std::f32::consts::PI;

fn mirror(p: [f32; 3]) -> [f32; 3] {
    [p[0], p[1], -p[2]]
}

fn clamp_sampler(images: &mut Assets<Image>, h: &Handle<Image>) {
    if let Some(mut img) = images.get_mut(h) {
        img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::ClampToEdge,
            address_mode_v: ImageAddressMode::ClampToEdge,
            ..ImageSamplerDescriptor::linear()
        });
    }
}

fn unlit(texture: Option<Handle<Image>>, alpha_mode: AlphaMode) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: texture,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        alpha_mode,
        fog_enabled: false,
        ..default()
    }
}

/// The six prefix faces (`CreateBackgroundFace`): corners with UVs (0,0) (1,0) (1,1) (0,1).
const PREFIX_FACES: [[[f32; 3]; 4]; 6] = [
    [[-100.0, 100.0, 100.0], [100.0, 100.0, 100.0], [100.0, -100.0, 100.0], [-100.0, -100.0, 100.0]],
    [[100.0, 100.0, 100.0], [100.0, 100.0, -100.0], [100.0, -100.0, -100.0], [100.0, -100.0, 100.0]],
    [[100.0, 100.0, -100.0], [-100.0, 100.0, -100.0], [-100.0, -100.0, -100.0], [100.0, -100.0, -100.0]],
    [[-100.0, 100.0, -100.0], [-100.0, 100.0, 100.0], [-100.0, -100.0, 100.0], [-100.0, -100.0, -100.0]],
    [[-100.0, 100.0, -100.0], [100.0, 100.0, -100.0], [100.0, 100.0, 100.0], [-100.0, 100.0, 100.0]],
    [[-100.0, -100.0, 100.0], [100.0, -100.0, 100.0], [100.0, -100.0, -100.0], [-100.0, -100.0, -100.0]],
];

/// Spawn the six sky faces under `parent` (scale the parent to place them).
/// Returns how many faces found a texture.
pub fn sky_faces(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    loader: &mut Loader,
    prefix: &str,
    parent: Entity,
) -> usize {
    let dotted = sta_assets::find_texture(loader.vfs, &format!("{prefix}.1")).is_some();
    let mut found = 0;
    for (i, face) in PREFIX_FACES.iter().enumerate() {
        let name = if dotted { format!("{prefix}.{}", i + 1) } else { format!("{prefix}{i}") };
        let tex = loader.colour(&name, false);
        if let Some(h) = &tex {
            clamp_sampler(loader.images, h);
            found += 1;
        }
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, face.map(mirror).to_vec())
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])
            .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(unlit(tex, AlphaMode::Opaque))),
            Transform::IDENTITY,
            ChildOf(parent),
        ));
    }
    found
}

/// How big and how far the engine's stars are, from `ART_CFG.h`
/// (`DETAIL_n_STARFIELD_BACKGROUND_STAR_{MAX_SIZE,SIZE_VARIATION,MAX_DISTANCE,DISTANCE_VARIATION}`;
/// the shipped files agree across detail levels): a star is `MAX_SIZE - rand * SIZE_VARIATION`
/// world units across times its ODF `scale`, `MAX_DISTANCE - rand * DISTANCE_VARIATION` away.
///
/// [`StarSizing::default`] is [`OWN_STAR_SIZING`], STA64's own (evidence grade N: not measured,
/// chosen round values); it applies when no `ART_CFG.h` gives the keys, and for the Remaster sky.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StarSizing {
    pub size: f32,
    pub size_variation: f32,
    pub distance: f32,
    pub distance_variation: f32,
}

impl Default for StarSizing {
    fn default() -> Self {
        OWN_STAR_SIZING
    }
}

impl StarSizing {
    /// Read `ART_CFG.h` (detail level 2, the middle one; the levels agree).
    pub fn from_cfg(cfg: Option<&sta_assets::cfg_h::CfgH>) -> StarSizing {
        let d = StarSizing::default();
        let Some(c) = cfg else { return d };
        let f = |k: &str, v: f32| c.f32(&format!("DETAIL_2_STARFIELD_BACKGROUND_STAR_{k}")).unwrap_or(v);
        StarSizing {
            size: f("MAX_SIZE", d.size),
            size_variation: f("SIZE_VARIATION", d.size_variation),
            distance: f("MAX_DISTANCE", d.distance),
            distance_variation: f("DISTANCE_VARIATION", d.distance_variation),
        }
    }
}

/// The starfield layers' key prefixes, in the engine's order (background, medium, close).
pub const STAR_PREFIXES: [&str; 3] = ["bstar", "mstar", "cstar"];

/// How many indices each layer may use when `ART_CFG.h` sets no `cfgSTARFIELD_NUM_<B|M|C>STAR` for it, in
/// [`STAR_PREFIXES`] order: the engine's built-in limits (read from the executable, static; the same in every
/// Armada II-family engine). Each layer keeps its own: a missing key never borrows another layer's limit.
const STAR_INDEX_LIMIT_DEFAULTS: [i64; 3] = [1, 7, 1];

/// The index limit of each layer, in [`STAR_PREFIXES`] order (see [`STAR_INDEX_LIMIT_DEFAULTS`]).
fn star_index_limits(cfg: Option<&sta_assets::cfg_h::CfgH>) -> [i64; 3] {
    let mut limits = STAR_INDEX_LIMIT_DEFAULTS;
    for (limit, p) in limits.iter_mut().zip(STAR_PREFIXES) {
        if let Some(own) = cfg.and_then(|c| c.i64(&format!("cfgSTARFIELD_NUM_{}", p.to_ascii_uppercase()))) {
            *limit = own;
        }
    }
    limits
}

/// The `ART_CFG.h` count key of an Armada I layer (index into [`STAR_PREFIXES`]) in detail row `level`
/// (`DETAIL_<level>_STARFIELD_<BACKGROUND|MEDIUM|CLOSE>_STAR_COUNT`).
fn a1_star_count_key(layer: usize, level: u8) -> String {
    format!("DETAIL_{level}_STARFIELD_{}_STAR_COUNT", LAYER_NAMES[layer.min(2)])
}

/// The layers' names in `ART_CFG.h` keys, in [`STAR_PREFIXES`] order.
const LAYER_NAMES: [&str; 3] = ["BACKGROUND", "MEDIUM", "CLOSE"];

/// Armada I's entries at detail row `level`. Rule (read from the executable, static): each layer takes its count from
/// the row of the current detail level, and each of its stars picks one of the layer's sprites at random: an index
/// below `STARFIELD_<BACKGROUND|MEDIUM|CLOSE>_STAR_NUM_REPRESENTATIONS` (missing or below one: only `.0`, STA64's own
/// guard). The picks are STA64's own random numbers, the same in every match.
fn a1_star_entries(cfg: Option<&sta_assets::cfg_h::CfgH>, level: u8) -> Vec<(String, u32, f32)> {
    let Some(cfg) = cfg else { return Vec::new() };
    let mut rng = Lcg(0x5354_4152);
    let mut entries = Vec::new();
    for (layer, prefix) in STAR_PREFIXES.iter().enumerate() {
        let count = cfg.i64(&a1_star_count_key(layer, level)).unwrap_or(0);
        let sprites = cfg.i64(&format!("STARFIELD_{}_STAR_NUM_REPRESENTATIONS", LAYER_NAMES[layer])).unwrap_or(1).max(1);
        let mut picks = std::collections::BTreeMap::<i64, u32>::new();
        for _ in 0..count {
            let pick = (f64::from(rng.next()) * sprites as f64) as i64;
            *picks.entry(pick.min(sprites - 1)).or_default() += 1;
        }
        entries.extend(picks.into_iter().map(|(i, n)| (format!("{prefix}.{i}"), n, 1.0)));
    }
    entries
}

/// The starfield's `(sprite, count, scale)` entries for `profile`.
///
/// Armada II family (rule: read from the executable, static): the engine reads only
/// `<prefix>.<N>` (int count, default 0) and `<prefix>.<N>.scale` (float, default 1) from the
/// starfield ODF, for each prefix in [`STAR_PREFIXES`] and N below `cfgSTARFIELD_NUM_<X>STAR`
/// of `ART_CFG.h`; every other key of that ODF is not a star entry. The sprite is the entry's
/// key name.
///
/// Armada I (rule: read from the executable, static): no starfield ODF is read; the entries come from
/// `ART_CFG.h` ([`a1_star_entries`]), here those of the middle detail row.
///
/// The count rule is [`counted`], the per-layer sizes [`layer_sizings`], applied by the caller.
pub fn star_entries(
    profile: sta_content::Profile,
    odf: Option<&sta_odf::Odf>,
    cfg: Option<&sta_assets::cfg_h::CfgH>,
) -> Option<Vec<(String, u32, f32)>> {
    if profile == sta_content::Profile::Sta1Classic {
        return Some(a1_star_entries(cfg, STAR_DETAIL_LEVEL));
    }
    let odf = odf?;
    let mut entries = Vec::new();
    for (p, limit) in STAR_PREFIXES.into_iter().zip(star_index_limits(cfg)) {
        for i in 0..limit.max(0) {
            let key = format!("{p}.{i}");
            let Some(n) = odf.i64(&key).filter(|n| *n > 0) else { continue };
            let scale = odf.f32(&format!("{key}.scale")).unwrap_or(1.0);
            entries.push((key, n as u32, scale));
        }
    }
    Some(entries)
}

/// The default detail row of `ART_CFG.h` the starfield reads (`DETAIL_<n>_STARFIELD_*`): the
/// middle row (2). In the original games, [`star_detail_level`] takes the player's
/// five-step `graphics_detail` setting (`0..=4`, `None` = the middle step) as the `ART_CFG.h`
/// row itself; Native keeps this middle row.
pub const STAR_DETAIL_LEVEL: u8 = 2;

/// Map the player's five-step `graphics_detail` setting to the `ART_CFG.h` starfield detail row:
/// step `n` (`0..=4`) is row `n`; `None` and anything out of range are the middle row.
pub fn star_detail_level(graphics_detail: Option<u8>) -> u8 {
    match graphics_detail {
        Some(n) if n <= STAR_DETAIL_ROWS => n,
        _ => STAR_DETAIL_LEVEL,
    }
}

/// The size and distance rows of the three layers, in [`STAR_PREFIXES`] order.
///
/// Rule (read from the executable, static): each layer has its own `MAX_DISTANCE`,
/// `DISTANCE_VARIATION`, `MAX_SIZE` and `SIZE_VARIATION` in the detail row; a star stands in the
/// shell `[distance - variation, distance]` and is `size - rand * variation` across times its scale.
///
/// An entry the row lacks (a mod's `ART_CFG.h` without it) is the game's [`missing_entry`]; where a game has none,
/// the same layer's entry in the nearest other detail row the file has, else [`OWN_STAR_SIZING`]'s. Without any
/// `ART_CFG.h` every game takes [`OWN_STAR_SIZING`].
pub fn layer_sizings(profile: sta_content::Profile, cfg: Option<&sta_assets::cfg_h::CfgH>, level: u8) -> [StarSizing; 3] {
    std::array::from_fn(|i| {
        let d = OWN_STAR_SIZING;
        let Some(c) = cfg else { return d };
        let f = |k: &str, v: f32| {
            let key = |l: u8| format!("DETAIL_{l}_STARFIELD_{}_STAR_{k}", LAYER_NAMES[i]);
            if let Some(missing) = missing_entry(profile) {
                return c.f32(&key(level)).unwrap_or(missing);
            }
            let mut levels: Vec<u8> = (0..=STAR_DETAIL_ROWS).collect();
            levels.sort_by_key(|l| (l.abs_diff(level), *l));
            levels.into_iter().find_map(|l| c.f32(&key(l))).unwrap_or(v)
        };
        StarSizing {
            size: f("MAX_SIZE", d.size),
            size_variation: f("SIZE_VARIATION", d.size_variation),
            distance: f("MAX_DISTANCE", d.distance),
            distance_variation: f("DISTANCE_VARIATION", d.distance_variation),
        }
    })
}

/// What a detail-row entry the mounted `ART_CFG.h` lacks reads as; `None`: STA64's own stand-ins.
fn missing_entry(profile: sta_content::Profile) -> Option<f32> {
    use sta_content::Profile;
    match profile {
        // The config reader's answer for a missing key; the engine has no defaults of its own for these (read from the
        // executable, static).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Some(-1.0),
        // Not read: interim.
        Profile::Sta1Classic => None,
        Profile::Native => None,
    }
}

/// The highest detail row [`layer_sizings`] looks in for an entry its own row lacks.
const STAR_DETAIL_ROWS: u8 = 4;

/// Star size and shell for a layer entry no detail row of `ART_CFG.h` gives: STA64's own round
/// values (not measured, not the engine's), a thick shell well beyond a usual map and inside every camera's far plane.
pub const OWN_STAR_SIZING: StarSizing = StarSizing { size: 60.0, size_variation: 30.0, distance: 32000.0, distance_variation: 8000.0 };

/// The per-detail-level bound on the number of stars of an Armada II family starfield ODF.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StarCountRule {
    pub min: f32,
    pub max: f32,
    pub scale: f32,
}

impl StarCountRule {
    /// `DETAIL_<n>_STARFIELD_MIN_STAR_COUNT`, `..._MAX_STAR_COUNT` and `..._STAR_COUNT_SCALE`;
    /// an entry the row lacks is the game's [`missing_entry`], so a row without any draws no star. Where a game has
    /// none, or without any `ART_CFG.h`: `None` when the row has none of them (the ODF's counts stand).
    pub fn from_cfg(profile: sta_content::Profile, cfg: Option<&sta_assets::cfg_h::CfgH>, level: u8) -> Option<StarCountRule> {
        let c = cfg?;
        let get = |k: &str| c.f32(&format!("DETAIL_{level}_STARFIELD_{k}"));
        let (min, max, scale) = (get("MIN_STAR_COUNT"), get("MAX_STAR_COUNT"), get("STAR_COUNT_SCALE"));
        if let Some(missing) = missing_entry(profile) {
            return Some(StarCountRule { min: min.unwrap_or(missing), max: max.unwrap_or(missing), scale: scale.unwrap_or(missing) });
        }
        if min.is_none() && max.is_none() && scale.is_none() {
            return None;
        }
        Some(StarCountRule { min: min.unwrap_or(0.0), max: max.unwrap_or(f32::MAX), scale: scale.unwrap_or(1.0) })
    }

    /// The counts after the rule. Rule (read from the executable, static): with `total` the sum of
    /// all entries, `x = min(max(min(MIN, total), total * SCALE), MAX)` stars are drawn, each entry
    /// `round(count * x / total)` (to nearest, halves up).
    pub fn apply(&self, counts: &[u32]) -> Vec<u32> {
        let total: u64 = counts.iter().map(|c| *c as u64).sum();
        if total == 0 {
            return counts.to_vec();
        }
        let total = total as f32;
        let x = self.min.min(total).max(total * self.scale).min(self.max);
        let factor = x / total;
        counts.iter().map(|c| (*c as f32 * factor + 0.5).floor() as u32).collect()
    }
}

/// The entries with their counts cut to `rule` (none: as they are).
pub fn counted(entries: Vec<(String, u32, f32)>, rule: Option<StarCountRule>) -> Vec<(String, u32, f32)> {
    let Some(rule) = rule else { return entries };
    let counts: Vec<u32> = entries.iter().map(|e| e.1).collect();
    entries.into_iter().zip(rule.apply(&counts)).map(|((n, _, s), c)| (n, c, s)).collect()
}

/// The entries a Stock-look sky draws at detail row `level`. Armada I reads each layer's count from that row of
/// `ART_CFG.h` ([`a1_star_entries`]), whatever `entries` holds; the Armada II family cuts the ODF's counts by the row
/// ([`StarCountRule`]).
pub fn stock_counts(
    profile: sta_content::Profile,
    entries: Vec<(String, u32, f32)>,
    cfg: Option<&sta_assets::cfg_h::CfgH>,
    level: u8,
) -> Vec<(String, u32, f32)> {
    if profile == sta_content::Profile::Sta1Classic {
        return a1_star_entries(cfg, level);
    }
    counted(entries, StarCountRule::from_cfg(profile, cfg, level))
}

/// The layer (index into [`STAR_PREFIXES`]) an entry's sprite name belongs to.
fn layer_of(name: &str) -> usize {
    STAR_PREFIXES.iter().position(|p| name.starts_with(p)).unwrap_or(0)
}

/// One star of the world-fixed shell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellStar {
    /// Index into the entries it came from.
    pub entry: usize,
    /// Offset from the shell's centre, in the files' frame.
    pub offset: Vec3,
    /// Half the quad's edge, world units: the drawn size itself (the corners stand at plus and
    /// minus the size, so the edge is twice the size).
    pub half: f32,
    /// Turn of the quad about its facing, radians.
    pub roll: f32,
}

/// Where the stars of `entries` (`(sprite, count, scale)`) stand about the shell's centre.
///
/// Rule (read from the executable, static): each star is drawn by rejection sampling in the cube
/// `[-D, D]^3` until its distance from the centre lies in `[D - DV, D]` (D and DV are its layer's
/// distance and variation) and is `(MAX_SIZE - rand * SIZE_VARIATION) * scale` across, facing the
/// centre with a random roll. Its quad has its corners at plus and minus that size, so the quad's
/// edge is twice the size (`half` is the size); a size below zero swaps the corners, which shows the same star. The random numbers are STA64's own sequence from `seed` (render-only).
pub fn shell_stars(entries: &[(String, u32, f32)], layers: &[StarSizing; 3], seed: u64) -> Vec<ShellStar> {
    let mut rng = Lcg(seed);
    let mut out = Vec::new();
    for (entry, (name, count, scale)) in entries.iter().enumerate() {
        let l = layers[layer_of(name)];
        // No draw fits a distance below zero, and the engine would never finish placing the layer: it has no stars.
        if l.distance < 0.0 {
            continue;
        }
        // A row a mod wrote with no thickness (variation 0) would almost never accept a draw: such a shell is taken
        // as its outer radius, and the draws are bounded.
        let outer = if l.distance.is_finite() { l.distance.max(0.0) } else { 0.0 };
        let inner = if l.distance_variation.is_finite() { (outer - l.distance_variation.max(0.0)).clamp(0.0, outer) } else { 0.0 };
        for _ in 0..*count {
            let mut offset = None;
            let mut last = Vec3::Z;
            for _ in 0..SHELL_DRAWS {
                let p = Vec3::new(rng.next() * 2.0 - 1.0, rng.next() * 2.0 - 1.0, rng.next() * 2.0 - 1.0) * outer;
                let d = p.length();
                if d <= outer && d >= inner {
                    offset = Some(p);
                    break;
                }
                last = p;
            }
            let offset = offset.unwrap_or_else(|| last.normalize_or(Vec3::Z) * outer);
            let size = ((l.size - rng.next() * l.size_variation) * scale).abs();
            out.push(ShellStar { entry, offset, half: size, roll: rng.next() * 2.0 * PI });
        }
    }
    out
}

/// Draws per star before a shell too thin to hit is given up on (STA64's own bound; a stock row
/// accepts about every second draw).
const SHELL_DRAWS: u32 = 4096;

/// Marks the star shell entity: fixed in the world, so the map's sky does not follow the camera.
#[derive(Component)]
pub struct WorldFixed;

/// Spawn the stock starfield under `parent`, which the caller places at the map centre (and does
/// not move). Stars are world-space quads, so the camera moving across the map shows parallax.
/// The offsets are mirrored on Z here, like the rest of the scene. Returns the stars drawn.
///
/// `parent` and with it the stars go to [`BACKDROP_LAYER`]: they stand in the world, so every view draws them
/// from its own eye.
///
/// Not applied: the engine's own far clip for the stars (read from the executable, static); the
/// background camera's far plane stands (interim, the shell is within reach of every camera).
#[allow(clippy::too_many_arguments)]
pub fn starfield_shell(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    loader: &mut Loader,
    profile: sta_content::Profile,
    table: &SpriteTable,
    entries: &[(String, u32, f32)],
    layers: &[StarSizing; 3],
    seed: u64,
    parent: Entity,
) -> usize {
    commands.entity(parent).insert(bevy::app::Propagate(bevy::camera::visibility::RenderLayers::layer(BACKDROP_LAYER)));
    let drawn: Vec<(String, u32, f32)> = entries.iter().filter(|e| table.sprite(&e.0).is_some()).cloned().collect();
    let mut batches = Batches::new();
    for s in shell_stars(&drawn, layers, seed) {
        let Some(sprite) = table.sprite(&drawn[s.entry].0) else { continue };
        let uv = sta_assets::spr_anim::sprite_uv(table, sprite, 0.0);
        let at = Vec3::from(mirror(s.offset.to_array()));
        let b = batches.entry((sprite.texture.to_ascii_lowercase(), sprite_blend(&sprite.material))).or_default();
        b.quad(uv, -at.normalize_or(Vec3::Z), s.roll, at, s.half);
    }
    spawn_batches(commands, meshes, materials, loader, profile, batches, parent)
}

/// A sprite at least this many texels wide is a sheet of many stars, not one star.
const TILE_TEXELS: f32 = 512.0;

/// How much larger than the ODF's size a star sheet is drawn, in the Remaster look only (the
/// Stock look draws the engine's size, so the same sheets show patchily there, as in the engine). At the ODF sizes of the
/// mods that use sheets, a large sheet puts two or three of its texels on every pixel of a
/// 1080p view at the 45 degree field: the 1 to 2 texel stars shrink through the mip chain
/// to nearly nothing, and what is left shows only where several sheets overlap, as
/// patches. Doubled, a texel falls on about a pixel, and the stars stand in even density
/// across the whole sky. STA64's own choice (grade N).
const TILE_GAIN: f32 = 2.0;

/// The size factor for a star sprite `texels` wide: [`TILE_GAIN`] for a sheet, 1 for a star.
pub fn tile_gain(texels: f32) -> f32 {
    if texels >= TILE_TEXELS { TILE_GAIN } else { 1.0 }
}

/// One star quad of the sky sphere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StarQuad {
    /// Index into the entries it came from.
    pub entry: usize,
    /// Unit direction from the camera.
    pub dir: Vec3,
    /// Half the quad's angular size, as a tangent: its half edge over its distance.
    pub half_tan: f32,
    /// Turn of the quad about its direction, radians.
    pub roll: f32,
}

/// Small deterministic generator for star placement.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

/// Where the stars of `entries` (`(sprite, count, scale)`) stand. Each entry's stars
/// are spread over the whole sphere evenly (a golden-angle lattice, every star
/// jittered within its cell, the lattice turned at random), so a handful of large
/// tiles still leaves no part of the sky bare; stock's purely random scatter is
/// that, clumps and gaps included, which a few big tiles cannot afford.
pub fn star_quads(entries: &[(String, u32, f32)], sizing: &StarSizing, seed: u64) -> Vec<StarQuad> {
    let mut rng = Lcg(seed);
    let golden = PI * (3.0 - 5.0f32.sqrt());
    let mut out = Vec::new();
    for (entry, (_, count, scale)) in entries.iter().enumerate() {
        let n = *count as usize;
        let turn = rng.next() * 2.0 * PI;
        let tilt = rng.next() * 2.0 - 1.0;
        for i in 0..n {
            let cell = 2.0 / n as f32;
            let z = (1.0 - (i as f32 + 0.5) * cell + (rng.next() - 0.5) * cell * 0.7).clamp(-1.0, 1.0);
            let a = turn + golden * i as f32 + (rng.next() - 0.5) * 0.7 * (2.0 * PI / (n as f32).sqrt());
            let r = (1.0 - z * z).sqrt();
            let lattice = Vec3::new(r * a.cos(), z, r * a.sin());
            // The lattice, turned about x by a random angle so its poles are anywhere.
            let dir = Quat::from_rotation_x(tilt * PI) * lattice;
            let size = (sizing.size - rng.next() * sizing.size_variation).max(0.0) * scale;
            let dist = (sizing.distance - rng.next() * sizing.distance_variation).max(1.0);
            out.push(StarQuad { entry, dir, half_tan: size * 0.5 / dist, roll: rng.next() * 2.0 * PI });
        }
    }
    out
}

/// Spawn the Remaster look's starfield under `parent` at `radius`. `entries` are the starfield
/// ODF's `(sprite, count, scale)`. Returns the number of stars drawn (a sprite whose texture
/// cannot be loaded gives plain squares or none, by `profile`: `textures::rules::plain_rings_and_stars`).
///
/// Each star is a quad on a sphere of `radius` about the camera, sized by [`StarSizing`] (the
/// background layer's row for every star) so it subtends what the engine's would. The Stock look
/// uses [`starfield_shell`] instead.
#[allow(clippy::too_many_arguments)]
pub fn starfield(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    loader: &mut Loader,
    profile: sta_content::Profile,
    table: &SpriteTable,
    entries: &[(String, u32, f32)],
    sizing: &StarSizing,
    radius: f32,
    parent: Entity,
) -> usize {
    let mut batches = Batches::new();
    // Entries whose sprite the table lacks are not drawn. A sheet-sized sprite is a tile
    // of many 1 to 2 texel stars, which the sky shows at about a texel a pixel (see
    // [`TILE_GAIN`]); a sprite of one star keeps the ODF's size.
    let drawn: Vec<(String, u32, f32)> = entries
        .iter()
        .filter_map(|(n, count, scale)| {
            let sprite = table.sprite(n)?;
            Some((n.clone(), *count, scale * tile_gain(sprite.rect[2])))
        })
        .collect();
    for q in star_quads(&drawn, sizing, 0x5741_3634) {
        let Some(sprite) = table.sprite(&drawn[q.entry].0) else { continue };
        let uv = sta_assets::spr_anim::sprite_uv(table, sprite, 0.0);
        let b = batches.entry((sprite.texture.to_ascii_lowercase(), sprite_blend(&sprite.material))).or_default();
        b.quad(uv, q.dir, q.roll, q.dir * radius, radius * q.half_tan);
    }
    spawn_batches(commands, meshes, materials, loader, profile, batches, parent)
}

/// The stars to draw, by their texture and how it blends. Ordered, so batches at one place are spawned, and with it
/// drawn, in the same order in every run (it shows where an `alpha` batch lies among additive ones).
type Batches = BTreeMap<(String, SpriteBlend), Batch>;

/// The quads of one star texture, ready to become one mesh.
#[derive(Default)]
struct Batch {
    pos: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    idx: Vec<u32>,
}

impl Batch {
    /// A quad about `centre`, `half` to each side, turned by `roll` about `dir` (the direction it faces).
    fn quad(&mut self, uv: [f32; 4], dir: Vec3, roll: f32, centre: Vec3, half: f32) {
        let right = Quat::from_axis_angle(dir, roll) * dir.any_orthonormal_vector();
        let up = dir.cross(right);
        let base = self.pos.len() as u32;
        for (corner, t) in [
            (centre - right * half + up * half, [uv[0], uv[1]]),
            (centre + right * half + up * half, [uv[0] + uv[2], uv[1]]),
            (centre + right * half - up * half, [uv[0] + uv[2], uv[1] + uv[3]]),
            (centre - right * half - up * half, [uv[0], uv[1] + uv[3]]),
        ] {
            self.pos.push(corner.to_array());
            self.uv.push(t);
        }
        self.idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// One mesh per star texture under `parent`, which blends as its sprite is named, like any other sprite (the original
/// looks a star up in the same sprite tables; read from the executable, static). Returns the stars drawn.
fn spawn_batches(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    loader: &mut Loader,
    profile: sta_content::Profile,
    batches: Batches,
    parent: Entity,
) -> usize {
    let mut drawn_stars = 0;
    for ((texture, blend), b) in batches {
        // Without its picture a star is a plain square where the game's draw binds no picture (the default handle is
        // white), and is not drawn elsewhere.
        let plain = crate::render::textures::rules::plain_rings_and_stars(profile);
        let Some(tex) = loader.sprite(&texture, blend).or_else(|| plain.then(Handle::default)) else {
            warn!("starfield: texture {texture:?} not found or not readable; its {} stars are not drawn", b.pos.len() / 4);
            continue;
        };
        drawn_stars += b.pos.len() / 4;
        let n = b.pos.len();
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, b.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, b.uv)
            .with_inserted_indices(Indices::U32(b.idx));
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(unlit(Some(tex), crate::render::sprites::alpha_mode(blend)))),
            Transform::IDENTITY,
            ChildOf(parent),
            bevy::camera::visibility::NoFrustumCulling,
        ));
    }
    drawn_stars
}

/// Sphere share as one `GroundMesh` holds it: `count` quarter turns of longitude
/// from quarter `start`, UVs for a texture holding `n` quarters. Per quarter q, at
/// longitude l into it and polar angle t from +y:
/// u = lerp((2q+1)/8, (q pi/2 + l) / 2pi, w) * 4/n, v = t/pi, with w rising from 0
/// at a pole to 1 at 45 degrees from it.
pub fn sphere(start: usize, count: usize, n: usize, radius: f32) -> Mesh {
    const NL: usize = 24;
    const NT: usize = 48;
    let mut pos = Vec::new();
    let mut nrm = Vec::new();
    let mut uv = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    for q in 0..count {
        let base = pos.len() as u32;
        for j in 0..=NL {
            let l = j as f32 / NL as f32 * PI * 0.5;
            let lon = (start + q) as f32 * PI * 0.5 + l;
            let local = q as f32 * PI * 0.5 + l;
            for i in 0..=NT {
                let t = i as f32 / NT as f32 * PI;
                let (st, ct) = (t.sin(), t.cos());
                let w = (t / (PI * 0.25)).min((PI - t) / (PI * 0.25)).min(1.0);
                let centre = (2 * q + 1) as f32 / 8.0;
                let u = (centre + (local / (2.0 * PI) - centre) * w) * (4.0 / n as f32);
                let p = mirror([lon.cos() * st, ct, lon.sin() * st]);
                nrm.push(p);
                pos.push(p.map(|v| v * radius));
                uv.push([u, t / PI]);
            }
        }
        let row = (NT + 1) as u32;
        for j in 0..NL as u32 {
            for i in 0..NT as u32 {
                let a = base + j * row + i;
                let b = base + (j + 1) * row + i;
                // Counter-clockwise seen from outside, Bevy's front: the mirror of z turns the engine's
                // clockwise order round, so the engine's (a, b, a + 1) is drawn as (a, a + 1, b).
                idx.extend_from_slice(&[a, a + 1, b, b, a + 1, b + 1]);
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An invented starfield ODF: 30 + 20 tile sprites at scale 400, 25 + 40 point stars
    /// at scale 6 and 3 (115 stars).
    fn default_odf() -> Vec<(String, u32, f32)> {
        [("bstar.0", 30, 400.0), ("bstar.1", 20, 400.0), ("bstar.2", 25, 6.0), ("bstar.3", 40, 3.0)]
            .map(|(n, c, s)| (n.to_owned(), c, s))
            .to_vec()
    }

    /// A star sprite whose texture is nowhere in the mount: plain squares in the Armada II family, nothing in Armada I.
    #[test]
    fn stars_without_a_texture_follow_the_game() {
        use bevy::image::CompressedImageFormats;
        use sta_content::Profile;
        let table = SpriteTable::load("sprites.spr", |_| Some(b"sprite_table\n@tmaterial=additive\n@reference=128\nbstar.0 no_such_texture 0 0 16 16\n".to_vec()));
        assert!(table.sprite("bstar.0").is_some());
        let entries = [("bstar.0".to_owned(), 50, 1.0)];
        assert_eq!(star_quads(&entries, &StarSizing::default(), 1).len(), 50, "stars are generated; only the texture is missing");
        for (profile, stars, quads) in [(Profile::Sta2Classic, 50, 1), (Profile::Sta1Classic, 0, 0)] {
            let mut world = World::new();
            let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
            let mut cache = crate::render::textures::TextureCache::default();
            let vfs = sta_vfs::Vfs::default();
            let parent = world.spawn_empty().id();
            let n = {
                let mut commands = world.commands();
                let mut loader = Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE };
                starfield(&mut commands, &mut meshes, &mut materials, &mut loader, profile, &table, &entries, &StarSizing::default(), 1000.0, parent)
            };
            world.flush();
            assert_eq!((n, world.query::<&Mesh3d>().iter(&world).count()), (stars, quads), "{profile:?}");
        }
    }

    /// An additive star adds its whole colour whatever its picture's alpha holds, in both looks; an `alpha` one keeps it.
    #[test]
    fn stars_blend_as_their_sprites_are_named() {
        let dir = std::env::temp_dir().join(format!("sta64-star-blend-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Data/textures/rgb")).unwrap();
        let mut tga = vec![0u8; 18];
        (tga[2], tga[12], tga[14], tga[16], tga[17]) = (2, 4, 4, 32, 8);
        tga.extend([120, 90, 60, 1].repeat(16));
        std::fs::write(dir.join("Data/textures/rgb/faint.tga"), tga).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&dir, None).unwrap();
        let table = SpriteTable::load("sprites.spr", |_| {
            Some(b"sprite_table\n@reference=4\n@tmaterial=additive\nbstar.0 faint 0 0 4 4\n@tmaterial=alpha\nbstar.1 faint 0 0 4 4\n".to_vec())
        });
        let entries = [("bstar.0".to_owned(), 3, 1.0), ("bstar.1".to_owned(), 2, 1.0)];
        for shell in [true, false] {
            let mut world = World::new();
            let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
            let mut cache = crate::render::textures::TextureCache::default();
            let parent = world.spawn_empty().id();
            let mut commands = world.commands();
            let mut loader = Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: bevy::image::CompressedImageFormats::NONE };
            let n = if shell {
                starfield_shell(&mut commands, &mut meshes, &mut materials, &mut loader, sta_content::Profile::Sta2Classic, &table, &entries, &[StarSizing::default(); 3], 1, parent)
            } else {
                starfield(&mut commands, &mut meshes, &mut materials, &mut loader, sta_content::Profile::Sta2Classic, &table, &entries, &StarSizing::default(), 1000.0, parent)
            };
            world.flush();
            assert_eq!(n, 5);
            let mut drawn: Vec<(bool, [u8; 4])> = materials
                .iter()
                .map(|(_, m)| {
                    let picture = images.get(m.base_color_texture.as_ref().unwrap()).unwrap();
                    (m.alpha_mode == AlphaMode::Add, picture.data.as_ref().unwrap()[..4].try_into().unwrap())
                })
                .collect();
            drawn.sort();
            assert_eq!(drawn, [(false, [60, 90, 120, 1]), (true, [60, 90, 120, 255])], "shell {shell}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The shell's stars go to the backdrop layer, also when they are built again under the same root, which starts
    /// on the sky's layer.
    #[test]
    fn the_shells_stars_are_on_the_backdrop_layer() {
        use crate::shared::camera::BACKGROUND_LAYER;
        use bevy::app::{HierarchyPropagatePlugin, Propagate};
        use bevy::camera::visibility::RenderLayers;
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        app.add_plugins(HierarchyPropagatePlugin::<RenderLayers>::new(PostUpdate)).init_resource::<Assets<Mesh>>().init_resource::<Assets<StandardMaterial>>().init_resource::<Assets<Image>>();
        let root = app.world_mut().spawn(Propagate(RenderLayers::layer(BACKGROUND_LAYER))).id();
        let draw = move |mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>| {
            let table = SpriteTable::load("sprites.spr", |_| Some(b"sprite_table\n@tmaterial=additive\n@reference=128\nbstar.0 fxstar 0 0 16 16\n".to_vec()));
            let mut cache = crate::render::textures::TextureCache::default();
            let vfs = sta_vfs::Vfs::default();
            let mut loader = Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: bevy::image::CompressedImageFormats::NONE };
            commands.entity(root).despawn_children();
            starfield_shell(&mut commands, &mut meshes, &mut materials, &mut loader, sta_content::Profile::Sta2Classic, &table, &[("bstar.0".to_owned(), 8, 1.0)], &[StarSizing::default(); 3], 1, root);
        };
        for pass in ["first", "rebuilt"] {
            app.world_mut().run_system_once(draw).unwrap();
            app.update();
            let mut stars = app.world_mut().query_filtered::<&RenderLayers, With<Mesh3d>>();
            let layers: Vec<_> = stars.iter(app.world()).cloned().collect();
            assert_eq!(layers, [RenderLayers::layer(BACKDROP_LAYER)], "{pass}");
        }
    }

    #[test]
    fn sheets_are_drawn_larger_and_single_stars_as_listed() {
        assert_eq!(tile_gain(1024.0), TILE_GAIN);
        assert_eq!(tile_gain(128.0), 1.0);
    }

    #[test]
    fn stars_cover_every_octant_and_the_odf_counts() {
        let q = star_quads(&default_odf(), &StarSizing::default(), 1);
        assert_eq!(q.len(), 115);
        for entry in 0..4 {
            let mut octants = [0u32; 8];
            for s in q.iter().filter(|s| s.entry == entry) {
                octants[usize::from(s.dir.x > 0.0) + 2 * usize::from(s.dir.y > 0.0) + 4 * usize::from(s.dir.z > 0.0)] += 1;
            }
            let n = [30u32, 20, 25, 40][entry];
            assert!(octants.iter().all(|c| *c >= n / 16), "entry {entry}: {octants:?}");
        }
    }

    /// Tile sprites are large patches of sky and, laid evenly, leave little bare.
    #[test]
    fn tiles_follow_the_odf_scale_and_fill_the_sky() {
        let sizing = StarSizing::default();
        let q = star_quads(&default_odf(), &sizing, 7);
        let tiles: Vec<_> = q.iter().filter(|s| s.entry < 2).collect();
        for s in &tiles {
            // size = (size - rand*variation) * scale over a distance of (distance - rand*variation).
            let (min_size, max_dist) = (sizing.size - sizing.size_variation, sizing.distance);
            let (min_dist, max_size) = (sizing.distance - sizing.distance_variation, sizing.size);
            let (lo, hi) = (min_size * 400.0 * 0.5 / max_dist, max_size * 400.0 * 0.5 / min_dist);
            assert!((lo..=hi).contains(&s.half_tan), "{}", s.half_tan);
        }
        // Point stars follow their scale too (scale 3 here).
        let point = q.iter().find(|s| s.entry == 3).unwrap();
        assert!(point.half_tan < 0.01, "a star is a blob of a few pixels, not a patch");
        // Directions inside the inscribed circle of some tile (the squares cover about a third more).
        let mut rng = Lcg(99);
        let (mut hit, total) = (0, 4000);
        for _ in 0..total {
            let z = rng.next() * 2.0 - 1.0;
            let a = rng.next() * 2.0 * PI;
            let r = (1.0 - z * z).sqrt();
            let d = Vec3::new(r * a.cos(), z, r * a.sin());
            hit += usize::from(tiles.iter().any(|t| t.dir.dot(d) >= t.half_tan.atan().cos()));
        }
        assert!(hit as f32 / total as f32 > 0.4, "tiles cover {hit}/{total} of the sphere");
    }

    /// The detail-row rule with invented numbers: below MIN, between, above MAX, rounded to nearest per entry.
    #[test]
    fn counts_follow_the_detail_row_rule_with_rounding_per_entry() {
        let rule = |min, max, scale| StarCountRule { min, max, scale };
        // Total below MIN: all stay (MIN is capped by the total).
        assert_eq!(rule(30.0, 90.0, 0.3).apply(&[20, 10]), [20, 10]);
        // Scaled between MIN and MAX: 600 * 0.5 = 300.
        assert_eq!(rule(120.0, 480.0, 0.5).apply(&[500, 100]), [250, 50]);
        // Scale below MIN: MIN wins.
        assert_eq!(rule(100.0, 400.0, 0.1).apply(&[500, 100]), [83, 17]);
        // Above MAX: MAX wins.
        assert_eq!(rule(10.0, 100.0, 1.0).apply(&[900, 100]), [90, 10]);
        // Each entry rounds to nearest, halves up: 3 * 0.5 = 1.5 -> 2, 1 * 0.5 = 0.5 -> 1.
        assert_eq!(rule(2.0, 2.0, 0.0).apply(&[3, 1]), [2, 1]);
        assert_eq!(rule(1.0, 9.0, 1.0).apply(&[]), Vec::<u32>::new());
    }

    #[test]
    fn the_rule_comes_from_the_levels_own_row() {
        let cfg = sta_assets::cfg_h::CfgH::parse(
            "int DETAIL_0_STARFIELD_MIN_STAR_COUNT = 5;\nint DETAIL_0_STARFIELD_MAX_STAR_COUNT = 7;\nfloat DETAIL_0_STARFIELD_STAR_COUNT_SCALE = 0.25;\n\
             int DETAIL_2_STARFIELD_MAX_STAR_COUNT = 40;\n",
        );
        for profile in FAMILY {
            let rule = |level| StarCountRule::from_cfg(profile, Some(&cfg), level);
            assert_eq!(rule(0), Some(StarCountRule { min: 5.0, max: 7.0, scale: 0.25 }), "{profile:?}");
            assert_eq!(rule(2), Some(StarCountRule { min: -1.0, max: 40.0, scale: -1.0 }), "{profile:?}: minus one for a missing entry");
            assert_eq!(rule(1), Some(StarCountRule { min: -1.0, max: -1.0, scale: -1.0 }), "{profile:?}");
            assert_eq!(StarCountRule::from_cfg(profile, None, 2), None, "{profile:?}: no file");
        }
        let own = |level| StarCountRule::from_cfg(sta_content::Profile::Native, Some(&cfg), level);
        assert_eq!(own(2), Some(StarCountRule { min: 0.0, max: 40.0, scale: 1.0 }));
        assert_eq!(own(1), None);
    }

    const FAMILY: [sta_content::Profile; 4] =
        [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4];

    /// The Armada II family draws no stars from a file without the detail row's entries.
    #[test]
    fn a_row_without_count_entries_draws_no_star_in_the_armada_two_family() {
        let cfg = sta_assets::cfg_h::CfgH::parse("int cfgSTARFIELD_NUM_BSTAR = 2;\n");
        let entries = vec![("bstar.0".to_owned(), 90, 1.0), ("bstar.1".to_owned(), 1, 1.0)];
        for profile in FAMILY {
            let left: u32 = stock_counts(profile, entries.clone(), Some(&cfg), 2).iter().map(|e| e.1).sum();
            assert_eq!(left, 0, "{profile:?}");
        }
        assert_eq!(stock_counts(sta_content::Profile::Native, entries.clone(), Some(&cfg), 2), entries);
    }

    /// The Armada II family cuts the ODF's counts by the row's rule; Armada I draws its own layer counts as they are.
    #[test]
    fn only_the_armada_two_family_cuts_the_counts() {
        let cfg = sta_assets::cfg_h::CfgH::parse(
            "int DETAIL_2_STARFIELD_MIN_STAR_COUNT = 10;\nint DETAIL_2_STARFIELD_MAX_STAR_COUNT = 20;\nfloat DETAIL_2_STARFIELD_STAR_COUNT_SCALE = 1.0;\n\
             int DETAIL_2_STARFIELD_BACKGROUND_STAR_COUNT = 90;\nint DETAIL_2_STARFIELD_CLOSE_STAR_COUNT = 10;\n",
        );
        let entries = vec![("bstar.0".to_owned(), 90, 1.0), ("cstar.0".to_owned(), 10, 1.0)];
        let a2 = stock_counts(sta_content::Profile::Sta2Classic, entries.clone(), Some(&cfg), STAR_DETAIL_LEVEL);
        assert_eq!(a2.iter().map(|e| e.1).collect::<Vec<_>>(), [18, 2]);
        let a1 = stock_counts(sta_content::Profile::Sta1Classic, Vec::new(), Some(&cfg), STAR_DETAIL_LEVEL);
        assert_eq!(a1, entries, "Armada I: one `.0` representation per layer, counts and scale untouched");
        assert!(a1.iter().all(|e| e.0.ends_with(".0") && e.2 == 1.0));
    }

    #[test]
    fn star_detail_level_maps_graphics_detail_to_art_cfg_rows() {
        for step in 0..=4u8 {
            assert_eq!(star_detail_level(Some(step)), step, "step {step} is row {step}");
        }
        assert_eq!(star_detail_level(None), 2);
        assert_eq!(star_detail_level(Some(9)), 2);
    }

    #[test]
    fn stock_counts_and_sizes_follow_the_detail_row_in_armada2_family() {
        let cfg = sta_assets::cfg_h::CfgH::parse(
            "int DETAIL_0_STARFIELD_MIN_STAR_COUNT = 5;\n\
             int DETAIL_0_STARFIELD_MAX_STAR_COUNT = 10;\n\
             float DETAIL_0_STARFIELD_STAR_COUNT_SCALE = 0.25;\n\
             float DETAIL_0_STARFIELD_BACKGROUND_STAR_MAX_SIZE = 12.0;\n\
             int DETAIL_2_STARFIELD_MIN_STAR_COUNT = 20;\n\
             int DETAIL_2_STARFIELD_MAX_STAR_COUNT = 40;\n\
             float DETAIL_2_STARFIELD_STAR_COUNT_SCALE = 0.5;\n\
             float DETAIL_2_STARFIELD_BACKGROUND_STAR_MAX_SIZE = 24.0;\n\
             int DETAIL_4_STARFIELD_MIN_STAR_COUNT = 60;\n\
             int DETAIL_4_STARFIELD_MAX_STAR_COUNT = 100;\n\
             float DETAIL_4_STARFIELD_STAR_COUNT_SCALE = 1.0;\n\
             float DETAIL_4_STARFIELD_BACKGROUND_STAR_MAX_SIZE = 36.0;\n\
             int cfgSTARFIELD_NUM_BSTAR = 2;\n",
        );
        let odf = star_odf("bstar.0 = 60\nbstar.0.scale = 0.5\nbstar.1 = 20\nbstar.1.scale = 1.5\nbstar.2 = 999\nbstar.2.scale = 3.0\n");
        for profile in [
            sta_content::Profile::Sta2Classic,
            sta_content::Profile::Fo3,
            sta_content::Profile::FleetOps4,
            sta_content::Profile::Fo4,
        ] {
            let entries = star_entries(profile, Some(&odf), Some(&cfg)).unwrap();
            // Index limit = 2: bstar.0 and bstar.1 kept with their scales; bstar.2 excluded.
            assert_eq!(entries, vec![("bstar.0".to_owned(), 60, 0.5), ("bstar.1".to_owned(), 20, 1.5)], "{profile:?}");
            let low = stock_counts(profile, entries.clone(), Some(&cfg), star_detail_level(Some(0)));
            let med = stock_counts(profile, entries.clone(), Some(&cfg), star_detail_level(None));
            let high = stock_counts(profile, entries.clone(), Some(&cfg), star_detail_level(Some(4)));
            // Total 80: low clamps to max 10 (7.5 -> 8, 2.5 -> 3); med scales by 0.5 -> 40 (30, 10); high scales by 1.0 -> 80 (60, 20).
            assert_eq!(low.iter().map(|e| e.1).collect::<Vec<_>>(), [8, 3], "{profile:?} low");
            assert_eq!(med.iter().map(|e| e.1).collect::<Vec<_>>(), [30, 10], "{profile:?} med");
            assert_eq!(high.iter().map(|e| e.1).collect::<Vec<_>>(), [60, 20], "{profile:?} high");
            assert_eq!(layer_sizings(profile, Some(&cfg), star_detail_level(Some(0)))[0].size, 12.0);
            assert_eq!(layer_sizings(profile, Some(&cfg), star_detail_level(None))[0].size, 24.0);
            assert_eq!(layer_sizings(profile, Some(&cfg), star_detail_level(Some(4)))[0].size, 36.0);
            // Step 2 is the middle row, the same as an unset setting.
            assert_eq!(layer_sizings(profile, Some(&cfg), star_detail_level(Some(2)))[0].size, 24.0);
            assert_eq!(stock_counts(profile, entries.clone(), Some(&cfg), star_detail_level(Some(2))), med);
        }
    }

    /// Armada I takes the layer counts of the chosen detail row.
    #[test]
    fn armada_one_counts_follow_the_detail_row() {
        let cfg = sta_assets::cfg_h::CfgH::parse(
            "int DETAIL_0_STARFIELD_BACKGROUND_STAR_COUNT = 6;\nint DETAIL_2_STARFIELD_BACKGROUND_STAR_COUNT = 60;\nint DETAIL_4_STARFIELD_MEDIUM_STAR_COUNT = 90;\n",
        );
        let a1 = sta_content::Profile::Sta1Classic;
        let built = star_entries(a1, None, Some(&cfg)).unwrap();
        assert_eq!(built, [("bstar.0".to_owned(), 60, 1.0)]);
        assert_eq!(stock_counts(a1, built.clone(), Some(&cfg), 0), [("bstar.0".to_owned(), 6, 1.0)]);
        assert_eq!(stock_counts(a1, built.clone(), Some(&cfg), 4), [("mstar.0".to_owned(), 90, 1.0)]);
        assert!(stock_counts(a1, built, Some(&cfg), 3).is_empty());
    }

    /// Armada I spreads a layer's stars over its sprites; the layer's count stays.
    #[test]
    fn armada_one_stars_pick_among_the_layers_representations() {
        let cfg = sta_assets::cfg_h::CfgH::parse(
            "int DETAIL_2_STARFIELD_BACKGROUND_STAR_COUNT = 50;\nint DETAIL_2_STARFIELD_MEDIUM_STAR_COUNT = 300;\nint DETAIL_2_STARFIELD_CLOSE_STAR_COUNT = 40;\n\
             int STARFIELD_MEDIUM_STAR_NUM_REPRESENTATIONS = 3;\nint STARFIELD_CLOSE_STAR_NUM_REPRESENTATIONS = 0;\n",
        );
        let entries = star_entries(sta_content::Profile::Sta1Classic, None, Some(&cfg)).unwrap();
        let names: Vec<&str> = entries.iter().map(|e| e.0.as_str()).collect();
        assert_eq!(names, ["bstar.0", "mstar.0", "mstar.1", "mstar.2", "cstar.0"]);
        assert_eq!((entries[0].1, entries[4].1), (50, 40));
        let medium = &entries[1..4];
        assert_eq!(medium.iter().map(|e| e.1).sum::<u32>(), 300);
        assert!(medium.iter().all(|e| (60..140).contains(&e.1) && e.2 == 1.0), "{medium:?}");
    }

    #[test]
    fn each_layer_has_its_own_size_and_distance_row() {
        let cfg = sta_assets::cfg_h::CfgH::parse(
            "float DETAIL_2_STARFIELD_BACKGROUND_STAR_MAX_SIZE = 10.0;\nfloat DETAIL_2_STARFIELD_MEDIUM_STAR_MAX_DISTANCE = 3000.0;\n\
             float DETAIL_2_STARFIELD_MEDIUM_STAR_DISTANCE_VARIATION = 500.0;\nfloat DETAIL_2_STARFIELD_CLOSE_STAR_MAX_SIZE = 90.0;\n\
             float DETAIL_2_STARFIELD_CLOSE_STAR_SIZE_VARIATION = 9.0;\n",
        );
        let l = layer_sizings(sta_content::Profile::Sta2Classic, Some(&cfg), 2);
        assert_eq!(l[0].size, 10.0);
        assert_eq!((l[1].distance, l[1].distance_variation), (3000.0, 500.0));
        assert_eq!((l[2].size, l[2].size_variation), (90.0, 9.0));
        assert_ne!(l[0], l[1]);
        assert_ne!(l[1], l[2]);
        assert_eq!(l[2].distance, -1.0, "minus one for a missing entry");
    }

    /// An entry the row lacks is minus one in the Armada II family, also where another row has it.
    #[test]
    fn a_missing_row_entry_is_minus_one_in_the_armada_two_family() {
        let cfg = sta_assets::cfg_h::CfgH::parse("float DETAIL_3_STARFIELD_MEDIUM_STAR_MAX_SIZE = 33.0;\n");
        for profile in FAMILY {
            let l = layer_sizings(profile, Some(&cfg), 2);
            assert_eq!(l, [StarSizing { size: -1.0, size_variation: -1.0, distance: -1.0, distance_variation: -1.0 }; 3], "{profile:?}");
            assert_eq!(layer_sizings(profile, Some(&cfg), 3)[1].size, 33.0, "{profile:?}");
            assert_eq!(layer_sizings(profile, None, 2), [OWN_STAR_SIZING; 3], "{profile:?}: no file");
        }
    }

    /// Armada I and Native: an entry the row lacks comes from the same layer's nearest other row, else STA64's own values.
    #[test]
    fn a_missing_row_entry_comes_from_the_nearest_row_else_our_own() {
        let cfg = sta_assets::cfg_h::CfgH::parse(
            "float DETAIL_0_STARFIELD_MEDIUM_STAR_MAX_SIZE = 11.0;
float DETAIL_3_STARFIELD_MEDIUM_STAR_MAX_SIZE = 33.0;
             float DETAIL_4_STARFIELD_CLOSE_STAR_MAX_DISTANCE = 4444.0;
",
        );
        for profile in [sta_content::Profile::Sta1Classic, sta_content::Profile::Native] {
            let l = layer_sizings(profile, Some(&cfg), 2);
            assert_eq!(l[1].size, 33.0, "row 3 is nearer row 2 than row 0");
            assert_eq!(l[2].distance, 4444.0);
            assert_eq!(l[0], OWN_STAR_SIZING);
            assert_eq!(l[1].size_variation, OWN_STAR_SIZING.size_variation);
            assert_eq!(layer_sizings(profile, None, 2), [OWN_STAR_SIZING; 3]);
        }
    }

    /// A layer without its index limit keeps the engine's own for that layer; it never borrows another layer's.
    #[test]
    fn a_missing_index_limit_is_the_layers_own_built_in_limit() {
        let cfg = sta_assets::cfg_h::CfgH::parse("int cfgSTARFIELD_NUM_MSTAR = 20;
");
        assert_eq!(star_index_limits(Some(&cfg)), [STAR_INDEX_LIMIT_DEFAULTS[0], 20, STAR_INDEX_LIMIT_DEFAULTS[2]]);
        assert_eq!(star_index_limits(None), STAR_INDEX_LIMIT_DEFAULTS);
        let zero = sta_assets::cfg_h::CfgH::parse("int cfgSTARFIELD_NUM_BSTAR = 0;
");
        assert_eq!(star_index_limits(Some(&zero))[0], 0);
    }

    /// Stars stand in their layer's shell, each layer's own, about the shell's centre.
    #[test]
    fn stars_stand_in_their_layers_shell_with_their_layers_size() {
        let layers = [
            StarSizing { size: 10.0, size_variation: 4.0, distance: 2000.0, distance_variation: 1000.0 },
            StarSizing { size: 40.0, size_variation: 6.0, distance: 3000.0, distance_variation: 600.0 },
            StarSizing { size: 100.0, size_variation: 8.0, distance: 4000.0, distance_variation: 600.0 },
        ];
        let entries = [("bstar.0".to_owned(), 300, 1.0), ("mstar.1".to_owned(), 300, 0.5), ("cstar.0".to_owned(), 300, 1.0)];
        let stars = shell_stars(&entries, &layers, 9);
        assert_eq!(stars.len(), 900);
        for s in &stars {
            let l = layers[s.entry];
            let d = s.offset.length();
            assert!(d <= l.distance && d >= l.distance - l.distance_variation, "entry {} at {d}", s.entry);
            let scale = entries[s.entry].2;
            // The quad's corners stand at plus and minus the drawn size: its edge is twice the size.
            let (lo, hi) = ((l.size - l.size_variation) * scale, l.size * scale);
            assert!((lo..=hi).contains(&s.half), "half {} not in {lo}..{hi}", s.half);
        }
        // Uniform over the shell, not a patch of the sky: every octant has stars.
        let mut octants = [0u32; 8];
        for s in stars.iter().filter(|s| s.entry == 0) {
            octants[usize::from(s.offset.x > 0.0) + 2 * usize::from(s.offset.y > 0.0) + 4 * usize::from(s.offset.z > 0.0)] += 1;
        }
        assert!(octants.iter().all(|c| *c > 10), "{octants:?}");
        assert_eq!(shell_stars(&entries, &layers, 9), stars, "the same seed gives the same sky");
        assert_ne!(shell_stars(&entries, &layers, 10), stars);
    }

    /// The quad's edge is twice the drawn size (corners at plus and minus the size): with no size
    /// variation every star's half edge is exactly its layer's size times the entry's scale.
    #[test]
    fn a_star_quad_is_twice_as_wide_as_its_drawn_size() {
        let layers = [StarSizing { size: 10.0, size_variation: 0.0, distance: 2000.0, distance_variation: 1000.0 }; 3];
        let stars = shell_stars(&[("bstar.0".to_owned(), 20, 3.0)], &layers, 5);
        assert_eq!(stars.len(), 20);
        assert!(stars.iter().all(|s| (s.half * 2.0 - 60.0).abs() < 1e-3), "{:?}", stars[0]);
    }

    /// A layer without thickness still places every star (no endless draw); one with a distance below zero has none.
    #[test]
    fn a_shell_without_thickness_still_places_its_stars() {
        let thin = StarSizing { size: 10.0, size_variation: 0.0, distance: 3000.0, distance_variation: 0.0 };
        let below = StarSizing { size: 10.0, size_variation: 0.0, distance: -50.0, distance_variation: 9.0 };
        let entries = [("bstar.0".to_owned(), 40, 1.0), ("mstar.0".to_owned(), 40, 1.0)];
        let stars = shell_stars(&entries, &[thin, below, thin], 4);
        assert_eq!(stars.len(), 40);
        for s in &stars {
            assert_eq!(s.entry, 0);
            assert!((s.offset.length() - 3000.0).abs() < 0.5, "{}", s.offset.length());
        }
    }

    /// A size below zero swaps the quad's corners: the star is drawn as large as its absolute size.
    #[test]
    fn a_size_below_zero_draws_a_star_of_its_absolute_size() {
        let layer = StarSizing { size: -1.0, size_variation: -1.0, distance: 3000.0, distance_variation: 500.0 };
        let stars = shell_stars(&[("bstar.0".to_owned(), 40, 3.0)], &[layer; 3], 4);
        assert!(stars.iter().all(|s| (0.0..=3.0).contains(&s.half)));
        assert!(stars.iter().any(|s| s.half > 1.0));
    }

    /// The shell is fixed in the world, so a camera that moves sees the near stars move against the far ones.
    #[test]
    fn the_shell_gives_parallax() {
        let layers = [OWN_STAR_SIZING; 3];
        let entries = [("bstar.0".to_owned(), 200, 1.0)];
        let stars = shell_stars(&entries, &layers, 3);
        let centre = Vec3::new(500.0, 0.0, -300.0);
        let (a, b) = (Vec3::new(0.0, 100.0, 0.0), Vec3::new(4000.0, 100.0, 0.0));
        let moved = stars.iter().filter(|s| {
            let at = centre + s.offset;
            (at - a).normalize().dot((at - b).normalize()) < 0.999
        });
        assert!(moved.count() > 100, "most stars change direction when the camera moves 4000 units");
    }

    #[test]
    fn sizing_reads_art_cfg() {
        let c = sta_assets::cfg_h::CfgH::parse(
            "float DETAIL_2_STARFIELD_BACKGROUND_STAR_MAX_SIZE = 90.0;\nfloat DETAIL_2_STARFIELD_BACKGROUND_STAR_MAX_DISTANCE = 50000.0;\n",
        );
        let s = StarSizing::from_cfg(Some(&c));
        assert_eq!((s.size, s.distance, s.size_variation), (90.0, 50000.0, StarSizing::default().size_variation));
        assert_eq!(StarSizing::from_cfg(None), StarSizing::default());
    }

    fn star_odf(text: &str) -> sta_odf::Odf {
        sta_odf::resolve("sky.odf", &mut |_| Some(text.to_owned())).unwrap()
    }

    const ODF_WITH_STRAYS: &str = "classLabel = \"starfield\"\nbstar.0 = 5\nbstar.40 = 9\nfoo.1 = 3\nbstar.x = 4\n\
        mstar.2 = 3\nmstar.2.scale = 0.5\ncstar.1 = 0\nnumber = 7\n";

    /// Armada II family: only `bstar|mstar|cstar.<N>` below the index limit are star entries.
    #[test]
    fn only_prefixed_star_keys_below_the_limit_are_entries() {
        let odf = star_odf(ODF_WITH_STRAYS);
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4, sta_content::Profile::Native] {
            let entries = star_entries(profile, Some(&odf), None).unwrap();
            assert_eq!(entries, [("bstar.0".to_owned(), 5, 1.0), ("mstar.2".to_owned(), 3, 0.5)], "{profile:?}");
        }
        let cfg = sta_assets::cfg_h::CfgH::parse("int cfgSTARFIELD_NUM_BSTAR = 45;\nint cfgSTARFIELD_NUM_MSTAR = 2;\n");
        let entries = star_entries(sta_content::Profile::Sta2Classic, Some(&odf), Some(&cfg)).unwrap();
        assert_eq!(entries, [("bstar.0".to_owned(), 5, 1.0), ("bstar.40".to_owned(), 9, 1.0)], "the limit comes from ART_CFG.h");
        assert_eq!(star_entries(sta_content::Profile::Sta2Classic, None, None), None);
    }

    /// Armada I reads no starfield ODF: its layers' counts come from `ART_CFG.h`.
    #[test]
    fn armada_one_takes_its_counts_from_art_cfg_not_the_odf() {
        let odf = star_odf(ODF_WITH_STRAYS);
        assert_eq!(star_entries(sta_content::Profile::Sta1Classic, Some(&odf), None), Some(Vec::new()));
        let cfg = sta_assets::cfg_h::CfgH::parse(
            "int DETAIL_2_STARFIELD_BACKGROUND_STAR_COUNT = 12;\nint DETAIL_2_STARFIELD_MEDIUM_STAR_COUNT = 2;\nint DETAIL_2_STARFIELD_CLOSE_STAR_COUNT = 0;\n",
        );
        let entries = star_entries(sta_content::Profile::Sta1Classic, Some(&odf), Some(&cfg)).unwrap();
        assert_eq!(entries, [("bstar.0".to_owned(), 12, 1.0), ("mstar.0".to_owned(), 2, 1.0)]);
        assert_eq!(star_entries(sta_content::Profile::Sta1Classic, None, Some(&cfg)).unwrap().len(), 2);
        // The counts come from the same detail row as the sizes (STAR_DETAIL_LEVEL), not a row of their own.
        let other = sta_assets::cfg_h::CfgH::parse("int DETAIL_0_STARFIELD_BACKGROUND_STAR_COUNT = 12;\n");
        assert_eq!(star_entries(sta_content::Profile::Sta1Classic, None, Some(&other)), Some(Vec::new()));
        assert_eq!(a1_star_count_key(2, STAR_DETAIL_LEVEL), format!("DETAIL_{STAR_DETAIL_LEVEL}_STARFIELD_CLOSE_STAR_COUNT"));
    }

    /// Install-gated: the install's own `ART_CFG.h` and starfield ODF, read at run time;
    /// only relations are checked, no value of the install is written down here.
    #[test]
    fn fo4_files_give_consistent_star_sizes() {
        let roots = sta_testkit::game_root("Star Trek Armada II Fleet Operations Roots");
        let Ok(vfs) = sta_vfs::Vfs::mount_install(&roots, Some("Fleet Ops 4.0")) else { return };
        let cfg = sta_content::layered::cfg_h(&vfs, "ART_CFG.h");
        let sizing = StarSizing::from_cfg(cfg.as_ref());
        let key = |k: &str| cfg.as_ref().and_then(|c| c.f32(&format!("DETAIL_2_STARFIELD_BACKGROUND_STAR_{k}")));
        if let Some(v) = key("MAX_SIZE") {
            assert_eq!(sizing.size, v, "sizes come from the install's own file");
        }
        assert!(sizing.size > 0.0 && sizing.distance > 0.0);
        assert!(sizing.size_variation >= 0.0 && sizing.size_variation < sizing.size);
        assert!(sizing.distance_variation >= 0.0 && sizing.distance_variation < sizing.distance);
        let odf = vfs.list("odf").into_iter().find(|p| p.to_ascii_lowercase().ends_with("stars_default.odf")).unwrap();
        let text = String::from_utf8_lossy(&vfs.read(&odf).unwrap().unwrap()).into_owned();
        let parsed = star_odf(&text);
        let entries = star_entries(sta_content::Profile::Fo4, Some(&parsed), cfg.as_ref()).unwrap();
        let sum: u32 = text.lines().filter(|l| !l.contains(".scale")).filter_map(|l| l.split('=').nth(1)?.trim().parse::<u32>().ok()).sum();
        assert!(!entries.is_empty());
        assert_eq!(entries.iter().map(|e| e.1).sum::<u32>(), sum, "the reader and a plain scan of the file agree on the counts");
        assert_eq!(star_quads(&entries, &sizing, 1).len() as u32, sum);
    }
}
