//! Engine-independent asset lookup and decoding over a mounted [`Vfs`].
//!
//! Format history this crate follows:
//! - Armada II: SOD models, TGA textures (`Textures/RGB/`).
//! - Fleet Operations: adds DDS textures, mostly in `Textures/`.
//! - A2FOExtensions: adds M3D models (1.93–2.06); Legacy chunk contexts are explicit.
//!   Legacy textures may also live in `Textures/Index8/` or `Textures/Compressed/`.
//! - STA64 native: static glTF/GLB models with PNG/JPEG material images.
//!
//! Lookup by bare name searches the known folders. A file in a higher-priority
//! mod layer wins. Within one layer the newest format wins:
//! KTX2 > DDS > TGA > PNG, and GLB > glTF > SOD > M3D. Lookup ranking does
//! not imply every texture format has a CPU decoder.
//!
//! A texture is first asked for the way the mounted game's engine asks
//! ([`PictureSearch`]), so that the file the original shows is the file
//! shown here; the wider search above answers only where that finds nothing,
//! or where a nearer layer holds the name in one of STA64's own formats.

extern crate alloc;

use sta_vfs::{PictureSearch, Vfs};

pub use a2fmt;

pub mod audio;
pub mod bmp;
pub mod cfg_h;
pub mod dds;
pub mod fit;
pub mod gltf;
pub mod m3d;
pub mod model;
pub mod pixels;
pub mod silhouette;
pub mod spr_anim;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureFormat {
    Ktx2,
    Dds,
    Tga,
    Png,
}

impl TextureFormat {
    pub const PREFERENCE: [TextureFormat; 4] = [Self::Ktx2, Self::Dds, Self::Tga, Self::Png];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Ktx2 => "ktx2",
            Self::Dds => "dds",
            Self::Tga => "tga",
            Self::Png => "png",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelFormat {
    Glb,
    Gltf,
    Sod,
    M3d,
}

impl ModelFormat {
    /// Within one mod layer. A SOD beside an M3D wins, as in A2FOM3D; an M3D in a
    /// child mod still overrides a parent's SOD because layers are compared first.
    pub const PREFERENCE: [ModelFormat; 4] = [Self::Glb, Self::Gltf, Self::Sod, Self::M3d];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Glb => "glb",
            Self::Gltf => "gltf",
            Self::Sod => "sod",
            Self::M3d => "m3d",
        }
    }
}

// Static A2FORGBTextures documentation names these folders. Within one VFS layer,
// find_best uses this order only when texture formats tie.
const TEXTURE_DIRS: [&str; 4] = [
    "textures",
    "textures/rgb",
    "textures/index8",
    "textures/compressed",
];
const MODEL_DIRS: [&str; 1] = ["sod"];

/// Strip a file extension a reference carries; SODs and ODFs name textures by stem.
/// Only a known file extension is stripped: the sky domes' textures are named
/// `MbgDom1.3` (the dot is part of the name; `MbgDom1.3.tga` is the file).
pub fn stem(name: &str) -> &str {
    const EXTS: [&str; 16] = ["ktx2", "tga", "bmp", "dds", "png", "jpg", "jpeg", "sod", "m3d", "glb", "gltf", "odf", "spr", "wav", "ogg", "mp3"];
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match base.rfind('.') {
        Some(i) if i > 0 && EXTS.iter().any(|e| base[i + 1..].eq_ignore_ascii_case(e)) => &base[..i],
        _ => base,
    }
}

/// Find the best file for `name` over `dirs` x `exts`: the lowest layer index
/// wins, then the earliest extension in `exts`.
fn find_best<F: Copy>(vfs: &Vfs, name: &str, dirs: &[&str], formats: &[(F, &str)]) -> Option<(String, F)> {
    find_ranked(vfs, stem(name), dirs, formats).map(|(_, p, f)| (p, f))
}

