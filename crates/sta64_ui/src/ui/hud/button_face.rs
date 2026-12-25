//! Button faces: the shared button ODF's five state colours (`colorNormal`, `colorMouseOver`, `colorPressed`,
//! `colorActive`, `colorDisabled`) tint the face of every standard button.
//!
//! Rules (stock Armada II, Fleet Operations 3.x and 4.0 and Roots run the same button routine; the Evolution and
//! Roots hooks redraw the command grid's faces with the same colours in the same order; read from the executables
//! and hooks, static):
//!
//! - the five colours are read once from the shared button ODF; a colour in a command ODF has no effect;
//! - a colour the file leaves out keeps the engine's own default, a grey per state ([`ENGINE_DEFAULTS`]); a value
//!   is read as up to three numbers, a part the value does not give is zero, and a part outside 0..1 is used as
//!   written (STA64 clamps the product per channel, [`crate::render::gui_sprites::display_multiply`]);
//! - the face takes the colour of the first state that applies: disabled, pressed, active (an armed command, a lit
//!   special), mouse over, normal;
//! - the colour multiplies the picture in display values (a vertex colour), see [`DisplayTint`];
//! - the standard buttons are the command grid (commands, build items, specials), the button panel, the minimap
//!   filter buttons, the pause box's unpause button and the objectives display's okay button.
//!
//! Armada I reads the same set but is not covered here (its buttons keep STA64's tints until measured on Armada I);
//! Native has no button ODF of the original's.
//!
//! The Evolution and Roots hooks also fill a special weapon's button by its recharge ([`super::recharge_fill`]).

use bevy::prelude::*;

use crate::render::gui_sprites::DisplayTint;
use crate::shared::mounted::Mounted;

/// A standard button of the original: its face takes the shared button ODF's colours ([`FaceTint`]).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct StandardFace;

/// The face colours of the mounted install's shared button ODF, as display-space factors; `None` where the profile
/// does not run the Armada II button routine.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct FaceTint(pub Option<DisplayTint>);

/// The engine's default face colours, used where the shared button ODF leaves a key out: the class statics the
/// button routine reads into, set before the file is read (normal, mouse over, pressed, active, disabled; every
/// Armada II family engine alike: stock Armada II, the Fleet Operations engines and Roots; read from the
/// executables, static).
pub(crate) const ENGINE_DEFAULTS: DisplayTint = DisplayTint {
    normal: [0.6; 3],
    hovered: [0.75; 3],
    pressed: [1.0; 3],
    active: [0.9; 3],
    disabled: [0.4; 3],
};

/// A face colour as the engine reads it: up to three numbers from the start of the value, each a C float, read
/// one after another until one does not read (the button routine's scan of the value, read from the executable,
/// static); a part the value does not give is zero. Nothing is clamped.
pub(crate) fn scan_colour(value: &str) -> [f32; 3] {
    let mut out = [0.0; 3];
    let mut rest = value;
    for part in &mut out {
        let trimmed = rest.trim_start();
        let len = float_prefix(trimmed);
        let Some(v) = trimmed.get(..len).and_then(|t| t.parse::<f32>().ok()) else { break };
        *part = v;
        rest = &trimmed[len..];
    }
    out
}

/// The length of the longest prefix of `s` that reads as a decimal float: sign, digits, point, exponent.
fn float_prefix(s: &str) -> usize {
    let b = s.as_bytes();
    let digits_from = |i: usize| i + b.get(i..).unwrap_or_default().iter().take_while(|c| c.is_ascii_digit()).count();
    let sign = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    let int_end = digits_from(sign);
    let mut end = int_end;
    let mut any = int_end > sign;
    if b.get(end) == Some(&b'.') {
        let frac_end = digits_from(end + 1);
        any |= frac_end > end + 1;
        if any {
            end = frac_end;
        }
    }
    if !any {
        return 0;
    }
    if matches!(b.get(end), Some(b'e' | b'E')) {
        let j = end + 1 + usize::from(matches!(b.get(end + 1), Some(b'+' | b'-')));
        let exp_end = digits_from(j);
        if exp_end > j {
            end = exp_end;
        }
    }
    end
}

