//! The Armada II family skirmish computer player's posture (the fifth part of the strategic
//! planner): which plan files a computer seat loads as a skirmish goes on, and the team-wide
//! all-out attack. Every rule here is read from the executable (stock Armada II), static, unless a
//! line says otherwise; the Fleet Operations hooks (3.x, 4) change none of it, and Roots changes the
//! times and the easy seat's files as noted where they apply. None of it runs in a mission (the
//! engines return at once when the game is a mission).
//!
//! # Setup
//!
//! A skirmish seat's plan is the base plan, then the exploration personality, then the race's
//! Instant Action build list ([`super::SkirmishConfig`]), each laid over the last as every plan
//! load is ([`super::plan`]).
//!
//! # Strength
//!
//! Every [`STRENGTH_STEPS`] AI steps (from the first), each seat's strength is summed anew: the
//! maximum hull of every craft and station it owns. The planner compares a seat's strength with
//! the mean over the computer seats whose strength is above zero (the human seats do not count).
//!
//! # Each AI step, for a seat whose strength is above zero
//!
//! 1. **All-out attack.** Past [`ALL_OUT_ANY`] of game time, or past [`ALL_OUT_WEAK`] with a
//!    strength at or below [`WEAK`] of the mean, or past [`ALL_OUT_BROKEN`] at or below [`BROKEN`]
//!    of it, and more than [`ALL_OUT_EVERY`] after the seat's last all-out attack: every armed own
//!    craft that is no station attacks one enemy unit drawn from those its team sees and the enemy
//!    stations it has seen at some time (one draw per craft, from the controller's stream), or,
//!    with none of either, goes for the main enemy base
//!    of its strategic map and leaves the planner for good. A craft that is derelict or whose engines
//!    or life support are off does not go; whatever its class (but for stations, freighters and
//!    construction ships) the seat blows it up on the spot. Roots: slightly later times, the
//!    hooks' build-yard and fighter classes stay out, and craft that cannot go are left alone.
//! 2. **Plan.** Until [`LATE`] (Roots: [`ROOTS_LATE`]):
//!    - an easy seat keeps the aggressive personality (Roots: the aggressive one for its first
//!      [`ROOTS_EASY_START`], then Roots' easy file);
//!    - a normal or hard seat at or above [`STRONG`] of the mean is aggressive; below it, above
//!      [`WEAK`], exploring; else defensive. Entering a stance loads the race's build list for it
//!      (a hard seat: its offensive list when aggressive, its defensive list when defensive, else
//!      the Instant Action list; other seats always the Instant Action list) and then the stance's
//!      personality (a hard seat its hard variant), and remembers the strength it entered with.
//!      A hard seat that stays exploring or defensive "acts tough": once its strength rises above
//!      [`TOUGH`] times what it entered with, it loads its offensive list and the hard aggressive
//!      personality; it stays so while its strength holds at or above what it entered with and
//!      within [`TOUGH`] of its peak, else it chooses its stance afresh on the next step.
//!
//!    After that, once: the race's endgame list and the very aggressive personality, except for an
//!    easy seat (Roots: an easy seat loads Roots' modified aggressive personality instead).
//!
//! Loading a plan the seat already had as its last load changes nothing, so the engines' load on
//! every step is one load here. The files are found by fixed lookup names ([`files`]); a mount
//! without one loads nothing for it, as the engines only log a missing file.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Tick};
use sta_sim::command::{Command, CommandKind, Order};
use sta_sim::view::{Relation, UnitFlags, UnitView, WorldView};
use sta_sim::world::EntityKind;

use super::rules::{Planner, Tuning, scuttles_the_unfit};
use super::strategic_map::AI_STEP_TICKS;
use super::{OrderKey, Params, Role, SkirmishController, role_of};

/// Seconds of game time as clock ticks.
const fn secs(s: u64) -> Tick {
    s * TICK_HZ as Tick
}

