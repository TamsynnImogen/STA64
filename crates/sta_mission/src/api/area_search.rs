//! The counts and nearest searches the mod-facing mission calls share between Armada I and
//! Armada II (#2028, B7a): counts round a path point or inside a path rectangle, and the
//! nearest object, vehicle, starbase and yard. No stock mission calls them.
//!
//! Rules (read from the executables, static; the Fleet Operations 3.2.7, Evolution and Roots
//! bodies are the stock Armada II ones; nothing measured in game):
//!
//! - Every search walks the live (not dying) objects of the world, of any type, unless a rule
//!   below narrows it. Ties go to the object met first (ascending id here).
//! - **Counts** filter by real team (a negative team any), by ODF and by distance in the ground
//!   plane (x and z): a circle of radius `r` (`r` negative: any distance) or the axis-aligned
//!   rectangle two path points span, edges included. A derelict craft or station is not
//!   counted. With a viewing team the object must be in that team's own scan; with the
//!   `perceived` flag and a team, the perceived team must match as well as the real one.
//! - The **nearest object** and **nearest vehicle** searches measure in the ground plane and
//!   have no team, ODF, sight or derelict filter. A vehicle carries the engine's craft type
//!   bit: in Armada II every Craft (ships, stations, `planet`-class planets, mine arrays); in
//!   Armada I a ship (the bit's members are not read there).
//! - The **nearest starbase** and **nearest yard** searches measure in 3D. The yard search
//!   needs the team (it is also the viewing team: a negative team finds nothing), skips
//!   derelicts unless asked not to, and the repair form keeps yards whose class repairs ships
//!   (in the Armada II family starbases too, when their ODF makes them repair).

use std::collections::BTreeSet;

use sta_core::{EntityId, PlayerId};
use sta_sim::view::UnitView;
use sta_sim::world::EntityKind;

use super::a2::conditions::derelict;
use super::search::{stem, unfinished_named};
use super::{Ctx, dist, ground_dist, pos_f64};

/// How a count tests the ODF.
#[derive(Clone, Copy)]
pub(crate) enum OdfTest<'a> {
    /// `None` (a null name) counts every object; a name counts the objects of that ODF.
    Is(Option<&'a str>),
    /// Counts the objects that are not of that ODF; `None` (a null name) matches no object,
    /// so every object counts (`CountUnitsInRectangle2`).
    IsNot(Option<&'a str>),
}

/// Where a count looks, in the ground plane.
#[derive(Clone, Copy)]
pub(crate) enum Area {
    /// Round a point; a negative radius is any distance.
    Circle { centre: (f64, f64, f64), radius: f64 },
    /// The rectangle two points span (x and z, edges included).
    Rect { a: (f64, f64, f64), b: (f64, f64, f64) },
}

impl Area {
    fn holds(&self, p: (f64, f64, f64)) -> bool {
        match *self {
            Area::Circle { centre, radius } => radius < 0.0 || ground_dist(centre, p) <= radius,
            Area::Rect { a, b } => {
                let within = |v: f64, x: f64, y: f64| x.min(y) <= v && v <= x.max(y);
                within(p.0, a.0, b.0) && within(p.2, a.2, b.2)
            }
        }
    }
}

/// One count's filters.
pub(crate) struct Count<'a> {
    pub area: Area,
    /// `None`: any team.
    pub team: Option<PlayerId>,
    pub odf: OdfTest<'a>,
    /// Only objects in this set (a viewing team's own scan).
    pub seen: Option<&'a BTreeSet<EntityId>>,
    /// With a team: the perceived team must be that team too.
    pub perceived: bool,
}

/// A craft or station (with no content, a unit counts as a craft).
pub(crate) fn crewed(c: &Ctx, u: &UnitView) -> bool {
    !derelict::fixture(c, u)
}

/// A ship (with no content, a unit counts as one).
pub(crate) fn ship(c: &Ctx, u: &UnitView) -> bool {
    c.def(u).is_none_or(|d| EntityKind::of_def(d) == EntityKind::Craft)
}

