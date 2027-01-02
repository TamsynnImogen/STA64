//! Player input: selection and orders (docs/WORKPLAN.md, UI lane).
//!
//! Input never touches the sim. It writes [`Selection`](crate::sim_link::Selection)
//! and pushes commands into [`CommandQueue`](crate::sim_link::CommandQueue);
//! the sim link stamps and routes them. Systems run in `GameSet::Input`.

pub mod camera_cinematic;
pub mod camera_tactical;
pub mod context;
pub mod hover;
pub mod hover_pick;
pub mod input_map;
pub mod map_keys;
pub mod orders;
pub mod right_drag;
pub mod more_picks;
pub mod rules;
pub mod select;
pub mod view_keys;
pub mod where_point;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

/// The cursor and the ray under it, if the window has a cursor.
fn cursor_ray(window: &Window, cam: (&Camera, &GlobalTransform)) -> Option<(Vec2, Ray3d)> {
    let c = window.cursor_position()?;
    cam.0.viewport_to_world(cam.1, c).ok().map(|r| (c, r))
}

/// The map camera and the primary window, as one system parameter.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Pointer<'w, 's> {
    window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    camera: Query<'w, 's, (&'static Camera, &'static GlobalTransform), crate::shared::camera::MainCamera>,
}

impl Pointer<'_, '_> {
    /// The camera, and the cursor with its ray.
    fn get(&self) -> Option<((&Camera, &GlobalTransform), Vec2, Ray3d)> {
        let (window, cam) = (self.window.single().ok()?, self.camera.single().ok()?);
        let (cursor, ray) = cursor_ray(window, cam)?;
        Some((cam, cursor, ray))
    }
}

/// Whether the order point's square and posts are drawn: nothing else has the map's input. While the in-game menu
/// or a mission window is over the match, the chat box is open or the editor is on, the input systems rest and the
/// point stands where it was; its marks go until they run again (STA64's own gate: the point is not tracked then).
pub(crate) fn order_point_shown(
    menu: Option<Res<crate::shared::run::InGameMenu>>,
    window: Option<Res<crate::shared::run::MissionWindow>>,
    entry: Option<Res<crate::shared::text_entry::CheatInput>>,
    editor: Option<Res<crate::shared::run::EditorOpen>>,
) -> bool {
    crate::shared::run::menu_closed(menu, window) && crate::shared::text_entry::game_input_free(entry) && crate::shared::run::play_mode(editor)
}

