//! The content database (S5): every definition under one name-sorted table.

mod collective_xp;
mod sim_fields;
mod variants;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use sta_core::{ContentKey, Fixed};

use crate::def::{DefRef, UnitDef, WeaponDef};
use crate::digest::{self, Canon, ContentDigest, DigestEntry, fixed_text, group, quoted};
use crate::features::{Features, Profile};
use crate::resources::ResourceModel;
use crate::index::OdfIndex;
use crate::techtree::TechTree;
use crate::{ContentError, Result, Warning};

/// The tech tree `load` mounts: what a skirmish game uses.
pub const DEFAULT_TECH_TREE: &str = "tech1";

// Units are much larger than weapons; a table built once can afford that.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
enum Def {
    Unit(UnitDef),
    Weapon(WeaponDef),
}

impl Def {
    fn name(&self) -> &str {
        match self {
            Def::Unit(u) => &u.odf,
            Def::Weapon(w) => &w.odf,
        }
    }
}

/// Every unit and weapon definition of the mounted content, immutable once
/// built and shared as `Arc`. A [`ContentKey`] is the index of a name in the
/// table sorted bytewise (names lower-cased, as ODF lookups ignore case).
#[derive(Debug, Clone)]
pub struct ContentDb {
    /// Sorted by lower-cased name; the index is the key.
    defs: Vec<(String, Def)>,
    profile: Profile,
    features: Features,
    /// What the game calls its stock slots. The names are display text and
    /// not in the digest; the slots and their aliases are.
    resources: ResourceModel,
    /// What may be built given what is owned (CON-06); `None` allows
    /// everything, as the fakes do.
    tech: Option<Arc<TechTree>>,
    instant_action: Arc<BTreeMap<String, crate::Aip>>,
    /// The Armada II family's base plan, laid under every plan file by the computer player
    /// (host-side only: not digested).
    base_plan: Option<Arc<crate::Aip>>,
    /// The Armada II family's plan folder, every file by lower-cased file name: the files the
    /// skirmish computer player switches between (host-side only: not digested).
    plan_files: Arc<BTreeMap<String, crate::Aip>>,
    /// Definition-key-aligned immutable map rules; weapons have no policy.
    map_confinement: Vec<Option<crate::ConfinementRules>>,
    construction_confinement: Vec<Option<crate::ConfinementRules>>,
    has_map_confinement: bool,
    map_confinement_warnings: Vec<Warning>,
    rules: crate::Rules,
    /// The formation files of the mount (CON-59); empty for content built in code.
    formations: Arc<crate::Formations>,
    /// The computer player's strategic map settings (`AI/strategic_AI_config.txt`, Armada II family).
    strategic_map: crate::StrategicMap,
    /// The team colour table (`teamcolor.odf`, Armada II family): mission seats' colours before a script writes one.
    team_palette: Arc<crate::TeamPalette>,
    /// Armada I's play-physics block (CON-52): only under `Sta1Classic`, and
    /// only when the file is there and usable.
    a1_play: Option<crate::A1Dynamics>,
    a1_officer_policy: bool,
    /// Allows the simulation to skip the breeder step on ordinary mounts.
    pub has_breeder_producers: bool,
    xp_denied: Arc<[String]>,
    collective_xp: Arc<[(String, Fixed)]>,
    rank_families: BTreeMap<ContentKey, Arc<[ContentKey]>>,
    owner_variants: Arc<variants::OwnerVariants>,
    /// The officer text keys the race ODFs author, by race key (presentation only: never in the digest).
    race_officer_text: Arc<[(String, crate::RaceOfficerText)]>,
    race_log_labels: Arc<[(String, crate::RaceLogLabels)]>,
    /// `preloadUnits#` by ODF stem and race key (the client's only: never in the digest).
    race_preload_units: Arc<[(String, Vec<String>)]>,
    /// What mission scripts read of each race ODF (Roots `Race` fields; never in the digest).
    race_script: Arc<[crate::RaceScriptValues]>,
    /// `insufficientOfficersEvent` by race key and ODF stem (presentation only: never in the digest).
    race_officer_events: Arc<[(String, String)]>,
    /// The races that call biomatter by its other name, by key and ODF stem (presentation only: never in the digest).
    race_alternative_biomatter: Arc<[String]>,
    /// Each race key with the team colour table entry its race is drawn in in a scripted mission
    /// ([`crate::Races::mission_colour_entries`]; presentation only: never in the digest).
    race_colour_entries: Arc<[(String, u32)]>,
    /// The install's game event names in file order (`events.dat`, else `events.odf`): an event's
    /// id is its place here. Presentation and mod-script lookups, and the Roots rear arcs, which
    /// the weapons' digest records ([`WeaponDef::rear_arc`]); the names are never digested.
    game_events: Arc<[String]>,
    gift_denied: Arc<[(String, u8)]>,
    /// Explosion definitions the units name and the `ART_CFG.h` chunk settings (#1153).
    /// Presentation only: never in the digest.
    explosions: Arc<crate::ExplosionTable>,
    /// The explosion keys the sim reads (`createObject`, the blame keys, a `fireball`'s shockwave), digested
    /// (`explosion_object`).
    sim_explosions: Arc<crate::explosion_object::SimExplosions>,
    /// The mounted layers' names, top first: informational (D10), recorded
    /// in replays and snapshots, never compared.
    packs: Vec<String>,
    digest: ContentDigest,
}

impl ContentDb {
    /// The physical seed and committed producer of a genetic choice, after resolving its entire chain.
    pub fn breeder_recipe(&self, target: ContentKey) -> Option<(ContentKey, ContentKey)> {
        let recipe = self.unit(target)?.breeder.as_ref()?;
        let seed = recipe.seed.as_ref()?.key;
        let result = recipe.result.as_ref()?.key;
        self.unit(seed)?;
        let committed = self.unit(result)?.breeder.as_ref()?;
        (committed.producer && committed.produces.as_ref()?.key == target).then_some((seed, result))
    }

    pub fn rules(&self) -> &crate::Rules { &self.rules }

    pub fn nebula_sensor_holds(&self) -> bool {
        self.profile.is_original_game() && !self.rules.legacy_nebula_sensors()
    }

    /// The initial Instant Action build plan mounted for this race, if any.
    pub fn instant_action_aip(&self, race: &str) -> Option<&crate::Aip> {
        self.instant_action.get(race).or_else(|| {
            race.bytes().any(|b| b.is_ascii_uppercase()).then(|| race.to_ascii_lowercase())
                .and_then(|name| self.instant_action.get(&name))
        })
    }

    /// The Armada II family's base plan: the engines lay it under every plan file and load it into
    /// every team's own plan first (read from the executable, static). `None` for Armada I (whose
    /// race lists already carry it), for a mount without one and for content built in code. The
    /// host's computer player reads it; the sim reads only [`Self::base_plan_period`], which is
    /// digested where it counts.
    pub fn base_plan(&self) -> Option<&crate::Aip> {
        self.base_plan.as_deref()
    }

    /// A file of the Armada II family's plan folder by file name, case ignored, as the engines
    /// find a cached plan file when one is loaded into a team (read from the executable, static).
    /// `None` for Armada I, for a mount without it and for content built in code. Only the
    /// host's computer player reads it, so it is not in the digest.
    pub fn plan_file(&self, name: &str) -> Option<&crate::Aip> {
        self.plan_files.get(&name.to_ascii_lowercase())
    }

    /// This database with `aip` in the plan folder under `name`, as a mounted file would give it.
    pub fn with_plan_file(mut self, name: &str, aip: crate::Aip) -> Self {
        Arc::make_mut(&mut self.plan_files).insert(name.to_ascii_lowercase(), aip);
        self
    }

    /// This database with `aip` as the base plan, as the mounted file would give it.
    pub fn with_base_plan(mut self, aip: crate::Aip) -> Self {
        self.base_plan = Some(Arc::new(aip));
        self.digest = digest_of(&self);
        self
    }

    /// The base plan's `recompute_strategy_period`, in AI steps: every team's own plan starts with
    /// it, and a human team's never changes (read from the executable, static).
    pub fn base_plan_period(&self) -> i32 {
        self.base_plan().and_then(crate::Aip::recompute_period).unwrap_or(crate::aip::INITIAL_RECOMPUTE_PERIOD)
    }

    /// Armada II family: whether a weapon of this content is aimed at the peak of its team's threat
    /// map: a temporal (stasis) weapon with `AItargetLocation`. Without one the sim keeps no peak.
    pub fn reads_threat_peak(&self) -> bool {
        self.profile.is_armada2() && self.weapons().any(|w| w.base.targets.ai_location == Some(true)
            && w.a1_special.is_some_and(|s| s.kind == crate::A1SpecialKind::Stasis))
    }

    /// The group-movement rules of this content's profile (CON-59, ADR 0011 G12).
    pub fn group_rules(&self) -> crate::GroupRules {
        self.rules.group_rules(self.profile)
    }

    /// The formations the content ships (CON-59, ADR 0011 G3): the Armada II
    /// family's `AI/formations/*.frm`. Empty for Armada I, for a mod that ships
    /// none and for content built in code; the sim then keeps SIM-02's kinds.
    pub fn formations(&self) -> &crate::Formations {
        &self.formations
    }

    /// The computer player's threat-map settings (`AI/strategic_AI_config.txt`): what the file
    /// sets; nothing for Armada I and for content built in code.
    pub fn strategic_map(&self) -> &crate::StrategicMap {
        &self.strategic_map
    }

    /// This database with these threat-map settings, digested (D10).
    pub fn with_strategic_map(mut self, map: crate::StrategicMap) -> Self {
        self.strategic_map = map;
        self.digest = digest_of(&self);
        self
    }

    /// The team colour table: the mount's `teamcolor.odf` for the Armada II family; empty otherwise.
    pub fn team_palette(&self) -> &crate::TeamPalette {
        &self.team_palette
    }

    /// This database with this team colour table, digested (D10).
    pub fn with_team_palette(mut self, palette: crate::TeamPalette) -> Self {
        self.team_palette = Arc::new(palette);
        self.digest = digest_of(&self);
        self
    }

    /// This database with these formations, digested (D10).
    pub fn with_formations(mut self, formations: crate::Formations) -> Self {
        self.formations = Arc::new(formations);
        self.digest = digest_of(&self);
        self
    }

    /// Whether a race can trade. Unknown races and races without an authored
    /// `canTrade = 0` default to true.
    pub fn can_trade(&self, race: &str) -> bool {
        self.rules.can_trade(race)
    }

    /// The officer text keys a race's ODF authors (`officerRes`, `officerTooltip`, ...), by race key in any
    /// case; `None` when the race writes none of them.
    pub fn race_officer_text(&self, race: &str) -> Option<&crate::RaceOfficerText> {
        self.race_officer_text.iter().find(|(key, _)| key.eq_ignore_ascii_case(race.trim())).map(|(_, text)| text)
    }

    /// The Admiral's Log label keys a race's ODF authors (`creationLabel`, `recycledLabel`), by race key
    /// in any case; `None` when the race writes neither.
    pub fn race_log_labels(&self, race: &str) -> Option<&crate::RaceLogLabels> {
        self.race_log_labels.iter().find(|(key, _)| key.eq_ignore_ascii_case(race.trim())).map(|(_, labels)| labels)
    }

    /// What a mission script reads of a race ODF, by race key in any case; `None` for a race the
    /// install's race list does not have.
    pub fn race_script_values(&self, race: &str) -> Option<&crate::RaceScriptValues> {
        self.race_script.iter().find(|r| r.name.eq_ignore_ascii_case(race.trim()))
    }

    /// The race values of the race numbered `number` (its place in the race list, from 0).
    pub fn race_script_values_by_number(&self, number: i64) -> Option<&crate::RaceScriptValues> {
        self.race_script.iter().find(|r| r.number == number)
    }

    /// This database with these race values for mission scripts, as the race ODFs would give them.
    pub fn with_race_script_values(mut self, values: Vec<crate::RaceScriptValues>) -> Self {
        self.race_script = Arc::from(values);
        self
    }

    /// This database with `aip` as `race`'s Instant Action plan, as the mounted plan file would give it,
    /// with the digest recomputed.
    pub fn with_instant_action_aip(mut self, race: &str, aip: crate::Aip) -> Self {
        let mut plans = (*self.instant_action).clone();
        plans.insert(race.to_owned(), aip);
        self.instant_action = Arc::new(plans);
        self.digest = digest_of(&self);
        self
    }

    /// The ODF stems a race lists in `preloadUnits#`, by race key or ODF stem in any case; empty in the games whose
    /// engine has no such key.
    pub fn race_preload_units(&self, race: &str) -> &[String] {
        self.race_preload_units.iter().find(|(key, _)| key.eq_ignore_ascii_case(race.trim())).map_or(&[], |(_, units)| units)
    }

    /// This database with these race preload lists, as the race ODFs would give them.
    pub fn with_race_preload_units(mut self, units: Vec<(String, Vec<String>)>) -> Self {
        self.race_preload_units = Arc::from(units);
        self
    }

    /// This database with these race Admiral's Log label keys, as the race ODFs would give them.
    pub fn with_race_log_labels(mut self, labels: Vec<(String, crate::RaceLogLabels)>) -> Self {
        self.race_log_labels = Arc::from(labels);
        self
    }

    /// The event a race's ODF names in `insufficientOfficersEvent`, by race key or ODF stem in any case; `None` when
    /// the race names none (or the profile's engine has no such key).
    pub fn race_officer_event(&self, race: &str) -> Option<&str> {
        self.race_officer_events.iter().find(|(key, _)| key.eq_ignore_ascii_case(race.trim())).map(|(_, event)| event.as_str())
    }

    /// Whether a player of `race` (race key or ODF stem in any case) reads the biomatter resource under its other
    /// name: Roots, for a race whose `planetCrewAccumulationModifier` is zero (read from the executable, static).
    pub fn race_alternative_biomatter(&self, race: &str) -> bool {
        self.race_alternative_biomatter.iter().any(|key| key.eq_ignore_ascii_case(race.trim()))
    }

    /// The colour a scripted mission draws an object of race `race` in: `race` is a unit's `race` value, which finds
    /// a race only when it equals the race file's `name` exactly, letter case included, as in the originals (read
    /// from the executables, static). The colour is the team colour table entry that race is looked up to ([`crate::Races::mission_colour_entries`]), the engine's null colour
    /// (black, inferred) where the file does not set that entry. `None` where the profile has no such rule (Armada I
    /// is not read, STA64's own profile has none), the race is not one of the race files', or no table is loaded:
    /// the object keeps its team's colour. Skirmish and multiplayer never ask (the caller's test).
    pub fn mission_race_colour(&self, race: &str) -> Option<[Fixed; 3]> {
        let race = race.trim();
        let &(_, entry) = self.race_colour_entries.iter().find(|(name, _)| name == race)?;
        if self.team_palette.is_empty() {
            return None;
        }
        Some(self.team_palette.entry(entry).unwrap_or([Fixed::ZERO; 3]))
    }

    /// This database with these race colour entries, as [`crate::Races::mission_colour_entries`] would give them.
    pub fn with_race_colour_entries(mut self, entries: Vec<(String, u32)>) -> Self {
        self.race_colour_entries = Arc::from(entries);
        self
    }

    /// This database with these race `insufficientOfficersEvent` names, as the race ODFs would give them.
    pub fn with_race_officer_events(mut self, events: Vec<(String, String)>) -> Self {
        self.race_officer_events = Arc::from(events);
        self
    }

    /// This database with these races calling biomatter by its other name ([`Self::race_alternative_biomatter`]).
    pub fn with_alternative_biomatter(mut self, races: Vec<String>) -> Self {
        self.race_alternative_biomatter = Arc::from(races);
        self
    }

    /// The id of the game event named exactly `name` (case counts): the number of its first block
    /// in the events file, from 0, every block counted (a repeated name too); `None` for no such
    /// event.
    pub fn game_event_id(&self, name: &str) -> Option<usize> {
        self.game_events.iter().position(|event| event == name)
    }

    /// This database with these game event names, in file order, as the events file would give them.
    /// Resolves the Roots rear arcs that name an event ([`WeaponDef::rear_arc`](crate::WeaponDef)).
    pub fn with_game_events(mut self, names: Vec<String>) -> Self {
        self.set_game_events(Arc::from(names));
        self
    }

    fn set_game_events(&mut self, names: Arc<[String]>) {
        self.game_events = names;
        // Roots (Fo4): a restricted weapon whose `fireEventID` names an event other than the
        // table's first fires about the rear axis. The engine stores the event's id (its place
        // in the table, from 0) or 0 when the name finds none, and tests the id against zero, so
        // the first entry counts as no flag (read from the executable, static).
        let fo4 = self.profile == Profile::Fo4;
        let events = self.game_events.clone();
        for (_, def) in &mut self.defs {
            let Def::Weapon(weapon) = def else { continue };
            weapon.rear_arc = fo4 && weapon.rear_arc_event.as_deref()
                .and_then(|name| events.iter().position(|event| event == name))
                .is_some_and(|id| id > 0);
        }
        if fo4 {
            self.digest = digest_of(self);
        }
    }

    /// This database with these race officer text keys, as the race ODFs would give them.
    pub fn with_race_officer_text(mut self, text: Vec<(String, crate::RaceOfficerText)>) -> Self {
        self.race_officer_text = Arc::from(text);
        self
    }

    /// Whether the resolved content uses Armada I officer rules.
    pub fn a1_officers(&self) -> bool {
        self.profile == Profile::Sta1Classic || self.a1_officer_policy
    }

    /// The explicit Armada I `cfgMaxOfficers`, when valid and representable.
    pub fn a1_starting_officers(&self) -> Option<i32> {
        self.a1_officers().then(|| self.rules.a1_max_officers()).flatten()
    }

    /// Resolve each A1 starbase's race upgrade after all definition keys exist.
    pub(crate) fn with_a1_officer_upgrades(mut self, enabled: bool, races: &std::collections::BTreeMap<String, String>, warnings: &mut Vec<Warning>) -> Self {
        self.a1_officer_policy = enabled;
        if !self.a1_officers() { return self; }
        let upgrades: std::collections::BTreeMap<String, ContentKey> = self.units()
            .filter(|u| u.a1_officer_upgrade_gain.is_some())
            .map(|u| (u.odf.clone(), u.key)).collect();
        let upgrade_keys: std::collections::BTreeSet<ContentKey> = upgrades.values().copied().collect();
        let native = self.profile == Profile::Sta1Classic;
        for (_, def) in &mut self.defs {
            let Def::Unit(base) = def else { continue };
            let Some(mut officers) = base.a1_base_officers else { continue };
            let file = format!("{}.odf", base.odf);
            let named = races.get(&base.race.to_ascii_lowercase()).and_then(|s| upgrades.get(s)).copied();
            let fallback = if !native && !races.contains_key(&base.race.to_ascii_lowercase()) {
                let candidates: std::collections::BTreeSet<_> = base.build.list.iter()
                    .filter(|item| upgrade_keys.contains(&item.key))
                    .map(|item| item.key).collect();
                if candidates.len() == 1 { candidates.iter().next().copied() } else { None }
            } else { None };
            officers.upgrade = named.or(fallback);
            if named.is_none() && fallback.is_some() {
                warnings.push(Warning::new(&file, "officer upgrade inferred from the only eligible build item"));
            }
            if races.contains_key(&base.race.to_ascii_lowercase()) && named.is_none() {
                warnings.push(Warning::new(&file, "race officerUpgradeODF does not name a defined upgrade"));
            }
            base.build.list.retain(|item| !upgrade_keys.contains(&item.key) || Some(item.key) == officers.upgrade);
            if let Some(key) = officers.upgrade && !base.build.list.iter().any(|item| item.key == key) {
                let name = upgrades.iter().find_map(|(name, value)| (*value == key).then_some(name.clone())).expect("upgrade key came from map");
                base.build.list.push(DefRef { odf: name, key });
            }
            base.a1_base_officers = Some(officers);
        }
        self.digest = digest_of(&self);
        self
    }

    /// Armada I's play-physics block (CON-52): `Some` only under
    /// `Sta1Classic` with a usable file. The movement model asks for it.
    pub fn a1_play_physics(&self) -> Option<&crate::A1Dynamics> {
        self.a1_play.as_ref().filter(|_| self.profile == Profile::Sta1Classic)
    }

    /// In Armada I an authored cloak-enabled special may fire during the cloak cycle.
    pub fn a1_cloaked_special(&self, weapon: &WeaponDef) -> bool {
        self.profile == Profile::Sta1Classic && !self.rules.legacy_a1_cloaked_specials()
            && weapon.a2_special.is_some() && weapon.base.cloak_enable == Some(true)
    }

    /// Fractional decommissioning uses the seat's resolved costs on the two hooks
    /// that support unused resources. Older recordings used the raw costs.
    pub fn scaled_recycle_cost(&self) -> bool {
        self.profile.is_fleet_ops4_family() && !self.rules.legacy_recycle_cost
    }

    pub fn with_rules(mut self, rules: crate::Rules) -> Self {
        // Every Armada II engine flies the same attack patterns (read from the executables, static).
        let rules = if self.profile.is_armada2() { rules } else { rules.without_cloverleaf_rule().without_a2_dogfight_rules() };
        self.rules = if self.profile == Profile::Sta1Classic { rules } else { rules.without_a1_rules() };
        self.digest = digest_of(&self);
        self
    }

    /// The names of the packs (mounted layers) this content came from, top
    /// first; empty for content built in code. Informational only (D10).
    pub fn packs(&self) -> &[String] {
        &self.packs
    }

    /// This database with these pack names (the digest does not change).
    pub fn with_packs(mut self, packs: Vec<String>) -> Self {
        self.packs = packs;
        self
    }

