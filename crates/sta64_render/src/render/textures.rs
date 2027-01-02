//! Texture loading through the VFS.
//!
//! - TGA: decoded on the CPU, with hand-authored `_1.._n` mip levels where present
//!   and box-filtered levels below them.
//! - DDS: block-compressed files go to the GPU as they are (with their own mips)
//!   when it supports BC; uncompressed files, and every DDS on GPUs without BC,
//!   are decoded on the CPU. Smaller levels a file lacks: `distance`.
//! - A picture larger than the graphics card takes: `distance`.
//! - KTX2 / PNG: Bevy's decoders.
//! - Height maps (SOD 1.93 bump path) become tangent-space normal maps, level file by level file.

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageAddressMode, ImageSampler, ImageSamplerDescriptor, ImageType};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};
use sta_assets::spr_anim::{SpriteBlend, TexelAlpha};
use sta_assets::{Rgba, TextureFormat as Fmt};
use std::collections::HashMap;

mod distance;
#[cfg(test)]
pub(crate) use distance::tests::dds_file;
#[cfg(test)]
mod distance_gpu;
mod pbr;
pub mod rules;
pub(crate) use distance::note_card_limit;
pub(crate) use pbr::TextureUse;

/// Decoded textures by key; `None` caches a miss.
#[derive(Resource, Default)]
pub struct TextureCache {
    pub map: HashMap<String, Option<Handle<Image>>>,
    /// Per texture name in lower case: its file has an alpha channel ([`Loader::file_alpha`]).
    pub alpha: HashMap<String, bool>,
    /// The mount's bump, specular and emissive map declarations and which `ART_CFG.h` copies they came from (RND-38).
    pub map_config: Option<(String, crate::render::mapped::MapSuffixes)>,
    /// The faction suffixes the mount's races declare, with the layer names they were read for.
    pub race_suffixes: Option<(String, Vec<String>)>,
    /// The `@skip` colours of the mount's sprite tables and the game's rule for them, with the layer names they were
    /// read for ([`mount_key`]).
    pub skip_keys: Option<(String, rules::SkipKeys)>,
    /// The mounted game, by mount.
    pub profile: Option<(String, sta_content::Profile)>,
    /// What [`Loader::clamp_sky`] loads: the same keys as in `map`, other samplers.
    clamped: HashMap<String, Option<Handle<Image>>>,
    clamping: bool,
}

/// What names a mount: a cache entry read for another one is read again.
pub(crate) fn mount_key(vfs: &sta_vfs::Vfs) -> String {
    vfs.layers().iter().map(|l| l.name()).collect::<Vec<_>>().join("|")
}

pub fn repeat_sampler() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    })
}

/// `sampler` with the picture's edge texels drawn on beyond its edges.
pub(crate) fn clamp_edges(sampler: &mut ImageSampler) {
    let sampler = sampler.get_or_init_descriptor();
    sampler.address_mode_u = ImageAddressMode::ClampToEdge;
    sampler.address_mode_v = ImageAddressMode::ClampToEdge;
}

pub struct Loader<'a> {
    pub vfs: &'a sta_vfs::Vfs,
    pub cache: &'a mut TextureCache,
    pub images: &'a mut Assets<Image>,
    pub formats: CompressedImageFormats,
}

