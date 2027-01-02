//! Pictures far away and pictures too large: the smaller levels of a DDS, and what does not fit the graphics card.
//! The level chains are built in `sta_assets::dds`, the cutting in `sta_assets::fit`.
use super::*;
use bevy::render::render_resource::TextureDataOrder;
use bevy::render::renderer::RenderDevice;
use sta_assets::dds::{self, DdsKind, PackedLevels};
use sta_assets::fit::{Picture, Texels, fit};
use std::sync::atomic::{AtomicU32, Ordering};

/// The longest side of a texture the graphics card takes. One card draws the whole process; until it is known
/// nothing is cut.
static CARD_LIMIT: AtomicU32 = AtomicU32::new(u32::MAX);

/// Before the first texture loads.
pub(crate) fn note_card_limit(device: Option<Res<RenderDevice>>) {
    if let Some(device) = device {
        CARD_LIMIT.store(device.limits().max_texture_dimension_2d, Ordering::Relaxed);
    }
}

impl Loader<'_> {
    /// Hand a picture to the card: in a size it takes, or not at all, with a warning.
    pub(crate) fn keep(&mut self, mut image: Image) -> Option<Handle<Image>> {
        if self.cache.clamping {
            clamp_edges(&mut image.sampler);
        }
        fit_to_card(image, CARD_LIMIT.load(Ordering::Relaxed)).map_err(|e| warn!("{e}")).ok().map(|image| self.images.add(image))
    }

    /// The picture of a DDS. Which smaller levels it has is the game's rule ([`sta_assets::dds_levels_completed`]).
    pub(crate) fn dds_image(&self, data: &[u8], srgb: bool) -> Result<Image, String> {
        let packed = dds::kind(data).map_err(|e| e.to_string())? != DdsKind::Uncompressed && self.formats.contains(CompressedImageFormats::BC);
        if packed && sta_assets::dds_levels_completed(self.vfs) && let Some(levels) = dds::pack_levels(data).map_err(|e| e.to_string())? {
            return Ok(packed_image(levels, srgb));
        }
        if packed {
            return Image::from_buffer(data, ImageType::Extension("dds"), self.formats, srgb, repeat_sampler(), RenderAssetUsages::RENDER_WORLD)
                .map_err(|e| e.to_string());
        }
        self.dds_texels(data).map(|levels| upload(&levels, srgb)).map_err(|e| e.to_string())
    }

    /// All levels of a DDS, decoded, by the same rule.
    fn dds_texels(&self, data: &[u8]) -> Result<Vec<Rgba>, dds::DdsError> {
        if sta_assets::dds_levels_completed(self.vfs) { dds::complete_levels(data) } else { dds::decode(data).map(|base| sta_assets::pixels::generate_mips(&base)) }
    }

    pub(super) fn goes_up_as_bc1(&self, data: &[u8]) -> bool {
        self.formats.contains(CompressedImageFormats::BC) && dds::kind(data) == Ok(DdsKind::Bc1)
    }

    /// A BC1 file with its alpha changed, which that format cannot hold.
    pub(super) fn bc1_with_alpha(&self, path: &str, data: &[u8], alpha: sta_assets::spr_anim::TexelAlpha) -> Option<Image> {
        let mut levels = self.dds_texels(data).map_err(|e| warn!("{path}: a sprite whose blend changes its picture's alpha is drawn with the picture's own: {e}")).ok()?;
        levels.iter_mut().for_each(|level| level.pixels.chunks_exact_mut(4).for_each(|px| px[3] = alpha.of(px[3])));
        Some(upload(&levels, true))
    }

    /// A DDS that holds a normal map in Direct3D's convention, its levels by the same rule as [`Self::dds_image`].
    pub(super) fn dds_normal_map(&self, path: &str) -> Option<Image> {
        let data = sta_assets::read(self.vfs, path).map_err(|e| warn!("{e}")).ok()?;
        let levels = if sta_assets::dds_levels_completed(self.vfs) { dds::decode_levels(&data) } else { dds::decode(&data).map(|base| vec![base]) };
        let mut levels = levels.map_err(|e| warn!("{path}: {e}")).ok()?;
        levels.iter_mut().for_each(sta_assets::pixels::convert_direct3d_normal_map);
        Some(upload(&sta_assets::pixels::complete_normal_mips(levels), false))
    }
}

