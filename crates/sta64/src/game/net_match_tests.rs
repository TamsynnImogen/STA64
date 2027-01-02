//! A match from the lobby, played by several client `App`s in lockstep (INT-M5). Everything
//! is headless: no window, no GPU, no audio. The clients connect through a relay in this
//! process on 127.0.0.1 with an OS-chosen port; every wait is a loop on a real condition with
//! a deadline (a 1 ms yield between polls, never a fixed sleep standing in for an event), and
//! no test assumes two connections are ordered against each other.
//!
//! Each client is the front end flow (`FlowPlugin`: loading, the match, leaving), the lobby
//! screens, the sim link and the net match plugin; the one stand-in is the map view's build
//! (no BZN files with fake content), which runs `build_side` and `link`, the functions
//! `map::rebuild` runs. Scripted commands go into `CommandQueue`, where the input systems put
//! theirs; from there they take the real path (`SimLink::submit`, the router adapter, the
//! lockstep router, the relay, every peer's router, the sim).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use sta_content::{RaceDef, Races};
use sta_core::{PlayerId, Vec3};
use sta_net::lockstep::{Destination, Fault};
use sta_net::proto::{Message, TurnCommands};
use sta_net::resync::{ResyncEvent, ResyncLimits};
use sta_net::transport::{Relay, RelayConfig};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::replay::StartRec;
use sta_sim::setup::Control;
use sta_sim::{EntityId, Sim};

use super::flow::*;
use super::net_match::*;
use super::net_overlay::{DropSeatButton, NetStatus, droppable};
use crate::app::{AppState, configure_sets};
use crate::clock::{AnimClock, ClockMode};
use crate::frontend::lobby::tests::*;
use crate::frontend::lobby::{MpAct, Multiplayer};
use crate::frontend::screens::{Screen, ScreenData, ScreensConfig, ScreensPlugin};
use crate::map::{MapBrowser, MapSeat};
use crate::sim_link::{CommandQueue, SimLink, SimLinkPlugin};

/// How long a wait may go without any peer making progress (a tick run, a line said or shown)
/// before it fails. The deadline follows the work: a slow machine that keeps stepping is never
/// failed for being slow, only a match that stopped moving is.
const STALLED: Duration = Duration::from_secs(60);

/// The lobby-driven matches run one at a time: each spins several apps, a relay and its
/// threads flat out, and eleven at once on a four-core runner (beside the rest of the suite)
/// starved each other into the timeouts of #619.
static ONE_MATCH_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    // A test that failed holding it does not fail the others.
    ONE_MATCH_AT_A_TIME.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What moves while a match is alive: every peer's tick and what it said (not the overlay, whose
/// stall line counts seconds by itself), and which screen and state each app is in.
fn progress(apps: &[App]) -> Vec<(u64, usize, String)> {
    apps.iter()
        .map(|a| {
            let (tick, said) = a.world().get_resource::<NetGame>().map_or((0, 0), |g| (g.tick(), g.read(|s| s.said.len())));
            (tick, said, format!("{:?}", state(a)))
        })
        .collect()
}

/// A deadline that moves on while the apps make progress, under a cap so that a match that
/// keeps running without ever meeting the condition still fails.
struct Watch {
    seen: Vec<(u64, usize, String)>,
    end: Instant,
    cap: Instant,
}

impl Watch {
    fn new(apps: &[App]) -> Watch {
        Watch { seen: progress(apps), end: Instant::now() + STALLED, cap: Instant::now() + 10 * STALLED }
    }

    /// Whether the apps went `STALLED` without progress.
    fn stalled(&mut self, apps: &[App]) -> bool {
        let now = progress(apps);
        if now != self.seen {
            self.seen = now;
            self.end = Instant::now() + STALLED;
        }
        Instant::now() >= self.end || Instant::now() >= self.cap
    }
}

fn race(name: &str, slot: i64) -> RaceDef {
    RaceDef {
        stem: name.into(),
        name: name.into(),
        display_key: None,
        slot: Some(slot),
        interface: None,
        interface_sprites: None, interface_sprites_override_global: false,
        single_player_music: None,
        multiplayer_music: None, music_tracks: Vec::new(),
        standard_units: vec!["fx_yard".into(), "fx_cruiser".into(), "fx_cruiser".into(), "fx_frigate".into()],
        minimal_units: Vec::new(), super_units: Vec::new(),
        stock: [5000, 0, 0, 0],
        lots_stock: [9000, 0, 0, 0],
        normal_crew: Some(200),
        lots_crew: Some(400),
    }
}

/// The fake install, four sides that start with a yard, two cruisers and a frigate each.
fn net_data() -> ScreenData {
    let mut d = ScreenData::fake();
    d.races = Arc::new(Races::from_defs(vec![race("fed", 0), race("kli", 1), race("rom", 2), race("bor", 3)]));
    d
}

fn fast_relay() -> Relay {
    // The default rates are for people: a test steps its clients as fast as it can.
    let cfg = RelayConfig { frames_per_sec: 1_000_000, burst_frames: 1_000_000, bytes_per_sec: 1 << 30, burst_bytes: 1 << 30, max_connections_per_ip: 64, max_rooms_per_ip: 64, ..RelayConfig::default() };
    Relay::bind("127.0.0.1:0", cfg).expect("a relay on an OS-chosen port")
}

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sta64-net-{name}-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn opts(dir: &Path) -> NetOptions {
    NetOptions { report_dir: Some(dir.to_path_buf()), stall_after: Duration::from_millis(60), drop_grace: Duration::from_millis(400), drop_after: Duration::from_millis(300), limits: None }
}

/// The map view's build, as a stand-in: what `map::rebuild` does for a lobby match, with the
/// map from the setup unless a test says this machine has another.
#[derive(Resource, Default)]
struct OwnMap(Option<sta_content::MapDef>);

fn build_match(mut commands: Commands, active: Res<ActiveMatch>, mut browser: ResMut<MapBrowser>, data: Res<ScreenData>, mut net: NetBuild, own: Res<OwnMap>) {
    if !active.requested || !browser.dirty {
        return;
    }
    browser.dirty = false;
    let Some(nm) = net.take() else { return };
    let map = own.0.clone().unwrap_or_else(|| (*nm.setup.map).clone());
    match build_side(&nm, map, nm.setup.content.clone(), &data.races) {
        Ok(side) => {
            let local = side.seats.local.clone();
            let (link, game) = link(nm, &side.setup, side.sim, &data.races, side.controllers, &net.options()).expect("the peer");
            enter(&mut commands, link, game);
            commands.insert_resource(local);
            commands.insert_resource(crate::sim_link::ContentRes(data.content.clone()));
        }
        Err(why) => {
            browser.info = why.clone();
            net.fail(nm, why);
        }
    }
}

/// Valid orders from this client's own units, as the input systems would queue them.
#[derive(Default)]
struct Script {
    moved: bool,
    built: bool,
    attacked: bool,
}

fn script(mut queue: ResMut<CommandQueue>, link: Option<Res<SimLink>>, mut st: Local<Script>, content: Option<Res<crate::sim_link::ContentRes>>) {
    let Some(link) = link else { return };
    let (view, me) = (link.curr().clone(), link.player());
    let name = |u: &sta_sim::UnitView| content.as_ref().and_then(|c| c.0.name(u.def)).unwrap_or("").to_owned();
    let mine: Vec<&sta_sim::UnitView> = view.units.iter().filter(|u| u.owner == me).collect();
    let ships: Vec<EntityId> = mine.iter().filter(|u| name(u) == "fx_cruiser").map(|u| u.id).collect();
    if view.tick >= 12 && !st.moved && !ships.is_empty() {
        st.moved = true;
        // Toward the middle of the map, where the other side's ships will be.
        let to = Vec3::from_f32([0.0, 0.0, 400.0 * f32::from(me.0 + 1)]);
        queue.0.push(CommandKind::Order(Order::Move { units: ships.clone(), to, queue: false, mode: None }));
    }
    if view.tick >= 18 && !st.built && let Some(yard) = mine.iter().find(|u| name(u) == "fx_yard") {
        st.built = true;
        let what = content.as_ref().and_then(|c| c.0.key("fx_frigate")).expect("fx_frigate");
        queue.0.push(CommandKind::Order(Order::Build { builder: yard.id, what, at: None }));
    }
    if view.tick >= 300 && !st.attacked && !ships.is_empty() && let Some(enemy) = view.units.iter().find(|u| u.owner != me && u.owner != sta_sim::world::NEUTRAL && name(u) == "fx_cruiser") {
        st.attacked = true;
        queue.0.push(CommandKind::Order(Order::Attack { units: ships, target: enemy.id }));
    }
}

