//! The Armada II family computer player's plan: every plan-file key the engines read, typed, and
//! the strategic map settings (the first part of the strategic planner; the map, goals and fleets
//! that read them come later). All rules here are read from the executable (stock Armada II),
//! static; the Fleet Operations hooks and Roots change none of them (no patch site in the plan
//! routines, static).
//!
//! How plans load:
//!
//! - A plan object starts from the engine's initial values (every key 0, the recompute period
//!   [`INITIAL_RECOMPUTE_PERIOD`], every goal limit [`NO_LIMIT`]), then the base plan file loads
//!   into it. Loading a file sets the keys it defines and leaves the rest; then the limits are
//!   tidied ([`PlanValues::tidy_limits`]).
//! - Every plan file the engine caches is such an object: base plan, then the file.
//! - Each team's own plan starts as base plan alone. Loading a plan into a team copies from the
//!   cached plan only the keys the file itself defines ([`Plan::load`]): plans are overlays, and a
//!   key no loaded file defines keeps the base plan's value, else the initial one.
//! - A goal limit is copied only when the file defines it and the cached value is not
//!   [`NO_LIMIT`].
//! - `planetThreatBonus` is copied when the *team's* plan defined it at its own load (the engines
//!   test the receiving plan's flag instead of the file's). A team's own load is the base plan, so
//!   the key takes effect only when the base plan sets it; no installed base plan does, so it has
//!   no effect in any game (kept bug-compatible on purpose).
//! - The build list is the economy's part ([`super::Params`]): replaced only by a file that has one.
//!
//! Keys the engines read into the plan but no routine of theirs uses (no reader found, static) are
//! typed and stored here and documented as ignored on purpose. Keys some installed files carry that
//! the engines never ask the parser for (the perimeter forces, two raw bonus caps, a proximity
//! modifier, a recycle switch, a scouting cap) are not in the model at all.
//!
//! Whole numbers are 32-bit as in the engines; fractions are [`Fixed`] (ADR 0015: no floats in
//! library code). The planner is host-side controller state, not lockstep state.

use sta_content::{Aip, StrategicMap};
use sta_core::Fixed;

/// The one goal-limit value that means "no limit" (an engine constant; read from the executable,
/// static). Only the evaluation limit honours it; the execution limit compares signed with no
/// special value, so there it means "never". Any other value at or below the count also stops the
/// goal kind, which is how the documented unlimited value of the definitions header behaves: a
/// goal kind given it is never evaluated (bug-compatible).
pub const NO_LIMIT: i32 = -99_999;

/// The recompute period of a plan object before any file loads (an engine constant; read from
/// the executable, static). The other keys start at 0.
pub const INITIAL_RECOMPUTE_PERIOD: i32 = 100;

/// The engines' goal kinds, in their order (the suffix of the `MAX_EVAL_` and `MAX_EXEC_` keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum GoalKind {
    AttackBase,
    Attack,
    Defend,
    Escort,
    Explore,
    Resource,
}

impl GoalKind {
    /// Every kind, in the engines' order.
    pub const ALL: [GoalKind; 6] =
        [GoalKind::AttackBase, GoalKind::Attack, GoalKind::Defend, GoalKind::Escort, GoalKind::Explore, GoalKind::Resource];

    /// The kind's slot in [`PlanValues::max_eval`] and [`PlanValues::max_exec`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// The key suffix: `MAX_EVAL_<suffix>`, `MAX_EXEC_<suffix>`.
    pub fn suffix(self) -> &'static str {
        match self {
            GoalKind::AttackBase => "ATTACK_BASE",
            GoalKind::Attack => "ATTACK",
            GoalKind::Defend => "DEFEND",
            GoalKind::Escort => "ESCORT",
            GoalKind::Explore => "EXPLORE",
            GoalKind::Resource => "RESOURCE",
        }
    }
}

