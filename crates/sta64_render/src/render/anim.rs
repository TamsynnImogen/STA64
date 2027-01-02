//! Model animation by event (RND-18).
//!
//! A SOD animation channel is a step flipbook of evenly spaced keys over a period, and the file says nothing about when
//! it should run: node names are the modeller's (`Box01`, `Door03`) and the ODFs name no tracks.
//!
//! **Every model in a match of an original game** moves as one (`motion`): every event of a unit
//! sets one way of playing for all tracks of its model (loop, forward and hold the last key, back and hold the first)
//! and starts it anew, and an effect loops. Which event plays what in which game is `rules`.
//!
//! **Everything else** (STA64's own profile, the model viewer) plays its tracks one by one, by a rule of
//! STA64's own. What the file does say is whether a track is a *cycle*. A rotating dish, a pulsing light or a drifting
//! field ends one step short of where it began, so looping it is seamless; a bay door or a build arm ends far from its
//! first key (open, extended) and looping it snaps it shut and open again nonstop. So a channel whose last key is far
//! from its first (against its own key-to-key step) is an *event* track; the rest are *ambient*.
//!
//! Ambient tracks loop ([`model_scene::animate`]) unless an [`AmbientGate`] holds them back. An event track rests on its
//! first key (shut) and plays once forward and back (open, then close) on the sim clock when its model's unit does what
//! the unit's own data says it can do (RND-21):
//!
//! - a unit that **builds** (`build.list`, the ODF's build items) plays on
//!   [`SimEvent::BuildStarted`] and [`SimEvent::Built`]: bay doors, build arms. A construction ship's stay open until
//!   every worker is home (`ConstructionBays`);
//! - a unit that is **armed** and builds nothing (`hardpoints`, the ODF's weapon
//!   slots) plays on [`SimEvent::Fired`] of its own: turrets, platform weapons, special
//!   weapons such as hyper artillery;
//! - a model **without a sim unit** (the model viewer, an effect model) has nothing to wait for and plays on its own,
//!   then rests a period ([`Trigger::Idle`]; the rest is ours, nothing in the model says it);
//! - a unit that neither builds nor fires and takes deposits (class `mining`,
//!   `p_mining`, `starbase`, or an ODF `dockingHardpoint`) plays while a freighter is docked at it
//!   ([`Trigger::Dock`], the view's `UnitFlags::DOCKED`): looped while docked, at rest
//!   otherwise;
//! - any other unit that neither builds nor fires has no event that says when
//!   ([`Trigger::None`]); the track rests.
//!
//! A shipyard whose ODF sets `buildAnimation` drives its whole model by its building instead ([`YardPlayback`]).
//!
//! The choice is read from the unit's content, never from a model or track name.
mod motion;
mod rules;

pub use self::motion::{ModelMotions, Motion, WithModel};
use crate::clock::AnimClock;
use crate::render::model_scene::NodeAnim;
#[cfg(test)]
use crate::render::model_scene::AnimKeys;
use crate::sim_link::{SimEntities, SimMsg};
use bevy::prelude::*;
use sta_assets::model::Keys;
use sta_sim::SimEvent;

/// What starts an event track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Trigger {
    /// The unit builds: [`SimEvent::BuildStarted`] / [`SimEvent::Built`].
    #[default]
    Build,
    /// The unit is armed and builds nothing: its own [`SimEvent::Fired`].
    Fire,
    /// The unit takes deposits and builds nothing and is not armed: loops while a
    /// freighter is docked at it ([`sta_sim::view::UnitFlags::DOCKED`]).
    Dock,
    /// ODF `animation = 2`: loops all the time.
    Loop,
    /// ODF `animation = 1`: plays forward once when construction finishes and holds.
    Once,
    /// No sim unit: plays by itself, once each period of rest.
    Idle,
    /// A unit that neither builds nor fires: nothing in the sim says when.
    None,
}

/// The ODF `animation` key (`GameObjectClass`, read from the executables, static, Armada I and II): 0 or
/// absent and 3 are off (the model rests on its first key; only events animate it), 1
/// plays every track forward once when the object is made and holds the last key, 2 loops
/// every track. Any other value leaves the model as it was made, which is looping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnimMode {
    #[default]
    Off,
    Once,
    Loop,
}

impl AnimMode {
    pub fn of(def: &sta_content::UnitDef) -> AnimMode {
        AnimMode::of_odf(&def.raw)
    }

    pub fn of_odf(odf: &sta_odf::Odf) -> AnimMode {
        match odf.i64("animation") {
            None | Some(0) | Some(3) => AnimMode::Off,
            Some(1) => AnimMode::Once,
            Some(_) => AnimMode::Loop,
        }
    }
}

/// What a unit's content says it can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Caps {
    /// `build.list` is not empty.
    pub builds: bool,
    /// Has a weapon whose shots animate its owner (see [`owner_animates`]).
    pub armed: bool,
    /// Takes deposits from freighters: class `mining` / `p_mining` / `starbase`, or an ODF
    /// `dockingHardpoint`. (Not the `is_starbase` flag: pods and sensors carry it too.)
    pub drop_off: bool,
    /// A transfer station by its own data: class `mining` / `p_mining`, or an ODF
    /// `dockingHardpoint`. Only these have their cycle tracks held back until docked.
    pub transfer: bool,
    pub mode: AnimMode,
}

/// Whether a shot of this weapon animates its owner: the weapon's ODF `animateOwner` (read
/// from the executable, static: a weapon plays its owner forward once per shot when it is
/// set). Armada I has no such key, so under its profile an ODF weapon never sets it (read from
/// the executable, static). A weapon with no ODF text behind it (native content, test content)
/// has no such key to read, so its shots count.
pub fn owner_animates(w: &sta_content::WeaponDef, profile: sta_content::Profile) -> bool {
    w.raw.class_label().is_none()
        || (profile != sta_content::Profile::Sta1Classic && w.raw.i64("animateOwner").is_some_and(|v| v != 0))
}

impl Caps {
    pub fn of(def: &sta_content::UnitDef, db: &sta_content::ContentDb) -> Caps {
        Caps {
            builds: !def.build.list.is_empty(),
            armed: def.hardpoints.iter().any(|h| db.weapon(h.weapon.key).is_some_and(|w| owner_animates(w, db.profile()))),
            drop_off: matches!(def.class.0.as_str(), "mining" | "p_mining" | "starbase") || def.raw.str("dockingHardpoint").is_some(),
            transfer: matches!(def.class.0.as_str(), "mining" | "p_mining") || def.raw.str("dockingHardpoint").is_some(),
            mode: AnimMode::of(def),
        }
    }
}

/// The trigger of a model's event tracks from what its unit can do; `None` for the
/// unit: no sim unit. A builder's tracks are its bay; then the unit's own `animation`
/// key (loop, or once at completion); then its owner-animating weapons; a drop-off that
/// is none of these plays while docked.
pub fn trigger_for(unit: Option<Caps>) -> Trigger {
    match unit {
        None => Trigger::Idle,
        Some(c) if c.builds => Trigger::Build,
        Some(c) if c.mode == AnimMode::Loop => Trigger::Loop,
        Some(c) if c.mode == AnimMode::Once => Trigger::Once,
        Some(c) if c.armed => Trigger::Fire,
        Some(c) if c.drop_off => Trigger::Dock,
        Some(_) => Trigger::None,
    }
}

