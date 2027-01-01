//! The cap itself: its size, colour, life and place, and its geometry from the model.

use std::collections::{BTreeSet, HashMap};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sta_assets::model::{Model, NodeKind};
use sta_assets::spr_anim;
use sta_content::{Profile, UnitDef, WeaponDef};
use sta_sim::TICK_HZ;

use super::DEFAULT_MODEL;

/// The factor Roots puts on the radii of a craft's shield ellipsoid where a shot meets it: its `shieldScale` when
/// positive, about the shield's centre (read from the executable, static: the Roots engine reads the key into the class
/// slot stock used for `upBuffer`, default 0; its ordnance collision tests and places the hit on the ellipsoid with the
/// radii times the key, so a beam ends there). The shield draw (caps, shields-down, special bubbles) takes it too
/// ([`shield_draw_scale`]). No other game reads the key:
/// 1 there.
///
/// The rule itself is the simulation's, [`UnitDef::shield_contact_scale`], so a shot meets the shield where it is
/// drawn: a zero or negative value counts as absent (STA64's rule, #2490 review: the engine only skips an exact zero,
/// so a negative value would turn its ellipsoid and the caps inside out; no shipped data sets one), and so does a
/// positive value too small for the simulation's numbers to hold.
pub fn shield_collision_scale(profile: Profile, def: Option<&UnitDef>) -> f32 {
    def.and_then(|d| d.shield_contact_scale(profile)).map_or(1.0, |s| s.to_f32())
}

/// The factor the shield draw puts on a craft's caps, its shields-down drawing and its special bubbles beyond the
/// ellipsoid fit, per axis of the drawing, given the scale effects the craft is drawn at this frame (`drawn`, `None`
/// at its own size; `render::units::shield_drawn_scale`): that vector or 1, and under Roots also the craft's
/// `shieldScale`
/// ([`shield_collision_scale`]), on every craft. Read from the Roots hook and executable, static: the hook drops the
/// "drawn scaled" gate of the shield draw and copies the craft's scale (or 1) into a fixed vector that the engine's
/// key patch then multiplies in place, so the key never compounds over several caps and never reaches the craft's
/// model. The hook's doubling by `SHIELD_EFFECT_RESCALE` is [`cap_scale`] and multiplies on top.
///
/// The vector multiplies the drawing's own per-axis scale component by component, as the engine multiplies a shield
/// drawing's scale by the craft's scale-effect vector (read from the executable, static): for a cap that is its own
/// axes (z its pole), whichever way the cap faces; an uneven effect (a wormhole transit's stretch) stretches every
/// cap along its pole.
pub fn shield_draw_scale(profile: Profile, def: Option<&UnitDef>, drawn: Option<Vec3>) -> Vec3 {
    drawn.unwrap_or(Vec3::ONE) * shield_collision_scale(profile, def)
}

/// The one factor the shield draw puts on every shield-hit drawing of a craft (caps, shields-down bands, special
/// bubbles): the hook's doubling ([`cap_scale`]) times [`shield_draw_scale`]. Read from the hook and executable,
/// static: they all go through the same draw. The FO 3.x hook doubles inside that one draw routine too, whatever the
/// shield effect's type (read from the hook, static), so the bands and the bubbles double there as the caps do.
pub fn shield_shell_scale(profile: Profile, shots: &sta_content::rules::ShotCfg, def: Option<&UnitDef>, drawn: Option<Vec3>) -> Vec3 {
    cap_scale(profile, shots) * shield_draw_scale(profile, def, drawn)
}

/// Everything a cap's frame is multiplied by after the ellipsoid fit: the Fleet Operations hooks' doubling
/// ([`ShotCfg::shield_hit_scale`](sta_content::rules::ShotCfg::shield_hit_scale)).
pub fn cap_scale(profile: Profile, shots: &sta_content::rules::ShotCfg) -> f32 {
    shots.shield_hit_scale(profile)
}

/// A cap's life in seconds when the ordnance has no `shieldDuration` (read from the executable, static).
pub const DEFAULT_DURATION: f32 = 0.8;
/// The colour gain, times texel times (1 - f, f, 0) (measured on Armada II's frames, so on stored numbers; the static
/// reading had none).
pub const GAIN: f32 = 2.0;
/// The cap's pole in render space: the model's +z, mirrored with the rest of the model.
pub const POLE: Vec3 = Vec3::NEG_Z;

/// The cap's colour factor: [`GAIN`] times (1 - f, f, 0).
pub fn cap_colour(f: f32) -> Vec3 {
    let f = f.clamp(0.0, 1.0);
    GAIN * Vec3::new(1.0 - f, f, 0.0)
}

/// The neutral tint preserves the mounted texture's colour at every shield level.
pub(super) fn impact_colour(damage_tint: bool, fraction: f32) -> Vec3 {
    if damage_tint { cap_colour(fraction) } else { Vec3::splat(GAIN) }
}

