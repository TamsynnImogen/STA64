//! Shared STA64 native client.
//!
//! Usage: `sta64 [--install-root <path>] [--mod <name>] [--view <model> | --map [<map>] | --skirmish [<map>] | --mission-report]`;
//! `sta64 --help` lists every flag, including the test bench's.
//!
//! The install root is a user-owned Armada II / Fleet Operations install. No
//! original game content ships with STA64; it is read from that install at run
//! time. With no mode flag the front end opens (menus, then Instant Action and the match); `--view`, `--map`, `--skirmish` and the bench flags go straight to their mode.

mod editor;
pub mod bench;
mod cheats;
pub mod game;
pub mod plugins;

mod platform;

mod audio;
mod capture;
mod screenshot;
mod save;
mod command_errors;
mod crash_report;
mod shutdown;
#[cfg(any(windows, target_os = "linux"))]
mod maintenance;
mod diagnostics;
mod footage;
mod frontend;
mod map;
mod mcp;
mod media;
mod viewer;

// The crates below, under the names their modules had here (ADR 0016 K5).
use sta64_render::render;
use sta64_shared::{app, clock, engine, shared, sim_link};
use sta64_ui::{input, ui};

use app::LaunchConfig;
use bevy::prelude::*;

/// The info overlay's two mount lines: the install and the layers mounted over it.
/// The install, the mounted layer chain and the detected profile with the
/// step and file that decided it (#2213: testers report this line, so a mod
/// running under a profile inherited from its parent or host shows here). A mod
/// often has its host's name and version, so the profile line names the active
/// mod chain itself.
pub(crate) fn mount_summary(root: &std::path::Path, vfs: &sta_vfs::Vfs) -> String {
    let chain: Vec<_> = vfs.layers().iter().map(|l| l.name()).collect();
    let archives = vfs.layers().iter().map(|l| l.archives.len()).sum::<usize>();
    let profile = sta_content::Profile::detect_with_source(vfs);
    let mods = match vfs.mod_names() {
        mods if mods.is_empty() => "no mod active".to_owned(),
        mods => {
            let named: Vec<String> = mods.iter().map(|name| mod_version(vfs, name).map_or_else(|| (*name).to_owned(), |v| format!("{name} (version {v})"))).collect();
            format!("active mod {}", named.join(" over "))
        }
    };
    format!("Install: {}\nMounted: {}  ({} FPQ archives)\nProfile: {profile}; {mods}", root.display(), chain.join(" -> "), archives)
}

/// The version a mounted mod states in its own `info.ini`.
fn mod_version(vfs: &sta_vfs::Vfs, name: &str) -> Option<String> {
    let (layer, source) = vfs.resolve_all("info.ini").into_iter().find(|(layer, _)| *layer == name)?;
    let bytes = vfs.read_from(vfs.layer_index(layer)?, source).ok()?;
    let ini = sta_vfs::mods::Ini::parse(&sta_vfs::text::decode_text(&bytes));
    ini.get("mod", "Version").map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned)
}

/// What the diagnostics file says about a mount: the summary and the detection's hint.
pub(crate) fn note_mount(report: &diagnostics::Report, summary: &str, vfs: &sta_vfs::Vfs) {
    for line in summary.lines().map(str::to_owned).chain(mount_note(vfs)) {
        report.note("Mount", &line);
    }
}

/// The detection's hint for the modder, for the log only: the summary above is also drawn on screen.
pub(crate) fn mount_note(vfs: &sta_vfs::Vfs) -> Option<String> {
    sta_content::Profile::detect_with_source(vfs).note.map(|n| format!("Note: {n}"))
}

