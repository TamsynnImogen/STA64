//! Launch points (SIM-16): where a finished unit leaves its builder.
//!
//! Convention, read from A1, A2, Dominion War, Fleet Operations and the
//! STA mods: a builder's ODF names a model node in `buildHardpoint` (`build`,
//! `hp01`, `hp30`, `hp31`, the placeholder `hp99`, or `root`). That node's
//! position (model space, times `ScaleSOD`) is where the unit appears and its
//! +z axis the way it faces. Builders that deploy instead (construction rigs,
//! evolvers) have no key, and a key whose node is missing from the model is
//! as good as none; both take the stated fallback: the builder's centre,
//! facing ahead, clear once outside the model's bounding circle (or
//! [`DEFAULT_CLEAR`] when no model is found). `root` is the model origin.
//! The original games differ: see [`launch_point`].

use std::collections::BTreeMap;

use a2fmt::{math::Ellipsoid, sod::Sod};
use sta_core::{Fixed, Vec3};

use crate::{Profile, Warning};
use crate::target_hardpoints::{AimLocation, LocationAims, attachment_node};
use crate::def::{LaunchPoint, ShieldGeometry, UnitDef};

/// Clear radius, units, when the builder's model cannot be read.
pub const DEFAULT_CLEAR: i32 = 100;

fn fx(v: f32) -> Fixed {
    Fixed::from_f64(if v.is_finite() { v as f64 } else { 0.0 })
}

fn unit2(x: f32, z: f32) -> Option<(f32, f32)> {
    let l = (x * x + z * z).sqrt();
    (l.is_finite() && l > 1e-3).then(|| (x / l, z / l))
}

/// Loosest bounding circle round the model origin (XZ), model units: every
/// mesh's sphere.
fn bounding_circle(sod: &Sod) -> f32 {
    let mut clear = 0.0f32;
    for (i, n) in sod.nodes.iter().enumerate() {
        if let Some(m) = n.mesh() {
            let (c, r) = m.bounds();
            let p = sod.model_transform(i).transform_point(c);
            clear = clear.max((p[0] * p[0] + p[2] * p[2]).sqrt() + r);
        }
    }
    clear
}

/// Collision radius, units, of a unit whose model exists only as a render
/// replacement (glTF/GLB/M3D) with no readable SOD to measure. Equal to
/// [`DEFAULT_CLEAR`], the stated size for an unreadable model; a placeholder
/// until the engine's own size rule is ported. Not scaled by `ScaleSOD`.
/// Units with no model at all
/// (or only an unreadable SOD) keep radius zero, as before.
pub const FALLBACK_RADIUS: i32 = DEFAULT_CLEAR;

/// What the VFS holds for a model name.
pub(crate) enum ModelSod {
    /// A readable SOD (the simulation's geometry).
    Sod(Box<Sod>),
    /// A render replacement exists but no readable SOD does.
    RenderOnly,
    /// No model, or only an unreadable SOD.
    Missing,
}

/// The unit's SOD, read even when a higher layer (or the same one) supplies a
/// glTF/GLB/M3D that the renderer prefers: the renderer's pick is tried first
/// when it is a SOD (or an M3D that really holds one), then the best `.sod`.
pub(crate) fn read_sod(vfs: &sta_vfs::Vfs, key: &str) -> ModelSod {
    use sta_assets::ModelFormat;
    let Some((path, format)) = sta_assets::find_model(vfs, key) else {
        return ModelSod::Missing;
    };
    if matches!(format, ModelFormat::Sod | ModelFormat::M3d)
        && let Ok(s) = sta_assets::load_sod(vfs, &path)
    {
        return ModelSod::Sod(Box::new(s));
    }
    if let Some(s) = sta_assets::find_sod(vfs, key).and_then(|p| sta_assets::load_sod(vfs, &p).ok()) {
        return ModelSod::Sod(Box::new(s));
    }
    if format == ModelFormat::Sod {
        ModelSod::Missing
    } else {
        ModelSod::RenderOnly
    }
}

