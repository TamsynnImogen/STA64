//! Live planet placement. The map loader owns every original planet body.
//! Newly appended objects have no map-loader pass until the next reload.
use super::{AuthoredIds, Document};
use crate::render::planet::{self, GroundTurn, PlanetColony, PlanetMaterial};
use crate::render::planet_rules::PlanetKeys;
use crate::render::spin;
use crate::render::textures::{Loader, TextureCache};
use crate::render::units::{NeedsModel, SelectRadius, UnitModels};
use crate::sim_link::{ContentRes, SimEntity};
use crate::shared::mounted::Mounted;
use bevy::image::CompressedImageFormats;
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;

/// Run before attach_models consumes NeedsModel. A body under the view root
/// moves with the edited placement and disappears with it on delete or undo.
/// Stable document indices distinguish additions from map-owned bodies even
/// when fog or a history operation causes a root to be recreated.
#[allow(clippy::too_many_arguments)]
pub(super) fn attach(
    mut commands: Commands,
    pending: Query<(Entity, &SimEntity, &NeedsModel)>,
    doc: Res<Document>,
    ids: Res<AuthoredIds>,
    content: Res<ContentRes>,
    mount: Res<Mounted>,
    mut models: ResMut<UnitModels>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<PlanetMaterial>>,
    mut cache: ResMut<TextureCache>,
    mut images: ResMut<Assets<Image>>,
    device: Option<Res<RenderDevice>>,
) {
    for (root, sim, need) in &pending {
        let Some(&index) = ids.0.get(&sim.0) else { continue };
        if index < doc.map.objects.len() {
            continue;
        }
        let Some(object) = doc.object(index) else { continue };
        let Some(def) = content.0.unit(need.0) else { continue };
        if !def.class.0.eq_ignore_ascii_case("planet") || crate::map::suppress_model(content.0.profile(), &def.raw) {
            continue;
        }
        let bounds = models.for_deployment(&mount.0, &def.model).and_then(|(_, m)| m.bounds());
        let radius = crate::map::planet_radius(&def.raw, bounds);
        let key = spin::object_key(object.entity_id, [object.transform[9], object.transform[10], object.transform[11]]);
        let rate = spin::planet_turn(key, def.raw.f32("rotationSpeed"));
        let mut body = commands.spawn((PlanetColony(sim.0), Transform::IDENTITY, Visibility::Inherited, ChildOf(root)));
        if let Some(rate) = rate {
            body.insert(spin::Turn { base: Quat::IDENTITY, axis: Vec3::Y, rate });
        }
        let body = body.id();
        if def.planet_role == Some(sta_content::PlanetRole::Producer) {
            commands.entity(root).insert(SelectRadius(radius.max(5.0)));
        }
        let formats = device.as_ref().map_or(CompressedImageFormats::NONE, |d| CompressedImageFormats::from_features(d.features()));
        let mut loader = Loader { vfs: &mount.0, cache: &mut cache, images: &mut images, formats };
        let keys = PlanetKeys::from_odf(&def.raw);
        let missing = planet::spawn(&mut commands, &mut meshes, &mut materials, &mut loader, &keys, radius,
            rate.map(|rate| GroundTurn { rate, key }), body);
        if !missing.is_empty() {
            warn!("Editor planet {} missing textures: {missing:?}", def.odf);
        }
    }
}

#[test]
fn only_appended_planets_get_live_bodies_with_ground_and_clouds() {
    use bevy::ecs::system::RunSystemOnce;
    use sta_sim::EntityId;
    use std::sync::Arc;

    let odf = sta_odf::resolve("rock", &mut |_| Some(
        "classLabel = \"planet\"\nScaleSOD = 0.5\ngroundDistance = 3\ngroundTextureName = \"surf\"\natmosphereTextureName = \"cloud\"".into()
    )).unwrap();
    let mut def = sta_content::unit::unit_def("rock", &odf, None, &mut Vec::new());
    def.planet_role = Some(sta_content::PlanetRole::Producer);
    let content = sta_content::ContentDb::builder().unit(def).build().unwrap();
    let key = content.key("rock").unwrap();
    let original = sta_bzn::MapObject { odf: "rock".into(), ..default() };
    let map = sta_bzn::Map { version: 3013, size: [4000.0, 100.0, 4000.0], objects: vec![original], ..default() };
    let bytes = sta_bzn::write::write(&map).unwrap();
    let mut doc = Document::new("bzn/test.bzn".into(), bytes, map).unwrap();
    let added = doc.push("rock", 0, [1000.0, 0.0, 300.0], [0.0, 1.0]).unwrap();
    let mut w = World::new();
    w.insert_resource(doc);
    w.insert_resource(AuthoredIds([(EntityId(1), 0), (EntityId(2), added)].into()));
    w.insert_resource(ContentRes(Arc::new(content)));
    w.insert_resource(Mounted(sta_vfs::Vfs::default()));
    w.init_resource::<UnitModels>();
    w.init_resource::<Assets<Mesh>>();
    w.init_resource::<Assets<Image>>();
    w.init_resource::<Assets<PlanetMaterial>>();
    w.init_resource::<TextureCache>();
    w.spawn((SimEntity(EntityId(1)), NeedsModel(key)));
    let new = w.spawn((SimEntity(EntityId(2)), NeedsModel(key))).id();
    w.run_system_once(attach).unwrap();
    let mut bodies = w.query::<(&PlanetColony, &ChildOf)>();
    let (colony, parent) = bodies.single(&w).unwrap();
    assert_eq!(colony.0, EntityId(2));
    assert_eq!(parent.parent(), new);
    assert_eq!(w.get::<SelectRadius>(new).unwrap().0, 250.0);
    let materials = w.resource::<Assets<PlanetMaterial>>();
    assert_eq!(materials.iter().filter(|(_, m)| m.alpha == AlphaMode::Opaque).count(), 2);
    assert_eq!(materials.iter().filter(|(_, m)| m.alpha == AlphaMode::Blend).count(), 1);
    w.despawn(new);
    assert!(bodies.iter(&w).next().is_none());
}
