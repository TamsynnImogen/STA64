//! What each game does with the `@skip` colour of a sprite table on a sprite drawn in the world.
//!
//! **S** means read from the game's executable or its hooks, static; **ours** STA64's own choice.

use sta_content::Profile;
use std::collections::HashMap;

/// Which files of a picture named under `@skip` lose the texels of that colour when the picture is drawn in the world
/// (a sprite on a model, a particle, a star, a shot). Interface pictures and cursors have their own rule
/// (`gui_sprites`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorldSkip {
    /// The texture loader does not look at the colour.
    #[default]
    Never,
    /// Only a DDS: the hook's loader hands the colour on with the file. A texel of that colour that is opaque
    /// becomes clear and black.
    Dds,
    /// Every picture the table names under it.
    Every,
}

impl WorldSkip {
    pub fn of(profile: Profile) -> WorldSkip {
        match profile {
            // S: the colour is stored with the texture and read all through its texture code. How a keyed texel is
            // drawn was not followed; STA64 makes it clear and black, as the Fleet Operations loader does.
            Profile::Sta1Classic => WorldSkip::Every,
            // S: the colour is stored and the TGA reader never asks for it; the Fleet Operations 3 hook hands its
            // loader no colour.
            Profile::Sta2Classic | Profile::Fo3 => WorldSkip::Never,
            // S: the hooks hand the colour to their DDS loader; a TGA keeps Armada II's reader.
            Profile::FleetOps4 | Profile::Fo4 => WorldSkip::Dds,
            // Ours: a picture's own alpha says what is clear.
            Profile::Native => WorldSkip::Never,
        }
    }

    /// Whether texels of the colour stay open under `default`. Armada I keys them in the draw; the Fleet Operations loader
    /// makes them clear and black, and `default` draws without a look at the alpha: they are black (S).
    pub(super) fn default_keeps_the_hole(self) -> bool {
        self == WorldSkip::Every
    }
}

/// Whether the pictures of a sky model end at their edges; else they repeat, and a face that shows a whole picture takes
/// in some of the opposite edge.
pub(crate) fn sky_model_is_clamped(profile: Profile) -> bool {
    match profile {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S
        Profile::Sta1Classic => false, // S
        Profile::Native => false, // Ours: a mod's sky may tile its pictures.
    }
}

/// Whether a shockwave ring or a star whose picture is missing is drawn in its plain colour, as a draw with no picture
/// bound is; else it is not drawn.
pub(crate) fn plain_rings_and_stars(profile: Profile) -> bool {
    match profile {
        // S: the device binds no picture and draws.
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Native => false, // Ours.
    }
}

/// The same for the transporter's and the chant's glow.
pub(crate) fn plain_transport_glow(profile: Profile) -> bool {
    match profile {
        // S: as any draw of Armada II; no hook of Fleet Operations touches this one. Roots: measured for the
        // transporter; the chant's glow fills the same slot.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Armada I's was not followed; Native is ours.
        Profile::Sta1Classic | Profile::Native => false,
    }
}

/// The same for the bands of a special weapon's bubble, of the model for shields that are lost and of a shield hit's.
pub(crate) fn plain_bands(profile: Profile) -> bool {
    match profile {
        // S: they are meshes, and a mesh without its picture shows its colour (Armada II and Roots: measured on a hull).
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Native => false, // Ours.
    }
}

/// Whether a sprite under the material `default`, or under none, is drawn solid, the alpha of its picture ignored, and
/// not cut at half alpha. Model parts have rules of their own.
pub(crate) fn default_is_solid(profile: Profile) -> bool {
    match profile {
        // Measured in Armada II and Roots; Fleet Operations 3 and 4 run the same draw (S). Armada I: S.
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Ours: a mod's picture with an alpha shows its shape.
        Profile::Native => false,
    }
}

/// The `@skip` colours of a mount's sprite tables by picture, and the game's rule for them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SkipKeys {
    pub rule: WorldSkip,
    /// By picture name without extension, lower case.
    pub colours: HashMap<String, [u8; 3]>,
}

impl SkipKeys {
    /// The colour belongs to the picture, not to the sprite: of several lines that name one picture the last
    /// decides (which of them the games take was not read).
    pub fn of(rule: WorldSkip, table: &sta_assets::a2fmt::spr::SpriteTable) -> SkipKeys {
        use sta_assets::a2fmt::spr::Skip;
        let mut colours = HashMap::new();
        if rule != WorldSkip::Never {
            for sprite in &table.sprites {
                let name = picture_key(&sprite.texture);
                match sprite.skip {
                    Skip::Colour(colour) => colours.insert(name, colour),
                    Skip::Unset | Skip::Off => colours.remove(&name),
                };
            }
        }
        SkipKeys { rule, colours }
    }

    /// The colour to clear in the file of `name`, which is a DDS or not.
    pub fn colour(&self, name: &str, dds: bool) -> Option<[u8; 3]> {
        let applies = match self.rule {
            WorldSkip::Never => false,
            WorldSkip::Dds => dds,
            WorldSkip::Every => true,
        };
        applies.then(|| self.colours.get(&picture_key(name)).copied()).flatten()
    }