/// How a track plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    /// Cycles seamlessly: loops all the time.
    Ambient,
    /// Ends away from where it starts: plays once, on an event.
    Event,
}

/// A track whose last key is further from its first than this share of the whole
/// path its keys travel is open-ended: it goes somewhere and stops. A cycle returns,
/// so its end-to-start distance is a few steps against a path many times longer.
const OPEN_ENDED: f32 = 0.5;

/// The length of the path a track's keys travel, and the distance from first to last.
fn path_span(keys: &Keys) -> (f32, f32) {
    fn go(n: usize, dist: impl Fn(usize, usize) -> f32) -> (f32, f32) {
        if n < 3 {
            return (0.0, 0.0);
        }
        ((1..n).map(|i| dist(i - 1, i)).sum(), dist(0, n - 1))
    }
    match keys {
        Keys::Matrix(k) => go(k.len(), |a, b| {
            k[a].m.iter().zip(&k[b].m).map(|(x, y)| (x - y).abs()).sum()
        }),
        Keys::Scale(k) => go(k.len(), |a, b| (k[a] - k[b]).abs()),
    }
}

/// Sorts a channel's keys. Fewer than three keys, or keys that never move, are
/// ambient (nothing to play).
pub fn classify(keys: &Keys) -> TrackKind {
    let (path, span) = path_span(keys);
    if path > 1e-4 && span > OPEN_ENDED * path {
        TrackKind::Event
    } else {
        TrackKind::Ambient
    }
}

/// An event track on a model: rests on its first key until its owner's event.
#[derive(Component)]
pub struct EventAnim {
    pub track: NodeAnim,
    /// The unit entity whose model this is (the one with `SimEntity`).
    pub root: Entity,
    /// Anim-clock time the current play began; `None` at rest.
    pub started: Option<f64>,
    /// Construction keeps the bay open until every worker has returned.
    held: bool,
    /// Fraction open when a held bay begins closing, including early cancellation.
    closing_from: Option<f32>,
    /// What starts it.
    pub trigger: Trigger,
    /// The trigger has been read from the unit's content.
    assigned: bool,
    /// Wall-clock time an idle track may play again.
    idle_from: f64,
    yard: Option<YardPlayback>,
}

impl EventAnim {
    pub fn new(track: NodeAnim, root: Entity) -> Self {
        EventAnim {
            track,
            root,
            started: None,
            held: false,
            closing_from: None,
            trigger: Trigger::Build,
            assigned: false,
            idle_from: 0.0,
            yard: None,
        }
    }
}

/// The pose `elapsed` seconds into a play (`None`: at rest). A play runs the track
/// forward over its period, then back over the same, and is over after both.
/// Returns the pose and whether the play is still going.
pub fn pose(track: &NodeAnim, elapsed: Option<f32>) -> (Transform, bool) {
    let Some(t) = elapsed else {
        return (track.pose_at(0.0), false);
    };
    if t >= 2.0 * track.period || t < 0.0 {
        return (track.pose_at(0.0), false);
    }
    let x = if t < track.period {
        t
    } else {
        2.0 * track.period - t
    };
    (track.pose_at(x / track.period), true)
}

/// The pose of a looped play `elapsed` seconds in (`None`: at rest on the first key):
/// forward over the period, then again, as the engine's flag 1 does.
pub fn loop_pose(track: &NodeAnim, elapsed: Option<f32>) -> Transform {
    let Some(t) = elapsed else {
        return track.pose_at(0.0);
    };
    track.loop_at(t)
}

/// The pose of a forward-once play `elapsed` seconds in: it holds the last key at the end
/// (the engine's flag 2); `None`: not started, the first key.
pub fn once_pose(track: &NodeAnim, elapsed: Option<f32>) -> Transform {
    let Some(t) = elapsed else {
        return track.pose_at(0.0);
    };
    track.pose_at((t.max(0.0) / track.period).min(1.0))
}

/// Whether the unit has finished construction (or never was under construction).
fn complete(link: &crate::sim_link::SimLink, id: sta_sim::EntityId) -> bool {
    link.curr().unit(id).is_some_and(|u| u.progress.is_none_or(|p| p >= sta_sim::Fixed::ONE))
}

/// The unit whose event tracks `event` plays, and the trigger kind it is for.
pub fn triggers(event: &SimEvent) -> Option<(sta_sim::EntityId, Trigger)> {
    match event {
        // Build arms, and the bay opening as the ship starts to come together.
        SimEvent::BuildStarted { builder, .. } => Some((*builder, Trigger::Build)),
        // The finished ship leaves: bay doors.
        SimEvent::Built { builder, .. } => Some((*builder, Trigger::Build)),
        // A weapon fires: turrets and the like.
        SimEvent::Fired { shooter, .. } | SimEvent::EmptyFireCycle { shooter, .. } => Some((*shooter, Trigger::Fire)),
        _ => None,
    }
}

/// Units whose models play forward once as they appear (`replacementAnimate`, the Fleet Operations games).
#[derive(Resource, Debug, Default)]
pub struct PlayOnArrival(pub std::collections::BTreeSet<sta_sim::EntityId>);

/// Gives each new event track its trigger from its unit's content. A track whose root has
/// no sim entity is idle; one whose unit's definition is not known (no content loaded)
/// keeps the build trigger it was made with.
pub fn assign_triggers(
    link: Res<crate::sim_link::SimLink>,
    content: Option<Res<crate::sim_link::ContentRes>>,
    roots: Query<&crate::sim_link::SimEntity>,
    mut fresh: Query<&mut EventAnim>,
) {
    for mut a in &mut fresh {
        if a.assigned {
            continue;
        }
        let unit = roots.get(a.root).ok().map(|id| id.0);
        let caps = match (unit, content.as_deref()) {
            (None, _) => None,
            (Some(id), Some(c)) => {
                let def = link.curr().unit(id).and_then(|u| c.0.unit(u.def));
                match def {
                    Some(d) => {
                        a.yard = d.animates_builds(c.0.profile()).then(YardPlayback::default);
                        Some(Caps::of(d, &c.0))
                    }
                    None => continue,
                }
            }
            (Some(_), None) => continue,
        };
        a.trigger = trigger_for(caps);
        a.assigned = true;
    }
}

/// Tracks of a model with no sim unit (the model viewer has no sim at all) play by
/// themselves: once forward and back, then a period of rest.
pub fn play_idle(clock: Res<AnimClock>, mut q: Query<&mut EventAnim>, owners: Query<(), With<crate::sim_link::SimEntity>>) {
    let wall = clock.wall();
    for mut a in &mut q {
        // No `SimEntity` on the root: nothing in the sim to wait for, whatever the
        // trigger said before content loaded.
        if owners.get(a.root).is_err() && a.trigger != Trigger::Idle {
            a.trigger = Trigger::Idle;
            a.assigned = true;
        }
        if a.trigger == Trigger::Idle && a.started.is_none() && wall >= a.idle_from {
            a.started = Some(wall);
            a.idle_from = wall + f64::from(3.0 * a.track.period); // two periods playing, one resting
        }
    }
}

