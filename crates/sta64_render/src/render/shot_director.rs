//! The shot director of the Armada II cinematic window (#1167): which event the window follows, when it switches and
//! how the camera stands. Pure rules, no Bevy systems; `action_camera/a2.rs` feeds it and reads it.
//!
//! Grade of every rule below: read from the executable, static (a read of the engine's shot director and camera
//! code), except where a line says "ours". **Nothing here is measured.** The Armada I window keeps its own rules
//! (`action_camera.rs`); these are not assumed to carry over to it.
//!
//! - **Shots.** An event adds a shot with a base priority, a duration, a size and two movements ([`ShotKind`]). A shot's
//!   live priority is its base priority times the share of its duration still left, so it decays to nothing.
//! - **Scenes.** A new shot joins the nearest scene within [`SCENE_RADIUS`] of the scene's place (a squared
//!   comparison), else it starts a scene, whose place is that shot's and whose line of action is taken from it once.
//! - **Choosing.** Scenes are ranked by their best shot's live priority. The current scene stays when it is the top, or
//!   when [`SWITCH_FACTOR`] times the top's live priority is at most its own; as live priorities are never negative,
//!   that keeps it only while it is on top (or while both are zero). A switch opens with the **master shot** of the new
//!   scene ([`Scene::master`]): everything in it from far away. Only the choices after it show the scene's own shots, best
//!   first. The shot shown is taken out of its scene, and a scene left with no shot is dropped.
//! - **Dwell.** The next choice is due after the shown shot's time left, at least [`MIN_DWELL`] and at most its duration.
//! - **Fallback.** With no scene, a random craft the viewer's team can see is shown ([`FALLBACK`]).
//! - **Framing.** The camera stands at the place its [`Movement`] gives plus the radius times a direction, and looks at
//!   the place the other movement gives ([`Shown::view`]). The radius is [`framing_radius`]; the direction comes from
//!   the scene's line of action and the [`Angle`].
//! - **Ours.** Which end of the line of action is the first was not readable; the other way round mirrors the side the
//!   camera stands on. The same goes for the end a pan starts at: here the first entity.

use std::collections::BTreeSet;

use bevy::math::Vec3;
use sta_sim::{EntityId, PlayerId};

/// The seven shot sizes, close to far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotSize {
    /// Extreme close-up.
    Ecu,
    /// Medium close-up.
    Mcu,
    /// Close-up.
    Cu,
    /// Medium shot.
    Ms,
    /// Wide shot.
    Ws,
    /// Long shot.
    Ls,
    /// Extreme long shot.
    Els,
}

impl ShotSize {
    /// The multiplier of the framing radius.
    pub const fn scale(self) -> f32 {
        match self {
            ShotSize::Ecu => 1.0,
            ShotSize::Mcu => 1.25,
            ShotSize::Cu => 1.5,
            ShotSize::Ms => 2.0,
            ShotSize::Ws => 4.0,
            ShotSize::Ls => 6.0,
            ShotSize::Els => 10.0,
        }
    }
}

/// What the camera's place, or the point it looks at, follows while a shot is shown. Only live entities count; with
/// none, each is the place of the shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Movement {
    /// The place of the shot.
    Fixed,
    /// The middle of the entities.
    Frame,
    /// From the first entity to the second over the shot's duration.
    Pan,
    /// The first entity.
    First,
    /// The second entity, or the only one.
    Second,
}

/// A shot joins a scene within this distance of it.
pub const SCENE_RADIUS: f32 = 600.0;
/// The framing radius is never smaller than this.
pub const MIN_RADIUS: f32 = 50.0;
/// The radius of a shot with no entity is its size times [`MIN_RADIUS`], at most this.
pub const MAX_RADIUS: f32 = 600.0;
/// The current scene is kept when this times the top's live priority is at most its own.
pub const SWITCH_FACTOR: f32 = 2.0;
/// The shortest time a chosen shot is held, seconds.
pub const MIN_DWELL: f32 = 1.0;
/// How far above or below its place the camera stands, in radii.
pub const HEIGHT_PER_RADIUS: f32 = 0.5;
/// What is left of the horizontal direction in a view from above or below.
pub const TILTED_SIDE: f32 = 0.25;
/// Two entities nearer than this give no line of action.
pub const LINE_MIN: f32 = 0.01;
/// The line of action of a scene whose first shot gives none (render space: the engine's, mirrored as the map is).
pub const DEFAULT_LINE: Vec3 = Vec3::new(std::f32::consts::FRAC_1_SQRT_2, 0.0, -std::f32::consts::FRAC_1_SQRT_2);
/// The line of action of the fallback shot (render space).
pub const FALLBACK_LINE: Vec3 = Vec3::NEG_Z;

