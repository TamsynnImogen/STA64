//! Per-instance construction reveal data and the shared weld frontier.
//!
//! A model that comes apart (`unbuild.rs`) goes through the same reveal backwards.
//!
//! Two reveals ([`Reveal`]):
//!
//! - **Face limit**, the original's (every game, the same; read from the executables, static): a build shows the first
//!   n faces of its model in the engine's draw order ([`ConstructionPlan::build`]), n from the build time by
//!   [`revealed_faces`]: nothing for a fixed delay, then growing linearly in face count to the whole model. While n is
//!   0 no hull is drawn. Each newly revealed face's three edges get a weld spark, each edge of a mesh once, from its
//!   lower-index vertex to the higher (`fx/stock_weld_sparks.rs`). Used whenever the ODF has no `constructionChunks`.
//! - **Chunks**, STA64's own (a mod opts in with `constructionChunks`; the Native profile's default): faces sorted by
//!   centroid along the longest model-bounds axis (stable node/group/face tie breaks), then split into equal-count
//!   spatial chunks, the frontier between revealed and pending chunks giving the weld targets. No game reads
//!   `constructionChunks`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use bevy::mesh::Indices;
use bevy::prelude::*;
use sta_sim::EntityId;

use crate::render::particles::Emitter;
use crate::render::sprites::SpriteFx;
use crate::sim_link::{SimEntity, SimLink};

/// World-space edge-midpoint targets on each active station's next chunk.
#[derive(Resource, Default)]
pub struct ConstructionEdges {
    pub sites: BTreeMap<EntityId, Vec<Vec3>>,
    /// Separate preview roots never enter the station bee target table.
    pub previews: HashMap<Entity, Vec<Vec3>>,
    /// Per construction root (a station's or a yard preview's entity): how many chunks are revealed, and the
    /// world-space ends of the same frontier edges, for the stock build sparks (`fx/stock_weld_sparks.rs`).
    pub segments: HashMap<Entity, (usize, Vec<(Vec3, Vec3)>)>,
}

/// How an unfinished model is revealed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reveal {
    /// STA64's spatial chunks, this many (1..=256).
    Chunks(u16),
    /// The original's face limit over a build of this many seconds.
    FaceLimit { build_seconds: f32 },
}

/// Seconds a face-limit build shows no hull before its faces begin to appear (read from the executables, static; the
/// same in all five games).
pub const FACE_REVEAL_DELAY: f32 = 4.0;
/// A build no longer than [`FACE_REVEAL_DELAY`] plus this grows from its first moment instead (read from the
/// executables, static).
pub const FACE_REVEAL_DELAY_MARGIN: f32 = 0.1;
/// Most revealed faces whose centres are published as worker-bee targets per build and frame (STA64's own: the
/// original's bees pick a random face among the revealed ones, INTERIM).
const BEE_TARGET_FACES: usize = 16;
/// While fewer faces than this are revealed the bees may also aim at the first ones still hidden (read from the
/// executables, static).
const BEE_TARGET_FIRST_FACES: usize = 10;

/// How many of a model's `total` faces a face-limit build shows at `progress` (0..1) of a build of `build_seconds`:
/// with t the time built, n = trunc((t - delay) / (T - delay) * N), at least 0, when the build is longer than the delay
/// plus its margin; else trunc(t / T * N). Rule read from the executables, static. `build_seconds` is the producer's
/// own build time, scaled as the build runs (the game-setup modifier, a computer team's factors), as the engines
/// pass it (read from the executables, static; that no other time drives the reveal is inferred); the elapsed time
/// is STA64's progress times it.
pub fn revealed_faces(progress: f32, build_seconds: f32, total: usize) -> usize {
    if !progress.is_finite() || progress <= 0.0 {
        return 0;
    }
    if progress >= 1.0 {
        return total;
    }
    let share = if build_seconds > FACE_REVEAL_DELAY + FACE_REVEAL_DELAY_MARGIN {
        ((progress * build_seconds - FACE_REVEAL_DELAY) / (build_seconds - FACE_REVEAL_DELAY)).max(0.0)
    } else {
        progress
    };
    // `as` truncates toward zero, as the original's conversion does.
    ((share * total as f32) as usize).min(total)
}

/// Presentation-only progress on a yard hull. It is deliberately not a SimEntity.
#[derive(Component, Clone, Copy, Debug)]
pub struct ConstructionPreview(pub f32);

/// Weld-gated visual start point for each station construction sequence.
/// Missing site entries leave progress ungated; an explicit `None` holds at 0.
#[derive(Resource, Default)]
pub struct ConstructionWork {
    pub starts: BTreeMap<EntityId, Option<f32>>,
}

/// Convert simulation progress to visual progress after the first authored weld.
/// A full simulation completion always restores the full original mesh.
pub(crate) fn effective_progress(progress: f32, start: Option<Option<f32>>) -> f32 {
    if progress.is_finite() && progress >= 1.0 {
        return 1.0;
    }
    if !progress.is_finite() {
        return 0.0;
    }
    let progress = progress.clamp(0.0, 1.0);
    match start {
        None => progress,
        Some(None) => 0.0,
        Some(Some(start)) if !start.is_finite() || start >= 1.0 => 0.0,
        Some(Some(start)) => {
            let start = start.clamp(0.0, 1.0);
            ((progress - start) / (1.0 - start)).clamp(0.0, 1.0)
        }
    }
}

/// CPU-side indices and real triangle-edge midpoints for one rendered part.
/// This Arc exists only on an unfinished instance's mesh entity.
pub(crate) struct ConstructionSource {
    pub(crate) stage_indices: Vec<Vec<u32>>,
    pub(crate) stage_edges: Vec<Vec<Vec3>>,
    /// The ends of the same edges, in the same order.
    pub(crate) stage_segments: Vec<Vec<(Vec3, Vec3)>>,
    /// Set for a face-limit reveal; the stage lists above are then empty.
    pub(crate) faces: Option<FaceSource>,
}

/// One rendered part's faces under a face-limit reveal, in draw order, coordinates in the part's frame.
pub(crate) struct FaceSource {
    /// The model-wide draw-order rank of this part's first face.
    pub(crate) first: usize,
    /// The faces the whole model reveals.
    pub(crate) total: usize,
    pub(crate) build_seconds: f32,
    /// Three per face.
    pub(crate) indices: Vec<u32>,
    pub(crate) centres: Vec<Vec3>,
    /// The weld edges, by the part's face (ascending) that reveals each first: lower-index end, higher-index end.
    pub(crate) welds: Vec<(usize, Vec3, Vec3)>,
}

impl ConstructionSource {
    /// The partial index buffer at `completed` (chunks revealed, or faces for a face-limit reveal).
    pub(crate) fn indices(&self, completed: usize) -> Vec<u32> {
        match &self.faces {
            Some(f) => f.indices[..3 * completed.saturating_sub(f.first).min(f.centres.len())].to_vec(),
            None => stage_indices(self, completed),
        }
    }
}