impl FaceTint {
    /// The face colours from the shared button ODF, each key the file leaves out at the engine's default.
    pub(crate) fn from_odf(odf: Option<&sta_assets::a2fmt::odf::Odf>) -> Self {
        let read = |key: &str, default: [f32; 3]| odf.and_then(|o| o.get(key)).map_or(default, scan_colour);
        let d = ENGINE_DEFAULTS;
        FaceTint(Some(DisplayTint {
            normal: read("colorNormal", d.normal),
            hovered: read("colorMouseOver", d.hovered),
            pressed: read("colorPressed", d.pressed),
            active: read("colorActive", d.active),
            disabled: read("colorDisabled", d.disabled),
        }))
    }

    /// The face colours of the mounted install (none outside the Armada II family or without the file).
    pub(crate) fn load(vfs: &sta_vfs::Vfs) -> Self {
        Self::for_profile(sta_content::Profile::detect(vfs), vfs)
    }

    fn for_profile(profile: sta_content::Profile, vfs: &sta_vfs::Vfs) -> Self {
        if !profile.is_armada2() {
            return Self::default();
        }
        // No file reads as every key left out: the engine's defaults.
        Self::from_odf(super::stock::commands::shared_button_odf(vfs).as_ref())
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
                .before(crate::render::gui_sprites::paint),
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
        let t = FaceTint::from_odf(Some(&odf(FIVE))).0.expect("all five set");
        assert_eq!(t.normal, [0.5, 0.25, 1.0]);
        assert_eq!(t.hovered, [0.125, 0.875, 0.25]);
        assert_eq!(t.pressed, [0.75, 0.375, 0.625]);
        assert_eq!(t.active, [0.25, 1.0, 0.125]);
        assert_eq!(t.disabled, [0.375, 0.125, 0.875]);
    }

    /// A key the file leaves out keeps the engine's grey for that state; no file at all reads as every key left out.
    #[test]
    fn a_face_colour_left_out_keeps_the_engines_default() {
        let t = FaceTint::from_odf(Some(&odf("colorNormal = 1 1 1\ncolorMouseOver = 1 1 1\ncolorPressed = 1 1 1\ncolorActive = 1 1 1\n"))).0.expect("Armada II family");
        assert_eq!(t.disabled, ENGINE_DEFAULTS.disabled);
        assert_eq!(t.normal, [1.0; 3]);
        assert_eq!(FaceTint::from_odf(None), FaceTint(Some(ENGINE_DEFAULTS)));
        // Each state has its own grey, rising from disabled to pressed.
        let d = ENGINE_DEFAULTS;
        assert!(d.disabled[0] < d.normal[0] && d.normal[0] < d.hovered[0] && d.hovered[0] < d.active[0] && d.active[0] < d.pressed[0]);
    }

    /// The value is scanned as up to three floats: a missing or unreadable part is zero, a part outside 0..1 stays
    /// as written, and nothing after the third is read.
    #[test]
    fn a_face_colour_reads_as_the_engines_scan_of_three_floats() {
        assert_eq!(scan_colour("0.5 0.25 1"), [0.5, 0.25, 1.0]);
        assert_eq!(scan_colour("  0.5"), [0.5, 0.0, 0.0]);
        assert_eq!(scan_colour("1.5 -0.25 2e-1 7"), [1.5, -0.25, 0.2]);
        assert_eq!(scan_colour("0.5,0.25,1"), [0.5, 0.0, 0.0]);
        assert_eq!(scan_colour("0.5 x 1"), [0.5, 0.0, 0.0]);
        assert_eq!(scan_colour("1f 1 1"), [1.0, 0.0, 0.0]);
        assert_eq!(scan_colour(".5 5. 1"), [0.5, 5.0, 1.0]);
        assert_eq!(scan_colour(""), [0.0; 3]);
        let t = FaceTint::from_odf(Some(&odf("colorActive = 2 0.5\n"))).0.unwrap();
        assert_eq!(t.active, [2.0, 0.5, 0.0]);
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
            assert_eq!(FaceTint::for_profile(profile, &vfs), FaceTint::from_odf(Some(&odf(FIVE))), "{profile:?}");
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
        let want = FaceTint::from_odf(Some(&odf(FIVE)));
        app.insert_resource(want);
        app.update();
        assert_eq!(app.world().get::<DisplayTint>(standard).copied(), want.0);
        assert!(app.world().get::<DisplayTint>(other).is_none(), "only standard buttons");
        app.insert_resource(FaceTint(None));
        app.update();
        assert!(app.world().get::<DisplayTint>(standard).is_none());
    }
}
