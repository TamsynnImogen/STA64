//! Tech trees and build lists (CON-06): what a player may build, given what
//! they already own. See `docs/data/techtree.md` for the file forms.
//!
//! Two on-disk forms feed one model:
//!
//! - `.tt` (Armada I and II, and Fleet Operations' fallback): one entry per
//!   line, `<odf> <N> <prerequisite odf>x N`. `0` means buildable from the
//!   start, `N > 0` needs all `N` listed ODFs to exist, `-1` and `-2` withhold
//!   the item (mission techtrees use `-1`); see [`TechEntry::dependency_build_possible`]. `#include other.tt` pulls in a base
//!   file. Stock and native text trees keep the last entry. Fleet Operations
//!   4 retains repeated requirement groups as alternatives. `//` and `/* */`
//!   are comments.
//! - `.xml` (Fleet Operations): `<object ODF="x.odf">` with `<requirement>`
//!   children, and `<capacitylist>` tables.
//!
//! A `.tt` entry's prerequisites become one [`Requirement`] of
//! [`Condition::Have`]s, so there is a single evaluator ([`TechTree::availability`]).
//!
//! How the XML is read (from installed data and the original team requirement evaluator):
//!
//! - Ungrouped requirements of an object are alternatives. Requirements sharing a `logicGroups` value form one group whose
//!   members must all hold; if an object has any groups, at least one group
//!   must hold. So distinct groups are alternatives (a shared "dummy" object
//!   unlocks when any race's upgrade exists) and one group is a plain AND.
//! - A requirement's conditions all hold together. `race="x"` on a
//!   requirement is a condition too: the player must be race `x`.
//! - Repeated XML objects keep the earlier requirement groups. The later
//!   declaration supplies the flags and can set a new custom expression.
//! - `<obj>` needs the named ODF owned (`mustNotHave="true"` inverts it),
//!   `<ally>` and `<enemy>` test one other team and its holdings, `<capList>` names a
//!   `<capacitylist>`: it holds while the owned members' `capValue`s, each
//!   times its count, sum to less than `maxCapValue`. `<cap/>` with no list
//!   is a unique-research cap: the object itself counts against its own
//!   `maxCapValue` (1 when absent).
//! - `buildPossible="false"` withholds the object. `dependencyBuildPossible="false"`
//!   blocks everything that needs it, even when the player has it (a `.tt`
//!   `-1`; `-2` withholds but still lets dependents build, see tech1.tt).
//! - `buttonHideUnavailable="true"` tells the UI to hide the button instead
//!   of greying it ([`Availability::Locked::hidden`]).
//!
//! Names are ODF stems, lower-cased without `.odf`, as everywhere in the
//! content seam. An ODF the tree does not list is [`Availability::NotListed`],
//! and no player or AI request may build it, in either tree form (read from the
//! executables and hooks, static); an AI plan that skips the technology check
//! is [`TechTree::allows_ai_build`]'s.

use std::collections::{BTreeMap, BTreeSet};

use crate::{ContentDb, ContentError, Profile, Warning};

mod custom_eval;
pub(crate) mod module_technology;
pub use custom_eval::Expression as TechExpression;

/// Lower-cased ODF stem: `"FBase.odf"` -> `"fbase"`.
pub fn stem(name: &str) -> String {
    let n = name.trim().rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
    match n.strip_suffix(".odf") {
        Some(s) => s.to_owned(),
        None => n,
    }
}

/// One thing a requirement checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    /// The player owns (or is building, as the caller counts) the ODF.
    /// `must_not`: it must not.
    Have { odf: String, must_not: bool },
    /// One other team must satisfy all of these conditions.
    OtherTeam(TeamRequirement),
    /// The player is this race.
    Race(String),
    /// Unique research: the object counts against its own cap.
    Unique { max: i64, count_constructions: bool, tooltip: String, tooltip_reached: String, tooltip_over: String },
    /// A named [`CapacityList`] still has room.
    CapList { name: String, context: Option<String> },
}

/// A Fleet Operations `<ally>` or `<enemy>` requirement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamRequirement {
    pub ally: bool,
    pub race: Option<String>,
    /// Required ODF stems and their `mustNotHave` flags.
    pub objects: Vec<(String, bool)>,
}

impl TeamRequirement {
    /// Check the holdings of a single qualifying team.
    pub fn matches_objects(&self, has: impl Fn(&str) -> bool) -> bool {
        self.objects.iter().all(|(odf, must_not)| has(odf) != *must_not)
    }
}

/// A set of conditions that hold together.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Requirement {
    /// `logicGroups`; requirements of one group form an AND, groups are ORed.
    pub groups: Vec<u32>,
    pub hide_unavailable: bool,
    pub id: Option<i32>,
    /// Zero requires every condition. Race is a separate mandatory filter.
    pub minimum_conditions: i64,
    pub conditions: Vec<Condition>,
}

/// A `<capacitylist>`: a shared limit (special stations, unique research).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CapacityList {
    pub name: String,
    pub max: i64,
    pub count_constructions: bool,
    pub tooltip: String,
    pub tooltip_reached: String,
    pub tooltip_over: String,
    /// `(odf, capValue)` in file order.
    pub members: Vec<(String, i64)>,
    /// A `fleetCapFile` only (`simpleCapMode`): each class naming the file is counted on its
    /// own against `max`, weight 1, and `members` is not read.
    pub simple_mode: bool,
    /// A `fleetCapFile` only (`affectsAI = 0`): an AI-controlled player may not build a class
    /// naming the file at all (read from the executable, static).
    pub refuses_ai: bool,
}

impl CapacityList {
    fn allows(&self, state: &dyn TechState, context: &str) -> bool {
        let weighted = |name: &str, value: i64| {
            let count = owned_for_cap(state, name, self.count_constructions) + i64::from(name == context);
            count.saturating_mul(value)
        };
        let mut total = self.members.iter().filter(|(_, weight)| *weight < 0)
            .map(|(name, weight)| weighted(name, *weight)).fold(0i64, i64::saturating_add);
        for (name, weight) in self.members.iter().filter(|(_, weight)| *weight > 0) {
            total = total.saturating_add(weighted(name, *weight));
            if total > self.max { return false; }
        }
        true
    }

    /// The Dominion War hook's `fleetCapFile` gate for one more `me` (read from the executable,
    /// static): the weighted count of what the player owns (with builds in progress when
    /// `count_constructions`) plus `me`'s own weight must not pass `max`; negative weights raise
    /// the limit. A class the list does not name weighs 0. In simple mode only `me` is counted,
    /// weight 1. An AI player is refused outright where `refuses_ai`.
    pub fn fleet_cap_allows(&self, state: &dyn TechState, me: &str, ai: bool) -> bool {
        if ai && self.refuses_ai {
            return false;
        }
        let count = |odf: &str| owned_for_cap(state, odf, self.count_constructions);
        let (used, own) = if self.simple_mode {
            (count(me), 1)
        } else {
            let used = self.members.iter().map(|(odf, weight)| count(odf).saturating_mul(*weight))
                .fold(0i64, i64::saturating_add);
            (used, self.members.iter().find(|(odf, _)| odf == me).map_or(0, |(_, weight)| *weight))
        };
        used.saturating_add(own) <= self.max
    }

    /// What the Dominion War hook's build tooltip counts for `me` against a `fleetCapFile`: what the
    /// player's classes of positive weight use, the limit as the negative ones raise it, and `me`'s own
    /// weight (read from the hook, static).
    pub fn fleet_cap_use(&self, state: &dyn TechState, me: &str) -> FleetCapUse {
        let count = |odf: &str| owned_for_cap(state, odf, self.count_constructions);
        if self.simple_mode {
            return FleetCapUse { used: count(me), max: self.max, own: 1 };
        }
        let own = self.members.iter().find(|(odf, _)| odf == me).map_or(0, |(_, weight)| *weight);
        let mut sums = FleetCapUse { used: 0, max: self.max, own };
        for (odf, weight) in &self.members {
            let part = count(odf).saturating_mul(*weight);
            if part > 0 {
                sums.used = sums.used.saturating_add(part);
            } else {
                sums.max = sums.max.saturating_sub(part);
            }
        }
        sums
    }

    /// The list's text for `sums`: below the limit, at it, or over it.
    pub fn text_for(&self, sums: &FleetCapUse) -> &str {
        match sums.used.cmp(&sums.max) {
            std::cmp::Ordering::Less => &self.tooltip,
            std::cmp::Ordering::Equal => &self.tooltip_reached,
            std::cmp::Ordering::Greater => &self.tooltip_over,
        }
    }
}

/// What a class uses of a `fleetCapFile` limit ([`CapacityList::fleet_cap_use`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FleetCapUse {
    pub used: i64,
    pub max: i64,
    /// The class's own weight.
    pub own: i64,
}

/// One buildable thing's gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechEntry {
    /// ODF stem.
    pub odf: String,
    /// `-1` or `-2` in a `.tt`, `buildPossible="false"` in XML.
    pub withheld: bool,
    /// False for `-1` in a `.tt` and `dependencyBuildPossible="false"` in
    /// XML: nothing that needs this ODF can be built, even if the player has
    /// it. `-2` withholds the ODF but keeps this true ("if somehow I already
    /// existed, you could build anything dependent on me", tech1.tt).
    /// Default true.
    pub dependency_build_possible: bool,
    pub requirements: Vec<Requirement>,
    pub custom_eval: Option<TechExpression>,
}

impl TechEntry {
    /// ODFs this entry directly needs owned (`Have` conditions that are not
    /// `must_not`), in file order, without duplicates. For a `.tt` entry that
    /// is exactly its prerequisite list.
    pub fn prerequisites(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for c in self.requirements.iter().flat_map(|r| &r.conditions) {
            if let Condition::Have { odf, must_not: false } = c
                && !out.contains(&odf.as_str())
            {
                out.push(odf);
            }
        }
        out
    }
}

/// What a player has, as the tech tree asks it. The sim implements this over
/// its entities; [`Owned`] is a plain value for tests and the AI's planning.
pub trait TechState {
    /// How many of this ODF stem the player has.
    fn count(&self, odf: &str) -> u32;
    /// Count against a capacity list. Replacement can project the holdings
    /// after its source retires while other requirements see the live state.
    fn capacity_count(&self, odf: &str) -> u32 { self.count(odf) }
    /// In-progress builds counted by a capacity list that includes construction.
    fn construction_count(&self, _odf: &str) -> u32 { 0 }
    /// The player's race (lower-case, e.g. `borg`, `unitedfederation`).
    fn race(&self) -> &str;
    /// Whether the player has an ally of this race.
    fn has_ally(&self, race: &str) -> bool;
    /// A2FO MODULE counts completed instances of the exact ODF.
    fn module_count(&self, odf: &str) -> u32 { self.count(odf) }
    fn module_race(&self) -> &str { self.race() }
    fn has_module_peer(&self, requirement: &TeamRequirement) -> bool { self.has_other_team(requirement) }
    /// Whether one live other team meets the full requirement.
    fn has_other_team(&self, requirement: &TeamRequirement) -> bool {
        requirement.ally && requirement.objects.is_empty()
            && requirement.race.as_deref().is_some_and(|race| self.has_ally(race))
    }
}

