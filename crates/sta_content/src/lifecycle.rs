//! Object lifecycle keys (SIM-28): how long a helper or effect lives and what
//! an instant `replaceweapon` turns it into.
//!
//! Read from the ODFs of Fleet Operations' start helpers (`all_ai_pod`,
//! `all_start`, `8472start`, `<race>_effectsS`) and the effects they spawn
//! (`effect_rm`, `u_ball_obj`): the sim reads these typed values, never the
//! ODFs, and the values are in the content hash.
//!
//! - Unit: `hidden`, `invalidAsTarget`, and a lifetime in seconds from
//!   `autoExpireTime` (read in the Fleet Operations profiles and Native only; Armada I and
//!   stock Armada II have no such key) on any class but a utritium ball, and on a ball its
//!   `lifeTimer` (no other class reads that key here).
//! - Weapon with `classLabel = "replaceweapon"`: a [`ReplaceDef`].
//!   `replacement<i>class<j>` is class `j` of entry `i`, `replacement<i>condition`
//!   the source ODF the entry applies to, `replacement<i>class<j>randomweight`
//!   its weight and `replacement<i>Class<j>Position` an `x,y,z` offset.

use sta_core::{Fixed, Tick, Vec3};

/// Which kind of owner an instant replacement fires for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// A human, remote or idle seat.
    Player,
    /// A computer seat.
    Ai,
    /// No owner.
    Derelict,
}

/// One class an entry can produce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplaceClass {
    /// ODF stem.
    pub odf: String,
    /// Signed `randomweight`; one when absent.
    pub weight: i32,
    /// Offset from the source, in the source's axes ([`ReplaceClass::place`]).
    pub offset: [Fixed; 3],
}

/// `replacement<i>*`: a condition and the classes it can produce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplaceEntry {
    /// What selects this entry in mode 1 (the owner's race) and mode 2 (ODF stem of the source); mode 0 does not ask it
    /// (read from the hooks, static).
    pub condition: Option<String>,
    pub classes: Vec<ReplaceClass>,
}

/// A replacement weapon, whether instant or manually activated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplaceDef {
    /// Fires for a player, AI or derelict owner (`replacementInstant*`).
    pub instant: [bool; 3],
    /// `replacementInstantDelay`, ticks after the source appears.
    pub delay: Tick,
    /// `replacementMode`: 0 spawns every matching entry, 2 the first.
    pub mode: i64,
    /// `requiredOfficers`: the owner's officer maximum must reach it.
    pub required_officers: Option<i64>,
    pub entries: Vec<ReplaceEntry>,
    /// Additional native replacement controls.
    pub options: ReplaceOptions,
}

/// Replacement controls read by the simulation. Derived defaults preserve
/// existing synthetic definitions; parsed weapons use native loader defaults.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReplaceOptions {
    pub keep_name: bool,
    pub keep_owner: bool,
    pub reset_crew: bool,
    pub reset_energy: bool,
    pub maintain_orders: bool,
    pub ignore_same_class: bool,
    pub ignore_tech_tree: bool,
    pub ignore_fleet_cap: bool,
    pub find_open_spot: bool,
    pub warp_in: bool,
    pub transfer_stats: bool,
    /// `transferExtraWeapons` (default on): the Fleet Operations extra-weapon effects on the old
    /// object are recreated on each new one; off drops them. Independent of `transferStats`
    /// (read from the hooks, static).
    pub transfer_extra_weapons: bool,
    /// `replacementDontRemoveFootprint`: the Fleet Operations hooks clear the ground of an `is_starbase` object that
    /// goes before its successor takes it, so nothing of a footprint the old class would leave behind stays (read from
    /// the hooks, static).
    pub clears_footprint: bool,
    pub select_mode: i64,
    pub concurrent_children: usize,
    pub cycle: Tick,
    /// Dilithium, Latinum, Metal, Biomatter.
    pub cost: [Fixed; 4],
    pub crew_cost: Fixed,
    pub event: Option<String>,
    /// `replacementEnemyOfAll`: the Fleet Operations hooks mark each new object hostile to every
    /// other class (see `sta_sim::relations`).
    pub enemy_of_all: bool,
    pub warp_speed: Fixed,
    /// `requiredCrew` (an int, 0 when absent). Each hook reads it; what it does differs per game
    /// (see `sta_sim::replacement`).
    pub required_crew: i64,
    /// `requiredDilithium`, `requiredLatinum`, `requiredMetal`, `requiredBiomatter` (decimals, 0 when
    /// absent): the 3.x hook refuses the replacement unless each pool holds that much times the team's
    /// cost multiplier and spends none; the Evolution and Roots hooks show them in the tooltip only
    /// (read from the hooks, static; see `sta_sim::replacement`).
    pub required: [Fixed; 4],
}

