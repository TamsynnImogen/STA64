//! Tactical wireframes for the authored arc on a hovered weapon or weapons system.

use bevy::{prelude::*, ui::RelativeCursorPosition};
use sta_content::fire_arcs::CustomArc;

use super::{StockState, info::SystemIcon, weapon_icons::WeaponIcon};
use crate::render::units::to_bevy;
use crate::sim_link::SimEntities;
use crate::ui::hud::HudFeed;

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(in crate::ui::hud) fn draw(
    feed: Res<HudFeed>,
    stock: Res<StockState>,
    icons: Query<(&WeaponIcon, &RelativeCursorPosition, &InheritedVisibility)>,
    systems: Query<(&SystemIcon, &RelativeCursorPosition, &InheritedVisibility)>,
    roots: Option<Res<SimEntities>>,
    children: Query<&Children>,
    nodes: Query<(&Name, &GlobalTransform)>,
    mut gizmos: Gizmos,
) {
    let Some(db) = feed.content.as_deref().filter(|db| db.rules().custom_fire_arcs()) else { return; };
    let hovered = icons.iter().find(|(_, cursor, show)| cursor.cursor_over && show.get()).map(|(icon, _, _)| icon);
    let id = if let Some(icon) = hovered {
        icon.unit
    } else if systems.iter().any(|(icon, cursor, show)| icon.0 == 2 && cursor.cursor_over && show.get()) && feed.selected.len() == 1 {
        feed.selected[0]
    } else { return; };
    let Some(unit) = feed.view.unit(id) else { return; };
    let Some(def) = db.unit(unit.def) else { return; };
    let forward = Vec3::new(unit.heading.0.to_f32(), 0.0, -unit.heading.1.to_f32()).normalize_or(Vec3::NEG_Z);
    let right = forward.cross(Vec3::Y);
    let base = to_bevy(unit.pos.to_f32());
    let root = roots.as_ref().and_then(|roots| roots.0.get(&id).copied());
    let colour = |key, fallback| stock.layout.as_ref().and_then(|layout| layout.colour(key)).unwrap_or(fallback);
    let edge = colour("fireArcBoundaryColor", Color::srgb(0.10, 0.90, 1.00));
    let axis = colour("fireArcCenterColor", Color::srgb(1.00, 0.82, 0.12));
    let valid = colour("fireArcValidTargetColor", Color::srgb(0.15, 1.00, 0.20));
    for (slot, hardpoint) in def.hardpoints.iter().enumerate() {
        if hovered.is_some_and(|icon| usize::from(icon.mount) != slot || icon.weapon != hardpoint.weapon.key) { continue; }
        let Some(weapon) = db.weapon(hardpoint.weapon.key) else { continue; };
        let Some(arc) = weapon.custom_arc else { continue; };
        // Every node of a multi-node slot is drawn under Evolution only, as before every game kept the list.
        let mount_nodes = def.mount_nodes.iter().find(|(index, _)| *index as usize == slot)
            .filter(|_| db.profile() == sta_content::Profile::FleetOps4).map(|(_, names)| names.as_slice());
        let origins: Vec<_> = root.into_iter().flat_map(|entity| children.iter_descendants(entity))
            .filter_map(|entity| nodes.get(entity).ok()).filter_map(|(name, transform)| {
                let matches = if let Some(names) = mount_nodes {
                    names.iter().any(|node| name.as_str().eq_ignore_ascii_case(node))
                } else {
                    name.as_str().eq_ignore_ascii_case(&hardpoint.node)
                };
                matches.then(|| transform.translation())
            }).collect();
        let target = feed.view.beam_rows.iter().find(|beam| beam.shooter == id && beam.weapon == weapon.key).map(|beam| beam.target)
            .or_else(|| feed.view.shot_rows.iter().rev().find(|shot| shot.shooter == id && shot.weapon == weapon.key && shot.target != sta_sim::EntityId::NONE).map(|shot| shot.target))
            .or_else(|| u8::try_from(slot).ok().and_then(|slot| feed.view.ammunition.resupply_target(id, slot)));
        let in_arc = target.and_then(|target| feed.view.unit(target))
            .filter(|target| feed.view.visibility.is_empty() || feed.view.visibility
                .binary_search_by_key(&feed.player, |(player, _)| *player).ok()
                .is_some_and(|index| feed.view.visibility[index].1.binary_search(&target.id).is_ok()))
            .is_some_and(|target| arc.allows(unit.heading, unit.pos, target.pos));
        let colours = if in_arc { (valid, valid) } else { (edge, axis) };
        let distance = (weapon.range.to_f32() * 0.4).clamp(12.0, 600.0);
        if origins.is_empty() {
            wireframe(&mut gizmos, arc, base, right, forward, distance, colours);
        } else {
            for origin in origins { wireframe(&mut gizmos, arc, origin, right, forward, distance, colours); }
        }
    }
}

fn wireframe(gizmos: &mut Gizmos, arc: CustomArc, origin: Vec3, right: Vec3, forward: Vec3, distance: f32, (edge, centre): (Color, Color)) {
    let yaw = arc.yaw.to_f32();
    let pitch = arc.pitch.to_f32();
    let [yaw_width, pitch_width] = arc.widths.map(sta_core::Fixed::to_f32);
    let direction = |yaw: f32, pitch: f32| {
        let (s, c) = yaw.to_radians().sin_cos();
        let (up, level) = pitch.to_radians().sin_cos();
        (right * s + forward * c) * level + Vec3::Y * up
    };
    let axis = direction(yaw, pitch);
    gizmos.line(origin, origin + axis * distance, centre);
    if yaw_width == 360.0 && (arc.cone || pitch == 0.0 && pitch_width == 180.0) {
        gizmos.sphere(Isometry3d::from_translation(origin), distance, edge);
        return;
    }
    let ray = |yaw, pitch| origin + direction(yaw, pitch) * distance;
    if arc.cone {
        let (side, along) = (yaw_width * 0.5).to_radians().sin_cos();
        let tangent = axis.any_orthonormal_vector();
        let bitangent = axis.cross(tangent);
        let rim = |i: usize| {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 32.0).sin_cos();
            origin + distance * (axis * along + (tangent * c + bitangent * s) * side)
        };
        gizmos.linestrip((0..=32).map(rim), edge);
        for i in [0, 8, 16, 24] { gizmos.line(origin, rim(i), edge); }
    } else {
        let left = yaw - yaw_width * 0.5;
        let right = yaw + yaw_width * 0.5;
        let bottom = (pitch - pitch_width * 0.5).max(-90.0);
        let top = (pitch + pitch_width * 0.5).min(90.0);
        let across = |i: u8| left + (right - left) * f32::from(i) / 24.0;
        let up = |i: u8| bottom + (top - bottom) * f32::from(i) / 24.0;
        for pitch in [bottom, top] {
            gizmos.linestrip((0..=24).map(|i| ray(across(i), pitch)), edge);
        }
        for yaw in [left, right] {
            gizmos.linestrip((0..=24).map(|i| ray(yaw, up(i))), edge);
            for pitch in [bottom, top] { gizmos.line(origin, ray(yaw, pitch), edge); }
        }
    }
}
