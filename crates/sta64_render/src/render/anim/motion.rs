//! The movement of a whole model, as the original games have it: every cue sets one way of playing for all tracks of
//! the model and starts its clock anew (`rules`). The model of an effect loops. STA64's own profile plays tracks one by
//! one instead (the parent module).
//!
//! A unit's motion is kept by its id, not on its drawing, so it goes on while the unit is out of sight.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use sta_content::{Profile, UnitDef};
use sta_sim::view::UnitFlags;
use sta_sim::{ContentKey, EntityId, Fixed, SimEvent, TICK_HZ};

use super::rules::{self, Cue, Docks, Play, Since, YardAsks};
use super::{EventAnim, PlayOnArrival, SceneryTracks, owner_animates, unit_launching};
use crate::clock::AnimClock;
use crate::render::appearance::ModelNode;
use crate::render::construction::ConstructionPreview;
use crate::render::fx::specials::ConstructionBays;
use crate::render::ghost::Ghost;
use crate::render::model_scene::NodeAnim;
use crate::render::spin::Turn;
use crate::sim_link::{ContentRes, SimEntity, SimLink, SimMsg};

/// How all tracks of a model play, and since when on the game's clock. On the root of a map object, a picture of a
/// class or an effect; a unit's is in [`ModelMotions`].
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    play: Play,
    /// `None`: since the match began ([`ModelMotions::match_start`]).
    since: Option<f64>,
}

impl Motion {
    pub(super) fn of(profile: Profile, class: &str, key: Option<i64>, now: f64) -> Option<Motion> {
        rules::at_creation(profile, class, key).map(|(play, since)| Motion {
            play,
            since: match since {
                Since::MatchStart => None,
                Since::Creation => Some(now),
            },
        })
    }

    /// A model still being built, which runs on the match's clock: past one period it stands on its last key.
    fn under_construction(profile: Profile) -> Option<Motion> {
        rules::play(profile, Cue::UnderConstruction).map(|play| Motion { play, since: None })
    }

    pub(super) fn pose(self, track: &NodeAnim, now: f64, match_start: f64) -> Transform {
        let elapsed = (now - self.since.unwrap_or(match_start)).max(0.0) as f32;
        match self.play {
            Play::Rest => track.pose_at(0.0),
            Play::Loop => track.loop_at(elapsed),
            Play::Forward => track.forward_at(elapsed),
            Play::Back => track.back_at(elapsed),
        }
    }
}

/// One unit's motion and what it was last seen doing.
#[derive(Debug, Clone)]
pub(super) struct UnitMotion {
    profile: Profile,
    def: ContentKey,
    /// While it is under construction: the class and `animation` key the finished object starts by.
    unfinished: Option<(String, Option<i64>)>,
    rig: bool,
    yard: Option<YardAsks>,
    docks: Docks,
    motion: Motion,
    was: Doing,
    /// The build that runs, or ran last, was an officer upgrade whose end moves nothing.
    shut_by_upgrade: bool,
}

/// What a unit does at this moment.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Doing {
    /// A construction ship whose workers are out.
    pub at_work: bool,
    /// The freighter or trader that loads or unloads at it.
    pub freighter: Option<EntityId>,
    /// The craft it repairs on its dock.
    pub in_repair: Option<EntityId>,
    pub building: bool,
    /// What it builds is an officer upgrade.
    pub upgrading: bool,
    /// A craft it built is leaving through its build output.
    pub launching: bool,
    /// Its wormhole generator holds its wormholes open.
    pub wormholes: bool,
}

impl UnitMotion {
    /// `None` in STA64's own profile.
    pub(super) fn new(profile: Profile, of: ContentKey, def: &UnitDef, unfinished: bool, now: f64) -> Option<UnitMotion> {
        let key = def.raw.i64("animation");
        let made = Motion::of(profile, &def.class.0, key, now)?;
        Some(UnitMotion {
            profile,
            def: of,
            unfinished: unfinished.then(|| (def.class.0.clone(), key)),
            rig: def.class.0.eq_ignore_ascii_case("constructionrig"),
            yard: rules::yard_asks(profile).filter(|_| def.animates_builds(profile)),
            docks: rules::docks(profile, def),
            motion: if unfinished { Motion::under_construction(profile)? } else { made },
            was: Doing::default(),
            shut_by_upgrade: false,
        })
    }

    pub(super) fn motion(&self) -> Motion {
        self.motion
    }

    /// Plays the model as `cue` does, from its start, whatever it was playing.
    pub(super) fn cue(&mut self, cue: Cue, now: f64) {
        if self.unfinished.is_none() && let Some(play) = rules::play(self.profile, cue) {
            self.motion = Motion { play, since: Some(now) };
        }
    }

    /// A build starts at a yard that is told so.
    pub(super) fn build_started(&mut self, now: f64) {
        if self.yard == Some(YardAsks::AtEachBuild) {
            self.was.building = true;
            self.cue(Cue::YardBuilds, now);
        }
    }

    /// A build of its queue is cancelled, which ends it as any build ends.
    pub(super) fn build_cancelled(&mut self) {
        self.shut_by_upgrade = false;
    }