impl ReplaceClass {
    /// Where a source at `at` with the heading `(x, z)` puts this class's object with `offset`: the offset turns with the
    /// source, except for its height.
    pub fn place(at: Vec3, (hx, hz): (Fixed, Fixed), [x, y, z]: [Fixed; 3]) -> Vec3 {
        Vec3 { x: at.x + hz * x + hx * z, y: at.y + y, z: at.z - hx * x + hz * z }
    }
}

impl ReplaceDef {
    /// The entries that act for a source of the class `source` (ODF stem) whose owner is of `race`: every one in mode 0,
    /// the first whose condition names the race in mode 1 or the source in mode 2 (read from the hooks, static).
    pub fn chosen(&self, race: &str, source: &str) -> Vec<&ReplaceEntry> {
        let naming = |name: &str| self.entries.iter().find(|entry| entry.condition.as_deref() == Some(name)).into_iter().collect();
        match self.mode {
            0 => self.entries.iter().collect(),
            1 => naming(race),
            2 => naming(source),
            _ => Vec::new(),
        }
    }

    /// Whether the weapon fires for `owner`.
    pub fn fires_for(&self, owner: Owner) -> bool {
        self.instant[owner as usize]
    }
}

fn stem(name: &str) -> String {
    crate::odf::stem(name)
}

fn flag(odf: &sta_odf::Odf, key: &str) -> bool {
    odf.i64(key).is_some_and(|v| v != 0)
}

