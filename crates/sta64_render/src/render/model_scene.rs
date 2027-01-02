//! Turn a loaded model (SOD or M3D, see `sta_assets::model`) into a Bevy entity
//! hierarchy.
//!
//! Coordinate conversion: the files are Direct3D left-handed with row-vector matrices;
//! Bevy is right-handed. Positions and transforms are mirrored on Z
//! (`M' = S M S`, `S = diag(1, 1, -1)`). Triangle winding is kept as stored:
//! with the mirror applied, SOD order is front-facing in Bevy (the M3D loader
//! already stores its faces in SOD order).

use crate::render::sprites::{self, Billboard, SpriteFx, UvFlipbook};
use crate::render::team_colour_option::{PlainLook, PlainTexture};
use crate::render::textures::Loader;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::Indices;
use bevy::prelude::*;
use bevy::render::render_resource::{Face, PrimitiveTopology};
use sta_assets::a2fmt::Matrix34;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_assets::model::{Group, Keys, Mesh as ModelMesh, Model, NodeKind};
use sta_assets::spr_anim;
use std::collections::{HashMap, HashSet};

mod pbr;
pub mod rules;


#[cfg(test)]
#[path = "model_scene/gltf_tests.rs"]
mod gltf_tests;

#[cfg(test)]
#[path = "model_scene/normals_tests.rs"]
mod normals_tests;

#[cfg(test)]
#[path = "model_scene/defiant_tests.rs"]
mod defiant_tests;

#[cfg(test)]
#[path = "model_scene/defiant_gpu.rs"]
mod defiant_gpu;
#[cfg(test)]
#[path = "model_scene/moon_gpu.rs"]
mod moon_gpu;

/// Step-keyed SOD animation on one node. Keys are evenly spaced over `period`.
#[derive(Component, Clone)]
pub struct NodeAnim {
    pub period: f32,
    pub base: Transform,
    pub keys: AnimKeys,
}

#[derive(Clone)]
pub enum AnimKeys {
    Matrix(Vec<Transform>),
    Scale(Vec<f32>),
    /// Independent channels on one SOD node may have different periods and key counts.
    MatrixScale { matrices: Vec<Transform>, matrix_period: f32, scales: Vec<f32>, scale_period: f32 },
}

impl NodeAnim {
    pub fn pose_at(&self, phase: f32) -> Transform {
        self.forward_at(phase * self.period)
    }

    pub fn loop_at(&self, elapsed: f32) -> Transform {
        self.sample(|period| elapsed.rem_euclid(period) / period)
    }

    /// Played once: each channel holds its last key after its own period.
    pub fn forward_at(&self, elapsed: f32) -> Transform {
        self.sample(|period| elapsed / period)
    }

    /// Played once backwards: each channel holds its first key after its own period.
    pub fn back_at(&self, elapsed: f32) -> Transform {
        self.sample(|period| (1.0 - elapsed / period).max(0.0))
    }

    /// The pose where `phase` gives how far, 0 to 1, a channel of that period is.
    fn sample(&self, phase: impl Fn(f32) -> f32) -> Transform {
        let index = |n: usize, period: f32| ((phase(period) * n as f32) as usize).min(n - 1);
        match &self.keys {
            AnimKeys::Matrix(keys) => keys[index(keys.len(), self.period)],
            AnimKeys::Scale(keys) => self.base.with_scale(Vec3::splat(keys[index(keys.len(), self.period)])),
            AnimKeys::MatrixScale { matrices, matrix_period, scales, scale_period } => {
                let mut pose = matrices[index(matrices.len(), *matrix_period)];
                pose.scale *= Vec3::splat(scales[index(scales.len(), *scale_period)]);
                pose
            }
        }
    }
}

/// One channel of a node: its period, its keys and what kind of track they make.
type ChannelRef<'a, K> = (f32, &'a Vec<K>, crate::render::anim::TrackKind);

/// The channels of one node: a SOD node may have a transform channel and a size channel.
#[derive(Default)]
pub struct NodeChannels<'a> {
    matrix: Option<ChannelRef<'a, Matrix34>>,
    scale: Option<ChannelRef<'a, f32>>,
}

/// The channels of `model` by lower-case node name.
pub fn node_channels(model: &Model) -> HashMap<String, NodeChannels<'_>> {
    let mut nodes = HashMap::<String, NodeChannels>::new();
    for channel in &model.channels {
        if !channel.period.is_finite() || channel.period <= 0.0 {
            continue;
        }
        let node = nodes.entry(channel.node.to_ascii_lowercase()).or_default();
        let kind = crate::render::anim::classify(&channel.keys);
        match &channel.keys {
            Keys::Matrix(keys) if !keys.is_empty() => node.matrix = Some((channel.period, keys, kind)),
            Keys::Scale(keys) if !keys.is_empty() => node.scale = Some((channel.period, keys, kind)),
            _ => {}
        }
    }
    nodes
}

impl NodeChannels<'_> {
    /// The node's animation at model scale `size`, `base` being its transform without one; `None` when nothing moves.
    /// The size channel multiplies the pose of the transform channel, each on its own period.
    pub fn track(&self, base: Transform, size: f32) -> Option<(NodeAnim, crate::render::anim::TrackKind)> {
        let matrices = |keys: &[Matrix34]| -> Vec<Transform> {
            keys.iter().map(|key| {
                let mut transform = to_bevy(key);
                transform.translation *= size;
                transform
            }).collect()
        };
        let (period, keys, kind) = match (self.matrix, self.scale) {
            (Some((mp, m, mk)), Some((sp, s, sk))) if m.len() > 1 || s.len() > 1 => (
                mp.max(sp),
                AnimKeys::MatrixScale { matrices: matrices(m), matrix_period: mp, scales: s.clone(), scale_period: sp },
                if m.len() > 1 { mk } else { sk },
            ),
            (Some((period, keys, kind)), None) if keys.len() > 1 => (period, AnimKeys::Matrix(matrices(keys)), kind),
            (None, Some((period, keys, kind))) if keys.len() > 1 => (period, AnimKeys::Scale(keys.clone()), kind),
            _ => return None,
        };
        Some((NodeAnim { period, base, keys }, kind))
    }
}

/// Built meshes and materials shared by every copy of a model (maps place
/// hundreds of the same nebula or ship). Key: model, node, group, team colour,
/// Borg and normal-map switches.
#[derive(Resource, Default)]
pub struct PartCache {
    map: HashMap<PartKey, CachedPart>,
    rules: rules::MeshRules,
}

impl PartCache {
    /// Build the meshes that follow by the rules of this game. Parts built by another game's rules are forgotten.
    pub fn set_game(&mut self, profile: sta_content::Profile) {
        let rules = rules::MeshRules::of(profile);
        if self.rules != rules {
            self.rules = rules;
            self.map.clear();
        }
    }
}

/// Model, node, group, team colour, Borg, normal maps, unlit, ScaleSOD bits,
/// and whether the shared source must remain CPU-readable for construction.
type PartKey = (String, usize, usize, [u8; 3], bool, bool, bool, u32, bool);

#[derive(Clone)]
struct CachedPart {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    team: bool,
    bumped: bool,
    triangles: usize,
    /// Set when the part's texture names a surface recipe (rocks, moons).
    rock: Option<crate::render::rock::RockPart>,
    /// Set on a hull's parts (not skies), for the hull look (`render/hulls.rs`).
    hull: Option<crate::render::hulls::HullPart>,
    /// A few of a hull part's vertices, kept for the death sparks (the mesh itself cannot be read once rendered).
    sample: Option<crate::render::hulls::HullSample>,
    /// Some of a hull part's triangles, kept for the pieces that fly off a destroyed unit (#1433).
    pieces: Option<crate::render::hulls::HullTriangles>,
    /// The part belongs to a dilithium moon (its rock or its `glowdmoon` shell): `rock::MoonPart`.
    moon: Option<crate::render::rock::MoonKind>,
    /// What the part shows with team colours off, where that differs.
    plain: Option<PlainLook>,
}

/// Face groups that take the owner's team colour.
#[derive(Component)]
pub struct TeamPart;

/// A model node that holds a mesh (not a null, sprite, emitter, light or level-of-detail node).
#[derive(Component)]
pub struct MeshNode;

#[derive(Default)]
pub struct SpawnStats {
    pub meshes: usize,
    pub triangles: usize,
    pub missing_textures: Vec<String>,
    pub animated_nodes: usize,
    pub bump_meshes: usize,
    pub sprite_nodes: usize,
    pub unknown_sprite_nodes: Vec<String>,
    pub emitters: usize,
    /// Spawned node entities in model order. A culled branch has no attachment point.
    pub(super) nodes: Vec<Option<Entity>>,
    pub flipbooks: usize,
    /// Model-space bounds (Bevy space): centre and radius.
    pub centre: Vec3,
    pub radius: f32,
}

pub fn to_bevy(m: &Matrix34) -> Transform {
    let a = |i: usize| {
        let v = m.axis(i);
        Vec4::new(v[0], v[1], v[2], 0.0)
    };
    let t = m.translation();
    let mat = Mat4::from_cols(a(0), a(1), a(2), Vec4::new(t[0], t[1], t[2], 1.0));
    let s = Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0));
    Transform::from_matrix(s * mat * s)
}

fn mirror(p: [f32; 3]) -> [f32; 3] {
    [p[0], p[1], -p[2]]
}

/// The normals a mesh is lit by, by position index of the file. A mesh's own (`authored`, M3D and glTF) win; a SOD
/// stores none and gets the area-weighted normals of every face that uses the position, summed over all face groups of the mesh, so two groups that share an edge show no seam
/// there (read from the executables, static, every game). A position the exporter split into two indices (a hard edge,
/// such as a wing's trailing edge) keeps a normal per side. `mirror` takes the file's axes to Bevy's.
pub(crate) fn mesh_normals(mesh: &ModelMesh, authored: Option<&[[f32; 3]]>, mirror: impl Fn([f32; 3]) -> [f32; 3]) -> Vec<[f32; 3]> {
    let mut sums = vec![Vec3::ZERO; mesh.positions.len()];
    for face in mesh.groups.iter().flat_map(|g| &g.faces) {
        let corners = face.map(|(p, _)| p as usize);
        let [Some(a), Some(b), Some(c)] = corners.map(|p| mesh.positions.get(p).map(|v| Vec3::from(mirror(*v)))) else { continue };
        let n = (b - a).cross(c - a);
        for p in corners {
            sums[p] += n;
        }
    }
    let own = |p: usize| authored.and_then(|n| n.get(p)).copied();
    sums.into_iter().enumerate().map(|(p, n)| own(p).map_or_else(|| n.normalize_or(Vec3::Y).to_array(), &mirror)).collect()
}

/// Alpha mode and whether the group is unlit, from its blend mode.
/// The blend a group is drawn with: a glowing mesh's groups all take the opaque glow material.
fn drawn_blend(group: &Group, glow_mesh: bool) -> &str {
    if glow_mesh { "opaque" } else { &group.blend }
}

pub struct SpawnCtx<'a, 'w, 's> {
    pub commands: &'a mut Commands<'w, 's>,
    pub meshes: &'a mut Assets<Mesh>,
    pub materials: &'a mut Assets<StandardMaterial>,
    pub textures: Loader<'a>,
    pub team: Color,
    /// The assimilated look: the parts under the `borg` node are drawn, and where the game has them
    /// ([`rules::MeshRules`]) the meshes take their second pictures.
    pub borg: bool,
    pub sprites: &'a SpriteTable,
    /// The model's `damage` group and state nodes (breaches, fires, venting).
    pub damage: DamageNodes,
    /// Use normal maps (N in the viewer, for comparing).
    pub normal_maps: bool,
    /// Share built parts between copies of the same model (`model_key`).
    pub parts: Option<&'a mut PartCache>,
    pub model_key: String,
    /// Draw everything unlit (skyboxes).
    pub unlit: bool,
    /// The ODF's `ScaleSOD`. As in the engine it scales the model's positions
    /// (node offsets and vertices) but not sprite sizes or particles.
    pub scale: f32,
    /// An unlit group takes its lighting material's `diffuse` as its colour (multiplied with its
    /// texture), instead of white. The values are taken as sRGB (gamma-space) numbers, as the lit hull path does. Off for every spawn but an effect model that carries its colour
    /// in the lighting material (a mining beam).
    pub diffuse_tint: bool,
}