/// What an event asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShotKind {
    pub priority: f32,
    /// Seconds.
    pub duration: f32,
    pub size: ShotSize,
    /// What the camera's place follows.
    pub camera: Movement,
    /// What it looks at.
    pub look: Movement,
}

impl ShotKind {
    pub const fn new(priority: f32, duration: f32, size: ShotSize, camera: Movement, look: Movement) -> ShotKind {
        ShotKind { priority, duration, size, camera, look }
    }
}

/// One shot.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub kind: ShotKind,
    /// Seconds of the app clock it was added.
    pub born: f32,
    /// What it shows, in order.
    pub entities: Vec<EntityId>,
    /// Where it happened: the scene it joins, and what [`Movement::Fixed`] means.
    pub at: Vec3,
    /// It is about a shot in flight or an explosion, which STA64 has no entity for: always seen level.
    pub effect: bool,
    /// The director radius it is framed by while none of its entities lives (an explosion's).
    pub radius: Option<f32>,
}

impl Shot {
    /// A shot of units.
    pub fn new(kind: ShotKind, born: f32, entities: Vec<EntityId>, at: Vec3) -> Shot {
        Shot { kind, born, entities, at, effect: false, radius: None }
    }

    /// Seconds left at `now`.
    pub fn remaining(&self, now: f32) -> f32 {
        (self.born + self.kind.duration - now).max(0.0)
    }

    /// Base priority times the share of the duration left.
    pub fn live_priority(&self, now: f32) -> f32 {
        if self.kind.duration <= 0.0 { 0.0 } else { self.kind.priority * self.remaining(now) / self.kind.duration }
    }
}

/// What the director asks about a live entity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Subject {
    pub seat: PlayerId,
    pub pos: Vec3,
    /// Its director radius.
    pub radius: f32,
}

/// Looks an entity up; none when it no longer lives.
pub type Lookup<'a> = &'a dyn Fn(EntityId) -> Option<Subject>;

/// The middle of `places`.
pub fn middle(places: &[Vec3]) -> Option<Vec3> {
    (!places.is_empty()).then(|| places.iter().sum::<Vec3>() / places.len() as f32)
}

#[derive(Debug, Clone)]
struct Scene {
    id: u64,
    at: Vec3,
    /// The line of action, horizontal and of length one.
    line: Vec3,
    shots: Vec<Shot>,
}

impl Scene {
    /// The shot with the highest live priority, and that priority; the earlier shot wins a tie.
    fn best(&self, now: f32) -> Option<(usize, f32)> {
        self.shots.iter().enumerate().filter(|(_, s)| s.remaining(now) > 0.0).fold(None, |best: Option<(usize, f32)>, (i, s)| {
            let live = s.live_priority(now);
            best.filter(|b| b.1 >= live).or(Some((i, live)))
        })
    }

    fn live(&self, now: f32) -> f32 {
        self.best(now).map_or(0.0, |b| b.1)
    }

    /// Every entity of its shots, once, by id.
    fn entities(&self) -> BTreeSet<EntityId> {
        self.shots.iter().flat_map(|s| s.entities.iter().copied()).collect()
    }

    /// The shot a switch to this scene opens with: all of its shots' entities, their middle, from far away.
    fn master(&self, now: f32, seconds: f32, who: Lookup) -> Shot {
        let entities: Vec<EntityId> = self.entities().into_iter().collect();
        let places: Vec<Vec3> = entities.iter().filter_map(|&id| who(id)).map(|s| s.pos).collect();
        Shot {
            radius: self.shots.iter().find_map(|s| s.radius),
            ..Shot::new(ShotKind::new(0.0, seconds, ShotSize::Els, Movement::Frame, Movement::Frame), now, entities, middle(&places).unwrap_or(self.at))
        }
    }

    /// How `shot`, one of its own, is seen: level for an effect; else by how many of the scene's entities are of the
    /// seat of the shot's first one. From below when that seat is nobody's, or when the others are more; else from above.
    fn angle(&self, shot: &Shot, who: Lookup) -> Angle {
        if shot.effect {
            return Angle::Level;
        }
        let Some(first) = shot.entities.iter().find_map(|&id| who(id)).map(|s| s.seat).filter(|seat| seat.is_player()) else { return Angle::Below };
        let (same, others): (Vec<PlayerId>, Vec<PlayerId>) = self.entities().into_iter().filter_map(who).map(|s| s.seat).partition(|seat| *seat == first);
        if same.len() >= others.len() { Angle::Above } else { Angle::Below }
    }
}

