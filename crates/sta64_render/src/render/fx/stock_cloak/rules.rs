//! How a cloaking craft looks in each game. The cloak look asks this rule and never the game.
//!
//! **S** means read from the game's executable, static; **ours** STA64's own choice, not chosen from an original.

use sta_content::Profile;
use sta_sim::view::CloakPhase;

use super::{CLOAKED_ALPHA, ROOTS_CLOAKED_ALPHA, ShimmerRule};

/// How far a craft has faded while its cloak goes on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CloakFade {
    /// Every changing craft shows one shared value that runs up and down.
    SharedPulse,
    /// Each craft goes by its own progress.
    OwnProgress,
}

/// A game's cloak look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CloakLook {
    pub ripple: ShimmerRule,
    /// The opacity a fully cloaked craft keeps.
    pub cloaked_alpha: f32,
    pub fade: CloakFade,
}

impl CloakLook {
    pub(crate) fn of(profile: Profile) -> Self {
        let engine = Self { ripple: ShimmerRule::Engine, cloaked_alpha: CLOAKED_ALPHA, fade: CloakFade::OwnProgress };
        match profile {
            Profile::Native => engine, // ours
            Profile::Sta1Classic => Self { ripple: ShimmerRule::None, cloaked_alpha: CLOAKED_ALPHA, fade: CloakFade::SharedPulse }, // S
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => engine, // S
            Profile::Fo4 => Self { ripple: ShimmerRule::Roots, cloaked_alpha: ROOTS_CLOAKED_ALPHA, ..engine }, // S
        }
    }

    /// The hull opacity of a craft in cloak `phase`, `progress` (0 to 1) of the way through it; `pulse` is the shared
    /// value.
    pub(crate) fn alpha(self, phase: CloakPhase, progress: f32, pulse: f32) -> f32 {
        let cloaked = self.cloaked_alpha;
        match (phase, self.fade) {
            (CloakPhase::Cloaked, _) => cloaked,
            (_, CloakFade::SharedPulse) => pulse,
            (CloakPhase::Engaging, CloakFade::OwnProgress) => 1.0 + (cloaked - 1.0) * progress,
            (CloakPhase::Disengaging, CloakFade::OwnProgress) => cloaked + (1.0 - cloaked) * progress,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(fade: CloakFade) -> CloakLook {
        CloakLook { ripple: ShimmerRule::None, cloaked_alpha: 0.5, fade }
    }

    #[test]
    fn a_shared_pulse_ignores_the_crafts_progress_until_it_is_cloaked() {
        let look = look(CloakFade::SharedPulse);
        for phase in [CloakPhase::Engaging, CloakPhase::Disengaging] {
            assert_eq!([look.alpha(phase, 0.0, 0.3), look.alpha(phase, 1.0, 0.3)], [0.3; 2]);
        }
        assert_eq!(look.alpha(CloakPhase::Cloaked, 0.0, 0.3), 0.5);
    }

    #[test]
    fn by_its_own_progress_a_craft_goes_from_one_opacity_to_the_other() {
        let look = look(CloakFade::OwnProgress);
        assert_eq!([0.0, 0.5, 1.0].map(|p| look.alpha(CloakPhase::Engaging, p, 0.3)), [1.0, 0.75, 0.5]);
        assert_eq!([0.0, 0.5, 1.0].map(|p| look.alpha(CloakPhase::Disengaging, p, 0.3)), [0.5, 0.75, 1.0]);
        assert_eq!(look.alpha(CloakPhase::Cloaked, 0.0, 0.3), 0.5);
    }
}
