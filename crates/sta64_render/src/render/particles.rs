//! SOD particle emitters (type-12 nodes naming an `@emitter` of the sprite tables).
//!
//! Rules follow Armada II Refit's reading of the engine
//! (`render3d/src/mods/particles/`, MIT; `spec-particles.md` there):
//!
//! - **Spray**: at most one particle per rendered frame; a timer counts down by the
//!   frame time and fires when it drops below zero (the engine runs an emitter with
//!   the time since the last rendered frame; Armada I has no detail-level rate
//!   factor; read from the executable, static). The particle flies along the node's
//!   +Z, tilted by a random pitch and yaw within the spread, at `velocity` units per
//!   second for `lifespan` seconds.
//! - **Cloud**: the owner's list is kept filled to `particle_count`. Particles start
//!   in a cube of half-width `velocity * cloud_radius` around the node with a random
//!   age, drift randomly, and die when old or when they leave `cloud_radius`.
//! - **Beam**: dead in stock, so never made.
//! - Drawing: a camera-facing quad of half size `size + expansion_rate * age`. The
//!   sprite node's colour animation plays on the particle's age; its draw flag is
//!   ignored. The colour is multiplied by 1 + the owner's emitters shown. It blends as its sprite does on a model
//!   (one blend table for both).
//!
//! Time comes from [`AnimClock`]: frames are cut into fixed
//! [`AnimClock::SUBSTEP`]s, and each emitter draws from its own sequence seeded
//! from the clock's seed and its owner's sim id, so a bench run repeats exactly.
//! Particles are a visual effect. They live outside the deterministic simulation.

use crate::clock::AnimClock;
use crate::render::sprites::SpriteTables;
use crate::render::sprites::facing::{self, FacingMaterial};
use crate::sim_link::SimEntity;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::Indices;
use bevy::prelude::*;
use bevy::render::render_resource::PrimitiveTopology;
use sta_assets::a2fmt::spr::{EmitterType, SpriteTable};
use sta_assets::spr_anim::{self, SpriteBlend, Value};
use std::collections::HashMap;
use std::sync::Arc;

/// The engine's `RandomSequence`, our own instance.
struct Rng(u32);

impl Rng {
    fn draw(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(2273).wrapping_add(31) % 429_397_397;
        self.0 % 100_001
    }
    /// -1..1
    fn signed(&mut self) -> f32 {
        (self.draw() as f32 - 50000.0) * 2e-5
    }
    /// 0..m
    fn up_to(&mut self, m: f32) -> f32 {
        self.draw() as f32 * m * 1e-5
    }
}

/// An `@emitter` resolved with its sprite node's look.
#[derive(Clone)]
pub struct Template {
    kind: EmitterType,
    speed: f32,
    growth: f32,
    life: f32,
    period: f32,
    spread: f32,
    count: i32,
    radius: f32,
    texture: String,
    uv: [f32; 4],
    blend: SpriteBlend,
    size: [f32; 2],
    colour: [f32; 3],
    anim: Option<String>,
    sprite_anims: Vec<String>,
}

impl Template {
    pub fn new(table: &SpriteTable, emitter: &str) -> Option<Template> {
        let e = table.emitter(emitter)?;
        if e.emitter_type == EmitterType::Beam {
            return None;
        }
        // No sprite node, no emitter (the engine warns and creates none).
        let nd = table.sprite_node(e.sprite.as_deref()?)?;
        let s = table.sprite(&nd.sprite)?;
        // A table that sets no reference size has the engines' one, for particles as for everything else.
        let rw = s.reference[0].filter(|r| *r > 0.0).unwrap_or(sta_assets::a2fmt::spr::DEFAULT_REFERENCE);
        let rh = s.reference[1].filter(|r| *r > 0.0).unwrap_or(rw);
        Some(Template {
            kind: e.emitter_type,
            speed: e.velocity,
            growth: e.expansion_rate,
            life: e.lifespan,
            period: e.firing_period,
            spread: e.spread_angle.to_radians(),
            count: e.particle_count,
            radius: e.cloud_radius,
            texture: s.texture.clone(),
            uv: [s.rect[0] / rw, s.rect[1] / rh, s.rect[2] / rw, s.rect[3] / rh],
            blend: spr_anim::sprite_blend(&s.material),
            size: nd.size,
            colour: nd.colour,
            anim: nd.animation.clone(),
            sprite_anims: s.anims.clone(),
        })
    }
}

