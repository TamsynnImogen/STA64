//! The original engine's class sphere radius of a model (#1156, #1808): what the minimap sizes
//! nebula and planet footprints by. Separate from [`UnitDef::radius`], the collision radius, which
//! keeps its own rule.
//!
//! Rule (read from the executable, static; a bench check fits the footprint width of every stock
//! nebula measured. Armada II, Fleet Operations 3.x and 4 and Roots alike: the engine routines are
//! unchanged in all of them). The radius the class keeps is not the model's bounding sphere but
//! the largest radius of its shield ellipsoid, which the shield set-up writes over the model's
//! sphere just before the class copies it:
//! - The model is the definition's model at its `scaleSOD`. Every node's own translation is
//!   multiplied by the scale and so are mesh vertices; sprite-node sizes are not.
//! - The points are those of the database root, the *last* node without a parent, and of every
//!   node below it. The root's own transform is left out; every other node is placed by its own
//!   transform composed through its parents. Nodes outside the root's subtree add nothing.
//! - A mesh adds every vertex (every level of detail, damage and hardpoint mesh alike). A sprite
//!   node adds the four corners of its `@sprite_node` entry, found by the node name up to the first
//!   `_`: a billboard its translation plus and minus the entry's size on x and y (the size used as a
//!   half extent), any other quad the corners at plus and minus half the size in the node's own x/y
//!   plane, through the node's transform. An unknown entry adds nothing. Other nodes add nothing
//!   A cloud emitter node adds the corners `+-cloud_radius` (times the scale) on every axis through
//!   its node transform, as the transport glow's sphere does; spray and beam emitters add none.
//! - The ellipsoid's centre is the centre of the points' axis-aligned box; its radius on each axis
//!   is the square root of three times the box's half extent on that axis.
//! - When the model has mesh vertices (not all at the centre) and its box has depth on every axis,
//!   all three radii are scaled together so that the ellipsoid just holds every mesh vertex, and
//!   then grown in proportion so that the largest one gains the definition's `shieldPad` (default
//!   [`Ellipsoid::DEFAULT_SHIELD_PAD`]). A model made only of sprites skips this step, and so does
//!   a box flat on any axis (the engine's fit then divides by a zero radius and finds no vertex).
//! - The radius is the largest of the three (zero with no points).
//! - A model that cannot be found is replaced by the engine's fallback model of that name,
//!   [`FALLBACK_MODEL`], at the same scale. If neither loads, the radius stays zero.
//!
//! The Armada II family uses the same fitted ellipsoid for class radius, shield contact and rendering.

use a2fmt::math::{Ellipsoid, Matrix34};
use a2fmt::sod::{NodeKind, Sod};
use sta_core::Fixed;

use crate::UnitDef;
use crate::launch::ModelSod;

/// The model the engine loads in place of one it cannot find (read from the executable, static).
pub const FALLBACK_MODEL: &str = "default";

/// A `@sprite_node` entry's size and whether it is a billboard.
pub type SpriteNodeSize = ([f32; 2], bool);

/// What the engine's point set reads from the sprite tables: a `@sprite_node` entry's size and
/// billboard flag, and the radius of a `cloud` `@emitter` (`None` for any other kind, or an
/// entry the tables lack). A plain closure over sprite nodes is a table with no emitters.
pub trait SphereTables {
    fn sprite_node(&mut self, id: &str) -> Option<SpriteNodeSize>;
    fn cloud_radius(&mut self, _id: &str) -> Option<f32> {
        None
    }
}

impl<F: FnMut(&str) -> Option<SpriteNodeSize>> SphereTables for F {
    fn sprite_node(&mut self, id: &str) -> Option<SpriteNodeSize> {
        self(id)
    }
}

/// The mounted sprite tables, read on first use.
pub(crate) struct Loaded<'a> {
    pub vfs: &'a sta_vfs::Vfs,
    pub table: &'a mut Option<a2fmt::spr::SpriteTable>,
}

