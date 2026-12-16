//! What the skirmish AI is tuned by: AIP values when a file is given,
//! defaults otherwise (CON-14, `docs/data/aip.md`).
//!
//! The installed AIPs carry far more than a controller this size can honour
//! (evaluation priorities, danger modifiers, scheduler periods). Only the
//! values that map onto its four jobs are read:
//!
//! | AIP key | Used as |
//! |---|---|
//! | `min_resource_force` | miners to keep |
//! | `min_defense_force` | warships held back at home |
//! | `min_attack_force` | size of the first wave |
//! | `max_attack_force` | ceiling of the wave size (waves are drawn between the minimum and it) |
//! | `MAX_EXEC_ATTACK`, `MAX_EXEC_ATTACK_BASE`, `MAX_EXEC_DEFEND` | Armada I goal counts per class |
//! | `recompute_strategy_period` | interval between Armada I strategic evaluations |
//! | `patrol_one_in_n` | Armada II family: one craft with the `scout` flag in this many is sent scouting |
//! | `the_build_list` | standing build requests, in order |
//! | `resource_dilithium_tendency`, `resource_latinum_tendency`, `resource_metal_tendency` | Armada II family: the lowest part of the resource priority its freighters mine by |
//!
//! A key that is missing or out of range falls back to the default, so a
//! half-written AIP still plays.

use sta_content::{Aip, BuildItem};
use sta_core::Fixed;

use super::a1_goals::ArmyGoals;

/// Miners kept without an AIP.
pub const DEFAULT_MINERS: usize = 3;
/// Warships held at home without an AIP.
pub const DEFAULT_DEFENCE: usize = 2;
/// Size of the first wave without an AIP.
pub const DEFAULT_MIN_ATTACK: usize = 4;
/// Largest wave without an AIP.
pub const DEFAULT_MAX_ATTACK: usize = 12;
/// Warships at which the AI stops building them.
pub const ARMY_CAP: usize = 60;
/// One `scout` craft in this many scouts without an AIP: the Armada II family engine's
/// value for a team with no plan loaded (read from the executable, static).
pub const DEFAULT_SCOUT_ONE_IN: u32 = 2;
/// Most miners any AIP can ask for.
const MINERS_MAX: i64 = 12;

/// The AIP keys of the resource tendencies, dilithium, latinum and metal.
const RESOURCE_TENDENCIES: [&str; 3] = ["resource_dilithium_tendency", "resource_latinum_tendency", "resource_metal_tendency"];

/// Tuning for one controller.
#[derive(Debug, Clone, PartialEq)]
pub struct Params {
    pub miners: usize,
    pub defence: usize,
    pub min_attack: usize,
    pub max_attack: usize,
    pub strategy_period: Option<u64>,
    pub escorts: SupportGoals,
    pub exploration: SupportGoals,
    pub army_goals: ArmyGoals,
    /// `patrol_one_in_n`: the odds, one in this many, that a craft with the `scout` flag is
    /// one of the Armada II family's idle scouts.
    pub scout_one_in: u32,
    /// Standing build requests (`the_build_list`), in order; empty without an AIP.
    pub build_list: Vec<BuildItem>,
    /// `resource_dilithium_tendency`, `resource_latinum_tendency`, `resource_metal_tendency`:
    /// the lowest part of the team's resource priority (`sta_sim::command::ResourcePlan`).
    pub resource_tendencies: [Fixed; 3],
}

impl Default for Params {
    fn default() -> Params {
        Params {
            miners: DEFAULT_MINERS,
            defence: DEFAULT_DEFENCE,
            min_attack: DEFAULT_MIN_ATTACK,
            max_attack: DEFAULT_MAX_ATTACK,
            strategy_period: None,
            escorts: SupportGoals::default(),
            exploration: SupportGoals::default(),
            army_goals: ArmyGoals::default(),
            scout_one_in: DEFAULT_SCOUT_ONE_IN,
            build_list: Vec::new(),
            resource_tendencies: [Fixed::ZERO; 3],
        }
    }
}

impl Params {
    /// Defaults overridden by whatever `aip` sets sensibly.
    pub fn from_aip(aip: &Aip) -> Params {
        let mut p = Params::default();
        p.overlay(aip);
        // An AIP's `max_attack_force 1` beside a larger minimum is a typo
        // the game tolerates; so do we.
        p.max_attack = p.max_attack.max(p.min_attack);
        p
    }