/// AI steps between two strength sums (an engine constant; read from the executable, static).
pub const STRENGTH_STEPS: u64 = 200;
/// Past this, every seat attacks all-out (an engine constant; read from the executable, static).
pub const ALL_OUT_ANY: Tick = secs(1800);
/// Roots: a little later (read from the Roots executable, static).
const ROOTS_ALL_OUT_ANY: Tick = secs(1808);
/// Past this, a weak seat attacks all-out (an engine constant; read from the executable, static).
pub const ALL_OUT_WEAK: Tick = secs(1200);
/// Past this, a broken seat attacks all-out (an engine constant; read from the executable, static).
pub const ALL_OUT_BROKEN: Tick = secs(600);
/// Two all-out attacks of a seat lie more than this apart (an engine constant; read from the
/// executable, static).
pub const ALL_OUT_EVERY: Tick = secs(420);
/// Roots: a little longer (read from the Roots executable, static).
const ROOTS_ALL_OUT_EVERY: Tick = secs(430);
/// Past this the stances end and the endgame plan loads (an engine constant; read from the
/// executable, static).
pub const LATE: Tick = secs(2400);
/// Roots: much sooner (read from the Roots executable, static).
pub const ROOTS_LATE: Tick = secs(1810);
/// Roots: how long an easy seat keeps the aggressive personality before its own file (read from
/// the Roots executable, static).
pub const ROOTS_EASY_START: Tick = secs(8);
/// Strength shares of the mean, in hundredths (engine constants; read from the executable,
/// static): aggressive at or above [`STRONG`], exploring above [`WEAK`], defensive below; weak and
/// broken seats attack all-out early.
pub const STRONG: i128 = 90;
pub const WEAK: i128 = 65;
pub const BROKEN: i128 = 20;
/// A hard seat acts tough once its strength rises above this many tenths of what it entered its
/// stance with, and stays tough within it of its peak (an engine constant; read from the
/// executable, static).
pub const TOUGH: i128 = 14;

/// The fixed lookup names the engines load plan files by (read from the executables, static).
pub(crate) mod files {
    pub const EXPLORATION: &str = "a2_exploration.aip";
    pub const HARD_EXPLORATION: &str = "a2_hard_exploration.aip";
    pub const DEFENSIVE: &str = "a2_defensive.aip";
    pub const HARD_DEFENSIVE: &str = "a2_hard_defensive.aip";
    pub const AGGRESSIVE: &str = "a2_aggressive.aip";
    pub const HARD_AGGRESSIVE: &str = "a2_hard_aggressive.aip";
    pub const VERY_AGGRESSIVE: &str = "a2_very_aggressive.aip";
    /// Roots only: the easy seat's personality after its start, and its endgame one.
    pub const ROOTS_EASY_AGGRESSIVE: &str = "a2_easy_aggre.aip";
    pub const ROOTS_MODIFIED_AGGRESSIVE: &str = "a2_modified_aggressive.aip";
    /// Race build lists: the race's name, then one of these.
    pub const INSTANT_ACTION_LIST: &str = "_instant_action_build_list.aip";
    pub const DEFENSIVE_LIST: &str = "_defensive_list.aip";
    pub const OFFENSIVE_LIST: &str = "_offensive_list.aip";
    pub const ENDGAME_LIST: &str = "_endgame_list.aip";
}

/// A computer seat's difficulty, as the engines' seat kinds give it. A mission's own computer
/// seats count as normal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Difficulty {
    Easy,
    #[default]
    Normal,
    Hard,
}

/// A seat's stance between plan loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stance {
    /// Easy seats before the endgame: the personality they last loaded early.
    Easy,
    Defensive,
    Exploring,
    Aggressive,
    /// The endgame plan is loaded.
    Endgame,
}

/// The seat's posture state (saved).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Posture {
    /// `None` before the first choice, and after a hard seat stops acting tough.
    pub stance: Option<Stance>,
    /// The strength the seat entered its stance with.
    baseline: Fixed,
    /// A hard seat acting tough, and the peak strength since.
    tough: Option<Fixed>,
    /// Each seat's strength at the last sum, ascending seat.
    strengths: Vec<(PlayerId, Fixed)>,
    /// The game clock of the seat's last all-out attack (0 before the first).
    last_all_out: Tick,
    /// Plan files loaded since setup, in order (a repeat of the last one is not loaded again).
    pub loaded: Vec<String>,
    /// Craft an all-out attack sent for the enemy base: out of the planner for good.
    pub all_out: BTreeSet<EntityId>,
}

impl Posture {
    /// Whether `ship` was sent for the enemy base by an all-out attack.
    pub fn sent_all_out(&self, ship: EntityId) -> bool {
        self.all_out.contains(&ship)
    }
}

/// `a` times `num`, against `b` times `den`, exactly: `a * num <= b * den` and friends compare
/// fixed-point bits widened, so no division rounds.
fn scaled(a: Fixed, num: i128) -> i128 {
    i128::from(a.to_bits()) * num
}

