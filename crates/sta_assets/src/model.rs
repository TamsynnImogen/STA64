//! An engine-independent model that every model format loads into.
//!
//! SOD and M3D are read straight into this type; neither is converted to the
//! other. Transforms and positions stay in the files' Direct3D left-handed
//! convention (row vectors, `Matrix34`); the renderer converts once. Triangle
//! corners are stored in SOD winding order, so one builder handles every format.

use a2fmt::Matrix34;
use a2fmt::sod::{ChannelKeys, NodeKind as SodKind, Sod};

pub mod pbr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFormat {
    Sod,
    M3d,
    Gltf,
}

#[derive(Debug, Clone)]
pub struct Model {
    pub format: SourceFormat,
    pub version: f32,
    pub materials: Vec<LightingMaterial>,
    pub nodes: Vec<Node>,
    pub channels: Vec<Channel>,
    /// Texture flipbooks: (mesh node name, `@animation` id, time offset).
    pub flipbooks: Vec<(String, String, f32)>,
    /// Notes from loading (things kept as plain transforms, skipped channels...).
    pub warnings: Vec<String>,
    /// Native PBR materials/images/attributes. Absent for unchanged legacy data.
    pub pbr: Option<pbr::PbrModel>,
}

#[derive(Debug, Clone)]
pub struct LightingMaterial {
    pub name: String,
    /// SOD only (M3D carries none: zero).
    pub ambient: [f32; 3],
    pub diffuse: [f32; 3],
    pub specular: [f32; 3],
    pub power: f32,
    /// SOD lighting-model byte (0, 1, 2); M3D: 2.
    pub model: u8,
    pub self_illuminating: bool,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// Local transform in the parent's space.
    pub transform: Matrix34,
    pub kind: NodeKind,
}

#[derive(Debug, Clone)]
pub enum NodeKind {
    Null,
    /// An authored Legacy LOD control. M1 displays its finest geometry branch;
    /// camera-distance switching is a separate renderer policy.
    Lod,
    /// Parsed legacy light data. The subtype remains source-specific; keeping
    /// these values does not imply the renderer reproduces its light shader.
    Light(a2fmt::sod::Light),
    Mesh(Mesh),
    /// The node name up to its first underscore is a `@sprite_node` id.
    Sprite,
    /// An `@emitter` id.
    Emitter(String),
}

#[derive(Debug, Clone)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub groups: Vec<Group>,
    pub two_sided: bool,
    /// The SOD mesh flags (version 1.93; 0 before and for other formats). Bit value 4 makes the
    /// mesh's whole texture glow where its alpha says so, see [`Mesh::GLOWS`].
    pub flags: u32,
}

impl Mesh {
    /// Mesh flag bit value 4: the diffuse texture's alpha marks lit-from-within texels on every group.
    pub const GLOWS: u32 = 4;
    /// Mesh flag bit value 2: the mesh is drawn through the engine's bump path.
    pub const BUMP: u32 = 2;
}