/// What a spawned SOD model does with its `damage` group and with the nodes a craft's state switches
/// ([`Model::state_nodes`]). Nothing under a `hardpoints` node is ever drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageNodes {
    /// Not a craft (an effect, a rock, a placement ghost, another craft's picture on a projection):
    /// the group and the state nodes are left out. Read from the executables, static.
    LeftOut,
    /// A picture of a healthy craft: what hangs directly under `damage` is drawn, the state nodes are left out.
    Whole,
    /// A craft of the sim: as `Whole`, with the state nodes in the tree, hidden until
    /// `units::show_damage` shows the ones its state calls for.
    Live,
    /// Everything shown at once (the viewer's damage switch).
    All,
}

/// Spawn `model` under `root`. Only the finest LOD level of each LOD switch is shown.
pub fn spawn(ctx: &mut SpawnCtx, model: &Model, root: Entity) -> SpawnStats {
    spawn_impl(ctx, model, root, root, None, None)
}

pub fn spawn_with_odf(ctx: &mut SpawnCtx, model: &Model, root: Entity, odf: &sta_odf::Odf) -> SpawnStats {
    spawn_impl(ctx, model, root, root, None, Some(odf))
}

/// Spawn an unfinished instance with its geometry partly revealed (`construction.rs`).
/// Construction data is attached only to partial instances; progress is applied
/// before the first frame so no fully-built hull is briefly visible.
pub fn spawn_construction(
    ctx: &mut SpawnCtx,
    model: &Model,
    root: Entity,
    reveal: crate::render::construction::Reveal,
    progress: f32,
    odf: Option<&sta_odf::Odf>,
) -> SpawnStats {
    let progress = progress.clamp(0.0, 1.0);
    let reveal = match reveal {
        crate::render::construction::Reveal::Chunks(chunks) => crate::render::construction::Reveal::Chunks(chunks.clamp(1, 256)),
        face => face,
    };
    if progress >= 1.0 {
        spawn_impl(ctx, model, root, root, None, odf)
    } else {
        spawn_impl(ctx, model, root, root, Some((reveal, progress)), odf)
    }
}

/// Put the model under a visual pivot while keeping the original unit as
/// the owner of its appearance, construction, hardpoints, and animation.
pub(super) fn spawn_attached(
    ctx: &mut SpawnCtx,
    model: &Model,
    root: Entity,
    visual_parent: Entity,
    construction: Option<(crate::render::construction::Reveal, f32)>,
    odf: &sta_odf::Odf,
) -> SpawnStats {
    spawn_impl(ctx, model, root, visual_parent, construction, Some(odf))
}

/// A class's `overlaySod` model under `parent`, drawn for the object `root`: the whole model, with no damage
/// or construction state of its own.
pub fn spawn_overlay(ctx: &mut SpawnCtx, model: &Model, path: String, root: Entity, parent: Entity, odf: &sta_odf::Odf) {
    ctx.model_key = path;
    ctx.damage = DamageNodes::LeftOut;
    spawn_attached(ctx, model, root, parent, None, odf);
}

fn spawn_impl(
    ctx: &mut SpawnCtx,
    model: &Model,
    root: Entity,
    visual_parent: Entity,
    construction: Option<(crate::render::construction::Reveal, f32)>,
    odf: Option<&sta_odf::Odf>,
) -> SpawnStats {
    let mut stats = SpawnStats::default();

    // Hide every LOD level except the most detailed.
    let legacy = model.format != sta_assets::model::SourceFormat::Gltf;
    let mut hidden: HashSet<usize> = if legacy { model.coarse_lods().into_iter().collect() } else { HashSet::new() };
    if matches!(ctx.damage, DamageNodes::LeftOut | DamageNodes::Whole) {
        hidden.extend(model.state_nodes());
    }
    if ctx.damage == DamageNodes::LeftOut {
        hidden.extend(model.damage_group());
    }
    if legacy && !ctx.borg {
        hidden.extend(model.borg_node());
    }
    // State nodes kept in the tree start hidden: `units::show_damage` shows the ones the unit's
    // systems call for, so none (nor its emitters) shows for a frame before the state arrives.
    let start_hidden: HashSet<usize> = if ctx.damage == DamageNodes::Live { model.state_nodes().into_iter().collect() } else { HashSet::new() };
    let mut visible_nodes = HashSet::new();
    let mut visible_stack: Vec<usize> = model.roots().collect();
    while let Some(index) = visible_stack.pop() {
        if hidden.contains(&index) {
            continue;
        }
        visible_nodes.insert(index);
        visible_stack.extend(model.nodes[index].children.iter().copied());
    }
    // The state nodes stay hidden through construction and are not part of the reveal; what hangs
    // directly under `damage` is. Nothing under `hardpoints` is drawn.
    let mut state_stack = model.state_nodes();
    while let Some(index) = state_stack.pop() {
        visible_nodes.remove(&index);
        state_stack.extend(model.nodes[index].children.iter().copied());
    }
    visible_nodes.retain(|&index| !model.under_hardpoints(index));
    let plan = construction.and_then(|(reveal, _)| {
        crate::render::construction::ConstructionPlan::build(
            model,
            reveal,
            ctx.scale,
            &visible_nodes,
        )
    });
    let completed = match (construction, plan.as_ref()) {
        (Some((_, progress)), Some(plan)) => plan.completed(progress),
        _ => 0,
    };

    let anims = node_channels(model);
    // A track or a texture animation of a SOD file finds its node by name, and of several nodes with one name the
    // engine finds the last in the file (every game: read from the executables, static). A reference whose name finds
    // no mesh is lost. Other formats keep every node of the name.
    let sod = model.format == sta_assets::model::SourceFormat::Sod;
    let named_last: HashMap<String, usize> = model.nodes.iter().enumerate().map(|(i, n)| (n.name.to_ascii_lowercase(), i)).collect();
    // Texture flipbooks on a mesh's UV offset.
    let flipbooks: HashMap<String, (String, f32)> = model
        .flipbooks
        .iter()
        .map(|(node, anim, offset)| (node.to_ascii_lowercase(), (anim.clone(), *offset)))
        .collect();
    let quad = SpriteQuads::new(ctx.meshes);

    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);

    let turret_nodes = if !legacy && let Some(odf) = odf {
        super::turrets::authored_nodes(odf)
    } else {
        HashMap::new()
    };
    let mut entities: Vec<Option<Entity>> = vec![None; model.nodes.len()];
    // Parents precede children only by chance in files; walk the tree from roots.
    let mut stack: Vec<usize> = model.roots().collect::<Vec<_>>();
    stack.reverse();
    while let Some(i) = stack.pop() {
        let node = &model.nodes[i];
        if hidden.contains(&i) {
            continue;
        }
        let parent = node.parent.and_then(|p| entities[p]).unwrap_or(visual_parent);
        // A node of a SOD file cannot carry a size: the engine sets its axes to length one when it reads the file
        // (every game: read from the executables, static). Only the drawing follows this; the attachment points the
        // rules take from a model keep the file's numbers.
        let mut base = match model.format {
            sta_assets::model::SourceFormat::Sod => to_bevy(&sta_assets::a2fmt::sod::unit_axes(node.transform)),
            _ => to_bevy(&node.transform),
        };
        base.translation *= ctx.scale;
        let node_visibility = if start_hidden.contains(&i) { Visibility::Hidden } else { Visibility::default() };
        let mut e = ctx.commands.spawn((Name::new(node.name.clone()), base, node_visibility, ChildOf(parent),
        ));
        e.insert(crate::render::appearance::ModelNode { root, index: i });
        if let Some((mount, axis)) = turret_nodes.get(&node.name.to_ascii_lowercase()) {
            e.insert(super::turrets::Pivot::new(root, mount.clone(), *axis, base.rotation));
        }

        // A track on a node under `hardpoints` is dropped when a SOD file is read, so an attachment point never
        // moves (every game: read from the executables, static).
        let named = !sod || named_last.get(&node.name.to_ascii_lowercase()) == Some(&i);
        let channels = anims.get(&node.name.to_ascii_lowercase()).filter(|_| named && !(sod && model.under_hardpoints(i)));
        if let Some((track, kind)) = channels.and_then(|c| c.track(base, ctx.scale)) {
            // Open-ended tracks (bay doors, build arms) wait for their event.
            if kind == crate::render::anim::TrackKind::Event {
                e.insert(crate::render::anim::EventAnim::new(track, root));
            } else {
                e.insert(track);
            }
            stats.animated_nodes += 1;
        }
        let id = e.id();
        entities[i] = Some(id);

        // The node itself stays: shots, beams and docking look it up.
        let drawn = !model.under_hardpoints(i);
        if drawn && let NodeKind::Mesh(mesh) = &node.kind {
            ctx.commands.entity(id).insert(MeshNode);
            let world = model.model_transform(i);
            for p in &mesh.positions {
                let w = Vec3::from(mirror(world.transform_point(*p))) * ctx.scale;
                min = min.min(w);
                max = max.max(w);
            }
            let flip = flipbooks.get(&node.name.to_ascii_lowercase()).filter(|_| named);
            spawn_mesh(ctx, model, i, mesh, id, flip, odf,
                plan.as_ref().map(|plan| (plan, root, completed)),
                &mut stats,
            );
        }
        match &node.kind {
            NodeKind::Sprite if drawn => {
                let own_size = sod.then_some(sprites::OwnSize(visual_parent));
                spawn_sprite_node(ctx, node.sprite_node_id(), id, &quad, own_size, construction.map(|_| root), &mut stats);
            }
            NodeKind::Emitter(emitter) if drawn => {
                match crate::render::particles::Template::new(ctx.sprites, emitter) {
                Some(tpl) => {
                    ctx.commands.entity(id).insert(crate::render::particles::Emitter {
                        tpl: std::sync::Arc::new(tpl),
                        owner: root,
                        timer: 0.0,
                        rng: Default::default(),
                    });
                        if construction.is_some() {
                            ctx.commands.entity(id).insert((
                                crate::render::construction::ConstructionDecor { owner: root },
                                Visibility::Hidden,
                            ));
                        }
                    stats.emitters += 1;
                }
                None => stats.unknown_sprite_nodes.push(format!("emitter {emitter}")),
            }
            }
            _ => {}
        }

        for &c in node.children.iter().rev() {
            stack.push(c);
        }
    }

    if min.x <= max.x {
        stats.centre = (min + max) * 0.5;
        stats.radius = ((max - min).length() * 0.5).max(0.01);
    } else {
        stats.radius = 1.0;
    }
    stats.nodes = entities;
    stats.missing_textures.sort();
    stats.missing_textures.dedup();
    stats.unknown_sprite_nodes.sort();
    stats.unknown_sprite_nodes.dedup();
    stats
}

/// The two quads of sprite nodes: a flat node's, and a board's, which says in its vertices that it faces
/// the camera (`sprites::facing`).
struct SpriteQuads {
    flat: Handle<Mesh>,
    board: Handle<Mesh>,
}

impl SpriteQuads {
    fn new(meshes: &mut Assets<Mesh>) -> Self {
        Self { flat: meshes.add(sprites::unit_quad()), board: meshes.add(sprites::facing::board_quad()) }
    }
}

