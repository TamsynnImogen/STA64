//! How a construction effect leaves other than by finishing: the reveal of `construction.rs` runs backwards, or the
//! revealed hull breaks into pieces (`fx/stock_chunks.rs`).
//!
//! Rules, read from the Armada II executable, static, unless said otherwise:
//!
//! - **Recycling.** Once a unit's recycling starts, its own hull is no longer drawn ([`hide_recycled`]; it keeps its bars
//!   and can still be picked, STA64's own). Its model stands in its place, whole and in its team colour, and loses its faces evenly in the reverse order of the reveal,
//!   with the same welding sparks, until none is left at the end.
//! - **A cancelled build** (at a yard, or a rig's site) runs back from the share of the build done. The way back from a
//!   whole model would take the build time times `DECONSTRUCT_PERCENT_TIME`.
//!   When an order or the loss of its yard ends a recycling early the unit is whole again, without pieces (STA64's own:
//!   the original takes no new order once the model comes apart; the loss of the yard is not read).
//! - **A builder that dies**, and a unit that dies while it is recycled (once its dying phase is over), leave the faces revealed at that moment as
//!   pieces, as a dead ship leaves its hull: a yard's ship and a rig's station alike (the rig's placeholder object goes
//!   without an explosion, the construction effect is destroyed with the rig; the Fleet Operations and Roots engines
//!   keep the routine). A rig that a script removes leaves none. So does an unfinished station that is destroyed
//!   itself (STA64's own: the original has no such object before the build ends).
//! - **An evolver's cocoon** breaks into pieces whole, whether the evolution ends or is cancelled.
//! - **Armada I**: recycling is drawn as above (not read there); a gemini copy whose time is up comes apart over about three seconds (measured). What a cancelled
//!   build or a dead builder shows there is not read; the effect goes at once.
//!
//! A recycling follows the sim, so a loaded game goes on where it was saved; the original starts the picture again. A
//! cancelled build's way back is the client's alone and is not saved.

use std::collections::{BTreeSet, HashMap};

use bevy::prelude::*;
use sta_content::{ContentDb, Profile};
use sta_sim::view::UnitFlags;
use sta_sim::{ContentKey, EntityId, Fixed, Removal, SimEvent, TICK_HZ};

use crate::clock::AnimClock;
use crate::engine::presentation::drawn_units;
use crate::render::build_visuals::{BuildVisual, pose};
use crate::render::construction::ConstructionPreview;
use crate::render::fx::stock_chunks::Shatter;
use crate::render::overlays::Overlay;
use crate::render::overlays::bubble::Bubble;
use crate::render::units::{MarkColour, NeedsModel, TeamColour, cinematic_reveal, to_bevy};
use crate::shared::local_player::LocalPlayer;
use crate::shared::team_colours::{MapTeamColours, TeamColours};
use crate::sim_link::{ContentRes, SimEntities, SimLink, SimMsg};

/// What becomes of a construction effect in each game. **S**: read from the executable, static; **M**: measured;
/// **?**: not read, the effect goes at once; **ours**: STA64's own choice.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rules {
    /// A cancelled build runs back.
    cancel_runs_back: bool,
    /// The revealed faces of a build whose builder dies, and a cocoon, break into pieces.
    breaks_up: bool,
    /// How long a gemini copy comes apart, in seconds.
    copy_seconds: Option<f32>,
}

impl Rules {
    fn of(profile: Profile) -> Rules {
        match profile {
            Profile::Sta1Classic => Rules {
                cancel_runs_back: false, // ?
                breaks_up: false, // ?
                copy_seconds: Some(3.0), // M
            },
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Rules {
                cancel_runs_back: true, // S
                breaks_up: true, // S
                copy_seconds: None, // S: a timed copy takes the same three seconds; STA64 has none in these games
            },
            Profile::Native => Rules { cancel_runs_back: true, breaks_up: true, copy_seconds: None }, // ours
        }
    }
}

/// `DECONSTRUCT_PERCENT_TIME` when the header has none (as `sta_sim::economy::recycle`).
const DEFAULT_DECONSTRUCT: f32 = 0.67;
/// The most of a model that counts as coming apart: a whole one is a finished one.
const NEARLY_WHOLE: f32 = 0.9999;

/// A model that comes apart. Its [`ConstructionPreview`] holds the share of its faces still standing.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Unbuild {
    def: ContentKey,
    of: Of,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Of {
    /// A unit being recycled, at the sim's pace.
    Recycled(EntityId),
    /// By the clock: `from` of the whole at `born` (game time, seconds), all of it in `seconds`. It breaks up when
    /// `yard` goes.
    Timed { yard: Option<EntityId>, born: f64, seconds: f32, from: f32 },
}