/// As [`find_best`] for a name already without its extension, with the layer the file is in.
fn find_ranked<F: Copy>(vfs: &Vfs, stem: &str, dirs: &[&str], formats: &[(F, &str)]) -> Option<(usize, String, F)> {
    let mut best: Option<(usize, usize, String, F)> = None;
    for dir in dirs {
        for (rank, (fmt, ext)) in formats.iter().enumerate() {
            let path = format!("{dir}/{stem}.{ext}").to_ascii_lowercase();
            if let Some((layer, _)) = vfs.resolve(&path) {
                let better = match &best {
                    None => true,
                    Some((bl, br, ..)) => (layer, rank) < (*bl, *br),
                };
                if better {
                    best = Some((layer, rank, path, *fmt));
                }
            }
        }
    }
    best.map(|(layer, _, p, f)| (layer, p, f))
}

/// A texture name that carries a folder, as the engines use it: written out below the texture folder, the
/// extension left off (`sub\name.tga` is `sub/name`). `None` for a bare name, and for one that would leave the
/// folder. The originals paste the name between folder and extension as it is written (read from the
/// executables, static).
fn with_folder(name: &str) -> Option<String> {
    let path = name.replace('\\', "/");
    let (folder, _) = path.rsplit_once('/')?;
    let folder = folder.trim_matches('/');
    let plain = !folder.is_empty() && folder.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
    plain.then(|| format!("{folder}/{}", stem(name)))
}

const LEGACY_FORMATS: [(TextureFormat, &str); 2] = [(TextureFormat::Dds, "dds"), (TextureFormat::Tga, "tga")];

/// The file the Fleet Operations hooks open for `stem`: `textures/<stem>.dds` in the nearest layer that has
/// it, else `textures/<stem>.tga` likewise. No other folder and no other format, and loose files only: the
/// hooks open no archive for a picture (read from the hooks, static).
fn find_dds_before_tga(vfs: &Vfs, stem: &str) -> Option<(usize, String, TextureFormat)> {
    LEGACY_FORMATS.iter().find_map(|(format, ext)| {
        let path = format!("{}/{stem}.{ext}", TEXTURE_DIRS[0]).to_ascii_lowercase();
        vfs.resolve_loose(&path).map(|(layer, _)| (layer, path, *format))
    })
}

/// One spelling of a texture name over `formats`: the engine's own question first, then every texture folder.
fn find_texture_spelt(vfs: &Vfs, stem: &str, formats: &[(TextureFormat, &str)]) -> Option<(String, TextureFormat)> {
    let wide = find_ranked(vfs, stem, &TEXTURE_DIRS, formats);
    // The Armada games read one format from one folder, so nothing in them ranks files of one name.
    let engine = match vfs.picture_search() {
        PictureSearch::Own | PictureSearch::ArmadaOne | PictureSearch::ArmadaTwo => None,
        PictureSearch::FleetOperations => find_dds_before_tga(vfs, stem),
    };
    let chosen = match (engine, wide) {
        // A format the engine does not know is STA64's own. One in a nearer layer replaces the picture; in the
        // engine's own layer only a KTX2 does, the newest format there (a PNG ranks below DDS and TGA).
        (Some(engine), Some(wide)) if !LEGACY_FORMATS.iter().any(|(format, _)| *format == wide.2) && wide.0 <= engine.0 => wide,
        (Some(engine), _) => engine,
        (None, wide) => wide?,
    };
    Some((chosen.1, chosen.2))
}

fn find_texture_in(vfs: &Vfs, name: &str, formats: &[(TextureFormat, &str)]) -> Option<(String, TextureFormat)> {
    with_folder(name)
        .and_then(|written| find_texture_spelt(vfs, &written, formats))
        .or_else(|| find_texture_spelt(vfs, stem(name), formats))
}

/// The file that shows the texture `name`. A name with a folder is looked up as written below each texture
/// folder first, as the originals do, and by its bare name where that finds nothing.
pub fn find_texture(vfs: &Vfs, name: &str) -> Option<(String, TextureFormat)> {
    let formats = TextureFormat::PREFERENCE.map(|f| (f, f.extension()));
    find_texture_in(vfs, name, &formats)
}