fn spawn_sprite_node(ctx: &mut SpawnCtx, id: &str, parent: Entity, quad: &SpriteQuads, own_size: Option<sprites::OwnSize>,
    construction_owner: Option<Entity>,
    stats: &mut SpawnStats,
) -> Option<Entity> {
    let table = ctx.sprites;
    let Some(def) = table.sprite_node(id) else {
        stats.unknown_sprite_nodes.push(id.to_owned());
        return None;
    };
    let Some(sprite) = table.sprite(&def.sprite) else {
        stats.unknown_sprite_nodes.push(format!("{id} (sprite {})", sta_assets::a2fmt::spr::written_name(&def.sprite)));
        return None;
    };
    let blend = sta_assets::spr_anim::sprite_blend(&sprite.material);
    let texture = ctx.textures.sprite(&sprite.texture, blend);
    let alpha_mode = ctx.textures.sprite_alpha(blend);
    if texture.is_none() {
        stats.missing_textures.push(sprite.texture.clone());
    }
    let material = ctx.materials.add(StandardMaterial {
        base_color: Color::srgb(def.colour[0], def.colour[1], def.colour[2]),
        base_color_texture: texture,
        alpha_mode,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        uv_transform: sprites::uv_affine(spr_anim::sprite_uv(table, sprite, 0.0)),
        ..default()
    });
    // Billboards are sized by half extents, flat sprites by full size.
    let (scale, billboard) = if def.billboard {
        (Vec3::new(def.size[0] * 2.0, def.size[1] * 2.0, 1.0), true)
    } else {
        (Vec3::new(def.size[0], def.size[1], 1.0), false)
    };
    let mut e = ctx.commands.spawn((
        Mesh3d(if billboard { quad.board.clone() } else { quad.flat.clone() }),
        MeshMaterial3d(material.clone()),
        Transform::from_scale(scale),
        Visibility::default(),
        SpriteFx {
            node_anim: def.animation.clone(),
            sprite: def.sprite.clone(),
            colour: def.colour,
            material,
        },
        ChildOf(parent),
    ));
    if billboard {
        e.insert(Billboard);
        if let Some(own_size) = own_size {
            e.insert(own_size);
        }
    }
    // The moons' round nimbus is spawned hidden; `rock::moon_nimbus` shows it under the Stock look
    // (as the original draws it: read from data) and leaves it hidden under Refit's (cracks carry the light, RND-05).
    if crate::render::rock::is_moon_nimbus(id) {
        e.insert(crate::render::rock::MoonNimbus::default());
    }
    if let Some(owner) = construction_owner {
        e.insert((
            crate::render::construction::ConstructionDecor { owner },
            Visibility::Hidden,
        ));
    }
    stats.sprite_nodes += 1;
    Some(e.id())
}

