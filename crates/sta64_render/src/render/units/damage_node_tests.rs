//! What of a craft's `damage`, system, `crew`, `borg` and `hardpoints` nodes is drawn, on an authored model.

use super::*;
use crate::render::construction::{ConstructionPart, ConstructionPreview};
use bevy::asset::AssetPlugin;
use bevy::ecs::system::RunSystemOnce;
use sta_assets::a2fmt::{Matrix34, spr::SpriteTable};
use sta_assets::model::{Group, LightingMaterial, Maps, Mesh as ModelMesh, Node, NodeKind, SourceFormat};
use sta_content::Profile;
use sta_sim::Fixed;
use sta_sim::appearance::{AppearanceView, SystemAppearance};

const ID: EntityId = EntityId(1);
/// Bits of [`SystemsOff`], in the view's order.
const SYSTEMS: [&str; 5] = ["engines", "target", "shields", "life", "sensors"];

/// A one-triangle mesh per name ending in `_mesh`, an empty node for every other.
fn model() -> Model {
    build(&NODES, &[])
}

const NODES: [(&str, Option<usize>); 23] = [
    ("root", None),
    ("hull_mesh", Some(0)),
    ("damage", Some(0)),
    ("pylon_mesh", Some(2)),
    ("engines", Some(2)),
    ("engines_mesh", Some(4)),
    ("target", Some(2)),
    ("target_mesh", Some(6)),
    ("shields", Some(2)),
    ("shields_mesh", Some(8)),
    ("life", Some(2)),
    ("life_mesh", Some(10)),
    ("sensors", Some(2)),
    ("sensors_mesh", Some(12)),
    ("crew", Some(2)),
    ("crew_mesh", Some(14)),
    ("steps", Some(14)),
    ("step_mesh", Some(16)),
    ("borg", Some(2)),
    ("borg_mesh", Some(18)),
    ("hardpoints", Some(0)),
    ("hp01", Some(20)),
    ("hp01_mesh", Some(21)),
];

/// Nodes of (name, parent) with the meshes [`model`] describes; a name of [`SYSTEMS`] or `crew` in `solid` is a mesh as well.
fn build(tree: &[(&str, Option<usize>)], solid: &[&str]) -> Model {
    let mut nodes: Vec<Node> = tree
        .iter()
        .map(|&(name, parent)| Node {
            name: name.into(),
            parent,
            children: Vec::new(),
            transform: Matrix34::IDENTITY,
            kind: if name.ends_with("_mesh") || solid.contains(&name) {
                NodeKind::Mesh(ModelMesh {
                    positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                    uvs: vec![[0.0, 0.0]],
                    groups: vec![Group { material: "plain".into(), blend: "default".into(), maps: Maps::default(), faces: vec![[(0, 0), (1, 0), (2, 0)]] }],
                    two_sided: false,
                    flags: 0,
                })
            } else {
                NodeKind::Null
            },
        })
        .collect();
    for (i, &(_, parent)) in tree.iter().enumerate() {
        if let Some(p) = parent {
            nodes[p].children.push(i);
        }
    }
    Model {
        format: SourceFormat::Sod,
        version: 1.93,
        materials: vec![LightingMaterial { name: "plain".into(), ambient: [0.5; 3], diffuse: [0.3; 3], specular: [0.0; 3], power: 1.0, model: 1, self_illuminating: false }],
        nodes,
        channels: vec![],
        flipbooks: vec![],
        warnings: vec![],
        pbr: None,
    }
}

/// An app whose only class, of `class`, has [`model`].
fn app(profile: Profile, class: &str) -> (App, ContentKey) {
    app_with(profile, class, model())
}

/// As [`app`], with `model`.
fn app_with(profile: Profile, class: &str, model: Model) -> (App, ContentKey) {
    let mut def = sta_content::UnitDef::new("t_craft", class);
    def.model = "t_model".into();
    let db = sta_content::ContentDb::builder().profile(profile).unit(def).build().unwrap();
    let key = db.key("t_craft").unwrap();
    let mut models = UnitModels::default();
    models.models.insert("t_model".into(), Some(CachedUnitModel { path: "t_model".into(), model: Arc::new(model), bounds: None, shield: None }));
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default())
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .insert_resource(Mounted(sta_vfs::Vfs::default()))
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SpriteTables(Arc::new(SpriteTable::default())))
        .init_resource::<crate::render::moons::MoonVariants>()
        .init_resource::<TextureCache>()
        .init_resource::<PartCache>()
        .insert_resource(models)
        .insert_resource(SimLink::new(Box::new(sta_sim::Sim::new(0)), Box::new(sta_sim::command::LocalRouter::new()), PlayerId(0)));
    (app, key)
}