/// A mesh temporarily using a private partial index buffer.
#[derive(Component)]
pub struct ConstructionPart {
    pub(crate) owner: Entity,
    pub(crate) original: Handle<Mesh>,
    pub(crate) partial: Handle<Mesh>,
    pub(crate) source: Arc<ConstructionSource>,
    pub(crate) completed: usize,
    /// The build's own duration in seconds, as the producer runs it, once a weld or yard row has
    /// named it (kept when the row goes, so a stalled build does not jump).
    pub(crate) build_seconds: Option<f32>,
}

/// A non-mesh node hidden until its owning construction job completes. Under a face-limit reveal the model's own sprites
/// and emitters come with its first face, except those of its running lights (read from the executable, static).
#[derive(Component)]
pub struct ConstructionDecor {
    pub(crate) owner: Entity,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
struct FaceId(usize, usize, usize);

type EdgeKey = [u32; 6];

#[derive(Clone, Copy)]
struct FaceRecord {
    id: FaceId,
    centroid: Vec3,
    points: [Vec3; 3],
    edges: [EdgeKey; 3],
}

pub(crate) struct ConstructionPlan {
    pub(crate) chunk_count: usize,
    face_stages: HashMap<FaceId, usize>,
    target_edges: Vec<HashSet<EdgeKey>>,
    faces: Option<FacePlan>,
}

/// A face-limit reveal: each drawn part's first draw-order rank, and the model's face count.
struct FacePlan {
    first: HashMap<(usize, usize), usize>,
    total: usize,
    build_seconds: f32,
}

fn face_valid(mesh: &sta_assets::model::Mesh, face: &[(u32, u32); 3]) -> bool {
    face.iter().all(|&(p, uv)| mesh.positions.get(p as usize).is_some() && mesh.uvs.get(uv as usize).is_some())
}

/// The model's nodes in the original engine's draw order (read from the executables, static): from the root, the last
/// node without a parent, depth first, a node before its children, children in reverse file order; nodes outside the
/// root's subtree are never drawn. Only `visible` nodes (the level of detail drawn; no system, crew or hardpoint nodes) and their subtrees
/// count. A glTF model (STA64's own format) walks every root in file order.
fn draw_order(model: &sta_assets::model::Model, visible: &HashSet<usize>) -> Vec<usize> {
    let mut stack: Vec<usize> = if model.format == sta_assets::model::SourceFormat::Gltf {
        model.roots().collect::<Vec<_>>().into_iter().rev().collect()
    } else {
        model.roots().last().into_iter().collect()
    };
    let mut order = Vec::new();
    while let Some(index) = stack.pop() {
        if !visible.contains(&index) {
            continue;
        }
        order.push(index);
        // Pushed in file order, popped last-read first.
        stack.extend(model.nodes[index].children.iter().copied());
    }
    order
}

fn point_key(point: Vec3) -> [u32; 3] {
    point
        .to_array()
        .map(|v| if v == 0.0 { 0.0f32.to_bits() } else { v.to_bits() })
}

fn edge_key(a: Vec3, b: Vec3) -> EdgeKey {
    let (a, b) = (point_key(a), point_key(b));
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]
}

