//! A model beam drawn as the ordnance's own model (`shotGeometry`).
//!
//! The rule STA64 follows: the ordnance of a model beam class (the mining beam `minebm`, and in the Armada II family
//! the tractor beam `tractor_bm`, the holding beam `holding_bm` and the hologram generator's `hologenerator`; one
//! routine in stock Armada II, FO 3.x, FO 4 and Roots, untouched by the hooks) names a model (`shotGeometry`); the beam
//! is that model with its origin on the firing point and its +z axis toward the target, scaled by
//! `(radiusScale, radiusScale, length / lengthScale)` (ordnance keys; absent: the class defaults
//! `sta_content::weapon::MODEL_BEAM_DEFAULT_RADIUS_SCALE` and `MODEL_BEAM_DEFAULT_LENGTH_SCALE` in the Armada II
//! family, one elsewhere), re-posed every frame, with no grow, fade or spin of its own (the model's animation and
//! blend are its own). The shape is the model's own, so a beam is a cone where the model is one (grades: the keys and
//! the model reference read from data; the scale rule, the defaults and the classes read from the executable, static;
//! the cone look stated by a player). The tractor beam ends on the target hardpoint its weapon picked (falling back to
//! the target's centre when the model has none); the other model beams end at the target's centre. A model beam ends at
//! once when its target is gone.
//! The tractor and holding beams show at full length for as long as they are on, the hologram generator's for its
//! ordnance's `lifeSpan`.
//!
//! The beam's colour: a group's lighting-material `diffuse` multiplies its texture (`SpawnCtx::diffuse_tint`),
//! as the unlit additive path otherwise drops it. The numbers are gamma-space values, as on the lit hull path,
//! so the material carries their sRGB decode (exact against a gamma-space multiply for a pure power curve,
//! approximate for the sRGB curve and for the additive blend). For a model whose texture is colourless the diffuse is
//! the only colour the data gives (read from data); that the original shows it is stated by a player.
//!
//! The model is loaded and drawn by the same code as a unit's. A weapon whose ordnance has no
//! such model (not installed, or a mod's own) keeps the recipe-drawn ribbon of [`super::weapons`].

use std::collections::HashMap;
use std::sync::Arc;

use bevy::image::CompressedImageFormats;
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use sta_assets::model::Model;
use sta_content::Profile;
use sta_content::weapon::MINING_BEAM_CLASS;

use super::quad::FxQuadMaterial;
use super::weapons::{FxKind, WeaponFx};
use crate::render::model_scene::{self, PartCache, SpawnCtx};
use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
use crate::render::sprites::SpriteTables;
use crate::render::textures::{Loader, TextureCache};
use crate::sim_link::ContentRes;
use crate::shared::mounted::Mounted;

/// The tractor beam's ordnance class: its model beam ends on the target hardpoint its weapon picked, unlike the other
/// model beam classes which end at the target's centre (read from the executable, static).
pub const TRACTOR_BEAM_CLASS: &str = "tractor_bm";

/// A beam entity drawn as its ordnance's model: `radius` is `radiusScale`, `length` is `lengthScale`.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ModelBeam {
    pub radius: f32,
    pub length: f32,
}

/// The transform that puts a beam model's origin at `from`, its +z axis (render space mirrors the
/// model's z, so the entity's -z) toward `to`, scaled `(radius, radius, distance / length)`.
///
/// No clamp, as in the engine's beam draw (read from the executable, static; the Armada II family): a negative `length`
/// gives a negative z scale, the model mirrored and drawn from `from` away from `to`; a negative `radius` turns the
/// model half a turn about the beam. `None` for a `length` or `radius` of zero, or a non-finite scale: nothing is drawn
/// then, and the caller hides the entity rather than pose it at a scale of zero (INTERIM: the engine divides by zero there and what the graphics draw is inferred to
/// be nothing; bench question in docs/todo/odf-rotation-beam-scale.md).
pub fn beam_transform(from: Vec3, to: Vec3, radius: f32, length: f32) -> Option<Transform> {
    let d = to - from;
    let dist = d.length().max(1e-3);
    let z = dist / length;
    if radius == 0.0 || length == 0.0 || !radius.is_finite() || !z.is_finite() {
        return None;
    }
    let up = if (d / dist).dot(Vec3::Y).abs() > 0.999 { Vec3::X } else { Vec3::Y };
    Some(Transform::from_translation(from).looking_to(d / dist, up).with_scale(Vec3::new(radius, radius, z)))
}