    /// The content lineage (the profile, D4) by its stable key.
    pub fn lineage(&self) -> &'static str {
        self.profile.name()
    }

    /// Load every unit and weapon definition from the ODFs of a mounted
    /// install (see [`crate::odf`]). ODFs that cannot make a definition are
    /// listed in the warnings, not errors.
    ///
    /// The profile is detected from the mod chain ([`Profile::detect`]); the
    /// database-wide features are the profile's defaults with the chain's
    /// `info.ini` `[Features]` applied, and each unit and weapon carries its
    /// own set with its ODF's `Feature_<name>` keys on top
    /// ([`unit_features`](ContentDb::unit_features)).
    ///
    /// The tech tree [`DEFAULT_TECH_TREE`] is loaded too when one is mounted
    /// (`.xml` or `.tt`, see [`TechTree::find`]) and gates building (SIM-09);
    /// without one `tech_tree()` is `None` and a warning says so.
    pub fn load(vfs: &sta_vfs::Vfs, index: &OdfIndex) -> Result<(ContentDb, Vec<Warning>)> {
        let detection = Profile::detect_with_source(vfs);
        let (db, mut warnings) = ContentDb::load_as(vfs, detection.profile, index)?;
        warnings.splice(0..0, detection.warnings);
        Ok((db, warnings))
    }

    /// [`load`](ContentDb::load) with the profile given instead of detected
    /// (a lobby choice, a test).
    pub fn load_as(vfs: &sta_vfs::Vfs, profile: Profile, index: &OdfIndex) -> Result<(ContentDb, Vec<Warning>)> {
        let (mut db, mut warnings) = crate::odf::load(vfs, profile, index)?;
        let extension_damage = profile.is_armada2() && crate::profile::a2fo_module_selected(vfs, "A2FOWeaponDamageControls");
        let intercept_timer = profile.is_armada2() && crate::profile::a2fo_module_selected(vfs, "A2FOPointDefenseCycles");
        for (_, def) in &mut db.defs {
            let Def::Weapon(weapon) = def else { continue };
            // The extension gates target search even without numbered delays
            // (guide pp. 543–544). Use the resolved scalar, including the weapon
            // class default. Unextended stock and Roots retain their own timers.
            if intercept_timer && weapon.kind == crate::WeaponKind::PointDefence && weapon.cannon_cycle.is_none() {
                weapon.cannon_cycle = Some(crate::def::CannonCycleDef {
                    delays: vec![weapon.refire], repeat_at: 0, ready_idle_reset: 0,
                });
            }
            let enabled = if profile == Profile::Native {
                weapon.features.as_ref().unwrap_or(&db.features).weapon_damage_controls
            } else {
                extension_damage && weapon.raw.bool("Feature_weapon_damage_controls") != Some(false)
            };
            if !enabled {
                weapon.damage_controls = None;
            }
        }
        let (races, race_warnings) = crate::Races::load(vfs, index);
        if profile.is_armada2() {
            db.owner_variants = Arc::new(variants::OwnerVariants::resolve(&db, &races.owner_suffixes));
        }
        db.load_collective_xp(vfs, &races, &mut warnings);
        db.race_officer_text = Arc::from(races.officer_texts());
        db.race_log_labels = Arc::from(races.log_label_table());
        db.race_preload_units = Arc::from(races.preload_table());
        db.race_script = Arc::from(races.script_values());
        db.race_officer_events = Arc::from(races.officer_event_table());
        db.race_alternative_biomatter = Arc::from(races.alternative_biomatter());
        db.race_colour_entries = Arc::from(races.mission_colour_entries(profile));
        db.set_game_events(sta_assets::audio::Events::load(vfs).block_names().iter().cloned().collect());
        if profile.has_fo_hook() {
            db.xp_denied = Arc::from(races.xp_denied_races());
            db.gift_denied = Arc::from(races.gift_denied());
        }
        // A bare content database has no race catalogue; keep its historical
        // quiet fallback while reporting malformed authored race metadata.
        if index.get("races").is_some() {
            warnings.extend(race_warnings);
            // #1763: a `race` that matches a race only when letter case is ignored.
            for unit in db.units() {
                if let Some(name) = races.case_mismatch(&unit.race) {
                    warnings.push(Warning::new(format!("{}.odf", unit.odf), format!(
                        "race \"{}\" matches race \"{name}\" only when letter case is ignored; the original games find no race for it and stop when such a unit is built; STA64 plays it as that race",
                        unit.race.trim())));
                }
            }
            if profile == Profile::Fo3 {
                for (_, def) in &mut db.defs {
                    let Def::Unit(unit) = def else { continue };
                    let Some(name) = unit.required_allied_race.take() else { continue };
                    unit.required_allied_race = races.allied_race_requirement(&name).unwrap_or_else(|| {
                        warnings.push(Warning::new(format!("{}.odf", unit.odf), format!(
                            "requiredAlliedRace \"{name}\" names no race (the race files' names compare with letter case); the original stops loading here, STA64 drops the requirement")));
                        None
                    });
                }
            }
        }
        let (rules, rule_warnings) = crate::Rules::load(vfs, &races, profile)?;
        let rules = rules
            .with_normal_weapon_tech(profile.is_fleet_ops4_family()
                && crate::profile::a2fo_module_selected(vfs, "A2FONormalWeaponTech"))
            .with_a2fo_muzzle_flashes(profile.is_armada2()
                && crate::profile::a2fo_module_selected(vfs, "A2FOMuzzleFlashes"))
            .with_a2fo_build_tooltips(profile.is_armada2()
                && crate::profile::a2fo_module_selected(vfs, "A2FOBuildTooltips"))
            .with_a2fo_yard_routing(profile.is_armada2() && crate::profile::yard_routing(vfs))
            .with_a2fo_station_rotation(profile == Profile::Fo4 || (profile.is_armada2()
                && crate::profile::a2fo_module_selected(vfs, "A2FOStationRotation")))
            .with_a2fo_module_technology(profile == Profile::FleetOps4
                && crate::profile::a2fo_module_selected(vfs, "A2FOFeaturePack"));
        warnings.extend(rule_warnings);
        if profile.is_armada2() {
            db.base_plan = crate::aip::base_plan(vfs, &mut warnings).map(Arc::new);
            db.plan_files = Arc::new(crate::aip::plan_files(vfs, &mut warnings));
        }
        if profile.is_original_game() {
            db.instant_action = Arc::new(crate::aip::instant_action_plans(vfs, profile, db.base_plan.as_deref(), &mut warnings));
        }
        if profile == Profile::Sta1Classic {
            let units = db.defs.iter_mut().filter_map(|(_, d)| match d {
                Def::Unit(unit) => Some(unit),
                Def::Weapon(_) => None,
            });
            warnings.extend(crate::a1_attack_paths::attach(vfs, units));
        }
        crate::unit::add_system_hit_point_bonus(
            db.defs.iter_mut().filter_map(|(_, d)| match d {
                Def::Unit(unit) => Some(unit),
                Def::Weapon(_) => None,
            }),
            &rules.cfg,
            profile,
        );
        let (db, radius_warnings) = db.with_rules(rules).with_launch_points_warned(vfs);
        warnings.extend(radius_warnings);
        // Armada I has no formation files (its grid is built in code, ADR 0011 G3).
        let db = if profile == Profile::Sta1Classic {
            db
        } else {
            let (formations, formation_warnings) = crate::Formations::load(vfs);
            warnings.extend(formation_warnings);
            let db = db.with_formations(formations);
            // Only the Armada II family's freighter node choice reads the threat map.
            if profile.is_armada2() {
                let (strategic_map, map_warnings) = crate::StrategicMap::load(vfs);
                warnings.extend(map_warnings);
                // Mission seats take their map's colour entry from it (`sta_mission::start_stock`).
                let (palette, palette_warnings) = crate::TeamPalette::load(vfs, profile);
                warnings.extend(palette_warnings);
                db.with_strategic_map(strategic_map).with_team_palette(palette)
            } else {
                db
            }
        };
        let db = db
            .with_resources(ResourceModel::from_strings(profile, &crate::StringTable::load(vfs)))
            .with_packs(vfs.layers().iter().map(|l| l.name().to_owned()).collect());
        if db.is_empty() {
            return Ok((db, warnings));
        }
        // The skirmish tree: `tech1`, from the top-most layer that has one.
        // A map may name another (CON-07/UI); `with_tech_tree` swaps it.
        match TechTree::from_vfs_for_profile(vfs, DEFAULT_TECH_TREE, profile) {
            Ok(Some((tree, w))) if !tree.is_empty() || (db.rules.a2fo_module_technology() && tree.has_module_technologies()) => {
                warnings.extend(w);
                Ok((db.with_tech_tree(tree), warnings))
            }
            Ok(Some((_, w))) => {
                warnings.extend(w);
                warnings.push(Warning::new(DEFAULT_TECH_TREE, "tech tree has no entries; building is not gated"));
                Ok((db, warnings))
            }
            Ok(None) => {
                warnings.push(Warning::new(DEFAULT_TECH_TREE, "no tech tree found; building is not gated"));
                Ok((db, warnings))
            }
            Err(crate::ContentError::MalformedTechTree(warning)) => {
                warnings.push(warning);
                warnings.push(Warning::new(DEFAULT_TECH_TREE, "tech tree is malformed; building is not gated"));
                Ok((db, warnings))
            }
            Err(error) => Err(error),
        }
    }

    /// This database with builder launch points, collision radii and authored
    /// repair attachment geometry read from simulation SODs, then re-digested.
    pub fn with_launch_points(self, vfs: &sta_vfs::Vfs) -> ContentDb {
        self.with_launch_points_warned(vfs).0
    }

    /// [`with_launch_points`](ContentDb::with_launch_points) and warnings for
    /// unreadable collision geometry or authored repair nodes that cannot resolve.
    pub fn with_launch_points_warned(mut self, vfs: &sta_vfs::Vfs) -> (ContentDb, Vec<Warning>) {
        let gate_weapons: std::collections::BTreeSet<_> = self.defs.iter().filter_map(|(name, d)| {
            if let Def::Weapon(w) = d
                && w.a2_special.is_some_and(|s| s.effect == crate::A2Effect::TranswarpGate)
            {
                Some(name.clone())
            } else {
                None
            }
        }).collect();
        let torpedo_weapons = self.defs.iter().filter_map(|(name, def)| {
            match def {
                Def::Weapon(w) if self.profile.is_stock_armada()
                    && w.kind == crate::WeaponKind::Projectile && self.weapon_features(w).ordnance_flight
                    && crate::weapon::TORPEDO_CLASSES.contains(&w.class.0.as_str()) => Some(name.clone()),
                _ => None,
            }
        }).collect();
        // First: the build launch reads each unit's class radius.
        let mut warnings = crate::launch::attach_radii(vfs, self.defs.iter_mut().filter_map(|(_, d)| if let Def::Unit(u) = d { Some(u) } else { None }), self.profile);
        warnings.extend(crate::launch::attach(
            vfs,
            self.defs.iter_mut().filter_map(|(_, d)| if let Def::Unit(u) = d { Some(u) } else { None }),
            &gate_weapons,
            &torpedo_weapons,
            self.profile,
        ));
        crate::model_sphere::attach(vfs, self.defs.iter_mut().filter_map(|(_, d)| if let Def::Unit(u) = d { Some(u) } else { None }));
        warnings.extend(crate::repair_geometry::attach(vfs, self.defs.iter_mut().filter_map(|(_, d)| if let Def::Unit(u) = d { Some(u) } else { None }), self.profile));
        if self.profile == Profile::Native {
            crate::native_muzzle::attach(vfs, self.defs.iter_mut().filter_map(|(_, def)| {
                if let Def::Unit(unit) = def { Some(unit) } else { None }
            }));
        }
        self.digest = digest_of(&self);
        (self, warnings)
    }

    /// Resolve indexed native and extended research lists once every pod is known.
    pub(crate) fn with_research_builds_warned(mut self) -> (ContentDb, Vec<Warning>) {
        use std::collections::{BTreeMap, BTreeSet};
        let mut warnings = Vec::new();
        let pods: BTreeMap<String, (ContentKey, Option<crate::SystemUpgrade>)> = self
            .units()
            .map(|u| (u.odf.to_ascii_lowercase(), (u.key, u.system_upgrade)))
            .collect();
        for (_, def) in &mut self.defs {
            let Def::Unit(station) = def else { continue };
            if station.class.0 != "research" || crate::unit::explicit_research(station) {
                continue;
            }
            let odf = &station.raw;
            let primary: BTreeMap<usize, &str> = crate::odf::numbered(odf, "builditem")
                .into_iter()
                .map(|(i, raw)| (i as usize, raw))
                .collect();
            // Armada I has no `secondaryBuildItem#` (read from the executable, static).
            let reads_secondary = self.profile != Profile::Sta1Classic;
            let secondary: BTreeMap<usize, &str> = crate::odf::numbered(odf, "secondarybuilditem")
                .into_iter()
                .filter(|_| reads_secondary)
                .map(|(i, raw)| (i as usize, raw))
                .collect();
            let mut extended = BTreeMap::<(u32, usize), &str>::new();
            for key in odf.keys() {
                let lower = key.to_ascii_lowercase();
                let Some(rest) = lower.strip_prefix("tier") else {
                    continue;
                };
                let Some((tier, index)) = rest.split_once("builditem") else {
                    continue;
                };
                if let (Ok(tier), Ok(index), Some(raw)) =
                    (tier.parse::<u32>(), index.parse::<usize>(), odf.raw(key))
                {
                    let slots = if tier == 0 { 57 } else { 58 };
                    if tier <= 14 && index < slots {
                        extended.insert((tier, index), raw);
                    } else {
                        warnings.push(Warning::new(
                            format!("{}.odf", station.odf),
                            format!("{key} exceeds the upgrade station tier or slot limit; ignored"),
                        ));
                    }
                }
            }
            if secondary.is_empty() && extended.is_empty() {
                continue;
            }
            let mut indices: BTreeSet<usize> = primary
                .keys()
                .copied()
                .chain(secondary.keys().copied())
                .collect();
            indices.extend(extended.keys().map(|(_, index)| *index));
            let file = format!("{}.odf", station.odf);
            let value = |raw: &str| {
                let stem = crate::odf::stem(raw);
                if stem.is_empty() || stem == "null" {
                    None
                } else {
                    pods.get(&stem).copied()
                }
            };
            let valid_override = |raw: &str,
                                  tier: u32,
                                  previous: Option<crate::SystemUpgrade>,
                                  warnings: &mut Vec<Warning>| {
                let stem = crate::odf::stem(raw);
                if stem.is_empty() || stem == "null" {
                    return Some(None);
                }
                match value(raw) {
                    Some((key, Some(upgrade)))
                        if upgrade.tier == tier + 2
                            && previous.is_none_or(|p| p.system == upgrade.system) =>
                    {
                        Some(Some((key, Some(upgrade))))
                    }
                    _ => {
                        warnings.push(Warning::new(&file, format!("tier{tier}BuildItem references invalid or mismatched pod {stem}; ignored")));
                        None
                    }
                }
            };
            for index in indices {
                let base = primary.get(&index).and_then(|raw| value(raw));
                let mut current = base;
                if let Some(raw) = extended.get(&(0, index))
                    && let Some(replacement) = valid_override(raw, 0, None, &mut warnings)
                {
                    current = replacement;
                }
                let primary_key = current.map(|(key, _)| key);
                let mut successors = Vec::new();
                let mut previous = current.and_then(|(_, upgrade)| upgrade);
                let mut next = secondary.get(&index).and_then(|raw| value(raw));
                if let Some(raw) = secondary.get(&index) {
                    let name = crate::odf::stem(raw);
                    if !name.is_empty() && name != "null" && next.is_none() {
                        warnings.push(Warning::new(&file, format!("secondaryBuildItem{index} references undefined unit {name}; ignored")));
                    }
                }
                if let Some((_, upgrade)) = next {
                    let wrong_tier = upgrade.is_some_and(|u| u.tier != 3);
                    let wrong_chain = previous.is_some_and(|p| upgrade.is_none_or(|u| u.system != p.system));
                    if wrong_tier || wrong_chain {
                        warnings.push(Warning::new(&file, format!("secondaryBuildItem{index} is not a matching tier-3 pod; ignored")));
                        next = None;
                    }
                }
                if let Some(raw) = extended.get(&(1, index))
                    && let Some(replacement) = valid_override(raw, 1, previous, &mut warnings)
                {
                    next = replacement;
                }
                if let Some((key, upgrade)) = next {
                    successors.push(key);
                    previous = upgrade;
                } else {
                    previous = None;
                }
                for tier in 2..=14 {
                    let Some(raw) = extended.get(&(tier, index)) else {
                        continue;
                    };
                    if successors.len() != (tier - 1) as usize || previous.is_none() {
                        warnings.push(Warning::new(
                            &file,
                            format!(
                                "tier{tier}BuildItem{index} has no preceding pod tier; ignored"
                            ),
                        ));
                        continue;
                    }
                    match valid_override(raw, tier, previous, &mut warnings) {
                        Some(Some((key, upgrade))) => {
                            successors.push(key);
                            previous = upgrade;
                        }
                        Some(None) => {
                            previous = None;
                        }
                        None => {}
                    }
                }
                station.research_build.push(crate::ResearchBuildSlot {
                    index,
                    primary: primary_key,
                    successors,
                });
            }
        }
        self.digest = digest_of(&self);
        (self, warnings)
    }

    /// This database gated by `tree` (replacing any), with the digest
    /// recomputed.
    pub fn with_tech_tree(mut self, mut tree: TechTree) -> ContentDb {
        if TechTree::fleet_ops_reader(self.profile) {
            tree.drop_unknown_requirement_objects(|odf| self.key(odf).is_some());
        }
        self.tech = Some(Arc::new(tree));
        self.digest = digest_of(&self);
        self
    }

    /// The database gated by the tech tree a map names with its header key
    /// `techTreeFilename` (also used for a match's selected tech level).
    /// The Evolution and Roots hooks select the named format. Other
    /// profiles use [`TechTree::find`] by stem. Returns `Some` when that
    /// swaps the tree. An empty name,
    /// `none`, or the tree already in use gives `None` (keep this database). A
    /// tree the mount lacks, that fails to load or that has no entries gives
    /// `None` and a warning saying whether a tree remains active.
    /// Read from the executable, static (Armada I and II): the
    /// game plays with the tree its map names.
    pub fn with_map_tech_tree(&self, vfs: &sta_vfs::Vfs, name: &str) -> (Option<ContentDb>, Vec<Warning>) {
        let name = name.trim();
        // The 4.x hooks dispatch on the requested extension, even when the
        // other format is mounted with the same stem (measured, #1961).
        let exact = self.profile.is_fleet_ops4_family();
        let key = |n: &str| {
            let n = n.trim().rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
            if exact { n } else { n.strip_suffix(".tt").or_else(|| n.strip_suffix(".xml")).map(str::to_owned).unwrap_or(n) }
        };
        let file = key(name);
        if file.is_empty() || file == "none" || self.tech.as_ref().is_some_and(|t| key(&t.name) == file) {
            return (None, Vec::new());
        }
        let result = if exact {
            if !file.ends_with(".tt") && !file.ends_with(".xml") {
                return (None, vec![Warning::new(name, "expected a .tt or .xml tech tree filename; the current tree stays")]);
            }
            TechTree::from_vfs_file(vfs, &file, self.profile)
        } else {
            TechTree::from_vfs_for_profile(vfs, &file, self.profile)
        };
        match result {
            Ok(Some((tree, w))) if !tree.is_empty() || (self.rules.a2fo_module_technology() && tree.has_module_technologies()) => {
                (Some(self.clone().with_tech_tree(tree)), w)
            }
            Ok(Some((_, mut w))) => {
                w.push(self.tree_warning(name, "map tech tree has no entries"));
                (None, w)
            }
            Ok(None) => (None, vec![self.tree_warning(name, "map tech tree not found in the mount")]),
            Err(e) => (None, vec![self.tree_warning(name, format_args!("map tech tree unreadable ({e})"))]),
        }
    }

    fn tree_warning(&self, name: &str, error: impl std::fmt::Display) -> Warning {
        let state = if self.tech.is_some() { "the current tree stays" } else { "no tech tree is active" };
        Warning::new(name, format!("{error} ({state})"))
    }

    /// [`Self::with_map_tech_tree`] for the map named `map` (a file stem under
    /// `bzn/`, `.bzn` then `.sol`): the tree its header names. It is for tools
    /// that rebuild the content of a game they did not start (the bench's
    /// capture check; not `sta-bench desync`, whose lobby matches keep the
    /// default tree); the game itself has the parsed map and calls
    /// [`Self::with_map_tech_tree`] with its `techTreeFilename`. A map that
    /// cannot be read leaves the current tree, with a warning. The capture check
    /// always applies the map's tree, which is right only while lobby matches
    /// are never captured.
    pub fn with_named_map_tech_tree(&self, vfs: &sta_vfs::Vfs, map: &str) -> (Option<ContentDb>, Vec<Warning>) {
        let Some(read) = vfs.read(&format!("bzn/{map}.bzn")).or_else(|| vfs.read(&format!("bzn/{map}.sol"))) else {
            return (None, vec![Warning::new(map, "map not found in the mount; its tech tree is not applied")]);
        };
        match read.map_err(|e| e.to_string()).and_then(|d| sta_bzn::parse(&d).map_err(|e| e.to_string())) {
            Ok(m) => self.with_map_tech_tree(vfs, &m.tech_tree_file),
            Err(e) => (None, vec![Warning::new(map, format!("map unreadable ({e}); its tech tree is not applied"))]),
        }
    }

    /// Build a database from definitions made in code (fakes) or JSON5.
    pub fn builder() -> ContentBuilder {
        ContentBuilder::default()
    }

    pub fn key(&self, odf: &str) -> Option<ContentKey> {
        // The names are lower case: compare against `odf` lowered byte by byte, as
        // `to_ascii_lowercase` would, without allocating it.
        let lowered = || odf.bytes().map(|b| b.to_ascii_lowercase());
        self.defs.binary_search_by(|(n, _)| n.bytes().cmp(lowered())).ok().map(|i| ContentKey(i as u32))
    }

    /// The (lower-cased) name of a key.
    pub fn name(&self, k: ContentKey) -> Option<&str> {
        self.defs.get(k.0 as usize).map(|(n, _)| n.as_str())
    }

    pub fn unit(&self, k: ContentKey) -> Option<&UnitDef> {
        match self.defs.get(k.0 as usize) {
            Some((_, Def::Unit(u))) => Some(u),
            _ => None,
        }
    }

    /// Whether an effective research chain's held pod satisfies an earlier
    /// prerequisite at the same indexed station slot.
    pub fn research_satisfies(&self, held: ContentKey, required: ContentKey) -> bool {
        if held == required { return true; }
        let (Some(held_upgrade), Some(required_upgrade)) = (
            self.unit(held).and_then(|unit| unit.system_upgrade),
            self.unit(required).and_then(|unit| unit.system_upgrade),
        ) else { return false; };
        if held_upgrade.system != required_upgrade.system || held_upgrade.tier <= required_upgrade.tier { return false; }
        self.units().filter(|unit| unit.class.0 == "research").any(|station| {
            station.research_build.iter().any(|slot| {
                let mut chain = slot.primary.into_iter().chain(slot.successors.iter().copied());
                let required_index = chain.clone().position(|key| key == required);
                let held_index = chain.position(|key| key == held);
                matches!((required_index, held_index), (Some(required), Some(held)) if held > required)
            })
        })
    }

    /// Tier-2 pod whose independent stat survives replacement by this pod.
    /// A shared successor with conflicting primaries has no inferred value.
    pub fn research_primary(&self, successor: ContentKey) -> Option<crate::SystemUpgrade> {
        let system = self.unit(successor)?.system_upgrade?.system;
        let mut primaries = self.units().flat_map(|u| &u.research_build)
            .filter(|slot| slot.successors.contains(&successor))
            .filter_map(|slot| self.unit(slot.primary?)?.system_upgrade)
            .filter(|pod| pod.system == system && pod.tier == 2);
        let first = primaries.next()?;
        primaries.all(|pod| pod == first).then_some(first)
    }

    /// The aperture ODF named by a yard, resolved through the mounted data.
    pub fn launch_wormhole(&self, builder: &UnitDef) -> Option<&UnitDef> {
        let name = crate::odf::stem(builder.raw.str("wormhole")?);
        self.key(&name).and_then(|key| self.unit(key)).filter(|unit| unit.class.0 == "wormhole_obj")
    }

    /// Whether a hit of ordnance from weapon `k` is registered by the craft it hits: its last attacker, the time of the
    /// last enemy hit, the under-attack line and the distress call. `registerTargetHit = 0` turns that off under the
    /// Fleet Operations hooks (read from the hooks, static); the damage is dealt all the same.
    pub fn registers_target_hit(&self, k: ContentKey) -> bool {
        self.weapon(k).is_none_or(|w| !w.fleet_policy.suppress_retaliation)
    }

    pub fn weapon(&self, k: ContentKey) -> Option<&WeaponDef> {
        match self.defs.get(k.0 as usize) {
            Some((_, Def::Weapon(w))) => Some(w),
            _ => None,
        }
    }

    /// Unit definitions in key order.
    pub fn units(&self) -> impl Iterator<Item = &UnitDef> {
        self.defs.iter().filter_map(|(_, d)| match d {
            Def::Unit(u) => Some(u),
            _ => None,
        })
    }

    /// Weapon definitions in key order.
    pub fn weapons(&self) -> impl Iterator<Item = &WeaponDef> {
        self.defs.iter().filter_map(|(_, d)| match d {
            Def::Weapon(w) => Some(w),
            _ => None,
        })
    }

    /// Number of definitions (keys run from 0 to this).
    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }

    /// The first eight bytes of the content [`digest`](ContentDb::digest):
    /// replays and snapshots carry it, and every sim digest folds it in
    /// (SIM-01), so tick 0 already tells different content apart.
    pub fn hash(&self) -> u64 {
        self.digest.hash64()
    }

    /// The digest's entries as older files have them, without the part for the fields they left out.
    pub fn older_entries(&self) -> impl Iterator<Item = DigestEntry> + '_ {
        sim_fields::older(self.digest.entries())
    }

    /// For legacy saves and replays whose match options predate dogfighting.
    /// Match against exactly the same rules with the newly used A1 fields removed.
    pub fn matches_pre_directors_cut_hash(&self, hash: u64) -> bool {
        self.profile == Profile::Sta1Classic
            && ContentDigest::from_entries(self.older_entries().filter(|entry| {
                !entry.key.starts_with("a1-dogfight:") && !entry.key.starts_with(A1_AREA_CANNON)
                    && !entry.key.starts_with(A1_SPECIAL_AREA_CANNON)
                    && !command_policy_entry(&entry.key)
                    && !matches!(entry.key.as_str(), "RTS_CFG.h:ANCHOR_RADIUS" | "RTS_CFG.h:ANCHOR_PURSUIT_POINT_ANGLE")
            }).collect()).hash64() == hash
    }

    /// Saved games before format 62 did not include damaged sensor ranges in the content hash.
    pub fn matches_pre_damaged_scan_hash(&self, hash: u64) -> bool {
        self.profile.is_armada2() && ContentDigest::from_entries(self.older_entries()
            .filter(|entry| entry.key != "content:damaged-scan" && !entry.key.starts_with("repair-dock:") && !command_policy_entry(&entry.key)).collect()).hash64() == hash
    }

    /// Earlier yard queues did not use ship bounds or the station's default repair node.
    pub fn matches_pre_repair_dock_hash(&self, hash: u64) -> bool {
        self.profile.is_armada2() && ContentDigest::from_entries(self.older_entries()
            .filter(|entry| !entry.key.starts_with("repair-dock:") && !command_policy_entry(&entry.key)).collect()).hash64() == hash
    }

    /// Older snapshots did not include the command policy content entries.
    pub fn matches_pre_command_policy_hash(&self, hash: u64) -> bool {
        ContentDigest::from_entries(self.older_entries()
            .filter(|entry| !command_policy_entry(&entry.key)).collect()).hash64() == hash
    }

    /// Alpha snapshots first digested Cloverleaf geometry, colony beams and
    /// the independent Fleet Ops 4 cannon and ordnance-defence rules.
    pub fn matches_pre_alpha_parity_hash(&self, hash: u64) -> bool {
        matches!(self.profile, Profile::Sta2Classic | Profile::FleetOps4)
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreAlpha)).hash64() == hash
    }

    /// Snapshots written before Fleet Operations 4 tracked experience.
    pub fn matches_pre_rank_hash(&self, hash: u64) -> bool {
        self.profile == Profile::FleetOps4
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreRanks)).hash64() == hash
    }

    /// Stock snapshots written before black-hole gravity was digested.
    pub fn matches_pre_black_hole_hash(&self, hash: u64) -> bool {
        self.profile == Profile::Sta2Classic
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreBlackHole)).hash64() == hash
    }

    /// Stock snapshots written before anti-matter mine flight was digested.
    pub fn matches_pre_stock_mine_hash(&self, hash: u64) -> bool {
        self.profile.is_stock_armada()
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreMineFlight)).hash64() == hash
    }

    /// Stock snapshots before the gravity mine motion and hero destruction rules.
    pub fn matches_pre_stock_combat_hash(&self, hash: u64) -> bool {
        self.profile.is_stock_armada()
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreStockCombat)).hash64() == hash
    }

    /// Stock snapshots before Armada I dying phases and deferred self-destruct explosions.
    pub fn matches_pre_stock_death_hash(&self, hash: u64) -> bool {
        self.profile.is_stock_armada()
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreStockDeath)).hash64() == hash
    }

    /// Stock snapshots before model-derived mine shield collision.
    pub fn matches_pre_mine_shield_hash(&self, hash: u64) -> bool {
        self.profile.is_stock_armada()
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreMineShield)).hash64() == hash
    }

    /// Armada I snapshots before ordinary torpedoes used missile flight.
    pub fn matches_pre_stock_missile_hash(&self, hash: u64) -> bool {
        self.profile.is_stock_armada()
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreStockMissile)).hash64() == hash
    }

    /// Armada I snapshots written before the moon's `infinite` flag was digested.
    pub fn matches_pre_infinite_moon_hash(&self, hash: u64) -> bool {
        self.profile == Profile::Sta1Classic
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreInfiniteMoon)).hash64() == hash
    }

    /// Armada I snapshots before the team's maximum dilithium affected gameplay.
    pub fn matches_pre_dilithium_cap_hash(&self, hash: u64) -> bool {
        self.profile == Profile::Sta1Classic
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreDilithiumCap)).hash64() == hash
    }

    /// Armada I content before Director’s Cut attack paths were included in the digest.
    pub fn matches_pre_a1_attack_paths_hash(&self, hash: u64) -> bool {
        self.profile == Profile::Sta1Classic
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreA1AttackPaths)).hash64() == hash
    }

    /// Armada I content before phaser endpoints were included in the digest.
    pub fn matches_pre_a1_beam_hardpoints_hash(&self, hash: u64) -> bool {
        self.profile == Profile::Sta1Classic
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreA1BeamHardpoints)).hash64() == hash
    }

    /// Armada I content before black-hole navigation and collision settings were digested.
    pub fn matches_pre_a1_black_hole_pathing_hash(&self, hash: u64) -> bool {
        self.profile == Profile::Sta1Classic
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreA1BlackHolePathing)).hash64() == hash
    }

    /// Armada I content before Containment Breach disabled life support.
    pub fn matches_pre_a1_containment_breach_hash(&self, hash: u64) -> bool {
        self.profile == Profile::Sta1Classic
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreA1ContainmentBreach)).hash64() == hash
    }

    fn pre_a1_area_cannon_digest(&self, retain_regular: bool) -> Option<ContentDigest> {
        (self.profile == Profile::Sta1Classic).then(|| ContentDigest::from_entries(self.older_entries()
            .filter(|entry| !is_a1_asteroid_rule(&entry.key) && !is_a1_attitude_rule(&entry.key)
                && !entry.key.starts_with(A1_CLOAKED_SPECIAL) && !entry.key.starts_with(A1_SPECIAL_AREA_CANNON)
                && (retain_regular || !entry.key.starts_with(A1_AREA_CANNON))).collect()))
    }

    fn pre_a1_movement_digest(&self) -> Option<ContentDigest> {
        (self.profile == Profile::Sta1Classic).then(|| ContentDigest::from_entries(self.older_entries()
            .filter(|entry| !is_a1_asteroid_rule(&entry.key) && !is_a1_attitude_rule(&entry.key)
                && !entry.key.starts_with(A1_CLOAKED_SPECIAL)).collect()))
    }

    fn pre_a1_attitude_digest(&self) -> Option<ContentDigest> {
        (self.profile == Profile::Sta1Classic).then(|| ContentDigest::from_entries(self.older_entries()
            .filter(|entry| !is_a1_attitude_rule(&entry.key) && !entry.key.starts_with(A1_CLOAKED_SPECIAL)).collect()))
    }

    fn remove_a1_attitude(&mut self) {
        if let Some(play) = &mut self.a1_play {
            play.attitude = None;
        }
        for (_, def) in &mut self.defs {
            if let Def::Unit(def) = def && let Some(dynamics) = &mut def.a1_combat_dynamics {
                dynamics.attitude = None;
            }
        }
    }

    pub fn matches_pre_a1_attitude_hash(&self, hash: u64) -> bool {
        self.pre_a1_attitude_digest().is_some_and(|digest| digest.hash64() == hash)
    }

    /// Preserve the planar combat controller of an older Armada I recording.
    pub fn with_legacy_a1_attitude(&self, hash: u64) -> Option<Self> {
        let digest = self.pre_a1_attitude_digest().filter(|digest| digest.hash64() == hash)?;
        let mut legacy = self.clone();
        legacy.remove_a1_attitude();
        legacy.rules.use_legacy_a1_cloaked_specials();
        legacy.digest = digest;
        Some(legacy)
    }

    fn pre_a1_cloaked_specials_digest(&self) -> Option<ContentDigest> {
        (self.profile == Profile::Sta1Classic).then(|| ContentDigest::from_entries(self.older_entries()
            .filter(|entry| !entry.key.starts_with(A1_CLOAKED_SPECIAL)).collect()))
    }

    pub fn matches_pre_a1_cloaked_specials_hash(&self, hash: u64) -> bool {
        self.pre_a1_cloaked_specials_digest().is_some_and(|digest| digest.hash64() == hash)
    }

    pub fn with_legacy_a1_cloaked_specials(&self, hash: u64) -> Option<Self> {
        let digest = self.pre_a1_cloaked_specials_digest().filter(|digest| digest.hash64() == hash)?;
        let mut legacy = self.clone();
        legacy.rules.use_legacy_a1_cloaked_specials();
        legacy.digest = digest;
        Some(legacy)
    }

    fn legacy_feature_digest(&self, hash: u64) -> Option<(ContentDigest, u16)> {
        let rules = [
            "module:a2fonormalweapontech", WEAPON_DAMAGE_CONTROLS, "module:a2fostationrotation",
            // The name rule entered the hash after format 39 shipped. Restore
            // the old hash here. Only the journal version decides whether to draw.
            MODULE_TECHNOLOGY,
            NEBULA_SENSORS,
            CRAFT_NAME_RULE,
            DIRECT_MINING,
            RECYCLE_COST,
        ];
        let station_margins = "station-placement-margins:";
        let removed = |mask: u16, index: usize| mask & (1 << index) != 0;
        let entries: Vec<_> = self.older_entries().collect();
        let available = rules.map(|prefix| entries.iter().any(|entry| entry.key.starts_with(prefix)));
        for mask in 1..(1 << rules.len()) {
            if available.iter().enumerate().any(|(i, has)| removed(mask, i) && !has) {
                continue;
            }
            let digest = ContentDigest::from_entries(entries.iter().filter(|entry| {
                !(rules.iter().enumerate().any(|(i, rule)| removed(mask, i) && entry.key.starts_with(rule))
                    || removed(mask, 2) && entry.key.starts_with(station_margins))
            }).cloned().collect());
            if digest.hash64() == hash {
                return Some((digest, mask));
            }
        }
        None
    }

    /// Older journals and saves always filled the hold, even on a zero-duration Roots beam.
    pub fn direct_mining_credit(&self, beam: &WeaponDef) -> bool {
        !self.rules.legacy_mining_cargo && crate::weapon::direct_mining_credit(self.profile, beam)
    }

    pub fn matches_legacy_feature_hash(&self, hash: u64) -> bool {
        self.legacy_feature_digest(hash).is_some()
    }

    pub fn with_legacy_feature_rules(&self, hash: u64) -> Option<Self> {
        let (digest, removed) = self.legacy_feature_digest(hash)?;
        let mut legacy = self.clone();
        if removed & 1 != 0 {
            legacy.rules = legacy.rules.with_normal_weapon_tech(false);
        }
        if removed & 2 != 0 {
            for (_, def) in &mut legacy.defs {
                if let Def::Weapon(weapon) = def {
                    weapon.damage_controls = None;
                }
            }
        }
        if removed & 4 != 0 {
            legacy.rules = legacy.rules.with_a2fo_station_rotation(false);
        }
        if removed & 8 != 0 {
            legacy.rules = legacy.rules.with_a2fo_module_technology(false);
        }
        if removed & 16 != 0 {
            legacy.rules = legacy.rules.with_legacy_nebula_sensors();
        }
        if removed & 64 != 0 {
            legacy.rules.legacy_mining_cargo = true;
        }
        if removed & 128 != 0 {
            legacy.rules.legacy_recycle_cost = true;
        }
        legacy.digest = digest;
        Some(legacy)
    }

    /// Whether a snapshot used the earlier Armada I movement rules.
    pub fn matches_pre_a1_movement_hash(&self, hash: u64) -> bool {
        self.pre_a1_movement_digest().is_some_and(|digest| digest.hash64() == hash)
    }

    /// Play old Armada I replays with their original formation pace and asteroid routing.
    pub fn with_legacy_a1_movement(&self, hash: u64) -> Option<Self> {
        let digest = self.pre_a1_movement_digest().filter(|digest| digest.hash64() == hash)?;
        let mut legacy = self.clone();
        legacy.rules.use_legacy_a1_movement();
        legacy.rules.use_legacy_a1_cloaked_specials();
        legacy.remove_a1_attitude();
        legacy.digest = digest;
        Some(legacy)
    }

    /// The replay header selects queue semantics without changing authored content.
    pub fn with_legacy_fo_queues(&self) -> Self {
        let mut legacy = self.clone();
        legacy.rules.legacy_fo_queues = true;
        legacy
    }

    /// Restore the rules of journals that predate both repeat orders and name draws.
    pub fn with_pre_repeat_rules(&self) -> Self {
        let mut legacy = self.clone();
        legacy.rules.pre_name_journal = true;
        legacy.rules.legacy_fo_queues = self.profile.is_fleet_ops4_family();
        legacy
    }

    /// Preserve the tactical scout rules of an older replay with the same content hash.
    pub fn with_legacy_a1_scouting(&self) -> Self {
        let mut legacy = self.clone();
        legacy.rules.use_legacy_a1_scouting();
        legacy
    }

    /// Whether the snapshot used single-target fire for regular Armada I area cannons.
    pub fn matches_pre_a1_area_cannon_hash(&self, hash: u64) -> bool {
        self.pre_a1_area_cannon_digest(false).is_some_and(|digest| digest.hash64() == hash)
    }

    /// Whether the snapshot predates applying the area launcher to special ordnance.
    pub fn matches_pre_a1_special_area_cannon_hash(&self, hash: u64) -> bool {
        self.pre_a1_area_cannon_digest(true).is_some_and(|digest| digest.hash64() == hash)
    }

    /// The older definitions a matching replay must use to follow its original shot sequence.
    pub fn with_legacy_a1_area_cannons(&self, hash: u64) -> Option<Self> {
        let (retain_regular, digest) = [true, false].into_iter().find_map(|retain_regular| {
            self.pre_a1_area_cannon_digest(retain_regular).filter(|digest| digest.hash64() == hash)
                .map(|digest| (retain_regular, digest))
        })?;
        let mut legacy = self.clone();
        legacy.rules.use_legacy_a1_movement();
        legacy.rules.use_legacy_a1_cloaked_specials();
        legacy.remove_a1_attitude();
        for (_, def) in &mut legacy.defs {
            if let Def::Weapon(weapon) = def && (!retain_regular || weapon.base.special == Some(true)) {
                weapon.a1_area_cannon = None;
            }
        }
        legacy.digest = digest;
        Some(legacy)
    }

    /// Stock snapshots written before regular artillery was digested.
    pub fn matches_pre_stock_artillery_hash(&self, hash: u64) -> bool {
        self.profile.is_stock_armada()
            && ContentDigest::from_entries(digest_entries(self, ContentEra::PreStockArtillery)).hash64() == hash
    }

    /// Fleet Operations stock slots 0–3 and crew at slot 4.
    pub fn allows_resource_gift(&self, race: &str, slot: u8) -> bool {
        self.profile.has_fo_hook() && slot <= 4
            && !self.gift_denied.iter().any(|(key, mask)| key.eq_ignore_ascii_case(race) && mask & (1 << slot) != 0)
    }

    /// The native race flag defaults to allowing experience. Every Fleet Operations hook build
    /// reads `canGainXP` (read from the hooks, static).
    pub fn race_earns_xp(&self, race: &str) -> bool {
        self.profile.has_fo_hook() && !self.xp_denied.iter().any(|name| name.eq_ignore_ascii_case(race))
    }

    /// A Fleet Operations BuildYard disposes of itself on successful completion, after the
    /// underlying shipyard launches the product: the same routine in every hook build (read from the
    /// hooks, static).
    pub fn is_single_use_yard(&self, def: &UnitDef) -> bool {
        self.profile.has_fo_hook() && def.class.0 == "buildyard"
    }

    pub fn build_modules<'a>(&self, def: &'a UnitDef) -> Option<&'a crate::modules::BuildModules> {
        self.is_single_use_yard(def).then_some(def.modules.as_ref()).flatten()
    }

    /// The keyed digest of every resolved sim-visible rule (D10): what
    /// peers compare, and what names the first differing key when they
    /// disagree. See [`crate::digest`].
    pub fn digest(&self) -> &ContentDigest {
        &self.digest
    }

    pub fn profile(&self) -> Profile {
        self.profile
    }

    /// What the game calls its stock slots (the install's string table over
    /// the profile's words).
    pub fn resources(&self) -> &ResourceModel {
        &self.resources
    }

    /// This database with these slot names.
    pub fn with_resources(mut self, resources: ResourceModel) -> ContentDb {
        self.resources = resources;
        self.digest = digest_of(&self);
        self
    }

    /// The explosion and shockwave definitions the units name, and the chunk settings
    /// (#1153). Empty for content built in code. Not in the digest.
    pub fn explosions(&self) -> &crate::ExplosionTable {
        &self.explosions
    }

    /// The explosion a unit's `fireball` names, when it resolved.
    pub fn explosion_of(&self, u: &UnitDef) -> Option<&crate::ExplosionDef> {
        self.explosions.explosion(u.fx.explosion.as_deref()?)
    }

    /// The explosion a unit's `selfDestruct` names, when it resolved.
    pub fn self_destruct_explosion_of(&self, u: &UnitDef) -> Option<&crate::ExplosionDef> {
        self.explosions.explosion(u.stats.self_destruct.as_deref()?)
    }

    /// The unit the rumble explosion `explosion` builds on its first frame (`createObject`, Fleet Operations
    /// hooks only; read from the hooks, static), if any.
    pub fn explosion_object(&self, explosion: &str) -> Option<ContentKey> {
        self.sim_explosions.objects.get(&crate::odf::stem(explosion)).copied()
    }

    /// Whether the explosion `explosion` sets `blameTheExploder` (the Armada II family; read from the
    /// executables, static): the kills of the ring a self-destruct or latinum explosion spawns are then
    /// the exploding craft's.
    pub fn explosion_blames_exploder(&self, explosion: &str) -> bool {
        self.sim_explosions.exploder_blamed.contains(&crate::odf::stem(explosion))
    }

    /// Whether the kills of the ring of explosion `explosion`, a `selfDestruct`, are the exploding craft's last
    /// attacker's unless it sets `blameTheExploder` (the Armada II family; read from the executables, static).
    pub fn explosion_blames_attacker(&self, explosion: &str) -> bool {
        self.sim_explosions.attacker_blamed.contains(&crate::odf::stem(explosion))
    }

    /// The shockwave the death explosion of `unit` starts, if it has one that hurts (the Armada II family).
    pub fn death_ring(&self, unit: &UnitDef) -> Option<&crate::DeathRing> {
        self.sim_explosions.death_rings.get(&crate::odf::stem(unit.fx.explosion.as_deref()?))
    }

    /// This database with these death shockwaves by `fireball` name, for content built in code; digested.
    pub fn with_death_rings<'a>(self, rings: impl IntoIterator<Item = (&'a str, crate::DeathRing)>) -> ContentDb {
        let mut keys = (*self.sim_explosions).clone();
        keys.death_rings = rings.into_iter().map(|(name, ring)| (crate::odf::stem(name), ring)).collect();
        self.with_sim_explosions(keys)
    }

    /// This database with these sim explosion keys, digested (D10).
    pub(crate) fn with_sim_explosions(mut self, keys: crate::explosion_object::SimExplosions) -> ContentDb {
        if keys != crate::explosion_object::SimExplosions::default() {
            self.sim_explosions = Arc::new(keys);
            self.digest = digest_of(&self);
        }
        self
    }

    /// This database with these explosion definitions (authored ones in tests). The digest does not change.
    pub fn with_explosions(mut self, table: crate::ExplosionTable) -> ContentDb {
        self.explosions = Arc::new(table);
        self
    }

    /// The database-wide switches: the profile's defaults and the mod
    /// chain's overrides.
    pub fn features(&self) -> &Features {
        &self.features
    }

    /// The tech tree the sim gates building with (SIM-09). `None` means no
    /// gating: every def a builder lists may be built.
    pub fn tech_tree(&self) -> Option<&TechTree> {
        self.tech.as_deref()
    }

    /// The switches that apply to one unit: its own resolved set, or the
    /// database-wide one for defs built in code.
    pub fn unit_features<'a>(&'a self, u: &'a UnitDef) -> &'a Features {
        u.features.as_ref().unwrap_or(&self.features)
    }

    /// Resolve the legacy arc switch for a weapon mounted on this unit.
    pub fn legacy_fire_arcs(&self, unit: &UnitDef, weapon: &WeaponDef) -> bool {
        weapon.legacy_fire_arcs.unwrap_or_else(|| self.unit_features(unit).fire_arcs)
    }

    /// Total station jobs for this producer, including its active head.
    /// An explicit zero disables new queue admissions without cancelling
    /// existing jobs. See docs/QUEUE_LIMITS.md for profile defaults.
    pub fn build_queue_limit(&self, u: &UnitDef) -> u32 {
        u.build.queue_limit.unwrap_or_else(|| self.profile.build_queue_limit())
    }

    /// Effective per-definition rules, resolved once at build time.
    pub fn map_confinement(&self, key: ContentKey) -> Option<&crate::ConfinementRules> {
        self.map_confinement.get(key.0 as usize).and_then(Option::as_ref)
    }

    /// Plain-GameObject policy while the final definition is under construction.
    pub fn construction_confinement(&self, key: ContentKey) -> Option<&crate::ConfinementRules> {
        self.construction_confinement.get(key.0 as usize).and_then(Option::as_ref)
    }

    /// Includes supported definitions that may be spawned later, not just actors.
    pub fn has_map_confinement(&self) -> bool {
        self.has_map_confinement
    }

    /// Diagnostics for unsupported policies or typed overrides built in code.
    /// Sim setup adds volume diagnostics and reports these once per setup.
    pub fn map_confinement_warnings(&self) -> &[Warning] {
        &self.map_confinement_warnings
    }

    /// The switches that apply to one weapon, as [`unit_features`](ContentDb::unit_features).
    pub fn weapon_features<'a>(&'a self, w: &'a WeaponDef) -> &'a Features {
        w.features.as_ref().unwrap_or(&self.features)
    }
}

