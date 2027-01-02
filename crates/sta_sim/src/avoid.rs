//! Unit separation and obstacle avoidance (SIM-21).
//!
//! # Radii
//!
//! A unit's body is a circle in the XZ plane of three quarters of its
//! definition's [`radius`](sta_content::UnitDef::radius) (the model's loosest
//! bounding circle times `ScaleSOD`; three quarters because that circle is
//! looser than the hull, the same factor the build-site rule uses for
//! footprints). A definition without a read model has radius zero and takes
//! no room, so content without models (and every sim made without content)
//! is untouched.
//!
//! The Armada II family steers clear of obstacles by a larger radius, the longest
//! axis of the shield ellipsoid plus `shieldPad` (read from the executable,
//! static). Steering, planning, the moving fields, the push out of solids and
//! the solids rule for followers all keep STA64's one body instead, so that a
//! craft can fly what was planned for it (ADR 0011 G11). How close the
//! originals' ships pass was not measured.
//!
//! # Who blocks whom
//!
//! - Craft keep out of each other, own and enemy: [`separate`] over a grid,
//!   each pair moving half the overlap, once per tick after kinematics.
//! - In the Armada II family a craft at rest is not pushed, the moving one takes it all
//!   ([`separate_3d`]). A craft wedged among parked ones, some above it and some below, is lifted by
//!   none of them and pushed back by all, as far as it flies each tick. So one that has made no real
//!   headway for [`HELD_WAIT`] counts as standing too, and two standing craft share the push: it
//!   shoulders the parked ones aside until it gets on again (STA64's own, not measured). Headway starts
//!   the wait over, so it crosses a deep crowd in steps. A craft that still moves gives way to it.
//! - Solids are planets (always, even with a resource node), other resource-class defs that are not mining nodes
//!   (never a latinum field, Armada I aside: it has no latinum class), stations, props flagged `avoidMe = 1` outside the Armada II family (which reads
//!   the key for craft only), and asteroid fields. Craft are
//!   pushed out of them irrespective of ownership. A freighter can enter
//!   its assigned berth, and repair-guided ships can enter their repair
//!   facility. A welding rig is held in place.
//! - Moons that are mining nodes are not solid: miners work from beside them.
//!
//! # Station shapes
//!
//! In the Armada II family (stock Armada II, Fleet Operations 3.x and 4, Roots) a craft
//! collides with a station's shield ellipsoid, which never moves. The ellipsoid is fitted to the
//! model's hull: centred on the centre of the hull's box (not the model origin), its semi-axes
//! the box's half extents grown in proportion until every vertex lies inside, then padded by
//! `shieldPad` ([`ShieldGeometry`](sta_content::def::ShieldGeometry)). It turns with the station,
//! also where the station-rotation module turned it at placement (the module turns the placed
//! object, its footprints and planner rectangles, not collision). Read from the executable,
//! static, for stock Armada II; Roots' routines are byte-identical; Fleet Operations 3.x and 4
//! are assumed to match (their engine is packed; derived from data). Craft against station is
//! not measured on the bench.
//!
//! STA64 keeps collision flat (except for a craft that stations wall in: [`over_stations`]), so a station is its ellipsoid's outline in XZ. The original
//! measures the overlap along the line between the two centres, with the craft's own
//! ellipsoid; here the craft is its round body, so along the line between the centres it
//! touches where its centre is the outline's own distance in that direction plus the body
//! ([`push_from_ellipse`](crate::spatial::push_from_ellipse)), and it is pushed out along that
//! line. A station without a readable model keeps the circle below, or the footprint box
//! where the station-rotation module is on ([`collision_shape`]); Armada I and Native keep the
//! circle. Steering goes round the outline grown by the body on both semi-axes, which holds the
//! contact region (tested and detoured where that outline is a unit circle); the planner
//! (SIM-23) blocks the footprint box together with the same collision shape.
//!
//! # Steering
//!
//! Kinematics ([`kinematics`](crate::kinematics), both models) stays as it is
//! and only ever sees a point to fly to. Before it runs, a craft whose
//! straight leg to its target crosses a solid is given a detour point
//! instead: the tangent to the solid's circle (inflated by the craft's radius
//! and a margin) on the side the centre is not on, pushed a little further
//! along the circle so the craft never stalls on it. The real target is put
//! back right after the step, so orders, queues and arrival logic never see
//! the detour. In the Armada II family, where a craft gets past a parked one by being
//! lifted over it or pushed under it ([`separate_3d`]), a point on the way round something has the height the
//! straight way to the real target has there, as the planner's aim points have. Each tick is judged afresh from the craft's position, so no
//! state is kept. A target inside a solid is replaced, tick by tick, by the
//! nearest point just outside its edge, and the order ends once the craft is
//! within its deploy reach of that point. A planner's aim point is not such a
//! destination: with the planner's room round it, it is flown to as it is.
//!
//! Boxes are steered round as their bounding circle.
//!
//! Moving asteroid fields are not in the solids: a craft passes behind them or waits for them
//! ([`moving`]).
//!
//! A Fleet Operations replacement result warping in ([`crate::warp_in`]) has no collision
//! avoidance (read from the hooks, static): it is neither steered nor separated, and other craft
//! are not separated from it.

use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::kinematics::Model;
use crate::spatial::{Body, Ellipse, Grid, Shape, Solid, push_from_shape, push_from_sphere_3d, separate, separate_3d};
use crate::world::EntityKind;

/// Grid cell width, `2^7` units.
const CELL_LOG2: u32 = 7;
/// A craft's displacement in X and Z.
type Shift = (EntityId, (Fixed, Fixed));
/// A craft's gain in height.
type Lift = (EntityId, Fixed);
/// Extra room kept round a solid when steering, units.
pub(crate) const MARGIN: i32 = 12;

/// Ticks without progress (the stuck-order watch's) before a craft counts as standing when a push is
/// shared by speed: 5 s.
const HELD_WAIT: u64 = 5 * crate::TICK_HZ as u64;

/// The room beyond a craft's body at which a leg counts as touching a solid: steering detours
/// round what a leg passes within it, and the planner (SIM-23) blocks cells and legs within it,
/// so a way the planner admits is one steering flies straight. Half of [`MARGIN`].
pub(crate) fn clearance_margin() -> Fixed {
    Fixed::from_int(MARGIN / 2)
}

/// Vertical share of a craft-craft push under the Armada II family rule, per
/// unit of overlap depth. Fitted to the bench marks (head-on over a parked
/// craft, a crossing at 30 degrees, a glancing pass), not read: the
/// executable's bias is 0.42 per contact in units not established.
fn vertical_bias() -> Fixed {
    Fixed::from_f64(0.42)
}

fn three_quarters(r: Fixed) -> Fixed {
    r * Fixed::from_int(3) / Fixed::from_int(4)
}

/// An obstacle, with its source actor when it comes from a map object.
pub(crate) struct Obstacle {
    /// Its shape; for a station with a shield outline (`ellipse`), that outline's bounding
    /// circle, for quick rejects only (the planner, steering and collision read [`Obstacle::shape`]).
    pub(crate) solid: Solid,
    /// The station's shield outline, which collision uses instead of `solid`.
    pub(crate) ellipse: Option<Ellipse>,
    /// Static regions have no actor; a moving solid never blocks itself.
    pub(crate) source: Option<EntityId>,
    pub(crate) station: bool,
    /// A planet, which the Armada II family's misc-object push treats by its height too on the deep
    /// map depth ([`Sim::separate_units`]).
    pub(crate) misc: bool,
    /// The craft that fly over this station ([`over_stations`]).
    pub(crate) flown_over_by: Vec<EntityId>,
    /// Centre and radius of the circle steering goes round ([`bounding_circle`] of `solid`).
    circle: (Vec3, Fixed),
}

/// The asteroid fields and map barriers among `solids`.
pub(crate) fn fields(solids: &[Obstacle]) -> impl Iterator<Item = &Solid> {
    solids.iter().filter(|o| o.source.is_none()).map(|o| &o.solid)
}

/// A sphere's own circle, a box's bounding one.
fn bounding_circle(solid: &Solid) -> (Vec3, Fixed) {
    match *solid {
        Solid::Sphere { centre, radius } => (centre, radius),
        Solid::Box { min, max } => {
            let two = Fixed::from_int(2);
            let c = Vec3 {
                x: (min.x + max.x) / two,
                y: Fixed::ZERO,
                z: (min.z + max.z) / two,
            };
            let (hx, hz) = ((max.x - min.x) / two, (max.z - min.z) / two);
            (c, (hx * hx + hz * hz).sqrt())
        }
    }
}

