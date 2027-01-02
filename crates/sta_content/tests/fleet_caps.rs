//! SIM-44: a unit's `fleetCapFile` is a cap list the build gate applies by the Dominion War
//! hook's rule. Only that hook reads the file (read from the executable, static): Fo3, and
//! Native content, load it; every other profile ignores the key.

use sta_content::{Availability, ContentDb, Overrides, Owned, Profile, TechState, TechTree, Unmet, odf::load_with};

const CAP: &str = "fleetCapClass0 = \"cruiser\"\nfleetCapClass0capValue = 2\nfleetCapClass1 = \"frigate\"\nmaxCap = 4\ncapTooltip = \"Cruisers ( %d / %d )\"\n";

fn load_as(profile: Profile, cap: &str) -> ContentDb {
    let files = [
        ("yard", "classLabel = \"shipyard\"\nbuildItem0 = \"cruiser\"\nbuildItem1 = \"frigate\"\n".to_owned()),
        ("cruiser", "classLabel = \"wingman\"\nfleetCapFile = \"capfile.odf\"\n".to_owned()),
        ("frigate", "classLabel = \"wingman\"\nfleetCapFile = \"capfile.odf\"\n".to_owned()),
        ("capfile", cap.to_owned()),
    ];
    let stems: Vec<String> = ["yard", "cruiser", "frigate"].iter().map(|s| s.to_string()).collect();
    let (db, warnings) = load_with(profile, &Overrides::default(), &stems, &mut |name, version| {
        (version == 0).then(|| files.iter().find(|(s, _)| name.eq_ignore_ascii_case(&format!("{s}.odf"))).map(|(_, t)| t.clone())).flatten()
    })
    .unwrap();
    assert!(warnings.iter().all(|w| !w.message.contains("fleetCap")), "{warnings:?}");
    db
}

fn load(cap: &str) -> ContentDb {
    load_as(Profile::Fo3, cap)
}

fn owning(cruisers: u32, frigates: u32) -> Owned {
    Owned::new("fx").with("cruiser", cruisers).with("frigate", frigates)
}

fn full() -> Availability {
    Availability::Locked { unmet: vec![Unmet::CapacityFull("capfile".into())], hidden: false }
}

/// The build gate under a tree that lists both units, so only the cap decides.
fn gate(db: &ContentDb, state: &dyn TechState, what: &str, ai: bool) -> Availability {
    let (tree, _) = TechTree::parse("t.tt", "yard 0\ncruiser 0\nfrigate 0\n");
    tree.availability_for_builder(db, what, "yard", state, ai)
}

#[test]
fn the_cap_file_is_read_as_the_dominion_war_hook_reads_it() {
    let db = load(CAP);
    let cap = db.unit(db.key("cruiser").unwrap()).unwrap().fleet_cap.clone().unwrap();
    assert_eq!(cap.name, "capfile");
    assert_eq!(cap.max, 4);
    assert_eq!(cap.members, [("cruiser".to_owned(), 2), ("frigate".to_owned(), 1)], "capValue defaults to 1");
    assert!(cap.count_constructions, "countConstructions defaults to on");
    assert!(!cap.simple_mode && !cap.refuses_ai);
    // Reached falls back to the plain text, Over to Reached.
    assert_eq!(cap.tooltip, "Cruisers ( %d / %d )");
    assert_eq!(cap.tooltip_reached, "Cruisers ( %d / %d )");
    assert_eq!(cap.tooltip_over, "Cruisers ( %d / %d )");
    let db = load(&format!("{CAP}capTooltipReached = \"Full\"\n"));
    let cap = db.unit(db.key("cruiser").unwrap()).unwrap().fleet_cap.clone().unwrap();
    assert_eq!((cap.tooltip_reached.as_str(), cap.tooltip_over.as_str()), ("Full", "Full"));
    let db = load(&format!("{CAP}capTooltipReached = \"Full\"\ncapTooltipOver = \"Too many\"\n"));
    let cap = db.unit(db.key("cruiser").unwrap()).unwrap().fleet_cap.clone().unwrap();
    assert_eq!(cap.tooltip_over, "Too many");
    // Both units share the one list.
    assert!(std::sync::Arc::ptr_eq(&cap, db.unit(db.key("frigate").unwrap()).unwrap().fleet_cap.as_ref().unwrap()));
}