/// The shot on screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub shot: Shot,
    pub angle: Angle,
    /// The line of action of its scene.
    pub line: Vec3,
    /// When the next choice is due.
    pub until: f32,
}

impl Shown {
    /// Where the camera stands at `now` and the point it looks at.
    pub fn view(&self, now: f32, who: Lookup) -> (Vec3, Vec3) {
        let shot = &self.shot;
        let live: Vec<Subject> = shot.entities.iter().filter_map(|&id| who(id)).collect();
        let place = |movement: Movement| -> Vec3 {
            let first = live.first().map_or(shot.at, |s| s.pos);
            let second = live.get(1).map_or(first, |s| s.pos);
            match movement {
                Movement::Fixed => shot.at,
                Movement::Frame => middle(&live.iter().map(|s| s.pos).collect::<Vec<_>>()).unwrap_or(shot.at),
                Movement::Pan => {
                    let left = if shot.kind.duration > 0.0 { ((self.until - now) / shot.kind.duration).clamp(0.0, 1.0) } else { 0.0 };
                    second.lerp(first, left)
                }
                Movement::First => first,
                Movement::Second => second,
            }
        };
        let (stand, look) = (place(shot.kind.camera), place(shot.kind.look));
        let radius = framing_radius(live.first().map(|s| s.radius).or(shot.radius), shot.kind.size);
        (stand + radius * direction(self.line, self.angle, look - stand), look)
    }
}

/// The scenes, the scene shown and when the next choice is due.
#[derive(Debug, Clone, Default)]
pub struct Director {
    scenes: Vec<Scene>,
    next_id: u64,
    current: Option<u64>,
    due: f32,
}

impl Director {
    /// Add a shot to the nearest scene within the radius (a squared comparison), or start one at the shot's place with
    /// `line` as its line of action.
    pub fn add(&mut self, shot: Shot, line: Option<Vec3>) {
        let limit = SCENE_RADIUS * SCENE_RADIUS;
        let nearest = self
            .scenes
            .iter_mut()
            .map(|s| (s.at.distance_squared(shot.at), s))
            .filter(|(d, _)| *d <= limit)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, s)| s);
        if let Some(scene) = nearest {
            scene.shots.push(shot);
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.scenes.push(Scene { id, at: shot.at, line: line.unwrap_or(DEFAULT_LINE), shots: vec![shot] });
    }

    /// Whether the next choice is due.
    pub fn due(&self, now: f32) -> bool {
        now >= self.due
    }

    /// Forget everything (a match ended).
    pub fn clear(&mut self) {
        *self = Director::default();
    }

    /// Choose the shot to show at `now` and set when the next choice is due. `master` is how long a master shot lasts,
    /// `fallback` a random craft the viewer's team can see and its place, used when no scene has a live shot. `None`
    /// when there is nothing to show.
    pub fn choose(&mut self, now: f32, master: f32, who: Lookup, fallback: Option<(EntityId, Vec3)>) -> Option<Shown> {
        for scene in &mut self.scenes {
            scene.shots.retain(|s| s.remaining(now) > 0.0);
        }
        self.scenes.retain(|s| !s.shots.is_empty());
        // Ranked by the best live priority; the earlier scene wins a tie.
        let top = self.scenes.iter().fold(None, |best: Option<&Scene>, s| match best {
            Some(b) if b.live(now) >= s.live(now) => Some(b),
            _ => Some(s),
        });
        let Some(top) = top else {
            self.current = None;
            let (id, at) = fallback?;
            return Some(self.show(Shot::new(FALLBACK, now, vec![id], at), Angle::Above, FALLBACK_LINE, now));
        };
        let stays = self.scenes.iter().position(|s| Some(s.id) == self.current && (s.id == top.id || SWITCH_FACTOR * top.live(now) <= s.live(now)));
        let Some(index) = stays else {
            let (id, shot, line) = (top.id, top.master(now, master, who), top.line);
            self.current = Some(id);
            return Some(self.show(shot, Angle::Above, line, now));
        };
        let scene = &mut self.scenes[index];
        let (best, _) = scene.best(now)?;
        let (angle, line) = (scene.angle(&scene.shots[best], who), scene.line);
        let shot = scene.shots.remove(best);
        if scene.shots.is_empty() {
            self.scenes.remove(index);
            self.current = None;
        }
        Some(self.show(shot, angle, line, now))
    }

    /// Every shot not shown yet.
    #[cfg(test)]
    pub fn waiting(&self) -> Vec<Shot> {
        self.scenes.iter().flat_map(|s| s.shots.iter().cloned()).collect()
    }

    fn show(&mut self, shot: Shot, angle: Angle, line: Vec3, now: f32) -> Shown {
        self.due = now + dwell(&shot, now);
        Shown { shot, angle, line, until: self.due }
    }
}