/// Pauses the clock once the peer has reached the tick, so two peers can be compared at one tick.
#[derive(Resource)]
struct Stop(u64);

/// What the client told its interface.
#[derive(Resource, Default)]
struct Told {
    notices: Vec<crate::shared::notices::Notice>,
    chat: Vec<crate::ui::notices::ChatMsg>,
}

fn note_told(mut notices: MessageReader<crate::shared::notices::Notice>, mut chat: MessageReader<crate::ui::notices::ChatMsg>, mut told: ResMut<Told>) {
    told.notices.extend(notices.read().cloned());
    told.chat.extend(chat.read().cloned());
}

fn stop_at(stop: Res<Stop>, game: Option<Res<NetGame>>, mut clock: ResMut<AnimClock>) {
    if game.is_some_and(|g| g.tick() >= stop.0) {
        clock.set_paused(true);
    }
}

fn client(data: ScreenData, o: NetOptions) -> App {
    let mut app = App::new();
    app.set_error_handler(bevy::ecs::error::panic).add_plugins((MinimalPlugins, StatesPlugin));
    configure_sets(&mut app);
    app.add_plugins(crate::ui::profile::UiProfilePlugin);
    let browser = crate::game::flow::browser_for(&data, String::new());
    app.insert_resource(data)
        .insert_resource(ScreensConfig { own_camera: false, fit_scale: false, start: Screen::Main, ..default() })
        // Six ticks a frame: two turns of three.
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(200)))
        .init_resource::<ButtonInput<KeyCode>>()
        .insert_resource(AnimClock::new(ClockMode::Wall, 0))
        .insert_resource(browser)
        .insert_resource(OwnMap::default())
        .init_resource::<Told>()
        .add_systems(Last, note_told)
        .insert_resource(o)
        .add_plugins((FlowPlugin, SimLinkPlugin, ScreensPlugin))
        .add_systems(Update, stop_at.in_set(crate::app::GameSet::Bench).run_if(resource_exists::<Stop>))
        .add_systems(Update, build_match.run_if(resource_exists::<ActiveMatch>).in_set(crate::app::GameSet::Bench))
        .add_systems(Update, script.in_set(crate::app::GameSet::Input).run_if(resource_exists::<SimLink>).run_if(resource_exists::<NetGame>));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::FrontEnd);
    settle(&mut app);
    app
}

fn state(a: &App) -> AppState {
    *a.world().resource::<State<AppState>>().get()
}

fn game(a: &App) -> NetGame {
    a.world().resource::<NetGame>().clone()
}

fn playing(a: &App) -> bool {
    state(a) == AppState::InGame && a.world().contains_resource::<NetGame>()
}

/// Updates every app until `cond`, failing at the deadline.
fn until(apps: &mut [App], what: &str, cond: impl Fn(&[App]) -> bool) {
    let mut watch = Watch::new(apps);
    loop {
        for a in apps.iter_mut() {
            a.update();
        }
        if cond(apps) {
            return;
        }
        if watch.stalled(apps) {
            let said: Vec<_> = apps.iter().map(|a| a.world().get_resource::<NetGame>().map(|g| (g.tick(), g.read(|s| s.said.clone()), dump(g)))).collect();
            panic!("no progress for {STALLED:?} waiting for: {what}; peers: {said:#?}");
        }
        std::thread::yield_now();
    }
}

/// What a peer's router and resync state say, for a failure message.
fn dump(g: &NetGame) -> String {
    g.with_peer(|p| {
        let r = p.router();
        let tick = r.desync().map(|n| n.theirs.tick).or_else(|| r.peer_desync().map(|(_, n)| n.ours.tick));
        format!(
            "halted={} desync={:?} peer_desync_from={:?} digests@{tick:?}={:?} resyncing={} failed={} diverged_from_host={:?}",
            r.halted(),
            r.desync().map(|n| (n.slot.0, n.ours.tick)),
            r.peer_desync().map(|(f, _)| f.0),
            tick.map(|t| r.digests_at(t)),
            p.resyncing(),
            p.resync_failed(),
            p.diverged_from_host(),
        )
    })
}

/// Presses a guest's Ready once the lobby has the host's table and the button is there: the
/// guest's screen follows the host's `Lobby` message, which no other app's state implies.
fn ready_up(apps: &mut [App], guest: usize) {
    pump_apps(&mut refs(apps), "the guest's Ready button is enabled", |a| act_entity(a[guest], MpAct::ToggleReady).is_some());
    press(&mut apps[guest], MpAct::ToggleReady);
}

fn refs(apps: &mut [App]) -> Vec<&mut App> {
    apps.iter_mut().collect()
}

/// Host and guests through the real screens to the lobby, side picks, ready, Launch.
/// `computers`: slots the host makes computer players. Returns once every app is in the match.
fn launch(relay: &Relay, n_guests: usize, map: usize, computers: &[usize], o: &NetOptions) -> Vec<App> {
    let data = net_data();
    let mut apps: Vec<App> = (0..=n_guests).map(|_| client(data.clone(), o.clone())).collect();
    let names = ["Picard", "Riker", "Data", "Worf"];
    host_through_screens(&mut apps[0], relay, names[0], "");
    pump_apps(&mut [&mut apps[0]], "the host is in the lobby", |a| in_screen(a[0], Screen::Lobby));
    // The map is picked on its own screen in the product; here the session is told directly.
    apps[0].world_mut().resource_mut::<Multiplayer>().session.as_mut().unwrap().set_map(map).expect("the map");
    for &c in computers {
        apps[0].world_mut().resource_mut::<Multiplayer>().session.as_mut().unwrap().set_slot_kind(c, crate::frontend::lobby::Kind::Computer);
    }
    let code = session_of(&apps[0]).code().to_string();
    for i in 1..=n_guests {
        join_through_screens(&mut apps[i], relay, names[i], &code, "");
        let seats = i + 1;
        pump_apps(&mut refs(&mut apps), "the guest is seated", move |a| in_screen(a[i], Screen::Lobby) && session_of(a[0]).view().seats.iter().filter(|s| s.kind == crate::frontend::lobby::Kind::Human).count() == seats);
    }
    for i in 1..=n_guests {
        ready_up(&mut apps, i);
    }
    pump_apps(&mut refs(&mut apps), "the host may launch", |a| act_entity(a[0], MpAct::Launch).is_some());
    press(&mut apps[0], MpAct::Launch);
    until(&mut apps, "every app is in the match", |a| a.iter().all(playing));
    assert!(apps.iter().all(|a| a.world().contains_resource::<crate::shared::run::NetGameRunning>()), "the renderer is told of the network game");
    apps
}

/// Updates every app until each has run `ticks`, failing if one halts or stalls for good.
fn run_to(apps: &mut [App], ticks: u64) {
    until(apps, &format!("tick {ticks}"), |a| a.iter().all(|x| !x.world().contains_resource::<NetGame>() || game(x).tick() >= ticks));
}