fn owned_for_cap(state: &dyn TechState, odf: &str, count_constructions: bool) -> i64 {
    i64::from(state.capacity_count(odf)) + if count_constructions { i64::from(state.construction_count(odf)) } else { 0 }
}

/// A [`TechState`] held as plain data.
#[derive(Debug, Clone, Default)]
pub struct Owned {
    pub race: String,
    pub allies: BTreeSet<String>,
    counts: BTreeMap<String, u32>,
}

impl Owned {
    pub fn new(race: &str) -> Owned {
        Owned { race: race.to_ascii_lowercase(), ..Default::default() }
    }

    /// Own `n` more of `odf`.
    pub fn with(mut self, odf: &str, n: u32) -> Owned {
        *self.counts.entry(stem(odf)).or_default() += n;
        self
    }

    pub fn with_ally(mut self, race: &str) -> Owned {
        self.allies.insert(race.to_ascii_lowercase());
        self
    }
}

impl TechState for Owned {
    fn count(&self, odf: &str) -> u32 {
        self.counts.get(odf).copied().unwrap_or(0)
    }
    fn race(&self) -> &str {
        &self.race
    }
    fn has_ally(&self, race: &str) -> bool {
        self.allies.contains(race)
    }
}

/// Why a requirement is not met.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unmet {
    /// Needs this ODF.
    Missing(String),
    /// Needs this ODF, which the tree marks as never obtainable by building
    /// (`-1`, `dependencyBuildPossible="false"`).
    Unobtainable(String),
    /// Must not have this ODF.
    Forbidden(String),
    /// Needs an ally of this race.
    NoAlly(String),
    /// Needs an enemy of this race with the required holdings.
    NoEnemy(String),
    /// Only this race can build it.
    WrongRace(String),
    /// A capacity list is full.
    CapacityFull(String),
    /// Unique research already done.
    AlreadyResearched,
}

/// Whether an ODF may be built now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    Available,
    /// `-1` / `buildPossible="false"`.
    Withheld,
    /// The tree has no entry for it.
    NotListed,
    /// Requirements fail. `unmet` lists every failing condition of the
    /// ungrouped requirements and, when no group holds, of every group.
    /// `hidden`: a failing requirement asked the button to be hidden.
    Locked { unmet: Vec<Unmet>, hidden: bool },
}

impl Availability {
    pub fn is_available(&self) -> bool {
        matches!(self, Availability::Available)
    }
}

/// One slot of a builder's build list with its current availability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildOption {
    pub def: crate::DefRef,
    pub availability: Availability,
}

/// A parsed tech tree: entries by ODF stem and capacity lists by name.
#[derive(Debug, Clone, Default)]
pub struct TechTree {
    pub name: String,
    entries: BTreeMap<String, TechEntry>,
    caps: BTreeMap<String, CapacityList>,
    module_technologies: BTreeMap<String, module_technology::ModuleTechnology>,
    files: Vec<String>,
    sources: BTreeMap<String, TtSource>,
}

/// Which reader rules a tech tree load follows.
#[derive(Debug, Clone, Copy, Default)]
struct ReaderRules {
    /// The Fleet Operations 4 hook's XML reader: booleans as numbers or
    /// `true`/`false`, `race` read only on `<requirement>`. Fleet Operations 4
    /// and Roots, which runs the same reader (hook, static).
    fo4_xml: bool,
    /// The Fleet Operations 4 `.tt` rule: a repeated row adds its group to
    /// the earlier ones. Fleet Operations 4 only (Roots not traced).
    fo4_tt: bool,
}

impl ReaderRules {
    fn of(profile: Profile) -> ReaderRules {
        ReaderRules { fo4_xml: TechTree::fleet_ops_reader(profile), fo4_tt: profile == Profile::FleetOps4 }
    }
}

/// Where a tech tree entry's winning line is (CON-36 provenance for `why`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TtSource {
    /// The file name as included.
    pub file: String,
    /// Which copy of that file: 0 is the one the game sees, 1 the one it
    /// hides (a self-include), and so on.
    pub version: usize,
    /// 1-based line.
    pub line: usize,
}

impl TechTree {
    /// Load a `.tt` (with its `#include`s) or `.xml` by file name; `load`
    /// maps a name (as written, e.g. `tech1.tt`) to its text. Missing
    /// includes, include loops and malformed lines are warnings; only one
    /// copy of each file exists here, so a file's include of its own name
    /// finds nothing and is dropped. [`load_layered`](TechTree::load_layered)
    /// is the layered form, where a loop is an error.
    pub fn load(name: &str, load: &mut dyn FnMut(&str) -> Option<String>) -> (TechTree, Vec<Warning>) {
        let (tree, warnings, _) = Self::load_inner(name, &mut |n, v| if v == 0 { load(n) } else { None }, ReaderRules::default());
        (tree, warnings)
    }

    /// Load over layered files (D11). `load(name, version)` returns the
    /// `version`-th copy of `name` counting down from the highest-priority
    /// layer (0 = the copy normally seen). A file including its own name
    /// inherits the copy below it, as ODFs do. Include cycles and malformed
    /// XML are errors.
    pub fn load_layered(name: &str, load: &mut dyn FnMut(&str, usize) -> Option<String>) -> Result<(TechTree, Vec<Warning>), String> {
        match Self::load_inner(name, load, ReaderRules::default()) {
            (_, _, Some(ContentError::IncludeCycle(chain))) => Err(chain),
            (_, _, Some(error)) => Err(error.to_string()),
            (tree, warnings, None) => Ok((tree, warnings)),
        }
    }

    /// Whether `profile` reads XML tech trees with the Fleet Operations 4
    /// hook's reader: Fleet Operations 4 and Roots, which runs the same
    /// reader (hook, static).
    pub fn fleet_ops_reader(profile: Profile) -> bool {
        profile.is_fleet_ops4_family()
    }

    /// Drop each requirement `<obj>` of an XML entry that `known` does not
    /// name as a class, as the Fleet Operations 4 and Roots reader does: an
    /// ODF name that resolves to no class is not added to its requirement
    /// (hook, static). Other readers keep it as a condition no one can meet.
    /// Returns how many were dropped.
    pub fn drop_unknown_requirement_objects(&mut self, known: impl Fn(&str) -> bool) -> usize {
        let mut dropped = 0;
        for entry in self.entries.values_mut() {
            let from_tt = self.sources.get(&entry.odf).is_some_and(|source| !source.file.to_ascii_lowercase().ends_with(".xml"));
            if from_tt {
                continue;
            }
            for requirement in &mut entry.requirements {
                let before = requirement.conditions.len();
                requirement.conditions.retain(|c| !matches!(c, Condition::Have { odf, .. } if !known(odf)));
                dropped += before - requirement.conditions.len();
            }
        }
        dropped
    }

    fn load_inner(
        name: &str, load: &mut dyn FnMut(&str, usize) -> Option<String>, rules: ReaderRules,
    ) -> (TechTree, Vec<Warning>, Option<ContentError>) {
        let mut tree = TechTree { name: name.to_owned(), ..Default::default() };
        let mut warnings = Vec::new();
        let mut failure = None;
        match load(name, 0) {
            Some(text) => {
                let mut stack = vec![(tech_file_key(name), 0)];
                apply_file(name, 0, &text, load, &mut tree, &mut stack, &mut warnings, &mut failure, rules);
            }
            None => warnings.push(Warning::new(name, "not found")),
        }
        tree.finish(&mut warnings);
        (tree, warnings, failure)
    }

    /// The file, layer copy and line that set `odf`'s entry.
    pub fn source(&self, odf: &str) -> Option<&TtSource> {
        self.sources.get(&stem(odf))
    }

    /// Return the same layer and path used by the reader, including when
    /// an Armada I addon includes the stock file of the same name.
    pub fn locate(vfs: &sta_vfs::Vfs, dir: &str, base: &str, version: usize) -> Option<(String, String)> {
        let (layer, path, _) = Self::source_copy(vfs, Profile::detect(vfs), dir, base, version)?;
        Some((layer.to_owned(), path))
    }