impl Loader<'_> {
    /// A strictly DDS/TGA faction variant; a miss never aliases the base asset.
    pub fn faction_colour(&mut self, name: &str, suffix: &str) -> Option<Handle<Image>> {
        let key = format!("f:{name}:{suffix}").to_ascii_lowercase();
        if let Some(h) = self.cache.map.get(&key) { return h.clone(); }
        let handle = crate::render::appearance::factions::find_faction_texture(self.vfs, name, suffix)
            .and_then(|(path, fmt)| self.decode_colour(&path, fmt).ok())
            .and_then(|image| self.keep(image));
        self.cache.map.insert(key, handle.clone());
        handle
    }

    pub fn faction_roughness(&mut self, name: &str, suffix: &str) -> Option<Handle<Image>> {
        let key = format!("fs:{name}:{suffix}").to_ascii_lowercase();
        if let Some(h) = self.cache.map.get(&key) { return h.clone(); }
        let handle = crate::render::appearance::factions::find_faction_texture(self.vfs, name, suffix)
            .and_then(|(path, fmt)| sta_assets::decode_rgba(self.vfs, &path, fmt).ok())
            .and_then(|pixels| self.keep(upload(&sta_assets::pixels::generate_mips(&sta_assets::pixels::roughness_from_specular(&pixels)), false)));
        self.cache.map.insert(key, handle.clone());
        handle
    }

    /// CPU decode permits a colour key on packed as well as loose logo art.
    pub fn decal_colour(&mut self, name: &str, colour_key: Option<[u8; 3]>) -> Option<Handle<Image>> {
        let key = format!("decal:{name}:{colour_key:?}").to_ascii_lowercase();
        if let Some(h) = self.cache.map.get(&key) { return h.clone(); }
        let pixels = decal_pixels(self.vfs, name).map(|mut p| {
            if let Some(key) = colour_key {
                for px in p.pixels.chunks_exact_mut(4) { if px[..3] == key { px[3] = 0; } }
            }
            p
        });
        let handle = pixels.and_then(|p| self.keep(upload(&sta_assets::pixels::generate_mips(&p), true)));
        self.cache.map.insert(key, handle.clone());
        handle
    }

    /// A colour texture, optionally its Borg `_b` variant.
    pub fn colour(&mut self, name: &str, borg: bool) -> Option<Handle<Image>> {
        let key = format!("c:{}:{}", borg as u8, name.to_ascii_lowercase());
        if let Some(h) = self.cache.map.get(&key) {
            return h.clone();
        }
        let img = sta_assets::find_texture_variant(self.vfs, name, borg).and_then(|(path, fmt)| {
            self.decode_colour_file(&path, fmt)
                .map_err(|e| warn!("{path}: {e}"))
                .ok()
        });
        if !borg {
            self.cache.alpha.insert(name.to_ascii_lowercase(), img.as_ref().is_some_and(|(_, alpha)| *alpha));
        }
        let handle = img.and_then(|(i, _)| self.keep(i));
        self.cache.map.insert(key, handle.clone());
        handle
    }

    /// Whether the file of the texture `name` has an alpha channel (`sta_assets::file_has_alpha`): a fact of its
    /// header, not of the picture decoded from it. Always asked of the texture itself, never of its Borg variant: the
    /// engine decides a `default` group's cut-out when it reads the model, before any variant is put on.
    pub fn file_alpha(&mut self, name: &str) -> bool {
        let key = name.to_ascii_lowercase();
        if let Some(alpha) = self.cache.alpha.get(&key) {
            return *alpha;
        }
        let alpha = sta_assets::find_texture(self.vfs, name)
            .and_then(|(path, fmt)| sta_assets::read(self.vfs, &path).ok().map(|data| sta_assets::file_has_alpha(&data, fmt)))
            .unwrap_or(false);
        self.cache.alpha.insert(key, alpha);
        alpha
    }

    /// The picture of a sprite drawn with `blend`. Where the blend changes the alpha ([`SpriteBlend::texel_alpha`]) the
    /// picture is a copy with it changed in every texel; a picture that holds it already, or whose format cannot be
    /// changed (block-compressed KTX2), is the shared [`Self::colour`] texture.
    /// A picture its sprite table puts under `@skip` is a copy without the texels of that colour, where the game's
    /// loader takes the colour ([`rules::WorldSkip`]).
    pub fn sprite(&mut self, name: &str, blend: SpriteBlend) -> Option<Handle<Image>> {
        let texel = if blend == SpriteBlend::Default && !rules::default_is_solid(self.profile()) { TexelAlpha::Kept } else { blend.texel_alpha() };
        if let Some(keyed) = self.keyed_sprite(name, blend, texel) {
            return keyed;
        }
        if texel == TexelAlpha::Kept {
            return self.colour(name, false);
        }
        let key = format!("a:{texel:?}:{}", name.to_ascii_lowercase());
        if let Some(h) = self.cache.map.get(&key) {
            return h.clone();
        }
        let copy = sta_assets::find_texture_variant(self.vfs, name, false).and_then(|(path, fmt)| self.decode_with_alpha(&path, fmt, texel));
        let handle = match copy {
            Some(image) => self.keep(image),
            None => self.colour(name, false),
        };
        self.cache.map.insert(key, handle.clone());
        handle
    }

    /// How a material draws such a sprite: under a solid `default` nothing of its picture is left out, except where its
    /// keyed texels stay open.
    pub fn sprite_alpha(&mut self, blend: SpriteBlend) -> AlphaMode {
        if blend == SpriteBlend::Default && rules::default_is_solid(self.profile()) && !self.skip_keys().rule.default_keeps_the_hole() {
            AlphaMode::Opaque
        } else {
            crate::render::sprites::alpha_mode(blend)
        }
    }

    /// Starts (`true`) or ends the loading of a sky model: where the game clamps its pictures at their edges
    /// ([`rules::sky_model_is_clamped`]) they are textures of their own, so a hull that uses one still repeats it.
    pub fn clamp_sky(&mut self, on: bool) {
        let on = on && rules::sky_model_is_clamped(self.profile());
        if self.cache.clamping != on {
            self.cache.clamping = on;
            let cache = &mut *self.cache;
            std::mem::swap(&mut cache.map, &mut cache.clamped);
        }
    }

    /// The mounted game, asked once per mount.
    fn profile(&mut self) -> sta_content::Profile {
        let key = mount_key(self.vfs);
        if self.cache.profile.as_ref().is_none_or(|(k, _)| *k != key) {
            self.cache.profile = Some((key, sta_content::Profile::detect(self.vfs)));
        }
        self.cache.profile.as_ref().expect("just set").1
    }

    /// The sprite tables' `@skip` colours and the game's rule for them, read once per mount.
    fn skip_keys(&mut self) -> &rules::SkipKeys {
        let key = mount_key(self.vfs);
        if self.cache.skip_keys.as_ref().is_none_or(|(k, _)| *k != key) {
            let rule = rules::WorldSkip::of(self.profile());
            let keys = match rule {
                rules::WorldSkip::Never => rules::SkipKeys::default(),
                rules::WorldSkip::Dds | rules::WorldSkip::Every => rules::SkipKeys::of(rule, &sta_assets::load_sprite_table(self.vfs)),
            };
            self.cache.skip_keys = Some((key, keys));
        }
        &self.cache.skip_keys.as_ref().expect("just set").1
    }

    /// The picture of a sprite under `@skip`, drawn with `blend`: the texels of the colour clear and black, then the
    /// alpha changed as [`Self::sprite`] has it; under `default` the cleared texels stay clear where
    /// [`rules::WorldSkip::default_keeps_the_hole`] says so. The outer `None`: no colour applies to this picture.
    fn keyed_sprite(&mut self, name: &str, blend: SpriteBlend, texel: TexelAlpha) -> Option<Option<Handle<Image>>> {
        // Most pictures stand under no colour: no file is looked for.
        if !self.skip_keys().names(name) {
            return None;
        }
        let key = format!("k:{blend:?}:{}", name.to_ascii_lowercase());
        // A picture that could not be keyed is remembered too, so its file is read and reported once.
        let miss = format!("kx:{}", name.to_ascii_lowercase());
        if let Some(h) = self.cache.map.get(&key) {
            return Some(h.clone());
        }
        if self.cache.map.contains_key(&miss) {
            return None;
        }
        let found = sta_assets::find_texture_variant(self.vfs, name, false);
        let keys = self.skip_keys();
        let Some(((path, fmt), colour)) = found.and_then(|(path, fmt)| Some(((path, fmt), keys.colour(name, fmt == Fmt::Dds)?))) else {
            self.cache.map.insert(miss, None);
            return None;
        };
        let rule = keys.rule;
        let image = sta_assets::decode_rgba(self.vfs, &path, fmt)
            .map_err(|e| warn!("{path}: a sprite under @skip is drawn with that colour: {e}"))
            .ok()
            .map(|mut pixels| {
                let keep_hole = blend == SpriteBlend::Default && rule.default_keeps_the_hole();
                let keyed = |px: &[u8]| keep_hole && px[..3] == colour;
                let holes: Vec<bool> = pixels.pixels.chunks_exact(4).map(keyed).collect();
                rule.clear(&mut pixels.pixels, colour);
                for (px, hole) in pixels.pixels.chunks_exact_mut(4).zip(holes) {
                    px[3] = if hole { 0 } else { texel.of(px[3]) };
                }
                upload(&sta_assets::pixels::generate_mips(&pixels), true)
            });
        let Some(image) = image else {
            // A file the CPU cannot decode (KTX2, PNG): the picture as it is.
            self.cache.map.insert(miss, None);
            return None;
        };
        let handle = self.keep(image);
        self.cache.map.insert(key, handle.clone());
        Some(handle)
    }

    /// The texture with its alpha changed in every texel of every level; `None` when the shared texture serves as well.
    fn decode_with_alpha(&self, path: &str, fmt: Fmt, alpha: TexelAlpha) -> Option<Image> {
        // A file that cannot be read is reported by `colour`, which the caller falls back to.
        let data = sta_assets::read(self.vfs, path).ok()?;
        if fmt == Fmt::Dds && self.goes_up_as_bc1(&data) {
            // Known before its levels are made: BC1 holds 255 as it is ([`set_alpha`]), any other wants texels.
            return if alpha == TexelAlpha::Full { None } else { self.bc1_with_alpha(path, &data, alpha) };
        }
        let mut image = self.decode_colour_data(path, fmt, &data).ok()?;
        match set_alpha(&mut image, alpha) {
            AlphaSet::Changed => Some(image),
            AlphaSet::Held => None,
            AlphaSet::Unsupported => {
                let mut pixels = sta_assets::decode_rgba(self.vfs, path, fmt)
                    .map_err(|e| warn!("{path}: a sprite whose blend changes its picture's alpha is drawn with the picture's own: {e}"))
                    .ok()?;
                pixels.pixels.chunks_exact_mut(4).for_each(|px| px[3] = alpha.of(px[3]));
                Some(upload(&sta_assets::pixels::generate_mips(&pixels), true))
            }
        }
    }

    /// A colour texture that shows once across a flat picture's tile: its edge pixels do not blend
    /// with the opposite edge, as a hull texture's do, so tiles set side by side show no line.
    pub fn picture_tile(&mut self, name: &str) -> Option<Handle<Image>> {
        let key = format!("p:{}", name.to_ascii_lowercase());
        if let Some(h) = self.cache.map.get(&key) {
            return h.clone();
        }
        let img = sta_assets::find_texture(self.vfs, name).and_then(|(path, fmt)| self.decode_colour(&path, fmt).map_err(|e| warn!("{path}: {e}")).ok());
        let handle = img.and_then(|mut i| {
            i.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear()); // clamps to the edge
            self.keep(i)
        });
        self.cache.map.insert(key, handle.clone());
        handle
    }

    /// The normal map of the bump texture `name`: a DDS is one, any other file is a height map
    /// ([`Self::height_image`]).
    pub fn normal_from_height(&mut self, name: &str) -> Option<Handle<Image>> {
        self.height_image(format!("n:{}", name.to_ascii_lowercase()), |vfs| sta_assets::find_texture(vfs, name))
    }

    /// As for an explicit SOD height map, but only native formats qualify for
    /// suffix discovery. Keep misses separate from explicit lookups.
    pub(super) fn derived_height(&mut self, name: &str) -> Option<Handle<Image>> {
        self.height_image(format!("m:h:{}", name.to_ascii_lowercase()), |vfs| sta_assets::find_legacy_texture(vfs, name))
    }

    /// The file type decides what a SOD bump texture holds, never its content: a DDS is a ready normal map
    /// in Direct3D's convention (red towards +u, green towards +v, down the picture), so a grey one is not a
    /// height map; a TGA is a height map. DDS measured on the Roots engine, TGA on it and on Armada II; the Fleet
    /// Operations hooks load a DDS the same way (read from the executables, static). The Armada games read no
    /// DDS of their own. The smaller levels of a TGA height map are its own level files, each converted on its own
    /// (Armada II family: read from the executable, static); whether more are made below the last of them is
    /// [`sta_assets::tga_levels_completed`].
    fn height_image(&mut self, key: String, find: impl FnOnce(&sta_vfs::Vfs) -> Option<(String, sta_assets::TextureFormat)>) -> Option<Handle<Image>> {
        if let Some(h) = self.cache.map.get(&key) {
            return h.clone();
        }
        let img = find(self.vfs).and_then(|(path, fmt)| {
            if fmt == Fmt::Dds {
                return self.dds_normal_map(&path);
            }
            let px = sta_assets::decode_rgba(self.vfs, &path, fmt).map_err(|e| warn!("{e}")).ok()?;
            let heights = if fmt == Fmt::Tga { sta_assets::tga_authored_levels(self.vfs, &path, px) } else { vec![px] };
            let mut normals: Vec<_> = heights.iter().map(sta_assets::pixels::height_to_normal).collect();
            if sta_assets::tga_levels_completed(self.vfs, normals.len()) {
                normals = sta_assets::pixels::complete_normal_mips(normals);
            }
            Some(upload(&normals, false))
        });
        let handle = img.and_then(|i| self.keep(i));
        self.cache.map.insert(key, handle.clone());
        handle
    }

    /// The second picture of an assimilated craft's bumped mesh where the game takes it for a height map: the normal map
    /// made from a TGA, as a picture. Any other file, and with `suffixed` a name without a picture of its own, is the
    /// picture as painted.
    pub(crate) fn second_as_heights(&mut self, name: &str, suffixed: bool) -> Option<Handle<Image>> {
        let (path, fmt) = sta_assets::find_texture_variant(self.vfs, name, suffixed)?;
        let first = suffixed && sta_assets::find_texture_variant(self.vfs, name, false).is_some_and(|(plain, _)| plain == path);
        if first || fmt != Fmt::Tga {
            return self.colour(name, suffixed);
        }
        let key = format!("hp:{path}");
        if let Some(h) = self.cache.map.get(&key) {
            return h.clone();
        }
        let image = sta_assets::decode_rgba(self.vfs, &path, fmt).map_err(|e| warn!("{e}")).ok().map(|px| {
            upload(&sta_assets::pixels::generate_mips(&sta_assets::pixels::height_to_normal(&px)), true)
        });
        let handle = image.and_then(|image| self.keep(image));
        self.cache.map.insert(key, handle.clone());
        handle
    }

    /// An M3D bump texture as a normal map: used directly when it already is one
    /// (green flipped from Direct3D's convention), else treated as a height map. The format comes from a
    /// Direct3D game, hence green towards +v; inferred, not measured. Red towards +u holds in either convention.
    pub fn normal_from_bump(&mut self, name: &str) -> Option<Handle<Image>> {
        let key = format!("b:{}", name.to_ascii_lowercase());
        if let Some(h) = self.cache.map.get(&key) {
            return h.clone();
        }
        let img = self.decode_rgba(name).map(|mut px| {
            let normal = if sta_assets::pixels::looks_like_normal_map(&px) {
                sta_assets::pixels::convert_direct3d_normal_map(&mut px);
                px
            } else {
                sta_assets::pixels::height_to_normal(&px)
            };
            upload(&sta_assets::pixels::generate_normal_mips(&normal), false)
        });
        let handle = img.and_then(|i| self.keep(i));
        self.cache.map.insert(key, handle.clone());
        handle
    }

    /// A metallic-roughness texture derived from a specular map.
    pub fn roughness_from_specular(&mut self, name: &str) -> Option<Handle<Image>> {
        let key = format!("s:{}", name.to_ascii_lowercase());
        if let Some(h) = self.cache.map.get(&key) {
            return h.clone();
        }
        let img = self
            .decode_rgba(name)
            .map(|px| upload(&sta_assets::pixels::generate_mips(&sta_assets::pixels::roughness_from_specular(&px)), false));
        let handle = img.and_then(|i| self.keep(i));
        self.cache.map.insert(key, handle.clone());
        handle
    }

    fn decode_rgba(&self, name: &str) -> Option<Rgba> {
        let (path, fmt) = sta_assets::find_texture(self.vfs, name)?;
        sta_assets::decode_rgba(self.vfs, &path, fmt).map_err(|e| warn!("{e}")).ok()
    }

    fn decode_colour(&self, path: &str, fmt: Fmt) -> Result<Image, String> {
        self.decode_colour_file(path, fmt).map(|(image, _)| image)
    }

    /// The texture, and whether its file has an alpha channel (`sta_assets::file_has_alpha`).
    fn decode_colour_file(&self, path: &str, fmt: Fmt) -> Result<(Image, bool), String> {
        let data = sta_assets::read(self.vfs, path).map_err(|e| e.to_string())?;
        let alpha = sta_assets::file_has_alpha(&data, fmt);
        self.decode_colour_data(path, fmt, &data).map(|image| (image, alpha))
    }

    fn decode_colour_data(&self, path: &str, fmt: Fmt, data: &[u8]) -> Result<Image, String> {
        let gpu = |ext: &str| {
            Image::from_buffer(data, ImageType::Extension(ext), self.formats, true, repeat_sampler(), RenderAssetUsages::RENDER_WORLD)
                .map_err(|e| e.to_string())
        };
        match fmt {
            Fmt::Tga => {
                let base = sta_assets::decode_tga(path, data).map_err(|e| e.to_string())?;
                Ok(upload(&sta_assets::tga_mip_chain(self.vfs, path, base), true))
            }
            Fmt::Dds => self.dds_image(data, true),
            Fmt::Ktx2 => gpu("ktx2"),
            Fmt::Png => gpu("png"),
        }
    }
}

