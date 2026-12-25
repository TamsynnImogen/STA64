use std::path::Path;
use std::sync::Arc;

use super::*;
use crate::frontend::campaign::tests::{FakeHost, source};
use crate::save::{SaveDir, SavePlugin, tests::drain};
use crate::shared::saves::{LoadMatch, LoadOutcome, SaveAvailability, SaveBlock, SaveMatch, SaveOutcome};
use crate::sim_link::{BenchDriven, ContentRes};
use crate::shared::mounted::Mounted;
use sta_mission::campaign::{CampaignBook, ShellLayout};
use sta_sim::command::CommandKind;
use sta_sim::replay::Replay;

const SCRIPT: &str = r#"
include('stock.lua')
local receiver = {}
local count = 0
local response = 0
TextInput:hook('stock', receiver, function(_, text) response = tonumber(text) end, nil, '^%d+$')
MMM.register(function(t)
    count = count + 1
    if count == 1 then A2.DisableSave() end
    if count == 3 then A2.EnableSave() end
    if count % 4 == 0 then Player(0).resources.dilithium = amount + response + count end
    if t > 1e9 then Mission:finish(true, 0) end
end)
"#;

fn build_map(
    mut commands: Commands,
    active: Res<ActiveMatch>,
    launch: Res<MissionLaunch>,
    screen: Res<ScreenData>,
    mount: Res<Mounted>,
    link: Option<Res<SimLink>>,
    scene: Option<Res<MenuScene>>,
) {
    if !active.requested || link.is_some() || scene.is_some() {
        return;
    }
    let bytes = mount.0.read(&format!("bzn/{}.bzn", launch.map)).unwrap().unwrap();
    let map = sta_bzn::parse(&bytes).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&mount.0);
    let content = crate::map::with_match_tech_tree(screen.content.clone(), &mount.0, &index, crate::map::MatchTree::Map(&map.tech_tree_file), &launch.map);
    let side = crate::map::build_mission_sim(&map, &launch.map, &content, &index, &mount.0, &screen.races, &launch);
    let handle = side.mission.unwrap().unwrap().handle;
    let link = SimLink::new(Box::new(side.sim), Box::new(LocalRouter::new()), launch.player())
        .with_controllers(side.controllers)
        .with_replay(Replay::new(&side.setup))
        .with_mission_journal(true);
    commands.insert_resource(ContentRes(side.setup.content));
    commands.insert_resource(link);
    commands.insert_resource(handle.removals());
    commands.insert_resource(handle);
}

fn save_app(dir: &Path, helper: &str) -> App {
    let src = Arc::new(source(false).with("missions/syn_tut1.lua", SCRIPT).with("missions/stock.lua", helper));
    let book = CampaignBook::load(&*src, ShellLayout::Armada2);
    let campaigns = Campaigns::new(book, Arc::new(FakeHost(src)), crate::frontend::campaign::ProgressStore::none());
    let mut vfs = sta_vfs::Vfs::default();
    vfs.push_dir("campaign".into(), dir.to_owned()).unwrap();
    save_app_with(campaigns, vfs, dir)
}

fn save_app_with(campaigns: Campaigns, vfs: sta_vfs::Vfs, dir: &Path) -> App {
    let mut app = base(campaigns);
    app.insert_resource(Mounted(vfs))
        .insert_resource(SaveDir(Some(dir.join("saves"))))
        .insert_resource(BenchDriven)
        .add_plugins(SavePlugin)
        .add_systems(Update, build_map.run_if(resource_exists::<ActiveMatch>).run_if(resource_exists::<MissionLaunch>));
    app
}

fn tick(app: &mut App) -> u64 {
    let mut link = app.world_mut().resource_mut::<SimLink>();
    link.tick().expect("the simulation advanced");
    link.curr().digest
}

fn wait_for_load(app: &mut App) -> Vec<LoadOutcome> {
    let until = std::time::Instant::now() + Duration::from_secs(20);
    while std::time::Instant::now() < until {
        app.update();
        let outcomes = drain::<LoadOutcome>(app);
        if !outcomes.is_empty() { return outcomes; }
        std::thread::yield_now();
    }
    panic!("load did not produce an outcome");
}

