//! The script pause: Armada I `PauseSimulation` / `UnpauseSimulation` ([`Edit::ScriptPause`]).
//!
//! Rule (measured on the original, Armada I): a global switch, off at the start of a mission.
//! While it is on the world is not simulated: nothing moves, fires, recharges or builds, and the
//! game clock stands still, so every cooldown, timed effect and hit stamp keeps the time it had
//! left (`Sim::clock`; the script's `GetTime` stands still too). The mission's rules, action
//! scripts and their timers keep running on the steps, as do movies and presentation, so the
//! script can end the pause. Script edits still apply: an object built then is there at once.
//! Orders, a player's or a script's, special weapons included, take effect only after the pause:
//! STA64 holds them and applies them in turn on the first step after it (measured: a move order,
//! a special ordered by script and one ordered on the HUD).
//!
//! Steps keep counting (`Sim::tick`: commands, replays and the view are keyed on it). The view
//! carries the clock too, and its own tick fields are moved onto the steps, so a remaining time
//! reads the same on either.
//!
//! [`Edit::ScriptPause`]: crate::command::Edit::ScriptPause

use crate::view::WorldView;
use crate::world::Fnv;
use crate::Sim;

impl Sim {
    /// Whether a script has the world paused.
    pub fn script_paused(&self) -> bool {
        self.script_paused
    }

    /// The ticks scripts have had the world paused so far: `tick - clock`.
    fn paused_for(&self) -> u64 {
        self.tick - self.clock
    }

    /// Nothing is hashed until a script has paused, so a run that never pauses keeps every digest.
    pub(crate) fn hash_script_pause(&self, hash: &mut Fnv) {
        if self.script_paused || self.paused_for() > 0 {
            hash.str("script-pause");
            hash.u64(u64::from(self.script_paused));
            hash.u64(self.paused_for());
            hash.u64(self.held_orders.len() as u64);
            for c in &self.held_orders {
                for b in postcard::to_allocvec(c).expect("a command serialises") {
                    hash.u64(u64::from(b));
                }
            }
        }
    }

    /// The view's tick fields are kept on the clock in the sim; the view gives them on its `tick`.
    pub(crate) fn to_view_time(&self, view: &mut WorldView) {
        let offset = self.paused_for();
        if offset == 0 {
            return;
        }
        for row in &mut view.beam_rows {
            row.ends += offset;
        }
        for row in &mut view.warp_rows {
            row.ramp_start += offset;
        }
        for (_, until) in &mut view.a1_specials.scrambled {
            *until += offset;
        }
        for status in &mut view.a1_specials.statuses {
            if let Some(until) = &mut status.until {
                *until += offset;
            }
        }
        for (_, at) in &mut view.attrs.enemy_hit {
            *at += offset;
        }
    }
}

#[cfg(test)]
mod tests {
    use sta_core::{EntityId, Fixed, PlayerId, Vec3, TICK_HZ};

    use crate::alert_tests::{game, put};
    use crate::command::{AlertState, Command, CommandKind, Edit, Order};
    use crate::MoveStats;
    use crate::Sim;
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
    fn a_paused_world_stands_still_its_clock_too_and_goes_on_after() {
        let (mut sim, id) = moving();
        sim.step(&[script(1, Edit::ScriptPause(true))]);
        let (at, tick, clock) = (position(&sim, id), sim.tick, sim.view().clock);
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert!(sim.script_paused());
        assert_eq!(position(&sim, id), at, "nothing moves");
        assert_eq!(sim.tick, tick + 30, "the steps count on");
        assert_eq!(sim.view().clock, clock, "the game clock stands still");
        sim.step(&[script(2, Edit::ScriptPause(false))]);
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert_ne!(position(&sim, id), at);
        assert_eq!(sim.view().clock, clock + 31);
        assert_eq!(sim.view().tick, sim.view().clock + 31, "the steps lead by the paused ones");
    }

    #[test]
    fn a_timed_rule_keeps_its_time_left_through_a_pause() {
        // A yellow unit may fire at will for fifteen seconds after an enemy hit (LUA-32). Stamped,
        // then paused for longer than the window: the time left is the same after the pause.
        let mut sim = game(&[(1, 1), (2, 2)]);
        let s = put(&mut sim, "st_seer", 1, Vec3::ZERO);
        sim.step(&[script(1, Edit::Alert(s, AlertState::Yellow))]);
        let window = 15 * u64::from(TICK_HZ);
        let left = 10;
        sim.alerts.stamp(s, sim.clock);
        for _ in 0..window - left {
            sim.step(&[]);
        }
        sim.step(&[script(2, Edit::ScriptPause(true))]);
        for _ in 0..2 * window {
            sim.step(&[]);
        }
        sim.step(&[script(3, Edit::ScriptPause(false))]);
        assert!(sim.opportunity_fire_allowed(s), "the window did not run out in the pause");
        // The view gives the stamp on its own tick: the same age as on the clock.
        let view = sim.view();
        let stamp = view.attrs.enemy_hit.iter().find(|(id, _)| *id == s).unwrap().1;
        assert_eq!(view.tick - stamp, sim.alerts.since_hit(s, sim.clock).unwrap());
        for _ in 0..left {
            sim.step(&[]);
        }
        assert!(!sim.opportunity_fire_allowed(s), "and runs out after it");
    }

    #[test]
    fn the_pause_is_saved_with_its_clock_and_a_format_73_snapshot_loads_unpaused() {
        let (mut sim, _) = moving();
        let digest = sim.view().digest;
        sim.step(&[script(1, Edit::ScriptPause(true))]);
        for _ in 0..5 {
            sim.step(&[]);
        }
        assert_ne!(sim.view().digest, digest);
        let bytes = sim.snapshot();
        let restored = Sim::from_snapshot(&bytes, None).unwrap();
        assert!(restored.script_paused());
        assert_eq!((restored.tick, restored.clock), (sim.tick, sim.clock));
        assert_eq!(restored.view().digest, sim.view().digest);
        // Format 73 ends before the appended record (a flag, a count and no held orders: a byte each here).
        let mut old = bytes[..bytes.len() - 3].to_vec();
        old[4..6].copy_from_slice(&73u16.to_le_bytes());
        let old = Sim::from_snapshot(&old, None).unwrap();
        assert!(!old.script_paused());
        assert_eq!(old.clock, old.tick);
    }
}