/// Native Storm3D texture lookup for extension-derived bump maps. Limit the
/// candidates before ranking layers so an unrelated PNG cannot hide a DDS/TGA.
pub fn find_legacy_texture(vfs: &Vfs, name: &str) -> Option<(String, TextureFormat)> {
    find_texture_in(vfs, name, &LEGACY_FORMATS)
}

pub fn find_model(vfs: &Vfs, name: &str) -> Option<(String, ModelFormat)> {
    let formats = ModelFormat::PREFERENCE.map(|f| (f, f.extension()));
    find_best(vfs, name, &MODEL_DIRS, &formats)
}

/// The best `.sod` for `name`, ignoring any glTF/GLB/M3D replacement: the
/// simulation's geometry (collision radius, launch points) comes from the SOD
/// even when the renderer shows another format. Lowest layer wins.
pub fn find_sod(vfs: &Vfs, name: &str) -> Option<String> {
    find_best(vfs, name, &MODEL_DIRS, &[(ModelFormat::Sod, "sod")]).map(|(p, _)| p)
}

/// All model names visible in the VFS (stems, lower case, sorted, deduplicated).
pub fn list_models(vfs: &Vfs) -> Vec<String> {
    let mut out: Vec<String> = MODEL_DIRS
        .iter()
        .flat_map(|d| vfs.list(d))
        .filter(|p| ModelFormat::PREFERENCE.iter().any(|f| p.ends_with(&format!(".{}", f.extension()))))
        .map(|p| stem(&p).to_owned())
        .filter(|name| find_model(vfs, name).is_some())
        .collect();
    out.sort();
    out.dedup();
    out
}

#[derive(Debug)]
pub enum AssetError {
    NotFound(String),
    Io(String, std::io::Error),
    Sod(String, a2fmt::sod::Error),
    Tga(String, a2fmt::tga::Error),
    Dds(String, dds::DdsError),
    Bmp(String, bmp::BmpError),
    M3d(String, String),
    Gltf(String, String),
    Unsupported(String),
}

impl std::fmt::Display for AssetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(n) => write!(f, "{n}: not found"),
            Self::Io(n, e) => write!(f, "{n}: {e}"),
            Self::Sod(n, e) => write!(f, "{n}: SOD {e:?}"),
            Self::Tga(n, e) => write!(f, "{n}: TGA {e:?}"),
            Self::Dds(n, e) => write!(f, "{n}: DDS {e}"),
            Self::Bmp(n, e) => write!(f, "{n}: BMP {e}"),
            Self::M3d(n, e) => write!(f, "{n}: M3D {e}"),
            Self::Gltf(n, e) => write!(f, "{n}: glTF {e}"),
            Self::Unsupported(n) => write!(f, "{n}: no CPU decoder for this format"),
        }
    }
}

impl std::error::Error for AssetError {}

pub fn read(vfs: &Vfs, path: &str) -> Result<Vec<u8>, AssetError> {
    vfs.read(path)
        .ok_or_else(|| AssetError::NotFound(path.to_owned()))?
        .map_err(|e| AssetError::Io(path.to_owned(), e))
}

pub fn load_sod(vfs: &Vfs, path: &str) -> Result<a2fmt::sod::Sod, AssetError> {
    let data = read(vfs, path)?;
    a2fmt::sod::Sod::parse(&data).map_err(|e| AssetError::Sod(path.to_owned(), e))
}

/// Load a SOD, M3D or static glTF/GLB model into the shared [`model::Model`].
pub fn load_model(vfs: &Vfs, path: &str, format: ModelFormat) -> Result<model::Model, AssetError> {
    match format {
        ModelFormat::Sod => load_sod(vfs, path).map(|s| model::Model::from_sod(&s)),
        ModelFormat::M3d => {
            let data = read(vfs, path)?;
            // A file named .m3d may really be a SOD (A2FOM3D passes those through).
            if data.starts_with(b"Storm3D_SW") || data.starts_with(b"StarTrekDB") {
                return a2fmt::sod::Sod::parse(&data)
                    .map(|s| model::Model::from_sod(&s))
                    .map_err(|e| AssetError::Sod(path.to_owned(), e));
            }
            m3d::load(&data).map_err(|e| AssetError::M3d(path.to_owned(), e))
        }
        ModelFormat::Glb | ModelFormat::Gltf => gltf::load(vfs, path).map_err(|e| AssetError::Gltf(path.to_owned(), e)),
    }
}