    /// Takes what it does for granted, moving nothing: no original's save holds what moved a model, so a loaded unit
    /// stands as a new one until something happens to it (read from the executables, static).
    pub(super) fn adopt(&mut self, doing: Doing) {
        self.was = doing;
    }

    /// The finished object takes the place of the model under construction.
    pub(super) fn finished(&mut self, now: f64) {
        if let Some(made) = self.unfinished.take().and_then(|(class, key)| Motion::of(self.profile, &class, key, now)) {
            self.motion = made;
        }
    }

    /// Moves as what it does now differs from what it did. `gone`: a craft that is no more. One that is destroyed on
    /// the dock does not tell the station that it left (read from the executables, static).
    pub(super) fn follow(&mut self, doing: Doing, gone: impl Fn(EntityId) -> bool, now: f64) {
        if self.unfinished.is_some() {
            return;
        }
        let was = std::mem::replace(&mut self.was, doing);
        if self.rig && doing.at_work != was.at_work {
            self.cue(if doing.at_work { Cue::RigStarts } else { Cue::RigDone }, now);
        }
        let docks = self.docks;
        let mut berth = |moves: bool, was: Option<EntityId>, is: Option<EntityId>, docks: Cue, leaves: Cue| match (was, is) {
            _ if !moves || was == is => {}
            (_, Some(_)) => self.cue(docks, now),
            (Some(craft), None) if !gone(craft) => self.cue(leaves, now),
            _ => {}
        };
        berth(docks.freighter, was.freighter, doing.freighter, Cue::FreighterDocks, Cue::FreighterLeaves);
        berth(docks.craft, was.in_repair, doing.in_repair, Cue::CraftDocks, Cue::CraftLeaves);
        if doing.wormholes != was.wormholes {
            self.cue(if doing.wormholes { Cue::WormholesOpen } else { Cue::WormholesClose }, now);
        }
        if doing.building {
            self.shut_by_upgrade = doing.upgrading && rules::upgrade_leaves_yard_shut(self.profile);
        }
        let cue = if doing.building { Cue::YardBuilds } else { Cue::YardDone };
        match self.yard {
            Some(YardAsks::AtEachBuild) if doing.building != was.building && (doing.building || !self.shut_by_upgrade) => self.cue(cue, now),
            Some(YardAsks::Always)
                if (doing.building || !doing.launching) && rules::play(self.profile, cue) != Some(self.motion.play) =>
            {
                self.cue(cue, now);
            }
            _ => {}
        }
    }
}

/// The motion of every unit in the match, seen or not.
#[derive(Resource, Debug, Default)]
pub struct ModelMotions {
    pub(super) units: BTreeMap<EntityId, UnitMotion>,
    /// When tick 0 of the match was on the client's clock. That clock starts at 0 with every map, so for a loaded save
    /// this lies before it.
    pub(super) match_start: f64,
    /// [`SimLink::game`] of the units above.
    game: Option<u64>,
}

/// Keeps every unit's motion by what the match reports.
#[allow(clippy::too_many_arguments)]
pub(super) fn follow_units(
    link: Res<SimLink>,
    content: Option<Res<ContentRes>>,
    clock: Res<AnimClock>,
    bays: Option<Res<ConstructionBays>>,
    arrivals: Option<ResMut<PlayOnArrival>>,
    mut msgs: MessageReader<SimMsg>,
    mut motions: ResMut<ModelMotions>,
) {
    let Some(db) = content.as_deref().map(|c| &*c.0).filter(|db| rules::moves_whole_models(db.profile())) else { return };
    let view = link.curr();
    let now = clock.game_time();
    let new_game = motions.game.replace(link.game()) != Some(link.game());
    if new_game {
        motions.units.clear();
        motions.match_start = now - view.tick as f64 / TICK_HZ as f64;
    }

    motions.units.retain(|id, _| view.unit(*id).is_some());
    for u in &view.units {
        let unfinished = u.progress.is_some_and(|p| p < Fixed::ONE);
        match motions.units.get_mut(&u.id) {
            Some(unit) if unit.def == u.def => {
                if !unfinished {
                    unit.finished(now);
                }
            }
            _ => {
                if let Some(unit) = db.unit(u.def).and_then(|def| UnitMotion::new(db.profile(), u.def, def, unfinished, now)) {
                    motions.units.insert(u.id, unit);
                }
            }
        }
    }

    for SimMsg(event) in msgs.read() {
        match event {
            SimEvent::Fired { shooter, weapon, .. } if db.weapon(*weapon).is_some_and(|w| owner_animates(w, db.profile())) => {
                if let Some(unit) = motions.units.get_mut(shooter) {
                    unit.cue(Cue::OwnWeaponFires, now);
                }
            }
            SimEvent::BuildStarted { builder, .. } => {
                if let Some(unit) = motions.units.get_mut(builder) {
                    unit.build_started(now);
                }
            }
            SimEvent::BuildCancelled { builder, .. } => {
                if let Some(unit) = motions.units.get_mut(builder) {
                    unit.build_cancelled();
                }
            }
            _ => {}
        }
    }
    if let Some(mut arrivals) = arrivals && !arrivals.0.is_empty() {
        for id in std::mem::take(&mut arrivals.0) {
            if let Some(unit) = motions.units.get_mut(&id) {
                unit.cue(Cue::Replaces, now);
            }
        }
    }

    // Each builder at work, and whether on an officer upgrade.
    let building: BTreeMap<EntityId, bool> = link
        .production()
        .iter()
        .filter_map(|row| Some((row.builder, row.jobs.first().filter(|job| job.started)?.def)))
        .map(|(builder, def)| (builder, db.unit(def).is_some_and(|d| d.a1_officer_upgrade_gain.is_some())))
        .collect();
    let generators: BTreeSet<EntityId> = view.a1_specials.transwarp_entries.iter().map(|&(generator, _)| generator).collect();
    let on_dock: BTreeMap<(EntityId, bool), EntityId> = view.docked_craft.iter().map(|d| ((d.station, d.for_repairs), d.craft)).collect();
    let gone = |craft| view.unit(craft).is_none_or(|u| u.flags.contains(UnitFlags::DYING));
    for (&id, unit) in &mut motions.units {
        let doing = Doing {
            at_work: unit.rig && bays.as_ref().is_some_and(|b| b.open.contains(&id)),
            freighter: on_dock.get(&(id, false)).copied(),
            in_repair: on_dock.get(&(id, true)).copied(),
            building: building.contains_key(&id),
            upgrading: building.get(&id) == Some(&true),
            launching: unit_launching(&link, id),
            wormholes: generators.contains(&id),
        };
        if new_game {
            unit.adopt(doing);
        }
        unit.follow(doing, gone, now);
    }
}

