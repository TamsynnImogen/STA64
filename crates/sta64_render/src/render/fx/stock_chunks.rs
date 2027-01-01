//! The Stock look's hull pieces (#1433): when a unit explodes, pieces cut from its own hull fly off, spinning, and are gone
//! after a few seconds ([`Effect::HullPieces`]). The Remaster look's debris (plain spheres, `impacts.rs`) is unchanged, and
//! under Stock it is not drawn for a unit whose explosion resolves (`stock_explosions.rs`).
//!
//! The rules and their grades (read from data: a key's presence; read from the executable, static: what the code does;
//! measured: on the original Armada II in a bench session; the notes are kept outside the repository). Each game has its
//! own rule set ([`ChunkRules`]):
//!
//! - **When.** At `SimEvent::Destroyed` with the cause [`Removal::Exploded`], on the removal tick (read from the executable,
//!   static; measured: every piece appears in the removal tick). An explosion is the end of the dying phase (any lethal
//!   damage), a scripted explode and a self-destruct (measured for all three; the self-destruct's own chunk factor has no
//!   effect: read from the executable, static; measured). A unit destroyed while being decommissioned and a scripted
//!   removal throw none (read from the executable, static; not measured: the bench has no decommission order), nor does
//!   the end of a decommission, which is no `Destroyed`. Stations follow the same rule as craft (read from the executable,
//!   static; measured for one station).
//! - **Who sees it.** Armada II and its mods: only a unit the local player can see at its removal, by its team's sensors
//!   with allied vision shared, not by the camera (read from the executable, static; measured: a kill off screen throws
//!   pieces, a kill under the fog none). Here that is the unit having a drawn entity, which the unit sync gives exactly
//!   the units the local player's view lists (`render::units::drawn_units`); a unit whose class sets `hidden` throws none
//!   (read from the executable, static). Fleet Operations 4 (Evolution) and Roots also need the class key `explosionChunks`
//!   not to be 0 (read from those hook DLLs, static); Fleet Operations 3.x has no such key (the Dominion War hook and
//!   engine have no string for it, static; FO 3.2.7 not measured), so it is ignored there. Armada I has no visibility rule (read from the executable, static). INTERIM: an
//!   Armada I unit the local player cannot see throws none here, as the client has no model of it to cut; and while a
//!   cineractive reveals units the sensors do not reach, those count as seen.
//! - **Where from (Armada II).** Every drawn hull part of the unit in its current pose (hidden nodes, so the inactive
//!   levels of detail, are skipped), every face, no limit (read from the executable, static; measured: every face of the
//!   level of detail drawn is in exactly one piece). The size is `ST3D_CHUNK_SIZE_FACTOR` times the whole model's
//!   bounding radius, the same for every part. Per part, until no face is left: a random face is taken, the reference
//!   point is the first vertex of the face at that same index of the part's face list (a quirk of the original: after the
//!   first pick it is generally another face's), and every remaining face with any vertex closer to it than the size
//!   joins the piece (read from the executable, static; measured: the count differs per death, a small factor gives
//!   dozens of shards, a large one the hull in one piece). The cut is made anew for each death. No subdivision (read from
//!   the executable, static: the refinement is a cheat-console variable only). INTERIM: the client keeps at most
//!   [`HULL_TRIANGLES_MAX`](crate::render::hulls::HULL_TRIANGLES_MAX) faces of each part (an even stride), so a large
//!   part is cut from those; the model's radius is the sphere about the box of those faces; each piece starts where its
//!   faces were drawn, where the original places a part with its own transform only, leaving out its parents' (read
//!   from the executable, static; the stock ships measured are one mesh, where the two agree).
//! - **Where from (Armada I).** One piece per face, counted by `ST3D_CHUNK_DENSITY` as a running sum per part: each face
//!   adds the density, and while the sum is above one the face makes a piece and one is taken off (read from the
//!   executable, static; not measured). INTERIM: at most [`A1_PIECES_PER_FACE_MAX`] pieces of one face.
//! - **How they fly (Armada II).** A direction uniform on the sphere; a speed uniform from zero to
//!   `ST3D_CHUNK_MAX_VELOCITY`, times the square root of a hundredth of the model's radius when that is over
//!   [`LARGE_RADIUS`] (larger models throw faster pieces); a spin rate per axis of the piece, each uniform within
//!   `ST3D_CHUNK_MAX_ANGULAR_VELOCITY`, times [`LARGE_RADIUS`] over the piece's own radius when that is larger; a life of
//!   `ST3D_CHUNK_LIFETIME_AVG` plus or minus `ST3D_CHUNK_LIFETIME_DEVIATION`; gone outright once it has passed (read
//!   from the executable, static; measured: life, speed bound, straight line, per-axis spin bound, the large model rule
//!   once; the spin rule for large pieces is not seen).
//! - **How they fly (Armada I).** A direction from three uniform components, drawn again while shorter than a tenth, then
//!   made unit length; a speed uniform up to `ST3D_CHUNK_MAX_VELOCITY`; spin per axis uniform within
//!   `ST3D_CHUNK_MAX_ANGULAR_VELOCITY`; a life uniform up to `ST3D_CHUNK_MAX_LIFETIME`; no large model rule (read from the
//!   executable, static; not measured).
//! - **Both.** The unit's own velocity, gravity and drag are ignored; no fade (read from the executable, static; measured
//!   for Armada II). Time is game time: frozen while paused, scaled by the game speed (read from the executable, static;
//!   measured for the pause). The random numbers are the client's, not the sim's (read from the executable, static).
//! - **Keys.** [`Settings`]: `ST3D_CHUNK_*` of `ART_CFG.h` as parsed with the explosion definitions (`ChunkCfg`, #1279),
//!   each game's executable defaults for absent keys (read from the executable, static). Armada II reads six keys and not
//!   `ST3D_CHUNK_DENSITY` or `ST3D_CHUNK_MAX_LIFETIME`; Armada I reads those two and the cap, speed and spin keys.
//! - **Cap.** Armada II: before each new piece, if more than `ST3D_CHUNK_MANAGER_MAX_CHUNKS` are alive the oldest is
//!   freed; the new one is always made, so one more than the cap lives (read from the executable, static; measured).
//!   Armada I: the same check once per face (read from the executable, static).
//! - **Look.** Each piece is drawn with the `StandardMaterial` of the part it was cut from (its texture and team colour),
//!   lit by the scene. INTERIM: the original draws chunks with the hull materials, lit on the CPU; STA64's hull look is not
//!   applied to them (its shader reads more of the mesh than the pieces carry). No smoke from the pieces (INTERIM: the
//!   original's, at its highest detail level, waits for a detail mapping). The pieces are cut from what is drawn: Roots
//!   cuts a model's `borg` node of a Borg player's units only (read from the executable, static), and STA64 draws that
//!   node on no unit yet.
//! - **Other models.** A construction effect taken away, a cocoon and a replacement weapon's `replacementFractionSOD`
//!   break up the same way ([`Shatter`]).
//!
//! The meshes of the pieces are made for the renderer alone and carry position, normal and texture coordinates, which is
//! all `StandardMaterial` needs; nothing reads them after they are made, and they go with the last piece holding them.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use sta_content::{ChunkCfg, Profile};
use sta_sim::{EntityId, Removal, SimEvent, TICK_HZ};