/// `--where <asset>`: the profile and, for each name, every layer that
/// provides it, winner first (#2213). A bare name (no folder) is also looked up
/// the way the renderer and audio find textures, models and sounds.
fn where_report(vfs: &sta_vfs::Vfs, names: &[String]) {
    let sounds = sta_content::Profile::detect(vfs).sound_lookup();
    for name in names {
        let mut paths = vec![name.replace('\\', "/")];
        if !paths[0].contains('/') {
            paths.extend(sta_assets::find_model(vfs, name).map(|(p, _)| p));
            paths.extend(sta_assets::find_texture(vfs, name).map(|(p, _)| p));
            paths.extend(sounds.find(vfs, name).map(|(p, _)| p));
            if paths.len() > 1 {
                paths.remove(0);
            }
        }
        for path in paths {
            println!("{}", vfs.provenance(&path));
        }
    }
}

fn mount(cfg: &LaunchConfig, report: &diagnostics::Report) -> (sta_vfs::Vfs, String) {
    let Some(root) = &cfg.install_root else {
        return (sta_vfs::Vfs::default(), "No install root".into());
    };
    match sta_content::profile::mount_install(root, cfg.active_mod.as_deref()) {
        Ok((vfs, _)) => {
            let summary = mount_summary(root, &vfs);
            (vfs, summary)
        }
        Err(e) => {
            report.record("Install", &format!("Could not mount the game data: {e}"));
            (sta_vfs::Vfs::default(), format!("Install: {}\nNot mounted: {e}", root.display()))
        }
    }
}

/// Print which mission script every map would run (docs/MISSIONS.md).
fn mission_report(vfs: &sta_vfs::Vfs) -> bool {
    use sta_mission::Resolution;
    let labels = sta_mission::Labels::load(vfs);
    let mut maps: Vec<String> = map::match_map_paths(vfs).collect();
    maps.sort();
    if maps.is_empty() {
        eprintln!("mission report: no match or campaign maps found");
        return false;
    }
    let (mut lua, mut legacy, mut none) = (0, 0, 0);
    for p in &maps {
        let Some(Ok(d)) = vfs.read(p) else {
            eprintln!("{p:40} unreadable: could not read map data");
            continue;
        };
        let map = match sta_bzn::parse(&d) {
            Ok(m) => m,
            Err(e) => {
                println!("{p:40} unreadable: {e}");
                continue;
            }
        };
        let name = p.trim_start_matches("bzn/");
        match sta_mission::resolve(vfs, &labels, p, &map) {
            Resolution::Lua { path, matched_by } => {
                lua += 1;
                println!("{name:40} lua      {path}  (by {matched_by:?})");
            }
            Resolution::LegacyDll { files } => {
                legacy += 1;
                println!("{name:40} NEEDS LUA CONVERSION: {}", files.join(", "));
            }
            Resolution::None => {
                none += 1;
                println!("{name:40} -");
            }
        }
    }
    println!("\n{} maps: {lua} with a Lua mission, {legacy} with only legacy DLL scripts (need Lua conversion), {none} without a script", maps.len());
    // A scriptless map or a legacy-only mission is a valid finding. A missing
    // or unreadable map leaves the inventory incomplete even if other maps loaded.
    maps.len() == lua + legacy + none
}

/// The process's own arguments, with the install root defaulting to the
/// executable's directory, like the original game.
pub fn launch_config() -> app::LaunchConfig {
    let mut cfg = app::LaunchConfig::parse(std::env::args().skip(1));
    if cfg.install_root.is_none() {
        cfg.install_root = platform::default_install_root();
    }
    cfg
}