impl Obstacle {
    /// Whether `p` (with `slack`) is within the circle's bounding box: a
    /// cheap test that keeps far-off obstacles out of squared distances,
    /// which overflow past about 46000 units.
    pub(crate) fn near(&self, p: Vec3, slack: Fixed) -> bool {
        let (c, r) = self.circle;
        let reach = r + slack;
        (p.x - c.x).abs() <= reach && (p.z - c.z).abs() <= reach
    }

    /// An obstacle of `shape`: an ellipse keeps its bounding circle as `solid`.
    pub(crate) fn of(shape: Shape, source: Option<EntityId>, station: bool) -> Obstacle {
        let (solid, ellipse) = match shape {
            Shape::Solid(solid) => (solid, None),
            Shape::Ellipse(ellipse) => (Solid::Sphere { centre: ellipse.centre, radius: ellipse.bounding_radius() }, Some(ellipse)),
        };
        Obstacle { solid, ellipse, source, station, misc: false, circle: bounding_circle(&solid), flown_over_by: Vec::new() }
    }

    /// The shape collision pushes craft off.
    pub(crate) fn shape(&self) -> Shape {
        self.ellipse.map_or(Shape::Solid(self.solid), Shape::Ellipse)
    }

    pub(crate) fn blocks(&self, actor: EntityId, dock: Option<EntityId>) -> bool {
        self.bars_goals_of(actor, dock) && !self.flown_over_by.contains(&actor)
    }

    /// Whether `actor`'s goal is moved out of it: also for a craft flying over it.
    pub(crate) fn bars_goals_of(&self, actor: EntityId, dock: Option<EntityId>) -> bool {
        self.source.is_none_or(|source| source != actor && Some(source) != dock)
    }
}

impl Sim {
    /// The body radius of a definition (zero: takes no room).
    pub(crate) fn body_radius(&self, def: sta_core::ContentKey) -> Fixed {
        self.content
            .as_ref()
            .and_then(|db| db.unit(def))
            .map_or(Fixed::ZERO, |d| three_quarters(d.radius))
    }

    /// The full bounding radius of a definition (zero: takes no room).
    pub(crate) fn full_radius(&self, def: sta_core::ContentKey) -> Fixed {
        self.content.as_ref().and_then(|db| db.unit(def)).map_or(Fixed::ZERO, |d| d.radius)
    }

    /// The class radius of a definition ([`sta_content::UnitDef::class_radius`]; zero without one).
    pub(crate) fn class_radius(&self, def: sta_core::ContentKey) -> Fixed {
        self.content.as_ref().and_then(|db| db.unit(def)).map_or(Fixed::ZERO, |d| d.class_radius())
    }

    pub(crate) fn obstacles(&self) -> Vec<Obstacle> {
        self.obstacles_with_planner_bounds(false)
    }

    pub(crate) fn obstacles_with_planner_bounds(&self, planning: bool) -> Vec<Obstacle> {
        // A moving asteroid field still pushes units out. The separate planner footprint follows
        // the authored track, and steering goes round the live fields on its own (`moving`), so
        // this list only describes the stationary physical obstacles.
        let mut out: Vec<Obstacle> = crate::regions::solids_where(&self.regions, |i| !self.belts.moving(i))
            .into_iter()
            .map(|solid| Obstacle::of(Shape::Solid(solid), None, false))
            .collect();
        let Some(db) = self.content.as_ref() else {
            return out;
        };
        let deep = self.map_depth == sta_content::MapDepth::Deep && db.profile().is_armada2();
        for e in self.units.iter() {
            let Some(d) = db.unit(e.def) else { continue };
            let radius = three_quarters(d.radius);
            if radius <= Fixed::ZERO {
                continue;
            }
            if is_solid(db, e.kind, d) {
                let collision = collision_shape(db, e, d);
                // The planner also blocks the station's footprint (its model box and side
                // buffers, without `footprintBuffer`, which only blocks the station grid; read
                // from the executable, static): stock construction clearance is reserved there,
                // not by a larger collision hull, so tows still reach the starbase. It blocks
                // the footprint and the collision shape together, so it never routes a craft
                // where collision would stop it.
                // On the deep map depth the Armada II family's planners do not register a starbase class
                // at all (read from the executable, static): its collision shape still stops craft.
                let registered = !(deep && d.is_starbase);
                let footprint = (planning && registered && d.stats.add_to_planner != Some(false))
                    .then(|| crate::production::site::oriented_station_bounds(db, e.def, e.pos, e.heading))
                    .flatten()
                    .map(|site| Shape::Solid(footprint_box(site, e.pos, radius)));
                let station = e.kind == EntityKind::Station;
                let misc = e.kind == EntityKind::Resource;
                for shape in footprint.into_iter().filter(|f| *f != collision).chain([collision]) {
                    let flown_over_by = if station { self.over_stations.rows() } else { Vec::new() };
                    out.push(Obstacle { misc, flown_over_by, ..Obstacle::of(shape, Some(e.id), station) });
                }
            }
        }
        out
    }