/// How long a chosen shot is held: its time left, at least [`MIN_DWELL`], at most its duration.
pub fn dwell(shot: &Shot, now: f32) -> f32 {
    shot.remaining(now).max(MIN_DWELL).min(shot.kind.duration)
}

/// What a camera looks from: above, level or below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Angle {
    Above,
    Level,
    Below,
}

/// The framing radius: with something to frame (`director_radius` its bounding radius times its class scale) twice that
/// times the size's scale, at least [`MIN_RADIUS`]; without, the size's scale times [`MIN_RADIUS`], clamped.
pub fn framing_radius(director_radius: Option<f32>, size: ShotSize) -> f32 {
    match director_radius {
        Some(r) => (2.0 * r * size.scale().max(1.0)).max(MIN_RADIUS),
        None => (size.scale() * MIN_RADIUS).clamp(MIN_RADIUS, MAX_RADIUS),
    }
}

/// The horizontal unit direction between `a` and `b`, or none when they are too close for a line of action.
pub fn line_of_action(a: Vec3, b: Vec3) -> Option<Vec3> {
    let d = Vec3::new(a.x - b.x, 0.0, a.z - b.z);
    (d.length() >= LINE_MIN).then(|| d.normalize())
}

/// Where the camera stands from its place, in radii: level, straight to one side of the line of action; from above or
/// below, half a radius up or down, and between that side and the end of the line that lies away from what it looks at
/// (`to_look`: from the camera's place to that point).
pub fn direction(line: Vec3, angle: Angle, to_look: Vec3) -> Vec3 {
    let side = Vec3::new(line.z, 0.0, -line.x);
    let height = match angle {
        Angle::Level => return side,
        Angle::Above => HEIGHT_PER_RADIUS,
        Angle::Below => -HEIGHT_PER_RADIUS,
    };
    let behind = if to_look.dot(line) >= 0.0 { -line } else { line };
    (side + behind) * TILTED_SIDE + Vec3::Y * height
}

// ---------------------------------------------------------------------------------------------
// Shots the events make
// ---------------------------------------------------------------------------------------------

/// What kind of ordnance a fired weapon makes, for its shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ordnance {
    /// A bullet-class shot (pulses, artillery).
    Bullet,
    /// A missile-class shot (torpedoes and their kin).
    Missile,
    /// A beam that lives for its `lifeSpan`.
    Beam,
    /// A beam that is switched on and off (tractor and holding beams and their kin).
    ToggledBeam,
    /// A mining beam.
    MiningBeam,
    /// Any other ordnance.
    Other,
}

/// What a weapon was fired at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    Entity,
    Point,
    Nothing,
}

/// Aimed ordnance: base priority of a weapon-fire shot.
pub const FIRE_PRIORITY: f32 = 8.0;
/// The same for a weapon whose class key `special` is set.
pub const SPECIAL_PRIORITY: f32 = 20.0;
/// Bullets: the flight time is clamped to this, then [`BULLET_EXTRA`] is added.
pub const BULLET_FLIGHT_MAX: f32 = 4.5;
pub const BULLET_EXTRA: f32 = 0.5;
/// Missiles: the same.
pub const MISSILE_FLIGHT_MAX: f32 = 3.0;
pub const MISSILE_EXTRA: f32 = 2.0;
/// Aimed ordnance that is no bullet, no missile and no beam with a life of its own: duration.
pub const OTHER_DURATION: f32 = 3.0;
/// Ordnance fired at nothing.
pub const FREE_FIRE: ShotKind = ShotKind::new(4.0, 1.0, ShotSize::Cu, Movement::First, Movement::First);