/// A track that plays with its whole model: as `root`, a unit or the root of a picture, moves.
#[derive(Component, Debug, Clone, Copy)]
pub struct WithModel {
    root: Entity,
}

/// Tracks the whole model does not move yet.
type Fresh = (With<NodeAnim>, Without<EventAnim>, Without<WithModel>, Without<super::GateChecked>);

/// Hands each new track of a unit, a map object, a picture of a class or an effect to the motion of its whole model.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn adopt_tracks(
    mut commands: Commands,
    content: Option<Res<ContentRes>>,
    clock: Res<AnimClock>,
    units: Query<(), With<SimEntity>>,
    pictures: Query<&SceneryTracks>,
    parents: Query<&ChildOf>,
    repeating: Query<(Entity, &ModelNode), Fresh>,
    open_ended: Query<(Entity, &EventAnim)>,
) {
    let Some(profile) = content.map(|c| c.0.profile()).filter(|&p| rules::moves_whole_models(p)) else { return };
    let mut adopt = |track: Entity, root: Entity, play: Option<NodeAnim>| {
        // The model of some units hangs on a pivot below the unit.
        let unit = std::iter::once(root).chain(parents.get(root).ok().map(ChildOf::parent)).find(|e| units.contains(*e));
        if unit.is_none() {
            let motion = match pictures.get(root) {
                Ok(picture) => picture.motion(profile, clock.game_time()),
                Err(_) => rules::of_effects(profile).map(|play| Motion { play, since: None }),
            };
            let Some(motion) = motion else { return };
            commands.entity(root).try_insert_if_new(motion);
        }
        // The model may go in the same frame.
        let mut track = commands.entity(track);
        track.try_insert(WithModel { root: unit.unwrap_or(root) });
        if let Some(anim) = play {
            track.try_remove::<EventAnim>().try_insert(anim);
        }
    };
    for (e, node) in &repeating {
        adopt(e, node.root, None);
    }
    for (e, event) in &open_ended {
        adopt(e, event.root, Some(event.track.clone()));
    }
}

/// Poses the tracks that play with their whole model. A node the engine turns in code rests its track (`spin`).
#[allow(clippy::type_complexity)]
pub(super) fn pose_models(
    content: Option<Res<ContentRes>>,
    clock: Res<AnimClock>,
    motions: Res<ModelMotions>,
    roots: Query<(Option<&SimEntity>, Option<&Motion>, Has<Ghost>, Has<ConstructionPreview>)>,
    mut tracks: Query<(&NodeAnim, &WithModel, &mut Transform), Without<Turn>>,
) {
    let Some(profile) = content.map(|c| c.0.profile()) else { return };
    let now = clock.game_time();
    for (track, with, mut at) in &mut tracks {
        let Ok((unit, picture, ghost, preview)) = roots.get(with.root) else { continue };
        let motion = if ghost {
            rules::play(profile, Cue::Ghost).map(|play| Motion { play, since: None })
        } else if preview {
            Motion::under_construction(profile)
        } else if let Some(unit) = unit {
            motions.units.get(&unit.0).map(UnitMotion::motion)
        } else {
            picture.copied()
        };
        // None: a unit's drawing that is no unit any more, a station's last-seen copy. It keeps the pose it had.
        if let Some(motion) = motion {
            at.set_if_neq(motion.pose(track, now, motions.match_start));
        }
    }
}
