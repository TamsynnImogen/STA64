//! For the tests of each state that ties a unit to others: a script or the map inspector changes the unit's
//! side while the state runs, and the match saved on that tick and on the ones after it must load and play on
//! the same.

use sta_core::{EntityId, PlayerId};

use crate::command::{Command, CommandKind, Edit};
use crate::event::SimEvent;
use crate::world::NEUTRAL;
use crate::source::{Inspection, ObjectProperties, PlacementEdit};
use crate::{Sim, WorldSource};

/// A state to hand units over in.
pub(crate) struct Scene<'a> {
    pub(crate) what: &'a str,
    pub(crate) units: &'a [EntityId],
    /// Whether the state runs.
    pub(crate) state: &'a dyn Fn(&Sim) -> bool,
    /// How many ticks to wait for the state, and then to stay in it.
    pub(crate) ticks: [u32; 2],
    /// How many ticks each match with a unit handed over plays on.
    pub(crate) after: u32,
}

fn reload(sim: &Sim, what: &str) -> Sim {
    let bytes = sim.snapshot();
    let back = Sim::from_snapshot(&bytes, sim.content().cloned()).unwrap_or_else(|e| panic!("{what}: refused on loading: {e}"));
    assert_eq!(back.digest(), sim.digest(), "{what}: loaded");
    back
}

impl Scene<'_> {
    /// On each tick of the state, and for each unit, a copy of `sim` gives the unit to every other
    /// seat and to the neutral owner, by script and by the inspector.
    pub(crate) fn hand_over(&self, mut sim: Sim) {
        let [wait, stay] = self.ticks;
        for _ in 0..wait {
            if (self.state)(&sim) {
                break;
            }
            sim.step(&[]);
        }
        assert!((self.state)(&sim), "{}: does not begin", self.what);
        let sides: Vec<PlayerId> = sim.players.iter().map(|&(p, _)| p).chain([NEUTRAL]).collect();
        let mut taken = vec![false; self.units.len()];
        for _ in 0..stay {
            if !(self.state)(&sim) {
                break;
            }
            for (&id, taken) in self.units.iter().zip(&mut taken) {
                let Some(owner) = sim.unit(id).map(|u| u.owner) else { continue };
                for &to in sides.iter().filter(|&&to| to != owner) {
                    *taken |= self.hand(sim.clone(), id, to);
                    self.inspect(sim.clone(), id, to);
                }
            }
            sim.step(&[]);
        }
        assert!(taken.iter().all(|&t| t), "{}: a unit never changed hands", self.what);
    }

    fn hand(&self, mut live: Sim, id: EntityId, to: PlayerId) -> bool {
        let what = format!("{}, unit {} to {to:?} on tick {}", self.what, id.0, live.clock);
        let edit = [Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Team(id, to)) }];
        let mut loaded = reload(&live, &what);
        let mut accepted = false;
        for tick in 0..self.after {
            let commands: &[Command] = if tick == 0 { &edit } else { &[] };
            let (want, got) = (live.step(commands), loaded.step(commands));
            if tick == 0 {
                accepted = !want.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. }));
            }
            assert_eq!(got.view.digest, want.view.digest, "{what}, {tick} ticks later");
            assert_eq!(got.events, want.events, "{what}, {tick} ticks later");
            loaded = reload(&loaded, &format!("{what}, {tick} ticks later"));
        }
        accepted
    }

    /// The inspector edits between two ticks, and refuses a docked unit or a building site.
    fn inspect(&self, mut live: Sim, id: EntityId, to: PlayerId) {
        let what = format!("{}, unit {} to {to:?} by the inspector on tick {}", self.what, id.0, live.clock);
        let unit = live.unit(id).expect("handed over by script before");
        let (at, heading) = (unit.pos, unit.heading);
        let edit = Inspection { id, owner: to, at, heading, label: None, name: None, properties: ObjectProperties::default() };
        if live.edit_placement(PlacementEdit::Inspect(Box::new(edit))).is_none() {
            return;
        }
        let mut loaded = reload(&live, &what);
        for tick in 0..self.after {
            let (want, got) = (live.step(&[]), loaded.step(&[]));
            assert_eq!(got.view.digest, want.view.digest, "{what}, {tick} ticks later");
            assert_eq!(got.events, want.events, "{what}, {tick} ticks later");
            loaded = reload(&loaded, &format!("{what}, {tick} ticks later"));
        }
    }
}
