//! Button faces: the shared button ODF's five state colours (`colorNormal`, `colorMouseOver`, `colorPressed`,
//! `colorActive`, `colorDisabled`) tint the face of every standard button.
//!
//! Rules (stock Armada II, Fleet Operations 3.x and 4.0 and Roots run the same button routine; the Evolution and
//! Roots hooks redraw the command grid's faces with the same colours in the same order; read from the executables
//! and hooks, static):
//!
//! - the five colours are read once from the shared button ODF; a colour in a command ODF has no effect;
//! - the face takes the colour of the first state that applies: disabled, pressed, active (an armed command, a lit
//!   special), mouse over, normal;
//! - the colour multiplies the picture in display values (a vertex colour), see [`DisplayTint`];
//! - the standard buttons are the command grid (commands, build items, specials), the button panel, the minimap
//!   filter buttons, the pause box's unpause button and the objectives display's okay button.
//!
//! Armada I reads the same set but is not covered here (its buttons keep STA64's tints until measured on Armada I);
//! Native has no button ODF of the original's.
//!
//! INTERIM, not measured: where the install's button ODF leaves a face colour out (or gives a part outside 0..1,
//! which reads as left out), the original draws with a zero-initialised default (inferred); until that is settled
//! the previous rule applies: the present colours as a plain tint on the grid, STA64's own tints elsewhere.
//!
//! Not drawn yet: the Evolution and Roots hooks fill a special weapon's button by its recharge whenever exactly one
//! craft is selected (read from the Roots hook, static).

use bevy::prelude::*;

use crate::ui::gui_sprites::DisplayTint;
use crate::viewer::Mounted;

/// A standard button of the original: its face takes the shared button ODF's colours ([`FaceTint`]).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct StandardFace;

/// The face colours of the mounted install's shared button ODF, as display-space factors; `None` where the profile
/// does not run the Armada II button routine or the file lacks one of the five.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct FaceTint(pub Option<DisplayTint>);

impl FaceTint {
    pub(crate) fn from_odf(odf: &sta_assets::a2fmt::odf::Odf) -> Self {
        let factors = |key: &str| {
            let c = super::stock::commands::colour(odf, key)?.to_srgba();
            Some([c.red, c.green, c.blue])
        };
        FaceTint((|| {
            Some(DisplayTint {
                normal: factors("colorNormal")?,
                hovered: factors("colorMouseOver")?,
                pressed: factors("colorPressed")?,
                active: factors("colorActive")?,
                disabled: factors("colorDisabled")?,
            })
        })())
    }

    /// The face colours of the mounted install (none outside the Armada II family or without the file).
    pub(crate) fn load(vfs: &sta_vfs::Vfs) -> Self {
        Self::for_profile(sta_content::Profile::detect(vfs), vfs)
    }

    fn for_profile(profile: sta_content::Profile, vfs: &sta_vfs::Vfs) -> Self {
        if !profile.is_armada2() {
            return Self::default();
        }
        super::stock::commands::shared_button_odf(vfs).map_or_else(Self::default, |odf| Self::from_odf(&odf))
    }
}

/// Read the face colours again whenever another install or mod is mounted.
fn load(mounted: Option<Res<Mounted>>, mut tint: ResMut<FaceTint>) {
    if let Some(mounted) = mounted.filter(|m| m.is_changed()) {
        *tint = FaceTint::load(&mounted.0);
    }
}

/// Give every standard button the current face colours (or take them away).
fn apply(mut commands: Commands, tint: Res<FaceTint>, buttons: Query<(Entity, Option<&DisplayTint>), With<StandardFace>>) {
    for (entity, has) in &buttons {
        match (tint.0, has) {
            (Some(want), Some(has)) if *has == want => {}
            (Some(want), _) => {
                commands.entity(entity).insert(want);
            }
            (None, Some(_)) => {
                commands.entity(entity).remove::<DisplayTint>();
            }
            (None, None) => {}
        }
    }
}

pub struct ButtonFacePlugin;

impl Plugin for ButtonFacePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FaceTint>().add_systems(
            Update,
            (load, apply)
                .chain()
                .in_set(crate::app::GameSet::Ui)
                .after(crate::ui::theme::WidgetPaint)
                .before(crate::ui::gui_sprites::paint),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn odf(text: &str) -> sta_assets::a2fmt::odf::Odf {
        sta_assets::a2fmt::odf::Odf::parse_single("button.odf", text.as_bytes())
    }

    const FIVE: &str = "colorNormal = 0.5 0.25 1\ncolorMouseOver = 0.125 0.875 0.25\ncolorPressed = 0.75 0.375 0.625\ncolorActive = 0.25 1 0.125\ncolorDisabled = 0.375 0.125 0.875\n";

    #[test]
    fn the_five_face_colours_are_read_from_the_shared_button_odf() {
        let t = FaceTint::from_odf(&odf(FIVE)).0.expect("all five set");
        assert_eq!(t.normal, [0.5, 0.25, 1.0]);
        assert_eq!(t.hovered, [0.125, 0.875, 0.25]);
        assert_eq!(t.pressed, [0.75, 0.375, 0.625]);
        assert_eq!(t.active, [0.25, 1.0, 0.125]);
        assert_eq!(t.disabled, [0.375, 0.125, 0.875]);
        // One left out: STA64's generic tints stay (INTERIM).
        assert_eq!(FaceTint::from_odf(&odf("colorNormal = 1 1 1\ncolorMouseOver = 1 1 1\ncolorPressed = 1 1 1\ncolorActive = 1 1 1\n")), FaceTint(None));
    }

    #[test]
    fn only_the_armada_ii_family_takes_the_face_colours() {
        use sta_content::Profile;
        let root = std::env::temp_dir().join(format!("sta64_button_face_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let file = root.join("Data/odf/other/button.odf");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, FIVE).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(FaceTint::for_profile(profile, &vfs), FaceTint::from_odf(&odf(FIVE)), "{profile:?}");
        }
        for profile in [Profile::Sta1Classic, Profile::Native] {
            assert_eq!(FaceTint::for_profile(profile, &vfs), FaceTint(None), "{profile:?}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn standard_buttons_take_the_face_colours_and_lose_them_when_none_apply() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<FaceTint>().add_systems(Update, apply);
        let standard = app.world_mut().spawn(StandardFace).id();
        let other = app.world_mut().spawn_empty().id();
        let want = FaceTint::from_odf(&odf(FIVE));
        app.insert_resource(want);
        app.update();
        assert_eq!(app.world().get::<DisplayTint>(standard).copied(), want.0);
        assert!(app.world().get::<DisplayTint>(other).is_none(), "only standard buttons");
        app.insert_resource(FaceTint(None));
        app.update();
        assert!(app.world().get::<DisplayTint>(standard).is_none());
    }
}