    /// Move targets out of solids and aim craft whose way is blocked round
    /// the blocker. Returns the real targets to put back after kinematics.
    /// `caps` are the tick's speed caps (nebulae, freighters), ascending id.
    /// `plans` are the tick's attack approach plans, ascending id.
    /// `routed` are the craft flying an aim point of the planner this tick, with the real target
    /// (a formation follower's slot point, for one) each stands in for; a follower flying
    /// straight at its slot point is not among them. An aim point is no place to arrive at: with the
    /// planner's own room round it ([`clearance_margin`]) it is flown to as it is. Moved out to
    /// the full margin like a destination, it would end the leg within deploy reach, and a craft
    /// before a narrow gap would halt there every tick.
    pub(crate) fn steer_around(&mut self, obstacles: &[Obstacle], routed: &[(EntityId, Vec3)], caps: &[(EntityId, (Fixed, Fixed))], plans: &[(EntityId, crate::kinematics::Plan)]) -> Vec<(EntityId, Vec3)> {
        let margin = Fixed::from_int(MARGIN);
        let plan = self.moving_plan(caps, plans, margin);
        if obstacles.is_empty() && plan.is_none() {
            return Vec::new();
        }
        let radii: Vec<Fixed> = self.units.iter().map(|u| self.body_radius(u.def)).collect();
        let model = self.content.as_deref().map_or(crate::kinematics::Model::Native, crate::kinematics::Model::for_content);
        let flows = model.flows_through_waypoints();
        let lifted = model == crate::kinematics::Model::Smooth;
        let mut on_way: Vec<(EntityId, Vec3)> = routed.to_vec();
        on_way.sort_by_key(|r| r.0);
        // Followers of a formation move have no planned route (ADR 0011 G5): in a pocket they would fly to and fro
        // for a long time. Where no way is clear they hold, and the group's own watch soon gives them a route.
        let led: Vec<EntityId> = if self.groups.is_empty() { Vec::new() } else { self.units.iter().map(|u| u.id).filter(|&id| self.is_formation_follower_following(id)).collect() };
        let mut held = Vec::new();
        let mut blocked = Vec::new();
        // The orders that end at the edge of the solid their goal lies in.
        let mut ended = Vec::new();
        for (index, (u, &ur)) in self.units.iter_mut().zip(&radii).enumerate() {
            // A replacement result warping in steers round nothing (`crate::warp_in`).
            if !u.mobile() || (u.kind != EntityKind::Craft && !u.mobile_station) || self.warp_ins.contains(u.id) {
                continue;
            }
            let Some(real) = u.target else { continue };
            let far = if flows {
                u.stats.too_close_to_turn.max(crate::kinematics::arrive_distance())
            } else {
                Fixed::ZERO
            };
            let id = u.id;
            let led = led.binary_search(&id).is_ok();
            let dock = self.economy.collision_dock_of(u.id);
            let mine = || obstacles.iter().filter(move |o| o.blocks(id, dock));
            let bars_goal = || obstacles.iter().filter(move |o| o.bars_goals_of(id, dock));
            let volume = self.confinement.active_volume(u);
            let solids: Vec<Shape> = if volume.is_some() { mine().map(Obstacle::shape).collect() } else { Vec::new() };
            // A destination inside a solid ends at its edge: a margin beyond
            // it, so arriving there is neither touching (pushed back) nor a
            // leg that grazes the solid (steered round for ever).
            let passes = bars_goal().any(|o| o.near(real, ur + margin))
                && on_way.binary_search_by_key(&id, |r| r.0).is_ok_and(|i| on_way[i].1 != real)
                && bars_goal().all(|o| crate::boundary::contact::keeps_clear(real, &o.shape(), ur + clearance_margin()));
            // Where that edge has no room for the craft: the nearest place that has (`clear_goal`).
            let mut t = if passes { real } else { clear_goal::clear_goal_of(&self.nav.clear_goals, id, real).unwrap_or_else(|| out_of_solids(bars_goal(), real, ur)) };
            let p = u.pos;
            // A point on the way is near and the real target far: at the target's height the craft would be
            // back there within the short leg, and lose what separation lifted it over a parked craft.
            let at_height = |point: Vec3| if lifted { Vec3 { y: crate::kinematics::height_on_the_way(p, real, point), ..point } } else { point };
            if let Some(volume) = volume.filter(|v| v.check(t, false).outside) {
                // A pushed destination must never be clipped back into its
                // blocker. Choose a checked contact on the current side.
                use crate::boundary::contact::{contact, distance};
                let candidate = solids.iter().enumerate().filter_map(|(index, solid)| {
                    let point = contact(&volume, p, real, solid, ur, margin, &solids)?;
                    Some(((distance(point, real), distance(point, p), index), point))
                }).min_by_key(|(key, _)| *key).map(|(_, point)| point);
                let Some(candidate) = candidate else {
                    hold(u, real, &mut held, &mut blocked);
                    continue;
                };
                t = candidate;
            }
            if t != real {
                // A craft cannot always land on a point it must approach
                // along an arc: the order is done within the craft's own arrival
                // reach of the edge (the same reach rigs use). A waypoint with more legs
                // behind it is passed a lead distance before it, as one clear of solids is.
                // A point of the planner is only on the way: the target comes back after the tick.
                let planned = on_way.binary_search_by_key(&id, |r| r.0).is_ok_and(|i| on_way[i].1 != real);
                // An attacker's legs wait until its attack ends.
                let more_legs = flows && self.weapons.attack_of(id).is_none() && self.movement.course(id).is_some_and(|c| !c.waypoints.is_empty());
                let full = self.content.as_deref().and_then(|db| db.unit(u.def)).map_or(Fixed::ZERO, |d| d.radius);
                let reach = match (planned, more_legs) {
                    (true, _) => crate::production::deploy_reach(&u.stats, model),
                    (false, true) => crate::production::arrival_reach(&u.stats, model, u.speed).max(model.waypoint_radius(&u.stats, full)),
                    (false, false) => crate::production::arrival_reach(&u.stats, model, u.speed),
                };
                let (dx, dz) = ((t.x - p.x).abs(), (t.z - p.z).abs());
                if dx <= reach && dz <= reach && (dx * dx + dz * dz).sqrt() <= reach {
                    u.target = None;
                    if !planned {
                        ended.push((id, real));
                    }
                    continue;
                }
                u.target = Some(t);
                held.push((u.id, real));
            }
            // Past the moving asteroid fields first (`moving`); the static solids then on that leg.
            if let Some(plan) = &plan {
                let unit: &crate::Unit = u;
                let content = self.content.as_deref();
                let turn = || crate::kinematics::cruise_turn_rate(content, unit, model);
                let craft = moving::Craft { pos: p, target: t, speed: plan.speeds[index], moving: unit.speed, body: ur, heading: unit.heading, turn_rate: &turn };
                let judged = plan.judge_member(unit.id, &craft, margin);
                let wait = match judged.way {
                    moving::Way::Clear => false,
                    moving::Way::Wait => true,
                    moving::Way::Pass(aim) => {
                        // At least a second's flight on, and beyond where the flight model would
                        // read the aim point as the end of the order: braking onto it (or, Native,
                        // stopping on it), or (Armada I) dropping out of warp where the order is
                        // long enough to warp at all. Past the tangent point the course stays
                        // clear of the field gone round.
                        let st = unit.stats;
                        let warps = crate::combat::ordnance_motion::length(crate::combat::ordnance_motion::difference(real, p)) >= st.too_close_for_warp;
                        let warp = if warps { st.too_close_for_warp } else { Fixed::ZERO };
                        let lead = far.max(st.max_speed).max(if flows { st.path_lead.max(warp) } else { Fixed::ZERO });
                        let aim = at_height(away_from(p, aim, lead));
                        if volume.is_none_or(|v| crate::boundary::contact::legal_target(&v, p, aim, ur, &solids)) {
                            if t == real {
                                held.push((u.id, real));
                            }
                            t = aim;
                            u.target = Some(t);
                            false
                        } else {
                            // No legal way behind: wait where waiting is safe.
                            judged.may_wait
                        }
                    }
                };
                if wait {
                    if t == real {
                        held.push((u.id, real));
                    }
                    u.target = None;
                    // Waiting for a field to pass is no stuck order (`watchdog`).
                    self.watchdog.excuse(u.id, self.clock);
                    continue;
                }
            }
            // The first solid on the straight leg.
            let (lx, lz) = (t.x - p.x, t.z - p.z);
            let len = (lx * lx + lz * lz).sqrt();
            if len == Fixed::ZERO {
                continue;
            }
            let (ux, uz) = (lx / len, lz / len);
            let mut hit: Option<(Fixed, Vec3, Fixed, Shape, bool)> = None;
            let grow = ur + clearance_margin();
            for o in mine() {
                let (c, r) = o.circle;
                let reach = r + grow;
                // Compare boxes before squaring: distances here can be huge.
                let (lo_x, hi_x) = (p.x.min(t.x) - reach, p.x.max(t.x) + reach);
                let (lo_z, hi_z) = (p.z.min(t.z) - reach, p.z.max(t.z) + reach);
                if c.x < lo_x || c.x > hi_x || c.z < lo_z || c.z > hi_z {
                    continue;
                }
                let (cx, cz) = (c.x - p.x, c.z - p.z);
                let s = (cx * ux + cz * uz).max(Fixed::ZERO).min(len);
                // A box is tested as itself, grown by the craft's radius and
                // half the margin (the same box the planner and separation
                // use), never as its bounding circle: two long boxes with a
                // wide gap may have overlapping circles (#1865).
                if let Solid::Box { min, max } = o.solid {
                    if leg_hits_box(p, t, (ux, uz), min, max, grow) {
                        hit = hit.filter(|h| h.0 <= s).or(Some((s, c, r + ur + margin, o.shape(), o.station)));
                    }
                    continue;
                }
                // A round solid not ahead of the craft (behind it or abeam, e.g.
                // one it rests against while leaving) is not on the leg. For a shield outline
                // ahead is judged where it is a unit circle (the leg's direction there is not
                // the world's).
                let ahead = match o.ellipse.map(|e| e.grown(grow)).and_then(|e| e.unit(p).zip(e.unit(t))) {
                    Some(((px, pz), (tx, tz))) => {
                        let wide = |v: i64| i128::from(v);
                        -wide(px) * (wide(tx) - wide(px)) - wide(pz) * (wide(tz) - wide(pz)) > 0
                    }
                    None => cx * ux + cz * uz > Fixed::ZERO,
                };
                if !ahead {
                    continue;
                }
                let on_leg = match o.ellipse {
                    // A station's shield outline: the outline grown as a circle is (an exact test
                    // of a region holding the contact one), then, from a craft clear of it, the
                    // contact region itself. A target outside the contact region but inside the
                    // grown outline, off its axes (where a target in the station is pushed out
                    // to), is flown to rather than detoured round for ever.
                    Some(ellipse) => leg_hits_ellipse(p, t, &ellipse.grown(grow)) && {
                        let shape = Shape::Ellipse(ellipse);
                        use crate::boundary::contact::{keeps_clear, leg_keeps_clear};
                        !keeps_clear(p, &shape, grow) || !leg_keeps_clear(p, t, &shape, grow)
                    },
                    None => {
                        let (qx, qz) = (cx - ux * s, cz - uz * s);
                        (qx * qx + qz * qz).sqrt() < reach
                    }
                };
                if on_leg && hit.is_none_or(|h| s < h.0) {
                    hit = Some((s, c, r + ur + margin, o.shape(), o.station));
                }
            }
            // Whether a station the craft touches stops its first step to `point` ([`finish_motion`]).
            let stopped = |point: Vec3| {
                // A small share of the way, at least a unit: the point may be far away.
                let small = Fixed::from_int(1024);
                let step = away_from(p, Vec3 { x: p.x + (point.x - p.x) / small, y: p.y, z: p.z + (point.z - p.z) / small }, Fixed::ONE);
                mine().filter(|o| o.station).any(|o| crate::boundary::contact::stop_at_solid(p, step, &o.shape(), ur).is_some())
            };
            // A craft that a point within `far` leaves standing: one slow enough for the flight model to end its
            // order there, or one a station stops on its heading, whatever its speed. The flight model does not
            // turn it toward a point that near, so it would press on into the station.
            let nose = Vec3 { x: p.x + u.heading.0, y: p.y, z: p.z + u.heading.1 };
            let arrival = if led { None } else { model.arrival_speed(&u.stats) };
            let pressed = arrival.is_some() && stopped(nose);
            let halts = pressed || arrival.is_some_and(|slow| u.speed < slow);
            // A point it flies to though no straight way there is clear: any on the map.
            let may_fly = |point: Vec3| !led && volume.is_none_or(|v| !v.check(point, false).outside);
            let Some((_, c, ring, solid, station)) = hit else {
                // A point of the planner is only on the way. In a narrow way it can lie within `far`: a craft at
                // rest would count it as reached and stand there, so it aims further on along the same bearing.
                let on = away_from(p, t, far);
                if halts && on != t && may_fly(on) && on_way.binary_search_by_key(&id, |r| r.0).is_ok_and(|i| on_way[i].1 != real) {
                    if t == real {
                        held.push((u.id, real));
                    }
                    u.target = Some(on);
                }
                continue;
            };
            let round = |dir: (Fixed, Fixed), aim: Aim| match solid {
                Shape::Solid(Solid::Box { min, max }) => box_detours(p, t, dir, min, max, grow + margin / Fixed::from_int(4), far),
                Shape::Solid(Solid::Sphere { .. }) => detours(p, dir, c, ring, t.y, far, aim),
                Shape::Ellipse(ellipse) => ellipse_detours(p, dir, &ellipse.grown(ur + margin), t.y, far, aim)
                    .unwrap_or_else(|| detours(p, dir, c, ring, t.y, far, aim)),
            };
            let unstopped = |points: &[Vec3]| points.iter().copied().find(|&point| may_fly(point) && !stopped(point));
            // Whether the craft stands in a tight gap: two stations are nearer than the room the planner keeps.
            let in_gap = || mine().filter(|o| o.station && !crate::boundary::contact::keeps_clear(p, &o.shape(), grow)).nth(1).is_some();
            // The two ways round. A craft pressed between two stations takes first the one its bow points to more:
            // the side the leg asks for can change from tick to tick there, and it would turn to and fro. At a
            // single station it takes the leg's side, however it lies: the other can be a long way round.
            let between = pressed && in_gap();
            let (hx, hz) = u.heading;
            let ahead = |point: Vec3| {
                let (x, z) = (point.x - p.x, point.z - p.z);
                let len = (x * x + z * z).sqrt();
                if len == Fixed::ZERO { Fixed::ZERO } else { (x * hx + z * hz) / len }
            };
            // For a craft on its way to a point of the planner, the way round a station that leads on comes before the
            // one that leads back from that point: the planner led it here because it fits. Not in the gap itself: it
            // may count as closed to the craft, and the planner then leads it out at whichever end is nearer. And not at
            // a footprint box: there a corner behind the craft can be the only one it reaches in a straight line.
            let boxed = matches!(solid, Shape::Solid(Solid::Box { .. }));
            let on_leg = station && !boxed && !led && t == real && on_way.binary_search_by_key(&id, |r| r.0).is_ok_and(|i| on_way[i].1 != real);
            let planned = on_leg && !in_gap();
            let leads_back = |point: Vec3| planned && (point.x - p.x) * ux + (point.z - p.z) * uz < Fixed::ZERO;
            let ways = |aim: Aim| {
                let [a, b] = round((ux, uz), aim);
                let other_first = if leads_back(a) != leads_back(b) { leads_back(a) } else { between && ahead(b) > ahead(a) };
                if other_first { [b, a] } else { [a, b] }
            };
            // Before a tight gap the way on can miss the full distance by a hair. Back is no way then: the craft flew
            // back out, found the way on clear there, and so to and fro for good.
            let turns_back = |point: Vec3, [first, _]: [Vec3; 2]| leads_back(point) && !leads_back(first);
            let preferred = ways(Aim::Beyond)[0];
            let target = if let Some(volume) = volume {
                use crate::boundary::contact::{contact, legal_target};
                let [a, b] = ways(Aim::Beyond);
                let leads = || {
                    // The leg only skims the blocker: its closest approach
                    // to the centre stays within a couple of units of the
                    // contact distance (never through it to the far side).
                    let (cx, cz) = (c.x - p.x, c.z - p.z);
                    let s = (cx * ux + cz * uz).max(Fixed::ZERO).min(len);
                    let (qx, qz) = (cx - ux * s, cz - uz * s);
                    (qx * qx + qz * qz).sqrt() + Fixed::from_int(2) >= ring - margin && legal_target(&volume, t, t, ur, &solids)
                };
                let clear = |ways: [Vec3; 2]| ways.into_iter().find(|&point| !turns_back(point, ways) && legal_target(&volume, p, point, ur, &solids));
                let off = || away_from(p, Vec3 { x: p.x + (p.x - c.x), y: t.y, z: p.z + (p.z - c.z) }, far);
                let at_contact = || contact(&volume, p, t, &solid, ur, margin, &solids);
                clear([a, b])
                    // The way to a point beyond the tangent point cuts into the ring, near a large
                    // solid by more than the margin. The way to the tangent point itself keeps the
                    // whole margin, so a craft just outside the ring flies there. Before the
                    // contact point, which lies ahead of a craft near the solid and counts as reached.
                    .or_else(|| clear(ways(Aim::Tangent)))
                    .or_else(|| at_contact().filter(|&point| !leads_back(point)))
                    // No legal detour: fly the leg itself when it is legal, or
                    // when it leads away from the blocker to a clear point (a
                    // craft resting against the field: its chord to a point
                    // on the ring dips a hair inside the contact distance).
                    // Separation keeps it out of the solid.
                    .or_else(|| (legal_target(&volume, p, t, ur, &solids) || leads() && !stopped(t)).then_some(t))
                    // In a curved gap no straight leg as long as a detour keeps clear of both sides.
                    // Inside the map the craft flies one all the same, as a craft without a map edge
                    // does; first a way that no station it touches stops.
                    .or_else(|| unstopped(&[a, b]))
                    // Beside overlapping stations both can press the craft into the one it touches, and it stood there.
                    // Then straight off the solid it goes round.
                    .or_else(|| unstopped(&[off()]).filter(|_| pressed && stopped(t)))
                    .or_else(|| leads().then_some(t))
                    .or_else(|| [a, b].into_iter().find(|&point| may_fly(point)))
                    .or_else(at_contact)
            } else { Some(preferred) };
            // Otherwise every way round leads off the map: the craft holds
            // (SIM-22's occluded-space rule) and says so once.
            let Some(target) = target else {
                hold(u, real, &mut held, &mut blocked);
                continue;
            };
            // An aim point nearer than the arrival radius would be "reached"
            // by a craft at rest: push it out along the same bearing.
            let target = if target == real {
                target
            } else {
                let pushed = away_from(p, target, far);
                // The pushed point must be as legal as the one it replaces, unless the craft would
                // stand at that one: then being inside the map is enough, and where a station it
                // touches stops the way there (a contact point lies ahead of it), a detour does better.
                let legal = |point: Vec3| volume.is_none_or(|v| crate::boundary::contact::legal_target(&v, p, point, ur, &solids));
                if pushed == target || legal(pushed) {
                    pushed
                } else if halts {
                    // Between stations every way round can be stopped at once: then the leg itself, as far as
                    // it goes, leads off the station the craft touches.
                    let [a, b] = ways(Aim::Beyond);
                    unstopped(&[pushed, a, b, away_from(p, t, far)]).unwrap_or(if may_fly(pushed) { pushed } else { target })
                } else {
                    target
                }
            };
            u.target = Some(if target == real { target } else { at_height(target) });
            if t == real {
                held.push((u.id, real));
            }
        }
        for (id, goal) in ended {
            if self.move_fell_short(id, goal) {
                self.events.push(crate::SimEvent::OrderFellShort { id });
            }
        }
        for id in blocked {
            // Once per order, however long the craft waits (the stuck-order
            // watch ends the order if it never gets out).
            if self.watchdog.report(id) {
                self.events.push(crate::SimEvent::OrderBlocked { id });
            }
        }
        held
    }