    /// Armada I mods commonly place loose trees in addon/ while the ZFS
    /// supplies techtree/. Rank by mount first so a parent's loose file
    /// cannot mask the active mod. Preserve each path's whiteout boundary.
    fn source_copy<'a>(
        vfs: &'a sta_vfs::Vfs, profile: Profile, dir: &str, base: &str, version: usize,
    ) -> Option<(&'a str, String, &'a sta_vfs::Source)> {
        if profile == Profile::Sta1Classic && base.to_ascii_lowercase().ends_with(".tt") {
            let mut copies = Vec::new();
            for path in [format!("addon/{base}"), format!("techtree/{base}"), base.to_owned()] {
                for (layer, source) in vfs.resolve_all(&path) {
                    copies.push((vfs.layer_index(layer)?, layer, path.clone(), source));
                }
            }
            copies.sort_by_key(|copy| copy.0);
            return copies.into_iter().nth(version).map(|(_, layer, path, source)| (layer, path, source));
        }
        for path in [format!("{dir}{base}"), format!("techtree/{base}"), base.to_owned()] {
            let all = vfs.resolve_all(&path);
            if !all.is_empty() {
                let (layer, source) = *all.get(version)?;
                return Some((layer, path, source));
            }
        }
        None
    }

    /// Find a named tree in the highest-priority mount. Within a mount
    /// XML takes precedence, then Armada I addon overrides, then stock TT.
    pub fn find(vfs: &sta_vfs::Vfs, stem: &str) -> Option<String> {
        Self::find_for_profile(vfs, stem, Profile::detect(vfs))
    }

    fn find_for_profile(vfs: &sta_vfs::Vfs, stem: &str, profile: Profile) -> Option<String> {
        let s = stem.to_ascii_lowercase();
        let addon = (profile == Profile::Sta1Classic).then(|| format!("addon/{s}.tt"));
        [Some(format!("techtree/{s}.xml")), addon, Some(format!("techtree/{s}.tt")), Some(format!("{s}.tt"))]
            .into_iter().flatten()
            .filter_map(|p| vfs.resolve(&p).map(|(layer, _)| (layer, p)))
            .min_by_key(|(layer, _)| *layer)
            .map(|(_, p)| p)
    }

    /// Load the tree [`find`](TechTree::find) names. Armada I TT includes use
    /// the same addon priority as the root. Other includes resolve beside
    /// the including file, then under `techtree/`, then by bare name; a file
    /// that includes its own name inherits the copy in the layer below (D11),
    /// and an include cycle refuses the whole tree. Malformed XML is fatal
    /// except for the later hook's interrupted object rule (see #2444).
    /// `None` means no such tree is mounted.
    pub fn from_vfs(vfs: &sta_vfs::Vfs, stem: &str) -> crate::Result<Option<(TechTree, Vec<Warning>)>> {
        Self::from_vfs_for_profile(vfs, stem, Profile::detect(vfs))
    }

    pub(crate) fn from_vfs_for_profile(
        vfs: &sta_vfs::Vfs, stem: &str, profile: Profile,
    ) -> crate::Result<Option<(TechTree, Vec<Warning>)>> {
        let Some(path) = Self::find_for_profile(vfs, stem, profile) else { return Ok(None) };
        Self::from_vfs_path(vfs, &path, profile)
    }

    /// A map or tech level explicitly selected a file. Resolve only that
    /// filename, keeping the regular layered include rules.
    pub(crate) fn from_vfs_file(
        vfs: &sta_vfs::Vfs, file: &str, profile: Profile,
    ) -> crate::Result<Option<(TechTree, Vec<Warning>)>> {
        let Some((_, path, _)) = Self::source_copy(vfs, profile, "techtree/", file, 0) else { return Ok(None) };
        Self::from_vfs_path(vfs, &path, profile)
    }

    fn from_vfs_path(
        vfs: &sta_vfs::Vfs, path: &str, profile: Profile,
    ) -> crate::Result<Option<(TechTree, Vec<Warning>)>> {
        let (dir, name) = match path.rsplit_once('/') {
            Some((d, n)) => (format!("{d}/"), n.to_owned()),
            None => (String::new(), path.to_owned()),
        };
        let mut load = |n: &str, version: usize| {
            let base = n.rsplit(['/', '\\']).next()?;
            let (layer, _, source) = Self::source_copy(vfs, profile, &dir, base, version)?;
            let bytes = vfs.read_from(vfs.layer_index(layer)?, source).ok()?;
            Some(crate::strings::decode_text(&bytes))
        };
        let (tree, warnings, failure) = Self::load_inner(&name, &mut load, ReaderRules::of(profile));
        match failure {
            Some(error) => Err(error),
            None => Ok(Some((tree, warnings))),
        }
    }

    /// Parse one `.tt` or `.xml` text with no includes available.
    pub fn parse(name: &str, text: &str) -> (TechTree, Vec<Warning>) {
        let mut first = Some(text.to_owned());
        Self::load(name, &mut |n| if n == name { first.take() } else { None })
    }

    /// File names that contributed, the root first.
    pub fn files(&self) -> &[String] {
        &self.files
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entry for an ODF (name with or without `.odf`, any case).
    pub fn entry(&self, odf: &str) -> Option<&TechEntry> {
        self.entries.get(&stem(odf))
    }

    /// Whether the tree names `odf` at all: as an entry, in a requirement of any entry or in a capacity list. The
    /// Fleet Operations 4 and Roots readers make an item for every class a tree file names (read from the hooks,
    /// static).
    pub fn names(&self, odf: &str) -> bool {
        let me = stem(odf);
        self.entries.contains_key(&me)
            || self.entries.values().flat_map(|e| &e.requirements).flat_map(|r| &r.conditions).any(|c| match c {
                Condition::Have { odf, .. } => *odf == me,
                Condition::OtherTeam(team) => team.objects.iter().any(|(odf, _)| *odf == me),
                Condition::Race(_) | Condition::Unique { .. } | Condition::CapList { .. } => false,
            })
            || self.caps.values().any(|list| list.members.iter().any(|(odf, _)| *odf == me))
    }

    /// The stock engine's `Possible` for `odf`: the tree lists it, it is not withheld (`-1`, `-2`), and nothing it
    /// needs, however far back, is marked `-1` (that mark makes everything depending on it impossible too).
    /// Research and the other requirements do not enter (read from the executable, static). An item the tree does
    /// not list is not possible.
    pub fn possible(&self, odf: &str) -> bool {
        self.entry(odf).is_some_and(|e| !e.withheld)
            && !self.prerequisites_deep(odf).iter().any(|p| self.entry(p).is_some_and(|e| !e.dependency_build_possible))
    }

    /// Whether a requirement of `odf`'s entry flagged `buttonHideUnavailable` is unmet for `state`. Each flagged
    /// requirement is asked on its own, whatever the entry's logic groups make of the others (read from the Fleet
    /// Operations 4 and Roots hooks, static). False for an unlisted ODF.
    pub fn hidden_by_unmet_requirement(&self, odf: &str, state: &dyn TechState) -> bool {
        let me = stem(odf);
        self.entries.get(&me).is_some_and(|entry| {
            entry.requirements.iter().any(|r| r.hide_unavailable && !self.unmet_of(r, &me, state, true).is_empty())
        })
    }

    /// Entries sorted by ODF stem.
    pub fn entries(&self) -> impl Iterator<Item = &TechEntry> {
        self.entries.values()
    }

    pub(crate) fn module_missing(&self, label: &str, db: &ContentDb, state: &dyn TechState) -> Option<String> {
        self.module_technologies.get(label).map_or_else(|| Some(label.to_owned()), |gate| gate.missing(db, state, label))
    }

    pub(crate) fn has_module_technology(&self, label: &str) -> bool {
        self.module_technologies.contains_key(label)
    }

    pub(crate) fn has_module_technologies(&self) -> bool {
        !self.module_technologies.is_empty()
    }

    pub(crate) fn module_rules_text(&self, label: &str) -> Option<String> {
        self.module_technologies.get(label).map(module_technology::ModuleTechnology::rules_text)
    }

    pub fn capacity_list(&self, name: &str) -> Option<&CapacityList> {
        self.caps.get(&name.to_ascii_lowercase())
    }

    pub fn capacity_lists(&self) -> impl Iterator<Item = &CapacityList> {
        self.caps.values()
    }

    /// ODFs `odf` directly needs owned (see [`TechEntry::prerequisites`]).
    pub fn prerequisites(&self, odf: &str) -> Vec<&str> {
        self.entry(odf).map(TechEntry::prerequisites).unwrap_or_default()
    }

    /// Every ODF that must exist, directly or through other prerequisites,
    /// before `odf` is buildable, nearest first, without duplicates. Follows
    /// `Have` conditions only, so alternatives (XML groups) are all listed.
    pub fn prerequisites_deep(&self, odf: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut queue = std::collections::VecDeque::from([stem(odf)]);
        let mut seen = BTreeSet::from([stem(odf)]);
        while let Some(n) = queue.pop_front() {
            for p in self.prerequisites(&n) {
                if seen.insert(p.to_owned()) {
                    out.push(p.to_owned());
                    queue.push_back(p.to_owned());
                }
            }
        }
        out
    }

    /// Whether `odf` may be built by a player in `state`.
    pub fn availability(&self, odf: &str, state: &dyn TechState) -> Availability {
        self.availability_with_capacity(odf, state, true)
    }

    fn availability_with_capacity(&self, odf: &str, state: &dyn TechState, check_capacity: bool) -> Availability {
        let me = stem(odf);
        let Some(entry) = self.entries.get(&me) else { return Availability::NotListed };
        if entry.withheld {
            return Availability::Withheld;
        }
        let mut unmet = Vec::new();
        let mut hidden = false;
        let has_groups = entry.requirements.iter().any(|r| !r.groups.is_empty());
        let mut groups: BTreeMap<u32, Vec<Unmet>> = BTreeMap::new();
        let mut results = BTreeMap::new();
        for requirement in &entry.requirements {
            if has_groups && requirement.groups.is_empty() {
                continue;
            }
            let missing = self.unmet_of(requirement, &me, state, check_capacity);
            if !has_groups && entry.custom_eval.is_none() && missing.is_empty() {
                return Availability::Available;
            }
            if entry.custom_eval.is_some() && let Some(id) = requirement.id {
                results.entry(id).or_insert(missing.is_empty());
            }
            hidden |= requirement.hide_unavailable && !missing.is_empty();
            for &group in &requirement.groups {
                groups.entry(group).or_default().extend(missing.iter().cloned());
            }
            unmet.extend(missing);
        }
        if groups.values().any(Vec::is_empty) {
            return Availability::Available;
        }
        if !has_groups && let Some(expression) = &entry.custom_eval {
            if expression.evaluate(|id| results.get(&id).copied().unwrap_or(false)) {
                return Availability::Available;
            }
            if unmet.is_empty() {
                unmet.push(Unmet::Unobtainable(me));
            }
        }
        unmet.dedup();
        if unmet.is_empty() {
            Availability::Available
        } else {
            Availability::Locked { unmet, hidden }
        }
    }

    /// Whether this tree was read from a text (`.tt`) file. In a text tree an
    /// item the tree does not list keeps its build cell, empty, at its position
    /// (read from the executable, static, Armada I and II).
    pub fn is_text(&self) -> bool {
        self.name.to_ascii_lowercase().ends_with(".tt")
    }

    /// Whether `odf` may be built by `builder` (a unit ODF of `db`) for a
    /// player in `state`; `ai` says the player is computer-controlled (a cap
    /// file's `affectsAI = 0` exempts it). This is
    /// [`availability`](TechTree::availability) plus the unit's own fleet cap.
    /// An item the tree does not list stays [`NotListed`](Availability::NotListed)
    /// for every player, AI seats included, whatever the builder's slots carry:
    /// no game offers it (an empty button, no hotkey; read from the executables
    /// and hooks, static). Both the sim's gate and the HUD's build page ask this,
    /// so they agree. The builder takes no part in the rule.
    pub fn availability_for_builder(&self, db: &ContentDb, odf: &str, _builder: &str, state: &dyn TechState, ai: bool) -> Availability {
        self.availability_with_fleet_cap(db, odf, state, ai, true)
    }

    /// The AI's runtime build gate. Armada II AIPs can skip the technology check
    /// when choosing their requested units (read from the executable, static).
    /// The caller still enforces the producer's build list and the order's cost.
    pub fn allows_ai_build(&self, db: &ContentDb, odf: &str, builder: &str, state: &dyn TechState, plan_race: Option<&str>) -> bool {
        self.availability_for_builder(db, odf, builder, state, true).is_available()
            || plan_race.is_some_and(|race| {
                let name = stem(odf);
                !name.starts_with("edit_") && db.instant_action_skips_tech(race, &name)
                    && self.capacity_available_for(db, &name, state, true)
            })
    }

    /// The replacement tech test, with capacity handled separately against
    /// projected post-replacement holdings.
    pub fn availability_for_builder_without_capacity(&self, db: &ContentDb, odf: &str, _builder: &str, state: &dyn TechState, ai: bool) -> Availability {
        self.availability_with_fleet_cap(db, odf, state, ai, false)
    }

    fn availability_with_fleet_cap(&self, db: &ContentDb, odf: &str, state: &dyn TechState, ai: bool, check_capacity: bool) -> Availability {
        let a = self.availability_with_capacity(odf, state, check_capacity);
        // SIM-44: the unit's own `fleetCapFile`, where no XML list of that name governs it.
        if check_capacity && a == Availability::Available
            && let Some(cap) = db.key(&stem(odf)).and_then(|k| db.unit(k)).and_then(|u| u.fleet_cap.as_deref())
            && !self.caps.contains_key(&cap.name)
            && !cap.fleet_cap_allows(state, &stem(odf), ai)
        {
            return Availability::Locked { unmet: vec![Unmet::CapacityFull(cap.name.clone())], hidden: false };
        }
        a
    }

    /// The class's own `fleetCapFile` where it governs the class: no XML list of that name does.
    pub fn own_fleet_cap<'a>(&self, def: &'a crate::UnitDef) -> Option<&'a CapacityList> {
        def.fleet_cap.as_deref().filter(|cap| !self.caps.contains_key(&cap.name))
    }

    /// Check only named capacity lists for a replacement candidate. A
    /// grouped requirement passes if any group has capacity available.
    /// `ai`: the player is AI-controlled (a cap file's `affectsAI = 0` refuses it).
    pub fn capacity_available_for(&self, db: &ContentDb, odf: &str, state: &dyn TechState, ai: bool) -> bool {
        let me = stem(odf);
        let full = |condition: &&Condition| match condition {
            Condition::CapList { name, context } => self.caps.get(name)
                .is_some_and(|list| !list.allows(state, context.as_deref().unwrap_or(&me))),
            _ => false,
        };
        if let Some(entry) = self.entries.get(&me) {
            let has_groups = entry.requirements.iter().any(|r| !r.groups.is_empty());
            let mut groups: BTreeMap<u32, bool> = BTreeMap::new();
            let mut results = BTreeMap::new();
            let mut ungrouped_available = entry.requirements.is_empty();
            for requirement in &entry.requirements {
                let missing = requirement.conditions.iter().filter(full).count();
                let condition_count = requirement.conditions.iter().filter(|c| !matches!(c, Condition::Race(_))).count();
                let blocked = if requirement.minimum_conditions == 0 {
                    missing > 0
                } else {
                    condition_count > 0 && ((condition_count - missing) as i64) < requirement.minimum_conditions
                };
                ungrouped_available |= requirement.groups.is_empty() && !blocked;
                if entry.custom_eval.is_some() && let Some(id) = requirement.id {
                    results.entry(id).or_insert(!blocked);
                }
                for &group in &requirement.groups {
                    *groups.entry(group).or_insert(false) |= blocked;
                }
            }
            let available = if has_groups {
                groups.values().any(|blocked| !blocked)
            } else if let Some(expression) = &entry.custom_eval {
                expression.evaluate(|id| results.get(&id).copied().unwrap_or(false))
            } else {
                ungrouped_available
            };
            if !available {
                return false;
            }
        }
        if let Some(cap) = db.key(&me).and_then(|k| db.unit(k)).and_then(|u| u.fleet_cap.as_deref())
            && !self.caps.contains_key(&cap.name)
        {
            return cap.fleet_cap_allows(state, &me, ai);
        }
        true
    }

    /// A builder's build list, in button order, each with its availability
    /// (see [`availability_for_builder`](TechTree::availability_for_builder)).
    /// `builder` is a unit ODF (any case, `.odf` optional) of `db`; an
    /// unknown builder has an empty list.
    pub fn build_options(&self, db: &ContentDb, builder: &str, state: &dyn TechState, ai: bool) -> Vec<BuildOption> {
        let Some(unit) = db.key(&stem(builder)).and_then(|k| db.unit(k)) else { return Vec::new() };
        unit.build
            .list
            .iter()
            .map(|d| BuildOption { def: d.clone(), availability: self.availability_for_builder(db, &d.odf, builder, state, ai) })
            .collect()
    }

    /// Entries and prerequisites that name no definition of `db`, as
    /// warnings (cap lists and race/ally names are not ODFs and skipped).
    pub fn check_against(&self, db: &ContentDb) -> Vec<Warning> {
        let mut out = Vec::new();
        for e in self.entries.values() {
            if db.key(&e.odf).is_none() {
                out.push(Warning::new(&e.odf, "tech tree entry has no definition"));
            }
            for p in e.prerequisites() {
                if db.key(p).is_none() {
                    out.push(Warning::new(&e.odf, format!("prerequisite {p} has no definition")));
                }
            }
        }
        out
    }

    fn unmet_of(&self, r: &Requirement, me: &str, state: &dyn TechState, check_capacity: bool) -> Vec<Unmet> {
        let mut out = Vec::new();
        let mut conditions = 0i64;
        let mut wrong_race = false;
        for c in &r.conditions {
            if !matches!(c, Condition::Race(_)) { conditions += 1; }
            match c {
                Condition::Have { odf, must_not } => {
                    let has = state.count(odf) > 0;
                    if !*must_not && self.entries.get(odf).is_some_and(|e| !e.dependency_build_possible) {
                        out.push(Unmet::Unobtainable(odf.clone()));
                    } else if *must_not && has {
                        out.push(Unmet::Forbidden(odf.clone()));
                    } else if !*must_not && !has {
                        out.push(Unmet::Missing(odf.clone()));
                    }
                }
                Condition::OtherTeam(requirement) => {
                    if !state.has_other_team(requirement) {
                        let race = requirement.race.clone().unwrap_or_default();
                        out.push(if requirement.ally { Unmet::NoAlly(race) } else { Unmet::NoEnemy(race) });
                    }
                }
                Condition::Race(race) => {
                    if state.race() != race {
                        wrong_race = true;
                        out.push(Unmet::WrongRace(race.clone()));
                    }
                }
                Condition::Unique { max, count_constructions, .. } => {
                    if owned_for_cap(state, me, *count_constructions) >= *max {
                        out.push(Unmet::AlreadyResearched);
                    }
                }
                Condition::CapList { name, context } => {
                    if !check_capacity { continue; }
                    // An undefined list was warned about at load; it imposes no limit.
                    if let Some(list) = self.caps.get(name)
                        && !list.allows(state, context.as_deref().unwrap_or(me))
                    {
                        out.push(Unmet::CapacityFull(name.clone()));
                    }
                }
            }
        }
        if !wrong_race && r.minimum_conditions != 0 && (conditions == 0 || conditions - out.len() as i64 >= r.minimum_conditions) {
            out.clear();
        } else if !wrong_race && r.minimum_conditions > conditions && out.is_empty() {
            out.push(Unmet::Unobtainable(me.to_owned()));
        }
        out
    }

    fn finish(&mut self, warnings: &mut Vec<Warning>) {
        let mut missing = BTreeSet::new();
        for e in self.entries.values() {
            for c in e.requirements.iter().flat_map(|r| &r.conditions) {
                if let Condition::CapList { name: n, .. } = c
                    && !self.caps.contains_key(n)
                {
                    missing.insert((e.odf.clone(), n.clone()));
                }
            }
        }
        for (odf, n) in missing {
            warnings.push(Warning::new(odf, format!("capacity list {n} is not defined")));
        }
    }
}