use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::construction::ConstructionPart;
use crate::render::hulls::{HullPart, HullSource, HullTriangle, HullTriangles, HullView, loose_material};
use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
use crate::sim_link::{ContentRes, SimEntities, SimLink, SimMsg};

/// Armada II's defaults of absent `ART_CFG.h` chunk keys (read from the executable, static; partly measured).
pub const DEFAULT_MAX_CHUNKS: u32 = 3000;
pub const DEFAULT_SIZE_FACTOR: f32 = 0.6;
pub const DEFAULT_LIFETIME_AVERAGE: f32 = 3.0;
pub const DEFAULT_LIFETIME_DEVIATION: f32 = 1.0;
pub const DEFAULT_MAX_ANGULAR_VELOCITY: f32 = 4.0;
pub const DEFAULT_MAX_VELOCITY: f32 = 200.0;
/// Armada I's defaults of its absent chunk keys (read from the executable, static).
pub const A1_DEFAULT_MAX_CHUNKS: u32 = 3000;
pub const A1_DEFAULT_DENSITY: f32 = 1.0;
pub const A1_DEFAULT_MAX_LIFETIME: f32 = 3.0;
pub const A1_DEFAULT_MAX_ANGULAR_VELOCITY: f32 = 4.0;
pub const A1_DEFAULT_MAX_VELOCITY: f32 = 200.0;
/// Armada II: above this model radius the pieces fly faster, above this piece radius they spin slower (read from the
/// executable, static).
pub const LARGE_RADIUS: f32 = 100.0;
/// The share of the model's radius a large model's speed scales with, under a square root (read from the executable, static).
const LARGE_SPEED_SHARE: f32 = 0.01;
/// Armada I: a direction shorter than this is drawn again (read from the executable, static).
const A1_SHORTEST_DIRECTION: f32 = 0.1;
/// STA64's bound on the pieces one face makes under Armada I's density (INTERIM: the original has none; a huge density
/// would otherwise make the client spin on one death).
pub const A1_PIECES_PER_FACE_MAX: u32 = 16;