/// The shot a weapon's fire makes. `gap` is the way the ordnance has to fly (between the two bounding spheres; to a
/// point, from the shooter's middle), `speed` its speed (zero: no flight time), `life` a beam's `lifeSpan` in seconds.
/// Entities, in order: the shooter and the target.
pub fn fire_shot(ordnance: Ordnance, aim: Aim, special: bool, gap: f32, speed: f32, life: Option<f32>) -> ShotKind {
    use Movement::{First, Fixed, Frame, Second};
    let flight = if speed > 0.0 { (gap / speed).max(0.0) } else { 0.0 };
    let priority = if special { SPECIAL_PRIORITY } else { FIRE_PRIORITY };
    let life = life.unwrap_or(OTHER_DURATION);
    match (ordnance, aim) {
        (_, Aim::Nothing) => FREE_FIRE,
        (Ordnance::Bullet, _) => ShotKind::new(priority, flight.min(BULLET_FLIGHT_MAX) + BULLET_EXTRA, ShotSize::Cu, First, Second),
        (Ordnance::Missile, _) => ShotKind::new(priority, flight.min(MISSILE_FLIGHT_MAX) + MISSILE_EXTRA, ShotSize::Ecu, First, Second),
        (Ordnance::Beam, Aim::Entity) => ShotKind::new(priority, life, ShotSize::Els, Frame, Frame),
        (Ordnance::ToggledBeam, Aim::Entity) => ShotKind::new(priority, OTHER_DURATION, ShotSize::Els, Frame, Frame),
        (Ordnance::MiningBeam, Aim::Entity) => ShotKind::new(0.0, OTHER_DURATION, ShotSize::Ms, First, Second),
        (Ordnance::Other, Aim::Entity) => ShotKind::new(priority, OTHER_DURATION, ShotSize::Ms, First, Second),
        (Ordnance::Beam, Aim::Point) => ShotKind::new(priority, life, ShotSize::Ms, Fixed, Fixed),
        (Ordnance::ToggledBeam | Ordnance::MiningBeam | Ordnance::Other, Aim::Point) => ShotKind::new(priority, OTHER_DURATION, ShotSize::Ms, Fixed, Fixed),
    }
}

/// Nothing happens: a random craft in sight, from where it was when the shot began.
pub const FALLBACK: ShotKind = ShotKind::new(0.0, 2.5, ShotSize::Cu, Movement::Fixed, Movement::First);
/// A construction ship starts to build. Entities: the ship, the site.
pub const CONSTRUCTION_START: ShotKind = ShotKind::new(4.0, 5.0, ShotSize::Cu, Movement::First, Movement::Pan);
/// It finished. Entities: the ship, the new station.
pub const CONSTRUCTION_FINISH: ShotKind = ShotKind::new(4.0, 3.0, ShotSize::Cu, Movement::Second, Movement::Frame);
/// Its build was cancelled. Entity: the ship.
pub const CONSTRUCTION_CANCELLED: ShotKind = ShotKind::new(4.0, 3.0, ShotSize::Ws, Movement::Fixed, Movement::First);
/// A build in progress, at the start and then every [`BUILD_STEP_SECS`] of it. Placed where the thing is built. Entities:
/// the producer, the site.
pub const BUILD_GOES_ON: ShotKind = ShotKind::new(2.0, 4.0, ShotSize::Ws, Movement::Fixed, Movement::Fixed);
pub const BUILD_STEP_SECS: u64 = 2;
/// A ship finished at a shipyard. Entities: the ship, the yard.
pub const SHIP_FINISHED: ShotKind = ShotKind::new(0.0, 3.0, ShotSize::Ws, Movement::Second, Movement::Fixed);
/// A ship takes a dock, to unload or for repairs. Entities: the ship, the station.
pub const DOCKED: ShotKind = ShotKind::new(0.0, 3.0, ShotSize::Mcu, Movement::First, Movement::Second);
/// A freighter leaves its dock. Entities as above.
pub const CARGO_UNDOCKED: ShotKind = ShotKind::new(0.0, 3.0, ShotSize::Els, Movement::Second, Movement::First);
/// A ship leaves the repair dock. Entities as above.
pub const REPAIR_UNDOCKED: ShotKind = ShotKind::new(0.0, 3.0, ShotSize::Els, Movement::Second, Movement::Fixed);
/// A wormhole opens. Entity: the gate.
pub const WORMHOLE_OPENS: ShotKind = ShotKind::new(6.0, 3.0, ShotSize::Ls, Movement::Fixed, Movement::Fixed);
/// It closes.
pub const WORMHOLE_CLOSES: ShotKind = ShotKind::new(2.0, 3.0, ShotSize::Ls, Movement::Fixed, Movement::Fixed);

/// A craft starts to die: for as long as its dying phase (`seconds`). Entity: the craft.
pub const fn dying_shot(seconds: f32) -> ShotKind {
    ShotKind::new(14.0, seconds, ShotSize::Cu, Movement::Fixed, Movement::First)
}

/// It explodes; with a `shockwave` the shot is of the ring instead. No entity: the explosion's place.
pub const fn explosion_shot(shockwave: bool) -> ShotKind {
    ShotKind::new(14.0, 1.0, if shockwave { ShotSize::Ls } else { ShotSize::Ms }, Movement::Fixed, Movement::Fixed)
}

#[cfg(test)]
#[path = "shot_director_tests.rs"]
mod tests;