// ---------------------------------------------------------------- .tt

/// Remove TT comments in source order, keeping line numbers for diagnostics.
/// A hash starts a line comment even after a prerequisite (guide p. 85).
/// Only a leading include directive and its delimited path need special care.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut block = false;
    for line in text.split_inclusive('\n') {
        let start = out.len();
        let mut include = false;
        let mut chars = line.trim_end_matches('\n').chars();
        while let Some(c) = chars.next() {
            if block {
                if c == '*' && chars.as_str().starts_with('/') {
                    chars.next();
                    block = false;
                }
                continue;
            }
            match c {
                '/' if chars.as_str().starts_with('/') => break,
                '/' if chars.as_str().starts_with('*') => {
                    chars.next();
                    block = true;
                    out.push(' ');
                }
                '#' => {
                    if !out[start..].trim().is_empty() || !chars.as_str().trim_start()
                        .strip_prefix("include").is_some_and(|tail| tail.starts_with(|c: char| c.is_whitespace() || matches!(c, '"' | '<')))
                    {
                        break;
                    }
                    include = true;
                    out.push('#');
                }
                '"' | '<' if include => {
                    let end = if c == '<' { '>' } else { '"' };
                    out.push(c);
                    for ch in chars.by_ref() {
                        out.push(ch);
                        if ch == end { break; }
                    }
                }
                _ => out.push(c),
            }
        }
        if line.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn apply_tt(
    name: &str,
    version: usize,
    text: &str,
    load: &mut dyn FnMut(&str, usize) -> Option<String>,
    tree: &mut TechTree,
    stack: &mut Vec<(String, usize)>,
    warnings: &mut Vec<Warning>,
    failure: &mut Option<ContentError>,
    rules: ReaderRules,
) {
    tree.files.push(name.to_owned());
    let text = strip_comments(text);
    let mut own: BTreeSet<String> = BTreeSet::new();
    let own_key = name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_lowercase();
    for (line_no, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            let rest = rest.trim_start();
            if let Some(inc) = rest.strip_prefix("include") {
                let inc = inc.trim().trim_matches(|c| c == '"' || c == '<' || c == '>');
                let target = if tech_file_key(inc) == own_key { version + 1 } else { 0 };
                apply_include(name, inc, target, load, tree, stack, warnings, failure, rules);
            }
            // Any other `#` line is a comment.
            continue;
        }
        let mut tok = line.split_whitespace();
        let (Some(odf), Some(n)) = (tok.next(), tok.next()) else {
            warnings.push(Warning::new(name, format!("unrecognised line: {line}")));
            continue;
        };
        let Ok(n) = n.parse::<i64>() else {
            warnings.push(Warning::new(name, format!("unrecognised line: {line}")));
            continue;
        };
        let deps: Vec<String> = tok.map(stem).collect();
        let key = stem(odf);
        if n > 0 && deps.len() != n as usize {
            warnings.push(Warning::new(name, format!("{key}: says {n} prerequisites, lists {}", deps.len())));
        }
        if n <= 0 && !deps.is_empty() {
            warnings.push(Warning::new(name, format!("{key}: lists prerequisites but says {n}")));
        }
        if !rules.fo4_tt && !own.insert(key.clone()) {
            warnings.push(Warning::new(name, format!("{key}: listed twice, the later line wins")));
        }
        let mut requirements = if n > 0 && !deps.is_empty() {
            vec![Requirement {
                conditions: deps.into_iter().map(|odf| Condition::Have { odf, must_not: false }).collect(),
                ..Default::default()
            }]
        } else {
            Vec::new()
        };
        tree.sources.insert(key.clone(), TtSource { file: name.to_owned(), version, line: line_no + 1 });
        if rules.fo4_tt && let Some(previous) = tree.entries.get_mut(&key) {
            // Fleet Ops 4 keeps earlier alternatives when a later row adds a
            // group. Retain STA64's existing withholding flags.
            previous.withheld = n < 0;
            previous.dependency_build_possible = n != -1;
            previous.requirements.append(&mut requirements);
            continue;
        }
        tree.entries.insert(
            key.clone(),
            TechEntry { odf: key, withheld: n < 0, dependency_build_possible: n != -1, requirements, custom_eval: None },
        );
    }
}

fn tech_file_key(name: &str) -> String {
    name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_lowercase()
}

