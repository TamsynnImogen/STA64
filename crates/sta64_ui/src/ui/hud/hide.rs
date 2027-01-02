//! Takes the HUD's parts off the screen as [`HudHidden`] says, after everything else set whether they show.

use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;

use super::panels::HudRoot;
use crate::input::view_keys::HudHidden;
use crate::ui::notices::NoticeRoot;
use crate::ui::radar::{RadarRoot, RadarSquare};

/// The next picture of the screen is taken without the HUD: everything goes for this one frame.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HideForPicture(pub bool);

type Parts = Or<(With<HudRoot>, With<RadarRoot>, With<NoticeRoot>)>;

/// Hide the roots. Whoever shows them (`game::flow` and the notices) does so again in every frame of `Update`.
#[allow(clippy::type_complexity)]
pub(super) fn apply(
    hidden: Option<Res<HudHidden>>,
    picture: Option<ResMut<HideForPicture>>,
    mut parts: Query<(&mut Visibility, Has<RadarRoot>, Has<NoticeRoot>), Parts>,
    mut cursor: Query<&mut RelativeCursorPosition, Or<(With<RadarRoot>, With<RadarSquare>)>>,
    // The notices' own state while a picture has them off.
    mut notices: Local<Option<Visibility>>,
) {
    let hidden = hidden.map_or_else(HudHidden::default, |hidden| *hidden);
    let picture = picture.is_some_and(|mut picture| picture.0 && std::mem::take(&mut picture.0));
    for (mut shown, radar, notice) in &mut parts {
        if notice {
            if picture {
                *notices = Some(std::mem::replace(&mut *shown, Visibility::Hidden));
            } else if let Some(before) = notices.take() {
                *shown = before;
            }
        } else if picture || if radar { hidden.minimap() } else { hidden.panels() } {
            shown.set_if_neq(Visibility::Hidden);
        }
    }
    if hidden.minimap() {
        // The UI stops following the pointer on a hidden node: the last place would count for ever.
        for mut at in &mut cursor {
            at.set_if_neq(RelativeCursorPosition::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Panels = Or<(With<HudRoot>, With<RadarRoot>)>;

    #[test]
    fn each_step_takes_its_parts_and_a_picture_takes_all_for_one_frame() {
        let mut app = App::new();
        app.init_resource::<HudHidden>().init_resource::<HideForPicture>()
            .add_systems(Update, |mut q: Query<&mut Visibility, Panels>| q.iter_mut().for_each(|mut v| *v = Visibility::Inherited))
            .add_systems(PostUpdate, apply);
        let over = RelativeCursorPosition { cursor_over: true, normalized: Some(Vec2::ZERO) };
        let hud = app.world_mut().spawn((HudRoot, Visibility::Inherited)).id();
        let radar = app.world_mut().spawn((RadarRoot, Visibility::Inherited, over)).id();
        let notices = app.world_mut().spawn((NoticeRoot, Visibility::Inherited)).id();
        let shown = |app: &mut App| {
            app.update();
            [hud, radar, notices].map(|e| *app.world().get::<Visibility>(e).unwrap() != Visibility::Hidden)
        };
        for (state, want) in [(0, [true, true, true]), (1, [true, true, true]), (2, [false, true, true]), (3, [false, false, true])] {
            app.insert_resource(HudHidden(state));
            assert_eq!(shown(&mut app), want, "state {state}");
            assert_eq!(app.world().get::<RelativeCursorPosition>(radar).unwrap().cursor_over, state < 3);
        }
        app.insert_resource(HudHidden(0));
        app.insert_resource(HideForPicture(true));
        assert_eq!(shown(&mut app), [false; 3]);
        assert_eq!(shown(&mut app), [true; 3]);
    }
}