/// Which game's chunk rules apply, from the content profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkRules {
    /// Armada II's cut and flight; `fo_gate`: the Fleet Operations 4 (Evolution) and Roots class key `explosionChunks`
    /// applies.
    Armada2 { fo_gate: bool },
    /// Armada I's one piece per face.
    Armada1,
}

impl ChunkRules {
    /// STA64's own content follows Armada II's rules.
    pub fn of(profile: Profile) -> ChunkRules {
        match profile {
            Profile::Sta1Classic => ChunkRules::Armada1,
            // Only the Evolution and Roots hooks read `explosionChunks`; the Dominion War hook (the Fleet Operations 3.x
            // stand-in) and its engine have no string for it (read from the hooks and executables, static).
            Profile::Fo4 | Profile::FleetOps4 => ChunkRules::Armada2 { fo_gate: true },
            Profile::Fo3 | Profile::Sta2Classic | Profile::Native => ChunkRules::Armada2 { fo_gate: false },
        }
    }
}

/// The chunk settings in force. Each game reads only some of them; the others hold its defaults and are not used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub max_chunks: u32,
    pub size_factor: f32,
    pub lifetime_average: f32,
    pub lifetime_deviation: f32,
    pub max_angular_velocity: f32,
    pub max_velocity: f32,
    /// Armada I only.
    pub density: f32,
    /// Armada I only.
    pub max_lifetime: f32,
}

impl Settings {
    /// The keys of the content the game reads, its executable's defaults for the absent ones.
    pub fn from_cfg(cfg: &ChunkCfg, rules: ChunkRules) -> Settings {
        let f = |v: Option<sta_content::Fixed>, d: f32| v.map_or(d, |v| v.to_f32()).max(0.0);
        match rules {
            ChunkRules::Armada2 { .. } => Settings {
                max_chunks: cfg.max_chunks.unwrap_or(DEFAULT_MAX_CHUNKS),
                size_factor: f(cfg.size_factor, DEFAULT_SIZE_FACTOR),
                lifetime_average: f(cfg.lifetime_average, DEFAULT_LIFETIME_AVERAGE),
                lifetime_deviation: f(cfg.lifetime_deviation, DEFAULT_LIFETIME_DEVIATION),
                max_angular_velocity: f(cfg.max_angular_velocity, DEFAULT_MAX_ANGULAR_VELOCITY),
                max_velocity: f(cfg.max_velocity, DEFAULT_MAX_VELOCITY),
                density: A1_DEFAULT_DENSITY,
                max_lifetime: A1_DEFAULT_MAX_LIFETIME,
            },
            ChunkRules::Armada1 => Settings {
                max_chunks: cfg.max_chunks.unwrap_or(A1_DEFAULT_MAX_CHUNKS),
                size_factor: DEFAULT_SIZE_FACTOR,
                lifetime_average: DEFAULT_LIFETIME_AVERAGE,
                lifetime_deviation: DEFAULT_LIFETIME_DEVIATION,
                max_angular_velocity: f(cfg.max_angular_velocity, A1_DEFAULT_MAX_ANGULAR_VELOCITY),
                max_velocity: f(cfg.max_velocity, A1_DEFAULT_MAX_VELOCITY),
                density: f(cfg.density, A1_DEFAULT_DENSITY),
                max_lifetime: f(cfg.max_lifetime, A1_DEFAULT_MAX_LIFETIME),
            },
        }
    }
}

