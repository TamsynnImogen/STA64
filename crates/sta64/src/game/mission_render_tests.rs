//! The headless mission renderer (`bench::mission_render`) on an authored mission: the mission is
//! started from the front end by the renderer, a plan plays the human seat, and the dumps taken on
//! the script's shot and fades carry the presentation state of that moment. Runs without a GPU
//! (the state lines, no PNG); `STA64_GPU_TESTS=1` adds the offscreen frames.

use super::*;
use crate::bench::mission_render::{MissionRenderPlugin, read_states};
use crate::shared::launch_options::{MissionRenderOpts as Opts, Triggers};

/// Invented: a cineractive that cuts to black with a shot, fades back in, ends, and wins.
const SCRIPT: &str = "script = {}\n\
    local step = 0\n\
    MMM.register(function(t)\n\
      if step == 0 and t >= 1 then\n\
        step = 1\n\
        Cineractive.active = true\n\
        A2.FadeOut(script, 0, 0, 0, true)\n\
        Cineractive:lookFrom(Vector(3000, 500, 3000))\n\
        Cineractive:lookAt(Vector(3500, 0, 3500))\n\
      elseif step == 1 and t >= 1.5 then\n\
        step = 2\n\
        A2.FadeIn(script, 0.5, 0, 0, true)\n\
      elseif step == 2 and t >= 3 then\n\
        step = 3\n\
        Cineractive.active = false\n\
      elseif step == 3 and t >= 3.5 then\n\
        step = 4\n\
        Mission:finish(true, 0)\n\
      end\n\
    end)\n";

/// Invented: waits for control, says so, and reports whether it sees the map's labelled object
/// (the view, labels and runtime it reads are the client's own).
const PLAN: &str = "wait_until(control, 30)\nnote('control')\nnote('moon ' .. (label('moon') and 'seen' or 'missing'))\nwait(60)\n";

/// The map view's content for the link's readers, which the fake build leaves out.
fn content(mut commands: Commands, data: Res<ScreenData>, link: Option<Res<SimLink>>, have: Option<Res<crate::sim_link::ContentRes>>) {
    if link.is_some() && have.is_none() {
        commands.insert_resource(crate::sim_link::ContentRes(data.content.clone()));
    }
}

fn render_app(dir: &Path, render: bool) -> App {
    let plan = dir.join("plan.lua");
    std::fs::write(&plan, PLAN).unwrap();
    let opts = Opts {
        mission: "syn_tut1".into(),
        plan: Some(plan),
        dump_on: Triggers { shot: true, fade: true, cineractive: true, ..Triggers::default() },
        dump_at: vec![2.0],
        ..Opts::default()
    };
    let mut app = app(with_tutorial_script(SCRIPT));
    app.add_plugins(crate::input::camera_cinematic::CinematicCameraPlugin).add_systems(Update, content);
    app.world_mut().spawn((crate::shared::camera::Orbit { focus: Vec3::ZERO, yaw: 0.0, pitch: 0.7, dist: 400.0, home: (Vec3::ZERO, 1.0) }, Transform::default()));
    app.add_plugins(MissionRenderPlugin { opts, dir: dir.join("out"), size: (320, 180), render });
    app
}

/// Run until the renderer asks to exit (the mission is over and the debrief is up).
fn run_out(app: &mut App) {
    for _ in 0..3000 {
        app.update();
        if app.world().resource::<crate::bench::mission_render::Run>().exit.is_some() {
            return;
        }
    }
    panic!("the render run did not end (state {:?})", state(app));
}

fn reasons(s: &serde_json::Value) -> Vec<String> {
    s["reasons"].as_array().unwrap().iter().map(|r| r.as_str().unwrap().to_owned()).collect()
}