/// Collects definitions, then sorts them, hands out keys and resolves
/// references in [`build`](ContentBuilder::build).
#[derive(Debug, Clone, Default)]
pub struct ContentBuilder {
    defs: Vec<Def>,
    profile: Profile,
    features: Features,
    resources: Option<ResourceModel>,
    tech: Option<TechTree>,
    a1_play: Option<crate::A1Dynamics>,
}

impl ContentBuilder {
    pub fn unit(mut self, def: UnitDef) -> Self {
        self.defs.push(Def::Unit(def));
        self
    }

    pub fn weapon(mut self, def: WeaponDef) -> Self {
        self.defs.push(Def::Weapon(def));
        self
    }

    pub fn profile(mut self, profile: Profile) -> Self {
        self.profile = profile;
        self
    }

    pub fn features(mut self, features: Features) -> Self {
        self.features = features;
        self
    }

    /// The slot names; the profile's when not given.
    pub fn resources(mut self, resources: ResourceModel) -> Self {
        self.resources = Some(resources);
        self
    }

    /// Armada I's play-physics block (CON-52). Ignored (and not hashed) unless
    /// the profile is `Sta1Classic`.
    pub fn a1_play_physics(mut self, play: Option<crate::A1Dynamics>) -> Self {
        self.a1_play = play;
        self
    }

    /// Gate building with this tech tree (it is part of the content hash).
    pub fn tech_tree(mut self, tree: TechTree) -> Self {
        self.tech = Some(tree);
        self
    }

    /// Fails on a name defined twice or a reference to a missing name. The
    /// order definitions were added in does not matter.
    pub fn build(self) -> Result<ContentDb> {
        let mut defs: Vec<(String, Def)> = self.defs.into_iter().map(|d| (d.name().to_ascii_lowercase(), d)).collect();
        defs.sort_by(|a, b| a.0.cmp(&b.0));
        if let Some(w) = defs.windows(2).find(|w| w[0].0 == w[1].0) {
            return Err(ContentError::Duplicate(w[0].0.clone()));
        }
        let names: Vec<String> = defs.iter().map(|(n, _)| n.clone()).collect();
        let resolve = |from: &str, r: &mut DefRef| -> Result<()> {
            let name = r.odf.to_ascii_lowercase();
            match names.binary_search(&name) {
                Ok(i) => {
                    r.key = ContentKey(i as u32);
                    Ok(())
                }
                Err(_) => Err(ContentError::Dangling { from: from.to_owned(), to: r.odf.clone() }),
            }
        };
        for (i, (name, def)) in defs.iter_mut().enumerate() {
            let key = ContentKey(i as u32);
            match def {
                Def::Unit(u) => {
                    u.key = key;
                    for h in &mut u.hardpoints {
                        resolve(name, &mut h.weapon)?;
                    }
                    if let Some(rule) = &mut u.wreckage {
                        resolve(name, &mut rule.target)?;
                    }
                    if let Some(recipe) = &mut u.breeder {
                        for r in [&mut recipe.seed, &mut recipe.result, &mut recipe.produces].into_iter().flatten() {
                            // Missing recipe parts invalidate only that choice; the mod still loads.
                            let _ = resolve(name, r);
                        }
                    }
                    for b in &mut u.build.list {
                        resolve(name, b)?;
                    }
                    if let Some(modules) = u.modules.as_mut() {
                        modules.resolve_products(&u.build.list);
                    }
                }
                Def::Weapon(w) => w.key = key,
            }
        }
        // A wreck may itself leave a later stage, but a cycle must not
        // turn a battle into an unbounded sequence of replacement losses.
        if defs.iter().any(|(_, d)| matches!(d, Def::Unit(u) if u.wreckage.is_some())) {
            let mut seen = vec![false; defs.len()];
            let mut path = Vec::new();
            for start in 0..defs.len() {
                if seen[start] { continue; }
                let mut cursor = start;
                while !seen[cursor] {
                    seen[cursor] = true;
                    let Def::Unit(unit) = &defs[cursor].1 else { break };
                    let Some(rule) = &unit.wreckage else { break };
                    path.push(cursor);
                    cursor = rule.target.key.0 as usize;
                }
                if let Some(i) = path.iter().position(|&index| index == cursor) {
                    for &index in &path[i..] {
                        if let Def::Unit(unit) = &mut defs[index].1 { unit.wreckage = None; }
                    }
                }
                path.clear();
            }
        }
        let resources = self.resources.unwrap_or_else(|| ResourceModel::for_profile(self.profile));
        let mut map_confinement_warnings = Vec::new();
        let map_confinement: Vec<_> = defs.iter().map(|(_, def)| match def {
            Def::Unit(u) => Some(crate::confinement::resolve(
                self.profile, &u.class.0, u.confinement, &format!("{}.odf", u.odf),
                &mut map_confinement_warnings,
            )),
            Def::Weapon(_) => None,
        }).collect();
        let has_map_confinement = map_confinement.iter().flatten().any(|r| r.is_enabled());
        let construction_confinement = defs.iter().zip(&map_confinement).map(|((_, def), rules)| {
            match (def, rules) {
                (Def::Unit(u), Some(r)) => Some(crate::confinement::construction(self.profile, *r, u.confinement)),
                _ => None,
            }
        }).collect();
        let has_breeder_producers = defs.iter().any(|(_, d)| matches!(d, Def::Unit(u) if u.breeder.as_ref().is_some_and(|r| r.producer)));
        let mut db = ContentDb {
            has_breeder_producers,
            defs, profile: self.profile, features: self.features, resources,
            tech: self.tech.map(Arc::new), instant_action: Arc::default(), base_plan: None, plan_files: Arc::default(), map_confinement, construction_confinement, has_map_confinement,
            map_confinement_warnings, rules: crate::Rules::default(), formations: Arc::default(), strategic_map: crate::StrategicMap::default(), team_palette: Arc::default(),
            a1_play: self.a1_play.filter(|_| self.profile == Profile::Sta1Classic), a1_officer_policy: false, explosions: Arc::default(), sim_explosions: Arc::default(), packs: Vec::new(),
            xp_denied: Arc::default(),
            collective_xp: Arc::default(),
            rank_families: BTreeMap::new(),
            owner_variants: Arc::default(),
            race_officer_text: Arc::default(),
            race_log_labels: Arc::default(),
            race_preload_units: Arc::default(),
            race_script: Arc::default(),
            race_officer_events: Arc::default(),
            race_alternative_biomatter: Arc::default(),
            race_colour_entries: Arc::default(),
            game_events: Arc::default(),
            gift_denied: Arc::default(),
            digest: ContentDigest::default(),
        };
        db.digest = digest_of(&db);
        Ok(db)
    }
}

