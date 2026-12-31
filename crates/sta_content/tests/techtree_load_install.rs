//! Install-gated: `ContentDb::load` finds and loads the skirmish tech tree
//! (`tech1`) of a real install, and the NotListed rule (SIM-09 blocks what the
//! tree does not list) does not block a real game's first build.
//!
//! For each race with a start station (a builder the tree lets a player with
//! nothing own, as the sim does when the map places the station), prints the tree, and its build list with only that
//! station owned. When every such station is blocked, also check the complete
//! authored standard start. A producer can require another starting unit.
//!
//! - STA64_TEST_INSTALL (+ STA64_TEST_MOD): a Fleet Operations / Roots install.
//! - STA64_TEST_DIR: a plain game folder (A1 / A2 retail) mounted as one layer;
//!   STA64_TEST_TT_DIRS also names plain folders, path-separated.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use sta_content::{Availability, ContentDb, OdfIndex, Owned};
use sta_vfs::Vfs;

/// Count tech-eligible slots for both callers. An AI plan may waive a
/// requirement, so its count must never establish player eligibility.
/// Missing ODFs are not usable producers or products.
fn standard_options(db: &ContentDb, race: &str, units: &[sta_core::ContentKey]) -> (usize, usize) {
    let tree = db.tech_tree().expect("tech tree");
    let start = units.iter().filter_map(|&key| db.unit(key));
    let owned = start.clone().fold(Owned::new(race), |state, unit| state.with(&unit.odf, 1));
    let plan = db.instant_action_aip(race).filter(|plan| plan.skips_technology_check());
    let listed: Vec<String> = plan.and_then(|plan| plan.build_list("the_build_list")).into_iter().flatten()
        .map(|row| sta_content::techtree::stem(&row.unit)).collect();
    let (mut player, mut ai) = (0, 0);
    for unit in start {
        for item in &unit.build.list {
            if db.unit(item.key).is_none() {
                continue;
            }
            player += usize::from(tree.availability_for_builder(db, &item.odf, &unit.odf, &owned, false).is_available());
            ai += usize::from(tree.allows_ai_build(db, &item.odf, &unit.odf, &owned, listed.contains(&sta_content::techtree::stem(&item.odf))));
        }
    }
    (player, ai)
}

#[test]
fn a_starting_yard_needs_the_other_starting_unit() {
    use sta_content::{DefRef, TechTree, UnitDef};
    let mut yard = UnitDef::new("yard", "shipyard");
    yard.build.list.push(DefRef::new("probe"));
    let (tree, warnings) = TechTree::parse("start.tt", "yard 0\nrelay 0\nprobe 2 yard relay\n");
    assert!(warnings.is_empty());
    let db = ContentDb::builder().unit(yard).unit(UnitDef::new("relay", "station"))
        .unit(UnitDef::new("probe", "craft")).tech_tree(tree).build().unwrap();
    let yard = db.key("yard").unwrap();
    let relay = db.key("relay").unwrap();
    assert_eq!(standard_options(&db, "blue", &[]), (0, 0));
    assert_eq!(standard_options(&db, "blue", &[yard]), (0, 0));
    assert_eq!(standard_options(&db, "blue", &[relay]), (0, 0));
    assert_eq!(standard_options(&db, "blue", &[yard, relay]), (1, 1));
}

fn check(label: &str, vfs: &Vfs) {
    let (index, _) = OdfIndex::build(vfs);
    let (db, warnings) = ContentDb::load(vfs, &index).unwrap();
    let tree = db.tech_tree().unwrap_or_else(|| panic!("{label}: no tech tree loaded; warnings: {:?}", warnings.iter().filter(|w| w.file == "tech1").collect::<Vec<_>>()));
    eprintln!(
        "{label}: tree {} from {:?}, {} entries, {} capacity lists, {} load warnings in all, {} defs",
        tree.name,
        tree.files(),
        tree.len(),
        tree.capacity_lists().count(),
        warnings.len(),
        db.len()
    );
    let (catalogue, _) = sta_content::Races::load(vfs, &index);
    let mut races: BTreeSet<&str> = db.units().map(|u| u.race.as_str()).filter(|r| !r.is_empty()).collect();
    races.insert("");
    let mut playable = 0;
    let mut dead_races: Vec<String> = Vec::new();
    for race in races {
        // Start stations: they build something, and the tree needs nothing
        // owned for one (a station is placed by the map, not built).
        let stations: Vec<_> = db
            .units()
            .filter(|u| u.race == race && !u.build.list.is_empty())
            .filter(|u| tree.availability(&u.odf, &Owned::new(race)) == Availability::Available)
            .collect();
        // Many stations are upgrades of one another; print the one with the
        // most available options, and how many there are.
        let rows: Vec<_> = stations
            .iter()
            .map(|st| {
                let owned = Owned::new(race).with(&st.odf, 1);
                (st.odf.as_str(), tree.build_options(&db, &st.odf, &owned, false))
            })
            .collect();
        let avail = |o: &[sta_content::BuildOption]| o.iter().filter(|o| o.availability.is_available()).count();
        playable += rows.iter().filter(|(_, o)| avail(o) > 0).count();
        if !race.is_empty() && !rows.is_empty() && rows.iter().all(|(_, o)| avail(o) == 0) {
            // Use only an authored playable race. A generated default fleet
            // for an unknown label would turn a real failure into a pass.
            let (player, ai) = catalogue.get_playable(race).map_or((0, 0), |_| {
                standard_options(&db, race, &catalogue.loadout(&db, race).units)
            });
            eprintln!("{race}: no single-station options, authored start permits {player} player and {ai} AI slots");
            if player == 0 {
                dead_races.push(race.to_owned());
            } else {
                playable += 1;
            }
        }
        // Build options of any start station that the tree does not list at
        // all: the sim blocks these, whatever is owned.
        let unlisted: BTreeSet<&str> =
            rows.iter().flat_map(|(_, o)| o.iter().filter(|o| o.availability == Availability::NotListed).map(|o| o.def.odf.as_str())).collect();
        if !unlisted.is_empty() {
            eprintln!("  {race:>16}: not listed in the tree: {unlisted:?}");
        }
        if let Some((odf, opts)) = rows.iter().max_by_key(|(_, o)| avail(o)) {
            let first: Vec<&str> = opts.iter().filter(|o| o.availability.is_available()).map(|o| o.def.odf.as_str()).take(4).collect();
            let not_listed = opts.iter().filter(|o| o.availability == Availability::NotListed).count();
            eprintln!(
                "  {race:>16}: {} start stations; {odf}: {} options, {} available, {not_listed} not listed; e.g. {first:?}",
                rows.len(),
                opts.len(),
                avail(opts)
            );
        }
    }
    assert!(playable > 0, "{label}: no start has an available build option");
    // Every race with an inferred base needs a viable opening.
    assert!(dead_races.is_empty(), "{label}: races with no available build option on either start: {dead_races:?}");
}

