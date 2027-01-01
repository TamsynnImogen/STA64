use super::*;
use sta_assets::a2fmt::Matrix34;
use sta_assets::model::{Group, Maps, Mesh, Node, NodeKind, SourceFormat};

mod gpu;

/// A model of one node per `(blend, quads)`, each quad four corners in order.
fn model(parts: &[(&str, Vec<[[f32; 3]; 4]>)]) -> Model {
    let nodes = parts
        .iter()
        .map(|(blend, quads)| Node {
            name: (*blend).to_owned(),
            parent: None,
            children: vec![],
            transform: Matrix34::IDENTITY,
            kind: NodeKind::Mesh(Mesh {
                positions: quads.concat(),
                uvs: vec![[0.0, 0.0]],
                groups: vec![Group {
                    material: "sky".into(),
                    blend: (*blend).to_owned(),
                    maps: Maps::default(),
                    faces: (0..quads.len() as u32).flat_map(|q| [[0, 1, 2], [0, 2, 3]].map(|f| f.map(|c| (q * 4 + c, 0)))).collect(),
                }],
                two_sided: true,
                flags: 0,
            }),
        })
        .collect();
    Model { format: SourceFormat::Sod, version: 1.6, materials: vec![], nodes, channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None }
}

/// The square of half width `h` at `z`.
fn square(h: f32, z: f32) -> [[f32; 3]; 4] {
    [[-h, -h, z], [h, -h, z], [h, h, z], [-h, h, z]]
}

/// The six faces of the cube of half width `h`.
fn cube(h: f32) -> Vec<[[f32; 3]; 4]> {
    let z = [square(h, -h), square(h, h)];
    let x = z.map(|q| q.map(|[a, b, c]| [c, a, b]));
    let y = z.map(|q| q.map(|[a, b, c]| [b, c, a]));
    [z, x, y].concat()
}

#[test]
fn the_whole_sky_lies_beyond_the_starfield() {
    // A cube's face centres are nearer than any of its vertices.
    let m = model(&[("alphathreshold", cube(400.0)), ("additive", cube(200.0))]);
    let s = scale(&m);
    assert!((s * 200.0 - NEAREST).abs() < 1.0, "{s}");
    assert!(s * 200.0 > STARFIELD_RADIUS);
}

#[test]
fn a_sky_without_faces_keeps_its_size() {
    assert_eq!(scale(&model(&[("additive", vec![])])), 1.0);
}

#[test]
fn a_triangle_beside_the_origin_is_measured_to_its_edge() {
    let d = distance_to_triangle(Vec3::new(3.0, -1.0, 4.0), Vec3::new(3.0, 1.0, 4.0), Vec3::new(9.0, 0.0, 4.0));
    assert!((d - 5.0).abs() < 1e-5, "{d}");
}

#[test]
fn a2_script_background_uses_the_mounted_cube_and_keeps_the_point_stars() {
    let Some(root) = sta_testkit::install(sta_testkit::Kind::StockSecond) else { return };
    let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
    let art = sta_content::layered::cfg_h(&vfs, "ART_CFG.h").unwrap();
    let name = art.raw("STARFIELD_GEOMETRY_NAME").unwrap();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Image>()
        .init_asset::<bevy::prelude::Mesh>()
        .init_asset::<StandardMaterial>()
        .init_resource::<Catalogue>()
        .init_resource::<TextureCache>()
        .init_resource::<PartCache>()
        .insert_resource(SpriteTables(Default::default()))
        .insert_resource(Mounted(vfs))
        .add_message::<SimMsg>()
        .add_systems(Update, apply_script_background);
    let old_cube = app.world_mut().spawn((Sky, BackgroundCube("previous".to_owned()))).id();
    let stars = app.world_mut().spawn(Sky).id();
    let load = |app: &mut App, name: &str| {
        app.world_mut().write_message(SimMsg(SimEvent::Present(Presentation::Call {
            name: "A2.Starfield_Load_Background_Geometry".into(),
            args: vec![Arg::Text(name.to_owned())],
        })));
        app.update();
    };
    load(&mut app, name);
    assert!(app.world().get_entity(old_cube).is_err());
    assert!(app.world().get_entity(stars).is_ok());
    let (replacement, cube, nodes) = app.world_mut().query::<(Entity, &BackgroundCube, &Children)>()
        .single(app.world()).unwrap();
    assert_eq!(cube.0, name.to_ascii_lowercase());
    assert_eq!(nodes.len(), 6);
    let materials = app.world().resource::<Assets<StandardMaterial>>();
    for face in nodes.iter() {
        let material = app.world().get::<MeshMaterial3d<StandardMaterial>>(face).unwrap();
        assert!(materials.get(&material.0).unwrap().base_color_texture.is_some());
    }
    load(&mut app, name);
    load(&mut app, "missing_script_background");
    assert!(app.world().get_entity(replacement).is_ok());
    assert_eq!(app.world_mut().query::<&BackgroundCube>().iter(app.world()).count(), 1);
}

/// The new-background form (the Roots loader's `Map:loadStarfield(model, odf)` with an ODF) loads the same
/// cube; its ODF is the star shell's (`stars::apply_script_stars`).
#[test]
fn the_new_background_form_loads_the_named_cube() {
    let Some(root) = sta_testkit::install(sta_testkit::Kind::StockSecond) else { return };
    let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
    let art = sta_content::layered::cfg_h(&vfs, "ART_CFG.h").unwrap();
    let name = art.raw("STARFIELD_GEOMETRY_NAME").unwrap().to_owned();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Image>()
        .init_asset::<bevy::prelude::Mesh>()
        .init_asset::<StandardMaterial>()
        .init_resource::<Catalogue>()
        .init_resource::<TextureCache>()
        .init_resource::<PartCache>()
        .insert_resource(SpriteTables(Default::default()))
        .insert_resource(Mounted(vfs))
        .add_message::<SimMsg>()
        .add_systems(Update, apply_script_background);
    let old_cube = app.world_mut().spawn((Sky, BackgroundCube("previous".to_owned()))).id();
    app.world_mut().write_message(SimMsg(SimEvent::Present(Presentation::Call {
        name: "A2.Starfield_Load_New_Background_Geometry".into(),
        args: vec![Arg::Text(name.clone()), Arg::Text("invented_stars".into())],
    })));
    app.update();
    assert!(app.world().get_entity(old_cube).is_err());
    let cube = app.world_mut().query::<&BackgroundCube>().single(app.world()).unwrap();
    assert_eq!(cube.0, name.to_ascii_lowercase());
}