#[test]
fn the_dump_at_a_scripted_shot_holds_the_presentation_state_of_that_moment() {
    let dir = temp_dir("mission-render");
    let mut app = render_app(&dir, false);
    run_out(&mut app);
    assert_eq!(app.world().resource::<crate::bench::mission_render::Run>().exit, Some(0));
    let states = read_states(&dir.join("out"));
    let shot = states.iter().find(|s| reasons(s).iter().any(|r| r.starts_with("shot") || r == "cineractive on")).unwrap_or_else(|| panic!("a dump at the shot: {states:?}"));
    let r = reasons(shot);
    assert!(r.iter().any(|r| r == "cineractive on") && r.iter().any(|r| r == "fade out 0.0s"), "the shot's frame carries its cineractive and cut to black: {r:?}");
    assert_eq!(shot["cineractive"]["on"], true);
    assert_eq!(shot["fade"]["alpha"], 1.0, "the cut to black is drawn at the shot");
    assert_eq!(shot["camera"]["locked"], true, "the shot has the camera");
    assert_eq!(shot["app_state"], "InGame");
    assert!(shot["png"].is_null(), "no renderer, no frame");
    let at = states.iter().find(|s| reasons(s).iter().any(|r| r == "at 2s")).expect("the timed dump");
    let alpha = at["fade"]["alpha"].as_f64().unwrap();
    assert!(alpha > 0.0 && alpha < 1.0, "half way through the fade in at 2 s: {alpha}");
    assert!(states.iter().any(|s| reasons(s).iter().any(|r| r == "fade done alpha 0") && s["fade"]["alpha"] == 0.0), "the fade's end: {states:?}");
    let off = states.iter().find(|s| reasons(s).iter().any(|r| r == "cineractive off")).expect("the cineractive's end");
    assert_eq!(off["cineractive"]["on"], false);
    let plan = std::fs::read_to_string(dir.join("out/plan.jsonl")).unwrap();
    assert!(plan.contains("\"what\":\"control\""), "the plan was given control: {plan}");
    assert!(plan.contains("moon seen"), "and saw the client's world and labels: {plan}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// Invented: orders the first unit about every two seconds once it has control.
const ORDER_PLAN: &str = "wait_until(control, 30)\nlocal u = units{}[1]\nfor i = 1, 6 do\n  move(u, 100 * i, 200)\n  wait(2)\nend\nnote('done')\n";

/// The plan's timeline of a render run (8 ticks a frame before `--fast-until`) equals that of a
/// run that steps the same sim one tick at a time and resumes the plan at `tick % PLAN_EVERY == 0`,
/// as the sim-only playthrough does: the same events at the same ticks, the same orders.
#[test]
fn the_render_runs_plan_timeline_equals_a_tick_by_tick_run() {
    use sta_mission::playthrough::{Event, PLAN_EVERY, Plan};
    let dir = temp_dir("mission-render-timeline");
    let plan_path = dir.join("plan.lua");
    std::fs::write(&plan_path, ORDER_PLAN).unwrap();
    let opts = Opts { mission: "syn_tut1".into(), plan: Some(plan_path), fast_until: 1000.0, stop_at: Some(14.0), ..Opts::default() };
    let mut app = app(with_tutorial_script("script = {}\nMMM.register(function(t)\n  if t > 1e9 then Mission:finish(true, 0) end\nend)\n"));
    app.add_plugins(crate::input::camera_cinematic::CinematicCameraPlugin).add_systems(Update, content);
    app.world_mut().spawn((crate::shared::camera::Orbit { focus: Vec3::ZERO, yaw: 0.0, pitch: 0.7, dist: 400.0, home: (Vec3::ZERO, 1.0) }, Transform::default()));
    app.add_plugins(MissionRenderPlugin { opts, dir: dir.join("out"), size: (320, 180), render: false });
    run_out(&mut app);
    let end = app.world().resource::<SimLink>().real_curr().tick;
    let plans = app.world().non_send::<crate::bench::mission_render::PlanRun>();
    let resumes = plans.resumes.clone();
    // The opening tick runs in the first in-game frame, so tick 0 itself is not seen (nothing is
    // asked of a plan at tick 0: `control()` needs tick 2).
    let first = resumes[0] / PLAN_EVERY;
    assert!(first <= 1 && resumes.iter().copied().eq((first..).map(|k| k * PLAN_EVERY).take(resumes.len())), "every plan boundary is hit, none stepped over: {resumes:?}");
    assert!(resumes.last().is_some_and(|t| t + PLAN_EVERY > end), "up to the end {end}: {resumes:?}");
    let timeline = |text: &str| -> Vec<(u64, String, String)> {
        text.lines()
            .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
            .filter(|v| v["kind"] == "order" || v["kind"] == "plan")
            .map(|v| (v["tick"].as_u64().unwrap(), v["kind"].as_str().unwrap().to_owned(), v["what"].as_str().unwrap().to_owned()))
            .collect()
    };
    let rendered = timeline(&std::fs::read_to_string(dir.join("out/plan.jsonl")).unwrap());
    assert!(rendered.iter().filter(|e| e.1 == "order").count() >= 3, "the plan gave orders: {rendered:?}");

    // The reference: the same sim and script, one tick per step.
    let world = app.world();
    let launch = world.resource::<crate::game::mission_host::MissionLaunch>();
    let data = world.resource::<ScreenData>();
    let setup = launch.setup(sta_content::fake::two_bases(), data.content.clone());
    let (sim, _) = Sim::from_setup_with_warnings(&setup);
    let handle = launch.attach(&setup, &sim).expect("the synthetic script loads");
    let mut link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), launch.player()).with_controllers(vec![handle.controller()]);
    let mut plan = Plan::new(ORDER_PLAN, &[]).unwrap();
    let mut events: Vec<Event> = Vec::new();
    while link.real_curr().tick <= end {
        if link.real_curr().tick.is_multiple_of(PLAN_EVERY) {
            crate::bench::mission_render::resume_plan(&mut plan, &mut link, &handle, &data.content, &mut events);
        }
        link.tick();
    }
    let reference: Vec<_> = events.iter().filter(|e| e.kind == "order" || e.kind == "plan").map(|e| (e.tick, e.kind.to_owned(), e.what.clone())).collect();
    let n = rendered.len().min(reference.len());
    assert_eq!(rendered[..n], reference[..n], "the same events at the same ticks");
    assert!(n + 1 >= rendered.len().max(reference.len()), "{} against {} events", rendered.len(), reference.len());
    std::fs::remove_dir_all(dir).unwrap();
}