impl SkirmishController {
    /// The plan files of the seat's skirmish start over the base plan (Armada II family): the
    /// exploration personality, then the race's Instant Action list (`race_list`, the content's).
    pub(super) fn setup_params(cfg: &super::SkirmishConfig, race_list: Option<&sta_content::Aip>) -> Params {
        let mut params = cfg.params.clone();
        if let Some(personality) = cfg.content.plan_file(files::EXPLORATION) {
            params.overlay(personality);
        }
        if let Some(list) = race_list {
            params.overlay(list);
        }
        params.max_attack = params.max_attack.max(params.min_attack);
        params
    }

    /// Whether the seat's posture runs: a skirmish seat of the Armada II family.
    fn posture_runs(&self) -> bool {
        self.instant_action && Planner::of(self.cfg.content.profile()) == Planner::Strategic
    }

    /// Load the plan file `name` into the seat, unless it was the last load.
    fn load_plan(&mut self, name: String) {
        if self.posture.loaded.last() == Some(&name) {
            return;
        }
        let db = std::sync::Arc::clone(&self.cfg.content);
        if let Some(aip) = db.plan_file(&name) {
            self.cfg.params.overlay(aip);
        }
        self.posture.loaded.push(name);
    }

    /// The tuning as setup left it with the loads of a restored posture laid over it again.
    pub(super) fn replay_loads(&mut self) {
        self.cfg.params = self.setup_params.clone();
        let db = std::sync::Arc::clone(&self.cfg.content);
        for name in &self.posture.loaded {
            if let Some(aip) = db.plan_file(name) {
                self.cfg.params.overlay(aip);
            }
        }
    }

    fn race_list(&self, suffix: &str) -> String {
        format!("{}{suffix}", self.cfg.race)
    }

    /// The race's build list for `stance`.
    fn list_for(&self, stance: Option<Stance>) -> String {
        let suffix = match (stance, self.difficulty) {
            (Some(Stance::Endgame), _) => files::ENDGAME_LIST,
            (Some(Stance::Defensive), Difficulty::Hard) => files::DEFENSIVE_LIST,
            (Some(Stance::Aggressive), Difficulty::Hard) => files::OFFENSIVE_LIST,
            _ => files::INSTANT_ACTION_LIST,
        };
        self.race_list(suffix)
    }