/// An emitter node. `owner` groups emitters whose particles share one list.
#[derive(Component)]
pub struct Emitter {
    pub tpl: Arc<Template>,
    pub owner: Entity,
    pub timer: f32,
    /// This emitter's random sequence; seeded by [`simulate`] on first sight.
    pub rng: EmitterRng,
}

/// The Armada II family's freighters use the two authored keys and the carried fraction
/// to advance the spray firing timer (Armada II static, #1731).
#[derive(Component)]
pub struct LatinumSpray {
    unit: sta_sim::EntityId,
    strength: f32,
}

pub(super) fn attach_latinum_spray(
    commands: &mut Commands,
    sprites: &SpriteTable,
    unit: sta_sim::EntityId,
    odf: &sta_odf::Odf,
    profile: sta_content::Profile,
    nodes: &[sta_assets::model::Node],
    entities: &[Option<Entity>],
) {
    let key = |name| odf.str(name).map(str::trim).filter(|s| !s.is_empty());
    let Some(point) = key("latinum_spray_hardpoint") else { return };
    let Some(index) = super::named_node::index(profile, nodes, point) else { return };
    let Some(&Some(parent)) = entities.get(index) else { return };
    let Some(tpl) = key("latinum_spray_emitter").and_then(|name| Template::new(sprites, name)) else { return };
    // Keep this emitter's particle list separate from the ship's damage emitters.
    if tpl.kind != EmitterType::Spray {
        return;
    }
    let mut entity = commands.spawn((
        Transform::IDENTITY,
        Visibility::Hidden,
        ChildOf(parent),
        LatinumSpray { unit, strength: 0.0 },
    ));
    let owner = entity.id();
    entity.insert(Emitter { tpl: Arc::new(tpl), owner, timer: 0.0, rng: Default::default() });
}

fn latinum_strength(cargo: Option<&sta_sim::economy::view::CargoView>) -> f32 {
    let Some(hold) = cargo.filter(|c| c.resource == Some(sta_content::resources::LATINUM as u8)
        && c.capacity > sta_sim::Fixed::ZERO) else { return 0.0 };
    (hold.amount.to_f32() / hold.capacity.to_f32()).clamp(0.0, 1.0)
}

pub(super) fn update_latinum_sprays(
    link: Res<crate::sim_link::SimLink>,
    mut sprays: Query<(&mut LatinumSpray, &mut Visibility)>,
) {
    for (mut spray, mut visibility) in &mut sprays {
        spray.strength = latinum_strength(link.curr().mission_cargo.hold(spray.unit));
        *visibility = if spray.strength > 0.0 { Visibility::Inherited } else { Visibility::Hidden };
    }
}

/// An emitter's own [`Rng`], empty until seeded.
#[derive(Default)]
pub struct EmitterRng(Option<Rng>);

struct Particle {
    owner: Entity,
    tpl: Arc<Template>,
    pos: Vec3,
    /// Spray: unit flight axis. Cloud: drift per second.
    vel: Vec3,
    centre: Vec3,
    age: f32,
}

#[derive(Resource)]
pub struct Particles {
    /// Frame time not yet run in fixed sub-steps.
    acc: f64,
    /// Emitters seeded so far per owner, for telling an owner's emitters apart.
    ordinals: HashMap<Entity, u32>,
    parts: Vec<Particle>,
    /// One dynamic mesh per (texture, blend).
    batches: HashMap<(String, SpriteBlend), (Handle<Mesh>, Entity)>,
    /// Cloud steps per second (stock steps cloud particles once per frame).
    cloud_fps: f32,
}

impl Default for Particles {
    fn default() -> Self {
        Particles {
            acc: 0.0,
            ordinals: HashMap::new(),
            parts: Vec::new(),
            batches: HashMap::new(),
            cloud_fps: 30.0,
        }
    }
}

impl Particles {
    pub fn clear(&mut self) {
        self.parts.clear();
        self.acc = 0.0;
        self.ordinals.clear();
    }
}