#[test]
fn only_the_dominion_war_profile_and_native_content_read_the_cap_file() {
    for profile in Profile::ALL {
        let db = load_as(profile, CAP);
        let capped = db.unit(db.key("cruiser").unwrap()).unwrap().fleet_cap.is_some();
        assert_eq!(capped, matches!(profile, Profile::Fo3 | Profile::Native), "{profile:?}");
        if !capped {
            assert_eq!(gate(&db, &owning(9, 9), "cruiser", false), Availability::Available, "{profile:?}");
        }
    }
}

#[test]
fn the_build_counts_its_own_weight_against_the_cap() {
    let db = load(CAP);
    // 1 cruiser (2) + 1 frigate (1) = 3: a frigate fits (4), a cruiser does not (5).
    assert_eq!(gate(&db, &owning(1, 1), "frigate", false), Availability::Available);
    assert_eq!(gate(&db, &owning(1, 1), "cruiser", false), full());
    // 2 cruisers = 4: full for every member.
    for what in ["cruiser", "frigate"] {
        assert_eq!(gate(&db, &owning(2, 0), what, false), full(), "{what}");
    }
}

#[test]
fn a_cap_file_without_max_cap_allows_one_unit() {
    let db = load(&CAP.replace("maxCap = 4\n", ""));
    assert_eq!(gate(&db, &owning(0, 0), "frigate", false), Availability::Available);
    assert_eq!(gate(&db, &owning(0, 1), "frigate", false), full());
}

#[test]
fn the_class_list_stops_at_the_first_missing_index() {
    let db = load("fleetCapClass0 = \"cruiser\"\nfleetCapClass2 = \"frigate\"\nmaxCap = 2\n");
    let cap = db.unit(db.key("cruiser").unwrap()).unwrap().fleet_cap.clone().unwrap();
    assert_eq!(cap.members, [("cruiser".to_owned(), 1)]);
    // Frigates are not counted, and a frigate weighs nothing.
    assert_eq!(gate(&db, &owning(1, 5), "cruiser", false), Availability::Available);
    assert_eq!(gate(&db, &owning(2, 5), "frigate", false), Availability::Available);
}

#[test]
fn simple_mode_caps_each_class_on_its_own() {
    let db = load(&format!("{CAP}simpleCapMode = 1\n"));
    let cap = db.unit(db.key("cruiser").unwrap()).unwrap().fleet_cap.clone().unwrap();
    assert!(cap.simple_mode && cap.members.is_empty(), "the class list is not read");
    // 3 frigates and 4 cruisers: each class is counted alone, weight 1, against maxCap 4.
    assert_eq!(gate(&db, &owning(3, 3), "frigate", false), Availability::Available);
    assert_eq!(gate(&db, &owning(4, 3), "cruiser", false), full());
    assert_eq!(gate(&db, &owning(4, 3), "frigate", false), Availability::Available);
}

#[test]
fn affects_ai_off_refuses_the_classes_to_ai_players() {
    let db = load(&format!("{CAP}affectsAI = 0\n"));
    assert_eq!(gate(&db, &owning(0, 0), "frigate", false), Availability::Available);
    assert_eq!(gate(&db, &owning(0, 0), "frigate", true), full());
    let db = load(CAP);
    assert_eq!(gate(&db, &owning(0, 0), "frigate", true), Availability::Available);
}

/// Owned units plus builds in progress.
struct Building(Owned, u32);