/// Whether the Stock pieces are the ones drawn: under the Stock look with a stock implementation registered. Without the
/// profile resources (the windowless tests of other effects) they are not.
pub(super) fn stock_pieces(profile: Option<&RenderProfile>, effects: Option<&ProfileEffects>) -> bool {
    match (profile, effects) {
        (Some(p), Some(e)) => e.implementation(*p, Effect::HullPieces) == RenderProfile::Stock,
        _ => false,
    }
}

/// The client's random numbers for one death (never the sim's): a SplitMix64 stream seeded by the unit and the tick, so
/// two deaths cut differently and a test can seed it.
#[derive(Debug, Clone)]
pub struct PieceRng(u64);

impl PieceRng {
    pub fn new(seed: u64) -> PieceRng {
        PieceRng(seed)
    }

    fn for_death(unit: EntityId, tick: u64) -> PieceRng {
        PieceRng::new(u64::from(unit.0).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ tick.rotate_left(32))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in 0..1.
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform in -1..1.
    pub fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    /// Uniform in 0..n (n > 0).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// The bounding radius of points: the sphere about the centre of their box.
pub fn bounding_radius(points: impl Iterator<Item = Vec3> + Clone) -> f32 {
    let (lo, hi) = points.clone().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(p), hi.max(p)));
    if lo.x > hi.x {
        return 0.0;
    }
    let centre = (lo + hi) / 2.0;
    points.map(|p| p.distance(centre)).fold(0.0, f32::max)
}

/// Armada II's cut of one part's faces into pieces, each a list of face indices; `size` is in the part's space. Until no
/// face is left: a random remaining face is taken, the reference point is the first vertex of the face at the same index
/// of the whole list (the original's quirk), and every remaining face with any vertex strictly closer than `size` to it
/// joins. Every face is in exactly one piece.
pub fn cut(tris: &[HullTriangle], size: f32, rng: &mut PieceRng) -> Vec<Vec<usize>> {
    cut_with(tris, size, |n| rng.below(n))
}

/// [`cut`] with the random pick given: `pick(n)` is an index into the `n` faces still remaining.
pub fn cut_with(tris: &[HullTriangle], size: f32, mut pick: impl FnMut(usize) -> usize) -> Vec<Vec<usize>> {
    let reach = size.max(0.0) * size.max(0.0);
    let mut remaining: Vec<usize> = (0..tris.len()).collect();
    let mut pieces = Vec::new();
    while !remaining.is_empty() {
        let r = pick(remaining.len()).min(remaining.len() - 1);
        let mut piece = vec![remaining.swap_remove(r)];
        let reference = Vec3::from(tris[r].positions[0]);
        let mut i = 0;
        while i < remaining.len() {
            if tris[remaining[i]].positions.iter().any(|p| Vec3::from(*p).distance_squared(reference) < reach) {
                piece.push(remaining.swap_remove(i));
            } else {
                i += 1;
            }
        }
        pieces.push(piece);
    }
    pieces
}

/// Armada I's pieces of one part: for each face in order, how many pieces it makes under `density`.
pub fn a1_counts(faces: usize, density: f32) -> Vec<u32> {
    let mut sum = 0.0f32;
    (0..faces)
        .map(|_| {
            sum += density.max(0.0);
            let mut n = 0;
            while sum > 1.0 && n < A1_PIECES_PER_FACE_MAX {
                sum -= 1.0;
                n += 1;
            }
            if n == A1_PIECES_PER_FACE_MAX {
                sum = sum.min(1.0);
            }
            n
        })
        .collect()
}

