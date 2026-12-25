//! Button borders: a second picture some buttons draw over their face, tinted by the shared button ODF's border
//! colours (`colorBorderDisabled`, `colorBorderNormal`, `colorBorderMouseOver`).
//!
//! Rules (Armada I and the Armada II family run the same button routine; read from the executable, static):
//!
//! - the three colours are read once from the shared button ODF ([`BorderColours`]);
//! - a button with a border picture tints it with the disabled colour when it is disabled, else with the
//!   mouse-over colour while the cursor is over it (pressed included), else with the normal colour;
//! - the border is drawn over the face, at the button's rectangle, and the label over both (the border's draw
//!   call follows the face's, then the label's; which picture each call draws is inferred);
//! - which buttons have a border picture is each game's own rule: Armada I chooses one per button kind
//!   (`hud::stock::a1::control`), the Armada II family takes the name from the interface config with a fixed
//!   default name (the button panel, the pause box, the objectives display).
//!
//! A picture name the install's sprite tables do not define draws nothing, as in the original.
//!
//! INTERIM, not measured: where the install's button ODF leaves a border colour out (the Fleet Operations data),
//! the original draws with a zero-initialised default (inferred black); whether that shows black, nothing, or the
//! picture untinted is a bench question. Until it is settled the border is not drawn in that state, which keeps
//! the look those installs had before borders were drawn.

use bevy::picking::Pickable;
use bevy::prelude::*;

use crate::render::gui_sprites::GuiImage;
use crate::shared::widgets::WidgetState;
use crate::shared::mounted::Mounted;

/// The standard button border picture: the button panel's default when the interface config names none (Armada II
/// family) and every Armada I command button's. A fixed lookup name of the engines (read from the executable,
/// static); the install's or a mod's sprite table defines it or not.
pub(crate) const STANDARD: &str = "bb_standard";

/// The border colours of the install's shared button ODF; `None` where it leaves the key out.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct BorderColours {
    pub normal: Option<Color>,
    pub hovered: Option<Color>,
    pub disabled: Option<Color>,
}

impl BorderColours {
    pub(crate) fn from_odf(odf: &sta_assets::a2fmt::odf::Odf) -> Self {
        use super::stock::commands::colour;
        BorderColours {
            normal: colour(odf, "colorBorderNormal"),
            hovered: colour(odf, "colorBorderMouseOver"),
            disabled: colour(odf, "colorBorderDisabled"),
        }
    }

    /// The colours of the mounted install's shared button ODF (none where it has no such file).
    pub(crate) fn load(vfs: &sta_vfs::Vfs) -> Self {
        super::stock::commands::shared_button_odf(vfs).map_or_else(Self::default, |odf| Self::from_odf(&odf))
    }

    /// The tint of a border on a button in `state` (see the module docs); fully transparent where the install's
    /// button ODF has no colour for that state (INTERIM).
    pub fn tint(&self, state: WidgetState) -> Color {
        match state {
            WidgetState::Disabled => self.disabled,
            WidgetState::Hovered | WidgetState::Pressed => self.hovered,
            WidgetState::Normal => self.normal,
        }
        .unwrap_or(Color::NONE)
    }
}

/// Marks the border picture of the button it is a child of.
#[derive(Component, Debug)]
pub struct ButtonBorder;

/// Add the border picture `name` to `button`, under any label the button has.
pub(crate) fn attach(commands: &mut Commands, button: Entity, name: impl Into<String>) {
    let border = commands
        .spawn((
            ButtonBorder,
            Pickable::IGNORE,
            Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
            GuiImage::new(name).with_color(Color::NONE),
        ))
        .id();
    commands.entity(button).insert_children(0, &[border]);
}

/// Read the border colours again whenever another install or mod is mounted.
fn load(mounted: Option<Res<Mounted>>, mut colours: ResMut<BorderColours>) {
    if let Some(mounted) = mounted.filter(|m| m.is_changed()) {
        *colours = BorderColours::load(&mounted.0);
    }
}

/// Tint each border by its button's state.
fn tint(colours: Res<BorderColours>, buttons: Query<&WidgetState>, mut borders: Query<(&ChildOf, &mut GuiImage), With<ButtonBorder>>) {
    for (parent, mut image) in &mut borders {
        let want = colours.tint(buttons.get(parent.parent()).copied().unwrap_or_default());
        if image.color != want {
            image.color = want;
        }
    }
}