#[allow(clippy::too_many_arguments)]
fn apply_file(
    name: &str, version: usize, text: &str, load: &mut dyn FnMut(&str, usize) -> Option<String>,
    tree: &mut TechTree, stack: &mut Vec<(String, usize)>, warnings: &mut Vec<Warning>,
    failure: &mut Option<ContentError>,
    rules: ReaderRules,
) {
    if name.to_ascii_lowercase().ends_with(".xml") {
        tree.files.push(name.to_owned());
        parse_xml(name, version, text, load, tree, stack, warnings, failure, rules);
    } else {
        apply_tt(name, version, text, load, tree, stack, warnings, failure, rules);
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_include(
    from: &str, name: &str, version: usize, load: &mut dyn FnMut(&str, usize) -> Option<String>,
    tree: &mut TechTree, stack: &mut Vec<(String, usize)>, warnings: &mut Vec<Warning>,
    failure: &mut Option<ContentError>,
    rules: ReaderRules,
) {
    let key = tech_file_key(name);
    if stack.contains(&(key.clone(), version)) {
        let chain = stack.iter().map(|(name, _)| name.as_str()).chain([key.as_str()]).collect::<Vec<_>>().join(" -> ");
        warnings.push(Warning::new(from, format!("include loop: {chain}")));
        failure.get_or_insert(ContentError::IncludeCycle(chain));
        return;
    }
    if let Some(text) = load(name, version) {
        stack.push((key, version));
        apply_file(name, version, &text, load, tree, stack, warnings, failure, rules);
        stack.pop();
    } else if version == 0 {
        warnings.push(Warning::new(from, format!("include not found: {name}")));
    }
}

// ---------------------------------------------------------------- .xml

/// A parsed XML element: just what the tech tree files use.
#[derive(Debug, Default)]
struct Node {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
    text: String,
}

impl Node {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    fn flag(&self, name: &str, default: bool, fleet_ops_4: bool) -> bool {
        let Some(value) = self.attr(name).map(str::trim) else { return default };
        if fleet_ops_4 && let Ok(number) = value.parse::<f64>() && number.is_finite() {
            return number != 0.0;
        }
        if value.eq_ignore_ascii_case("true") || value == "1" { return true; }
        if value.eq_ignore_ascii_case("false") || value == "0" { return false; }
        default
    }
}

struct Xml<'a> {
    s: &'a str,
    i: usize,
    /// An unclosed ODF value on a direct object of the tree, not a
    /// general XML recovery switch.
    unclosed_object: bool,
}

type XmlResult<T> = std::result::Result<T, String>;

impl<'a> Xml<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.i..]
    }

    fn line(&self) -> usize {
        self.s[..self.i].bytes().filter(|b| *b == b'\n').count() + 1
    }

    fn err<T>(&self, what: &str) -> XmlResult<T> {
        Err(format!("line {}: {what}", self.line()))
    }

    fn skip_ws(&mut self) {
        let t = self.rest().trim_start();
        self.i = self.s.len() - t.len();
    }

    /// Skips comments, `<?…?>` and `<!DOCTYPE …>` at the cursor.
    fn skip_misc(&mut self) -> XmlResult<()> {
        loop {
            self.skip_ws();
            let r = self.rest();
            let end = if r.starts_with("<!--") {
                "-->"
            } else if r.starts_with("<?") {
                "?>"
            } else if r.starts_with("<!DOCTYPE") {
                self.skip_doctype()?;
                continue;
            } else if r.starts_with("<!") && !r.starts_with("<![CDATA[") {
                ">"
            } else {
                return Ok(());
            };
            match r.find(end) {
                Some(j) => self.i += j + end.len(),
                None => return self.err("unterminated comment or declaration"),
            }
        }
    }

    /// Fleet Operations skips the entire declaration, including its internal subset.
    fn skip_doctype(&mut self) -> XmlResult<()> {
        self.i += "<!DOCTYPE".len();
        let mut quote = None;
        let mut brackets = 0usize;
        while let Some(ch) = self.rest().chars().next() {
            if quote.is_none() && self.rest().starts_with("<!--") {
                let Some(end) = self.rest().find("-->") else {
                    return self.err("unterminated comment in DOCTYPE");
                };
                self.i += end + "-->".len();
                continue;
            }
            self.i += ch.len_utf8();
            if let Some(delimiter) = quote {
                if ch == delimiter {
                    quote = None;
                }
                continue;
            }
            match ch {
                '\'' | '"' => quote = Some(ch),
                '[' => brackets += 1,
                ']' => brackets = brackets.saturating_sub(1),
                '>' if brackets == 0 => return Ok(()),
                _ => {}
            }
        }
        self.err("unterminated DOCTYPE")
    }

    fn name(&mut self) -> XmlResult<String> {
        let r = self.rest();
        let n = r.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | ':' | '.'))).unwrap_or(r.len());
        if n == 0 {
            return self.err("expected a name");
        }
        self.i += n;
        Ok(r[..n].to_owned())
    }

    fn attribute(&mut self, element: &str) -> XmlResult<(String, String)> {
        let key = self.name()?;
        self.skip_ws();
        if !self.rest().starts_with('=') {
            return self.err(&format!("attribute {key} has no value"));
        }
        self.i += 1;
        self.skip_ws();
        let q = match self.rest().chars().next() {
            Some(c @ ('"' | '\'')) => c,
            _ => return self.err(&format!("attribute {key} is not quoted")),
        };
        self.i += 1;
        let Some(j) = self.rest().find(q) else {
            return self.err(&format!("unterminated attribute {key} on <{element}>"));
        };
        let value = unescape(&self.rest()[..j]);
        self.i += j + 1;
        Ok((key, value))
    }

    fn element(&mut self, node: &mut Node, depth: usize) -> XmlResult<()> {
        if !self.rest().starts_with('<') {
            return self.err("expected an element");
        }
        self.i += 1;
        node.name = self.name()?;
        let mut previous = self.i;
        loop {
            self.skip_ws();
            let r = self.rest();
            if r.starts_with("/>") {
                self.i += 2;
                return Ok(());
            }
            if r.starts_with('>') {
                self.i += 1;
                break;
            }
            let start = self.i;
            match self.attribute(&node.name) {
                Ok(attr) => node.attrs.push(attr),
                Err(error) => {
                    // A literal '<' in a closed value is tolerated by the hook
                    // (measured, #2444). Only revisit it after a parse error.
                    // A missing quote can take the opening quote of a child
                    // attribute, making its value look like the next key.
                    if let Some((key, _)) = node.attrs.last()
                        && let Some((_, nested)) = self.s[previous..start].rsplit_once('<')
                        && nested.contains('=')
                    {
                        self.unclosed_object = depth == 1 && node.name.eq_ignore_ascii_case("object")
                            && key.eq_ignore_ascii_case("ODF")
                            && nested.split_whitespace().next().is_some_and(|tag| tag.eq_ignore_ascii_case("requirement"));
                        self.i = previous;
                        return self.err(&format!("check the closing quote of attribute {key} on <{}> before '<'", node.name));
                    }
                    return Err(error);
                }
            }
            previous = start;
        }
        loop {
            let r = self.rest();
            let Some(j) = r.find('<') else { return self.err(&format!("<{}> is not closed", node.name)) };
            node.text.push_str(&unescape(&r[..j]));
            self.i += j;
            let r = self.rest();
            if r.starts_with("</") {
                self.i += 2;
                let close = self.name()?;
                if close != node.name {
                    return self.err(&format!("</{close}> closes <{}>", node.name));
                }
                self.skip_ws();
                if !self.rest().starts_with('>') {
                    return self.err("malformed closing tag");
                }
                self.i += 1;
                return Ok(());
            }
            if r.starts_with("<![CDATA[") {
                let Some(e) = r.find("]]>") else { return self.err("unterminated CDATA") };
                node.text.push_str(&r[9..e]);
                self.i += e + 3;
            } else if r.starts_with("<!--") || r.starts_with("<?") {
                self.skip_misc()?;
            } else {
                // Publish a child only after its entire subtree closed.
                let mut child = Node::default();
                self.element(&mut child, depth + 1)?;
                node.children.push(child);
            }
        }
    }
}

fn unescape(mut text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    while let Some((before, after)) = text.split_once('&') {
        out.push_str(before);
        text = after;
        if let Some(end) = text.find([';', '&'])
            && text.as_bytes()[end] == b';'
            && let Some(ch) = character_reference(&text[..end])
        {
            out.push(ch);
            text = &text[end + 1..];
        } else {
            out.push('&');
        }
    }
    out.push_str(text);
    out
}

fn character_reference(name: &str) -> Option<char> {
    match name {
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "amp" => Some('&'),
        _ => {
            let number = name.strip_prefix('#')?;
            let (digits, radix) = number
                .strip_prefix(['x', 'X'])
                .map_or((number, 10), |hex| (hex, 16));
            if !digits.chars().all(|ch| ch.is_digit(radix)) {
                return None;
            }
            char::from_u32(u32::from_str_radix(digits, radix).ok()?).filter(|&ch| ch != '\0')
        }
    }
}

fn parse_document(text: &str, rules: ReaderRules, included: bool) -> XmlResult<(Node, Option<String>)> {
    let mut x = Xml { s: text.trim_start_matches('\u{feff}'), i: 0, unclosed_object: false };
    x.skip_misc()?;
    let mut root = Node::default();
    if let Err(error) = x.element(&mut root, 0) {
        // A broken object stops this file. Earlier objects still gate
        // construction and the caller continues after its include
        // (later hook, measured with both content versions, #2444).
        if rules.fo4_xml && x.unclosed_object && root.name == "techtree" && (included || !root.children.is_empty()) {
            return Ok((root, Some(error)));
        }
        return Err(error);
    }
    x.skip_misc()?;
    if !x.rest().is_empty() {
        return x.err("content after the root element");
    }
    Ok((root, None))
}

#[allow(clippy::too_many_arguments)]
fn parse_xml(
    name: &str, version: usize, text: &str, load: &mut dyn FnMut(&str, usize) -> Option<String>,
    tree: &mut TechTree, stack: &mut Vec<(String, usize)>, warnings: &mut Vec<Warning>,
    failure: &mut Option<ContentError>,
    rules: ReaderRules,
) {
    let (root, interruption) = match parse_document(text, rules, stack.len() > 1) {
        Ok(r) => r,
        Err(e) => {
            let warning = Warning::new(name, format!("malformed xml: {e}"));
            failure.get_or_insert_with(|| ContentError::MalformedTechTree(warning.clone()));
            warnings.push(warning);
            return;
        }
    };
    if let Some(error) = interruption {
        warnings.push(Warning::new(name, format!("stopped reading this file at {error}. Only complete earlier entries apply")));
    }
    if root.name != "techtree" {
        let warning = Warning::new(name, format!("root element is <{}>, not <techtree>", root.name));
        failure.get_or_insert_with(|| ContentError::MalformedTechTree(warning.clone()));
        warnings.push(warning);
        return;
    }
    for child in &root.children {
        match child.name.to_ascii_lowercase().as_str() {
            "object" if child.attr("MODULE").is_some() => {
                module_technology::ModuleTechnology::load(name, child, &mut tree.module_technologies, warnings);
            }
            "object" => object(name, child, tree, warnings, rules),
            "capacitylist" => capacity_list(name, child, tree, warnings, rules),
            "include" => {
                if let Some(file) = child.attr("File").map(str::trim).filter(|file| !file.is_empty()) {
                    let target = if tech_file_key(file) == tech_file_key(name) { version + 1 } else { 0 };
                    apply_include(name, file, target, load, tree, stack, warnings, failure, rules);
                }
            }
            "parentinclude" => apply_include(name, name, version + 1, load, tree, stack, warnings, failure, rules),
            other => warnings.push(Warning::new(name, format!("unknown element <{other}>"))),
        }
    }
}

fn int_attr(name: &str, n: &Node, attr: &str, warnings: &mut Vec<Warning>) -> Option<i64> {
    let v = n.attr(attr)?;
    match v.trim().parse::<i64>() {
        Ok(v) => Some(v),
        Err(_) => {
            warnings.push(Warning::new(name, format!("<{}> {attr}=\"{v}\" is not a number", n.name)));
            None
        }
    }
}

