//! What the skirmish AI is tuned by: AIP values when a file is given,
//! defaults otherwise (CON-14, `docs/data/aip.md`).
//!
//! The installed AIPs carry far more than a controller this size can honour
//! (evaluation priorities, danger modifiers, scheduler periods). Only the
//! values that map onto its four jobs are read:
//!
//! | AIP key | Used as |
//! |---|---|
//! | `min_resource_force` | miners to keep, where the build list does not say (Armada I missions, Native, and any plan without a list) |
//! | `min_defense_force` | warships held back at home |
//! | `min_attack_force` | size of the first wave |
//! | `max_attack_force` | ceiling of the wave size (waves are drawn between the minimum and it) |
//! | `MAX_EXEC_ATTACK`, `MAX_EXEC_ATTACK_BASE`, `MAX_EXEC_DEFEND` | Armada I goal counts per class |
//! | `recompute_strategy_period` | interval between Armada I strategic evaluations |
//! | `patrol_one_in_n` | Armada II family: one craft with the `scout` flag in this many is sent scouting |
//! | `the_build_list` | standing build requests, in order |
//! | `resource_dilithium_tendency`, `resource_latinum_tendency`, `resource_metal_tendency` | Armada II family: the lowest part of the resource priority its freighters mine by |
//!
//! Every plan key the Armada II family engines read is also held, typed, in [`Params::plan`]
//! ([`super::plan`]): the base plan with each loaded file laid over it, as the engines do. The
//! scout odds and the resource tendencies are taken from it. The miners, home defence and wave
//! sizes above are STA64's own uses of four plan keys, which the engines' planner reads otherwise;
//! until the strategic planner replaces those jobs they keep reading only the loaded files, with
//! STA64's defaults for what the files leave out (interim).
//!
//! A key that is missing or out of range falls back to the default, so a
//! half-written AIP still plays.

use sta_content::{Aip, BuildItem};
use sta_core::Fixed;

use super::a1_goals::ArmyGoals;
use super::plan::Plan;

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
/// One `scout` craft in this many scouts when the plans set no usable `patrol_one_in_n` (none,
/// or below one: the engines divide by it). STA64's value.
pub const DEFAULT_SCOUT_ONE_IN: u32 = 2;
/// Most miners any AIP can ask for, by `min_resource_force` or by the rows of its build list. STA64's own.
pub const MINERS_MAX: usize = 12;

/// Tuning for one controller.
#[derive(Debug, Clone, PartialEq)]
pub struct Params {
    /// Miners to keep where the plan's build list does not ask for them.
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
    /// The team's plan: the base plan with every loaded file laid over it.
    pub plan: Plan,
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
            plan: Plan::default(),
        }
    }
}

impl Params {
    /// Defaults overridden by whatever `aip` sets sensibly, with no base plan.
    pub fn from_aip(aip: &Aip) -> Params {
        Self::from_aip_over(Plan::default(), aip)
    }

    /// Defaults with `plan` (a team's plan before `aip` loads), then `aip` loaded.
    pub fn from_aip_over(plan: Plan, aip: &Aip) -> Params {
        let mut p = Params::with_plan(plan);
        p.overlay(aip);
        // An AIP's `max_attack_force 1` beside a larger minimum is a typo
        // the game tolerates; so do we.
        p.max_attack = p.max_attack.max(p.min_attack);
        p
    }

    /// Defaults with `plan` in force (a team that has loaded no file of its own yet).
    pub fn with_plan(plan: Plan) -> Params {
        let mut p = Params { plan, ..Params::default() };
        p.follow_plan();
        p
    }

    /// Take the values STA64 already uses as the engines do from the plan: the scout odds (kept
    /// when the plan's are below one) and the resource tendencies.
    fn follow_plan(&mut self) {
        let v = self.plan.values();
        if let Ok(one_in) = u32::try_from(v.patrol_one_in_n) && one_in >= 1 {
            self.scout_one_in = one_in;
        }
        self.resource_tendencies = [v.resource_dilithium_tendency, v.resource_latinum_tendency, v.resource_metal_tendency];
    }

    /// Load `aip` over these values, as the original's AIP switch does (AI-06;
    /// read from the executable, static): a key the file sets (and that is in
    /// range) replaces the value, a key it leaves out keeps the value, and the
    /// build list is replaced only when the file has `the_build_list`.
    pub fn overlay(&mut self, aip: &Aip) {
        let count = |key: &str, lo: i64, hi: i64| aip.int(key).filter(|v| (lo..=hi).contains(v)).map(|v| v as usize);
        if let Some(v) = count("min_resource_force", 1, MINERS_MAX as i64) {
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
        self.plan.load(aip);
        self.follow_plan();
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
    fn scout_odds_and_tendencies_come_from_the_base_plan_under_the_file() {
        let (base, _) = Aip::parse("base.aip", "int patrol_one_in_n = 5;\ndouble resource_metal_tendency = 0.5;\n\
                                                int min_attack_force = 1;\nint max_attack_force = 1;\n");
        let (race, _) = Aip::parse("race.aip", "double resource_latinum_tendency = 2.0;\n");
        let p = Params::from_aip_over(Plan::new(Some(&base)), &race);
        assert_eq!(p.scout_one_in, 5, "the file leaves the key out: the base plan's value");
        assert_eq!(p.resource_tendencies, [Fixed::ZERO, Fixed::from_int(2), Fixed::from_f64(0.5)]);
        // The wave sizes stay STA64's own until the planner replaces them.
        assert_eq!((p.min_attack, p.max_attack), (DEFAULT_MIN_ATTACK, DEFAULT_MAX_ATTACK));
        assert_eq!(p.plan.values().min_attack_force, 1, "the plan model holds the base value");
        // A later file that sets the odds wins; one that does not keeps them.
        let mut p = p;
        p.overlay(&Aip::parse("next.aip", "int patrol_one_in_n = 3;\n").0);
        p.overlay(&Aip::parse("last.aip", "int defend_priority = 3;\n").0);
        assert_eq!(p.scout_one_in, 3);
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