fn packed_image(levels: PackedLevels, srgb: bool) -> Image {
    let format = match (levels.kind, srgb) {
        (DdsKind::Bc1, true) => TextureFormat::Bc1RgbaUnormSrgb,
        (DdsKind::Bc1, false) => TextureFormat::Bc1RgbaUnorm,
        (DdsKind::Bc2, true) => TextureFormat::Bc2RgbaUnormSrgb,
        (DdsKind::Bc2, false) => TextureFormat::Bc2RgbaUnorm,
        (DdsKind::Bc3, true) => TextureFormat::Bc3RgbaUnormSrgb,
        (DdsKind::Bc3, false) => TextureFormat::Bc3RgbaUnorm,
        (DdsKind::Uncompressed, _) => unreachable!("packed levels are blocks"),
    };
    let mut image = Image { data: Some(levels.data), sampler: repeat_sampler(), asset_usage: RenderAssetUsages::RENDER_WORLD, ..default() };
    image.texture_descriptor.size = Extent3d { width: levels.width, height: levels.height, depth_or_array_layers: 1 };
    image.texture_descriptor.dimension = TextureDimension::D2;
    image.texture_descriptor.format = format;
    image.texture_descriptor.mip_level_count = levels.levels;
    image
}

/// `image` with no side over `limit`: its largest levels dropped, or halved where it has one only.
fn fit_to_card(mut image: Image, limit: u32) -> Result<Image, String> {
    let size = image.texture_descriptor.size;
    if size.width.max(size.height) <= limit || image.texture_descriptor.dimension != TextureDimension::D2 {
        return Ok(image);
    }
    let refused = || format!("a picture of {} x {} is larger than the graphics card takes ({limit}) and cannot be made smaller", size.width, size.height);
    // A layered KTX2 stores level by level, each with all layers; `Picture` holds layer by layer.
    if size.depth_or_array_layers > 1 && image.data_order != TextureDataOrder::LayerMajor {
        return Err(refused());
    }
    let picture = Picture {
        texels: texels(image.texture_descriptor.format).ok_or_else(refused)?,
        width: size.width,
        height: size.height,
        layers: size.depth_or_array_layers,
        levels: image.texture_descriptor.mip_level_count,
        data: image.data.take().ok_or_else(refused)?,
    };
    let picture = fit(&picture, limit).map_err(|_| refused())?.unwrap_or(picture);
    image.texture_descriptor.size = Extent3d { width: picture.width, height: picture.height, ..size };
    image.texture_descriptor.mip_level_count = picture.levels;
    image.data = Some(picture.data);
    Ok(image)
}