/// The switches that are on, by name: `[fire_arcs,turrets]`.
fn features_text(f: &Features, profile: Profile, era: ContentEra, raw: Option<&sta_odf::Odf>) -> String {
    let old_a1 = profile == Profile::Sta1Classic && era < ContentEra::PreMineShield;
    let old_missile = profile == Profile::Sta1Classic && era < ContentEra::PreInfiniteMoon;
    let on: Vec<&str> = f.bits().iter().zip(crate::FEATURE_NAMES)
        .filter(|(enabled, name)| **enabled
            && (!old_a1 || *name != "dying_phase" || raw.is_some_and(|raw| raw.bool("Feature_dying_phase") == Some(true)))
            && (!old_missile || *name != "ordnance_flight" || raw.is_some_and(|raw| raw.bool("Feature_ordnance_flight") == Some(true))))
        .map(|(_, name)| name).collect();
    format!("[{}]", on.join(","))
}

fn confinement_text(r: Option<&crate::ConfinementRules>) -> String {
    match r {
        None => "-".into(),
        Some(r) => group(
            Canon::new()
                .flag("capability", r.capability)
                .int("spatial", r.spatial.hash_tag())
                .int("initial", r.initial.hash_tag())
                .flag("rearm", r.rearm)
                .fixed("inset", r.inset)
                .fixed("upper_epsilon", r.upper_epsilon),
        ),
    }
}

