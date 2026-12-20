//! Install-gated: a unit of an installed Fleet Operations game whose death explosion is a rumble
//! explosion with `createObject` leaves that object where it died, owned by no player, and the
//! object then runs its own lifecycle in the sim (`createObject`, #1989).
//!
//! `STA64_TEST_INSTALL` names a Fleet Operations root (`STA64_TEST_MOD` as in the other install
//! tests). Without it, or on content where no unit's death explosion builds an object, the test
//! checks nothing.

use std::path::Path;
use std::sync::Arc;

use sta_content::{ContentDb, OdfIndex};
use sta_core::{PlayerId, TeamId};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};
use sta_vfs::Vfs;

#[test]
fn an_installed_death_explosion_builds_its_object() {
    let Ok(root) = std::env::var("STA64_TEST_INSTALL") else { return };
    let active_mod = std::env::var("STA64_TEST_MOD").ok().filter(|m| !m.is_empty());
    let vfs = Vfs::mount_install(Path::new(&root), active_mod.as_deref()).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let Some((unit, object)) = db.units().filter(|u| !u.is_starbase).find_map(|u| {
        Some((u.key, db.explosion_object(u.fx.explosion.as_deref()?)?))
    }) else {
        return;
    };
    assert!(db.profile().has_fo_hook());
    let db = Arc::new(db);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 1,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: String::new(), control: Control::Idle }],
        options: GameOptions::default(),
    });
    let id = sim.spawn_def(unit, PlayerId(0), Default::default(), (sta_core::Fixed::ZERO, sta_core::Fixed::ONE)).unwrap();
    let before: Vec<_> = sim.view().units.iter().map(|u| u.id).collect();
    assert!(sim.despawn(id, None));
    let built: Vec<_> = sim.view().units.iter().filter(|u| !before.contains(&u.id)).map(|u| (u.def, u.owner)).collect();
    assert_eq!(built.len(), 1, "{built:?}");
    assert_eq!(built[0].0, object);
    assert!(!built[0].1.is_player(), "owned by no player");
    // The object's own lifecycle (expiry, instant replacement) runs in the sim without upsetting it.
    for _ in 0..(5 * sta_core::TICK_HZ) {
        sim.step(&[]);
    }
}