pub struct ButtonBorderPlugin;

impl Plugin for ButtonBorderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BorderColours>().add_systems(
            Update,
            (load, tint)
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
    use std::fs;

    fn odf(text: &str) -> sta_assets::a2fmt::odf::Odf {
        sta_assets::a2fmt::odf::Odf::parse_single("button.odf", text.as_bytes())
    }

    #[test]
    fn the_three_border_colours_are_read_from_the_shared_button_odf() {
        let c = BorderColours::from_odf(&odf("colorNormal = 1 1 1\ncolorBorderNormal = 0.2 0.4 0.6\ncolorBorderMouseOver = 0.9 0.8 0.7\ncolorBorderDisabled = 0.1 0.1 0.3\n"));
        assert_eq!(c.normal, Some(Color::srgb(0.2, 0.4, 0.6)));
        assert_eq!(c.hovered, Some(Color::srgb(0.9, 0.8, 0.7)));
        assert_eq!(c.disabled, Some(Color::srgb(0.1, 0.1, 0.3)));
        // A file with the face colours only (as some installs ship it).
        assert_eq!(BorderColours::from_odf(&odf("colorNormal = 1 1 1\ncolorMouseOver = 1 0 0\n")), BorderColours::default());
    }

    #[test]
    fn the_border_takes_the_disabled_then_the_mouse_over_then_the_normal_colour() {
        let (n, h, d) = (Color::srgb(0.2, 0.4, 0.6), Color::srgb(0.9, 0.8, 0.7), Color::srgb(0.1, 0.1, 0.3));
        let c = BorderColours { normal: Some(n), hovered: Some(h), disabled: Some(d) };
        assert_eq!(c.tint(crate::shared::widgets::WidgetState::Normal), n);
        assert_eq!(c.tint(crate::shared::widgets::WidgetState::Hovered), h);
        // Pressed is under the cursor: the mouse-over colour, not a pressed one (the border has none).
        assert_eq!(c.tint(crate::shared::widgets::WidgetState::Pressed), h);
        assert_eq!(c.tint(crate::shared::widgets::WidgetState::Disabled), d);
        // INTERIM: a colour the file leaves out draws nothing.
        let partial = BorderColours { normal: Some(n), ..default() };
        assert_eq!((partial.tint(crate::shared::widgets::WidgetState::Normal), partial.tint(crate::shared::widgets::WidgetState::Hovered)), (n, Color::NONE));
    }

    #[test]
    fn the_install_s_button_odf_gives_the_resource_and_a_border_follows_its_button_s_state() {
        let root = std::env::temp_dir().join(format!("sta64_button_border_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let file = root.join("Data/odf/other/button.odf");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "colorBorderNormal = 0 0.5 1\ncolorBorderMouseOver = 1 0.5 0\n").unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();

        let mut app = App::new();
        app.insert_resource(Mounted(vfs)).add_plugins(ButtonBorderPlugin);
        let button = app.world_mut().spawn((crate::shared::widgets::WidgetState::Normal, Node::default())).id();
        let mut commands = app.world_mut().commands();
        attach(&mut commands, button, "frame");
        app.world_mut().flush();
        app.update();
        let colour = |app: &mut App| app.world_mut().query_filtered::<&GuiImage, With<ButtonBorder>>().single(app.world()).unwrap().color;
        assert_eq!(colour(&mut app), Color::srgb(0.0, 0.5, 1.0));
        *app.world_mut().get_mut::<WidgetState>(button).unwrap() = crate::shared::widgets::WidgetState::Hovered;
        app.update();
        assert_eq!(colour(&mut app), Color::srgb(1.0, 0.5, 0.0));
        *app.world_mut().get_mut::<WidgetState>(button).unwrap() = crate::shared::widgets::WidgetState::Disabled;
        app.update();
        assert_eq!(colour(&mut app), Color::NONE, "INTERIM: no disabled colour in the file, nothing drawn");
        // The border is the button's first child, so a label added at spawn stays over it.
        let first = app.world().get::<Children>(button).unwrap()[0];
        assert!(app.world().get::<ButtonBorder>(first).is_some());
        let _ = fs::remove_dir_all(&root);
    }
}