/// Whether `def`'s beam is drawn as its ordnance's model under `look`: a model beam class of the content's profile
/// (`sta_content::weapon::MODEL_BEAM_CLASSES`, which [`sta_content::WeaponDef::shot_scale`] marks) whose ordnance names a
/// model (`shotGeometry`; a `Sprite` alone does not make one). The mining beam is drawn so under every look; the
/// tractor, holding and hologram generator beams under the Stock look only (the Remaster look keeps its own cone and
/// beam recipes for them).
pub fn draws_model(look: RenderProfile, def: &sta_content::WeaponDef) -> bool {
    def.shot_scale.is_some()
        && def.look.geometry.as_deref().is_some_and(|g| !g.trim().is_empty())
        && (def.class.0 == MINING_BEAM_CLASS || look == RenderProfile::Stock)
}

/// Whether a model beam whose model names no blend mode is added to the scene ([`additive_if_plain`]) instead of drawn
/// with the material its groups name, where a group that names none is opaque.
fn plain_beam_is_added(profile: Profile) -> bool {
    match profile {
        // Nothing in these engines makes a beam additive (read from the executables, static; not seen on screen).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
        Profile::Sta1Classic => true, // INTERIM: not read there.
        Profile::Native => true, // Ours.
    }
}

/// A model that names no blend mode (the loader gives it `opaque`) becomes additive: the plain model beams of
/// [`plain_beam_is_added`] and the special weapons' fields (`a1`, INTERIM: not established). A model that names a blend on any group keeps every group as loaded, its
/// unnamed groups too (opaque, unlit).
pub(super) fn additive_if_plain(nodes: &mut [sta_assets::model::Node]) {
    use sta_assets::model::NodeKind;
    let named = nodes.iter().any(|n| matches!(&n.kind, NodeKind::Mesh(m) if m.groups.iter().any(|g| g.blend != "opaque")));
    if named {
        return;
    }
    for n in nodes.iter_mut() {
        if let NodeKind::Mesh(m) = &mut n.kind {
            for g in &mut m.groups {
                g.blend = "additive".to_owned();
            }
        }
    }
}

/// The look the shots are drawn in (as `stock_shots::StockShots::look`): the Remaster look's without the profile resources.
pub(super) fn shot_look(profile: Option<&RenderProfile>, effects: Option<&ProfileEffects>) -> RenderProfile {
    match (profile, effects) {
        (Some(p), Some(e)) => e.implementation(*p, Effect::Shots),
        _ => RenderProfile::Refit,
    }
}

/// A beam is drawn unlit. Its additive groups take the hull look under Stock only for the blend (the texture's alpha is
/// ignored), marked `HullPart::effect`, which keeps them out of the ship shadows.
const BEAM_UNLIT: bool = true;

/// The render assets the model beams need exist (not in windowless tests).
pub(super) fn can_attach(
    vfs: Option<Res<Mounted>>,
    tables: Option<Res<SpriteTables>>,
    cache: Option<Res<TextureCache>>,
    parts: Option<Res<PartCache>>,
    meshes: Option<Res<Assets<Mesh>>>,
    materials: Option<Res<Assets<StandardMaterial>>>,
    images: Option<Res<Assets<Image>>>,
) -> bool {
    vfs.is_some() && tables.is_some() && cache.is_some() && parts.is_some() && meshes.is_some() && materials.is_some() && images.is_some()
}

