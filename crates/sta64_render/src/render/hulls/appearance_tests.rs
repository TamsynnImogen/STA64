//! Headless integration of appearance's private StandardMaterial with the hull
//! material adapter. All files and image pixels are synthetic.

use super::*;
use crate::app::AppState;
use crate::clock::AnimClock;
use crate::render::appearance::{AppearancePlugin, ModelInstance, ModelNode, ModelPart, PrivateMaterial};
use crate::render::model_scene::TeamPart;
use crate::render::textures::TextureCache;
use crate::render::units::{HullShare, TeamColour};
use crate::sim_link::{ContentRes, SimEntity, SimLink};
use crate::shared::mounted::Mounted;
use sta_assets::model::{Group, Maps, Mesh as SourceMesh, Model, Node, NodeKind, SourceFormat};
use sta_content::{ContentDb, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId};
use sta_sim::{
    command::{Command, LocalRouter},
    source::WorldSource,
    view::{TickOutput, UnitFlags, UnitView, WorldView},
};
use std::{path::PathBuf, sync::Arc};

struct Views(Arc<WorldView>);
impl WorldSource for Views {
    sta_sim::stateless_source!();
    fn step(&mut self, _: &[Command]) -> TickOutput {
        TickOutput {
            view: self.0.clone(),
            events: Vec::new(),
        }
    }
    fn view(&self) -> Arc<WorldView> {
        self.0.clone()
    }
}