/// Fill `radius` (SIM-21) of every unit from its SOD's bounding circle times
/// `ScaleSOD`, whatever render model replaces it. A unit with a render
/// replacement but no readable SOD gets [`FALLBACK_RADIUS`] and a warning;
/// one with no model at all keeps zero.
pub fn attach_radii<'a>(vfs: &sta_vfs::Vfs, units: impl Iterator<Item = &'a mut UnitDef>, profile: Profile) -> Vec<Warning> {
    let repair_bounds = profile.is_armada2();
    // Armada I's ordnance hits the ellipsoid; every Armada II family engine also collides by it
    // (byte-identical routines in Roots, read from the executable; assumed for the packed Fleet
    // Operations 3.x and Evolution engines).
    let mesh_shields = profile == Profile::Sta1Classic;
    let mut geometry = BTreeMap::new();
    let mut classes = BTreeMap::new();
    let mut table: Option<a2fmt::spr::SpriteTable> = None;
    let mut warnings = Vec::new();
    for u in units {
        u.build_radius = Fixed::ZERO;
        u.repair_bounds = None;
        u.shield_geometry = None;
        let key = u.model.to_ascii_lowercase().trim_end_matches(".sod").to_owned();
        if key.is_empty() {
            continue;
        }
        let (c, bounds, shield) = *geometry.entry(key.clone()).or_insert_with(|| match read_sod(vfs, &key) {
            ModelSod::Sod(s) => {
                let bounds = (repair_bounds || mesh_shields).then(|| crate::repair_geometry::hull_bounds(&s)).flatten();
                let shield = bounds.filter(|_| mesh_shields).and_then(|b| {
                    Ellipsoid::fit(b.min.to_f32(), b.max.to_f32(), s.model_vertices())
                });
                (Some(bounding_circle(&s)), bounds.filter(|_| repair_bounds), shield)
            }
            ModelSod::RenderOnly => (Some(-1.0), None, None),
            ModelSod::Missing => (None, None, None),
        });
        u.repair_bounds = bounds;
        let scale = u.scale.to_f32();
        let scale = if scale > 0.0 { scale } else { 1.0 };
        if let Some(shield) = shield {
            let pad = u.stats.shield_pad.map_or(Ellipsoid::DEFAULT_SHIELD_PAD, Fixed::to_f32);
            let shield = shield.scaled(scale, pad);
            let axes = Vec3::from_f32(shield.axes);
            if axes.x > Fixed::ZERO && axes.y > Fixed::ZERO && axes.z > Fixed::ZERO {
                u.shield_geometry = Some(ShieldGeometry { centre: Vec3::from_f32(shield.centre), axes });
            }
        }
        match c {
            Some(c) if c < 0.0 => {
                u.radius = Fixed::from_int(FALLBACK_RADIUS);
                warnings.push(Warning::new(
                    format!("sod/{key}.sod"),
                    format!("{}: no readable SOD for the collision radius (a render model replaces it); using {FALLBACK_RADIUS}", u.odf),
                ));
            }
            Some(c) if c > 0.0 => u.radius = fx(c * scale),
            _ => {}
        }
        if profile.is_armada2() {
            let pad = u.stats.shield_pad.map_or(Ellipsoid::DEFAULT_SHIELD_PAD, Fixed::to_f32);
            (u.build_radius, u.shield_geometry) = *classes.entry((key.clone(), scale.to_bits(), pad.to_bits())).or_insert_with(|| {
                crate::model_sphere::of_def(u, &mut |model| read_sod(vfs, model), &mut crate::model_sphere::Loaded { vfs, table: &mut table })
            });
        }
    }
    warnings
}

/// Node a producer launches from when `buildHardpoint` is absent in the original games
/// (fixed lookup name of the producer's geometry setup; read from the executables, static).
const DEFAULT_BUILD_NODE: &str = "hp01";

/// Distance ahead of the producer's origin, in bounding radii, where a unit appears when its build
/// node is not found (the original games; read from the executables, static).
const BUILD_FALLBACK_AHEAD: f32 = 1.5;