/// One piece: faces about the centre of their distinct vertices, for the renderer alone, with every attribute
/// `StandardMaterial` reads. Returns the mesh, the centre in the part's space and the piece's radius about it there.
pub fn piece_mesh(tris: &[HullTriangle], faces: &[usize]) -> (Mesh, Vec3, f32) {
    let mut distinct: Vec<[u32; 3]> = faces.iter().flat_map(|&i| tris[i].positions).map(|p| p.map(f32::to_bits)).collect();
    distinct.sort_unstable();
    distinct.dedup();
    let centre = distinct.iter().map(|p| Vec3::from(p.map(f32::from_bits))).sum::<Vec3>() / distinct.len().max(1) as f32;
    let (mut positions, mut normals, mut uvs) = (Vec::new(), Vec::new(), Vec::new());
    let mut radius = 0.0f32;
    for &i in faces {
        let t = &tris[i];
        for k in 0..3 {
            let p = Vec3::from(t.positions[k]) - centre;
            radius = radius.max(p.length());
            positions.push(p.to_array());
            normals.push(t.normals[k]);
            uvs.push(t.uvs[k]);
        }
    }
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    (mesh, centre, radius)
}

/// One piece in flight. Its place at age `t` seconds is `origin + velocity * t`, turned on its own axes by `spin * t`.
#[derive(Component, Debug, Clone)]
pub struct HullPiece {
    /// Game time in ticks.
    pub born: f64,
    /// Seconds; the piece is gone once its age has passed this.
    pub life: f32,
    pub origin: Vec3,
    pub velocity: Vec3,
    pub rotation: Quat,
    /// Radians per second about each of the piece's own axes.
    pub spin: Vec3,
}

/// How one piece flies: velocity, spin and life.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    pub velocity: Vec3,
    pub spin: Vec3,
    pub life: f32,
}

/// Armada II: `model_radius` and `piece_radius` in world units.
pub fn motion_a2(rng: &mut PieceRng, settings: &Settings, model_radius: f32, piece_radius: f32) -> Motion {
    let life = settings.lifetime_average + rng.signed() * settings.lifetime_deviation;
    let u = rng.signed();
    let theta = rng.signed() * std::f32::consts::PI;
    let rho = (1.0 - u * u).max(0.0).sqrt();
    let dir = Vec3::new(rho * theta.sin(), u, rho * theta.cos());
    let mut most = settings.max_velocity;
    if model_radius > LARGE_RADIUS {
        most *= (LARGE_SPEED_SHARE * model_radius).sqrt();
    }
    let velocity = dir * rng.unit() * most;
    let mut turn = settings.max_angular_velocity;
    if piece_radius > LARGE_RADIUS {
        turn *= LARGE_RADIUS / piece_radius;
    }
    let spin = Vec3::new(rng.signed(), rng.signed(), rng.signed()) * turn;
    Motion { velocity, spin, life }
}

/// Armada I.
pub fn motion_a1(rng: &mut PieceRng, settings: &Settings) -> Motion {
    let life = rng.unit() * settings.max_lifetime;
    let dir = loop {
        let v = Vec3::new(rng.signed(), rng.signed(), rng.signed());
        if v.length() >= A1_SHORTEST_DIRECTION {
            break v.normalize();
        }
    };
    let velocity = dir * rng.unit() * settings.max_velocity;
    let spin = Vec3::new(rng.signed(), rng.signed(), rng.signed()) * settings.max_angular_velocity;
    Motion { velocity, spin, life }
}

fn secs_since(clock: &AnimClock, born: f64) -> f32 {
    ((clock.now() * TICK_HZ as f64 - born) / TICK_HZ as f64) as f32
}

/// The live pieces, oldest first, and the cap.
struct Live {
    alive: std::collections::VecDeque<Entity>,
    max: usize,
}

impl Live {
    fn of(pieces: &Query<(Entity, &HullPiece)>, settings: &Settings) -> Live {
        let mut sorted: Vec<(f64, Entity)> = pieces.iter().map(|(e, p)| (p.born, e)).collect();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        Live { alive: sorted.into_iter().map(|(_, e)| e).collect(), max: settings.max_chunks as usize }
    }