/// The replacement a weapon ODF describes, if it is one.
pub fn replace_def(odf: &sta_odf::Odf) -> Option<ReplaceDef> {
    if !odf.class_label().is_some_and(|c| c.trim().eq_ignore_ascii_case("replaceweapon")) {
        return None;
    }
    let instant = [flag(odf, "replacementInstantPlayer"), flag(odf, "replacementInstantAI"), flag(odf, "replacementInstantDerelict")];
    let mut entries = Vec::new();
    for i in 0.. {
        let mut classes = Vec::new();
        for j in 0.. {
            let Some(name) = odf.str(&format!("replacement{i}class{j}")).map(stem) else { break };
            let weight = odf.i64(&format!("replacement{i}class{j}randomweight")).unwrap_or(1) as i32;
            let mut offset = [Fixed::ZERO; 3];
            if let Some(text) = odf.str(&format!("replacement{i}class{j}position")) {
                for (slot, part) in offset.iter_mut().zip(text.split(|c: char| c == ',' || c.is_ascii_whitespace()).filter(|s| !s.is_empty())) {
                    if let Ok(v) = part.trim().parse::<f64>()
                        && v.is_finite()
                    {
                        *slot = Fixed::from_f64(v.clamp(-1e6, 1e6));
                    }
                }
            }
            classes.push(ReplaceClass { odf: name, weight, offset });
        }
        if classes.is_empty() {
            break;
        }
        let condition = odf.str(&format!("replacement{i}condition")).map(stem).filter(|c| !c.is_empty());
        entries.push(ReplaceEntry { condition, classes });
    }
    let delay = sta_core::seconds_to_ticks(odf.f32("replacementInstantDelay").filter(|v| v.is_finite()).unwrap_or(0.0).max(0.0) as f64);
    let mut options = ReplaceOptions {
        transfer_stats: true,
        transfer_extra_weapons: true,
        warp_speed: Fixed::from_int(400),
        ..ReplaceOptions::default()
    };
    options.keep_name = flag(odf, "replacementKeepName");
    options.keep_owner = flag(odf, "replacementKeepOwner");
    options.reset_crew = flag(odf, "replacementResetCrew");
    options.reset_energy = flag(odf, "replacementResetSpecialEnergy");
    options.maintain_orders = flag(odf, "replacementMaintainOrders");
    options.ignore_same_class = flag(odf, "ignoreSameClass");
    options.ignore_tech_tree = flag(odf, "ignoreTechTree");
    options.ignore_fleet_cap = flag(odf, "replacementIgnoreFleetCap");
    options.find_open_spot = flag(odf, "replacementFindOpenSpot");
    options.warp_in = flag(odf, "warpIn");
    options.transfer_stats = odf.bool("transferStats").unwrap_or(true);
    options.transfer_extra_weapons = odf.bool("transferExtraWeapons").unwrap_or(true);
    options.clears_footprint = flag(odf, "replacementDontRemoveFootprint");
    options.select_mode = odf.i64("selectMode").unwrap_or(0);
    options.concurrent_children = odf.i64("concurrentChilds").unwrap_or(0).max(0) as usize;
    options.cycle = sta_core::seconds_to_ticks(odf.f32("replacementInstantCycle").filter(|v| v.is_finite()).unwrap_or(0.0).max(0.0) as f64);
    options.cost = ["DilithiumCost", "LatinumCost", "MetalCost", "BiomatterCost"]
        .map(|key| Fixed::from_int(odf.i64(key).unwrap_or(0) as i32));
    options.crew_cost = Fixed::from_int(odf.i64("CrewCost").unwrap_or(0) as i32);
    options.event = odf.str("replacementEvent").map(str::to_owned);
    options.enemy_of_all = flag(odf, "replacementEnemyOfAll");
    options.warp_speed = Fixed::from_f64(odf.f32("warpInSpeed").filter(|v| v.is_finite()).unwrap_or(400.0) as f64);
    options.required_crew = odf.i64("requiredCrew").unwrap_or(0);
    options.required = ["requiredDilithium", "requiredLatinum", "requiredMetal", "requiredBiomatter"]
        .map(|key| Fixed::from_f64(odf.f32(key).filter(|v| v.is_finite()).unwrap_or(0.0) as f64));
    Some(ReplaceDef {
        instant,
        delay,
        mode: odf.i64("replacementMode").unwrap_or(0),
        required_officers: odf.i64("requiredOfficers"),
        entries,
        options,
    })
}

/// Final-build queue entries, in indexed order. The DLL probes every slot.
pub fn push_build_items(odf: &sta_odf::Odf) -> impl Iterator<Item = String> + '_ {
    (0..10).filter_map(|index| {
        let name = odf.str(&format!("pushBuildItem{index}"))?.trim();
        (!name.is_empty() && !name.eq_ignore_ascii_case("null")).then(|| stem(name))
    })
}

/// `buildItem#Provided` slots the hooks probe: 0 to 57 (read from the hooks, static).
const PROVIDED_SLOTS: u32 = 58;

/// `buildItem#Provided` grants, in slot order: value 1 or 2 on a slot whose `buildItem#` names
/// an item. Other values and empty or `null` slots grant nothing.
pub fn provided_research(odf: &sta_odf::Odf) -> impl Iterator<Item = crate::def::ProvidedResearch> + '_ {
    (0..PROVIDED_SLOTS).filter_map(|index| {
        let ai_only = match odf.i64(&format!("buildItem{index}Provided"))? {
            1 => false,
            2 => true,
            _ => return None,
        };
        let name = odf.str(&format!("buildItem{index}"))?.trim();
        (!name.is_empty() && !name.eq_ignore_ascii_case("null")).then(|| crate::def::ProvidedResearch { item: stem(name), ai_only })
    })
}

