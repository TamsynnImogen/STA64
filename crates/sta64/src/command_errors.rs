//! What the shipped program does when a queued command fails: it writes the error to the log and
//! carries on, where Bevy's own handler would end the program.
//!
//! The usual case is a command for an entity that another system removed in the same frame (a
//! screen redrawn while a widget on it was being painted). The command has nothing left to do, and
//! ending a player's match for it is out of proportion. Everything else keeps Bevy's rule: a panic
//! (in a system, an observer or a command) goes on unwinding, and an error a system or an observer
//! returns is handled by its severity, which ends the program unless the error says otherwise.
//!
//! Tests do not use this handler, and neither do the program's automated runs (scripted playtests,
//! frames, footage, `STA64_AUTOMATED=1`; `maintenance::interactive`): there a failed command
//! stays a failure, so they go on finding the systems that race.

use std::collections::BTreeSet;
use std::sync::Mutex;

use bevy::ecs::error::{BevyError, ErrorContext, Severity, match_severity};

/// The kinds of failure already logged. A racing pair of systems can fail every frame, each time for
/// another entity: a kind is logged once.
static LOGGED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// No more kinds than this are logged in one run; one line says when the limit is reached.
const MOST_KINDS: usize = 200;

/// The program's fallback error handler (`App::set_error_handler`) in a player's session.
pub(crate) fn carry_on_after_a_failed_command(mut error: BevyError, context: ErrorContext) {
    // Only a failed command that would end the program is taken over: a milder error keeps its own handling.
    if !matches!(context, ErrorContext::Command { .. }) || error.severity() != Severity::Panic {
        return match_severity(error, context);
    }
    // A command that panicked: Bevy passes the panic through here, and it goes on.
    if let Some(payload) = error.take_payload() {
        std::panic::resume_unwind(payload);
    }
    let text = error.to_string();
    match note(kind(&context.name().to_string(), &text)) {
        Note::First => bevy::log::error!("{context}: {} (the program carries on; failures of this kind are logged once)", text.trim_end()),
        Note::Full => bevy::log::error!("{MOST_KINDS} kinds of failed command were logged; further kinds are not logged in this run"),
        Note::Known => {}
    }
}

/// What tells one kind of failure from another: the command's name (when the build knows it) and the
/// error's first line with every number replaced, so that the same failure for another entity is the same kind.
fn kind(name: &str, text: &str) -> String {
    let mut kind = format!("{name}: ");
    let mut in_number = false;
    for c in text.lines().next().unwrap_or_default().chars() {
        if c.is_ascii_digit() {
            if !std::mem::replace(&mut in_number, true) {
                kind.push('#');
            }
        } else {
            in_number = false;
            kind.push(c);
        }
    }
    kind
}

#[derive(Debug, PartialEq, Eq)]
enum Note {
    /// Not seen before: log it.
    First,
    /// Seen before.
    Known,
    /// New, and the first one past the limit: say once that no more are logged.
    Full,
}

fn note(kind: String) -> Note {
    note_in(&mut LOGGED.lock().unwrap_or_else(|e| e.into_inner()), kind)
}

fn note_in(logged: &mut BTreeSet<String>, kind: String) -> Note {
    if logged.contains(&kind) || logged.len() > MOST_KINDS {
        return Note::Known;
    }
    // The entry past the limit marks that the closing line was written.
    let full = logged.len() == MOST_KINDS;
    logged.insert(if full { String::new() } else { kind });
    if full { Note::Full } else { Note::First }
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
    fn the_same_failure_for_another_entity_is_one_kind() {
        let a = kind("insert", "Entity despawned: The entity with ID 245v1 is invalid; its index now has generation 2.\nmore");
        let b = kind("insert", "Entity despawned: The entity with ID 9v12 is invalid; its index now has generation 13.");
        assert_eq!(a, b);
        assert_eq!(a, "insert: Entity despawned: The entity with ID #v# is invalid; its index now has generation #.");
        assert_ne!(a, kind("remove", "Entity despawned: The entity with ID 245v1 is invalid; its index now has generation 2."));
    }

    #[test]
    fn a_kind_is_logged_once_and_the_limit_is_said_once() {
        let mut logged = BTreeSet::new();
        assert_eq!(note_in(&mut logged, "one".into()), Note::First);
        assert_eq!(note_in(&mut logged, "one".into()), Note::Known);
        for n in 1..MOST_KINDS {
            assert_eq!(note_in(&mut logged, format!("kind {n}")), Note::First);
        }
        assert_eq!(note_in(&mut logged, "one too many".into()), Note::Full);
        assert_eq!(note_in(&mut logged, "one too many".into()), Note::Known);
        assert_eq!(note_in(&mut logged, "and another".into()), Note::Known);
        assert_eq!(note_in(&mut logged, "one".into()), Note::Known);
    }

    #[test]
    fn a_milder_error_of_a_command_keeps_its_own_handling() {
        // A warning goes to Bevy's handler, which logs it; it is not noted here.
        let error = BevyError::warning("only a warning of this test");
        carry_on_after_a_failed_command(error, ErrorContext::Command { name: bevy::utils::prelude::DebugName::borrowed("test") });
        assert!(!LOGGED.lock().unwrap().iter().any(|kind| kind.contains("only a warning of this test")));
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
