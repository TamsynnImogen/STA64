//! What each game does with a model's meshes when it builds them.
//!
//! **S** means read from the game's executable, static; **ours** STA64's own choice, not chosen from an original.

use sta_content::Profile;

/// The rules a spawn follows for the meshes it builds. A spawn without a [`super::PartCache`] takes the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshRules {
    /// Texture coordinates are cut to the picture, 0 to 1 each way, when the model is read.
    pub clamps_texture_coordinates: bool,
    /// An assimilated craft's meshes take their second picture: the one the file names, else the first picture's
    /// name with `_b`. Without it only the `borg` node changes.
    pub swaps_assimilated_textures: bool,
}

impl Default for MeshRules {
    fn default() -> Self {
        MeshRules { clamps_texture_coordinates: false, swaps_assimilated_textures: true }
    }
}

impl MeshRules {
    pub fn of(profile: Profile) -> Self {
        match profile {
            // S: its reader cuts both coordinates of every mesh, and it has no second picture.
            Profile::Sta1Classic => MeshRules { clamps_texture_coordinates: true, swaps_assimilated_textures: false },
            // S for the Armada II family; ours for Native.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native => MeshRules::default(),
        }
    }
}

/// Which picture a mesh shows in place of its first one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecondPicture<'a> {
    /// The first picture stays.
    None,
    /// The picture the model file names for the mesh; the first stays where no such picture exists.
    Named(&'a str),
    /// The picture called like the first with `_b` at the end; the first stays where no such picture exists.
    Suffixed,
}

impl MeshRules {
    /// The second picture of a mesh whose file names `own` for it, on a craft that is `assimilated` or not. The
    /// file's own name comes first, and the suffixed name is tried only when the file names none (**S**).
    pub fn second_picture<'a>(self, own: Option<&'a str>, assimilated: bool) -> SecondPicture<'a> {
        match (assimilated && self.swaps_assimilated_textures, own) {
            (false, _) => SecondPicture::None,
            (true, Some(own)) => SecondPicture::Named(own),
            (true, None) => SecondPicture::Suffixed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An assimilated craft's mesh takes the picture its file names, and the suffixed one only without such a name;
    /// Armada I and a craft that is not assimilated keep the first.
    #[test]
    fn the_files_own_second_picture_comes_before_the_suffixed_one() {
        for profile in Profile::ALL {
            let rules = MeshRules::of(profile);
            assert_eq!(rules.second_picture(Some("plating"), false), SecondPicture::None, "{profile:?}");
            assert_eq!(rules.second_picture(None, false), SecondPicture::None, "{profile:?}");
            if profile == Profile::Sta1Classic {
                assert_eq!(rules.second_picture(Some("plating"), true), SecondPicture::None);
                assert_eq!(rules.second_picture(None, true), SecondPicture::None);
            } else {
                assert_eq!(rules.second_picture(Some("plating"), true), SecondPicture::Named("plating"), "{profile:?}");
                assert_eq!(rules.second_picture(None, true), SecondPicture::Suffixed, "{profile:?}");
            }
        }
    }

    #[test]
    fn only_armada_one_cuts_texture_coordinates_and_keeps_the_first_picture() {
        let games = |ask: fn(MeshRules) -> bool| Profile::ALL.into_iter().filter(|&p| ask(MeshRules::of(p))).collect::<Vec<_>>();
        assert_eq!(games(|r| r.clamps_texture_coordinates), [Profile::Sta1Classic]);
        assert_eq!(games(|r| !r.swaps_assimilated_textures), [Profile::Sta1Classic]);
    }
}