    /// Put back the targets [`steer_around`](Sim::steer_around) replaced.
    pub(crate) fn restore_targets(&mut self, held: Vec<(EntityId, Vec3)>) {
        for (id, t) in held {
            if let Some(u) = self.units.get_mut(id) {
                u.target = Some(t);
            }
        }
    }

    /// The displacements of craft overlapping each other, `(id, (x, z))`, and
    /// the heights they gain, `(id, y)`, both ascending by id.
    ///
    /// Armada II family (SIM-67): 3D, shared by speed, vertical bias; see
    /// [`separate_3d`]. Every other model keeps the XZ half-and-half rule
    /// ([`separate`]), bit for bit.
    fn craft_shifts(&self, bodies: &[Body]) -> (Vec<Shift>, Vec<Lift>) {
        // LUA-41: `CollisionPrevention(false)` skips the craft-craft shifts (solids still push).
        if !self.mission_switches.collision_prevention {
            return (Vec::new(), Vec::new());
        }
        let profile = self.content.as_ref().map(|c| c.profile()).unwrap_or_default();
        if Model::of(profile) != Model::Smooth {
            return (separate(&Grid::build(bodies, CELL_LOG2)), Vec::new());
        }
        // A zero on either craft excludes the pair (Armada II, static).
        // Only filter the pair grid. Solids still use the complete body list.
        let db = self.content.as_deref().expect("smooth flight requires content");
        let mut full: Vec<Body> = bodies
            .iter()
            .filter_map(|b| {
                let def = db.unit(self.units.get(b.id)?.def)?;
                (!def.skip_craft_separation).then_some(Body { radius: def.radius, ..*b })
            })
            .collect();
        // STA64's own: a craft that turns into its station has to come to the middle of the site, and a site is free
        // by the class radius while the full circles hold craft apart: near it nobody holds it off, or it would hang
        // before its site for good.
        let widest = full.iter().map(|b| b.radius).max().unwrap_or(Fixed::ZERO);
        full.retain(|b| {
            self.production.evolution_site(db, &self.units, b.id).is_none_or(|site| {
                let (dx, dz, reach) = (site.x - b.pos.x, site.z - b.pos.z, b.radius + widest);
                dx.abs() > reach || dz.abs() > reach || dx * dx + dz * dz > reach * reach
            })
        });
        // One held in place stands, whatever its engines do: the craft it presses on share the push.
        let speed = |id: EntityId| self.units.get(id).filter(|u| !self.held_in_place(u)).map_or(Fixed::ZERO, |u| u.speed);
        let shifts3 = separate_3d(&Grid::build(&full, CELL_LOG2), &speed, vertical_bias());
        let xz = shifts3.iter().map(|&(id, (x, _, z))| (id, (x, z))).collect();
        let y = shifts3.iter().map(|&(id, (_, y, _))| (id, y)).collect();
        (xz, y)
    }