/// The digests every peer logged at the same ticks agree; returns how many ticks were compared.
fn assert_same_digests(apps: &[App]) -> usize {
    let logs: Vec<Vec<(u64, u64)>> = apps.iter().filter(|a| a.world().contains_resource::<NetGame>()).map(|a| game(a).with_peer(|p| p.replay().digests.clone())).collect();
    let mut common = 0;
    for (t, d) in &logs[0] {
        for other in &logs[1..] {
            if let Some((_, e)) = other.iter().find(|(u, _)| u == t) {
                assert_eq!(e, d, "digests differ at tick {t}");
            }
        }
        if logs[1..].iter().all(|o| o.iter().any(|(u, _)| u == t)) {
            common += 1;
        }
    }
    common
}

/// The kinds of command each seat sent, as every peer applied them.
fn kinds_applied(a: &App, player: u8) -> Vec<&'static str> {
    game(a).with_peer(|p| {
        p.replay()
            .commands
            .iter()
            .filter(|l| l.command.player == PlayerId(player))
            .map(|l| match &l.command.kind {
                CommandKind::Order(Order::Move { .. }) => "move",
                CommandKind::Order(Order::Build { .. }) => "build",
                CommandKind::Order(Order::Attack { .. }) => "attack",
                _ => "other",
            })
            .collect()
    })
}

fn sleep_ms(ms: u64) {
    // Wall time that must pass for a stall to be a stall; every other wait is on a condition.
    std::thread::sleep(Duration::from_millis(ms));
}

// ---------------------------------------------------------------------------
// Playing
// ---------------------------------------------------------------------------

#[test]
fn two_clients_play_three_thousand_ticks_in_step_with_scripted_orders() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("two"));
    let mut apps = launch(&r, 1, 0, &[], &opts(&dir));
    // The match is the host's `Start` on each machine: same seats, own seat human, MapSeat set.
    for (i, a) in apps.iter().enumerate() {
        assert_eq!(a.world().resource::<MapSeat>().0, Some(i as u8));
        assert_eq!(a.world().resource::<SimLink>().player(), PlayerId(i as u8));
        assert!(a.world().contains_resource::<crate::shared::local_player::LocalRace>());
        let setup = &a.world().resource::<ActiveMatch>().setup;
        assert_eq!(setup.players.iter().filter(|p| p.control == Control::Human).count(), 1);
    }
    run_to(&mut apps, 3000);
    let common = assert_same_digests(&apps);
    assert!(common >= 900, "{common} turns compared");
    for (i, a) in apps.iter().enumerate() {
        let kinds = kinds_applied(a, 0).into_iter().chain(kinds_applied(a, 1)).collect::<Vec<_>>();
        for want in ["move", "build", "attack"] {
            assert_eq!(kinds.iter().filter(|k| **k == want).count(), 2, "app {i}: every seat's {want} order reached every peer once ({kinds:?})");
        }
        let rejected = game(a).read(|s| s.peer().router().halted());
        assert!(!rejected, "app {i} halted");
        // The ships moved, the yard built, nobody stepped outside the router: the sim's tick is the peer's.
        let link = a.world().resource::<SimLink>();
        assert_eq!(link.curr().tick, game(a).tick());
        assert_eq!(link.curr().digest, game(a).digest());
        assert!(link.curr().units.len() > 8, "the frigates were built: {} units", link.curr().units.len());
    }
    // Same replay start on every peer (starting forces recorded for `sta-bench desync`).
    for a in &apps {
        assert!(matches!(game(a).with_peer(|p| p.replay().starts), StartRec::Races { .. }));
    }
    // The overlay is silent while all is well.
    assert!(apps[0].world().resource::<NetStatus>().0.is_empty());
}

#[test]
fn a_networked_link_has_no_replay_but_the_log_gets_the_map_and_seat_races() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("races"));
    let apps = launch(&r, 1, 0, &[], &opts(&dir));
    for a in &apps {
        assert!(a.world().resource::<SimLink>().replay().is_none());
        let setup = &a.world().resource::<ActiveMatch>().setup;
        let want: Vec<_> = setup.players.iter().map(|p| (p.id, p.race.clone())).collect();
        assert!(!want.is_empty() && want.iter().all(|(_, race)| !race.is_empty()));
        assert_eq!(game(a).read(|s| s.races.clone()), want);
        assert_eq!(a.world().resource::<crate::shared::run::NetSetup>().races, want);
        let link = a.world().resource::<SimLink>();
        assert!(!setup.map.name.is_empty() && setup.map.name != "Match");
        assert_eq!(crate::ui::admirals_log::match_title(link, Some(a.world().resource::<crate::shared::run::NetSetup>())), setup.map.name);
        assert_eq!(crate::ui::admirals_log::match_title(link, None), "Match");
    }
}

/// What the link shows of a game beside the view, and what the sim under it answers now.
type Lists = (Vec<sta_sim::production::view::ProductionView>, Vec<sta_sim::economy::view::CargoView>, Vec<sta_sim::economy::view::NodeView>, Vec<sta_sim::combat::damage::SystemView>, Vec<sta_sim::combat::weapons::WeaponWait>, Vec<Option<sta_sim::Fixed>>, Vec<sta_sim::economy::recycle::RecycleView>);

fn lists_of_link(link: &SimLink) -> Lists {
    let ids: Vec<EntityId> = link.curr().units.iter().map(|u| u.id).collect();
    (link.production().to_vec(), link.cargo().to_vec(), link.nodes().to_vec(), link.systems().to_vec(), ids.iter().flat_map(|&id| link.weapon_waits(id).cloned()).collect(), ids.iter().map(|&id| link.impulse_cap(id)).collect(), link.recycling().to_vec())
}

fn lists_of_sim(sim: &Sim) -> Lists {
    let caps = sta_sim::WorldSource::view(sim).units.iter().map(|u| sta_sim::WorldSource::impulse_caps(sim).into_iter().find(|row| row.0 == u.id).map(|row| row.1)).collect();
    (sim.production_view(), sim.cargo_view(), sim.node_view(), sim.system_view(), sim.weapon_waits(), caps, sim.recycle_view())
}

#[test]
fn a_networked_link_shows_the_lists_of_its_sim() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("lists"));
    let mut apps = launch(&r, 1, 0, &[], &opts(&dir));
    run_to(&mut apps, 60);
    // A ship of the host's sim gets its sensors switched off, so the sim lists a system row. Only this
    // peer applies it; the lists are compared in the update that ran the tick, before any peer notices.
    let cruiser = net_data().content.key("fx_cruiser").unwrap();
    let ship = apps[0].world().resource::<SimLink>().curr().units.iter().find(|u| u.owner == PlayerId(0) && u.def == cruiser).expect("a ship of the host").id;
    game(&apps[0]).inject(Fault::Inject(Command { player: PlayerId::SCRIPT, seq: 9_000_001, kind: CommandKind::Edit(Edit::Subsystem(ship, sta_sim::command::Subsystem::Sensors, false)) }));
    until(&mut apps, "the host's sim lists the switched-off system", |a| game(&a[0]).read(|s| !s.peer().sim().system_view().is_empty()));
    let link = apps[0].world().resource::<SimLink>();
    let sim_lists = game(&apps[0]).read(|s| {
        assert_eq!(link.curr().tick, s.peer().tick(), "the link stepped with the peer");
        lists_of_sim(s.peer().sim())
    });
    assert_eq!(sim_lists.3.iter().map(|row| (row.entity, row.on[4])).collect::<Vec<_>>(), vec![(ship, false)]);
    assert!(!sim_lists.5.iter().all(Option::is_none), "the ships have speed limits");
    assert_eq!(lists_of_link(link), sim_lists);
}

#[test]
fn three_clients_play_in_step() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("three"));
    let mut apps = launch(&r, 2, 1, &[], &opts(&dir));
    run_to(&mut apps, 3000);
    assert!(assert_same_digests(&apps) >= 900);
    for a in &apps {
        let n: usize = (0..3).map(|p| kinds_applied(a, p).len()).sum();
        assert_eq!(n, 9, "three orders from each of three seats");
    }
}