fn texels(format: TextureFormat) -> Option<Texels> {
    Some(match format {
        TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm | TextureFormat::Bgra8UnormSrgb | TextureFormat::Bgra8Unorm => Texels::Rgba8,
        TextureFormat::Bc1RgbaUnormSrgb | TextureFormat::Bc1RgbaUnorm => Texels::Packed(DdsKind::Bc1),
        TextureFormat::Bc2RgbaUnormSrgb | TextureFormat::Bc2RgbaUnorm => Texels::Packed(DdsKind::Bc2),
        TextureFormat::Bc3RgbaUnormSrgb | TextureFormat::Bc3RgbaUnorm => Texels::Packed(DdsKind::Bc3),
        other => {
            let (width, height) = other.block_dimensions();
            Texels::Other { width, height, bytes: other.block_copy_size(None)? }
        }
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sta_vfs::{PictureSearch, Vfs};

    /// A DDS: `code` names a compressed format, without one the texels are 32 bits, blue first.
    pub(crate) fn dds_file(code: Option<&[u8; 4]>, side: u32, levels: u32, data: &[u8]) -> Vec<u8> {
        let mut words = vec![124, 0x2_1007, side, side, 0, 0, levels];
        words.extend([0; 11]);
        words.extend(match code {
            Some(code) => [32, 4, u32::from_le_bytes(*code), 0, 0, 0, 0, 0],
            None => [32, 0x41, 0, 32, 0xff_0000, 0xff00, 0xff, 0xff00_0000],
        });
        words.extend([0x40_1008, 0, 0, 0, 0]);
        let mut out = b"DDS ".to_vec();
        out.extend(words.iter().flat_map(|w: &u32| w.to_le_bytes()));
        out.extend(data);
        out
    }

    /// An install of these pictures, asked as `search` does; removed when dropped.
    pub(in crate::render::textures) struct Pictures(std::path::PathBuf);

    impl Pictures {
        pub(in crate::render::textures) fn new(name: &str, files: &[(&str, Vec<u8>)]) -> Self {
            let root = std::env::temp_dir().join(format!("sta64-distance-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let dir = root.join("Data/textures");
            std::fs::create_dir_all(&dir).unwrap();
            for (file, data) in files {
                std::fs::write(dir.join(file), data).unwrap();
            }
            Self(root)
        }

        pub(in crate::render::textures) fn mount(&self, search: PictureSearch) -> Vfs {
            let mut vfs = Vfs::mount_install(&self.0, None).unwrap();
            vfs.set_picture_search(search);
            vfs
        }
    }

    impl Drop for Pictures {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A 24-bit TGA, `side` texels each way, every row holding these greys.
    pub(in crate::render::textures) fn grey_tga(side: u16, row: &[u8]) -> Vec<u8> {
        let mut file = vec![0u8; 18];
        file[2] = 2;
        file[12..14].copy_from_slice(&side.to_le_bytes());
        file[14..16].copy_from_slice(&side.to_le_bytes());
        file[16] = 24;
        for _ in 0..side {
            file.extend(row.iter().flat_map(|&v| [v; 3]));
        }
        file
    }

    /// A height map's level files are read, each converted on its own: the relief of a level file shows at its
    /// distance, and the last file is the last level in the Armada II family (our own mods get the whole chain). Without level files the levels come from the
    /// base. Invented pictures: a flat base and a ridged level file.
    #[test]
    fn a_height_map_reads_its_own_level_files() {
        let flat = grey_tga(8, &[100; 8]);
        let ridged = grey_tga(4, &[0, 85, 170, 85]);
        let with = Pictures::new("bump-levels", &[("hull_h.tga", flat.clone()), ("hull_h_1.tga", ridged)]);
        let without = Pictures::new("bump-base", &[("hull_h.tga", flat)]);
        let level = |image: &Image, from: usize, texels: usize| image.data.as_ref().unwrap()[from * 4..(from + texels) * 4].to_vec();
        let level_flat = |texels: &[u8]| texels.chunks_exact(4).all(|px| px[..3] == [128, 128, 255]);
        for (search, levels) in [(PictureSearch::ArmadaTwo, 2), (PictureSearch::FleetOperations, 2), (PictureSearch::Own, 4)] {
            let image = load(&with.mount(search), |l| l.normal_from_height("hull_h"));
            assert_eq!(image.texture_descriptor.mip_level_count, levels, "{search:?}");
            assert_eq!(image.data.as_ref().unwrap().len(), if levels == 2 { 80 * 4 } else { 85 * 4 }, "{search:?}");
            assert!(level_flat(&level(&image, 0, 64)), "{search:?}: the base is flat");
            let second = level(&image, 64, 16);
            assert!(second[4] < 128 - 20 && second[12] > 128 + 20, "{search:?}: the level file's slopes, {:?}", &second[..16]);
            if levels > 2 {
                assert!(!level_flat(&level(&image, 80, 4)), "{search:?}: made from the level file below it");
            }
            let image = load(&without.mount(search), |l| l.normal_from_height("hull_h"));
            assert!(level_flat(&level(&image, 0, 85)), "{search:?}: no level file, every level from the base");
        }
    }

    /// `get` with a loader over `vfs`, and the picture it gave.
    pub(in crate::render::textures) fn load(vfs: &Vfs, get: impl FnOnce(&mut Loader) -> Option<Handle<Image>>) -> Image {
        let (mut cache, mut images) = (TextureCache::default(), Assets::<Image>::default());
        let handle = get(&mut Loader { vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::BC }).expect("a picture");
        images.remove(&handle).unwrap()
    }

    const OTHERS: [PictureSearch; 3] = [PictureSearch::Own, PictureSearch::ArmadaOne, PictureSearch::ArmadaTwo];

    #[test]
    fn only_the_fleet_operations_family_adds_levels_to_a_compressed_file() {
        let block = [0x1f, 0xf8, 0, 0, 0, 0, 0, 0];
        let pictures = Pictures::new("one-level", &[("hull.dds", dds_file(Some(b"DXT1"), 16, 1, &block.repeat(16)))]);
        let image = load(&pictures.mount(PictureSearch::FleetOperations), |l| l.colour("hull", false));
        assert_eq!((image.texture_descriptor.mip_level_count, image.texture_descriptor.format), (5, TextureFormat::Bc1RgbaUnormSrgb));
        let data = image.data.unwrap();
        assert_eq!(data[..block.len() * 16], block.repeat(16), "the file's own blocks");
        assert_eq!(data.len(), block.len() * (16 + 4 + 1 + 1 + 1));
        // One row of blocks: a made block may spell the same colour in another way.
        let texels = dds::decode_blocks(DdsKind::Bc1, &data, 4 * 23, 4).unwrap();
        assert!(texels.chunks_exact(4).all(|px| px == &texels[..4]), "one colour in every level");
        for search in OTHERS {
            let image = load(&pictures.mount(search), |l| l.colour("hull", false));
            assert_eq!((image.texture_descriptor.mip_level_count, image.data.unwrap()), (1, block.repeat(16)), "{search:?}");
        }
    }

    #[test]
    fn only_the_fleet_operations_family_reads_the_levels_of_an_uncompressed_file() {
        // Blue first. As a normal map the second level leans the other way.
        let data = [[255u8, 128, 200, 255].repeat(4), [255, 200, 128, 255].to_vec()].concat();
        let pictures = Pictures::new("levels", &[("hull.dds", dds_file(None, 2, 2, &data))]);
        let last = |image: Image| image.data.unwrap()[16..].to_vec();
        let vfs = pictures.mount(PictureSearch::FleetOperations);
        assert_eq!(last(load(&vfs, |l| l.colour("hull", false))), [128, 200, 255, 255]);
        assert_eq!(last(load(&vfs, |l| l.normal_from_height("hull")))[..3], [128, 55, 255], "green turned in every level");
        for search in OTHERS {
            assert_eq!(last(load(&pictures.mount(search), |l| l.colour("hull", false))), [200, 128, 255, 255], "{search:?}");
        }
    }

    #[test]
    fn a_sky_model_gets_pictures_of_its_own_held_at_their_edges_in_the_armada_ii_family() {
        use bevy::image::{ImageAddressMode, ImageSampler};
        use sta_content::Profile::*;
        let pictures = Pictures::new("sky-edge", &[("clouds.tga", grey_tga(4, &[10, 20, 30, 40]))]);
        let vfs = pictures.mount(PictureSearch::ArmadaTwo);
        for (profile, held) in [(Sta2Classic, true), (Fo3, true), (FleetOps4, true), (Fo4, true), (Sta1Classic, false), (Native, false)] {
            let mut cache = TextureCache { profile: Some((mount_key(&vfs), profile)), ..default() };
            let mut images = Assets::<Image>::default();
            let mut loader = Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE };
            let hull = loader.colour("clouds", false).unwrap();
            loader.clamp_sky(true);
            let sky = loader.colour("clouds", false).unwrap();
            loader.clamp_sky(false);
            assert_eq!(loader.colour("clouds", false), Some(hull.clone()), "{profile:?}: a hull keeps its own");
            assert_eq!(sky != hull, held, "{profile:?}");
            let edge = |picture: &Handle<Image>| match &images.get(picture).unwrap().sampler {
                ImageSampler::Descriptor(d) => d.address_mode_u,
                ImageSampler::Default => panic!("a sampler of its own"),
            };
            assert_eq!(edge(&hull), ImageAddressMode::Repeat, "{profile:?}");
            assert_eq!(edge(&sky), if held { ImageAddressMode::ClampToEdge } else { ImageAddressMode::Repeat }, "{profile:?}");
        }
    }

    #[test]
    fn a_picture_the_card_does_not_take_gets_smaller() {
        let level = |side: u32, v: u8| Rgba { width: side, height: side, has_alpha: true, pixels: vec![v; (side * side * 4) as usize] };
        let chain = upload(&[level(8, 1), level(4, 2), level(2, 3), level(1, 4)], true);
        let cut = fit_to_card(chain.clone(), 4).unwrap();
        assert_eq!((cut.width(), cut.height(), cut.texture_descriptor.mip_level_count), (4, 4, 3));
        assert_eq!(cut.data.unwrap(), [vec![2; 64], vec![3; 16], vec![4; 4]].concat());
        assert_eq!(fit_to_card(chain.clone(), 8).unwrap().data, chain.data);
        let one = fit_to_card(upload(&[level(8, 9)], true), 2).unwrap();
        assert_eq!((one.width(), one.data.unwrap()), (2, vec![9; 16]));
        let mut sealed = Image { data: Some(vec![0; 64]), ..default() };
        sealed.texture_descriptor.size = Extent3d { width: 8, height: 8, depth_or_array_layers: 1 };
        sealed.texture_descriptor.format = TextureFormat::Bc7RgbaUnormSrgb;
        assert!(fit_to_card(sealed, 4).is_err());
        let mut by_level = chain;
        by_level.texture_descriptor.size.depth_or_array_layers = 2;
        by_level.data_order = TextureDataOrder::MipMajor;
        assert!(fit_to_card(by_level, 4).is_err());
    }

    /// A sprite that adds its colour shares a BC1 picture; one at half its alpha gets its texels, in every level.
    #[test]
    fn a_sprites_alpha_over_a_bc1_picture() {
        let block = [0x1f, 0xf8, 0, 0, 0, 0, 0, 0];
        let pictures = Pictures::new("sprite", &[("glow.dds", dds_file(Some(b"DXT1"), 8, 1, &block.repeat(4)))]);
        let vfs = pictures.mount(PictureSearch::FleetOperations);
        let (mut cache, mut images) = (TextureCache::default(), Assets::<Image>::default());
        let mut loader = Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::BC };
        assert_eq!(loader.sprite("glow", SpriteBlend::Add), loader.colour("glow", false));
        let half = loader.sprite("glow", SpriteBlend::Half).unwrap();
        let half = loader.images.get(&half).unwrap();
        assert_eq!((half.texture_descriptor.format, half.texture_descriptor.mip_level_count), (TextureFormat::Rgba8UnormSrgb, 4));
        assert!(half.data.as_ref().unwrap().chunks_exact(4).all(|px| px == [255, 0, 255, 128]));
    }
}