/// What [`set_alpha`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlphaSet {
    Changed,
    /// Every texel held that alpha already.
    Held,
    /// The format's alpha cannot be written in place; the image is as it was.
    Unsupported,
}

/// Change the alpha of every texel of every level of `image`, the colours unchanged.
pub fn set_alpha(image: &mut Image, alpha: TexelAlpha) -> AlphaSet {
    let format = image.texture_descriptor.format;
    let Some(data) = image.data.as_mut() else { return AlphaSet::Unsupported };
    match format {
        TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm | TextureFormat::Bgra8UnormSrgb | TextureFormat::Bgra8Unorm => {
            if data.chunks_exact(4).all(|px| px[3] == alpha.of(px[3])) {
                return AlphaSet::Held;
            }
            data.chunks_exact_mut(4).for_each(|px| px[3] = alpha.of(px[3]));
            AlphaSet::Changed
        }
        // A block with alpha is eight bytes of alpha, then the colours. Both formats store the colours alike, so the
        // block becomes one of BC3: two end points of full alpha, every texel at the first.
        TextureFormat::Bc2RgbaUnormSrgb | TextureFormat::Bc3RgbaUnormSrgb | TextureFormat::Bc2RgbaUnorm | TextureFormat::Bc3RgbaUnorm if alpha == TexelAlpha::Full => {
            data.chunks_exact_mut(16).for_each(|block| block[..8].copy_from_slice(&[255, 255, 0, 0, 0, 0, 0, 0]));
            image.texture_descriptor.format = if format.is_srgb() { TextureFormat::Bc3RgbaUnormSrgb } else { TextureFormat::Bc3RgbaUnorm };
            AlphaSet::Changed
        }
        // A texel is opaque, or clear and black: it adds what an opaque one of its colour adds.
        TextureFormat::Bc1RgbaUnormSrgb | TextureFormat::Bc1RgbaUnorm if alpha == TexelAlpha::Full => AlphaSet::Held,
        _ => AlphaSet::Unsupported,
    }
}