impl Unbuild {
    /// What comes apart.
    pub(crate) fn def(&self) -> ContentKey {
        self.def
    }

    /// Something that comes apart, for tests of what draws it.
    #[cfg(test)]
    pub(crate) fn for_test() -> Unbuild {
        Unbuild { def: ContentKey::NONE, of: Of::Timed { yard: None, born: 0.0, seconds: 1.0, from: 1.0 } }
    }

    fn cancelled(db: &ContentDb, def: ContentKey, yard: Option<EntityId>, from: f32, build_seconds: f32, now: f64) -> Unbuild {
        let percent = db.rules().cfg.deconstruct_percent_time.map_or(DEFAULT_DECONSTRUCT, Fixed::to_f32).max(0.0);
        Unbuild { def, of: Of::Timed { yard, born: now, seconds: build_seconds * percent, from } }
    }
}

/// The share left of a model that had `from` at `born` and loses all of itself in `seconds`.
fn share_left(from: f32, born: f64, seconds: f32, now: f64) -> f32 {
    if seconds <= 0.0 {
        return 0.0;
    }
    (from - (now - born).max(0.0) as f32 / seconds).clamp(0.0, NEARLY_WHOLE)
}

/// How many of `total` faces (or chunks) stand when `share` of the model is left.
pub(crate) fn standing(share: f32, total: usize) -> usize {
    ((share.clamp(0.0, 1.0) * total as f32) as usize).min(total)
}

/// A drawn model that breaks into pieces this frame.
#[derive(Component)]
pub(super) struct BreaksUp;

/// The builds cancelled and the units destroyed since the last frame. A bare removal is no death.
#[derive(Default)]
pub(super) struct Ends {
    cancelled: Vec<(EntityId, ContentKey)>,
    destroyed: BTreeSet<EntityId>,
}

impl Ends {
    pub(super) fn read(msgs: &mut MessageReader<SimMsg>) -> Ends {
        let mut ends = Ends::default();
        for SimMsg(event) in msgs.read() {
            match event {
                SimEvent::BuildCancelled { builder, what } => ends.cancelled.push((*builder, *what)),
                SimEvent::Destroyed { id, cause, .. } if *cause != Removal::Removed => {
                    ends.destroyed.insert(*id);
                }
                _ => {}
            }
        }
        ends
    }
}

/// What a yard's preview or a cocoon turns into when its build is no longer drawn.
pub(super) enum Leaves {
    /// Nothing: it finished, or went out of sight.
    Gone,
    RunsBack(Unbuild),
    BreaksUp,
}

/// `share`: how much of the build was done.
pub(super) fn leaves(visual: &BuildVisual, share: f32, ends: &Ends, link: &SimLink, db: &ContentDb, now: f64) -> Leaves {
    let rules = Rules::of(db.profile());
    let builder = visual.builder();
    if visual.is_cocoon() {
        let goes_on = link.curr().unit(builder).is_some()
            && link.production().iter().any(|row| row.builder == builder && row.jobs.first().is_some_and(|job| job.started && job.def == visual.def()));
        return if rules.breaks_up && !goes_on { Leaves::BreaksUp } else { Leaves::Gone };
    }
    if !visual.is_ship() {
        return Leaves::Gone;
    }
    if rules.cancel_runs_back && ends.cancelled.contains(&(builder, visual.def())) {
        let seconds = link.prev().producer(builder).and_then(|row| row.building).map(|b| b[1])
            .or_else(|| db.unit(visual.def()).map(|d| d.build.ticks))
            .map_or(0.0, |ticks| ticks as f32 / TICK_HZ as f32);
        return Leaves::RunsBack(Unbuild::cancelled(db, visual.def(), Some(builder), share, seconds, now));
    }
    if rules.breaks_up && ends.destroyed.contains(&builder) { Leaves::BreaksUp } else { Leaves::Gone }
}

fn spawn(cmds: &mut Commands, unbuild: Unbuild, share: f32, at: Transform, colour: TeamColour, mark: MarkColour) {
    cmds.spawn((
        Name::new("hull coming apart"),
        crate::shared::match_markers::MatchEntity,
        NeedsModel(unbuild.def),
        unbuild,
        ConstructionPreview(share.min(NEARLY_WHOLE)),
        colour,
        mark,
        at,
        Visibility::Inherited,
    ));
}

/// Whether the site `id`, which left the world, leaves its revealed faces as pieces: when its `rig` died (the sim
/// then takes the site away without a death of its own, as the original deletes its placeholder object, and the
/// construction effect is destroyed with the rig), or when the site itself was destroyed.
fn site_breaks_up(rules: Rules, id: EntityId, rig: Option<EntityId>, ends: &Ends, curr: &sta_sim::WorldView) -> bool {
    let rig_died = rig.is_some_and(|rig| ends.destroyed.contains(&rig) || curr.unit(rig).is_some_and(|u| u.flags.contains(UnitFlags::DYING)));
    rules.breaks_up && (rig_died || ends.destroyed.contains(&id))
}

