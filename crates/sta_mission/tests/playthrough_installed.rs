//! LUA-17: stock campaign missions played to the end by the playthrough driver
//! (`sta_mission::playthrough`), install-gated.
//!
//! Each test converts from the install named by its variable with the Rust converter
//! (`sta_mission_convert`, the library the game calls; no Python, no `objdump`) into a temporary
//! folder that is removed with the test, mounts the output over the install and plays a mission
//! with a scripted player that gives orders through the normal command interface. The Armada I
//! full-match plans come from `STA64_TEST_A1_PLAYTHROUGH_PLANS` in the private research workspace.
//! Tests skip when a required install or fixture setting is absent. See `docs/GATED_TESTS.md`.

#[path = "support/convert.rs"]
mod support;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sta_mission::campaign::{CampaignBook, CampaignMission, MissionHost, VfsHost};
use sta_mission::playthrough::{Config, Playthrough, play};

/// The install with `conv` mounted over it: its book and host.
fn mounted(install: &str, conv: &support::Conversion) -> (CampaignBook, VfsHost) {
    let mut vfs = sta_vfs::Vfs::mount_install(Path::new(install), None).expect("mount install");
    vfs.push_dir("converted".into(), conv.dir()).expect("mount converted");
    let book = CampaignBook::load_vfs(&vfs);
    (book, VfsHost::load(Arc::new(vfs)).expect("content"))
}

// The slot is STA64's own menu identifier. Its missions come from the current mount.
const FIRST_STORY: &str = "federation";
const A1_INSTALL: &str = "STA64_TEST_A1_INSTALL";
const A1_PLANS: &str = "STA64_TEST_A1_PLAYTHROUGH_PLANS";
const IDLE_PLAN: &str = include_str!("playthrough/idle.lua");

fn story_mission(book: &CampaignBook, index: usize) -> &CampaignMission {
    book.campaign(FIRST_STORY)
        .and_then(|campaign| campaign.missions.get(index))
        .unwrap_or_else(|| panic!("the first story campaign has no entry at index {index}"))
}

fn play_story(host: &VfsHost, book: &CampaignBook, index: usize, plan: &str, ticks: u64) -> Playthrough {
    let config = Config { ticks, plan: Some(plan.to_owned()), seed: 1 };
    play(host, book, FIRST_STORY, index, &config).expect("starts")
}

fn a1_install() -> Option<PathBuf> {
    std::env::var_os(A1_INSTALL).filter(|p| !p.is_empty()).map(PathBuf::from).or_else(|| {
        eprintln!("SKIP: set {A1_INSTALL} (needs an Armada I install)");
        None
    })
}

fn a1_fixture(plan_name: &str) -> Option<(PathBuf, String)> {
    let install = a1_install()?;
    let Some(folder) = std::env::var_os(A1_PLANS).filter(|p| !p.is_empty()) else {
        eprintln!("SKIP: set {A1_PLANS} (needs the private Armada I playthrough plans)");
        return None;
    };
    let plan = std::fs::read_to_string(Path::new(&folder).join(plan_name))
        .unwrap_or_else(|error| panic!("could not read {plan_name} from {A1_PLANS}: {error}"));
    Some((install, plan))
}

/// Discover the selected map in the install, convert just its script, then read the mounted
/// mission's briefing references independently of the playthrough log.
fn play_a1_story(install: &Path, index: usize, plan: &str, ticks: u64) -> (Playthrough, Vec<String>) {
    let mut vfs = sta_vfs::Vfs::mount_install(install, None).expect("mount install");
    let book = CampaignBook::load_vfs(&vfs);
    let stem = story_mission(&book, index).stem();
    let conv = support::convert(install, "playthrough", &[stem], false);
    assert!(conv.run.written().contains(&format!("{}.lua", stem.to_ascii_lowercase())), "the selected entry converted");
    vfs.push_dir("converted".into(), conv.dir()).expect("mount converted");
    let book = CampaignBook::load_vfs(&vfs);
    let briefings = story_mission(&book, index).objective_files.clone();
    let host = VfsHost::load(Arc::new(vfs)).expect("installed content");
    (play_story(&host, &book, index, plan, ticks), briefings)
}