/// A cap's life in ticks: the ordnance's `shieldDuration` (seconds), else the default.
pub fn cap_life_ticks(def: &WeaponDef) -> f32 {
    def.base.shield_duration.map_or(DEFAULT_DURATION, |d| d.to_f32()) * TICK_HZ as f32
}

/// Whether a cap born at `born` ticks of game time and living `life` ticks is still drawn at `now`: a hard
/// cut, no fade.
pub fn cap_live(now: f64, born: f64, life: f32) -> bool {
    now - born < f64::from(life)
}

/// The direction in the ellipsoid's unit-sphere space (the frame of `rot`, axes `axes`) of the world vector
/// `v` from the ellipsoid's centre: where on the ellipsoid a line along `v` leaves it.
pub fn dir_toward(rot: Quat, axes: Vec3, v: Vec3) -> Vec3 {
    ((rot.inverse() * v) / axes).try_normalize().unwrap_or(POLE)
}

/// The two transforms that place a cap: the ellipsoid frame (the centre, the rotation, the axes over the model's
/// database radius) and, as its child, the turn of the pole toward `dir` (unit-sphere space). The world
/// matrix is their product; it can shear, which a single transform cannot hold, hence two.
pub fn cap_frame(centre: Vec3, rot: Quat, axes: Vec3, r_db: f32, dir: Vec3) -> (Transform, Transform) {
    let frame = Transform { translation: centre, rotation: rot, scale: axes / r_db.max(1e-3) };
    (frame, Transform::from_rotation(Quat::from_rotation_arc(POLE, dir.try_normalize().unwrap_or(POLE))))
}

/// The flipbook's texture offset, as a material rectangle `(u, v, 1, 1)` added to the model's own
/// coordinates, at game time `t` seconds for the animation `anim` (its time offset `offset`), by the sprite table's
/// own evaluator (`spr_anim::value`), the one the shots use. No animation or an unknown one: the model's own
/// coordinates.
pub fn flipbook_rect(table: &sta_assets::a2fmt::spr::SpriteTable, anim: Option<(&str, f32)>, t: f32) -> Vec4 {
    cell_rect(anim.and_then(|(id, offset)| Some((table.animation(id)?, offset))), t)
}

/// [`flipbook_rect`] of an animation already looked up.
pub(super) fn cell_rect(anim: Option<(&sta_assets::a2fmt::spr::Animation, f32)>, t: f32) -> Vec4 {
    let off = anim.map_or([0.0, 0.0], |(a, offset)| spr_anim::offset_of(spr_anim::value(a, t + offset, spr_anim::LOOP)));
    Vec4::new(off[0], off[1], 1.0, 1.0)
}

// ---------------------------------------------------------------------------------------------
// The model
// ---------------------------------------------------------------------------------------------

/// What the cap needs from its model.
pub struct CapGeometry {
    /// In render space (z mirrored, as every model's).
    pub mesh: Mesh,
    /// The first diffuse texture of its groups (a texture name).
    pub texture: Option<String>,
    /// The texture flipbook: the animation's id and its time offset.
    pub flipbook: Option<(String, f32)>,
    pub r_db: f32,
    /// Reconstruct the original expanding ring rather than enlarging its frames.
    pub(in crate::render::fx) smooth_ripple: bool,
}

/// Keep the authored pole and rim angle, with enough sectors that the
/// silhouette stays curved when a station's shield fills the screen.
pub(super) fn rounded_cap(radius: f32, rim: f32) -> (Vec<[f32; 3]>, Vec<u32>) {
    const SECTORS: u32 = 96;
    const RINGS: u32 = 24;
    let extent = (rim / radius).clamp(-1.0, 1.0).acos();
    let mut positions = vec![(POLE * radius).to_array()];
    let mut indices = Vec::new();
    for ring in 0..RINGS {
        let (radial, axial) = (extent * (ring + 1) as f32 / RINGS as f32).sin_cos();
        let start = 1 + ring * SECTORS;
        for sector in 0..SECTORS {
            let (y, x) = (std::f32::consts::TAU * sector as f32 / SECTORS as f32).sin_cos();
            positions.push((radius * Vec3::new(radial * x, radial * y, -axial)).to_array());
            let a = start + sector;
            let b = start + (sector + 1) % SECTORS;
            if ring == 0 {
                indices.extend([0, b, a]);
            } else {
                indices.extend([a - SECTORS, b - SECTORS, a, b - SECTORS, b, a]);
            }
        }
    }
    (positions, indices)
}