    /// Load `aip` over these values, as the original's AIP switch does (AI-06;
    /// read from the executable, static): a key the file sets (and that is in
    /// range) replaces the value, a key it leaves out keeps the value, and the
    /// build list is replaced only when the file has `the_build_list`.
    pub fn overlay(&mut self, aip: &Aip) {
        let count = |key: &str, lo: i64, hi: i64| aip.int(key).filter(|v| (lo..=hi).contains(v)).map(|v| v as usize);
        if let Some(v) = count("min_resource_force", 1, MINERS_MAX) {
            self.miners = v;
        }
        if let Some(v) = count("min_defense_force", 0, 64) {
            self.defence = v;
        }
        if let Some(v) = count("min_attack_force", 1, 64) {
            self.min_attack = v;
        }
        if let Some(v) = count("max_attack_force", 1, 64) {
            self.max_attack = v;
        }
        if let Some(v) = count("recompute_strategy_period", 1, 1_000_000) {
            self.strategy_period = Some(v as u64);
        }
        self.escorts.overlay(aip, ["escort_priority", "MAX_EXEC_ESCORT", "min_escort_force", "max_escort_force"]);
        self.exploration.overlay(aip, ["exploration_priority", "MAX_EXEC_EXPLORE", "min_exploration_force", "max_exploration_force"]);
        self.army_goals.overlay(aip);
        // The engine divides by the value; zero or less is not a working AIP, so it keeps the
        // value before (STA64's own guard).
        if let Some(v) = count("patrol_one_in_n", 1, 1_000_000) {
            self.scout_one_in = v as u32;
        }
        for (slot, key) in RESOURCE_TENDENCIES.iter().enumerate() {
            if let Some(v) = aip.fixed(key) {
                self.resource_tendencies[slot] = v;
            }
        }
        if let Some(list) = aip.build_list("the_build_list") {
            self.build_list = list;
        }
    }
}

/// Armada I AIP priority and limits for one kind of support goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportGoals {
    pub priority: i64,
    pub limit: usize,
    pub min: usize,
    pub max: usize,
}

impl Default for SupportGoals {
    fn default() -> Self {
        Self { priority: 0, limit: 1000, min: 1, max: 1 }
    }
}

impl SupportGoals {
    fn overlay(&mut self, aip: &Aip, [priority, limit, min, max]: [&str; 4]) {
        if let Some(value) = aip.int(priority) {
            self.priority = value;
        }
        for (key, slot, bound) in [(limit, &mut self.limit, 100_000), (min, &mut self.min, 64), (max, &mut self.max, 64)] {
            if let Some(value) = aip.int(key).filter(|v| (0..=bound).contains(v)) {
                *slot = value as usize;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_without_an_aip() {
        assert_eq!(Params::default().miners, DEFAULT_MINERS);
        assert!(Params::default().build_list.is_empty());
    }

    #[test]
    fn aip_values_override_and_bad_ones_do_not() {
        let text = "int min_resource_force = 5;\nint min_defense_force = 0;\nint min_attack_force = 6;\n\
                    int max_attack_force = 2;\nint junk = 1;\n";
        let (aip, _) = Aip::parse("t.aip", text);
        let p = Params::from_aip(&aip);
        assert_eq!(p.miners, 5);
        assert_eq!(p.defence, 0);
        assert_eq!(p.min_attack, 6);
        assert_eq!(p.max_attack, 6, "max is raised to the minimum");
        let (aip, _) = Aip::parse("t.aip", "int min_resource_force = 0;\nint min_attack_force = -3;\nint patrol_one_in_n = 0;\n");
        let p = Params::from_aip(&aip);
        assert_eq!((p.miners, p.min_attack, p.scout_one_in), (DEFAULT_MINERS, DEFAULT_MIN_ATTACK, DEFAULT_SCOUT_ONE_IN));
        let (aip, _) = Aip::parse("t.aip", "int patrol_one_in_n = 7;\n");
        assert_eq!(Params::from_aip(&aip).scout_one_in, 7);
    }

    #[test]
    fn overlay_keeps_what_the_file_leaves_out() {
        let (first, _) = Aip::parse("a.aip", "int min_resource_force = 5;\nint min_attack_force = 6;\n");
        let mut p = Params::from_aip(&first);
        let (second, _) = Aip::parse("b.aip", "int min_attack_force = 9;\n");
        p.overlay(&second);
        assert_eq!((p.miners, p.min_attack), (5, 9));
        // The stored maximum is the file's, not a clamp of an earlier minimum.
        let (a, _) = Aip::parse("a.aip", "int min_attack_force = 20;\n");
        let (b, _) = Aip::parse("b.aip", "int min_attack_force = 4;\n");
        let mut p = Params::default();
        p.overlay(&a);
        p.overlay(&b);
        assert_eq!((p.min_attack, p.max_attack), (4, DEFAULT_MAX_ATTACK));
    }
}