impl TechState for Building {
    fn count(&self, odf: &str) -> u32 { self.0.count(odf) }
    fn construction_count(&self, odf: &str) -> u32 { if odf == "frigate" { self.1 } else { 0 } }
    fn race(&self) -> &str { self.0.race() }
    fn has_ally(&self, race: &str) -> bool { self.0.has_ally(race) }
}

/// What the build tooltip shows: the used weight, the limit as negative weights raise it, the class's own
/// weight, and the text for below, at and over the limit.
#[test]
fn the_tooltip_counts_what_the_positive_weights_use_and_picks_its_text() {
    use sta_content::techtree::FleetCapUse;
    let texts = "capTooltip = \"below\"\ncapTooltipReached = \"at\"\ncapTooltipOver = \"over\"\n";
    let file = |more: &str| format!("fleetCapClass0 = \"cruiser\"\nfleetCapClass0capValue = 2\nfleetCapClass1 = \"frigate\"\nfleetCapClass1capValue = -1\nmaxCap = 4\n{texts}{more}");
    let seen = |cap: &str, owned: Owned, me: &str| {
        let db = load(cap);
        let cap = db.unit(db.key(me).unwrap()).unwrap().fleet_cap.clone().unwrap();
        let sums = cap.fleet_cap_use(&owned, me);
        (sums, cap.text_for(&sums).to_owned())
    };
    assert_eq!(seen(&file(""), owning(1, 1), "cruiser"), (FleetCapUse { used: 2, max: 5, own: 2 }, "below".into()));
    assert_eq!(seen(&file(""), owning(2, 0), "cruiser"), (FleetCapUse { used: 4, max: 4, own: 2 }, "at".into()));
    assert_eq!(seen(&file(""), owning(3, 0), "frigate"), (FleetCapUse { used: 6, max: 4, own: -1 }, "over".into()));
    assert_eq!(seen(&file("simpleCapMode = 1\n"), owning(3, 1), "frigate"), (FleetCapUse { used: 1, max: 4, own: 1 }, "below".into()));
}

#[test]
fn builds_in_progress_count_unless_count_constructions_is_off() {
    // 1 cruiser (2) + 1 frigate owned + 1 in the queue = 4: full.
    let db = load(CAP);
    assert_eq!(gate(&db, &Building(owning(1, 1), 1), "frigate", false), full());
    let db = load(&format!("{CAP}countConstructions = 0\n"));
    assert_eq!(gate(&db, &Building(owning(1, 1), 1), "frigate", false), Availability::Available);
}

#[test]
fn an_xml_list_of_the_same_name_governs() {
    // The XML tree defines `capfile` itself: the ODF's maxCap 4 is not applied a second time.
    let db = load(CAP);
    let (tree, _) = TechTree::parse("t.xml", "<techtree><object ODF=\"cruiser\"/><capacitylist name=\"capfile\" maxCapValue=\"100\"><obj capValue=\"1\">cruiser.odf</obj></capacitylist></techtree>");
    assert!(tree.capacity_list("capfile").is_some());
    assert_eq!(tree.availability_for_builder(&db, "cruiser", "yard", &owning(5, 0), false), Availability::Available);
}

/// Install-gated (STA64_TEST_INSTALL + STA64_TEST_MOD, empty for none; skipped otherwise): in a
/// Fo3 install every unit that names a cap file gets its list; elsewhere none does.
#[test]
fn installed_cap_files_load() {
    let (Ok(root), Ok(m)) = (std::env::var("STA64_TEST_INSTALL"), std::env::var("STA64_TEST_MOD")) else { return };
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let named = db.units().filter(|u| u.raw.str("fleetCapFile").is_some()).count();
    let capped = db.units().filter(|u| u.fleet_cap.is_some()).count();
    eprintln!("{:?}: {named} units name a cap file, {capped} carry one", db.profile());
    let reads = matches!(db.profile(), Profile::Fo3 | Profile::Native);
    assert_eq!(capped, if reads { named } else { 0 });
}