/// The names of the meshes drawn under `root`: spawned, with no hidden node above them.
fn drawn(app: &mut App, root: Entity) -> Vec<String> {
    let world = app.world_mut();
    let mut meshes = world.query_filtered::<(Entity, &Name), With<model_scene::MeshNode>>();
    let mut out: Vec<String> = meshes
        .iter(world)
        .filter(|&(mesh, _)| {
            let mut at = mesh;
            loop {
                if world.get::<Visibility>(at) == Some(&Visibility::Hidden) {
                    return false;
                }
                if at == root {
                    return true;
                }
                let Some(up) = world.get::<ChildOf>(at) else { return false };
                at = up.parent();
            }
        })
        .map(|(_, name)| name.to_string())
        .collect();
    out.sort();
    out
}

/// A view of [`ID`] with the systems of `off` switched off and those of `absent` without hit points (and off).
fn systems(off: u8, absent: u8) -> AppearanceView {
    let row = std::array::from_fn(|i| {
        (absent & (1 << i) == 0).then(|| SystemAppearance { enabled: off & (1 << i) == 0, health: [Fixed::from_int(20); 2] })
    });
    AppearanceView { systems: vec![(ID, row)], absent_off: vec![(ID, absent)], ..AppearanceView::default() }
}

/// The meshes drawn of a finished craft of `class` at `hull` with the systems of `view`.
fn drawn_in_play(profile: Profile, class: &str, hull: f32, view: &AppearanceView) -> Vec<String> {
    drawn_of(app(profile, class), hull, view)
}

/// As [`drawn_in_play`], in an app of [`app_with`].
fn drawn_of((mut app, key): (App, ContentKey), hull: f32, view: &AppearanceView) -> Vec<String> {
    let root = app
        .world_mut()
        .spawn((NeedsModel(key), SimEntity(ID), TeamColour(Color::WHITE), HullShare(hull), SystemsOff(systems_off_bits(view, ID)), Transform::IDENTITY, Visibility::default()))
        .id();
    app.world_mut().run_system_once(attach_models).unwrap();
    app.world_mut().run_system_once(show_damage).unwrap();
    drawn(&mut app, root)
}

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const CLASSES: [&str; 2] = ["craft", "starbase"];

/// Meshes directly under `damage` are drawn at any hull value, with the systems on or off; those of a system
/// node while that system is off; those under `borg` and `hardpoints` never, those under `crew` not with a full one.
#[test]
fn the_damage_node_is_always_drawn_and_its_system_nodes_while_their_system_is_off() {
    for profile in FAMILY {
        for class in CLASSES {
            for hull in [1.0, 0.7, 0.4, 0.1] {
                assert_eq!(drawn_in_play(profile, class, hull, &systems(0, 0)), ["hull_mesh", "pylon_mesh"], "{profile:?} {class} hull {hull}");
                for (i, name) in SYSTEMS.iter().enumerate() {
                    let mut want = vec!["hull_mesh".to_owned(), "pylon_mesh".to_owned(), format!("{name}_mesh")];
                    want.sort();
                    assert_eq!(drawn_in_play(profile, class, hull, &systems(1 << i, 0)), want, "{profile:?} {class} hull {hull}, {name} off");
                }
            }
            let all = drawn_in_play(profile, class, 1.0, &systems(0b1_1111, 0));
            assert_eq!(all.len(), 2 + SYSTEMS.len(), "{profile:?} {class}, every system off: {all:?}");
        }
    }
}

/// A hull part that is itself named after a system, under the root or under `damage`, is drawn with the system on and
/// off, and while the craft is built; what hangs below it follows the system. `crew` the same with a full crew, except
/// in Armada I, which hides the node too.
#[test]
fn a_hull_part_named_after_a_system_is_always_drawn() {
    const ORIGINALS: [Profile; 5] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
    for (i, name) in SYSTEMS.iter().enumerate() {
        for parent in [0, 1] {
            let hull = || build(&[("root", None), ("damage", Some(0)), (name, Some(parent)), ("below_mesh", Some(2))], &[name]);
            for profile in ORIGINALS {
                assert_eq!(drawn_of(app_with(profile, "craft", hull()), 1.0, &systems(0, 0)), [*name], "{profile:?} {name} on");
                let mut want = [*name, "below_mesh"];
                want.sort_unstable();
                assert_eq!(drawn_of(app_with(profile, "craft", hull()), 1.0, &systems(1 << i, 0)), want, "{profile:?} {name} off");
            }
            let (mut app, key) = app_with(Profile::FleetOps4, "craft", hull());
            let root = app.world_mut().spawn((NeedsModel(key), ConstructionPreview(0.5), TeamColour(Color::WHITE), Transform::IDENTITY, Visibility::default())).id();
            app.world_mut().run_system_once(attach_models).unwrap();
            assert_eq!(drawn(&mut app, root), [*name], "{name} in a yard");
            assert_eq!(app.world_mut().query::<&ConstructionPart>().iter(app.world()).count(), 1, "{name} takes part in the build-up");
        }
    }
    let crew = || build(&[("root", None), ("crew", Some(0)), ("below_mesh", Some(1))], &["crew"]);
    for profile in ORIGINALS {
        let want: &[&str] = if profile == Profile::Sta1Classic { &[] } else { &["crew"] };
        assert_eq!(drawn_of(app_with(profile, "craft", crew()), 1.0, &systems(0, 0)), want, "{profile:?} crew");
    }
}

