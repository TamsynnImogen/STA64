//! #2244: last-seen copies of stations.
//!
//! Rule (Armada I, Armada II, Fleet Operations 3 and 4 and Roots alike; read from the executables, static; the Fleet
//! Operations hooks and Roots' engine leave it as Armada II has it): when a station the local player's side had in
//! sight at the last update is not in sight now, the engine keeps a still copy of it where it stood, with the team it
//! had then. The copy goes when the station itself is in sight again or when the cell at the copy's place is in sight
//! (also when the station is gone by then: a station destroyed out of sight leaves its copy until its spot is seen).
//! STA64's sim decides what a side sees and the client's fog grid, rescanned on its own beat, decides which cells are in
//! sight, so the two can disagree for a moment; a copy therefore goes only when its spot comes into sight after it was
//! out of sight once since the copy was made ("seen again"; interim, STA64's: in the original one mask decides both).
//! A station that is gone (destroyed in sight) gets no copy. Mobile ships never get one. The copies are drawn with
//! the game's ghost lighting material in place of each mesh's own and the team colour times the team factor
//! (`fog_objects::ghost_team_factor`, `hulls` shader). Not in a cutscene, where no copy is drawn and none is made or
//! dropped. The Native profile keeps no copies (an STA64 profile with no original to follow).
//!
//! Where the memory lives (STA64's design): it is the local side's view of the match, like the fog grid it is derived
//! from, so it is client state, rebuilt each update from the sim's view and the client's fog grid, never fed back into
//! the sim or the mission scripts. A replay drawn through the same seat's eyes makes the same copies. A saved game
//! does not carry it: after loading, copies appear again as stations leave sight (the original saves them; see the
//! branch's TODO file).

use std::collections::BTreeMap;

use bevy::prelude::*;
use sta_sim::{EntityId, PlayerId};

/// Where a station was last seen and whose it was then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// The sim's XZ plane.
    pub pos: Vec2,
    pub owner: PlayerId,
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
    /// Each copy's spot, and whether the spot has been out of sight since the copy was made.
    copies: BTreeMap<EntityId, (Spot, bool)>,
}

impl StationMemory {
    /// One update. `now`: the stations (and only stations) in the local side's sight now, with their spot; `exists`:
    /// whether the sim still has the object; `spot_in_sight`: whether the cell at a point is in sight now.
    pub fn step(&mut self, now: BTreeMap<EntityId, Spot>, exists: impl Fn(EntityId) -> bool, spot_in_sight: impl Fn(Vec2) -> bool) -> Step {
        let mut step = Step::default();
        for (&id, &spot) in &self.in_sight {
            if !now.contains_key(&id) && exists(id) && self.copies.insert(id, (spot, false)).is_none() {
                step.made.push(id);
            }
        }
        self.in_sight = now;
        let in_sight = &self.in_sight;
        self.copies.retain(|id, (spot, left)| {
            let seen = spot_in_sight(spot.pos);
            let keep = !in_sight.contains_key(id) && !(*left && seen);
            *left |= !seen;
            if !keep {
                step.dropped.push(*id);
            }
            keep
        });
        step
    }

    /// The copy kept for `id`, if any.
    #[cfg(test)]
    pub fn copy(&self, id: EntityId) -> Option<Spot> {
        self.copies.get(&id).map(|c| c.0)
    }

    #[cfg(test)]
    pub fn copies(&self) -> impl Iterator<Item = (EntityId, Spot)> + '_ {
        self.copies.iter().map(|(id, s)| (*id, s.0))
    }
}

/// The local side's station memory and the entities that draw its copies. Reset when the local player changes or
/// the match ends.
#[derive(Resource, Debug, Default)]
pub struct StationCopies {
    pub memory: StationMemory,
    /// The copy entity of each kept copy: the station's own drawing, taken out of the live view.
    pub entities: BTreeMap<EntityId, Entity>,
    /// The player the memory belongs to.
    pub player: Option<PlayerId>,
}

/// Marks the root of a last-seen copy (the station's own drawing, no longer a [`SimEntity`](crate::sim_link::SimEntity)):
/// it stays where it was, as it was, until the memory drops it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StationCopy(pub EntityId);

/// Whether a profile keeps last-seen copies of stations: every game's (read from the executables, static), not the
/// Native profile's.
pub fn profile_keeps_copies(profile: sta_content::Profile) -> bool {
    !matches!(profile, sta_content::Profile::Native)
}

/// The light of a copy: the game's ghost lighting material where the hull shader draws it (the Stock look, with a
/// material from `light.odf`), else this factor on the copy's light (interim, as rocks without the keys).
pub fn copy_light() -> crate::render::fog_objects::GhostLight {
    crate::render::fog_objects::GhostLight::material(crate::render::fog_objects::ghost::INTERIM_LINEAR)
}