/// A station under construction and a gemini copy, as last drawn.
struct Leaving {
    def: ContentKey,
    at: Transform,
    colour: TeamColour,
    mark: MarkColour,
    what: What,
}

enum What {
    /// The share of the build done, its whole length in seconds and the rig at it.
    Site { share: f32, seconds: f32, rig: Option<EntityId> },
    Copy,
}

#[derive(Default)]
pub(super) struct Watched {
    game: u64,
    units: HashMap<EntityId, Leaving>,
}

/// Take away the stations under construction and the gemini copies that left the world, while their drawn models are
/// still there (before `units::sync_units`), and note those that stand now.
#[allow(clippy::too_many_arguments)]
pub(super) fn take_away_units(
    mut cmds: Commands,
    mut msgs: MessageReader<SimMsg>,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    clock: Res<AnimClock>,
    ents: Res<SimEntities>,
    roots: Query<(&Transform, &TeamColour, Option<&MarkColour>)>,
    mut watched: Local<Watched>,
    mut shatter: Shatter,
) {
    let ends = Ends::read(&mut msgs);
    let db = &content.0;
    let rules = Rules::of(db.profile());
    if watched.game != link.game() {
        *watched = Watched { game: link.game(), units: HashMap::new() };
    }
    let curr = link.curr();
    let now = clock.now();
    for (id, was) in watched.units.drain().filter(|(id, _)| curr.unit(*id).is_none()) {
        // One the local player does not see has no drawn model.
        let Some(&root) = ents.0.get(&id) else { continue };
        let runs_back = match was.what {
            What::Site { share, seconds, rig } => (rules.cancel_runs_back && rig.is_some_and(|rig| ends.cancelled.contains(&(rig, was.def))))
                .then(|| (Unbuild::cancelled(db, was.def, None, share, seconds, now), share)),
            What::Copy => rules.copy_seconds.filter(|_| !ends.destroyed.contains(&id))
                .map(|seconds| (Unbuild { def: was.def, of: Of::Timed { yard: None, born: now, seconds, from: 1.0 } }, 1.0)),
        };
        if let Some((unbuild, share)) = runs_back {
            spawn(&mut cmds, unbuild, share, was.at, was.colour, was.mark);
        } else if let What::Site { rig, .. } = was.what
            && site_breaks_up(rules, id, rig, &ends, curr)
        {
            shatter.shatter(&mut cmds, root);
        }
    }
    let mut watch = |id: EntityId, what: What| {
        let (Some(unit), Some(Ok((at, colour, mark)))) = (curr.unit(id), ents.0.get(&id).map(|e| roots.get(*e))) else { return };
        let mark = mark.copied().unwrap_or(MarkColour(colour.0));
        // The rig last seen at the site stays its rig when the sim no longer lists it there (a rig that is dying).
        let what = match (what, watched.units.get(&id).map(|was| &was.what)) {
            (What::Site { share, seconds, rig: None }, Some(What::Site { rig: Some(rig), .. })) => What::Site { share, seconds, rig: Some(*rig) },
            (what, _) => what,
        };
        watched.units.insert(id, Leaving { def: unit.def, at: *at, colour: *colour, mark, what });
    };
    for &id in &curr.a1_specials.copies {
        watch(id, What::Copy);
    }
    for unit in &curr.units {
        let Some(share) = unit.progress.map(Fixed::to_f32).filter(|p| *p < 1.0) else { continue };
        let row = curr.producer_rows.iter().find(|row| row.welding == Some(unit.id));
        let ticks = row.and_then(|row| row.building).map(|b| b[1]).or_else(|| db.unit(unit.def).map(|d| d.build.ticks)).unwrap_or(0);
        watch(unit.id, What::Site { share, seconds: ticks as f32 / TICK_HZ as f32, rig: row.map(|row| row.id) });
    }
}

type Colours<'w> = (Option<Res<'w, TeamColours>>, Option<Res<'w, MapTeamColours>>, Option<Res<'w, crate::shared::run::MissionRunning>>);

