//! Legacy child mods must inherit the Native ships without immobilising them.
//! Use the shipped child layers and an invented parent in CI. Set
//! STA64_TEST_FLIGHT_INSTALL to repeat against an assembled testbed.
use std::{fs, path::{Path, PathBuf}, sync::Arc};
use sta_content::{ContentDb, MapDef, OdfIndex, Profile};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};
use sta_vfs::Vfs;

const HULLS: [&str; 6] = ["civil", "tiny", "small", "medium", "large", "huge"];

struct Parent(PathBuf);
impl Drop for Parent {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn check(vfs: Vfs, profile: Profile, name: &str, synthetic: bool) {
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), profile, "{name}");
    if synthetic {
        for size in HULLS {
            let hull = db.unit(db.key(&format!("ship_{size}")).unwrap()).unwrap();
            // Deliberately different from the child combat speeds. An
            // override that discards its parent must fail this assertion.
            assert_eq!(hull.movement.max_speed, Fixed::from_int(111), "{name} {size}");
            assert!(hull.movement.combat_speed > Fixed::ZERO);
        }
    }
    let ship = db.key(if synthetic { "ship_civil" } else { "tb_t_constructor" }).unwrap();
    let owner = PlayerId(0);
    let content = Arc::new(db);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 27, map: Arc::new(MapDef::empty()), content: content.clone(),
        players: vec![PlayerSetup { id: owner, team: TeamId(0), race: "terran".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    let id = sim.spawn_def(ship, owner, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.step(&[Command { player: owner, seq: 0, kind: CommandKind::Order(Order::Move {
        units: vec![id], to: Vec3::from_f32([0., 0., 1500.]), queue: false, mode: None,
    }) }]);
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
    for _ in 0..120 {
        sim.step(&[]);
        restored.step(&[]);
    }
    assert_ne!(sim.unit(id).unwrap().pos, Vec3::ZERO, "{name}");
    assert_eq!(sim.digest(), restored.digest(), "{name}");
}

#[test]
fn legacy_children_inherit_flight_and_move_after_restore() {
    let parent = Parent(std::env::temp_dir().join(format!("sta-flight-{}", std::process::id())));
    let odf = parent.0.join("odf/common");
    fs::create_dir_all(&odf).unwrap();
    for size in HULLS {
        fs::write(odf.join(format!("tb_phys_{size}.odf")), "impulseSpeed = 111\nforwardAccel = 0.9\n").unwrap();
        fs::write(odf.join(format!("ship_{size}.odf")), format!(
            "classLabel = constructionrig\nmaxHealth = 100\nphysicsFile = tb_phys_{size}\naiName = \"{}\"\n",
            sta_content::Controller::Craft.ai_name()
        )).unwrap();
    }
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/testbed/fixtures");
    for (group, child, profile) in [
        ("plans", "Plans", Profile::Sta2Classic),
        ("campaigns", "Campaigns", Profile::FleetOps4),
        ("cocoon", "Cocoon", Profile::FleetOps4),
        ("interception", "ScalarPD", Profile::FleetOps4),
        ("submenus", "Pages", Profile::FleetOps4),
    ] {
        let name = format!("STA64Testbed_{child}");
        let mut vfs = Vfs::default();
        vfs.push_dir(name.clone(), fixtures.join(group).join(&name)).unwrap();
        vfs.push_dir("parent".into(), parent.0.clone()).unwrap();
        check(vfs, profile, &name, true);
        if let Some(root) = std::env::var_os("STA64_TEST_FLIGHT_INSTALL") {
            check(Vfs::mount_install(Path::new(&root), Some(&name)).unwrap(), profile, &name, false);
        }
    }
}
