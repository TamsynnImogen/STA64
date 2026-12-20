//! A2FO ambient traffic. All positions are relative to the host, all
//! geometry belongs to its visibility tree, and no member has a sim ID.
//! Movement consumes only a local visual seed and the match clock.
use super::*;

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
        let count = odf.i64(&format!("{key}Count")).unwrap_or(1);
        let count = if count < 0 { 1 } else { count.min(256) as usize }.min(remaining);
        if count == 0 { return None; }
        Some(Self {
            model: name.to_ascii_lowercase(),
            count,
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
            capacity: [number("HardpointCapacity", 1.0) as usize, number("InteractionCapacity", 1.0) as usize],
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
    fn direction(&mut self) -> Vec3 {
        let y = self.draw() * 2.0 - 1.0;
        let r = (1.0 - y * y).sqrt();
        let (sin, cos) = (self.draw() * std::f32::consts::TAU).sin_cos();
        Vec3::new(r * cos, y, r * sin)
    }
}

struct Point {
    entity: Entity,
    local: Vec3,
    reserved: usize,
}

struct Member {
    entity: Entity,
    velocity: Vec3,
    destination: Vec3,
    berth: Option<(usize, usize)>,
    wait: f32,
}

#[derive(Component)]
pub(super) struct Traffic {
    host: Entity,
    route: Route,
    seed: Seed,
    last: Option<f64>,
    exclusion: f32,
    spacing: f32,
    points: [Vec<Point>; 2],
    members: Vec<Member>,
}

fn reserve(points: &mut [Point], capacity: usize, start: usize) -> Option<usize> {
    for i in 0..points.len() {
        let index = (start + i) % points.len();
        if capacity == 0 || points[index].reserved < capacity {
            points[index].reserved += 1;
            return Some(index);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub(super) fn attach(
    ctx: &mut SpawnCtx, models: &mut UnitModels, vfs: &sta_vfs::Vfs, odf: &sta_odf::Odf,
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
                let i = host_model.nodes.iter().position(|n| n.name.eq_ignore_ascii_case(name.trim_matches('"')))?;
                let entity = stats.nodes.get(i).copied().flatten()?;
                let local = model_scene::to_bevy(&host_model.model_transform(i)).translation * host_scale;
                Some(Point { entity, local, reserved: 0 })
            }).collect::<Vec<_>>()
        });
        let mut seed = Seed(id.0.wrapping_mul(2654435761) ^ index);
        let group = ctx.commands.spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(host))).id();
        if partial {
            ctx.commands.entity(group).insert(crate::render::construction::ConstructionDecor { owner: host });
        }
        ctx.model_key = path;
        ctx.damaged = false;
        ctx.scale = route.scale;
        let mut members = Vec::with_capacity(route.count);
        let mut size = 0.0;
        for i in 0..route.count {
            let direction = seed.direction();
            let start = points[0].get(i % points[0].len().max(1)).map_or(Vec3::ZERO, |p| p.local);
            let entity = ctx.commands.spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(group))).id();
            let bounds = model_scene::spawn(ctx, &model, entity);
            size = bounds.radius;
            let exclusion = route.clearance.map_or(0.0, |gap| stats.radius + size + gap);
            let start = outside(start, direction, exclusion);
            let mut pose = Transform::from_translation(start);
            pose.look_to(direction, Vec3::Y);
            ctx.commands.entity(entity).insert(pose);
            members.push(Member {
                entity, velocity: direction * seed.range(route.speed),
                destination: direction * (exclusion + seed.range(route.radius)),
                berth: None, wait: 0.0,
            });
        }
        remaining -= members.len();
        ctx.commands.entity(group).insert(Traffic {
            host, seed, last: None, members, points,
            exclusion: route.clearance.map_or(0.0, |gap| stats.radius + size + gap),
            spacing: 2.0 * size + route.separation, route,
        });
        if remaining == 0 { break; }
    }
}

/// Project authored points inside the hull onto the exclusion surface.
fn outside(value: Vec3, fallback: Vec3, radius: f32) -> Vec3 {
    if value.length_squared() >= radius * radius { return value; }
    value.try_normalize().unwrap_or(fallback) * radius
}

/// Check the closest point of the whole step, including fast crossings
/// where both endpoints are outside the sphere.
fn crosses(start: Vec3, delta: Vec3, radius: f32) -> bool {
    if radius == 0.0 || delta.length_squared() == 0.0 { return false; }
    let t = (-start.dot(delta) / delta.length_squared()).clamp(0.0, 1.0);
    (start + delta * t).length_squared() < radius * radius
}