    /// The seat's posture for the AI step `view` closes (every step of a skirmish seat).
    pub(super) fn posture_step(&mut self, view: &WorldView, out: &mut Vec<Command>) {
        if !self.posture_runs() || !view.clock.is_multiple_of(AI_STEP_TICKS) {
            return;
        }
        // A ship another player takes is no longer out of the planner, should it come back.
        let seat = self.cfg.player;
        self.posture.all_out.retain(|&ship| view.unit(ship).is_some_and(|u| u.owner == seat));
        self.seen_stations.retain(|&id| view.unit(id).is_some());
        self.seen_stations.extend(view.visible_to(seat).into_iter().filter(|u| {
            super::finished(u) && u.owner != seat && self.cfg.content.unit(u.def).is_some_and(|def| EntityKind::of_def(def) == EntityKind::Station)
        }).map(|u| u.id));
        let step = view.clock / AI_STEP_TICKS;
        if step.is_multiple_of(STRENGTH_STEPS) || self.posture.strengths.is_empty() {
            self.posture.strengths = strengths(view, &self.cfg.content);
        }
        let strength_of = |p: PlayerId, list: &[(PlayerId, Fixed)]| {
            list.iter().find(|(q, _)| *q == p).map_or(Fixed::ZERO, |&(_, s)| s)
        };
        let mine = strength_of(seat, &self.posture.strengths);
        if mine <= Fixed::ZERO {
            return;
        }
        // The mean over the computer seats with a strength: `sum / count`, compared exactly.
        let (mut sum, mut count) = (0i128, 0i128);
        for &p in &view.ai_seats {
            let s = strength_of(p, &self.posture.strengths);
            if s > Fixed::ZERO {
                sum += i128::from(s.to_bits());
                count += 1;
            }
        }
        // `mine <= pct% of the mean`, and `mine < pct% of the mean`, exactly.
        let share_at_most = |pct: i128| scaled(mine, 100 * count) <= sum * pct;
        let share_below = |pct: i128| scaled(mine, 100 * count) < sum * pct;
        let roots = Tuning::of(self.cfg.content.profile()) == Tuning::Roots;
        let now = view.clock;
        let (any, every) = if roots { (ROOTS_ALL_OUT_ANY, ROOTS_ALL_OUT_EVERY) } else { (ALL_OUT_ANY, ALL_OUT_EVERY) };
        if (now > any || (share_at_most(WEAK) && now > ALL_OUT_WEAK) || (share_at_most(BROKEN) && now > ALL_OUT_BROKEN))
            && now.saturating_sub(self.posture.last_all_out) > every
        {
            self.attack_all(view, out);
            self.posture.last_all_out = now;
        }
        let late = if roots { ROOTS_LATE } else { LATE };
        if now <= late {
            if self.difficulty == Difficulty::Easy {
                let file = if roots && now > ROOTS_EASY_START { files::ROOTS_EASY_AGGRESSIVE } else { files::AGGRESSIVE };
                self.posture.stance = Some(Stance::Easy);
                self.load_plan(file.into());
                return;
            }
            let hard = self.difficulty == Difficulty::Hard;
            let stance = if share_below(STRONG) {
                if share_at_most(WEAK) { Stance::Defensive } else { Stance::Exploring }
            } else {
                Stance::Aggressive
            };
            if self.posture.stance == Some(stance) {
                if stance != Stance::Aggressive && hard {
                    self.act_tough(mine);
                }
                return;
            }
            self.posture.stance = Some(stance);
            self.posture.baseline = mine;
            self.posture.tough = None;
            let list = self.list_for(Some(stance));
            self.load_plan(list);
            let personality = match (stance, hard) {
                (Stance::Defensive, false) => files::DEFENSIVE,
                (Stance::Defensive, true) => files::HARD_DEFENSIVE,
                (Stance::Exploring, false) => files::EXPLORATION,
                (Stance::Exploring, true) => files::HARD_EXPLORATION,
                (_, false) => files::AGGRESSIVE,
                (_, true) => files::HARD_AGGRESSIVE,
            };
            self.load_plan(personality.into());
        } else if self.posture.stance != Some(Stance::Endgame) {
            self.posture.stance = Some(Stance::Endgame);
            if self.difficulty != Difficulty::Easy {
                let list = self.list_for(Some(Stance::Endgame));
                self.load_plan(list);
                self.load_plan(files::VERY_AGGRESSIVE.into());
            } else if roots {
                self.load_plan(files::ROOTS_MODIFIED_AGGRESSIVE.into());
            }
        }
    }

    /// A hard seat that stays exploring or defensive (`now`: its strength).
    fn act_tough(&mut self, now: Fixed) {
        let baseline = self.posture.baseline;
        match self.posture.tough {
            None => {
                if scaled(now, 10) > scaled(baseline, TOUGH) {
                    self.posture.tough = Some(now);
                    let list = self.race_list(files::OFFENSIVE_LIST);
                    self.load_plan(list);
                    self.load_plan(files::HARD_AGGRESSIVE.into());
                }
            }
            Some(peak) => {
                let peak = peak.max(now);
                if now >= baseline && scaled(peak, 10) <= scaled(now, TOUGH) {
                    self.posture.tough = Some(peak);
                } else {
                    // The stance is chosen afresh (and its files loaded) on the next step.
                    self.posture.stance = None;
                    self.posture.tough = None;
                }
            }
        }
    }

