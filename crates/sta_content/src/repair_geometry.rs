//! Authored repair node geometry from the simulation SOD (SIM-40, D9/D10).
//! This is the raw composed model transform, before external `ScaleSOD` or
//! entity placement. No docking-frame policy or missing-node fallback is inferred.

use std::collections::BTreeMap;

use sta_core::{Fixed, Vec3};

use crate::Warning;
use crate::def::UnitDef;
use crate::launch::{ModelSod, read_sod};

/// Full 3D transform of an authored `repairHardpoint` in SOD model space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepairAttachment {
    pub origin: Vec3,
    pub axes: [Vec3; 3],
}

/// Synchronous hull bounds, in unscaled SOD model units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepairBounds {
    pub min: Vec3,
    pub max: Vec3,
}

pub(crate) fn hull_bounds(sod: &a2fmt::sod::Sod) -> Option<RepairBounds> {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for (index, node) in sod.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh() else { continue };
        let transform = sod.model_transform(index);
        for &vertex in &mesh.positions {
            let position = transform.transform_point(vertex);
            for (axis, value) in position.into_iter().enumerate() {
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
        }
    }
    min.into_iter().chain(max).all(representable).then(|| RepairBounds {
        min: Vec3::from_f32(min),
        max: Vec3::from_f32(max),
    })
}

pub fn scale_position(position: Vec3, scale: Fixed) -> Vec3 {
    let scale = if scale > Fixed::ZERO { scale } else { Fixed::ONE };
    Vec3 { x: position.x * scale, y: position.y * scale, z: position.z * scale }
}

impl RepairAttachment {
    pub(crate) fn from_sod(sod: &a2fmt::sod::Sod, index: usize) -> Option<Self> {
        let transform = sod.model_transform(index);
        transform.m.iter().copied().all(representable).then(|| Self {
            origin: Vec3::from_f32(transform.translation()),
            axes: [0, 1, 2].map(|axis| Vec3::from_f32(transform.axis(axis))),
        })
    }
}

fn representable(v: f32) -> bool {
    let v = f64::from(v);
    v.is_finite() && (-2147483648.0..2147483648.0).contains(&v)
}

/// Recompute attachments from readable simulation SODs, clearing stale values.
/// Missing files stay quiet; a readable SOD missing the authored node warns.
pub fn attach<'a>(
    vfs: &sta_vfs::Vfs,
    units: impl Iterator<Item = &'a mut UnitDef>,
    profile: crate::Profile,
) -> Vec<Warning> {
    let mut sods: BTreeMap<String, ModelSod> = BTreeMap::new();
    let mut warnings = Vec::new();
    for unit in units {
        unit.repair_attachment = None;
        let authored = unit.repair.repair_hardpoint.as_deref();
        let default_node = (profile.is_armada2() && unit.is_repair_facility(profile)).then_some("repair");
        let Some(node) = authored.or(default_node) else {
            continue;
        };
        let key = unit
            .model
            .to_ascii_lowercase()
            .trim_end_matches(".sod")
            .to_owned();
        if key.is_empty() {
            continue;
        }
        let sod = sods
            .entry(key.clone())
            .or_insert_with(|| read_sod(vfs, &key));
        let ModelSod::Sod(sod) = sod else {
            continue;
        };
        let Some(index) = sod.find(node) else {
            if authored.is_some() {
                warnings.push(Warning::new(
                    format!("sod/{key}.sod"),
                    format!("{}: repairHardpoint {node} is not in the readable SOD", unit.odf),
                ));
            }
            continue;
        };
        unit.repair_attachment = RepairAttachment::from_sod(sod, index);
        if unit.repair_attachment.is_none() {
            warnings.push(Warning::new(
                format!("sod/{key}.sod"),
                format!(
                    "{}: repairHardpoint {node} has a nonfinite or unrepresentable transform",
                    unit.odf
                ),
            ));
        }
    }
    warnings
}
