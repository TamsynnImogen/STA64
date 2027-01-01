//! `*TargetHardpoints` resolved per profile from an authored SOD fixture; no game files.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sta_content::target_hardpoints::LocationAims;
use sta_content::{ContentDb, Fixed, OdfIndex, Profile, UnitDef, Vec3};
use sta_vfs::Vfs;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new(odf: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("sta_target_hardpoints_{}_{id}", std::process::id()));
        std::fs::create_dir_all(path.join("odf")).unwrap();
        std::fs::create_dir_all(path.join("sod")).unwrap();
        std::fs::write(path.join("odf/ship.odf"), odf).unwrap();
        std::fs::write(path.join("sod/fx_ship.sod"), sod()).unwrap();
        Self(path)
    }

    fn with_file(self, name: &str, text: &str) -> Self {
        std::fs::write(self.0.join("odf").join(name), text).unwrap();
        self
    }

    fn load(&self, profile: Profile) -> ContentDb {
        let mut vfs = Vfs::default();
        vfs.push_dir("layer0".into(), self.0.clone()).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        ContentDb::load_as(&vfs, profile, &index).unwrap().0
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn text(bytes: &mut Vec<u8>, s: &str) {
    bytes.extend_from_slice(&(s.len() as u16).to_le_bytes());
    bytes.extend_from_slice(s.as_bytes());
}

const NODES: [(&str, [f32; 3]); 5] = [
    ("eng_far", [0.0, 0.0, -60.0]),
    ("eng_near", [0.0, 0.0, -30.0]),
    ("crew_pt", [10.0, 0.0, 0.0]),
    ("hull_pt", [0.0, 5.0, 0.0]),
    ("hull_far", [0.0, 50.0, 0.0]),
];

/// A model whose root sits at the origin with five named null nodes under it.
fn sod() -> Vec<u8> {
    let mut bytes = b"Storm3D_SW".to_vec();
    bytes.extend_from_slice(&1.93f32.to_le_bytes());
    bytes.extend_from_slice(&0u16.to_le_bytes()); // lighting materials
    bytes.extend_from_slice(&(NODES.len() as u16 + 1).to_le_bytes()); // null nodes
    let identity = |[x, y, z]: [f32; 3]| [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, x, y, z];
    let nodes = std::iter::once(("root", "", [0.0; 3])).chain(NODES.iter().map(|&(name, at)| (name, "root", at)));
    for (name, parent, at) in nodes {
        bytes.extend_from_slice(&0u16.to_le_bytes());
        text(&mut bytes, name);
        text(&mut bytes, parent);
        for value in identity(at) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&0u16.to_le_bytes()); // channels
    bytes.extend_from_slice(&0u16.to_le_bytes()); // animation references
    bytes
}

const ODF: &str = "classLabel = wingman\nunitName = \"Ship\"\nbasename = \"fx_ship\"\nScaleSOD = 1\n\
    enginesTargetHardpoints = \"eng_far\" \"eng_near\"\n\
    weaponsTargetHardpoints = \"no_such_node\"\n\
    hullTargetHardpoints = \"crew_pt\"\n\
    criticalTargetHardpoints = \"no_such_node\" \"hull_far\" \"hull_pt\"\n\
    extraWeaponHardpoints = \"root\"\n";

fn unit(db: &ContentDb) -> &UnitDef {
    db.unit(db.key("ship").unwrap()).unwrap()
}

fn v([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3 { x: Fixed::from_f64(x.into()), y: Fixed::from_f64(y.into()), z: Fixed::from_f64(z.into()) }
}

#[test]
fn stock_armada_two_mines_aim_at_system_nodes_and_ignore_the_hull_and_critical_keys() {
    let fixture = Fixture::new(ODF);
    let db = fixture.load(Profile::Sta2Classic);
    let aims = unit(&db).mine_aim.expect("the engines list names nodes");
    assert_eq!(aims.systems[0], v([0.0, 0.0, -30.0]), "the engines node nearest the centre");
    assert_eq!(aims.systems[1], Vec3::ZERO, "a list of only missing names aims at the root");
    assert_eq!((aims.crew, aims.hull), (Vec3::ZERO, Vec3::ZERO), "no effect in stock Armada II");
}

#[test]
fn fleet_operations_mines_aim_crew_hits_at_the_hull_key_and_hull_hits_at_the_critical_key() {
    let fixture = Fixture::new(ODF);
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = fixture.load(profile);
        let aims = unit(&db).mine_aim.unwrap();
        assert_eq!(aims, LocationAims {
            systems: [v([0.0, 0.0, -30.0]), Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO],
            crew: v([10.0, 0.0, 0.0]),
            hull: v([0.0, 5.0, 0.0]),
        }, "{profile:?}: unknown names dropped, nearest the centre");
    }
}

#[test]
fn armada_one_beams_aim_at_system_nodes_only() {
    let fixture = Fixture::new(ODF);
    let db = fixture.load(Profile::Sta1Classic);
    let ship = unit(&db);
    assert_eq!(ship.mine_aim, None);
    assert_eq!(ship.a1_beam_hardpoints.systems[0], [v([0.0, 0.0, -60.0]), v([0.0, 0.0, -30.0])]);
    assert!(ship.a1_beam_hardpoints.systems[1].is_empty());
    let hull_only = Fixture::new("classLabel = wingman\nunitName = Ship\nbasename = fx_ship\n\
        hullTargetHardpoints = \"crew_pt\"\ncriticalTargetHardpoints = \"hull_pt\"\n");
    let db = hull_only.load(Profile::Sta1Classic);
    assert!(unit(&db).a1_beam_hardpoints.systems.iter().all(Vec::is_empty), "no effect in Armada I");
}

#[test]
fn extra_weapon_hardpoints_is_parsed_as_a_name_list() {
    let fixture = Fixture::new(ODF);
    assert_eq!(unit(&fixture.load(Profile::Fo4)).stats.extra_weapon_hardpoints, ["root"]);
}

#[test]
fn armada_two_family_hit_locations_keep_every_listed_node_the_model_has() {
    let fixture = Fixture::new(ODF);
    let db = fixture.load(Profile::Sta2Classic);
    let hit = &unit(&db).hit_hardpoints;
    assert_eq!(hit.locations[0], [v([0.0, 0.0, -60.0]), v([0.0, 0.0, -30.0])], "in list order");
    assert!(hit.locations[1].is_empty(), "a list of only missing names aims at the root");
    assert!(hit.locations[5].is_empty() && hit.locations[6].is_empty(), "no effect in stock Armada II");
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = fixture.load(profile);
        let hit = &unit(&db).hit_hardpoints;
        assert_eq!(hit.locations[5], [v([10.0, 0.0, 0.0])], "{profile:?}: crew hits at the hull key");
        assert_eq!(hit.locations[6], [v([0.0, 50.0, 0.0]), v([0.0, 5.0, 0.0])], "{profile:?}: hull hits at the critical key");
        assert_eq!(hit.extra_origins, [Vec3::ZERO], "{profile:?}: `root` is the origin");
    }
    let db = fixture.load(Profile::Sta1Classic);
    assert!(unit(&db).hit_hardpoints.locations.iter().all(Vec::is_empty), "Armada I keeps its own beam nodes");
}

