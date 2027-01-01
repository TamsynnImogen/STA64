//! The drones of a `drones_weapon` (Armada II family), in every look.
//!
//! The simulation lists every running flight of drones ([`StatusKind::Drones`]) and does the damage; what is here only
//! draws. The rules (Armada II: read from the executable, static; the Fleet Operations engines and hooks and Roots leave
//! the routines alone):
//!
//! - **Who.** `numDrones` models for every firing ([`drone_spec`]), in the colour of the ship that sent them. They are
//!   drawn while that ship is, and vanish with it.
//! - **Flight.** They start in the ship's centre and keep to a sphere round the target, of its bounding radius but at
//!   least [`MIN_SPHERE`]: first straight to the point of it that lies toward the place [`CLEARANCE`] above the ship,
//!   then along it from work place to work place.
//! - **Work.** A work place faces a random aim node of the target (one of its hit locations, then one of the location's
//!   nodes; the target's centre for a location without). There a drone stands still and its beam reaches the node; then
//!   it goes on to the next.
//! - **End.** When the time is up they go back to the point toward the ship, then into its centre, and are gone.

use std::collections::BTreeMap;

use bevy::prelude::*;
use sta_sim::specials::StatusKind;
use sta_sim::{ContentKey, EntityId};

use super::bees::{BeeSpec, drone_spec};
use super::impacts::rand;
use super::specials::{BeeModel, SpecialFx, SpecialKind, bee_fx, place_weld_beam};
use super::weapons::{FxAlpha, shifted};
use crate::clock::AnimClock;
use crate::render::fog::FogState;
use crate::render::units::to_bevy;
use crate::sim_link::{ContentRes, SimEntities, SimLink};

/// The drones' speed, units a second (read from the executable, static).
const SPEED: f32 = 80.0;
/// The least radius of the sphere they keep to (read from the executable, static).
const MIN_SPHERE: f32 = 15.0;
/// How far above its ship's own sphere the place lies that they leave by (read from the executable, static).
const CLEARANCE: f32 = 10.0;

/// A ship the drones fly from or to: its place and attitude, and its bounding radius.
#[derive(Debug, Clone, Copy)]
struct Body {
    frame: Transform,
    radius: f32,
}

impl Body {
    /// The point of the sphere round it that lies toward `p`.
    fn on_sphere(&self, p: Vec3) -> Vec3 {
        let centre = self.frame.translation;
        centre + (p - centre).normalize_or(Vec3::Y) * self.radius.max(MIN_SPHERE)
    }

    /// The place above it.
    fn above(&self) -> Vec3 {
        self.frame.translation + self.frame.rotation * Vec3::Y * (self.radius + CLEARANCE)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Leaving,
    /// On its way along the sphere to a work place.
    Travelling,
    /// The seconds left at it.
    Welding(f32),
    Recalled,
    /// On the last leg, into the ship.
    Homing,
    Done,
}

#[derive(Debug, Clone, Copy)]
struct Drone {
    phase: Phase,
    at: Vec3,
    facing: Quat,
    /// The aim node it works at, in the target's own space.
    node: Vec3,
}

impl Drone {
    fn new(home: &Body) -> Self {
        Drone { phase: Phase::Leaving, at: home.frame.translation, facing: home.frame.rotation, node: Vec3::ZERO }
    }

    /// One frame of `dt` seconds. `draw` gives random numbers from 0 up to 1.
    fn step(&mut self, dt: f32, home: &Body, target: &Body, nodes: &[Vec<Vec3>], welding: f32, mut draw: impl FnMut() -> f32) {
        let stride = SPEED * dt;
        match self.phase {
            Phase::Leaving => {
                if self.fly(target.on_sphere(home.above()), stride) {
                    self.next(nodes, &mut draw);
                }
            }
            Phase::Travelling => {
                let place = target.on_sphere(target.frame.transform_point(self.node));
                self.face(place);
                if self.at.distance(place) <= stride {
                    self.at = place;
                    self.phase = Phase::Welding(welding);
                    return;
                }
                let ahead = target.on_sphere(self.at + (place - self.at).normalize_or_zero() * stride);
                let way = ahead - self.at;
                // Straight through the target the sphere leads nowhere: any step aside finds a way round.
                self.at = if way.length() < stride * 0.1 {
                    let aside = Vec3::new(draw() - 0.5, draw() - 0.5, draw() - 0.5).normalize_or(Vec3::Y);
                    target.on_sphere(self.at + aside * stride)
                } else {
                    self.at + way.normalize_or_zero() * stride
                };
            }
            Phase::Welding(left) if left > dt => self.phase = Phase::Welding(left - dt),
            Phase::Welding(_) => self.next(nodes, &mut draw),
            Phase::Recalled => {
                let place = target.on_sphere(home.above());
                self.face(place);
                if self.fly(place, stride) {
                    self.phase = Phase::Homing;
                }
            }
            Phase::Homing => {
                if self.fly(home.frame.translation, stride) {
                    self.phase = Phase::Done;
                }
            }
            Phase::Done => {}
        }
    }

