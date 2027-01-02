//! The part of the stock HUD's cinematic window both Armada I and Armada II share (UI-53, #1073):
//! the dark display, an optional still picture under the live one, the live action picture
//! ([`crate::render::action_camera`]) and the frame art over its edges, all inside the
//! `cinematicPanelArea` panel.
//!
//! Layout keys read (the interface layout MAY declare each; read from data, the install's gui
//! cfg): `cinematicPanelArea` (a screen place, so the panel moves with the sheet's group and takes
//! part in both fits), panel-relative `cinematicDisplayArea` (`cinematicBackgroundArea` when
//! absent), the frame pieces `cinematicBackgroundPanel` with `cinematicBackgroundPanelSize` and
//! `cinematicBackgroundPanel_n`, and the still picture `cinematicDefaultBackground`.
//!
//! Armada I adds its two buttons ([`super::a1::action`]). Armada II draws no buttons.
//!
//! **Declared off.** A layout that gives the panel no visible rectangle declares the window off:
//! nothing is drawn, whatever the game. The decision is read from the mounted layout at run time,
//! never from a list of games. Fleet Operations and Roots have a second switch in their rules ([`allowed`]).
//!
//! **Subject and framing** are the action camera's: the shot director's for the Armada II family, the Armada I
//! window's for Armada I (`render::action_camera`). The double click on the picture swaps the views (`buttons.rs`); the
//! "Cinematic window" setting ([`CinematicSwitch`]) shows the live picture or only the still. The interface-mode
//! rule (shown only in one interface mode) is not built: STA64 has no such mode (INTERIM, read from the executable,
//! static; not measured). In that other mode the Fleet Operations hooks let the
//! same switch hide the avatar box ([`super::avatar_box`]) too; in the normal mode the box shows whatever the switch says.
//!
//! **Fits.** The panel, its frame pieces, the still and the picture are placed through the one
//! [`StockLayout`] the rest of the HUD uses, so they move as a whole with the sheet: `Centred`
//! keeps the sheet's aspect and the window's picture keeps its rectangle's aspect (the camera
//! target is sized to the node, so its projection aspect matches the rectangle); `Stretched`
//! scales the rectangles per axis like every other panel and the picture follows its node.

mod rules;

use bevy::{picking::Pickable, prelude::*};

use super::buttons::PanelButton;
use super::layout::StockLayout;
use crate::ui::hud::gui_sheet::{gui_layout, gui_names};
use super::{a1::frame_pieces, a1::node, a1::panel_origin};
use crate::render::action_camera::{ActionPicture, ActionView};
use crate::render::gui_sprites::GuiImage;
use crate::shared::widgets::{UiButton, WidgetState};

/// The `RTS_CFG.h` entry by which Fleet Operations and Roots switch the window off.
const SWITCH: &str = "cfgCINEMATIC_WINDOW_ENABLED";

/// Whether the mounted `RTS_CFG.h` leaves the window on: zero hides all of it, frame and still picture included; any
/// other value, or no entry, leaves it to the layout. Only the Fleet Operations hooks read the entry (read from the
/// hooks, static).
pub(in crate::ui::hud) fn allowed(vfs: &sta_vfs::Vfs) -> bool {
    sta_content::layered::cfg_h(vfs, "RTS_CFG.h").and_then(|cfg| cfg.eval_i64(SWITCH)).is_none_or(|on| on != 0)
}

/// Whether the live picture of the Armada II window can show in this mount, so that its switch
/// ([`CinematicSwitch`]) does something: an Armada II game, its `RTS_CFG.h` leaves the window on, and the interface
/// layout of at least one race gives it a panel.
pub fn has_switch(vfs: &sta_vfs::Vfs, profile: sta_content::Profile, races: &sta_content::Races) -> bool {
    rules::has_still_option(profile)
        && allowed(vfs)
        && races.iter().filter_map(|race| race.interface.as_deref()).flat_map(gui_names).any(|name| {
            let file = name.rsplit(['/', '\\']).next().unwrap_or(&name);
            vfs.read(&format!("misc/{file}")).is_some()
                && gui_layout(vfs, &name).is_some_and(|cfg| StockLayout::new(&cfg, Vec2::ONE).panel("cinematic").is_some())
        })
}

/// Spawn the window's shared parts under `root`. Returns the panel's origin (for the caller's
/// own pieces), or `None` when the layout declares no window: then nothing was spawned.
/// `still` draws the layout's still picture (`cinematicDefaultBackground`) under the live one.
pub(in crate::ui::hud) fn spawn(
    commands: &mut Commands,
    root: Entity,
    layout: &StockLayout,
    view: Option<&ActionView>,
    still: bool,
) -> Option<Vec2> {
    let (_, origin) = panel_origin(layout, "cinematic")?;
    let display = layout.at(origin, "cinematicDisplayArea").or_else(|| layout.at(origin, "cinematicBackgroundArea"));
    if let Some(r) = display {
        commands.entity(root).with_child((node(r), BackgroundColor(Color::BLACK), Pickable::IGNORE));
        if still && let Some(name) = layout.name("cinematicDefaultBackground") {
            commands.entity(root).with_child((node(r), Pickable::IGNORE, GuiImage::new(name)));
        }
        if let Some(view) = view {
            let mut picture = commands.spawn((
                ActionPicture,
                PanelButton::ActionView,
                UiButton,
                WidgetState::Normal,
                node(r),
                ImageNode::new(view.image.clone()),
                ChildOf(root),
            ));
            // Armada II's window (the one with the still under it) has the performance switch.
            if still {
                picture.insert(CinematicSwitch);
            }
        }
    }
    // The one call site of the frame pieces for the window.
    frame_pieces(commands, root, layout, "cinematic", origin);
    Some(origin)
}

/// Marks the live picture of the Armada II window: the "Cinematic window" setting shows or hides it. Hidden, the
/// still picture under it shows and the second render stops (the cameras run only while the picture is visible,
/// `render::action_camera`). Read from the executable, static: with the option off the engine draws the still
/// picture over the display area instead of the live one, and the window's clicks are handled only while it is shown
/// and live. INTERIM: how the still looks in the original is not established (one frame is needed); STA64 shows the
/// layout's still as it already does under the live picture.
#[derive(Component)]
pub(in crate::ui::hud) struct CinematicSwitch;

/// Show or hide the live picture as the setting says (no setting resource: shown).
pub(in crate::ui::hud) fn apply_switch(settings: Option<Res<crate::shared::settings::Settings>>, mut pictures: Query<&mut Visibility, With<CinematicSwitch>>) {
    let want = if settings.is_none_or(|s| s.cinematic_window) { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut pictures {
        if *v != want {
            *v = want;
        }
    }
}

/// The Armada II window: the shared parts with the still picture, and no buttons.
pub(in crate::ui::hud) fn spawn_a2(commands: &mut Commands, root: Entity, layout: &StockLayout, view: Option<&ActionView>) -> bool {
    spawn(commands, root, layout, view, true).is_some()
}

