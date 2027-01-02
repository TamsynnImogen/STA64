//! What moves a unit's model in each game: which event plays its tracks, and how.
//!
//! **S** means read from the game's executable, static; **ours** STA64's own choice, not chosen from an original. The
//! Fleet Operations games and Roots run Armada II's routines here (read from their executables, static).

use sta_content::{Profile, UnitDef};

/// A way of playing that an original game gives all tracks of a model together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Play {
    /// The first key of every track.
    Rest,
    /// Each track again and again over its own period.
    Loop,
    /// Each track once, holding its last key.
    Forward,
    /// Each track once backwards, holding its first key.
    Back,
}

/// Whether the tracks of a unit's model play together, by the cues below. STA64's own profile plays them one by one
/// (`anim.rs`).
pub(super) fn moves_whole_models(profile: Profile) -> bool {
    match profile {
        Profile::Native => false, // ours
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S
    }
}

/// What plays a model's tracks after its object was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cue {
    /// A weapon that animates its owner (`animateOwner`) fires.
    OwnWeaponFires,
    /// A construction ship starts a build; the last of its workers is back.
    RigStarts,
    RigDone,
    /// A yard with `buildAnimation` builds; it does not.
    YardBuilds,
    YardDone,
    /// A craft docks at a yard for repairs; it leaves.
    CraftDocks,
    CraftLeaves,
    /// A freighter docks at a station; it leaves.
    FreighterDocks,
    FreighterLeaves,
    /// The wormhole generator it carries opens its wormholes; they close.
    WormholesOpen,
    WormholesClose,
    /// The object appears in place of another (`replacementAnimate`, the Fleet Operations games).
    Replaces,
    /// The model is still being built.
    UnderConstruction,
    /// The model only shows where a building would go.
    Ghost,
}

/// How `cue` plays the model; `None` where the game has no such cue, and in STA64's own profile.
pub(super) fn play(profile: Profile, cue: Cue) -> Option<Play> {
    use Cue::*;
    match profile {
        Profile::Native => None, // ours
        Profile::Sta1Classic => match cue {
            OwnWeaponFires | Replaces => None, // S: no such key
            RigStarts | CraftDocks | YardDone => Some(Play::Forward), // S
            RigDone | CraftLeaves | YardBuilds => Some(Play::Back), // S
            FreighterDocks => Some(Play::Loop), // S
            FreighterLeaves => Some(Play::Forward), // S
            WormholesOpen => Some(Play::Loop), // S
            WormholesClose => Some(Play::Forward), // S
            UnderConstruction => Some(Play::Forward), // S
            Ghost => Some(Play::Rest), // S
        },
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => match cue {
            OwnWeaponFires | RigStarts | CraftDocks | YardDone => Some(Play::Forward), // S
            RigDone | CraftLeaves | YardBuilds => Some(Play::Back), // S
            FreighterDocks => Some(Play::Loop), // S
            FreighterLeaves => Some(Play::Rest), // S
            WormholesOpen => Some(Play::Loop), // S
            WormholesClose => Some(Play::Forward), // S
            Replaces => Some(Play::Forward), // S, from the hooks; Armada II has no such key and never asks
            UnderConstruction => Some(Play::Forward), // S
            Ghost => Some(Play::Rest), // S
        },
    }
}

/// How the model of an effect moves (a mining beam, a repair effect, a sky), which is no object of a class: as every
/// model is made, looping on the match's clock. `None` in STA64's own profile.
pub(super) fn of_effects(profile: Profile) -> Option<Play> {
    match profile {
        Profile::Native => None, // ours
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Some(Play::Loop), // S
    }
}

/// When the play an object is made with began.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Since {
    /// With the match, so an object made later than one period into it stands at the end of a single play.
    MatchStart,
    Creation,
}

/// How an object of `class` moves from its creation on, by its `animation` key: 0, 3 or none rests, 1 plays once and
/// holds, 2 loops, and any other value leaves the model as it was made, which is looping. `None` in STA64's own
/// profile.
pub(super) fn at_creation(profile: Profile, class: &str, key: Option<i64>) -> Option<(Play, Since)> {
    let by_key = match key {
        None | Some(0 | 3) => Play::Rest,
        Some(1) => Play::Forward,
        Some(_) => Play::Loop,
    };
    // The rocks of an asteroid field never ask the key (S, Armada II; taken for Armada I as well, not read there).
    let by_key = if class.eq_ignore_ascii_case("asteroidfield") { Play::Loop } else { by_key };
    match profile {
        Profile::Native => None, // ours
        // S. A sensor station is set to play once after the key was read, so one that does not rest never loops.
        Profile::Sta1Classic if class.eq_ignore_ascii_case("sensor") && by_key == Play::Loop => Some((Play::Forward, Since::Creation)),
        Profile::Sta1Classic => Some((by_key, Since::Creation)), // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Some((by_key, Since::MatchStart)), // S
    }
}

/// When a yard with `buildAnimation` is told which way to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum YardAsks {
    /// When a build starts and when one ends, so it stays as it was made until its first build.
    AtEachBuild,
    /// Whenever it is not already playing that way, so an idle yard stands open, and a dock or a shot moves it only for
    /// a moment. While a craft it built leaves through its build output it is left as it is.
    Always,
}

pub(super) fn yard_asks(profile: Profile) -> Option<YardAsks> {
    match profile {
        Profile::Native => None, // ours
        Profile::Sta1Classic => Some(YardAsks::AtEachBuild), // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Some(YardAsks::Always), // S
    }
}

/// Whose docking moves a unit's model. A starbase of the Armada II family takes both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Docks {
    /// A freighter or trader that loads or unloads.
    pub freighter: bool,
    /// A craft in for repairs.
    pub craft: bool,
}

/// Whose docking moves a unit of this definition.
pub(super) fn docks(profile: Profile, def: &UnitDef) -> Docks {
    match profile {
        Profile::Native => Docks::default(), // ours
        // S: every yard, without a key. A starbase's freighters move nothing: only a mining station's berth does.
        Profile::Sta1Classic => {
            Docks { freighter: def.receives_freight_in(profile), craft: matches!(def.class.0.as_str(), "shipyard" | "starbase") }
        }
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            Docks { freighter: def.receives_freight_in(profile), craft: def.animates_repair(profile) } // S
        }
    }
}

/// Whether the end of an officer upgrade leaves the model of a yard with `buildAnimation` as its start moved it, shut;
/// a cancelled one opens it as any build does.
pub(super) fn upgrade_leaves_yard_shut(profile: Profile) -> bool {
    match profile {
        Profile::Sta1Classic => true, // S
        // No such upgrade.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native => false,
    }
}

/// Whether a construction ship sends its workers out only as it starts a build, so that a site that was being built when a
/// save was loaded has none.
pub(crate) fn workers_leave_only_at_the_start(profile: Profile) -> bool {
    match profile {
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S
        Profile::Native => false, // Ours.
    }
}