/// Starts the event tracks of every builder an event names.
pub fn start_events(
    mut msgs: MessageReader<SimMsg>,
    content: Option<Res<crate::sim_link::ContentRes>>,
    ents: Res<SimEntities>,
    clock: Res<AnimClock>,
    mut q: Query<&mut EventAnim>,
) {
    let mut roots = std::collections::HashSet::new();
    for SimMsg(ev) in msgs.read() {
        // A shot animates its owner only if the weapon's ODF says so.
        if let SimEvent::Fired { weapon, .. } | SimEvent::EmptyFireCycle { weapon, .. } = ev
            && let Some(db) = content.as_deref().map(|c| &c.0)
            && let Some(w) = db.weapon(*weapon)
            && !owner_animates(w, db.profile())
        {
            continue;
        }
        if let Some((id, kind)) = triggers(ev)
            && let Some(root) = ents.0.get(&id)
        {
            roots.insert((*root, kind));
        }
    }
    if roots.is_empty() {
        return;
    }
    let now = clock.now();
    for mut a in &mut q {
        // A play in progress is not restarted.
        if a.started.is_none() && roots.contains(&(a.root, a.trigger)) {
            a.started = Some(now);
        }
    }
}

/// Drives the state-based triggers from the view: a drop-off's tracks start when a
/// freighter docks at it (the view's [`sta_sim::view::UnitFlags::DOCKED`]) and end when the
/// last one leaves; a `Once` unit's start when it is complete. Both read the view, so a unit
/// that is already docked or complete when the client joins or loads plays from the first frame.
pub fn track_docks(
    link: Res<crate::sim_link::SimLink>,
    clock: Res<AnimClock>,
    roots: Query<&crate::sim_link::SimEntity>,
    mut q: Query<&mut EventAnim>,
) {
    let now = clock.now();
    for mut a in &mut q {
        if !matches!(a.trigger, Trigger::Dock | Trigger::Once) {
            continue;
        }
        let Some(id) = roots.get(a.root).ok().map(|id| id.0) else { continue };
        if a.trigger == Trigger::Once {
            if a.started.is_none() && complete(&link, id) {
                a.started = Some(now);
            }
            continue;
        }
        let docked = link
            .curr()
            .unit(id)
            .is_some_and(|u| u.flags.contains(sta_sim::view::UnitFlags::DOCKED));
        match (docked, a.started.is_some()) {
            (true, false) => a.started = Some(now),
            (false, true) => a.started = None,
            _ => {}
        }
    }
}

/// How an ambient (cycle) track of a unit with a sim entity is held back.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub enum AmbientGate {
    /// Rests until a freighter docks, then loops while one is docked.
    Docked(Option<f64>),
    /// Plays forward once from the moment the unit is complete, then holds the last key.
    Once(Option<f64>),
    /// A shipyard's `buildAnimation`: the whole model follows its building.
    Yard(YardPlayback),
}

/// Whether the view shows `id` building: its production head has started.
fn unit_building(link: &crate::sim_link::SimLink, id: sta_sim::EntityId) -> bool {
    link.production().iter().any(|row| row.builder == id && row.jobs.first().is_some_and(|j| j.started))
}

/// A shipyard's `buildAnimation` in STA64's own profile: the model stands open while the yard does not build and shut
/// while it does. A change moves on from the pose the model has.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct YardPlayback {
    from: f32,
    since: Option<f64>,
    open: bool,
}

impl YardPlayback {
    fn pose(&mut self, track: &NodeAnim, now: f64, building: bool) -> Transform {
        let fraction = self.since.map_or(0.0, |since| {
            let step = (now - since).max(0.0) as f32 / track.period;
            (self.from + if self.open { step } else { -step }).clamp(0.0, 1.0)
        });
        if self.open == building {
            *self = YardPlayback { from: fraction, since: Some(now), open: !building };
        }
        track.pose_at(fraction)
    }
}

/// Whether a craft `id` built is still leaving through its build output.
fn unit_launching(link: &crate::sim_link::SimLink, id: sta_sim::EntityId) -> bool {
    link.curr().launching_yards.binary_search(&id).is_ok()
}

fn unit_docked(link: &crate::sim_link::SimLink, id: sta_sim::EntityId) -> bool {
    link.curr().unit(id).is_some_and(|u| u.flags.contains(sta_sim::view::UnitFlags::DOCKED))
}

/// Marks an ambient track as looked at, so it is gated once.
#[derive(Component)]
pub struct GateChecked;

/// What the unit's `animation` key and class make of its ambient tracks in STA64's own profile: a drop-off whose key
/// is off rests until docked, any unit with key 1 plays once. Any other keeps looping.
pub fn ambient_gate(mode: AnimMode, transfer: bool) -> Option<AmbientGate> {
    match (mode, transfer) {
        (AnimMode::Once, _) => Some(AmbientGate::Once(None)),
        (AnimMode::Off, true) => Some(AmbientGate::Docked(None)),
        _ => None,
    }
}

/// On the root of a model that is not itself the entity of a sim unit: a map object the sim does not hold (a nebula), the
/// pivot a planet, a moon, a black hole or a nebula turns on, or a picture of a class (a placement ghost, a hull in its
/// yard, a disguise). Its tracks play as the object's own `animation` key and class say; no event plays them. Without it
/// such a model loops (the model viewer, effects).
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct SceneryTracks {
    class: String,
    key: Option<i64>,
    mode: AnimMode,
}

impl SceneryTracks {
    pub fn of(def: &sta_content::UnitDef) -> Self {
        SceneryTracks { class: def.class.0.clone(), key: def.raw.i64("animation"), mode: AnimMode::of(def) }
    }

    /// How an original game plays the tracks of such a model made at `now`.
    fn motion(&self, profile: sta_content::Profile, now: f64) -> Option<Motion> {
        Motion::of(profile, &self.class, self.key, now)
    }
}

/// Ambient tracks not yet looked at.
type UngatedAmbient = (With<NodeAnim>, Without<EventAnim>, Without<GateChecked>, Without<WithModel>);

