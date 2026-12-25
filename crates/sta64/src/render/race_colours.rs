//! Race colours in scripted missions (Armada II family). In a scripted mission, and only there, an object that has a
//! race is drawn in its race's colour instead of its team's: the model's team colour and the construction effect
//! (read from the executable and the hooks, static). The colour is the team colour table entry looked up by the
//! race's `name` (`sta_content::ContentDb::mission_race_colour`; under the Fleet Operations hooks and Roots most
//! playable races fall to the first entry). Skirmish and multiplayer always take the team colour, and so does
//! everything else here: marks, the radar and the selection keep the seat colour (the original's marks and radar
//! are not read as race consumers).
//!
//! A unit's race is the script's (or the producer's, where it differs) from the view's rows, else its
//! definition's, as `sta_sim::Sim::unit_race` gives it. Client-only: no simulation state changes.

use bevy::prelude::*;
use sta_core::EntityId;
use sta_sim::WorldView;

use crate::game::mission_host::MissionRun;
use crate::render::units::{FromView, TeamColour, UnitOwner};
use crate::sim_link::{ContentRes, SimEntities, SimLink};
use crate::shared::team_colours::{MapTeamColours, TeamColours, owner_hull_colour};

/// A root whose [`TeamColour`] is its race's, so it gets its team's back when the rule stops applying.
#[derive(Component, Debug, Clone, Copy)]
pub struct RaceColoured;

/// A unit's race as the sim has it: the view's row, else its definition's.
pub(crate) fn unit_race<'a>(view: &'a WorldView, content: &'a sta_content::ContentDb, id: EntityId) -> Option<&'a str> {
    let rows = &view.attrs.races;
    if let Ok(i) = rows.binary_search_by_key(&id, |r| r.0) {
        return Some(rows[i].1.as_str());
    }
    content.unit(view.unit(id)?.def).map(|d| d.race.as_str())
}

/// The colour a scripted mission draws unit `id` in for its race, `None` where its team's colour stands (see the
/// module). `mission`: a scripted mission is running.
pub(crate) fn mission_race_hull(mission: bool, view: &WorldView, content: &sta_content::ContentDb, id: EntityId) -> Option<Color> {
    if !mission {
        return None;
    }
    let [r, g, b] = content.mission_race_colour(unit_race(view, content, id)?)?.map(|c| c.to_f32());
    Some(Color::srgb(r, g, b))
}

pub(crate) fn team_hull(teams: Option<&TeamColours>, map_teams: Option<&MapTeamColours>, owner: sta_core::PlayerId) -> Color {
    if owner == sta_sim::world::NEUTRAL {
        return Color::WHITE;
    }
    owner_hull_colour(teams, map_teams, owner).unwrap_or(Color::WHITE)
}