    /// Whether `u` flies for a goal and has made no real headway for [`HELD_WAIT`].
    fn held_in_place(&self, u: &crate::world::Entity) -> bool {
        u.target.is_some_and(|goal| self.watchdog.idle(u.id, goal, self.clock) >= HELD_WAIT)
    }

    /// Keep craft out of each other and out of solids, once per tick.
    pub(crate) fn separate_units(&mut self) {
        let Some(profile) = self.content.as_ref().map(|db| db.profile()) else { return };
        self.clear_stations_by_height();
        // A craft that turns into its station stays on its site, as a builder does beside its own.
        let turning: Vec<EntityId> = self.content.as_deref().map_or(Vec::new(), |db| self.production.stationary_evolvers(db, &self.units).collect());
        let bodies: Vec<Body> = self
            .units
            .iter()
            // #1481: a craft in a wormhole's queue flies its spline; it neither pushes nor is pushed.
            // Nor does a replacement result warping in, which has no collision avoidance (`crate::warp_in`),
            // nor the ships of a fusion as they close in.
            .filter(|u| u.kind == EntityKind::Craft && !self.production.refit_held(u.id) && !self.wormhole_transit.in_transit(u.id) && !self.specials.fusion_guides(u.id) && !self.warp_ins.contains(u.id))
            .map(|u| Body {
                id: u.id,
                pos: u.pos,
                radius: self.body_radius(u.def),
                // A paused craft is not moved out of anybody's way: the others give way to it.
                movable: !self.specials.update_skipped(profile, u.id, self.clock) && !self.production.is_welding(u.id) && !turning.contains(&u.id) && !self.repairs.guided(u.id) && !self.economy.guiding_miner(u.id),
            })
            .filter(|b| b.radius > Fixed::ZERO)
            .collect();
        if bodies.is_empty() {
            return;
        }
        // #1100: a dying craft is no obstacle to other craft and is not pushed by them
        // (measured, repeated); solids still push it (INTERIM: not measured).
        let (mut shifts, mut lifts) = if self.dying.is_empty() {
            self.craft_shifts(&bodies)
        } else {
            let living: Vec<Body> = bodies.iter().filter(|b| !self.dying.contains(b.id)).copied().collect();
            self.craft_shifts(&living)
        };
        let obstacles = self.obstacles();
        // The Armada II family's push off a planet counts height too on the deep map depth only
        // (read from the executable, static): a craft far enough above or below one is not touched.
        let deep = self.map_depth == sta_content::MapDepth::Deep
            && self.content.as_deref().is_some_and(|db| db.profile().is_armada2());
        // Ascending id: the planet each detonator craft's weapon targets, which does not push it.
        let detonating: Vec<(EntityId, EntityId)> = bodies.iter().filter_map(|b| Some((b.id, self.detonator_planet(b.id)?))).collect();
        for b in bodies.iter().filter(|body| body.movable) {
            let dock = self.economy.collision_dock_of(b.id);
            let detonating = detonating.binary_search_by_key(&b.id, |d| d.0).ok().map(|i| detonating[i].1);
            let at = shifts.binary_search_by_key(&b.id, |x| x.0);
            let (mut sx, mut sz) = at.map_or((Fixed::ZERO, Fixed::ZERO), |i| shifts[i].1);
            let from = (sx, sz);
            let mut sy = Fixed::ZERO;
            for o in obstacles
                .iter()
                .filter(|o| o.blocks(b.id, dock) && (detonating.is_none() || o.source != detonating))
            {
                let p = Vec3 {
                    x: b.pos.x + sx,
                    y: b.pos.y,
                    z: b.pos.z + sz,
                };
                if !o.near(p, b.radius) {
                    continue;
                }
                if let (true, true, Solid::Sphere { centre, radius }) = (deep, o.misc, o.solid) {
                    let (dx, dy, dz) = push_from_sphere_3d(Vec3 { y: b.pos.y + sy, ..p }, b.radius, centre, radius);
                    sx = sx + dx;
                    sy = sy + dy;
                    sz = sz + dz;
                    continue;
                }
                let (dx, dz) = push_from_shape(p, b.radius, &o.shape());
                sx = sx + dx;
                sz = sz + dz;
            }
            if sy != Fixed::ZERO {
                match lifts.binary_search_by_key(&b.id, |l| l.0) {
                    Ok(i) => lifts[i].1 = lifts[i].1 + sy,
                    Err(i) => lifts.insert(i, (b.id, sy)),
                }
            }
            if (sx, sz) != from {
                match at {
                    Ok(i) => shifts[i].1 = (sx, sz),
                    Err(i) => shifts.insert(i, (b.id, (sx, sz))),
                }
            }
        }
        for (id, (dx, dz)) in shifts {
            if let Some(u) = self.units.get_mut(id) {
                let previous = u.pos;
                u.pos.x = u.pos.x + dx;
                u.pos.z = u.pos.z + dz;
                if let Ok(i) = lifts.binary_search_by_key(&id, |l| l.0) {
                    u.pos.y = u.pos.y + lifts[i].1;
                }
                if u.pos != previous {
                    let radius = bodies.binary_search_by_key(&id, |b| b.id).map_or(Fixed::ZERO, |i| bodies[i].radius);
                    let skip = detonating.binary_search_by_key(&id, |d| d.0).ok().map(|i| detonating[i].1);
                    constrain_position_skipping(&mut self.confinement, u, previous, radius, &obstacles, self.economy.collision_dock_of(id), skip);
                }
            }
        }
    }
}

