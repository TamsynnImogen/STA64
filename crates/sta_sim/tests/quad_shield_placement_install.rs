//! Exercise a mounted four-facing ship with different strengths on two placements.
use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MapObject, OdfIndex};
use sta_core::{Fixed, Vec3};
use sta_sim::setup::GameSetup;
use sta_sim::world::EntityKind;
use sta_sim::{Sim, WorldSource};
use sta_testkit::{Kind, install_with_mod};

#[test]
#[ignore = "requires a mounted mod with an enabled four-facing craft"]
fn mounted_quad_ship_uses_only_its_own_map_capacities() {
    let mount = install_with_mod(Kind::Any).expect("select a mod with an enabled quad ship");
    let (vfs, profile) =
        sta_content::profile::mount_install(&mount.root, mount.active_mod.as_deref()).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load_as(&vfs, profile, &index).unwrap();
    let craft = db
        .units()
        .find(|d| {
            EntityKind::of_def(d) == EntityKind::Craft
                && db.unit_features(d).directional_shields
                && d.shield_facings
                    .is_some_and(|caps| caps.iter().all(|v| *v > Fixed::ZERO))
        })
        .expect("this fixture requires a four-facing craft");
    let key = db.key(&craft.odf).unwrap();
    eprintln!("Mounted {profile:?} quad craft {}", craft.odf);
    let ordinary = craft.shield_facings.unwrap();
    let object = MapObject {
        odf: craft.odf.clone(),
        owner: Some(0),
        pos: Vec3::ZERO,
        heading: (Fixed::ZERO, Fixed::ONE),
        label: None,
        initial: None,
    };
    let mut map = MapDef::empty();
    map.objects.extend([object.clone(), object]);
    let pools = [[20, 23], [10, 19], [7, 31], [0, 17]].map(|p| p.map(Fixed::from_int));
    map.quad_shields.insert(1, pools);
    let content = Arc::new(db);
    let setup = GameSetup {
        map: Arc::new(map),
        content: content.clone(),
        players: vec![],
        seed: 7,
        options: Default::default(),
    };
    let sim = Sim::from_setup(&setup);
    let view = sim.view();
    let ships: Vec<_> = view.units.iter().filter(|u| u.def == key).collect();
    assert_eq!(ships.len(), 2);
    assert_eq!(ships[0].shields.map(|p| p[1]), ordinary);
    assert_eq!(ships[1].shields, pools);
    let loaded = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
    assert_eq!(loaded.digest(), sim.digest());
    assert_eq!(loaded.view().unit(ships[1].id).unwrap().shields, pools);
}