impl ConstructionPlan {
    pub(crate) fn build(
        model: &sta_assets::model::Model,
        reveal: Reveal,
        scale: f32,
        visible_nodes: &HashSet<usize>,
    ) -> Option<Self> {
        let requested = match reveal {
            Reveal::Chunks(chunks) => chunks,
            Reveal::FaceLimit { build_seconds } => {
                // Mesh groups in file order, faces in group order.
                let mut first = HashMap::new();
                let mut total = 0;
                for node in draw_order(model, visible_nodes) {
                    let Some(mesh) = model.nodes[node].mesh() else { continue };
                    for (group_index, group) in mesh.groups.iter().enumerate() {
                        first.insert((node, group_index), total);
                        total += group.faces.iter().filter(|f| face_valid(mesh, f)).count();
                    }
                }
                return Some(Self {
                    chunk_count: 0,
                    face_stages: HashMap::new(),
                    target_edges: Vec::new(),
                    faces: Some(FacePlan { first, total, build_seconds }),
                });
            }
        };
        let mut records = Vec::new();
        let (mut bounds_min, mut bounds_max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for (node_index, node) in model.nodes.iter().enumerate() {
            if !visible_nodes.contains(&node_index) {
                continue;
            }
            let Some(mesh) = node.mesh() else { continue };
            let transform = model.model_transform(node_index);
            for (group_index, group) in mesh.groups.iter().enumerate() {
                for (face_index, face) in group.faces.iter().enumerate() {
                    let mut points = [Vec3::ZERO; 3];
                    let mut valid = true;
                    for corner in 0..3 {
                        let (position, uv) = face[corner];
                        let Some(source) = mesh.positions.get(position as usize) else {
                            valid = false;
                            break;
                        };
                        if mesh.uvs.get(uv as usize).is_none() {
                            valid = false;
                            break;
                        }
                        let transformed = transform.transform_point(*source);
                        points[corner] = Vec3::new(transformed[0], transformed[1], -transformed[2]) * scale;
                        bounds_min = bounds_min.min(points[corner]);
                        bounds_max = bounds_max.max(points[corner]);
                    }
                    if !valid {
                        continue;
                    }
                    let centroid = (points[0] + points[1] + points[2]) / 3.0;
                    records.push(FaceRecord {
                        id: FaceId(node_index, group_index, face_index),
                        centroid,
                        points,
                        edges: [
                            edge_key(points[0], points[1]),
                            edge_key(points[1], points[2]),
                            edge_key(points[2], points[0]),
                        ],
                    });
                }
            }
        }
        if records.is_empty() {
            return Some(Self {
                chunk_count: 1,
                face_stages: HashMap::new(),
                target_edges: vec![HashSet::new()],
                faces: None,
            });
        }

        let chunk_count = (requested as usize).clamp(1, 256).min(records.len());
        let spans = [
            bounds_max.x - bounds_min.x,
            bounds_max.y - bounds_min.y,
            bounds_max.z - bounds_min.z,
        ];
        let axis = (0..3).max_by(|&a, &b| spans[a].total_cmp(&spans[b])).unwrap_or(0);
        records.sort_by(|a, b| {
            a.centroid[axis]
                .total_cmp(&b.centroid[axis])
                .then_with(|| a.centroid.x.total_cmp(&b.centroid.x))
                .then_with(|| a.centroid.y.total_cmp(&b.centroid.y))
                .then_with(|| a.centroid.z.total_cmp(&b.centroid.z))
                .then_with(|| (a.id.0, a.id.1, a.id.2).cmp(&(b.id.0, b.id.1, b.id.2)))
        });
        let mut face_stages = HashMap::with_capacity(records.len());
        let mut edge_occurrences: HashMap<EdgeKey, Vec<(usize, Vec3)>> = HashMap::new();
        for (rank, record) in records.iter().enumerate() {
            let stage = rank * chunk_count / records.len();
            face_stages.insert(record.id, stage);
            for edge in 0..3 {
                edge_occurrences
                    .entry(record.edges[edge])
                    .or_default()
                    .push((stage, (record.points[edge] + record.points[(edge + 1) % 3]) * 0.5));
            }
        }

        let mut target_edges = vec![HashSet::new(); chunk_count];
        for (key, occurrences) in &edge_occurrences {
            for (stage, targets) in target_edges.iter_mut().enumerate() {
                let here = occurrences.iter().filter(|(s, _)| *s == stage).count();
                if here != 1 {
                    continue;
                } // Same-chunk shared edges are internal.
                let prior = occurrences.iter().any(|(s, _)| *s < stage);
                if prior {
                    targets.insert(*key);
                }
            }
        }
        for (stage, targets) in target_edges.iter_mut().enumerate() {
            if !targets.is_empty() {
                continue;
            }
            // With no revealed frontier, use true exterior edges first, then
            // edges against later chunks. These are actual mesh edge midpoints.
            for (key, occurrences) in &edge_occurrences {
                let here = occurrences.iter().filter(|(s, _)| *s == stage).count();
                if here == 1 && occurrences.len() == 1 {
                    targets.insert(*key);
                }
            }
            if !targets.is_empty() {
                continue;
            }
            for (key, occurrences) in &edge_occurrences {
                let here = occurrences.iter().filter(|(s, _)| *s == stage).count();
                let future = occurrences.iter().any(|(s, _)| *s > stage);
                if here == 1 && future {
                    targets.insert(*key);
                }
            }
            if !targets.is_empty() {
                continue;
            }
            // Closed single-chunk meshes have no mathematical boundary. Keep a
            // deterministic real edge midpoint as a usable final weld target.
            let fallback = edge_occurrences
                .iter()
                .filter(|(_, occurrences)| occurrences.iter().any(|(s, _)| *s == stage))
                .map(|(key, _)| *key)
                .min();
            if let Some(edge) = fallback {
                targets.insert(edge);
            }
        }
        Some(Self {
            chunk_count,
            face_stages,
            target_edges,
            faces: None,
        })
    }

    /// What is revealed at `progress`: chunks, or faces for a face-limit reveal.
    pub(crate) fn completed(&self, progress: f32) -> usize {
        match &self.faces {
            Some(f) => revealed_faces(progress, f.build_seconds, f.total),
            None => completed_stages(progress, self.chunk_count),
        }
    }

    /// One part's faces in draw order, with the weld edges each first reveals: a face's three edges, each pair of
    /// position indices once per mesh over the whole build (earlier groups of the mesh weld first), the spark running
    /// from the lower index to the higher (read from the executables, static).
    fn face_source(
        plan: &FacePlan,
        node_index: usize,
        group_index: usize,
        model_mesh: &sta_assets::model::Mesh,
        scale: f32,
    ) -> FaceSource {
        let mut out = FaceSource {
            first: 0,
            total: plan.total,
            build_seconds: plan.build_seconds,
            indices: Vec::new(),
            centres: Vec::new(),
            welds: Vec::new(),
        };
        let Some(&first) = plan.first.get(&(node_index, group_index)) else { return out };
        out.first = first;
        let edges = |face: &[(u32, u32); 3]| [0, 1, 2].map(|e| {
            let (a, b) = (face[e].0, face[(e + 1) % 3].0);
            (a.min(b), a.max(b))
        });
        let mut welded: HashSet<(u32, u32)> = model_mesh.groups[..group_index]
            .iter()
            .flat_map(|g| g.faces.iter().filter(|f| face_valid(model_mesh, f)).flat_map(edges))
            .collect();
        let local = |p: u32| {
            let source = model_mesh.positions[p as usize];
            Vec3::new(source[0], source[1], -source[2]) * scale
        };
        let mut remap = HashMap::<(u32, u32), u32>::new();
        for face in &model_mesh.groups[group_index].faces {
            let mut output = [0u32; 3];
            let mut valid = true;
            for corner in 0..3 {
                let (position, uv) = face[corner];
                if model_mesh.positions.get(position as usize).is_none() || model_mesh.uvs.get(uv as usize).is_none() {
                    valid = false;
                    break;
                }
                let next = remap.len() as u32;
                output[corner] = *remap.entry((position, uv)).or_insert(next);
            }
            if !valid {
                continue;
            }
            let index = out.centres.len();
            out.indices.extend_from_slice(&output);
            out.centres.push((local(face[0].0) + local(face[1].0) + local(face[2].0)) / 3.0);
            for (lo, hi) in edges(face) {
                if welded.insert((lo, hi)) {
                    out.welds.push((index, local(lo), local(hi)));
                }
            }
        }
        out
    }

    pub(crate) fn part_source(
        &self,
        model: &sta_assets::model::Model,
        node_index: usize,
        group_index: usize,
        model_mesh: &sta_assets::model::Mesh,
        scale: f32,
    ) -> Arc<ConstructionSource> {
        if let Some(plan) = &self.faces {
            return Arc::new(ConstructionSource {
                stage_indices: Vec::new(),
                stage_edges: Vec::new(),
                stage_segments: Vec::new(),
                faces: Some(Self::face_source(plan, node_index, group_index, model_mesh, scale)),
            });
        }
        let mut stage_indices = vec![Vec::new(); self.chunk_count];
        let mut stage_edges = vec![Vec::new(); self.chunk_count];
        let mut stage_segments = vec![Vec::new(); self.chunk_count];
        let mut remap = HashMap::<(u32, u32), u32>::new();
        let mut edge_seen = vec![HashSet::<[u32; 3]>::new(); self.chunk_count];
        let transform = model.model_transform(node_index);
        for (face_index, face) in model_mesh.groups[group_index].faces.iter().enumerate() {
            let Some(&stage) = self.face_stages.get(&FaceId(node_index, group_index, face_index)) else {
                continue;
            };
            let mut output = [0u32; 3];
            let mut local = [Vec3::ZERO; 3];
            let mut valid = true;
            for corner in 0..3 {
                let (position, uv) = face[corner];
                let Some(source) = model_mesh.positions.get(position as usize) else {
                    valid = false;
                    break;
                };
                if model_mesh.uvs.get(uv as usize).is_none() {
                    valid = false;
                    break;
                }
                local[corner] = Vec3::new(source[0], source[1], -source[2]) * scale;
                let next = remap.len() as u32;
                output[corner] = *remap.entry((position, uv)).or_insert(next);
            }
            if !valid {
                continue;
            }
            stage_indices[stage].extend_from_slice(&output);
            for edge in 0..3 {
                let (p0, p1) = (face[edge].0 as usize, face[(edge + 1) % 3].0 as usize);
                let source0 = model_mesh.positions[p0];
                let source1 = model_mesh.positions[p1];
                let world0 = transform.transform_point(source0);
                let world1 = transform.transform_point(source1);
                let point0 = Vec3::new(world0[0], world0[1], -world0[2]) * scale;
                let point1 = Vec3::new(world1[0], world1[1], -world1[2]) * scale;
                let key = edge_key(point0, point1);
                if self.target_edges[stage].contains(&key) {
                    let midpoint = (local[edge] + local[(edge + 1) % 3]) * 0.5;
                    if edge_seen[stage].insert(point_key(midpoint)) {
                        stage_edges[stage].push(midpoint);
                        stage_segments[stage].push((local[edge], local[(edge + 1) % 3]));
                    }
                }
            }
        }
        Arc::new(ConstructionSource {
            stage_indices,
            stage_edges,
            stage_segments,
            faces: None,
        })
    }
}

fn stage_indices(source: &ConstructionSource, completed: usize) -> Vec<u32> {
    source
        .stage_indices
        .iter()
        .take(completed)
        .flat_map(|indices| indices.iter().copied())
        .collect()
}

fn completed_stages(progress: f32, count: usize) -> usize {
    (progress.clamp(0.0, 1.0) * count as f32).floor() as usize
}

/// Advance active partial meshes and publish the next chunk's transformed edge
/// midpoints. Runs after transform propagation so targets use current hierarchy.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_reveal(
    mut commands: Commands,
    link: Res<SimLink>,
    work: Option<Res<ConstructionWork>>,
    roots: Query<(Entity, &SimEntity)>,
    previews: Query<(Entity, &ConstructionPreview, Option<&crate::render::build_visuals::BuildVisual>, Has<crate::render::unbuild::Unbuild>), Without<SimEntity>>,
    mut parts: Query<(Entity, &GlobalTransform, &mut Mesh3d, &mut ConstructionPart)>,
    mut decorations: Query<(Entity, &ConstructionDecor, &mut Visibility, Has<SpriteFx>, Has<Emitter>)>,
    ancestry: Query<(Option<&Name>, &ChildOf)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut edges: ResMut<ConstructionEdges>,
) {
    edges.sites.clear();
    edges.previews.clear();
    edges.segments.clear();
    let by_root: HashMap<Entity, (EntityId, f32)> = roots
        .iter()
        .filter_map(|(entity, sim)| {
            link.curr().unit(sim.0).and_then(|unit| {
                unit.progress
                    .map(|progress| (entity, (sim.0, progress.to_f32().clamp(0.0, 1.0))))
            })
        })
        .collect();
    let preview_progress: HashMap<Entity, f32> = previews.iter().map(|(e, p, ..)| (e, p.0)).collect();
    let coming_apart: HashSet<Entity> = previews.iter().filter(|p| p.3).map(|p| p.0).collect();
    // The build's own duration: a rig's weld row names its site, a yard's row its started head.
    let seconds = |ticks: u64| ticks as f32 / sta_sim::TICK_HZ as f32;
    let weld_seconds: HashMap<EntityId, f32> = link.curr().producer_rows.iter()
        .filter_map(|row| Some((row.welding?, seconds(row.building?[1])))).collect();
    let yard_seconds: HashMap<Entity, f32> = previews.iter()
        .filter_map(|(e, _, visual, _)| Some((e, seconds(link.curr().producer(visual?.builder())?.building?[1])))).collect();
    let mut shown_faces = HashMap::<Entity, usize>::new();
    let mut seen_targets = HashMap::<Entity, HashSet<[u32; 3]>>::new();
    for (entity, transform, mut mesh_handle, mut construction) in &mut parts {
        let site_progress = by_root.get(&construction.owner).copied();
        let preview = preview_progress.get(&construction.owner).copied();
        let Some(sim_progress) = site_progress.map(|(_, p)| p).or(preview) else {
            restore(&mut commands, &mut meshes, entity, &mut mesh_handle, &construction);
            continue;
        };
        if construction.source.faces.is_some() {
            if sim_progress >= 1.0 {
                restore(&mut commands, &mut meshes, entity, &mut mesh_handle, &construction);
                continue;
            }
            let source = construction.source.clone();
            let faces = source.faces.as_ref().expect("checked above");
            let known = match site_progress {
                Some((site, _)) => weld_seconds.get(&site).copied(),
                None => yard_seconds.get(&construction.owner).copied(),
            };
            if known.is_some() {
                construction.build_seconds = known;
            }
            let unbuilding = coming_apart.contains(&construction.owner);
            let shown = if unbuilding {
                crate::render::unbuild::standing(sim_progress, faces.total)
            } else {
                revealed_faces(sim_progress, construction.build_seconds.unwrap_or(faces.build_seconds), faces.total)
            };
            shown_faces.insert(construction.owner, shown);
            let before = construction.completed;
            if shown != before {
                if let Some(mut mesh) = meshes.get_mut(&construction.partial) {
                    mesh.insert_indices(Indices::U32(source.indices(shown)));
                }
                construction.completed = shown;
            }
            let ConstructionEdges { sites, previews, segments } = &mut *edges;
            let segments = &mut segments.entry(construction.owner).or_insert_with(|| (shown, Vec::new())).1;
            // The welds of the faces revealed since the last frame, or lost by a model that comes apart.
            let local = |rank: usize| rank.saturating_sub(faces.first).min(faces.centres.len());
            if (shown < before) == unbuilding && shown != before {
                let (from, to) = (local(before.min(shown)), local(before.max(shown)));
                let start = faces.welds.partition_point(|w| w.0 < from);
                for &(_, a, b) in faces.welds[start..].iter().take_while(|w| w.0 < to) {
                    segments.push((transform.transform_point(a), transform.transform_point(b)));
                }
            }
            let targets = if let Some((site, _)) = site_progress {
                sites.entry(site).or_default()
            } else {
                previews.entry(construction.owner).or_default()
            };
            let reach = shown.max(faces.total.min(BEE_TARGET_FIRST_FACES));
            for centre in &faces.centres[local(reach.saturating_sub(BEE_TARGET_FACES))..local(reach)] {
                targets.push(transform.transform_point(*centre));
            }
            continue;
        }
        let gate = site_progress.and_then(|(site, _)| work.as_ref().and_then(|work| work.starts.get(&site).copied()));
        let progress = effective_progress(sim_progress, gate);
        let count = construction.source.stage_indices.len();
        let completed = completed_stages(progress, count);
        if completed >= count {
            restore(&mut commands, &mut meshes, entity, &mut mesh_handle, &construction);
            continue;
        }
        if completed != construction.completed
            && let Some(mut mesh) = meshes.get_mut(&construction.partial)
        {
            mesh.insert_indices(Indices::U32(construction.source.indices(completed)));
            construction.completed = completed;
        }
        if let Some(targets) = construction.source.stage_edges.get(completed) {
            let ConstructionEdges { sites, previews, segments } = &mut *edges;
            let site_targets = if let Some((site, _)) = site_progress {
                sites.entry(site).or_default()
            } else {
                previews.entry(construction.owner).or_default()
            };
            let seen = seen_targets.entry(construction.owner).or_default();
            let ends = construction.source.stage_segments.get(completed);
            let segments = &mut segments.entry(construction.owner).or_insert_with(|| (completed, Vec::new())).1;
            for (i, point) in targets.iter().enumerate() {
                let world = transform.transform_point(*point);
                if seen.insert(point_key(world)) {
                    site_targets.push(world);
                    if let Some((a, b)) = ends.and_then(|e| e.get(i)) {
                        segments.push((transform.transform_point(*a), transform.transform_point(*b)));
                    }
                }
            }
        }
    }
    for (entity, decor, mut visibility, sprite, emitter) in &mut decorations {
        let complete = by_root.get(&decor.owner).map(|(_, p)| *p)
            .or_else(|| preview_progress.get(&decor.owner).copied())
            .is_none_or(|progress| progress >= 1.0);
        let with_the_hull = (sprite || emitter) && shown_faces.get(&decor.owner).is_some_and(|&faces| faces > 0);
        if complete || (with_the_hull && !on_lights_node(entity, &ancestry)) {
            *visibility = Visibility::Inherited;
            commands.entity(entity).remove::<ConstructionDecor>();
        }
    }
}