/// The NotListed rule (`TechTree::availability_for_builder`): counts, per
/// install, the (builder, item) slots the tree does not list, checks that
/// every one stays blocked for humans and AI seats alike (no game offers an
/// unlisted item), and, on Fleet Ops 4.0, that the `*Z` main bases the tree
/// leaves out are offered to nobody from the `*ZS` construction ships.
fn not_listed_rule(label: &str, vfs: &Vfs, fo4: bool) {
    let (index, _) = OdfIndex::build(vfs);
    let (db, _) = ContentDb::load(vfs, &index).unwrap();
    let tree = db.tech_tree().expect("tech tree");
    // A player owning one of everything: nothing is Locked then, so only
    // the NotListed rule decides.
    let everything = |race: &str| db.units().fold(Owned::new(race), |o, u| o.with(&u.odf, 1));
    let mut unlisted = BTreeSet::new();
    for b in db.units() {
        let st = everything(&b.race);
        for item in &b.build.list {
            if tree.availability(&item.odf, &st) != Availability::NotListed {
                continue;
            }
            unlisted.insert((b.odf.as_str(), item.odf.as_str()));
            for ai in [false, true] {
                let a = tree.availability_for_builder(&db, &item.odf, &b.odf, &st, ai);
                assert!(!a.is_available(), "{label}: unlisted {} offered from {} (ai {ai})", item.odf, b.odf);
            }
        }
    }
    let items = unlisted.iter().map(|p| p.1).collect::<BTreeSet<_>>().len();
    eprintln!("{label}: NotListed slots (distinct items), all blocked: {} ({items})", unlisted.len());
    if !fo4 {
        return;
    }
    // Each Z main base: offered to nobody from the `*ZS` ships that carry it
    // as a bare slot, with only the ship and the start base (its Y twin) owned.
    for z in ["fed_outpostZ", "rom_starbaseZ", "bor_assi_matrixZ", "dom_cloning_facZ", "kli_kahless_stationZ"] {
        let ships: Vec<_> = db.units().filter(|u| u.odf.to_ascii_lowercase().ends_with("zs") && u.build.list.iter().any(|d| d.odf.eq_ignore_ascii_case(z))).collect();
        assert!(!ships.is_empty(), "{label}: no *ZS ship builds {z}");
        assert_eq!(tree.availability(z, &Owned::new(&ships[0].race)), Availability::NotListed, "{label}: {z} is listed after all");
        let y = format!("{}Y", &z[..z.len() - 1]);
        for ship in &ships {
            let owned = Owned::new(&ship.race).with(&ship.odf, 1).with(&y, 1);
            for ai in [false, true] {
                assert!(!tree.availability_for_builder(&db, z, &ship.odf, &owned, ai).is_available(), "{label}: {z} offered from {} (ai {ai})", ship.odf);
            }
        }
    }
}

#[test]
fn the_installed_tech_tree_loads_and_the_start_station_can_build() {
    if let Ok(root) = std::env::var("STA64_TEST_INSTALL") {
        let m = std::env::var("STA64_TEST_MOD").ok();
        let vfs = Vfs::mount_install(Path::new(&root), m.as_deref()).unwrap();
        check(m.as_deref().unwrap_or("Data"), &vfs);
        not_listed_rule(m.as_deref().unwrap_or("Data"), &vfs, m.as_deref() == Some("Fleet Ops 4.0"));
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("STA64_TEST_TT_DIRS").map(|d| std::env::split_paths(&d).collect()).unwrap_or_default();
    dirs.extend(std::env::var_os("STA64_TEST_DIR").map(PathBuf::from));
    for dir in dirs {
        let mut vfs = Vfs::default();
        vfs.push_dir("root".into(), dir.clone()).unwrap();
        check(&dir.display().to_string(), &vfs);
        not_listed_rule(&dir.display().to_string(), &vfs, false);
    }
}