fn capacity_list(name: &str, n: &Node, tree: &mut TechTree, warnings: &mut Vec<Warning>, rules: ReaderRules) {
    let Some(list_name) = n.attr("name").map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()) else {
        warnings.push(Warning::new(name, "<capacitylist> without a name"));
        return;
    };
    let mut list = CapacityList {
        name: list_name.clone(),
        max: int_attr(name, n, "maxCapValue", warnings).unwrap_or(1),
        count_constructions: n.flag("countConstructions", true, rules.fo4_xml),
        tooltip: n.attr("tooltip").unwrap_or("").to_owned(),
        tooltip_reached: n.attr("tooltipReached").unwrap_or("").to_owned(),
        tooltip_over: n.attr("tooltipOver").unwrap_or("").to_owned(),
        members: Vec::new(),
        ..CapacityList::default()
    };
    for m in &n.children {
        if !m.name.eq_ignore_ascii_case("obj") {
            warnings.push(Warning::new(name, format!("{list_name}: unknown element <{}>", m.name)));
            continue;
        }
        let odf = stem(&m.text);
        if !odf.is_empty() {
            list.members.push((odf, int_attr(name, m, "capValue", warnings).unwrap_or(1)));
        }
    }
    if tree.caps.insert(list_name.clone(), list).is_some() {
        warnings.push(Warning::new(name, format!("capacity list {list_name} defined twice, the later wins")));
    }
}