/// The launch point of `def` from its model (`None`: model not readable).
///
/// The original games: an absent key tries [`DEFAULT_BUILD_NODE`]; a node not found in the model
/// (including an authored empty value) puts the unit [`BUILD_FALLBACK_AHEAD`] radii ahead of the
/// producer's origin, facing ahead. The Armada II family measures by the class radius, Armada I by
/// the model's own bounding sphere, for which the bounding circle stands in. Native keeps the
/// builder's centre.
pub fn launch_point(def: &UnitDef, sod: Option<&Sod>, profile: Profile) -> LaunchPoint {
    let key = def.raw.str("buildHardpoint").map(str::trim);
    match profile {
        // Read from the executables, static.
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            point_at(def, sod, Some(key.unwrap_or(DEFAULT_BUILD_NODE)), true, profile)
        }
        // Ours.
        Profile::Native => point_at(def, sod, key.filter(|s| !s.is_empty()), false, profile),
    }
}

/// The Armada II family: the vertical part of the build node's forward axis, unit length in three
/// dimensions (the node [`launch_point`] resolves; `root` and a node the model lacks face level
/// ahead). The new unit's exit leg follows that axis (read from the executable, static).
pub fn build_rise(def: &UnitDef, sod: &Sod, profile: Profile) -> Fixed {
    node_rise(sod, def.raw.str("buildHardpoint").map(str::trim).unwrap_or(DEFAULT_BUILD_NODE), profile)
}

/// The vertical part of the node `name`'s forward axis, unit length in three dimensions; zero for
/// `root` and a node the model lacks.
fn node_rise(sod: &Sod, name: &str, profile: Profile) -> Fixed {
    if name.eq_ignore_ascii_case("root") {
        return Fixed::ZERO;
    }
    let Some(i) = attachment_node(sod, name, profile) else { return Fixed::ZERO };
    let z = sod.model_transform(i).axis(2);
    let length = (z[0] * z[0] + z[1] * z[1] + z[2] * z[2]).sqrt();
    if !(length.is_finite() && length > 1e-3) {
        return Fixed::ZERO;
    }
    fx((z[1] / length).clamp(-1.0, 1.0))
}

/// Node a mining station's free unit appears at when `dockingHardpoint` is absent.
pub const DEFAULT_DOCK_NODE: &str = "dock";

/// Where a mining station's free unit appears: the model node named by
/// `dockingHardpoint` (default [`DEFAULT_DOCK_NODE`]), position and +z axis.
/// A node the model lacks (or an unreadable model) gives STA64's own
/// fallback, not the original's: the station's centre facing ahead, which
/// the spawn places [`DOCK_FALLBACK_AHEAD`] units in front of the centre
/// (interim, not measured).
pub fn dock_point(def: &UnitDef, sod: Option<&Sod>, profile: Profile) -> LaunchPoint {
    let name = def.raw.str("dockingHardpoint").map(str::trim).filter(|s| !s.is_empty()).unwrap_or(DEFAULT_DOCK_NODE);
    point_at(def, sod, Some(name), false, profile)
}

// Armada II starbases default to their build node (class reader, static).
// A named but missing dock goes straight to the model origin. An unreadable
// model keeps the simulation's no-model approach instead.
fn station_dock(def: &UnitDef, sod: Option<&Sod>, profile: Profile) -> LaunchPoint {
    if !profile.is_armada2() || def.class.0 != "starbase" {
        let mut point = dock_point(def, sod, profile);
        if profile.is_original_game() && def.class.0 == "mining" && point.node.is_none() && sod.is_some() {
            point.node = Some("root".into());
        }
        return point;
    }
    let name = def.raw.str("dockingHardpoint").or_else(|| def.raw.str("buildHardpoint"));
    let mut point = point_at(def, sod, name.map(str::trim), false, profile);
    if point.node.is_none() && sod.is_some() {
        // point_at already returned the origin and forward axis.
        point.node = Some("root".into());
    }
    point
}

/// Interim fallback distance ahead of the station for a missing dock node.
pub const DOCK_FALLBACK_AHEAD: i32 = 100;