/// Fire emitters and age particles.
pub fn simulate(
    clock: Res<AnimClock>,
    mut sys: ResMut<Particles>,
    mut emitters: Query<(&mut Emitter, &GlobalTransform, &InheritedVisibility)>,
    sims: Query<&SimEntity>,
    sprays: Query<&LatinumSpray>,
) {
    for (mut em, _, _) in &mut emitters {
        if em.rng.0.is_none() {
            let n = sys.ordinals.entry(em.owner).or_default();
            let ordinal = *n;
            *n += 1;
            let id = sims.get(em.owner).map(|s| s.0).unwrap_or(sta_sim::EntityId(0));
            let key = clock.entity_key(id) ^ (ordinal as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            em.rng.0 = Some(Rng((key % 429_397_397) as u32));
        }
    }
    let frame = (clock.frame_dt() as f64).min(0.25);
    fire_sprays(&mut sys, frame as f32, &mut emitters, &sprays);
    sys.acc += frame;
    while sys.acc >= AnimClock::SUBSTEP {
        sys.acc -= AnimClock::SUBSTEP;
        substep(&mut sys, AnimClock::SUBSTEP as f32, &mut emitters);
    }
}

/// The node's axes in world space. Our transforms are Z-mirrored SOD transforms, so the SOD node's +Z is the Bevy
/// node's -Z.
fn axes(gt: &GlobalTransform) -> (Vec3, Vec3, Vec3) {
    (
        gt.transform_vector(Vec3::X).normalize_or(Vec3::X),
        gt.transform_vector(Vec3::Y).normalize_or(Vec3::Y),
        gt.transform_vector(Vec3::NEG_Z).normalize_or(Vec3::NEG_Z),
    )
}

/// Each shown spray emitter's timer runs down by the frame time `dt`; one below zero fires one particle.
fn fire_sprays(
    sys: &mut Particles,
    dt: f32,
    emitters: &mut Query<(&mut Emitter, &GlobalTransform, &InheritedVisibility)>,
    sprays: &Query<&LatinumSpray>,
) {
    for (mut em, gt, vis) in emitters.iter_mut() {
        if !vis.get() || em.tpl.kind != EmitterType::Spray {
            continue;
        }
        let tpl = em.tpl.clone();
        let Some(mut rng) = em.rng.0.take() else { continue };
        let dt = sprays.get(em.owner).map_or(dt, |spray| dt * spray.strength);
        em.timer -= dt;
        if em.timer < 0.0 {
            em.timer = if dt < tpl.period { em.timer + tpl.period } else { tpl.period };
            let (rx, ry, rz) = axes(gt);
            let d = if tpl.spread > 0.0 {
                let a = tpl.spread * rng.signed();
                let b = tpl.spread * rng.signed();
                let _ = rng.signed(); // the engine draws a third angle it never uses
                rx * (a.cos() * b.sin()) - ry * a.sin() + rz * (a.cos() * b.cos())
            } else {
                rz
            };
            let at = gt.translation();
            sys.parts.push(Particle { owner: em.owner, tpl: tpl.clone(), pos: at, vel: d.normalize_or(rz), centre: at, age: 0.0 });
        }
        em.rng.0 = Some(rng);
    }
}

/// A particle's half size at `age`: the sprite node's size plus `expansion_rate` times the age, per axis (a negative
/// rate shrinks it; not drawn at 0 or below).
fn half_size(t: &Template, age: f32) -> [f32; 2] {
    [t.size[0] + t.growth * age, t.size[1] + t.growth * age]
}

fn substep(sys: &mut Particles, dt: f32, emitters: &mut Query<(&mut Emitter, &GlobalTransform, &InheritedVisibility)>) {
    let fps = sys.cloud_fps;
    // Age and move; the dead go.
    sys.parts.retain_mut(|p| {
        let t = &p.tpl;
        p.age += dt;
        match t.kind {
            EmitterType::Cloud => {
                p.pos += p.vel * dt;
                p.age < t.life && (p.pos - p.centre).length() <= t.radius
            }
            _ => {
                p.pos += p.vel * (t.speed * dt);
                p.age < t.life
            }
        }
    });
    let mut counts: HashMap<Entity, i32> = HashMap::new();
    for p in &sys.parts {
        *counts.entry(p.owner).or_default() += 1;
    }
    // Clouds keep their lists filled (sprays fire once per frame, in `fire_sprays`).
    for (mut em, gt, vis) in emitters.iter_mut() {
        if !vis.get() {
            continue;
        }
        let tpl = em.tpl.clone();
        let Some(mut rng) = em.rng.0.take() else { continue };
        let at = gt.translation();
        match tpl.kind {
            EmitterType::Spray => {}
            EmitterType::Cloud => {
                let n = counts.entry(em.owner).or_default();
                let mut guard = 0;
                while *n < tpl.count && guard < 4096 {
                    guard += 1;
                    *n += 1;
                    let r = &mut rng;
                    let v = Vec3::new(r.signed(), r.signed(), r.signed()) * tpl.speed;
                    let o = Vec3::new(r.signed(), r.signed(), r.signed()) * (tpl.speed * tpl.radius);
                    let age = r.up_to(tpl.life);
                    let owner = em.owner;
                    sys.parts.push(Particle {
                        owner,
                        tpl: tpl.clone(),
                        pos: at + o,
                        vel: Vec3::new(v.z, v.y, v.x) * fps,
                        centre: at,
                        age,
                    });
                }
            }
            EmitterType::Beam => {}
        }
        em.rng.0 = Some(rng);
    }
}

fn linear(c: [f32; 3], mult: f32) -> [f32; 4] {
    let l = LinearRgba::from(Color::srgb(c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)));
    [l.red * mult, l.green * mult, l.blue * mult, 1.0]
}