/// A planet's nimbus: the engine's planet class looks up a sprite node named by the planet's model
/// name (its ODF's `baseName`, else the ODF's own name; read from the executable, static) and draws it
/// at the planet. The sprite tables define such nodes per planet model: sprite, size, colour (read from
/// data). A model with no such node has none (the engine's lookup comes back empty). Only planets of
/// class `planet_obj` come here (Armada II, Fleet Operations and Roots planets are class `planet`, which
/// takes the separate body path). Drawn under the Stock look only, as the moons' nimbus is.
pub fn spawn_planet_nimbus(ctx: &mut SpawnCtx, model_name: &str, root: Entity) -> bool {
    let id = match model_name.len().checked_sub(4).and_then(|i| model_name.get(i..)) {
        Some(ext) if ext.eq_ignore_ascii_case(".sod") => &model_name[..model_name.len() - 4],
        _ => model_name,
    };
    if ctx.sprites.sprite_node(id).is_none() {
        return false;
    }
    let quad = SpriteQuads::new(ctx.meshes);
    let mut stats = SpawnStats::default();
    match spawn_sprite_node(ctx, id, root, &quad, None, None, &mut stats) {
        Some(e) => {
            ctx.commands.entity(e).insert(crate::render::rock::MoonNimbus::default());
            true
        }
        None => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_mesh(
    ctx: &mut SpawnCtx,
    model: &Model,
    node_index: usize,
    mesh: &ModelMesh,
    parent: Entity,
    flipbook: Option<&(String, f32)>,
    odf: Option<&sta_odf::Odf>,
    construction: Option<(
        &crate::render::construction::ConstructionPlan,
        Entity,
        usize,
    )>,
    stats: &mut SpawnStats,
) {
    let two_sided = mesh.two_sided;
    let rules = ctx.parts.as_ref().map_or_else(rules::MeshRules::default, |parts| parts.rules);
    let mut bumped = false;
    // The mesh's alpha lightmap (`Model::mesh_glows`). An effect model (`diffuse_tint`) and a sky (`unlit`)
    // keep their own look. The original also swaps a glowing mesh's blend for its opaque glow material, so
    // an authored `alpha`, `additive` or `alphathreshold` blend draws opaque with no cutout.
    let glow_mesh = !ctx.unlit && !ctx.diffuse_tint && model.mesh_glows(mesh);

    let team_rgb = {
        let c = ctx.team.to_srgba();
        [c.red, c.green, c.blue].map(|v| (v * 255.0) as u8)
    };
    // Worked out once, for the first group that is not shared from the cache.
    let mut normals: Option<Vec<[f32; 3]>> = None;
    for (group_index, group) in mesh.groups.iter().enumerate() {
        if group.faces.is_empty() {
            continue;
        }
        let native = model.pbr.as_ref().and_then(|p| p.materials.get(&group.material).map(|m| (p, m)));
        let attributes = model.pbr.as_ref().and_then(|p| p.attributes.get(&node_index));
        let cache_key = (
            ctx.model_key.clone(),
            node_index,
            group_index,
            team_rgb,
            ctx.borg,
            ctx.normal_maps,
            ctx.unlit,
            ctx.scale.to_bits(),
            construction.is_some(),
        );
        // A shared mesh may be used by several ODFs with different emissive overrides.
        let mapped = |ctx: &mut SpawnCtx, part: &CachedPart| {
            part.hull.as_ref().and(group.maps.diffuse.as_deref()).and_then(|diffuse| {
                // The second picture as below: the file's own name where that picture exists, else the suffixed one.
                let (picture, suffix) = match rules.second_picture(group.maps.alternate.as_deref(), ctx.borg) {
                    rules::SecondPicture::Named(own) if sta_assets::find_texture_variant(ctx.textures.vfs, own, false).is_some() => (own, None),
                    rules::SecondPicture::Named(_) | rules::SecondPicture::None => (diffuse, None),
                    rules::SecondPicture::Suffixed => (diffuse, Some(crate::render::mapped::BORG_SUFFIX)),
                };
                ctx.textures.hull_maps_for_part(picture, suffix, &[], odf)
            })
        };
        let reveal = construction
            .map(|(plan, _, _)| plan.part_source(model, node_index, group_index, mesh, ctx.scale));
        if let Some(part) = ctx.parts.as_ref().and_then(|c| c.map.get(&cache_key)).cloned() {
            let maps = mapped(ctx, &part);
            spawn_part(ctx, &part, parent, (node_index, group_index), flipbook, maps,
                construction.map(|(_, root, stage)| (root, reveal.clone().unwrap(), stage)),
                stats,
            );
            bumped |= part.bumped;
            continue;
        }
        let maps = &group.maps;
        let want = |name: &Option<String>, h: Option<Handle<Image>>, stats: &mut SpawnStats| {
            if h.is_none()
                && let Some(n) = name
            {
                stats.missing_textures.push(n.clone());
            }
            h
        };
        // An assimilated craft's second picture: the one the file names, and only then the first name with `_b`; a
        // picture that is not there leaves the first (Armada II family: read from the executable, static).
        // An additive group adds its picture's light at full strength, whatever the picture's alpha (the blend is one
        // and one in every game: read from the executables, static). A hull part's shader leaves the alpha out; a
        // part of a model drawn unlit (a sky, an effect's field model) is drawn by Bevy's additive material, which
        // multiplies by it, so it takes a copy with full alpha.
        let unlit_add = ctx.unlit
            && native.is_none()
            && model.format == sta_assets::model::SourceFormat::Sod
            && crate::render::materials::lookup(drawn_blend(group, glow_mesh)).alpha_mode == AlphaMode::Add;
        let first = |ctx: &mut SpawnCtx, name: &str| {
            if unlit_add { ctx.textures.sprite(name, sta_assets::spr_anim::SpriteBlend::Add) } else { ctx.textures.colour(name, false) }
        };
        let converts = rules.converts_second_of_bumped && maps.height.is_some();
        let second = |ctx: &mut SpawnCtx, name: &str, suffixed: bool| {
            if converts { ctx.textures.second_as_heights(name, suffixed) } else { ctx.textures.colour(name, suffixed) }
        };
        let diffuse = maps.diffuse.as_deref().and_then(|n| match rules.second_picture(maps.alternate.as_deref(), ctx.borg) {
            rules::SecondPicture::Named(own) => second(ctx, own, false).or_else(|| ctx.textures.colour(n, false)),
            rules::SecondPicture::Suffixed => second(ctx, n, true),
            rules::SecondPicture::None => first(ctx, n),
        });
        let texture = want(&maps.diffuse, diffuse, stats);
        // SOD bump path: a normal map or a height map by file type (DDS or TGA). M3D: by content.
        let mut mapped_bump = false;
        let normal = match (&maps.height, &maps.bump) {
            _ if !ctx.normal_maps => None,
            _ if model.format == sta_assets::model::SourceFormat::Sod && !ctx.unlit => {
                let normal = ctx.textures.sod_height(maps);
                mapped_bump = normal.is_some();
                want(&maps.height, normal, stats)
            }
            (Some(h), _) => want(&maps.height, ctx.textures.normal_from_height(h), stats),
            (None, Some(b)) => want(&maps.bump, ctx.textures.normal_from_bump(b), stats),
            _ => None,
        };
        // The textures that replace these while team colours are off (`team_colour_option`); not where a second
        // picture is drawn in their place.
        let swap = |coloured: &Option<Handle<Image>>, plain: Option<Handle<Image>>| {
            coloured.clone().zip(plain).map(|(coloured, plain)| PlainTexture { coloured, plain })
        };
        let plain_name = maps.diffuse.as_deref()
            .filter(|first| {
                // Whether a second picture really stands in the first one's place: one that does not exist leaves the first.
                let path = |name: &str, suffixed: bool| sta_assets::find_texture_variant(ctx.textures.vfs, name, suffixed).map(|found| found.0);
                let second = match rules.second_picture(maps.alternate.as_deref(), ctx.borg) {
                    rules::SecondPicture::None => false,
                    rules::SecondPicture::Named(own) => path(own, false).is_some(),
                    rules::SecondPicture::Suffixed => path(first, true) != path(first, false),
                };
                model.format == sta_assets::model::SourceFormat::Sod && !second
            })
            .map(crate::render::team_colour_option::plain_texture_name);
        let plain_texture = plain_name.as_deref().and_then(|n| swap(&texture, ctx.textures.colour(n, false)));
        let plain_bump = plain_texture.as_ref().filter(|_| normal.is_some() && maps.height.is_none()).and_then(|_| {
            swap(&normal, ctx.textures.sod_height(&sta_assets::model::Maps { diffuse: plain_name.clone(), ..default() }))
        });
        let spec = maps.specular.as_deref().and_then(|n| ctx.textures.roughness_from_specular(n));
        let spec = want(&maps.specular, spec, stats);
        let glow = maps.glow.as_deref().and_then(|n| ctx.textures.colour(n, false));
        let glow = want(&maps.glow, glow, stats);
        let mspec = crate::render::materials::lookup(drawn_blend(group, glow_mesh));
        // A SOD's `default` group is cut out where its picture's file has an alpha channel (`materials::default_cut`).
        // The engine decides it for the mesh as the file names it, so a glowing mesh is left whole here and a part
        // drawn with relief in `hulls::hull_material`. An assimilated craft's second picture does not change it: the file
        // of the first one decides (Armada II, read from the executable, static). M3D and glTF groups keep their own rules.
        let sod_group = native.is_none() && model.format == sta_assets::model::SourceFormat::Sod;
        let cut = sod_group
            && !model.mesh_glows(mesh)
            && maps.diffuse.as_deref().is_some_and(|n| crate::render::materials::default_cut(&group.blend, model.version, ctx.textures.file_alpha(n)));
        let cut = cut || (sod_group && rules.cuts_interface && group.blend.eq_ignore_ascii_case("interface"));
        let alpha_mode = if cut { AlphaMode::Mask(0.5) } else { mspec.alpha_mode };
        let additive = mspec.unlit;

        // De-index this group: one vertex per distinct (position, uv) corner.
        let mut remap: HashMap<(u32, u32), u32> = HashMap::new();
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut uvs: Vec<[f32; 2]> = Vec::new();
        let mut indices: Vec<u32> = Vec::with_capacity(group.faces.len() * 3);
        let mut source_positions: Vec<usize> = Vec::new();
        for face in &group.faces {
            // Corners are in SOD winding: after the Z mirror that is already
            // counter-clockwise (front-facing) for Bevy. Reversing it turned
            // FO4 hulls inside out in the viewer.
            for &(p, u) in face {
                let (Some(pos), Some(uv)) = (mesh.positions.get(p as usize), mesh.uvs.get(u as usize)) else {
                    continue;
                };
                let idx = *remap.entry((p, u)).or_insert_with(|| {
                    positions.push(mirror(pos.map(|v| v * ctx.scale)));
                    uvs.push(if rules.clamps_texture_coordinates { uv.map(|c| c.clamp(0.0, 1.0)) } else { *uv });
                    source_positions.push(p as usize);
                    (positions.len() - 1) as u32
                });
                indices.push(idx);
            }
        }
        indices.truncate(indices.len() / 3 * 3);
        if indices.is_empty() {
            continue;
        }
        let by_position = normals.get_or_insert_with(|| mesh_normals(mesh, attributes.and_then(|a| a.normals.as_deref()), mirror));
        let normals: Vec<[f32; 3]> = source_positions.iter().map(|&p| by_position[p]).collect();

        let triangles = indices.len() / 3;

        let usage = if construction.is_some() {
            RenderAssetUsages::default()
        } else {
            RenderAssetUsages::RENDER_WORLD
        };
        let mut bevy_mesh = Mesh::new(PrimitiveTopology::TriangleList, usage)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_indices(Indices::U32(indices));
        if let Some(attributes) = attributes {
            if let Some(values) = &attributes.tangents {
                let values: Option<Vec<[f32; 4]>> = source_positions.iter().map(|&i| values.get(i).map(|v| [v[0],v[1],-v[2],-v[3]])).collect();
                if let Some(values) = values { bevy_mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, values); }
            }
            if let Some(values) = &attributes.colors {
                let values: Option<Vec<[f32; 4]>> = source_positions.iter().map(|&i| values.get(i).copied()).collect();
                if let Some(values) = values { bevy_mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, values); }
            }
            if let Some(values) = &attributes.uv1 {
                let values: Option<Vec<[f32; 2]>> = source_positions.iter().map(|&i| values.get(i).copied()).collect();
                if let Some(values) = values { bevy_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, values); }
            }
        }
        let normal = normal.filter(|_| bevy_mesh.generate_tangents().is_ok());
        let mut normal_present = normal.is_some();
        bumped |= normal_present;

        let lm = model.lighting_material(&group.material);
        let team = native.is_none() && crate::render::hulls::is_team_material(&group.material);
        // `unlit_group` follows the group's own material, as before: a group that glows only through its
        // mesh keeps the lit Bevy material wherever the hull look is not drawn.
        let unlit_group = additive || lm.is_some_and(|m| m.self_illuminating) || ctx.unlit;
        let self_illum = lm.is_some_and(|m| m.self_illuminating);
        let own_color = if let (true, true, Some(m)) = (ctx.diffuse_tint, unlit_group, lm) {
            let [r, g, b] = m.diffuse;
            // The lit hull path multiplies these numbers as stored (gamma space, `hulls.wesl`); the
            // sRGB-decoded value times the (sRGB-decoded) texture is that multiply for a pure power law.
            Color::srgb(r, g, b)
        } else {
            Color::WHITE
        };
        let base_color = if team { ctx.team } else { own_color };
        let mut material = if let Some((pbr_model, source)) = native {
            pbr::material(&mut ctx.textures, pbr_model, source, ctx.normal_maps, ctx.unlit, stats,
            )
        } else { StandardMaterial {
            base_color,
            base_color_texture: texture,
            normal_map_texture: normal,
            perceptual_roughness: if spec.is_some() { 1.0 } else { 0.6 },
            metallic_roughness_texture: spec,
            emissive: if glow.is_some() { LinearRgba::WHITE } else { LinearRgba::BLACK },
            emissive_texture: glow,
            alpha_mode,
            unlit: unlit_group,
            double_sided: two_sided,
            cull_mode: if two_sided { None } else { Some(Face::Back) },
            reflectance: mspec.reflectance,
            ..default()
        }};
        if native.is_some() && material.normal_map_texture.is_some() && bevy_mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_none() {
            // A glTF normal texture can select UV1. Tangent generation uses UV0;
            // temporarily use the selected coordinates without changing the asset.
            let uv0 = if material.normal_map_channel == bevy::mesh::UvChannel::Uv1 {
                match (bevy_mesh.attribute(Mesh::ATTRIBUTE_UV_0).cloned(), bevy_mesh.attribute(Mesh::ATTRIBUTE_UV_1).cloned(),
                ) {
                    (Some(uv0), Some(uv1)) => { bevy_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv1); Some(uv0) }
                    _ => None,
                }
            } else { None };
            let generated = bevy_mesh.generate_tangents();
            if let Some(uv0) = uv0 { bevy_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv0); }
            if generated.is_err() {
                warn!("{}: unable to generate native normal-map tangents for node {node_index}", ctx.model_key);
                material.normal_map_texture = None;
            }
        }
        normal_present |= material.normal_map_texture.is_some();
        bumped |= normal_present;
        // A dilithium moon's glow shell keeps the model's own material and diffuse colour (the Stock look draws
        // a lighting model 0 material unlit, `render/stock/hulls.rs`); Refit's dark shell is put on by `rock::moon_shell_look` (RND-05).
        let moon_shell = crate::render::rock::is_moon_shell(&group.material);
        // A texture with a surface recipe: the part becomes a rock once baked, its
        // surface looked up about the mesh's centre over its extents.
        let rock = maps.diffuse.as_deref().filter(|n| crate::render::surfaces::recipe_text(ctx.textures.vfs, n).is_some()).map(|n| {
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for p in &mesh.positions {
                for a in 0..3 {
                    lo[a] = lo[a].min(p[a]);
                    hi[a] = hi[a].max(p[a]);
                }
            }
            let c: [f32; 3] = std::array::from_fn(|a| (lo[a] + hi[a]) * 0.5);
            let ext: [f32; 3] = std::array::from_fn(|a| ((hi[a] - lo[a]) * 0.5 * ctx.scale).max(1e-4));
            crate::render::rock::RockPart {
                recipe: n.to_owned(),
                centre: Vec3::from(mirror(c)) * ctx.scale,
                inv_extent: Vec3::from(ext.map(|e| 1.0 / e)),
                // A dilithium moon: its model has a `glowdmoon` shell (a mesh node of its own).
                moon: model.nodes.iter().any(|n| matches!(&n.kind, NodeKind::Mesh(m) if m.groups.iter().any(|g| crate::render::rock::is_moon_shell(&g.material)))),
            }
        });
        let moon = if moon_shell {
            Some(crate::render::rock::MoonKind::Shell)
        } else {
            rock.as_ref().filter(|r| r.moon).map(|_| crate::render::rock::MoonKind::Rock)
        };
        // Only a SOD's additive and blended groups follow the original's rule for them; an M3D's keep Bevy's materials
        // (nothing measured or read for that format).
        use crate::render::hulls::HullBlend;
        let blend = if model.format == sta_assets::model::SourceFormat::Sod { HullBlend::from_name(drawn_blend(group, glow_mesh)) } else { HullBlend::Solid };
        let hull = (native.is_none() && !ctx.unlit && (rock.is_none() || moon.is_some())).then_some(crate::render::hulls::HullPart {
            self_illum,
            mesh_glow: glow_mesh,
            mapped_bump,
            bump_flag: sod_group && mesh.flags & sta_assets::model::Mesh::BUMP != 0,
            stock: lm.map(crate::render::stock::hulls::StockLight::from_material),
            team,
            blend,
            effect: false,
            tested: sod_group && drawn_blend(group, glow_mesh) == sta_assets::model::BLEND_TESTED,
        },
        );
        // An effect model's additive group (a model beam) is flat in the colour its base colour carries (`diffuse_tint`):
        // a white model 0 material under that tint.
        let hull = if native.is_none() && ctx.diffuse_tint && unlit_group && blend == HullBlend::Add {
            let flat = crate::render::stock::hulls::StockLight { diffuse: [1.0; 3], power: 1.0, ..default() };
            Some(crate::render::hulls::HullPart { stock: Some(flat), blend, effect: true, ..default() })
        } else {
            hull
        };
        // Read off the local mesh, before it is handed to the renderer; only a hull part's death sparks use it.
        let sample = hull.filter(|h| !h.effect).and_then(|_| bevy_mesh.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3().map(crate::render::hulls::hull_sample));
        let pieces = hull.filter(|h| !h.effect).and_then(|_| crate::render::hulls::hull_triangles(&bevy_mesh));
        let plain = PlainLook { colour: team.then_some(own_color), texture: plain_texture, bump: plain_bump };
        let plain = (plain != PlainLook::default()).then_some(plain);
        let part = CachedPart {
            mesh: ctx.meshes.add(bevy_mesh),
            material: ctx.materials.add(material),
            team,
            bumped: normal_present,
            triangles,
            rock,
            hull,
            sample,
            pieces,
            moon,
            plain,
        };
        if let Some(cache) = ctx.parts.as_mut() {
            cache.map.insert(cache_key, part.clone());
        }
        let maps = mapped(ctx, &part);
        spawn_part(ctx, &part, parent, (node_index, group_index), flipbook, maps,
            construction.map(|(_, root, stage)| (root, reveal.unwrap(), stage)),
            stats,
        );
    }
    if bumped {
        stats.bump_meshes += 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_part(ctx: &mut SpawnCtx, part: &CachedPart, parent: Entity, surface: (usize, usize), flipbook: Option<&(String, f32)>,
    maps: Option<crate::render::mapped::HullMaps>,
    construction: Option<(
        Entity,
        std::sync::Arc<crate::render::construction::ConstructionSource>,
        usize,
    )>,
    stats: &mut SpawnStats,
) {
    let mut private = None;
    let mesh = if let Some((root, source, completed)) = construction {
        if let Some(mut partial) = ctx.meshes.get(&part.mesh).cloned() {
            partial.insert_indices(Indices::U32(source.indices(completed)));
            partial.asset_usage = RenderAssetUsages::default();
            let handle = ctx.meshes.add(partial);
            private = Some((root, source, completed, handle.clone()));
            handle
        } else {
            warn!("construction mesh source unavailable; withholding full mesh");
            return;
        }
    } else {
        part.mesh.clone()
    };
    stats.triangles += part.triangles;
    stats.meshes += 1;
    let mut e = ctx.commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(part.material.clone()),
        crate::render::appearance::ModelPart { node: surface.0, group: surface.1, base: part.material.clone() },
        Transform::IDENTITY,
        ChildOf(parent),
    ));
    if let Some((owner, source, completed, partial)) = private {
        e.insert(crate::render::construction::ConstructionPart {
            owner,
            original: part.mesh.clone(),
            partial,
            source,
            completed,
            build_seconds: None,
        });
    }
    if part.team {
        e.insert(TeamPart);
    }
    if let Some(plain) = &part.plain {
        e.insert(plain.clone());
    }
    if let Some(r) = &part.rock {
        e.insert(r.clone());
    }
    if let Some(h) = part.hull {
        e.insert(h);
        if let Some(sample) = &part.sample {
            e.insert(sample.clone());
        }
        if let Some(pieces) = &part.pieces {
            e.insert(pieces.clone());
        }
    }
    if let Some(maps) = maps {
        e.insert(maps);
    }
    if let Some(kind) = part.moon {
        e.insert(crate::render::rock::MoonPart { source: part.material.clone(), kind });
    }
    if let Some((animation, offset)) = flipbook {
        e.insert(UvFlipbook {
            animation: animation.clone(),
            offset: *offset,
            material: part.material.clone(),
        });
        stats.flipbooks += 1;
    }
}

/// Plays node animation (SOD and M3D): a step flipbook, evenly spaced keys.
#[allow(clippy::type_complexity)]
pub fn animate(
    clock: Res<crate::clock::AnimClock>,
    mut q: Query<(&NodeAnim, &mut Transform), (Without<crate::render::anim::AmbientGate>, Without<crate::render::anim::WithModel>)>,
) {
    let t = clock.wall() as f32;
    for (anim, mut tf) in &mut q {
        *tf = anim.loop_at(t);
    }
}

/// A version 1.93 SOD written here (no game data): one lighting material that is not
/// self-illuminating and, under a root, one single-triangle mesh per texture material named
/// (for tests, of the crates above too).
pub fn sod_with_texture_materials(texture_materials: &[&str]) -> Vec<u8> {
    sod_with_mesh_flags(texture_materials, 0)
}

