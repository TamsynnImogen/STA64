//! What a Roots effect object builds with a replacement weapon of its own, such as the ships that arrive at a called
//! place: each result once, for the object's owner, and the object goes. See docs/GATED_TESTS.md.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use sta_content::lifecycle::{Owner, U_BALL_CLASS};
use sta_content::{ContentDb, MapDef, OdfIndex, Profile, Races};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};
use sta_testkit::Kind;

#[test]
fn an_installed_effect_object_builds_its_replacements_once() {
    let Some(vfs) = sta_testkit::install_with_mod(Kind::ModFamily).and_then(|install| install.mount()) else { return };
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), Profile::Fo4);
    let db = Arc::new(db);
    let races = Races::load(&vfs, &index).0;
    let names = sta_content::race::skirmish_races(&races, &db);
    let mut paths: Vec<_> = vfs.list("bzn").into_iter().filter(|p| p.ends_with(".bzn")).collect();
    paths.sort();
    // A match with starting units, because a side without any is out at once.
    let map = Arc::new(paths.into_iter().find_map(|path| {
        let source = sta_bzn::parse(&vfs.read(&path)?.ok()?).ok()?;
        let map = source.mission_type.trim().to_ascii_lowercase().starts_with("mp").then(|| MapDef::convert_bzn_in(&source, &db, &vfs, &index).map)?;
        (map.starts.len() >= 2).then_some(map)
    }).expect("a skirmish map"));
    let players = (0..2).map(|i| PlayerSetup {
        id: PlayerId(i), team: TeamId(i), race: names[usize::from(i) % names.len()].clone(), control: Control::Human,
    }).collect();
    let mut start = Sim::from_setup_with_starts(&GameSetup { seed: 5, map, content: db.clone(), players, options: GameOptions::default() }, &races).0;
    // The start's own effect objects are gone by then.
    for _ in 0..150 {
        start.step(&[]);
    }
    let (mut checked, mut wrong) = (0, Vec::new());
    for def in db.units() {
        let Some(key) = db.key(&def.odf) else { continue };
        if !def.class.0.eq_ignore_ascii_case(U_BALL_CLASS) {
            continue;
        }
        let life = def.life.unwrap_or(1).max(1);
        // The weapons that act once in the object's life for a player's side.
        let once: Vec<_> = def.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key)?.replace.as_ref())
            .filter(|r| r.fires_for(Owner::Player) && r.mode == 0 && r.delay < life && (r.options.cycle == 0 || r.options.cycle >= life)).collect();
        let classes: BTreeSet<_> = once.iter().flat_map(|r| &r.entries).flat_map(|entry| &entry.classes).filter_map(|class| db.key(&class.odf)).collect();
        let most: usize = once.iter().map(|r| r.entries.len()).sum();
        if classes.is_empty() {
            continue;
        }
        let mut sim = start.clone();
        let spawn = |odf, x: i32| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Spawn {
            odf, player: PlayerId(0), pos: Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, heading: (Fixed::ZERO, Fixed::ONE),
        }) };
        // A ship that warps in takes its owner's tech test, so the owner has what the tree asks for.
        let needed: BTreeSet<_> = db.tech_tree().into_iter().flat_map(|tree| classes.iter().flat_map(|&class| tree.prerequisites_deep(db.name(class).unwrap())))
            .filter_map(|odf| db.key(&odf)).collect();
        for &odf in &needed {
            sim.step(&[spawn(odf, 1500)]);
        }
        let before: BTreeSet<_> = sim.view().units.iter().map(|u| u.id).collect();
        sim.step(&[spawn(key, 0)]);
        // The last owner of every object of those classes that was ever there. A ship that warps in has none until it is
        // admitted; one that is refused, such as one above the owner's limit, leaves the map without one (`warp_in`).
        let mut owners = BTreeMap::new();
        for tick in 0.. {
            let mut flying = false;
            for u in sim.view().units.iter().filter(|u| classes.contains(&u.def) && !before.contains(&u.id)) {
                owners.insert(u.id, u.owner);
                flying |= !u.owner.is_player();
            }
            if tick > life + 300 && !flying {
                break;
            }
            assert!(tick < life + 9000, "{}: a ship neither arrives nor leaves", def.odf);
            sim.step(&[]);
        }
        let count = |owned: bool| owners.values().filter(|owner| owner.is_player() == owned).count();
        println!("{}: {} of at most {most} built, {} for the owner, {} refused", def.odf, owners.len(), count(true), count(false));
        let own = owners.values().all(|&owner| owner == PlayerId(0) || !owner.is_player());
        if owners.len() > most || count(true) == 0 || !own || sim.view().units.iter().any(|u| u.def == key) {
            wrong.push(def.odf.clone());
        }
        checked += 1;
    }
    assert!(checked > 0);
    assert!(wrong.is_empty(), "not built once for the owner, or the object stayed: {wrong:?}");
}