#[test]
fn every_original_game_keeps_each_mount_s_whole_firing_list() {
    let armed = format!("{ODF}weapon1 = \"w_gun\"\nweaponHardpoints1 = \"eng_far\" \"no_such_node\" \"crew_pt\"\n\
        weapon2 = \"w_gun\"\nweaponHardpoints2 = \"hull_pt\"\n");
    let fixture = Fixture::new(&armed)
        .with_file("w_gun.odf", "wpnName = \"Gun\"\nclassLabel = \"cannon\"\nordName = \"o_shot\"\nrange = 500\n")
        .with_file("o_shot.odf", "classLabel = \"photontorpedo\"\ndamageBase = 20\nshotSpeed = 300\n");
    let first = vec![v([0.0, 0.0, -60.0]), v([10.0, 0.0, 0.0])];
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = fixture.load(profile);
        let hit = &unit(&db).hit_hardpoints;
        assert_eq!(hit.origins, [(0, first.clone()), (1, vec![v([0.0, 5.0, 0.0])])], "{profile:?}: every listed node the model has");
        assert_eq!(hit.firing_nodes(0, 2), first.as_slice(), "{profile:?}");
        let extra = if matches!(profile, Profile::Sta1Classic | Profile::Sta2Classic) { first.clone() } else { vec![Vec3::ZERO] };
        assert_eq!(hit.extra_origins, extra, "{profile:?}: the key's list, else the first slot's whole list");
    }
}