impl SphereTables for Loaded<'_> {
    fn sprite_node(&mut self, id: &str) -> Option<SpriteNodeSize> {
        self.table.get_or_insert_with(|| sta_assets::load_sprite_table(self.vfs)).sprite_node(id).map(|s| (s.size, s.billboard))
    }
    fn cloud_radius(&mut self, id: &str) -> Option<f32> {
        self.table.get_or_insert_with(|| sta_assets::load_sprite_table(self.vfs)).emitter(id)
            .filter(|e| e.emitter_type == a2fmt::spr::EmitterType::Cloud).map(|e| e.cloud_radius)
    }
}

/// The class sphere radius of `sod` at `scale`, as the engine computes it (module docs), with
/// `shield_pad` the definition's `shieldPad`. `sprite_node` gives the size of a `@sprite_node`
/// entry by id.
pub fn radius(sod: &Sod, scale: f32, shield_pad: f32, tables: &mut dyn SphereTables) -> f32 {
    let (points, mesh) = points(sod, scale, tables);
    shield_fit(&points, &mesh, shield_pad).map_or(0.0, longest_axis)
}

/// The height of the class sphere's centre of `sod` at `scale` above the model origin: the centre
/// of the points' axis-aligned box (module docs, sprite nodes included), on y; zero with no points.
pub(crate) fn centre_height(sod: &Sod, scale: f32, tables: &mut dyn SphereTables) -> f32 {
    let (points, _) = points(sod, scale, tables);
    let lo = points.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    let hi = points.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
    if lo.is_finite() && hi.is_finite() { (lo + hi) / 2.0 } else { 0.0 }
}

/// The model's points (module docs) and, separately, its mesh vertices among them, placed and
/// scaled the same way.
fn points(sod: &Sod, scale: f32, tables: &mut dyn SphereTables) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let mut points: Vec<[f32; 3]> = Vec::new();
    let mut mesh_points: Vec<[f32; 3]> = Vec::new();
    let Some(root) = (0..sod.nodes.len()).rev().find(|&i| sod.nodes[i].parent.is_none()) else { return (points, mesh_points) };
    // (node, its world transform); the root's own transform is left out.
    let mut stack = vec![(root, Matrix34::IDENTITY)];
    let mut visits = 0;
    while let Some((i, world)) = stack.pop() {
        visits += 1;
        if visits > sod.nodes.len() {
            break;
        }
        let node = &sod.nodes[i];
        match &node.kind {
            NodeKind::Mesh(mesh) => mesh_points.extend(mesh.positions.iter().map(|p| world.transform_point([p[0] * scale, p[1] * scale, p[2] * scale]))),
            NodeKind::Sprite => {
                if let Some(([w, h], billboard)) = tables.sprite_node(node.sprite_node_id()) {
                    if billboard {
                        let [x, y, z] = world.translation();
                        points.extend([[x - w, y - h, z], [x + w, y - h, z], [x + w, y + h, z], [x - w, y + h, z]]);
                    } else {
                        let (hw, hh) = (w / 2.0, h / 2.0);
                        points.extend([[hw, -hh, 0.0], [hw, hh, 0.0], [-hw, hh, 0.0], [-hw, -hh, 0.0]].map(|p| world.transform_point(p)));
                    }
                }
            }
            // A cloud emitter adds the corners of its box, `+-cloud_radius` on every axis at the
            // model's scale, through the node's transform; spray and beam emitters add none.
            NodeKind::Emitter { emitter } => {
                if let Some(r) = tables.cloud_radius(emitter) {
                    let r = r * scale;
                    points.extend([[-r, -r, -r], [r, r, r]].map(|p| world.transform_point(p)));
                }
            }
            _ => {}
        }
        for &c in &node.children {
            let mut local = sod.nodes[c].transform;
            for t in &mut local.m[9..12] {
                *t *= scale;
            }
            stack.push((c, local.then(&world)));
        }
    }
    points.extend_from_slice(&mesh_points);
    (points, mesh_points)
}