fn decal_pixels(vfs: &sta_vfs::Vfs, name: &str) -> Option<Rgba> {
    if let Some((path, fmt)) = sta_assets::find_texture(vfs, name) {
        if let Ok(px) = sta_assets::decode_rgba(vfs, &path, fmt) { return Some(px); }
        if let Some(Ok(data)) = vfs.read(&path)
            && let Ok(img) = image::load_from_memory(&data) {
            let rgba = img.to_rgba8();
            return Some(Rgba { width: rgba.width(), height: rgba.height(), pixels: rgba.into_raw(), has_alpha: true });
        }
    }
    // BMP is intentionally not in the hull texture resolver, but is a legacy
    // registry-art format supported by the common asset decoder.
    let name = name.replace('\\', "/");
    let bmp = if name.to_ascii_lowercase().ends_with(".bmp") { name } else { format!("{name}.bmp") };
    [format!("textures/{bmp}"), format!("textures/rgb/{bmp}")].iter()
        .find_map(|path| sta_assets::bmp::load(vfs, path).ok())
}

/// Upload a full mip chain (level 0 first) as RGBA8.
pub fn upload(levels: &[Rgba], srgb: bool) -> Image {
    let base = &levels[0];
    let format = if srgb { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm };
    let mut img = Image::new(
        Extent3d {
            width: base.width,
            height: base.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        base.pixels.clone(),
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    if levels.len() > 1 {
        let mut all = Vec::with_capacity(base.pixels.len() * 4 / 3 + 4);
        for l in levels {
            all.extend_from_slice(&l.pixels);
        }
        img.data = Some(all);
        img.texture_descriptor.mip_level_count = levels.len() as u32;
    }
    img.sampler = repeat_sampler();
    img
}

/// Six independent subsystem planes, in `mapped::EMISSIVE_WORDS` order.
pub(super) fn upload_emissive(channels: &[Option<Rgba>; 6]) -> Option<Image> {
    let first = channels.iter().flatten().next()?;
    if first.width == 0 || first.height == 0 { return None; }
    let (width, height) = (first.width, first.height);
    let mut data = Vec::new();
    let mut levels = 0;
    for channel in channels {
        let pixels = channel.as_ref().map(|source| {
            let mut out = vec![0; (width * height * 4) as usize];
            if source.width > 0 && source.height > 0 && source.pixels.len() >= (source.width * source.height * 4) as usize {
                for y in 0..height {
                    for x in 0..width {
                        let sx = x as u64 * source.width as u64 / width as u64;
                        let sy = y as u64 * source.height as u64 / height as u64;
                        let src = ((sy * source.width as u64 + sx) * 4) as usize;
                        let dst = ((y * width + x) * 4) as usize;
                        out[dst..dst + 3].copy_from_slice(&source.pixels[src..src + 3]);
                    }
                }
            }
            out
        }).unwrap_or_else(|| vec![0; (width * height * 4) as usize]);
        let base = Rgba { width, height, pixels, has_alpha: false };
        let mips = sta_assets::pixels::generate_mips(&base);
        levels = mips.len() as u32;
        for mip in mips { data.extend_from_slice(&mip.pixels); }
    }
    let mut img = Image::new(
        Extent3d { width, height, depth_or_array_layers: 6 },
        TextureDimension::D2,
        vec![0; (width * height * 4 * 6) as usize],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.data = Some(data);
    img.texture_descriptor.mip_level_count = levels;
    img.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    img.sampler = repeat_sampler();
    Some(img)
}

/// System parameter bundle for loading textures from any system.
#[derive(bevy::ecs::system::SystemParam)]
pub struct LoaderParams<'w> {
    vfs: Res<'w, crate::shared::mounted::Mounted>,
    cache: ResMut<'w, TextureCache>,
    images: ResMut<'w, Assets<Image>>,
    device: Option<Res<'w, bevy::render::renderer::RenderDevice>>,
}

impl LoaderParams<'_> {
    pub fn loader(&mut self) -> Loader<'_> {
        let formats = self
            .device
            .as_ref()
            .map(|d| CompressedImageFormats::from_features(d.features()))
            .unwrap_or(CompressedImageFormats::BC);
        Loader {
            vfs: &self.vfs.0,
            cache: &mut self.cache,
            images: &mut self.images,
            formats,
        }
    }
}