/// Give each recycled unit the player sees a model that comes apart, move every such model on, and end those that are
/// done or no longer apply.
#[allow(clippy::too_many_arguments)]
pub(super) fn advance(
    mut cmds: Commands,
    mut msgs: MessageReader<SimMsg>,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    clock: Res<AnimClock>,
    local: Res<LocalPlayer>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    (teams, map_teams, mission): Colours,
    mut existing: Query<(Entity, &Unbuild, &mut ConstructionPreview)>,
    mut game: Local<u64>,
) {
    let ends = Ends::read(&mut msgs);
    let curr = link.curr();
    let same_game = std::mem::replace(&mut *game, link.game()) == link.game();
    let breaks_up = Rules::of(content.0.profile()).breaks_up;
    let mut recycled: HashMap<EntityId, f32> = HashMap::new();
    let mut drawn: BTreeSet<EntityId> = BTreeSet::new();
    if !link.recycling().is_empty() || existing.iter().any(|(_, u, _)| matches!(u.of, Of::Recycled(_))) {
        drawn.extend(drawn_units(curr, local.0, cinematic_reveal(cine.as_deref())).into_iter().map(|u| u.id));
        recycled.extend(link.recycling().iter()
            .filter(|row| drawn.contains(&row.unit) && !curr.script_reads.is_hidden(row.unit))
            .map(|row| (row.unit, row.left as f32 / row.ticks as f32)));
    }
    for (e, unbuild, mut preview) in &mut existing {
        let (share, broken) = match unbuild.of {
            Of::Recycled(id) => match curr.unit(id) {
                // Its recycling ended with its life; what stands breaks up when it goes.
                Some(unit) if unit.flags.contains(UnitFlags::DYING) => {
                    recycled.remove(&id);
                    (Some(preview.0).filter(|_| drawn.contains(&id)), false)
                }
                Some(_) => (recycled.remove(&id), false),
                None => (None, breaks_up && ends.destroyed.contains(&id)),
            },
            Of::Timed { yard, born, seconds, from } => {
                let share = share_left(from, born, seconds, clock.now());
                let yard_gone = yard.is_some_and(|y| curr.unit(y).is_none());
                (Some(share).filter(|s| *s > 0.0 && !yard_gone), breaks_up && yard_gone && share > 0.0)
            }
        };
        match share.filter(|_| same_game) {
            Some(share) => preview.0 = share.min(NEARLY_WHOLE),
            None if broken && same_game => {
                cmds.entity(e).insert(BreaksUp);
            }
            None => cmds.entity(e).despawn(),
        }
    }
    for (id, share) in recycled {
        let Some(unit) = curr.unit(id) else { continue };
        let colour = crate::render::race_colours::mission_race_hull(mission.is_some(), curr, &content.0, id)
            .or_else(|| crate::shared::team_colours::owner_hull_colour(teams.as_deref(), map_teams.as_deref(), unit.owner))
            .unwrap_or(Color::WHITE);
        let mark = crate::shared::team_colours::owner_mark_colour(teams.as_deref(), map_teams.as_deref(), unit.owner).unwrap_or(Color::WHITE);
        let at = pose(to_bevy(unit.pos.to_f32()), Vec2::new(unit.heading.0.to_f32(), unit.heading.1.to_f32()));
        spawn(&mut cmds, Unbuild { def: unit.def, of: Of::Recycled(id) }, share, at, TeamColour(colour), MarkColour(mark));
    }
}

/// Hide the hull of each unit whose model comes apart in its place, and show it again when that ends. Its selection marks
/// and bars stay. Each frame it notes what the hull's own systems last asked for, and gives that back.
pub(super) fn hide_recycled(
    ents: Res<SimEntities>,
    apart: Query<(Entity, &Unbuild)>,
    children: Query<&Children>,
    mut hulls: Query<&mut Visibility, (Without<Overlay>, Without<Bubble>)>,
    mut hidden: Local<HashMap<Entity, Visibility>>,
) {
    let mut before = std::mem::take(&mut *hidden);
    for (model, unbuild) in &apart {
        let Of::Recycled(id) = unbuild.of else { continue };
        let Some(&root) = ents.0.get(&id) else { continue };
        // A unit that shows as its map symbol has no model.
        if let Ok(shown) = hulls.get(root).copied()
            && let Ok(mut visibility) = hulls.get_mut(model)
        {
            visibility.set_if_neq(shown);
        }
        let Ok(parts) = children.get(root) else { continue };
        for part in parts.iter() {
            let Ok(mut visibility) = hulls.get_mut(part) else { continue };
            let asked = before.remove(&part).filter(|_| *visibility == Visibility::Hidden).unwrap_or(*visibility);
            hidden.insert(part, asked);
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
    for (part, asked) in before {
        if let Ok(mut visibility) = hulls.get_mut(part) {
            visibility.set_if_neq(asked);
        }
    }
}

/// Break up the models marked for it.
pub(super) fn break_up(mut cmds: Commands, marked: Query<Entity, With<BreaksUp>>, mut shatter: Shatter) {
    for e in &marked {
        shatter.shatter(&mut cmds, e);
        cmds.entity(e).despawn();
    }
}

#[cfg(test)]
#[path = "unbuild_tests.rs"]
mod tests;