/// A unit's sim-visible values. Display strings (sounds, effects, model and
/// node names) and the model scale (it reaches the sim only through the
/// geometry entry) are left out.
fn unit_text(db: &ContentDb, u: &UnitDef, era: ContentEra) -> String {
    // `a1_combat_dynamics` is digested per unit as its own `a1-dogfight:` entry (see `digest_of`).
    // Every field, so a new one fails to compile here until someone decides
    // whether the sim reads it (then it is digested below) or not.
    // `transport` (SIM-46 P0): the sim reads `transporter`, `boardingPartyStrength`,
    // `disableShieldsOnTransport` and `shieldDelay` (SIM-69), digested below when
    // set, and `assault` in the Armada II family (`sim_fields`); `has_crew`,
    // `weldingAnimSpeed`, `eventTransport` are not read yet.
    // `holds` is not digested on its own: it follows from the profile and the digested
    // `max_dilithium` and `max_<slot>` fields.
    let UnitDef {
        key: _, odf: _, class: _, ammunition: _, rank: _, modules: _, fighter: _, clears_fog: _, display: _, yard_vanish: _, breeder_mother: _, yard_research: _, breeder: _, original_class: _, next_rank_class: _, fleet_policy: _, overlay_model: _, mount_nodes: _, is_starbase: _, planet_role: _, planet_crew_gain: _, planet_crew_modifier: _,
        a1_base_officers: _, a1_officer_upgrade_gain: _, trade_station: _, trade_cargo_capacity: _, ferengi_role: _, attack_modes_off: _, combat_orders_refused: _, controller: _, orders_refused: _,
        planet_colonizable: _, planet_civilian_population_modifier: _, planet_max_population: _, cleansing_weapon: _, weapon_for_ships: _, can_have_orbital_station: _, fleet_cap: _, required_allied_race: _, buildable_by_owner_race_only: _, orbit_time: _, a1_borg: _, a1_combat_dynamics: _, a1_attack_paths: _, station_mining: _, node_income: _, race: _,
        model: _, scale: _, movement: _, movement_control: _, hull: _, self_destruct_blast: _, wreckage: _, shields: _, shield_facings: _, shields_as_armour: _, initial_hull: _, initial_shields: _,
        crew: _, maximum_crew: _, facility: _, has_crew: _, sensor: _, hardpoints: _, turret_mounts: _, native_muzzles: _, mine_aim: _, hit_hardpoints: _, torpedo_origins: _, a1_beam_hardpoints: _, shield_geometry: _, build: _, launch: _, launch_rise: _, dock_rise: _, always_recompute_rally: _, sphere_centre_height: _, build_radius: _, radius: _, sphere_radius: _,
        free_unit: _, dock: _, transwarp_gate: _, is_transwarp_gate: _, wormhole_transit: _, sounds: _, fx: _, special_energy_max: _, special_energy_rate: _, miner: _, miner_off: _, mining_resources: _,
        max_dilithium: _, max_latinum: _, max_metal: _, max_biomatter: _, holds: _, mining_rate: _, transfer_rate: _, freight_transfer: _, personnel_transfer: _, freight_conversion: _, latinum_freighter: _, mine_array: _, destroyed_cost: _, resource: _, features: _,
        confinement: _, nebula_pathing: _, nebula_effects: _, black_hole: _, special_hazard: _, skip_craft_separation: _, avoid_me: _, hidden: _, invalid_as_target: _, attack_power: _, freighter_size: _, life: _, auto_expire: _, a1_infinite_moon: _, scout: _,
        crew_gain: _, transport: _, sane_crew_loss: _, system_hit_points: _, shield_generator_absent: _, systems_absent: _, casualty: _, repair: _, repair_attachment: _, repair_bounds: _, research_slots: _, research_build: _, research_station_upgrade: _, system_upgrade: _, stats: _, raw: _,
    } = u;
    // `stats` (CON-55): only the keys a sim rule reads are digested (the planet keys
    // under SIM-73's target-mask switch, below); the rest is typed only.
    // What a sim rule began to read later is in `sim_fields`; a guard test finds a field that is in neither.
    let crate::BuildDef { cost: _, ticks: _, officers: _, list: _, has_submenus: _, queue_limit: _, availability: _, seconds_bits: _, setup_scale: _ } = &u.build;
    let name = |r: &crate::DefRef| quoted(&r.odf.to_ascii_lowercase());
    let m = &u.movement;
    let mut c = Canon::new();
    // Nonempty rosters already contribute their effective product names.
    // An empty submenu differs from a producer with no admission filter.
    if u.build.has_submenus && u.build.list.is_empty() {
        c.flag("empty_submenu_roster", true);
    }
    // Only when off, so units with a control keep their digest.
    if !u.movement_control {
        c.flag("no_movement_control", true);
    }
    c.text("class", &u.class.0)
        .text("race", &u.race)
        .flag("starbase", u.is_starbase)
        .raw("planet_role", match u.planet_role {
            None => "-",
            Some(crate::PlanetRole::Background) => "background",
            Some(crate::PlanetRole::Producer) => "producer",
        })
        // Read only for a producer planet.
        .int("planet_crew_gain", if u.planet_role == Some(crate::PlanetRole::Producer) { u.planet_crew_gain } else { 0 })
        .opt_fixed("planet_crew_modifier", u.planet_crew_modifier)
        // CON-37: effective for a producer planet, false/zero otherwise.
        .flag("planet_colonizable", u.planet_colonizable)
        .fixed("planet_civilian_population_modifier", u.planet_civilian_population_modifier)
        .list("movement", [m.max_speed, m.forward_accel, m.turn_omega, m.turn_alpha, m.turn_at_rest].into_iter().chain(m.smooth_fields()).map(fixed_text))
        .fixed("hull", u.hull)
        .fixed("shields", u.shields.max)
        .fixed("shield_rate", u.shields.recharge)
        // Effective values: an absent key and its default are the same rule.
        .fixed("initial_hull", u.initial_hull.unwrap_or(u.hull))
        .fixed("initial_shields", u.initial_shields.unwrap_or(u.shields.max))
        .fixed("crew", u.crew)
        .fixed("crew_capacity", u.maximum_crew.unwrap_or(u.crew).max(Fixed::ZERO))
        .fixed("sensor", u.sensor)
        .list(
            "hardpoints",
            u.hardpoints.iter().map(|h| {
                let arc = h.arc.map_or_else(|| "-".into(), |a| format!("[{},{},{}]", fixed_text(a.dir.0), fixed_text(a.dir.1), fixed_text(a.min_dot)));
                let mut mount = Canon::new();
                mount.raw("weapon", &name(&h.weapon)).raw("arc", &arc);
                if h.arc.is_some() && let Some(w) = db.weapon(h.weapon.key)
                    && w.kind != crate::WeaponKind::PointDefence
                    && !(w.custom_arc.is_some() && db.rules().custom_fire_arcs())
                {
                    let enabled = db.legacy_fire_arcs(u, w);
                    if enabled != db.features().fire_arcs {
                        mount.flag("legacy_arc_enabled", enabled);
                    }
                }
                group(&mut mount)
            }),
        )
        .list("cost", u.build.cost.iter().map(|c| fixed_text(*c)))
        .int("build_ticks", u.build.ticks)
        .fixed("officers", u.build.officers)
        .int("queue_limit", db.build_queue_limit(u))
        .list("builds", u.build.list.iter().map(name))
        .raw("launch", &u.launch.as_ref().map_or_else(|| "-".into(), |l| {
            format!("[{}]", [l.offset.0, l.offset.1, l.dir.0, l.dir.1, l.clear].map(fixed_text).join(","))
        }))
        .fixed("special_energy", u.special_energy_max)
        .fixed("special_energy_rate", u.special_energy_rate)
        // Effective: the `miner` key, else class `freighter`.
        .flag("miner", u.mines())
        .fixed("max_dilithium", u.max_dilithium)
        .fixed("mining_rate", u.mining_rate)
        .fixed("transfer_rate", u.transfer_rate)
        .raw("resource", &u.resource.map_or_else(|| "-".into(), |r| r.to_string()))
        .raw("nebula_pathing", &u.nebula_pathing.map_or_else(|| "-".into(), |n| {
            let mut g = Canon::new();
            g.raw("cost", &n.cost.map_or_else(|| "-".into(), |c| c.to_string())).flag("planned", n.planned);
            // Only when set, so content without the key keeps its digest.
            if n.build_inside {
                g.flag("build_inside", true);
            }
            if n.cost_authoritative {
                g.flag("cost_authoritative", true);
            }
            group(&mut g)
        }))
        .flag("avoid_me", u.avoid_me)
        .flag("hidden", u.hidden)
        .flag("invalid_as_target", u.invalid_as_target)
        .raw("life", &u.life.map_or_else(|| "-".into(), |t| if u.auto_expire { format!("{t} auto") } else { t.to_string() }))
        .fixed("crew_gain", u.crew_gain)
        .raw("features", &features_text(db.unit_features(u), db.profile, era, Some(&u.raw)))
        // A disabled or unsupported map rule confines nothing, whatever its
        // other fields say; the construction rule applies only under it.
        .raw("confinement", &match db.map_confinement(u.key).filter(|r| r.is_enabled()) {
            None => "-".to_owned(),
            Some(r) => format!("{{map={};construction={}}}", confinement_text(Some(r)), confinement_text(db.construction_confinement(u.key))),
        });
    if u.scout {
        c.flag("scout", true);
    }
    for (field, capacity) in [("max_latinum", u.max_latinum), ("max_metal", u.max_metal), ("max_biomatter", u.max_biomatter)] {
        if let Some(capacity) = capacity { c.fixed(field, capacity); }
    }
    // `backwardAccel`: set only where the unit's `brake_accel` is on (the loader clears it
    // elsewhere), so content without it digests as before; an explicit zero digests too.
    if let Some(v) = m.backward_accel {
        c.fixed("backward_accel", v);
    }
    // `buildTime` as read only where it says more than `build_ticks` (the build-time modifier
    // multiplies the read seconds), and which times that modifier scales only where it scales
    // one, so content without them digests as before.
    if let Some(bits) = u.build.seconds_bits.filter(|&bits| (u.build.ticks as f32 / sta_core::TICK_HZ as f32).to_bits() != bits) {
        c.raw("build_seconds", &format!("{bits:08x}"));
    }
    let scale = u.build.setup_scale;
    if scale != crate::build_time::SetupScale::default() {
        c.raw("setup_scale", &format!("{{build={};recycle={}}}", u8::from(scale.build), u8::from(scale.recycle)));
    }
    // The Armada II engine's control class and Borg keys: only where the class is not
    // smooth, so content without them digests as before.
    if m.control != crate::FlightControl::Smooth {
        c.raw("flight_control", m.control.name());
    }
    // The smooth control's attitude keys: only where the physics file sets one, so content
    // without them digests as before.
    if let Some(a) = &m.attitude {
        let pitch = a.pitch.map_or_else(|| "-".to_owned(), |p| {
            [p.omega, p.alpha, p.omega_at_rest, p.alpha_at_rest, p.default, p.default_speed].map(fixed_text).join(",")
        });
        c.raw("attitude", &format!("{{pitch={pitch};roll={}}}", fixed_text(a.roll_coupling)));
    }
    if let Some(b) = &m.borg {
        let linear = |l: &crate::BorgLinear| [l.braccel_control_stiffness, l.front_back_inertia, l.too_slow_to_turn];
        c.list("borg", linear(&b.sets[0]).into_iter().chain(linear(&b.sets[1]))
            .chain([b.max_rotation_speed, b.rotation_acceleration, b.rotation_stiffness]).map(fixed_text));
    }
    // Peers using the old constructor behavior would diverge on Evolution.
    if u.is_evolver() {
        c.flag("evolves_in_place", true);
    }
    if let Some(rule) = &u.wreckage {
        c.raw("wreckage", &name(&rule.target)).int("wreckage_threshold", rule.threshold);
    }
    if let Some(blast) = &u.self_destruct_blast {
        let mut rule = Canon::new();
        blast_canon(&mut rule, blast);
        c.raw("self_destruct_blast", &group(&mut rule));
    }
    if db.profile() == Profile::Sta1Classic {
        if let Some(buffer) = u.stats.docking_buffer { c.fixed("dockingBuffer", buffer); }
        if let Some(yaw) = u.stats.docking_yaw { c.fixed("dockingYaw", yaw); }
        if let Some(factor) = u.stats.docking_speed_factor { c.fixed("dockingSpeedFactor", factor); }
    }
    if let Some(rates) = u.freight_transfer {
        c.list("freight_transfer", rates.into_iter().map(fixed_text));
        if let Some(berth) = u.dock.as_ref().filter(|p| p.node.is_some()) {
            c.list("freight_berth", [berth.offset.0, berth.height, berth.offset.1, berth.dir.0, berth.dir.1]
                .into_iter().map(fixed_text));
        }
    }
    if let Some(rates) = u.freight_conversion {
        c.list("freight_conversion", rates.into_iter().map(fixed_text));
    }
    if let Some(l) = u.latinum_freighter {
        c.raw("latinum_freighter", &group(Canon::new()
            .fixed("explosion_units", l.explosion_units)
            .fixed("speed_fraction", l.speed_fraction)
            .flag("stop_resumes_mining", l.stop_resumes_mining)));
    }
    if let Some(m) = u.mine_array {
        c.list("mine_array", [m.detect_range, m.acceleration, m.accel_cont, m.drag, m.destruct_radius, m.return_speed, m.slowdown_dist].into_iter().map(fixed_text));
    }
    if let Some(cost) = u.destroyed_cost {
        c.list("destroyed_cost", cost.resources.into_iter().chain([cost.crew]).map(fixed_text));
    }
    if let Some(mask) = u.mining_resources {
        c.list("mining_resources", mask.into_iter().map(|slot| u8::from(slot).to_string()));
    }
    if u.research_station_upgrade {
        c.flag("research_station_upgrade", true);
    }
    if let Some(upgrade) = u.system_upgrade {
        c.raw(
            "system_upgrade",
            &format!(
                "{:?}:{}:{}",
                upgrade.system,
                upgrade.tier,
                fixed_text(upgrade.multiplier)
            ),
        );
    }
    if !u.research_build.is_empty() {
        c.list(
            "research_build",
            u.research_build.iter().map(|slot| {
                format!(
                    "{}:{}:[{}]",
                    slot.index,
                    slot.primary
                        .map_or_else(|| "-".to_owned(), |key| key.0.to_string()),
                    slot.successors
                        .iter()
                        .map(|key| key.0.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                )
            }),
        );
    }
    if !u.research_slots.is_empty() {
        let scale = if u.scale > Fixed::ZERO { u.scale } else { Fixed::ONE };
        c.fixed("research_scale", scale);
        c.list("research_slots", u.research_slots.iter().map(|slot| {
            let reservation = slot.reserved_for.as_deref().unwrap_or("");
            slot.pose.map_or_else(|| format!("{reservation}:-"), |pose| {
                let values = [pose.origin, pose.axes[0], pose.axes[1], pose.axes[2]]
                    .into_iter().flat_map(|v| [v.x, v.y, v.z]).map(fixed_text).collect::<Vec<_>>();
                format!("{reservation}:{}", values.join(","))
            })
        }));
    }
    if u.allows_station_motion() {
        c.flag("ship_motion", true);
    }
    // The build exit's rise and the rally's centre height, only when set, so content without them
    // keeps its digest.
    if u.launch_rise != Fixed::ZERO {
        c.fixed("launch_rise", u.launch_rise);
    }
    if u.sphere_centre_height != Fixed::ZERO {
        c.fixed("sphere_centre_height", u.sphere_centre_height);
    }
    if u.build_radius != Fixed::ZERO {
        c.fixed("build_radius", u.build_radius);
    }
    if let Some(gate) = db.launch_wormhole(u) {
        c.text("launch_wormhole", &gate.odf)
            .int("wormhole_open_ticks", gate.wormhole_open_ticks())
            .fixed("launch_height", u.launch.as_ref().map_or(Fixed::ZERO, |point| point.height));
    }
    if let Some(gate) = &u.transwarp_gate {
        c.list("transwarp_gate", [gate.offset.0, gate.height, gate.offset.1].into_iter().map(fixed_text));
    }
    if u.is_transwarp_gate {
        c.flag("is_transwarp_gate", true);
    }
    if era == ContentEra::Current {
        if let Some(race) = &u.required_allied_race {
            c.text("required_allied_race", race);
        }
        if u.buildable_by_owner_race_only {
            c.flag("buildable_by_owner_race_only", true);
        }
    }
    if u.class.0 == "wormhole_obj" && let Some(depth) = u.stats.distance_below_grid {
        c.fixed("transwarp_exit_depth", depth);
    }
    // #1481: absent keys keep the prior digest.
    let w = &u.wormhole_transit;
    if let Some(below) = w.move_below_combat_area {
        c.flag("wormhole_move_below_combat_area", below);
    }
    if w.expire_on_close {
        c.flag("wormhole_expire_on_close", true);
    }
    for (name, v) in [
        ("wormhole_animation_time", w.animation_time),
        ("wormhole_closed_scale", w.closed_scale),
        ("wormhole_open_scale", w.open_scale),
        ("wormhole_speed_effect_range", w.speed_effect_range),
        ("wormhole_max_speed_factor", w.max_speed_factor),
        ("wormhole_scale_effect_range", w.scale_effect_range),
        ("wormhole_max_scale_factor", w.max_scale_factor),
    ] {
        if let Some(v) = v {
            c.fixed(name, v);
        }
    }
    // SIM-70: absent authored flags keep the prior digest; explicit false is
    // distinct from absence because it excludes a station from recrewing.
    if let Some(facility) = u.facility {
        c.flag("facility", facility);
    }
    if let Some(has_crew) = u.has_crew {
        c.flag("has_crew", has_crew);
    }
    // SIM-39, SIM-55: only when set, so content without the keys keeps its digest.
    if u.sane_crew_loss {
        c.flag("sane_crew_loss", true);
    }
    // `freighterName` (mining station): only when set, so content without the key keeps its digest.
    if let Some(name) = &u.free_unit {
        c.text("free_unit", name);
        if let Some(d) = &u.dock {
            c.raw("dock", &format!("[{}]", [d.offset.0, d.offset.1, d.dir.0, d.dir.1].map(fixed_text).join(",")));
        }
    }
    // SIM-75: only for nebulae, so other units keep their digest.
    if let Some(n) = &u.nebula_effects {
        let flags = [n.disable_weapons, n.disable_shields, n.disable_crew, n.disable_sensors, n.disable_cloak, n.hide_contents];
        let mut canon = Canon::new();
        canon
            .raw("disable", &flags.map(|f| if f { "1" } else { "0" }).concat())
            .fixed("damage", n.damage)
            .fixed("damage_variance", n.damage_variance)
            .list("crew_loss", [n.crew_loss.threshold, n.crew_loss.shield, n.crew_loss.hull].map(fixed_text))
            .fixed("regen", n.regen)
            .fixed("repair", n.repair)
            .fixed("speed_coefficient", n.speed_coefficient)
            .opt_fixed("speed_limit", n.speed_limit)
            .opt_fixed("max_speed_fraction", n.max_speed_fraction);
        // Only when set, so a nebula without the key keeps its digest.
        if n.kind != 0 {
            canon.int("nebula_type", n.kind);
        }
        if n.clear_effects {
            canon.flag("clear_effects", true);
        }
        // Likewise only for a nebula that runs out.
        if let Some(expiry) = n.expiry {
            canon.int("expiry", expiry);
        }
        c.raw("nebula_effects", &group(&mut canon));
    }
    if let Some(hole) = u.black_hole
        && (db.profile() != Profile::Sta2Classic || era >= ContentEra::PreMineFlight)
    {
        c.list("black_hole", [hole.radius, hole.event_radius, hole.force].map(fixed_text));
    }
    if u.system_hit_points.iter().any(|f| *f != Fixed::ZERO) {
        c.list("system_hit_points", u.system_hit_points.map(fixed_text));
    }
    // Only when set, so content without it keeps its hash.
    if u.shield_generator_absent {
        c.flag("shield_generator_absent", true);
    }
    if u.systems_absent != 0 {
        c.int("systems_absent", u.systems_absent);
    }
    if u.casualty != crate::def::CasualtyDef::default() {
        let k = &u.casualty;
        let opt = |v: Option<Fixed>| v.map_or_else(|| "-".to_owned(), fixed_text);
        c.raw("casualty", &group(
            Canon::new()
                .raw("shield_protection", &opt(k.shield_protection))
                .list("system_hit_percent", k.system_hit_percent.map(fixed_text))
                .fixed("crew_hit_percent", k.crew_hit_percent)
                .raw("hull_hit_percent", &opt(k.hull_hit_percent))
                .list("system_crew_loss", k.system_crew_loss.map(fixed_text))
                .fixed("life_support_loss", k.life_support_loss)
                .raw("recrew_rate", &opt(k.recrew_rate)),
        ));
    }
    let repair = &u.repair;
    if repair.system_times.iter().any(Option::is_some)
        || repair.repair_facility.is_some()
        || repair.repair_hardpoint.is_some()
        || repair.repair_side.is_some()
        || repair.can_shipyard_repair.is_some()
        || repair.recycles_in_place.is_some()
        || repair.decommission_facility.is_some()
        || repair.dilithium_recycling.is_some()
        || repair.metal_recycling.is_some()
        || repair.repair_rate.is_some()
        || repair.repairs_shields.is_some()
        || repair.can_repairship_repair.is_some()
        || repair.recycle_amounts.is_some()
        || repair.recycle_time.is_some()
    {
        let mut g = Canon::new();
        g
            .list("system_times", repair.system_times.map(|t| t.map_or_else(|| "-".to_owned(), fixed_text)))
            .raw("facility", &repair.repair_facility.map_or_else(|| "-".to_owned(), |b| u8::from(b).to_string()))
            .raw("hardpoint", &repair.repair_hardpoint.as_ref().map_or_else(|| "-".to_owned(), |s| quoted(&s.to_ascii_lowercase())))
            .raw("side", &repair.repair_side.map_or_else(|| "-".to_owned(), |side| side.to_string()))
            .raw("can_shipyard_repair", &repair.can_shipyard_repair.map_or_else(|| "-".to_owned(), |b| u8::from(b).to_string()));
        // SIM-45: each only when set (D10).
        let flag = |b: bool| u8::from(b).to_string();
        if let Some(b) = repair.recycles_in_place {
            g.raw("recycles_in_place", &flag(b));
        }
        if let Some(b) = repair.decommission_facility {
            g.raw("decommission_facility", &flag(b));
        }
        if let Some(v) = repair.dilithium_recycling {
            g.fixed("dilithium_recycling", v);
        }
        if let Some(v) = repair.metal_recycling {
            g.fixed("metal_recycling", v);
        }
        // SIM-41: only when set (D10).
        if let Some(rate) = repair.repair_rate {
            g.fixed("rate", rate);
        }
        if let Some(on) = repair.repairs_shields {
            g.raw("repairs_shields", &u8::from(on).to_string());
        }
        if let Some(on) = repair.can_repairship_repair {
            g.raw("can_repairship_repair", &flag(on));
        }
        if let Some(a) = repair.recycle_amounts {
            g.list("recycle_amounts", a.map(crate::digest::fixed_text));
        }
        if let Some(t) = repair.recycle_time {
            g.fixed("recycle_time", t);
        }
        c.raw("repair", &group(&mut g));
    }
    // SIM-69: the transport keys the sim reads, only when set.
    if era >= ContentEra::PreStockArtillery && db.profile().has_fo_hook() && let Some(upgrade) = &repair.allied_upgrade {
        c.text("allied_repair_upgrade", upgrade);
    }
    {
        let t = &u.transport;
        let d = crate::TransportDef::default();
        if (t.transporter, t.boarding_party_strength, t.disable_shields_on_transport, t.shield_delay)
            != (d.transporter, d.boarding_party_strength, d.disable_shields_on_transport, d.shield_delay)
        {
            let opt = |v: Option<Fixed>| v.map_or_else(|| "-".to_owned(), fixed_text);
            c.raw("transport", &group(
                Canon::new()
                    .raw("transporter", &t.transporter.map_or_else(|| "-".to_owned(), |b| u8::from(b).to_string()))
                    .fixed("party_strength", t.boarding_party_strength)
                    .flag("disable_shields", t.disable_shields_on_transport)
                    .raw("shield_delay", &opt(t.shield_delay)),
            ));
        }
    }
    if u.transport.health_beam_ratio != Fixed::ONE {
        c.fixed("health_beam_ratio", u.transport.health_beam_ratio);
    }
    // `warpSpeed` (SIM-36 seam), only when set: the sim reads it from the
    // definition, so it is a sim-visible rule; content without it keeps its text.
    if m.warp_speed != Fixed::ZERO {
        c.fixed("warp_speed", m.warp_speed);
    }
    // SIM-64: Armada I's warp-on-move keys, only when set (Armada II and Fleet Operations have none).
    if m.too_close_for_warp != Fixed::ZERO {
        c.fixed("too_close_for_warp", m.too_close_for_warp);
        c.fixed("heading_close_for_warp", m.heading_close_for_warp);
    }
    // `attackPower` (SIM-36), only when set, for the same reason.
    if let Some(p) = u.attack_power {
        c.fixed("attack_power", p);
    }
    // `freighterSize` (the computer player's node allowance), only when set.
    if let Some(size) = u.freighter_size {
        c.int("freighter_size", size.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
    }
    // SIM-30: the population level cap of a producer planet, only when set (Native fake hash unchanged).
    if u.planet_max_population != 0 {
        c.int("planet_max_population", i32::from(u.planet_max_population));
    }
    // SIM-62: orbital placement reads both, so they are sim-visible rules; only when set.
    if u.can_have_orbital_station {
        c.flag("can_have_orbital_station", true);
    }
    // SIM-44: the cap file the build gate reads, only when set.
    if let Some(cap) = &u.fleet_cap {
        let members: Vec<String> = cap.members.iter().map(|(o, v)| format!("{o}:{v}")).collect();
        c.raw("fleet_cap", &format!("{} {} [{}] simple:{} constructions:{} refuses_ai:{}", cap.name, cap.max,
            members.join(" "), cap.simple_mode, cap.count_constructions, cap.refuses_ai));
    }
    // CON-52: the Borg spin keys, only when set (other content keeps its text).
    if let Some(b) = &u.a1_borg {
        c.raw("a1_borg", &crate::a1_physics::borg_text(b));
    }
    // The class is already hashed; the period only when the ODF set one.
    if let Some(t) = u.orbit_time.filter(|t| *t != Fixed::ZERO) {
        c.fixed("orbit_time", t);
    }
    // CON-51: orbital income keys, only when the ODF carries one, so content without them keeps its digest.
    if let Some(m) = u.station_mining {
        c.raw("station_mining", &group(
            Canon::new()
                .opt_fixed("multiplier", m.multiplier)
                .raw("can_handle", &m.can_handle.map_or_else(|| "-".to_owned(), |h| format!("[{}]", h.map(|b| u8::from(b).to_string()).join(","))))));
    }
    if let Some(t) = &u.trade_station {
        c.raw("trade_station", &group(
            Canon::new()
                .fixed("transfer_rate", t.transfer_rate)
                .fixed("profit_share", t.profit_share)
                .list("goods", t.goods.iter().map(|g| group(
                    Canon::new().text("key", &g.key).fixed("value", g.value),
                ))),
        ));
    }
    if let Some(capacity) = u.trade_cargo_capacity {
        c.fixed("trade_cargo_capacity", capacity);
    }
    if let Some(n) = u.node_income {
        c.raw("node_income", &group(
            Canon::new()
                .opt_fixed("mining_rate", n.mining_rate)
                .opt_fixed("trickle_amount", n.trickle_amount)
                .opt_fixed("trickle_fraction", n.trickle_fraction)
                .raw("infinite", &n.infinite.map_or_else(|| "-".to_owned(), |b| u8::from(b).to_string()))
                .list("amounts", n.amounts.map(|a| a.map_or_else(|| "-".to_owned(), fixed_text)))));
    }
    if era >= ContentEra::PreDilithiumCap && db.profile == Profile::Sta1Classic && u.a1_infinite_moon {
        c.flag("a1_infinite_moon", true);
    }
    // Match group::ship_type_char: slot priority uses one ASCII-folded letter.
    if era == ContentEra::Current
        && let Some(letter) = u.stats.ship_type.as_deref().and_then(|s| s.chars().next())
    {
        c.text("ship_type", &letter.to_ascii_uppercase().to_string());
    }
    // Roots officer-cap carrier (read by `sta_sim`); only when set.
    if let Some(bonus) = u.stats.officer_cap_bonus {
        c.raw("officer_cap_bonus", &bonus.to_string());
    }
    // Roots: the wormhole entry check refuses the class automatic ways through gates (read by `sta_sim`); only when set.
    if u.stats.gate_routes_refused {
        c.flag("gate_routes_refused", true);
    }
    // SIM-65: `addToPlanner = 0` leaves the unit out of path planning (read by `sta_sim::nav`); only when set.
    if let Some(on) = u.stats.add_to_planner {
        c.raw("add_to_planner", if on { "1" } else { "0" });
    }
    let push_items: Vec<_> = u.stats.push_build_items.iter().map(|name| quoted(name)).collect();
    if !push_items.is_empty() {
        c.list("push_build_items", push_items);
    }
    // `buildItem#Provided`: the research a finished station grants (read by `sta_sim::production`); only when set.
    let provided: Vec<_> = u.stats.provided_research.iter()
        .map(|p| format!("{}:{}", quoted(&p.item), if p.ai_only { "ai" } else { "all" })).collect();
    if !provided.is_empty() {
        c.list("provided_research", provided);
    }
    // `label`: the class label a new object without one takes (read by `sta_sim`); only when set.
    if let Some(label) = &u.stats.label {
        c.text("class_label", label);
    }
    // AI-05: the Roots planner treats definitions with the same positive tag as one build item.
    if db.profile() == Profile::Fo4
        && let Some(tag) = u.stats.distance_below_grid.filter(|tag| *tag > Fixed::ZERO)
    {
        c.fixed("distance_below_grid", tag);
    }
    // Placement below the grid (read by `sta_sim::spawn`): the resolved flag and its depth, Armada II family only.
    if db.profile().is_armada2() && u.moves_below_combat_area() {
        c.flag("move_below_combat_area", true);
        if let Some(depth) = u.stats.distance_below_grid {
            c.fixed("depth_below_grid", depth);
        }
    }
    // `defaultSpecialWeaponAutonomy` sets a new craft's special-weapon autonomy (read by `sta_sim::spawn`); only when set.
    if let Some(level) = u.stats.default_special_weapon_autonomy {
        c.int("default_special_weapon_autonomy", level);
    }
    if let Some(level) = u.stats.default_movement_autonomy {
        c.int("default_movement_autonomy", level);
    }
    if let Some(level) = u.stats.default_alert_status {
        c.int("default_alert_status", level);
    }
    // `canAttack = 0` keeps a class from taking up a fight by itself (read by `sta_sim::movement::approach`); only when set to 0.
    if db.profile().is_stock_armada() {
        if u.stats.always_use_special_weapons == Some(true) {
            c.raw("always_use_special_weapons", "1");
        }
        if let Some(value) = u.stats.intrinsic_value {
            c.fixed("special_target_value", value);
        }
    }
    if era == ContentEra::Current && db.profile.is_armada2() && u.skip_craft_separation {
        c.flag("skip_craft_separation", true);
    }
    if u.stats.can_attack == Some(false) {
        c.raw("can_attack", "0");
    }
    // `missileDetonator` turns an attack order into that weapon's (read by `sta_sim::orders::missile_detonator`);
    // Armada I has no such key.
    if db.profile() != Profile::Sta1Classic && let Some(weapon) = &u.stats.missile_detonator {
        c.text("missile_detonator", weapon);
        if u.stats.missile_controller && db.profile().is_armada2() {
            c.flag("missile_controller", true);
        }
    }
    if db.a1_officers() {
        if let Some(base) = u.a1_base_officers {
            let upgrade = base.upgrade.and_then(|key| db.name(key)).map_or_else(|| "-".to_owned(), quoted);
            let mut rule = Canon::new();
            rule.int("gain", base.gain).int("maximum_upgrades", base.maximum_upgrades).raw("upgrade", &upgrade);
            c.raw("a1_base_officers", &group(&mut rule));
        }
        if let Some(gain) = u.a1_officer_upgrade_gain {
            c.int("a1_officer_upgrade_gain", gain);
        }
    }
    // SIM-73: the shooter's planet keys, only under the target-mask switch and only when set.
    if db.unit_features(u).weapon_target_masks && (u.stats.can_attack_planets.is_some() || u.stats.can_only_attack_planets.is_some()) {
        let flag = |b: Option<bool>| b.map_or_else(|| "-".to_owned(), |b| u8::from(b).to_string());
        c.raw("attack_planets", &group(Canon::new().raw("can", &flag(u.stats.can_attack_planets)).raw("only", &flag(u.stats.can_only_attack_planets))));
    }
    // The whole Armada II family reads it (the colony reader is the stock one in every hook), so
    // every one of those profiles digests it.
    if era != ContentEra::PreAlpha && db.profile().is_armada2() && let Some(weapon) = &u.cleansing_weapon {
        c.text("cleansing_weapon", weapon);
    }
    if let Some(weapon) = &u.weapon_for_ships {
        c.text("weapon_for_ships", weapon);
    }
    if (era >= ContentEra::PreStockArtillery && db.profile().has_fo_hook() || era == ContentEra::Current && !db.collective_xp.is_empty()) && let Some(rank) = &u.rank {
        let mut value = Canon::new();
        value.int("level", rank.level).fixed("worth", rank.worth_xp);
        if let Some(promotion) = &rank.promotion {
            value.text("next", &promotion.odf).fixed("threshold", promotion.required_xp)
                .list("stock", promotion.stock.map(fixed_text)).fixed("crew", promotion.crew);
        }
        c.raw("rank", &group(&mut value));
    }
    if era >= ContentEra::Current && (db.profile().has_fo_hook() || !db.collective_xp.is_empty()) && let Some(next) = &u.next_rank_class {
        c.text("next_rank_class", next);
    }
    if era >= ContentEra::PreStockArtillery && db.is_single_use_yard(u) {
        c.flag("single_use_yard", true);
        if let Some(modules) = db.build_modules(u) {
            c.raw("modules", &modules.rules_text());
        }
    }
    if era >= ContentEra::PreStockArtillery && db.profile().has_fo_hook() {
        if let Some(fighter) = &u.fighter {
            c.raw("fighter", &group(Canon::new().fixed("range", fighter.operation_range).flag("fog", u.clears_fog)
                .fixed("carrier_default", fighter.carriers.base)
                .list("carriers", fighter.carriers.iter().map(|(odf, weight)| format!("{}:{}", quoted(odf), fixed_text(weight))))));
        }
        // A fighter carries it in its own row above.
        if u.fighter.is_none() && !u.clears_fog { c.flag("clears_fog", false); }
        if u.yard_research { c.flag("yard_research", true); }
        if let Some(allowed) = u.fleet_policy.gift_allowed { c.flag("gift_allowed", allowed); }
        let policy = u.fleet_policy;
        for (key, enabled) in [
            ("ignore_interface", policy.ignore_interface),
            ("ignored_target", policy.ignored_target),
            ("neutral_appearance", policy.neutral_appearance),
            ("excluded_from_victory", policy.excluded_from_victory),
            ("keep_research", policy.keep_research),
            ("lock_queue", policy.lock_queue),
            ("no_footprint", policy.no_footprint),
            ("keep_footprint", policy.keep_footprint),
            ("hold_heading", policy.hold_heading),

        ] {
            if enabled { c.flag(key, true); }
        }
    }
    if era == ContentEra::Current {
        if u.breeder_mother { c.flag("breeder_mother", true); }
        if let Some(rule) = &u.breeder {
            c.flag("breeder_class", rule.producer).fixed("breeder_radius", rule.mother_radius)
                .fixed("breeder_consume_radius", rule.consume_radius);
            for (key, reference) in [("breeder_seed", &rule.seed), ("breeder_result", &rule.result), ("breeder_produces", &rule.produces)] {
                if let Some(reference) = reference { c.text(key, &reference.odf); }
            }
        }
    }
    // Read by the Fleet Operations hooks and Native (`unit.rs`); absent everywhere else.
    if u.fleet_policy.invincible { c.flag("invincible", true); }
    if u.fleet_policy.priority_build { c.flag("priority_build", true); }
    if era >= ContentEra::PreStockArtillery {
        let ammo = &u.ammunition;
        if ammo.capacity() != [Fixed::ZERO; 3] {
            c.list("ammunition", ammo.stores.map(|s| {
                group(Canon::new().fixed("capacity", s.capacity).fixed("rate", s.rate).int("mode", s.recharge as u8))
            }));
        }
        if let Some(provider) = &ammo.provider {
            c.raw("resupply_provider", &group(Canon::new().flag("enabled", provider.enabled).fixed("range", provider.range)
                .flag("self", provider.self_supply).raw("filter", &resupply_filter_text(&provider.filter))));
        }
        if !ammo.target_type.is_empty() {
            c.text("resupply_target_type", &ammo.target_type);
        }
    }
    c.finish()
}

fn resupply_filter_text(filter: &crate::ammunition::TargetFilter) -> String {
    let rules = |rules: &std::collections::BTreeMap<String, bool>| {
        rules.iter().map(|(key, &allow)| format!("{}:{}", quoted(key), u8::from(allow))).collect::<Vec<_>>()
    };
    group(Canon::new().flag("default", filter.default_allow).list("types", rules(&filter.types)).list("odfs", rules(&filter.odfs)))
}

/// A start helper's replacement rule (SIM-28).
fn replace_text(r: &crate::lifecycle::ReplaceDef, profile: Profile, era: ContentEra) -> String {
    let crate::lifecycle::ReplaceDef { instant, delay, mode, required_officers, entries, options } = r;
    let entries = entries.iter().map(|e| {
        let classes = e.classes.iter().map(|c| {
            group(Canon::new().text("odf", &c.odf.to_ascii_lowercase()).int("weight", c.weight).list("offset", c.offset.map(fixed_text)))
        });
        group(Canon::new().raw("condition", &e.condition.as_deref().map_or_else(|| "-".into(), quoted)).list("classes", classes))
    });
    let mut c = Canon::new();
    c
            .list("instant", instant.map(|b| u8::from(b).to_string()))
            .int("delay", *delay)
            .int("mode", *mode)
            .raw("required_officers", &required_officers.map_or_else(|| "-".into(), |n| n.to_string()))
            .list("entries", entries);
    // Match replacement admission in the simulation (hook readers, static).
    // Historical digests included both raw flags. Native still uses both.
    let mut options = options.clone();
    if era == ContentEra::Current {
        match profile {
            Profile::Fo3 => options.ignore_tech_tree = false,
            Profile::FleetOps4 | Profile::Fo4 => options.ignore_fleet_cap = false,
            _ => {}
        }
    }
    if options != crate::lifecycle::ReplaceOptions::default() {
        if options.ignore_fleet_cap {
            c.flag("ignore_fleet_cap", true);
        }
        c.flag("keep_name", options.keep_name)
            .flag("keep_owner", options.keep_owner)
            .flag("reset_crew", options.reset_crew)
            .flag("reset_energy", options.reset_energy)
            .flag("maintain_orders", options.maintain_orders)
            .flag("ignore_same_class", options.ignore_same_class)
            .flag("ignore_tech_tree", options.ignore_tech_tree)
            .flag("find_open_spot", options.find_open_spot)
            .flag("warp_in", options.warp_in)
            .flag("transfer_stats", options.transfer_stats)
            .int("select_mode", options.select_mode)
            .int("concurrent_children", options.concurrent_children as i128)
            .int("cycle", options.cycle)
            .list("cost", options.cost.map(fixed_text))
            .fixed("crew_cost", options.crew_cost)
            .fixed("warp_speed", options.warp_speed);
        if options.required_crew != 0 {
            c.int("required_crew", options.required_crew);
        }
        if options.enemy_of_all {
            c.flag("enemy_of_all", true);
        }
        if !options.transfer_extra_weapons {
            c.flag("drop_extra_weapons", true);
        }
        if options.clears_footprint {
            c.flag("clears_footprint", true);
        }
    }
    group(&mut c)
}

fn fleet_cloak_text(cloak: crate::def::FleetCloak) -> String {
    group(Canon::new().flag("initial", cloak.initial).flag("phase", cloak.phase)
        .flag("disable_shields", cloak.disable_shields).int("shield_delay", cloak.shield_delay)
        .flag("disable_weapons", cloak.disable_weapons).fixed("drain", cloak.drain))
}

fn weapon_text(db: &ContentDb, w: &WeaponDef, era: ContentEra) -> String {
    let alpha_parity = era != ContentEra::PreAlpha;
    // Every field, as in `unit_text`.
    let WeaponDef {
        legacy_fire_arcs: _, // The owning unit's hardpoint digest records the effective gate.
        arc: _, // Below, under the Fleet Operations hooks, which can give a craft the weapon in play.
        rear_arc: _, // Below, only when set, so other weapons keep their digest.
        rear_arc_event: _, // Digested through `rear_arc`.
        endless_mining_beam: _, // Below, only when set (the sim reads it), as `cloak_keeps_shields`.
        mining_lump: _, // The same.
        key: _, odf: _, class: _, launcher: _, kind: _, range: _, damage: _, refire: _, shot_speed: _, ammunition_cost: _, resupply_filter: _, custom_arc: _, damage_controls: _,
        duration: _, fire_sound: _, fx: _, shot_scale: _, look: _, effect_ticks: _, energy_drain: _, energy_cost: _, shot_energy: _, recharge_need: _, a1_special: _, a2_special: _, ordnance_effect: _, federation: _, stock_object: _, stock_secondary: _, bio_pulse: _, bio_pulse_shot: _, assimilatable: _,
        disable_weapons: _, decloak_on_hit: _, cloak_when_built: _, cloak_keeps_shields: _, initial_shot_delay_modifier: _, a1_utritium_scale: _, special_wave: _, // Presentation only (#1989).
        ignore_shot_delay_effects: _, ordnance_defence: _, ordnance_name: _, valid_targets: _, cannon_cycle: _, cannon_targets: _, a1_area_cannon: _, area_launcher: _, area_volley: _, probe: _, fleet_policy: _, ground_ordnance: _, replacement_keeps_log: _, replacement_log_creation: _, hull_impact: _, shield_impact: _, uni_ordnance: _, drones: _, unordered_regeneration: _, fleet_cloak: _, effect_icon: _, preserve_status: _, status_match: _, activate_on_team_change: _, toggle: _, starts_toggled_on: _, always_deduct_values: _, shot_bank: _, force_audio_visual: _, multi_ship: _, crew_loss: _, damage_variance: _, resource: _, replace: _, colonize: _, colonize_beam: _, base: _, sounds: _, features: _, raw: _,
    } = w;
    // `base` (CON-54): only the keys a sim rule reads are digested, and only for a
    // weapon whose switch for that rule is on (SIM-73, below); the rest is typed only.
    let mut c = Canon::new();
    if let Some(tech) = &w.assimilatable {
        c.text("assimilatable", tech);
    }
    if w.rear_arc {
        c.flag("rear_arc", true);
    }
    if era == ContentEra::Current && db.profile.has_fo_hook() && let Some(arc) = w.arc {
        c.list("arc", [arc.dir.0, arc.dir.1, arc.min_dot].map(fixed_text));
    }
    if let Some(rate) = w.unordered_regeneration {
        c.fixed("unordered_regeneration", rate);
    }
    c
        .text("class", &w.class.0)
        .raw("kind", match w.kind {
            crate::WeaponKind::Beam => "beam",
            crate::WeaponKind::Projectile => "projectile",
            crate::WeaponKind::PointDefence => "point_defence",
        })
        .fixed("range", w.range)
        .fixed("damage", w.damage)
        .int("refire", w.refire)
        .fixed("shot_speed", w.shot_speed)
        .int("duration", w.duration)
        .int("effect_ticks", w.effect_ticks)
        .fixed("energy_drain", w.energy_drain)
        .fixed("energy_cost", w.energy_cost)
        .flag("disable_weapons", w.disable_weapons)
        .flag("decloak_on_hit", w.decloak_on_hit)
        // Signed; absent is not zero (SIM-35).
        .opt_fixed("initial_shot_delay_modifier", w.initial_shot_delay_modifier)
        .flag("ignore_shot_delay_effects", w.ignore_shot_delay_effects)
        .flag("ordnance_defence", w.ordnance_defence)
        .raw("resource", &w.resource.map_or_else(|| "-".into(), |r| group(
            Canon::new()
                .list("add", r.add.map(fixed_text))
                .fixed("crew", r.crew)
                .flag("one_time", r.one_time)
                .flag("always_player", r.always_player)
                .flag("always_ai", r.always_ai),
        )))
        .raw("replace", &w.replace.as_ref().map_or_else(|| "-".into(), |r| replace_text(r, db.profile, era)))
        .raw("features", &features_text(db.weapon_features(w), db.profile, era, Some(&w.raw)));
    // #1739: only when set, so content without the key keeps its digest.
    if w.cloak_when_built {
        c.flag("cloak_when_built", true);
    }
    // Only when set, so every other profile keeps its digest. In Roots a stock device without a
    // nonzero `unsafeCloakDistance` sets it, so such content digests differently (and stably).
    if w.cloak_keeps_shields {
        c.flag("cloak_keeps_shields", true);
    }
    // Only when set, so other content keeps its digest: the Armada II family's commanded-special
    // rules read both (`multi_ship`: no stored order; `beneficial` on a special that is not a
    // projectile: the commanded-target test and the last-special flag).
    if w.bio_pulse_shot {
        c.flag("bio_pulse_shot", true);
    }
    if w.multi_ship {
        c.flag("multi_ship", true);
    }
    if db.profile().is_armada2() && w.base.special == Some(true) && w.kind != crate::WeaponKind::Projectile && w.base.beneficial == Some(true) {
        c.flag("special_beneficial", true);
    }
    // Only for these ordnance classes, so other content keeps its digest.
    match &w.ordnance_effect {
        None => {}
        Some(crate::weapon::OrdnanceEffect::Chant { fire, repair, damage, speed, duration }) => {
            c.list("ordnance_chant", [fire, repair, damage, speed].map(|v| fixed_text(*v))).int("ordnance_chant_ticks", *duration);
        }
        Some(crate::weapon::OrdnanceEffect::ShieldCharge { rate }) => { c.fixed("ordnance_shield_charge", *rate); }
        Some(crate::weapon::OrdnanceEffect::Pause { radius, duration }) => {
            c.fixed("ordnance_pause_radius", *radius).int("ordnance_pause_ticks", *duration);
        }
        Some(crate::weapon::OrdnanceEffect::MakeObject { object }) => { c.text("ordnance_object", object); }
        Some(crate::weapon::OrdnanceEffect::DisableWeapons { duration }) => { c.int("ordnance_disable_ticks", *duration); }
        // Written after the cloak's keys, below.
        Some(crate::weapon::OrdnanceEffect::RevealCloak { .. }) => {}
    }
    // Only for a probe launcher, so other content keeps its digest.
    if let Some(probe) = w.probe {
        c.fixed("probe_scan", probe.scan).int("probe_life", probe.life.map_or(-1, i128::from)).flag("probe_sees_cloaked", probe.sees_cloaked)
            .int("probe_max_targets", probe.max_targets).int("probe_hit_condition", probe.hit_condition);
    }
    // Only for the launchers that have it, so other content keeps its digest.
    if let Some(area) = w.area_volley {
        c.int("area_max_targets", area.max_targets).int("area_hit_condition", area.hit_condition);
        if w.is_area_missile() {
            c.flag("area_missile", true);
        }
    }
    // Only when set, so content whose mining beams have a `lifeSpan` keeps its digest.
    if w.endless_mining_beam {
        c.flag("endless_mining_beam", true);
    }
    if let Some(lump) = w.mining_lump {
        c.fixed("mining_lump", lump);
    }
    // SIM-29, SIM-39: only when set, so content without the keys keeps its digest.
    if w.activate_on_team_change {
        c.flag("activate_on_team_change", true);
    }
    // R6: only a point-defence weapon that does not toggle, so other content keeps its digest.
    if w.kind == crate::WeaponKind::PointDefence && !w.toggle {
        c.flag("no_toggle", true);
    }
    if let Some(l) = w.crew_loss {
        c.raw("crew_loss", &group(Canon::new().fixed("threshold", l.threshold).fixed("shield", l.shield).fixed("hull", l.hull)));
    }
    if w.damage_variance != Fixed::ZERO {
        c.fixed("damage_variance", w.damage_variance);
    }
    // SIM-30: a colonizer pod's payload and range, only when the ordnance is one.
    if let Some(p) = w.colonize {
        c.raw("colonize", &group(Canon::new().fixed("party_size", p.party_size).fixed("orbit_range", p.orbit_range)));
    }
    if alpha_parity && db.profile() == Profile::Sta2Classic && let Some(beam) = w.colonize_beam {
        c.raw("colonize_beam", &group(Canon::new().int("amount", beam.amount).int("transfer_ticks", beam.transfer_ticks)
            .int("duration", beam.duration).fixed("energy_cost", beam.energy_cost)));
    }
    if let Some(s) = w.a1_special {
        c.raw("a1_special", &group(Canon::new()
            .raw("kind", match s.kind {
                crate::A1SpecialKind::Mines => "mines",
                crate::A1SpecialKind::ChainPulsar => "chain_pulsar",
                crate::A1SpecialKind::EngineOverload => "engine_overload",
                crate::A1SpecialKind::Reflector => "reflector",
                crate::A1SpecialKind::DetectCloak => "detect_cloak",
                crate::A1SpecialKind::Gemini => "gemini",
                crate::A1SpecialKind::ShieldDisruptor => "shield_disruptor",
                crate::A1SpecialKind::EngineeringTeam => "engineering_team",
                crate::A1SpecialKind::PointDefense => "point_defense",
                crate::A1SpecialKind::Stasis => "stasis",
            })
            .int("duration_ticks", s.duration_ticks)
            .int("flight_ticks", s.flight_ticks)
            .fixed("radius", s.radius)
            .int("limit", s.limit)
            .fixed("bonus_damage", s.bonus_damage)
            .flag("reflect_missile", s.reflect_missile)
            .flag("reflect_beam", s.reflect_beam)
            .int("hit_condition", s.hit_condition)
            .fixed("shields_returned", s.shields_returned)
            .int("detect_class", s.detect_class)));
        if let Some((reflect, return_to_source)) = s.reflect_chance {
            c.raw("reflection", &group(Canon::new().fixed("reflect", reflect).fixed("return", return_to_source)));
        }
    }
    if let Some(s) = w.a2_special.filter(|s| era == ContentEra::Current || s.effect != crate::A2Effect::ContainmentBreach) {
        let mut special = Canon::new();
        special.raw("target", match s.target {
            crate::A2Target::Immediate => "immediate",
            crate::A2Target::Entity => "entity",
            crate::A2Target::Point => "point",
        });
        special.raw("effect", match s.effect {
            crate::A2Effect::Myotron => "myotron",
            crate::A2Effect::SensorJammer => "sensor_jammer",
            crate::A2Effect::ContainmentBreach => "containment_breach",
            crate::A2Effect::Polaron => "polaron",
            crate::A2Effect::RestoreShields(_) => "restore_shields",
            crate::A2Effect::RestoreEnergy(_) => "restore_energy",
            crate::A2Effect::Remodulate => "remodulate",
            crate::A2Effect::PsychonicBlast(_) => "psychonic_blast",
            crate::A2Effect::MicroDrain { .. } => "micro_drain",
            crate::A2Effect::SelfDestruct(_) => "self_destruct",
            crate::A2Effect::Commando(_) => "commando",
            crate::A2Effect::Regeneration(_) => "regeneration",
            crate::A2Effect::Plasma => "plasma",
            crate::A2Effect::PlasmaOverload { .. } => "plasma_overload",
            crate::A2Effect::Damage => "damage",
            crate::A2Effect::HoldingBeam { .. } => "holding_beam",
            crate::A2Effect::AutoAssimilator { .. } => "auto_assimilator",
            crate::A2Effect::ShieldProjector(_) => "shield_projector",
            crate::A2Effect::ShieldInversion(_) => "shield_inversion",
            crate::A2Effect::DeathChant { .. } => "death_chant",
            crate::A2Effect::TranswarpGate => "transwarp_gate",
            crate::A2Effect::TranswarpDrive { .. } => "transwarp_drive",
            crate::A2Effect::GalaxySeparate => "galaxy_separate",
            crate::A2Effect::Fuse { .. } => "fuse",
            crate::A2Effect::HoloGenerator => "holo_generator",
            crate::A2Effect::TractorBeam(_) => "tractor_beam",
            crate::A2Effect::Stock(_) => "stock",
            crate::A2Effect::FleetOps(_) => "fleet_ops_4",
        });
        match s.effect {
            crate::A2Effect::RestoreShields(value)
            | crate::A2Effect::RestoreEnergy(value)
            | crate::A2Effect::PsychonicBlast(value)
            | crate::A2Effect::SelfDestruct(value)
            | crate::A2Effect::Commando(value)
            | crate::A2Effect::Regeneration(value)
            | crate::A2Effect::ShieldProjector(value)
            | crate::A2Effect::ShieldInversion(value)
            | crate::A2Effect::TractorBeam(value) => { special.fixed("value", value); }
            crate::A2Effect::AutoAssimilator { rate, attack_range } => {
                special.fixed("value", rate).fixed("attack_range", attack_range);
            }
            crate::A2Effect::TranswarpDrive { initial } => { special.fixed("initial", initial); }
            crate::A2Effect::Fuse { initial, final_distance, gather, saucer, metal } => {
                special.fixed("initial", initial).fixed("final", final_distance)
                    .int("gather", gather).flag("saucer", saucer).fixed("metal", metal);
            }
            crate::A2Effect::HoldingBeam { delay, interval, party } => {
                special.int("delay", delay).int("interval", interval).fixed("party", party);
            }
            crate::A2Effect::DeathChant { fire, repair, damage, speed } => {
                special.fixed("fire", fire).fixed("repair", repair)
                    .fixed("damage", damage).fixed("speed", speed);
            }
            crate::A2Effect::MicroDrain { system, per_second } => {
                special.int("system", system).fixed("per_second", per_second);
            }
            crate::A2Effect::PlasmaOverload { mount, delay } => {
                special.int("disable_mount", mount).int("disable_ticks", delay);
            }
            crate::A2Effect::Stock(stock) => stock.digest(&mut special),
            crate::A2Effect::FleetOps(ability) => {
                use crate::def::FleetSpecialKind as Kind;
                special.list("cost", ability.cost.map(fixed_text)).fixed("crew_cost", ability.crew_cost);
                match ability.kind {
                    Kind::Sleeper { award_xp } => { special.text("kind", "sleeper").flag("award_xp", award_xp); }
                    Kind::Sabotage { probability, award_xp } => { special.text("kind", "sabotage").fixed("chance", probability).flag("award_xp", award_xp); }
                    Kind::Ram { probability } => { special.text("kind", "ram").fixed("chance", probability); }
                    Kind::Detector { radius, shrink, .. } => { special.text("kind", "detector").fixed("radius", radius).fixed("shrink", shrink); }
                    Kind::Repair => { special.text("kind", "repair"); }
                    Kind::TerrainArtillery => { special.text("kind", "terrain_artillery"); }
                    Kind::CloakControl(cloak) => { special.text("kind", "cloak_control").raw("cloak", &fleet_cloak_text(cloak)); }
                }
            }
            _ => {}
        }
        match &w.federation {
            Some(crate::def::FederationWeaponDef::Gate { portal, drain }) => {
                special.text("wormhole", portal).fixed("drain", *drain);
            }
            Some(crate::def::FederationWeaponDef::Fuse { combined, rows }) => {
                let rows = rows.iter().map(|row| format!("{}:{}:{}", row.class, row.min, row.max));
                special.text("combined", combined).list("ships", rows);
            }
            Some(crate::def::FederationWeaponDef::OmegaTractor) => { special.flag("omega", true); }
            None => {}
        }
        special.int("duration", s.duration)
            .int("flight", s.flight)
            .int("max_targets", s.max_targets)
            .int("hit_condition", s.hit_condition)
            .flag("projectile", s.projectile);
        if w.area_launcher {
            special.flag("area_launcher", true);
            if w.is_area_missile() {
                special.flag("area_missile", true);
            }
        }
        // The launcher class decides rules of its own; without an ordnance it is `class`.
        if w.launcher != w.class {
            special.text("launcher", &w.launcher.0);
        }
        if let Some(object) = &w.stock_object {
            special.text("spawned_object", object);
            // The launcher consumes these parameters. Static map nebulae
            // already digest the radius of each placed region separately.
            if let Some(hazard) = db.key(object).and_then(|key| db.unit(key)).and_then(|u| u.special_hazard) {
                let mut canon = Canon::new();
                canon.fixed("radius", hazard.radius).fixed("damage", hazard.damage).int("lifetime", hazard.lifetime);
                // Only the ion storm grows, so the other fields keep their text.
                if let Some(storm) = hazard.storm {
                    canon.int("storm_steps", storm.steps).fixed("storm_step_size", storm.step_size);
                }
                special.raw("object_hazard", &group(&mut canon));
            }
        }
        if let Some(secondary) = &w.stock_secondary {
            special.text("secondary_object", secondary);
        }
        if let Some(pulse) = &w.bio_pulse {
            special.list("ships", pulse.rows.iter().map(|row| format!("{}:{}:{}", row.class, row.min, row.max)));
            special.fixed("formation_behind", pulse.behind).fixed("formation_radius", pulse.radius);
            for (key, shot) in [("support_shot", &pulse.support_shot), ("main_shot", &pulse.main_shot)] {
                if let Some(shot) = shot {
                    special.text(key, shot);
                }
            }
        }
        c.raw("a2_special", &group(&mut special));
    }
    // SIM-73: the keys of the hit roll and of per-target damage, only under their
    // switches and only when set, so every other weapon keeps its text.
    let table = |l: &crate::Lookup| group(Canon::new().fixed("base", l.base).list("rows", l.iter().map(|(name, v)| format!("{}:{}", quoted(name), fixed_text(v)))));
    if let Some(cloak) = w.fleet_cloak { c.raw("fleet_cloak", &fleet_cloak_text(cloak)); }
    if w.shot_energy != Fixed::ZERO { c.fixed("shot_energy", w.shot_energy); }
    if let Some(crate::weapon::OrdnanceEffect::RevealCloak { duration }) = w.ordnance_effect { c.int("fleet_cloak_reveal", duration); }
    // The effect-bar keys, only when one is off its default, so every other weapon keeps its text.
    if w.effect_icon.is_set() {
        c.flag("effect_icon_hidden", w.effect_icon.hidden).flag("effect_icon_negative", w.effect_icon.negative).flag("effect_icon_shown_as", w.effect_icon.shown_as_effect);
    }
    let policy = w.fleet_policy;
    for (key, enabled) in [
        ("override_subsystem", policy.override_subsystem),
        ("override_cease_fire", policy.override_cease_fire),
        ("suppress_retaliation", policy.suppress_retaliation),
        ("terrain_only", policy.terrain_only),
    ] {
        if enabled { c.flag(key, true); }
    }
    let regular_stock = db.profile().is_stock_armada() && !policy.terrain_only;
    if let Some(ground) = &w.ground_ordnance
        && (!regular_stock || era >= ContentEra::PreBlackHole)
    {
        let mut rule = Canon::new();
        rule.text("explosion", &ground.explosion).fixed("radius", ground.radius);
        if ground.life > 0 {
            rule.int("life", ground.life);
        }
        if let Some(blast) = &ground.blast {
            blast_canon(&mut rule, blast);
        }
        c.raw("ground_ordnance", &group(&mut rule));
    }
    let antimatter = era >= ContentEra::PreStockCombat && w.class.0 == "antimine"
        && w.a1_special.is_some_and(|data| data.kind == crate::A1SpecialKind::Mines);
    let gravity = era >= ContentEra::PreStockDeath && w.class.0 == "gravmine"
        && w.a2_special.is_some_and(|data| matches!(data.effect,
            crate::A2Effect::Stock(crate::stock_special::StockSpecial::GravityMine { .. })));
    if regular_stock && (antimatter || gravity)
    {
        c.opt_fixed("mine_detection", w.base.detect_radius);
        if w.base.ignore_shield == Some(true) {
            c.flag("mine_ignores_shields", true);
        }
        if db.profile() == Profile::Sta1Classic {
            c.opt_fixed("mine_turn", w.base.omega_turn);
        } else {
            c.opt_fixed("mine_acceleration", w.base.shot_accel);
            c.flag("mine_targets_stations", w.base.can_attack_stations.unwrap_or(true));
        }
    }
    if w.preserve_status { c.flag("preserve_status", true); }
    if w.status_match != crate::def::StatusMatch::default() {
        let m = &w.status_match;
        c.raw("status_match", &group(Canon::new().text("type", &m.weapon_type).int("slot", m.button_slot)
            .text("ordnance", m.ordnance.as_deref().unwrap_or("")).int("affector", m.affector_type.unwrap_or(-1)).flag("affects", m.affector_type.is_some())));
    }
    if w.replacement_keeps_log { c.flag("replacement_keeps_log", true); }
    if w.replacement_log_creation != crate::def::LogOrigin::Built { c.int("replacement_log_creation", w.replacement_log_creation as u8); }
    if let Some(targets) = w.cannon_targets {
        c.raw("cannon_targets", &group(Canon::new().int("base", targets.base).int("extra", targets.extra)
            .flag("primary", targets.primary).flag("loop", targets.repeat_targets).flag("self", targets.self_target)
            .flag("closest", targets.closest).int("relation", targets.relation).int("invalid", targets.invalid).int("cloaked", targets.cloaked)));
    }
    if let Some(rule) = &w.uni_ordnance {
        c.raw("uni_ordnance", &group(Canon::new().int("damage_mode", rule.damage_mode).int("rolls", rule.rolls)
            .list("effects", rule.effects.iter().map(|(chance, time)| group(Canon::new()
                .raw("chance", &table(chance)).raw("time", &table(time)))))
            .list("drain_rates", rule.drain_rates.map(fixed_text))
            .raw("extra_weapon", &rule.extra_weapon.as_deref().map_or_else(|| "-".into(), quoted))
            .flag("extra_reset", rule.extra_timer_reset)
            .fixed("boarding_rate", rule.boarding_rate).flag("boarding_subtract", rule.boarding_subtract)));
    }
    let features = db.weapon_features(w);
    let fo4 = alpha_parity && db.profile() == Profile::FleetOps4;
    // Where the sim runs the cycle (`sta_sim`, `fleet_ops_cycle`). Older saves knew it in Fleet Operations 4 alone.
    let runs_cycle = if w.kind == crate::WeaponKind::PointDefence {
        features.point_defense_cycles
    } else {
        crate::weapon::cannons_run_their_delays(db.profile())
    };
    if (fo4 || era == ContentEra::Current && runs_cycle) && let Some(cycle) = &w.cannon_cycle {
        c.raw("cannon_cycle", &group(Canon::new()
            .list("delays", cycle.delays.iter().map(ToString::to_string))
            .int("repeat_at", cycle.repeat_at as i128)
            .int("ready_idle_reset", cycle.ready_idle_reset)));
    }
    // The ordnance defence of every Fleet Operations game looks the incoming ordnance up by name. The older text had
    // it for Fleet Operations 4 alone.
    if fo4 || era == ContentEra::Current && matches!(db.profile(), Profile::Fo3 | Profile::Fo4) {
        if let Some(name) = &w.ordnance_name {
            c.text("ordnance_name", name);
        }
        if w.kind == crate::WeaponKind::Projectile && w.base.beneficial == Some(true) {
            c.flag("ordnance_beneficial", true);
        }
    }
    if fo4 && w.ordnance_defence {
        if let Some(l) = &w.valid_targets {
            c.raw("ordnance_defence_targets", &table(l));
        }
        if !features.weapon_hit_roll && let Some(l) = &w.base.hit_chance {
            c.raw("ordnance_defence_hit_chance", &table(l));
        }
    }
    if era == ContentEra::Current && !(fo4 && w.ordnance_defence) && let Some(l) = &w.valid_targets {
        c.raw("valid_targets", &table(l));
    }
    if era == ContentEra::Current && features.weapon_hit_roll && w.base.hit_chance_mode != 0 {
        c.int("hit_chance_mode", i128::from(w.base.hit_chance_mode));
    }
    // `regularWeaponDelay` holds the regular weapons after a special (`sta_sim::specials::a2`; every game profile).
    if era == ContentEra::Current && w.base.regular_weapon_delay.is_some_and(|d| d > Fixed::ZERO) {
        c.opt_fixed("regular_weapon_delay", w.base.regular_weapon_delay);
    }
    if features.weapon_hit_roll {
        let t = &w.base.to_hit;
        if let Some(l) = &w.base.hit_chance {
            c.raw("hit_chance", &table(l));
        }
        if [t.stop_to_hit, t.to_hit_stop, t.impulse_to_hit, t.to_hit_impulse].iter().any(Option::is_some) {
            c.raw("to_hit", &group(
                Canon::new()
                    .opt_fixed("stop_to_hit", t.stop_to_hit)
                    .opt_fixed("to_hit_stop", t.to_hit_stop)
                    .opt_fixed("impulse_to_hit", t.impulse_to_hit)
                    .opt_fixed("to_hit_impulse", t.to_hit_impulse)));
        }
    }
    if features.weapon_target_damage
        && let Some(l) = &w.base.damage_base
    {
        c.raw("damage_rows", &table(l));
    }
    if features.weapon_target_damage
        && let Some(l) = &w.base.damage_variance
    {
        c.raw("variance_rows", &table(l));
    }
    // `ordnance_flight`: the keys a torpedo's flight reads, only under the switch and only for a
    // torpedo class, so every other weapon keeps its text.
    let missile_flight = features.ordnance_flight && (db.profile != Profile::Sta1Classic
        || era >= ContentEra::PreInfiniteMoon || w.raw.bool("Feature_ordnance_flight") == Some(true));
    // The Fleet Operations torpedo class flies since the current era.
    let torpedo = crate::weapon::TORPEDO_CLASSES.contains(&w.class.0.as_str())
        || (era == ContentEra::Current && crate::weapon::flies_as_torpedo(db.profile, &w.class.0));
    if missile_flight && w.kind == crate::WeaponKind::Projectile && torpedo {
        c.raw("flight", &group(
            Canon::new()
                .opt_fixed("life_span", w.base.life_span)
                .opt_fixed("seek_time", w.base.seek_time)
                .opt_fixed("omega_turn", w.base.omega_turn)));
    }
    // The weapon's `special` key (read by `sta_sim::movement::approach`); only when set to 1.
    if w.base.special == Some(true) {
        c.raw("special", "1");
    }
    // specials::a2 only bypasses invalidation for an explicit true.
    if era == ContentEra::Current && w.base.ignore_valid_as_target == Some(true) {
        c.flag("ignore_valid_as_target", true);
    }
    // `sta_sim::combat::invalid_target`: the team mark, and the Roots gate and damage multiplier.
    if era == ContentEra::Current && w.base.force_invalidate_target == Some(true) {
        c.flag("force_invalidate_target", true);
    }
    if era == ContentEra::Current && let Some(lod) = w.base.lod_shift.filter(|v| *v != Fixed::ZERO) {
        c.raw("lod_shift", &fixed_text(lod));
    }
    if features.weapon_cloak_fire && w.base.cloak_enable == Some(true) {
        c.raw("cloak_enable", "1");
    }
    if features.weapon_target_masks && w.base.targets != crate::TargetMaskDef::default() {
        let m = &w.base.targets;
        let flag = |b: Option<bool>| b.map_or_else(|| "-".to_owned(), |b| u8::from(b).to_string());
        c.raw("targets", &group(
            Canon::new()
                .raw("enemy_craft", &flag(m.enemy_craft))
                .raw("enemy_buildings", &flag(m.enemy_buildings))
                .raw("allied_craft", &flag(m.allied_craft))
                .raw("allied_buildings", &flag(m.allied_buildings))
                .raw("enemy_planets_only", &flag(m.enemy_planets_only))
                .raw("location", &flag(m.location))));
    }
    c.finish()
}

/// The movement radius plus the fitted shield shape stock ordnance meets (Roots: and its scale).
fn geometry_text(db: &ContentDb, u: &UnitDef, era: ContentEra) -> String {
    let mut text = Canon::new();
    text.fixed("radius", u.radius);
    // The Fleet Operations profiles collide by the ellipsoid since station collision moved to it.
    let shields = db.profile.is_stock_armada() || (era == ContentEra::Current && db.profile.is_armada2());
    if era >= ContentEra::PreStockMissile && shields
        && let Some(shield) = u.shield_geometry
    {
        let vector = |v: sta_core::Vec3| [v.x, v.y, v.z].map(fixed_text);
        text.list("shield_centre", vector(shield.centre)).list("shield_axes", vector(shield.axes));
        // Roots: the factor its ordnance contact puts on the ellipsoid (`sta_sim::combat::ordnance_motion`).
        if era == ContentEra::Current
            && let Some(scale) = u.shield_contact_scale(db.profile)
        {
            text.fixed("shield_scale", scale);
        }
    }
    if era >= ContentEra::PreInfiniteMoon && !u.torpedo_origins.is_empty() {
        text.list("torpedo_origins", u.torpedo_origins.iter().map(|(mount, at)| {
            format!("{}:{},{},{}", mount, fixed_text(at.x), fixed_text(at.y), fixed_text(at.z))
        }));
    }
    text.finish()
}

fn condition_text(c: &crate::Condition) -> String {
    use crate::Condition as C;
    match c {
        C::Have { odf, must_not: false } => format!("have:{}", quoted(odf)),
        C::Have { odf, must_not: true } => format!("lack:{}", quoted(odf)),
        C::OtherTeam(requirement) => {
            let kind = if requirement.ally { "ally" } else { "enemy" };
            if requirement.ally && requirement.objects.is_empty()
                && let Some(race) = &requirement.race
            {
                return format!("ally:{}", quoted(race));
            }
            let race = requirement.race.as_deref().map_or_else(|| "-".into(), quoted);
            let objects = requirement.objects.iter().map(|(odf, absent)| {
                format!("{}:{}", if *absent { "lack" } else { "have" }, quoted(odf))
            });
            let mut fields = Canon::new();
            fields.raw("race", &race).list("objects", objects);
            format!("{kind}:{}", group(&mut fields))
        }
        C::Race(r) => format!("race:{}", quoted(r)),
        // The tooltips are display text.
        C::Unique { max, count_constructions, .. } => format!("unique:{max}:{count_constructions}"),
        C::CapList { name, context } => {
            let context = context.as_deref().map_or_else(|| "-".into(), quoted);
            format!("cap:{}:{context}", quoted(name))
        }
    }
}

/// A tech tree entry's gate: `{withheld=0;dependency_build_possible=1;requirements=[...]}`.
fn tech_text(e: &crate::TechEntry) -> String {
    let reqs = e.requirements.iter().map(|r| {
        let mut requirement = Canon::new();
        requirement.raw("group", &if r.groups.is_empty() { "-".into() } else { r.groups.iter().map(u32::to_string).collect::<Vec<_>>().join(",") })
            .flag("hide", r.hide_unavailable).list("when", r.conditions.iter().map(condition_text));
        if let Some(id) = r.id { requirement.int("id", id); }
        if r.minimum_conditions != 0 { requirement.int("minimum_conditions", r.minimum_conditions); }
        group(&mut requirement)
    });
    let mut entry = Canon::new();
    entry.flag("withheld", e.withheld)
        .flag("dependency_build_possible", e.dependency_build_possible)
        .list("requirements", reqs);
    if let Some(expr) = &e.custom_eval { entry.list("custom_eval", expr.canonical()); }
    group(&mut entry)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ContentEra {
    PreAlpha,
    PreRanks,
    PreStockArtillery,
    PreBlackHole,
    PreMineFlight,
    PreStockCombat,
    PreStockDeath,
    PreMineShield,
    PreStockMissile,
    PreInfiniteMoon,
    PreDilithiumCap,
    PreA1AttackPaths,
    PreA1BeamHardpoints,
    PreA1BlackHolePathing,
    PreA1ContainmentBreach,
    Current,
}

/// Every resolved sim-visible rule of `db` (see [`crate::digest`]).
const A1_AREA_CANNON: &str = "a1-area-cannon:";
const A1_SPECIAL_AREA_CANNON: &str = "a1-special-area-cannon:";
const A1_ATTITUDE: &str = "a1-attitude:";
const A1_PLAY_ATTITUDE: &str = "content:a1-play-attitude";
const A1_CLOAKED_SPECIAL: &str = "a1-cloaked-special:";
const WEAPON_DAMAGE_CONTROLS: &str = "weapon-damage-controls:";
const MODULE_TECHNOLOGY: &str = "module:a2fo-buildyard-technology";
const DIRECT_MINING: &str = "direct-mining:";
const CRAFT_NAME_RULE: &str = "craft-name-rule:";
const RECYCLE_COST: &str = "content:scaled-recycle-cost";
const NEBULA_SENSORS: &str = "content:nebula-sensor-holds";
const BASE_PLAN_PERIOD: &str = "content:base-plan-period";

fn is_a1_attitude_rule(key: &str) -> bool {
    key == A1_PLAY_ATTITUDE || key.starts_with(A1_ATTITUDE)
}

fn is_a1_asteroid_rule(key: &str) -> bool {
    key.strip_prefix("RTS_CFG.h:").is_some_and(|key| {
        key == crate::A1AsteroidPathing::COST_KEY || key == crate::A1AsteroidPathing::WIDTH_KEY
    })
}

fn digest_entries(db: &ContentDb, era: ContentEra) -> Vec<DigestEntry> {
    let mut out = db.rules.digest_entries();
    if era >= ContentEra::PreA1AttackPaths && db.profile == Profile::Sta1Classic
        && let Some(max) = db.rules.legacy_start().max_dilithium
    {
        out.push(DigestEntry::new("RTS_CFG.h:cfgMaxDilithium", max.to_string()));
    }
    if era < ContentEra::PreStockArtillery {
        out.retain(|entry| entry.key != "RTS_CFG.h:firearc");
    }
    if era == ContentEra::PreAlpha {
        out.retain(|entry| entry.key != "RTS_CFG.h:cfgCLOVERLEAF_RADIUS_MODIFIER");
    }
    if era >= ContentEra::PreStockArtillery && !db.gift_denied.is_empty() {
        let mut denied = Canon::new();
        denied.list("races", db.gift_denied.iter().map(|(race, mask)| format!("{}:{mask}", quoted(race))));
        out.push(DigestEntry::new("race:fleet-ops-gifts", denied.finish()));
    }
    if era == ContentEra::Current { out.extend(db.owner_variants.digest()); }
    if era == ContentEra::Current {
        for (&key, chain) in &db.rank_families {
            let mut family = Canon::new();
            family.list("levels", chain.iter().map(|&level| quoted(db.name(level).expect("validated rank"))));
            out.push(DigestEntry::new(format!("rank-family:{}", db.name(key).expect("validated rank")), family.finish()));
        }
        for (race, modifier) in db.collective_xp.iter() {
            out.push(DigestEntry::new(format!("collective-xp:{race}"), fixed_text(*modifier)));
        }
    }
    if era >= ContentEra::PreStockArtillery && !db.xp_denied.is_empty() {
        let mut denied = Canon::new();
        denied.list("races", db.xp_denied.iter().map(|race| quoted(race)));
        out.push(DigestEntry::new("race:xp-denied", denied.finish()));
    }
    // CON-59: only what is set or shipped, so content without formation data keeps its digest.
    out.extend(db.rules.group_digest_entries(db.profile));
    if era >= ContentEra::PreA1ContainmentBreach && db.profile == Profile::Sta1Classic {
        out.extend(db.rules.a1_black_hole_digest_entries());
    }
    if era == ContentEra::Current && db.profile == Profile::Sta1Classic {
        out.extend(db.rules.a1_asteroid_digest_entries());
    }
    if era == ContentEra::Current && db.rules.a2fo_module_technology() {
        let mut bindings = Vec::new();
        let mut labels = BTreeSet::new();
        for unit in db.units() {
            let Some(modules) = db.build_modules(unit) else { continue };
            for (slot, definition) in modules.slots().iter().enumerate() {
                if let Some(label) = &definition.technology_entry {
                    bindings.push(group(Canon::new().text("yard", &unit.odf).int("slot", slot as u32)
                        .text("entry", label)));
                    labels.insert(label);
                }
            }
        }
        if !bindings.is_empty() {
            let definitions = labels.into_iter().map(|label| {
                let value = db.tech.as_ref().and_then(|tree| tree.module_rules_text(label)).unwrap_or_else(|| "-".into());
                group(Canon::new().text("entry", label).raw("rule", &value))
            });
            let canonical = Canon::new().list("slots", bindings).list("definitions", definitions).finish();
            out.push(DigestEntry::new(MODULE_TECHNOLOGY, canonical));
        }
    }
    if era == ContentEra::Current
        && db.scaled_recycle_cost()
        && db.rules().has_unused_recycle_resource()
    {
        out.push(DigestEntry::new(RECYCLE_COST, "1"));
    }
    if era == ContentEra::Current && db.nebula_sensor_holds()
        && db.units().any(|unit| unit.nebula_effects.is_some_and(|effects| effects.disable_sensors))
    {
        out.push(DigestEntry::new(NEBULA_SENSORS, "1"));
    }
    // The sim refreshes a team's threat peak by the base plan's period.
    if era == ContentEra::Current && db.reads_threat_peak() {
        out.push(DigestEntry::new(BASE_PLAN_PERIOD, db.base_plan_period().to_string()));
    }
    if era == ContentEra::Current { out.extend(sim_fields::entries(db)); }
    out.extend(db.formations.digest_entries());
    out.extend(db.strategic_map.digest_entries());
    out.extend(db.team_palette.digest_entries());
    out.push(DigestEntry::new("content:profile", db.lineage()));
    out.push(DigestEntry::new("content:features", features_text(&db.features, db.profile, era, None)));
    if db.profile.is_armada2() {
        let ranges: Vec<_> = db.defs.iter().filter_map(|(name, def)| match def {
            Def::Unit(u) => u.stats.damaged_scan.filter(|&range| range != Fixed::ZERO)
                .map(|range| format!("{}:{}", quoted(name), fixed_text(range))),
            _ => None,
        }).collect();
        if !ranges.is_empty() {
            out.push(DigestEntry::new("content:damaged-scan", ranges.join(",")));
        }
    }
    if db.a1_officers() {
        out.push(DigestEntry::new("content:a1-officer-progression", "enabled"));
    }
    if let Some(maximum) = db.a1_starting_officers() {
        out.push(DigestEntry::new("content:a1-max-officers", maximum.to_string()));
    }
    // CON-52: only when the model has its block, so every other content keeps its digest.
    if let Some(p) = db.a1_play_physics() {
        out.push(DigestEntry::new("content:a1-play-physics", crate::a1_physics::dynamics_text(p)));
        if era == ContentEra::Current && let Some(attitude) = &p.attitude {
            out.push(DigestEntry::new(A1_PLAY_ATTITUDE, crate::a1_physics::attitude_text(attitude)));
        }
    }
    out.push(DigestEntry::new("content:tech-tree", if db.tech.is_some() { "gated" } else { "none" }));
    // Only for explosions that set these keys, so every other content keeps its digest.
    for (explosion, unit) in db.sim_explosions.objects.iter().filter(|_| era == ContentEra::Current) {
        let unit = db.name(*unit).unwrap_or("-");
        out.push(DigestEntry::new(digest::key("explosion-object:", explosion), quoted(unit)));
    }
    for explosion in db.sim_explosions.exploder_blamed.iter().filter(|_| era == ContentEra::Current) {
        out.push(DigestEntry::new(digest::key("explosion-blames-exploder:", explosion), "on"));
    }
    for explosion in db.sim_explosions.attacker_blamed.iter().filter(|_| era == ContentEra::Current) {
        out.push(DigestEntry::new(digest::key("explosion-blames-attacker:", explosion), "on"));
    }
    for (explosion, ring) in db.sim_explosions.death_rings.iter().filter(|_| era == ContentEra::Current) {
        let mut rule = Canon::new();
        blast_canon(&mut rule, &ring.blast);
        rule.fixed("delay", ring.delay).fixed("minimum", ring.minimum);
        out.push(DigestEntry::new(digest::key("explosion-death-ring:", explosion), rule.finish()));
    }
    out.push(DigestEntry::new("resources:slots", format!("[{}]", crate::resources::KEYS.join(","))));
    out.push(DigestEntry::new("resources:aliases", db.resources.aliases_text()));
    // A definition's tech tree entry is part of its own entry (the `tech`
    // field), not an entry of its own: Fleet Operations 4.0 has ~5,800 of
    // them for its definitions, and with separate keys its rule list would
    // come within 15% of the wire's bound (NET-01: 16,384). Entries for
    // ODFs that are no definition here gate nothing the sim can meet:
    // nothing can build or own such an ODF, so a condition on it holds or
    // fails alike whatever the entry says (FO 4.0's tree has ~3,400).
    let tech = |name: &str| db.tech.as_ref().and_then(|t| t.entry(name)).map_or_else(|| "-".to_owned(), tech_text);
    for (name, def) in &db.defs {
        match def {
            Def::Unit(u) => {
                let value = format!("{};tech={}", unit_text(db, u, era), tech(name));
                let value = if era == ContentEra::Current { sim_fields::append(value, &sim_fields::unit(db, u)) } else { value };
                out.push(DigestEntry::new(digest::key("unit:", name), value));
                out.push(DigestEntry::new(digest::key("geometry:", name), geometry_text(db, u, era)));
                if db.profile == Profile::Sta1Classic && let Some(p) = &u.a1_combat_dynamics {
                    let basic = |p: &crate::A1Dynamics| crate::A1Dynamics { attitude: None, ..*p };
                    if Some(basic(p)) != db.a1_play_physics().map(basic) {
                        out.push(DigestEntry::new(digest::key("a1-dogfight:", name), crate::a1_physics::dynamics_text(p)));
                    }
                    if era == ContentEra::Current && let Some(attitude) = &p.attitude {
                        out.push(DigestEntry::new(digest::key(A1_ATTITUDE, name), crate::a1_physics::attitude_text(attitude)));
                    }
                }
                if era == ContentEra::Current && db.rules.a2fo_station_rotation() {
                    let margins = u.station_placement_margins(db.profile);
                    if margins != [Fixed::ZERO; 4] {
                        out.push(DigestEntry::new(digest::key("station-placement-margins:", name),
                            Canon::new().list("margins", margins.map(fixed_text)).finish()));
                    }
                }
                // Explicitly distinguish a fixed box with no margins from the
                // old clear-radius rule, even when no buffer keys are present.
                // Keep the stock entry under A2FOExtensions too. Removing the
                // rotation module must recover the stock digest for replay.
                if era == ContentEra::Current
                    && matches!(db.profile, Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4)
                    && u.repair_bounds.is_some()
                    && matches!(u.class.0.as_str(), "starbase" | "shipyard" | "buildyard" | "research"
                        | "mining" | "p_mining" | "sensor" | "trading_station")
                {
                    out.push(DigestEntry::new(digest::key("stock-station-box:", name),
                        Canon::new().list("margins", u.station_placement_margins(db.profile).map(fixed_text)).finish()));
                }
                // Roots: the attack pattern the buffer slots pick for computer and neutral ships.
                if era == ContentEra::Current && let Some(pattern) = u.buffer_attack_pattern(db.profile) {
                    out.push(DigestEntry::new(digest::key("buffer-attack-pattern:", name), format!("{pattern:?}")));
                }
                // The site clearance from the map edge and other stations' clearance.
                if era == ContentEra::Current && db.profile.is_armada2() && u.footprint_buffer() != Fixed::ZERO {
                    out.push(DigestEntry::new(digest::key("station-footprint-buffer:", name), fixed_text(u.footprint_buffer())));
                }
                // The grid snap of the build site (the freighterSize it reads is digested on its own).
                if era == ContentEra::Current && u.footprint_aligned(db.profile) {
                    out.push(DigestEntry::new(digest::key("station-footprint-aligned:", name), "1".to_owned()));
                }
                // Only the refusal of a site is a rule of the match; the colour of the ghost is not.
                if era == ContentEra::Current && let Some(rule) = u.beneficial_build(db.profile).filter(|rule| rule.force) {
                    out.push(DigestEntry::new(digest::key("station-beneficial-build:", name),
                        Canon::new().list("classes", rule.classes).fixed("radius", rule.radius).flag("invert", rule.invert).finish()));
                }
                let vector = |v: sta_core::Vec3| format!("[{},{},{}]", fixed_text(v.x), fixed_text(v.y), fixed_text(v.z));
                if era >= ContentEra::PreA1BeamHardpoints && db.profile == Profile::Sta1Classic && !u.a1_attack_paths.is_empty() {
                    let mut entry = Canon::new();
                    entry.list("paths", u.a1_attack_paths.iter().map(|points| {
                        format!("[{}]", points.iter().copied().map(vector).collect::<Vec<_>>().join(","))
                    }));
                    out.push(DigestEntry::new(digest::key("a1-attack-paths:", name), entry.finish()));
                }
                if era >= ContentEra::PreA1BlackHolePathing && db.profile == Profile::Sta1Classic {
                    let beam = &u.a1_beam_hardpoints;
                    let groups = beam.systems.iter();
                    if groups.clone().any(|group| !group.is_empty()) {
                        let mut entry = Canon::new();
                        entry.list("targets", groups.map(|points| {
                            format!("[{}]", points.iter().copied().map(vector).collect::<Vec<_>>().join(","))
                        }));
                        out.push(DigestEntry::new(digest::key("a1-beam-hardpoints:", name), entry.finish()));
                    }
                }
                if era == ContentEra::Current && crate::target_hardpoints::fires_from_listed_nodes(db.profile) && !u.hit_hardpoints.is_empty() {
                    let hit = &u.hit_hardpoints;
                    let mut entry = Canon::new();
                    entry.list("origins", hit.origins.iter().map(|(mount, nodes)| {
                        format!("[{mount},{}]", nodes.iter().copied().map(vector).collect::<Vec<_>>().join(","))
                    }));
                    entry.list("extra", hit.extra_origins.iter().copied().map(vector));
                    entry.list("locations", hit.locations.iter().map(|points| {
                        format!("[{}]", points.iter().copied().map(vector).collect::<Vec<_>>().join(","))
                    }));
                    out.push(DigestEntry::new(digest::key("hit-hardpoints:", name), entry.finish()));
                }
                if era >= ContentEra::PreStockCombat && db.profile.is_armada2() && let Some(aim) = u.mine_aim {
                    let mut entry = Canon::new();
                    entry.list("locations", aim.all().map(vector));
                    out.push(DigestEntry::new(digest::key("mine-aim:", name), entry.finish()));
                }
                // The simulation draws a row, including blank rows, and checks
                // occupancy by index. Captions themselves are presentation.
                if era == ContentEra::Current && !u.stats.possible_craft_names.is_empty() {
                    let rows = u.stats.possible_craft_names.len().min(usize::from(u16::MAX));
                    let hero = rows > 1 && u.stats.is_hero == Some(true);
                    out.push(DigestEntry::new(digest::key(CRAFT_NAME_RULE, name), format!("{rows}:{hero}")));
                }
                if (era >= ContentEra::PreStockDeath && db.profile.is_armada2()
                    || era >= ContentEra::PreMineShield && db.profile == Profile::Sta1Classic)
                    && db.unit_features(u).dying_phase && u.stats.is_hero == Some(true)
                {
                    out.push(DigestEntry::new(digest::key("hero-destruction:", name), "1"));
                }
                // Roots: a zero `southBuffer` gives a fast-dying unit the standing length (`sta_sim` dying).
                if era == ContentEra::Current && db.profile == Profile::Fo4 && db.unit_features(u).dying_phase
                    && !u.drifts_when_dying()
                {
                    out.push(DigestEntry::new(digest::key("standing-death:", name), "1"));
                }
                if let Some(facings) = u.shield_facings {
                    let mut entry = Canon::new();
                    entry.list("facings", facings.map(fixed_text));
                    entry.list("armour", [u8::from(u.shields_as_armour).to_string()]);
                    out.push(DigestEntry::new(digest::key("quad-shield-facings:", name), entry.finish()));
                }
                if !u.turret_mounts.is_empty() {
                    let mut entry = Canon::new();
                    entry.list("mounts", u.turret_mounts.iter().map(|mount| {
                        let [left, right] = mount.yaw_limits;
                        let [low, high] = mount.pitch_limits;
                        format!("[{},{},{},{},{},{},{},{},{}]", mount.slot,
                            fixed_text(mount.yaw_rate), fixed_text(mount.pitch_rate),
                            fixed_text(mount.rest_yaw), fixed_text(mount.rest_pitch),
                            fixed_text(left), fixed_text(right), fixed_text(low), fixed_text(high))
                    }));
                    entry.list("return_to_rest", u.turret_mounts.iter().map(|mount| u8::from(mount.return_to_rest).to_string()));
                    out.push(DigestEntry::new(digest::key("native-turrets:", name), entry.finish()));
                }
                if !u.native_muzzles.is_empty() {
                    let mut entry = Canon::new();
                    entry.fixed("model_scale", u.scale);
                    entry.list("muzzles", u.native_muzzles.iter().map(|muzzle| {
                        let mut fields = Canon::new();
                        fields.int("slot", muzzle.slot as u64).raw("at", &vector(muzzle.at))
                            .list("parents", muzzle.parents.iter().map(|parent| {
                                let mut transform = Canon::new();
                                transform.raw("at", &vector(parent.at)).list("basis", parent.basis.map(vector));
                                if let Some((axis, scale)) = parent.pivot {
                                    transform.int("axis", axis as u8).list("scale", scale.map(fixed_text));
                                }
                                group(&mut transform)
                            }));
                        group(&mut fields)
                    }));
                    out.push(DigestEntry::new(digest::key("native-muzzles:", name), entry.finish()));
                }
                if let Some(role) = u.ferengi_role {
                    let value = match role {
                        crate::def::FerengiRole::Trader => "trader",
                        crate::def::FerengiRole::Scavenger => "scavenger",
                    };
                    out.push(DigestEntry::new(digest::key("ferengi-role:", name), value));
                }
                if u.attack_modes_off {
                    out.push(DigestEntry::new(digest::key("attack-modes-off:", name), "1"));
                }
                if era == ContentEra::Current && u.combat_orders_refused {
                    out.push(DigestEntry::new(digest::key("combat-orders-refused:", name), "1"));
                }
                if era == ContentEra::Current && u.orders_refused {
                    out.push(DigestEntry::new(digest::key("orders-refused:", name), "1"));
                }
                if let Some(rate) = u.repair.recycle_exchange_rate {
                    out.push(DigestEntry::new(digest::key("resource-recycler:", name), fixed_text(rate)));
                }
                let implicit = u.repair.repair_hardpoint.is_none();
                let mut dock = Canon::new();
                if let Some(attachment) = u.repair_attachment {
                    let value = Canon::new()
                        .raw("origin", &vector(attachment.origin))
                        .list("axes", attachment.axes.map(vector))
                        .finish();
                    if implicit {
                        dock.raw("attachment", &value);
                    } else {
                        out.push(DigestEntry::new(digest::key("repair-geometry:", name), value));
                    }
                }
                if let Some(bounds) = u.repair_bounds {
                    dock.raw("min", &vector(bounds.min)).raw("max", &vector(bounds.max));
                }
                if u.repair_bounds.is_some() || (implicit && u.repair_attachment.is_some()) {
                    out.push(DigestEntry::new(digest::key("repair-dock:", name), dock.finish()));
                }
            }
            Def::Weapon(w) => {
                if era == ContentEra::Current && db.direct_mining_credit(w) {
                    out.push(DigestEntry::new(digest::key(DIRECT_MINING, name), "1"));
                }
                if era == ContentEra::Current && db.a1_cloaked_special(w) {
                    out.push(DigestEntry::new(digest::key(A1_CLOAKED_SPECIAL, name), "1"));
                }
                if era == ContentEra::Current && let Some(control) = &w.damage_controls {
                    let table = |values: &crate::Lookup| group(Canon::new().fixed("base", values.base)
                        .list("rows", values.iter().map(|(odf, value)| format!("{}:{}", quoted(odf), fixed_text(value)))));
                    out.push(DigestEntry::new(digest::key(WEAPON_DAMAGE_CONTROLS, name), Canon::new()
                        .flag("shield", control.can_damage_shields).flag("hull", control.can_damage_hull)
                        .raw("shield_multiplier", &table(&control.shield)).raw("hull_multiplier", &table(&control.hull)).finish()));
                }
                let mut value = weapon_text(db, w, era);
                if era >= ContentEra::PreStockArtillery {
                    let mut extension = Canon::new();
                    if w.ammunition_cost != [Fixed::ZERO; 3] {
                        extension.list("ammunition_cost", w.ammunition_cost.map(fixed_text));
                    }
                    if let Some(filter) = &w.resupply_filter {
                        extension.raw("resupply_weapon", &resupply_filter_text(filter));
                    }
                    if db.rules.custom_fire_arcs() && let Some(arc) = w.custom_arc {
                        extension.raw("custom_fire_arc", &group(Canon::new().flag("cone", arc.cone)
                            .fixed("yaw", arc.yaw).fixed("pitch", arc.pitch).list("widths", arc.widths.map(fixed_text))));
                    }
                    let extension = extension.finish();
                    if !extension.is_empty() {
                        value.push(';');
                        value.push_str(&extension);
                    }
                }
                let value = format!("{value};tech={}", tech(name));
                let value = if era == ContentEra::Current { sim_fields::append(value, &sim_fields::weapon(db, w)) } else { value };
                out.push(DigestEntry::new(digest::key("weapon:", name), value));
                if era == ContentEra::Current && db.profile == Profile::Sta1Classic && let Some(area) = w.a1_area_cannon {
                    use crate::def::A1AreaRelation;
                    let relation = match area.relation {
                        A1AreaRelation::Any => "any",
                        A1AreaRelation::NonEnemies => "non-enemies",
                        A1AreaRelation::NonAllies => "non-allies",
                    };
                    let prefix = if w.base.special == Some(true) { A1_SPECIAL_AREA_CANNON } else { A1_AREA_CANNON };
                    out.push(DigestEntry::new(digest::key(prefix, name),
                        Canon::new().int("max_targets", area.max_targets).raw("relation", relation).finish()));
                }
            }
        }
    }
    if let Some(t) = &db.tech {
        for c in t.capacity_lists() {
            let value = Canon::new()
                .int("max", c.max)
                .flag("countConstructions", c.count_constructions)
                .list("members", c.members.iter().map(|(odf, n)| format!("{}:{n}", quoted(odf))))
                .finish();
            // Keyed by lower-cased name in the tree, so unique.
            out.push(DigestEntry::new(digest::key("techcap:", &c.name.to_ascii_lowercase()), value));
        }
    }
    out
}

fn command_policy_entry(key: &str) -> bool {
    key.starts_with("resource-recycler:") || key.starts_with("attack-modes-off:")
        || key.starts_with("ferengi-role:")
        || key == "RTS_CFG.h:cfgTSTATION_TIME_BETWEEN_FERENGI"
}

fn digest_of(db: &ContentDb) -> ContentDigest {
    ContentDigest::from_entries(digest_entries(db, ContentEra::Current))
}


/// A shockwave blast's rule in the digest. The crew keys and the rows per target class enter only
/// when one is set, so data without them keeps its text.
fn blast_canon(rule: &mut Canon, blast: &crate::SelfDestructBlast) {
    rule.fixed("damage", blast.damage).fixed("radius_factor", blast.radius_factor).fixed("rate", blast.rate);
    if blast.variance > Fixed::ZERO {
        rule.fixed("variance", blast.variance);
    }
    crew_and_rows(rule, blast.crew_loss, blast.rows.as_deref());
}

fn crew_and_rows(rule: &mut Canon, law: crate::OrdnanceCrewLoss, rows: Option<&crate::def::BlastRows>) {
    if law != crate::OrdnanceCrewLoss::default() {
        rule.fixed("crew_threshold", law.threshold).fixed("shield_crew", law.shield).fixed("hull_crew", law.hull);
    }
    if let Some(rows) = rows {
        for (key, table) in [
            ("damage_rows", &rows.damage),
            ("variance_rows", &rows.variance),
            ("crew_threshold_rows", &rows.threshold),
            ("shield_crew_rows", &rows.shield_crew),
            ("hull_crew_rows", &rows.hull_crew),
        ] {
            if table.iter().next().is_some() {
                rule.list(key, table.iter().map(|(name, v)| format!("{}:{}", quoted(name), fixed_text(v))));
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::def::WeaponKind;

    /// The shield ellipsoid is digested in every Armada II family profile now that stations
    /// collide by it, and in the earlier eras only where shots and mines read it (Armada I and
    /// stock Armada II); Native never reads it.
    #[test]
    fn the_shield_ellipsoid_is_digested_where_collision_or_hits_read_it() {
        let mut unit = UnitDef::new("fx_station", "starbase");
        unit.radius = sta_core::Fixed::from_int(100);
        let shielded = |u: &UnitDef| UnitDef {
            shield_geometry: Some(crate::def::ShieldGeometry { centre: sta_core::Vec3::ZERO, axes: sta_core::Vec3::from_f32([120.0, 40.0, 90.0]) }),
            ..u.clone()
        };
        for (profile, now, before) in [
            (Profile::Sta1Classic, true, true),
            (Profile::Sta2Classic, true, true),
            (Profile::Fo3, true, false),
            (Profile::FleetOps4, true, false),
            (Profile::Fo4, true, false),
            (Profile::Native, false, false),
        ] {
            let db = ContentDb::builder().profile(profile).build().unwrap();
            let moves = |era| geometry_text(&db, &unit, era) != geometry_text(&db, &shielded(&unit), era);
            assert_eq!((moves(ContentEra::Current), moves(ContentEra::PreA1ContainmentBreach)), (now, before), "{profile:?}");
        }
    }

    /// A computer player's tech skip, for builds and replacements, follows the plan the seat holds
    /// during the match, which its computer player reports to the sim, so a race's Instant Action
    /// plan does not move the digest for it.
    #[test]
    fn the_race_plans_tech_switch_is_not_digested() {
        let tree = || crate::TechTree::parse("tree.xml", "<techtree></techtree>").0;
        let plan = |check: i32| crate::Aip::parse("plan.aip", &format!("int checkTechnologyAvailable = {check};\n")).0;
        for profile in [Profile::Fo4, Profile::FleetOps4] {
            let db = ContentDb::builder().profile(profile).build().unwrap().with_tech_tree(tree());
            let checked = db.clone().with_instant_action_aip("fx", plan(1)).digest().hash64();
            let skipped = db.clone().with_instant_action_aip("fx", plan(0)).digest().hash64();
            assert_eq!(checked, skipped, "{profile:?}");
        }
    }

    #[test]
    fn replacement_digest_tracks_only_the_admission_keys_the_profile_uses() {
        fn load(profile: Profile, keys: &str) -> ContentDb {
            let text = format!("classLabel = replaceweapon\nreplacement0Class0 = fixture\n{keys}");
            let (db, _) = crate::odf::load_with(
                profile,
                &crate::Overrides::default(),
                &["exchange".into()],
                &mut |name, version| (name == "exchange.odf" && version == 0).then(|| text.clone()),
            )
            .unwrap();
            db
        }

        for (profile, tech, cap) in [
            (Profile::Sta1Classic, false, false),
            (Profile::Sta2Classic, false, false),
            (Profile::Fo3, false, true),
            (Profile::FleetOps4, true, false),
            (Profile::Fo4, true, false),
            (Profile::Native, true, true),
        ] {
            let base = load(profile, "");
            let ignore_tech = load(profile, "ignoreTechTree = 1\n");
            let ignore_cap = load(profile, "replacementIgnoreFleetCap = 1\n");
            let both = load(profile, "ignoreTechTree = 1\nreplacementIgnoreFleetCap = 1\n");
            assert_eq!(base.hash() != ignore_tech.hash(), tech, "{profile:?} tech");
            assert_eq!(base.hash() != ignore_cap.hash(), cap, "{profile:?} cap");
            assert_eq!(both.hash() != ignore_cap.hash(), tech, "{profile:?} both + tech");
            assert_eq!(both.hash() != ignore_tech.hash(), cap, "{profile:?} both + cap");

            if profile.has_fo_hook() {
                // Older files include the raw flags, even the unused one.
                let legacy = |db: &ContentDb| {
                    weapon_text(db, db.weapons().next().unwrap(), ContentEra::PreAlpha)
                };
                assert_ne!(legacy(&base), legacy(&ignore_tech));
                assert_ne!(legacy(&base), legacy(&ignore_cap));
            }
        }
    }

    #[test]
    fn legacy_mining_and_refund_rules_restore_independently() {
        let mut beam = WeaponDef::new("collector", "minebm", WeaponKind::Beam);
        beam.look.sprite_duration = Some(0.0);
        let race = crate::SeatRaceRule {
            unused: [false, false, true, false],
            ..Default::default()
        };
        let db = ContentDb::builder()
            .profile(Profile::Fo4)
            .weapon(beam.clone())
            .build()
            .unwrap()
            .with_rules(crate::Rules::default().with_seat_races(vec![("synthetic".into(), race)]));
        assert!(db.direct_mining_credit(&beam));
        assert!(db.scaled_recycle_cost());
        for (credit, scaled) in [(false, true), (true, false), (false, false)] {
            let entries = db
                .digest()
                .entries()
                .iter()
                .filter(|e| credit || !e.key.starts_with(DIRECT_MINING))
                .filter(|e| scaled || e.key != RECYCLE_COST)
                .cloned()
                .collect();
            let hash = ContentDigest::from_entries(entries).hash64();
            let restored = db.with_legacy_feature_rules(hash).unwrap();
            assert_eq!(restored.hash(), hash);
            assert_eq!(restored.direct_mining_credit(&beam), credit);
            assert_eq!(restored.scaled_recycle_cost(), scaled);
        }
    }

    /// Written out from the text the previous code (a read of `raw` in `unit_text`) produced.
    const EXPECTED_YARD_TEXT: &str = "class=\"shipyard\";race=\"\";starbase=0;planet_role=-;planet_crew_gain=0;planet_crew_modifier=-;planet_colonizable=0;planet_civilian_population_modifier=0;movement=[0,1,0,1,0,0,0,50,150,20,0,70];hull=100;shields=0;shield_rate=0;initial_hull=100;initial_shields=0;crew=0;crew_capacity=0;sensor=0;hardpoints=[];cost=[];build_ticks=0;officers=0;queue_limit=5;builds=[];launch=-;special_energy=0;special_energy_rate=0;miner=0;max_dilithium=0;mining_rate=0;transfer_rate=0;resource=-;nebula_pathing=-;avoid_me=0;hidden=0;invalid_as_target=0;life=-;crew_gain=0;features=[];confinement=-;push_build_items=[\"alpha\",\"beta\",\"alpha\"]";

    #[test]
    fn keys_follow_sorted_names_whatever_the_insertion_order() {
        let a = ContentDb::builder()
            .unit(UnitDef::new("Zeta", "craft"))
            .unit(UnitDef::new("alpha", "craft"))
            .weapon(WeaponDef::new("mid", "phaser", WeaponKind::Beam))
            .build()
            .unwrap();
        let b = ContentDb::builder()
            .weapon(WeaponDef::new("mid", "phaser", WeaponKind::Beam))
            .unit(UnitDef::new("alpha", "craft"))
            .unit(UnitDef::new("Zeta", "craft"))
            .build()
            .unwrap();
        assert_eq!(a.key("alpha"), Some(ContentKey(0)));
        assert_eq!(a.key("MID"), Some(ContentKey(1)));
        assert_eq!(a.key("zeta"), Some(ContentKey(2)));
        assert_eq!(a.unit(ContentKey(2)).unwrap().key, ContentKey(2));
        assert!(a.unit(ContentKey(1)).is_none());
        assert!(a.weapon(ContentKey(1)).is_some());
        assert_eq!(a.hash(), b.hash());
    }

    /// The push-build items come from the loaded definition's typed field; the
    /// unit text (and so the content digest) is the text the raw-ODF read gave.
    #[test]
    fn push_build_items_digest_text_is_the_authored_text() {
        let odf = sta_odf::resolve("yard", &mut |_| {
            Some("classLabel = \"shipyard\"\nmaxHealth = 100\npushBuildItem0 = Alpha.odf\npushBuildItem2 = NULL\npushBuildItem3 = beta\npushBuildItem4 = alpha\n".into())
        })
        .unwrap();
        let mut warnings = Vec::new();
        let def = crate::unit::unit_def("yard", &odf, None, &mut warnings);
        let db = ContentDb::builder().unit(def.clone()).build().unwrap();
        assert_eq!(unit_text(&db, &def, ContentEra::Current), EXPECTED_YARD_TEXT);
    }

    #[test]
    fn duplicates_and_dangling_references_fail() {
        let dup = ContentDb::builder().unit(UnitDef::new("a", "craft")).unit(UnitDef::new("A", "craft")).build();
        assert_eq!(dup.unwrap_err(), ContentError::Duplicate("a".into()));
        let mut u = UnitDef::new("yard", "shipyard");
        u.build.list.push(DefRef::new("ghost"));
        let dangling = ContentDb::builder().unit(u).build();
        assert!(matches!(dangling, Err(ContentError::Dangling { .. })));
    }

    #[test]
    fn game_event_names_are_read_in_file_order_and_not_digested() {
        let dir = std::env::temp_dir().join(format!("sta_content_events_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Data")).unwrap();
        std::fs::write(dir.join("Data").join("events.dat"), "Quiet{\n}\nAlpha{\nSound \"a.wav\"\n}\nBeta{\n}\n").unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&dir, None).unwrap();
        let (db, _) = ContentDb::load_as(&vfs, Profile::Fo4, &OdfIndex::default()).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((db.game_event_id("Quiet"), db.game_event_id("Beta")), (Some(0), Some(2)));
        assert_eq!(db.game_event_id("beta"), None, "names are matched exactly");
        let bare = crate::fake::db();
        assert_eq!(bare.clone().with_game_events(vec!["Alpha".into()]).digest(), bare.digest());
    }

    /// Roots (Fo4) turns a restricted weapon's arc to the rear when its `fireEventID` names an
    /// event other than the table's first; the first entry, an unknown name, an unrestricted
    /// weapon and every other profile keep the bow. The flag moves the weapon's digest.
    /// Invented names.
    #[test]
    fn roots_rear_arc_follows_the_fire_event_id() {
        let files = [
            ("aft", "classLabel = cannon\nrestrictFireArc = 1\nfireEventID = \"Second\"\n"),
            ("first", "classLabel = cannon\nrestrictFireArc = 1\nfireEventID = \"First\"\n"),
            ("unknown", "classLabel = cannon\nrestrictFireArc = 1\nfireEventID = \"Nowhere\"\n"),
            ("open", "classLabel = cannon\nfireEventID = \"Second\"\n"),
        ];
        let stems: Vec<String> = files.iter().map(|(stem, _)| (*stem).into()).collect();
        let events = || vec!["First".to_owned(), "Second".to_owned()];
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            let (db, _) = crate::odf::load_with(profile, &crate::Overrides::default(), &stems, &mut |name, version| {
                files.iter().find(|(stem, _)| version == 0 && name == format!("{stem}.odf")).map(|(_, body)| (*body).to_owned())
            }).unwrap();
            let before = db.digest().clone();
            let db = db.with_game_events(events());
            let rear = |stem: &str| db.weapon(db.key(stem).unwrap()).unwrap().rear_arc;
            assert_eq!([rear("aft"), rear("first"), rear("unknown"), rear("open")], [profile == Profile::Fo4, false, false, false], "{profile:?}");
            assert_eq!(*db.digest() != before, profile == Profile::Fo4, "{profile:?}");
            // Setting the table again leaves the flag as it is.
            assert_eq!(db.clone().with_game_events(events()).digest(), db.digest(), "{profile:?}");
        }
    }

    /// #1763: a unit whose `race` matches a race only with letter case ignored warns once, naming
    /// its ODF; a unit with the exact race does not.
    #[test]
    fn a_race_value_differing_only_in_case_warns_once_at_load() {
        let dir = std::env::temp_dir().join(format!("sta_content_race_case_{}", std::process::id()));
        let odf = dir.join("Data").join("odf");
        std::fs::create_dir_all(&odf).unwrap();
        for (name, text) in [
            ("races.odf", "numberofraces = 1\nrace0 = \"stars.odf\"\n"),
            ("stars.odf", "name = \"starfarers\"\n"),
            ("loud.odf", "classLabel = \"wingman\"\nrace = \"StarFarers\"\n"),
            ("quiet.odf", "classLabel = \"wingman\"\nrace = \"starfarers\"\n"),
        ] {
            std::fs::write(odf.join(name), text).unwrap();
        }
        let vfs = sta_vfs::Vfs::mount_install(&dir, None).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        let (db, warnings) = ContentDb::load_as(&vfs, Profile::Sta2Classic, &index).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(db.key("loud").is_some() && db.key("quiet").is_some());
        let case: Vec<_> = warnings.iter().filter(|w| w.message.contains("letter case")).collect();
        assert_eq!(case.len(), 1, "{warnings:?}");
        assert_eq!(case[0].file, "loud.odf");
    }

    /// Dominion War resolves `requiredAlliedRace` with the engine's race lookup: exact case, the
    /// race numbered first means no requirement, an unknown name warns and is dropped (STA64's
    /// interim; the original stops loading).
    #[test]
    fn required_allied_race_resolves_with_letter_case_and_the_first_race_means_none() {
        let dir = std::env::temp_dir().join(format!("sta_content_allied_race_{}", std::process::id()));
        let odf = dir.join("Data").join("odf");
        std::fs::create_dir_all(&odf).unwrap();
        for (name, text) in [
            ("races.odf", "numberofraces = 2\nrace0 = \"first.odf\"\nrace1 = \"second.odf\"\n"),
            ("first.odf", "name = \"Wanderers\"\n"),
            ("second.odf", "name = \"Starfarers\"\n"),
            ("exact.odf", "classLabel = \"wingman\"\nrequiredAlliedRace = \"Starfarers\"\n"),
            ("folded.odf", "classLabel = \"wingman\"\nrequiredAlliedRace = \"starfarers\"\n"),
            ("first_race.odf", "classLabel = \"wingman\"\nrequiredAlliedRace = \"Wanderers\"\n"),
        ] {
            std::fs::write(odf.join(name), text).unwrap();
        }
        let vfs = sta_vfs::Vfs::mount_install(&dir, None).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        let (db, warnings) = ContentDb::load_as(&vfs, Profile::Fo3, &index).unwrap();
        let (native, _) = ContentDb::load_as(&vfs, Profile::Native, &index).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let required = |db: &ContentDb, name: &str| db.unit(db.key(name).unwrap()).unwrap().required_allied_race.clone();
        assert_eq!(required(&db, "exact").as_deref(), Some("starfarers"));
        assert_eq!(required(&db, "folded"), None, "no race is named with that case");
        assert_eq!(required(&db, "first_race"), None, "the first race is no requirement");
        let unknown: Vec<_> = warnings.iter().filter(|w| w.message.contains("requiredAlliedRace")).collect();
        assert_eq!(unknown.len(), 1, "{warnings:?}");
        assert_eq!(unknown[0].file, "folded.odf");
        assert_eq!(required(&native, "folded").as_deref(), Some("starfarers"), "Native keeps its folded compare");
    }

    /// Race numbers follow the `race#` slots: a nameless race0 still takes number zero, so the
    /// race in slot one is a requirement, not the "first race" that means none.
    #[test]
    fn a_nameless_race_zero_keeps_its_number_for_required_allied_race() {
        let dir = std::env::temp_dir().join(format!("sta_content_allied_race_slots_{}", std::process::id()));
        let odf = dir.join("Data").join("odf");
        std::fs::create_dir_all(&odf).unwrap();
        for (name, text) in [
            ("races.odf", "numberofraces = 3\nrace0 = \"blank.odf\"\nrace1 = \"second.odf\"\nrace2 = \"third.odf\"\n"),
            ("blank.odf", "maxOfficers = 1\n"),
            ("second.odf", "name = \"Starfarers\"\n"),
            ("third.odf", "name = \"Wanderers\"\n"),
            ("needs_second.odf", "classLabel = \"wingman\"\nrequiredAlliedRace = \"Starfarers\"\n"),
        ] {
            std::fs::write(odf.join(name), text).unwrap();
        }
        let vfs = sta_vfs::Vfs::mount_install(&dir, None).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load_as(&vfs, Profile::Fo3, &index).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let unit = db.unit(db.key("needs_second").unwrap()).unwrap();
        assert_eq!(unit.required_allied_race.as_deref(), Some("starfarers"));
    }

    /// `cleansingWeaponIndex` is read on colony ships in the whole Armada II family, so it moves
    /// the digest in each of those profiles, not stock Armada II alone.
    #[test]
    fn a_colony_ships_cleansing_weapon_is_digested_in_the_whole_armada_two_family() {
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let db = |weapon: Option<&str>| {
                let mut ship = UnitDef::new("settler", "colony");
                ship.cleansing_weapon = weapon.map(str::to_owned);
                ContentDb::builder().profile(profile).unit(ship).build().unwrap()
            };
            assert_ne!(db(None).digest(), db(Some("purger")).digest(), "{profile:?}");
        }
    }

    /// Two players whose cannons differ in a later delay, or in how the cycle repeats or starts over, play
    /// different fights: the digest tells them apart in every game whose cannons run through the numbered delays.
    #[test]
    fn a_cannons_whole_delay_cycle_is_digested_where_it_runs() {
        use crate::def::{CannonCycleDef, WeaponDef};
        let first = CannonCycleDef { delays: vec![3, 6, 9], repeat_at: 0, ready_idle_reset: 0 };
        let others = [
            CannonCycleDef { delays: vec![3, 6, 90], ..first.clone() },
            CannonCycleDef { delays: vec![3, 6], ..first.clone() },
            CannonCycleDef { repeat_at: 1, ..first.clone() },
            CannonCycleDef { ready_idle_reset: 30, ..first.clone() },
        ];
        let told_apart: Vec<Profile> = Profile::ALL.into_iter().filter(|&profile| {
            let db = |cycle: &CannonCycleDef| {
                let mut gun = WeaponDef::new("gun", "cannonimp", WeaponKind::Projectile);
                gun.cannon_cycle = Some(cycle.clone());
                ContentDb::builder().profile(profile).weapon(gun).build().unwrap()
            };
            let differ = others.each_ref().map(|other| db(&first).digest() != db(other).digest());
            assert!(differ.iter().all(|&d| d == differ[0]), "{profile:?}: {differ:?}");
            differ[0]
        }).collect();
        let run: Vec<Profile> = Profile::ALL.into_iter().filter(|p| !matches!(p, Profile::Sta1Classic | Profile::Sta2Classic)).collect();
        assert_eq!(told_apart, run);
    }

    /// An ordnance defence finds its `validTargets` and `hitChance` rows by the name of the incoming ordnance, so two
    /// players whose torpedoes differ in that name alone play different fights.
    #[test]
    fn the_name_of_an_ordnance_is_digested_where_an_ordnance_defence_looks_it_up() {
        let told_apart: Vec<Profile> = Profile::ALL.into_iter().filter(|&profile| {
            let db = |name: &str| {
                let mut torpedo = crate::def::WeaponDef::new("torpedo", "photon", WeaponKind::Projectile);
                torpedo.ordnance_name = Some(name.into());
                ContentDb::builder().profile(profile).weapon(torpedo).build().unwrap()
            };
            db("slow_round").digest() != db("fast_round").digest()
        }).collect();
        let looked_up: Vec<Profile> =
            Profile::ALL.into_iter().filter(|p| matches!(p, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4)).collect();
        assert_eq!(told_apart, looked_up);
    }

    #[test]
    fn load_of_an_empty_install_is_empty() {
        let (db, warnings) = ContentDb::load_as(&sta_vfs::Vfs::default(), Profile::Fo4, &OdfIndex::default()).unwrap();
        assert!(db.is_empty() && warnings.is_empty());
        assert_eq!(db.profile(), Profile::Fo4);
    }

    #[test]
    fn stock_artillery_matches_the_earlier_digest_without_its_ground_payload() {
        let launch = WeaponDef::new("gun", "artillery", crate::WeaponKind::Projectile);
        let builder = ContentDb::builder().profile(Profile::Sta1Classic);
        let old = builder.clone().weapon(launch.clone()).build().unwrap();
        let mut new = launch;
        new.ground_ordnance = Some(crate::def::GroundOrdnance {
            explosion: "wave".into(),
            radius: Fixed::from_int(75),
            blast: None,
            life: 30,
        });
        let new = builder.weapon(new).build().unwrap();
        assert_ne!(old.hash(), new.hash());
        assert!(new.matches_pre_stock_artillery_hash(old.hash()));
    }

    /// `fake::db()` with `patch` applied to every definition.
    fn patched(unit: impl Fn(&mut UnitDef), weapon: impl Fn(&mut WeaponDef)) -> ContentDb {
        let fake = crate::fake::db();
        let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for u in fake.units() {
            let mut u = u.clone();
            unit(&mut u);
            b = b.unit(u);
        }
        for w in fake.weapons() {
            let mut w = w.clone();
            weapon(&mut w);
            b = b.weapon(w);
        }
        b.build().unwrap()
    }

    /// The first differing key between the fake and a patched copy.
    fn first_key(unit: impl Fn(&mut UnitDef), weapon: impl Fn(&mut WeaponDef)) -> Option<String> {
        crate::fake::db().digest().first_difference(patched(unit, weapon).digest()).map(|d| d.key)
    }

    #[test]
    fn display_strings_and_render_data_are_not_in_the_digest() {
        let fake = crate::fake::db();
        let art = patched(
            |u| {
                u.model = "hd_model".into();
                // Only the field: a real scale change moves the radius, which
                // `geometry:` compares (sta_net's rules_handshake tests that
                // render-only models leave the geometry alone).
                u.scale = Fixed::from_int(3);
                u.sounds.voice.set(crate::VoiceTopic::Select, Some("new_voice".into()));
                u.fx.explosion = Some("big_boom".into());
                for h in &mut u.hardpoints {
                    h.node = "renamed_node".into();
                }
                if let Some(l) = &mut u.launch {
                    l.node = Some("other".into());
                }
            },
            |w| {
                w.fire_sound = Some("pew".into());
                w.fx = Some("beam_hd".into());
            },
        );
        assert_eq!(art.digest(), fake.digest());
        // Slot names are display text; pack names are informational.
        let table = crate::StringTable::parse("\"GUI_RD_LATINUM_VTOOLTIP\", \"Gold-pressed: currency\",\n");
        let names = ResourceModel::from_strings(fake.profile(), &table);
        assert_eq!(names.name(crate::resources::LATINUM), "Gold-pressed");
        let renamed = crate::fake::db().with_resources(names).with_packs(vec!["Some Pack".into()]);
        assert_eq!(renamed.digest(), fake.digest());
    }

    #[test]
    fn every_sim_visible_value_names_its_definition() {
        let cruiser = |f: fn(&mut UnitDef)| move |u: &mut UnitDef| if u.odf == "fx_cruiser" { f(u) };
        let none = |_: &mut WeaponDef| {};
        assert_eq!(first_key(cruiser(|u| u.hull = u.hull + Fixed::ONE), none).as_deref(), Some("unit:fx_cruiser"));
        assert_eq!(first_key(cruiser(|u| u.race = "other".into()), none).as_deref(), Some("unit:fx_cruiser"));
        assert_eq!(first_key(cruiser(|u| u.avoid_me = true), none).as_deref(), Some("unit:fx_cruiser"));
        assert_eq!(first_key(cruiser(|u| u.special_energy_max = Fixed::ONE), none).as_deref(), Some("unit:fx_cruiser"));
        assert_eq!(first_key(cruiser(|u| u.radius = u.radius + Fixed::ONE), none).as_deref(), Some("geometry:fx_cruiser"));
        let beam = |w: &mut WeaponDef| if w.odf == "fx_beam" { w.energy_cost = Fixed::ONE };
        assert_eq!(first_key(|_| {}, beam).as_deref(), Some("weapon:fx_beam"));
        // An absent key and its default are the same rule.
        assert_eq!(first_key(cruiser(|u| u.initial_hull = Some(u.hull)), none), None);
        assert_eq!(first_key(cruiser(|u| u.maximum_crew = Some(u.crew)), none), None);
        // The field is named for a finer message.
        let d = crate::fake::db().digest().first_difference(patched(cruiser(|u| u.sensor = Fixed::from_int(7)), none).digest()).unwrap();
        assert_eq!(d.field().map(|f| (f.0, f.2)), Some(("sensor".to_owned(), Some("7".to_owned()))));
    }

    #[test]
    fn the_tech_tree_is_in_each_definition_and_its_tooltips_are_not() {
        let tree = |text: &str| TechTree::parse("t.xml", text).0;
        let xml = |tip: &str| format!(
            "<techtree><object ODF=\"fx_cruiser.odf\"><requirement><cap maxCapValue=\"2\" tooltip=\"{tip}\"/></requirement></object>\
             <object ODF=\"not_a_def.odf\" buildPossible=\"false\"/></techtree>"
        );
        let a = crate::fake::db().with_tech_tree(tree(&xml("Only two")));
        let b = crate::fake::db().with_tech_tree(tree(&xml("Nur zwei")));
        assert_eq!(a.digest(), b.digest());
        assert!(a.digest().get("unit:fx_cruiser").unwrap().contains("tech={withheld=0"), "{:?}", a.digest().get("unit:fx_cruiser"));
        assert_ne!(a.hash(), crate::fake::db().hash());
        // An entry for an ODF that is no definition gates nothing.
        let c = crate::fake::db().with_tech_tree(tree(
            "<techtree><object ODF=\"fx_cruiser.odf\"><requirement><cap maxCapValue=\"2\" tooltip=\"x\"/></requirement></object></techtree>",
        ));
        assert_eq!(a.digest(), c.digest());
        assert_eq!(a.digest().first_difference(crate::fake::db().digest()).unwrap().key, "content:tech-tree");
    }

    #[test]
    fn every_key_is_unique_bounded_and_the_digest_is_stable() {
        let db = crate::fake::db();
        let d = db.digest();
        assert!(d.entries().windows(2).all(|w| w[0].key.as_bytes() < w[1].key.as_bytes()));
        assert!(d.entries().iter().all(|e| e.key.len() <= digest::MAX_KEY_BYTES));
        for k in ["content:profile", "content:features", "content:tech-tree", "resources:slots", "resources:aliases", "RTS_CFG.h:MP_OFFICER_LIMIT", "geometry:fx_cruiser", "unit:fx_cruiser", "weapon:fx_beam"] {
            assert!(d.get(k).is_some(), "{k}");
        }
        assert_eq!(d.get("content:profile"), Some(db.lineage()));
        // The value itself is pinned in fake.rs (and checked on four OSes).
        assert_eq!(db.hash(), d.hash64());
    }
}
