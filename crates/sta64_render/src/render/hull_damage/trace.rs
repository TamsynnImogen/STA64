//! Lines against a hull part's triangles: a tree of boxes per model part, so a hit costs microseconds and not a walk
//! through the whole mesh.

use bevy::prelude::*;
use sta_assets::model::{Model, NodeKind};

/// Triangles a leaf of the tree holds at most.
const LEAF: usize = 4;

/// A box of the tree. `count` 0: its two halves are the next box and the one at `first`; else its triangles are
/// `first .. first + count`.
struct Branch {
    lo: Vec3,
    hi: Vec3,
    first: u32,
    count: u32,
}

/// The triangles of one surface of a model, in the space of the part that draws it.
pub(super) struct PartTree {
    branches: Vec<Branch>,
    triangles: Vec<[Vec3; 3]>,
    /// Drawn from both sides.
    two_sided: bool,
}

/// Where a line meets a part: how far along it, and the triangle's normal (not of unit length) in the part's space.
#[derive(Clone, Copy, Debug)]
pub(super) struct Met {
    pub far: f32,
    pub normal: Vec3,
}

fn bounds(triangles: &[[Vec3; 3]]) -> (Vec3, Vec3) {
    triangles.iter().flatten().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

impl PartTree {
    /// The triangles `model_scene` draws for surface `group` of mesh node `node`, at the model's `scale`. Read off the
    /// model, which stays in main memory: the drawn mesh is the renderer's alone.
    pub fn of_surface(model: &Model, node: usize, group: usize, scale: f32) -> Option<PartTree> {
        let NodeKind::Mesh(mesh) = &model.nodes.get(node)?.kind else { return None };
        let corner = |i: u32| mesh.positions.get(i as usize).map(|p| Vec3::new(p[0], p[1], -p[2]) * scale);
        let triangles = mesh.groups.get(group)?.faces.iter()
            .filter_map(|f| Some([corner(f[0].0)?, corner(f[1].0)?, corner(f[2].0)?]))
            .collect();
        PartTree::new(triangles).map(|tree| PartTree { two_sided: mesh.two_sided, ..tree })
    }

    /// `None` without triangles.
    pub fn new(mut triangles: Vec<[Vec3; 3]>) -> Option<PartTree> {
        triangles.retain(|t| t.iter().all(|p| p.is_finite()));
        if triangles.is_empty() {
            return None;
        }
        let mut branches = Vec::with_capacity(triangles.len());
        split(&mut branches, &mut triangles, 0);
        Some(PartTree { branches, triangles, two_sided: false })
    }

    pub fn len(&self) -> usize {
        self.triangles.len()
    }

    /// The box round the part.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        (self.branches[0].lo, self.branches[0].hi)
    }

    /// The first triangle the line from `o` along `d` meets nearer than `within` (in lengths of `d`), of those drawn from
    /// its side only: a hull draws its front faces alone, and a model may be open or inside out. `facing` is -1 for a part
    /// drawn mirrored, whose other faces show. A two-sided part shows them all.
    pub fn first(&self, o: Vec3, d: Vec3, facing: f32, within: f32) -> Option<Met> {
        let inverse = d.recip();
        let facing = if self.two_sided { 0.0 } else { facing };
        let mut best: Option<Met> = None;
        let mut open = vec![0usize];
        while let Some(at) = open.pop() {
            let b = &self.branches[at];
            let limit = best.map_or(within, |m| m.far);
            // `min` and `max` of two numbers drop a NaN (a line in the plane of a side).
            let (p, q) = ((b.lo - o) * inverse, (b.hi - o) * inverse);
            let near = p.x.min(q.x).max(p.y.min(q.y)).max(p.z.min(q.z)).max(0.0);
            let far = p.x.max(q.x).min(p.y.max(q.y)).min(p.z.max(q.z)).min(limit);
            if near > far * 1.000_01 {
                continue;
            }
            if b.count == 0 {
                open.extend([b.first as usize, at + 1]);
                continue;
            }
            for t in &self.triangles[b.first as usize..(b.first + b.count) as usize] {
                if let Some(met) = meet(t, o, d, facing).filter(|m| m.far < best.map_or(within, |b| b.far)) {
                    best = Some(met);
                }
            }
        }
        best
    }
}

