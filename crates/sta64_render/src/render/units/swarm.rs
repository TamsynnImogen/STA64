//! A2FO ambient traffic. All positions are relative to the host, all
//! geometry belongs to its visibility tree, and no member has a sim ID.
//! Movement consumes only a local visual seed and the match clock.
use super::*;

mod motion;
use motion::{Bounds, Motion};

struct Route {
    model: String,
    count: usize,
    scale: f32,
    radius: [f32; 2],
    speed: [f32; 2],
    turn: f32,
    clearance: Option<f32>,
    separation: f32,
    chance: f32,
    dwell: f32,
    offset: f32,
    returns: bool,
    capacity: [usize; 2],
}

impl Route {
    fn read(odf: &sta_odf::Odf, key: &str, remaining: usize) -> Option<Self> {
        let name = odf.str(key)?.trim();
        if name.is_empty() || remaining == 0 { return None; }
        let number = |suffix: &str, default: f32| {
            odf.f32(&format!("{key}{suffix}")).filter(|v| v.is_finite()).unwrap_or(default).clamp(0.0, 100_000.0)
        };
        let flag = |suffix: &str| odf.bool(&format!("{key}{suffix}")).unwrap_or(true);
        let range = |a: f32, b: f32| [a, b.max(a)];
        let count = |suffix: &str| {
            odf.i64(&format!("{key}{suffix}")).filter(|&n| n >= 0).unwrap_or(1).min(256) as usize
        };
        let members = count("Count").min(remaining);
        if members == 0 { return None; }
        Some(Self {
            model: name.to_ascii_lowercase(),
            count: members,
            scale: number("Scale", 1.0).clamp(0.001, 100.0),
            radius: range(number("MinRadius", 0.0), number("MaxRadius", number("Radius", 50.0))),
            speed: range(number("MinSpeed", 6.0), number("MaxSpeed", 10.0)),
            turn: number("TurnRate", 2.0).clamp(0.01, 1000.0),
            clearance: flag("AvoidHost").then(|| number("HostClearance", 0.5)),
            separation: number("Separation", 1.0),
            chance: number("InteractionChance", 0.35).min(1.0),
            dwell: number("InteractionTime", 3.0).min(3600.0),
            offset: number("InteractionRadius", 2.0),
            returns: flag("ReturnToHardpoint"),
            capacity: [count("HardpointCapacity"), count("InteractionCapacity")],
        })
    }
}

#[derive(Clone, Copy)]
struct Seed(u32);
impl Seed {
    fn draw(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16_777_216.0
    }
    fn range(&mut self, [lo, hi]: [f32; 2]) -> f32 { lo + (hi - lo) * self.draw() }
    /// Uniform in volume, including when the inner radius is nonzero.
    fn shell(&mut self, near: f32, far: f32) -> Vec3 {
        let radius = self.range([near.powi(3), far.powi(3)]).cbrt();
        self.direction() * radius.clamp(near, far)
    }

    fn roam(&mut self, bounds: Bounds, route: &Route) -> Vec3 {
        bounds.centre + self.shell(bounds.exclusion + route.radius[0], bounds.outer)
    }

    fn direction(&mut self) -> Vec3 {
        let y = self.draw() * 2.0 - 1.0;
        let r = (1.0 - y * y).sqrt();
        let (sin, cos) = (self.draw() * std::f32::consts::TAU).sin_cos();
        Vec3::new(r * cos, y, r * sin)
    }
}

struct Point {
    entity: Entity,
    local: Option<Vec3>,
    reserved: usize,
}

const LAUNCH: usize = 0;
const INTERACTION: usize = 1;

#[derive(Clone, Copy)]
struct Visit {
    kind: usize,
    slot: usize,
    offset: Vec3,
}

#[derive(Clone, Copy)]
enum Leg {
    Roam(Vec3),
    Approach(Visit),
    Dwell { visit: Visit, previous: Vec3, remaining: f32 },
}