struct Install(PathBuf);
impl Install {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "sta64_hull_appearance_{}_{}",
            std::process::id(),
            std::thread::current()
                .name()
                .unwrap_or("test")
                .bytes()
                .fold(0_u64, |hash, byte| hash
                    .wrapping_mul(131)
                    .wrapping_add(u64::from(byte)))
        ));
        let write = |name: &str, data: &[u8]| {
            let path = root.join("Data").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, data).unwrap();
        };
        write(
            "odf/other/races.odf",
            b"numberOfRaces = 3\nrace0 = \"alpha.odf\"\nrace1 = \"beta.odf\"\nrace2 = \"gamma.odf\"\n",
        );
        write(
            "odf/other/alpha.odf",
            b"name = \"alphaNode\"\ninstantActionSlot = 0\nfactionTextureSuffix = \"_a\"\n",
        );
        write(
            "odf/other/beta.odf",
            b"name = \"betaNode\"\ninstantActionSlot = 1\nfactionTextureSuffix = \"_b\"\n",
        );
        write(
            "odf/other/gamma.odf",
            b"name = \"gammaNode\"\ninstantActionSlot = 2\n",
        );
        // The mod declares the specular convention; the base map is (10, 20, 30), beta's (200, 100, 50).
        write("ART_CFG.h", b"#define A2FO_SPECULAR_SUFFIX \"_specular\"\n");
        let texel = |r: u8, g: u8, b: u8| {
            let mut t = vec![0u8; 18];
            t[2] = 2;
            t[12] = 1;
            t[14] = 1;
            t[16] = 24;
            t[17] = 0x20;
            t.extend_from_slice(&[b, g, r]);
            t
        };
        write("Textures/RGB/paint_specular.tga", &texel(10, 20, 30));
        write("Textures/RGB/paint_specular_b.tga", &texel(200, 100, 50));
        let mut tga = vec![0u8; 18];
        tga[2] = 2;
        tga[12] = 1;
        tga[14] = 1;
        tga[16] = 24;
        tga[17] = 0x20;
        tga.extend_from_slice(&[0, 0, 255]);
        write("Textures/RGB/paint_a.tga", &tga);
        write("Textures/RGB/paint_b.tga", &tga);
        write("Textures/RGB/glow_b.tga", &tga);
        write("Textures/RGB/spec_b.tga", &tga);
        Self(root)
    }
    fn mount(&self) -> Mounted {
        Mounted(sta_vfs::Vfs::mount_install(&self.0, None).unwrap())
    }
}
impl Drop for Install {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn view(owner: u8) -> WorldView {
    let mut view = WorldView::default();
    view.units.push(UnitView {
        id: EntityId(1),
        def: sta_core::ContentKey::NONE,
        owner: PlayerId(owner),
        pos: sta_core::Vec3::ZERO,
        heading: (Fixed::ZERO, Fixed::ONE),
        speed: Fixed::ZERO,
        hull: [Fixed::from_int(100); 2],
        shields: [[Fixed::ZERO; 2]; 4],
        flags: UnitFlags::default(),
        progress: None,
        crew: None,
        energy: None,
        autonomy: None,
    });
    view.appearance.factions = vec![(PlayerId(0), "alpha".into()), (PlayerId(1), "beta".into()), (PlayerId(2), "gamma".into())];
    view
}

fn model(auxiliary_maps: bool) -> Arc<Model> {
    Arc::new(Model {
        format: SourceFormat::M3d,
        version: 2.0,
        materials: Vec::new(),
        nodes: vec![Node {
            name: "hull".into(),
            parent: None,
            children: Vec::new(),
            transform: sta_assets::a2fmt::Matrix34::IDENTITY,
            kind: NodeKind::Mesh(SourceMesh {
                positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                uvs: vec![[0.0, 0.0]; 3],
                two_sided: false,
                flags: 0,
                groups: vec![Group {
                    material: "team_plain".into(),
                    blend: "default".into(),
                    maps: Maps {
                        diffuse: Some("paint".into()),
                        glow: auxiliary_maps.then(|| "glow".into()),
                        specular: auxiliary_maps.then(|| "spec".into()),
                        ..Default::default()
                    },
                    faces: vec![[(0, 0), (1, 1), (2, 2)]],
                }],
            }),
        }],
        channels: Vec::new(),
        flipbooks: Vec::new(),
        warnings: Vec::new(),
        pbr: None,
    })
}

#[test]
fn private_faction_material_converts_before_hull_apply_and_follows_capture() {
    run_capture_test(false);
}

#[test]
fn captured_auxiliary_faction_maps_switch_back_to_standard_and_restore_hull() {
    run_capture_test(true);
}

fn run_capture_test(auxiliary_maps: bool) {
    let install = Install::new();
    let mut def = UnitDef::new("synthetic", "craft");
    def.model = "synthetic".into();
    let db = ContentDb::builder().unit(def).build().unwrap();
    let key = db.key("synthetic").unwrap();
    let definition = db.unit(key).unwrap().clone();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin));
    app.init_state::<AppState>();
    app.insert_resource(AnimClock::default());
    app.insert_resource(install.mount());
    app.insert_resource(ContentRes(Arc::new(db)));
    app.insert_resource(SimLink::new(
        Box::new(Views(Arc::new(view(0)))),
        Box::new(LocalRouter::new()),
        PlayerId(0),
    ));
    app.init_resource::<Assets<StandardMaterial>>();
    app.init_resource::<Assets<HullMaterial>>();
    app.init_resource::<Assets<Image>>();
    app.init_resource::<Assets<Mesh>>();
    app.init_resource::<TextureCache>();
    app.init_resource::<HullMaterials>();
    app.init_resource::<HullView>();
    app.init_resource::<HullLighting>();
    app.add_message::<AssetEvent<StandardMaterial>>();
    app.add_plugins(AppearancePlugin);
    app.add_systems(Update, (apply.in_set(HullApply), follow_source).chain());
    if auxiliary_maps {
        app.world_mut().resource_mut::<HullView>().set_stock(true);
    }

    let normal = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::default());
    let base = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            normal_map_texture: Some(normal.clone()),
            ..default()
        });
    let root = app
        .world_mut()
        .spawn((
            SimEntity(EntityId(1)),
            ModelInstance::new(key, model(auxiliary_maps), 1.0, &definition),
            HullShare(1.0),
            TeamColour(Color::srgb(0.8, 0.4, 0.2)),
        ))
        .id();
    let node = app
        .world_mut()
        .spawn((
            ModelNode { root, index: 0 },
            Name::new("hull"),
            Transform::IDENTITY,
            Visibility::Inherited,
            ChildOf(root),
        ))
        .id();
    let part = app
        .world_mut()
        .spawn((
            ModelPart {
                node: 0,
                group: 0,
                base,
            },
            TeamPart,
            HullPart {
                stock: auxiliary_maps.then_some(crate::render::stock::hulls::StockLight {
                    ambient: [0.5; 3],
                    diffuse: [0.9, 0.8, 0.7],
                    specular: [0.2; 3],
                    power: 40.0,
                    model: 1,
                }),
                ..default()
            },
            MeshMaterial3d(Handle::<StandardMaterial>::default()),
            Transform::IDENTITY,
            ChildOf(node),
        ))
        .id();
    // The part must initially carry its actual base handle before sync clones it.
    let base_handle = app.world().get::<ModelPart>(part).unwrap().base.clone();
    app.world_mut()
        .entity_mut(part)
        .insert(MeshMaterial3d(base_handle));
    app.update();
    let private = app
        .world()
        .get::<PrivateMaterial>(part)
        .expect("appearance made a private material")
        .handle
        .clone();
    let source = app
        .world()
        .get::<HullSource>(part)
        .expect("same-frame hull conversion");
    assert_eq!(source.source, private);
    let hull_handle = source.hull.clone();
    assert!(
        app.world()
            .get::<MeshMaterial3d<HullMaterial>>(part)
            .is_some()
    );
    let first = app
        .world()
        .resource::<Assets<HullMaterial>>()
        .get(&hull_handle)
        .unwrap();
    let first_texture = first.texture.clone();
    assert!(first_texture.is_some());
    assert_eq!(first.normal.as_ref(), Some(&normal));
    let alpha_texture = first_texture.clone();
    let alpha = app
        .world()
        .resource::<Assets<StandardMaterial>>()
        .get(&private)
        .unwrap();
    assert!(alpha.emissive_texture.is_none());
    assert!(alpha.metallic_roughness_texture.is_none());

    app.world_mut()
        .resource_mut::<SimLink>()
        .feed(Arc::new(view(1)));
    app.world_mut()
        .entity_mut(root)
        .insert(TeamColour(Color::srgb(0.1, 0.7, 0.9)));
    app.update();
    let standard = app
        .world()
        .resource::<Assets<StandardMaterial>>()
        .get(&private)
        .unwrap();
    let beta_texture = standard.base_color_texture.clone();
    assert!(beta_texture.is_some() && beta_texture != first_texture);
    let beta_glow = standard.emissive_texture.clone();
    let beta_specular = standard.metallic_roughness_texture.clone();
    if auxiliary_maps {
        assert!(beta_glow.is_some(), "beta capture loads its glow map");
        assert!(
            beta_specular.is_some(),
            "beta capture loads its specular map"
        );
        assert_eq!(standard.emissive, LinearRgba::WHITE);
        assert_eq!(standard.perceptual_roughness, 1.0);
        assert_eq!(standard.normal_map_texture.as_ref(), Some(&normal));
        assert!(app.world().get::<HullSource>(part).is_none());
        assert!(
            app.world()
                .get::<MeshMaterial3d<StandardMaterial>>(part)
                .is_some()
        );
        assert!(
            app.world()
                .get::<MeshMaterial3d<HullMaterial>>(part)
                .is_none()
        );

        // Capturing alpha removes both faction-only maps and makes this same
        // private material eligible for hull conversion in the capture frame.
        app.world_mut()
            .resource_mut::<SimLink>()
            .feed(Arc::new(view(0)));
        app.world_mut()
            .entity_mut(root)
            .insert(TeamColour(Color::srgb(0.8, 0.4, 0.2)));
        app.update();
        let alpha = app
            .world()
            .resource::<Assets<StandardMaterial>>()
            .get(&private)
            .unwrap();
        assert!(alpha.emissive_texture.is_none());
        assert!(alpha.metallic_roughness_texture.is_none());
        assert_eq!(alpha.base_color_texture, alpha_texture);
        assert_eq!(alpha.normal_map_texture.as_ref(), Some(&normal));
        assert_eq!(app.world().get::<HullSource>(part).unwrap().source, private);
        assert!(
            app.world()
                .get::<MeshMaterial3d<HullMaterial>>(part)
                .is_some()
        );
        let source = app.world().get::<HullSource>(part).unwrap();
        let restored = app
            .world()
            .resource::<Assets<HullMaterial>>()
            .get(&source.hull)
            .unwrap();
        assert_eq!(restored.params.mamb.w, 1.0);
        assert_eq!(restored.texture, alpha_texture);
        assert_eq!(restored.normal.as_ref(), Some(&normal));
    } else {
        // The declared specular map follows the captured faction and goes back to the base one
        // when the capture returns to a faction with no suffix (no stale faction map).
        let red = |app: &App| {
            let maps = app.world().get::<crate::render::mapped::HullMaps>(part).expect("maps declared");
            let image = app.world().resource::<Assets<Image>>().get(maps.specular.as_ref().expect("specular map")).unwrap();
            image.data.as_ref().unwrap()[0]
        };
        assert_eq!(red(&app), 200, "beta's own map, the faction suffix last");
        app.world_mut().resource_mut::<SimLink>().feed(Arc::new(view(2)));
        app.world_mut().entity_mut(root).insert(TeamColour(Color::srgb(0.3, 0.3, 0.3)));
        app.update();
        assert_eq!(red(&app), 10, "back to no faction: the base map, not beta's");
        app.world_mut().resource_mut::<SimLink>().feed(Arc::new(view(1)));
        app.world_mut().entity_mut(root).insert(TeamColour(Color::srgb(0.1, 0.7, 0.9)));
        app.update();
        assert_eq!(red(&app), 200);
        assert!(beta_glow.is_none());
        assert!(beta_specular.is_none());
        assert_eq!(app.world().get::<HullSource>(part).unwrap().source, private);
        assert_eq!(
            app.world()
                .resource::<Assets<HullMaterial>>()
                .get(&hull_handle)
                .unwrap()
                .texture,
            beta_texture,
            "capture refreshes the cached hull in the same frame"
        );
        // In this minimal app the asset event bridge is explicit; follow_source
        // observes it on the next update, just as the normal AssetPlugin does.
        app.world_mut()
            .write_message(AssetEvent::<StandardMaterial>::Modified { id: private.id() });
        app.update();
        let hull = app
            .world()
            .resource::<Assets<HullMaterial>>()
            .get(&hull_handle)
            .unwrap();
        assert_eq!(hull.texture, beta_texture);
        assert_eq!(hull.normal.as_ref(), Some(&normal));
        let tint = Color::srgb(0.1, 0.7, 0.9).to_linear();
        assert!((hull.params.tint.x - tint.red).abs() < 1e-6);
        assert!((hull.params.tint.y - tint.green).abs() < 1e-6);
        assert!((hull.params.tint.z - tint.blue).abs() < 1e-6);
    }
}

