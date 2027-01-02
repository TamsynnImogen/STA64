//! Button borders: a second picture some buttons draw over their face, tinted by the shared button ODF's border
//! colours (`colorBorderDisabled`, `colorBorderNormal`, `colorBorderMouseOver`).
//!
//! Rules (Armada I and the Armada II family run the same button routine; read from the executable, static):
//!
//! - the three colours are read once from the shared button ODF ([`BorderColours`]);
//! - a button with a border picture tints it with the disabled colour when it is disabled, else with the
//!   mouse-over colour while the cursor is over it (pressed included), else with the normal colour;
//! - the colour multiplies the picture in display values (the sprite's vertex colour), as the face's does
//!   ([`GuiImageDisplayTint`]), not in linear light;
//! - the border is drawn over the face, at the button's rectangle, and the label over both (the border's draw
//!   call follows the face's, then the label's; which picture each call draws is inferred);
//! - which buttons have a border picture is each game's own rule: Armada I chooses one per button kind
//!   (`hud::stock::a1::control`), the Armada II family takes the name from the interface config with a fixed
//!   default name (the button panel, the pause box, the objectives display).
//!
//! A picture name the install's sprite tables do not define draws nothing, as in the original.
//!
//! A border colour the button ODF leaves out keeps the engine's own grey for that state ([`ENGINE_GREYS`]). An
//! install without that ODF draws no border.

use bevy::picking::Pickable;
use bevy::prelude::*;

use crate::render::gui_sprites::{GuiImage, GuiImageDisplayTint};
use crate::shared::widgets::WidgetState;
use crate::shared::mounted::Mounted;

/// The standard button border picture: the button panel's default when the interface config names none (Armada II
/// family) and every Armada I command button's. A fixed lookup name of the engines (read from the executable,
/// static); the install's or a mod's sprite table defines it or not.
pub(crate) const STANDARD: &str = "bb_standard";

/// The engine's own border colours (normal, mouse over, disabled), a grey per state, used where the shared button ODF
/// leaves a key out; every engine of both families alike (read from the executables, static).
const ENGINE_GREYS: [f32; 3] = [0.6, 0.75, 0.25];

/// The border colours of the install's shared button ODF; `None` without such a file.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct BorderColours {
    pub normal: Option<Color>,
    pub hovered: Option<Color>,
    pub disabled: Option<Color>,
}

impl BorderColours {
    pub(crate) fn from_odf(odf: &sta_assets::a2fmt::odf::Odf) -> Self {
        use super::stock::commands::colour;
        let read = |key, grey| colour(odf, key).or(Some(Color::srgb(grey, grey, grey)));
        let [normal, hovered, disabled] = ENGINE_GREYS;
        BorderColours {
            normal: read("colorBorderNormal", normal),
            hovered: read("colorBorderMouseOver", hovered),
            disabled: read("colorBorderDisabled", disabled),
        }
    }

    /// The colours of the mounted install's shared button ODF (none where it has no such file).
    pub(crate) fn load(vfs: &sta_vfs::Vfs) -> Self {
        super::stock::commands::shared_button_odf(vfs).map_or_else(Self::default, |odf| Self::from_odf(&odf))
    }

    /// The tint of a border on a button in `state` (see the module docs); fully transparent without a button ODF.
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
            GuiImageDisplayTint(display_factors(Color::NONE)),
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

/// The factors a border colour multiplies its picture by, in display values.
fn display_factors(colour: Color) -> [f32; 3] {
    let c = colour.to_srgba();
    [c.red, c.green, c.blue]
}

/// Tint each border by its button's state: the colour's alpha stays the picture's tint (nothing is drawn without a
/// button ODF), its channels multiply the picture in display values.
fn tint(
    colours: Res<BorderColours>,
    buttons: Query<&WidgetState>,
    mut borders: Query<(&ChildOf, &mut GuiImage, &mut GuiImageDisplayTint), With<ButtonBorder>>,
) {
    for (parent, mut image, mut display) in &mut borders {
        let want = colours.tint(buttons.get(parent.parent()).copied().unwrap_or_default());
        if image.color != want {
            image.color = want;
        }
        let factors = display_factors(want);
        if display.0 != factors {
            display.0 = factors;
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
        // A file with the face colours only (as some installs ship it): the engine's greys.
        let grey = |v| Some(Color::srgb(v, v, v));
        assert_eq!(BorderColours::from_odf(&odf("colorNormal = 1 1 1\ncolorMouseOver = 1 0 0\n")), BorderColours { normal: grey(0.6), hovered: grey(0.75), disabled: grey(0.25) });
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
        // No button ODF at all: nothing is drawn.
        assert_eq!(BorderColours::default().tint(crate::shared::widgets::WidgetState::Normal), Color::NONE);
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
        assert_eq!(colour(&mut app), Color::srgb(0.25, 0.25, 0.25), "no disabled colour in the file: the engine's grey");
        // The picture is multiplied by the colour in display values, not tinted in linear light.
        let factors = app.world_mut().query_filtered::<&GuiImageDisplayTint, With<ButtonBorder>>().single(app.world()).unwrap().0;
        assert_eq!(factors, [0.25, 0.25, 0.25]);
        *app.world_mut().get_mut::<WidgetState>(button).unwrap() = crate::shared::widgets::WidgetState::Normal;
        app.update();
        let factors = app.world_mut().query_filtered::<&GuiImageDisplayTint, With<ButtonBorder>>().single(app.world()).unwrap().0;
        assert_eq!(factors, [0.0, 0.5, 1.0]);
        // The border is the button's first child, so a label added at spawn stays over it.
        let first = app.world().get::<Children>(button).unwrap()[0];
        assert!(app.world().get::<ButtonBorder>(first).is_some());
        let _ = fs::remove_dir_all(&root);
    }
}