/// The engine's shield ellipsoid of `points` (module docs): the box's half
/// extents times the square root of three, or, with mesh vertices and a box with depth on every
/// axis, the box-shaped ellipsoid that just holds them grown by `shield_pad`.
fn shield_fit(points: &[[f32; 3]], mesh: &[[f32; 3]], shield_pad: f32) -> Option<Ellipsoid> {
    let first = points.first()?;
    let (mut lo, mut hi) = (*first, *first);
    for p in points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    // The mesh fit scales the box's radii by one factor, so starting from the half extents (as
    // `Ellipsoid::fit` does) or from three times their square root ends at the same ellipsoid.
    // A flat box gives the engine an infinite scale on that axis, every vertex a NaN distance and
    // so no fit and no pad (read from the executable, static).
    if (0..3).all(|k| hi[k] > lo[k]) && let Some(fitted) = Ellipsoid::fit(lo, hi, mesh.iter().copied()) {
        return Some(fitted.scaled(1.0, shield_pad));
    }
    Some(Ellipsoid {
        centre: std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0),
        axes: std::array::from_fn(|k| 3.0f32.sqrt() * (hi[k] - lo[k]) / 2.0),
    })
}

fn longest_axis(shape: Ellipsoid) -> f32 {
    shape.axes.into_iter().fold(0.0, f32::max)
}

/// The class sphere radius of `def`'s model: its own model, else [`FALLBACK_MODEL`] at the same scale,
/// else zero. A model that exists only as a render replacement (glTF/GLB/M3D) with no readable
/// SOD has no counterpart in the original: STA64's own stand-in for it is the collision radius
/// ([`UnitDef::radius`], itself a fallback for such models).
pub(crate) fn of_def(def: &UnitDef, read: &mut dyn FnMut(&str) -> ModelSod, tables: &mut dyn SphereTables) -> (Fixed, Option<crate::def::ShieldGeometry>) {
    let scale = def.scale.to_f32();
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let key = def.model.trim().to_ascii_lowercase();
    let key = key.trim_end_matches(".sod");
    let sod = match if key.is_empty() { ModelSod::Missing } else { read(key) } {
        ModelSod::Sod(s) => Some(s),
        ModelSod::RenderOnly => return (def.radius, None),
        ModelSod::Missing => match read(FALLBACK_MODEL) {
            ModelSod::Sod(s) => Some(s),
            _ => None,
        },
    };
    let pad = def.stats.shield_pad.map_or(Ellipsoid::DEFAULT_SHIELD_PAD, Fixed::to_f32);
    let Some(sod) = sod else { return (Fixed::ZERO, None) };
    let (all, mesh) = points(&sod, scale, tables);
    let Some(shape) = shield_fit(&all, &mesh, pad) else { return (Fixed::ZERO, None) };
    let r = longest_axis(shape);
    let radius = Fixed::from_f64(if r.is_finite() { f64::from(r) } else { 0.0 });
    let axes = sta_core::Vec3::from_f32(shape.axes);
    let geometry = (axes.x > Fixed::ZERO && axes.y > Fixed::ZERO && axes.z > Fixed::ZERO)
        .then(|| crate::def::ShieldGeometry { centre: sta_core::Vec3::from_f32(shape.centre), axes });
    (radius, geometry)
}