impl Leg {
    fn target(self) -> Option<Vec3> {
        match self {
            Self::Roam(target) => Some(target),
            _ => None,
        }
    }
}

struct Member {
    entity: Entity,
    motion: Motion,
    speed: f32,
    leg: Leg,
}

#[derive(Component)]
pub(super) struct Traffic {
    host: Entity,
    route: Route,
    seed: Seed,
    last: Option<f64>,
    bounds: Bounds,
    spacing: f32,
    points: [Vec<Point>; 2],
    members: Vec<Member>,
}

fn reserve(points: &mut [Point], capacity: usize, start: usize) -> Option<usize> {
    for i in 0..points.len() {
        let index = (start + i) % points.len();
        if points[index].local.is_some() && (capacity == 0 || points[index].reserved < capacity) {
            points[index].reserved += 1;
            return Some(index);
        }
    }
    None
}

fn spawn_group(commands: &mut Commands, host: Entity, partial: bool) -> Entity {
    let mut group = commands.spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(host)));
    if partial {
        group.insert((
            crate::render::construction::ConstructionDecor { owner: host },
            Visibility::Hidden,
        ));
    }
    group.id()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn attach(
    ctx: &mut SpawnCtx, models: &mut UnitModels, vfs: &sta_vfs::Vfs, odf: &sta_odf::Odf, profile: sta_content::Profile,
    host_model: &Model, stats: &model_scene::SpawnStats, host: Entity, id: EntityId, partial: bool,
) {
    let mut remaining = 1024;
    let host_scale = ctx.scale;
    // Never recurse through a member's ODF. The reference names a model,
    // not another production unit or independent visibility source.
    // Prefix lookups can find a count without a model. Enumerate exact
    // numbered keys once in a mask and visit only the declared indices.
    let mut indices = 0u64;
    for name in odf.keys() {
        if let Some((prefix, digits)) = name.split_at_checked(5)
            && prefix.eq_ignore_ascii_case("swarm")
            && let Ok(i @ 0..64) = digits.parse::<u32>()
        {
            indices |= 1 << i;
        }
    }
    while indices != 0 {
        let index = indices.trailing_zeros();
        indices &= indices - 1;
        let key = format!("swarm{index}");
        let Some(route) = Route::read(odf, &key, remaining) else { continue };
        let Some((path, model)) = models.for_deployment(vfs, &route.model) else { continue };
        let points = ["Hardpoint", "Interaction"].map(|suffix| {
            odf.list(&format!("{key}{suffix}")).into_iter().filter_map(|name| {
                let i = crate::render::named_node::index(profile, &host_model.nodes, name.trim_matches('"'))?;
                let entity = stats.nodes.get(i).copied().flatten()?;
                let local = model_scene::to_bevy(&host_model.model_transform(i)).translation * host_scale;
                Some(Point { entity, local: Some(local), reserved: 0 })
            }).collect::<Vec<_>>()
        });
        let mut seed = Seed(id.0.wrapping_mul(2654435761) ^ index);
        let group = spawn_group(ctx.commands, host, partial);
        ctx.model_key = path;
        ctx.damage = model_scene::DamageNodes::LeftOut;
        ctx.scale = route.scale;
        let mut members = Vec::with_capacity(route.count);
        let mut size = 0.0;
        for _ in 0..route.count {
            let entity = ctx.commands.spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(group))).id();
            size = model_scene::spawn(ctx, &model, entity).radius;
            let bounds = Bounds::new(stats.centre, stats.radius, size, route.clearance, route.radius[1]);
            let launch = &points[LAUNCH];
            let start = launch.get((seed.draw() * launch.len() as f32) as usize).and_then(|p| p.local).unwrap_or(Vec3::ZERO);
            let target = seed.roam(bounds, &route);
            let radial = (target - bounds.centre).try_normalize().unwrap_or(Vec3::Z);
            let position = bounds.outside(start, radial);
            let direction = (target - position).try_normalize().unwrap_or(radial);
            let mut pose = Transform::from_translation(position);
            pose.look_to(direction, Vec3::Y);
            ctx.commands.entity(entity).insert(pose);
            members.push(Member {
                entity, motion: Motion { position, direction }, speed: seed.range(route.speed), leg: Leg::Roam(target),
            });
        }
        remaining -= members.len();
        ctx.commands.entity(group).insert(Traffic {
            host, seed, last: None, members, points,
            bounds: Bounds::new(stats.centre, stats.radius, size, route.clearance, route.radius[1]),
            spacing: 2.0 * size + route.separation, route,
        });
        if remaining == 0 { break; }
    }
}