/// A copy is a still picture: the animation, emitter and construction components under it are taken off once, so
/// nothing under it moves, plays, smokes or builds on (its parts keep the pose and reveal they had). Runs on new
/// copies and, a few times a second, over all of them (a model part can arrive after the copy was made).
#[allow(clippy::type_complexity)]
pub fn freeze_copies(
    mut commands: Commands,
    copies: Query<(Entity, Ref<StationCopy>)>,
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
    for (root, fresh) in &copies {
        if !(sweep || fresh.is_added()) {
            continue;
        }
        for d in children.iter_descendants(root) {
            if moving.contains(d) {
                commands.entity(d).try_remove::<(
                    crate::render::model_scene::NodeAnim,
                    crate::render::anim::EventAnim,
                    crate::render::particles::Emitter,
                    crate::render::construction::ConstructionPart,
                )>();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: PlayerId = PlayerId(2);
    const BLUE: PlayerId = PlayerId(3);

    fn spot(x: f32, owner: PlayerId) -> Spot {
        Spot { pos: Vec2::new(x, 0.0), owner }
    }

    fn sight(list: &[(u32, Spot)]) -> BTreeMap<EntityId, Spot> {
        list.iter().map(|&(id, s)| (EntityId(id), s)).collect()
    }

    #[test]
    fn a_station_that_leaves_sight_becomes_a_copy_where_it_was_last_seen() {
        let mut m = StationMemory::default();
        assert_eq!(m.step(sight(&[(7, spot(100.0, RED))]), |_| true, |_| false), Step::default(), "in sight: no copy");
        assert_eq!(m.step(sight(&[(7, spot(150.0, RED))]), |_| true, |_| false), Step::default());
        let s = m.step(sight(&[]), |_| true, |_| false);
        assert_eq!(s.made, vec![EntityId(7)]);
        assert_eq!(m.copy(EntityId(7)), Some(spot(150.0, RED)), "the last spot it was seen at");
        // It stays while nothing sees it.
        assert_eq!(m.step(sight(&[]), |_| true, |_| false), Step::default());
        assert!(m.copy(EntityId(7)).is_some());
    }

    #[test]
    fn a_station_never_in_sight_gets_no_copy() {
        let mut m = StationMemory::default();
        m.step(sight(&[]), |_| true, |_| false);
        m.step(sight(&[]), |_| true, |_| false);
        assert_eq!(m.copies().count(), 0);
    }

    #[test]
    fn the_copy_goes_when_its_spot_is_seen_again() {
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), |_| true, |_| false);
        m.step(sight(&[]), |_| true, |_| false);
        let s = m.step(sight(&[]), |_| true, |p| p.x == 100.0);
        assert_eq!(s.dropped, vec![EntityId(7)]);
        assert_eq!(m.copy(EntityId(7)), None);
        // Another spot in sight does not drop it.
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), |_| true, |_| false);
        m.step(sight(&[]), |_| true, |_| false);
        m.step(sight(&[]), |_| true, |p| p.x == 900.0);
        assert!(m.copy(EntityId(7)).is_some());
    }

    #[test]
    fn the_copy_goes_when_the_station_itself_is_in_sight_again() {
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), |_| true, |_| false);
        m.step(sight(&[]), |_| true, |_| false);
        // Seen again (its footprint, not the copy's cell): the live station is drawn and the copy goes.
        let s = m.step(sight(&[(7, spot(100.0, RED))]), |_| true, |_| false);
        assert_eq!(s.dropped, vec![EntityId(7)]);
        assert_eq!(m.copy(EntityId(7)), None);
    }

    #[test]
    fn a_station_destroyed_while_unseen_keeps_its_copy_until_the_spot_is_seen() {
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), |_| true, |_| false);
        m.step(sight(&[]), |_| true, |_| false);
        // Gone from the sim: the copy stays.
        m.step(sight(&[]), |_| false, |_| false);
        m.step(sight(&[]), |_| false, |_| false);
        assert!(m.copy(EntityId(7)).is_some());
        assert_eq!(m.step(sight(&[]), |_| false, |_| true).dropped, vec![EntityId(7)]);
    }

    #[test]
    fn a_station_destroyed_in_sight_leaves_no_copy() {
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), |_| true, |_| false);
        assert_eq!(m.step(sight(&[]), |_| false, |_| false), Step::default());
        assert_eq!(m.copy(EntityId(7)), None);
    }

    /// The sim and the client's grid can disagree for a moment: a station the sim no longer shows while the grid
    /// still has its spot in sight keeps its copy until the spot is out of sight and then in sight again.
    #[test]
    fn a_copy_made_while_its_spot_is_still_in_sight_waits_for_the_spot_to_be_seen_again() {
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), |_| true, |_| false);
        assert_eq!(m.step(sight(&[]), |_| true, |_| true).made, vec![EntityId(7)]);
        assert_eq!(m.step(sight(&[]), |_| true, |_| true), Step::default(), "the spot has not left sight yet");
        assert_eq!(m.step(sight(&[]), |_| true, |_| false), Step::default());
        assert_eq!(m.step(sight(&[]), |_| true, |_| true).dropped, vec![EntityId(7)], "seen again");
    }

    #[test]
    fn the_copy_keeps_the_team_the_station_had_when_last_seen() {
        let mut m = StationMemory::default();
        m.step(sight(&[(7, spot(100.0, RED))]), |_| true, |_| false);
        m.step(sight(&[]), |_| true, |_| false);
        // Captured out of sight: nothing the memory is told changes the copy.
        m.step(sight(&[]), |_| true, |_| false);
        assert_eq!(m.copy(EntityId(7)).map(|s| s.owner), Some(RED));
        // Seen again under the new owner and lost again: the new team.
        m.step(sight(&[(7, spot(100.0, BLUE))]), |_| true, |_| false);
        m.step(sight(&[]), |_| true, |_| false);
        assert_eq!(m.copy(EntityId(7)).map(|s| s.owner), Some(BLUE));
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