/// Whether the minimap reads `def`'s sphere: it has a `mapSprite` key.
pub fn wanted(def: &UnitDef) -> bool {
    def.raw.str("mapSprite").map(str::trim).is_some_and(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
}

/// Fill [`UnitDef::sphere_radius`] of every unit with a `mapSprite` key, reading the sprite tables
/// once, only when a model has a sprite node.
pub fn attach<'a>(vfs: &sta_vfs::Vfs, units: impl Iterator<Item = &'a mut UnitDef>) {
    let mut table: Option<a2fmt::spr::SpriteTable> = None;
    for u in units {
        u.sphere_radius = Fixed::ZERO;
        if !wanted(u) {
            continue;
        }
        u.sphere_radius = of_def(u, &mut |key| crate::launch::read_sod(vfs, key), &mut Loaded { vfs, table: &mut table }).0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use a2fmt::sod::{Container, Mesh, Node};

    fn node(name: &str, parent: Option<usize>, at: [f32; 3], kind: NodeKind) -> Node {
        let mut transform = Matrix34::IDENTITY;
        transform.m[9..12].copy_from_slice(&at);
        Node { node_type: 0, name: name.into(), parent_name: String::new(), parent, children: Vec::new(), transform, kind }
    }

    fn mesh(points: &[[f32; 3]]) -> NodeKind {
        NodeKind::Mesh(Mesh {
            texture_material: String::new(),
            flags: 0,
            textures: Vec::new(),
            texture2: String::new(),
            field_u16: 0,
            positions: points.to_vec(),
            uvs: Vec::new(),
            groups: Vec::new(),
            cull: 1,
            trailing: Vec::new(),
        })
    }

    fn sod(mut nodes: Vec<Node>) -> Sod {
        for i in 0..nodes.len() {
            if let Some(p) = nodes[i].parent {
                nodes[p].children.push(i);
            }
        }
        Sod { container: Container::Storm3D, version: 1.93, texture_materials: Vec::new(), lighting_materials: Vec::new(), nodes, channels: Vec::new(), anim_refs: Vec::new() }
    }

    /// The class sphere centre's height is the middle of the points' box at the model scale, and the
    /// build node's rise the vertical part of its forward axis (read from the executable, static).
    /// Invented model.
    #[test]
    fn the_centre_height_and_the_build_rise_follow_the_model() {
        let mut up = node("hp01", Some(2), [0.0, 5.0, 0.0], mesh(&[]));
        up.transform.m[3..9].copy_from_slice(&[0.0, 0.0, -1.0, 0.0, 1.0, 0.0]);
        let model = sod(vec![node("hull", Some(2), [0.0; 3], mesh(&[[0.0, -10.0, 0.0], [4.0, 30.0, 0.0]])), up, node("base", None, [0.0; 3], mesh(&[]))]);
        assert_eq!(centre_height(&model, 2.0, &mut |_: &str| None), 20.0);
        let yard = UnitDef::new("test_yard", "shipyard");
        assert_eq!(crate::launch::build_rise(&yard, &model, crate::Profile::Sta2Classic), Fixed::ONE);
        let level = sod(vec![node("hp01", Some(1), [0.0; 3], mesh(&[])), node("base", None, [0.0; 3], mesh(&[]))]);
        assert_eq!(crate::launch::build_rise(&yard, &level, crate::Profile::Sta2Classic), Fixed::ZERO);
        assert_eq!(centre_height(&level, 1.0, &mut |_: &str| None), 0.0, "no points");
    }

    /// The rally's centre height counts sprite nodes as well as mesh vertices (read from the
    /// executable, static). Invented model: a hull from y 0 to 10 and a billboard 50 up, 20 half high.
    #[test]
    fn the_centre_height_counts_sprite_nodes() {
        let s = sod(vec![
            node("root", None, [0.0; 3], NodeKind::Null),
            node("hull", Some(0), [0.0; 3], mesh(&[[0.0, 0.0, 0.0], [0.0, 10.0, 0.0]])),
            node("glowa_1", Some(0), [0.0, 50.0, 0.0], NodeKind::Sprite),
        ]);
        assert_eq!(centre_height(&s, 1.0, &mut |_: &str| None), 5.0);
        assert_eq!(centre_height(&s, 1.0, &mut sprites), 35.0);
    }

    /// A cloud emitter adds its box corners (radius times the scale, through the node's transform);
    /// spray and beam emitters, and an emitter the tables lack, add nothing. Invented tables.
    #[test]
    fn a_cloud_emitter_adds_its_box_corners() {
        struct Tabs;
        impl SphereTables for Tabs {
            fn sprite_node(&mut self, _: &str) -> Option<SpriteNodeSize> {
                None
            }
            fn cloud_radius(&mut self, id: &str) -> Option<f32> {
                (id == "cld").then_some(15.0)
            }
        }
        let emitter = |name: &str, id: &str, at: [f32; 3]| node(name, Some(0), at, NodeKind::Emitter { emitter: id.into() });
        let s = sod(vec![
            node("root", None, [0.0; 3], NodeKind::Null),
            emitter("e_cloud", "cld", [10.0, 0.0, 0.0]),
            emitter("e_spray", "spr", [500.0, 0.0, 0.0]),
        ]);
        // Scale 1: corners (-5, -15, -15) and (25, 15, 15): the box is 30 on every axis and the
        // model has no mesh to fit, so the largest radius is root three times 15.
        let box_radius = 3.0f32.sqrt() * 15.0;
        assert!(near(radius(&s, 1.0, 0.0, &mut Tabs), box_radius));
        // Scale 2 doubles the radius and the node's offset.
        assert!(near(radius(&s, 2.0, 0.0, &mut Tabs), 2.0 * box_radius));
        // Without tables the emitters add nothing: no points, radius zero.
        assert_eq!(radius(&s, 1.0, 0.0, &mut |_: &str| None), 0.0);
    }

    fn sprites(id: &str) -> Option<SpriteNodeSize> {
        match id {
            "glowa" => Some(([10.0, 20.0], true)),
            "flatb" => Some(([40.0, 60.0], false)),
            _ => None,
        }
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    const PAD: f32 = Ellipsoid::DEFAULT_SHIELD_PAD;

    fn cube(h: f32) -> NodeKind {
        mesh(&[[-h, -h, -h], [h, -h, -h], [h, h, -h], [-h, h, -h], [-h, -h, h], [h, -h, h], [h, h, h], [-h, h, h]])
    }

    /// A cube mesh: the box's radii (the square root of three times its half extent) already just
    /// hold the corners, so the mesh fit leaves them, and the pad is added once.
    #[test]
    fn a_cube_mesh_is_root_three_times_its_half_extent_plus_the_pad() {
        let s = sod(vec![node("root", None, [0.0; 3], NodeKind::Null), node("hull", Some(0), [0.0; 3], cube(10.0))]);
        assert!(near(radius(&s, 1.0, 0.0, &mut sprites), 3.0f32.sqrt() * 10.0));
        assert!(near(radius(&s, 1.0, PAD, &mut sprites), 3.0f32.sqrt() * 10.0 + PAD));
        // The scale grows the mesh, not the pad.
        assert!(near(radius(&s, 3.0, 2.0, &mut sprites), 3.0f32.sqrt() * 30.0 + 2.0));
        // A pad that takes away more than the ellipsoid leaves a sliver, never a negative radius.
        let padded_away = radius(&s, 1.0, -500.0, &mut sprites);
        assert!(padded_away > 0.0 && padded_away < 1.0, "{padded_away}");
    }

    /// Mesh vertices and node translations scale; the ellipsoid is centred on the points' box, not
    /// on the origin, and scaled to just hold the vertices.
    #[test]
    fn mesh_points_scale_and_the_ellipsoid_is_centred_on_their_box() {
        let s = sod(vec![
            node("root", None, [0.0; 3], NodeKind::Null),
            node("hull", Some(0), [100.0, 0.0, 0.0], mesh(&[[-10.0, 0.0, -5.0], [10.0, 0.0, -5.0], [0.0, 30.0, 5.0]])),
        ]);
        // Points x 90..110, y 0..30, z -5..5: centre (100, 15, 0), half extents 10, 15 and 5. The
        // corners (+-10, -15, -5) are sqrt 3 out in box units, so the box's radii already hold them.
        let want = 15.0 * 3.0f32.sqrt();
        assert!(near(radius(&s, 1.0, 0.0, &mut sprites), want));
        assert!(near(radius(&s, 1.0, PAD, &mut sprites), want + PAD));
        assert!(near(radius(&s, 2.0, PAD, &mut sprites), 2.0 * want + PAD));
    }

    /// A model of sprites only: the square root of three times the box's largest half extent, no
    /// fit and no pad. Sprite-node sizes are not scaled; their positions are. A billboard is its
    /// size each way on x and y, an oriented quad half its size each way in its own plane.
    #[test]
    fn a_sprite_only_model_is_root_three_times_its_largest_half_extent() {
        let root3 = 3.0f32.sqrt();
        let billboard = sod(vec![node("root", None, [0.0; 3], NodeKind::Null), node("glowa_1", Some(0), [0.0, 0.0, 50.0], NodeKind::Sprite)]);
        // Corners (+-10, +-20) about the node: half extents 10 and 20, whatever the scale and pad.
        assert!(near(radius(&billboard, 1.0, PAD, &mut sprites), root3 * 20.0));
        assert!(near(radius(&billboard, 3.0, 9.0, &mut sprites), root3 * 20.0));
        // Two billboards apart: the scale spreads their positions only.
        let two = sod(vec![
            node("root", None, [0.0; 3], NodeKind::Null),
            node("glowa_1", Some(0), [-100.0, 0.0, 0.0], NodeKind::Sprite),
            node("glowa_2", Some(0), [100.0, 0.0, 0.0], NodeKind::Sprite),
        ]);
        assert!(near(radius(&two, 2.0, PAD, &mut sprites), root3 * 210.0));
        // An oriented quad: corners (+-20, +-30) in its own plane.
        let flat = sod(vec![node("root", None, [0.0; 3], NodeKind::Null), node("flatb", Some(0), [0.0; 3], NodeKind::Sprite)]);
        assert!(near(radius(&flat, 5.0, PAD, &mut sprites), root3 * 30.0));
        // An entry the tables do not have adds nothing: no points, radius zero.
        let unknown = sod(vec![node("root", None, [0.0; 3], NodeKind::Null), node("nothere_1", Some(0), [0.0; 3], NodeKind::Sprite)]);
        assert_eq!(radius(&unknown, 1.0, PAD, &mut sprites), 0.0);
    }

    /// Sprites and a mesh: the box spans the sprites, but the fit scales it to just hold the mesh
    /// vertices, so a small mesh pulls the radii in from the square root of three.
    #[test]
    fn with_a_mesh_the_sprites_shape_the_box_and_the_mesh_sets_its_size() {
        let s = sod(vec![
            node("root", None, [0.0; 3], NodeKind::Null),
            node("glowa_1", Some(0), [-100.0, 0.0, 0.0], NodeKind::Sprite),
            node("glowa_2", Some(0), [100.0, 0.0, 0.0], NodeKind::Sprite),
            node("core", Some(0), [0.0; 3], cube(1.0)),
        ]);
        // Box half extents (110, 20, 1); a corner of the cube is this far out in box units.
        let fit = ((1.0f32 / 110.0).powi(2) + (1.0f32 / 20.0).powi(2) + 1.0).sqrt();
        assert!(near(radius(&s, 1.0, PAD, &mut sprites), 110.0 * fit + PAD));
    }

    /// The root is the last node without a parent and its own transform is left out; nodes of an
    /// earlier root add nothing.
    #[test]
    fn only_the_last_roots_subtree_counts_and_its_own_transform_is_left_out() {
        let s = sod(vec![
            node("first", None, [0.0; 3], mesh(&[[-1000.0, 0.0, 0.0], [1000.0, 0.0, 0.0]])),
            node("last", None, [5000.0, 0.0, 0.0], mesh(&[[-10.0, 0.0, 0.0], [10.0, 0.0, 0.0]])),
            node("child", Some(1), [0.0, 0.0, 30.0], mesh(&[[0.0, 4.0, 0.0]])),
        ]);
        // Points (-10, 0, 0), (10, 0, 0) (root, no transform) and (0, 4, 30): box centre (0, 2, 15),
        // half extents 10, 2 and 15; the first two points are sqrt 3 out in box units.
        assert!(near(radius(&s, 1.0, 0.0, &mut sprites), 15.0 * 3.0f32.sqrt()));
    }

    /// A box flat on any axis gets no mesh fit and no pad: the square root of three times its
    /// largest half extent, as a sprite-only model.
    #[test]
    fn a_flat_box_skips_the_fit_and_the_pad() {
        let root3 = 3.0f32.sqrt();
        // A plane mesh, flat in z: half extents 10 and 15.
        let plane = sod(vec![node("root", None, [0.0; 3], mesh(&[[-10.0, -15.0, 0.0], [10.0, -15.0, 0.0], [10.0, 15.0, 0.0], [-10.0, 15.0, 0.0]]))]);
        assert!(near(radius(&plane, 1.0, PAD, &mut sprites), root3 * 15.0));
        assert!(near(radius(&plane, 2.0, 7.0, &mut sprites), root3 * 30.0));
        // Billboards and a mesh all in one plane: flat in z.
        let mixed = sod(vec![
            node("root", None, [0.0; 3], NodeKind::Null),
            node("glowa_1", Some(0), [-100.0, 0.0, 0.0], NodeKind::Sprite),
            node("core", Some(0), [0.0; 3], mesh(&[[-1.0, -1.0, 0.0], [1.0, 1.0, 0.0]])),
        ]);
        // x -110..1, y -20..20.
        assert!(near(radius(&mixed, 1.0, PAD, &mut sprites), root3 * 55.5));
    }

    fn def(model: &str, scale: f32) -> UnitDef {
        let mut d = UnitDef::new("lt_nebula", "nebula_obj");
        d.model = model.into();
        d.scale = Fixed::from_f64(f64::from(scale));
        d
    }

    #[test]
    fn simulated_shield_uses_the_scaled_asymmetric_box_and_padded_axes() {
        let mut d = def("test_ship", 2.0);
        d.stats.shield_pad = Some(Fixed::from_int(7));
        let mut read = |_: &str| ModelSod::Sod(Box::new(sod(vec![
            node("root", None, [999.0; 3], NodeKind::Null),
            node("hull", Some(0), [0.0; 3], cube(5.0)),
            node("glowa_1", Some(0), [20.0, 0.0, 5.0], NodeKind::Sprite),
        ])));
        let (radius, shape) = of_def(&d, &mut read, &mut sprites);
        let shape = shape.unwrap();
        // Mesh spans -10..10. The billboard extends the box to x=50 and y=+-20.
        assert_eq!(shape.centre.to_f32(), [20.0, 0.0, 0.0]);
        let [x, y, z] = shape.axes.to_f32();
        assert!(near(x, 30.0 * 1.5 + 7.0));
        assert!(near(y, x * 2.0 / 3.0) && near(z, x / 3.0));
        assert_eq!(radius, shape.axes.x);
    }

    /// A missing model reads the fallback model at the same scale (a small cube: a footprint well
    /// under a texel on any but the smallest map); a model with no points, or no fallback either,
    /// gives zero; a render-only model takes the collision radius (STA64's own). `shieldPad` comes
    /// from the definition, half a unit without the key.
    #[test]
    fn a_missing_model_falls_back_to_the_default_model_and_nothing_else() {
        let mut with_default = |key: &str| match key {
            "lt_model" => ModelSod::Sod(Box::new(sod(vec![node("root", None, [0.0; 3], NodeKind::Null)]))),
            FALLBACK_MODEL => ModelSod::Sod(Box::new(sod(vec![node("root", None, [0.0; 3], cube(1.0))]))),
            "lt_render" => ModelSod::RenderOnly,
            _ => ModelSod::Missing,
        };
        let cube_r = 3.0f32.sqrt();
        let got = |d: &UnitDef, read: &mut dyn FnMut(&str) -> ModelSod| of_def(d, read, &mut sprites).0.to_f32();
        let fallback = got(&def("lt_gone", 4.0), &mut with_default);
        assert!(near(fallback, 4.0 * cube_r + PAD));
        // The footprint's side in texels is the radius times 128 over the map's extent.
        assert_eq!((fallback * 128.0 / 6400.0) as i32, 0, "the fallback model draws nothing on a large map");
        let mut padded = def("lt_gone", 4.0);
        padded.stats.shield_pad = Some(Fixed::from_int(3));
        assert!(near(got(&padded, &mut with_default), 4.0 * cube_r + 3.0));
        assert_eq!(got(&def("lt_model", 1.0), &mut with_default), 0.0, "a model without points: nothing");
        let mut render = def("lt_render", 1.0);
        render.radius = Fixed::from_int(77);
        assert_eq!(got(&render, &mut with_default), 77.0);
        let mut nothing = |_: &str| ModelSod::Missing;
        assert_eq!(got(&def("lt_gone", 1.0), &mut nothing), 0.0);
    }

    /// Install-gated (any install kind, `sta_testkit::Kind::Any`; skipped without one):
    /// every definition with a map sprite gets the rule's radius, recomputed here from its model
    /// as the install gives it: a sprite-only model is the square root of three times its points'
    /// largest half extent, and so is a box flat on any axis; otherwise, with a mesh, the largest
    /// half extent times how far out the farthest mesh vertex lies in box units, plus the pad.
    #[test]
    fn install_map_sprite_models_follow_the_shield_rule() {
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
        let vfs = found.mount().expect("the install mounts");
        let (index, _) = crate::OdfIndex::build(&vfs);
        let (db, _) = crate::ContentDb::load(&vfs, &index).unwrap();
        let mut table = None;
        let mut tables = Loaded { vfs: &vfs, table: &mut table };
        let mut checked = 0;
        for u in db.units().filter(|u| wanted(u)) {
            let key = u.model.trim().to_ascii_lowercase();
            let ModelSod::Sod(sod) = crate::launch::read_sod(&vfs, key.trim_end_matches(".sod")) else { continue };
            let scale = if u.scale.to_f32() > 0.0 { u.scale.to_f32() } else { 1.0 };
            let pad = u.stats.shield_pad.map_or(PAD, Fixed::to_f32);
            let (all, mesh) = points(&sod, scale, &mut tables);
            let got = u.sphere_radius.to_f32();
            let tol = 1e-3 * got.max(1.0) + 0.01;
            if all.is_empty() {
                assert_eq!(got, 0.0, "{}: no points", u.odf);
                continue;
            }
            let lo: [f32; 3] = core::array::from_fn(|k| all.iter().map(|p| p[k]).fold(f32::INFINITY, f32::min));
            let hi: [f32; 3] = core::array::from_fn(|k| all.iter().map(|p| p[k]).fold(f32::NEG_INFINITY, f32::max));
            let c: [f32; 3] = core::array::from_fn(|k| (lo[k] + hi[k]) / 2.0);
            let half: [f32; 3] = core::array::from_fn(|k| (hi[k] - lo[k]) / 2.0);
            let largest = half.into_iter().fold(0.0, f32::max);
            // How far out the farthest mesh vertex is in box units; a flat box: no fit, no pad.
            let flat = (0..3).any(|k| hi[k] <= lo[k]);
            let fit = if flat { 0.0 } else { mesh.iter().map(|v| (0..3).map(|k| ((v[k] - c[k]) / half[k]).powi(2)).sum::<f32>()).fold(0.0, f32::max) };
            let want = if fit > 0.0 { fit.sqrt() * largest + pad } else { 3.0f32.sqrt() * largest };
            assert!((got - want).abs() <= tol, "{}: {got}, its points give {want}", u.odf);
            if db.profile().is_armada2() && !flat && want > 0.0 {
                let shape = u.shield_geometry.expect("a volumetric model supplies its shield");
                let axes = shape.axes.to_f32();
                for k in 0..3 {
                    assert!((shape.centre.to_f32()[k] - c[k]).abs() <= tol, "{}: centre {k}", u.odf);
                    assert!((axes[k] - want * half[k] / largest).abs() <= tol, "{}: axis {k}", u.odf);
                }
            }
            checked += 1;
        }
        eprintln!("{} + {}: {checked} map-sprite models checked", found.root_string(), found.mod_string());
    }
}
