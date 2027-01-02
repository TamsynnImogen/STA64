//! RND-37: the Armada I selection marker, a flat reticle under a selected or hovered unit.
//!
//! Rules (evidence grades in brackets; "static" is read from the Armada I executable):
//! - Art: the sprite `selectionCircle` of `sprites/gui_global.spr`, through the mounted VFS, so a mod
//!   that redefines the sprite or its texture changes the marker [read from data]. The engine looks
//!   up `selectionCircle` and `selectionBillboard` by name when it builds its GUI sprite set
//!   [static]; the sprite's material is additive (`add_nomipf`) [read from data].
//! - When: for every unit that is selected, and for the unit under the cursor. One marker per unit, so a
//!   group gets one each [static]. The engine's per-object test also has three further conditions whose
//!   meaning is not established (alive, visible, not hidden are the plainest reading); the routine
//!   compares neither owner nor relation, so no relation is excluded [static, not measured in play].
//! - Size and place: a square of side twice the unit's radius, lying in the horizontal plane through
//!   the unit's position lowered by one radius, axis-aligned in the world (it does not turn with the
//!   ship), no animation [static]. STA64 takes the radius from [`SelectRadius`]; whether that equals the
//!   engine's radius field is not measured.
//! - Colour: the engine hands the sprite a four-float colour taken from the object; which field it is
//!   was not established, and the frame shows the texture's own grey, so no tint is applied
//!   [not measured: other relations or states may tint it].
//! - Depth: drawn additive, depth-tested and not writing depth [not measured; the frame shows it under
//!   the ship].
//! - Not drawn: the engine's second branch (camera-facing `selectionBillboard`, taken on one value of its render
//!   mode) [static; when that mode applies is not measured].
//!
//! The Fleet Operations games ([`fleet_ops_look`]) show their bracket instead, on the hovered unit only, selected or
//! not; a selected unit has its status bars alone [Fleet Operations 4 and Roots: measured at the default options; 3.x:
//! inferred, its data holds the same models]. Rules:
//! - Art: the sprite node of the model `select_<race>` of the local player's race, else of `select`, looked up in the
//!   sprite tables, all through the mounted VFS, so a mod's own files change it [hook, static; the art: measured]. It is
//!   the sprite [`SPRITE`] above when the install has no such model.
//! - Size: the engine's selection effect: the unit's shield semi-axis with its minimum, times the fit and a craft's
//!   `shieldScale` (Roots only), over the model's radius ([`Bracket`]) [static; measured on a station and a small ship].
//!   The effect draws the model twice, the second time at the outer factor of the selection bubble [static], but only
//!   the first shows [measured]: it writes depth over its whole square, which covers the larger one's lines [inferred].
//! - Place: centred on the shield, facing the camera [the sprite's own flag: read from data; measured from three
//!   heights]. The parts of the hull nearer to the camera than that plane cover it [measured].
//!
//! The `SELECTION_CIRCLE_*` keys of `RTS_CFG.h` are parsed by the engine but their values are never read
//! [static], so they are not honoured here. Active under the Armada I and the Fleet Operations / Roots presentations.

use bevy::image::CompressedImageFormats;
use bevy::math::Affine2;
use bevy::prelude::*;
use sta_assets::spr_anim::SpriteBlend;

use super::readout::fleet_ops_look;
use crate::render::gui_sprites::{self, GuiImageSampling, GuiSprites};
use crate::shared::ui_profile::UiProfile;
use crate::shared::mounted::Mounted;

/// Name of the marker sprite in the global GUI sprite table.
pub const SPRITE: &str = "selectionCircle";

/// The marker's art, when the Armada I or the Fleet Operations presentation is on and the install defines it.
#[derive(Resource, Default)]
pub struct MarkerArt {
    pub art: Option<Art>,
    tried_for_mount: bool,
    /// The race the bracket was looked up for (`None` outside the Fleet Operations look).
    bracket_for: Option<String>,
    /// The race's table the art was looked up with ([`gui_sprites::skin_path`]): another one reads again.
    table: Option<String>,
}

#[derive(Clone)]
pub struct Art {
    /// The one untinted material every marker shares.
    pub material: Handle<StandardMaterial>,
    /// The Fleet Operations bracket's shape; `None` for the flat reticle.
    pub bracket: Option<Bracket>,
}

/// The Fleet Operations bracket: the sprite's half size for a selection model scaled by 1, and that model's bounding radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bracket {
    pub half: Vec2,
    pub radius: f32,
}