impl Traffic {
    fn choose(&mut self, kind: usize) -> Option<Leg> {
        let points = &mut self.points[kind];
        let first = (self.seed.draw() * points.len() as f32) as usize;
        let slot = reserve(points, self.route.capacity[kind], first)?;
        let offset = if kind == INTERACTION { self.seed.shell(0.0, self.route.offset) } else { Vec3::ZERO };
        Some(Leg::Approach(Visit { kind, slot, offset }))
    }

    fn after_roaming(&mut self) -> Leg {
        if !self.points[INTERACTION].is_empty()
            && self.seed.draw() < self.route.chance
            && let Some(leg) = self.choose(INTERACTION)
        {
            return leg;
        }
        if self.route.returns && self.seed.draw() < 0.12
            && let Some(leg) = self.choose(LAUNCH)
        {
            return leg;
        }
        Leg::Roam(self.seed.roam(self.bounds, &self.route))
    }

    fn leave(&mut self, i: usize, visit: Visit) {
        self.points[visit.kind][visit.slot].reserved -= 1;
        // A completed visit always has a roaming leg before the next reservation.
        self.members[i].leg = Leg::Roam(self.seed.roam(self.bounds, &self.route));
        self.members[i].speed = self.seed.range(self.route.speed);
    }

    fn target(&self, visit: Visit) -> Option<Vec3> {
        let point = self.points[visit.kind][visit.slot].local?;
        Some(self.bounds.outside(point + visit.offset, point - self.bounds.centre))
    }

    fn advance_member(&mut self, i: usize, dt: f32) {
        let m = &self.members[i];
        let (target, tolerance, berth) = match m.leg {
            Leg::Roam(target) => (target, 0.75, None),
            Leg::Approach(visit) => {
                let Some(target) = self.target(visit) else {
                    return self.leave(i, visit);
                };
                let tolerance = if visit.kind == INTERACTION { (self.route.offset * 0.25).max(0.25) } else { 0.75 };
                (target, tolerance, Some(visit))
            }
            Leg::Dwell { visit, previous, remaining } => {
                let Some(target) = self.target(visit) else {
                    return self.leave(i, visit);
                };
                // Carry the whole separated formation along with the animated
                // point. Snapping to its position again loses the spacing.
                self.members[i].motion.position += target - previous;
                if remaining <= dt {
                    self.leave(i, visit);
                } else {
                    self.members[i].leg = Leg::Dwell { visit, previous: target, remaining: remaining - dt };
                }
                return;
            }
        };
        let member = &mut self.members[i];
        if !member.motion.fly(target, member.speed, self.route.turn, dt, tolerance, self.bounds) {
            return;
        }
        if let Some(visit) = berth {
            let remaining = if visit.kind == INTERACTION { self.route.dwell } else { self.seed.range([0.25, 1.25]) };
            if remaining > 0.0 {
                member.leg = Leg::Dwell { visit, previous: target, remaining };
            } else {
                self.leave(i, visit);
            }
        } else {
            let next = self.after_roaming();
            self.members[i].leg = next;
            self.members[i].speed = self.seed.range(self.route.speed);
        }
    }