/// Whether `u` is an object of the ODF `name` (case and a trailing `.odf` ignored); an empty
/// name, or a building not finished yet, is no object of a named ODF.
fn of_odf(c: &Ctx, u: &UnitView, name: &str) -> bool {
    !name.is_empty() && stem(&c.odf_name(u)).eq_ignore_ascii_case(stem(name)) && !unfinished_named(u, Some(name))
}

/// The number of objects `q` counts.
pub(crate) fn count(c: &Ctx, q: &Count) -> usize {
    c.view
        .units
        .iter()
        .filter(|u| c.alive(u.id).is_some() && !(crewed(c, u) && derelict::latched(u)))
        .filter(|u| q.team.is_none_or(|t| u.owner == t && (!q.perceived || c.view.perceived_owner(u.id) == Some(t))))
        .filter(|u| q.seen.is_none_or(|s| s.contains(&u.id)))
        .filter(|u| match q.odf {
            OdfTest::Is(None) => true,
            OdfTest::Is(Some(name)) => of_odf(c, u, name),
            OdfTest::IsNot(name) => !name.is_some_and(|name| of_odf(c, u, name)),
        })
        .filter(|u| q.area.holds(pos_f64(u.pos)))
        .count()
}

/// The first of the nearest by `measure` among `units`, strictly nearer replacing.
fn first_nearest<'c>(units: impl Iterator<Item = &'c UnitView>, measure: impl Fn(&UnitView) -> f64) -> Option<EntityId> {
    units
        .fold(None, |best: Option<(f64, EntityId)>, u| {
            let d = measure(u);
            match best {
                Some((b, _)) if d >= b => best,
                _ => Some((d, u.id)),
            }
        })
        .map(|(_, id)| id)
}

/// `GetNearestObject` and `GetNearestVehicle` round `at`, among the objects `keep` accepts,
/// leaving out `exclude`: ground-plane distance, no team, ODF, sight or derelict filter.
pub(crate) fn nearest_object(c: &Ctx, at: (f64, f64, f64), exclude: EntityId, keep: impl Fn(&UnitView) -> bool) -> Option<EntityId> {
    let units = c.view.units.iter().filter(|u| u.id != exclude && c.alive(u.id).is_some() && keep(u));
    first_nearest(units, |u| ground_dist(at, pos_f64(u.pos)))
}

/// `GetNearestStarbase`: the nearest live starbase of `team` (`None` any) in 3D; the object
/// searched round is not left out, nor are derelicts.
pub(crate) fn nearest_starbase(c: &Ctx, at: (f64, f64, f64), team: Option<PlayerId>) -> Option<EntityId> {
    let units = c
        .view
        .units
        .iter()
        .filter(|u| c.alive(u.id).is_some() && team.is_none_or(|t| u.owner == t))
        .filter(|u| c.def(u).is_some_and(|d| d.class.0 == "starbase"));
    first_nearest(units, |u| dist(at, pos_f64(u.pos)))
}

/// The nearest yard (`GetNearestShipyard` / `GetNearestRepairFacility`) in 3D: of `team`, in
/// `team`'s own scan (`team` `None`: nothing is found, as the engine tests a sight bit no team
/// sets), a derelict only with `derelict_ok`, and with `repair_only` a class that repairs ships.
/// In the Armada II family the repair search's list holds the starbases too, which repair only
/// when their ODF says so (read from the executable, static); Armada I's list is not read for
/// starbases, so it keeps the yards.
pub(crate) fn nearest_yard(c: &Ctx, at: (f64, f64, f64), team: Option<PlayerId>, repair_only: bool, derelict_ok: bool) -> Option<EntityId> {
    let team = team?;
    let (db, seen) = (c.content.as_deref()?, c.scanned_ids(team));
    let starbases = repair_only && db.profile() != sta_content::Profile::Sta1Classic;
    let units = c
        .view
        .units
        .iter()
        .filter(|u| c.alive(u.id).is_some() && u.owner == team && seen.contains(&u.id))
        .filter(|u| derelict_ok || !derelict::latched(u))
        .filter(|u| {
            c.def(u).is_some_and(|d| {
                (matches!(d.class.0.as_str(), "shipyard" | "buildyard") || (starbases && d.class.0 == "starbase"))
                    && (!repair_only || d.is_repair_facility(db.profile()))
            })
        });
    first_nearest(units, |u| dist(at, pos_f64(u.pos)))
}