#[cfg(test)]
mod emissive_tests {
    use super::*;

    #[test]
    fn six_layers_have_independent_mips_and_black_absent_planes() {
        let channels = [
            Some(Rgba { width: 2, height: 2, pixels: [100, 0, 0, 255].repeat(4), has_alpha: true }),
            Some(Rgba { width: 1, height: 1, pixels: vec![0, 80, 0, 255], has_alpha: true }),
            None, None, None, None,
        ];
        let image = upload_emissive(&channels).unwrap();
        assert_eq!(image.texture_descriptor.size.depth_or_array_layers, 6);
        assert_eq!(image.texture_descriptor.mip_level_count, 2);
        assert_eq!(image.texture_view_descriptor.as_ref().unwrap().dimension, Some(TextureViewDimension::D2Array));
        let data = image.data.as_ref().unwrap();
        assert_eq!(data.len(), 6 * (2 * 2 * 4 + 4));
        assert_eq!(&data[0..4], &[100, 0, 0, 0]);
        assert_eq!(&data[16..20], &[100, 0, 0, 0]);
        assert_eq!(&data[20..24], &[0, 80, 0, 0]);
        assert_eq!(&data[40..44], &[0, 0, 0, 0]);
    }
}

#[cfg(test)]
mod sprite_picture_tests {
    use super::*;