    /// Frees the oldest piece while more than the cap are alive (one check, as the original makes before a new piece).
    fn check(&mut self, cmds: &mut Commands) {
        if self.alive.len() > self.max
            && let Some(oldest) = self.alive.pop_front()
        {
            cmds.entity(oldest).try_despawn();
        }
    }
}

/// One drawn hull part of the dying unit.
struct Part<'a> {
    tris: &'a [HullTriangle],
    at: GlobalTransform,
    material: Handle<StandardMaterial>,
}

/// The bounding radius of a drawn model in world units.
fn drawn_radius(parts: &[Part]) -> f32 {
    bounding_radius(parts.iter().flat_map(|p| p.tris.iter().flat_map(|t| t.positions).map(|q| p.at.transform_point(Vec3::from(q)))))
}

/// The pieces of each unit that explodes where the local player can see it, cut from its drawn hull parts.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn spawn_pieces(
    mut cmds: Commands,
    mut msgs: MessageReader<SimMsg>,
    clock: Res<AnimClock>,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    content: Option<Res<ContentRes>>,
    ents: Option<Res<SimEntities>>,
    link: Option<Res<SimLink>>,
    children: Query<&Children>,
    unfinished: Query<(), With<ConstructionPart>>,
    parts: Query<(&HullPart, &HullTriangles, &GlobalTransform, Option<&HullSource>, Option<&MeshMaterial3d<StandardMaterial>>, Option<&InheritedVisibility>)>,
    live: Query<(Entity, &HullPiece)>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    view: Option<Res<HullView>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
) {
    let stock = stock_pieces(profile.as_deref(), effects.as_deref());
    let (Some(mut meshes), Some(content), Some(ents), true) = (meshes, content, ents, stock) else {
        msgs.clear();
        return;
    };
    let db = &content.0;
    let rules = ChunkRules::of(db.profile());
    let settings = Settings::from_cfg(db.explosions().chunks(), rules);
    let tick = (clock.now() * TICK_HZ as f64).max(0.0) as u64;
    let born = clock.now() * TICK_HZ as f64;
    let mut live = Live::of(&live, &settings);
    for SimMsg(ev) in msgs.read() {
        let SimEvent::Destroyed { id, cause, .. } = ev else { continue };
        let black_hole = match cause {
            Removal::BlackHole { centre } => Some(crate::render::units::to_bevy(centre.to_f32())),
            Removal::Exploded | Removal::YardFragmented | Removal::YardDisassembled => None,
            _ => continue,
        };
        let disassemble = *cause == Removal::YardDisassembled;
        // A unit without a drawn entity is one the local player cannot see (and one the client has no model of).
        let Some(&root) = ents.0.get(id) else { continue };
        // The class keys, from the last view that held the unit (the one before its removal).
        let def = link.as_deref().and_then(|l| l.prev().unit(*id).or_else(|| l.curr().unit(*id))).and_then(|u| db.unit(u.def));
        // Of an unfinished station only the revealed faces fly: `render::unbuild` throws them.
        if children.iter_descendants(root).any(|e| unfinished.contains(e)) {
            continue;
        }
        if let ChunkRules::Armada2 { fo_gate } = rules
            && let Some(def) = def
            && (def.hidden || (*cause == Removal::Exploded && fo_gate && def.fx.no_explosion_chunks))
        {
            continue;
        }
        let drawn: Vec<Part> = children
            .iter_descendants(root)
            .filter_map(|e| {
                let (hull, tris, at, source, standard, shown) = parts.get(e).ok()?;
                if shown.is_some_and(|v| !v.get()) || tris.0.is_empty() {
                    return None;
                }
                let material = source.map(|s| s.source.clone()).or_else(|| standard.map(|m| m.0.clone()))?;
                let material = loose_material(material, hull, view.as_deref(), materials.as_deref_mut());
                Some(Part { tris: &tris.0[..], at: *at, material })
            })
            .collect();
        let model_radius = drawn_radius(&drawn);
        let mut rng = PieceRng::for_death(*id, tick);
        for part in &drawn {
            throw(&mut cmds, &mut meshes, &mut live, &mut rng, part, rules, &settings, model_radius, born, |origin, m| {
                if disassemble {
                    *m = Motion { velocity: Vec3::Y * (model_radius / 10.0), spin: Vec3::ZERO, life: 10.0 };
                }
                if let Some(black_hole) = black_hole {
                    m.velocity = (black_hole - origin) / m.life.max(f32::EPSILON);
                }
            });
        }
    }
}

