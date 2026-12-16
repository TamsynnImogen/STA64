//! #2028: a mission script's game-speed setting is lockstep state. The sim keeps the setting
//! the script sent (`CommandKind::GameSpeed`), the replay reproduces it and a snapshot keeps it.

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
fn only_the_script_sets_the_speed_and_a_setting_below_one_is_ignored() {
    let mut sim = Sim::from_setup(&setup());
    assert_eq!(sim.view().attrs.game_speed, None, "the profile's default setting until a script sets one");
    let before = sim.digest();
    assert!(refused(&mut sim, speed(PlayerId(0), 5)), "a player's own command is refused");
    assert!(refused(&mut sim, speed(PlayerId::SCRIPT, 0)), "the loader ignores a setting below one");
    assert_eq!(sim.view().attrs.game_speed, None);
    assert!(!refused(&mut sim, speed(PlayerId::SCRIPT, 9)));
    assert_eq!(sim.view().attrs.game_speed, Some(9), "kept raw, no upper clamp");
    assert_ne!(sim.digest(), before, "the setting enters the digest once set");
}

#[test]
fn the_replay_reproduces_the_speed_and_a_mid_game_save_keeps_it() {
    let mut rec = Recorder::with_interval(&setup(), 10);
    for t in 0..40 {
        let cmds = if t == 15 { vec![speed(PlayerId::SCRIPT, 4)] } else { Vec::new() };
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