/// Texture maps a face group uses, by texture name (no extension).
#[derive(Debug, Clone, Default)]
pub struct Maps {
    pub diffuse: Option<String>,
    /// The picture an assimilated craft shows in place of `diffuse`, where the file names one (SOD 1.92 and later).
    pub alternate: Option<String>,
    /// Height map (SOD bump path): converted to a normal map.
    pub height: Option<String>,
    /// M3D bump map: a normal map or a height map, decided from its pixels.
    pub bump: Option<String>,
    pub specular: Option<String>,
    pub glow: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Group {
    /// Lighting material name (`team*` takes the team colour).
    pub material: String,
    /// Blend mode: `default`, `opaque`, `additive`, `alpha`, `alphathreshold`, ...
    pub blend: String,
    pub maps: Maps,
    /// Corners as (position index, uv index), SOD winding.
    pub faces: Vec<[(u32, u32); 3]>,
}

#[derive(Debug, Clone)]
pub struct Channel {
    pub node: String,
    pub period: f32,
    pub keys: Keys,
}

#[derive(Debug, Clone)]
pub enum Keys {
    Matrix(Vec<Matrix34>),
    Scale(Vec<f32>),
}

impl Node {
    pub fn is_geometry(&self) -> bool {
        matches!(self.kind, NodeKind::Lod) || self.name.to_ascii_lowercase().starts_with("geometry")
    }
    pub fn is_lod(&self) -> bool {
        self.name.to_ascii_lowercase().starts_with("lod")
    }
    /// The `@sprite_node` id a sprite node draws: its name up to the first
    /// underscore, leading underscores skipped (the engine's `strtok`).
    pub fn sprite_node_id(&self) -> &str {
        let n = self.name.trim_start_matches('_');
        n.split('_').next().unwrap_or(n)
    }
    pub fn mesh(&self) -> Option<&Mesh> {
        match &self.kind {
            NodeKind::Mesh(m) => Some(m),
            _ => None,
        }
    }
}

/// The blend of a table entry that blends by the picture's alpha and also drops the texels under half alpha. No name
/// of the original: its `+` keeps it apart from any name a file can carry for the engine's own table.
pub const BLEND_TESTED: &str = "alpha+test";

/// The blend name for a pre-1.7 texture-material entry. The first two mode bytes are the
/// source and destination blend factors (1 zero, 2 one, 5 source alpha, 6 inverse source
/// alpha); the engine also alpha-tests at one half unless both are "one" (read from the executables,
/// static; additive layering measured on the original). Stock files use (one, one),
/// (one, zero) and (source alpha, inverse source alpha); any other pair takes the nearest.
fn table_blend(entry: &a2fmt::sod::TextureMaterialDef) -> &'static str {
    match (entry.modes[0], entry.modes[1]) {
        (_, 1) => "alphathreshold",
        (_, 2) => "additive",
        _ => BLEND_TESTED,
    }
}