/// Give every view unit with a race its race's colour while a scripted mission runs, and its team's back when the
/// rule stops applying. Runs after `sync_units`, which colours by owner.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply(
    mut commands: Commands,
    link: Res<SimLink>,
    content: Option<Res<ContentRes>>,
    mission: Option<Res<MissionRun>>,
    teams: Option<Res<TeamColours>>,
    map_teams: Option<Res<MapTeamColours>>,
    map: Res<SimEntities>,
    roots: Query<(&TeamColour, &UnitOwner, Has<RaceColoured>), With<FromView>>,
    tinted: Query<(Entity, &UnitOwner), With<RaceColoured>>,
) {
    let restore = |commands: &mut Commands, e: Entity, owner: sta_core::PlayerId| {
        commands.entity(e).try_insert(TeamColour(team_hull(teams.as_deref(), map_teams.as_deref(), owner))).try_remove::<RaceColoured>();
    };
    let Some(content) = content.filter(|_| mission.is_some()) else {
        for (e, owner) in &tinted {
            restore(&mut commands, e, owner.0);
        }
        return;
    };
    let view = link.curr();
    for u in &view.units {
        let Some(&e) = map.0.get(&u.id) else { continue };
        let Ok((colour, owner, had)) = roots.get(e) else { continue };
        match mission_race_hull(true, view, &content.0, u.id) {
            Some(race) if colour.0 != race || !had => {
                commands.entity(e).try_insert((TeamColour(race), RaceColoured));
            }
            Some(_) => {}
            None if had => restore(&mut commands, e, owner.0),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use sta_content::team_palette::{FLEET_OPS_PALETTE_NAMES, TEAMCOLOR_PATHS};
    use sta_core::{ContentKey, Fixed, PlayerId};
    use sta_sim::command::{Command, LocalRouter};
    use sta_sim::view::UnitFlags;
    use sta_sim::{TickOutput, UnitView, WorldSource};

    struct Still(Arc<WorldView>);
    impl WorldSource for Still {
        fn step(&mut self, _: &[Command]) -> TickOutput {
            TickOutput { view: self.0.clone(), events: Vec::new() }
        }
        fn view(&self) -> Arc<WorldView> {
            self.0.clone()
        }
    }

    const SEAT: Color = Color::srgb(0.0, 0.0, 1.0);

    fn unit(id: u32, def: ContentKey) -> UnitView {
        UnitView {
            id: EntityId(id), def, owner: PlayerId(0), pos: sta_core::Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::from_int(100); 2], shields: [[Fixed::ZERO; 2]; 4], flags: UnitFlags::default(), progress: None, crew: None,
            energy: None, autonomy: None,
        }
    }

    /// Fake content (race `fx`) under a Fleet Operations table: race `fx` is looked up to entry 1, the invented
    /// race `alt` to entry 0.
    fn content() -> (ContentRes, ContentKey) {
        let text = format!("{} = 0.25 0.25 0.25\n{} = 1 0.5 0\n", FLEET_OPS_PALETTE_NAMES[0], FLEET_OPS_PALETTE_NAMES[1]);
        let palette = sta_content::TeamPalette::from_entries(&sta_content::team_palette::parse(&text), sta_content::Profile::Fo4, Some(TEAMCOLOR_PATHS[0]));
        let db = sta_content::fake::db().with_team_palette(palette).with_race_colour_entries(vec![("fx".into(), 1), ("alt".into(), 0)]);
        let key = db.key("fx_cruiser").expect("fake cruiser");
        (ContentRes(Arc::new(db)), key)
    }

    fn mission() -> MissionRun {
        MissionRun { campaign: "c".into(), mission: 0, began: true, outcome: None, close_at: None, leaving: false, errors_seen: 0, blocked: None }
    }

    fn colour(app: &App, e: Entity) -> Color {
        app.world().get::<TeamColour>(e).expect("a team colour").0
    }

    #[test]
    fn a_raced_unit_takes_its_race_colour_only_in_a_scripted_mission() {
        let (content, cruiser) = content();
        let mut view = WorldView { units: vec![unit(1, cruiser), unit(2, ContentKey::NONE)], ..Default::default() };
        let mut app = App::new();
        app.add_systems(Update, apply);
        app.insert_resource(content);
        app.insert_resource(SimLink::new(Box::new(Still(Arc::new(view.clone()))), Box::new(LocalRouter::new()), PlayerId(0)));
        app.insert_resource(TeamColours(vec![("neutral".into(), Color::WHITE), ("seat".into(), SEAT)]));
        let raced = app.world_mut().spawn((FromView, UnitOwner(PlayerId(0)), TeamColour(SEAT))).id();
        let plain = app.world_mut().spawn((FromView, UnitOwner(PlayerId(0)), TeamColour(SEAT))).id();
        app.insert_resource(SimEntities([(EntityId(1), raced), (EntityId(2), plain)].into_iter().collect()));

        app.update();
        assert_eq!(colour(&app, raced), SEAT, "a skirmish keeps the team colour");

        app.insert_resource(mission());
        app.update();
        assert_eq!(colour(&app, raced), Color::srgb(1.0, 0.5, 0.0), "the entry its race is looked up to");
        assert_eq!(colour(&app, plain), SEAT, "an object without a race keeps its team's");

        // A script re-races the unit: its new race's entry (here the first one).
        view.attrs.races = vec![(EntityId(1), "alt".into())];
        app.world_mut().resource_mut::<SimLink>().feed(Arc::new(view.clone()));
        app.update();
        assert_eq!(colour(&app, raced), Color::srgb(0.25, 0.25, 0.25));

        // A race the race files do not name: the team colour comes back.
        view.attrs.races = vec![(EntityId(1), "nobody".into())];
        app.world_mut().resource_mut::<SimLink>().feed(Arc::new(view.clone()));
        app.update();
        assert_eq!(colour(&app, raced), SEAT);

        view.attrs.races.clear();
        app.world_mut().resource_mut::<SimLink>().feed(Arc::new(view));
        app.update();
        assert_eq!(colour(&app, raced), Color::srgb(1.0, 0.5, 0.0));
        app.world_mut().remove_resource::<MissionRun>();
        app.update();
        assert_eq!(colour(&app, raced), SEAT, "the mission over, the team colour");
        assert!(app.world().get::<RaceColoured>(raced).is_none());
    }
}
