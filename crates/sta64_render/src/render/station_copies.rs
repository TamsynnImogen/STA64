//! #2244: last-seen copies of stations.
//!
//! Rule (Armada I, Armada II, Fleet Operations 3 and 4 and Roots alike; read from the executables, static; the Fleet
//! Operations hooks and Roots' engine leave it as Armada II has it): when a station the local player's side had in
//! sight at the last update is not in sight now, the engine keeps a still copy of it where it stood, with the team it
//! had then. The copy goes when the station itself is in sight again or when the cell at the copy's place is in sight
//! (also when the station is gone by then: a station destroyed out of sight leaves its copy until its spot is seen).
//! In the original one mask decides both what the side sees and whether the copy's place is in sight. In STA64 one rule
//! does (#2484): the copy's spot is in sight when the sim's own sight test covers it (`render::fog::circle_in_sight`,
//! the sensor pass's discs on the same view the stations come from), so a station the sim has out of sight has its spot
//! out of sight too, and the copy stays exactly until the sim would show a station there. A station that leaves the
//! view while its spot is in sight (destroyed in sight, or out of the view for another reason) leaves no copy; one gone
//! while its spot is out of sight (it left sight and died between two drawn updates) leaves one from its last in-sight
//! spot. With the fog lifted (the match option, a cheat), a spot is also in sight on explored ground, as the original
//! counts explored cells with the fog off. Mobile ships never get one. The copies are drawn with
//! the game's ghost lighting material in place of each mesh's own and the team colour times the team factor
//! (`fog_objects::ghost_team_factor`, `hulls` shader). Not in a cutscene, where no copy is drawn and none is made or
//! dropped. The Native profile keeps no copies (an STA64 profile with no original to follow).
//!
//! Where the memory lives (STA64's design): it is the local side's view of the match, like the fog grid it is derived
//! from, so it is client state, rebuilt each update from the sim's view and the client's fog grid, never fed back into
//! the sim or the mission scripts. A replay drawn through the same seat's eyes makes the same copies. A saved game
//! carries the copies in the client's record, as the originals save them (read from the executables, static):
//! [`SavedCopies`] reads them, [`StationCopies::import`] puts them back, with the assimilated look each had. The stations in sight at the save are not in
//! it: the first update after the load sees them again.

use std::collections::BTreeMap;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sta_sim::{ContentKey, EntityId, Fixed, PlayerId};

use crate::render::units::{CrewState, HullShare, SystemsOff};

/// Where a station was last seen and whose it was then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// The sim's XZ plane, in the sim's own numbers, so the sight test gives the sim's answer.
    pub pos: (Fixed, Fixed),
    pub owner: PlayerId,
    /// How far from its middle it is seen (`FogGrid::edge_radius`); zero for one its middle decides.
    pub edge: Fixed,
    /// Its class.
    pub def: ContentKey,
    /// How far it was built; `None` for a finished one.
    pub progress: Option<Fixed>,
}

/// What the memory did in one update: the stations that became copies and the copies that went.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Step {
    pub made: Vec<EntityId>,
    pub dropped: Vec<EntityId>,
}

/// The local side's memory of the stations it has seen: those in sight at the last update and the copies kept.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StationMemory {
    in_sight: BTreeMap<EntityId, Spot>,
    /// Each copy's spot.
    copies: BTreeMap<EntityId, Spot>,
}

impl StationMemory {
    /// One update. `now`: the stations (and only stations) in the local side's sight now, with their spot;
    /// `circle_in_sight`: whether any part of a circle is in the side's sight now, by the rule that decided `now`. A
    /// station is lost with its whole circle; its copy goes with the point it stands on.
    pub fn step(&mut self, now: BTreeMap<EntityId, Spot>, circle_in_sight: impl Fn((Fixed, Fixed), Fixed) -> bool) -> Step {
        let mut step = Step::default();
        for (&id, &spot) in &self.in_sight {
            if !now.contains_key(&id) && !circle_in_sight(spot.pos, spot.edge) {
                // A station in sight at the last update had no copy (in sight, it dropped any).
                self.copies.insert(id, spot);
                step.made.push(id);
            }
        }
        self.in_sight = now;
        let in_sight = &self.in_sight;
        self.copies.retain(|id, spot| {
            let keep = !in_sight.contains_key(id) && !circle_in_sight(spot.pos, Fixed::ZERO);
            if !keep {
                step.dropped.push(*id);
            }
            keep
        });
        step
    }

