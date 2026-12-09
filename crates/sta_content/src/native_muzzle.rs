//! Baked glTF hardpoint geometry. Simulation poses the known turret pivots in
//! fixed point, using the bind transforms for the remainder of the hierarchy.

use std::collections::BTreeMap;

use a2fmt::Matrix34;
use sta_assets::{ModelFormat, model::Model};
use sta_core::{Fixed, Vec3};

use crate::{UnitDef, def::TurretMount};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Yaw,
    Pitch,
}

#[derive(Debug, Clone)]
pub struct Parent {
    pub at: Vec3,
    pub basis: [Vec3; 3],
    /// Articulated nodes apply their own scale before turning about the rest axis.
    pub pivot: Option<(Axis, [Fixed; 3])>,
}

#[derive(Debug, Clone)]
pub struct Muzzle {
    pub slot: usize,
    pub at: Vec3,
    pub parents: Vec<Parent>,
}

fn parent(matrix: Matrix34, pivot: Option<Axis>) -> Option<Parent> {
    if !matrix.is_finite() {
        return None;
    }
    let mut basis = [matrix.axis(0), matrix.axis(1), matrix.axis(2)];
    let pivot = if let Some(axis) = pivot {
        let mut scale = basis.map(|v| v.map(f64::from).into_iter().map(|n| n * n).sum::<f64>().sqrt());
        if scale.contains(&0.0) {
            return None;
        }
        if matrix.determinant() < 0.0 {
            scale[0] = -scale[0];
        }
        for (column, scale) in basis.iter_mut().zip(scale) {
            *column = column.map(|n| (f64::from(n) / scale) as f32);
        }
        Some((axis, scale.map(Fixed::from_f64)))
    } else {
        None
    };
    Some(Parent { at: Vec3::from_f32(matrix.translation()), basis: basis.map(Vec3::from_f32), pivot })
}

fn resolve(model: &Model, slot: usize, name: &str, mount: Option<&TurretMount>) -> Option<Muzzle> {
    let find = |name: &str| model.nodes.iter().position(|node| node.name.eq_ignore_ascii_case(name));
    let node = find(name).or_else(|| mount.and_then(|mount| find(&mount.node)))?;
    let at = model.nodes[node].transform.translation();
    if !at.into_iter().all(f32::is_finite) {
        return None;
    }
    let pitch = mount.map(|mount| format!("{}_pitch", mount.node));
    let mut parents = Vec::new();
    let mut next = model.nodes[node].parent;
    while let Some(index) = next {
        let node = &model.nodes[index];
        let axis = if mount.is_some_and(|mount| node.name.eq_ignore_ascii_case(&mount.node)) {
            Some(Axis::Yaw)
        } else if pitch.as_ref().is_some_and(|pitch| node.name.eq_ignore_ascii_case(pitch)) {
            Some(Axis::Pitch)
        } else {
            None
        };
        parents.push(parent(node.transform, axis)?);
        next = node.parent;
    }
    Some(Muzzle { slot, at: Vec3::from_f32(at), parents })
}

pub(crate) fn attach<'a>(vfs: &sta_vfs::Vfs, units: impl Iterator<Item = &'a mut UnitDef>) {
    let mut models = BTreeMap::new();
    for unit in units {
        if unit.turret_mounts.is_empty() {
            continue;
        }
        let Some((path, format @ (ModelFormat::Gltf | ModelFormat::Glb))) = sta_assets::find_model(vfs, &unit.model) else {
            continue;
        };
        let Some(model) = models.entry(path).or_insert_with_key(|path| sta_assets::load_model(vfs, path, format).ok()) else {
            continue;
        };
        unit.native_muzzles = unit.hardpoints.iter().enumerate().filter_map(|(slot, hp)| {
            let mount = unit.turret_mounts.iter().find(|mount| usize::from(mount.slot) == slot);
            if hp.node.eq_ignore_ascii_case("root") {
                return None;
            }
            resolve(model, slot, &hp.node, mount)
        }).collect();
    }
}