/// Gives each ambient track its gate once its unit's definition is known.
pub fn assign_gates(
    mut commands: Commands,
    link: Res<crate::sim_link::SimLink>,
    content: Option<Res<crate::sim_link::ContentRes>>,
    roots: Query<&crate::sim_link::SimEntity>,
    scenery: Query<&SceneryTracks>,
    fresh: Query<(Entity, &crate::render::appearance::ModelNode), UngatedAmbient>,
) {
    // `try_insert`: an effect whose time is up (`fx::weapons`) or a unit gone or drawn anew (`units::sync_units`) takes
    // its parts with it in the same frame.
    for (e, node) in &fresh {
        let Ok(id) = roots.get(node.root).map(|id| id.0) else {
            // No sim unit: scenery by its own class, anything else (the model viewer, effects) loops.
            let mut ec = commands.entity(e);
            ec.try_insert(GateChecked);
            if let Some(gate) = scenery.get(node.root).ok().and_then(|s| ambient_gate(s.mode, false)) {
                ec.try_insert(gate);
            }
            continue;
        };
        let Some(c) = content.as_deref() else { continue };
        let Some(def) = link.curr().unit(id).and_then(|u| c.0.unit(u.def)) else { continue };
        let caps = Caps::of(def, &c.0);
        let mut ec = commands.entity(e);
        ec.try_insert(GateChecked);
        if def.animates_builds(c.0.profile()) {
            ec.try_insert(AmbientGate::Yard(YardPlayback::default()));
        } else if let Some(g) = ambient_gate(caps.mode, caps.transfer) {
            ec.try_insert(g);
        }
    }
}

/// Poses gated ambient tracks.
pub fn play_gated(
    link: Res<crate::sim_link::SimLink>,
    clock: Res<AnimClock>,
    roots: Query<&crate::sim_link::SimEntity>,
    scenery: Query<(), With<SceneryTracks>>,
    mut q: Query<(&NodeAnim, &crate::render::appearance::ModelNode, &mut AmbientGate, &mut Transform)>,
) {
    let now = clock.now();
    for (track, node, mut gate, mut tf) in &mut q {
        // None: scenery the sim does not hold under this entity ([`SceneryTracks`]), which no event plays.
        let id = roots.get(node.root).ok().map(|id| id.0);
        if id.is_none() && !scenery.contains(node.root) {
            // A unit's drawing that is no unit any more, a station's last-seen copy: it keeps the pose it had.
            continue;
        }
        let (next, pose) = match *gate {
            AmbientGate::Docked(start) => {
                let docked = id.and_then(|id| link.curr().unit(id)).is_some_and(|u| u.flags.contains(sta_sim::view::UnitFlags::DOCKED));
                let start = match (docked, start) {
                    (true, None) => Some(now),
                    (false, Some(_)) => None,
                    (_, s) => s,
                };
                (AmbientGate::Docked(start), loop_pose(track, start.map(|s| (now - s) as f32)))
            }
            AmbientGate::Once(start) => {
                let start = start.or_else(|| id.is_none_or(|id| complete(&link, id)).then_some(now));
                (AmbientGate::Once(start), once_pose(track, start.map(|s| (now - s) as f32)))
            }
            AmbientGate::Yard(mut yard) => {
                let pose = yard.pose(track, now, id.is_some_and(|id| unit_building(&link, id)));
                (AmbientGate::Yard(yard), pose)
            }
        };
        if *gate != next {
            *gate = next;
        }
        if *tf != pose {
            *tf = pose;
        }
    }
}

/// The node of a transfer station's model that the original engine draws only while a freighter
/// is docked (lookup name; read from the executable, static, both games: class `mining`).
const DOCK_ONLY_NODE: &str = "oreglow";

/// A model node named [`DOCK_ONLY_NODE`].
#[derive(Component, Default)]
pub struct DockOnly {
    /// [`show_docked_nodes`] hid it, so it is the one to show it again.
    hidden: bool,
}

pub fn mark_dock_only(mut commands: Commands, fresh: Query<(Entity, &Name), Added<crate::render::appearance::ModelNode>>) {
    for (e, name) in &fresh {
        if name.eq_ignore_ascii_case(DOCK_ONLY_NODE) {
            commands.entity(e).insert(DockOnly::default());
        }
    }
}

