//! Articulated native mounts. The simulation chooses the target and admits
//! shots through the weapon's fire arc. Only the model interpolation is visual.
use std::collections::HashMap;

use bevy::prelude::*;

use crate::sim_link::{ContentRes, SimEntity, SimLink};

#[derive(Clone, Copy)]
pub(super) enum Axis {
    Yaw,
    Pitch,
}

#[derive(Component)]
pub(super) struct Pivot {
    root: Entity,
    node: String,
    axis: Axis,
    rest: Quat,
}

impl Pivot {
    pub(super) fn new(root: Entity, node: String, axis: Axis, rest: Quat) -> Self {
        Self { root, node, axis, rest }
    }
}

pub(super) fn authored_nodes(odf: &sta_odf::Odf) -> HashMap<String, (String, Axis)> {
    let mut nodes = HashMap::new();
    for index in 0..=64 {
        let Some(node) = odf.str(&format!("turretHardpoint{index}")).filter(|_| {
            odf.raw(&format!("turret{index}")).is_some()
        }) else { continue };
        let mount = node.to_ascii_lowercase();
        nodes.insert(mount.clone(), (mount.clone(), Axis::Yaw));
        nodes.insert(format!("{mount}_pitch"), (mount, Axis::Pitch));
    }
    nodes
}

pub(super) fn track(
    mut pivots: Query<(&Pivot, &mut Transform)>,
    roots: Query<&SimEntity>,
    link: Res<SimLink>,
    content: Option<Res<ContentRes>>,
    clock: Res<crate::clock::AnimClock>,
) {
    let Some(content) = content else { return };
    let view = link.curr();
    let alpha = clock.alpha().clamp(0.0, 1.0);
    for (pivot, mut transform) in &mut pivots {
        let Some(unit) = roots.get(pivot.root).ok().and_then(|id| view.unit(id.0)) else { continue };
        let Some(mount) = content.0.unit(unit.def).and_then(|d| d.turret_mounts.iter().find(|m| {
            m.node.eq_ignore_ascii_case(&pivot.node)
        })) else { continue };
        let key = (unit.id, mount.slot);
        let sample = |view: &sta_sim::WorldView| {
            let angles = &view.appearance.turret_angles;
            angles.binary_search_by_key(&key, |row| row.0).ok().map(|i| angles[i].1)
        };
        let current = sample(view).map_or([mount.rest_yaw.to_f32().to_radians(), mount.rest_pitch.to_f32().to_radians()], |a| a.map(|v| v.to_f32()));
        let previous = sample(link.prev()).map_or(current, |a| a.map(|v| v.to_f32()));
        let axis = match pivot.axis { Axis::Yaw => 0, Axis::Pitch => 1 };
        let delta = current[axis] - previous[axis];
        let full_sweep = mount.yaw_limits == [-180, 180].map(sta_core::Fixed::from_int);
        let delta = if matches!(pivot.axis, Axis::Yaw) && full_sweep { wrap(delta) } else { delta };
        let angle = previous[axis] + delta * alpha;
        transform.rotation = pivot.rest * match pivot.axis {
            Axis::Yaw => Quat::from_rotation_y(-angle),
            Axis::Pitch => Quat::from_rotation_x(angle),
        };

    }
}

fn wrap(angle: f32) -> f32 {
    (angle + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}