    /// Whether a table puts the picture `name` under a colour at all, whatever its file is.
    pub fn names(&self, name: &str) -> bool {
        self.colours.contains_key(&picture_key(name))
    }
}

impl WorldSkip {
    /// Clear the texels of `colour`. Under [`WorldSkip::Dds`] only opaque ones: that loader compares the whole
    /// texel, alpha included.
    pub fn clear(self, pixels: &mut [u8], colour: [u8; 3]) {
        let opaque_only = self == WorldSkip::Dds;
        for px in pixels.chunks_exact_mut(4) {
            if px[..3] == colour && (!opaque_only || px[3] == 255) {
                px.copy_from_slice(&[0; 4]);
            }
        }
    }
}

fn picture_key(name: &str) -> String {
    sta_assets::stem(name).to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::textures::distance::tests::{Pictures, dds_file};
    use crate::render::textures::{Loader, TextureCache};
    use bevy::image::CompressedImageFormats;
    use bevy::prelude::*;
    use sta_assets::spr_anim::SpriteBlend;
    use sta_vfs::PictureSearch;

    #[test]
    fn each_game_draws_missing_pictures_skies_and_sprite_nodes_its_own_way() {
        use Profile::*;
        let by = |rule: fn(Profile) -> bool| Profile::ALL.into_iter().filter(|&p| rule(p)).collect::<Vec<_>>();
        assert_eq!(by(plain_rings_and_stars), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
        assert_eq!(by(plain_transport_glow), [Fo4, FleetOps4, Fo3, Sta2Classic]);
        assert_eq!(by(plain_bands), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
        assert_eq!(by(sky_model_is_clamped), [Fo4, FleetOps4, Fo3, Sta2Classic]);
        assert_eq!(by(default_is_solid), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    }

    #[test]
    fn armada_one_keys_every_picture_and_the_late_fleet_operations_games_a_dds() {
        use Profile::*;
        let by = |rule| Profile::ALL.into_iter().filter(|&p| WorldSkip::of(p) == rule).collect::<Vec<_>>();
        assert_eq!(by(WorldSkip::Every), [Sta1Classic]);
        assert_eq!(by(WorldSkip::Dds), [Fo4, FleetOps4]);
        assert_eq!(by(WorldSkip::Never).len(), 3);
    }

    const TABLE: &str = "@reference=4\n@tmaterial=alpha\n@skip=(200,100,50)\nspark Flare 0 0 4 4\nmote dust 0 0 4 4\n@skip=off\nlate dust 0 0 4 4\nplain glow 0 0 4 4\n";

    fn table() -> sta_assets::a2fmt::spr::SpriteTable {
        sta_assets::a2fmt::spr::SpriteTable::load("sprites.spr", |_| Some(TABLE.as_bytes().to_vec()))
    }

    #[test]
    fn the_colour_belongs_to_the_picture_and_the_last_line_decides() {
        let keys = SkipKeys::of(WorldSkip::Every, &table());
        assert_eq!(keys.colour("flare", false), Some([200, 100, 50]));
        assert_eq!(keys.colour("FLARE.tga", true), Some([200, 100, 50]));
        assert_eq!(keys.colour("dust", false), None, "a later line without the colour");
        assert_eq!(keys.colour("glow", false), None);
        let dds = SkipKeys::of(WorldSkip::Dds, &table());
        assert_eq!((dds.colour("flare", true), dds.colour("flare", false)), (Some([200, 100, 50]), None));
        assert_eq!(SkipKeys::of(WorldSkip::Never, &table()), SkipKeys::default());
    }

    /// A TGA whose texels are given red first, with alpha.
    fn tga(side: u16, texels: &[[u8; 4]]) -> Vec<u8> {
        let mut file = vec![0u8; 18];
        file[2] = 2;
        file[12..14].copy_from_slice(&side.to_le_bytes());
        file[14..16].copy_from_slice(&side.to_le_bytes());
        (file[16], file[17]) = (32, 8);
        file.extend(texels.iter().flat_map(|&[r, g, b, a]| [b, g, r, a]));
        file
    }

    /// A sprite's picture under `@skip` loses the texels of that colour where the game's loader takes the colour:
    /// every file in Armada I, a DDS in Fleet Operations 4 and Roots (there only an opaque texel), none elsewhere.
    /// Invented pictures: two texels of the colour, one of them half clear, and two others.
    #[test]
    fn a_world_sprites_picture_loses_the_skip_colour_by_the_games_rule() {
        let texels = [[200, 100, 50, 255], [200, 100, 50, 128], [10, 20, 30, 255], [1, 2, 3, 40]];
        let blue_first: Vec<u8> = texels.iter().flat_map(|&[r, g, b, a]| [b, g, r, a]).collect();
        let pictures = Pictures::new("skip", &[("flare.tga", tga(2, &texels)), ("beam.dds", dds_file(None, 2, 1, &blue_first))]);
        let vfs = pictures.mount(PictureSearch::Own);
        let first = |rule: WorldSkip, name: &str, blend: SpriteBlend| {
            let (mut cache, mut images) = (TextureCache::default(), Assets::<Image>::default());
            let colours = [("flare".to_owned(), [200, 100, 50]), ("beam".to_owned(), [200, 100, 50])].into_iter().collect();
            cache.skip_keys = Some((crate::render::textures::mount_key(&vfs), SkipKeys { rule, colours }));
            let mut loader = Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE };
            let handle = loader.sprite(name, blend).expect("a picture");
            let shared = loader.colour(name, false) == Some(handle.clone());
            let image = images.get(&handle).unwrap();
            let mut texels: Vec<[u8; 4]> = image.data.as_ref().unwrap()[..16].chunks_exact(4).map(|px| [px[0], px[1], px[2], px[3]]).collect();
            texels.sort();
            (texels, shared)
        };
        let sorted = |mut texels: Vec<[u8; 4]>| { texels.sort(); texels };
        let untouched = sorted(texels.to_vec());
        let all_cleared = sorted(vec![[0; 4], [0; 4], [10, 20, 30, 255], [1, 2, 3, 40]]);
        let opaque_cleared = sorted(vec![[0; 4], [200, 100, 50, 128], [10, 20, 30, 255], [1, 2, 3, 40]]);
        for name in ["flare", "beam"] {
            assert_eq!(first(WorldSkip::Never, name, SpriteBlend::Alpha), (untouched.clone(), true), "{name}");
            assert_eq!(first(WorldSkip::Every, name, SpriteBlend::Alpha), (all_cleared.clone(), false), "{name}");
        }
        assert_eq!(first(WorldSkip::Dds, "flare", SpriteBlend::Alpha), (untouched, true), "a TGA keeps the stock reader");
        assert_eq!(first(WorldSkip::Dds, "beam", SpriteBlend::Alpha), (opaque_cleared, false));
        // A sprite that adds its light draws every texel at full alpha: a cleared one is black and adds nothing.
        let added = first(WorldSkip::Every, "flare", SpriteBlend::Add).0;
        assert_eq!(added, sorted(vec![[0, 0, 0, 255], [0, 0, 0, 255], [10, 20, 30, 255], [1, 2, 3, 255]]));
        let halved = first(WorldSkip::Every, "flare", SpriteBlend::Half).0;
        assert_eq!(halved, sorted(vec![[0; 4], [0; 4], [10, 20, 30, 128], [1, 2, 3, 21]]));
    }

    /// `default` covers what is behind in the original games: Armada I still leaves the keyed texels out, the Fleet
    /// Operations games draw them black.
    #[test]
    fn a_solid_sprite_keeps_its_hole_only_in_armada_one() {
        let texels = [[200, 100, 50, 255], [200, 100, 50, 128], [10, 20, 30, 255], [1, 2, 3, 40]];
        let blue_first: Vec<u8> = texels.iter().flat_map(|&[r, g, b, a]| [b, g, r, a]).collect();
        let pictures = Pictures::new("solid", &[("beam.dds", dds_file(None, 2, 1, &blue_first))]);
        let vfs = pictures.mount(PictureSearch::Own);
        let drawn = |rule: WorldSkip, profile: Profile| {
            let (mut cache, mut images) = (TextureCache::default(), Assets::<Image>::default());
            let key = crate::render::textures::mount_key(&vfs);
            cache.skip_keys = Some((key.clone(), SkipKeys { rule, colours: [("beam".to_owned(), [200, 100, 50])].into_iter().collect() }));
            cache.profile = Some((key, profile));
            let mut loader = Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE };
            let handle = loader.sprite("beam", SpriteBlend::Default).expect("a picture");
            images.get(&handle).unwrap().data.as_ref().unwrap()[..16].chunks_exact(4).map(|px| [px[0], px[1], px[2], px[3]]).collect::<Vec<_>>()
        };
        let rest = [[10, 20, 30, 255], [1, 2, 3, 255]];
        assert_eq!(drawn(WorldSkip::Every, Profile::Sta1Classic), [&[[0; 4], [0; 4]][..], &rest].concat());
        assert_eq!(drawn(WorldSkip::Dds, Profile::Fo4), [&[[0, 0, 0, 255], [200, 100, 50, 255]][..], &rest].concat());
        assert_eq!(drawn(WorldSkip::Never, Profile::Sta2Classic), [&[[200, 100, 50, 255]; 2][..], &rest].concat());
    }

    /// The mount's own tables and profile give the keys, once.
    #[test]
    fn the_keys_are_read_from_the_mounts_tables() {
        let pictures = Pictures::new("skip-mount", &[("flare.tga", tga(1, &[[200, 100, 50, 255]]))]);
        let vfs = pictures.mount(PictureSearch::Own);
        let (mut cache, mut images) = (TextureCache::default(), Assets::<Image>::default());
        let mut loader = Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE };
        loader.sprite("flare", SpriteBlend::Alpha).unwrap();
        let (key, keys) = cache.skip_keys.clone().expect("read with the first sprite");
        assert_eq!(key, crate::render::textures::mount_key(&vfs));
        assert_eq!(keys.rule, WorldSkip::of(Profile::detect(&vfs)));
    }
}