/// With a GPU: the same run drawn offscreen, a PNG per dump of the requested size.
#[test]
fn with_a_gpu_each_dump_writes_its_frame() {
    use bevy::render::RenderPlugin;
    use bevy::window::ExitCondition;
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        return;
    }
    let _gpu = sta_testkit::gpu_serial();
    let dir = temp_dir("mission-render-gpu");
    let plan = dir.join("plan.lua");
    std::fs::write(&plan, PLAN).unwrap();
    let mut app = App::new();
    app.add_plugins(
        crate::bench::mission_render::offscreen(DefaultPlugins.build(), (320, 180))
            // No window: the screens of this stand-in app expect the full client's resources once a window is there.
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, close_when_requested: false, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() }),
    );
    configure_sets(&mut app);
    app.init_resource::<ButtonInput<MouseButton>>();
    let data = ScreenData::fake();
    let scene = MenuSceneConfig::new(data.content.clone(), MenuMap::builtin_on_fake_content(), sta_content::fake::two_bases());
    app.insert_resource(data)
        .insert_resource(ScreensConfig { own_camera: false, fit_scale: false, ..default() })
        .insert_resource(MenuSceneSource(scene))
        .insert_resource(crate::clock::AnimClock::new(crate::clock::ClockMode::Bench { step: 1.0 / 30.0 }, 0))
        .insert_resource(with_tutorial_script(SCRIPT))
        .add_message::<crate::media::StopMovie>()
        .add_plugins((FlowPlugin, crate::sim_link::SimLinkPlugin, MenuSceneCorePlugin, ScreensPlugin, LoadingPlugin, PresentationPlugin, crate::media::campaign::CampaignMoviesPlugin))
        .add_plugins(crate::input::camera_cinematic::CinematicCameraPlugin)
        .add_systems(Update, (build_fake.run_if(resource_exists::<ActiveMatch>).run_if(resource_exists::<MissionLaunch>), content));
    app.world_mut().spawn((Camera3d::default(), crate::shared::camera::Orbit { focus: Vec3::ZERO, yaw: 0.0, pitch: 0.7, dist: 400.0, home: (Vec3::ZERO, 1.0) }, Transform::default()));
    let opts = Opts { mission: "syn_tut1".into(), plan: Some(plan), dump_on: Triggers { shot: true, ..Triggers::default() }, ..Opts::default() };
    app.add_plugins(MissionRenderPlugin { opts, dir: dir.join("out"), size: (320, 180), render: true });
    // Driven by `update`, not `run`: the render plugins finish their set-up here.
    app.finish();
    app.cleanup();
    run_out(&mut app);
    let states = read_states(&dir.join("out"));
    let shot = states.iter().find(|s| reasons(s).iter().any(|r| r.starts_with("shot"))).unwrap_or_else(|| panic!("the shot's dump: {states:?}"));
    assert_eq!(shot["cineractive"]["on"], true);
    let png = dir.join("out").join(shot["png"].as_str().expect("a frame"));
    let decoded = image::open(&png).expect("a PNG").to_rgba8();
    assert_eq!(decoded.dimensions(), (320, 180));
    let cams = shot["cameras"].as_array().unwrap();
    assert!(cams.iter().any(|c| c["target"] == "frame"), "the window's camera draws into the frame: {cams:?}");
    std::fs::remove_dir_all(dir).unwrap();
}
