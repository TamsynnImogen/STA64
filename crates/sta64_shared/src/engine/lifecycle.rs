//! A suspended client drops pending inputs, including on the first frame
//! back. This gate is independent of a player's pause or a network hold.

use bevy::prelude::*;

/// Whether the client runs, is suspended, or draws its first frame back. Written by `platform`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifecycle {
    Running,
    Suspended,
    Resuming,
}

impl Lifecycle {
    /// A platform can report running without a preceding resume event.
    /// Repeated running events must preserve an outstanding skipped frame.
    pub fn running(&mut self) {
        if *self == Self::Suspended {
            *self = Self::Resuming;
        }
    }

    pub fn finish_frame(&mut self) {
        if *self == Self::Resuming {
            *self = Self::Running;
        }
    }
}

/// Whether the client runs. Absent on desktop, so ordinary desktop scheduling is unchanged. Written by `platform`.
#[derive(Resource)]
pub struct LifecycleGate(pub Lifecycle);

impl LifecycleGate {
    pub fn is_foreground(&self) -> bool {
        self.0 == Lifecycle::Running
    }
}

/// Run condition: the client is not suspended.
pub fn foreground(gate: Option<Res<LifecycleGate>>) -> bool {
    gate.is_none_or(|gate| gate.is_foreground())
}

#[cfg(test)]
mod tests {
    use super::Lifecycle::*;

    #[test]
    fn direct_and_announced_resumes_both_discard_exactly_one_frame() {
        for mut state in [Suspended, Resuming] {
            state.running();
            state.running();
            assert_eq!(state, Resuming);
            state.finish_frame();
            state.running();
            assert_eq!(state, Running);
        }
        let mut state = Suspended;
        state.finish_frame();
        assert_eq!(state, Suspended);
    }
}