fn object(name: &str, n: &Node, tree: &mut TechTree, warnings: &mut Vec<Warning>, rules: ReaderRules) {
    let Some(odf) = n.attr("ODF").map(stem).filter(|s| !s.is_empty()) else {
        warnings.push(Warning::new(name, "<object> without ODF"));
        return;
    };
    let (mut requirements, previous_eval) = match tree.entries.remove(&odf) {
        Some(previous) => {
            warnings.push(Warning::new(name, format!("{odf}: listed twice, combining requirement groups")));
            (previous.requirements, previous.custom_eval)
        }
        None => (Vec::new(), None),
    };
    // The Fleet Operations 4 and Roots XML reader only reads race on
    // <requirement> (hook, static).
    if !rules.fo4_xml && let Some(race) = n.attr("race") {
        requirements.push(Requirement {
            conditions: vec![Condition::Race(race.trim().to_ascii_lowercase())],
            ..Default::default()
        });
    }
    for r in &n.children {
        if !r.name.eq_ignore_ascii_case("requirement") {
            warnings.push(Warning::new(name, format!("{odf}: unknown element <{}>", r.name)));
            continue;
        }
        let mut req = Requirement {
            groups: r.attr("logicGroups").into_iter().flat_map(|value| value.split(','))
                .filter_map(|value| {
                    let group = value.trim().parse::<u32>().ok();
                    if group.is_none() {
                        warnings.push(Warning::new(name, format!("{odf}: invalid logic group {value:?}")));
                    }
                    group
                }).collect(),
            hide_unavailable: r.flag("buttonHideUnavailable", false, rules.fo4_xml),
            id: int_attr(name, r, "ID", warnings).and_then(|id| i32::try_from(id).ok()),
            minimum_conditions: int_attr(name, r, "numSatisfied", warnings).unwrap_or(0),
            conditions: Vec::new(),
        };
        if let Some(race) = r.attr("race") {
            req.conditions.push(Condition::Race(race.trim().to_ascii_lowercase()));
        }
        for c in &r.children {
            match c.name.to_ascii_lowercase().as_str() {
                "obj" => req.conditions.push(Condition::Have { odf: stem(&c.text), must_not: c.flag("mustNotHave", false, rules.fo4_xml) }),
                "ally" | "enemy" => {
                    let race = c.attr("race").map(|race| race.trim().to_ascii_lowercase()).filter(|race| !race.is_empty());
                    let mut objects = Vec::new();
                    for child in &c.children {
                        if child.name.eq_ignore_ascii_case("obj") {
                            objects.push((stem(&child.text), child.flag("mustNotHave", false, rules.fo4_xml)));
                        } else {
                            warnings.push(Warning::new(name, format!("{odf}: unknown team requirement element <{}>", child.name)));
                        }
                    }
                    req.conditions.push(Condition::OtherTeam(TeamRequirement { ally: c.name.eq_ignore_ascii_case("ally"), race, objects }));
                }
                "caplist" => req.conditions.push(Condition::CapList {
                    name: c.text.trim().to_ascii_lowercase(),
                    context: c.attr("contextODF").map(stem).filter(|name| !name.is_empty()),
                }),
                "cap" => req.conditions.push(Condition::Unique {
                    max: int_attr(name, c, "maxCapValue", warnings).unwrap_or(1),
                    count_constructions: c.flag("countConstructions", true, rules.fo4_xml),
                    tooltip: c.attr("tooltip").unwrap_or("").to_owned(),
                    tooltip_reached: c.attr("tooltipReached").unwrap_or("").to_owned(),
                    tooltip_over: c.attr("tooltipOver").unwrap_or("").to_owned(),
                }),
                other => warnings.push(Warning::new(name, format!("{odf}: unknown requirement element <{other}>"))),
            }
        }
        requirements.push(req);
    }
    let raw_expression = n.attr("customEval").filter(|v| !v.trim().is_empty());
    let custom_eval = match raw_expression {
        Some(text) => TechExpression::parse(text, |id| requirements.iter().any(|req| req.id == Some(id))),
        None => previous_eval,
    };
    let invalid = raw_expression.is_some() && custom_eval.is_none();
    if invalid { warnings.push(Warning::new(name, format!("{odf}: invalid customEval"))); }
    let entry = TechEntry {
        odf: odf.clone(),
        withheld: !n.flag("buildPossible", true, rules.fo4_xml) || invalid && requirements.iter().all(|req| req.groups.is_empty()),
        dependency_build_possible: n.flag("dependencyBuildPossible", true, rules.fo4_xml),
        requirements,
        custom_eval,
    };
    tree.entries.insert(odf, entry);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fleet_requirement_threshold_keeps_the_race_mandatory() {
        let xml = r#"<techtree><object ODF="station"><requirement race="test" numSatisfied="2">
            <obj>first</obj><obj>second</obj><obj>third</obj>
        </requirement></object></techtree>"#;
        let (tree, warnings) = TechTree::parse("test.xml", xml);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(tree.availability("station", &Owned::new("test").with("first", 1).with("third", 1)).is_available());
        assert!(!tree.availability("station", &Owned::new("test").with("first", 1)).is_available());
        assert!(!tree.availability("station", &Owned::new("other").with("first", 1).with("third", 1)).is_available());
    }

    #[test]
    fn fleet_xml_custom_eval_groups_left_to_right_and_defers_to_logic_groups() {
        let xml = |expression, group| format!(r#"<techtree><object ODF="station" customEval="{expression}">
            <requirement ID="1" {group}><obj>first</obj></requirement>
            <requirement ID="2"><obj>second</obj></requirement>
            <requirement ID="3"><obj>third</obj></requirement>
        </object></techtree>"#);
        let query = |xml: String| {
            let (tree, warnings) = TechTree::parse("test.xml", &xml);
            (tree.availability("station", &Owned::new("test").with("first", 1)), warnings)
        };
        assert!(!query(xml("1 or 2 AND 3", "")).0.is_available());
        assert!(query(xml("1 or (2 and 3)", "")).0.is_available());
        assert!(query(xml("3", r#"logicGroups="7""#)).0.is_available());
        let (malformed, warnings) = query(xml("1 and (9)", ""));
        assert_eq!(malformed, Availability::Withheld);
        assert!(warnings.iter().any(|warning| warning.message.contains("invalid customEval")));
    }

    fn tt(text: &str) -> TechTree {
        let (t, w) = TechTree::parse("t.tt", text);
        assert!(w.is_empty(), "{w:?}");
        t
    }

    #[test]
    fn fleet_xml_includes_at_their_position_and_resolves_alternative_groups() {
        let mut loader = |name: &str, version| match (name, version) {
            ("tech1.xml", 0) => Some(r#"<techtree><parentInclude/><include File="bonus.tt"/>
              <object ODF="ship"><requirement><obj>yard_a</obj></requirement><requirement><obj>yard_b</obj></requirement></object>
              <object ODF="station"><requirement logicGroups="1,2"><obj>core</obj></requirement>
                <requirement logicGroups="1"><obj>dock</obj></requirement>
                <requirement logicGroups="2"><obj>lab</obj></requirement></object></techtree>"#.into()),
            ("tech1.xml", 1) => Some(r#"<techtree><object ODF="from_parent"/></techtree>"#.into()),
            ("bonus.tt", 0) => Some("from_legacy.odf 0".into()),
            _ => None,
        };
        let (tree, warnings) = TechTree::load_layered("tech1.xml", &mut loader).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let owned = Owned::new("borg").with("yard_b", 1).with("lab", 1);
        assert!(tree.availability("ship", &owned).is_available());
        assert!(tree.availability("from_parent", &owned).is_available());
        assert!(tree.availability("from_legacy", &owned).is_available());
        assert!(!tree.availability("station", &owned).is_available());
        assert!(tree.availability("station", &owned.with("core", 1)).is_available());
    }

    #[test]
    fn fleet_xml_skips_a_doctype_with_quoted_identifiers_and_an_internal_subset() {
        let xml = r#"<?xml version="1.0"?>
            <!DOCTYPE techtree SYSTEM "schema>fixture" [
                <!-- ] > inside a comment -->
                <!ELEMENT techtree ANY>
                <!ENTITY fixture "value ] >">
            ]>
            <techtree><object ODF="station"/></techtree>"#;
        let (tree, warnings) = TechTree::parse("test.xml", xml);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(tree.availability("station", &Owned::new("test")), Availability::Available);
    }

    #[test]
    fn fleet_xml_decodes_decimal_and_hex_references_once() {
        let xml = r#"<techtree><object ODF="stati&#111;n">
            <requirement><obj>c&#x6f;r&#X65;</obj></requirement>
            </object></techtree>"#;
        let (tree, warnings) = TechTree::parse("test.xml", xml);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(tree.prerequisites("station"), ["core"]);
        assert!(tree.availability("station", &Owned::new("test").with("core", 1)).is_available());
        assert_eq!(unescape("&amp;#111; &local; &#x110000; &amp;lt;"), "&#111; &local; &#x110000; &lt;");
    }

    #[test]
    fn fleet_xml_repeated_objects_keep_requirements_from_the_parent_and_local_file() {
        let mut load = |name: &str, level| match (name, level) {
            ("tech1.xml", 0) => Some(r#"<techtree><parentInclude/>
                <object ODF="ship"><requirement><obj>dock</obj></requirement></object>
                <object ODF="SHIP"><requirement><obj>lab</obj></requirement></object>
                </techtree>"#.to_owned()),
            ("tech1.xml", 1) => Some(r#"<techtree>
                <object ODF="ship" buildPossible="false"><requirement><obj>base</obj></requirement></object>
                </techtree>"#.to_owned()),
            _ => None,
        };
        let (tree, warnings) = TechTree::load_layered("tech1.xml", &mut load).unwrap();
        assert_eq!(warnings.len(), 2);
        assert_eq!(tree.prerequisites("ship"), ["base", "dock", "lab"]);
        for building in ["base", "dock", "lab"] {
            assert!(tree.availability("ship", &Owned::new("test").with(building, 1)).is_available());
        }
        assert!(!tree.availability("ship", &Owned::new("test")).is_available());
    }

    #[test]
    fn fleet_xml_repeated_objects_preserve_or_replace_a_custom_expression() {
        let xml = |expression| format!(r#"<techtree>
            <object ODF="ship" customEval="1"><requirement ID="1"><obj>base</obj></requirement></object>
            <object ODF="ship" {expression}><requirement ID="2"><obj>dock</obj></requirement></object>
            </techtree>"#);
        let query = |expression| {
            let (tree, _) = TechTree::parse("test.xml", &xml(expression));
            tree.availability("ship", &Owned::new("test").with("base", 1)).is_available()
        };
        assert!(query(""));
        assert!(!query(r#"customEval="1 and 2""#));
    }

    #[test]
    fn hashes_in_include_names_survive_but_comments_cannot_start_blocks() {
        let source = "# included names are comments\n# include <a#b.tt> # /*\n#include\"b#c.tt\" // /*\nbase 0/*#*/#end";
        let (tree, warnings) = TechTree::load("tech1.tt", &mut |file| match file {
            "tech1.tt" => Some(source.into()),
            "a#b.tt" => Some("yard 1 base\n".into()),
            "b#c.tt" => Some("ship 1 yard\n".into()),
            _ => None,
        });
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(tree.len(), 3);
        assert_eq!(tree.source("base").unwrap().line, 4);
    }

    #[test]
    fn tt_forms() {
        let t = tt("// c\n/* block\n x 1 y */\nfbase.odf 0\nFConst.odf 1 fbase.odf\nfyard 2 fbase.odf fconst.odf // two\nsecret.odf -1\ngTechFlag -1\n");
        assert_eq!(t.len(), 5);
        assert_eq!(t.prerequisites("fyard.odf"), ["fbase", "fconst"]);
        assert_eq!(t.prerequisites_deep("fyard"), ["fbase", "fconst"]);
        assert!(t.entry("SECRET").unwrap().withheld);
        assert!(t.entry("gtechflag").unwrap().withheld);
        assert_eq!(t.availability("fbase", &Owned::new("x")), Availability::Available);
        assert_eq!(t.availability("nope", &Owned::new("x")), Availability::NotListed);
        assert_eq!(t.availability("secret", &Owned::new("x")), Availability::Withheld);
    }

    #[test]
    fn minus_one_blocks_dependents_minus_two_does_not() {
        let t = tt("a -1\nb -2\nneeds_a 1 a\nneeds_b 1 b\n");
        let has_both = Owned::new("x").with("a", 1).with("b", 1);
        assert_eq!(
            t.availability("needs_a", &has_both),
            Availability::Locked { unmet: vec![Unmet::Unobtainable("a".into())], hidden: false }
        );
        assert_eq!(
            t.availability("needs_b", &Owned::new("x")),
            Availability::Locked { unmet: vec![Unmet::Missing("b".into())], hidden: false }
        );
        assert!(t.availability("needs_b", &has_both).is_available());
    }

    #[test]
    fn slashes_in_banner_comments() {
        let t = tt("//***[ BORG ]****\na 0 //* trailing\n/* x */ b 0\n/*\nc 0\n*/\n");
        assert_eq!(t.entries().map(|e| e.odf.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn tt_mismatches_are_warnings() {
        let (t, w) = TechTree::parse("t.tt", "a 2 b\nc 0 d\nwhat\ne x\na 0\n");
        assert_eq!(t.len(), 2);
        assert_eq!(w.len(), 5, "{w:?}");
    }

    #[test]
    fn prerequisites_gate_availability() {
        let t = tt("base 0\nconst 1 base\nyard 2 base const\n");
        let none = Owned::new("fed");
        assert_eq!(
            t.availability("yard", &none),
            Availability::Locked { unmet: vec![Unmet::Missing("base".into()), Unmet::Missing("const".into())], hidden: false }
        );
        let some = Owned::new("fed").with("base", 1);
        assert_eq!(
            t.availability("yard", &some),
            Availability::Locked { unmet: vec![Unmet::Missing("const".into())], hidden: false }
        );
        assert!(t.availability("const", &some).is_available());
        assert!(t.availability("yard", &some.with("CONST.odf", 1)).is_available());
    }

    #[test]
    fn includes_override_and_loops_warn() {
        let files: BTreeMap<&str, &str> = [
            ("m.tt", "#include tech1.tt\nship.odf -1\n"),
            ("tech1.tt", "ship.odf 0\nyard.odf 0\n#include m.tt\n#include gone.tt\n"),
        ]
        .into();
        let (t, w) = TechTree::load("m.tt", &mut |n| files.get(n.to_ascii_lowercase().as_str()).map(|s| s.to_string()));
        assert!(t.entry("ship").unwrap().withheld);
        assert!(!t.entry("yard").unwrap().withheld);
        assert_eq!(t.files(), ["m.tt", "tech1.tt"]);
        assert!(w.iter().any(|w| w.message.starts_with("include loop")), "{w:?}");
        assert!(w.iter().any(|w| w.message.starts_with("include not found")), "{w:?}");
        let (_, w) = TechTree::load("zzz.tt", &mut |_| None);
        assert_eq!(w[0].message, "not found");
    }

    /// Layers by copy: `copies["name"][v]` is the `v`-th copy, top first.
    fn layered(copies: &[(&str, &[&str])]) -> impl FnMut(&str, usize) -> Option<String> {
        let map: BTreeMap<String, Vec<String>> = copies.iter().map(|(n, c)| (n.to_string(), c.iter().map(|s| s.to_string()).collect())).collect();
        move |n, v| map.get(&n.to_ascii_lowercase())?.get(v).cloned()
    }

    #[test]
    fn a_self_include_inherits_the_copy_below_with_provenance() {
        let mut load = layered(&[(
            "tech1.tt",
            &[
                "#include tech1.tt\nship.odf -1\nnew.odf 0\n",
                "#include tech1.tt\nyard.odf 0\nship.odf 0\n",
                "base.odf 0\nship.odf 0\nyard.odf -1\n",
            ],
        )]);
        let (t, w) = TechTree::load_layered("tech1.tt", &mut load).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert!(t.entry("base").is_some(), "inherited from the bottom copy");
        assert!(t.entry("ship").unwrap().withheld, "the top copy's line wins");
        assert!(!t.entry("yard").unwrap().withheld, "the middle copy overrides the bottom");
        let src = |o: &str| t.source(o).map(|s| (s.version, s.line)).unwrap();
        assert_eq!(src("ship"), (0, 2));
        assert_eq!(src("yard"), (1, 2));
        assert_eq!(src("base"), (2, 1));
        assert_eq!(src("new.odf"), (0, 3));
    }

    #[test]
    fn a_true_include_cycle_is_an_error_but_a_self_include_is_not() {
        let mut load = layered(&[("a.tt", &["#include b.tt\n"]), ("b.tt", &["#include a.tt\n"])]);
        assert_eq!(TechTree::load_layered("a.tt", &mut load).unwrap_err(), "a.tt -> b.tt -> a.tt");
        let mut lone = layered(&[("a.tt", &["#include a.tt\nx.odf 0\n"])]);
        let (t, w) = TechTree::load_layered("a.tt", &mut lone).unwrap();
        assert!(t.entry("x").is_some() && w.is_empty(), "{w:?}");
    }

    const XML: &str = r#"<?xml version="1.0"?>
<!-- comment -->
<techtree>
  <capacitylist name="Special_Cap" maxCapValue="2" tooltip="Special ( %d / %d )" tooltipReached="Full" tooltipOver="Full">
    <obj capValue="1">spec_a.odf</obj>
    <obj capValue="2">spec_b.odf</obj>
  </capacitylist>
  <object ODF="Base.odf"/>
  <object ODF="spec_a.odf"><requirement><capList>special_cap</capList></requirement></object>
  <object ODF="warp.odf">
    <requirement logicGroups="1" buttonHideUnavailable="true"><ally race="borg"/></requirement>
    <requirement logicGroups="1"><obj>base.odf</obj></requirement>
    <requirement logicGroups="2"><obj>alt.odf</obj></requirement>
  </object>
  <object ODF="turret.odf"><requirement><obj mustNotHave="true">pod.odf</obj></requirement></object>
  <object ODF="uniq.odf"><requirement><cap maxCapValue="1" tooltip="Unique &amp; once"/></requirement></object>
  <object ODF="cube.odf" buildPossible="false" dependencyBuildPossible="false"><requirement race="borg"/></object>
  <object ODF="borgonly.odf" race="borg"/>
</techtree>"#;

    #[test]
    fn xml_requirements_groups_and_caps() {
        let (t, w) = TechTree::parse("t.xml", XML);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(t.len(), 7);
        assert_eq!(t.capacity_list("SPECIAL_CAP").unwrap().members.len(), 2);

        let borg = Owned::new("borg");
        // Groups are alternatives: group 1 needs ally and base, group 2 needs alt.
        assert!(!t.availability("warp", &borg).is_available());
        assert!(!t.availability("warp", &borg.clone().with("base", 1)).is_available());
        assert!(t.availability("warp", &borg.clone().with("base", 1).with_ally("borg")).is_available());
        assert!(t.availability("warp", &borg.clone().with("alt", 1)).is_available());
        match t.availability("warp", &borg) {
            Availability::Locked { unmet, hidden } => {
                assert!(hidden);
                assert!(unmet.contains(&Unmet::NoAlly("borg".into())) && unmet.contains(&Unmet::Missing("alt".into())));
            }
            a => panic!("{a:?}"),
        }

        // mustNotHave.
        assert!(t.availability("turret", &borg).is_available());
        assert_eq!(
            t.availability("turret", &borg.clone().with("pod", 1)),
            Availability::Locked { unmet: vec![Unmet::Forbidden("pod".into())], hidden: false }
        );
        // Unique research counts against itself.
        assert!(t.availability("uniq", &borg).is_available());
        assert_eq!(
            t.availability("uniq", &borg.clone().with("uniq", 1)),
            Availability::Locked { unmet: vec![Unmet::AlreadyResearched], hidden: false }
        );
        // Capacity list: spec_a counts 1, spec_b counts 2, limit 2.
        assert!(t.availability("spec_a", &borg.clone().with("spec_a", 1)).is_available());
        assert!(!t.availability("spec_a", &borg.clone().with("spec_a", 2)).is_available());
        assert!(!t.availability("spec_a", &borg.clone().with("spec_b", 1)).is_available());
        let full = borg.clone().with("spec_a", 2);
        assert!(t.availability_with_capacity("spec_a", &full, false).is_available());
        assert!(!t.capacity_available_for(&crate::fake::db(), "spec_a", &full, false));
        assert!(t.capacity_available_for(&crate::fake::db(), "spec_a", &borg, false));
        // buildPossible and race.
        assert_eq!(t.availability("cube", &borg), Availability::Withheld);
        assert!(!t.entry("cube").unwrap().dependency_build_possible);
        assert!(t.availability("borgonly", &borg).is_available());
        assert_eq!(
            t.availability("borgonly", &Owned::new("klingonempire")),
            Availability::Locked { unmet: vec![Unmet::WrongRace("borg".into())], hidden: false }
        );
        assert_eq!(t.prerequisites("warp"), ["base", "alt"]);
    }

    #[test]
    fn a_group_must_satisfy_tech_and_capacity_together() {
        let xml = r#"<techtree>
            <capacitylist name="full" maxCapValue="1"><obj>used</obj></capacitylist>
            <capacitylist name="open" maxCapValue="1"><obj>other</obj></capacitylist>
            <object ODF="result">
                <requirement logicGroups="1"><obj>owned</obj><capList contextODF="used.odf">full</capList></requirement>
                <requirement logicGroups="2"><obj>missing</obj><capList>open</capList></requirement>
            </object>
        </techtree>"#;
        let (tree, warnings) = TechTree::parse("group.xml", xml);
        assert!(warnings.is_empty(), "{warnings:?}");
        let holdings = Owned::new("test").with("owned", 1).with("used", 1);
        assert!(tree.availability_with_capacity("result", &holdings, false).is_available());
        assert!(tree.capacity_available_for(&crate::fake::db(), "result", &holdings, false));
        assert!(!tree.availability("result", &holdings).is_available());
    }

    #[test]
    fn a_capacity_list_applies_allowances_before_weighing_the_requested_unit() {
        let xml = r#"<techtree>
            <capacitylist name="combined" maxCapValue="2">
                <obj capValue="2">heavy</obj><obj capValue="-1">supply</obj>
            </capacitylist>
            <object ODF="proxy"><requirement><capList contextODF="Heavy.odf">combined</capList></requirement></object>
            <object ODF="supply"><requirement><capList>combined</capList></requirement></object>
        </techtree>"#;
        let (tree, warnings) = TechTree::parse("test.xml", xml);
        assert!(warnings.is_empty(), "{warnings:?}");
        let holdings = Owned::new("test").with("heavy", 1);
        assert!(!tree.availability("proxy", &holdings).is_available());
        assert!(tree.availability("supply", &holdings).is_available());
        assert!(!tree.availability("proxy", &holdings.clone().with("supply", 1)).is_available());
        assert!(tree.availability("proxy", &holdings.with("supply", 2)).is_available());
    }

    #[test]
    fn fleet_ops_accepts_mixed_case_tags_and_defaults_capacity_lists_to_one() {
        let xml = r#"<techtree>
            <CAPACITYLIST Name="fleet"><OBJ>ship.odf</OBJ><OBJ/></CAPACITYLIST>
            <OBJECT ODF="ship"><REQUIREMENT><CapLIST>fleet</CapLIST><OBJ>yard</OBJ></REQUIREMENT></OBJECT>
        </techtree>"#;
        let (tree, warnings) = TechTree::parse("test.xml", xml);
        assert!(warnings.is_empty(), "{warnings:?}");
        let fleet = tree.capacity_list("fleet").unwrap();
        assert_eq!(fleet.max, 1);
        assert_eq!(fleet.members, [("ship".into(), 1)]);
        let holdings = Owned::new("test");
        assert!(!tree.availability("ship", &holdings).is_available());
        let holdings = holdings.with("yard", 1);
        assert!(tree.availability("ship", &holdings).is_available());
        assert!(!tree.availability("ship", &holdings.with("ship", 1)).is_available());
    }

    #[test]
    fn xml_attribute_cannot_swallow_the_following_tag() {
        for quote in ['\'', '"'] {
            for tail in [
                format!(">\r\n<requirement race={quote}first{quote}/></object></techtree>"),
                String::new(),
            ] {
                let text = format!("<techtree>\r\n<object ODF={quote}sample{tail}");
                let err = parse_document(&text, ReaderRules::default(), false).expect_err("missing closing quote");
                assert!(err.contains("line 2:") && err.contains("ODF") && err.contains("<object>"), "{err}");
                assert!(!err.contains("sample") && !err.contains("first"), "{err}");
            }
        }
        let error = parse_document(r#"<object a="a<b" missing/>"#, ReaderRules::default(), false).unwrap_err();
        assert!(error.contains("attribute missing has no value"), "{error}");
        let (doc, _) = parse_document(r#"<object a="a<b" b='x<y'/>"#, ReaderRules::default(), false).unwrap();
        assert_eq!(doc.attr("a"), Some("a<b"));
        assert_eq!(doc.attr("b"), Some("x<y"));
        let (doc, _) = parse_document(r#"<object a="a&lt;b&quot;c" b='x&#60;y&apos;z'/>"#, ReaderRules::default(), false).unwrap();
        assert_eq!(doc.attr("a"), Some("a<b\"c"));
        assert_eq!(doc.attr("b"), Some("x<y'z"));
    }

    #[test]
    fn xml_errors_are_warnings() {
        let (_, w) = TechTree::parse("t.xml", "<techtree><object ODF=\"a.odf\"></techtree>");
        assert!(w[0].message.starts_with("malformed xml"), "{w:?}");
        let (t, w) = TechTree::parse(
            "t.xml",
            "<techtree><object ODF=\"a.odf\"><requirement><capList>missing</capList><wat/></requirement></object><bogus/></techtree>",
        );
        assert_eq!(t.len(), 1);
        assert_eq!(w.len(), 3, "{w:?}");
        // An undefined list imposes no limit.
        assert!(t.availability("a", &Owned::new("x")).is_available());
    }

    #[test]
    fn build_lists_against_the_fake_db() {
        let db = crate::fake::db();
        let t = tt("fx_station 0\nfx_yard 1 fx_station\nfx_miner 0\nfx_cruiser 1 fx_yard\nfx_frigate -1\n");
        assert!(t.check_against(&db).is_empty());
        let me = Owned::new("fx");

        let opts = t.build_options(&db, "fx_yard", &me, false);
        assert_eq!(opts.iter().map(|o| o.def.odf.as_str()).collect::<Vec<_>>(), ["fx_cruiser", "fx_frigate"]);
        // No yard yet: the cruiser is locked, the frigate withheld.
        assert_eq!(
            opts[0].availability,
            Availability::Locked { unmet: vec![Unmet::Missing("fx_yard".into())], hidden: false }
        );
        assert_eq!(opts[1].availability, Availability::Withheld);
        let with_yard = me.with("fx_yard", 1);
        assert!(t.build_options(&db, "FX_YARD.odf", &with_yard, false)[0].availability.is_available());
        // The station builds a miner with no prerequisite.
        assert!(t.build_options(&db, "fx_station", &Owned::new("fx"), false)[0].availability.is_available());
        assert!(t.build_options(&db, "nobody", &Owned::new("fx"), false).is_empty());

        let bad = tt("ghost 1 fx_yard\n");
        assert_eq!(bad.check_against(&db).len(), 1);
    }

    /// A db whose builder `yard` has ODF text `slot` and lists each of the
    /// extra `(name, ODF text)` units.
    fn rule_db(yard: &str, slot: &str, extra: &[(&str, &str)]) -> ContentDb {
        use crate::UnitDef;
        let raw = |n: &str, t: &str| std::sync::Arc::new(sta_odf::resolve(n, &mut |_| Some(t.to_owned())).unwrap());
        let mut y = UnitDef::new(yard, "shipyard");
        y.raw = raw(yard, slot);
        let mut b = ContentDb::builder();
        for (n, t) in extra {
            let mut u = UnitDef::new(n, "craft");
            u.raw = raw(n, t);
            y.build.list.push(crate::DefRef::new(*n));
            b = b.unit(u);
        }
        b.unit(y).build().unwrap()
    }

    /// An XML tree offers no item it does not list, to humans or AI seats, whatever the
    /// builder's slots carry: no game has such a fallback (read from the executables and
    /// hooks, static). Listed and withheld items are unchanged.
    #[test]
    fn an_xml_tree_offers_no_unlisted_item_to_anyone() {
        let me = Owned::new("fx");
        let mut t = tt("yard 0\nmenu 0\nlisted 0\nwithheld -1\n");
        t.name = "t.xml".into();
        let slots = "builditem1 = \"listed\"\nbuilditem1availability = 0\n\
            builditem2 = \"flagged\"\nbuilditem2availability = 0\n\
            builditem3 = \"tail\"\nbuilditem4 = \"withheld\"\n";
        let db = rule_db("yard", slots, &[("listed", ""), ("flagged", ""), ("tail", ""), ("withheld", "")]);
        for ai in [false, true] {
            let a = |item: &str| t.availability_for_builder(&db, item, "yard", &me, ai);
            assert!(a("listed").is_available(), "ai {ai}");
            assert_eq!(a("flagged"), Availability::NotListed, "a flagged slot, ai {ai}");
            assert_eq!(a("tail"), Availability::NotListed, "a bare slot, ai {ai}");
            assert_eq!(a("withheld"), Availability::Withheld, "ai {ai}");
            let ok = t.build_options(&db, "yard", &me, ai).into_iter().filter(|o| o.availability.is_available()).map(|o| o.def.odf).collect::<Vec<_>>();
            assert_eq!(ok, ["listed"], "ai {ai}");
        }
        // A builder that flags no slot at all offers its unlisted slots to nobody either.
        let menu = rule_db("menu", "builditem1 = \"mod_a\"\n", &[("mod_a", "")]);
        for ai in [false, true] {
            assert_eq!(t.availability_for_builder(&menu, "mod_a", "menu", &me, ai), Availability::NotListed, "ai {ai}");
        }
    }

    #[test]
    fn a_text_tree_blocks_every_unlisted_item_even_of_a_menu_builder() {
        let me = Owned::new("fx");
        let t = tt("menu 0\nlisted 0\n");
        assert!(t.is_text());
        let db = rule_db("menu", "builditem1 = \"listed\"\nbuilditem2 = \"omitted\"\n", &[("listed", ""), ("omitted", "")]);
        assert!(t.availability_for_builder(&db, "listed", "menu", &me, false).is_available());
        assert_eq!(t.availability_for_builder(&db, "omitted", "menu", &me, false), Availability::NotListed);
        assert_eq!(t.availability_for_builder(&db, "omitted", "menu", &me, true), Availability::NotListed);
    }

    /// The stock engine's `Possible`: listed and not withheld; a `-1` item also makes everything that needs it,
    /// through any chain, impossible, a `-2` item only itself; research does not enter.
    #[test]
    fn possible_is_listed_not_withheld_and_not_behind_a_minus_one_item() {
        let t = tt("base 0
gone -1
kept -2
needs_gone 1 gone
needs_gone2 1 needs_gone
needs_kept 1 kept
needs_base 1 base
researched 2 base needs_base
");
        for (odf, expected) in [
            ("base", true), ("needs_base", true), ("researched", true), ("NEEDS_BASE.odf", true),
            ("gone", false), ("kept", false), ("needs_gone", false), ("needs_gone2", false),
            ("needs_kept", true), ("unlisted", false),
        ] {
            assert_eq!(t.possible(odf), expected, "{odf}");
        }
    }
}
