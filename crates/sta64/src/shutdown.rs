//! On a cold start the driver can still be compiling when the last window
//! closes. Dropping the task handles does not interrupt a native compiler
//! call. Keep the device alive until those calls return on the final frame.
use bevy::{
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        render_resource::{CachedPipelineState, PipelineCache},
    },
};
use std::time::{Duration, Instant};

#[derive(Resource)]
struct Exiting;

pub(super) fn install(app: &mut App) {
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render.add_systems(ExtractSchedule, mark_exit).add_systems(
        Render,
        drain
            .in_set(RenderSystems::PostCleanup)
            .run_if(resource_exists::<Exiting>),
    );
}

fn mark_exit(mut commands: Commands, exits: Extract<Res<Messages<AppExit>>>) {
    if !exits.is_empty() {
        commands.insert_resource(Exiting);
    }
}

fn drain(cache: Res<PipelineCache>) {
    // The render schedule has finished submitting work. Only wait for jobs
    // already handed to the async pool. Queued pipelines may lack assets
    // forever, and processing the queue here would start more work.
    let busy = || cache.pipelines().filter(|p| compiling(&p.state)).count();
    let active = busy();
    if active == 0 {
        return;
    }
    info!("Waiting for {active} active pipeline jobs on exit");
    let start = Instant::now();
    while busy() != 0 {
        if start.elapsed() >= Duration::from_secs(30) {
            warn!("Pipeline jobs still active after 30 seconds on exit");
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn compiling(state: &CachedPipelineState) -> bool {
    matches!(state, CachedPipelineState::Creating(task) if !task.is_finished())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{render::MainWorld, shader::ShaderCacheError, tasks::TaskPool};

    #[test]
    fn only_extract_exit_for_the_last_frame() {
        for exit in [AppExit::Success, AppExit::error()] {
            let mut main = MainWorld::default();
            main.init_resource::<Messages<AppExit>>();
            let mut app = App::new();
            app.insert_resource(main).add_systems(Update, mark_exit);
            app.update();
            assert!(!app.world().contains_resource::<Exiting>());
            app.world_mut()
                .resource_mut::<MainWorld>()
                .resource_mut::<Messages<AppExit>>()
                .write(exit);
            app.update();
            assert!(app.world().contains_resource::<Exiting>());
        }
    }

    #[test]
    fn wait_for_native_work_but_ignore_unstarted_and_finished_jobs() {
        let pool = TaskPool::new();
        let (release, wait) = std::sync::mpsc::channel();
        let state = CachedPipelineState::Creating(pool.spawn(async move {
            let _ = wait.recv();
            Err(ShaderCacheError::ShaderNotLoaded(AssetId::default()))
        }));
        assert!(!compiling(&CachedPipelineState::Queued));
        assert!(compiling(&state));
        release.send(()).unwrap();
        let start = Instant::now();
        while compiling(&state) {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::yield_now();
        }
    }
}