/// A minimal Stock-look app: one camera, one hull part with a lit SOD material of invented values.
fn specular_app() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<Assets<StandardMaterial>>();
    app.init_resource::<Assets<HullMaterial>>();
    app.init_resource::<HullMaterials>();
    app.init_resource::<HullView>();
    app.init_resource::<HullLighting>();
    app.init_resource::<crate::render::profile::ProfileEffects>();
    app.insert_resource(crate::render::profile::RenderProfile::Stock);
    app.world_mut()
        .resource_mut::<crate::render::profile::ProfileEffects>()
        .register_stock(crate::render::profile::Effect::Hulls);
    app.add_systems(Update, (update_view, apply.in_set(HullApply), follow_source).chain());
    app.add_message::<AssetEvent<StandardMaterial>>();
    app.world_mut().spawn((Camera3d::default(), GlobalTransform::default()));
    let base = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    let part = app
        .world_mut()
        .spawn((
            HullPart {
                stock: Some(crate::render::stock::hulls::StockLight {
                    ambient: [0.5; 3],
                    diffuse: [0.9, 0.8, 0.7],
                    specular: [0.2, 0.3, 0.4],
                    power: 40.0,
                    model: 1,
                }),
                ..default()
            },
            MeshMaterial3d(base),
        ))
        .id();
    (app, part)
}

