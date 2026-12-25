//! Translate authored speed rules and player settings into a clock multiplier.
//! The caller owns the frame delta and decides when to advance simulation ticks.

/// The player's game-speed choice for a local Instant Action match. It is no clock state of its
/// own: at the start of the match it becomes a write of the session's game-speed setting
/// ([`MatchSpeed::setting`]), the same setting a mission script writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MatchSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl MatchSpeed {
    pub fn next(self) -> Self {
        match self {
            Self::Slow => Self::Normal,
            Self::Normal => Self::Fast,
            Self::Fast => Self::Slow,
        }
    }

    pub fn label(self) -> &'static str {
        // Stock sprite fonts need the ASCII multiplier suffix.
        match self {
            Self::Slow => "0.5x",
            Self::Normal => "1x",
            Self::Fast => "2x",
        }
    }

    /// The session setting this choice writes, `None` for the profile's default setting (no
    /// write). STA64's 1x stands for the default setting; "0.5x" writes half the default, rounded
    /// up and at least one, so it is only near half where the default is odd, and "2x" writes
    /// twice it. Interim, an STA64 rule: the shell's own setting steps are not offered
    /// (docs/todo/mission-gamespeed-shared.md).
    pub fn setting(self, speed: sta_content::GameSpeed) -> Option<u16> {
        let default = speed.default_setting.clamp(1, i64::from(u16::MAX)) as u32;
        let setting = match self {
            Self::Slow => default.div_ceil(2),
            Self::Normal => return None,
            Self::Fast => default * 2,
        };
        Some(u16::try_from(setting).unwrap_or(u16::MAX).max(1))
    }
}

/// The pace the session's game-speed setting (lockstep state the sim keeps, written by a mission
/// script's `Game.gameSpeed` and by the player's speed choice alike, the last writer winning) sets,
/// relative to the session's default setting. The engines run the simulation at the setting
/// times `GAMESPEED_SCALING` of real time (read from the executable, static); STA64's 1x stands
/// for the profile's default setting, so the setting scales the clock by its ratio to that
/// default. 1 until someone writes one.
pub fn game_speed_factor(setting: Option<u16>, speed: sta_content::GameSpeed) -> f64 {
    match setting {
        Some(n) if speed.default_setting > 0 => f64::from(n) / speed.default_setting as f64,
        _ => 1.0,
    }
}

/// The pace a session starts at, relative to real time: the profile's default setting times
/// `GAMESPEED_SCALING` (`cfgDEFAULT_GAMESPEED`, read from the executable, static), worked out in
/// single precision as the engine does, so the compiled values give real time exactly. STA64's 1x
/// and the session's setting ([`game_speed_factor`]) are relative to this pace.
pub fn session_pace(speed: sta_content::GameSpeed) -> f64 {
    let pace = speed.default_setting as f32 * speed.scaling.to_f32();
    if pace.is_finite() && pace > 0.0 { f64::from(pace) } else { 1.0 }
}

/// The wall-clock pace of the sim, relative to real time, that the clock is set to each frame
/// (`AnimClock::set_game_speed`): the session's setting relative to the default
/// ([`game_speed_factor`]) times the session's own pace ([`session_pace`]). While a cineractive
/// runs it is real time exactly, whatever the setting and the pace: the engines' speed modifier is
/// 1.0 in their cineractive mode (Roots: the cineractive's constructor sets the view mode the
/// modifier tests; Armada I the same; read from the executable, static).
pub fn wall_pace(setting: Option<u16>, speed: sta_content::GameSpeed, cineractive: bool) -> f64 {
    if cineractive { 1.0 } else { game_speed_factor(setting, speed) * session_pace(speed) }
}