impl Bracket {
    /// The bracket's size on a unit with these shield semi-axes (their minimum applied) and this `shieldScale`. The
    /// engine scales a sprite by the model's scale along x only (read from the executable, static).
    pub fn size(&self, axes: Vec3, shield_scale: f32) -> Vec2 {
        let scale = super::bubble::inner_scale(axes, self.radius).x * shield_scale;
        self.half * 2.0 * scale
    }
}

/// A marker quad under unit root `ChildOf`.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub enum Marker {
    /// Flat in the world, one `radius` below the unit and twice as wide.
    Ground { radius: f32 },
    /// Facing the camera at `centre` (the unit root's space), `size` wide and high.
    Camera { centre: Vec3, size: Vec2 },
}

/// Armada I (the flat reticle) and the Fleet Operations games (their bracket).
pub(super) fn wanted(profile: Option<&UiProfile>) -> bool {
    profile == Some(&UiProfile::Armada1) || fleet_ops_look(profile)
}

/// UV transform for a pixel rectangle `[min, max]` of an image of `size`.
pub(super) fn uv_of(rect: Rect, size: UVec2) -> Affine2 {
    let (w, h) = (size.x as f32, size.y as f32);
    Affine2 { matrix2: Mat2::from_diagonal(Vec2::new(rect.width() / w, rect.height() / h)), translation: Vec2::new(rect.min.x / w, rect.min.y / h) }
}

#[allow(clippy::type_complexity)]
pub(super) fn load_art(
    mut art: ResMut<MarkerArt>,
    profile: Option<Res<UiProfile>>,
    mounted: Option<Res<Mounted>>,
    images: Option<ResMut<Assets<Image>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    (race, tables, skin): (Option<Res<crate::shared::local_player::LocalRace>>, Option<Res<crate::render::sprites::SpriteTables>>, Option<Res<gui_sprites::GuiSkin>>),
) {
    // The mark is looked up in the interface's list: the race's table first (see [`gui_sprites::InterfaceTables`]).
    let table = gui_sprites::skin_path(skin.as_deref());
    let on = wanted(profile.as_deref());
    let bracket_for = fleet_ops_look(profile.as_deref()).then(|| race.map_or(String::new(), |r| r.name.clone()));
    let (Some(mounted), Some(mut images), Some(mut materials)) = (mounted, images, materials) else {
        if art.art.is_some() {
            art.art = None;
        }
        return;
    };
    if !on {
        if art.art.is_some() || art.tried_for_mount {
            art.art = None;
            art.tried_for_mount = false;
        }
        return;
    }
    if mounted.is_changed() || art.bracket_for != bracket_for || art.table != table {
        art.tried_for_mount = false;
    }
    if art.tried_for_mount {
        return;
    }
    art.tried_for_mount = true;
    art.bracket_for = bracket_for;
    art.table = table;
    if let (Some(race), Some(tables)) = (&art.bracket_for, &tables)
        && let Some(bracket) = load_bracket(&mounted.0, &tables.0, race, &mut images, &mut materials)
    {
        art.art = Some(bracket);
        return;
    }
    let table = gui_sprites::InterfaceTables::read(&mounted.0, art.table.as_deref());
    art.art = table.sprite(SPRITE).and_then(|sprite| {
        let mut cache = GuiSprites::default();
        let (image, size) = gui_sprites::page(sprite, GuiImageSampling::Linear, &mounted.0, &mut cache, &mut images, CompressedImageFormats::empty())?;
        fix_alpha(&mut images, &image, SpriteBlend::Add);
        let rect = gui_sprites::crop(sprite, size)?;
        let uv = uv_of(rect, size);
        let material = materials.add(material(&image, uv));
        Some(Art { material, bracket: None })
    });
}

/// The bracket of `race`'s selection model, else of the plain one.
fn load_bracket(
    vfs: &sta_vfs::Vfs,
    tables: &sta_assets::a2fmt::spr::SpriteTable,
    race: &str,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
) -> Option<Art> {
    // Lookup names of the selection models (the plain one read from the executable, the race's from the hook; static).
    let named = (!race.is_empty()).then(|| format!("select_{race}"));
    let (path, format) = named.iter().map(String::as_str).chain(["select"]).find_map(|name| sta_assets::find_model(vfs, name))?;
    let model = sta_assets::load_model(vfs, &path, format).map_err(|e| warn!("{e}")).ok()?;
    let (def, bracket) = bracket_of(&model, tables)?;
    let sprite = tables.sprite(&def.sprite)?;
    let mut cache = GuiSprites::default();
    let (image, _) = gui_sprites::page(sprite, GuiImageSampling::Linear, vfs, &mut cache, images, CompressedImageFormats::empty())?;
    let blend = sta_assets::spr_anim::sprite_blend(&sprite.material);
    fix_alpha(images, &image, blend);
    let material = materials.add(StandardMaterial {
        base_color: Color::srgb(def.colour[0], def.colour[1], def.colour[2]),
        // The original draws the page's rows upwards here (measured: the frame's lettering reads upright).
        uv_transform: flipped(crate::render::sprites::uv_affine(sta_assets::spr_anim::sprite_uv(tables, sprite, 0.0))),
        alpha_mode: crate::render::sprites::alpha_mode(blend),
        ..material(&image, Affine2::IDENTITY)
    });
    Some(Art { material, bracket: Some(bracket) })
}