fn content_of(profile: sta_content::Profile) -> ContentRes {
    ContentRes(Arc::new(ContentDb::builder().profile(profile).build().unwrap()))
}

fn specular_of(app: &App, part: Entity) -> Vec4 {
    let hull = &app.world().get::<HullSource>(part).expect("part converted").hull;
    app.world().resource::<Assets<HullMaterial>>().get(hull).unwrap().params.mspc
}

#[test]
fn armada_one_install_draws_no_stock_specular() {
    let (mut app, part) = specular_app();
    app.insert_resource(content_of(sta_content::Profile::Sta1Classic));
    app.update();
    assert_eq!(specular_of(&app, part), Vec4::new(0.0, 0.0, 0.0, 40.0));
}

#[test]
fn other_profiles_draw_no_stock_specular_either() {
    let (mut app, part) = specular_app();
    app.insert_resource(content_of(sta_content::Profile::Sta2Classic));
    app.update();
    assert_eq!(specular_of(&app, part), Vec4::new(0.0, 0.0, 0.0, 40.0));
}

#[test]
fn a_material_built_before_content_arrives_has_no_specular() {
    let (mut app, part) = specular_app();
    app.update();
    assert_eq!(specular_of(&app, part), Vec4::new(0.0, 0.0, 0.0, 40.0));
    app.insert_resource(content_of(sta_content::Profile::Sta1Classic));
    app.update();
    assert_eq!(specular_of(&app, part), Vec4::new(0.0, 0.0, 0.0, 40.0));
}