    fn image(format: TextureFormat, side: u32, data: Vec<u8>) -> Image {
        Image::new(Extent3d { width: side, height: side, depth_or_array_layers: 1 }, TextureDimension::D2, data, format, RenderAssetUsages::RENDER_WORLD)
    }

    #[test]
    fn a_changed_alpha_keeps_the_pictures_colours() {
        let mut plain = image(TextureFormat::Rgba8UnormSrgb, 1, vec![60, 90, 120, 64]);
        assert_eq!(set_alpha(&mut plain, TexelAlpha::Halved), AlphaSet::Changed);
        assert_eq!(plain.data.as_deref(), Some(&[60, 90, 120, 33][..]));
        assert_eq!(set_alpha(&mut plain, TexelAlpha::Full), AlphaSet::Changed);
        assert_eq!(plain.data.as_deref(), Some(&[60, 90, 120, 255][..]));
        assert_eq!(set_alpha(&mut plain, TexelAlpha::Full), AlphaSet::Held);
        let block: Vec<u8> = (1..=16).collect();
        for format in [TextureFormat::Bc2RgbaUnormSrgb, TextureFormat::Bc3RgbaUnormSrgb] {
            let mut packed = image(format, 4, block.clone());
            assert_eq!((set_alpha(&mut packed, TexelAlpha::Halved), set_alpha(&mut packed, TexelAlpha::Full)), (AlphaSet::Unsupported, AlphaSet::Changed));
            assert_eq!(packed.texture_descriptor.format, TextureFormat::Bc3RgbaUnormSrgb);
            let data = packed.data.unwrap();
            assert_eq!((&data[..8], &data[8..]), (&[255, 255, 0, 0, 0, 0, 0, 0][..], &block[8..]));
        }
        let mut opaque = image(TextureFormat::Bc1RgbaUnormSrgb, 4, vec![7; 8]);
        assert_eq!((set_alpha(&mut opaque, TexelAlpha::Full), set_alpha(&mut opaque, TexelAlpha::Halved)), (AlphaSet::Held, AlphaSet::Unsupported));
        let mut other = image(TextureFormat::Bc7RgbaUnormSrgb, 4, vec![7; 16]);
        assert_eq!(set_alpha(&mut other, TexelAlpha::Full), AlphaSet::Unsupported);
        assert_eq!(other.data.unwrap(), [7; 16]);
    }

