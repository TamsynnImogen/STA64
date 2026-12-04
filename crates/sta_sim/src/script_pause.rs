//! The script pause: Armada I `PauseSimulation` / `UnpauseSimulation` ([`Edit::ScriptPause`]).
//!
//! Rule (read from the executable, static; not measured): a global switch, off at the start of a
//! mission. While it is on the world is not simulated: no movement, weapons, AI, production or
//! income. The mission's rules, action scripts and their timers keep running, as do movies and
//! presentation, so the script can end the pause. Commands still apply (a script spawns, edits and
//! removes while paused), and orders given then are carried out after it.
//!
//! STA64's tick keeps counting through a pause (scripts and replays are keyed on it), so what is
//! stored as an end tick (cooldowns, timed effects) runs out during one; the original's game
//! clock stands still.
//!
//! [`Edit::ScriptPause`]: crate::command::Edit::ScriptPause

use crate::Sim;
use crate::world::Fnv;

impl Sim {
    /// Whether a script has the world paused.
    pub fn script_paused(&self) -> bool {
        self.script_paused
    }

    /// A marker only while paused, so a run that never pauses keeps every digest.
    pub(crate) fn hash_script_pause(&self, hash: &mut Fnv) {
        if self.script_paused {
            hash.str("script-pause");
        }
    }
}

#[cfg(test)]
mod tests {
    use sta_core::{EntityId, Fixed, PlayerId, Vec3};

    use crate::Sim;
    use crate::command::{Command, CommandKind, Edit, Order};
    use crate::MoveStats;
    use crate::WorldSource as _;

    fn script(seq: u32, edit: Edit) -> Command {
        Command { player: PlayerId::SCRIPT, seq, kind: CommandKind::Edit(edit) }
    }

    fn moving() -> (Sim, EntityId) {
        let mut sim = Sim::new(1);
        let id = sim.spawn(0, Vec3::from_f32([0.0, 0.0, 0.0]), (Fixed::ZERO, Fixed::ONE), MoveStats::default());
        let to = Vec3::from_f32([0.0, 0.0, 5000.0]);
        sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Move { units: vec![id], to, queue: false, mode: None }) }]);
        for _ in 0..30 {
            sim.step(&[]);
        }
        (sim, id)
    }

    fn position(sim: &Sim, id: EntityId) -> Vec3 {
        sim.view().unit(id).unwrap().pos
    }

    #[test]
    fn a_paused_world_stands_still_and_goes_on_after() {
        let (mut sim, id) = moving();
        sim.step(&[script(1, Edit::ScriptPause(true))]);
        let (at, tick) = (position(&sim, id), sim.tick);
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert!(sim.script_paused());
        assert_eq!(position(&sim, id), at, "nothing moves");
        assert_eq!(sim.tick, tick + 30, "the tick counts on");
        sim.step(&[script(2, Edit::ScriptPause(false))]);
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert_ne!(position(&sim, id), at);
    }

    #[test]
    fn the_pause_is_saved_and_a_format_73_snapshot_loads_unpaused() {
        let (mut sim, _) = moving();
        let digest = sim.view().digest;
        sim.step(&[script(1, Edit::ScriptPause(true))]);
        assert_ne!(sim.view().digest, digest);
        let bytes = sim.snapshot();
        let restored = Sim::from_snapshot(&bytes, None).unwrap();
        assert!(restored.script_paused());
        assert_eq!(restored.view().digest, sim.view().digest);
        // Format 73 ends before the appended record.
        let mut old = bytes[..bytes.len() - 1].to_vec();
        old[4..6].copy_from_slice(&73u16.to_le_bytes());
        assert!(!Sim::from_snapshot(&old, None).unwrap().script_paused());
    }
}
