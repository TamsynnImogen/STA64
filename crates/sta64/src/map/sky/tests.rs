use super::*;
use sta_assets::a2fmt::Matrix34;
use sta_assets::model::{Group, Maps, Mesh, Node, NodeKind, SourceFormat};

mod gpu;

/// A model of one node per `(blend, quads)`, each quad four corners in order.
fn model(parts: &[(&str, Vec<[[f32; 3]; 4]>)]) -> Model {
    let nodes = parts
        .iter()
        .map(|(blend, quads)| Node {
            name: (*blend).to_owned(),
            parent: None,
            children: vec![],
            transform: Matrix34::IDENTITY,
            kind: NodeKind::Mesh(Mesh {
                positions: quads.concat(),
                uvs: vec![[0.0, 0.0]],
                groups: vec![Group {
                    material: "sky".into(),
                    blend: (*blend).to_owned(),
                    maps: Maps::default(),
                    faces: (0..quads.len() as u32).flat_map(|q| [[0, 1, 2], [0, 2, 3]].map(|f| f.map(|c| (q * 4 + c, 0)))).collect(),
                }],
                two_sided: true,
            }),
        })
        .collect();
    Model { format: SourceFormat::Sod, version: 1.6, materials: vec![], nodes, channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None }
}

/// The square of half width `h` at `z`.
fn square(h: f32, z: f32) -> [[f32; 3]; 4] {
    [[-h, -h, z], [h, -h, z], [h, h, z], [-h, h, z]]
}

/// The six faces of the cube of half width `h`.
fn cube(h: f32) -> Vec<[[f32; 3]; 4]> {
    let z = [square(h, -h), square(h, h)];
    let x = z.map(|q| q.map(|[a, b, c]| [c, a, b]));
    let y = z.map(|q| q.map(|[a, b, c]| [b, c, a]));
    [z, x, y].concat()
}

#[test]
fn the_whole_sky_lies_beyond_the_starfield() {
    // A cube's face centres are nearer than any of its vertices.
    let m = model(&[("alphathreshold", cube(400.0)), ("additive", cube(200.0))]);
    let s = scale(&m);
    assert!((s * 200.0 - NEAREST).abs() < 1.0, "{s}");
    assert!(s * 200.0 > STARFIELD_RADIUS);
    assert!(s * 400.0 * 3f32.sqrt() <= FARTHEST);
}

#[test]
fn a_sky_never_reaches_past_the_far_limit() {
    let m = model(&[("additive", vec![square(1.0, 1.0), square(1.0, 1000.0)])]);
    let far = Vec3::new(1.0, 1.0, 1000.0).length();
    assert!((scale(&m) * far - FARTHEST).abs() < 1.0);
}

#[test]
fn a_triangle_beside_the_origin_is_measured_to_its_edge() {
    let d = distance_to_triangle(Vec3::new(3.0, -1.0, 4.0), Vec3::new(3.0, 1.0, 4.0), Vec3::new(9.0, 0.0, 4.0));
    assert!((d - 5.0).abs() < 1e-5, "{d}");
}