/// A whole-number key as the engines hold it: 32 bits. A value beyond that saturates, and a
/// fraction written for a whole-number key counts as absent (STA64's rules; how the engines'
/// parser treats either was not read).
fn whole(aip: &Aip, key: &str) -> Option<i32> {
    aip.int(key).map(|v| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

/// Defines [`PlanValues`] (one typed field per key) and [`PlanLines`] (what one file defines).
macro_rules! plan_keys {
    (
        whole { $( $(#[$wm:meta])* $wf:ident = $wk:literal, )* }
        number { $( $(#[$nm:meta])* $nf:ident = $nk:literal, )* }
    ) => {
        /// Every plan key the engines read, typed: a plan object's values.
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct PlanValues {
            $( $(#[$wm])* #[doc = concat!("\n\n`", $wk, "` (whole number).")] pub $wf: i32, )*
            $( $(#[$nm])* #[doc = concat!("\n\n`", $nk, "` (number).")] pub $nf: Fixed, )*
            /// `MAX_EVAL_<kind>`: how many goals of the kind are kept after sorting, by
            /// [`GoalKind::index`]. See [`Plan::may_evaluate`].
            pub max_eval: [i32; 6],
            /// `MAX_EXEC_<kind>`: how many goals of the kind are carried out per period, by
            /// [`GoalKind::index`]. See [`Plan::may_execute`].
            pub max_exec: [i32; 6],
        }

        /// The keys one plan file defines (its includes resolved).
        #[derive(Debug, Clone, Default, PartialEq, Eq)]
        struct PlanLines {
            $( $wf: Option<i32>, )*
            $( $nf: Option<Fixed>, )*
            max_eval: [Option<i32>; 6],
            max_exec: [Option<i32>; 6],
        }

        impl PlanLines {
            fn read(aip: &Aip) -> PlanLines {
                PlanLines {
                    $( $wf: whole(aip, $wk), )*
                    $( $nf: aip.fixed($nk), )*
                    max_eval: GoalKind::ALL.map(|kind| whole(aip, &format!("MAX_EVAL_{}", kind.suffix()))),
                    max_exec: GoalKind::ALL.map(|kind| whole(aip, &format!("MAX_EXEC_{}", kind.suffix()))),
                }
            }
        }

        impl PlanValues {
            /// A plan object before any file loads.
            pub const INITIAL: PlanValues = PlanValues {
                $( $wf: 0, )*
                $( $nf: Fixed::ZERO, )*
                max_eval: [NO_LIMIT; 6],
                max_exec: [NO_LIMIT; 6],
            }.with_initial_period();

            /// Load a file into this object: every key it defines replaces the value.
            fn lay(&mut self, lines: &PlanLines) {
                $( if let Some(v) = lines.$wf { self.$wf = v; } )*
                $( if let Some(v) = lines.$nf { self.$nf = v; } )*
                for kind in 0..6 {
                    if let Some(v) = lines.max_eval[kind] { self.max_eval[kind] = v; }
                    if let Some(v) = lines.max_exec[kind] { self.max_exec[kind] = v; }
                }
            }

            /// Copy from `cached` what a team takes when a plan is loaded into it: the keys the
            /// file defines, except the threat bonus, which follows the team's own flag, and
            /// limits at [`NO_LIMIT`].
            fn switch_from(&mut self, cached: &PlanValues, lines: &PlanLines, team_has_planet_bonus: bool) {
                let planet_threat_bonus = self.planet_threat_bonus;
                $( if lines.$wf.is_some() { self.$wf = cached.$wf; } )*
                $( if lines.$nf.is_some() { self.$nf = cached.$nf; } )*
                self.planet_threat_bonus =
                    if team_has_planet_bonus { cached.planet_threat_bonus } else { planet_threat_bonus };
                for kind in 0..6 {
                    if lines.max_eval[kind].is_some() && cached.max_eval[kind] != NO_LIMIT {
                        self.max_eval[kind] = cached.max_eval[kind];
                    }
                    if lines.max_exec[kind].is_some() && cached.max_exec[kind] != NO_LIMIT {
                        self.max_exec[kind] = cached.max_exec[kind];
                    }
                }
            }
        }
    };
}

plan_keys! {
    whole {
        /// Threat a planet adds to its cell. Never reaches a team's plan unless the base plan
        /// sets it (see the module notes): no effect in any game (ignored on purpose, read from
        /// the executable, static).
        planet_threat_bonus = "planetThreatBonus",
        /// 0: the build list skips the tech-tree test (the content seam applies it).
        check_technology_available = "checkTechnologyAvailable",
        /// Weight of the enemy craft in a cell (attack, attack-base, defend, resource goals).
        attack_troops_priority = "attack_troops_priority",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        attack_region_priority = "attack_region_priority",
        /// Weight of the own stations in a cell (defend goals).
        defend_priority = "defend_priority",
        /// Weight of the enemy stations in a cell (attack-base goals).
        attack_enemy_base_priority = "attack_enemy_base_priority",
        /// Weight of the cell's summed `intrinsicValue` (attack and attack-base goals).
        intrinsic_value_bonus = "intrinsic_value_bonus",
        /// Priority of an explore goal.
        exploration_priority = "exploration_priority",
        /// Lowers an explore goal per failure recorded in its cell.
        exploration_failure_penalty = "explorationFailurePenalty",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        scripted_priority = "scripted_priority",
        /// Added to every goal in a cell next to the own empire.
        perimeter_priority = "perimeter_priority",
        /// Weight of the resources in a cell.
        resource_priority = "resource_priority",
        /// Priority of an escort goal.
        escort_priority = "escort_priority",
        /// Fewest agents an escort goal needs.
        min_escort_force = "min_escort_force",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        max_escort_force = "max_escort_force",
        /// Fewest agents a resource goal needs.
        min_resource_force = "min_resource_force",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        max_resource_force = "max_resource_force",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        max_defense_force = "max_defense_force",
        /// Fewest agents a defend goal needs.
        min_defense_force = "min_defense_force",
        /// Fewest agents an explore goal needs.
        min_exploration_force = "min_exploration_force",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        max_exploration_force = "max_exploration_force",
        /// Fewest agents an attack or attack-base goal needs.
        min_attack_force = "min_attack_force",
        /// Stored only: no reader of the plan's value in the Armada II family planner (ignored on
        /// purpose; there is no ceiling on an attack).
        max_attack_force = "max_attack_force",
        /// Stored only: the Armada II family maps spread by the strategic map settings'
        /// `relaxation_cycles` instead ([`MapConfig`]; ignored on purpose).
        relaxation_cycles = "relaxation_cycles",
        /// Planning period, in AI steps; also staggers the teams.
        recompute_strategy_period = "recompute_strategy_period",
        /// Every goal: times the cell's distance to the own empire.
        distance_from_home_priority_modifier = "distance_from_home_priority_modifier",
        /// Every goal: times the cell's distance to the enemy empire.
        distance_from_enemy_priority_modifier = "distance_from_enemy_priority_modifier",
        /// Times the cell's death differential (subtracted for defend goals).
        avoid_danger_priority_modifier = "avoid_danger_priority_modifier",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        human_target_raw_bonus = "human_target_raw_bonus",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        max_misc_bid_bonus = "max_misc_bid_bonus",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        persistence_modifier = "persistence_modifier",
        /// Outside missions: one scout-flagged craft in this many patrols.
        patrol_one_in_n = "patrol_one_in_n",
    }
    number {
        /// Needed strength: the cell's relaxed threat times this.
        max_matching_force_ratio = "max_matching_force_ratio",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        min_matching_force_ratio = "min_matching_force_ratio",
        /// Agent-to-goal match: plus the distance times this.
        distance_from_goal_match_modifier = "distance_from_goal_match_modifier",
        /// Stored only: the Armada II family maps spread by the strategic map settings'
        /// `relaxation_coefficient` instead ([`MapConfig`]; ignored on purpose).
        relaxation_coefficient = "relaxation_coefficient",
        /// The death differential's fall toward zero per map pass.
        danger_diminishment = "danger_diminishment",
        /// Times the cell's relaxed threat (attack and defend goals).
        threat_modifier = "threatModifier",
        /// Outside missions: a patrolling scout's chance per step to pick a new point.
        scout_randomly_ratio = "scoutRandomlyRatio",
        /// Outside missions: a new craft's chance to join the strike forces.
        fleet_ai_ratio = "fleetAIRatio",
        /// Resource priority: dilithium part.
        resource_dilithium_tendency = "resource_dilithium_tendency",
        /// Resource priority: latinum part.
        resource_latinum_tendency = "resource_latinum_tendency",
        /// Resource priority: metal part.
        resource_metal_tendency = "resource_metal_tendency",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        resource_biomatter_tendency = "resource_biomatter_tendency",
        /// Station siting: distance weight.
        resource_distance_multiplier = "resource_distance_multiplier",
        /// Station siting: health weight.
        resource_health_multiplier = "resource_health_multiplier",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        resource_lack_multiplier = "resource_lack_multiplier",
        /// Stored only: no reader in the Armada II family (ignored on purpose).
        resource_enemy_penalty = "resource_enemy_penalty",
    }
}

impl PlanValues {
    const fn with_initial_period(mut self) -> PlanValues {
        self.recompute_strategy_period = INITIAL_RECOMPUTE_PERIOD;
        self
    }

    /// What the engines do to a plan object after each file loads: per goal kind, when both
    /// limits are positive and the execution limit is above the evaluation limit, or both are
    /// negative and it is below, the evaluation limit takes its value.
    pub fn tidy_limits(&mut self) {
        for kind in 0..6 {
            let (eval, exec) = (self.max_eval[kind], self.max_exec[kind]);
            if (eval > 0 && exec > 0 && exec > eval) || (eval < 0 && exec < 0 && exec < eval) {
                self.max_eval[kind] = exec;
            }
        }
    }
}

/// One team's plan: its own values, and the base plan every file it loads is laid over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    values: PlanValues,
    /// The initial values with the base plan loaded and tidied: what every cached plan starts from.
    base: PlanValues,
    /// Whether the team's own load (the base plan) defined the threat bonus.
    base_has_planet_bonus: bool,
}

impl Default for Plan {
    fn default() -> Plan {
        Plan::new(None)
    }
}

impl Plan {
    /// A team's plan before any plan is loaded into it: the initial values with `base` (the
    /// content's base plan, if the mount has one) loaded over them.
    pub fn new(base: Option<&Aip>) -> Plan {
        let mut values = PlanValues::INITIAL;
        let mut base_has_planet_bonus = false;
        if let Some(base) = base {
            let lines = PlanLines::read(base);
            base_has_planet_bonus = lines.planet_threat_bonus.is_some();
            values.lay(&lines);
            values.tidy_limits();
        }
        Plan { base: values.clone(), values, base_has_planet_bonus }
    }

    /// This plan as it stood before any file was loaded into it.
    pub fn restarted(&self) -> Plan {
        Plan { values: self.base.clone(), ..self.clone() }
    }

    /// Load `file` into the team: build the cached plan (base, then the file, tidied) and copy
    /// the keys the file defines.
    pub fn load(&mut self, file: &Aip) {
        let lines = PlanLines::read(file);
        let mut cached = self.base.clone();
        cached.lay(&lines);
        cached.tidy_limits();
        self.values.switch_from(&cached, &lines, self.base_has_planet_bonus);
    }

    /// The values in force.
    pub fn values(&self) -> &PlanValues {
        &self.values
    }

    /// Whether one more goal of `kind` is kept when `kept` are already kept this pass:
    /// below the evaluation limit, or the limit is [`NO_LIMIT`].
    pub fn may_evaluate(&self, kind: GoalKind, kept: usize) -> bool {
        let limit = self.values.max_eval[kind.index()];
        limit == NO_LIMIT || i64::try_from(kept).unwrap_or(i64::MAX) < i64::from(limit)
    }

    /// Whether one more goal of `kind` may be carried out when `executed` were this period:
    /// below the execution limit (a signed comparison with no unlimited value).
    pub fn may_execute(&self, kind: GoalKind, executed: usize) -> bool {
        i64::try_from(executed).unwrap_or(i64::MAX) < i64::from(self.values.max_exec[kind.index()])
    }
}

/// The strategic map settings as the engines hold them, missing entries included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapConfig {
    /// Cell width of the threat, intrinsic value, enemy craft and resource layers.
    pub threat_resolution: i32,
    /// Cell width of the death differential.
    pub death_resolution: i32,
    /// Cell width of the station counts.
    pub empire_resolution: i32,
    /// Cell width of the explored layer.
    pub exploration_resolution: i32,
    /// Cell width of the goal grid.
    pub goal_resolution: i32,
    /// Share of a cell's threat its neighbours take per spread.
    pub relaxation_coefficient: Fixed,
    /// Spreads per map pass.
    pub relaxation_cycles: i32,
}

impl MapConfig {
    /// The settings from the content: an entry the file lacks takes the engines' missing-entry
    /// value, stored unchecked as they store it (read from the executable, static). What a map
    /// with such a cell width does is the map's concern.
    pub fn from_content(map: &StrategicMap) -> MapConfig {
        let int = |v: Option<i64>| {
            v.unwrap_or(sta_content::strategic_map::MISSING_INT).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
        };
        MapConfig {
            threat_resolution: int(map.threat_map_resolution),
            death_resolution: int(map.death_map_resolution),
            empire_resolution: int(map.empire_map_resolution),
            exploration_resolution: int(map.exploration_map_resolution),
            goal_resolution: int(map.goal_map_resolution),
            relaxation_coefficient: map.relaxation_coefficient.unwrap_or(sta_content::strategic_map::MISSING_NUMBER),
            relaxation_cycles: int(map.relaxation_cycles),
        }
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