#[test]
fn the_host_runs_the_computer_seat_and_every_peer_agrees_to_the_snapshot() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("ai"));
    let mut apps = launch(&r, 1, 1, &[2], &opts(&dir));
    for a in &apps {
        let players = &a.world().resource::<ActiveMatch>().setup.players;
        let ai = players.iter().find(|p| p.id == PlayerId(2)).unwrap();
        // The host runs the controller; the guest holds the same AI seat without one (#569).
        assert!(matches!(ai.control, Control::Ai(_) | Control::RemoteAi(_)), "{:?}", ai.control);
    }
    let controllers = |a: &mut App| a.world_mut().resource_mut::<SimLink>().controllers();
    assert_eq!(controllers(&mut apps[0]), 1, "the host runs the AI");
    assert_eq!(controllers(&mut apps[1]), 0, "the guest does not");
    run_to(&mut apps, 3000);
    assert!(assert_same_digests(&apps) >= 900);
    // Equal state, not only equal digests: with both peers frozen at the same tick the snapshots are the same bytes.
    let target = apps.iter().map(|a| game(a).tick()).max().unwrap() + 30;
    for a in &mut apps {
        // One tick a frame from here, so no peer overshoots the target.
        a.world_mut().insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_micros(33_400)));
        // Run each peer to exactly `target` by stepping its sim link only while below it.
        a.world_mut().insert_resource(Stop(target));
    }
    until(&mut apps, "both peers sit at the target tick", |a| a.iter().all(|x| game(x).tick() == target));
    let (a, b) = (apps[0].world_mut().resource_mut::<SimLink>().snapshot(), apps[1].world_mut().resource_mut::<SimLink>().snapshot());
    assert!(a.is_some() && a == b, "the snapshots differ at tick {target}");
    // The AI's commands went through the router like a player's: the replay holds seat 2's orders on both.
    for a in &apps {
        let from_ai = game(a).with_peer(|p| p.replay().commands.iter().filter(|l| l.command.player == PlayerId(2)).count());
        assert!(from_ai > 0, "the AI sent no command in 3000 ticks");
    }
}

// ---------------------------------------------------------------------------
// Stalls and drops
// ---------------------------------------------------------------------------

#[test]
fn a_client_that_stalls_is_waited_for_in_words_and_resumes() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("stall"));
    let mut apps = launch(&r, 2, 1, &[], &opts(&dir));
    run_to(&mut apps, 300);
    // Seat 2 stops updating (a frozen window); the other two play until they cannot.
    let mut rest = apps.split_off(2);
    let mut watch = Watch::new(&apps);
    loop {
        for a in apps.iter_mut() {
            a.update();
        }
        if apps.iter().all(|a| game(a).read(|s| s.stall.as_ref().is_some_and(|(_, w)| w.contains(&PlayerId(2))))) && apps.iter().all(|a| a.world().resource::<NetStatus>().0.iter().any(|l| l.contains("Waiting for Data"))) {
            break;
        }
        assert!(!watch.stalled(&apps), "never showed the wait");
        sleep_ms(2);
    }
    let line = apps[0].world().resource::<NetStatus>().0.iter().find(|l| l.contains("Waiting for")).cloned().unwrap();
    assert!(line.contains("Data") && line.contains(" s)."), "{line}");
    assert!(apps[1].world().resource::<NetStatus>().0.iter().any(|l| l.contains("Waiting for Data")), "every peer shows it");
    // Nothing ran meanwhile, nothing diverged.
    let frozen = game(&apps[0]).tick();
    sleep_ms(150);
    for a in apps.iter_mut() {
        a.update();
    }
    assert!(game(&apps[0]).tick() <= frozen + 3);
    // It comes back: everyone plays on and the wait is gone.
    apps.append(&mut rest);
    let resume = frozen + 600;
    run_to(&mut apps, resume);
    assert!(assert_same_digests(&apps) > 100);
    until(&mut apps, "the wait line clears", |a| a[0].world().resource::<NetStatus>().0.is_empty());
}

#[test]
fn a_client_that_drops_is_marked_and_the_others_play_on() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("drop"));
    let mut apps = launch(&r, 2, 1, &[], &opts(&dir));
    run_to(&mut apps, 300);
    // A line of chat reaches the others and the one who sent it.
    assert!(game(&apps[0]).send_chat(crate::shared::text_entry::ChatTarget::All, "hello"));
    until(&mut apps, "the chat arrives", |a| a[..2].iter().all(|x| x.world().resource::<Told>().chat.iter().any(|c| c.text == "hello" && c.seat == PlayerId(0))));
    // Seat 2's connection dies without a word.
    game(&apps[2]).control().abort();
    let gone = apps.pop().unwrap();
    let before = game(&apps[0]).tick();
    until(&mut apps, "the host drops the seat", |a| a.iter().all(|x| game(x).read(|s| s.dropped.contains_key(&PlayerId(2)))));
    run_to(&mut apps, before + 600);
    assert!(assert_same_digests(&apps) > 100);
    for a in &apps {
        let lines = a.world().resource::<NetStatus>().0.clone();
        let dropped = lines.iter().find(|l| l.contains("Dropped out")).unwrap_or_else(|| panic!("{lines:?}"));
        assert!(dropped.contains("Data") && dropped.contains("The computer plays on for them"), "{dropped}");
        assert!(!lines.iter().any(|l| l.contains("Waiting for")));
    }
    // Nobody is eliminated for leaving: the seat's units are still in the game, and on every
    // peer the seat is a computer's now.
    for a in &apps {
        let view = a.world().resource::<SimLink>().curr().clone();
        assert!(view.units.iter().any(|u| u.owner == PlayerId(2)));
        assert!(!view.players.iter().find(|p| p.id == PlayerId(2)).unwrap().eliminated);
        assert_eq!(view.ai_seats, [PlayerId(2)], "the seat is a computer's in the sim");
    }
    // Every peer made the switch at the same tick: the command is in both replays at one tick.
    let switched = |a: &App| game(a).with_peer(|p| p.replay().commands.iter().find(|l| l.command.kind == CommandKind::ComputerTakesOver).map(|l| (l.tick, l.command.player)));
    assert!(switched(&apps[0]).is_some_and(|(_, seat)| seat == PlayerId(2)), "{:?}", switched(&apps[0]));
    assert_eq!(switched(&apps[0]), switched(&apps[1]));
    // The host runs the computer for the seat, the guest does not.
    let controllers = |a: &mut App| a.world_mut().resource_mut::<SimLink>().controllers();
    assert_eq!((controllers(&mut apps[0]), controllers(&mut apps[1])), (1, 0));
    // The host said so as it happened.
    assert!(game(&apps[0]).read(|s| s.said.iter().any(|l| l.contains("lost the connection"))));
    // Shown in the match, in the colour of the player: the loss on the host, the drop everywhere.
    let shown = |a: &App, words: &str| {
        let of = Some(crate::shared::notices::LineOf::Player(PlayerId(2)));
        a.world().resource::<Told>().notices.iter().any(|n| n.text.contains(words) && n.in_match == of)
    };
    assert!(shown(&apps[0], "lost the connection"));
    assert!(apps.iter().all(|a| shown(a, "dropped out of the game")));
    assert!(apps.iter().all(|a| shown(a, "The computer plays on for Data")));
    // The computer plays: its commands for the seat reach both peers through the router, they
    // stay in step, and with both frozen at one tick their snapshots are the same bytes.
    let switch = switched(&apps[0]).unwrap().0;
    run_to(&mut apps, switch + 3000);
    assert!(assert_same_digests(&apps) > 900);
    for a in &apps {
        let from_computer = game(a).with_peer(|p| p.replay().commands.iter().filter(|l| l.command.player == PlayerId(2) && l.tick > switch).count());
        assert!(from_computer > 0, "the computer sent nothing for the seat in 3000 ticks");
        assert!(game(a).read(|s| s.violations.is_empty() && s.ending.is_none()), "the computer's commands are the host's to send");
    }
    let target = apps.iter().map(|a| game(a).tick()).max().unwrap() + 30;
    for a in &mut apps {
        a.world_mut().insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_micros(33_400)));
        a.world_mut().insert_resource(Stop(target));
    }
    until(&mut apps, "both peers sit at the target tick", |a| a.iter().all(|x| game(x).tick() == target));
    let (a, b) = (apps[0].world_mut().resource_mut::<SimLink>().snapshot(), apps[1].world_mut().resource_mut::<SimLink>().snapshot());
    assert!(a.is_some() && a == b, "the snapshots differ at tick {target}");
    gone.world();
}

