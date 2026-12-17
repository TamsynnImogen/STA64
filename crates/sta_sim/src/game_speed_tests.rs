//! #2028: the session's game-speed setting is lockstep state that a mission script and the
//! player's speed control both write (`CommandKind::GameSpeed`), the last writer winning. The
//! replay reproduces it and a snapshot keeps it.

use std::sync::Arc;

use crate::command::{Command, CommandKind};
use crate::replay::{Recorder, Replay};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{PlayerId, Sim, SimEvent, TeamId, WorldSource};

fn setup() -> GameSetup {
    GameSetup {
        seed: 11,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::new(sta_content::fake::db()),
        players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human }],
        options: GameOptions::default(),
    }
}

fn speed(player: PlayerId, setting: u16) -> Command {
    Command { player, seq: 1, kind: CommandKind::GameSpeed(setting) }
}

fn refused(sim: &mut Sim, c: Command) -> bool {
    sim.step(&[c]).events.iter().any(|e| matches!(e, SimEvent::Rejected { .. }))
}

#[test]
fn script_and_player_write_one_setting_and_the_last_writer_wins() {
    let mut sim = Sim::from_setup(&setup());
    assert_eq!(sim.view().attrs.game_speed, None, "the profile's default setting until someone sets one");
    let before = sim.digest();
    assert!(refused(&mut sim, speed(PlayerId::SCRIPT, 0)), "the loader ignores a setting below one");
    assert!(refused(&mut sim, speed(PlayerId(0), 0)), "so does the player's control");
    assert!(refused(&mut sim, speed(PlayerId(200), 5)), "neither a seat nor the script nor the bench");
    assert_eq!(sim.view().attrs.game_speed, None);
    assert!(!refused(&mut sim, speed(PlayerId::SCRIPT, 9)));
    assert_eq!(sim.view().attrs.game_speed, Some(9), "kept raw, no upper clamp");
    assert_ne!(sim.digest(), before, "the setting enters the digest once set");
    assert!(!refused(&mut sim, speed(PlayerId(0), 2)));
    assert_eq!(sim.view().attrs.game_speed, Some(2), "the player's write replaces the script's");
    assert!(!refused(&mut sim, speed(PlayerId::SCRIPT, 7)));
    assert_eq!(sim.view().attrs.game_speed, Some(7), "and the script's replaces the player's");
    // Both in one tick: the later command in the tick's order wins.
    sim.step(&[speed(PlayerId(0), 3), speed(PlayerId::SCRIPT, 5)]);
    assert_eq!(sim.view().attrs.game_speed, Some(5));
}

#[test]
fn the_replay_reproduces_the_speed_and_a_mid_game_save_keeps_it() {
    let mut rec = Recorder::with_interval(&setup(), 10);
    for t in 0..40 {
        let cmds = match t {
            15 => vec![speed(PlayerId::SCRIPT, 4)],
            22 => vec![speed(PlayerId(0), 6)],
            31 => vec![speed(PlayerId::SCRIPT, 4)],
            _ => Vec::new(),
        };
        rec.step(&cmds);
    }
    let live = rec.sim();
    assert_eq!(live.view().attrs.game_speed, Some(4));
    let saved = live.snapshot();
    let digest = live.digest();
    let replay = rec.finish();
    let played = Replay::decode(&replay.encode()).unwrap().play(Arc::new(sta_content::fake::db())).unwrap();
    assert_eq!((played.view().attrs.game_speed, played.digest()), (Some(4), digest));
    let restored = Sim::from_snapshot(&saved, Some(Arc::new(sta_content::fake::db()))).unwrap();
    assert_eq!((restored.view().attrs.game_speed, restored.digest()), (Some(4), digest));
}
