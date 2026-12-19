//! SOD vertex normals: smoothed over the file's position indices, so a position the exporter split keeps a hard edge.

use super::group_normals;
use bevy::math::Vec3;

fn angle(a: [f32; 3], b: [f32; 3]) -> f32 {
    Vec3::from(a).angle_between(Vec3::from(b)).to_degrees()
}

/// Two faces folded 90 degrees along the z axis, like a wing's edge:
/// top (0,0,0) (0,0,1) (-1,0,0) and side (0,0,0) (0,-1,0) (0,0,1). `split` decides whether the edge's two
/// corners are one source index per face (the exporter's hard edge) or shared by both faces.
fn fold(split: bool) -> (Vec<[f32; 3]>, Vec<u32>, Vec<usize>) {
    let positions = vec![
        [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 0.0], // top
        [0.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], // side
    ];
    let indices = vec![0, 1, 2, 3, 4, 5];
    // Source indices: the side's edge corners (vertices 3 and 5) reuse the top's (0 and 1) unless split.
    let source = if split { vec![0, 1, 2, 3, 4, 5] } else { vec![0, 1, 2, 0, 4, 1] };
    (positions, indices, source)
}

#[test]
fn a_split_position_keeps_a_hard_edge_and_a_shared_one_is_smoothed() {
    let (p, i, split) = fold(true);
    let n = group_normals(&p, &i, &split, None, |v| v);
    // Each face keeps its own flat normal on the edge: the two sides stay 90 degrees apart.
    assert!((angle(n[0], n[3]) - 90.0).abs() < 1e-3, "{n:?}");
    assert!((angle(n[1], n[5]) - 90.0).abs() < 1e-3, "{n:?}");
    // Corners off the edge are flat on their own face.
    assert!(angle(n[0], n[2]) < 1e-3 && angle(n[3], n[4]) < 1e-3, "{n:?}");

    let (p, i, shared) = fold(false);
    let n = group_normals(&p, &i, &shared, None, |v| v);
    // One source index on the edge: one averaged normal, halfway between the faces.
    assert!(angle(n[0], n[3]) < 1e-3, "{n:?}");
    assert!((angle(n[0], n[2]) - 45.0).abs() < 1e-3, "{n:?}");
}

#[test]
fn equal_coordinates_alone_no_longer_weld_two_indices() {
    // The old rule welded by coordinate value; the split fold has equal coordinates on the edge.
    let (p, i, split) = fold(true);
    assert_eq!(p[0], p[3]);
    let n = group_normals(&p, &i, &split, None, |v| v);
    assert!(angle(n[0], n[3]) > 89.0);
}

#[test]
fn authored_normals_win_and_are_mirrored() {
    let (p, i, split) = fold(true);
    let authored = vec![[1.0, 0.0, 0.0]; 6];
    let n = group_normals(&p, &i, &split, Some(&authored), |v| [v[0], v[1], -v[2]]);
    assert!(n.iter().all(|v| *v == [1.0, 0.0, -0.0]), "{n:?}");
}
