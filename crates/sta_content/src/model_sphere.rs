//! The original engine's bounding sphere of a model (#1156): what the minimap sizes nebula and
//! planet footprints by. Separate from [`UnitDef::radius`], the collision radius, which keeps its
//! own rule.
//!
//! Rule (read from the executable, static; Armada II, Fleet Operations 3.x and 4 and Roots alike,
//! the engine routines are unchanged in all of them):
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
//!   (particle emitters are not read for this rule: no model a footprint uses has one).
//! - The sphere's centre is the centre of the points' bounding box; its radius is the largest 3D
//!   distance of a point from that centre (zero with no points).
//! - A model that cannot be found is replaced by the engine's fallback model of that name,
//!   [`FALLBACK_MODEL`], at the same scale. If neither loads, the radius stays zero.

use a2fmt::math::Matrix34;
use a2fmt::sod::{NodeKind, Sod};
use sta_core::Fixed;

use crate::UnitDef;
use crate::launch::ModelSod;

/// The model the engine loads in place of one it cannot find (read from the executable, static).
pub const FALLBACK_MODEL: &str = "default";

/// A `@sprite_node` entry's size and whether it is a billboard.
pub type SpriteNodeSize = ([f32; 2], bool);

/// The bounding sphere radius of `sod` at `scale`, as the engine computes it (module docs).
/// `sprite_node` gives the size of a `@sprite_node` entry by id.
pub fn radius(sod: &Sod, scale: f32, sprite_node: &mut dyn FnMut(&str) -> Option<SpriteNodeSize>) -> f32 {
    let Some(root) = (0..sod.nodes.len()).rev().find(|&i| sod.nodes[i].parent.is_none()) else { return 0.0 };
    let mut points: Vec<[f32; 3]> = Vec::new();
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
            NodeKind::Mesh(mesh) => points.extend(mesh.positions.iter().map(|p| world.transform_point([p[0] * scale, p[1] * scale, p[2] * scale]))),
            NodeKind::Sprite => {
                if let Some(([w, h], billboard)) = sprite_node(node.sprite_node_id()) {
                    if billboard {
                        let [x, y, z] = world.translation();
                        points.extend([[x - w, y - h, z], [x + w, y - h, z], [x + w, y + h, z], [x - w, y + h, z]]);
                    } else {
                        let (hw, hh) = (w / 2.0, h / 2.0);
                        points.extend([[hw, -hh, 0.0], [hw, hh, 0.0], [-hw, hh, 0.0], [-hw, -hh, 0.0]].map(|p| world.transform_point(p)));
                    }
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
    sphere(&points)
}

/// The radius of the sphere about the centre of the points' bounding box that holds them all.
fn sphere(points: &[[f32; 3]]) -> f32 {
    let Some(first) = points.first() else { return 0.0 };
    let (mut lo, mut hi) = (*first, *first);
    for p in points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    points.iter().map(|p| ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2)).sqrt()).fold(0.0, f32::max)
}