/// Adds the boxes of `triangles`, which begin at `first` of the whole list, and sorts them into them.
fn split(branches: &mut Vec<Branch>, triangles: &mut [[Vec3; 3]], first: usize) {
    let (lo, hi) = bounds(triangles);
    let at = branches.len();
    branches.push(Branch { lo, hi, first: first as u32, count: triangles.len() as u32 });
    if triangles.len() <= LEAF {
        return;
    }
    let size = hi - lo;
    let axis = if size.x >= size.y && size.x >= size.z { 0 } else if size.y >= size.z { 1 } else { 2 };
    let middle = |t: &[Vec3; 3]| t[0][axis] + t[1][axis] + t[2][axis];
    let half = triangles.len() / 2;
    triangles.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
    let (left, right) = triangles.split_at_mut(half);
    split(branches, left, first);
    branches[at].count = 0;
    branches[at].first = branches.len() as u32;
    split(branches, right, first + half);
}

/// `facing` 0: both sides of the triangle count.
fn meet(t: &[Vec3; 3], o: Vec3, d: Vec3, facing: f32) -> Option<Met> {
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let h = d.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-12 || det * facing < 0.0 {
        return None;
    }
    let s = (o - t[0]) / det;
    let u = s.dot(h);
    let q = s.cross(e1);
    let v = d.dot(q);
    // A hair over the edge, so that a line between two triangles meets one of them.
    if u < -1e-5 || v < -1e-5 || u + v > 1.00001 {
        return None;
    }
    let far = e2.dot(q);
    (far > 0.0).then(|| Met { far, normal: e1.cross(e2) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bumpy sheet of `n` x `n` squares in the xy plane, its front to +z.
    fn sheet(n: usize) -> Vec<[Vec3; 3]> {
        let p = |x: usize, y: usize| Vec3::new(x as f32, y as f32, ((x * 7 + y * 13) % 5) as f32 * 0.1);
        (0..n * n).flat_map(|i| {
            let (x, y) = (i % n, i / n);
            [[p(x, y), p(x + 1, y), p(x + 1, y + 1)], [p(x, y), p(x + 1, y + 1), p(x, y + 1)]]
        }).collect()
    }

    #[test]
    fn the_tree_finds_what_a_walk_through_every_triangle_finds() {
        let all = sheet(20);
        let tree = PartTree::new(all.clone()).unwrap();
        let mut met = 0;
        for i in 0..400 {
            let o = Vec3::new((i * 37 % 230) as f32 * 0.1 - 1.0, (i * 53 % 230) as f32 * 0.1 - 1.0, 9.0);
            let d = Vec3::new((i % 7) as f32 * 0.05 - 0.15, (i % 5) as f32 * 0.05 - 0.1, -1.0);
            let walk = all.iter().filter_map(|t| meet(t, o, d, 1.0)).map(|m| m.far).min_by(f32::total_cmp);
            let found = tree.first(o, d, 1.0, f32::MAX).map(|m| m.far);
            assert_eq!(found, walk, "line {i}");
            met += usize::from(found.is_some());
        }
        assert!(met > 200, "{met} lines met the sheet");
    }

    #[test]
    fn a_line_meets_only_the_faces_drawn_from_its_side() {
        let tree = PartTree::new(sheet(4)).unwrap();
        let (front, back) = (Vec3::new(1.3, 1.6, 5.0), Vec3::new(1.3, 1.6, -5.0));
        assert!(tree.first(front, Vec3::NEG_Z, 1.0, f32::MAX).is_some());
        assert!(tree.first(back, Vec3::Z, 1.0, f32::MAX).is_none(), "the sheet's back is not drawn");
        assert!(tree.first(back, Vec3::Z, -1.0, f32::MAX).is_some(), "a mirrored part shows its other faces");
        assert!(tree.first(front, Vec3::NEG_Z, 1.0, 1.0).is_none(), "farther than asked");
    }
}