/// The database radius: the largest distance of any vertex of any mesh from the centre of the model's
/// bounding box (read from the executable, static; data: the model's vertices).
pub fn database_radius(model: &Model) -> Option<f32> {
    let (min, max) = model.bounds()?;
    let c = (Vec3::from(min) + Vec3::from(max)) * 0.5;
    let mut r2 = 0.0f32;
    for (i, n) in model.nodes.iter().enumerate() {
        if let Some(m) = n.mesh() {
            let w = model.model_transform(i);
            for p in &m.positions {
                r2 = r2.max((Vec3::from(w.transform_point(*p)) - c).length_squared());
            }
        }
    }
    Some(r2.sqrt())
}

/// The cap's geometry from `model`: its finest level of detail only (INTERIM: LOD by distance is not read).
#[cfg(test)]
pub fn cap_geometry(model: &Model) -> Option<CapGeometry> {
    cap_parts(model, Profile::Native).into_iter().next()
}

pub(super) fn cap_parts(model: &Model, profile: Profile) -> Vec<CapGeometry> {
    let Some(r_db) = database_radius(model).filter(|r| *r > 0.0) else { return Vec::new() };
    // A node is hidden when it, or an ancestor, is a coarser level of detail.
    let coarse: BTreeSet<usize> = model.coarse_lods().into_iter().collect();
    let hidden = |mut i: usize| {
        for _ in 0..=model.nodes.len() {
            if coarse.contains(&i) {
                return true;
            }
            match model.nodes[i].parent {
                Some(p) => i = p,
                None => return false,
            }
        }
        false
    };
    let mut parts = Vec::new();
    for (i, n) in model.nodes.iter().enumerate() {
        let NodeKind::Mesh(m) = &n.kind else { continue };
        if hidden(i) { continue; }
        // A secondary surface can be a dark backing with its own UV range.
        // Never sample the impact atlas on it. Animation bindings are per node.
        let flipbook = model.flipbooks.iter().find(|(node, _, _)| node.eq_ignore_ascii_case(&n.name))
            .map(|(_, a, o)| (a.clone(), *o));
        let w = model.model_transform(i);
        for g in &m.groups {
            let (mut pos, mut uv, mut idx) = (Vec::new(), Vec::new(), Vec::new());
            let mut remap: HashMap<(u32, u32), u32> = HashMap::new();
            for face in &g.faces {
                let corners: Vec<Option<u32>> = face
                    .iter()
                    .map(|&(p, u)| {
                        let (pp, uu) = (m.positions.get(p as usize)?, m.uvs.get(u as usize)?);
                        Some(*remap.entry((p, u)).or_insert_with(|| {
                            let q = w.transform_point(*pp);
                            pos.push([q[0], q[1], -q[2]]);
                            uv.push(*uu);
                            (pos.len() - 1) as u32
                        }))
                    })
                    .collect();
                if let [Some(a), Some(b), Some(c)] = corners[..] {
                    idx.extend([a, b, c]);
                }
            }
            if !idx.is_empty() {
                parts.push(cap_surface(pos, uv, idx, g.maps.diffuse.clone(), flipbook.clone(), r_db, profile));
            }
        }
    }
    parts
}

pub(super) fn cap_surface(
    mut pos: Vec<[f32; 3]>, mut uv: Vec<[f32; 2]>, mut idx: Vec<u32>,
    texture: Option<String>, flipbook: Option<(String, f32)>, r_db: f32, profile: Profile,
) -> CapGeometry {
    // STA64's own cap: rounded from the default model, and every cap fades toward its rim. The games' are as authored.
    let own_cap = profile == Profile::Native;
    let axial = |p: &[f32; 3]| Vec3::from(*p).dot(POLE);
    let (mut rim, mut pole) = pos.iter().map(axial).fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
    let smooth_ripple = own_cap && pole > 0.0 && rim > 0.0 && pole - rim > 1e-4
        && texture.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(DEFAULT_MODEL))
        && flipbook.as_ref().is_some_and(|(name, _)| name.eq_ignore_ascii_case("tex4x4"));
    if smooth_ripple {
        rim *= r_db / pole;
        pole = r_db;
        (pos, idx) = rounded_cap(pole, rim);
        // The shared additive material's vertex layout still carries UVs.
        uv = vec![[0.0; 2]; pos.len()];
    }
    let depth = pole - rim;
    let falloff: Vec<[f32; 4]> = pos.iter().map(|p| {
        let from_rim = if depth > 1e-4 { ((axial(p) - rim) / depth).clamp(0.0, 1.0) } else { 1.0 };
        if own_cap { [from_rim, 1.0, 1.0, 1.0] } else { [1.0; 4] }
    }).collect();
    let normals: Vec<[f32; 3]> = pos.iter().map(|p| Vec3::from(*p).normalize_or(POLE).to_array()).collect();
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, falloff)
        .with_inserted_indices(Indices::U32(idx));
    CapGeometry { mesh, texture, flipbook, r_db, smooth_ripple }
}
