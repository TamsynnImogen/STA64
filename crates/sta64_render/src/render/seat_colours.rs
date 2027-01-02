//! Seat colours a mission script wrote (`player.color`, #2028 H1): simulation state
//! (`AppearanceView::seat_colours`), so every peer draws the same colour. The seat's palette entry takes the
//! colour, unclamped, so hulls, marks, the radar and every other reader of [`TeamColours`] follow it; the
//! units of a changed seat take their colour again. The original writes both the team colour and the
//! minimap colour (read from the loader source, static); STA64's palette has one entry per seat for both.
//! An Armada I map's own team table ([`crate::shared::team_colours::MapTeamColours`]) still wins where it applies: no
//! Armada I mission writes seat colours.
//!
//! The palette as it was before the first write is kept and comes back when the match ends or another
//! one loads, unless the match's own palette backup has already been put back.

use bevy::prelude::*;
use sta_core::{Fixed, PlayerId};

use crate::render::units::{MarkColour, TeamColour, UnitOwner};
use crate::sim_link::SimLink;
use crate::shared::team_colours::{MapTeamColours, TeamColours, owner_hull_colour, owner_mark_colour};

#[derive(Resource, Default)]
pub(crate) struct ScriptSeatColours {
    /// The palette before the first script colour of this match.
    base: Option<TeamColours>,
    /// The palette this module last wrote.
    written: Option<TeamColours>,
    /// The rows that palette carries.
    applied: Vec<(PlayerId, [Fixed; 3])>,
}

fn colour(rgb: [Fixed; 3]) -> Color {
    let [r, g, b] = rgb.map(|c| c.to_f32());
    Color::srgb(r, g, b)
}

fn apply(
    mut commands: Commands,
    link: Res<SimLink>,
    palette: Option<ResMut<TeamColours>>,
    map_teams: Option<Res<MapTeamColours>>,
    mut state: ResMut<ScriptSeatColours>,
    units: Query<(Entity, &UnitOwner), With<TeamColour>>,
) {
    let rows = &link.curr().appearance.seat_colours;
    if *rows == state.applied {
        return;
    }
    let Some(mut palette) = palette else { return };
    let base = state.base.get_or_insert_with(|| palette.clone()).clone();
    let mut next = base;
    for &(seat, rgb) in rows {
        if seat.is_player() {
            next.set_seat_colour(seat, colour(rgb));
        }
    }
    let changed = |seat: PlayerId| {
        let was = state.applied.iter().find(|r| r.0 == seat).map(|r| r.1);
        let now = rows.iter().find(|r| r.0 == seat).map(|r| r.1);
        was != now
    };
    for (e, owner) in &units {
        if changed(owner.0) {
            let hull = owner_hull_colour(Some(&next), map_teams.as_deref(), owner.0).unwrap_or(Color::WHITE);
            let mark = owner_mark_colour(Some(&next), map_teams.as_deref(), owner.0).unwrap_or(Color::WHITE);
            commands.entity(e).insert((TeamColour(hull), MarkColour(mark)));
        }
    }
    *palette = next.clone();
    state.written = Some(next);
    state.applied = rows.clone();
}

/// The palette before the match's script colours comes back, unless something else (the match's own
/// palette backup) has replaced the one written here.
fn reset(mut commands: Commands, palette: Option<Res<TeamColours>>, mut state: ResMut<ScriptSeatColours>) {
    let state = std::mem::take(&mut *state);
    if let (Some(base), Some(written)) = (state.base, state.written)
        && palette.as_deref() == Some(&written)
    {
        commands.insert_resource(base);
    }
}

pub(crate) fn build(app: &mut App) {
    use crate::app::{AppState, GameSet};
    app.init_resource::<ScriptSeatColours>()
        .add_systems(OnEnter(AppState::Loading), reset)
        .add_systems(OnEnter(AppState::FrontEnd), reset)
        .add_systems(Update, apply.in_set(GameSet::Interpolate).before(crate::render::units::sync_units).run_if(resource_exists::<SimLink>));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use sta_sim::command::{Command, LocalRouter};
    use sta_sim::{TickOutput, WorldSource, WorldView};

    struct Still(Arc<WorldView>);
    impl WorldSource for Still {
        sta_sim::stateless_source!();
        fn step(&mut self, _: &[Command]) -> TickOutput {
            TickOutput { view: self.0.clone(), events: Vec::new() }
        }
        fn view(&self) -> Arc<WorldView> {
            self.0.clone()
        }
    }

    fn palette() -> TeamColours {
        TeamColours(vec![("empty".into(), Color::WHITE), ("seat1".into(), Color::srgb(0.0, 0.0, 1.0)), ("seat2".into(), Color::srgb(0.0, 1.0, 0.0))])
    }

    fn view(rows: Vec<(PlayerId, [Fixed; 3])>) -> Arc<WorldView> {
        let mut v = WorldView::default();
        v.appearance.seat_colours = rows;
        Arc::new(v)
    }

    #[test]
    fn a_script_seat_colour_recolours_the_palette_and_the_seats_units_and_goes_with_the_match() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin).init_state::<crate::app::AppState>();
        crate::app::configure_sets(&mut app);
        build(&mut app);
        app.insert_resource(palette());
        app.insert_resource(SimLink::new(Box::new(Still(view(Vec::new()))), Box::new(LocalRouter::new()), PlayerId(0)));
        let ours = app.world_mut().spawn((UnitOwner(PlayerId(0)), TeamColour(Color::srgb(0.0, 0.0, 1.0)))).id();
        let theirs = app.world_mut().spawn((UnitOwner(PlayerId(1)), TeamColour(Color::srgb(0.0, 1.0, 0.0)))).id();
        app.update();
        assert_eq!(app.world().resource::<TeamColours>().0, palette().0, "no script colour, no change");

        let orange = [Fixed::ONE, Fixed::from_f64(0.5), Fixed::ZERO];
        app.world_mut().resource_mut::<SimLink>().feed(view(vec![(PlayerId(0), orange)]));
        app.update();
        let drawn = Color::srgb(1.0, 0.5, 0.0);
        assert_eq!(app.world().resource::<TeamColours>().owner_colour(PlayerId(0)), Some(drawn));
        assert_eq!(app.world().get::<TeamColour>(ours).map(|c| c.0), Some(drawn));
        assert_eq!(app.world().get::<MarkColour>(ours).map(|c| c.0), Some(drawn));
        assert_eq!(app.world().get::<TeamColour>(theirs).map(|c| c.0), Some(Color::srgb(0.0, 1.0, 0.0)), "other seats keep theirs");
        assert!(app.world().get::<MarkColour>(theirs).is_none(), "and are not touched");
        // The radar's blips take the seat's mark colour from the palette (`ui/radar.rs`).
        assert_eq!(owner_mark_colour(Some(app.world().resource::<TeamColours>()), None, PlayerId(0)), Some(drawn));

        // Back at the front end the match's link is gone (`game::flow::clear_match`).
        app.world_mut().remove_resource::<SimLink>();
        app.world_mut().resource_mut::<NextState<crate::app::AppState>>().set(crate::app::AppState::FrontEnd);
        app.update();
        app.update();
        assert_eq!(app.world().resource::<TeamColours>().0, palette().0, "the palette before the match comes back");
    }
}