/// Whether a node hangs below the model's running lights (`Model::lights_node`): a construction effect draws none
/// (read from the executable, static).
fn on_lights_node(entity: Entity, ancestry: &Query<(Option<&Name>, &ChildOf)>) -> bool {
    let mut at = entity;
    while let Ok((name, parent)) = ancestry.get(at) {
        if name.is_some_and(|n| n.eq_ignore_ascii_case("lights") || n.eq_ignore_ascii_case("light")) {
            return true;
        }
        at = parent.parent();
    }
    false
}

fn restore(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    entity: Entity,
    mesh: &mut Mesh3d,
    construction: &ConstructionPart,
) {
    restore_mesh(meshes, mesh, &construction.original, &construction.partial);
    commands.entity(entity).remove::<ConstructionPart>();
}

fn restore_mesh(meshes: &mut Assets<Mesh>, mesh: &mut Mesh3d, original: &Handle<Mesh>, partial: &Handle<Mesh>) {
    *mesh = Mesh3d(original.clone());
    meshes.remove(partial.id());
}

#[cfg(test)]
#[path = "construction_gpu.rs"]
mod gpu_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::PrimitiveTopology;
    use sta_assets::model::{Group, Mesh as ModelMesh, Model, Node, NodeKind, SourceFormat};

    fn model(groups: Vec<Group>, node_translation: [f32; 3]) -> Model {
        let mut transform = sta_assets::a2fmt::Matrix34::IDENTITY;
        transform.m[9..12].copy_from_slice(&node_translation);
        Model {
            format: SourceFormat::M3d,
            version: 2.06,
            materials: Vec::new(),
            nodes: vec![Node {
                name: "mesh".to_owned(),
                parent: None,
                children: Vec::new(),
                transform,
                kind: NodeKind::Mesh(ModelMesh {
                    positions: vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
                    uvs: vec![[0.0, 0.0]; 4],
                    groups,
                    two_sided: false,
                    flags: 0,
                }),
            }],
            channels: Vec::new(),
            flipbooks: Vec::new(),
            warnings: Vec::new(),
            pbr: None,
        }
    }

    fn group(faces: Vec<[(u32, u32); 3]>) -> Group {
        Group {
            material: "hull".to_owned(),
            blend: "default".to_owned(),
            maps: Default::default(),
            faces,
        }
    }

    fn square_groups() -> Vec<Group> {
        vec![group(vec![[(0, 0), (1, 1), (2, 2)], [(0, 0), (2, 2), (3, 3)]])]
    }

    fn node(name: &str, parent: Option<usize>, children: Vec<usize>, groups: Vec<Group>) -> Node {
        Node {
            name: name.to_owned(),
            parent,
            children,
            transform: sta_assets::a2fmt::Matrix34::IDENTITY,
            kind: if groups.is_empty() {
                NodeKind::Null
            } else {
                NodeKind::Mesh(ModelMesh {
                    positions: vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
                    uvs: vec![[0.0, 0.0]; 4],
                    groups,
                    two_sided: false,
                    flags: 0,
                })
            },
        }
    }

    fn tree(nodes: Vec<Node>) -> Model {
        Model { nodes, ..model(Vec::new(), [0.0; 3]) }
    }

    fn face_plan(model: &Model) -> ConstructionPlan {
        let visible = (0..model.nodes.len()).collect();
        ConstructionPlan::build(model, Reveal::FaceLimit { build_seconds: 10.0 }, 1.0, &visible).unwrap()
    }

    fn first_rank(model: &Model, plan: &ConstructionPlan, node: usize, group: usize) -> usize {
        let mesh = model.nodes[node].mesh().unwrap();
        plan.part_source(model, node, group, mesh, 1.0).faces.as_ref().unwrap().first
    }

    /// Nothing for the delay, then linear in face count; a short build grows from its start; completion shows all.
    #[test]
    fn face_limit_waits_out_the_delay_then_grows_linearly() {
        let n = |t: f32, build: f32| revealed_faces(t / build, build, 10);
        assert_eq!((n(0.0, 10.0), n(3.0, 10.0), n(4.0, 10.0)), (0, 0, 0));
        assert_eq!((n(7.0, 10.0), n(9.9, 10.0), n(10.0, 10.0)), (5, 9, 10));
        // Four seconds and the margin are no longer than the delay: t / T.
        assert_eq!((n(2.0, 4.0), n(2.05, 4.1), n(0.5, 4.0)), (5, 5, 1));
        assert_eq!(revealed_faces(1.5, 10.0, 10), 10);
        assert_eq!(revealed_faces(f32::NAN, 10.0, 10), 0);
    }

    /// The draw order: only the last parentless node's subtree; a node's own faces first, then its children last-read
    /// first; groups in file order.
    #[test]
    fn faces_are_ranked_in_the_engines_draw_order() {
        let tri = || group(vec![[(0, 0), (1, 1), (2, 2)]]);
        let model = tree(vec![
            node("stray", None, Vec::new(), vec![tri()]),
            node("root", None, vec![2, 3], vec![tri(), tri()]),
            node("a", Some(1), Vec::new(), vec![tri()]),
            node("b", Some(1), Vec::new(), vec![tri()]),
        ]);
        let plan = face_plan(&model);
        assert_eq!(plan.faces.as_ref().unwrap().total, 4, "the stray root is never drawn");
        let ranks = [(1, 0), (1, 1), (3, 0), (2, 0)].map(|(n, g)| first_rank(&model, &plan, n, g));
        assert_eq!(ranks, [0, 1, 2, 3]);
        let stray = plan.part_source(&model, 0, 0, model.nodes[0].mesh().unwrap(), 1.0);
        assert!(stray.indices(4).is_empty());
    }

    /// Nothing is drawn at zero faces; then the part's first faces by rank.
    #[test]
    fn a_part_shows_its_first_faces_by_rank() {
        let model = model(square_groups(), [0.0; 3]);
        let plan = face_plan(&model);
        let source = plan.part_source(&model, 0, 0, model.nodes[0].mesh().unwrap(), 1.0);
        assert!(source.indices(0).is_empty());
        assert_eq!(source.indices(1), vec![0, 1, 2]);
        assert_eq!(source.indices(2), vec![0, 1, 2, 0, 2, 3]);
        assert_eq!(plan.completed(0.0), 0);
        assert_eq!(plan.completed(0.7), 1);
    }

    /// Two triangles sharing an edge weld five edges, each from its lower vertex index to the higher; an edge an
    /// earlier group of the mesh welded is not welded again.
    #[test]
    fn each_mesh_edge_welds_once_from_lower_to_higher_index() {
        let square = model(square_groups(), [0.0; 3]);
        let plan = face_plan(&square);
        let welds = plan.part_source(&square, 0, 0, square.nodes[0].mesh().unwrap(), 1.0).faces.as_ref().unwrap().welds.clone();
        let p = |i: usize| [Vec3::ZERO, Vec3::X * 2.0, Vec3::new(2.0, 1.0, 0.0), Vec3::Y][i];
        assert_eq!(welds, vec![(0, p(0), p(1)), (0, p(1), p(2)), (0, p(0), p(2)), (1, p(2), p(3)), (1, p(0), p(3))]);

        let split = model(vec![group(vec![[(0, 0), (1, 1), (2, 2)]]), group(vec![[(2, 2), (0, 0), (3, 3)]])], [0.0; 3]);
        let plan = face_plan(&split);
        let second = plan.part_source(&split, 0, 1, split.nodes[0].mesh().unwrap(), 1.0);
        assert_eq!(second.faces.as_ref().unwrap().welds, vec![(0, p(0), p(3)), (0, p(2), p(3))]);
    }

    /// The reveal publishes the newly revealed faces' welds once, in world space, and ignores the bees' weld gate.
    #[test]
    fn face_reveal_publishes_new_welds_once() {
        struct Frozen(std::sync::Arc<sta_sim::WorldView>);
        impl sta_sim::WorldSource for Frozen {
            sta_sim::stateless_source!();
            fn view(&self) -> std::sync::Arc<sta_sim::WorldView> { self.0.clone() }
            fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
                sta_sim::TickOutput { view: self.0.clone(), events: Vec::new() }
            }
        }
        let model = model(square_groups(), [0.0; 3]);
        let plan = face_plan(&model);
        let source = plan.part_source(&model, 0, 0, model.nodes[0].mesh().unwrap(), 1.0);
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<ConstructionEdges>()
            .insert_resource(crate::sim_link::SimLink::new(
                Box::new(Frozen(Arc::new(sta_sim::WorldView::default()))),
                Box::new(sta_sim::command::LocalRouter::new()),
                sta_sim::PlayerId(0),
            ));
        let root = app.world_mut().spawn(ConstructionPreview(0.3)).id();
        let complete = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
        let (original, partial) = {
            let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
            let mut empty = complete.clone();
            empty.insert_indices(Indices::U32(Vec::new()));
            (meshes.add(complete), meshes.add(empty))
        };
        let part = app.world_mut().spawn((
            Mesh3d(partial.clone()),
            GlobalTransform::from_translation(Vec3::new(10.0, 0.0, 0.0)),
            ConstructionPart { owner: root, original, partial: partial.clone(), source, completed: 0, build_seconds: None },
        )).id();
        let indices = |app: &App| app.world().resource::<Assets<Mesh>>().get(&partial).unwrap().indices().cloned();
        let step = |app: &mut App, progress: f32| {
            app.world_mut().entity_mut(root).get_mut::<ConstructionPreview>().unwrap().0 = progress;
            app.world_mut().run_system_once(sync_reveal).unwrap();
            app.world_mut().flush();
            app.world().resource::<ConstructionEdges>().segments[&root].clone()
        };
        // Within the delay: no hull, no welds, but the bees have the first faces to aim at.
        assert_eq!(step(&mut app, 0.3), (0, Vec::new()));
        assert_eq!(indices(&app), Some(Indices::U32(Vec::new())));
        assert_eq!(app.world().resource::<ConstructionEdges>().previews[&root].len(), 2);
        let (shown, welds) = step(&mut app, 0.7);
        assert_eq!((shown, welds.len()), (1, 3));
        assert_eq!(welds[0], (Vec3::new(10.0, 0.0, 0.0), Vec3::new(12.0, 0.0, 0.0)));
        assert_eq!(indices(&app), Some(Indices::U32(vec![0, 1, 2])));
        assert_eq!(step(&mut app, 0.75), (1, Vec::new()), "no face added, no new welds");
        assert_eq!(step(&mut app, 0.99), (1, Vec::new()));
        // Coming apart it stands by the share left, with no delay, and a lost face welds as it goes.
        app.world_mut().entity_mut(root).insert(crate::render::unbuild::Unbuild::for_test());
        assert_eq!(step(&mut app, 0.99), (1, Vec::new()));
        let (shown, welds) = step(&mut app, 0.4);
        assert_eq!((shown, welds.len()), (0, 3));
        app.world_mut().entity_mut(root).remove::<crate::render::unbuild::Unbuild>();
        // Completion restores the whole model; the reveal is over.
        app.world_mut().entity_mut(root).get_mut::<ConstructionPreview>().unwrap().0 = 1.0;
        app.world_mut().run_system_once(sync_reveal).unwrap();
        app.world_mut().flush();
        assert!(app.world().get::<ConstructionPart>(part).is_none());
    }

    /// The model's own sprites come with its first face, those of its running lights and other parts with the end.
    #[test]
    fn a_builds_sprites_show_with_its_first_face() {
        let square = model(square_groups(), [0.0; 3]);
        let source = face_plan(&square).part_source(&square, 0, 0, square.nodes[0].mesh().unwrap(), 1.0);
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>().init_resource::<ConstructionEdges>().insert_resource(SimLink::new(
            Box::new(sta_sim::Sim::new(0)), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId(0)));
        let world = app.world_mut();
        let root = world.spawn(ConstructionPreview(0.3)).id();
        let partial = world.resource_mut::<Assets<Mesh>>().add(
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()).with_inserted_indices(Indices::U32(Vec::new())));
        world.spawn((Mesh3d(partial.clone()), GlobalTransform::default(),
            ConstructionPart { owner: root, original: partial.clone(), partial, source, completed: 0, build_seconds: None }));
        let lights = world.spawn((Name::new("Lights"), ChildOf(root))).id();
        let sprite = || SpriteFx { node_anim: None, sprite: "s".into(), colour: [1.0; 3], material: Handle::default() };
        let decor = || (ConstructionDecor { owner: root }, Visibility::Hidden);
        let plain = world.spawn((decor(), sprite(), ChildOf(root))).id();
        let lamp = world.spawn((decor(), sprite(), ChildOf(lights))).id();
        let overlay = world.spawn((decor(), ChildOf(root))).id();
        let step = |app: &mut App, progress: f32| {
            app.world_mut().get_mut::<ConstructionPreview>(root).unwrap().0 = progress;
            app.world_mut().run_system_once(sync_reveal).unwrap();
            app.world_mut().flush();
            [plain, lamp, overlay].map(|e| *app.world().get::<Visibility>(e).unwrap() == Visibility::Inherited)
        };
        assert_eq!(step(&mut app, 0.3), [false; 3], "no face yet");
        assert_eq!(step(&mut app, 0.8), [true, false, false]);
        assert_eq!(step(&mut app, 1.0), [true; 3]);
    }

    /// A station's face reveal runs over the build's own duration, the weld row's, not the definition's; the
    /// duration stays when the row goes.
    #[test]
    fn site_reveal_follows_the_welds_own_build_time() {
        use sta_sim::{EntityId, Fixed};
        struct Frozen(std::sync::Arc<sta_sim::WorldView>);
        impl sta_sim::WorldSource for Frozen {
            sta_sim::stateless_source!();
            fn view(&self) -> std::sync::Arc<sta_sim::WorldView> { self.0.clone() }
            fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
                sta_sim::TickOutput { view: self.0.clone(), events: Vec::new() }
            }
        }
        let site = EntityId(5);
        let view = |weld_seconds: Option<u64>| {
            let mut v = sta_sim::WorldView::default();
            v.units.push(sta_sim::UnitView {
                id: site, def: sta_sim::ContentKey::NONE, owner: sta_sim::PlayerId(0), pos: sta_sim::Vec3::ZERO,
                heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO, hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
                crew: None, energy: None, autonomy: None, flags: sta_sim::view::UnitFlags::SELECTABLE,
                progress: Some(Fixed::from_f64(0.8)),
            });
            if let Some(seconds) = weld_seconds {
                let ticks = seconds * u64::from(sta_sim::TICK_HZ);
                v.producer_rows.push(sta_sim::view::ProducerRow { id: EntityId(9), welding: Some(site), building: Some([ticks * 8 / 10, ticks]), ..Default::default() });
            }
            Arc::new(v)
        };
        let link = |v| crate::sim_link::SimLink::new(Box::new(Frozen(v)), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId(0));
        let model = model(square_groups(), [0.0; 3]);
        // The definition's build time: ten seconds.
        let plan = face_plan(&model);
        let shown = |weld_seconds: Option<u64>| {
            let mut app = App::new();
            app.init_resource::<Assets<Mesh>>().init_resource::<ConstructionEdges>().insert_resource(link(view(weld_seconds)));
            let root = app.world_mut().spawn(SimEntity(site)).id();
            let partial = app.world_mut().resource_mut::<Assets<Mesh>>().add(
                Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()).with_inserted_indices(Indices::U32(Vec::new())));
            let source = plan.part_source(&model, 0, 0, model.nodes[0].mesh().unwrap(), 1.0);
            let part = app.world_mut().spawn((
                Mesh3d(partial.clone()), GlobalTransform::default(),
                ConstructionPart { owner: root, original: partial.clone(), partial, source, completed: 0, build_seconds: None },
            )).id();
            app.world_mut().run_system_once(sync_reveal).unwrap();
            (app, part)
        };
        // At 80 %: 8 of 10 seconds is past the delay, one face; 4 of 5 seconds is still within it.
        let (unscaled, unscaled_part) = shown(None);
        assert_eq!(unscaled.world().get::<ConstructionPart>(unscaled_part).unwrap().completed, 1);
        let (mut app, part) = shown(Some(5));
        assert_eq!(app.world().get::<ConstructionPart>(part).unwrap().completed, 0);
        assert_eq!(app.world().get::<ConstructionPart>(part).unwrap().build_seconds, Some(5.0));
        app.insert_resource(link(view(None)));
        app.world_mut().run_system_once(sync_reveal).unwrap();
        assert_eq!(app.world().get::<ConstructionPart>(part).unwrap().completed, 0, "the duration stays without the row");
    }

    #[test]
    fn empty_partial_and_full_stages_assign_each_triangle_once() {
        let visible = HashSet::from([0]);
        let empty = model(vec![group(Vec::new())], [0.0; 3]);
        let empty_plan = ConstructionPlan::build(&empty, Reveal::Chunks(24), 1.0, &visible).unwrap();
        assert_eq!(empty_plan.chunk_count, 1);
        assert!(empty_plan.face_stages.is_empty());

        let model = model(square_groups(), [0.0; 3]);
        let plan = ConstructionPlan::build(&model, Reveal::Chunks(2), 1.0, &visible).unwrap();
        let mesh = model.nodes[0].mesh().unwrap();
        let source = plan.part_source(&model, 0, 0, mesh, 1.0);
        let count = |completed| stage_indices(&source, completed).len() / 3;
        assert_eq!((count(0), count(1), count(2)), (0, 1, 2));
        assert_eq!(source.stage_indices.iter().map(|s| s.len() / 3).sum::<usize>(), 2);
    }

    #[test]
    fn first_weld_gate_holds_then_maps_remaining_progress_without_a_jump() {
        let progress = 0.5;
        assert_eq!(effective_progress(progress, Some(None)), 0.0);
        let model = model(square_groups(), [0.0; 3]);
        let plan = ConstructionPlan::build(&model, Reveal::Chunks(2), 1.0, &HashSet::from([0])).unwrap();
        let source = plan.part_source(&model, 0, 0, model.nodes[0].mesh().unwrap(), 1.0);
        assert_eq!(
            completed_stages(effective_progress(progress, Some(None)), plan.chunk_count),
            0
        );
        assert!(stage_indices(&source, 0).is_empty());
        assert!(
            !source.stage_edges[0].is_empty(),
            "waiting bees must still target the first chunk"
        );

        // Latching the first weld at the current sim progress starts at visual 0.
        assert_eq!(effective_progress(progress, Some(Some(progress))), 0.0);
        assert_eq!(
            completed_stages(effective_progress(progress, Some(Some(progress))), plan.chunk_count),
            0
        );
        assert_eq!(effective_progress(0.75, Some(Some(progress))), 0.5);
        assert_eq!(
            completed_stages(effective_progress(0.75, Some(Some(progress))), plan.chunk_count),
            1
        );
        assert_eq!(
            effective_progress(0.75, None),
            0.75,
            "missing work entry remains ungated"
        );
        assert_eq!(
            effective_progress(1.0, Some(None)),
            1.0,
            "sim completion always restores full geometry"
        );
        assert_eq!(effective_progress(0.5, Some(Some(f32::NAN))), 0.0);
        assert_eq!(effective_progress(0.5, Some(Some(1.0))), 0.0);
    }

    #[test]
    fn targets_are_real_pending_edges_transformed_through_hierarchy() {
        let model = model(square_groups(), [3.0, 4.0, 5.0]);
        let plan = ConstructionPlan::build(&model, Reveal::Chunks(2), 1.0, &HashSet::from([0])).unwrap();
        let mesh = model.nodes[0].mesh().unwrap();
        let source = plan.part_source(&model, 0, 0, mesh, 1.0);
        let next_stage = 1;
        assert!(!source.stage_edges[next_stage].is_empty());
        let local_edge = source.stage_edges[next_stage][0];
        let node = crate::render::model_scene::to_bevy(&model.nodes[0].transform);
        let root = Transform::from_xyz(10.0, 20.0, 30.0);
        let world = GlobalTransform::from(root) * GlobalTransform::from(node);
        let target = world.transform_point(local_edge);
        assert!(target.distance(root.translation + node.transform_point(local_edge)) < 1e-5);
        // The pending stage contains exactly one half-edge of the shared diagonal.
        assert!(
            source.stage_edges[next_stage]
                .iter()
                .any(|point| point.distance(Vec3::new(1.0, 0.5, 0.0)) < 1e-5)
        );
    }

    #[test]
    fn sparse_groups_and_hidden_nodes_do_not_enter_the_plan() {
        let model = model(vec![group(Vec::new()), group(vec![[(0, 0), (1, 1), (2, 2)]])], [0.0; 3]);
        let plan = ConstructionPlan::build(&model, Reveal::Chunks(24), 1.0, &HashSet::from([0])).unwrap();
        assert_eq!(
            plan.face_stages.keys().copied().collect::<Vec<_>>(),
            vec![FaceId(0, 1, 0)]
        );
        let mesh = model.nodes[0].mesh().unwrap();
        assert!(
            plan.part_source(&model, 0, 0, mesh, 1.0)
                .stage_indices
                .iter()
                .all(Vec::is_empty)
        );
        assert_eq!(
            plan.part_source(&model, 0, 1, mesh, 1.0)
                .stage_indices
                .iter()
                .map(|s| s.len())
                .sum::<usize>(),
            3
        );

        let hidden = ConstructionPlan::build(&model, Reveal::Chunks(24), 1.0, &HashSet::new()).unwrap();
        assert!(hidden.face_stages.is_empty());
    }

    #[test]
    fn private_meshes_are_independent_and_completion_restores_cached_mesh() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>();
        let original = app.world_mut().resource_mut::<Assets<Mesh>>().add(
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_indices(Indices::U32(vec![0, 1, 2, 3, 4, 5])),
        );
        let make_partial = |assets: &mut Assets<Mesh>| {
            let mut mesh = assets.get(&original).unwrap().clone();
            mesh.insert_indices(Indices::U32(vec![0, 1, 2]));
            assets.add(mesh)
        };
        let partial_a = make_partial(&mut app.world_mut().resource_mut::<Assets<Mesh>>());
        let partial_b = make_partial(&mut app.world_mut().resource_mut::<Assets<Mesh>>());
        assert_ne!(partial_a.id(), partial_b.id());
        {
            let assets = app.world().resource::<Assets<Mesh>>();
            assert_eq!(
                assets.get(&original).unwrap().indices(),
                Some(&Indices::U32(vec![0, 1, 2, 3, 4, 5]))
            );
            assert_eq!(
                assets.get(&partial_a).unwrap().indices(),
                Some(&Indices::U32(vec![0, 1, 2]))
            );
        }
        let mut mesh3d = Mesh3d(partial_a.clone());
        restore_mesh(
            &mut app.world_mut().resource_mut::<Assets<Mesh>>(),
            &mut mesh3d,
            &original,
            &partial_a,
        );
        assert_eq!(mesh3d.0.id(), original.id());
        let assets = app.world().resource::<Assets<Mesh>>();
        assert!(assets.get(&partial_a).is_none());
        assert!(assets.get(&partial_b).is_some());
        assert!(assets.get(&original).is_some());
    }

    #[test]
    fn preview_reveal_publishes_frontier_without_station_bee_targets() {
        struct Frozen(std::sync::Arc<sta_sim::WorldView>);
        impl sta_sim::WorldSource for Frozen {
            sta_sim::stateless_source!();
            fn view(&self) -> std::sync::Arc<sta_sim::WorldView> { self.0.clone() }
            fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
                sta_sim::TickOutput { view: self.0.clone(), events: Vec::new() }
            }
        }
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<ConstructionEdges>()
            .insert_resource(crate::sim_link::SimLink::new(
                Box::new(Frozen(Arc::new(sta_sim::WorldView::default()))),
                Box::new(sta_sim::command::LocalRouter::new()),
                sta_sim::PlayerId(0),
            ));
        let root = app.world_mut().spawn(ConstructionPreview(0.5)).id();
        let complete = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_indices(Indices::U32(vec![0, 1, 2, 3, 4, 5]));
        let (original, partial) = {
            let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
            (meshes.add(complete.clone()), meshes.add(complete))
        };
        let source = Arc::new(ConstructionSource {
            stage_indices: vec![vec![0, 1, 2], vec![3, 4, 5]],
            stage_edges: vec![vec![Vec3::X], vec![Vec3::Y]],
            stage_segments: vec![vec![(Vec3::ZERO, Vec3::X * 2.0)], vec![(Vec3::ZERO, Vec3::Y * 2.0)]],
            faces: None,
        });
        let part = app.world_mut().spawn((
            Mesh3d(partial.clone()),
            GlobalTransform::from_translation(Vec3::new(10.0, 20.0, 30.0)),
            ConstructionPart { owner: root, original: original.clone(), partial: partial.clone(), source, completed: 0, build_seconds: None },
        )).id();
        app.world_mut().run_system_once(sync_reveal).unwrap();
        app.world_mut().flush();
        let edges = app.world().resource::<ConstructionEdges>();
        assert!(edges.sites.is_empty());
        assert_eq!(edges.previews[&root], vec![Vec3::new(10.0, 21.0, 30.0)]);
        // The same frontier edge's two ends, in world space, with the number of chunks revealed.
        assert_eq!(edges.segments[&root], (1, vec![(Vec3::new(10.0, 20.0, 30.0), Vec3::new(10.0, 22.0, 30.0))]));
        assert_eq!(app.world().resource::<Assets<Mesh>>().get(&partial).unwrap().indices(), Some(&Indices::U32(vec![0, 1, 2])));
        app.world_mut().entity_mut(root).get_mut::<ConstructionPreview>().unwrap().0 = 1.0;
        app.world_mut().run_system_once(sync_reveal).unwrap();
        app.world_mut().flush();
        assert!(app.world().get::<ConstructionPart>(part).is_none());
        assert_eq!(app.world().get::<Mesh3d>(part).unwrap().0.id(), original.id());
        assert!(app.world().resource::<Assets<Mesh>>().get(&partial).is_none());
    }
}