#[test]
fn an_armada_two_family_slot_without_a_usable_name_has_no_firing_node() {
    // The first mount has no list, the second names only nodes the model lacks, the third
    // names one it has.
    let armed = "classLabel = wingman\nunitName = \"Ship\"\nbasename = \"fx_ship\"\nScaleSOD = 1\n\
        weapon1 = \"w_gun\"\nweapon2 = \"w_gun\"\nweaponHardpoints2 = \"no_such_node\" \"nor_this\"\n\
        weapon3 = \"w_gun\"\nweaponHardpoints3 = \"hull_pt\"\n";
    let fixture = Fixture::new(armed)
        .with_file("w_gun.odf", "wpnName = \"Gun\"\nclassLabel = \"cannon\"\nordName = \"o_shot\"\nrange = 500\n")
        .with_file("o_shot.odf", "classLabel = \"photontorpedo\"\ndamageBase = 20\nshotSpeed = 300\n");
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = fixture.load(profile);
        let ship = unit(&db);
        let hit = &ship.hit_hardpoints;
        assert!(hit.resolved, "{profile:?}");
        assert_eq!(hit.origins, [(2, vec![v([0.0, 5.0, 0.0])])], "{profile:?}: no fallback to the model root");
        assert!(hit.firing_nodes(0, 3).is_empty() && hit.firing_nodes(1, 3).is_empty(), "{profile:?}");
        assert!(sta_content::target_hardpoints::weapon_nodes(ship, profile, 0).is_empty(), "{profile:?}: no names");
        // Without `extraWeaponHardpoints` a gained weapon takes the first slot's list (empty
        // here), and under FO 3.x no list at all (INTERIM).
        assert!(hit.extra_origins.is_empty(), "{profile:?}");
    }
    let db = fixture.load(Profile::Native);
    assert_eq!(sta_content::target_hardpoints::weapon_nodes(unit(&db), Profile::Native, 0), ["root"], "Native keeps the root");
}

#[test]
fn fleet_operations_3_gives_a_gained_weapon_no_list_without_the_key() {
    let armed = "classLabel = wingman\nunitName = \"Ship\"\nbasename = \"fx_ship\"\nScaleSOD = 1\n\
        weapon1 = \"w_gun\"\nweaponHardpoints1 = \"crew_pt\"\n";
    let fixture = Fixture::new(armed)
        .with_file("w_gun.odf", "wpnName = \"Gun\"\nclassLabel = \"cannon\"\nordName = \"o_shot\"\nrange = 500\n")
        .with_file("o_shot.odf", "classLabel = \"photontorpedo\"\ndamageBase = 20\nshotSpeed = 300\n");
    assert!(unit(&fixture.load(Profile::Fo3)).hit_hardpoints.extra_origins.is_empty(), "INTERIM: no list, no shot");
    for profile in [Profile::Sta2Classic, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(unit(&fixture.load(profile)).hit_hardpoints.extra_origins, [v([10.0, 0.0, 0.0])], "{profile:?}: the first slot's list");
    }
}

/// The nodes a weapon may fire from decide who can shoot whom, so two installs whose models differ there do not match.
#[test]
fn an_armada_one_model_s_firing_nodes_are_part_of_the_content_hash() {
    let hash = |list: &str| {
        let fixture = Fixture::new(&format!("{ODF}weapon1 = \"w_gun\"\nweaponHardpoints1 = {list}\n"))
            .with_file("w_gun.odf", "wpnName = \"Gun\"\nclassLabel = \"cannon\"\nordName = \"o_shot\"\nrange = 500\n")
            .with_file("o_shot.odf", "classLabel = \"photontorpedo\"\ndamageBase = 20\nshotSpeed = 300\n");
        let db = fixture.load(Profile::Sta1Classic);
        (db.hash(), unit(&db).hit_hardpoints.origins.clone())
    };
    let (two, nodes) = hash("\"eng_far\" \"crew_pt\"");
    assert_eq!(nodes, [(0, vec![v([0.0, 0.0, -60.0]), v([10.0, 0.0, 0.0])])]);
    let (none, nodes) = hash("\"no_such_node\"");
    assert!(nodes.is_empty(), "no fallback to the centre");
    assert_ne!(two, none);
}