#[test]
fn a_peer_repaired_after_a_takeover_plays_on_with_the_computers_seat() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("takeover-repair"));
    let o = NetOptions { limits: Some(ResyncLimits { min_attempt_interval: Duration::from_millis(1), bytes_per_sec: 100_000_000, burst_bytes: 100_000_000, ..ResyncLimits::default() }), ..opts(&dir) };
    let mut apps = launch(&r, 2, 1, &[], &o);
    run_to(&mut apps, 300);
    game(&apps[2]).control().abort();
    let gone = apps.pop().unwrap();
    until(&mut apps, "the host drops the seat", |a| a.iter().all(|x| game(x).read(|s| s.dropped.contains_key(&PlayerId(2)))));
    let dropped = game(&apps[0]).tick();
    run_to(&mut apps, dropped + 300);
    // The guest goes out of step and takes the host's state: the snapshot holds the seat as a
    // computer's, and the router's seed that the host speaks for it.
    game(&apps[1]).inject(spoil());
    until(&mut apps, "the guest is repaired", |a| game(&a[1]).read(|s| s.desync.as_ref().is_some_and(|d| d.stage == DesyncStage::Repaired)) && game(&a[0]).tick() > dropped + 400);
    let repaired = game(&apps[0]).tick();
    run_to(&mut apps, repaired + 1500);
    for a in &apps {
        assert_eq!(a.world().resource::<SimLink>().curr().ai_seats, [PlayerId(2)]);
        // A guest that did not know the host speaks for the seat would call its commands a violation.
        assert!(game(a).read(|s| s.violations.is_empty() && s.ending.is_none()), "{:?}", game(a).read(|s| s.said.clone()));
    }
    let from_computer = game(&apps[0]).with_peer(|p| p.replay().commands.iter().filter(|l| l.command.player == PlayerId(2) && l.tick > repaired).count());
    assert!(from_computer > 0, "the computer sent nothing after the repair, so the test shows nothing");
    // The digests agree again from the repair on.
    let (a, b) = (game(&apps[0]).with_peer(|p| p.replay().digests.clone()), game(&apps[1]).with_peer(|p| p.replay().digests.clone()));
    let last = a.iter().rev().find(|(t, _)| b.iter().any(|(u, _)| u == t)).unwrap();
    assert!(last.0 > repaired, "no common digest after the repair");
    assert_eq!(b.iter().find(|(u, _)| *u == last.0).unwrap().1, last.1);
    gone.world();
}

/// The seats `a`'s waiting box offers to drop right now.
fn offers(a: &App) -> Vec<(PlayerId, String)> {
    game(a).read(|s| droppable(s, Instant::now()))
}

fn drop_buttons(a: &mut App) -> Vec<(Entity, PlayerId)> {
    a.world_mut().query::<(Entity, &DropSeatButton)>().iter(a.world()).map(|(e, b)| (e, b.0)).collect()
}

fn status_has(a: &App, words: &str) -> bool {
    a.world().resource::<NetStatus>().0.iter().any(|l| l.contains(words))
}

#[test]
fn the_host_drops_a_frozen_client_and_only_the_host_can() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("frozen"));
    let mut apps = launch(&r, 2, 1, &[], &opts(&dir));
    run_to(&mut apps, 300);
    // Seat 2's game freezes: its window stops updating while its connection stays up.
    let frozen = apps.pop().unwrap();
    assert!(!game(&apps[0]).drop_waited_for(PlayerId(2)), "nobody is waited for yet");
    // Both read the wait. Once it has lasted long enough the host is offered the drop, and the
    // guest reads who decides.
    until(&mut apps, "the host is offered the drop", |a| offers(&a[0]) == [(PlayerId(2), "Data".to_string())] && status_has(&a[1], "The host can stop waiting"));
    assert!(status_has(&apps[0], "Waiting for Data") && status_has(&apps[1], "Waiting for Data"));
    assert!(offers(&apps[1]).is_empty() && drop_buttons(&mut apps[1]).is_empty(), "a guest has no button");
    assert!(!game(&apps[1]).drop_waited_for(PlayerId(2)), "only the host decides");
    assert!(!game(&apps[0]).drop_waited_for(PlayerId(0)), "never the host's own seat");
    assert!(!game(&apps[0]).drop_waited_for(PlayerId(1)), "nor a seat nobody waits for");
    // To keep waiting is to leave the button alone: the match stands and nobody is dropped.
    let at = game(&apps[0]).tick();
    sleep_ms(150);
    for a in apps.iter_mut() {
        a.update();
    }
    assert!(game(&apps[0]).tick() <= at + 3);
    assert!(apps.iter().all(|a| game(a).read(|s| s.dropped.is_empty())));
    // The host presses it.
    let buttons = drop_buttons(&mut apps[0]);
    assert_eq!(buttons.iter().map(|b| b.1).collect::<Vec<_>>(), [PlayerId(2)]);
    crate::ui::theme::click(apps[0].world_mut(), buttons[0].0);
    let said = |a: &App, words: &str| game(a).read(|s| s.said.iter().any(|l| l.contains(words)));
    // The host holds the seat as dropped from the moment it schedules the drop; every peer says so when the drop
    // takes effect.
    until(&mut apps, "the seat is dropped everywhere", |a| a.iter().all(|x| game(x).read(|s| s.dropped.contains_key(&PlayerId(2))) && said(x, "dropped out of the game")));
    assert!(said(&apps[0], "the host stopped waiting"));
    assert!(!said(&apps[0], "lost the connection"), "a seat the host dropped is not held for a rejoin");
    assert!(apps.iter().all(|a| said(a, "dropped out of the game")));
    // A late answer: the frozen game wakes up and learns that it was removed.
    let mut late = vec![frozen];
    until(&mut late, "the frozen client is back at the front end", |a| state(&a[0]) == AppState::FrontEnd);
    let notice = late[0].world().resource::<Multiplayer>().notice.clone().unwrap();
    assert!(notice.contains("removed"), "{notice}");
    // The others play on in step, and the box is gone.
    run_to(&mut apps, at + 600);
    assert!(assert_same_digests(&apps) > 100);
    for a in &mut apps {
        assert!(drop_buttons(a).is_empty() && !status_has(a, "Waiting for"));
    }
}

#[test]
fn the_host_can_end_the_rejoin_wait_of_a_seat_that_lost_its_connection() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("grace"));
    // A rejoin grace no test would sit through.
    let o = NetOptions { drop_grace: Duration::from_secs(3600), ..opts(&dir) };
    let mut apps = launch(&r, 2, 1, &[], &o);
    run_to(&mut apps, 300);
    game(&apps[2]).control().abort();
    let gone = apps.pop().unwrap();
    until(&mut apps, "the host is offered the drop", |a| offers(&a[0]) == [(PlayerId(2), "Data".to_string())]);
    assert!(game(&apps[0]).read(|s| s.departed.contains_key(&PlayerId(2)) && s.dropped.is_empty()), "held for a rejoin until the host decides");
    let at = game(&apps[0]).tick();
    assert!(game(&apps[0]).drop_waited_for(PlayerId(2)));
    assert!(!game(&apps[0]).drop_waited_for(PlayerId(2)), "once");
    until(&mut apps, "the seat is dropped everywhere", |a| a.iter().all(|x| game(x).read(|s| s.dropped.contains_key(&PlayerId(2)))));
    run_to(&mut apps, at + 450);
    assert!(assert_same_digests(&apps) > 100);
    gone.world();
}