/// The sphere radius of `def`'s model: its own model, else [`FALLBACK_MODEL`] at the same scale,
/// else zero. A model that exists only as a render replacement (glTF/GLB/M3D) with no readable
/// SOD has no counterpart in the original: STA64's own stand-in for it is the collision radius
/// ([`UnitDef::radius`], itself a fallback for such models).
pub(crate) fn of_def(def: &UnitDef, read: &mut dyn FnMut(&str) -> ModelSod, sprite_node: &mut dyn FnMut(&str) -> Option<SpriteNodeSize>) -> Fixed {
    let scale = def.scale.to_f32();
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let key = def.model.trim().to_ascii_lowercase();
    let key = key.trim_end_matches(".sod");
    let sod = match if key.is_empty() { ModelSod::Missing } else { read(key) } {
        ModelSod::Sod(s) => Some(s),
        ModelSod::RenderOnly => return def.radius,
        ModelSod::Missing => match read(FALLBACK_MODEL) {
            ModelSod::Sod(s) => Some(s),
            _ => None,
        },
    };
    let r = sod.map_or(0.0, |s| radius(&s, scale, sprite_node));
    Fixed::from_f64(if r.is_finite() { f64::from(r) } else { 0.0 })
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
        let mut sprite_node = |id: &str| {
            table.get_or_insert_with(|| sta_assets::load_sprite_table(vfs)).sprite_node(id).map(|s| (s.size, s.billboard))
        };
        u.sphere_radius = of_def(u, &mut |key| crate::launch::read_sod(vfs, key), &mut sprite_node);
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

    /// Mesh vertices and node translations scale; the sphere is 3D about the box centre, not about
    /// the origin.
    #[test]
    fn mesh_points_scale_and_the_sphere_is_centred_on_their_box() {
        let s = sod(vec![node("root", None, [0.0; 3], NodeKind::Null), node("hull", Some(0), [100.0, 0.0, 0.0], mesh(&[[-10.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 30.0, 0.0]]))]);
        // Points x 90..110, y 0..30: centre (100, 15, 0); the corners are 15 from it in y and 10 in x.
        let want = (10.0f32 * 10.0 + 15.0 * 15.0).sqrt();
        assert!(near(radius(&s, 1.0, &mut sprites), want));
        assert!(near(radius(&s, 2.0, &mut sprites), 2.0 * want));
    }

    /// Sprite-node sizes are not scaled; their positions are. A billboard is its size each way on
    /// x and y, an oriented quad half its size each way in its own plane.
    #[test]
    fn sprite_nodes_add_unscaled_corners_at_scaled_positions() {
        let billboard = sod(vec![node("root", None, [0.0; 3], NodeKind::Null), node("glowa_1", Some(0), [0.0, 0.0, 50.0], NodeKind::Sprite)]);
        // Corners (+-10, +-20) about the node: radius = |(10, 20)|, whatever the scale.
        let want = (10.0f32 * 10.0 + 20.0 * 20.0).sqrt();
        assert!(near(radius(&billboard, 1.0, &mut sprites), want));
        assert!(near(radius(&billboard, 3.0, &mut sprites), want));
        // Two billboards apart: the scale spreads their positions only.
        let two = sod(vec![
            node("root", None, [0.0; 3], NodeKind::Null),
            node("glowa_1", Some(0), [-100.0, 0.0, 0.0], NodeKind::Sprite),
            node("glowa_2", Some(0), [100.0, 0.0, 0.0], NodeKind::Sprite),
        ]);
        assert!(near(radius(&two, 2.0, &mut sprites), (210.0f32 * 210.0 + 20.0 * 20.0).sqrt()));
        // An oriented quad: corners (+-20, +-30) in its own plane.
        let flat = sod(vec![node("root", None, [0.0; 3], NodeKind::Null), node("flatb", Some(0), [0.0; 3], NodeKind::Sprite)]);
        assert!(near(radius(&flat, 5.0, &mut sprites), (20.0f32 * 20.0 + 30.0 * 30.0).sqrt()));
        // An entry the tables do not have adds nothing: no points, radius zero.
        let unknown = sod(vec![node("root", None, [0.0; 3], NodeKind::Null), node("nothere_1", Some(0), [0.0; 3], NodeKind::Sprite)]);
        assert_eq!(radius(&unknown, 1.0, &mut sprites), 0.0);
    }

    /// The root is the last node without a parent and its own transform is left out; nodes of an
    /// earlier root add nothing.
    #[test]
    fn only_the_last_roots_subtree_counts_and_its_own_transform_is_left_out() {
        let s = sod(vec![
            node("first", None, [0.0; 3], mesh(&[[-1000.0, 0.0, 0.0], [1000.0, 0.0, 0.0]])),
            node("last", None, [5000.0, 0.0, 0.0], mesh(&[[-10.0, 0.0, 0.0], [10.0, 0.0, 0.0]])),
            node("child", Some(1), [0.0, 0.0, 30.0], mesh(&[[0.0, 0.0, 0.0]])),
        ]);
        // Points (-10, 0, 0), (10, 0, 0) (root, no transform) and (0, 0, 30): box centre (0, 0, 15).
        assert!(near(radius(&s, 1.0, &mut sprites), (10.0f32 * 10.0 + 15.0 * 15.0).sqrt()));
    }

    fn def(model: &str, scale: f32) -> UnitDef {
        let mut d = UnitDef::new("lt_nebula", "nebula_obj");
        d.model = model.into();
        d.scale = Fixed::from_f64(f64::from(scale));
        d
    }

    /// A missing model reads the fallback model at the same scale; a model with no points, or no
    /// fallback either, gives zero; a render-only model takes the collision radius (STA64's own).
    #[test]
    fn a_missing_model_falls_back_to_the_default_model_and_nothing_else() {
        let cube = || sod(vec![node("root", None, [0.0; 3], mesh(&[[-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]]))]);
        let mut with_default = |key: &str| match key {
            "lt_model" => ModelSod::Sod(Box::new(sod(vec![node("root", None, [0.0; 3], NodeKind::Null)]))),
            FALLBACK_MODEL => ModelSod::Sod(Box::new(cube())),
            "lt_render" => ModelSod::RenderOnly,
            _ => ModelSod::Missing,
        };
        let cube_r = 3.0f32.sqrt();
        let got = |d: &UnitDef, read: &mut dyn FnMut(&str) -> ModelSod| of_def(d, read, &mut sprites).to_f32();
        assert!(near(got(&def("lt_gone", 4.0), &mut with_default), 4.0 * cube_r));
        assert_eq!(got(&def("lt_model", 1.0), &mut with_default), 0.0, "a model without points: nothing");
        let mut render = def("lt_render", 1.0);
        render.radius = Fixed::from_int(77);
        assert_eq!(got(&render, &mut with_default), 77.0);
        let mut nothing = |_: &str| ModelSod::Missing;
        assert_eq!(got(&def("lt_gone", 1.0), &mut nothing), 0.0);
    }
}