/// Registers selection and orders.
pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<crate::ui::cursor::WantedCursor>()
            .init_resource::<select::Drag>()
            .init_resource::<crate::shared::selection::ControlGroups>()
            .init_resource::<crate::shared::keys::KeyBindings>()
            .init_resource::<select::MaxSelection>()
            .add_message::<select::CameraFocus>()
            .add_message::<crate::ui::radar::RadarClick>()
            .init_resource::<crate::shared::selection::OrderTargets>()
            .init_resource::<orders::Aim>()
            .init_resource::<where_point::WherePoint>()
            .init_resource::<where_point::OrderRings>()
            .init_resource::<crate::shared::selection::WaypointPath>()
            .init_resource::<right_drag::OverviewDrag>()
            .init_resource::<input_map::DoubleClicks>()
            .init_resource::<view_keys::HudHidden>()
            // The input map's double-click channels follow the mouse buttons as the input systems left them.
            .add_systems(PreUpdate, input_map::track_double_clicks.after(bevy::input::InputSystems))
            .add_systems(Update, (right_drag::load, right_drag::collect).chain()
                .in_set(crate::app::GameSet::Input).in_set(crate::app::InputStep::Drag).before(orders::order))
            .add_systems(Startup, select::spawn_select_box)
            // The order point's square and posts: gizmos, in no set (they read resources only).
            .add_systems(PostUpdate, (where_point::draw.run_if(order_point_shown), where_point::draw_rings)
                .distributive_run_if(resource_exists::<bevy::gizmos::config::GizmoConfigStore>)
                .distributive_run_if(not(resource_exists::<crate::shared::run::MenuSceneOpen>)))
            .add_systems(Update, (
                // A key that asks for a place moves the camera in the next frame, after this frame's click was aimed.
                select::follow_focus.before_weak(crate::app::InputStep::Orders),
                orders::aim,
            ).in_set(crate::app::GameSet::Input))
            .add_systems(Update, select::inherit_built_ship_group.in_set(crate::app::GameSet::Input).in_set(crate::app::InputStep::Drag)
                .run_if(resource_exists::<crate::sim_link::SimLink>)
                .before(select::select_keys))
            // On the start edge of a cutscene: cancel a drag and an armed placement (it is not in the chain below: it needs no link).
            .add_systems(Update, select::cancel_on_cutscene_start.in_set(crate::app::GameSet::Input).in_set(crate::app::InputStep::DropOnCutscene))
            .add_systems(
                Update,
                (
                    // Not while a cutscene runs: nothing is selected, ordered or acknowledged
                    // (an existing selection is kept, inert, and works again afterwards).
                    select::select_keys.run_if(not(crate::shared::run::cutscene_running)),
                    view_keys::view_keys.run_if(not(crate::shared::run::cutscene_running)),
                    // Selection decides ownership on press so a map-origin drag can finish over the HUD.
                    select::select.run_if(not(crate::shared::run::cutscene_running)),
                    // The order point after the selection (a new selection resets its kept height) and
                    // before the orders that go to it.
                    where_point::track,
                    orders::order.run_if(not(crate::shared::run::cutscene_running)),
                    orders::radar_order,
                    orders::prune_targets,
                    context::cursor,
                )
                    .chain()
                    .in_set(crate::app::GameSet::Input)
                    .in_set(crate::app::InputStep::Orders)
                    .distributive_run_if(resource_exists::<crate::sim_link::SimLink>)
                    // The front end's scene links a sim of ships for show: a click on a menu
                    // button (or the backdrop) must not select or order them.
                    .distributive_run_if(not(resource_exists::<crate::shared::run::MenuSceneOpen>))
                    // The in-game menu (UI-34) is over the match: nothing under it takes a click or a key.
                    .distributive_run_if(crate::shared::run::menu_closed)
                    .distributive_run_if(crate::ui::hud::avatar_choice_closed)
                    .distributive_run_if(crate::shared::text_entry::game_input_free)
                    .distributive_run_if(crate::shared::run::play_mode)
                    .distributive_run_if(not(in_state(crate::app::AppState::Loading)))
                    .after(orders::aim)
                    .after(crate::app::InputStep::EditorKey),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim_link::{SimLink, SimLinkPlugin};
    use sta_sim::command::LocalRouter;
    use sta_sim::{PlayerId, Sim};

    /// The match's link goes while the input systems are between two of them (the
    /// menu scene's `close` and the map's `rebuild` remove it with commands, in the
    /// same frame): a run condition checked once for the whole chain would let the
    /// rest run without it and panic on the missing resource.
    #[test]
    fn the_link_going_mid_chain_skips_the_rest() {
        let mut app = App::new();
        app.set_error_handler(bevy::ecs::error::panic)
            .add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>();
        crate::app::configure_sets(&mut app);
        app.add_plugins((SimLinkPlugin, InputPlugin))
            .insert_resource(crate::clock::AnimClock::new(crate::clock::ClockMode::Wall, 0))
            .insert_resource(SimLink::new(Box::new(Sim::new(1)), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_systems(
                Update,
                (|mut commands: Commands| commands.remove_resource::<SimLink>()).after(orders::aim).before(orders::prune_targets),
            );
        app.update();
        app.update();
        assert!(!app.world().contains_resource::<SimLink>());
    }

    /// The order point's marks go while the menu, a mission window, the chat box or the editor has the input.
    #[test]
    fn the_order_point_is_not_marked_while_something_else_has_the_input() {
        use bevy::ecs::system::RunSystemOnce;
        use crate::shared::run::{EditorOpen, InGameMenu, MissionWindow};
        use crate::shared::text_entry::CheatInput;
        let shown = |world: &mut World| world.run_system_once(order_point_shown).unwrap();
        let mut world = World::new();
        assert!(shown(&mut world), "nothing in the way");
        world.insert_resource(InGameMenu::default());
        world.insert_resource(MissionWindow::default());
        world.insert_resource(CheatInput::default());
        assert!(shown(&mut world), "all closed");
        world.resource_mut::<InGameMenu>().open = true;
        assert!(!shown(&mut world), "the in-game menu");
        world.resource_mut::<InGameMenu>().open = false;
        world.resource_mut::<MissionWindow>().0 = true;
        assert!(!shown(&mut world), "a mission window");
        world.resource_mut::<MissionWindow>().0 = false;
        world.resource_mut::<CheatInput>().open = true;
        assert!(!shown(&mut world), "the chat box");
        world.resource_mut::<CheatInput>().open = false;
        assert!(shown(&mut world));
        world.insert_resource(EditorOpen);
        assert!(!shown(&mut world), "the editor");
    }
}