/// Rebuild the particle quads, one mesh per texture and blend mode, laid out for the map camera; each other view
/// lays them out for itself (`sprites::facing`).
#[allow(clippy::too_many_arguments)]
pub fn draw(
    mut commands: Commands,
    mut sys: ResMut<Particles>,
    tables: Res<SpriteTables>,
    camera: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    emitters: Query<(&Emitter, &InheritedVisibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
    materials: Option<ResMut<Assets<FacingMaterial>>>,
    mut loader: crate::render::textures::LoaderParams,
) {
    // An app without the particles' material draws none.
    let Some(mut materials) = materials else { return };
    let Ok(cam) = camera.single() else { return };
    let (right, up) = (cam.right().as_vec3(), cam.up().as_vec3());
    let table = &tables.0;

    // 1 + the owner's emitters shown (stock submits a list once per emitter).
    let mut mult: HashMap<Entity, f32> = HashMap::new();
    for (e, vis) in &emitters {
        if vis.get() {
            *mult.entry(e.owner).or_insert(1.0) += 1.0;
        }
    }

    #[derive(Default)]
    struct Geo {
        pos: Vec<[f32; 3]>,
        uv: Vec<[f32; 2]>,
        col: Vec<[f32; 4]>,
        idx: Vec<u32>,
        /// How each corner faces the camera, for the views that are not the map's (`sprites::facing`): the
        /// particle's centre with the kind, and the corner's offset along the view's right and up.
        lay: Vec<[f32; 4]>,
        off: Vec<[f32; 2]>,
    }
    let mut geo: HashMap<(String, SpriteBlend), Geo> = HashMap::new();
    for p in &sys.parts {
        let t = &p.tpl;
        let [hx, hy] = half_size(t, p.age);
        if hx <= 0.0 || hy <= 0.0 {
            continue;
        }
        let mut c = t.colour;
        if let Some(Value::Colour(v)) = t.anim.as_deref().and_then(|a| table.animation(a)).and_then(|a| spr_anim::value(a, p.age, spr_anim::LOOP)) {
            c = v;
        }
        let mut off = [0.0f32; 2];
        for id in &t.sprite_anims {
            if let Some(a) = table.animation(id) {
                let o = spr_anim::offset_of(spr_anim::value(a, p.age, spr_anim::LOOP));
                off[0] += o[0];
                off[1] += o[1];
            }
        }
        let (u0, v0) = (t.uv[0] + off[0], t.uv[1] + off[1]);
        let (u1, v1) = (u0 + t.uv[2], v0 + t.uv[3]);
        let colour = linear(c, mult.get(&p.owner).copied().unwrap_or(1.0));
        let g = geo.entry((t.texture.to_ascii_lowercase(), t.blend)).or_default();
        let base = g.pos.len() as u32;
        let (r, u) = (right * hx, up * hy);
        for (corner, uv, off) in [
            (p.pos - r + u, [u0, v0], [-hx, hy]),
            (p.pos + r + u, [u1, v0], [hx, hy]),
            (p.pos + r - u, [u1, v1], [hx, -hy]),
            (p.pos - r - u, [u0, v1], [-hx, -hy]),
        ] {
            g.pos.push(corner.to_array());
            g.uv.push(uv);
            g.col.push(colour);
            g.lay.push([p.pos.x, p.pos.y, p.pos.z, facing::BATCH_BOARD]);
            g.off.push(off);
        }
        g.idx.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
    }

    // Empty out batches with no particles this frame.
    let keys: Vec<_> = sys.batches.keys().cloned().collect();
    for k in keys {
        geo.entry(k).or_default();
    }
    // Batches in a fixed order (texture, then blend), not the map's, which changes from run to run:
    // a new batch's entity is spawned in this order, and as every batch sits at the origin their
    // draw order at equal distance follows it, so frames repeat run to run (the bench clock). The
    // order is STA64's own and arbitrary, not a rule of the original (not measured). Only batches
    // first seen in the same frame are ordered by key; older ones keep their spawn order.
    let mut geo: Vec<((String, SpriteBlend), Geo)> = geo.into_iter().collect();
    geo.sort_by(|a, b| a.0.cmp(&b.0));
    for (key, g) in geo {
        let handle = match sys.batches.get(&key) {
            Some((h, _)) => h.clone(),
            None => {
                let texture = loader.loader().sprite(&key.0, key.1);
                let alpha_mode = loader.loader().sprite_alpha(key.1);
                // The standard material, with the vertex stage that lays a particle out for the view that draws it.
                let material = materials.add(FacingMaterial {
                    base: StandardMaterial {
                        base_color: Color::WHITE,
                        base_color_texture: texture,
                        unlit: true,
                        double_sided: true,
                        cull_mode: None,
                        alpha_mode,
                        ..default()
                    },
                    extension: facing::ViewFacing {},
                });
                let h = meshes.add(Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()));
                let e = commands
                    .spawn((Mesh3d(h.clone()), MeshMaterial3d(material), Transform::IDENTITY, bevy::camera::visibility::NoFrustumCulling, Visibility::Hidden))
                    .id();
                sys.batches.insert(key.clone(), (h.clone(), e));
                h
            }
        };
        let empty = g.idx.is_empty();
        if let Some((_, e)) = sys.batches.get(&key) {
            commands.entity(*e).try_insert(if empty { Visibility::Hidden } else { Visibility::Inherited });
        }
        if empty {
            continue;
        }
        if let Some(mut m) = meshes.get_mut(&handle) {
            m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 0.0, 1.0]; g.pos.len()]);
            m.insert_attribute(Mesh::ATTRIBUTE_TANGENT, g.lay);
            m.insert_attribute(Mesh::ATTRIBUTE_UV_1, g.off);
            m.insert_attribute(Mesh::ATTRIBUTE_POSITION, g.pos);
            m.insert_attribute(Mesh::ATTRIBUTE_UV_0, g.uv);
            m.insert_attribute(Mesh::ATTRIBUTE_COLOR, g.col);
            m.insert_indices(Indices::U32(g.idx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;
    use crate::clock::ClockMode;
    use crate::render::model_scene::{self, AnimKeys, NodeAnim};

    #[test]
    fn latinum_load_controls_spray_strength_including_when_unloading_or_empty() {
        use sta_sim::{EntityId, Fixed, economy::view::CargoView};
        let strength = |resource, amount, capacity| latinum_strength(Some(&CargoView {
            entity: EntityId(8), resource, amount: Fixed::from_int(amount), capacity: Fixed::from_int(capacity),
            carried: resource, crew: false,
        }));
        assert_eq!(latinum_strength(None), 0.0);
        assert_eq!(strength(Some(1), 6, 8), 0.75);
        assert_eq!(strength(Some(1), 2, 8), 0.25);
        assert_eq!(strength(Some(1), 0, 8), 0.0);
        assert_eq!(strength(Some(1), 9, 8), 1.0);
        assert_eq!(strength(Some(1), 3, 0), 0.0);
        assert_eq!(strength(Some(2), 6, 8), 0.0);
        assert_eq!(strength(None, 6, 8), 0.0);
    }

    #[test]
    fn latinum_spray_attaches_only_to_the_named_live_node_with_a_resolved_emitter() {
        use sta_assets::{a2fmt::Matrix34, model::{Node, NodeKind}};
        let sprites = SpriteTable::parse(b"sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial=additive\n\
            mist tex 0 0 32 32\n@sprite_node vapor mist const (2,2) (1,1,1) billboard\n\
            @emitter plume\ntype=spray\nsprite=vapor\nfiring_period=0.15\nlifespan=0.7\n@end_emitter\n");
        let nodes = ["root", "vent", "absent"].map(|name| Node {
            name: name.into(), parent: None, children: vec![], transform: Matrix34::IDENTITY, kind: NodeKind::Null,
        });
        let mut world = World::new();
        let root = world.spawn_empty().id();
        let vent = world.spawn_empty().id();
        for (point, emitter, count) in [
            ("", "plume", 0), ("other", "plume", 0), ("absent", "plume", 0),
            ("vent", "", 0), ("vent", "unknown", 0), ("VENT", "plume", 1),
        ] {
            let file = format!("latinum_spray_hardpoint = \"{point}\"\nlatinum_spray_emitter = \"{emitter}\"\n");
            let odf = sta_odf::resolve("test", &mut |_| Some(file.clone())).unwrap();
            attach_latinum_spray(&mut world.commands(), &sprites, sta_sim::EntityId(8), &odf, sta_content::Profile::Fo4, &nodes, &[Some(root), Some(vent), None]);
            world.flush();
            assert_eq!(world.query::<&LatinumSpray>().iter(&world).count(), count);
        }
        let (parent, emitter) = world.query::<(&ChildOf, &Emitter)>().single(&world).unwrap();
        assert_eq!(parent.parent(), vent);
        assert_eq!(emitter.tpl.texture, "tex");
    }

    fn template(kind: EmitterType) -> Arc<Template> {
        Arc::new(Template {
            kind,
            speed: 3.0,
            growth: 0.0,
            life: 2.0,
            period: 0.05,
            spread: 0.4,
            count: 12,
            radius: 5.0,
            texture: String::new(),
            uv: [0.0, 0.0, 1.0, 1.0],
            blend: SpriteBlend::Add,
            size: [1.0, 1.0],
            colour: [1.0; 3],
            anim: None,
            sprite_anims: Vec::new(),
        })
    }

    /// Run `frames` bench frames of an app with one spray and one cloud emitter
    /// plus a node animation; return every value that would reach the screen.
    fn run(frames: usize, step: f64) -> Vec<f32> {
        let mut app = App::new();
        app.insert_resource(AnimClock::new(ClockMode::Bench { step }, 99))
            .init_resource::<Particles>()
            .add_systems(Update, (simulate, model_scene::animate).chain());
        let owner = app.world_mut().spawn_empty().id();
        for (i, kind) in [EmitterType::Spray, EmitterType::Cloud].into_iter().enumerate() {
            app.world_mut().spawn((
                Emitter { tpl: template(kind), owner, timer: 0.0, rng: Default::default() },
                GlobalTransform::from(Transform::from_xyz(i as f32, 0.0, 0.0)),
                InheritedVisibility::VISIBLE,
            ));
        }
        let node = app
            .world_mut()
            .spawn((
                NodeAnim { period: 1.0, base: Transform::IDENTITY, keys: AnimKeys::Scale(vec![1.0, 2.0, 3.0, 4.0]) },
                Transform::IDENTITY,
            ))
            .id();
        let mut out = Vec::new();
        for _ in 0..frames {
            app.world_mut().resource_mut::<AnimClock>().advance_idle(0.123); // ignored in bench mode
            app.update();
            out.push(app.world().get::<Transform>(node).unwrap().scale.x);
        }
        let sys = app.world().resource::<Particles>();
        assert!(!sys.parts.is_empty());
        out.extend(sys.parts.iter().flat_map(|p| [p.pos.x, p.pos.y, p.pos.z, p.age]));
        out
    }

    /// Particles a spray of `period` has fired after `frames` bench frames of `step` seconds, and where they are, with
    /// the emitter moved along x by 10 a frame.
    fn sprays(period: f32, frames: usize, step: f64) -> Vec<Vec3> {
        sprays_at_load(period, frames, step, None)
    }

    #[test]
    fn quarter_load_advances_the_spray_clock_at_quarter_speed() {
        let count = |strength| sprays_at_load(0.125, 32, 0.03125, Some(strength)).len();
        assert_eq!(count(1.0), 8);
        assert_eq!(count(0.25), 2);
        assert_eq!(count(0.0), 0);
    }

    fn sprays_at_load(period: f32, frames: usize, step: f64, load: Option<f32>) -> Vec<Vec3> {
        let mut app = App::new();
        app.insert_resource(AnimClock::new(ClockMode::Bench { step }, 7)).init_resource::<Particles>().add_systems(Update, simulate);
        let owner = app.world_mut().spawn_empty().id();
        if let Some(strength) = load {
            app.world_mut().entity_mut(owner).insert(LatinumSpray { unit: sta_sim::EntityId(8), strength });
        }
        let tpl = Arc::new(Template { period, speed: 0.0, spread: 0.0, life: 100.0, ..Arc::unwrap_or_clone(template(EmitterType::Spray)) });
        let em = app.world_mut().spawn((Emitter { tpl, owner, timer: 0.0, rng: Default::default() }, GlobalTransform::IDENTITY, InheritedVisibility::VISIBLE)).id();
        for i in 0..frames {
            *app.world_mut().get_mut::<GlobalTransform>(em).unwrap() = GlobalTransform::from_xyz(10.0 * i as f32, 0.0, 0.0);
            app.world_mut().resource_mut::<AnimClock>().advance_idle(0.0); // the bench step
            app.update();
        }
        app.world().resource::<Particles>().parts.iter().map(|p| p.pos).collect()
    }

    #[test]
    fn a_spray_fires_at_most_once_per_rendered_frame_and_its_particles_stay_where_they_were_born() {
        // A period of 0 fires every frame, at 30 and at 60 frames a second alike.
        assert_eq!(sprays(0.0, 30, 1.0 / 30.0).len(), 30);
        assert_eq!(sprays(0.0, 60, 1.0 / 60.0).len(), 60);
        // A period longer than a frame fires every other frame or so, keeping the period on average (1 s of 0.03 s).
        assert_eq!(sprays(0.03, 60, 1.0 / 60.0).len(), 34);
        // A period shorter than a frame fires once a frame.
        assert_eq!(sprays(0.03, 30, 1.0 / 30.0).len(), 30);
        // Each particle stays at the place the emitter had when it fired (it does not move with it).
        let at = sprays(0.0, 5, 1.0 / 60.0);
        assert_eq!(at.iter().map(|p| p.x).collect::<Vec<_>>(), [0.0, 10.0, 20.0, 30.0, 40.0]);
    }

    #[test]
    fn a_particle_blends_as_its_sprite_does_on_a_model() {
        for name in ["additive", "alpha", "wormhole", "atmosphere", "translucent", "alphathreshold", "default", ""] {
            let table = SpriteTable::parse(format!("sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial={name}\n\
                mist tex 0 0 32 32\n@sprite_node vapor mist const (2,2) (1,1,1) billboard\n\
                @emitter plume\ntype=spray\nsprite=vapor\nlifespan=1\n@end_emitter\n").as_bytes());
            let blend = spr_anim::sprite_blend(&table.sprite("mist").unwrap().material);
            assert_eq!(Template::new(&table, "plume").unwrap().blend, blend, "{name}");
        }
        assert_eq!(["additive", "alpha", "translucent", "alphathreshold"].map(spr_anim::sprite_blend), [SpriteBlend::Add, SpriteBlend::Alpha, SpriteBlend::Half, SpriteBlend::Cut]);
    }

    #[test]
    fn a_particle_of_a_table_without_a_reference_size_is_cut_from_the_engines_default_one() {
        let table = SpriteTable::parse(b"sprite_table\n@tmaterial=additive\nmist tex 0 0 64 32\n@sprite_node vapor mist const (2,2) (1,1,1) billboard\n\
            @emitter plume\ntype=spray\nsprite=vapor\nlifespan=1\n@end_emitter\n");
        assert_eq!(Template::new(&table, "plume").unwrap().uv, [0.0, 0.0, 0.25, 0.125]);
    }

    #[test]
    fn a_particle_grows_or_shrinks_by_its_expansion_rate() {
        let t = Template { size: [3.5, 3.0], growth: -1.0, ..Arc::unwrap_or_clone(template(EmitterType::Spray)) };
        assert_eq!(half_size(&t, 0.0), [3.5, 3.0]);
        assert_eq!(half_size(&t, 0.5), [3.0, 2.5]);
    }

    /// Each corner of a batch says its particle's centre and its offset along the view's right and up: what
    /// `sprites/facing.wesl` lays it out from in a view that is not the map camera's.
    #[test]
    fn a_particle_batch_says_how_it_faces_the_camera() {
        let table = SpriteTable::parse(b"sprite_table\n");
        let root = std::env::temp_dir().join(format!("sta64-particle-facing-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Data")).unwrap();
        let mut app = App::new();
        app.insert_resource(SpriteTables(Arc::new(table)))
            .insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::mount_install(&root, None).unwrap()))
            .init_resource::<crate::render::textures::TextureCache>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<FacingMaterial>>()
            .init_resource::<Particles>()
            .add_systems(Update, draw);
        let camera = Transform::from_xyz(30.0, 40.0, 50.0).looking_at(Vec3::ZERO, Vec3::Y);
        app.world_mut().spawn((Camera3d::default(), GlobalTransform::from(camera)));
        let owner = app.world_mut().spawn_empty().id();
        let centre = Vec3::new(3.0, -2.0, 7.0);
        let tpl = Arc::new(Template { size: [2.0, 5.0], ..Arc::unwrap_or_clone(template(EmitterType::Spray)) });
        app.world_mut().resource_mut::<Particles>().parts.push(Particle { owner, tpl, pos: centre, vel: Vec3::X, centre, age: 0.0 });
        app.update();
        let (handle, _) = app.world().resource::<Particles>().batches.values().next().expect("a batch");
        let mesh = app.world().resource::<Assets<Mesh>>().get(handle).unwrap();
        let floats = |a| match mesh.attribute(a) {
            Some(VertexAttributeValues::Float32x2(v)) => v.iter().flatten().copied().collect::<Vec<f32>>(),
            Some(VertexAttributeValues::Float32x3(v)) => v.iter().flatten().copied().collect(),
            Some(VertexAttributeValues::Float32x4(v)) => v.iter().flatten().copied().collect(),
            _ => panic!("the batch lacks an attribute"),
        };
        let (pos, lay, off) = (floats(Mesh::ATTRIBUTE_POSITION), floats(Mesh::ATTRIBUTE_TANGENT), floats(Mesh::ATTRIBUTE_UV_1));
        assert_eq!(floats(Mesh::ATTRIBUTE_NORMAL).len(), pos.len());
        assert_eq!(off, [-2.0, 5.0, 2.0, 5.0, 2.0, -5.0, -2.0, -5.0]);
        let (right, up) = (camera.right().as_vec3(), camera.up().as_vec3());
        for i in 0..4 {
            assert_eq!(&lay[i * 4..i * 4 + 4], &[centre.x, centre.y, centre.z, facing::BATCH_BOARD]);
            let want = centre + right * off[i * 2] + up * off[i * 2 + 1];
            assert!(Vec3::from_slice(&pos[i * 3..]).distance(want) < 1e-4, "corner {i}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn same_bench_frames_give_identical_animation() {
        let a = run(240, 1.0 / 60.0);
        assert_eq!(a, run(240, 1.0 / 60.0));
        // The run is live: a different frame step gives a different result.
        assert_ne!(a, run(240, 1.0 / 50.0));
    }
}