/// `hidden = 1`.
pub fn hidden(odf: &sta_odf::Odf) -> bool {
    flag(odf, "hidden")
}

/// `invalidAsTarget = 1`.
pub fn invalid_as_target(odf: &sta_odf::Odf) -> bool {
    flag(odf, "invalidAsTarget")
}

/// Lifetime in ticks: for a utritium ball (`u_ball_obj`) its `lifeTimer`; for any other class
/// `autoExpireTime` where `auto_expire` (the Fleet Operations hooks read it on craft classes,
/// Armada I and stock Armada II do not: read from the executables and hooks, static); `None`
/// when neither applies.
///
/// The hooks count a non-zero `autoExpireTime` down from the first tick and expire the craft at
/// zero or below, so a negative one expires it on the first tick (read from the hooks, static).
/// No engine reads `lifeTimer` on any other class that is not a nebula, an ion storm or (Roots)
/// a latinum object: a pod or craft with only a `lifeTimer` lives on (read from the executables
/// and hooks, static). A ball without a positive `lifeTimer` gets `None` here; the sim expires
/// it on its first update.
pub fn life_ticks(odf: &sta_odf::Odf, class: &str, auto_expire: bool) -> Option<Tick> {
    if class.eq_ignore_ascii_case(U_BALL_CLASS) {
        // The ball is no craft: the hooks' `autoExpireTime` countdown does not run on it.
        return life_timer_ticks(odf);
    }
    if auto_expire { auto_expire_ticks(odf) } else { None }
}

/// The utritium ball class label, the one class whose objects expire by `lifeTimer` whether hidden
/// or visible (read from the executables, static).
pub const U_BALL_CLASS: &str = "u_ball_obj";

/// A non-zero `autoExpireTime` in ticks, at least one (a negative value expires on the first tick).
pub fn auto_expire_ticks(odf: &sta_odf::Odf) -> Option<Tick> {
    let secs = odf.f32("autoExpireTime").filter(|v| v.is_finite() && *v != 0.0)?;
    Some(sta_core::seconds_to_ticks(f64::from(secs.max(0.0))).max(1))
}

/// `lifeTimer` alone in ticks; `None` when absent or not positive. Roots' engine counts a
/// `latinum` object's `lifeTimer` down and removes it when it runs out (read from its
/// executable, static); it reads no `autoExpireTime` there.
pub fn life_timer_ticks(odf: &sta_odf::Odf) -> Option<Tick> {
    let secs = odf.f32("lifeTimer").filter(|v| v.is_finite() && *v > 0.0)?;
    Some(sta_core::seconds_to_ticks(secs as f64).max(1))
}