/// Give a marker's own page the alpha its blend draws it with, where the page's is not that.
fn fix_alpha(images: &mut Assets<Image>, page: &Handle<Image>, blend: SpriteBlend) {
    let alpha = blend.texel_alpha();
    if alpha != sta_assets::spr_anim::TexelAlpha::Kept
        && let Some(mut picture) = images.get_mut(page)
    {
        crate::render::textures::set_alpha(&mut picture, alpha);
    }
}

/// `uv` with its rows upside down.
fn flipped(uv: Affine2) -> Affine2 {
    uv * Affine2::from_scale_angle_translation(Vec2::new(1.0, -1.0), 0.0, Vec2::new(0.0, 1.0))
}

/// The first sprite node of a selection model that the tables define, and its shape. The model's bounding radius is that
/// sprite's half diagonal: a sprite is not scaled by the model, and the shipped models hold one sprite at the origin.
fn bracket_of<'a>(model: &sta_assets::model::Model, tables: &'a sta_assets::a2fmt::spr::SpriteTable) -> Option<(&'a sta_assets::a2fmt::spr::SpriteNodeDef, Bracket)> {
    model.nodes.iter().filter(|n| matches!(n.kind, sta_assets::model::NodeKind::Sprite)).find_map(|n| {
        let def = tables.sprite_node(n.sprite_node_id())?;
        // A billboard's size is its half extent, a flat sprite's its full one.
        let half = Vec2::from(def.size) * if def.billboard { 1.0 } else { 0.5 };
        let radius = half.length();
        (radius.is_finite() && radius > 0.0).then_some((def, Bracket { half, radius }))
    })
}

fn material(image: &Handle<Image>, uv: Affine2) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(image.clone()),
        uv_transform: uv,
        unlit: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Add,
        ..default()
    }
}