/// Check the whole motion against stations, including fast warp steps and
/// coasting, before separation resolves stationary overlaps.
pub(crate) fn finish_motion(
    confinement: &mut crate::boundary::state::Confinement,
    unit: &mut crate::Unit,
    previous: Vec3,
    content: Option<&sta_content::ContentDb>,
    obstacles: &[Obstacle],
    economy: &crate::economy::Economy,
) -> bool {
    if unit.pos == previous || (obstacles.is_empty() && !confinement.is_active()) {
        return false;
    }
    let radius = content.and_then(|db| db.unit(unit.def)).map_or(Fixed::ZERO, |def| three_quarters(def.radius));
    let dock = economy.collision_dock_of(unit.id);
    let mut stopped = false;
    if radius > Fixed::ZERO && (unit.pos.x, unit.pos.z) != (previous.x, previous.z) {
        for obstacle in obstacles.iter().filter(|o| o.station && o.blocks(unit.id, dock)) {
            if let Some(contact) = crate::boundary::contact::stop_at_solid(previous, unit.pos, &obstacle.shape(), radius) {
                unit.pos = contact;
                stopped = true;
            }
        }
    }
    if confinement.is_active() {
        constrain_position(confinement, unit, previous, radius, obstacles, dock);
    }
    stopped
}

/// `a`, or the point on the same bearing from `p` at `far` if it is nearer.
fn away_from(p: Vec3, a: Vec3, far: Fixed) -> Vec3 {
    let (dx, dz) = (a.x - p.x, a.z - p.z);
    if far == Fixed::ZERO || dx.abs() >= far || dz.abs() >= far {
        return a;
    }
    let d = (dx * dx + dz * dz).sqrt();
    if d == Fixed::ZERO || d >= far {
        return a;
    }
    let k = (far + Fixed::ONE) / d;
    Vec3 { x: p.x + dx * k, y: a.y, z: p.z + dz * k }
}

/// Hold a craft still with its order kept for now: no checked route serves it
/// (a craft walled in by solids and the map volume, SIM-22). `blocked` gets
/// the craft each tick it holds; the stuck-order watch ends the order if it
/// never gets out.
fn hold(unit: &mut crate::Unit, real: Vec3, held: &mut Vec<(EntityId, Vec3)>, blocked: &mut Vec<EntityId>) {
    blocked.push(unit.id);
    unit.target = None;
    unit.speed = Fixed::ZERO;
    unit.omega = Fixed::ZERO;
    if held.last().is_none_or(|(id, _)| *id != unit.id) { held.push((unit.id, real)); }
}

/// Ordinary position update followed by checked solid-aware projection recovery.
/// Only actual projection pays for contact candidates. Bounds remain authoritative
/// if fully occluded; retaining a previous valid physical point is preferable.
pub(crate) fn constrain_position(
    confinement: &mut crate::boundary::state::Confinement,
    unit: &mut crate::Unit,
    previous: Vec3,
    radius: Fixed,
    obstacles: &[Obstacle],
    dock: Option<EntityId>,
) {
    constrain_position_skipping(confinement, unit, previous, radius, obstacles, dock, None);
}

/// [`constrain_position`] that leaves out the solid of `skip` (a detonator craft's target planet).
pub(crate) fn constrain_position_skipping(
    confinement: &mut crate::boundary::state::Confinement,
    unit: &mut crate::Unit,
    previous: Vec3,
    radius: Fixed,
    obstacles: &[Obstacle],
    dock: Option<EntityId>,
    skip: Option<EntityId>,
) {
    let Some(volume) = confinement.position_updated(unit) else { return };
    use crate::boundary::contact::{contact, distance, legal_target};
    let solids: Vec<Shape> = obstacles.iter().filter(|o| o.blocks(unit.id, dock) && (skip.is_none() || o.source != skip)).map(Obstacle::shape).collect();
    let desired = unit.pos;
    if legal_target(&volume, previous, desired, radius, &solids) { return; }
    let replacement = solids.iter().enumerate().filter_map(|(index, solid)| {
        let point = contact(&volume, previous, desired, solid, radius, Fixed::ZERO, &solids)?;
        Some(((distance(point, desired), distance(point, previous), index), point))
    }).min_by_key(|(key, _)| *key).map(|(_, point)| point);
    if let Some(point) = replacement {
        unit.pos = point;
    } else if legal_target(&volume, previous, previous, radius, &solids) {
        unit.pos = previous;
    }
}

/// Whether the leg `p` to `t` (unit direction `dir`) crosses the box grown
/// by `grow` on every side. Touching does not count. A craft already closer
/// to the box than `grow` (one resting against it after a push) is tested
/// against the box grown only to its own distance: a leg away from the box or
/// along its face is free, one through the box is still blocked. A craft
/// inside the box itself is left to separation. Separating-axis test, division
/// free so distant boxes cannot overflow.
fn leg_hits_box(p: Vec3, t: Vec3, dir: (Fixed, Fixed), min: Vec3, max: Vec3, grow: Fixed) -> bool {
    let distance = (min.x - p.x).max(p.x - max.x).max(min.z - p.z).max(p.z - max.z);
    if distance <= Fixed::ZERO {
        return false;
    }
    let grow = grow.min(distance);
    let (lo_x, hi_x, lo_z, hi_z) = (min.x - grow, max.x + grow, min.z - grow, max.z + grow);
    if p.x.max(t.x) <= lo_x || p.x.min(t.x) >= hi_x || p.z.max(t.z) <= lo_z || p.z.min(t.z) >= hi_z {
        return false;
    }
    let cross = |x: Fixed, z: Fixed| dir.0 * (z - p.z) - dir.1 * (x - p.x);
    let k = [cross(lo_x, lo_z), cross(lo_x, hi_z), cross(hi_x, lo_z), cross(hi_x, hi_z)];
    !(k.iter().all(|&v| v >= Fixed::ZERO) || k.iter().all(|&v| v <= Fixed::ZERO))
}

/// The shape the Armada II family measures `d` by; no other game has it.
fn shield_shape(db: &sta_content::ContentDb, d: &sta_content::UnitDef) -> Option<sta_content::def::ShieldGeometry> {
    d.shield_geometry.filter(|_| db.profile().is_armada2())
}

/// Where the engine keeps `e`: the Armada II family's object position is the middle of the shape the class radius is
/// measured about ([`sta_content::def::ShieldGeometry::centre`], turned with the object; read from the executable,
/// static), off [`Entity::pos`] by the shape's own offset. Another game, or a class without that shape: `pos`.
///
/// [`Entity::pos`]: crate::world::Entity::pos
pub(crate) fn object_centre(db: &sta_content::ContentDb, e: &crate::world::Entity) -> Vec3 {
    centre_at(db, e.def, e.pos, e.heading)
}

/// [`object_centre`] of a unit of class `def` at `pos` with `heading`.
pub(crate) fn centre_at(db: &sta_content::ContentDb, def: sta_core::ContentKey, pos: Vec3, heading: (Fixed, Fixed)) -> Vec3 {
    let shape = db.unit(def).and_then(|d| shield_shape(db, d));
    let heading = if heading == (Fixed::ZERO, Fixed::ZERO) { crate::production::site::FORWARD } else { heading };
    shape.map_or(pos, |shape| {
        let offset = crate::group::rotate_offset(shape.centre, heading);
        Vec3 { x: pos.x + offset.x, y: pos.y, z: pos.z + offset.z }
    })
}

/// How far `a` is from `b`, surface to surface: the distance between the two [`object_centre`]s less both class radii.
/// The class radius, unlike the hull circle, does not contain the shape's offset.
pub(crate) fn surface_gap(db: &sta_content::ContentDb, a: &crate::world::Entity, b: &crate::world::Entity) -> Fixed {
    let radius = |e: &crate::world::Entity| db.unit(e.def).map_or(Fixed::ZERO, sta_content::UnitDef::class_radius);
    let (p, q) = (object_centre(db, a), object_centre(db, b));
    let d = |p: Fixed, q: Fixed| i128::from(p.to_bits()) - i128::from(q.to_bits());
    let (dx, dz) = (d(p.x, q.x), d(p.z, q.z));
    let sq = ((dx * dx + dz * dz) >> 32).min(i128::from(i64::MAX)) as i64;
    Fixed::from_bits(sq).sqrt() - radius(a) - radius(b)
}

