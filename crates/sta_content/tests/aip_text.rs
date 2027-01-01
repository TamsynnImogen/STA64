//! Mount encoded AI plans as data, including constants from a lower layer.
use sta_content::{ContentDb, OdfIndex, Owned, Profile};
use sta_vfs::Vfs;
use std::{fs, path::PathBuf};

const PLAN: &str = include_str!("../../../tools/testbed/fixtures/plans/STA64Testbed_Plans/AI/AIPs/Terran_Instant_Action_Build_List.aip");
const HEADER: &str = include_str!("../../../tools/testbed/fixtures/plans/STA64Testbed_Plans/AI/AIPs/patrol.h");

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn mount(profile: Profile, plan: &str, header: &str, defaults: &[u8]) -> ContentDb {
    let dir = Fixture(std::env::temp_dir().join(format!("sta-aip-text-{}", std::process::id())));
    let data = dir.0.join("Data");
    let child = data.join("Mods/Patrol");
    for path in [child.join("AI/AIPs"), data.join("AI/AIPs"), data.join("odf"), data.join("techtree")] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(child.join("info.ini"), "[Mod]\nName=Patrol\n").unwrap();
    fs::write(data.join("AI/AIPs/patrol.h"), header).unwrap();
    fs::write(data.join("AI/AIPs/newdefault.aip"), defaults).unwrap();
    let file = if profile == Profile::Sta1Classic { "terran_build_list.aip" } else { "terran_instant_action_build_list.aip" };
    fs::write(child.join("AI/AIPs").join(file), plan).unwrap();
    fs::write(data.join("odf/yard.odf"), "classLabel = shipyard\nbuildItem0 = tb_t_scout\n").unwrap();
    fs::write(data.join("odf/tb_t_scout.odf"), "classLabel = craft\n").unwrap();
    fs::write(data.join("techtree/tech1.tt"), "yard 0\ntb_t_scout 1 relay\n").unwrap();
    let vfs = Vfs::mount_install(&dir.0, Some("Patrol")).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    ContentDb::load_as(&vfs, profile, &index).unwrap().0
}

#[test]
fn signatures_and_legacy_strings_do_not_change_plan_admission() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Sta1Classic] {
        let defaults = b"\xef\xbb\xbf#define PRIORITY 7\nint attack_region_priority = PRIORITY;\nchar label[20] = \"Patr\xf4le\";\n";
        let db = mount(profile, PLAN, HEADER, defaults);
        let plan = db.instant_action_aip("Terran").unwrap();
        assert_eq!(plan.int("checkTechnologyAvailable"), Some(1), "{profile:?}");
        assert_eq!(plan.build_list("the_build_list").unwrap()[0].count, sta_core::Fixed::from_int(2));
        if profile == Profile::Sta1Classic {
            assert_eq!(plan.int("attack_region_priority"), Some(7));
            assert_eq!(plan.str("label"), Some("Patrôle"));
        }
        let plain = mount(profile, PLAN.trim_start_matches('\u{feff}'), HEADER.trim_start_matches('\u{feff}'), defaults);
        assert_eq!(db.digest(), plain.digest());
        let bypass = mount(profile, PLAN, &HEADER.replace("REQUIRE_TECH 1", "REQUIRE_TECH 0"), defaults);
        let allows = |content: &ContentDb, state: &Owned| content.tech_tree().unwrap()
            .allows_ai_build(content, "tb_t_scout", "yard", state,
                profile.is_armada2() && content.instant_action_aip("terran").unwrap().skips_technology_check());
        let start = Owned::new("terran");
        assert!(!allows(&db, &start));
        assert_eq!(allows(&bypass, &start), profile != Profile::Sta1Classic);
        assert!(allows(&db, &start.with("relay", 1)));
    }
}