fn params_of(app: &App, part: Entity) -> HullParams {
    let hull = &app.world().get::<HullSource>(part).expect("part converted").hull;
    app.world().resource::<Assets<HullMaterial>>().get(hull).unwrap().params
}

#[test]
fn every_install_carries_the_scenes_and_the_materials_ambient() {
    for profile in sta_content::Profile::ALL {
        let (mut app, part) = specular_app();
        app.insert_resource(content_of(profile));
        app.insert_resource(GlobalAmbientLight { color: Color::srgb(0.3, 0.2, 0.1), brightness: 250.0, ..default() });
        app.world_mut().spawn((DirectionalLight::default(), GlobalTransform::default(), crate::shared::match_markers::MapLightSource(true)));
        app.update();
        let p = params_of(&app, part);
        assert!((p.amb.truncate() - Vec3::new(0.3, 0.2, 0.1)).abs().max_element() < 1e-5, "{profile:?}");
        assert_eq!((p.mamb, p.nmod.z), (Vec4::new(0.5, 0.5, 0.5, 1.0), 0.0), "{profile:?}");
    }
}

/// A scene with no map sets the ambient light to white for Bevy's renderer: that is no scene ambient (added to the
/// material's it would draw every hull flat), so it takes none; a map view keeps its own ambient.
#[test]
fn a_scene_without_a_map_takes_no_ambient() {
    let cases = [
        (sta_content::Profile::Sta1Classic, false, Vec3::ZERO),
        (sta_content::Profile::Sta1Classic, true, Vec3::ONE),
        (sta_content::Profile::Sta2Classic, false, Vec3::ZERO),
        (sta_content::Profile::Sta2Classic, true, Vec3::ONE),
        (sta_content::Profile::Fo4, false, Vec3::ZERO),
    ];
    for (profile, map_view, want) in cases {
        let (mut app, part) = specular_app();
        app.insert_resource(content_of(profile));
        app.insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 250.0, ..default() });
        let light = app.world_mut().spawn((DirectionalLight::default(), GlobalTransform::default())).id();
        if map_view {
            app.world_mut().entity_mut(light).insert(crate::shared::match_markers::MapLightSource(false));
        }
        app.update();
        assert!((params_of(&app, part).amb.truncate() - want).abs().max_element() < 1e-5, "{profile:?} map view {map_view}");
    }
}

/// The viewer and the menu scene bring an even light of their own: every part takes it, one with relief too. A map's
/// ambient light goes before it, and there a part with relief takes none.
#[test]
fn a_scene_without_a_map_takes_its_neutral_light() {
    for (map_view, want, relief) in [(false, Vec3::splat(0.25), 2.0), (true, Vec3::ONE, 1.0)] {
        let (mut app, part) = specular_app();
        app.insert_resource(content_of(sta_content::Profile::Sta2Classic));
        app.insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 250.0, ..default() });
        app.insert_resource(NeutralLight(0.25));
        let light = app.world_mut().spawn((DirectionalLight::default(), GlobalTransform::default())).id();
        if map_view {
            app.world_mut().entity_mut(light).insert(crate::shared::match_markers::MapLightSource(false));
        }
        app.update();
        assert!((params_of(&app, part).amb.truncate() - want).abs().max_element() < 1e-5, "map view {map_view}");
        let mut p = HullParams { nmod: Vec4::Z, ..default() };
        app.world().resource::<HullView>().write(&mut p);
        assert_eq!(p.nmod.z, relief, "map view {map_view}");
    }
}