/// Whether `u`, sent to the solid station `s` without a berth, is within `limit` of it ([`surface_gap`]) or as near as
/// steering and the flight models bring it ([`Sim::steer_around`] ends an order into a solid within the craft's reach
/// at rest of the outline, [`crate::production::arrival_reach`]). The second half is STA64's own: without it a
/// slow-turning craft, or one before a station whose outline is longer than its class radius, would wait for ever.
pub(crate) fn has_reached_station(db: &sta_content::ContentDb, u: &crate::world::Entity, s: &crate::world::Entity, limit: Fixed) -> bool {
    surface_gap(db, u, s) <= limit || db.unit(u.def).zip(db.unit(s.def)).is_some_and(|(craft, station)| {
        let shape = collision_shape(db, s, station);
        let reach = three_quarters(craft.radius) + Fixed::from_int(MARGIN + 1)
            + crate::production::arrival_reach(&u.stats, Model::for_content(db), Fixed::ZERO);
        matches!(shape, Shape::Ellipse(_)) && push_from_shape(u.pos, reach, &shape) != (Fixed::ZERO, Fixed::ZERO)
    })
}

/// Whether one of `solids` other than `node` leaves a craft of `def` no room at `place`.
pub(crate) fn solid_covers(db: &sta_content::ContentDb, solids: &[Obstacle], def: sta_core::ContentKey, place: Vec3, node: EntityId) -> bool {
    let room = db.unit(def).map_or(Fixed::from_int(MARGIN), goal_room);
    solids.iter().filter(|o| o.source != Some(node) && o.near(place, room))
        .any(|o| push_from_shape(place, room, &o.shape()) != (Fixed::ZERO, Fixed::ZERO))
}

/// Where [`Sim::steer_around`] takes a craft of body radius `body` sent to `place`: a margin beyond the edge of the
/// solids that cover it, else `place` itself.
pub(crate) fn out_of_solids<'a>(solids: impl Iterator<Item = &'a Obstacle>, place: Vec3, body: Fixed) -> Vec3 {
    let room = body + Fixed::from_int(MARGIN);
    solids.filter(|o| o.near(place, room)).fold(place, |at, o| {
        let (dx, dz) = push_from_shape(at, room, &o.shape());
        Vec3 { x: at.x + dx, z: at.z + dz, ..at }
    })
}

/// Whether solids cover `place` and `u` is where [`Sim::steer_around`] ends an order to it, beside them. `dock`: the
/// station `u` may enter.
pub(crate) fn stopped_beside_solid_over(content: Option<&sta_content::ContentDb>, obstacles: &[Obstacle], u: &crate::Unit, dock: Option<EntityId>, place: Vec3) -> bool {
    let body = content.and_then(|db| db.unit(u.def)).map_or(Fixed::ZERO, |d| three_quarters(d.radius));
    let edge = out_of_solids(obstacles.iter().filter(|o| o.bars_goals_of(u.id, dock)), place, body);
    let model = content.map_or(Model::Native, Model::for_content);
    edge != place && crate::group::formation_move::flat_dist_xz(u.pos, edge) <= crate::production::arrival_reach(&u.stats, model, u.speed)
}

/// Whether `u` is kept from `place` by a station that covers it: another station than `own` leaves the craft no room
/// there, and the craft is as near to that station as it gets, on whichever side: within `arrive` (how near counts as
/// arrived at an open place), at least where steering and the flight models end an order beside a solid
/// ([`crate::production::arrival_reach`]), so no craft stops in between. STA64's own rule for places in a dock line:
/// ships of the original slide over stations and reach such a place, here nobody can.
pub(crate) fn stopped_at_station_over(db: &sta_content::ContentDb, units: &crate::world::Entities, u: &crate::world::Entity, place: Vec3, own: EntityId, arrive: Fixed) -> bool {
    let Some(craft) = db.unit(u.def) else { return false };
    let room = three_quarters(craft.radius) + Fixed::from_int(MARGIN);
    // The reach of a craft at rest, however fast this one comes.
    let touch = room + Fixed::ONE + arrive.max(crate::production::arrival_reach(&u.stats, Model::for_content(db), Fixed::ZERO));
    units.iter().filter(|s| s.kind == EntityKind::Station && s.id != own && s.id != u.id).any(|s| {
        db.unit(s.def).filter(|d| d.radius > Fixed::ZERO).is_some_and(|d| {
            let shape = collision_shape(db, s, d);
            let within = |at: Vec3, reach: Fixed| push_from_shape(at, reach, &shape) != (Fixed::ZERO, Fixed::ZERO);
            within(place, room) && within(u.pos, touch)
        })
    })
}

/// Whether craft steer round a unit of definition `d`, and are pushed off it.
fn is_solid(db: &sta_content::ContentDb, kind: EntityKind, d: &sta_content::UnitDef) -> bool {
    match kind {
        _ if EntityKind::never_blocks(db.profile(), d) => false,
        // A planet is solid even when its definition carries a node; only moons and fields that are nodes are not (#1598).
        EntityKind::Resource => d.resource.is_none() || matches!(d.class.0.as_str(), "planet" | "planet_obj"),
        EntityKind::Station => true,
        // The Armada II family reads `avoidMe` for craft only: no prop is made solid by it
        // (read from the executable, static). Armada I's consumer is not traced; Native keeps it.
        EntityKind::Prop => d.avoid_me() && !db.profile().is_armada2(),
        _ => false,
    }
}

/// The body radius of a craft of `d`.
pub(crate) fn body(d: &sta_content::UnitDef) -> Fixed {
    three_quarters(d.radius)
}

/// The room a craft of `d` needs round its goal: [`Sim::steer_around`] moves a goal nearer to a solid away from it.
pub(crate) fn goal_room(d: &sta_content::UnitDef) -> Fixed {
    body(d) + Fixed::from_int(MARGIN)
}

/// The shape craft steer round for a unit of definition `d` at `pos`. `None`: they pass over it.
pub(crate) fn solid_shape(db: &sta_content::ContentDb, d: &sta_content::UnitDef, pos: Vec3, heading: (Fixed, Fixed)) -> Option<Shape> {
    let kind = EntityKind::of_def(d);
    (d.radius > Fixed::ZERO && is_solid(db, kind, d)).then(|| shape_at(db, kind, pos, heading, d))
}

/// The shape collision pushes craft off a solid unit `e` (definition `d`): an Armada II family
/// station's shield outline (module notes), else a station's footprint box where the
/// station-rotation module is on (also for a model without a readable shield), else the body
/// circle, three quarters of the model radius. The planner blocks the same shape
/// ([`Sim::obstacles_with_planner_bounds`]), so the two cannot disagree.
pub(crate) fn collision_shape(db: &sta_content::ContentDb, e: &crate::world::Entity, d: &sta_content::UnitDef) -> Shape {
    shape_at(db, e.kind, e.pos, e.heading, d)
}

fn shape_at(db: &sta_content::ContentDb, kind: EntityKind, pos: Vec3, heading: (Fixed, Fixed), d: &sta_content::UnitDef) -> Shape {
    let radius = three_quarters(d.radius);
    let outline = (kind == EntityKind::Station)
        .then(|| shield_shape(db, d))
        .flatten()
        .and_then(|shield| station_outline(shield, pos, heading));
    if let Some(ellipse) = outline {
        return Shape::Ellipse(ellipse);
    }
    let rotated = db.rules().a2fo_station_rotation()
        .then(|| crate::production::site::oriented_station_bounds(db, d.key, pos, heading))
        .flatten();
    Shape::Solid(rotated.map_or(Solid::Sphere { centre: pos, radius }, |site| footprint_box(site, pos, radius)))
}

/// A station's footprint as a solid box, `radius` deep above and below its position.
fn footprint_box(site: crate::production::site::Bounds, pos: Vec3, radius: Fixed) -> Solid {
    Solid::Box {
        min: Vec3 { x: site.min.0, y: pos.y - radius, z: site.min.1 },
        max: Vec3 { x: site.max.0, y: pos.y + radius, z: site.max.1 },
    }
}

/// A station's shield outline at `pos` facing `heading`: the ellipsoid's semi-axes along the
/// model's x and z, centred on its own centre (the hull box's), which turns with the station.
fn station_outline(shield: sta_content::def::ShieldGeometry, pos: Vec3, heading: (Fixed, Fixed)) -> Option<Ellipse> {
    // A station without a facing keeps the model's axes on the world's.
    let heading = if heading == (Fixed::ZERO, Fixed::ZERO) { crate::production::site::FORWARD } else { heading };
    let axes = Ellipse { centre: pos, radii: (shield.axes.x, shield.axes.z), heading };
    if axes.radii.0 <= Fixed::ZERO || axes.radii.1 <= Fixed::ZERO {
        return None;
    }
    let (dx, dz) = axes.world((shield.centre.x, shield.centre.z))?;
    Some(Ellipse { centre: Vec3 { x: pos.x + dx, y: pos.y, z: pos.z + dz }, ..axes })
}