    /// Straight toward `place`; whether it is there.
    fn fly(&mut self, place: Vec3, stride: f32) -> bool {
        let there = self.at.distance(place) <= stride;
        self.at = if there { place } else { self.at + (place - self.at).normalize_or_zero() * stride };
        there
    }

    fn face(&mut self, place: Vec3) {
        if self.at.distance_squared(place) > 1.0 {
            self.facing = Transform::IDENTITY.looking_to(place - self.at, Vec3::Y).rotation;
        }
    }

    /// Choose the next node to work at.
    fn next(&mut self, nodes: &[Vec<Vec3>], draw: &mut impl FnMut() -> f32) {
        let mut pick = |n: usize| ((draw() * n as f32) as usize).min(n.saturating_sub(1));
        let location = nodes.get(pick(nodes.len()));
        self.node = location.and_then(|list| list.get(pick(list.len()))).copied().unwrap_or(Vec3::ZERO);
        self.phase = Phase::Travelling;
    }

    fn recall(&mut self) {
        if !matches!(self.phase, Phase::Homing | Phase::Done) {
            self.phase = Phase::Recalled;
        }
    }

    /// Both ends of its beam while it works.
    fn beam(&self, target: &Body) -> Option<(Vec3, Vec3)> {
        matches!(self.phase, Phase::Welding(_)).then(|| (self.at, target.frame.transform_point(self.node)))
    }
}

/// The drones of one firing.
struct Flight {
    target: EntityId,
    source: EntityId,
    weapon: ContentKey,
    /// The simulation still lists it.
    running: bool,
    spec: BeeSpec,
    /// The target, where it was seen last.
    around: Body,
    /// The target's aim nodes by hit location, in its own space.
    nodes: Vec<Vec<Vec3>>,
    drones: Vec<Drone>,
    /// Random numbers drawn so far.
    drawn: u64,
}

#[derive(Resource, Default)]
pub(super) struct Flights {
    /// By number, the first sent first.
    active: BTreeMap<u32, Flight>,
    next: u32,
    /// The clock at the last step, in seconds.
    stepped: Option<f64>,
}

/// One drone, or its beam ([`SpecialFx::kind`] tells), of a flight.
#[derive(Component, Debug, Clone, Copy)]
pub struct DroneFx {
    flight: u32,
    nth: u8,
}

fn body(link: &SimLink, content: Option<&ContentRes>, id: EntityId, alpha: f32, offset: Vec3) -> Option<Body> {
    let frame = super::stock_flares::unit_frame(link, id, alpha, offset)?;
    let def = content.and_then(|c| c.0.unit(link.curr().unit(id)?.def));
    Some(Body { frame, radius: def.map_or(0.0, |d| d.radius.to_f32()) })
}

/// Start, move and end the flights as the simulation's list and the clock say.
pub(super) fn sync(
    mut cmds: Commands,
    clock: Res<AnimClock>,
    link: Res<SimLink>,
    content: Option<Res<ContentRes>>,
    offsets: Option<Res<crate::render::mining::VisualOffsets>>,
    mut flights: ResMut<Flights>,
) {
    let (now, alpha) = (clock.now(), clock.alpha());
    let Flights { active, next, stepped } = &mut *flights;
    // Another match: its clock starts again.
    if stepped.is_some_and(|then| now < then) {
        active.clear();
        *stepped = None;
    }
    let dt = stepped.replace(now).map_or(0.0, |then| (now - then) as f32);
    let place = |id| body(&link, content.as_deref(), id, alpha, shifted(&offsets, id));

    let mut wanted: BTreeMap<(EntityId, EntityId, ContentKey), usize> = BTreeMap::new();
    for status in &link.curr().a1_specials.statuses {
        if let StatusKind::Drones { source, weapon } = status.kind {
            *wanted.entry((status.unit, source, weapon)).or_default() += 1;
        }
    }
    // All flights of a weapon take equally long, so the ones the list lacks are the first sent: the last sent stay.
    for flight in active.values_mut().rev().filter(|f| f.running) {
        match wanted.get_mut(&(flight.target, flight.source, flight.weapon)).filter(|left| **left > 0) {
            Some(left) => *left -= 1,
            None => {
                flight.running = false;
                flight.drones.iter_mut().for_each(Drone::recall);
            }
        }
    }
    for ((target, source, weapon), new) in wanted {
        for _ in 0..new {
            let (Some(home), Some(around)) = (place(source), place(target)) else { break };
            let Some(content) = content.as_deref() else { break };
            let Some(w) = content.0.weapon(weapon) else { break };
            let spec = drone_spec(&w.raw);
            let nodes: Vec<Vec<Vec3>> = link.curr().unit(target).and_then(|u| content.0.unit(u.def))
                .map(|d| d.hit_hardpoints.locations.iter().map(|list| list.iter().map(|p| to_bevy(p.to_f32())).collect()).collect())
                .unwrap_or_default();
            let id = *next;
            *next = next.wrapping_add(1);
            for nth in 0..spec.count {
                let part = |kind| (bee_fx(kind, source, None, clock.tick(), nth, nth, &spec, home.frame.translation),
                    DroneFx { flight: id, nth }, crate::shared::match_markers::MatchEntity);
                if let Some(model) = &spec.model {
                    cmds.spawn((part(SpecialKind::Drone), BeeModel { name: model.clone(), animated: spec.animated }));
                }
                if spec.sprite.is_some() {
                    cmds.spawn(part(SpecialKind::Weld));
                }
            }
            let drones = vec![Drone::new(&home); usize::from(spec.count)];
            active.insert(id, Flight { target, source, weapon, running: true, spec, around, nodes, drones, drawn: 0 });
        }
    }
    active.retain(|&id, flight| {
        let Some(home) = place(flight.source) else { return false };
        if let Some(around) = place(flight.target) {
            flight.around = around;
        }
        if dt > 0.0 {
            let Flight { source, spec, around, nodes, drones, drawn, .. } = flight;
            for drone in drones.iter_mut() {
                drone.step(dt, &home, around, nodes, spec.welding, || {
                    *drawn += 1;
                    rand(*source, *drawn, id as u8, 90)
                });
            }
        }
        flight.running || flight.drones.iter().any(|d| d.phase != Phase::Done)
    });
}

/// Put every drone and beam where its flight has it, and take away those without one.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn draw(
    mut cmds: Commands,
    clock: Res<AnimClock>,
    flights: Res<Flights>,
    ents: Option<Res<SimEntities>>,
    fog: Option<Res<FogState>>,
    camera: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    shown: Query<&InheritedVisibility>,
    mut q: Query<(Entity, &DroneFx, &mut SpecialFx, &mut Transform, &mut FxAlpha, &mut Visibility)>,
) {
    let eye = camera.single().ok().map(|c| c.translation());
    for (e, part, mut fx, mut transform, mut alpha, mut visibility) in &mut q {
        let flight = flights.active.get(&part.flight);
        let Some((flight, drone)) = flight.and_then(|f| Some((f, f.drones.get(usize::from(part.nth))?))).filter(|(_, d)| d.phase != Phase::Done) else {
            cmds.entity(e).try_despawn();
            continue;
        };
        let ship_drawn = super::client_draws(ents.as_deref(), fog.is_some(), flight.source)
            && ents.as_ref().and_then(|m| m.0.get(&flight.source)).and_then(|ship| shown.get(*ship).ok()).is_none_or(|v| v.get());
        visibility.set_if_neq(if ship_drawn { Visibility::Inherited } else { Visibility::Hidden });
        if fx.kind == SpecialKind::Weld {
            (*transform, alpha.0) = place_weld_beam(&mut fx, eye, drone.beam(&flight.around), flight.spec.width, clock.now());
        } else {
            *transform = Transform::from_translation(drone.at).with_rotation(drone.facing);
            alpha.0 = 1.0;
        }
    }
}

#[cfg(test)]
#[path = "drones_tests.rs"]
mod tests;
