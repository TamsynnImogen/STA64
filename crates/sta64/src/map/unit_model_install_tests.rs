//! Install-gated: the sim [`super::build_sim`] makes of an installed map, drawn by the unit models' own systems.

use std::sync::Arc;

use bevy::asset::AssetPlugin;
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_sim::PlayerId;

use crate::render::model_scene::PartCache;
use crate::render::sprites::SpriteTables;
use crate::render::textures::TextureCache;
use crate::render::units::{UnitModels, attach_models, pick_bodies, sync_units, to_bevy};
use crate::shared::local_player::LocalPlayer;
use crate::sim_link::{ContentRes, SimEntities, SimEntity};
use crate::shared::mounted::Mounted;

/// With an install variable (docs/GATED_TESTS.md; `STA64_TEST_MAP` picks the map): a skirmish
/// with a miner near a resource node. Every resource node the local seat sees is drawn from the
/// view the way the client does (`sync_units`, `attach_models`, `pick_bodies`, `ensure_icons`) and must be the
/// unit a click on it picks (left click: selection; right click: Mine order for a miner; the Mine
/// command's target click: the same pick), from a high and from a low camera, whichever resource it
/// holds. Regression of a playtest report: a dilithium moon on STA2 Classic could not be selected.
#[test]
fn install_visible_resource_nodes_are_pickable_and_minable() {
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let m = found.mod_string();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = sta_content::ContentDb::load(&vfs, &index).unwrap();
    let (races, _) = sta_content::Races::load(&vfs, &index);
    let db = Arc::new(db);
    let Some(map_name) = crate::game::tests::skirmish_map(&vfs, &db, &index) else { return };
    let Some(Ok(data)) = vfs.read(&format!("bzn/{map_name}.bzn")) else {
        eprintln!("SKIP: no map {map_name} in this install");
        return;
    };
    let bzn = sta_bzn::parse(&data).unwrap();
    let cfg = crate::game::SkirmishCfg { seat: 0, opponent: crate::app::Opponent::Skirmish, race: Some("federation".into()), opponent_race: None };
    let side = crate::map::build_sim(&bzn, &map_name, &db, &index, &vfs, Some(0), Some((&cfg, &races)));
    side.skirmish.expect("a skirmish").unwrap_or_else(|e| panic!("{e}"));
    let mut sim = side.sim;
    // Any mining ship of the install, the first by name (the Classic mod names its miners differently).
    let mut miners: Vec<_> = db.units().filter(|d| d.mines() && d.movement.max_speed > sta_sim::Fixed::ZERO).collect();
    miners.sort_by(|a, b| a.odf.cmp(&b.odf));
    let key = miners.first().expect("a miner in the content").key;
    let started = sta_sim::WorldSource::view(&sim);
    let rig = started.units.iter().find(|u| u.owner == PlayerId(0)).expect("a start unit").pos;
    let node = started.units.iter()
        .filter(|u| db.unit(u.def).is_some_and(|d| {
            d.resource.is_some() && sta_sim::world::EntityKind::mineable_def(d)
        }))
        .min_by_key(|u| (u.pos.x - rig.x).abs() + (u.pos.z - rig.z).abs())
        .expect("map has a mineable resource node");
    let miner_pos = sta_sim::Vec3 { x: node.pos.x - sta_sim::Fixed::from_int(120), ..node.pos };
    let miner = sim.spawn_def(key, PlayerId(0), miner_pos, (sta_sim::Fixed::ZERO, sta_sim::Fixed::ONE)).expect("spawned");
    sta_sim::WorldSource::step(&mut sim, &[]);
    let view = sta_sim::WorldSource::view(&sim);

    struct Frozen(Arc<sta_sim::WorldView>);
    impl sta_sim::WorldSource for Frozen {
        sta_sim::stateless_source!();
        fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
            sta_sim::TickOutput { view: self.0.clone(), events: vec![] }
        }
        fn view(&self) -> Arc<sta_sim::WorldView> {
            self.0.clone()
        }
    }
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default())
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .insert_resource(Mounted(vfs))
        .insert_resource(ContentRes(db.clone()))
        .insert_resource(SpriteTables(Arc::new(SpriteTable::default())))
        .init_resource::<crate::render::moons::MoonVariants>()
        .init_resource::<TextureCache>()
        .init_resource::<PartCache>()
        .init_resource::<UnitModels>()
        .init_resource::<SimEntities>()
        .insert_resource(LocalPlayer(Some(PlayerId(0))))
        .insert_resource(crate::sim_link::SimLink::new(Box::new(Frozen(view.clone())), Box::new(sta_sim::command::LocalRouter::new()), PlayerId(0)));
    app.world_mut().run_system_once(sync_units).unwrap();
    app.world_mut().flush();
    app.world_mut().run_system_once(attach_models).unwrap();
    app.world_mut().flush();
    app.world_mut().run_system_once(pick_bodies).unwrap();
    app.world_mut().flush();
    app.world_mut().run_system_once(crate::render::strategic::ensure_icons).unwrap();
    app.world_mut().flush();
    let w = app.world_mut();
    let placed: Vec<(Entity, Transform)> = w.query_filtered::<(Entity, &Transform), With<SimEntity>>().iter(w).map(|(e, t)| (e, *t)).collect();
    for (e, t) in placed {
        w.entity_mut(e).insert(GlobalTransform::from(t));
    }

    let seen: Vec<_> = view.visible_to(PlayerId(0)).into_iter().filter(|u| db.unit(u.def).is_some_and(|d| {
        d.resource.is_some() && sta_sim::world::EntityKind::mineable_def(d)
    })).collect();
    println!("{} resource nodes visible to seat 0", seen.len());
    assert!(seen.iter().any(|u| u.id == node.id), "the miner sees the nearby resource node");
    let mut failed = Vec::new();
    for node in seen {
        let at = to_bevy(node.pos.to_f32());
        for (from, height) in [(Vec3::new(75.0, 780.0, 580.0), "high"), (Vec3::new(40.0, 150.0, 350.0), "low")] {
            let eye = at + from;
            // The cursor a little off the node's centre, as a player clicks.
            let target = at + Vec3::new(10.0, 0.0, 8.0);
            let ray = Ray3d::new(eye, Dir3::new((target - eye).normalize()).unwrap());
            let hit = app.world_mut().run_system_once(move |u: crate::input::select::Targetable| crate::input::select::unit_under(Vec2::ZERO, ray, &u)).unwrap();
            if hit != Some(node.id) {
                failed.push(format!("{:?} {} {height}: picked {hit:?}", node.id, db.unit(node.def).unwrap().odf));
            }
        }
        // The right click (and the Mine command's target click) on that unit.
        let order = crate::input::context::context_order(Some(&*db), &view, PlayerId(0), &[miner], node.id);
        if !matches!(&order, Some(sta_sim::command::Order::Mine { node: n, .. }) if *n == node.id) {
            failed.push(format!("{:?}: context order {order:?}", node.id));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// With an Armada I install variable (docs/GATED_TESTS.md; `STA64_TEST_MAP` picks the map): a view-driven game
/// with a local player, where the map's planet is outside every sensor of the local seat. The planet must
/// stay in the drawn set, and carry no strategic icon (a view-drawn planet with one turns into a speck and
/// hides its model once zoomed out). Playtest report: the A1 `fed1` planet was drawn only when zoomed in.
#[test]
fn install_unseen_background_planet_stays_drawn_without_an_icon() {
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::FirstGame) else { return };
    let root = found.root_string();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
    let Some(map_name) = sta_testkit::a_map(&vfs) else { return };
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = sta_content::ContentDb::load(&vfs, &index).unwrap();
    let db = Arc::new(db);
    let Some(Ok(data)) = vfs.read(&format!("bzn/{map_name}.bzn")) else {
        eprintln!("SKIP: no map {map_name} in this install");
        return;
    };
    let bzn = sta_bzn::parse(&data).unwrap();
    let side = crate::map::build_sim(&bzn, &map_name, &db, &index, &vfs, Some(0), None);
    let mut view = (*sta_sim::WorldSource::view(&side.sim)).clone();
    let planets: Vec<_> = view
        .units
        .iter()
        .filter(|u| u.owner == sta_sim::world::NEUTRAL && db.unit(u.def).is_some_and(|d| d.class.0.eq_ignore_ascii_case("planet_obj")))
        .map(|u| u.id)
        .collect();
    assert!(!planets.is_empty(), "{map_name} has a planet_obj");
    // Nobody senses it: the visibility lists keep everything but the planets (a list is needed, an empty one means omniscient).
    if view.visibility.is_empty() {
        view.visibility = vec![(PlayerId(0), view.units.iter().map(|u| u.id).collect())];
    }
    for (_, ids) in &mut view.visibility {
        ids.retain(|id| !planets.contains(id));
    }
    assert!(view.visible_to(PlayerId(0)).iter().all(|u| !planets.contains(&u.id)));

    struct Frozen(Arc<sta_sim::WorldView>);
    impl sta_sim::WorldSource for Frozen {
        sta_sim::stateless_source!();
        fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
            sta_sim::TickOutput { view: self.0.clone(), events: vec![] }
        }
        fn view(&self) -> Arc<sta_sim::WorldView> {
            self.0.clone()
        }
    }
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default())
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .insert_resource(Mounted(vfs))
        .insert_resource(ContentRes(db.clone()))
        .insert_resource(SpriteTables(Arc::new(SpriteTable::default())))
        .init_resource::<crate::render::moons::MoonVariants>()
        .init_resource::<TextureCache>()
        .init_resource::<PartCache>()
        .init_resource::<UnitModels>()
        .init_resource::<SimEntities>()
        .insert_resource(LocalPlayer(Some(PlayerId(0))))
        .insert_resource(crate::sim_link::SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(sta_sim::command::LocalRouter::new()), PlayerId(0)));
    app.world_mut().run_system_once(sync_units).unwrap();
    app.world_mut().flush();
    app.world_mut().run_system_once(attach_models).unwrap();
    app.world_mut().flush();
    app.world_mut().run_system_once(crate::render::strategic::ensure_icons).unwrap();
    app.world_mut().flush();
    let drawn = app.world().resource::<SimEntities>().0.clone();
    for id in planets {
        let e = *drawn.get(&id).unwrap_or_else(|| panic!("the unseen planet {id:?} was dropped from the drawn set"));
        assert!(app.world().get::<crate::render::strategic::Strategic>(e).is_none(), "planet {id:?} got a strategic icon");
        assert!(app.world().get::<crate::render::strategic::NoIcon>(e).is_some());
    }
}