impl Traffic {
    fn next_leg(&mut self, i: usize) {
        let m = &mut self.members[i];
        if let Some((kind, slot)) = m.berth.take() {
            self.points[kind][slot].reserved -= 1;
        } else {
            let kind = if self.seed.draw() < self.route.chance { Some(1) }
                else if self.route.returns && self.seed.draw() < 0.2 { Some(0) }
                else { None };
            if let Some(kind) = kind {
                let points = &mut self.points[kind];
                let first = (self.seed.draw() * points.len() as f32) as usize;
                if let Some(slot) = reserve(points, self.route.capacity[kind], first) {
                    m.berth = Some((kind, slot));
                    m.destination = self.seed.direction() * if kind == 1 { self.route.offset } else { 0.0 };
                    m.wait = if kind == 1 { self.route.dwell } else { 0.0 };
                    return;
                }
            }
        }
        m.destination = self.seed.direction() * (self.exclusion + self.seed.range(self.route.radius));
    }

    fn step(&mut self, dt: f32, transforms: &mut Query<&mut Transform>) {
        for i in 0..self.members.len() {
            let member = &self.members[i];
            let Ok(current) = transforms.get(member.entity) else { continue };
            let pos = current.translation;
            let target = member.destination + member.berth.map_or(Vec3::ZERO, |(kind, index)| self.points[kind][index].local);
            let target = outside(target, pos.normalize_or_zero(), self.exclusion);
            let delta = target - pos;
            let speed = member.velocity.length();
            if delta.length() <= (speed * dt).max(0.01) && (delta.length() < 0.01 || !crosses(pos, delta, self.exclusion)) {
                if let Ok(mut t) = transforms.get_mut(member.entity) { t.translation = target; }
                self.members[i].wait -= dt;
                if self.members[i].wait <= 0.0 { self.next_leg(i); }
                continue;
            }
            let mut direction = delta.normalize_or_zero();
            // Only nearby neighbours steer one another. Bound the cost per
            // member even for pathological definitions at the host limit.
            let count = self.members.len();
            for j in 1..=count.saturating_sub(1).min(12) {
                if let Ok(other) = transforms.get(self.members[(i + j) % count].entity) {
                    let away = pos - other.translation;
                    if away.length_squared() < self.spacing * self.spacing {
                        direction += away.normalize_or_zero() * 0.65;
                    }
                }
            }
            let velocity = member.velocity.lerp(direction.normalize_or_zero() * speed, (dt * self.route.turn).min(1.0));
            let mut velocity = velocity.try_normalize().unwrap_or_else(|| delta.normalize_or_zero()) * speed;
            let mut next = pos + velocity * dt;
            if crosses(pos, next - pos, self.exclusion) {
                let normal = pos.try_normalize().unwrap_or(Vec3::Y);
                let tangent = velocity - normal * velocity.dot(normal);
                let slide = tangent.try_normalize().unwrap_or_else(|| normal.any_orthonormal_vector());
                velocity = slide * speed;
                next = (pos + velocity * dt).normalize_or_zero() * self.exclusion;
            }
            if let Ok(mut t) = transforms.get_mut(member.entity) {
                t.translation = next;
                if speed > 0.0 { t.look_to(velocity, Vec3::Y); }
            }
            self.members[i].velocity = velocity;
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
            if let Ok(node) = world.get(point.entity) {
                point.local = inverse.transform_point3(node.translation());
            }
        }
        while dt > 0.0 {
            let step = dt.min(1.0 / 30.0);
            group.step(step, &mut transforms);
            dt -= step;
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
    fn fast_legs_do_not_pass_through_the_host_and_avoidance_can_be_disabled() {
        let start = Vec3::X * 10.0;
        assert!(crosses(start, -2.0 * start, 5.0));
        assert!(!crosses(start, -2.0 * start, 0.0));
        assert!(!crosses(start, Vec3::Y, 5.0));
        assert_eq!(outside(Vec3::ZERO, Vec3::Y, 4.0), Vec3::Y * 4.0);
        assert_eq!(outside(start, Vec3::Y, 4.0), start);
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
            last: None, exclusion: 0.0, spacing: 1.0, points: Default::default(),
            members: vec![Member {
                entity, velocity: Vec3::X * 10.0, destination: Vec3::X * 50.0, berth: None, wait: 0.0,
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
        let mut points = [0, 1].map(|_| Point { entity: Entity::PLACEHOLDER, local: Vec3::ZERO, reserved: 0 });
        assert_eq!(reserve(&mut points, 1, 1), Some(1));
        assert_eq!(reserve(&mut points, 1, 1), Some(0));
        assert_eq!(reserve(&mut points, 1, 0), None);
        assert_eq!(reserve(&mut points, 0, 0), Some(0));
    }
}