/// An image decoded to RGBA8, rows top-down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    pub pixels: Vec<u8>,
}

pub fn decode_tga(path: &str, data: &[u8]) -> Result<Rgba, AssetError> {
    let img = a2fmt::tga::decode(data).map_err(|e| AssetError::Tga(path.to_owned(), e))?;
    let has_alpha = img.has_alpha_channel();
    let mut pixels = img.pixels;
    for px in pixels.chunks_exact_mut(4) {
        px.swap(0, 2); // BGRA -> RGBA
    }
    Ok(Rgba {
        width: img.width,
        height: img.height,
        has_alpha,
        pixels,
    })
}

/// Whether a texture file is one "with alpha" for the engine, which decides it when it reads the file's header and
/// never looks at the picture: a 32-bit TGA, a 16-bit TGA whose header names alpha bits, an uncompressed DDS with an
/// alpha mask. The 32-bit TGA is measured on Armada I, Armada II and Roots, the DDS on Fleet Operations 4 and Roots: a
/// block-compressed one is none, whatever its blocks hold (the Armada games load no DDS). The 16-bit TGA is the Fleet
/// Operations reader's rule (read from the hook, static); Armada II reads no such file, and STA64, which shows one in
/// every game, takes the same rule there. Of STA64's own formats a PNG with an alpha channel is one, as the
/// TGA it replaces would be, and a KTX2 is none, like the compressed DDS.
pub fn file_has_alpha(data: &[u8], fmt: TextureFormat) -> bool {
    match fmt {
        TextureFormat::Tga => a2fmt::tga::Header::parse(data)
            .is_ok_and(|h| h.bits_per_pixel == 32 || (h.bits_per_pixel == 16 && h.alpha_bits() > 0)),
        TextureFormat::Dds => dds::uncompressed_alpha(data),
        // The colour type byte of the header chunk: 4 grey with alpha, 6 colour with alpha.
        TextureFormat::Png => data.starts_with(b"\x89PNG\r\n\x1a\n") && matches!(data.get(25), Some(4 | 6)),
        TextureFormat::Ktx2 => false,
    }
}

/// The engine's sprite tables: `sprites/sprites.spr` and everything it
/// `@include`s, each resolved through the VFS (highest mod layer first).
pub fn load_sprite_table(vfs: &Vfs) -> a2fmt::spr::SpriteTable {
    a2fmt::spr::SpriteTable::load("sprites.spr", |name| {
        let name = name.replace('\\', "/");
        vfs.read(&format!("sprites/{name}")).and_then(Result::ok)
    })
}

/// Find a texture, preferring its Borg-assimilated `<name>_b` variant when
/// `borg` is set (the engine swaps to these when a ship is assimilated).
pub fn find_texture_variant(vfs: &Vfs, name: &str, borg: bool) -> Option<(String, TextureFormat)> {
    if borg && let Some(found) = find_texture(vfs, &format!("{}_b", stem(name))) {
        return Some(found);
    }
    find_texture(vfs, name)
}

/// Decode a texture file to RGBA8 on the CPU (TGA and DDS).
pub fn decode_rgba(vfs: &Vfs, path: &str, fmt: TextureFormat) -> Result<Rgba, AssetError> {
    let data = read(vfs, path)?;
    match fmt {
        TextureFormat::Tga => decode_tga(path, &data),
        TextureFormat::Dds => dds::decode(&data).map_err(|e| AssetError::Dds(path.to_owned(), e)),
        _ => Err(AssetError::Unsupported(path.to_owned())),
    }
}