/// The model `name` (a file stem) from the mounted files, with the path it came from; a model that is
/// absent gives `None`, one that fails to load `None` with a warning naming `what`. Shared by the effects
/// that draw an ordnance's or an effect's own model (this beam, the stock shield cap).
pub(super) fn load_named_model(vfs: &sta_vfs::Vfs, name: &str, what: &str) -> Option<(String, Model)> {
    sta_assets::find_model(vfs, name).and_then(|(path, fmt)| match sta_assets::load_model(vfs, &path, fmt) {
        Ok(m) => Some((path, m)),
        Err(err) => {
            warn!("{what} {name}: {err}");
            None
        }
    })
}

/// Models by file stem, loaded once.
#[derive(Default)]
pub(super) struct BeamModels(HashMap<String, Option<(String, Arc<Model>)>>);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn attach_models(
    mut commands: Commands,
    new: Query<(Entity, &WeaponFx), Added<WeaponFx>>,
    all: Query<(Entity, &WeaponFx)>,
    vfs: Res<Mounted>,
    content: Res<ContentRes>,
    tables: Res<SpriteTables>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut cache: ResMut<TextureCache>,
    mut parts: ResMut<PartCache>,
    mut models: Local<BeamModels>,
    (device, profile, effects): (Option<Res<RenderDevice>>, Option<Res<RenderProfile>>, Option<Res<ProfileEffects>>),
) {
    let formats = device.map(|d| CompressedImageFormats::from_features(d.features())).unwrap_or(CompressedImageFormats::BC);
    let look = shot_look(profile.as_deref(), effects.as_deref());
    let added = plain_beam_is_added(content.0.profile());
    // One cache entry per way of drawing a plain model: the next match may run another game's content.
    let way = if added { "added" } else { "own" };
    for (e, fx) in new.iter().filter(|(_, f)| f.kind == FxKind::Beam) {
        let Some(def) = content.0.weapon(fx.weapon) else { continue };
        if !draws_model(look, def) {
            continue;
        }
        let (Some(scale), Some(name)) = (def.shot_scale, def.look.geometry.as_deref()) else { continue };
        let key = name.to_ascii_lowercase().trim_end_matches(".sod").to_owned();
        let found = models
            .0
            .entry(format!("{key}#{way}"))
            .or_insert_with(|| {
                load_named_model(&vfs.0, &key, "beam model").map(|(path, mut m)| {
                    if added {
                        additive_if_plain(&mut m.nodes);
                    }
                    (path, Arc::new(m))
                })
            })
            .clone();
        let Some((path, model)) = found else { continue };
        let mut ctx = SpawnCtx {
            commands: &mut commands,
            meshes: &mut meshes,
            materials: &mut materials,
            textures: Loader { vfs: &vfs.0, cache: &mut cache, images: &mut images, formats },
            team: Color::WHITE,
            borg: false,
            sprites: &tables.0,
            damage: crate::render::model_scene::DamageNodes::LeftOut,
            normal_maps: false,
            parts: Some(&mut parts),
            // Its own cache entry: the tinted parts must not be shared with a plain spawn of the model.
            model_key: format!("{path}#beam-{way}"),
            unlit: BEAM_UNLIT,
            scale: 1.0,
            diffuse_tint: true,
        };
        model_scene::spawn(&mut ctx, &model, e);
        commands
            .entity(e)
            .insert((ModelBeam { radius: scale.radius.to_f32(), length: scale.length.to_f32() }, Visibility::default()))
            .remove::<(Mesh3d, MeshMaterial3d<FxQuadMaterial>)>();
        // The recipe's flares at the ends are not part of the model: the same shot's go.
        for (other, o) in &all {
            if matches!(o.kind, FxKind::Flash | FxKind::Impact) && o.shooter == fx.shooter && o.weapon == fx.weapon && o.fired == fx.fired {
                commands.entity(other).try_despawn();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zero scale draws nothing; a negative length mirrors the model away from the target; a negative radius
    /// rolls it; the scales are not clamped.
    #[test]
    fn a_beam_scale_of_zero_draws_nothing_and_a_negative_one_is_not_clamped() {
        let (from, to) = (Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -100.0));
        assert_eq!(beam_transform(from, to, 2.5, 0.0), None);
        assert_eq!(beam_transform(from, to, 0.0, 5.0), None);
        assert_eq!(beam_transform(from, to, f32::NAN, 5.0), None);
        let tf = beam_transform(from, to, 2.5, -5.0).unwrap();
        assert!((tf.scale - Vec3::new(2.5, 2.5, -20.0)).length() < 1e-4, "{}", tf.scale);
        // Model (0, 0, 5) is (0, 0, -5) in render space; mirrored, it lands behind the firing point.
        let behind = tf.transform_point(Vec3::new(0.0, 0.0, -5.0));
        assert!(behind.z > 0.0, "{behind}");
        let tf = beam_transform(from, to, -2.5, 5.0).unwrap();
        assert!((tf.scale - Vec3::new(-2.5, -2.5, 20.0)).length() < 1e-4, "{}", tf.scale);
    }

    /// A model point at distance `z` along +z lands on the line to the target, scaled.
    #[test]
    fn the_model_runs_from_the_firing_point_to_the_target_scaled() {
        let (from, to) = (Vec3::new(10.0, 4.0, -20.0), Vec3::new(10.0, 4.0, -220.0));
        let tf = beam_transform(from, to, 2.5, 5.0).unwrap();
        // Render space mirrors the model's z: model (0, 0, 5) is (0, 0, -5).
        let far = tf.transform_point(Vec3::new(0.0, 0.0, -5.0));
        assert!((far - to).length() < 1e-3, "{far}");
        // The cross-section scales by `radiusScale`.
        let side = tf.transform_point(Vec3::new(1.0, 0.0, -5.0)) - far;
        assert!((side.length() - 2.5).abs() < 1e-3, "{side}");
        assert!(tf.transform_point(Vec3::ZERO).distance(from) < 1e-4);
    }

    /// The Armada II family draws a beam model with the materials its groups name, a plain one opaque.
    #[test]
    fn no_armada_two_engine_adds_a_plain_beam_model() {
        let added: Vec<Profile> = Profile::ALL.into_iter().filter(|&p| plain_beam_is_added(p)).collect();
        assert_eq!(added.len(), 2, "{added:?}");
        assert!(added.contains(&Profile::Native) && added.contains(&Profile::Sta1Classic), "{added:?}");
    }

    #[test]
    fn a_plain_model_is_drawn_additive_and_one_that_names_a_blend_keeps_it() {
        use sta_assets::model::{Group, Maps, Mesh as M, Node, NodeKind};
        let node = |blend: &str| Node {
            name: "n".into(),
            parent: None,
            children: vec![],
            transform: sta_assets::a2fmt::Matrix34::IDENTITY,
            kind: NodeKind::Mesh(M {
                positions: vec![],
                uvs: vec![],
                groups: vec![Group { material: "m".into(), blend: blend.into(), maps: Maps::default(), faces: vec![] }],
                two_sided: false,
                flags: 0,
            }),
        };
        let blends = |ns: &[Node]| ns.iter().filter_map(|n| match &n.kind { NodeKind::Mesh(m) => Some(m.groups[0].blend.clone()), _ => None }).collect::<Vec<_>>();
        let mut plain = vec![node("opaque"), node("opaque")];
        additive_if_plain(&mut plain);
        assert_eq!(blends(&plain), ["additive", "additive"]);
        let mut named = vec![node("opaque"), node("alpha")];
        additive_if_plain(&mut named);
        assert_eq!(blends(&named), ["opaque", "alpha"]);
    }

    /// An authored one-triangle beam model whose colour lives in its lighting material (the texture is
    /// absent, so white), spawned as `spawn` says; returns the hull parts made and the material colours.
    fn spawn_authored(unlit: bool, diffuse_tint: bool, diffuse: [f32; 3]) -> (usize, Vec<LinearRgba>) {
        let (parts, colours) = spawn_authored_as(sta_assets::model::SourceFormat::M3d, unlit, diffuse_tint, diffuse);
        (parts.len(), colours)
    }

    /// The same, of a model of `format`; returns the hull parts themselves.
    fn spawn_authored_as(format: sta_assets::model::SourceFormat, unlit: bool, diffuse_tint: bool, diffuse: [f32; 3]) -> (Vec<crate::render::hulls::HullPart>, Vec<LinearRgba>) {
        use crate::render::hulls::HullPart;
        use bevy::ecs::world::CommandQueue;
        use bevy::image::CompressedImageFormats;
        use sta_assets::model::{Group, LightingMaterial, Mesh as M, Node, NodeKind};
        let model = Model {
            format,
            version: 2.06,
            materials: vec![LightingMaterial { name: "m".into(), ambient: [0.5; 3], diffuse, specular: [1.0; 3], power: 50.0, model: 0, self_illuminating: false }],
            nodes: vec![Node {
                name: "beam".into(),
                parent: None,
                children: Vec::new(),
                transform: sta_assets::a2fmt::Matrix34::IDENTITY,
                kind: NodeKind::Mesh(M {
                    positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
                    uvs: vec![[0.0, 0.0]; 3],
                    groups: vec![Group { material: "m".into(), blend: "additive".into(), maps: Default::default(), faces: vec![[(0, 0), (1, 1), (2, 2)]] }],
                    two_sided: false,
                    flags: 0,
                }),
            }],
            channels: Vec::new(),
            flipbooks: Vec::new(),
            warnings: Vec::new(),
            pbr: None,
        };
        let table = sta_assets::a2fmt::spr::SpriteTable::parse(b"sprite_table\n@reference=64\n");
        let vfs = sta_vfs::Vfs::default();
        let (mut meshes, mut materials, mut images) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default(), Assets::<Image>::default());
        let mut cache = TextureCache::default();
        let mut world = World::new();
        let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut ctx = SpawnCtx {
                commands: &mut commands,
                meshes: &mut meshes,
                materials: &mut materials,
                textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
                team: Color::WHITE,
                borg: false,
                sprites: &table,
                damage: crate::render::model_scene::DamageNodes::LeftOut,
                normal_maps: false,
                parts: None,
                model_key: "beam".into(),
                unlit,
                scale: 1.0,
                diffuse_tint,
            };
            model_scene::spawn(&mut ctx, &model, root);
        }
        queue.apply(&mut world);
        let hulls = world.query::<&HullPart>().iter(&world).copied().collect();
        (hulls, materials.iter().map(|(_, m)| m.base_color.to_linear()).collect())
    }

    /// A beam's model spawn makes no hull part, so the shadow system adds no caster for it; the same
    /// model spawned the way a unit is does (the test would otherwise prove nothing).
    #[test]
    fn a_beam_model_has_no_hull_part_and_so_casts_no_shadow() {
        assert_eq!(spawn_authored(BEAM_UNLIT, true, [0.2, 0.4, 1.0]).0, 0);
        assert!(spawn_authored(false, false, [0.2, 0.4, 1.0]).0 > 0, "a unit-style spawn of the same model has a hull part");
    }

    /// A SOD beam's additive group takes the hull look for its blend, marked as an effect (no shadow) and flat: white
    /// under the tint its base colour carries, whatever lighting model the file names. An M3D's stays as it was.
    #[test]
    fn a_sod_beam_adds_its_colour_flat_and_is_marked_as_an_effect() {
        use crate::render::hulls::{HullBlend, HullView, hull_material};
        use sta_assets::model::SourceFormat;
        let (parts, colours) = spawn_authored_as(SourceFormat::Sod, BEAM_UNLIT, true, [0.2, 0.4, 1.0]);
        let [part] = parts[..] else { panic!("one hull part, not {parts:?}") };
        assert_eq!((part.effect, part.blend), (true, HullBlend::Add));
        let mut view = HullView::default();
        view.set_stock(true);
        let std = StandardMaterial { base_color: Color::from(colours[0]), alpha_mode: AlphaMode::Add, unlit: true, ..default() };
        let m = hull_material(&std, &part, &view);
        assert_eq!((m.params.cut.w, m.params.mdif), (1.0, Vec4::new(1.0, 1.0, 1.0, 0.0)), "flat, white under the tint");
        let c = Color::srgb(0.2, 0.4, 1.0).to_linear();
        assert_eq!(m.params.tint.truncate(), Vec3::new(c.red, c.green, c.blue));
        let (unit, _) = spawn_authored_as(SourceFormat::Sod, false, false, [0.2, 0.4, 1.0]);
        assert_eq!((unit[0].effect, unit[0].blend), (false, HullBlend::Add), "a unit's part is a hull part");
        let (m3d, _) = spawn_authored_as(SourceFormat::M3d, false, false, [0.2, 0.4, 1.0]);
        assert_eq!(m3d[0].blend, HullBlend::Solid, "an M3D's group keeps Bevy's material");
    }

    /// The colour of a beam whose model carries it in the lighting material reaches the drawn material:
    /// the diffuse, not white. A spawn without the tint stays white (every other model is unchanged).
    #[test]
    fn a_beam_takes_its_colour_from_the_lighting_material_diffuse() {
        let (_, tinted) = spawn_authored(BEAM_UNLIT, true, [0.2, 0.4, 1.0]);
        // The numbers are gamma-space, as on the lit hull path: the material carries their sRGB decode.
        assert_eq!(tinted, vec![Color::srgb(0.2, 0.4, 1.0).to_linear()]);
        assert_ne!(tinted, vec![LinearRgba::new(0.2, 0.4, 1.0, 1.0)], "not read as linear values");
        let (_, plain) = spawn_authored(BEAM_UNLIT, false, [0.2, 0.4, 1.0]);
        assert_eq!(plain, vec![LinearRgba::WHITE]);
    }

    /// The mining beam is its model under every look; the other model beam classes under the Stock look only, and a
    /// weapon without a model beam scale (another class, or a game that does not draw the class so) never.
    #[test]
    fn the_stock_look_draws_every_model_beam_class_and_the_remaster_look_the_mining_beam_only() {
        let def = |class: &str, scaled: bool| {
            let mut d = sta_content::WeaponDef::new("w", class, sta_content::WeaponKind::Beam);
            d.fx = Some("beam.sod".into());
            d.look.geometry = Some("beam.sod".into());
            d.shot_scale = scaled.then_some(sta_content::def::ShotScale { radius: sta_sim::Fixed::ONE, length: sta_sim::Fixed::ONE });
            d
        };
        for class in sta_content::weapon::MODEL_BEAM_CLASSES {
            assert!(draws_model(RenderProfile::Stock, &def(class, true)), "{class}");
            assert_eq!(draws_model(RenderProfile::Refit, &def(class, true)), *class == MINING_BEAM_CLASS, "{class}");
            assert!(!draws_model(RenderProfile::Stock, &def(class, false)), "{class}");
        }
        let mut bare = def("tractor_bm", true);
        bare.look.geometry = None;
        assert!(!draws_model(RenderProfile::Stock, &bare), "no model named, whatever its sprite");
    }

    #[test]
    fn any_direction_and_a_vertical_one_keep_the_end_on_the_target() {
        for to in [Vec3::new(30.0, -40.0, 70.0), Vec3::new(0.0, 90.0, 0.0), Vec3::new(0.0, -90.0, 0.0)] {
            let from = Vec3::new(1.0, 2.0, 3.0);
            let tf = beam_transform(from, to, 7.0, 5.0).unwrap();
            assert!((tf.transform_point(Vec3::new(0.0, 0.0, -5.0)) - to).length() < 1e-3, "{to}");
        }
    }
}