#[test]
fn a_campaign_save_replays_input_and_script_state_in_a_fresh_app() {
    let dir = temp_dir("save-replay");
    let map = sta_bzn::Map { file_name: "syn_tut1.bzn".into(), size: [8_000.0, 1_000.0, 8_000.0], ..Default::default() };
    std::fs::create_dir(dir.join("bzn")).unwrap();
    std::fs::write(dir.join("bzn/syn_tut1.bzn"), sta_bzn::write::write(&map).unwrap()).unwrap();

    let mut live = save_app(&dir, "amount = 100");
    start_direct(&mut live);
    tick(&mut live);
    live.update();
    assert_eq!(live.world().resource::<SaveAvailability>().0, Some(SaveBlock::MissionDisabled));
    live.world_mut().resource_mut::<SimLink>().submit(CommandKind::MissionText { text: "27".into() });
    for _ in 2..=8 { tick(&mut live); }
    assert!(live.world().resource::<SimLink>().in_flight().iter().any(|c| c.player == PlayerId::SCRIPT));
    live.world_mut().write_message(SaveMatch { description: "tutorial".into(), overwrite: None });
    live.update();
    let saved = drain::<SaveOutcome>(&mut live);
    let [SaveOutcome::Saved { path, tick: 8 }] = saved.as_slice() else { panic!("{saved:?}"); };

    let mut resumed = save_app(&dir, "amount = 100");
    settle(&mut resumed, 4);
    resumed.world_mut().write_message(LoadMatch { path: path.clone() });
    let outcomes = wait_for_load(&mut resumed);
    assert!(matches!(outcomes.as_slice(), [LoadOutcome::Loaded { tick: 8, .. }]), "{outcomes:?}");
    until(&mut resumed, 300, |a| state(a) == AppState::InGame);
    assert_eq!(resumed.world().resource::<MissionRun>().campaign, "tutorials");
    assert_eq!(resumed.world().resource::<SimLink>().in_flight(), live.world().resource::<SimLink>().in_flight());
    assert_eq!(resumed.world().resource::<SimLink>().next_seq(), 1);
    for _ in 9..=28 { assert_eq!(tick(&mut resumed), tick(&mut live)); }
    assert_eq!(resumed.world().resource::<SimLink>().replay(), live.world().resource::<SimLink>().replay());

    // The same book and BZN with a changed include must leave a running mission intact.
    let mut changed = save_app(&dir, "amount = 200");
    start_direct(&mut changed);
    let before = tick(&mut changed);
    changed.world_mut().write_message(LoadMatch { path: path.clone() });
    let refused = wait_for_load(&mut changed);
    assert!(matches!(refused.as_slice(), [LoadOutcome::Refused { reason, .. }] if reason.contains("different commands")), "{refused:?}");
    assert_eq!(state(&changed), AppState::InGame);
    assert_eq!(changed.world().resource::<SimLink>().curr().digest, before);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Complete waits deterministically in the windowless harness. The input is
/// routed through the same command stream as a reply in the real client.
fn installed_tick(app: &mut App) -> u64 {
    use sta_sim::present::{MissionReply, Presentation};
    let mut link = app.world_mut().resource_mut::<SimLink>();
    for event in link.tick().unwrap() {
        let SimEvent::Present(presentation) = event else { continue; };
        let reply = match presentation {
            Presentation::Sound { id, .. } => MissionReply::SoundDone(id),
            Presentation::Movie { .. } | Presentation::BridgeMovie { plays: 0.., .. } => MissionReply::MovieDone,
            Presentation::WaitForKey { id } => MissionReply::EnterKeyDone(id),
            Presentation::Cineractive { on: true, skippable: true } => MissionReply::CineractiveSkipped,
            _ => continue,
        };
        link.submit_mission_reply(reply);
    }
    link.curr().digest
}

#[test]
fn install_gated_stock_armada_campaigns_resume_with_the_same_future_ticks() {
    for (install_env, converted_env, opening) in [
        ("STA64_TEST_A1_INSTALL", "STA64_TEST_A1_CONVERTED", "fed1.bzn"),
        ("STA64_TEST_A2_STOCK_INSTALL", "STA64_TEST_A2_CONVERTED", "a2_fed01.bzn"),
    ] {
        let (Ok(install), Ok(converted)) = (std::env::var(install_env), std::env::var(converted_env)) else {
            eprintln!("SKIP: set {install_env} and {converted_env} to the original install and converted campaign folder");
            continue;
        };
        let dir = temp_dir("stock-save");
        let root = Path::new(&install);
        let vfs = sta_vfs::Vfs::mount_install(root, None).unwrap();
        let campaigns = || load_campaigns_with(&vfs, Some(root), None, Some(Path::new(&converted)), |_| crate::frontend::campaign::ProgressStore::none()).unwrap().0;
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (content, _) = sta_content::ContentDb::load(&vfs, &index).unwrap();
        let (races, _) = sta_content::Races::load(&vfs, &index);
        let content = Arc::new(content);
        let races = Arc::new(races);
        let app = || {
            let mut app = save_app_with(campaigns(), vfs.clone(), &dir);
            let mut screen = app.world_mut().resource_mut::<ScreenData>();
            screen.content = content.clone();
            screen.races = races.clone();
            app
        };

        let mut live = app();
        let campaign = live.world().resource::<Campaigns>().book.campaigns.iter()
            .find(|c| c.missions.first().is_some_and(|m| m.bzn.eq_ignore_ascii_case(opening)))
            .unwrap_or_else(|| panic!("the mount lacks {opening}")).id.clone();
        settle(&mut live, 4);
        live.world_mut().write_message(crate::frontend::campaign::StartMission { campaign, mission: 0 });
        until(&mut live, 300, |a| state(a) == AppState::InGame);
        for _ in 0..360 {
            installed_tick(&mut live);
            live.update();
        }
        for _ in 360..6000 {
            if live.world().resource::<SaveAvailability>().0.is_none() { break; }
            installed_tick(&mut live);
            live.update();
        }
        let at = live.world().resource::<SimLink>().curr().tick;
        live.world_mut().write_message(SaveMatch { description: opening.into(), overwrite: None });
        live.update();
        let saved = drain::<SaveOutcome>(&mut live);
        let [SaveOutcome::Saved { path, tick }] = saved.as_slice() else { panic!("{opening} at tick {at}: {saved:?}"); };
        assert_eq!(*tick, at);

        let mut resumed = app();
        settle(&mut resumed, 4);
        resumed.world_mut().write_message(LoadMatch { path: path.clone() });
        let outcomes = wait_for_load(&mut resumed);
        assert!(matches!(outcomes.as_slice(), [LoadOutcome::Loaded { tick, .. }] if *tick == at), "{opening}: {outcomes:?}");
        until(&mut resumed, 300, |a| state(a) == AppState::InGame);
        for _ in 0..90 { assert_eq!(installed_tick(&mut live), installed_tick(&mut resumed), "{opening}"); }
        assert_eq!(live.world().resource::<SimLink>().replay(), resumed.world().resource::<SimLink>().replay());
        eprintln!("{opening}: restored tick {at} and matched the next 90 ticks");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