impl Model {
    pub fn roots(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.nodes.len()).filter(|&i| self.nodes[i].parent.is_none())
    }

    pub fn lighting_material(&self, name: &str) -> Option<&LightingMaterial> {
        self.materials.iter().find(|m| m.name.eq_ignore_ascii_case(name))
    }

    /// The SOD mesh's diffuse alpha is a lightmap on every group: the mesh flag [`Mesh::GLOWS`] is set, or
    /// any of its groups uses a self-illuminating lighting material (the engine ors that into the flag when
    /// it reads the mesh). Read from the Armada II 1.1 executable, static; Fleet Operations and Roots keep
    /// the test. Armada I reads no such flag (its SODs are version 1.8 or older), so it never glows.
    pub fn mesh_glows(&self, mesh: &Mesh) -> bool {
        self.format == SourceFormat::Sod
            && (mesh.flags & Mesh::GLOWS != 0
                || mesh.groups.iter().any(|g| self.lighting_material(&g.material).is_some_and(|m| m.self_illuminating)))
    }

    /// The node's transform in model space.
    pub fn model_transform(&self, mut node: usize) -> Matrix34 {
        let mut m = self.nodes[node].transform;
        let mut guard = 0;
        while let Some(p) = self.nodes[node].parent {
            m = m.then(&self.nodes[p].transform);
            node = p;
            guard += 1;
            if guard > self.nodes.len() {
                break;
            }
        }
        m
    }

    fn face_count(&self, node: usize) -> usize {
        let own = self.nodes[node].mesh().map_or(0, |m| m.groups.iter().map(|g| g.faces.len()).sum());
        own + self.nodes[node].children.iter().map(|&c| self.face_count(c)).sum::<usize>()
    }

    /// The last node of that name in the file, wherever it hangs and whether or not it draws something: the one the
    /// original games find for the nodes a craft's state switches. They look each name up in the model's node list,
    /// newest first (`sensors` measured in Roots; the other names and games read from the executables, static).
    fn last_named(&self, name: &str) -> Option<usize> {
        self.nodes.iter().rposition(|n| n.name.eq_ignore_ascii_case(name))
    }

    /// The last node named after each system: `shields`, `engines`, `target` (weapons), `sensors` and `life`. The
    /// node itself is an ordinary part of the craft, drawn at all times if it is a mesh; only what hangs below it
    /// follows the system (measured in Roots for `engines` and `shields` under the root and under `damage`, and for
    /// `sensors`; the other systems and games read from the executables, static). Usually they sit in [`Self::damage_group`].
    pub fn system_nodes(&self) -> Vec<usize> {
        if self.format == SourceFormat::Gltf { return Vec::new(); }
        ["shields", "engines", "target", "sensors", "life"].iter().filter_map(|want| self.last_named(want)).collect()
    }

    /// The parts a craft's state switches, all hidden with everything below them on a healthy craft: the children of
    /// each of the [`Self::system_nodes`] and of [`Self::crew_node`].
    pub fn state_parts(&self) -> Vec<usize> {
        self.system_nodes().into_iter().chain(self.crew_node()).flat_map(|n| self.nodes[n].children.iter().copied()).collect()
    }

    /// The `crew` node: the parts under it show one by one as the craft loses crew. The node itself is drawn at all
    /// times, except in Armada I, which counts it as the first part.
    pub fn crew_node(&self) -> Option<usize> {
        if self.format == SourceFormat::Gltf { return None; }
        self.last_named("crew")
    }

    /// Every node under [`Self::crew_node`], in the order the Armada II family shows them: of nodes side by side the
    /// last in the file first, then what hangs below them. So a flat list counts from its end and a chain from its
    /// top (both measured in Fleet Operations 4; lists that also have something below their parts follow from how
    /// the engine links and walks its nodes, read from the Armada II executable, static).
    pub fn crew_parts(&self) -> Vec<usize> {
        let mut out = Vec::new();
        // Lists still to walk, the next one last. Each node of a malformed file is visited once.
        let mut lists: Vec<&[usize]> = self.crew_node().map(|n| self.nodes[n].children.as_slice()).into_iter().collect();
        while let Some(list) = lists.pop() {
            if out.len() + list.len() > self.nodes.len() { break; }
            out.extend(list.iter().rev());
            lists.extend(list.iter().rev().map(|&n| self.nodes[n].children.as_slice()).filter(|below| !below.is_empty()));
        }
        out
    }

    /// Every node under [`Self::crew_node`] with how deep below it the node hangs, from 1.
    pub fn crew_depths(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut row: Vec<usize> = self.crew_node().into_iter().collect();
        for depth in 1..self.nodes.len() {
            row = row.iter().flat_map(|&n| self.nodes[n].children.iter().copied()).collect();
            if row.is_empty() { break; }
            out.extend(row.iter().map(|&n| (n, depth)));
        }
        out
    }

    /// The node of the craft's running lights, hidden with all below it on a derelict: `lights`, or `light` in a file
    /// without one. Not among the [`Self::state_parts`]: a healthy craft shows it, as do its pictures and its build-up.
    pub fn lights_node(&self) -> Option<usize> {
        if self.format == SourceFormat::Gltf { return None; }
        ["lights", "light"].iter().find_map(|want| self.last_named(want))
    }

    /// The `damage` node. What hangs directly under it is always drawn on a craft, whatever its
    /// hull and systems (measured in Armada II, Fleet Operations 4 and Roots); only the
    /// [`Self::state_parts`] and the `borg` node inside it have a switch of their own.
    pub fn damage_group(&self) -> Option<usize> {
        if self.format == SourceFormat::Gltf { return None; }
        self.last_named("damage")
    }

    /// Whether `node` hangs, at any depth, under a `hardpoints` node: those nodes only give positions,
    /// nothing under them is drawn (meshes measured in Armada II, Fleet Operations 4 and Roots;
    /// sprites and emitters read from the executables, static).
    pub fn under_hardpoints(&self, node: usize) -> bool {
        if self.format == SourceFormat::Gltf { return false; }
        let mut up = self.nodes[node].parent;
        for _ in 0..self.nodes.len() {
            let Some(p) = up else { return false };
            if self.nodes[p].name.eq_ignore_ascii_case("hardpoints") {
                return true;
            }
            up = self.nodes[p].parent;
        }
        false
    }

    /// The `borg` node: shown only while the craft is assimilated.
    pub fn borg_node(&self) -> Option<usize> {
        if self.format == SourceFormat::Gltf { return None; }
        self.last_named("borg")
    }

    /// Nodes to hide so only the most detailed level of each LOD switch shows:
    /// every `lod*` child of a `geometry*` node except the one with most faces.
    pub fn coarse_lods(&self) -> Vec<usize> {
        if self.format == SourceFormat::Gltf { return Vec::new(); }
        let mut out = Vec::new();
        for n in self.nodes.iter().filter(|n| n.is_geometry()) {
            let mut levels: Vec<usize> = n.children.iter().copied().filter(|&c| self.nodes[c].is_lod()).collect();
            levels.sort_by_key(|&c| self.face_count(c));
            levels.pop();
            out.extend(levels);
        }
        out
    }

    pub fn from_sod(sod: &Sod) -> Model {
        let nodes = sod
            .nodes
            .iter()
            .map(|n| Node {
                name: n.name.clone(),
                parent: n.parent,
                children: n.children.clone(),
                transform: n.transform,
                kind: match &n.kind {
                    SodKind::Mesh(m) => {
                        // Before 1.7 the mesh names an entry of the file's material table and shows the picture of
                        // that name (`a2fmt` hands it out as the mesh's texture). An entry that names no picture
                        // makes no material in the engine: the mesh is then solid, whatever the entry's factors
                        // (measured on Armada I, Armada II and Roots; Armada I shows no picture there, an accepted
                        // difference).
                        let entry = sod.texture_materials.iter().find(|t| t.ident.eq_ignore_ascii_case(&m.texture_material));
                        let diffuse = m.diffuse_texture().map(str::to_owned).or_else(|| entry.map(|t| t.texture.clone()));
                        let maps = Maps {
                            diffuse,
                            alternate: Some(m.texture2.clone()).filter(|name| !name.is_empty()),
                            height: m.height_map().map(str::to_owned),
                            ..Default::default()
                        };
                        // Before 1.7 the name is an ident of the file's texture-material
                        // table, whose blend factors say what the mesh draws as.
                        let blend = entry
                            .filter(|t| !t.texture.is_empty())
                            .map_or_else(|| m.texture_material.to_ascii_lowercase(), |t| table_blend(t).to_owned());
                        NodeKind::Mesh(Mesh {
                            positions: m.positions.clone(),
                            uvs: m.uvs.clone(),
                            groups: m
                                .groups
                                .iter()
                                .map(|g| Group {
                                    material: g.material.clone(),
                                    blend: blend.clone(),
                                    maps: maps.clone(),
                                    faces: g
                                        .faces
                                        .iter()
                                        .map(|f| f.map(|c| (c.position as u32, c.uv as u32)))
                                        .collect(),
                                })
                                .collect(),
                            two_sided: m.cull == 0,
                            flags: m.flags,
                        })
                    }
                    SodKind::Sprite => NodeKind::Sprite,
                    SodKind::Emitter { emitter } => NodeKind::Emitter(emitter.clone()),
                    SodKind::Light(light) => NodeKind::Light(light.clone()),
                    _ => NodeKind::Null,
                },
            })
            .collect();
        Model {
            format: SourceFormat::Sod,
            version: sod.version,
            materials: sod
                .lighting_materials
                .iter()
                .map(|m| LightingMaterial {
                    name: m.name.clone(),
                    ambient: m.ambient,
                    diffuse: m.diffuse,
                    specular: m.specular,
                    power: m.power,
                    model: m.model,
                    self_illuminating: m.self_illuminating,
                })
                .collect(),
            nodes,
            channels: sod
                .channels
                .iter()
                .map(|c| Channel {
                    node: c.node.clone(),
                    period: c.period,
                    keys: match &c.keys {
                        ChannelKeys::Matrix(k) => Keys::Matrix(k.clone()),
                        ChannelKeys::Scale(k) => Keys::Scale(k.clone()),
                    },
                })
                .collect(),
            flipbooks: sod
                .anim_refs
                .iter()
                // The type byte is read and never looked at (every game: read from the executables, static).
                .map(|r| (r.node.clone(), r.animation.clone(), r.offset))
                .collect(),
            warnings: Vec::new(),
            pbr: None,
        }
    }

    /// Model-space bounds of all meshes, or `None` if there are none.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut min = [f32::MAX; 3];
        let mut max = [f32::MIN; 3];
        let mut any = false;
        for (i, n) in self.nodes.iter().enumerate() {
            if let Some(m) = n.mesh() {
                let w = self.model_transform(i);
                for p in &m.positions {
                    let q = w.transform_point(*p);
                    for a in 0..3 {
                        min[a] = min[a].min(q[a]);
                        max[a] = max[a].max(q[a]);
                    }
                    any = true;
                }
            }
        }
        any.then_some((min, max))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A version 1.6 file: one texture-material table entry per `modes`, and one one-triangle mesh naming each.
    fn old_sod(modes: &[[u8; 3]]) -> Vec<u8> {
        old_sod_with(modes, true)
    }

    /// `pictures`: each entry names its picture in the second string; otherwise that string is empty.
    fn old_sod_with(modes: &[[u8; 3]], pictures: bool) -> Vec<u8> {
        fn name(out: &mut Vec<u8>, t: &str) {
            out.extend_from_slice(&(t.len() as u16).to_le_bytes());
            out.extend_from_slice(t.as_bytes());
        }
        let mut d = b"Storm3D_SW".to_vec();
        let (f, h) = (|d: &mut Vec<u8>, v: f32| d.extend_from_slice(&v.to_le_bytes()), |d: &mut Vec<u8>, v: u16| d.extend_from_slice(&v.to_le_bytes()));
        f(&mut d, 1.6);
        h(&mut d, modes.len() as u16);
        for (i, m) in modes.iter().enumerate() {
            name(&mut d, &format!("mat{i}"));
            name(&mut d, &if pictures { format!("mat{i}") } else { String::new() }); // its texture, named as itself
            d.extend_from_slice(&0u32.to_le_bytes());
            d.extend_from_slice(m);
        }
        h(&mut d, 0); // lighting materials
        h(&mut d, modes.len() as u16);
        for i in 0..modes.len() {
            h(&mut d, 1); // a mesh
            name(&mut d, &format!("part{i}"));
            name(&mut d, "");
            Matrix34::IDENTITY.m.iter().for_each(|&v| f(&mut d, v));
            name(&mut d, &format!("MAT{i}"));
            for count in [3, 1, 1] {
                h(&mut d, count); // positions, UVs, groups
            }
            [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0].iter().for_each(|&v| f(&mut d, v));
            h(&mut d, 1);
            name(&mut d, "light");
            for p in 0..3 {
                h(&mut d, p);
                h(&mut d, 0);
            }
            d.push(1);
            h(&mut d, 0);
        }
        h(&mut d, 0); // channels
        h(&mut d, 0); // anim refs
        d
    }

    #[test]
    fn a_table_entry_draws_by_its_blend_factors() {
        let sod = Sod::parse(&old_sod(&[[2, 2, 2], [2, 1, 2], [5, 6, 2]])).unwrap();
        let model = Model::from_sod(&sod);
        let drawn: Vec<&str> = model.nodes.iter().filter_map(|n| n.mesh()).map(|m| m.groups[0].blend.as_str()).collect();
        assert_eq!(drawn, ["additive", "alphathreshold", BLEND_TESTED]);
    }

    /// An entry without a picture makes no material: the mesh is solid with the picture of its material's name,
    /// whatever the entry's factors.
    #[test]
    fn a_table_entry_without_a_picture_is_solid_with_the_picture_of_its_name() {
        let sod = Sod::parse(&old_sod_with(&[[2, 2, 2], [2, 1, 2], [5, 6, 2]], false)).unwrap();
        let model = Model::from_sod(&sod);
        let drawn: Vec<(&str, Option<&str>)> =
            model.nodes.iter().filter_map(|n| n.mesh()).map(|m| (m.groups[0].blend.as_str(), m.groups[0].maps.diffuse.as_deref())).collect();
        assert_eq!(drawn, [("mat0", Some("MAT0")), ("mat1", Some("MAT1")), ("mat2", Some("MAT2"))]);
    }

    /// A reference puts its texture animation on its mesh whatever its type byte says.
    #[test]
    fn a_reference_of_any_type_is_kept() {
        let mut d = old_sod(&[[2, 2, 2]]);
        d.truncate(d.len() - 2);
        d.extend_from_slice(&1u16.to_le_bytes());
        d.push(7);
        for name in ["part0", "fx_flow"] {
            d.extend_from_slice(&(name.len() as u16).to_le_bytes());
            d.extend_from_slice(name.as_bytes());
        }
        let model = Model::from_sod(&Sod::parse(&d).unwrap());
        assert_eq!(model.flipbooks, [("part0".to_owned(), "fx_flow".to_owned(), 0.0)]);
    }

    /// The order the parts of `crew` appear in: side by side from the last in the file, a chain from its top, and
    /// what hangs below parts side by side after all of them, that of the first in the file first.
    #[test]
    fn crew_parts_count_from_the_last_of_a_list_and_down_a_chain() {
        let model = |nodes: &[(&str, Option<usize>)]| {
            let mut out: Vec<Node> = nodes
                .iter()
                .map(|&(name, parent)| Node { name: name.into(), parent, children: vec![], transform: Matrix34::IDENTITY, kind: NodeKind::Null })
                .collect();
            for (i, &(_, parent)) in nodes.iter().enumerate() {
                if let Some(p) = parent {
                    out[p].children.push(i);
                }
            }
            Model { format: SourceFormat::Sod, version: 1.93, materials: vec![], nodes: out, channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None }
        };
        let names = |m: &Model, parts: Vec<usize>| parts.into_iter().map(|n| m.nodes[n].name.clone()).collect::<Vec<_>>().join(" ");
        let flat = model(&[("Crew", None), ("a", Some(0)), ("b", Some(0)), ("c", Some(0))]);
        assert_eq!(names(&flat, flat.crew_parts()), "c b a");
        assert_eq!(flat.crew_depths(), [(1, 1), (2, 1), (3, 1)]);
        let chain = model(&[("crew", None), ("a", Some(0)), ("b", Some(1)), ("c", Some(2))]);
        assert_eq!(names(&chain, chain.crew_parts()), "a b c");
        assert_eq!(chain.crew_depths(), [(1, 1), (2, 2), (3, 3)]);
        let mixed = model(&[("crew", None), ("a", Some(0)), ("a1", Some(1)), ("a2", Some(1)), ("a11", Some(2)), ("b", Some(0)), ("b1", Some(5)), ("other", None)]);
        assert_eq!(names(&mixed, mixed.crew_parts()), "b a a2 a1 a11 b1");
        assert!(model(&[("root", None)]).crew_parts().is_empty());
        let gltf = Model { format: SourceFormat::Gltf, ..flat };
        assert_eq!((gltf.crew_node(), gltf.lights_node()), (None, None));
    }

    /// Of two nodes with one name, the later in the file is the one a craft's state switches. Invented model.
    #[test]
    fn the_last_node_of_a_name_is_the_state_node() {
        let names = ["Lights", "damage", "borg", "crew", "shields", "engines", "target", "sensors", "life", "other",
            "lights", "Damage", "Borg", "CREW", "Shields", "Engines", "Target", "Sensors", "Life", "light"];
        let nodes = names.iter().map(|&name| Node { name: name.into(), parent: None, children: vec![], transform: Matrix34::IDENTITY, kind: NodeKind::Null }).collect();
        let model = Model { format: SourceFormat::Sod, version: 1.93, materials: vec![], nodes, channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None };
        assert_eq!(model.lights_node(), Some(10), "`lights` before `light`, the last of it");
        assert_eq!(model.damage_group(), Some(11));
        assert_eq!(model.borg_node(), Some(12));
        assert_eq!(model.crew_node(), Some(13));
        assert_eq!(model.system_nodes(), [14, 15, 16, 17, 18]);
        assert!(model.state_parts().is_empty(), "nothing hangs below them");
    }

    /// What follows a craft's state hangs below a system node or `crew`; the node itself does not. Invented model.
    #[test]
    fn the_state_parts_are_the_children_of_the_switched_nodes() {
        let tree = [("root", None), ("engines", Some(0)), ("flame", Some(1)), ("spark", Some(2)), ("damage", Some(0)), ("life", Some(4)), ("crew", Some(4)), ("fire", Some(6)), ("vent", Some(5)), ("lights", Some(0)), ("lamp", Some(9))];
        let mut nodes: Vec<Node> = tree.iter().map(|&(name, parent)| Node { name: name.into(), parent, children: vec![], transform: Matrix34::IDENTITY, kind: NodeKind::Null }).collect();
        for (i, &(_, parent)) in tree.iter().enumerate() {
            if let Some(p) = parent { nodes[p].children.push(i); }
        }
        let sod = Model { format: SourceFormat::Sod, version: 1.93, materials: vec![], nodes, channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None };
        assert_eq!(sod.state_parts().into_iter().map(|n| sod.nodes[n].name.as_str()).collect::<Vec<_>>(), ["flame", "vent", "fire"]);
        let gltf = Model { format: SourceFormat::Gltf, ..sod };
        assert!(gltf.state_parts().is_empty());
    }

    fn glow_model(format: SourceFormat, flags: u32, lit: &[bool]) -> (Model, Mesh) {
        let mat = |i: usize, self_illuminating| LightingMaterial {
            name: format!("m{i}"), ambient: [0.0; 3], diffuse: [1.0; 3], specular: [0.0; 3], power: 1.0, model: 2, self_illuminating,
        };
        let group = |i: usize| Group { material: format!("M{i}"), blend: "opaque".into(), maps: Maps::default(), faces: vec![] };
        let mesh = Mesh { positions: vec![], uvs: vec![], groups: (0..lit.len()).map(group).collect(), two_sided: false, flags };
        let model = Model {
            format, version: 1.93, materials: lit.iter().enumerate().map(|(i, l)| mat(i, *l)).collect(),
            nodes: vec![], channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None,
        };
        (model, mesh)
    }

    #[test]
    fn a_sod_mesh_glows_by_its_flag_or_by_any_group() {
        let (m, mesh) = glow_model(SourceFormat::Sod, 4, &[false, false]);
        assert!(m.mesh_glows(&mesh), "the mesh flag alone");
        let (m, mesh) = glow_model(SourceFormat::Sod, 0, &[false, true]);
        assert!(m.mesh_glows(&mesh), "one self-illuminating group makes the whole mesh glow");
        let (m, mesh) = glow_model(SourceFormat::Sod, 0, &[false, false]);
        assert!(!m.mesh_glows(&mesh), "neither");
        let (m, mesh) = glow_model(SourceFormat::Sod, 2, &[false]);
        assert!(!m.mesh_glows(&mesh), "the bump flag is not the glow flag");
    }

    #[test]
    fn other_formats_do_not_use_the_sod_rule() {
        let (m, mesh) = glow_model(SourceFormat::M3d, 4, &[true]);
        assert!(!m.mesh_glows(&mesh));
    }

    #[test]
    fn the_mesh_flags_are_read_from_a_sod() {
        let sod = Sod::parse(&old_sod(&[[2, 2, 2]])).unwrap();
        let model = Model::from_sod(&sod);
        assert_eq!(model.nodes.iter().filter_map(|n| n.mesh()).next().unwrap().flags, 0, "version 1.6 has no mesh flags");
    }
}
