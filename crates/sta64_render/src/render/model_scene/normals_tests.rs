//! SOD vertex normals: smoothed over the file's position indices, so a position the exporter split keeps a hard edge,
//! and over all face groups of a mesh.

use super::mesh_normals;
use bevy::math::Vec3;
use sta_assets::model::{Group, Maps, Mesh};

fn angle(a: [f32; 3], b: [f32; 3]) -> f32 {
    Vec3::from(a).angle_between(Vec3::from(b)).to_degrees()
}

/// Two faces folded 90 degrees along the z axis, like a wing's edge: a top of edge length `top` and a side of length 1.
/// `split`: the edge's two corners are one position index per face (the exporter's hard edge), else both faces use the
/// same two. `groups`: the faces stand in two face groups. The top's corners are 0, 1, 2; the side's 3, 4, 5, or 0, 4, 1.
fn fold(split: bool, groups: bool, top: f32) -> Mesh {
    let positions = vec![
        [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [-top, 0.0, 0.0], // top
        [0.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], // side
    ];
    let upper = [(0, 0), (1, 0), (2, 0)];
    let side = if split { [(3, 0), (4, 0), (5, 0)] } else { [(0, 0), (4, 0), (1, 0)] };
    let group = |faces| Group { material: String::new(), blend: "default".into(), maps: Maps::default(), faces };
    let groups = if groups { vec![group(vec![upper]), group(vec![side])] } else { vec![group(vec![upper, side])] };
    Mesh { positions, uvs: vec![[0.0; 2]], groups, two_sided: false, flags: 0 }
}

#[test]
fn a_split_position_keeps_a_hard_edge_and_a_shared_one_is_smoothed() {
    let n = mesh_normals(&fold(true, false, 1.0), None, |v| v);
    // Each face keeps its own flat normal on the edge, though the coordinates are equal: 90 degrees apart.
    assert!((angle(n[0], n[3]) - 90.0).abs() < 1e-3, "{n:?}");
    assert!((angle(n[1], n[5]) - 90.0).abs() < 1e-3, "{n:?}");
    // Corners off the edge are flat on their own face.
    assert!(angle(n[0], n[2]) < 1e-3 && angle(n[3], n[4]) < 1e-3, "{n:?}");

    // One index on the edge: one averaged normal, halfway between the faces.
    let n = mesh_normals(&fold(false, false, 1.0), None, |v| v);
    assert!((angle(n[0], n[2]) - 45.0).abs() < 1e-3 && (angle(n[0], n[4]) - 45.0).abs() < 1e-3, "{n:?}");
}

/// Two face groups that share an edge get one normal there, the same as one group's; a hard edge between them stays.
#[test]
fn groups_that_share_an_edge_share_its_normal() {
    let two = mesh_normals(&fold(false, true, 1.0), None, |v| v);
    assert_eq!(two, mesh_normals(&fold(false, false, 1.0), None, |v| v));
    assert!((angle(two[0], two[2]) - 45.0).abs() < 1e-3, "{two:?}");
    let split = mesh_normals(&fold(true, true, 1.0), None, |v| v);
    assert!((angle(split[0], split[3]) - 90.0).abs() < 1e-3, "{split:?}");
}

/// The larger face pulls the shared normal towards its own.
#[test]
fn a_shared_normal_is_weighted_by_area() {
    let n = mesh_normals(&fold(false, true, 3.0), None, |v| v);
    assert!((angle(n[0], n[2]) - 1f32.atan2(3.0).to_degrees()).abs() < 1e-3, "{n:?}");
}

/// A corner outside the file's positions drops its face, not the mesh.
#[test]
fn a_face_with_a_bad_corner_counts_for_nothing() {
    let mut mesh = fold(false, true, 1.0);
    mesh.groups[1].faces[0][1].0 = 99;
    let n = mesh_normals(&mesh, None, |v| v);
    assert!(angle(n[0], n[2]) < 1e-3, "{n:?}");
}

#[test]
fn authored_normals_win_and_are_mirrored() {
    let authored = vec![[1.0, 0.0, 0.0]; 6];
    let n = mesh_normals(&fold(true, true, 1.0), Some(&authored), |v| [v[0], v[1], -v[2]]);
    assert!(n.iter().all(|v| *v == [1.0, 0.0, -0.0]), "{n:?}");
}