/// How a game spells the file of level `n` of a TGA, and whether it takes one that is not half the size of the
/// level before. Armada I reads `<base>.<n>` and refuses a texture with a level of another size; the Armada II
/// family reads `<base>_<n>` (read from the executables, static; the Fleet Operations hooks leave that reader as
/// it is) and draws a level of another size (measured in Armada II). STA64's own mods use the underscore.
/// Where the size must fit, a file of another size is no level and the authored levels end before it: so two
/// pictures that merely share a name up to `_1` stay apart, and Armada I's texture is shown, which the original
/// would refuse.
fn level_spelling(search: PictureSearch) -> (char, bool) {
    match search {
        PictureSearch::ArmadaOne => ('.', false),
        PictureSearch::ArmadaTwo | PictureSearch::FleetOperations => ('_', true),
        PictureSearch::Own => ('_', false),
    }
}

/// Whether the smaller levels of a DDS are the file's own, as far as it holds them, and made below those: the loader
/// of the Fleet Operations hooks and of Roots does both, for block-compressed and uncompressed files alike (read from
/// the hooks, static). The Armada games read no DDS. There and in STA64's own mods a block-compressed file is shown
/// with just the levels it holds, and an uncompressed one with levels made from its largest.
pub fn dds_levels_completed(vfs: &Vfs) -> bool {
    match vfs.picture_search() {
        PictureSearch::FleetOperations => true,
        PictureSearch::ArmadaOne | PictureSearch::ArmadaTwo | PictureSearch::Own => false,
    }
}

/// Whether a TGA with `levels` (its base and the level files beside it) has further levels made below them. A
/// picture with level files ends at its last one in the Armada II family (measured in Armada II and Roots, colour
/// and height maps alike). A picture without any gets a whole chain of STA64's own (docs/DIFFERENCES.md), as do
/// the pictures of Armada I, which was not looked at, and of STA64's own mods.
pub fn tga_levels_completed(vfs: &Vfs, levels: usize) -> bool {
    match vfs.picture_search() {
        PictureSearch::ArmadaTwo | PictureSearch::FleetOperations => levels <= 1,
        PictureSearch::ArmadaOne | PictureSearch::Own => true,
    }
}

/// The mip chain of a TGA: the base, then the hand-authored levels beside it ([`level_spelling`]), counted until
/// the first one that is missing, then, where [`tga_levels_completed`], box-filtered levels down to 1x1. Each level
/// is found through the layers on its own, so a mod's picture can take the levels of the game below it, as in the
/// originals. A level of another size, where the game takes it, is stretched to its place.
pub fn tga_mip_chain(vfs: &Vfs, path: &str, base: Rgba) -> Vec<Rgba> {
    let levels = tga_authored_levels(vfs, path, base);
    if tga_levels_completed(vfs, levels.len()) { pixels::complete_mips(levels) } else { levels }
}