/// A nebula's `lifeTimer` (seconds) as the update, counted from its first (1), in which the nebula
/// is deleted; `None` for 0 or no key, which leaves it in place for good.
///
/// Rule (read from the executables, static; the same in every game): each update of a nebula whose
/// class `lifeTimer` is not 0 first deletes it when its timer is below zero, else takes the update's
/// time off the timer. So a positive timer of `n` updates' worth deletes it in the update after the
/// one that took it below zero, and a negative one in its first update.
pub fn nebula_expiry(life_timer: Option<f64>) -> Option<Tick> {
    let secs = life_timer.filter(|v| v.is_finite() && *v != 0.0)?;
    if secs < 0.0 {
        return Some(1);
    }
    // After `floor(n)` updates the timer is still at or above zero; the next takes it below zero and
    // the one after that deletes the nebula.
    // `as` saturates: a timer beyond the clock's range never runs out within a game.
    Some(((secs * sta_core::TICK_HZ as f64).floor() as Tick).saturating_add(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn odf(text: &str) -> sta_odf::Odf {
        sta_odf::resolve("w", &mut |n| (n.trim_end_matches(".odf") == "w").then(|| text.to_owned())).unwrap()
    }

    #[test]
    fn instant_replace_weapons_are_read_with_conditions_weights_and_offsets() {
        let w = odf("classLabel = \"replaceweapon\"\nreplacementInstantAI = 1\nreplacementInstantDelay = 0.2\nreplacementMode = 2\n\
                     replacement0condition = \"all_ai_pod\"\nreplacement0class0 = \"a.odf\"\nreplacement0class0randomweight = 35\n\
                     replacement0class1 = \"b\"\nreplacement1class0 = \"c\"\nreplacement1Class0Position = -50,0,100\n");
        let r = replace_def(&w).unwrap();
        assert!(r.fires_for(Owner::Ai) && !r.fires_for(Owner::Player) && !r.fires_for(Owner::Derelict));
        assert_eq!((r.delay, r.mode, r.required_officers), (6, 2, None));
        assert_eq!(r.entries.len(), 2);
        assert_eq!(r.entries[0].condition.as_deref(), Some("all_ai_pod"));
        assert_eq!(r.entries[0].classes.iter().map(|c| (c.odf.as_str(), c.weight)).collect::<Vec<_>>(), [("a", 35), ("b", 1)]);
        assert_eq!(r.entries[1].classes[0].offset, [Fixed::from_int(-50), Fixed::ZERO, Fixed::from_int(100)]);
    }

    #[test]
    fn manual_replace_weapons_are_read() {
        let r = replace_def(&odf("classLabel = \"replaceweapon\"\nreplacement0class0 = \"a\"\n")).unwrap();
        assert_eq!(r.instant, [false; 3]);
        assert_eq!(r.entries[0].classes[0].weight, 1);
        assert!(replace_def(&odf("classLabel = \"cannon\"\nreplacementInstantAI = 1\n")).is_none());
    }

    #[test]
    fn replacement_options_and_signed_reuse_class_are_read() {
        let r = replace_def(&odf("classLabel = \"replaceweapon\"\nreplacement0class0 = \"\"\nreplacement0class0RandomWeight = -2\nreplacement0Class0Position = 1, 2 3\nreplacement0class1 = \"b\"\nreplacement0class1RandomWeight = 3\nreplacement0class3 = \"skipped\"\nreplacement2class0 = \"skipped\"\nreplacementKeepName = 1\nreplacementKeepOwner = 1\nreplacementResetCrew = 1\nreplacementResetSpecialEnergy = 1\nreplacementMaintainOrders = 1\nignoreSameClass = 1\nignoreTechTree = 1\nreplacementIgnoreFleetCap = 1\nreplacementFindOpenSpot = 1\nwarpIn = 1\ntransferStats = 0\ntransferExtraWeapons = 0\nreplacementDontRemoveFootprint = 1\nselectMode = 2\nconcurrentChilds = 3\nreplacementInstantCycle = 0.5\nDilithiumCost = 10\nLatinumCost = 20\nMetalCost = 30\nBiomatterCost = 40\nCrewCost = 5\nreplacementEvent = \"swap\"\nreplacementEnemyOfAll = 1\nwarpInSpeed = 500\n")).unwrap();
        assert_eq!(r.entries.len(), 1);
        assert_eq!(r.entries[0].classes.len(), 2);
        assert_eq!((r.entries[0].classes[0].odf.as_str(), r.entries[0].classes[0].weight), ("", -2));
        assert_eq!(r.entries[0].classes[0].offset, [Fixed::ONE, Fixed::from_int(2), Fixed::from_int(3)]);
        assert_eq!(r.options, ReplaceOptions {
            keep_name: true, keep_owner: true, reset_crew: true, reset_energy: true,
            maintain_orders: true, ignore_same_class: true, ignore_tech_tree: true, ignore_fleet_cap: true,
            find_open_spot: true, warp_in: true, transfer_stats: false, transfer_extra_weapons: false,
            clears_footprint: true, select_mode: 2, concurrent_children: 3, cycle: 15,
            cost: [10, 20, 30, 40].map(Fixed::from_int), crew_cost: Fixed::from_int(5),
            event: Some("swap".into()), enemy_of_all: true, warp_speed: Fixed::from_int(500), required_crew: 0,
            required: [Fixed::ZERO; 4],
        });
        let defaults = replace_def(&odf("classLabel = \"replaceweapon\"\n")).unwrap();
        assert!(defaults.entries.is_empty());
        assert!(defaults.options.transfer_stats);
        assert!(defaults.options.transfer_extra_weapons, "the hooks default it on");
        assert_eq!(defaults.options.warp_speed, Fixed::from_int(400));
    }

    #[test]
    fn replacement_requirements_are_read_as_decimals() {
        let r = replace_def(&odf("classLabel = \"replaceweapon\"\nrequiredDilithium = 12.5\nrequiredBiomatter = 3\n")).unwrap();
        assert_eq!(r.options.required, [Fixed::from_f64(12.5), Fixed::ZERO, Fixed::ZERO, Fixed::from_int(3)]);
        assert_eq!(replace_def(&odf("classLabel = \"replaceweapon\"\n")).unwrap().options.required, [Fixed::ZERO; 4]);
    }

    #[test]
    fn a_nebula_goes_in_the_second_update_after_its_life_timer_runs_out() {
        assert_eq!(nebula_expiry(None), None, "no key: permanent");
        assert_eq!(nebula_expiry(Some(0.0)), None, "0: permanent");
        assert_eq!(nebula_expiry(Some(2.0)), Some(62), "a whole number of updates");
        assert_eq!(nebula_expiry(Some(2.01)), Some(62), "part of an update");
        assert_eq!(nebula_expiry(Some(-3.0)), Some(1), "already below zero");
        assert_eq!(nebula_expiry(Some(1e300)), Some(Tick::MAX), "a huge timer saturates");
    }

    #[test]
    fn a_ball_lives_by_its_life_timer_and_other_classes_by_auto_expire_time() {
        let ball = |text: &str, hooked| life_ticks(&odf(text), U_BALL_CLASS, hooked);
        assert_eq!(ball("autoExpireTime = 0.5\nlifeTimer = 9\n", true), Some(270), "no craft: no autoExpireTime");
        assert_eq!(ball("autoExpireTime = 0.5\nlifeTimer = 9\n", false), Some(270));
        assert_eq!(ball("autoExpireTime = 0.5\n", true), None);
        assert_eq!(ball("lifeTimer = 1\n", true), Some(30));
        assert_eq!(ball("lifeTimer = 0\n", true), None, "the sim expires it on its first update");
        assert_eq!(ball("maxHealth = 1\n", true), None);
        let pod = |text: &str, hooked| life_ticks(&odf(text), "pod", hooked);
        assert_eq!(pod("autoExpireTime = 0.5\nlifeTimer = 9\n", true), Some(15));
        assert_eq!(pod("autoExpireTime = -1\nlifeTimer = 9\n", true), Some(1), "negative: the first tick");
        assert_eq!(pod("autoExpireTime = 0.5\nlifeTimer = 9\n", false), None, "Armada I and II read no autoExpireTime");
        // No other class reads `lifeTimer`.
        for hooked in [false, true] {
            assert_eq!(pod("lifeTimer = 9\n", hooked), None);
            assert_eq!(life_ticks(&odf("lifeTimer = 9\n"), "craft", hooked), None);
        }
        assert_eq!(life_timer_ticks(&odf("autoExpireTime = 0.5\nlifeTimer = 9\n")), Some(270), "lifeTimer alone");
        assert_eq!(life_timer_ticks(&odf("autoExpireTime = 0.5\n")), None);
    }
}
