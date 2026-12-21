//! A suspended client drops pending inputs, including on the first frame
//! back. This gate is independent of a player's pause or a network hold.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lifecycle {
    Running,
    #[cfg(any(target_os = "android", test))]
    Suspended,
    #[cfg(any(target_os = "android", test))]
    Resuming,
}

#[cfg(any(target_os = "android", test))]
impl Lifecycle {
    /// A platform can report running without a preceding resume event.
    /// Repeated running events must preserve an outstanding skipped frame.
    pub(crate) fn running(&mut self) {
        if *self == Self::Suspended {
            *self = Self::Resuming;
        }
    }

    pub(crate) fn finish_frame(&mut self) {
        if *self == Self::Resuming {
            *self = Self::Running;
        }
    }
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