/// A class with no engine and no weapon hit points shows those two nodes from the start, undamaged.
#[test]
fn a_system_without_hit_points_shows_its_node_at_all_times() {
    for profile in FAMILY {
        for class in CLASSES {
            assert_eq!(drawn_in_play(profile, class, 1.0, &systems(0, 0b0_0011)), ["engines_mesh", "hull_mesh", "pylon_mesh", "target_mesh"], "{profile:?} {class}");
        }
    }
}

/// Armada I: the `damage` rule is the same, and the parts of `crew` follow the crew, not the hull.
#[test]
fn armada_one_draws_the_damage_node_and_no_crew_part_by_hull() {
    for class in CLASSES {
        for hull in [1.0, 0.4] {
            assert_eq!(drawn_in_play(Profile::Sta1Classic, class, hull, &systems(0, 0)), ["hull_mesh", "pylon_mesh"], "{class} hull {hull}");
        }
    }
}

/// The hardpoint nodes themselves stay in the tree: shots and docking look them up.
#[test]
fn a_hardpoint_with_a_mesh_keeps_its_node() {
    let (mut app, key) = app(Profile::Sta2Classic, "craft");
    app.world_mut().spawn((NeedsModel(key), SimEntity(ID), TeamColour(Color::WHITE), Transform::IDENTITY, Visibility::default()));
    app.world_mut().run_system_once(attach_models).unwrap();
    let mut names = app.world_mut().query::<&Name>();
    for want in ["hardpoints", "hp01", "hp01_mesh"] {
        assert!(names.iter(app.world()).any(|n| n.as_str() == want), "{want}");
    }
}

/// A hull in a yard and an unfinished station reveal the meshes directly under `damage` with the rest of the
/// hull; the system nodes take no part.
#[test]
fn the_build_up_reveals_the_meshes_directly_under_the_damage_node() {
    for (class, sim_unit) in [("craft", false), ("starbase", true)] {
        let (mut app, key) = app(Profile::Sta2Classic, class);
        let root = app.world_mut().spawn((NeedsModel(key), ConstructionPreview(0.5), TeamColour(Color::WHITE), Transform::IDENTITY, Visibility::default())).id();
        if sim_unit {
            app.world_mut().entity_mut(root).insert((SimEntity(ID), HullShare(0.5), SystemsOff(0)));
        }
        app.world_mut().run_system_once(attach_models).unwrap();
        app.world_mut().run_system_once(show_damage).unwrap();
        assert_eq!(drawn(&mut app, root), ["hull_mesh", "pylon_mesh"], "{class}");
        let world = app.world_mut();
        let mut parts = world.query::<(&ConstructionPart, &ChildOf)>();
        let totals: Vec<_> = parts
            .iter(world)
            .filter(|(_, up)| world.get::<Name>(up.parent()).is_some_and(|n| ["hull_mesh", "pylon_mesh"].contains(&n.as_str())))
            .map(|(part, _)| part.source.faces.as_ref().expect("a face-limit reveal").total)
            .collect();
        assert_eq!(totals, [2, 2], "{class}: both meshes count in the reveal, nothing else does");
    }
}

/// A placement ghost, or another class's picture projected onto a craft, is no craft: the whole group stays out.
#[test]
fn a_model_on_something_that_is_no_craft_leaves_the_damage_node_out() {
    let (mut app, key) = app(Profile::Sta2Classic, "starbase");
    let root = app.world_mut().spawn((NeedsModel(key), TeamColour(Color::WHITE), Transform::IDENTITY, Visibility::default())).id();
    app.world_mut().run_system_once(attach_models).unwrap();
    assert_eq!(drawn(&mut app, root), ["hull_mesh"]);
}

/// The choice `attach_models` and the map view (its own ships and stations) share.
#[test]
fn a_craft_of_the_sim_is_live_a_picture_of_one_whole_and_anything_else_has_no_damage_node() {
    use model_scene::DamageNodes;
    for (class, live, picture) in [
        ("craft", DamageNodes::Live, DamageNodes::Whole),
        ("starbase", DamageNodes::Live, DamageNodes::Whole),
        ("research", DamageNodes::Live, DamageNodes::Whole),
        ("background_obj", DamageNodes::LeftOut, DamageNodes::LeftOut),
        ("moon", DamageNodes::LeftOut, DamageNodes::LeftOut),
    ] {
        let def = sta_content::UnitDef::new("t_object", class);
        assert_eq!((damage_nodes_for(&def, true), damage_nodes_for(&def, false)), (live, picture), "{class}");
    }
}