/// Whether the leg `p` to `t` enters `ellipse` (already grown by the craft's reach). Touching
/// does not count; a leg from inside it does.
fn leg_hits_ellipse(p: Vec3, t: Vec3, ellipse: &Ellipse) -> bool {
    let (Some(a), Some(b)) = (ellipse.unit(p), ellipse.unit(t)) else {
        // An end too far out to scale: the leg is judged by the bounding circle.
        return crate::nav::segment_near(p, t, ellipse.centre, ellipse.bounding_radius());
    };
    if crate::spatial::inside_unit(a) || crate::spatial::inside_unit(b) {
        return true;
    }
    let wide = |(x, z): (i64, i64)| (i128::from(x), i128::from(z));
    !crate::boundary::contact::leg_clear_of_circle(wide(a), wide(b), (0, 0), i128::from(Fixed::ONE.to_bits())).unwrap_or(false)
}

/// [`detours`] round an ellipse (already grown by the craft's radius and the margin): the
/// tangent points found where the ellipse is the unit circle, mapped back (an affine map keeps
/// tangents tangent). `None` where the craft's point does not scale.
fn ellipse_detours(p: Vec3, dir: (Fixed, Fixed), ring: &Ellipse, y: Fixed, far: Fixed, aim: Aim) -> Option<[Vec3; 2]> {
    let (ux, uz) = ring.unit(p)?;
    let (lx, lz) = ring.local(dir)?;
    let (dx, dz) = (lx / ring.radii.0, lz / ring.radii.1);
    let length = (dx * dx + dz * dz).sqrt();
    if length == Fixed::ZERO {
        return None;
    }
    // Kept beyond `far` in the world wherever the scale is least.
    let near = far / ring.radii.0.min(ring.radii.1);
    let here = Vec3 { x: Fixed::from_bits(ux), y, z: Fixed::from_bits(uz) };
    let [a, b] = detours(here, (dx / length, dz / length), Vec3::ZERO, Fixed::ONE, y, near, aim);
    Some([ring.from_unit((a.x.to_bits(), a.z.to_bits()), y)?, ring.from_unit((b.x.to_bits(), b.z.to_bits()), y)?])
}

/// Aim points round a box for a leg `p` to `t`: the corner of the box grown
/// by `grow` that gives the shorter way round on the side opposite the box
/// centre first (the circle rule's side), then the best corner on the other
/// side. Corners within `far` of the craft rank last, since a craft at rest
/// counts them as reached.
fn box_detours(p: Vec3, t: Vec3, dir: (Fixed, Fixed), min: Vec3, max: Vec3, grow: Fixed, far: Fixed) -> [Vec3; 2] {
    let (lo_x, hi_x, lo_z, hi_z) = (min.x - grow, max.x + grow, min.z - grow, max.z + grow);
    let two = Fixed::from_int(2);
    let side_of = |x: Fixed, z: Fixed| dir.0 * (z - p.z) - dir.1 * (x - p.x);
    let side = side_of((min.x + max.x) / two, (min.z + max.z) / two);
    let corners = [(lo_x, lo_z), (lo_x, hi_z), (hi_x, lo_z), (hi_x, hi_z)];
    // Manhattan length: exact enough to rank corners, no squares to overflow.
    let way = |ax: Fixed, az: Fixed, bx: Fixed, bz: Fixed| (ax - bx).abs() + (az - bz).abs();
    // Best corner on the given side of the leg.
    let best = |positive: bool| {
        corners
            .iter()
            .filter(|&&(x, z)| {
                let k = side_of(x, z);
                if positive { k >= Fixed::ZERO } else { k <= Fixed::ZERO }
            })
            .map(|&(x, z)| {
                let reached = (x - p.x).abs() < far && (z - p.z).abs() < far;
                ((reached, way(p.x, p.z, x, z) + way(x, z, t.x, t.z)), Vec3 { x, y: t.y, z })
            })
            .min_by_key(|(key, _)| *key)
            .map(|(_, v)| v)
    };
    // As the circle rule: with the centre left of the leg, pass on its right.
    let (first, second) = if side > Fixed::ZERO { (best(false), best(true)) } else { (best(true), best(false)) };
    let fallback = Vec3 { x: corners[0].0, y: t.y, z: corners[0].1 };
    let a = first.or(second).unwrap_or(fallback);
    [a, second.or(first).unwrap_or(fallback)]
}

/// Which points of a round solid [`detours`] gives.
#[derive(Clone, Copy, PartialEq)]
enum Aim {
    /// The tangent points advanced round the solid, so that a craft never reaches them.
    Beyond,
    /// The tangent points themselves, for a craft outside the ring.
    Tangent,
}

/// The tangent points round the circle (`c`, `ring`) from `p` heading `dir`,
/// under [`Aim::Beyond`] each advanced round the circle by a fixed angle so it is never reached.
/// The old preferred side comes first; confinement alone may select the other.
fn detours(p: Vec3, dir: (Fixed, Fixed), c: Vec3, ring: Fixed, y: Fixed, far: Fixed, aim: Aim) -> [Vec3; 2] {
    let (vx, vz) = (p.x - c.x, p.z - c.z);
    let d = (vx * vx + vz * vz).sqrt();
    let (nx, nz) = if d == Fixed::ZERO {
        (-dir.1, dir.0)
    } else {
        (vx / d, vz / d)
    };
    // Cosine and sine of the tangent angle at the centre (zero when inside).
    let (ca, sa) = if d > ring {
        let k = ring / d;
        (k, (Fixed::ONE - k * k).sqrt())
    } else {
        (Fixed::ONE, Fixed::ZERO)
    };
    // Plus a fixed look-ahead of 0.3 rad; further when the point would lie
    // within `far` of the craft (the smooth model's arrival radius), which a
    // craft at rest would count as reached: it would halt on it every tick.
    let mut look = Fixed::from_f64(0.3);
    let (mut cl, mut sl) = (Fixed::from_f64(0.955336), Fixed::from_f64(0.29552));
    let mut cos = ca * cl - sa * sl;
    let mut sin = sa * cl + ca * sl;
    let step = Fixed::from_f64(0.15);
    for _ in 0..8 {
        let dxp = c.x + (nx * cos - nz * sin) * ring - p.x;
        let dzp = c.z + (nx * sin + nz * cos) * ring - p.z;
        let dxq = c.x + (nx * cos + nz * sin) * ring - p.x;
        let dzq = c.z + (-nx * sin + nz * cos) * ring - p.z;
        let near = |dx: Fixed, dz: Fixed| dx.abs() < far && dz.abs() < far && (dx * dx + dz * dz).sqrt() < far;
        if !(near(dxp, dzp) || near(dxq, dzq)) {
            break;
        }
        look = look + step;
        (cl, sl) = crate::kinematics::rotate_by((Fixed::ONE, Fixed::ZERO), look);
        cos = ca * cl - sa * sl;
        sin = sa * cl + ca * sl;
    }
    // Inside the steering margin the look-ahead chord can point back
    // into the hull. At contact every such step is clipped to zero. Keep
    // the sideways lead but aim along the tangent to the outer ring.
    if d <= ring && cos * ring < d {
        cos = Fixed::ONE;
    }
    if aim == Aim::Tangent && d > ring {
        (cos, sin) = (ca, sa);
    }
    let cand = |sgn: Fixed| (nx * cos - sgn * nz * sin, sgn * nx * sin + nz * cos);
    let side = dir.0 * (c.z - p.z) - dir.1 * (c.x - p.x);
    let pick = |(rx, rz): (Fixed, Fixed)| dir.0 * rz - dir.1 * rx;
    let (a, b) = (cand(Fixed::ONE), cand(-Fixed::ONE));
    // Aim at the candidate on the far side of the leg from the centre.
    let (first, second) = if side > Fixed::ZERO {
        if pick(a) < pick(b) { (a, b) } else { (b, a) }
    } else if pick(a) > pick(b) {
        (a, b)
    } else {
        (b, a)
    };
    [first, second].map(|(rx, rz)| Vec3 { x: c.x + rx * ring, y, z: c.z + rz * ring })
}

pub(crate) mod clear_goal;
pub(crate) mod goal;
pub(crate) mod moving;
pub(crate) mod over_stations;
#[cfg(test)]
mod goal_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "avoid/a2_separation_tests.rs"]
mod a2_separation_tests;