#[test]
fn a_guest_whose_host_shows_no_sign_of_a_repair_ends_with_the_reason() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("overdue"));
    // The time the host gives one repair, after which a silent host is given up: short here.
    let o = NetOptions { limits: Some(ResyncLimits { send_deadline: Duration::from_millis(1500), ack_wait: Duration::ZERO, ..ResyncLimits::default() }), ..opts(&dir) };
    let mut apps = launch(&r, 1, 0, &[], &o);
    run_to(&mut apps, 300);
    // What the guest's peer reports when it is stopped, not diverged itself, and the host has
    // not said in `ResyncLimits::repair_wait` that the others were repaired.
    game(&apps[1]).on_resync_event(ResyncEvent::RepairOverdue);
    // The cue alone does not end the match: the host may still be sending its state.
    apps[1].update();
    assert!(playing(&apps[1]) && game(&apps[1]).ending().is_none(), "the cue ended the match");
    assert!(game(&apps[1]).read(|s| s.said.iter().any(|l| l.contains("taking long to repair"))));
    // No word from the host for as long as a repair may take: the match is over, with the reason.
    until(&mut apps, "the guest is back at the front end", |a| state(&a[1]) == AppState::FrontEnd);
    assert_eq!(screen_of(&apps[1]), Screen::Multiplayer);
    let notice = apps[1].world().resource::<Multiplayer>().notice.clone().unwrap();
    assert!(notice.contains("was not repaired in time"), "{notice}");
}

#[test]
fn a_repair_the_host_reports_after_the_cue_keeps_the_match() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("late-repair"));
    let o = NetOptions { limits: Some(ResyncLimits { send_deadline: Duration::from_millis(300), ack_wait: Duration::ZERO, ..ResyncLimits::default() }), ..opts(&dir) };
    let mut apps = launch(&r, 1, 0, &[], &o);
    run_to(&mut apps, 300);
    // The repair of another seat took longer than `repair_wait` (a large game, a slow line):
    // the guest gets the cue, and then the host's word that the last seat is repaired.
    game(&apps[1]).on_resync_event(ResyncEvent::RepairOverdue);
    game(&apps[1]).on_resync_event(ResyncEvent::Resynced { slot: PlayerId(0), turn: 0, count: 0, last: true });
    sleep_ms(500);
    let at = game(&apps[0]).tick();
    run_to(&mut apps, at + 90);
    assert!(apps.iter().all(playing), "a match that was repaired late was ended");
    assert!(game(&apps[1]).ending().is_none());
}

#[test]
fn a_wait_from_before_a_desync_stop_does_not_count_when_the_match_plays_on() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("stale-wait"));
    // The host repairs nobody: the match stays stopped for as long as the test looks at it.
    let o = NetOptions { limits: Some(ResyncLimits { resyncs_per_seat: 0, min_attempt_interval: Duration::from_millis(1), repair_wait: Duration::from_secs(3600), ..ResyncLimits::default() }), ..opts(&dir) };
    let mut apps = launch(&r, 1, 0, &[], &o);
    run_to(&mut apps, 300);
    game(&apps[1]).inject(spoil());
    until(&mut apps, "the host is stopped", |a| game(&a[0]).read(|s| s.desync.is_some()));
    // The host was waiting for the guest's record when the stop came.
    game(&apps[0]).set_stall(Instant::now(), vec![PlayerId(1)]);
    // The stop takes that wait away: whoever is waited for after it is waited for from then,
    // and the host's drop button goes by that time.
    until(&mut apps, "the stop ends the wait", |a| game(&a[0]).read(|s| s.stall.is_none()));
    assert!(offers(&apps[0]).is_empty());
}

#[test]
fn after_a_repaired_desync_a_frozen_client_is_waited_for_and_can_be_dropped() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("repaired-then-frozen"));
    let o = NetOptions { limits: Some(ResyncLimits { min_attempt_interval: Duration::from_millis(1), bytes_per_sec: 100_000_000, burst_bytes: 100_000_000, ..ResyncLimits::default() }), ..opts(&dir) };
    let mut apps = launch(&r, 2, 1, &[], &o);
    run_to(&mut apps, 300);
    game(&apps[1]).inject(spoil());
    until(&mut apps, "the desync is repaired on the host", |a| game(&a[0]).read(|s| s.desync.as_ref().is_some_and(|d| d.stage == DesyncStage::Repaired)) && game(&a[0]).tick() > 400);
    let at = game(&apps[0]).tick();
    run_to(&mut apps, at + 90);
    // Seat 2's game freezes. The repaired desync is over: the box and the host's button come
    // as in a match that never went out of step.
    let frozen = apps.pop().unwrap();
    until(&mut apps, "the host is offered the drop", |a| offers(&a[0]) == [(PlayerId(2), "Data".to_string())] && status_has(&a[0], "Waiting for Data"));
    assert!(game(&apps[0]).drop_waited_for(PlayerId(2)));
    until(&mut apps, "the seat is dropped everywhere", |a| a.iter().all(|x| game(x).read(|s| s.dropped.contains_key(&PlayerId(2)))));
    frozen.world();
}

#[test]
fn a_guest_that_leaves_through_the_menu_is_dropped_without_a_wait() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("menu-leave"));
    // A rejoin grace and a wait for the host's button that no test would sit through: only the
    // leaver's own word can end the wait for it.
    let o = NetOptions { drop_grace: Duration::from_secs(3600), drop_after: Duration::from_secs(3600), ..opts(&dir) };
    let mut apps = launch(&r, 2, 1, &[], &o);
    run_to(&mut apps, 300);
    // F10 on seat 2: leave.
    apps[2].world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F10);
    until(&mut apps, "the leaver is at the front end and its seat is dropped", |a| state(&a[2]) == AppState::FrontEnd && a[..2].iter().all(|x| game(x).read(|s| s.dropped.contains_key(&PlayerId(2)))));
    apps[2].world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::F10);
    let said = |a: &App, words: &str| game(a).read(|s| s.said.iter().any(|l| l.contains(words)));
    assert!(said(&apps[0], "Data left the game") && said(&apps[1], "Data left the game"), "every peer reads that the player left");
    assert!(!said(&apps[0], "lost the connection"), "a player who left is not held for a rejoin");
    // The others play on in step.
    let mut rest = apps.split_off(2);
    let at = game(&apps[0]).tick();
    run_to(&mut apps, at + 300);
    assert!(assert_same_digests(&apps) > 50);
    // The computer plays on for a player who left, as for one who was dropped.
    for a in &apps {
        assert_eq!(a.world().resource::<SimLink>().curr().ai_seats, [PlayerId(2)]);
        assert!(said(a, "The computer plays on for Data"));
    }
    rest.clear();
}

#[test]
fn a_host_that_will_not_repair_ends_the_match_for_everyone_with_the_reason() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("unrepaired"));
    // The host repairs nobody and gives a repair a moment only.
    let o = NetOptions { limits: Some(ResyncLimits { resyncs_per_seat: 0, min_attempt_interval: Duration::from_millis(1), repair_wait: Duration::from_millis(300), ..ResyncLimits::default() }), ..opts(&dir) };
    let mut apps = launch(&r, 1, 0, &[], &o);
    run_to(&mut apps, 300);
    game(&apps[1]).inject(spoil());
    until(&mut apps, "the match is over on both", |a| a.iter().all(|x| state(x) == AppState::FrontEnd));
    let notice = |a: &App| a.world().resource::<Multiplayer>().notice.clone().unwrap();
    // The host names the reason and its report. The guest reads the same reason, not only
    // that the host left.
    let (host, guest) = (notice(&apps[0]), notice(&apps[1]));
    assert!(host.contains("was not repaired in time") && host.contains(".star"), "{host}");
    assert!(guest.contains("was not repaired in time") && !guest.contains("host left"), "{guest}");
    assert!(!reports(&dir).is_empty());
}

