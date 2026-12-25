//! The client's plugin set builds one `Update` schedule. Bevy refuses an ordering cycle (a set ordered both
//! inside and after another, a chain closing back on itself) only when the schedule is built, which is a panic
//! at startup in every game, so each launch mode is built here as `run` builds it, without a window or a GPU.
//!
//! The same schedules can be listed, to compare the order of the systems before and after a change:
//! `STA64_SYSTEM_LIST=<folder>` writes three files per mode. docs/TESTBENCH.md ("Order of the systems") says how to
//! run and compare them.
//!
//! - `<mode>.txt`: the systems per [`GameSet`], in the order Bevy lists them in.
//! - `<mode>_pairs.txt`: every two systems that share data (one of them writing) without a declared order: the one
//!   listed first, the other, the data. These are the pairs a change elsewhere can turn round.
//! - `<mode>_order.txt`: the whole list, with the points where queued commands are applied (`apply_deferred`).

use bevy::prelude::*;

use crate::app::{GameSet, LaunchConfig};

/// `run`'s plugins without a window, a GPU, input devices or a sound device, then the lanes' plugins for `cfg`,
/// and the `Update` schedule built as the first frame builds it.
fn build_update_schedule(mode: &str, cfg: &LaunchConfig) -> Result<(), String> {
    use bevy::render::{RenderPlugin, settings::WgpuSettings};
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { render_creation: WgpuSettings { backends: None, ..default() }.into(), ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::gilrs::GilrsPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    // No sound device is opened: the audio plugin keeps a mixer that is already there.
    app.insert_non_send(crate::audio::Mixer::new(Box::new(crate::audio::NullAudio::new().0)));
    super::add_plugins(&mut app, cfg);
    app.finish();
    app.cleanup();
    match app.world_mut().try_schedule_scope(Update, |world, schedule| {
        schedule.initialize(world)?;
        if let Some(dir) = std::env::var_os("STA64_SYSTEM_LIST") {
            std::fs::write(std::path::Path::new(&dir).join(format!("{mode}.txt")), listing(schedule)).expect("the listing is written");
            let whole: String = schedule.systems().expect("the schedule was just built").map(|(_, system)| format!("{}\n", system.name())).collect();
            std::fs::write(std::path::Path::new(&dir).join(format!("{mode}_order.txt")), whole).expect("the order is written");
            let pairs = undeclared_pairs(schedule, world.components());
            std::fs::write(std::path::Path::new(&dir).join(format!("{mode}_pairs.txt")), pairs).expect("the pairs are written");
        }
        Ok::<_, bevy::ecs::schedule::ScheduleBuildError>(())
    }) {
        Ok(Ok(())) => Ok(()),
        other => Err(format!("{other:?}")),
    }
}

/// The schedule's systems in the order Bevy lists them in, per [`GameSet`]; those in none come last.
fn listing(schedule: &Schedule) -> String {
    use bevy::ecs::schedule::SystemSet;
    let sets = [GameSet::Bench, GameSet::Input, GameSet::SimLink, GameSet::Interpolate, GameSet::Render, GameSet::Ui, GameSet::Audio];
    let of = |set: GameSet| schedule.graph().systems_in_set(set.intern()).ok();
    let mut text = String::new();
    for set in sets.map(Some).into_iter().chain([None]) {
        text += &set.map_or("no set\n".to_owned(), |s| format!("{s:?}\n"));
        for (key, system) in schedule.systems().expect("the schedule was just built") {
            let listed = match set {
                Some(set) => of(set).is_some_and(|keys| keys.contains(&key)),
                None => !sets.iter().any(|&s| of(s).is_some_and(|keys| keys.contains(&key))),
            };
            if listed {
                text += &format!("  {}\n", system.name());
            }
        }
    }
    text
}

/// The pairs of systems with conflicting access and no declared order, `<first> | <second> | <data>` as listed,
/// sorted. No data named: one of the two has the whole world.
fn undeclared_pairs(schedule: &Schedule, components: &bevy::ecs::component::Components) -> String {
    let order: std::collections::HashMap<_, _> =
        schedule.systems().expect("the schedule was just built").enumerate().map(|(i, (key, system))| (key, (i, system.name().to_string()))).collect();
    let mut lines: Vec<String> = schedule.graph().conflicting_systems().iter()
        .map(|(a, b, data)| {
            let (first, second) = if order[a].0 < order[b].0 { (a, b) } else { (b, a) };
            let mut data: Vec<String> = data.iter().filter_map(|&id| components.get_name(id)).map(|name| name.to_string()).collect();
            data.sort();
            format!("{} | {} | {}\n", order[first].1, order[second].1, data.join(", "))
        })
        .collect();
    lines.sort();
    lines.concat()
}

/// A launch that never reads or writes the player's settings file (the settings persist only outside a
/// mission render), so the test leaves the machine's configuration alone.
fn launch(cfg: LaunchConfig) -> LaunchConfig {
    LaunchConfig { mission_render: Some(Default::default()), ..cfg }
}

/// The front end with the map view, the match flow, the HUD and every render plugin: the default launch.
#[test]
fn the_front_end_plugins_build_one_update_schedule_without_an_ordering_cycle() {
    build_update_schedule("front_end", &launch(LaunchConfig::default())).expect("the front end's Update schedule builds");
}

/// A skirmish launched from the command line.
#[test]
fn the_skirmish_plugins_build_one_update_schedule_without_an_ordering_cycle() {
    let cfg = launch(LaunchConfig { skirmish: true, map: Some(String::new()), ..default() });
    build_update_schedule("skirmish", &cfg).expect("the skirmish's Update schedule builds");
}

/// The model viewer.
#[test]
fn the_viewer_plugins_build_one_update_schedule_without_an_ordering_cycle() {
    let cfg = launch(LaunchConfig { viewer: true, ..default() });
    build_update_schedule("viewer", &cfg).expect("the viewer's Update schedule builds");
}