fn dump(p: &Playthrough) -> String {
    p.events
        .iter()
        .filter(|e| !matches!(e.kind, "call" | "camera" | "spawned" | "order" | "step" | "present"))
        .map(|e| format!("{:8.1} {:<12} {}", e.secs(), e.kind, e.what.lines().next().unwrap_or("")))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a1_installed_campaign_applies_the_maps_technology_tree() {
    let Some(install) = a1_install() else { return };
    let vfs = sta_vfs::Vfs::mount_install(&install, None).expect("mount install");
    let book = CampaignBook::load_vfs(&vfs);
    let host = VfsHost::load(Arc::new(vfs)).expect("installed content");
    let (campaign, mission, expected) = book.campaigns.iter().find_map(|campaign| {
        campaign.missions.iter().filter(|mission| mission.map_present).find_map(|mission| {
            let (tree, _) = host.content.with_named_map_tech_tree(&host.vfs, mission.stem());
            tree.filter(|content| content.hash() != host.content.hash()).map(|content| (campaign, mission, content))
        })
    }).expect("an installed campaign mission has a distinct map technology tree");
    let setup = host.game_setup(campaign, mission, 1).expect("mission setup");
    assert_ne!(host.content.hash(), expected.hash());
    assert_eq!(setup.content.hash(), expected.hash());
}

/// An Armada I campaign mission played to a win by its plan: the briefings come in their order,
/// control is released before the first objective is shown, and the script raises no error.
#[test]
fn a1_installed_first_story_mission_can_be_won() {
    let Some((install, plan)) = a1_fixture("first-story-win.lua") else { return };
    let (p, expected) = play_a1_story(&install, 0, &plan, 30 * 60 * 40);
    let log = dump(&p);
    assert!(p.outcome.is_some_and(|o| o.won), "not won:\n{log}");
    assert!(!expected.is_empty(), "the converted mission names no briefings");
    let mut shown = p.of("briefing").map(|e| e.what.rsplit('/').next().unwrap_or(&e.what));
    for want in expected {
        assert!(shown.any(|name| name.eq_ignore_ascii_case(&want)), "missing or out-of-order briefing:\n{log}");
    }
    // Control is released (the opening cineractive ends) before the first objective is shown.
    let released = p.of("present").find(|e| e.what.contains("Cineractive { on: false")).map(|e| e.tick);
    let first = p.of("objective").next().map(|e| e.tick);
    assert!(released.is_some() && released <= first, "opening:\n{log}");
    assert!(p.of("error").next().is_none(), "script errors:\n{log}");
}

/// A second Armada I campaign mission. Rule under test: orders for the units of a seat that has
/// been eliminated still reach the sim (units of that seat first seen after the elimination act),
/// and the mission's end rule can still hold afterwards (the win).
#[test]
fn a1_installed_second_story_mission_has_active_reinforcements_after_elimination() {
    let Some((install, plan)) = a1_fixture("second-story-win.lua") else { return };
    let (p, _) = play_a1_story(&install, 1, &plan, 30 * 60 * 30);
    let log = dump(&p);
    let eliminated = p.of("eliminated").next().unwrap_or_else(|| panic!("no seat was eliminated:\n{log}"));
    // Get the reinforcement roster from the spawn events. Every member must act, and
    // the mission can still be won afterwards.
    let reinforcements: Vec<_> = p.of("spawned").filter_map(|e| {
        let (seat, unit) = e.what.split_once(' ')?;
        let (_, id) = unit.rsplit_once(" #")?;
        (e.tick > eliminated.tick && seat == eliminated.what).then_some(id)
    }).collect();
    assert!(!reinforcements.is_empty(), "the eliminated seat spawned no reinforcements:\n{log}");
    let acted: std::collections::HashSet<_> = p.of("plan").filter_map(|e| e.what.strip_prefix("acted ")).collect();
    for id in reinforcements {
        assert!(acted.contains(id), "reinforcement #{id} did not act:\n{log}");
    }
    assert!(p.outcome.is_some_and(|o| o.won), "not won:\n{log}");
}

/// The lose condition of the first story mission, reached by its losing plan.
#[test]
fn a1_installed_first_story_mission_can_be_lost() {
    let Some((install, plan)) = a1_fixture("first-story-loss.lua") else { return };
    let (p, _) = play_a1_story(&install, 0, &plan, 30 * 60 * 20);
    let log = dump(&p);
    assert!(p.outcome.is_some_and(|o| !o.won), "not lost:\n{log}");
}

/// Armada II, the first mission of the first story campaign (STA64's campaign slot `federation`,
/// its first entry; which map that is comes from the install). Its opening sets the relation
/// between the player's team and another team in both directions (SIM-63). Rule under test: with
/// the relation honoured, nothing of the player's seat is destroyed while the opening runs, and
/// the opening does not end the mission.
#[test]
fn a2_installed_first_story_mission_opening_destroys_none_of_the_players_ships() {
    let Ok(install) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_A2_STOCK_INSTALL (needs a stock Armada II install)");
        return;
    };
    let conv = support::convert(Path::new(&install), "playthrough-a2", &[], false);
    let (book, host) = mounted(&install, &conv);
    let first = story_mission(&book, 0);
    assert!(conv.run.written().contains(&format!("{}.lua", first.stem().to_ascii_lowercase())), "its script was converted");
    let p = play_story(&host, &book, first.index, IDLE_PLAN, 30 * 70);
    let log = dump(&p);
    // the opening really ran: the script changed a relation and showed something
    assert!(p.of("present").next().is_some(), "the opening presented nothing:\n{log}");
    let lost: Vec<_> = p.of("destroyed").filter(|e| e.what.starts_with("p0 ")).map(|e| e.what.clone()).collect();
    assert!(lost.is_empty(), "the player's ships were destroyed in the opening: {lost:?}\n{log}");
    assert!(p.outcome.is_none(), "the opening ended the mission:\n{log}");
}

/// #1438: the second mission of that campaign has a line that waits for the player to see an
/// allied team's object. The ally's own sight must not satisfy it: the opening asks for one
/// message, its own.
#[test]
fn a2_installed_second_story_mission_opening_requests_one_message() {
    let Ok(install) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_A2_STOCK_INSTALL (needs a stock Armada II install)");
        return;
    };
    let conv = support::convert(Path::new(&install), "playthrough-a2-opening", &[], false);
    let (book, host) = mounted(&install, &conv);
    let second = story_mission(&book, 1);
    assert!(conv.run.written().contains(&format!("{}.lua", second.stem().to_ascii_lowercase())), "its script was converted");
    let p = play_story(&host, &book, second.index, IDLE_PLAN, 30 * 10);
    let lines = p.of("present").filter(|e| e.what.starts_with("Sound {")).count();
    assert_eq!(lines, 1, "{}", dump(&p));
}