/// A version 1.93 SOD of one mesh per texture material, each carrying the given mesh flags.
fn sod_with_mesh_flags(texture_materials: &[&str], mesh_flags: u32) -> Vec<u8> {
    fn s(d: &mut Vec<u8>, t: &str) {
        d.extend_from_slice(&(t.len() as u16).to_le_bytes());
        d.extend_from_slice(t.as_bytes());
    }
    fn f(d: &mut Vec<u8>, v: f32) {
        d.extend_from_slice(&v.to_le_bytes());
    }
    fn h(d: &mut Vec<u8>, v: u16) {
        d.extend_from_slice(&v.to_le_bytes());
    }
    let identity = |d: &mut Vec<u8>| Matrix34::IDENTITY.m.into_iter().for_each(|v| f(d, v));
    let mut d = b"Storm3D_SW".to_vec();
    f(&mut d, 1.93);
    h(&mut d, 1);
    s(&mut d, "plain");
    for v in [0.2, 0.2, 0.2, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 4.0] {
        f(&mut d, v);
    }
    d.push(2); // lighting model
    d.push(0); // not self-illuminating
    h(&mut d, 1 + texture_materials.len() as u16);
    h(&mut d, 0);
    s(&mut d, "root");
    s(&mut d, "");
    identity(&mut d);
    for (i, material) in texture_materials.iter().enumerate() {
        h(&mut d, 1);
        s(&mut d, &format!("part{i}"));
        s(&mut d, "root");
        identity(&mut d);
        s(&mut d, material);
        d.extend_from_slice(&mesh_flags.to_le_bytes()); // mesh flags (4 makes the mesh glow)
        d.extend_from_slice(&1u32.to_le_bytes()); // one texture
        s(&mut d, "skin");
        d.extend_from_slice(&0u32.to_le_bytes());
        s(&mut d, ""); // second texture
        h(&mut d, 0);
        h(&mut d, 3); // vertices
        h(&mut d, 1); // uvs
        h(&mut d, 1); // face groups
        for v in [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0] {
            f(&mut d, v);
        }
        f(&mut d, 0.5);
        f(&mut d, 0.5);
        h(&mut d, 1);
        s(&mut d, "plain");
        for p in [0, 1, 2] {
            h(&mut d, p);
            h(&mut d, 0);
        }
        d.push(1); // cull
        h(&mut d, 0);
    }
    h(&mut d, 0); // channels
    h(&mut d, 0); // anim refs
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bevy's shading of a normal-map texel on a quad, done on the CPU exactly as
    /// `apply_normal_mapping` does: N' = x*T + y*B + z*N with B = w * cross(N, T).
    /// The quad lies in the XY plane facing +Z; +u runs along +X, +v (down the
    /// image) along -Y.
    fn shade(texel: [u8; 3]) -> Vec3 {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default(),
        )
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_POSITION,
                vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0],
            ],
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
        )
            .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
        m.generate_tangents().unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(t)) = m.attribute(Mesh::ATTRIBUTE_TANGENT) else {
            panic!("no tangents")
        };
        let tan = Vec3::new(t[0][0], t[0][1], t[0][2]);
        let n = Vec3::Z;
        let b = t[0][3] * n.cross(tan);
        let nt = Vec3::new(texel[0] as f32, texel[1] as f32, texel[2] as f32) / 255.0 * 2.0 - 1.0;
        (nt.x * tan + nt.y * b + nt.z * n).normalize()
    }

    fn texel_from_height(f: impl Fn(u32, u32) -> u8) -> [u8; 3] {
        let mut img = sta_assets::Rgba {
            width: 8,
            height: 8,
            has_alpha: false,
            pixels: vec![0; 8 * 8 * 4],
        };
        for y in 0..8 {
            for x in 0..8 {
                let h = f(x, y);
                img.pixels[((y * 8 + x) * 4) as usize..][..4].copy_from_slice(&[h, h, h, 255]);
            }
        }
        let n = sta_assets::pixels::height_to_normal(&img);
        let i = ((3 * 8 + 3) * 4) as usize;
        [n.pixels[i], n.pixels[i + 1], n.pixels[i + 2]]
    }

    #[test]
    fn planet_atmosphere_shells_are_see_through() {
        let g = |b: &str| Group { material: String::new(), blend: b.into(), maps: Default::default(), faces: vec![] };
        // FO's planet SODs: the cloud shell over the ground must not hide it.
        let blend = |g: &Group| {
            let m = crate::render::materials::lookup(drawn_blend(g, false));
            (m.alpha_mode, m.unlit)
        };
        assert!(matches!(blend(&g("atmosphere")), (AlphaMode::Blend, false)));
        assert!(matches!(blend(&g("default")), (AlphaMode::Opaque, false)));
        assert!(matches!(blend(&g("Additive")), (AlphaMode::Add, true)));
        assert!(matches!(blend(&g("wormhole")), (AlphaMode::Blend, false)));
        // A glowing mesh draws every group opaque, whatever blend the file named.
        for named in ["alpha", "additive", "alphathreshold"] {
            assert!(matches!(crate::render::materials::lookup(drawn_blend(&g(named), true)).alpha_mode, AlphaMode::Opaque));
        }
    }

    #[test]
    fn height_maps_tilt_away_from_the_slope() {
        // Height rising toward +u (world +X): the lit normal must lean toward -X.
        let n = shade(texel_from_height(|x, _| (x * 30) as u8));
        assert!(n.x < -0.1 && n.y.abs() < 0.05, "u slope gave {n}");
        // Height rising down the image (+v, world -Y): the normal must lean toward +Y.
        let n = shade(texel_from_height(|_, y| (y * 30) as u8));
        assert!(n.y > 0.1 && n.x.abs() < 0.05, "v slope gave {n}");
    }

    #[test]
    fn direct3d_normal_maps_keep_their_meaning() {
        // A Direct3D (green-down) normal map texel leaning toward image-down (+v,
        // world -Y): after our conversion the lit normal must lean toward -Y.
        let mut img = sta_assets::Rgba {
            width: 1,
            height: 1,
            has_alpha: false,
            pixels: vec![128, 200, 220, 255],
        };
        sta_assets::pixels::convert_direct3d_normal_map(&mut img);
        let n = shade([img.pixels[0], img.pixels[1], img.pixels[2]]);
        assert!(n.y < -0.1, "D3D +v texel gave {n}");
    }

    #[test]
    fn matrix_conversion_mirrors_z() {
        // Translation (1, 2, 3) with identity axes.
        let m = Matrix34 {
            m: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 3.0],
        };
        let t = to_bevy(&m);
        assert_eq!(t.translation, Vec3::new(1.0, 2.0, -3.0));
        // A point transformed in SOD space then mirrored equals mirror then Bevy transform.
        let r = Matrix34 {
            m: [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 5.0, 0.0, 7.0],
        };
        let p = [1.0, 2.0, 3.0];
        let expect = Vec3::from(mirror(r.transform_point(p)));
        let got = to_bevy(&r).transform_point(Vec3::from(mirror(p)));
        assert!((expect - got).length() < 1e-5, "{expect} vs {got}");
    }

    #[test]
    fn a_node_plays_matrix_and_scale_channels_together() {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;

        let matrix = |x| Matrix34 { m: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, x, 0.0, 0.0] };
        let model = Model {
            format: sta_assets::model::SourceFormat::Sod,
            version: 1.93,
            materials: vec![],
            nodes: vec![sta_assets::model::Node { name: "pod".into(), parent: None, children: vec![], transform: Matrix34::IDENTITY, kind: NodeKind::Null }],
            channels: vec![
                sta_assets::model::Channel { node: "pod".into(), period: 0.5, keys: Keys::Scale(vec![1.0, 2.0, 3.0, 4.0]) },
                sta_assets::model::Channel { node: "pod".into(), period: 1.0, keys: Keys::Matrix(vec![matrix(0.0), matrix(10.0), matrix(0.0)]) },
            ],
            flipbooks: vec![], warnings: vec![], pbr: None,
        };
        let vfs = sta_vfs::Vfs::default();
        let sprites = SpriteTable::default();
        let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
        let mut cache = crate::render::textures::TextureCache::default();
        let mut world = World::new();
        let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut ctx = SpawnCtx {
                commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                team: Color::WHITE, borg: false, sprites: &sprites, damage: crate::render::model_scene::DamageNodes::LeftOut,
                normal_maps: false, parts: None, model_key: "pod".into(), unlit: false,
                scale: 1.0, diffuse_tint: false,
            };
            spawn(&mut ctx, &model, root);
        }
        queue.apply(&mut world);
        let mut q = world.query::<&NodeAnim>();
        let track = q.single(&world).expect("one combined node track");
        let pose = track.pose_at(0.625);
        assert_eq!(pose.translation.x, 10.0);
        assert_eq!(pose.scale, Vec3::splat(4.0));
        assert_eq!(track.loop_at(0.625).scale, Vec3::splat(2.0));
    }

    /// A node under `hardpoints` keeps the place the file gives it, whatever track names it; so does the first of two
    /// nodes with one name.
    #[test]
    fn a_track_moves_the_last_node_of_its_name_and_none_under_hardpoints() {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;

        let matrix = |x| Matrix34 { m: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, x, 0.0, 0.0] };
        let node = |name: &str, parent, children: &[usize]| sta_assets::model::Node {
            name: name.into(), parent, children: children.to_vec(), transform: Matrix34::IDENTITY, kind: NodeKind::Null,
        };
        let track = |name: &str| sta_assets::model::Channel { node: name.into(), period: 1.0, keys: Keys::Matrix(vec![matrix(0.0), matrix(10.0), matrix(0.0)]) };
        let model = Model {
            format: sta_assets::model::SourceFormat::Sod,
            version: 1.93,
            materials: vec![],
            nodes: vec![
                node("root", None, &[1, 4, 5]), node("Hardpoints", Some(0), &[2]), node("mount", Some(1), &[3]), node("hp01", Some(2), &[]),
                node("arm", Some(0), &[]), node("Arm", Some(0), &[]),
            ],
            channels: vec![track("mount"), track("hp01"), track("arm")],
            flipbooks: vec![], warnings: vec![], pbr: None,
        };
        let mut model = model;
        model.nodes[2].transform = Matrix34 { m: [2.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 1.0, 5.0, 6.0, 7.0] };
        let vfs = sta_vfs::Vfs::default();
        let sprites = SpriteTable::default();
        let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
        let mut cache = crate::render::textures::TextureCache::default();
        let mut world = World::new();
        let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut ctx = SpawnCtx {
                commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                team: Color::WHITE, borg: false, sprites: &sprites, damage: crate::render::model_scene::DamageNodes::LeftOut,
                normal_maps: false, parts: None, model_key: "arm".into(), unlit: false,
                scale: 1.0, diffuse_tint: false,
            };
            spawn(&mut ctx, &model, root);
        }
        queue.apply(&mut world);
        let mut q = world.query::<(&Name, &NodeAnim)>();
        let moving: Vec<&str> = q.iter(&world).map(|(name, _)| name.as_str()).collect();
        assert_eq!(moving, ["Arm"], "of two nodes with one name the last in the file takes the track");
        // Another format keeps every node of a name and the tracks under its hardpoints.
        let mut other = World::new();
        let root = other.spawn((Transform::IDENTITY, Visibility::default())).id();
        let mut queue = CommandQueue::default();
        {
            let modern = Model { format: sta_assets::model::SourceFormat::M3d, ..model.clone() };
            let mut commands = Commands::new(&mut queue, &other);
            let mut ctx = SpawnCtx {
                commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                team: Color::WHITE, borg: false, sprites: &sprites, damage: crate::render::model_scene::DamageNodes::LeftOut,
                normal_maps: false, parts: None, model_key: "arm".into(), unlit: false,
                scale: 1.0, diffuse_tint: false,
            };
            spawn(&mut ctx, &modern, root);
        }
        queue.apply(&mut other);
        assert_eq!(other.query::<&NodeAnim>().iter(&other).count(), 4, "every named node of another format takes its track");
        // A node of a SOD file is drawn without the size its axes carry.
        let mut q = world.query::<(&Name, &Transform)>();
        let sized = q.iter(&world).find(|(name, _)| name.as_str() == "mount").expect("the node is spawned").1;
        assert!((sized.scale - Vec3::ONE).length() < 1e-5, "{:?}", sized.scale);
        assert_eq!(sized.translation, to_bevy(&Matrix34 { m: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 5.0, 6.0, 7.0] }).translation);
    }

    /// Armada I cuts the texture coordinates of a model to the picture; the other games leave them.
    #[test]
    fn armada_one_cuts_texture_coordinates_to_the_picture() {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;
        use bevy::mesh::VertexAttributeValues;

        let sod = sta_assets::a2fmt::sod::Sod::parse(&sod_with_texture_materials(&["default"])).expect("the written SOD parses");
        let mut model = Model::from_sod(&sod);
        for node in &mut model.nodes {
            if let NodeKind::Mesh(mesh) = &mut node.kind {
                mesh.uvs = vec![[-0.5, 0.25], [1.5, 2.0], [0.75, -3.0]];
            }
        }
        let built = |profile: sta_content::Profile| {
            let vfs = sta_vfs::Vfs::default();
            let sprites = SpriteTable::default();
            let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
            let mut cache = crate::render::textures::TextureCache::default();
            let mut parts = PartCache::default();
            parts.set_game(profile);
            let mut world = World::new();
            let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
            let mut queue = CommandQueue::default();
            {
                let mut commands = Commands::new(&mut queue, &world);
                let mut ctx = SpawnCtx {
                    commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                    textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                    team: Color::WHITE, borg: false, sprites: &sprites, damage: crate::render::model_scene::DamageNodes::LeftOut,
                    normal_maps: false, parts: Some(&mut parts), model_key: "cut".into(), unlit: false,
                    scale: 1.0, diffuse_tint: false,
                };
                spawn(&mut ctx, &model, root);
            }
            queue.apply(&mut world);
            let mut q = world.query::<&Mesh3d>();
            let mut all: Vec<[f32; 2]> = Vec::new();
            for mesh in q.iter(&world) {
                let Some(VertexAttributeValues::Float32x2(uvs)) = meshes.get(&mesh.0).and_then(|m| m.attribute(Mesh::ATTRIBUTE_UV_0)) else { panic!("a built mesh has coordinates") };
                all.extend(uvs.iter().copied());
            }
            assert!(!all.is_empty(), "the model has a mesh");
            all
        };
        let within = |uv: &[f32; 2]| uv.iter().all(|c| (0.0..=1.0).contains(c));
        assert!(built(sta_content::Profile::Sta1Classic).iter().all(within), "Armada I keeps every coordinate in the picture");
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4, sta_content::Profile::Native] {
            assert!(!built(profile).iter().all(within), "{profile:?} leaves the coordinates as the file has them");
        }
    }

    /// A written SOD whose picture is not installed: only the `alphathreshold` mesh is cut, and a mesh under a
    /// reflected node keeps one complete face and its node's transform.
    #[test]
    fn without_a_picture_only_an_alpha_tested_material_cuts() {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;
        let sod = sta_assets::a2fmt::sod::Sod::parse(&sod_with_texture_materials(&["default", "opaque", "alphathreshold"]))
            .expect("the written SOD parses");
        let mut model = Model::from_sod(&sod);
        // A second half under a reflected transform, sharing the first half's texture.
        let wing = model.nodes.iter().position(|n| n.name == "part1").unwrap();
        model.nodes[wing].transform.m[0] = -1.0;
        model.nodes[wing].transform.m[9] = -4.0;
        let vfs = sta_vfs::Vfs::default();
        let sprites = SpriteTable::default();
        let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
        let mut cache = crate::render::textures::TextureCache::default();
        let mut world = World::new();
        let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut ctx = SpawnCtx {
                commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                team: Color::WHITE, borg: false, sprites: &sprites, damage: crate::render::model_scene::DamageNodes::LeftOut,
                normal_maps: false, parts: None, model_key: "written".into(), unlit: false,
                scale: 1.0, diffuse_tint: false,
            };
            spawn(&mut ctx, &model, root);
        }
        queue.apply(&mut world);
        let view = crate::render::hulls::HullView::default();
        let mut cut = std::collections::BTreeMap::new();
        let mut q = world.query::<(&crate::render::appearance::ModelPart, &MeshMaterial3d<StandardMaterial>, &crate::render::hulls::HullPart, &Mesh3d, &ChildOf)>();
        for (part, material, hull, mesh, parent) in q.iter(&world) {
            let material = materials.get(&material.0).expect("spawned material");
            let params = crate::render::hulls::hull_material(material, hull, &view).params;
            let mesh = meshes.get(&mesh.0).expect("submitted submesh");
            assert_eq!(mesh.count_vertices(), 3, "one complete face per half");
            if part.node == wing {
                let node = world.get::<Transform>(parent.parent()).expect("reflected node transform");
                assert_eq!(node.transform_point(Vec3::X), Vec3::new(-5.0, 0.0, 0.0));
                assert_eq!(material.alpha_mode, AlphaMode::Opaque);
            }
            cut.insert(model.nodes[part.node].name.clone(), params.cut.x);
        }
        assert_eq!(cut.get("part0"), Some(&0.0), "a default mesh without a picture is whole: {cut:?}");
        assert_eq!(cut.get("part1"), Some(&0.0), "an opaque mesh must not cut by texture alpha: {cut:?}");
        assert_eq!(cut.get("part2"), Some(&1.0), "an alphathreshold mesh cuts by texture alpha: {cut:?}");
    }

    /// A `default` group is cut out at half alpha when its picture's file has an alpha channel: a 32-bit TGA or an
    /// uncompressed DDS with an alpha mask, never a block-compressed DDS, a glowing mesh, another name, a file before
    /// version 1.7 or another model format. `alphathreshold` cuts whatever the file is. Rule: `materials::default_cut`.
    #[test]
    fn a_default_group_is_cut_by_the_alpha_channel_of_its_pictures_file() {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;
        use sta_assets::model::{Maps, Node, SourceFormat};
        let root_dir = std::env::temp_dir().join(format!("sta64-default-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root_dir);
        let dir = root_dir.join("Data/textures/rgb");
        std::fs::create_dir_all(&dir).unwrap();
        // The texels of every picture are opaque: only the file's header differs.
        for (name, bits) in [("alpha32", 32u8), ("plain24", 24)] {
            let mut tga = vec![0u8; 18];
            (tga[2], tga[12], tga[14], tga[16], tga[17]) = (2, 1, 1, bits, if bits == 32 { 8 } else { 0 });
            tga.extend(vec![255u8; usize::from(bits) / 8]);
            std::fs::write(dir.join(format!("{name}.tga")), tga).unwrap();
        }
        let dds = |side: u32, flags: u32, fourcc: &[u8; 4], bits: u32, alpha: u32, data: &[u8]| {
            let mut words = vec![124, 0x100f, side, side, 4, 0, 0];
            words.extend([0; 11]);
            words.extend([32, flags, u32::from_le_bytes(*fourcc), bits, 0xff0000, 0xff00, 0xff, alpha, 0x1000, 0, 0, 0, 0]);
            let mut file = b"DDS ".to_vec();
            file.extend(words.iter().flat_map(|w: &u32| w.to_le_bytes()));
            file.extend(data);
            file
        };
        std::fs::write(dir.join("packed.dds"), dds(4, 0x4, b"DXT5", 0, 0, &[255; 16])).unwrap();
        std::fs::write(dir.join("masked.dds"), dds(1, 0x41, &[0; 4], 32, 0xff00_0000, &[255; 4])).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&root_dir, None).unwrap();
        let sprites = SpriteTable::default();
        let mesh = |name: &str, blend: &str, picture: &str, flags: u32| Node {
            name: name.into(),
            parent: None,
            children: vec![],
            transform: Matrix34::IDENTITY,
            kind: NodeKind::Mesh(ModelMesh {
                positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
                uvs: vec![[0.5, 0.5]],
                groups: vec![Group { material: "plain".into(), blend: blend.into(), maps: Maps { diffuse: Some(picture.into()), alternate: Some(if picture == "alpha32" { "plain24" } else { "alpha32" }.into()), ..Maps::default() }, faces: vec![[(0, 0), (1, 0), (2, 0)]] }],
                two_sided: false,
                flags,
            }),
        };
        let newest = vec![
            (mesh("alpha32", "Default", "alpha32", 0), true),
            (mesh("plain24", "default", "plain24", 0), false),
            (mesh("packed", "default", "packed", 0), false),
            (mesh("masked", "default", "masked", 0), true),
            (mesh("missing", "default", "absent", 0), false),
            (mesh("glowing", "default", "alpha32", ModelMesh::GLOWS), false),
            (mesh("opaque", "opaque", "alpha32", 0), false),
            (mesh("unknown", "nonesuch", "alpha32", 0), false),
            (mesh("threshold", "alphathreshold", "plain24", 0), true),
        ];
        let older = vec![(mesh("before 1.7", "default", "alpha32", 0), false)];
        let other = vec![(mesh("M3D", "default", "alpha32", 0), false)];
        // A name of the interface on a model: cut out in Armada I, blended in Armada II.
        let rare = |cut| vec![(mesh("rare", "Interface", "alpha32", 0), cut)];
        use sta_content::Profile::{Sta1Classic, Sta2Classic};
        // An assimilated craft draws the second picture, whose file decides nothing.
        for (game, format, version, cases, borg) in [
            (Sta2Classic, SourceFormat::Sod, 1.93, newest.clone(), false),
            (Sta2Classic, SourceFormat::Sod, 1.93, newest, true),
            (Sta2Classic, SourceFormat::Sod, 1.6, older, false),
            (Sta2Classic, SourceFormat::M3d, 1.93, other, false),
            (Sta2Classic, SourceFormat::Sod, 1.93, rare(false), false),
            (Sta1Classic, SourceFormat::Sod, 1.93, rare(true), false),
        ] {
            let (nodes, want): (Vec<Node>, Vec<bool>) = cases.into_iter().unzip();
            let model = Model { format, version, materials: vec![], nodes, channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None };
            let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
            let mut cache = crate::render::textures::TextureCache::default();
            let mut shared = PartCache::default();
            shared.set_game(game);
            let mut world = World::new();
            let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
            let mut queue = CommandQueue::default();
            {
                let mut commands = Commands::new(&mut queue, &world);
                let mut ctx = SpawnCtx {
                    commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                    textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                    team: Color::WHITE, borg, sprites: &sprites, damage: crate::render::model_scene::DamageNodes::LeftOut,
                    normal_maps: false, parts: Some(&mut shared), model_key: "written".into(), unlit: false,
                    scale: 1.0, diffuse_tint: false,
                };
                spawn(&mut ctx, &model, root);
            }
            queue.apply(&mut world);
            let view = crate::render::hulls::HullView::default();
            let mut seen = 0;
            let mut q = world.query::<(&crate::render::appearance::ModelPart, &MeshMaterial3d<StandardMaterial>, &crate::render::hulls::HullPart)>();
            for (part, material, hull) in q.iter(&world) {
                let name = &model.nodes[part.node].name;
                let material = materials.get(&material.0).expect("spawned material");
                assert_eq!(matches!(material.alpha_mode, AlphaMode::Mask(_)), want[part.node], "{name}");
                assert_eq!(crate::render::hulls::hull_material(material, hull, &view).params.cut.x > 0.5, want[part.node], "{name}");
                if want[part.node] {
                    // Drawn with relief the same part is whole.
                    let bumped = StandardMaterial { normal_map_texture: Some(Handle::default()), ..material.clone() };
                    let relief = crate::render::hulls::HullPart { mapped_bump: true, ..*hull };
                    assert_eq!(crate::render::hulls::hull_material(&bumped, &relief, &view).params.cut.x, 0.0, "{name} with relief");
                }
                seen += 1;
            }
            assert_eq!(seen, want.len(), "every mesh became a part");
        }
        let _ = std::fs::remove_dir_all(&root_dir);
    }

    /// An additive part of a sky model adds its picture's light at full strength: its texture is a copy with full
    /// alpha. The same part on a craft, and a sky's part that blends by alpha, keep the picture as it is. Invented files.
    #[test]
    fn an_additive_part_of_a_sky_ignores_its_pictures_alpha() {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;
        use sta_assets::model::{Maps, Node, SourceFormat};
        let root_dir = std::env::temp_dir().join(format!("sta64-sky-additive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root_dir);
        let dir = root_dir.join("Data/textures/rgb");
        std::fs::create_dir_all(&dir).unwrap();
        let mut tga = vec![0u8; 18];
        (tga[2], tga[12], tga[14], tga[16], tga[17]) = (2, 1, 1, 32, 8);
        tga.extend([200, 150, 100, 64]);
        std::fs::write(dir.join("haze.tga"), tga).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&root_dir, None).unwrap();
        let sprites = SpriteTable::default();
        let mesh = |blend: &str| Node {
            name: blend.into(),
            parent: None,
            children: vec![],
            transform: Matrix34::IDENTITY,
            kind: NodeKind::Mesh(ModelMesh {
                positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
                uvs: vec![[0.5, 0.5]],
                groups: vec![Group { material: "plain".into(), blend: blend.into(), maps: Maps { diffuse: Some("haze".into()), ..Maps::default() }, faces: vec![[(0, 0), (1, 0), (2, 0)]] }],
                two_sided: false,
                flags: 0,
            }),
        };
        let model = Model { format: SourceFormat::Sod, version: 1.93, materials: vec![], nodes: vec![mesh("additive"), mesh("alpha")], channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None };
        for (unlit, want) in [(true, [255, 64]), (false, [64, 64])] {
            let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
            let mut cache = crate::render::textures::TextureCache::default();
            let mut world = World::new();
            let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
            let mut queue = CommandQueue::default();
            {
                let mut commands = Commands::new(&mut queue, &world);
                let mut ctx = SpawnCtx {
                    commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                    textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                    team: Color::WHITE, borg: false, sprites: &sprites, damage: crate::render::model_scene::DamageNodes::LeftOut,
                    normal_maps: false, parts: None, model_key: "written".into(), unlit,
                    scale: 1.0, diffuse_tint: false,
                };
                spawn(&mut ctx, &model, root);
            }
            queue.apply(&mut world);
            let mut seen = 0;
            let mut q = world.query::<(&crate::render::appearance::ModelPart, &MeshMaterial3d<StandardMaterial>)>();
            for (part, material) in q.iter(&world) {
                let material = materials.get(&material.0).expect("spawned material");
                let image = images.get(material.base_color_texture.as_ref().expect("a picture")).expect("the image");
                let data = image.data.as_ref().expect("texels");
                assert_eq!(data[3], want[part.node], "{} unlit {unlit}", model.nodes[part.node].name);
                assert_eq!(data[..3], [100, 150, 200], "the colours stay");
                seen += 1;
            }
            assert_eq!(seen, 2);
        }
        let _ = std::fs::remove_dir_all(&root_dir);
    }

    /// A blended table entry of a file before 1.7 reaches its hull part as a blend that also tests; a glowing mesh's
    /// part and a group named `alpha` do not test.
    #[test]
    fn a_blended_table_entry_marks_its_hull_part_as_tested() {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;
        use sta_assets::model::{Maps, Node, SourceFormat, BLEND_TESTED};
        let mesh = |name: &str, blend: &str, flags: u32| Node {
            name: name.into(),
            parent: None,
            children: vec![],
            transform: Matrix34::IDENTITY,
            kind: NodeKind::Mesh(ModelMesh {
                positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
                uvs: vec![[0.5, 0.5]],
                groups: vec![Group { material: "plain".into(), blend: blend.into(), maps: Maps::default(), faces: vec![[(0, 0), (1, 0), (2, 0)]] }],
                two_sided: false,
                flags,
            }),
        };
        let nodes = vec![mesh("table", BLEND_TESTED, 0), mesh("named", "alpha", 0), mesh("glowing", BLEND_TESTED, ModelMesh::GLOWS)];
        let model = Model { format: SourceFormat::Sod, version: 1.6, materials: vec![], nodes, channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None };
        let vfs = sta_vfs::Vfs::default();
        let sprites = SpriteTable::default();
        let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
        let mut cache = crate::render::textures::TextureCache::default();
        let mut world = World::new();
        let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut ctx = SpawnCtx {
                commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                team: Color::WHITE, borg: false, sprites: &sprites, damage: crate::render::model_scene::DamageNodes::LeftOut,
                normal_maps: false, parts: None, model_key: "table".into(), unlit: false,
                scale: 1.0, diffuse_tint: false,
            };
            spawn(&mut ctx, &model, root);
        }
        queue.apply(&mut world);
        let mut q = world.query::<(&crate::render::appearance::ModelPart, &crate::render::hulls::HullPart)>();
        let mut tested: Vec<(usize, bool, crate::render::hulls::HullBlend)> = q.iter(&world).map(|(p, h)| (p.node, h.tested, h.blend)).collect();
        tested.sort_by_key(|t| t.0);
        use crate::render::hulls::HullBlend;
        assert_eq!(tested, [(0, true, HullBlend::Alpha), (1, false, HullBlend::Alpha), (2, false, HullBlend::Solid)]);
    }

    /// A mesh with a team group and a plain group, authored `alpha` blended, spawned with the given mesh
    /// flags and group lighting materials; the hull parts it makes, by group.
    fn glow_parts(flags: u32, lit_groups: [bool; 2]) -> Vec<(usize, bool, AlphaMode)> {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;
        let sod = sta_assets::a2fmt::sod::Sod::parse(&sod_with_texture_materials(&["alpha"])).unwrap();
        let mut model = Model::from_sod(&sod);
        for (name, lit) in [("Team_stripe", lit_groups[0]), ("plain", lit_groups[1])] {
            let mut m = model.materials[0].clone();
            m.name = name.into();
            m.self_illuminating = lit;
            model.materials.retain(|x| !x.name.eq_ignore_ascii_case(name));
            model.materials.push(m);
        }
        let NodeKind::Mesh(mesh) = &mut model.nodes[1].kind else { panic!("fixture mesh") };
        mesh.flags = flags;
        let mut stripe = mesh.groups[0].clone();
        stripe.material = "Team_stripe".into();
        mesh.groups.push(stripe);
        let sprites = SpriteTable::parse(b"sprite_table\n@reference=64\n");
        let vfs = sta_vfs::Vfs::default();
        let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
        let mut cache = crate::render::textures::TextureCache::default();
        let mut world = World::new();
        let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut ctx = SpawnCtx {
                commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                team: Color::srgb(1.0, 0.0, 0.0), borg: false, sprites: &sprites, damage: crate::render::model_scene::DamageNodes::LeftOut,
                normal_maps: false, parts: None, model_key: "glow".into(), unlit: false,
                scale: 1.0, diffuse_tint: false,
            };
            spawn(&mut ctx, &model, root);
        }
        queue.apply(&mut world);
        let mut q = world.query::<(&crate::render::appearance::ModelPart, &crate::render::hulls::HullPart)>();
        let mut out: Vec<_> = q.iter(&world).map(|(p, h)| (p.group, h.mesh_glow, materials.get(&p.base).unwrap().alpha_mode)).collect();
        out.sort_by_key(|o| o.0);
        out
    }

    /// The glow flag is read from the file's bytes into the model.
    #[test]
    fn a_written_glow_flag_reaches_the_model() {
        for (flags, glows) in [(4, true), (0, false), (2, false)] {
            let sod = sta_assets::a2fmt::sod::Sod::parse(&sod_with_mesh_flags(&["default"], flags)).unwrap();
            let model = Model::from_sod(&sod);
            let mesh = model.nodes.iter().find_map(|n| n.mesh()).unwrap();
            assert_eq!(mesh.flags, flags);
            assert_eq!(model.mesh_glows(mesh), glows, "flags {flags}");
        }
    }

    /// A mesh glows whole (team groups too, drawn opaque) when its flag or any group's material says so.
    #[test]
    fn a_glowing_mesh_glows_on_every_group_and_draws_opaque() {
        for (flags, lit, glows) in [(4, [false, false], true), (0, [false, true], true), (0, [true, false], true), (0, [false, false], false)] {
            let parts = glow_parts(flags, lit);
            assert_eq!(parts.len(), 2);
            for (group, self_illum, alpha_mode) in parts {
                assert_eq!(self_illum, glows, "flags {flags} lit {lit:?} group {group}");
                assert!(matches!(alpha_mode, AlphaMode::Opaque) == glows, "an authored alpha blend is swapped for opaque only when glowing");
            }
        }
    }

    /// One mesh sharing a texture across paint and plain metal, with an independent
    /// green sprite. Test the renderer inputs rather than inferring tint from names.
    #[test]
    fn team_paint_does_not_recolour_ordinary_faces_or_sprite_nodes() {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;
        use crate::render::hulls::{HullPart, HullView, hull_material};
        use sta_assets::model::Node;

        let sod = sta_assets::a2fmt::sod::Sod::parse(&sod_with_texture_materials(&["default"])).unwrap();
        let mut model = Model::from_sod(&sod);
        let mut paint = model.materials[0].clone();
        paint.name = "Team_stripe".into();
        paint.self_illuminating = true;
        model.materials.push(paint);
        let NodeKind::Mesh(mesh) = &mut model.nodes[1].kind else { panic!("fixture mesh") };
        let mut stripe = mesh.groups[0].clone();
        stripe.material = "TEAM_stripe".into();
        mesh.groups.push(stripe);
        model.nodes[1].children.push(2);
        model.nodes.push(Node {
            name: "lamp_1".into(), parent: Some(1), children: vec![],
            transform: Matrix34::IDENTITY, kind: NodeKind::Sprite,
        });

        let sprites = SpriteTable::parse(
            b"sprite_table\n@reference=64\n@tmaterial=additive\nlight tex 0 0 64 64\n@sprite_node lamp light const (1,1) (0,1,0) billboard\n",
        );
        let vfs = sta_vfs::Vfs::default();
        let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
        let mut cache = crate::render::textures::TextureCache::default();
        let mut parts = PartCache::default();
        for team in [Color::srgb(1.0, 0.0, 0.0), Color::srgb(0.0, 0.0, 1.0)] {
            let mut world = World::new();
            let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
            let mut queue = CommandQueue::default();
            {
                let mut commands = Commands::new(&mut queue, &world);
                let mut ctx = SpawnCtx {
                    commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                    textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                    team, borg: false, sprites: &sprites, damage: crate::render::model_scene::DamageNodes::LeftOut,
                    normal_maps: false, parts: Some(&mut parts), model_key: "striped".into(), unlit: false,
                    scale: 1.0, diffuse_tint: false,
                };
                spawn(&mut ctx, &model, root);
            }
            queue.apply(&mut world);
            let lamp = world.query_filtered::<&SpriteFx, Without<TeamPart>>().single(&world).unwrap();
            assert_eq!(lamp.colour, [0.0, 1.0, 0.0]);
            assert_eq!(materials.get(&lamp.material).unwrap().base_color, Color::srgb(0.0, 1.0, 0.0));

            let mut faces = world.query::<(&crate::render::appearance::ModelPart, &HullPart, Has<TeamPart>)>();
            assert_eq!(faces.iter(&world).count(), 2);
            for (part, hull, marked) in faces.iter(&world) {
                let painted = part.group == 1;
                let source = materials.get(&part.base).unwrap();
                assert_eq!(source.base_color, if painted { team } else { Color::WHITE });
                assert_eq!(marked, painted);
                // These are the three distinct lighting paths for legacy ships.
                for (stock, a1) in [(true, true), (true, false), (false, false)] {
                    let mut view = HullView::default();
                    view.set_stock(stock);
                    view.set_armada_one(a1);
                    let params = hull_material(source, hull, &view).params;
                    assert_eq!(params.tint.w > 0.0, painted);
                    assert_eq!(params.mdif.w > 0.0, painted && stock);
                    // The painted group's material glows, so the whole mesh does (the plain group too).
                    // (Armada I draws no mesh glow: only the painted group's own material glows there.)
                    assert_eq!(params.amb.w > 0.0, painted || !a1);
                }
            }
        }
    }

    /// What a part is drawn with while team colours are off is made with the model: a team group's own colour, and the
    /// `_ntc` texture where the content has one, on any group.
    #[test]
    fn a_model_knows_its_look_without_team_colours() {
        use bevy::ecs::world::CommandQueue;
        let root_dir = std::env::temp_dir().join(format!("sta64-plain-look-{}", std::process::id()));
        let textures = root_dir.join("Data/Textures/RGB");
        std::fs::create_dir_all(&textures).unwrap();
        // One-texel 24-bit TGAs.
        for name in ["panel.tga", "panel_ntc.tga", "trim.tga"] {
            std::fs::write(textures.join(name), [0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 24, 0x20, 9, 9, 9]).unwrap();
        }
        let vfs = sta_vfs::Vfs::mount_install(&root_dir, None).unwrap();
        let sod = sta_assets::a2fmt::sod::Sod::parse(&sod_with_texture_materials(&["default"])).unwrap();
        let mut model = Model::from_sod(&sod);
        let mut paint = model.materials[0].clone();
        paint.name = "team_stripe".into();
        paint.diffuse = [0.25, 0.5, 0.75];
        model.materials.push(paint);
        let NodeKind::Mesh(mesh) = &mut model.nodes[1].kind else { panic!("fixture mesh") };
        let group = mesh.groups[0].clone();
        let with = |material: &str, texture: &str| Group { material: material.into(), maps: sta_assets::model::Maps { diffuse: Some(texture.into()), ..default() }, ..group.clone() };
        mesh.groups = vec![with("team_stripe", "panel"), with("plain", "panel"), with("team_stripe", "trim"), with("plain", "trim")];
        let sprites = SpriteTable::default();
        let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
        let mut cache = crate::render::textures::TextureCache::default();
        let mut world = World::new();
        let root = world.spawn_empty().id();
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut ctx = SpawnCtx {
                commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: bevy::image::CompressedImageFormats::NONE },
                team: Color::srgb(1.0, 0.0, 0.0), borg: false, sprites: &sprites, damage: DamageNodes::LeftOut,
                normal_maps: false, parts: None, model_key: "panelled".into(), unlit: false,
                scale: 1.0, diffuse_tint: false,
            };
            spawn(&mut ctx, &model, root);
        }
        queue.apply(&mut world);
        let mut found: Vec<_> = world.query::<(&crate::render::appearance::ModelPart, Option<&PlainLook>, &crate::render::hulls::HullPart)>().iter(&world)
            .map(|(p, look, hull)| (p.group, look.and_then(|l| l.colour), look.is_some_and(|l| l.texture.is_some()), hull.team.then(|| hull.stock.unwrap().diffuse)))
            .collect();
        found.sort_by_key(|f| f.0);
        let own = Some([0.25, 0.5, 0.75]);
        assert_eq!(found, [(0, Some(Color::WHITE), true, own), (1, None, true, None), (2, Some(Color::WHITE), false, own), (3, None, false, None)]);
        let _ = std::fs::remove_dir_all(root_dir);
    }

    /// A SOD model's board holds its own size ([`sprites::OwnSize`]) under the entity the model is drawn under;
    /// another format's keeps the sizes above it, and a flat sprite node is not turned at all.
    #[test]
    fn a_sod_models_board_keeps_its_own_size() {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;
        use sta_assets::model::{Node, NodeKind, SourceFormat};
        let table = SpriteTable::parse(
            b"sprite_table\n@tmaterial=additive\nglow tex 0 0 8 8\n@sprite_node lamp glow const (1,1) (1,1,1) billboard\n@sprite_node pane glow const (1,1) (1,1,1)\n",
        );
        let vfs = sta_vfs::Vfs::default();
        for (format, name, held) in [(SourceFormat::Sod, "lamp", true), (SourceFormat::M3d, "lamp", false), (SourceFormat::Sod, "pane", false)] {
            let node = Node { name: name.to_owned(), parent: None, children: vec![], transform: Matrix34::IDENTITY, kind: NodeKind::Sprite };
            let model = Model { format, version: 1.8, materials: vec![], nodes: vec![node], channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None };
            let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
            let mut cache = crate::render::textures::TextureCache::default();
            let mut world = World::new();
            let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
            let mut queue = CommandQueue::default();
            {
                let mut commands = Commands::new(&mut queue, &world);
                let mut ctx = SpawnCtx {
                    commands: &mut commands,
                    meshes: &mut meshes,
                    materials: &mut materials,
                    textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                    team: Color::WHITE,
                    borg: false,
                    sprites: &table,
                    damage: crate::render::model_scene::DamageNodes::LeftOut,
                    normal_maps: false,
                    parts: None,
                    model_key: "lamp".into(),
                    unlit: false,
                    scale: 1.0,
                    diffuse_tint: false,
                };
                spawn(&mut ctx, &model, root);
            }
            queue.apply(&mut world);
            let mut q = world.query_filtered::<Option<&sprites::OwnSize>, With<SpriteFx>>();
            let own: Vec<_> = q.iter(&world).map(|own| own.map(|o| o.0)).collect();
            assert_eq!(own, [held.then_some(root)], "{name}");
        }
    }

    /// A planet's nimbus is the sprite node named by its model (synthetic table, no game data):
    /// one with a matching node gets a hidden-until-Stock additive billboard of that node's size and
    /// colour; a model with none (the table has no such id) gets nothing.
    #[test]
    fn a_planet_gets_the_sprite_node_named_by_its_model() {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;
        let table = SpriteTable::parse(
            b"sprite_table\n@reference=64\n@tmaterial=additive\nglow tex 0 0 64 64\n@sprite_node Mplan glow const (100,80) (1,0.5,0.1) billboard\n",
        );
        let vfs = sta_vfs::Vfs::default();
        let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
        let mut cache = crate::render::textures::TextureCache::default();
        let mut world = World::new();
        let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
        let mut queue = CommandQueue::default();
        let drawn = {
            let mut commands = Commands::new(&mut queue, &world);
            let mut ctx = SpawnCtx {
                commands: &mut commands,
                meshes: &mut meshes,
                materials: &mut materials,
                textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                team: Color::WHITE,
                borg: false,
                sprites: &table,
                damage: crate::render::model_scene::DamageNodes::LeftOut,
                normal_maps: false,
                parts: None,
                model_key: "mplan.sod".into(),
                unlit: false,
                scale: 3.0,
                diffuse_tint: false,
            };
            let named = spawn_planet_nimbus(&mut ctx, "MPlan.SOD", root);
            let lower = spawn_planet_nimbus(&mut ctx, "mplan.sod", root);
            assert!(lower, "the suffix is trimmed whatever its case");
            let other = spawn_planet_nimbus(&mut ctx, "mother", root);
            (named, other)
        };
        queue.apply(&mut world);
        assert_eq!(drawn, (true, false));
        let mut q = world.query::<(&Transform, &SpriteFx, &crate::render::rock::MoonNimbus, &ChildOf)>();
        let all: Vec<_> = q.iter(&world).collect();
        assert_eq!(all.len(), 2);
        let (tf, fx, nimbus, parent) = all[0];
        assert_eq!(parent.parent(), root);
        // Billboards are sized by half extents; ScaleSOD does not scale a sprite.
        assert_eq!(tf.scale, Vec3::new(200.0, 160.0, 1.0));
        assert_eq!(fx.colour, [1.0, 0.5, 0.1]);
        assert!(!nimbus.on, "hidden until the Stock look turns it on");
    }

    /// A live craft's model keeps its state nodes in the tree hidden, so none shows (nor its emitters)
    /// before `units::show_damage` has the unit's state; a picture of a craft leaves them out, and what is
    /// no craft the `damage` group too. Authored data, no install.
    #[test]
    fn state_nodes_start_hidden_on_a_live_craft_and_are_left_out_of_a_picture() {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;
        let node = |name: &str| sta_assets::model::Node {
            name: name.into(),
            parent: None,
            children: vec![],
            transform: Matrix34::IDENTITY,
            kind: NodeKind::Mesh(ModelMesh {
                positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                uvs: vec![[0.0, 0.0]],
                groups: vec![Group { material: "plain".into(), blend: "default".into(), maps: sta_assets::model::Maps::default(), faces: vec![[(0, 0), (1, 0), (2, 0)]] }],
                two_sided: false,
                flags: 0,
            }),
        };
        let model = Model {
            format: sta_assets::model::SourceFormat::Sod,
            version: 1.8,
            materials: vec![sta_assets::model::LightingMaterial { name: "plain".into(), ambient: [0.5; 3], diffuse: [0.3; 3], specular: [0.0; 3], power: 1.0, model: 1, self_illuminating: false }],
            nodes: vec![node("hull"), node("damage"), node("engines"), node("life")],
            channels: vec![],
            flipbooks: vec![],
            warnings: vec![],
            pbr: None,
        };
        let sprites = SpriteTable::default();
        let vfs = sta_vfs::Vfs::default();
        for damage in [DamageNodes::LeftOut, DamageNodes::Whole, DamageNodes::Live, DamageNodes::All] {
            let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
            let mut cache = crate::render::textures::TextureCache::default();
            let mut world = World::new();
            let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
            let mut queue = CommandQueue::default();
            {
                let mut commands = Commands::new(&mut queue, &world);
                let mut ctx = SpawnCtx {
                    commands: &mut commands,
                    meshes: &mut meshes,
                    materials: &mut materials,
                    textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                    team: Color::WHITE,
                    borg: false,
                    sprites: &sprites,
                    damage,
                    normal_maps: false,
                    parts: None,
                    model_key: "authored_damage".into(),
                    unlit: false,
                    scale: 1.0,
                    diffuse_tint: false,
                };
                spawn(&mut ctx, &model, root);
            }
            queue.apply(&mut world);
            let mut q = world.query::<(&Name, &Visibility)>();
            let seen: std::collections::BTreeMap<String, Visibility> = q.iter(&world).map(|(n, v)| (n.to_string(), *v)).collect();
            assert_eq!(seen.get("hull"), Some(&Visibility::Inherited), "{damage:?}: the hull");
            assert_eq!(seen.get("damage"), (damage != DamageNodes::LeftOut).then_some(&Visibility::Inherited), "{damage:?}: damage");
            let state = match damage {
                DamageNodes::LeftOut | DamageNodes::Whole => None,
                DamageNodes::Live => Some(&Visibility::Hidden),
                DamageNodes::All => Some(&Visibility::Inherited),
            };
            for n in ["engines", "life"] {
                assert_eq!(seen.get(n), state, "{damage:?}: {n}");
            }
        }
    }

    /// A sprite node under `default` is solid in the Armada II family, under `@skip` or not. Elsewhere it is cut at half
    /// alpha: in Armada I of a picture that is full everywhere but in its keyed texels (`textures/rules.rs`).
    #[test]
    fn a_default_sprite_node_is_solid_in_the_armada_two_family() {
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;
        let table = SpriteTable::parse(
            b"sprite_table\n@tmaterial=default\nplate tex 0 0 4 4\nholed holed 0 0 4 4\n@sprite_node Bare plate const (1,1) (1,1,1)\n@sprite_node Keyed holed const (1,1) (1,1,1)\n",
        );
        let cut = AlphaMode::Mask(0.5);
        for (profile, bare, keyed) in [
            ("sta2-classic", AlphaMode::Opaque, AlphaMode::Opaque), ("fo3", AlphaMode::Opaque, AlphaMode::Opaque),
            ("fleetops4", AlphaMode::Opaque, AlphaMode::Opaque), ("fo4", AlphaMode::Opaque, AlphaMode::Opaque), ("sta1-classic", cut, cut), ("native", cut, cut),
        ] {
            let root_dir = std::env::temp_dir().join(format!("sta64-node-default-{profile}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root_dir);
            let data = root_dir.join("Data");
            std::fs::create_dir_all(data.join("sprites")).unwrap();
            std::fs::create_dir_all(data.join("textures")).unwrap();
            std::fs::write(data.join("manifest.toml"), format!("[mod]\nid = \"node\"\nname = \"Node\"\nversion = \"1.0.0\"\nprofile = \"{profile}\"\n")).unwrap();
            std::fs::write(data.join("sprites/sprites.spr"), "sprite_table\n@skip=(0,0,0)\nholed holed 0 0 4 4\n").unwrap();
            std::fs::write(data.join("textures/holed.dds"), b"DDS ").unwrap();
            let vfs = sta_vfs::Vfs::mount_install(&root_dir, None).unwrap();
            let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
            let mut cache = crate::render::textures::TextureCache::default();
            let mut world = World::new();
            let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
            let mut queue = CommandQueue::default();
            {
                let mut commands = Commands::new(&mut queue, &world);
                let mut ctx = SpawnCtx {
                    commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                    textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                    team: Color::WHITE, borg: false, sprites: &table, damage: crate::render::model_scene::DamageNodes::LeftOut,
                    normal_maps: false, parts: None, model_key: "node".into(), unlit: false,
                    scale: 1.0, diffuse_tint: false,
                };
                assert!(spawn_planet_nimbus(&mut ctx, "bare", root) && spawn_planet_nimbus(&mut ctx, "keyed", root));
            }
            queue.apply(&mut world);
            let mut q = world.query::<(&SpriteFx, &MeshMaterial3d<StandardMaterial>)>();
            let drawn: std::collections::BTreeMap<String, AlphaMode> =
                q.iter(&world).map(|(fx, m)| (fx.sprite.clone(), materials.get(&m.0).unwrap().alpha_mode)).collect();
            assert_eq!((drawn["plate"], drawn["holed"]), (bare, keyed), "{profile}");
            std::fs::remove_dir_all(root_dir).unwrap();
        }
    }
}