/// `ahead`: a node not found puts the point [`BUILD_FALLBACK_AHEAD`] radii ahead, not at the centre.
fn point_at(def: &UnitDef, sod: Option<&Sod>, name: Option<&str>, ahead: bool, profile: Profile) -> LaunchPoint {
    let scale = def.scale.to_f32();
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let Some(sod) = sod else {
        return LaunchPoint {
            offset: (Fixed::ZERO, Fixed::ZERO),
            height: Fixed::ZERO,
            dir: (Fixed::ZERO, Fixed::ONE),
            clear: Fixed::from_int(DEFAULT_CLEAR),
            node: None,
        };
    };
    let clear = bounding_circle(sod);
    let clear = if ahead && def.build_radius > Fixed::ZERO {
        // The Armada II family's build fallback measures by the engine's class radius.
        def.build_radius.to_f32()
    } else if clear > 0.0 {
        clear * scale
    } else {
        DEFAULT_CLEAR as f32
    };
    let found = name.and_then(|n| {
        if n.eq_ignore_ascii_case("root") {
            return Some((n, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
        }
        let i = attachment_node(sod, n, profile)?;
        let m = sod.model_transform(i);
        Some((n, m.translation(), m.axis(2)))
    });
    match found {
        Some((n, t, z)) => {
            let (ox, oz) = (t[0] * scale, t[2] * scale);
            let (dx, dz) = unit2(z[0], z[2])
                .or_else(|| unit2(ox, oz))
                .unwrap_or((0.0, 1.0));
            // Never nearer than the hardpoint itself.
            let clear = clear.max((ox * ox + oz * oz).sqrt());
            LaunchPoint {
                offset: (fx(ox), fx(oz)),
                height: fx(t[1] * scale),
                dir: (fx(dx), fx(dz)),
                clear: fx(clear),
                node: Some(n.to_owned()),
            }
        }
        None => {
            let ahead = if ahead { BUILD_FALLBACK_AHEAD * clear } else { 0.0 };
            LaunchPoint {
                offset: (Fixed::ZERO, fx(ahead)),
                height: Fixed::ZERO,
                dir: (Fixed::ZERO, Fixed::ONE),
                clear: fx(clear.max(ahead)),
                node: None,
            }
        }
    }
}

/// Fill `launch` of every unit that builds something.
pub fn attach<'a>(
    vfs: &sta_vfs::Vfs,
    units: impl Iterator<Item = &'a mut UnitDef>,
    gate_weapons: &std::collections::BTreeSet<String>,
    torpedo_weapons: &std::collections::BTreeSet<String>,
    profile: Profile,
) -> Vec<Warning> {
    let mut warnings = Vec::new();
    let mut sods: BTreeMap<String, Option<Sod>> = BTreeMap::new();
    let mut table: Option<a2fmt::spr::SpriteTable> = None;
    for u in units {
        let has_generator = u.hardpoints.iter().any(|hp| gate_weapons.contains(&hp.weapon.odf));
        let mine_target = profile.is_armada2() && mine_lists(u, profile).any(|names| !names.is_empty());
        let has_torpedo = u.hardpoints.iter().any(|hp| torpedo_weapons.contains(&hp.weapon.odf));
        // Armada I reads `hullTargetHardpoints` and `criticalTargetHardpoints` and never uses
        // them (executable, static): only the system lists aim its beams.
        let beam_target = profile == Profile::Sta1Classic && u.stats.system_target_hardpoints.iter().any(|points| !points.is_empty());
        // Every armed unit's firing nodes, and in the Armada II family every unit's aim lists, for
        // the hit location rolled when a shot is made (see `crate::target_hardpoints`).
        let hit_target = crate::target_hardpoints::fires_from_listed_nodes(profile) && (!u.hardpoints.is_empty() || mine_target);
        u.mine_aim = None;
        u.hit_hardpoints = Default::default();
        u.launch_rise = Fixed::ZERO;
        u.dock_rise = Fixed::ZERO;
        u.sphere_centre_height = Fixed::ZERO;
        u.torpedo_origins.clear();
        u.a1_beam_hardpoints = Default::default();
        if !u.refit_yard && u.build.list.is_empty() && u.free_unit.is_none() && u.research_slots.is_empty() && !u.receives_freight_in(profile)
            && !has_generator && !mine_target && !has_torpedo && !beam_target && !hit_target
        {
            continue;
        }
        let key = u
            .model
            .to_ascii_lowercase()
            .trim_end_matches(".sod")
            .to_owned();
        let sod = sods.entry(key.clone()).or_insert_with(|| match read_sod(vfs, &key) {
            ModelSod::Sod(s) => Some(*s),
            _ => None,
        });
        if u.refit_yard || !u.build.list.is_empty() {
            u.launch = Some(launch_point(u, sod.as_ref(), profile));
            if profile.is_armada2() && let Some(sod) = sod.as_ref() {
                u.launch_rise = build_rise(u, sod, profile);
            }
        }
        // Every default rally point of the Armada II family, a yard's or a trading station's,
        // starts from the model's sphere centre, build list or not (read from the executable,
        // static; the Roots engine and the hooks leave both routines as they are, static).
        if profile.is_armada2() && (!u.build.list.is_empty() || u.receives_freight_in(profile))
            && let Some(sod) = sod.as_ref()
        {
            let scale = u.scale.to_f32();
            u.sphere_centre_height = fx(crate::model_sphere::centre_height(sod, if scale > 0.0 { scale } else { 1.0 }, &mut crate::model_sphere::Loaded { vfs, table: &mut table }));
        }
        if u.free_unit.is_some() || u.receives_freight_in(profile) {
            let dock = station_dock(u, sod.as_ref(), profile);
            if let (Some(sod), Some(node)) = (sod.as_ref(), dock.node.as_deref()) {
                u.dock_rise = node_rise(sod, node, profile);
            }
            u.dock = Some(dock);
        }
        if has_generator {
            let point = point_at(u, sod.as_ref(), Some("gate"), false, profile);
            u.transwarp_gate = point.node.is_some().then_some(point);
        }
        if has_torpedo && let Some(sod) = sod.as_ref() {
            u.torpedo_origins = u.hardpoints.iter().enumerate().filter_map(|(mount, hp)| {
                if !torpedo_weapons.contains(&hp.weapon.odf) || hp.node.eq_ignore_ascii_case("root") {
                    return None;
                }
                let local = Vec3::from_f32(sod.model_transform(attachment_node(sod, &hp.node, profile)?).translation());
                Some((mount, crate::repair_geometry::scale_position(local, u.scale)))
            }).collect();
        }
        if beam_target && let Some(sod) = sod.as_ref() {
            let node_offset = |name: &str| {
                if name.eq_ignore_ascii_case("root") {
                    return Some(Vec3::ZERO);
                }
                let local = Vec3::from_f32(sod.model_transform(attachment_node(sod, name, profile)?).translation());
                Some(crate::repair_geometry::scale_position(local, u.scale))
            };
            let group = |names: &[String]| names.iter().filter_map(|name| node_offset(name)).collect();
            u.a1_beam_hardpoints = crate::def::A1BeamHardpoints {
                systems: std::array::from_fn(|i| group(&u.stats.system_target_hardpoints[i])),
            };
        }
        if hit_target && let Some(sod) = sod.as_ref() {
            u.hit_hardpoints = hit_hardpoints(u, sod, profile);
        }
        if mine_target && let Some(sod) = sod {
            u.mine_aim = mine_aim(u, sod, profile);
        }
        for slot in &mut u.research_slots {
            slot.pose = sod.as_ref().and_then(|sod| {
                crate::RepairAttachment::from_sod(sod, attachment_node(sod, &slot.node, profile)?)
            });
            if slot.pose.is_none() {
                warnings.push(Warning::new(format!("sod/{key}.sod"),
                    format!("{}: podHardpoints entry {} has no usable SOD pose", u.odf, slot.node)));
            }
        }
    }
    warnings
}

/// The aim lists of an Armada II family unit, in [`LocationAims::all`] order.
fn mine_lists(def: &UnitDef, profile: Profile) -> impl Iterator<Item = &[String]> {
    let locations = (0..5).map(AimLocation::System).chain([AimLocation::Crew, AimLocation::Hull]);
    locations.map(move |location| crate::target_hardpoints::aim_names(&def.stats, profile, location))
}

/// A unit's firing nodes (every listed node per mount) and, in the Armada II family, per-location
/// aim nodes (Armada I keeps its own, [`crate::def::A1BeamHardpoints`]), scaled model offsets:
/// names the model lacks are dropped (the original drops them too, with a warning in stock and
/// silently in the Fleet Operations hook; static executable), `root` is the origin.
fn hit_hardpoints(def: &UnitDef, sod: &Sod, profile: Profile) -> crate::target_hardpoints::HitHardpoints {
    let node_offset = |name: &str| {
        if name.eq_ignore_ascii_case("root") {
            return Some(Vec3::ZERO);
        }
        let local = Vec3::from_f32(sod.model_transform(attachment_node(sod, name, profile)?).translation());
        Some(crate::repair_geometry::scale_position(local, def.scale))
    };
    let lists: Vec<&[String]> = match profile {
        Profile::Sta1Classic => vec![&[]; 7],
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native => mine_lists(def, profile).collect(),
    };
    crate::target_hardpoints::HitHardpoints {
        origins: (0..def.hardpoints.len())
            .map(|mount| (mount, crate::target_hardpoints::weapon_nodes(def, profile, mount).into_iter().filter_map(node_offset).collect::<Vec<_>>()))
            .filter(|(_, nodes)| !nodes.is_empty())
            .collect(),
        extra_origins: crate::target_hardpoints::extra_weapon_nodes(def, profile).into_iter().filter_map(node_offset).collect(),
        locations: std::array::from_fn(|i| lists[i].iter().filter(|n| !n.is_empty()).filter_map(|n| node_offset(n)).collect()),
        resolved: true,
    }
}

/// Where an Armada II family mine steers, per hit location: the node of the location's list
/// nearest the target's origin, first listed winning ties; names the model lacks are dropped
/// and an empty list is the root (static executable; see [`crate::target_hardpoints`]).
fn mine_aim(def: &UnitDef, sod: &Sod, profile: Profile) -> Option<LocationAims> {
    let scale = if def.scale > Fixed::ZERO { def.scale } else { Fixed::ONE };
    let nearest = |names: &[String]| {
        let (position, _) = names.iter().filter_map(|name| {
            let position = if name.eq_ignore_ascii_case("root") {
                [0.0; 3]
            } else {
                sod.model_transform(attachment_node(sod, name, profile)?).translation()
            };
            let distance: f64 = position.into_iter().map(|v| f64::from(v).powi(2)).sum();
            distance.is_finite().then_some((position, distance))
        }).fold(None, |best: Option<([f32; 3], f64)>, next| match best {
            Some(best) if best.1 <= next.1 => Some(best),
            _ => Some(next),
        })?;
        let [x, y, z] = position.map(|v| fx(v) * scale);
        Some(sta_core::Vec3 { x, y, z })
    };
    let offsets: Vec<_> = mine_lists(def, profile).map(|names| nearest(names).unwrap_or(sta_core::Vec3::ZERO)).collect();
    let aims = LocationAims {
        systems: std::array::from_fn(|i| offsets[i]),
        crew: offsets[5],
        hull: offsets[6],
    };
    (aims != LocationAims::default()).then_some(aims)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `collisionRadius` never sets the unit radius: Armada I writes it into a radius field that
    /// only its avoidance yield test reads (switched off by the stock header) and passing ships
    /// cleared a craft with a large value exactly as without it (measured, bench batch 5); the
    /// Armada II family reads no size from it. Invented values.
    #[test]
    fn collision_radius_does_not_replace_the_model_radius() {
        let vfs = sta_vfs::Vfs::default();
        for (profile, authored, expected) in [
            (Profile::Sta1Classic, Some(5.0), 0.0),
            (Profile::Sta1Classic, Some(0.0), 0.0),
            (Profile::Sta1Classic, Some(-3.0), 0.0),
            (Profile::Sta1Classic, None, 0.0),
            (Profile::Sta2Classic, Some(5.0), 0.0),
            (Profile::Fo4, Some(2.0), 0.0),
        ] {
            for model in ["", "no_such_model"] {
                let mut u = UnitDef::new("ship", "craft");
                u.model = model.into();
                u.stats.collision_radius = authored.map(Fixed::from_f64);
                attach_radii(&vfs, std::iter::once(&mut u), profile);
                assert_eq!(u.radius, Fixed::from_f64(expected), "{profile:?} {authored:?} {model:?}");
            }
        }
    }

    /// The Armada II family measures the build fallback, exit leg and rally by the engine's class
    /// radius: no profile, Roots included, takes a size from `collisionRadius`, and a definition
    /// with no model keeps no class radius (the collision radius stands in). Invented values.
    #[test]
    fn the_build_radius_is_the_class_radius_in_the_armada_ii_family() {
        let vfs = sta_vfs::Vfs::default();
        for (profile, authored, expected) in [
            (Profile::Fo4, Some(7.0), 0.0),
            (Profile::Fo4, Some(0.0), 0.0),
            (Profile::Fo4, None, 0.0),
            (Profile::Sta2Classic, Some(7.0), 0.0),
            (Profile::Fo3, Some(7.0), 0.0),
            (Profile::FleetOps4, Some(7.0), 0.0),
            (Profile::Sta1Classic, Some(7.0), 0.0),
            (Profile::Native, Some(7.0), 0.0),
        ] {
            let mut u = UnitDef::new("ship", "craft");
            u.model = "no_such_model".into();
            u.stats.collision_radius = authored.map(Fixed::from_f64);
            attach_radii(&vfs, std::iter::once(&mut u), profile);
            assert_eq!(u.build_radius, Fixed::from_f64(expected), "{profile:?} {authored:?}");
            assert_eq!(u.class_radius(), if expected > 0.0 { u.build_radius } else { u.radius }, "{profile:?} {authored:?}");
        }
    }

    /// A node the model lacks puts the new unit 1.5 class radii ahead of the yard in the Armada II
    /// family (read from the executable, static); with no class radius it stays on the horizontal
    /// bounding circle. Invented model: no nodes at all.
    #[test]
    fn the_missing_node_fallback_is_measured_by_the_class_radius() {
        use a2fmt::sod::Container;
        let model = Sod { container: Container::Storm3D, version: 1.93, texture_materials: Vec::new(), lighting_materials: Vec::new(), nodes: Vec::new(), channels: Vec::new(), anim_refs: Vec::new() };
        let mut yard = UnitDef::new("yard", "shipyard");
        assert_eq!(launch_point(&yard, Some(&model), Profile::Sta2Classic).offset.1, Fixed::from_f64(f64::from(BUILD_FALLBACK_AHEAD) * DEFAULT_CLEAR as f64));
        yard.build_radius = Fixed::from_int(80);
        let ahead = launch_point(&yard, Some(&model), Profile::Fo4);
        assert_eq!(ahead.offset.1, Fixed::from_int(120));
        assert_eq!(ahead.clear, Fixed::from_int(120));
    }

    /// Of two nodes with one name the original games take the one later in the file for a build
    /// point (read from the executables, static); Native keeps the first. Invented model.
    #[test]
    fn the_last_node_of_a_name_is_the_attachment_point() {
        use a2fmt::sod::{Container, Node, NodeKind};
        let node = |name: &str, z: f32| {
            let mut transform = a2fmt::math::Matrix34::IDENTITY;
            transform.m[11] = z;
            Node { node_type: 0, name: name.into(), parent_name: String::new(), parent: None, children: Vec::new(), transform, kind: NodeKind::Null }
        };
        let model = Sod {
            container: Container::Storm3D,
            version: 1.93,
            texture_materials: Vec::new(),
            lighting_materials: Vec::new(),
            nodes: vec![node("HP01", 10.0), node("other", 0.0), node("hp01", 30.0)],
            channels: Vec::new(),
            anim_refs: Vec::new(),
        };
        let mut yard = UnitDef::new("yard", "shipyard");
        yard.raw = std::sync::Arc::new(sta_odf::resolve("yard", &mut |_| Some("buildHardpoint = \"hp01\"\n".into())).unwrap());
        for profile in Profile::ALL {
            let z = if profile == Profile::Native { 10 } else { 30 };
            assert_eq!(launch_point(&yard, Some(&model), profile).offset.1, Fixed::from_int(z), "{profile:?}");
            assert_eq!(attachment_node(&model, "Hp01", profile), Some(if profile == Profile::Native { 0 } else { 2 }), "{profile:?}");
            assert_eq!(attachment_node(&model, "none", profile), None);
        }
    }
}