/// Cut one part into pieces and throw them; `steer` may change how a piece that starts at its origin flies.
#[allow(clippy::too_many_arguments)]
fn throw(
    cmds: &mut Commands,
    meshes: &mut Assets<Mesh>,
    live: &mut Live,
    rng: &mut PieceRng,
    part: &Part,
    rules: ChunkRules,
    settings: &Settings,
    model_radius: f32,
    born: f64,
    steer: impl Fn(Vec3, &mut Motion),
) {
    let (scale, rotation, _) = part.at.to_scale_rotation_translation();
    let world_scale = scale.max_element().max(f32::EPSILON);
    let mut spawn = |cmds: &mut Commands, rng: &mut PieceRng, faces: &[usize]| -> Entity {
        let (mesh, centre, radius) = piece_mesh(part.tris, faces);
        let mut m = match rules {
            ChunkRules::Armada2 { .. } => motion_a2(rng, settings, model_radius, radius * world_scale),
            ChunkRules::Armada1 => motion_a1(rng, settings),
        };
        let origin = part.at.transform_point(centre);
        steer(origin, &mut m);
        cmds.spawn((
            HullPiece { born, life: m.life, origin, velocity: m.velocity, rotation, spin: m.spin },
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(part.material.clone()),
            Transform { translation: origin, rotation, scale },
            Visibility::default(),
            // The match's end takes it.
            crate::shared::match_markers::MatchEntity,
        ))
        .id()
    };
    match rules {
        ChunkRules::Armada2 { .. } => {
            for faces in cut(part.tris, settings.size_factor * model_radius / world_scale, rng) {
                live.check(cmds);
                let piece = spawn(cmds, rng, &faces);
                live.alive.push_back(piece);
            }
        }
        ChunkRules::Armada1 => {
            for (face, n) in a1_counts(part.tris.len(), settings.density).into_iter().enumerate() {
                live.check(cmds);
                for _ in 0..n {
                    let piece = spawn(cmds, rng, &[face]);
                    live.alive.push_back(piece);
                }
            }
        }
    }
}

/// The hull parts a drawn model is made of, and those of one under construction with only its revealed faces.
type DrawnPart = (
    Option<&'static HullTriangles>,
    Option<&'static ConstructionPart>,
    &'static GlobalTransform,
    Option<&'static HullSource>,
    Option<&'static MeshMaterial3d<StandardMaterial>>,
    Option<&'static InheritedVisibility>,
);