#[test]
fn the_host_leaving_ends_the_match_for_the_others_with_a_message() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("hostleft"));
    let mut apps = launch(&r, 1, 0, &[], &opts(&dir));
    run_to(&mut apps, 300);
    // F10 on the host: leave.
    apps[0].world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F10);
    until(&mut apps, "the guest is back at the multiplayer screen", |a| state(&a[0]) == AppState::FrontEnd && state(&a[1]) == AppState::FrontEnd);
    apps[0].world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::F10);
    let guest = &apps[1];
    assert_eq!(screen_of(guest), Screen::Multiplayer);
    let notice = guest.world().resource::<Multiplayer>().notice.clone().unwrap();
    assert!(notice.contains("host left"), "{notice}");
    assert!(!guest.world().contains_resource::<NetGame>() && !guest.world().contains_resource::<SimLink>() || guest.world().resource::<SimLink>().player() != PlayerId(1));
    // The guest wrote its replay before it went.
    let replays = std::fs::read_dir(&dir).unwrap().filter_map(Result::ok).filter(|e| e.file_name().to_string_lossy().starts_with("match-") && e.file_name().to_string_lossy().ends_with(".star")).count();
    assert!(replays >= 1, "no replay in {dir:?}");
}

#[test]
fn a_removed_client_is_back_at_the_multiplayer_screen_with_the_reason() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("removed"));
    let mut apps = launch(&r, 2, 1, &[], &opts(&dir));
    run_to(&mut apps, 300);
    game(&apps[0]).control().kick(PlayerId(2)).unwrap();
    until(&mut apps, "the kicked client leaves", |a| state(&a[2]) == AppState::FrontEnd);
    assert_eq!(screen_of(&apps[2]), Screen::Multiplayer);
    let notice = apps[2].world().resource::<Multiplayer>().notice.clone().unwrap();
    assert!(notice.contains("removed"), "{notice}");
    // The others drop the seat and play on.
    let at = game(&apps[0]).tick();
    let mut rest = apps.split_off(2);
    run_to(&mut apps, at + 450);
    assert!(assert_same_digests(&apps) > 100);
    rest.clear();
}

#[test]
fn a_protocol_violation_is_a_kick() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("violation"));
    let mut apps = launch(&r, 2, 1, &[], &opts(&dir));
    run_to(&mut apps, 300);
    // Seat 2 sends a record for a turn nobody asked for: the host's router calls it a violation.
    game(&apps[2]).with_peer(|p| {
        let bogus = TurnCommands { turn: 999_999, slot: PlayerId(2), commands: Vec::new(), schedule: Vec::new(), digest: None };
        p.router_mut().send_message(Destination::All, &Message::Turn(bogus)).unwrap();
    });
    until(&mut apps, "the host kicks it", |a| game(&a[0]).read(|s| s.violations.contains_key(&PlayerId(2))) && state(&a[2]) == AppState::FrontEnd);
    assert_eq!(protocol_reaction(PlayerId(0), PlayerId(0), PlayerId(2)), Reaction::Kick(PlayerId(2)));
    let said = game(&apps[0]).read(|s| s.said.iter().any(|l| l.contains("was removed from the game")));
    assert!(said);
    // A peer that is not the host only notes it; the host breaking the protocol ends the match.
    assert_eq!(protocol_reaction(PlayerId(1), PlayerId(0), PlayerId(2)), Reaction::Note);
    assert_eq!(protocol_reaction(PlayerId(1), PlayerId(0), PlayerId(0)), Reaction::EndMatch);
}

// ---------------------------------------------------------------------------
// Desync
// ---------------------------------------------------------------------------

fn spoil() -> Fault {
    // A ship that only this peer's sim has.
    let odf = net_data().content.key("fx_frigate").unwrap();
    Fault::Inject(Command {
        player: PlayerId::SCRIPT,
        seq: 9_000_000,
        kind: CommandKind::Edit(Edit::Spawn { odf, player: PlayerId(1), pos: Vec3::from_f32([100.0, 0.0, 100.0]), heading: (sta_core::Fixed::ZERO, sta_core::Fixed::ONE) }),
    })
}

fn reports(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "star")).collect();
    v.sort();
    v
}

fn side_of(path: &Path, data: &ScreenData) -> sta_net::diagnose::Side {
    let label = path.file_name().unwrap().to_string_lossy().into_owned();
    let replay = sta_net::diagnose::read_replay(&label, &std::fs::read(path).unwrap()).unwrap();
    let setup = replay.setup(data.content.clone()).unwrap();
    let sim = match replay.starts {
        StartRec::Bare => Sim::from_setup(&setup),
        StartRec::Races { .. } => Sim::from_setup_with_starts(&setup, &data.races).0,
    };
    let sidecar = std::fs::read_to_string(format!("{}.desync.txt", path.display())).ok();
    sta_net::diagnose::Side { label, replay, sim, sidecar }
}

#[test]
fn an_injected_desync_halts_every_peer_and_writes_reports_the_diagnosis_localises() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("desync"));
    // The host will not repair anyone (a seat with no resyncs left): the match stays stopped
    // for as long as the host gives a repair (here: longer than the test looks at it).
    let o = NetOptions { limits: Some(ResyncLimits { resyncs_per_seat: 0, min_attempt_interval: Duration::from_millis(1), repair_wait: Duration::from_secs(3600), ..ResyncLimits::default() }), ..opts(&dir) };
    let mut apps = launch(&r, 2, 1, &[], &o);
    run_to(&mut apps, 300);
    // Damage on seat 1's sim only, applied on its next step.
    game(&apps[1]).inject(spoil());
    // Halted, the report written, and at the tick that differs: a peer that the others stopped
    // before it got there runs on to it and stops there.
    until(&mut apps, "every peer halted with a report at the differing tick", |a| {
        a.iter().all(|x| {
            game(x).read(|s| {
                let r = s.peer().router();
                r.halted() && s.desync.as_ref().is_some_and(|d| d.report.is_some() && r.own_digest(d.tick).is_some())
            })
        })
    });
    // They stay halted: the match does not run on.
    let at: Vec<_> = apps.iter().map(|a| game(a).tick()).collect();
    for _ in 0..20 {
        for a in apps.iter_mut() {
            a.update();
        }
    }
    assert_eq!(apps.iter().map(|a| game(a).tick()).collect::<Vec<_>>(), at);
    // Each peer's words name the tick and the report, outside the HUD.
    for a in &apps {
        let lines = a.world().resource::<NetStatus>().0.clone();
        assert!(lines.iter().any(|l| l.contains("out of step at tick")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("Report:") && l.contains(".star")), "{lines:?}");
    }
    // The host, which will not repair the seat, and the seat it refused say that the match is stopped for good. The
    // third peer waits for the host's word: it is told nothing more until the host ends the match or shows no sign.
    until(&mut apps, "the host and the refused seat say the match is stopped for good", |a| a.iter().take(2).all(|x| x.world().resource::<NetStatus>().0.iter().any(|l| l.contains("stopped for good"))));
    assert!(playing(&apps[2]) && game(&apps[2]).ending().is_none(), "the waiting peer ended the match");
    // Reports: one `.star` and one sidecar per peer, and the diagnosis finds the injected tick.
    let files = reports(&dir);
    assert_eq!(files.len(), 3, "{files:?}");
    for f in &files {
        assert!(PathBuf::from(format!("{}.desync.txt", f.display())).exists());
    }
    let seat_of = |p: &PathBuf| p.file_name().unwrap().to_string_lossy().contains("seat1");
    let bad = files.iter().find(|p| seat_of(p)).unwrap();
    let host = files.iter().find(|p| p.file_name().unwrap().to_string_lossy().contains("seat0")).unwrap();
    let data = net_data();
    let report = sta_net::diagnose::diagnose(side_of(host, &data), side_of(bad, &data), &sta_net::diagnose::Options::default()).expect("a diagnosis");
    assert!(report.diverged(), "{}", report.to_markdown());
    let d = report.divergence.as_ref().unwrap();
    let injected = game(&apps[1]).with_peer(|p| p.replay().commands.iter().find(|l| l.command.seq == 9_000_000).map(|l| l.tick));
    assert!(injected.is_none_or(|t| d.tick >= t.saturating_sub(3) && d.tick <= t + 3), "diverged at {} vs injected {injected:?}", d.tick);
    assert!(!d.sections.is_empty());
}