    fn step(&mut self, dt: f32) {
        let count = self.members.len();
        for i in 0..count {
            self.advance_member(i, dt);
        }
        // Process each unordered pair once per pass, in member order.
        // Only members of the same definition share spacing.
        for _ in 0..motion::passes(count) {
            for i in 0..count.saturating_sub(1) {
                let (before, after) = self.members.split_at_mut(i + 1);
                for (j, right) in after.iter_mut().enumerate() {
                    before[i].motion.separate(&mut right.motion, self.spacing, || {
                        Seed(((i as u32) << 16) | (i + 1 + j) as u32).direction()
                    });
                }
            }
        }
        for member in &mut self.members {
            member.motion.constrain(self.bounds, member.leg.target());
        }
    }
}

/// The last propagated poses of host and hardpoint refer to the same
/// instant. Their relative transform cancels translation and rotation.
pub(super) fn advance(
    clock: Res<AnimClock>, link: Option<Res<SimLink>>, mut groups: Query<&mut Traffic>,
    world: Query<&GlobalTransform>, mut transforms: Query<&mut Transform>,
) {
    let now = crate::render::spin::game_now(&clock, link.as_deref());
    for mut group in &mut groups {
        let Some(last) = group.last.replace(now) else { continue };
        let mut dt = (now - last).clamp(0.0, 0.25) as f32;
        if dt == 0.0 { continue; }
        let Ok(host) = world.get(group.host) else { continue };
        let inverse = host.affine().inverse();
        if !inverse.is_finite() { continue; }
        for point in group.points.iter_mut().flatten() {
            point.local = world.get(point.entity).ok()
                .map(|node| inverse.transform_point3(node.translation()))
                .filter(|p| p.is_finite());
        }
        while dt > 0.0 {
            let step = dt.min(1.0 / 30.0);
            group.step(step);
            dt -= step;
        }
        // Publish each pose once, after all substeps and spacing corrections.
        for member in &group.members {
            if let Ok(mut t) = transforms.get_mut(member.entity) {
                t.translation = member.motion.position;
                t.look_to(member.motion.direction, Vec3::Y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_inherited_routes_obey_member_and_host_budgets() {
        let odf = sta_odf::resolve("ship.odf", &mut |file| Some(if file == "ship.odf" {
            "#include \"base.odf\"\nswarm63Count = 400\nswarm63MinSpeed = 20\nswarm63Scale = -1".into()
        } else {
            "swarm63 = \"shuttle.sod\"\nswarm3 = \"tug\"\nswarm3Count = 0".into()
        })).unwrap();
        assert!(Route::read(&odf, "swarm3", 100).is_none());
        let route = Route::read(&odf, "swarm63", 1024).unwrap();
        assert_eq!(route.count, 256);
        assert_eq!(route.scale, 0.001);
        assert_eq!(route.speed, [20.0, 20.0]);
        assert_eq!(Route::read(&odf, "swarm63", 8).unwrap().count, 8);
        assert!(Route::read(&odf, "swarm63", 0).is_none());
    }

    #[test]
    fn parse_capacities_and_visit_limits_independently() {
        let odf = sta_odf::resolve("test.odf", &mut |_| Some(
            "swarm7 = ferry\nswarm7InteractionTime = 5000\nswarm7InteractionChance = 2\n\
             swarm7HardpointCapacity = -1\nswarm7InteractionCapacity = 350\n\
             swarm7MinRadius = 100\nswarm7Radius = 50\nswarm7MaxRadius = 120\n\
             swarm8 = tug\nswarm8Count = -7\nswarm8InteractionCapacity = 0\nswarm8HardpointCapacity = 0".into()
        )).unwrap();
        let first = Route::read(&odf, "swarm7", 1024).unwrap();
        assert_eq!(first.capacity, [1, 256]);
        assert_eq!(first.dwell, 3600.0);
        assert_eq!(first.chance, 1.0);
        assert_eq!(first.radius, [100.0, 120.0]);
        let next = Route::read(&odf, "swarm8", 64).unwrap();
        assert_eq!(next.capacity, [0, 0]);
        assert_eq!(next.count, 1);
    }

    #[test]
    fn fast_legs_do_not_pass_through_the_host_and_avoidance_can_be_disabled() {
        let start = Vec3::X * 10.0;
        let host = Bounds::new(Vec3::ZERO, 4.0, 0.5, Some(0.5), 40.0);
        let free = Bounds::new(Vec3::Y, 4.0, 0.5, None, 40.0);
        let mut crossing = Motion { position: start, direction: -Vec3::X };
        let mut direct = crossing;
        assert!(!crossing.fly(-start, 100.0, 4.0, 0.25, 0.75, host));
        assert!(crossing.position.distance(Vec3::X * 5.0) < 1e-5);
        assert!(direct.fly(-start, 100.0, 4.0, 0.25, 0.75, free));
        assert_eq!(direct.position, -start);
        assert_eq!(free.centre, Vec3::ZERO);
        assert_eq!(host.outside(Vec3::ZERO, Vec3::Y), Vec3::Y * 5.0);
        assert_eq!(host.outside(start, Vec3::Y), start);
    }

    #[test]
    fn traffic_moves_in_host_space_pauses_and_dies_with_the_host() {
        use crate::clock::ClockMode;
        let mut app = App::new();
        app.add_plugins(TransformPlugin)
            .insert_resource(AnimClock::new(ClockMode::Bench { step: 0.05 }, 3))
            .add_systems(Update, advance);
        let odf = sta_odf::resolve("test.odf", &mut |_| Some("swarm0 = drone".into())).unwrap();
        let host = app.world_mut().spawn(Transform::IDENTITY).id();
        let group = app.world_mut().spawn((Transform::IDENTITY, ChildOf(host))).id();
        let entity = app.world_mut().spawn((Transform::IDENTITY, ChildOf(group))).id();
        app.world_mut().entity_mut(group).insert(Traffic {
            host, route: Route::read(&odf, "swarm0", 1).unwrap(), seed: Seed(7),
            last: None, bounds: Bounds::new(Vec3::ZERO, 0.0, 0.0, None, 50.0), spacing: 1.0, points: Default::default(),
            members: vec![Member {
                entity, motion: Motion { position: Vec3::ZERO, direction: Vec3::X }, speed: 10.0, leg: Leg::Roam(Vec3::X * 50.0),
            }],
        });
        app.update();
        app.world_mut().resource_mut::<AnimClock>().ticked();
        app.update();
        let local = app.world().get::<Transform>(entity).unwrap().translation;
        assert!(local.x > 0.0);
        let parent = Transform::from_xyz(6.0, 0.0, 2.0).with_rotation(Quat::from_rotation_y(1.5));
        app.world_mut().entity_mut(host).insert(parent);
        app.update();
        let moved = app.world().get::<GlobalTransform>(entity).unwrap().translation();
        assert!(moved.distance(parent.transform_point(local)) < 1e-4);
        assert_eq!(app.world().get::<Transform>(entity).unwrap().translation, local);
        app.world_mut().despawn(host);
        assert!(app.world().get_entity(entity).is_err());
    }

    #[test]
    fn reservations_wrap_and_zero_capacity_is_unlimited() {
        let mut points = [0, 1].map(|_| Point { entity: Entity::PLACEHOLDER, local: Some(Vec3::ZERO), reserved: 0 });
        assert_eq!(reserve(&mut points, 1, 1), Some(1));
        assert_eq!(reserve(&mut points, 1, 1), Some(0));
        assert_eq!(reserve(&mut points, 1, 0), None);
        assert_eq!(reserve(&mut points, 0, 0), Some(0));
    }
}

#[cfg(test)]
mod visits;