/// Breaks a drawn model into pieces outside a unit's death: a construction effect taken away, a cocoon that opens, the
/// model a replacement weapon names. They fly as a dead ship's do (read from the executable, static: the same routine;
/// of a model under construction as many faces as are revealed, in the order of their reveal; no class key asks for
/// less). Only under the Stock look.
#[derive(bevy::ecs::system::SystemParam)]
pub(in crate::render) struct Shatter<'w, 's> {
    clock: Res<'w, AnimClock>,
    profile: Option<Res<'w, RenderProfile>>,
    effects: Option<Res<'w, ProfileEffects>>,
    content: Option<Res<'w, ContentRes>>,
    children: Query<'w, 's, &'static Children>,
    parts: Query<'w, 's, (&'static HullPart, DrawnPart)>,
    live: Query<'w, 's, (Entity, &'static HullPiece)>,
    meshes: Option<ResMut<'w, Assets<Mesh>>>,
    view: Option<Res<'w, HullView>>,
    materials: Option<ResMut<'w, Assets<StandardMaterial>>>,
}

impl Shatter<'_, '_> {
    /// Throw the pieces of the model under `root`, and free the meshes only its construction used. The caller
    /// despawns the root.
    pub(in crate::render) fn shatter(&mut self, cmds: &mut Commands, root: Entity) {
        let Some(meshes) = self.meshes.as_deref_mut() else { return };
        let mut drawn = Vec::new();
        for e in self.children.iter_descendants(root) {
            let Ok((hull, (kept, building, at, source, standard, shown))) = self.parts.get(e) else { continue };
            let tris = match building {
                Some(part) => {
                    let revealed = meshes.get(&part.partial).map(mesh_triangles).unwrap_or_default();
                    meshes.remove(part.partial.id());
                    revealed
                }
                None => kept.map(|k| k.0.to_vec()).unwrap_or_default(),
            };
            let Some(material) = source.map(|s| s.source.clone()).or_else(|| standard.map(|m| m.0.clone())) else { continue };
            if shown.is_none_or(|v| v.get()) && !tris.is_empty() {
                let material = loose_material(material, hull, self.view.as_deref(), self.materials.as_deref_mut());
                drawn.push((tris, *at, material));
            }
        }
        let (Some(content), true) = (&self.content, stock_pieces(self.profile.as_deref(), self.effects.as_deref())) else { return };
        let db = &content.0;
        let rules = ChunkRules::of(db.profile());
        let settings = Settings::from_cfg(db.explosions().chunks(), rules);
        let born = self.clock.now() * TICK_HZ as f64;
        let mut live = Live::of(&self.live, &settings);
        let parts: Vec<Part> = drawn.iter().map(|(tris, at, material)| Part { tris, at: *at, material: material.clone() }).collect();
        let model_radius = drawn_radius(&parts);
        let mut rng = PieceRng::new(root.to_bits() ^ (born.max(0.0) as u64).rotate_left(32));
        for part in &parts {
            throw(cmds, meshes, &mut live, &mut rng, part, rules, &settings, model_radius, born, |_, _| {});
        }
    }
}

/// Every triangle a mesh's indices draw.
fn mesh_triangles(mesh: &Mesh) -> Vec<HullTriangle> {
    let (Some(positions), Some(normals), Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)), Some(indices)) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|a| a.as_float3()),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL).and_then(|a| a.as_float3()),
        mesh.attribute(Mesh::ATTRIBUTE_UV_0),
        mesh.indices(),
    ) else {
        return Vec::new();
    };
    let corners: Vec<usize> = indices.iter().collect();
    corners
        .chunks_exact(3)
        .map(|c| HullTriangle {
            positions: [positions[c[0]], positions[c[1]], positions[c[2]]],
            normals: [normals[c[0]], normals[c[1]], normals[c[2]]],
            uvs: [uvs[c[0]], uvs[c[1]], uvs[c[2]]],
        })
        .collect()
}

/// Fly each piece and end it once its life has passed. The spin is applied on the piece's own axes; a constant rate
/// per axis applied a step at a time comes to this turn about their sum.
fn update_pieces(mut cmds: Commands, clock: Res<AnimClock>, mut q: Query<(Entity, &HullPiece, &mut Transform)>) {
    for (e, p, mut tf) in &mut q {
        let t = secs_since(&clock, p.born).max(0.0);
        if t > p.life {
            cmds.entity(e).try_despawn();
            continue;
        }
        tf.translation = p.origin + p.velocity * t;
        tf.rotation = p.rotation * Quat::from_scaled_axis(-p.spin * t);
    }
}

/// Registers the stock hull pieces and runs them.
pub struct StockHullPiecesPlugin;

impl Plugin for StockHullPiecesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProfileEffects>();
        app.world_mut().resource_mut::<ProfileEffects>().register_stock(Effect::HullPieces);
        // Before the unit sync: the frame a unit leaves the view its drawn entity is still there to cut from.
        app.add_systems(Update, (spawn_pieces.before(crate::render::units::sync_units), update_pieces.after(spawn_pieces)).in_set(GameSet::Interpolate));
    }
}

#[cfg(test)]
#[path = "stock_chunks_tests.rs"]
mod tests;