/// Keep each reticle axis-aligned in the world, one radius below its unit, and each bracket facing the camera.
pub(super) fn orient(
    parents: Query<&Transform, Without<Marker>>,
    camera: Query<&Transform, (crate::shared::camera::MainCamera, Without<Marker>)>,
    mut markers: Query<(&Marker, &ChildOf, &mut Transform)>,
) {
    for (m, p, mut tf) in &mut markers {
        let Ok(parent) = parents.get(p.parent()) else { continue };
        let inverse = parent.rotation.inverse();
        let next = match *m {
            Marker::Ground { radius } => Transform {
                translation: inverse * Vec3::new(0.0, -radius, 0.0),
                rotation: inverse * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                scale: Vec3::new(2.0 * radius, 2.0 * radius, 1.0),
            },
            Marker::Camera { centre, size } => Transform {
                translation: centre,
                rotation: inverse * camera.single().map_or(Quat::IDENTITY, |c| c.rotation),
                scale: size.extend(1.0),
            },
        };
        if *tf != next {
            *tf = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_is_for_the_armada_one_and_fleet_operations_presentations_only() {
        assert!(wanted(Some(&UiProfile::Armada1)));
        assert!(wanted(Some(&UiProfile::FleetOps)));
        assert!(!wanted(Some(&UiProfile::Armada2)));
        assert!(!wanted(Some(&UiProfile::Lcars)));
        assert!(!wanted(None));
    }

    #[test]
    fn uv_maps_the_sprite_rectangle() {
        let full = uv_of(Rect::new(0.0, 0.0, 128.0, 128.0), UVec2::splat(128));
        assert_eq!(full.transform_point2(Vec2::new(0.25, 0.75)), Vec2::new(0.25, 0.75));
        let quarter = uv_of(Rect::new(64.0, 0.0, 128.0, 64.0), UVec2::splat(128));
        assert_eq!(quarter.transform_point2(Vec2::new(0.0, 0.0)), Vec2::new(0.5, 0.0));
        assert_eq!(quarter.transform_point2(Vec2::new(1.0, 1.0)), Vec2::new(1.0, 0.5));
    }

    #[test]
    fn marker_stays_flat_and_world_aligned_under_a_turning_unit() {
        let mut app = App::new();
        let root = app.world_mut().spawn(Transform::from_rotation(Quat::from_rotation_y(0.7) * Quat::from_rotation_z(0.3))).id();
        let m = app.world_mut().spawn((Marker::Ground { radius: 10.0 }, ChildOf(root), Transform::default())).id();
        app.add_systems(Update, orient);
        app.update();
        let parent = *app.world().get::<Transform>(root).unwrap();
        let local = *app.world().get::<Transform>(m).unwrap();
        let world = parent * local;
        assert!((world.translation - Vec3::new(0.0, -10.0, 0.0)).length() < 1e-4, "one radius below the unit");
        assert!((world.rotation * Vec3::Z - Vec3::Y).length() < 1e-4, "faces up in the world");
        assert_eq!(local.scale, Vec3::new(20.0, 20.0, 1.0));
    }

    #[test]
    fn a_bracket_faces_the_camera_whatever_the_unit_s_heading() {
        let mut app = App::new();
        let turned = Quat::from_rotation_y(1.1) * Quat::from_rotation_x(-0.8);
        app.world_mut().spawn((Camera3d::default(), Transform::from_xyz(0.0, 50.0, 80.0).with_rotation(turned)));
        let root = app.world_mut().spawn(Transform::from_rotation(Quat::from_rotation_y(0.7))).id();
        let m = app.world_mut().spawn((Marker::Camera { centre: Vec3::new(0.0, 2.0, 0.0), size: Vec2::new(30.0, 20.0) }, ChildOf(root), Transform::default())).id();
        app.add_systems(Update, orient);
        app.update();
        let world = *app.world().get::<Transform>(root).unwrap() * *app.world().get::<Transform>(m).unwrap();
        assert!((world.rotation * Vec3::Z - turned * Vec3::Z).length() < 1e-4);
        assert!((world.rotation * Vec3::Y - turned * Vec3::Y).length() < 1e-4);
        assert_eq!(world.scale, Vec3::new(30.0, 20.0, 1.0));
    }

    #[test]
    fn the_bracket_s_size_is_the_selection_effect_s_times_the_shield_scale() {
        // A square sprite of half size 6: the model's radius is its half diagonal.
        let bracket = Bracket { half: Vec2::splat(6.0), radius: 72.0f32.sqrt() };
        let axes = Vec3::new(40.0, 20.0, 60.0);
        let one = bracket.size(axes, 1.0);
        let want = 2.0 * 40.0 * super::super::bubble::FIT / 2.0f32.sqrt();
        assert!((one - Vec2::splat(want)).length() < 1e-3, "{one} {want}");
        assert!((bracket.size(axes, 2.0) - one * 2.0).length() < 1e-3);
        assert!((bracket.size(axes, 0.5) - one * 0.5).length() < 1e-3);
    }

    #[test]
    fn the_bracket_s_art_is_the_selection_model_s_sprite() {
        use sta_assets::model::{Model, Node, NodeKind};
        let tables = sta_assets::a2fmt::spr::SpriteTable::parse(b"sprite_table\nframeart framepage 0 0 64 64\n@sprite_node myframe frameart const (6,6) (1,1,1) billboard\n@sprite_node flatframe frameart const (6,8) (1,1,1)\n");
        let node = |name: &str, kind| Node { name: name.into(), parent: None, children: Vec::new(), transform: sta_assets::a2fmt::math::Matrix34::IDENTITY, kind };
        let model = |nodes| Model { format: sta_assets::model::SourceFormat::Sod, version: 0.0, materials: Vec::new(), nodes, channels: Vec::new(), flipbooks: Vec::new(), warnings: Vec::new(), pbr: None };
        let of = |nodes| bracket_of(&model(nodes), &tables).map(|b| b.1);
        assert_eq!(of(vec![node("root", NodeKind::Null), node("myframe", NodeKind::Sprite)]), Some(Bracket { half: Vec2::splat(6.0), radius: Vec2::splat(6.0).length() }));
        assert_eq!(of(vec![node("flatframe", NodeKind::Sprite)]), Some(Bracket { half: Vec2::new(3.0, 4.0), radius: 5.0 }));
        assert_eq!(of(vec![node("unknown", NodeKind::Sprite), node("myframe", NodeKind::Null)]), None);
        // The page's last row is drawn at the top.
        let uv = flipped(crate::render::sprites::uv_affine([0.5, 0.0, 0.5, 0.5]));
        assert_eq!((uv.transform_point2(Vec2::ZERO), uv.transform_point2(Vec2::ONE)), (Vec2::new(0.5, 0.5), Vec2::new(1.0, 0.0)));
    }
}