/// Counts the changed-material events of one asset type (#1251).
#[derive(Resource, Default)]
struct ModifiedCount(usize);

fn count_modified(mut events: MessageReader<AssetEvent<HullMaterial>>, mut count: ResMut<ModifiedCount>) {
    count.0 += events.read().filter(|e| matches!(e, AssetEvent::Modified { .. })).count();
}

/// Moving the camera rewrites no hull material: the shader reads the eye from the view being drawn (#1251),
/// so a camera move no longer marks every hull material changed and re-prepared on the render thread.
/// The control is a light change, which still rewrites them (so the counter does count).
#[test]
fn moving_the_camera_changes_no_hull_material() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.init_asset::<StandardMaterial>().init_asset::<HullMaterial>().init_asset::<Image>();
    app.init_resource::<HullMaterials>().init_resource::<HullView>().init_resource::<HullLighting>().init_resource::<ModifiedCount>();
    app.add_systems(Update, (update_view, apply.in_set(HullApply), follow_source).chain());
    app.add_systems(PostUpdate, count_modified);
    let camera = app.world_mut().spawn((Camera3d::default(), GlobalTransform::default())).id();
    let light = app.world_mut().spawn((DirectionalLight::default(), GlobalTransform::default())).id();
    let base = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    for _ in 0..3 {
        app.world_mut().spawn((HullPart::default(), MeshMaterial3d(base.clone())));
    }
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(app.world().resource::<Assets<HullMaterial>>().len(), 1, "the parts share one material");
    app.world_mut().resource_mut::<ModifiedCount>().0 = 0;
    for step in 1..=5 {
        app.world_mut().entity_mut(camera).insert(GlobalTransform::from(Transform::from_xyz(40.0 * step as f32, 7.0, -3.0)));
        app.update();
    }
    app.update();
    assert_eq!(app.world().resource::<ModifiedCount>().0, 0, "a camera move marked a hull material changed");
    app.world_mut().entity_mut(light).insert(GlobalTransform::from(Transform::from_xyz(1.0, 2.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y)));
    app.update();
    app.update();
    assert!(app.world().resource::<ModifiedCount>().0 > 0, "a light change should still rewrite the materials");
}

/// Fleet Operations 3 and 4 and Roots with Team Colors off (the default) light a team group in its material's own colours, with no team tint and
/// no ghost team factor; switched on, and in every other game, the team group is drawn as before.
#[test]
fn a_team_group_is_lit_as_its_own_material_while_team_colours_are_off() {
    use crate::shared::settings::Settings;
    use crate::render::stock::hulls::StockLight;
    let own = StockLight { ambient: [0.1, 0.2, 0.3], diffuse: [0.4, 0.5, 0.6], specular: [0.0; 3], power: 1.0, model: 1 };
    for (profile, hides) in [(sta_content::Profile::Fo4, true), (sta_content::Profile::FleetOps4, true), (sta_content::Profile::Fo3, true), (sta_content::Profile::Sta2Classic, false)] {
        let (mut app, part) = specular_app();
        app.world_mut().entity_mut(part).insert(HullPart { stock: Some(own), team: true, team_face: true, ..default() });
        app.insert_resource(content_of(profile));
        app.init_resource::<Settings>();
        let look = |app: &App| {
            let p = params_of(app, part);
            (p.mdif.truncate(), p.mamb.truncate(), p.tint.w)
        };
        let team = (Vec3::ONE, Vec3::ZERO, 1.0);
        app.update();
        assert_eq!(look(&app), if hides { (Vec3::from(own.diffuse), Vec3::from(own.ambient), 0.0) } else { team }, "{profile:?}");
        app.world_mut().resource_mut::<Settings>().team_colors = true;
        app.update();
        assert_eq!(look(&app), team, "{profile:?}: switched on in the running match");
    }
}