#[test]
fn a_repairable_desync_is_repaired_and_the_reports_are_still_written() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("repair"));
    let o = NetOptions { limits: Some(ResyncLimits { min_attempt_interval: Duration::from_millis(1), bytes_per_sec: 100_000_000, burst_bytes: 100_000_000, ..ResyncLimits::default() }), ..opts(&dir) };
    let mut apps = launch(&r, 1, 0, &[], &o);
    run_to(&mut apps, 300);
    game(&apps[1]).inject(spoil());
    until(&mut apps, "the guest is repaired", |a| game(&a[1]).read(|s| s.desync.as_ref().is_some_and(|d| d.stage == DesyncStage::Repaired)) && game(&a[0]).tick() > 400);
    let now = game(&apps[0]).tick();
    run_to(&mut apps, now + 300);
    // The digests agree again from the repair on.
    let (a, b) = (game(&apps[0]).with_peer(|p| p.replay().digests.clone()), game(&apps[1]).with_peer(|p| p.replay().digests.clone()));
    let last = a.iter().rev().find(|(t, _)| b.iter().any(|(u, _)| u == t)).unwrap();
    assert_eq!(b.iter().find(|(u, _)| *u == last.0).unwrap().1, last.1);
    assert!(!reports(&dir).is_empty());
    assert!(apps[1].world().resource::<NetStatus>().0.iter().any(|l| l.contains("repaired")));
}

/// A desync after a repaired one is noted like the first: its own report and its own words. Before: only the
/// first desync of a match was.
#[test]
fn a_second_desync_after_a_repair_writes_its_own_report() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("repair-twice"));
    let o = NetOptions { limits: Some(ResyncLimits { min_attempt_interval: Duration::from_millis(1), bytes_per_sec: 100_000_000, burst_bytes: 100_000_000, ..ResyncLimits::default() }), ..opts(&dir) };
    let mut apps = launch(&r, 1, 0, &[], &o);
    run_to(&mut apps, 300);
    game(&apps[1]).inject(spoil());
    until(&mut apps, "the guest is repaired", |a| game(&a[1]).read(|s| s.desync.as_ref().is_some_and(|d| d.stage == DesyncStage::Repaired)) && game(&a[0]).tick() > 400);
    let first = game(&apps[1]).read(|s| s.desync.as_ref().map(|d| d.tick)).unwrap();
    let now = game(&apps[0]).tick();
    run_to(&mut apps, now + 300);
    game(&apps[1]).inject(spoil());
    until(&mut apps, "the guest is repaired again", |a| game(&a[1]).read(|s| s.desync.as_ref().is_some_and(|d| d.tick > first && d.stage == DesyncStage::Repaired)));
    let own: Vec<_> = reports(&dir).into_iter().filter(|p| p.file_name().unwrap().to_string_lossy().contains("seat1")).collect();
    assert_eq!(own.len(), 2, "one report for each desync: {own:?}");
    let said = apps[1].world().resource::<NetStatus>().0.iter().filter(|l| l.contains("out of step at tick")).count();
    assert!(said >= 1, "the second one is told too");
}

/// Which stop is a desync not noted yet: the first, and one at a later tick once the noted one was repaired.
#[test]
fn a_stop_after_a_repaired_desync_is_a_new_desync() {
    use super::net_match::{DesyncInfo, is_new_desync};
    let noted = |stage| DesyncInfo { tick: 100, report: None, error: None, stage };
    assert!(is_new_desync(None, 100));
    assert!(!is_new_desync(Some(&noted(DesyncStage::Repairing)), 250), "still being repaired");
    assert!(!is_new_desync(Some(&noted(DesyncStage::Stopped("for good".into()))), 250));
    assert!(!is_new_desync(Some(&noted(DesyncStage::Repaired)), 100), "the repaired one's own tick");
    assert!(is_new_desync(Some(&noted(DesyncStage::Repaired)), 250));
}

// ---------------------------------------------------------------------------
// The same map
// ---------------------------------------------------------------------------

#[test]
fn a_peer_with_another_map_refuses_the_start_naming_it() {
    let _one = one_at_a_time();
    let (r, dir) = (fast_relay(), tmp("map"));
    let o = opts(&dir);
    let data = net_data();
    let mut apps: Vec<App> = (0..2).map(|_| client(data.clone(), o.clone())).collect();
    // The guest's file for the same map is not the host's.
    let mut other = data.maps[0].def.as_ref().clone();
    other.bounds.1.x = sta_core::Fixed::from_int(77_777);
    apps[1].world_mut().resource_mut::<OwnMap>().0 = Some(other);
    host_through_screens(&mut apps[0], &r, "Picard", "");
    pump_apps(&mut [&mut apps[0]], "the host is in the lobby", |a| in_screen(a[0], Screen::Lobby));
    let code = session_of(&apps[0]).code().to_string();
    join_through_screens(&mut apps[1], &r, "Riker", &code, "");
    pump_apps(&mut refs(&mut apps), "seated", |a| in_screen(a[1], Screen::Lobby) && seat_is(session_of(a[0]), 1, |x| x.kind == crate::frontend::lobby::Kind::Human));
    ready_up(&mut apps, 1);
    pump_apps(&mut refs(&mut apps), "may launch", |a| act_entity(a[0], MpAct::Launch).is_some());
    press(&mut apps[0], MpAct::Launch);
    until(&mut apps, "the guest refuses", |a| state(&a[1]) == AppState::FrontEnd && a[1].world().resource::<Multiplayer>().notice.is_some());
    let notice = apps[1].world().resource::<Multiplayer>().notice.clone().unwrap();
    assert!(notice.contains("fx_two_bases") && notice.contains("not the host's copy"), "{notice}");
    assert!(!apps[1].world().contains_resource::<NetGame>());
    assert!(!apps[1].world().contains_resource::<crate::shared::run::NetGameRunning>(), "the marker goes with the game");
    // The check on its own, with both failure shapes.
    let start = start_for(&data.maps[0].def);
    assert!(check_map(&start, &data.maps[0].def).is_ok());
    assert!(check_map(&start, &data.maps[1].def).unwrap_err().contains("fx_four_corners"));
    let mut edited = data.maps[0].def.as_ref().clone();
    edited.bounds.1.x = sta_core::Fixed::from_int(1);
    assert!(check_map(&start, &edited).unwrap_err().contains("fx_two_bases"));
}

/// A host's `Start` for `map`; only the map reference matters to `check_map`.
fn start_for(map: &sta_content::MapDef) -> sta_net::proto::Start {
    sta_net::proto::Start {
        seed: 0,
        map: sta_net::proto::MapRef { name: map.name.clone(), digest: sta_net::proto::map_digest(map).unwrap() },
        options: Default::default(),
        seats: Vec::new(),
        host: PlayerId(0),
        turn: Default::default(),
        rules: sta_net::proto::RulesIdentity::digest(net_data().content.digest()),
    }
}