    /// The copy kept for `id`, if any.
    pub fn copy(&self, id: EntityId) -> Option<Spot> {
        self.copies.get(&id).copied()
    }

    /// Keep a copy a save had.
    pub fn keep(&mut self, id: EntityId, spot: Spot) {
        self.copies.insert(id, spot);
    }

    pub fn copies(&self) -> impl Iterator<Item = (EntityId, Spot)> + '_ {
        self.copies.iter().map(|(id, s)| (*id, *s))
    }
}

/// The local side's station memory and the entities that draw its copies. Reset when the local player or the game
/// the link runs changes ([`SimLink::game`](crate::sim_link::SimLink::game)) and when the match ends.
#[derive(Resource, Debug, Default)]
pub struct StationCopies {
    pub memory: StationMemory,
    /// The copy entity of each kept copy: the station's own drawing, taken out of the live view.
    pub entities: BTreeMap<EntityId, Entity>,
    /// The player the memory belongs to.
    pub player: Option<PlayerId>,
    /// The game it belongs to ([`SimLink::game`](crate::sim_link::SimLink::game)).
    pub game: Option<u64>,
    /// The copies of a loaded save, until the next update draws them (`units::keep_station_copies`).
    pub import: Option<Vec<CopyRecord>>,
}

/// A last-seen copy as a save keeps it: what the memory knows of it and how it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CopyRecord {
    pub id: EntityId,
    pub spot: Spot,
    pub translation: Vec3,
    pub rotation: Quat,
    pub hull: f32,
    pub systems: u8,
    pub crew: CrewState,
    /// Whether it was drawn with the assimilated look (`units::assimilated`): the race a captured station had when it
    /// was last seen, which its class does not say. `None`: as its class's race has it.
    pub assimilated: Option<bool>,
}

/// The copies a save writes.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct SavedCopies<'w, 's> {
    copies: Option<Res<'w, StationCopies>>,
    drawn: Query<'w, 's, (&'static Transform, Option<&'static HullShare>, Option<&'static SystemsOff>, Option<&'static CrewState>, Option<&'static crate::render::units::assimilated::Assimilated>)>,
}

impl SavedCopies<'_, '_> {
    /// Every copy kept, in id order; those of a load no update has drawn yet as that load gave them.
    pub fn records(&self) -> Vec<CopyRecord> {
        let Some(copies) = self.copies.as_deref() else { return Vec::new() };
        if let Some(waiting) = &copies.import {
            return waiting.clone();
        }
        copies
            .memory
            .copies()
            .filter_map(|(id, spot)| {
                let (at, hull, systems, crew, look) = self.drawn.get(*copies.entities.get(&id)?).ok()?;
                Some(CopyRecord {
                    id,
                    spot,
                    translation: at.translation,
                    rotation: at.rotation,
                    hull: hull.map_or(1.0, |h| h.0),
                    systems: systems.map_or(0, |s| s.0),
                    crew: crew.copied().unwrap_or_default(),
                    assimilated: look.map(|look| look.0),
                })
            })
            .collect()
    }
}

/// Marks the root of a last-seen copy (the station's own drawing, no longer a [`SimEntity`](crate::sim_link::SimEntity)):
/// it stays where it was, as it was, until the memory drops it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StationCopy(pub EntityId);

/// Whether a profile keeps last-seen copies of stations: every game's (read from the executables, static), not the
/// Native profile's.
pub fn profile_keeps_copies(profile: sta_content::Profile) -> bool {
    profile.is_original_game()
}

/// The light of a copy: the game's ghost lighting material where the hull shader draws it (the Stock look, with a
/// material from `light.odf`), else this factor on the copy's light (interim, as rocks without the keys).
pub fn copy_light() -> crate::render::fog_objects::GhostLight {
    crate::render::fog_objects::GhostLight::material(crate::render::fog_objects::ghost::INTERIM_LINEAR)
}