    /// Fleet Operations 3 makes a normal map of the second picture of a bumped mesh: a TGA of its own, not a first picture
    /// that stands in for a missing one.
    #[test]
    fn a_second_picture_taken_for_heights_is_the_normal_map_made_from_it() {
        let root = std::env::temp_dir().join(format!("sta64-second-heights-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("Data/textures/rgb");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["hull", "hull_b", "lone"] {
            let mut tga = vec![0u8; 18];
            (tga[2], tga[12], tga[14], tga[16]) = (2, 2, 2, 24);
            tga.extend([90u8, 90, 90].repeat(4));
            std::fs::write(dir.join(format!("{name}.tga")), tga).unwrap();
        }
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
        let (mut cache, mut images) = (TextureCache::default(), Assets::<Image>::default());
        let mut loader = Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE };
        let converted = loader.second_as_heights("hull", true).unwrap();
        assert_eq!(loader.second_as_heights("hull_b", false), Some(converted.clone()));
        let texel = &loader.images.get(&converted).unwrap().data.as_ref().unwrap()[..3];
        assert!(texel[2] > 250 && texel[0].abs_diff(128) < 3 && texel[1].abs_diff(128) < 3, "flat heights point up: {texel:?}");
        assert_eq!(loader.second_as_heights("lone", true), loader.colour("lone", true), "no second picture");
        assert_eq!(loader.second_as_heights("absent", false), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Only a picture whose alpha a blend changes gets a copy, one for each change.
    #[test]
    fn a_sprites_picture_is_shared_unless_its_blend_ignores_an_alpha_it_has() {
        let root = std::env::temp_dir().join(format!("sta64-sprite-picture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("Data/textures/rgb");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, bits, texel) in [("clear", 32u8, &[120u8, 90, 60, 64][..]), ("plain", 24, &[120, 90, 60][..])] {
            let mut tga = vec![0u8; 18];
            (tga[2], tga[12], tga[14], tga[16], tga[17]) = (2, 2, 2, bits, if bits == 32 { 8 } else { 0 });
            tga.extend(texel.repeat(4));
            std::fs::write(dir.join(format!("{name}.tga")), tga).unwrap();
        }
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
        let (mut cache, mut images) = (TextureCache::default(), Assets::<Image>::default());
        let mut loader = Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE };
        loader.cache.profile = Some((mount_key(&vfs), sta_content::Profile::Native));
        let shared = loader.colour("clear", false).unwrap();
        // In STA64's own profile `default` keeps the alpha and is cut by it.
        for blend in [SpriteBlend::Alpha, SpriteBlend::Cut, SpriteBlend::Default] {
            assert_eq!(loader.sprite("Clear", blend), Some(shared.clone()));
        }
        for (blend, alpha) in [(SpriteBlend::Add, 255), (SpriteBlend::Half, 33), (SpriteBlend::Solid, 255)] {
            let copy = loader.sprite("clear", blend).unwrap();
            assert_ne!(copy, shared);
            assert_eq!(loader.sprite("CLEAR", blend), Some(copy.clone()));
            let data = loader.images.get(&copy).unwrap().data.as_ref().unwrap();
            assert_eq!(data.len(), 5 * 4, "both levels");
            assert!(data.chunks_exact(4).all(|px| px == [60, 90, 120, alpha]), "{data:?}");
        }
        assert_eq!(loader.images.get(&shared).unwrap().data.as_ref().unwrap()[3], 64, "the shared picture is as it was");
        assert_eq!(loader.sprite("plain", SpriteBlend::Add), loader.colour("plain", false));
        assert_eq!(loader.sprite("absent", SpriteBlend::Add), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The file says whether a texture has an alpha channel, whatever its texels hold and whether or not the
    /// texture was loaded first; the Borg variant is never the one asked.
    #[test]
    fn the_file_and_not_the_picture_says_whether_a_texture_has_alpha() {
        let root = std::env::temp_dir().join(format!("sta64-file-alpha-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("Data/textures/rgb");
        std::fs::create_dir_all(&dir).unwrap();
        // `full` has an alpha channel that is opaque everywhere; `hull` has none, its Borg variant has one.
        for (name, bits, texel) in [("full", 32u8, &[120u8, 90, 60, 255][..]), ("hull", 24, &[120, 90, 60][..]), ("hull_b", 32, &[1, 2, 3, 0][..])] {
            let mut tga = vec![0u8; 18];
            (tga[2], tga[12], tga[14], tga[16], tga[17]) = (2, 1, 1, bits, if bits == 32 { 8 } else { 0 });
            tga.extend(texel);
            std::fs::write(dir.join(format!("{name}.tga")), tga).unwrap();
        }
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
        for load_first in [false, true] {
            let (mut cache, mut images) = (TextureCache::default(), Assets::<Image>::default());
            let mut loader = Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE };
            if load_first {
                assert!(loader.colour("FULL", false).is_some() && loader.colour("hull", true).is_some() && loader.colour("hull", false).is_some());
            }
            assert!(loader.file_alpha("Full"), "an alpha channel that is opaque everywhere still counts");
            assert!(!loader.file_alpha("hull"), "the Borg variant's channel is not the texture's");
            assert!(!loader.file_alpha("absent"));
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