    /// The all-out attack: every armed own craft that is no station attacks an enemy unit the
    /// team sees or an enemy station it has seen, drawn per craft, or with none goes for the main enemy base.
    fn attack_all(&mut self, view: &WorldView, out: &mut Vec<Command>) {
        let seat = self.cfg.player;
        let Some(me) = view.player(seat) else { return };
        let db = std::sync::Arc::clone(&self.cfg.content);
        let roots = Tuning::of(db.profile()) == Tuning::Roots;
        let (unfit, own): (Vec<&UnitView>, Vec<&UnitView>) = view.units.iter().filter(|u| {
            u.owner == seat && !u.flags.contains(UnitFlags::DYING) && super::finished(u)
                && db.unit(u.def).is_some_and(|def| {
                    EntityKind::of_def(def) == EntityKind::Craft && !def.is_starbase
                        // Roots leaves the hooks' build-yard and fighter classes out.
                        && !(roots && matches!(def.class.0.as_str(), "buildyard" | "fighter"))
                        && !def.mines() && def.class.0 != "constructionrig"
                })
        }).partition(|u| cannot_go(view, u));
        if scuttles_the_unfit(db.profile()) {
            for craft in unfit {
                self.scuttle(craft.id, out);
            }
        }
        let own: Vec<EntityId> = own.into_iter().filter(|u| role_of(&db, u.def) == Role::Warship).map(|u| u.id).collect();
        // Enemy units the team sees, and the enemy stations it has seen at some time, newest first (the engines put each at the front of the list
        // as they walk their units in creation order). They ask the real owner here, so a disguise
        // does not spare a unit from the all-out attack (read from the executable, static). A station under construction
        // takes no attack order.
        let known = self.seen_stations.iter().filter_map(|&id| view.unit(id));
        let mut enemies: Vec<EntityId> = view.visible_to(seat).into_iter().chain(known).filter(|u| {
            u.owner != seat && !u.flags.contains(UnitFlags::DYING) && super::finished(u)
                && me.relations.contains(&(u.owner, Relation::Enemy))
                && db.unit(u.def).is_some_and(|def| matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station))
        }).map(|u| u.id).collect();
        enemies.sort_unstable_by(|a, b| b.cmp(a));
        enemies.dedup();
        let base = self.strategic.as_ref().map(|map| map.main_enemy_base().0);
        for ship in own {
            if enemies.is_empty() {
                let Some(at) = base else { continue };
                // Out of the planner for good: no goal, fleet, strike force or distress answer, and
                // no retreat to repair. It leaves the build totals too, so the seat builds
                // replacements. A later all-out attack takes it again.
                self.posture.all_out.insert(ship);
                self.reserve(view, ship, out);
                if let Some(goals) = self.goals.as_mut() {
                    goals.untag(ship);
                }
                if let Some(fleets) = self.fleets.as_mut() {
                    fleets.leave(ship);
                }
                let units = vec![ship];
                self.issue(view.tick, out, units.clone(), Order::AttackPoint { units, at }, None, None);
            } else {
                let target = enemies[(self.next_u64() % enemies.len() as u64) as usize];
                let units = vec![ship];
                self.issue(view.tick, out, units.clone(), Order::Attack { units, target }, Some(OrderKey::Attack(target)), None);
            }
        }
    }

    fn scuttle(&mut self, craft: EntityId, out: &mut Vec<Command>) {
        let seq = self.seq;
        self.seq += 1;
        out.push(Command { player: self.cfg.player, seq, kind: CommandKind::Scuttle(craft) });
    }

    /// The seat's posture, for tests and tools.
    pub fn posture(&self) -> &Posture {
        &self.posture
    }
}

/// Whether `craft` cannot join an all-out attack: derelict, or its engines or life support off for whatever reason. Its
/// weapons are not asked for (read from the executable, static). A mission script's team charge asks the same.
pub fn cannot_go(view: &WorldView, craft: &UnitView) -> bool {
    // Places in the view's rows of systems.
    const ENGINES: usize = 0;
    const LIFE_SUPPORT: usize = 3;
    let systems = view.appearance.systems(craft.id);
    let absent_off = view.appearance.absent_off(craft.id);
    view.target_tests.is_derelict(craft.id)
        || craft.flags.contains(UnitFlags::ENGINES_OFF)
        || [ENGINES, LIFE_SUPPORT].iter().any(|&i| {
            absent_off & (1 << i) != 0 || systems.and_then(|row| row[i].as_ref()).is_some_and(|system| !system.enabled)
        })
}

/// Every seat's strength: the summed maximum hull of the craft and stations it owns, ascending
/// seat.
fn strengths(view: &WorldView, db: &sta_content::ContentDb) -> Vec<(PlayerId, Fixed)> {
    let mut sums: std::collections::BTreeMap<PlayerId, i128> = std::collections::BTreeMap::new();
    for u in &view.units {
        if u.flags.contains(UnitFlags::DYING) || view.player(u.owner).is_none()
            || !db.unit(u.def).is_some_and(|def| matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station))
        {
            continue;
        }
        *sums.entry(u.owner).or_default() += i128::from(u.hull[1].to_bits());
    }
    sums.into_iter().map(|(p, bits)| (p, Fixed::from_bits(bits.clamp(0, i128::from(i64::MAX)) as i64))).collect()
}

#[cfg(test)]
#[path = "posture_tests.rs"]
mod tests;
