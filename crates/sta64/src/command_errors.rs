//! What the shipped program does when a queued command fails: it writes the error to the log and
//! carries on, where Bevy's own handler would end the program.
//!
//! The usual case is a command for an entity that another system removed in the same frame (a
//! screen redrawn while a widget on it was being painted). The command has nothing left to do, and
//! ending a player's match for it is out of proportion. Everything else keeps Bevy's rule: a panic
//! (in a system, an observer or a command) goes on unwinding, and an error a system or an observer
//! returns is handled by its severity, which ends the program unless the error says otherwise.
//!
//! Tests do not use this handler: there a failed command stays a failure, so the test suite goes on
//! finding the systems that race.

use std::collections::BTreeSet;
use std::sync::Mutex;

use bevy::ecs::error::{BevyError, ErrorContext, match_severity};

/// The texts already logged. A racing pair of systems can fail every frame; each text is logged once.
static LOGGED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// No more texts than this are remembered (and logged): entity ids make the texts differ.
const MOST_TEXTS: usize = 200;

/// The program's fallback error handler (`App::set_error_handler`).
pub(crate) fn carry_on_after_a_failed_command(mut error: BevyError, context: ErrorContext) {
    if !matches!(context, ErrorContext::Command { .. }) {
        return match_severity(error, context);
    }
    // A command that panicked: Bevy passes the panic through here, and it goes on.
    if let Some(payload) = error.take_payload() {
        std::panic::resume_unwind(payload);
    }
    if let Some(text) = first_time(format!("{context}: {error}")) {
        bevy::log::error!("{text} (the program carries on; this text is logged once)");
    }
}

/// `text` when it has not been logged before and there is still room to remember it.
fn first_time(text: String) -> Option<String> {
    let mut logged = LOGGED.lock().unwrap_or_else(|e| e.into_inner());
    (logged.len() < MOST_TEXTS && logged.insert(text.clone())).then_some(text)
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.set_error_handler(carry_on_after_a_failed_command).add_plugins(MinimalPlugins);
        app
    }

    #[derive(Resource)]
    struct Gone(Entity);

    #[derive(Resource, Default)]
    struct Frames(u32);

    fn count(mut frames: ResMut<Frames>) {
        frames.0 += 1;
    }

    #[test]
    fn a_command_for_a_removed_entity_is_logged_and_the_program_carries_on() {
        let mut app = app();
        let gone = app.world_mut().spawn_empty().id();
        app.world_mut().despawn(gone);
        app.insert_resource(Gone(gone)).init_resource::<Frames>().add_systems(Update, (
            |mut commands: Commands, gone: Res<Gone>| {
                commands.entity(gone.0).insert(Name::new("late"));
            },
            count,
        ).chain());
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Frames>().0, 2, "the systems after the failed command ran, in both frames");
    }

    #[test]
    fn each_text_is_logged_once() {
        assert_eq!(first_time("a text of this test only".into()).as_deref(), Some("a text of this test only"));
        assert_eq!(first_time("a text of this test only".into()), None);
    }

    #[test]
    #[should_panic(expected = "a real fault")]
    fn a_panic_in_a_system_still_ends_the_program() {
        let mut app = app();
        app.add_systems(Update, || panic!("a real fault"));
        app.update();
    }

    #[test]
    #[should_panic(expected = "a real fault in a command")]
    fn a_panic_in_a_command_still_ends_the_program() {
        let mut app = app();
        app.add_systems(Update, |mut commands: Commands| commands.queue(|_: &mut World| panic!("a real fault in a command")));
        app.update();
    }

    #[test]
    #[should_panic(expected = "the system gave up")]
    fn an_error_a_system_returns_still_ends_the_program() {
        let mut app = app();
        app.add_systems(Update, || -> Result { Err("the system gave up".into()) });
        app.update();
    }
}