/// The base of a TGA and the hand-authored levels beside it, as [`tga_mip_chain`] finds them, and nothing made
/// below them. A bump map's levels are read this way too: the Armada II family converts each level file of a height
/// map on its own (read from the executable, static).
pub fn tga_authored_levels(vfs: &Vfs, path: &str, base: Rgba) -> Vec<Rgba> {
    let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
    let stem = file.strip_suffix(".tga").unwrap_or(file);
    let (mark, any_size) = level_spelling(vfs.picture_search());
    let mut levels = vec![base];
    for level in 1u32.. {
        let last = levels.last().unwrap();
        let (want_w, want_h) = ((last.width / 2).max(1), (last.height / 2).max(1));
        if last.width == 1 && last.height == 1 {
            break;
        }
        let p = if dir.is_empty() { format!("{stem}{mark}{level}.tga") } else { format!("{dir}/{stem}{mark}{level}.tga") };
        let found = vfs.resolve(&p).and_then(|_| decode_tga(&p, &read(vfs, &p).ok()?).ok()).filter(|img| {
            (img.width, img.height) == (want_w, want_h) || (any_size && img.width > 0 && img.height > 0)
        });
        match found {
            Some(img) => levels.push(pixels::stretch(img, want_w, want_h)),
            None => break,
        }
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn stems() {
        assert_eq!(stem("fdefiant"), "fdefiant");
        assert_eq!(stem("Textures\\RGB\\fdefiant.TGA"), "fdefiant");
        assert_eq!(stem(".hidden"), ".hidden");
        assert_eq!(stem("MbgDom1.3"), "MbgDom1.3");
        assert_eq!(stem("MbgDom1.3.TGA"), "MbgDom1.3");
    }

    /// The file's header says whether a texture is one "with alpha"; the picture is never asked.
    #[test]
    fn the_header_alone_says_whether_a_texture_has_alpha() {
        let tga = |bits: u8, descriptor: u8| {
            let mut file = vec![0u8; 18];
            (file[2], file[12], file[14], file[16], file[17]) = (2, 1, 1, bits, descriptor);
            file.extend(vec![255u8; usize::from(bits) / 8]);
            file
        };
        for (bits, descriptor, alpha) in [(32, 8, true), (32, 0, true), (24, 0, false), (16, 1, true), (16, 0, false)] {
            assert_eq!(file_has_alpha(&tga(bits, descriptor), TextureFormat::Tga), alpha, "{bits} bit, descriptor {descriptor}");
        }
        // A 1x1 DDS: uncompressed with and without an alpha mask, then compressed with alpha in its blocks.
        let dds = |flags: u32, fourcc: &[u8; 4], bits: u32, alpha: u32| {
            let mut words = vec![124, 0x100f, 1, 1, 4, 0, 0];
            words.extend([0; 11]);
            words.extend([32, flags, u32::from_le_bytes(*fourcc), bits, 0xff0000, 0xff00, 0xff, alpha, 0x1000, 0, 0, 0, 0]);
            let mut file = b"DDS ".to_vec();
            file.extend(words.iter().flat_map(|w: &u32| w.to_le_bytes()));
            file.extend([0u8; 16]);
            file
        };
        assert!(file_has_alpha(&dds(0x41, &[0; 4], 32, 0xff00_0000), TextureFormat::Dds));
        assert!(!file_has_alpha(&dds(0x40, &[0; 4], 32, 0), TextureFormat::Dds), "32 bits without an alpha mask");
        assert!(!file_has_alpha(&dds(0x40, &[0; 4], 24, 0), TextureFormat::Dds));
        assert!(file_has_alpha(&dds(0x41, &[0; 4], 16, 0xf000), TextureFormat::Dds), "16 bits with an alpha mask count as 32 do");
        assert!(!file_has_alpha(&dds(0x2, &[0; 4], 8, 0xff), TextureFormat::Dds), "alpha alone, no colour");
        for fourcc in [b"DXT1", b"DXT3", b"DXT5"] {
            assert!(!file_has_alpha(&dds(0x4, fourcc, 0, 0), TextureFormat::Dds), "block-compressed files never count");
        }
        let png = |colour_type: u8| {
            let mut file = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08".to_vec();
            file.push(colour_type);
            file
        };
        assert!(file_has_alpha(&png(6), TextureFormat::Png) && file_has_alpha(&png(4), TextureFormat::Png));
        assert!(!file_has_alpha(&png(2), TextureFormat::Png));
        assert!(!file_has_alpha(&png(6), TextureFormat::Ktx2));
        assert!(!file_has_alpha(b"", TextureFormat::Tga) && !file_has_alpha(b"", TextureFormat::Dds));
    }

    #[test]
    fn layer_beats_format_and_format_ranks_within_layer() {
        let root = std::env::temp_dir().join(format!("sta_assets_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let w = |p: &str| {
            let p = root.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        };
        w("Data/Textures/RGB/a.tga");
        w("Data/Textures/a.dds");
        w("Data/Textures/RGB/b.tga");
        w("Data/Mods/M/info.ini");
        w("Data/Mods/M/Textures/RGB/b.tga");
        w("Data/sod/ship.sod");
        w("Data/Mods/M/sod/ship.glb");
        // Nested library/data files are not selectable by the bare-name model
        // resolver. A nested duplicate must still leave the root model listed.
        w("Data/Mods/M/sod/chunks/library.m3d");
        w("Data/Mods/M/sod/nested/unreachable.sod");
        w("Data/Mods/M/sod/chunks/ship.m3d");
        let vfs = Vfs::mount_install(&root, Some("M")).unwrap();
        assert_eq!(find_texture(&vfs, "A").unwrap(), ("textures/a.dds".into(), TextureFormat::Dds));
        let (p, f) = find_texture(&vfs, "b.tga").unwrap();
        assert_eq!(f, TextureFormat::Tga);
        assert!(matches!(vfs.resolve(&p), Some((0, _))), "mod layer wins");
        assert_eq!(find_model(&vfs, "ship").unwrap().1, ModelFormat::Glb);
        assert_eq!(list_models(&vfs), ["ship"]);
    }

    /// With STA64_TEST_INSTALL (+ optional STA64_TEST_MOD): parse every SOD and
    /// resolve every texture it names.
    #[test]
    fn real_install_if_available() {
        let Ok(root) = std::env::var("STA64_TEST_INSTALL") else {
            return;
        };
        let m = std::env::var("STA64_TEST_MOD").ok();
        let vfs = Vfs::mount_install(Path::new(&root), m.as_deref()).unwrap();
        let (mut ok, mut failed, mut tex_ok) = (0, Vec::new(), 0);
        let mut missing = std::collections::BTreeSet::new();
        let mut by_format: std::collections::BTreeMap<String, usize> = Default::default();
        for name in list_models(&vfs) {
            let Some((path, fmt)) = find_model(&vfs, &name) else { continue };
            match load_model(&vfs, &path, fmt) {
                Ok(model) => {
                    ok += 1;
                    *by_format.entry(format!("{fmt:?}")).or_default() += 1;
                    for n in &model.nodes {
                        if let Some(mesh) = n.mesh() {
                            for g in &mesh.groups {
                                let m = &g.maps;
                                for t in [&m.diffuse, &m.height, &m.bump, &m.specular, &m.glow, &m.detail].into_iter().flatten() {
                                    if find_texture(&vfs, t).is_some() {
                                        tex_ok += 1;
                                    } else {
                                        missing.insert(t.to_ascii_lowercase());
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) => failed.push(e.to_string()),
            }
        }
        eprintln!("models by format: {by_format:?}");
        eprintln!(
            "models: {ok} loaded, {} failed; texture refs: {tex_ok} resolved, {} distinct missing",
            failed.len(),
            missing.len()
        );
        for f in &failed {
            eprintln!("  fail {f}");
        }
        for t in missing.iter().take(10) {
            eprintln!("  missing {t}");
        }
        assert!(ok > 0);

        let mut dds_ok = 0;
        let mut dds_fail = Vec::new();
        for p in vfs.list("textures").into_iter().filter(|p| p.ends_with(".dds")) {
            match decode_rgba(&vfs, &p, TextureFormat::Dds) {
                Ok(img) => {
                    assert_eq!(img.pixels.len(), (img.width * img.height * 4) as usize);
                    dds_ok += 1;
                }
                Err(e) => dds_fail.push(e.to_string()),
            }
        }
        if let Some(Ok(b)) = vfs.read("RTS_CFG.h") {
            let c = cfg_h::CfgH::parse(&String::from_utf8_lossy(&b));
            eprintln!("RTS_CFG.h: {} values, SCROLL_BORDER_WIDTH = {:?}", c.len(), c.i64("SCROLL_BORDER_WIDTH"));
        }
        let t = load_sprite_table(&vfs);
        eprintln!(
            "SPR: {} sprites, {} sprite nodes, {} animations, {} emitters, {} missing includes, {} warnings",
            t.sprites.len(),
            t.sprite_nodes.len(),
            t.animations.len(),
            t.emitters.len(),
            t.missing_includes.len(),
            t.warnings.len()
        );
        eprintln!("DDS: {dds_ok} decoded, {} failed", dds_fail.len());
        for f in dds_fail.iter().take(10) {
            eprintln!("  fail {f}");
        }
    }
}