/// `FindGameEvent(name)`: the event's id (the number of its first block in the install's events
/// file, every block counted), or 0 for a null, empty or unknown name, which is also the first
/// event's id.
pub(crate) fn game_event(c: &Ctx, name: Option<&str>) -> i64 {
    name.zip(c.content.as_deref()).and_then(|(name, db)| db.game_event_id(name)).map_or(0, |id| id as i64)
}

/// A small Armada II world for the search tests of both games.
#[cfg(test)]
pub(crate) mod test_world {
    use std::sync::Arc;

    use sta_content::{ContentDb, MapDef, Profile, UnitDef};
    use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
    use sta_sim::{Sim, WorldSource};
    use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use sta_sim::view::WorldView;

    use crate::api::MissionConfig;
    use crate::runtime::MissionRuntime;

    /// Content: `boat` (a ship), `base` (a starbase), `yard` (a shipyard that repairs),
    /// `dock` (a shipyard that does not), `drydock` (a starbase that repairs), `rock` (a moon), `orb` (a `planet`-class Craft), and the game events `Quiet`, `Alpha`.
    pub(crate) fn db() -> ContentDb {
        let crewed = |name: &str, class: &str| {
            let mut d = UnitDef::new(name, class);
            d.hull = Fixed::from_int(100);
            d.crew = Fixed::from_int(10);
            d
        };
        let mut dock = crewed("dock", "shipyard");
        dock.repair.repair_facility = Some(false);
        let mut drydock = crewed("drydock", "starbase");
        drydock.repair.repair_facility = Some(true);
        ContentDb::builder()
            .profile(Profile::Sta2Classic)
            .unit(crewed("boat", "craft"))
            .unit(crewed("base", "starbase"))
            .unit(crewed("yard", "shipyard"))
            .unit(dock)
            .unit(drydock)
            .unit(UnitDef::new("rock", "moon"))
            .unit(crewed("orb", "planet"))
            .build()
            .unwrap()
            .with_game_events(vec!["Quiet".into(), "Alpha".into()])
    }

    /// The world of `units` (`odf`, player, position), their ids in that order.
    pub(crate) fn world(units: &[(&str, u8, [f32; 3])]) -> (Arc<ContentDb>, WorldView, Vec<EntityId>) {
        let db = Arc::new(db());
        let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
        let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() };
        let mut sim = Sim::from_setup(&setup);
        let ids = units
            .iter()
            .map(|(odf, owner, at)| sim.spawn_def(db.key(odf).unwrap(), PlayerId(*owner), Vec3::from_f32(*at), (Fixed::ONE, Fixed::ZERO)).unwrap())
            .collect();
        (db, (*sim.view()).clone(), ids)
    }

    /// A runtime over `view` with the ids bound as `u1`, `u2`, ... and `A2.paths.P` set to `path`.
    pub(crate) fn runtime(db: Arc<ContentDb>, view: WorldView, ids: &[EntityId], path: &[[f32; 3]]) -> MissionRuntime {
        let cfg = MissionConfig { content: Some(db), view: Some(view), ..MissionConfig::default() };
        let rt = MissionRuntime::from_source_with("searches.lua", "", 3, cfg);
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        let names: String = ids.iter().enumerate().map(|(i, id)| format!("u{} = {}; ", i + 1, id.0)).collect();
        let points: Vec<String> = path.iter().map(|p| format!("{{x={},y={},z={}}}", p[0], p[1], p[2])).collect();
        rt.eval::<()>(&format!("{names} A2.paths.P = {{ {} }}", points.join(", "))).unwrap();
        rt
    }

    /// Make unit `id` derelict in `view` (crew under one of a positive maximum).
    pub(crate) fn derelict(view: &mut WorldView, id: EntityId) {
        view.units.iter_mut().find(|u| u.id == id).unwrap().crew = Some([Fixed::ZERO, Fixed::from_int(10)]);
    }
}