/// Launch the shared client with an explicit platform configuration.
pub fn run(mut cfg: LaunchConfig) {
    if cfg.help {
        print!("{}", app::USAGE);
        return;
    }
    if cfg.version {
        println!("STA64 {}", platform::diagnostic_build());
        return;
    }
    #[cfg(any(windows, target_os = "linux"))]
    let _session = maintenance::launch(&cfg);
    crash_report::install();
    for a in &cfg.unknown {
        eprintln!("ignoring unknown argument {a:?}");
    }
    if sta_sim::fingerprint::allow_other_build_from(cfg.allow_other_build) {
        eprintln!(
            "debugging: replays, snapshots and saves another development build made load (sim fingerprint of this build {:016x}); they may diverge",
            sta_sim::SIM_FINGERPRINT
        );
    }
    for flag in cfg.unsupported() {
        eprintln!("unsupported: {flag}");
    }
    // Bench runs that need no install, window or renderer (docs/TESTBENCH.md).
    if cfg.sim_only {
        std::process::exit(bench::run_sim_only(&cfg));
    }
    // The front end's scene on its own (UI-06): `--headless` with `STA64_MENU_SCENE=1`.
    if frontend::scene::requested(&cfg) {
        std::process::exit(frontend::scene::run_headless(&cfg));
    }
    if cfg.headless && cfg.scene.is_some() {
        std::process::exit(bench::run_headless(&cfg));
    }
    // The headless mission renderer is the front end's client, offscreen: no intro, no window.
    if let Some(opts) = &cfg.mission_render {
        if opts.mission.is_empty() {
            eprintln!("--mission-render needs a mission's map name");
            std::process::exit(2);
        }
        cfg.nointro = true;
    }
    let report = diagnostics::Report::open();
    let (vfs, summary) = mount(&cfg, &report);
    println!("{summary}");
    note_mount(&report, &summary, &vfs);
    if let Some(note) = mount_note(&vfs) {
        println!("{note}");
    }
    if !cfg.where_assets.is_empty() {
        where_report(&vfs, &cfg.where_assets);
        return;
    }
    if cfg.mission_report {
        if !mission_report(&vfs) {
            std::process::exit(1);
        }
        return;
    }
    let mut browser = viewer::browser(&vfs, cfg.view.as_deref(), summary);
    let teams = crate::shared::team_colours::TeamColours::load(&vfs);
    browser.team = teams.default_index();
    println!("{} team colours", teams.0.len());
    println!("{} models visible", browser.models.len());
    let table = sta_assets::load_sprite_table(&vfs);
    println!(
        "sprite tables: {} sprites, {} sprite nodes, {} animations",
        table.sprites.len(),
        table.sprite_nodes.len(),
        table.animations.len()
    );

    let mut app = App::new();
    // A player's session: a command that fails is logged and the match goes on. Automated runs
    // (scripted playtests, frames, footage, STA64_AUTOMATED=1) keep Bevy's rule, as the tests do.
    #[cfg(any(windows, target_os = "linux"))]
    let player = maintenance::interactive(&cfg);
    #[cfg(not(any(windows, target_os = "linux")))]
    let player = cfg.mission_render.is_none() && std::env::var_os("STA64_AUTOMATED").is_none();
    if player {
        app.set_error_handler(command_errors::carry_on_after_a_failed_command);
    }
    let mut catalogue = map::Catalogue::with_report(report.clone());
    app.insert_resource(report)
        .init_resource::<shared::diagnostics::Diagnostics>()
        .add_systems(PreUpdate, diagnostics::refresh);
    let plugins = DefaultPlugins.set(bevy::log::LogPlugin { custom_layer: bench::perf::framelog::layer, ..default() }).set(ImagePlugin::default_linear());
    let frame_size = cfg.frame_size.unwrap_or((1280, 720));
    if cfg.mission_render.is_some() {
        app.add_plugins(bench::mission_render::offscreen(plugins, frame_size))
            .add_plugins(bevy::app::ScheduleRunnerPlugin::run_loop(std::time::Duration::ZERO));
        if let Some(info) = app.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>()
            && shared::adapter::is_software_adapter(info.device_type, &info.name)
        {
            eprintln!("no GPU adapter: only a software adapter is available ({})", info.name);
            std::process::exit(bench::frames::NO_ADAPTER);
        }
        // No sound device is opened: the audio plugin keeps a mixer that is already there.
        app.insert_non_send(audio::Mixer::new(Box::new(audio::NullAudio::new().0)));
    } else {
        app.add_plugins(plugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "STA64".into(),
                // Wayland app_id / X11 WM_CLASS: lets the desktop match
                // sta64.desktop and show the STA64 icon.
                name: Some("sta64".into()),
                ..default()
            }),
            ..default()
        }));
        #[cfg(windows)]
        if let Some(root) = cfg.install_root.as_deref() {
            ui::display::read_extension_monitor(&mut app, root);
        }
        shutdown::install(&mut app);
    }
    app.insert_resource(render::sprites::SpriteTables(std::sync::Arc::new(table)))
        .insert_resource(teams)
        .insert_resource(render::reveal::Reveal { fog: cfg.reveal.0, shroud: cfg.reveal.1 })
        .insert_resource(render::profile::RenderProfile::for_content(sta_content::Profile::detect(&vfs)));
    // A play session survives a render pipeline that fails validation (safe mode, #1418); tests, the bench, the viewer and
    // control sessions do not.
    if render::safe_mode::plays(&cfg) {
        render::safe_mode::install(&mut app);
    }
    if cfg.mode() == app::Mode::FrontEnd {
        // INT-M4: no mode flag, so the front end; a match is built from its setup screen.
        app.insert_resource(frontend::screens::SelectedMod(cfg.active_mod.clone()));
        app.insert_resource(frontend::screens::ActiveMod(cfg.active_mod.clone()));
        app.insert_resource(frontend::screens::ModLaunchOptions { no_intro: cfg.nointro, no_ai: cfg.noai });
        if let Some(root) = &cfg.shell_art_root {
            match sta_vfs::Vfs::mount_install(root, None) {
                Ok(art) => { app.insert_resource(frontend::shell_art::ShellArtSource(art)); }
                Err(error) => warn!("Cannot mount shell artwork from {}: {error}", root.display()),
            }
        }
        let rts = sta_content::layered::cfg_h(&vfs, "RTS_CFG.h");
        let mut screens = frontend::screens::ScreensConfig::default();
        let maps = match game::flow::front_end_data(&vfs, &mut catalogue, cfg.install_root.as_deref()) {
            Ok(d) => {
                // The menu scene has the camera.
                screens.own_camera = false;
                let maps = game::flow::browser_for(&d.screens, browser.mount_summary.clone());
                app.insert_resource(d.screens)
                    .insert_resource(game::flow::MenuSceneSource(d.scene.clone()))
                    .insert_resource(d.scene)
                    .insert_resource(d.menu_music);
                // UI-25 / INT-M6: the install's campaigns, for Single Player's cards.
                let campaigns = if cfg.mission_render.is_some() {
                    bench::mission_render::campaigns(&vfs, cfg.install_root.as_deref(), cfg.active_mod.as_deref())
                } else {
                    game::mission_host::load_campaigns(&vfs, cfg.install_root.as_deref(), cfg.active_mod.as_deref())
                };
                if let Some((campaigns, movies)) = campaigns {
                    app.insert_resource(campaigns).insert_resource(movies);
                }
                maps
            }
            Err(e) => {
                eprintln!("front end: no content ({e}); the screens show nothing to play");
                let mut b = map::browser(&vfs, None, browser.mount_summary.clone());
                b.dirty = false;
                b
            }
        };
        app.insert_resource(screens)
            .insert_resource(catalogue)
            .insert_resource(game::flow::FlowConfig { install_root: cfg.install_root.clone() })
            .insert_resource(map::MapSeat(None))
            .insert_resource(map::CameraLimits::from_cfg(rts.as_ref()))
            .insert_resource(input::camera_tactical::TacticalConfig::from_cfg(rts.as_ref()))
            .insert_resource(input::camera_cinematic::ZoomHeights::from_cfg(rts.as_ref()))
            .insert_resource(crate::shared::mounted::Mounted(vfs))
            .insert_resource(maps);
    } else if cfg.windowed_scene() {
        // A normal windowed match built from a bench scene (docs/TESTBENCH.md
        // "Scenes"): the map view's rebuild builds it (`map::build_scene_sim`,
        // parallel to a mission's), once `game::scene_launch::SceneLaunch` is here.
        match cfg.scene.as_deref().map(game::scene_launch::SceneLaunch::prepare) {
            Some(Ok(launch)) => {
                let maps = map::browser(&vfs, Some(launch.map_name.as_str()), browser.mount_summary.clone());
                println!("{} maps visible", maps.maps.len());
                let rts = sta_content::layered::cfg_h(&vfs, "RTS_CFG.h");
                launch.install(&mut app);
                app.insert_resource(catalogue)
                    .insert_resource(map::CameraLimits::from_cfg(rts.as_ref()))
                    .insert_resource(input::camera_tactical::TacticalConfig::from_cfg(rts.as_ref()))
                    .insert_resource(input::camera_cinematic::ZoomHeights::from_cfg(rts.as_ref()))
                    .insert_resource(crate::shared::mounted::Mounted(vfs))
                    .insert_resource(maps);
            }
            Some(Err(e)) => {
                eprintln!("--scene: {e}");
                app.insert_resource(catalogue).insert_resource(crate::shared::mounted::Mounted(vfs)).insert_resource(browser);
            }
            None => unreachable!("windowed_scene() implies cfg.scene.is_some()"),
        }
    } else if let Some(m) = &cfg.map {
        let maps = map::browser(&vfs, Some(m.as_str()).filter(|m| !m.is_empty()), browser.mount_summary.clone());
        println!("{} maps visible", maps.maps.len());
        let rts = sta_content::layered::cfg_h(&vfs, "RTS_CFG.h");
        // A skirmish plays seat 0 unless told otherwise.
        let seat = cfg.seat.or(cfg.skirmish.then_some(0));
        if cfg.skirmish {
            app.insert_resource(game::SkirmishCfg::from_launch(&cfg));
        }
        app.insert_resource(map::MapSeat(seat))
            .insert_resource(catalogue)
            .insert_resource(map::CameraLimits::from_cfg(rts.as_ref()))
            .insert_resource(input::camera_tactical::TacticalConfig::from_cfg(rts.as_ref()))
            .insert_resource(input::camera_cinematic::ZoomHeights::from_cfg(rts.as_ref()))
            .insert_resource(crate::shared::mounted::Mounted(vfs))
            .insert_resource(maps);
    } else {
        app.insert_resource(crate::shared::mounted::Mounted(vfs)).insert_resource(browser);
    }
    // Sets, the sim link and the lanes' plugins for the mode.
    plugins::add_plugins(&mut app, &cfg);
    #[cfg(any(windows, target_os = "linux"))]
    maintenance::add(&mut app, &cfg);
    mcp::enable(&mut app, &cfg);
    bench::perf::framelog::add(&mut app);
    if let Some(opts) = &cfg.mission_render {
        let Some(dir) = cfg.frame_dir.clone().or_else(|| bench::mission_render::default_dir(opts)) else {
            eprintln!("--mission-render: no user data directory; give --frame-dir");
            std::process::exit(2);
        };
        println!("mission render: frames and state go to {}", dir.display());
        app.add_plugins(bench::mission_render::MissionRenderPlugin { opts: opts.clone(), dir, size: frame_size, render: true });
        std::process::exit(match app.run() {
            bevy::app::AppExit::Success => 0,
            bevy::app::AppExit::Error(c) => i32::from(c.get()),
        });
    }
    #[cfg(target_os = "android")]
    app.add_plugins(platform::lifecycle::AndroidLifecyclePlugin);
    if let bevy::app::AppExit::Error(code) = app.run() {
        crash_report::fatal_exit(code.get());
        #[cfg(not(target_os = "android"))]
        std::process::exit(i32::from(code.get()));
    }
}

#[cfg(target_os = "android")]
#[bevy_main]
fn main() {
    run(platform::android_launch_config());
}