/// A copy is a still picture: the animation, emitter and construction components under it are taken off once, so
/// nothing under it moves, plays, smokes or builds on (its parts keep the pose and reveal they had). Runs on new
/// copies and, a few times a second, over all of them (a model part can arrive after the copy was made). The copy of
/// an unfinished station keeps its construction components: its progress stands still (`ConstructionPreview`), so
/// they hold the reveal it had, also on a copy a load draws afresh.
#[allow(clippy::type_complexity)]
pub fn freeze_copies(
    mut commands: Commands,
    copies: Query<(Entity, Ref<StationCopy>, Has<crate::render::construction::ConstructionPreview>)>,
    children: Query<&Children>,
    moving: Query<
        (),
        Or<(
            With<crate::render::model_scene::NodeAnim>,
            With<crate::render::anim::EventAnim>,
            With<crate::render::particles::Emitter>,
            With<crate::render::construction::ConstructionPart>,
        )>,
    >,
    mut frame: Local<u32>,
) {
    *frame = frame.wrapping_add(1);
    let sweep = frame.is_multiple_of(15);
    for (root, fresh, unfinished) in &copies {
        if !(sweep || fresh.is_added()) {
            continue;
        }
        for d in children.iter_descendants(root) {
            if moving.contains(d) {
                commands.entity(d).try_remove::<(
                    crate::render::model_scene::NodeAnim,
                    crate::render::anim::EventAnim,
                    crate::render::particles::Emitter,
                )>();
                if !unfinished {
                    commands.entity(d).try_remove::<crate::render::construction::ConstructionPart>();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: PlayerId = PlayerId(2);
    const BLUE: PlayerId = PlayerId(3);

    fn at(x: f32) -> (Fixed, Fixed) {
        (Fixed::from_f64(x as f64), Fixed::ZERO)
    }

    fn spot(x: f32, owner: PlayerId) -> Spot {
        Spot { pos: at(x), owner, edge: Fixed::ZERO, def: ContentKey::NONE, progress: None }
    }

    fn sight(list: &[(u32, Spot)]) -> BTreeMap<EntityId, Spot> {
        list.iter().map(|&(id, s)| (EntityId(id), s)).collect()
    }

    const NOWHERE: fn((Fixed, Fixed), Fixed) -> bool = |_, _| false;

    #[test]
    fn a_station_that_leaves_sight_becomes_a_copy_where_it_was_last_seen() {
        let mut m = StationMemory::default();
        assert_eq!(m.step(sight(&[(7, spot(100.0, RED))]), NOWHERE), Step::default(), "in sight: no copy");
        assert_eq!(m.step(sight(&[(7, spot(150.0, RED))]), NOWHERE), Step::default());
        let s = m.step(sight(&[]), NOWHERE);
        assert_eq!(s.made, vec![EntityId(7)]);
        assert_eq!(m.copy(EntityId(7)), Some(spot(150.0, RED)), "the last spot it was seen at");
        // It stays while nothing sees it.
        assert_eq!(m.step(sight(&[]), NOWHERE), Step::default());
        assert!(m.copy(EntityId(7)).is_some());
    }

    #[test]
    fn a_station_never_in_sight_gets_no_copy() {
        let mut m = StationMemory::default();
        m.step(sight(&[]), NOWHERE);
        m.step(sight(&[]), NOWHERE);
        assert_eq!(m.copies().count(), 0);
    }

    #[test]
    fn the_copy_goes_when_its_spot_is_seen_again() {
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), NOWHERE);
        m.step(sight(&[]), NOWHERE);
        let s = m.step(sight(&[]), |p, _| p == at(100.0));
        assert_eq!(s.dropped, vec![EntityId(7)]);
        assert_eq!(m.copy(EntityId(7)), None);
        // Another spot in sight does not drop it.
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), NOWHERE);
        m.step(sight(&[]), NOWHERE);
        m.step(sight(&[]), |p, _| p == at(900.0));
        assert!(m.copy(EntityId(7)).is_some());
    }

    #[test]
    fn the_copy_goes_when_the_station_itself_is_in_sight_again() {
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), NOWHERE);
        m.step(sight(&[]), NOWHERE);
        // Seen again (its footprint, not the copy's spot): the live station is drawn and the copy goes.
        let s = m.step(sight(&[(7, spot(100.0, RED))]), NOWHERE);
        assert_eq!(s.dropped, vec![EntityId(7)]);
        assert_eq!(m.copy(EntityId(7)), None);
    }

    #[test]
    fn a_station_destroyed_while_unseen_keeps_its_copy_until_the_spot_is_seen() {
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), NOWHERE);
        m.step(sight(&[]), NOWHERE);
        // Gone from the sim: nothing the memory is told changes, the copy stays.
        m.step(sight(&[]), NOWHERE);
        assert!(m.copy(EntityId(7)).is_some());
        assert_eq!(m.step(sight(&[]), |_, _| true).dropped, vec![EntityId(7)]);
    }

    /// Gone from the view with its spot in sight (destroyed in sight): no copy.
    #[test]
    fn a_station_destroyed_in_sight_leaves_no_copy() {
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), NOWHERE);
        assert_eq!(m.step(sight(&[]), |_, _| true), Step::default());
        assert_eq!(m.copy(EntityId(7)), None);
    }

    /// A large station is lost with its whole circle, not with its middle: destroyed while only its edge is in sight it
    /// leaves no copy, and a copy it left goes with the point it stands on, not with its edge.
    #[test]
    fn a_large_station_leaves_a_copy_only_once_its_whole_circle_is_out_of_sight() {
        let large = Spot { edge: Fixed::from_int(500), ..spot(100.0, RED) };
        let edge_only = |_: (Fixed, Fixed), r: Fixed| r > Fixed::ZERO;
        let mut m = StationMemory::default();
        m.step(sight(&[(7, large)]), NOWHERE);
        assert_eq!(m.step(sight(&[]), edge_only), Step::default(), "destroyed in sight");
        m.step(sight(&[(7, large)]), NOWHERE);
        assert_eq!(m.step(sight(&[]), NOWHERE).made, vec![EntityId(7)]);
        assert_eq!(m.step(sight(&[]), edge_only), Step::default(), "its edge alone does not drop the copy");
        assert_eq!(m.step(sight(&[]), |_, _| true).dropped, vec![EntityId(7)]);
    }

    /// Left sight and destroyed between two drawn updates: the copy is made from the last in-sight spot.
    #[test]
    fn a_station_that_left_sight_and_died_between_two_updates_leaves_a_copy() {
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), NOWHERE);
        assert_eq!(m.step(sight(&[]), NOWHERE).made, vec![EntityId(7)]);
        assert_eq!(m.copy(EntityId(7)), Some(spot(100.0, RED)));
    }

    #[test]
    fn the_copy_keeps_the_team_the_station_had_when_last_seen() {
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), NOWHERE);
        m.step(sight(&[]), NOWHERE);
        // Captured out of sight: nothing the memory is told changes the copy.
        m.step(sight(&[]), NOWHERE);
        assert_eq!(m.copy(EntityId(7)).map(|s| s.owner), Some(RED));
        // Seen again under the new owner and lost again: the new team.
        m.step(sight(&[(7, spot(100.0, BLUE))]), NOWHERE);
        m.step(sight(&[]), NOWHERE);
        assert_eq!(m.copy(EntityId(7)).map(|s| s.owner), Some(BLUE));
    }

    /// #2484, against the sim: a still seer and an enemy station just outside its range, in a fog cell whose centre is
    /// inside it, so the drawn grid has the cell in sight. The sim does not show the station; by the one rule its spot
    /// is out of sight too, so the copy is kept (before, the grid's cell kept it in sight and the copy went at once or
    /// never formed). A station just inside the range is shown, and its spot is in sight: a copy there goes.
    #[test]
    fn the_sim_and_the_copy_agree_on_a_spot_just_outside_the_range_in_an_in_sight_cell() {
        use crate::render::fog::{FogGrid, circle_in_sight};
        use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        use sta_sim::{Sim, TeamId, Vec3, WorldSource};
        use std::sync::Arc;
        let seat = |id: u8, team: u8| PlayerSetup { id: PlayerId(id), team: TeamId(team), race: "fx".into(), control: Control::Idle };
        let db = Arc::new(sta_content::fake::db());
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 3,
            map: Arc::new(sta_content::fake::two_bases()),
            content: Arc::clone(&db),
            players: vec![seat(0, 0), seat(2, 1)],
            options: GameOptions::default(),
        });
        let key = |n: &str| db.key(n).unwrap();
        let range = db.unit(key("fx_cruiser")).unwrap().sensor;
        let place = |x: f32, z: f32| Vec3 { x: Fixed::from_f64(x as f64), y: Fixed::ZERO, z: Fixed::from_f64(z as f64) };
        // The grid's cells are 128 wide from the map's corner below; the seer is off the cell lattice.
        let grid_min = [-16384.0, -16384.0];
        let seer = place(-40.0, 8000.0);
        sim.spawn_def(key("fx_cruiser"), PlayerId(0), seer, (Fixed::ZERO, Fixed::ONE)).unwrap();
        // Find a spot past the range whose cell centre is inside it.
        let r = range.to_f32();
        let mut probe = FogGrid::new(grid_min, [16384.0, 16384.0]);
        let (out_x, out_z) = (0..4000)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 4000.0;
                (seer.x.to_f32() + (r + 2.0) * a.cos(), seer.z.to_f32() + (r + 2.0) * a.sin())
            })
            .find(|&(x, z)| {
                let c = probe.cell;
                let centre = |p: f32, o: f32| o + (((p - o) / c).floor() + 0.5) * c;
                let (cx, cz) = (centre(x, grid_min[0]), centre(z, grid_min[1]));
                (cx - seer.x.to_f32()).hypot(cz - seer.z.to_f32()) < r - 4.0
            })
            .expect("a spot past the range in a cell whose centre is in range");
        let outside = sim.spawn_def(key("fx_station"), PlayerId(2), place(out_x, out_z), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let inside = sim.spawn_def(key("fx_station"), PlayerId(2), place(seer.x.to_f32() + r - 2.0, seer.z.to_f32()), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let view = sim.view();
        probe.observe(&view, PlayerId(0), Some(&db));
        let pos = |id| view.unit(id).map(|u| (u.pos.x, u.pos.z)).unwrap();
        let seen = |id| view.visible_to(PlayerId(0)).iter().any(|u| u.id == id);
        let in_sight = |p: (Fixed, Fixed), r: Fixed| circle_in_sight(&view, PlayerId(0), Some(&db), p.0, p.1, r);

        assert!(!seen(outside), "the sim does not show the station past the range");
        assert!(probe.cell_visible_for_test(out_x, out_z), "its cell is drawn in sight");
        assert!(!in_sight(pos(outside), Fixed::ZERO), "its spot is out of sight by the one rule");
        assert!(!probe.visible_at(out_x, out_z), "and by the grid's point test");
        assert!(seen(inside) && in_sight(pos(inside), Fixed::ZERO), "a station inside the range is shown and its spot in sight");

        // Both were in sight at the last update; now the outside one is not. It becomes a copy and stays.
        let mut m = StationMemory::default();
        m.step(sight(&[(1, Spot { pos: pos(outside), owner: RED, ..spot(0.0, RED) }), (2, Spot { pos: pos(inside), owner: RED, ..spot(0.0, RED) })]), NOWHERE);
        let now = sight(&[(2, Spot { pos: pos(inside), owner: RED, ..spot(0.0, RED) })]);
        assert_eq!(m.step(now.clone(), in_sight).made, vec![EntityId(1)]);
        assert_eq!(m.step(now.clone(), in_sight), Step::default(), "kept while the sim has its spot out of sight");
        assert!(m.copy(EntityId(1)).is_some());
        // A copy at the inside station's spot (it left the view, say) goes: the sim has that spot in sight.
        let mut m = StationMemory::default();
        m.step(sight(&[(2, Spot { pos: pos(inside), owner: RED, ..spot(0.0, RED) })]), NOWHERE);
        m.step(sight(&[]), NOWHERE);
        assert_eq!(m.step(sight(&[]), in_sight).dropped, vec![EntityId(2)]);
    }

    #[test]
    fn only_the_profiles_of_the_games_keep_copies() {
        use sta_content::Profile;
        for p in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert!(profile_keeps_copies(p), "{p:?}");
        }
        assert!(!profile_keeps_copies(Profile::Native));
    }
}