/// Hides a `mining` class model's [`DOCK_ONLY_NODE`] (and so everything under it) unless a
/// freighter is docked; a model with no sim unit (a placement preview) has none docked.
/// Runs after every `Update` system that shows model nodes, so an idle node stays hidden
/// when appearance or damage states show it again.
pub fn show_docked_nodes(
    link: Res<crate::sim_link::SimLink>,
    content: Option<Res<crate::sim_link::ContentRes>>,
    roots: Query<(Option<&crate::sim_link::SimEntity>, Option<&crate::render::appearance::ModelInstance>)>,
    mut q: Query<(&crate::render::appearance::ModelNode, &mut DockOnly, &mut Visibility)>,
) {
    let Some(content) = content else { return };
    for (node, mut gate, mut visibility) in &mut q {
        let Ok((sim, instance)) = roots.get(node.root) else { continue };
        let unit = sim.and_then(|s| link.curr().unit(s.0));
        let Some(def) = instance.map(|i| i.def).or_else(|| unit.map(|u| u.def)).and_then(|k| content.0.unit(k)) else { continue };
        if def.class.0 != "mining" {
            continue;
        }
        if unit.is_some_and(|u| u.flags.contains(sta_sim::view::UnitFlags::DOCKED)) {
            if gate.hidden {
                gate.hidden = false;
                visibility.set_if_neq(Visibility::Inherited);
            }
        } else {
            gate.hidden = true;
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

/// Poses event tracks: at rest on the first key, or mid-play.
pub fn play_events(clock: Res<AnimClock>,
    link: Option<Res<crate::sim_link::SimLink>>,
    bays: Option<Res<crate::render::fx::specials::ConstructionBays>>,
    roots: Query<&crate::sim_link::SimEntity>,
    mut q: Query<(&mut EventAnim, &mut Transform)>,
) {
    let now = clock.now();
    for (mut a, mut tf) in &mut q {
        let owner = roots.get(a.root).ok().map(|id| id.0);
        let EventAnim { yard, track, .. } = &mut *a;
        if let Some(yard) = yard {
            let pose = yard.pose(track, now, owner.zip(link.as_deref()).is_some_and(|(id, l)| unit_building(l, id)));
            if *tf != pose { *tf = pose; }
            continue;
        }
        if matches!(a.trigger, Trigger::Dock | Trigger::Loop | Trigger::Once) {
            let elapsed = a.started.map(|s| (now - s) as f32);
            let p = match a.trigger {
                Trigger::Once => once_pose(&a.track, elapsed),
                Trigger::Loop => loop_pose(&a.track, Some(now as f32)),
                _ => loop_pose(&a.track, elapsed),
            };
            if *tf != p {
                *tf = p;
            }
            continue;
        }
        let held = a.trigger == Trigger::Build && owner.is_some_and(|id| bays.as_ref().is_some_and(|b| b.open.contains(&id)));
        let at = if a.trigger == Trigger::Idle { clock.wall() } else { now };
        let (p, going) = construction_pose(&mut a, at, held);
        if !going && a.started.is_some() {
            a.started = None;
        }
        if *tf != p {
            *tf = p;
        }
    }
}

/// Construction uses the existing event track in two halves: open and hold,
/// then close after the last worker is home. Other launches retain their
/// forward/back event behavior. Reopening a closing bay preserves its pose.
fn construction_pose(a: &mut EventAnim, now: f64, held: bool) -> (Transform, bool) {
    let fraction = |a: &EventAnim| {
        let elapsed = a.started.map_or(0.0, |s| (now - s).max(0.0) as f32);
        match a.closing_from {
            Some(from) => (from - elapsed / a.track.period).clamp(0.0, 1.0),
            None => (elapsed / a.track.period).clamp(0.0, 1.0),
        }
    };
    if held && !a.held {
        let from = if a.closing_from.is_some() {
            fraction(a)
        } else {
            0.0
        };
        a.started = Some(now - f64::from(from * a.track.period));
        a.closing_from = None;
    } else if !held && a.held {
        a.closing_from = Some(fraction(a));
        a.started = Some(now);
    }
    a.held = held;
    if held || a.closing_from.is_some() {
        let open = fraction(a);
        let going = held || open > 0.0;
        if !going {
            a.closing_from = None;
        }
        (a.track.pose_at(open), going)
    } else {
        pose(&a.track, a.started.map(|s| (now - s) as f32))
    }
}

/// The systems that move an original game's units and pictures, each model as one.
pub fn whole_models() -> impl IntoScheduleConfigs<bevy::ecs::system::ScheduleSystem, ()> {
    (motion::follow_units, motion::adopt_tracks, motion::pose_models).chain()
}

pub fn add_systems(app: &mut App) {
    use crate::app::GameSet;
    app.add_message::<SimMsg>().init_resource::<ModelMotions>().add_systems(
        Update,
        (
            // An original game's units and pictures, whole models ...
            whole_models(),
            // ... and what is left, track by track.
            (assign_triggers, assign_gates, play_idle, start_events, track_docks, play_gated, play_events).chain(),
        )
            .chain()
            .after(crate::render::fx::specials::ConstructionSet)
            .in_set(GameSet::Interpolate)
            .run_if(resource_exists::<crate::sim_link::SimLink>),
    )
    .add_systems(
        PostUpdate,
        (mark_dock_only, show_docked_nodes)
            .chain()
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .run_if(resource_exists::<crate::sim_link::SimLink>),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_assets::a2fmt::Matrix34;

    fn mat(x: f32) -> Matrix34 {
        let mut m = Matrix34::IDENTITY;
        m.m[9] = x;
        m
    }

    #[test]
    fn open_ended_tracks_are_events_and_cycles_ambient() {
        // A door: slides out over 20 keys and stops.
        let door = Keys::Matrix((0..20).map(|i| mat(i as f32)).collect());
        assert_eq!(classify(&door), TrackKind::Event);
        // A spinning thing: sweeps a circle, last key one step before the first.
        let spin = Keys::Scale(
            (0..20)
                .map(|i| (i as f32 / 20.0 * std::f32::consts::TAU).sin())
                .collect(),
        );
        assert_eq!(classify(&spin), TrackKind::Ambient);
        // Out and back within the period: a cycle.
        let pulse = Keys::Matrix((0..20).map(|i| mat((i as f32 - 10.0).abs())).collect());
        assert_eq!(classify(&pulse), TrackKind::Ambient);
        assert_eq!(
            classify(&Keys::Matrix(vec![mat(0.0); 10])),
            TrackKind::Ambient
        );
    }

    fn door() -> NodeAnim {
        NodeAnim {
            period: 2.0,
            base: Transform::IDENTITY,
            keys: AnimKeys::Matrix(
                (0..20)
                    .map(|i| Transform::from_xyz(i as f32, 0.0, 0.0))
                    .collect(),
            ),
        }
    }

    /// STA64's own yard with `buildAnimation` stands open while idle and moves on from the pose it has.
    #[test]
    fn a_native_build_animation_yard_moves_between_its_two_ends() {
        let door = door();
        let mut yard = YardPlayback::default();
        let mut position = |second, building| yard.pose(&door, second, building).translation.x;
        assert_eq!(position(0.0, false), 0.0);
        assert!((position(1.0, false) - 9.5).abs() < 0.6, "half way open");
        assert!((position(1.0, true) - 9.5).abs() < 0.6, "no jump");
        assert_eq!(position(6.0, true), 0.0);
        assert_eq!(position(6.0, false), 0.0);
        assert_eq!(position(9.0, false), 19.0);
    }

    #[test]
    fn pose_rests_plays_forward_and_back_once() {
        let d = door();
        assert_eq!(pose(&d, None), (Transform::IDENTITY, false));
        let (mid, going) = pose(&d, Some(1.0));
        assert!(going && mid.translation.x > 8.0);
        let (back, going) = pose(&d, Some(3.9));
        assert!(going && back.translation.x < 2.0);
        assert_eq!(pose(&d, Some(4.1)), (Transform::IDENTITY, false));
    }

    #[test]
    fn construction_holds_the_bay_until_workers_return_then_closes() {
        let mut a = EventAnim::new(door(), Entity::PLACEHOLDER);
        assert_eq!(construction_pose(&mut a, 10.0, true).0.translation.x, 0.0);
        assert_eq!(construction_pose(&mut a, 11.0, true).0.translation.x, 10.0);
        assert_eq!(construction_pose(&mut a, 50.0, true).0.translation.x, 19.0);
        // A paused clock produces exactly the same pose.
        assert_eq!(construction_pose(&mut a, 50.0, true).0.translation.x, 19.0);
        assert_eq!(construction_pose(&mut a, 51.0, false).0.translation.x, 19.0);
        assert_eq!(construction_pose(&mut a, 52.0, false).0.translation.x, 10.0);
        let (shut, going) = construction_pose(&mut a, 53.0, false);
        assert_eq!(shut.translation.x, 0.0);
        assert!(!going);
    }

    #[test]
    fn cancelled_build_closes_from_current_pose_and_new_build_reopens() {
        let mut a = EventAnim::new(door(), Entity::PLACEHOLDER);
        construction_pose(&mut a, 0.0, true);
        let before_cancel = construction_pose(&mut a, 0.8, true).0;
        assert_eq!(construction_pose(&mut a, 0.8, false).0, before_cancel);
        let closing = construction_pose(&mut a, 1.0, false).0;
        assert!(closing.translation.x < before_cancel.translation.x);
        assert_eq!(construction_pose(&mut a, 1.0, true).0, closing);
        assert!(construction_pose(&mut a, 1.5, true).0.translation.x > closing.translation.x);
    }

    /// An idle ship's bay stays shut; a launch event plays it once.
    #[test]
    fn idle_bay_is_shut_and_a_launch_plays_it_once() {
        use sta_sim::command::LocalRouter;
        use sta_sim::fake::ScriptedSource;
        let db = sta_content::fake::db();
        let text = r#"{ units: [{ id: 1, def: "fx_cruiser", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }],
            events: [{ at: 30, event: { Built: { builder: 1, id: 2 } } }] }"#;
        let source = ScriptedSource::from_json5(text, &db).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1.0 / 60.0),
            ))
            .configure_sets(
                Update,
                (
                    crate::app::GameSet::SimLink,
                    crate::app::GameSet::Interpolate,
                )
                    .chain(),
            )
            .add_plugins(crate::sim_link::SimLinkPlugin)
            .init_resource::<SimEntities>()
            .insert_resource(crate::sim_link::SimLink::new(
                Box::new(source),
                Box::new(LocalRouter::new()),
                sta_sim::PlayerId(0),
            ));
        add_systems(&mut app);
        app.update();
        let root = app
            .world_mut()
            .spawn(crate::sim_link::SimEntity(sta_sim::EntityId(1)))
            .id();
        app.world_mut()
            .resource_mut::<SimEntities>()
            .0
            .insert(sta_sim::EntityId(1), root);
        let node = app
            .world_mut()
            .spawn((EventAnim::new(door(), root), Transform::IDENTITY))
            .id();
        let x = |app: &App| app.world().get::<Transform>(node).unwrap().translation.x;
        let mut peak = 0.0f32;
        let mut peak_before = 0.0f32;
        for frame in 0..600 {
            app.update();
            if frame < 20 {
                peak_before = peak_before.max(x(&app));
            }
            peak = peak.max(x(&app));
        }
        assert_eq!(peak_before, 0.0, "shut while idle");
        assert!(peak > 10.0, "launch opened the bay, peak {peak}");
        assert_eq!(x(&app), 0.0, "and it shut again: played once, not looping");
        assert!(
            app.world()
                .get::<EventAnim>(node)
                .unwrap()
                .started
                .is_none()
        );
    }

    /// The highest the door gets when unit 1 of `def` (with the fake content loaded) has
    /// `event` (a JSON5 `SimEvent`) happen at tick 30.
    fn peak_after(def: &str, event: &str) -> f32 {
        use sta_sim::command::LocalRouter;
        use sta_sim::fake::ScriptedSource;
        let db = sta_content::fake::db();
        let text = format!(
            "{{ units: [{{ id: 1, def: \"{def}\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }}],
               events: [{{ at: 30, event: {event} }}] }}"
        );
        let source = ScriptedSource::from_json5(&text, &db).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 60.0)))
            .configure_sets(Update, (crate::app::GameSet::SimLink, crate::app::GameSet::Interpolate).chain())
            .add_plugins(crate::sim_link::SimLinkPlugin)
            .init_resource::<SimEntities>()
            .insert_resource(crate::sim_link::ContentRes(std::sync::Arc::new(db)))
            .insert_resource(crate::sim_link::SimLink::new(Box::new(source), Box::new(LocalRouter::new()), sta_sim::PlayerId(0)));
        add_systems(&mut app);
        app.update();
        let root = app.world_mut().spawn(crate::sim_link::SimEntity(sta_sim::EntityId(1))).id();
        app.world_mut().resource_mut::<SimEntities>().0.insert(sta_sim::EntityId(1), root);
        let node = app.world_mut().spawn((EventAnim::new(door(), root), Transform::IDENTITY)).id();
        let mut peak = 0.0f32;
        for _ in 0..600 {
            app.update();
            peak = peak.max(app.world().get::<Transform>(node).unwrap().translation.x);
        }
        peak
    }

    #[test]
    fn what_a_unit_can_do_picks_its_trigger() {
        let c = |builds, armed, drop_off| Some(Caps { builds, armed, drop_off, transfer: false, mode: AnimMode::Off });
        assert_eq!(trigger_for(c(true, true, false)), Trigger::Build);
        assert_eq!(trigger_for(c(true, false, true)), Trigger::Build);
        assert_eq!(trigger_for(c(false, true, false)), Trigger::Fire);
        // An armed drop-off keeps its weapons' tracks on its shots.
        assert_eq!(trigger_for(c(false, true, true)), Trigger::Fire);
        assert_eq!(trigger_for(c(false, false, true)), Trigger::Dock);
        assert_eq!(trigger_for(c(false, false, false)), Trigger::None);
        assert_eq!(trigger_for(None), Trigger::Idle);
        // The unit's `animation` key outranks everything but a bay.
        let m = |mode, armed| Some(Caps { builds: false, armed, drop_off: true, transfer: false, mode });
        assert_eq!(trigger_for(m(AnimMode::Loop, true)), Trigger::Loop);
        assert_eq!(trigger_for(m(AnimMode::Once, false)), Trigger::Once);
        let yard = Some(Caps { builds: true, armed: false, drop_off: false, transfer: false, mode: AnimMode::Loop });
        assert_eq!(trigger_for(yard), Trigger::Build);
    }

    fn odf(text: &str) -> std::sync::Arc<sta_odf::Odf> {
        let text = text.to_owned();
        std::sync::Arc::new(sta_odf::resolve("u", &mut |_| Some(text.clone())).unwrap())
    }

    fn unit(class: &str, starbase: bool, odf_text: &str) -> sta_content::UnitDef {
        let mut d = sta_content::UnitDef::new("x", class);
        d.is_starbase = starbase;
        d.raw = odf(&format!("[GameObjectClass]\nclassLabel = \"{class}\"\n{odf_text}\n"));
        d
    }

    #[test]
    fn caps_are_read_from_the_class_and_the_starbase_flag() {
        let db = sta_content::fake::db();
        let of = |class: &str, starbase: bool| Caps::of(&unit(class, starbase, ""), &db).drop_off;
        assert!(of("mining", false) && of("p_mining", false) && of("starbase", false));
        assert!(!of("sensor", true), "the is_starbase flag does not make a drop-off");
        let transfer = |class: &str, odf: &str| Caps::of(&unit(class, false, odf), &db).transfer;
        assert!(transfer("mining", "") && transfer("starbase", "dockingHardpoint = \"hp31\""));
        assert!(!transfer("starbase", "") && !transfer("shipyard", ""));
        assert!(!of("shipyard", true) && !of("pod", true) && !of("sensor", false) && !of("freighter", false));
    }

    /// `animation`: absent and 0 and 3 off, 1 once, 2 loop (executable, static; the ODF
    /// comments say the same: "play forward when construction is finished", "looped").
    #[test]
    fn the_animation_key_gives_the_mode() {
        let mode = |t: &str| AnimMode::of(&unit("sensor", false, t));
        assert_eq!(mode(""), AnimMode::Off);
        assert_eq!(mode("animation = 0"), AnimMode::Off);
        assert_eq!(mode("animation = 3"), AnimMode::Off);
        assert_eq!(mode("animation = 1"), AnimMode::Once);
        assert_eq!(mode("animation = 2"), AnimMode::Loop);
        assert_eq!(mode("animation = 4"), AnimMode::Loop, "a value the engine does not know leaves the model looping");
        assert_eq!(mode("animation = -1"), AnimMode::Loop);
    }

    /// Sweep M3: `buildAnimation` is a shipyard's, read as a number; off by default.
    #[test]
    fn build_animation_is_a_shipyards_key() {
        let p = sta_content::Profile::Sta2Classic;
        assert!(unit("shipyard", false, "buildAnimation = 1").animates_builds(p));
        assert!(unit("shipyard", false, "buildAnimation = 2").animates_builds(p));
        assert!(!unit("shipyard", false, "buildAnimation = 0").animates_builds(p));
        assert!(!unit("shipyard", false, "").animates_builds(p));
        assert!(!unit("sensor", false, "buildAnimation = 1").animates_builds(p));
    }

    #[test]
    fn ambient_tracks_are_gated_by_the_key_and_the_dock() {
        assert_eq!(ambient_gate(AnimMode::Off, true), Some(AmbientGate::Docked(None)));
        assert_eq!(ambient_gate(AnimMode::Once, false), Some(AmbientGate::Once(None)));
        assert_eq!(ambient_gate(AnimMode::Loop, true), None);
        assert_eq!(ambient_gate(AnimMode::Loop, false), None);
        assert_eq!(ambient_gate(AnimMode::Off, false), None);
    }

    /// A weapon's shots animate its owner only if its ODF says `animateOwner`; a weapon with no
    /// ODF text behind it keeps the old "every shot" behaviour.
    #[test]
    fn a_weapon_animates_its_owner_by_its_odf() {
        use sta_content::Profile;
        let mut w = sta_content::WeaponDef::new("w", "cannon", sta_content::WeaponKind::Beam);
        assert!(owner_animates(&w, Profile::Sta2Classic), "no ODF text");
        w.raw = odf("[GameObjectClass]\nclassLabel = \"cannon\"\n");
        assert!(!owner_animates(&w, Profile::Sta2Classic));
        w.raw = odf("[GameObjectClass]\nclassLabel = \"cannon\"\nanimateOwner = 1\n");
        assert!(owner_animates(&w, Profile::Sta2Classic));
        assert!(owner_animates(&w, Profile::Fo4));
        // Armada I has no such key: the line has no effect there.
        assert!(!owner_animates(&w, Profile::Sta1Classic));
    }

    const FIRED: &str = "{ Fired: { shooter: 1, weapon: 0, hardpoint: 0, target: { Entity: 1 } } }";
    const BUILT: &str = "{ Built: { builder: 1, id: 2 } }";

    /// An armed unit's event tracks play when it fires, and not when a ship leaves it.
    #[test]
    fn an_armed_units_track_plays_on_its_own_shot() {
        assert!(peak_after("fx_cruiser", FIRED) > 10.0);
        assert_eq!(peak_after("fx_cruiser", BUILT), 0.0);
        // `forceAudioVisual`: a volley that made no shot plays them too.
        assert!(peak_after("fx_cruiser", "{ EmptyFireCycle: { shooter: 1, weapon: 0 } }") > 10.0);
    }

    /// A builder's tracks play on a build or launch, not on its guns.
    #[test]
    fn a_builders_track_plays_on_a_launch_and_not_on_a_shot() {
        assert!(peak_after("fx_yard", BUILT) > 10.0);
        assert_eq!(peak_after("fx_yard", FIRED), 0.0);
    }

    /// A unit that neither builds nor fires has no sim event for its track: it rests.
    #[test]
    fn a_unit_with_no_event_to_wait_for_rests() {
        assert_eq!(peak_after("fx_miner", FIRED), 0.0);
        assert_eq!(peak_after("fx_miner", BUILT), 0.0);
    }

    /// A source that raises `DOCKED` on unit 1 for ticks `from..to`, as the sim does while a
    /// freighter unloads there.
    struct DockSource {
        inner: sta_sim::fake::ScriptedSource,
        from: u64,
        to: u64,
        tick: u64,
    }

    impl DockSource {
        fn flagged(&self, v: std::sync::Arc<sta_sim::WorldView>) -> std::sync::Arc<sta_sim::WorldView> {
            let mut v = (*v).clone();
            let on = (self.from..self.to).contains(&self.tick);
            for u in &mut v.units {
                u.flags = u.flags.with(sta_sim::view::UnitFlags::DOCKED, on);
            }
            std::sync::Arc::new(v)
        }
    }

    impl sta_sim::WorldSource for DockSource {
        sta_sim::stateless_source!();
        fn step(&mut self, c: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
            self.tick += 1;
            let mut out = self.inner.step(c);
            out.view = self.flagged(out.view);
            out
        }
        fn view(&self) -> std::sync::Arc<sta_sim::WorldView> {
            self.flagged(self.inner.view())
        }
    }

    /// The door's x at each frame while unit 1 (a drop-off with no build list and no weapons)
    /// is docked at for ticks 30..`to`; `joined`: the client starts with the unit already docked.
    fn dock_app(to: u64, joined: bool) -> (App, Entity) {
        dock_app_of("mining", to, joined)
    }

    /// [`dock_app`] with unit 1 of ODF class `class`.
    fn dock_app_of(class: &str, to: u64, joined: bool) -> (App, Entity) {
        use sta_sim::command::LocalRouter;
        let mut db = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder().profile(db.profile()).features(db.features().clone());
        for u in db.units() {
            builder = builder.unit(u.clone());
        }
        for w in db.weapons() {
            builder = builder.weapon(w.clone());
        }
        db = builder.unit(sta_content::UnitDef::new("fx_dock", class)).build().unwrap();
        let text = "{ units: [{ id: 1, def: \"fx_dock\", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }], events: [] }";
        let inner = sta_sim::fake::ScriptedSource::from_json5(text, &db).unwrap();
        let src = DockSource { inner, from: if joined { 0 } else { 30 }, to, tick: 0 };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 60.0)))
            .configure_sets(Update, (crate::app::GameSet::SimLink, crate::app::GameSet::Interpolate).chain())
            .add_plugins(crate::sim_link::SimLinkPlugin)
            .init_resource::<SimEntities>()
            .insert_resource(crate::sim_link::ContentRes(std::sync::Arc::new(db)))
            .insert_resource(crate::sim_link::SimLink::new(Box::new(src), Box::new(LocalRouter::new()), sta_sim::PlayerId(0)));
        add_systems(&mut app);
        app.update();
        let root = app.world_mut().spawn(crate::sim_link::SimEntity(sta_sim::EntityId(1))).id();
        app.world_mut().resource_mut::<SimEntities>().0.insert(sta_sim::EntityId(1), root);
        (app, root)
    }

    fn dock_run(to: u64, frames: usize, joined: bool) -> Vec<f32> {
        let (mut app, root) = dock_app(to, joined);
        let node = app.world_mut().spawn((EventAnim::new(door(), root), Transform::IDENTITY)).id();
        (0..frames)
            .map(|_| {
                app.update();
                app.world().get::<Transform>(node).unwrap().translation.x
            })
            .collect()
    }

    #[test]
    fn gating_a_track_tolerates_its_model_going_in_the_same_frame() {
        #[derive(Component)]
        struct Going;

        fn take_away(mut commands: Commands, going: Query<Entity, With<Going>>) {
            for e in &going {
                commands.entity(e).despawn();
            }
        }

        let (mut app, unit) = dock_app(300, false);
        let world = app.world_mut();
        let track = |world: &mut World, root: Entity, going: bool| {
            let e = world.spawn((door(), crate::render::appearance::ModelNode { root, index: 0 }, Transform::IDENTITY)).id();
            if going {
                world.entity_mut(e).insert(Going);
            }
            e
        };
        // A part of a unit, and one of a model no sim unit stands behind (an effect, a projection, a map object).
        let model = world.spawn_empty().id();
        let gone = [track(world, unit, true), track(world, model, true)];
        let kept = [track(world, unit, false), track(world, model, false)];
        let mut schedule = Schedule::default();
        schedule.add_systems((take_away, assign_gates).chain_ignore_deferred());
        schedule.run(world);
        assert!(gone.iter().all(|&e| world.get_entity(e).is_err()));
        assert!(kept.iter().all(|&e| world.get::<GateChecked>(e).is_some()));
        assert!(world.get::<AmbientGate>(kept[0]).is_some(), "the drop-off's track is gated");
    }

    /// An ambient (cycle) track of a drop-off whose ODF has no `animation` key rests until a
    /// freighter docks, loops while it is docked and rests again after: the stock mining
    /// stations (A1 and A2 `fmining`, `kmining`, `rmining`, `bmining`).
    #[test]
    fn an_ambient_track_of_a_drop_off_loops_only_while_docked() {
        let (mut app, root) = dock_app(300, false);
        let node = app
            .world_mut()
            .spawn((
                door(),
                crate::render::appearance::ModelNode { root, index: 0 },
                Transform::IDENTITY,
            ))
            .id();
        let xs: Vec<f32> = (0..900)
            .map(|_| {
                app.update();
                app.world().get::<Transform>(node).unwrap().translation.x
            })
            .collect();
        assert!(xs[..40].iter().all(|&x| x == 0.0), "rests before the dock");
        assert!(xs[100..560].iter().cloned().fold(0.0, f32::max) > 10.0, "loops while docked");
        assert!(xs[700..].iter().all(|&x| x == 0.0), "rests after");
        assert!(app.world().get::<AmbientGate>(node).is_some());
    }

    /// A drop-off's track loops while a freighter is docked and rests on the first key before
    /// and after (the engine's flag 1 when the freighter docks, animation off when it leaves).
    #[test]
    fn a_drop_offs_track_loops_while_docked_and_rests_otherwise() {
        // 60 fps frames; the sim ticks at 30 Hz, so tick 30..300 is about frames 60..600.
        let xs = dock_run(300, 900, false);
        assert!(xs[..40].iter().all(|&x| x == 0.0), "rests before the dock");
        let docked = &xs[100..560];
        assert!(docked.iter().cloned().fold(0.0, f32::max) > 10.0, "plays while docked");
        // Looped: with a 2 s period it passes the first key again during the dock.
        let wraps = docked.windows(2).filter(|w| w[1] < w[0]).count();
        assert!(wraps >= 2, "wraps {wraps}");
        assert!(xs[700..].iter().all(|&x| x == 0.0), "rests after the dock");
    }

    /// A transfer station's dock-only node is hidden while idle, shown while a freighter is
    /// docked and hidden again after, even though another system shows every node each frame
    /// (as appearance does). Other nodes are left alone.
    #[test]
    fn a_stations_dock_only_node_shows_only_while_docked() {
        let (mut app, root) = dock_app(300, false);
        let node = |app: &mut App, name: &str| {
            app.world_mut()
                .spawn((Name::new(name.to_owned()), crate::render::appearance::ModelNode { root, index: 0 }, Visibility::Inherited))
                .id()
        };
        let glow = node(&mut app, &DOCK_ONLY_NODE.to_ascii_uppercase());
        let hull = node(&mut app, "hull");
        app.add_systems(Update, |mut q: Query<&mut Visibility>| q.iter_mut().for_each(|mut v| *v = Visibility::Inherited));
        let shown = |app: &App, e| *app.world().get::<Visibility>(e).unwrap() != Visibility::Hidden;
        let frames: Vec<bool> = (0..900)
            .map(|_| {
                app.update();
                assert!(shown(&app, hull));
                shown(&app, glow)
            })
            .collect();
        assert!(frames[..40].iter().all(|&v| !v), "hidden before the dock");
        assert!(frames[100..560].iter().all(|&v| v), "shown while docked");
        assert!(frames[700..].iter().all(|&v| !v), "hidden after");
    }

    /// With no other writer the node comes back by itself; a unit of another class keeps it.
    #[test]
    fn the_dock_only_rule_restores_the_node_and_is_the_mining_class_only() {
        let (mut app, root) = dock_app(300, false);
        let glow = app
            .world_mut()
            .spawn((Name::new(DOCK_ONLY_NODE), crate::render::appearance::ModelNode { root, index: 0 }, Visibility::Inherited))
            .id();
        let visibility = |app: &App| *app.world().get::<Visibility>(glow).unwrap();
        for _ in 0..30 {
            app.update();
        }
        assert_eq!(visibility(&app), Visibility::Hidden);
        for _ in 0..200 {
            app.update();
        }
        assert_eq!(visibility(&app), Visibility::Inherited);

        // The same node on a unit that is not a transfer station.
        let (mut app, root) = dock_app_of("starbase", 300, false);
        let glow = app
            .world_mut()
            .spawn((Name::new(DOCK_ONLY_NODE), crate::render::appearance::ModelNode { root, index: 0 }, Visibility::Inherited))
            .id();
        for _ in 0..30 {
            app.update();
        }
        assert_eq!(*app.world().get::<Visibility>(glow).unwrap(), Visibility::Inherited);
    }

    /// A client that joins (or loads a snapshot) while a freighter is docked plays at once:
    /// the state is in the view, not in an event it missed.
    #[test]
    fn a_client_joining_mid_dock_shows_the_dock_animation() {
        let xs = dock_run(10_000, 200, true);
        assert!(xs[..200].iter().cloned().fold(0.0, f32::max) > 10.0);
    }

    /// A model with no sim unit plays by itself, on the wall clock, and rests between.
    #[test]
    fn a_model_with_no_sim_unit_plays_on_its_own_and_rests_between() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 30.0)))
            .insert_resource(AnimClock::default())
            .add_systems(Update, (crate::clock::advance_idle_clock, play_idle, play_events).chain());
        let root = app.world_mut().spawn_empty().id();
        let node = app.world_mut().spawn((EventAnim::new(door(), root), Transform::IDENTITY)).id();
        let (mut peaks, mut shut_after) = (0, false);
        let mut was_open = false;
        for _ in 0..600 {
            app.update();
            let open = app.world().get::<Transform>(node).unwrap().translation.x > 10.0;
            if open && !was_open {
                peaks += 1;
            }
            if was_open && !open {
                shut_after = true;
            }
            was_open = open;
        }
        // The door is 2 s each way (4 s a play) and rests a period (2 s): 20 s is three plays.
        assert!((3..=4).contains(&peaks) && shut_after, "plays: {peaks}");
        assert!(app.world().get::<EventAnim>(node).unwrap().trigger == Trigger::Idle);
    }
}

#[cfg(test)]
mod motion_tests;
#[cfg(test)]
mod rules_tests;
