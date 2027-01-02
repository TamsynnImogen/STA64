//! `ContentDb::load`: unit and weapon definitions from ODFs (CON-03).
//!
//! Every stem of the [`OdfIndex`] is resolved (layered, through
//! `sta_odf::resolve_layered`) and sorted into one of:
//!
//! - a **weapon** if it sets `wpnName` (cannons, launchers, specials such as
//!   cloaking devices) or its class is one of [`WEAPON_CLASSES`]. Its ordnance
//!   ODF (`ordName`: `phaser`, `photontorpedo`, ...) gives damage and shot
//!   speed ([`crate::weapon`]);
//! - a **unit** if its class is in [`UNIT_CLASSES`] or it sets `unitName`
//!   ([`crate::unit`]);
//! - anything else (ordnance, physics, effects, races, tech trees) is not a
//!   definition and is skipped without a warning.
//!
//! Nothing here panics on data: an ODF that cannot make a definition, a key
//! that does not parse, a reference to an ODF that is not defined, all end up
//! in the returned warnings. Scenery that only the map view reads (stars,
//! nebulae, ...) stays with [`crate::legacy`] until the map loader (CON-07).
//!
//! Only what Milestone 3 needs is typed. The other keys of each class are in
//! `docs/data/odf/`, one file per key (its `[support]` status says which are read), and stay
//! reachable through [`crate::UnitDef::raw`] and [`crate::WeaponDef::raw`].

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use sta_core::Fixed;
use sta_odf::Odf;

use crate::def::DefRef;
use crate::features::Profile;
use crate::profile::{resolve_features, Overrides};
use crate::index::OdfIndex;
use crate::{ContentDb, Result, Warning};

/// Class labels (lower case) of things that stand in the world and get a
/// [`crate::UnitDef`]: ships, stations, yards, resources.
pub const UNIT_CLASSES: &[&str] = &[
    "craft",
    "shipyard",
    "starbase",
    "constructionrig",
    "freighter",
    "sensor",
    "evolver",
    "repairship",
    "buildyard",
    "wingman",
    "mining",
    "p_mining",
    "cargo_ship",
    "fighter",
    "scavenger",
    // Effect objects (`effect_rm`, ...): hidden, short-lived (SIM-28).
    "u_ball_obj",
    "colony",
    "trading_station",
    "minearray",
    "research",
    "pod",
    "upgrade",
    "planet",
    "planet_obj",
    "latinum",
    "scrap",
    "asteroid",
    "asteroidfield",
];

/// The subset of [`UNIT_CLASSES`] that are craft proper (mobile or yard):
/// each must yield a definition or a warning. Install tests hold to that.
pub const CRAFT_CLASSES: &[&str] = &[
    "craft",
    "shipyard",
    "starbase",
    "constructionrig",
    "freighter",
    "sensor",
    "evolver",
    "repairship",
    "buildyard",
    "wingman",
    "mining",
    "p_mining",
    "cargo_ship",
    "fighter",
    "scavenger",
];

/// The game-object class labels Armada I registers at start-up (lower case; the engine compares them ignoring case).
/// An ODF whose label is not one of these yields no class and creates no object: there is no default class, and
/// `unitName` plays no part (read from the executable, static).
pub const A1_OBJECT_CLASSES: &[&str] = &[
    "areaeffect_obj",
    "asteroidfield",
    "background_obj",
    "blackhole_obj",
    "constplaceholder",
    "constructionrig",
    "freighter",
    "hover",
    "i76building",
    "ionstorm_obj",
    "mining",
    "nebula_obj",
    "planet_obj",
    "pod",
    "producer",
    "research",
    "scavenger",
    "scrap",
    "sensor",
    "shipyard",
    "starbase",
    "u_ball_obj",
    "upgrade",
    "wingman",
    "wormhole_obj",
];

/// Class labels of weapons that do not set `wpnName`.
pub const WEAPON_CLASSES: &[&str] = &[
    "cannon",
    "cannonimp",
    "launcher",
    "areacannon",
    "areamissile",
    "toggleweapon",
    "utilityweapon",
    "resupplyweapon",
    "replaceweapon",
    "cloakingdevice",
    "cloakingdeviceimp",
    "ordnancedefenseweapon",
    "selfdestruct",
    "wormholegen",
    "separatingweapon",
    "fusingweapon",
    "hologen_weapon",
    "pointdefenselaser",
];

/// The death explosion a craft gets when no definition in its chain sets `fireball`: the engines' root craft
/// prototype names it (Armada I and the Armada II family; read from the executable, static).
const DEFAULT_FIREBALL: &str = "xfirebal";

/// Whether a unit without `fireball` takes [`DEFAULT_FIREBALL`]: the engines read the key in the craft class, so every
/// craft-derived class does, in every game profile; Native content names its own. The craft-derived classes are the
/// ones that carry the key in the games' data (read from data); planets carry it only in the Armada II family.
fn takes_default_fireball(class: &str, profile: Profile) -> bool {
    profile.is_original_game()
        && (CRAFT_CLASSES.contains(&class)
            || matches!(class, "pod" | "research")
            || profile.is_armada2() && matches!(class, "colony" | "trading_station" | "minearray" | "planet"))
}

/// The name of an ODF as the lookups key it: lower case, no folder, no `.odf`.
pub(crate) fn stem(name: &str) -> String {
    let n = name.trim().trim_matches('"').rsplit(['/', '\\']).next().unwrap_or("").trim().to_ascii_lowercase();
    n.strip_suffix(".odf").map(str::to_owned).unwrap_or(n)
}

/// What an ODF makes, from its resolved keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Unit,
    Weapon,
    Other,
}

pub fn kind_of(odf: &Odf) -> Kind {
    let class = odf.class_label().unwrap_or("").trim().to_ascii_lowercase();
    if odf.raw("wpnName").is_some() || WEAPON_CLASSES.contains(&class.as_str()) {
        Kind::Weapon
    } else if UNIT_CLASSES.contains(&class.as_str()) || odf.raw("unitName").is_some() && !class.is_empty() {
        Kind::Unit
    } else {
        Kind::Other
    }
}

fn officer_integer(file: &str, odf: &Odf, key: &str, default: i32, max: i32, warnings: &mut Vec<Warning>) -> i32 {
    let Some(raw) = odf.str(key) else { return default };
    match raw.trim().parse::<i32>() {
        Ok(n) => n.clamp(0, max),
        _ => {
            warnings.push(Warning::new(file, format!("{key} must be a signed 32-bit integer; using {default}")));
            default
        }
    }
}

/// Reads typed numbers out of one ODF, listing the keys that do not parse.
pub(crate) struct Reader<'a> {
    pub odf: &'a Odf,
    pub file: &'a str,
    pub warnings: &'a mut Vec<Warning>,
}

/// Larger values are data errors (`1e30`); clamped so `Fixed` cannot overflow.
const LIMIT: f64 = 1.0e9;

impl Reader<'_> {
    /// The key's number, `None` if absent or not a finite number (the latter
    /// with a warning). Under the classic value rules a present value without a leading number
    /// (a word, a quoted number) is zero, with a warning, and text after the number is ignored.
    pub fn num(&mut self, key: &str) -> Option<f64> {
        let raw = self.odf.raw(key)?;
        if self.odf.value_rules() == sta_odf::ValueRules::Classic {
            if sta_odf::leading_number(raw).is_none() {
                self.warnings.push(Warning::new(self.file, format!("{key} = {raw} is not a number; the engines read it as 0")));
            }
            return self.odf.number(key).filter(|v| v.is_finite()).map(|v| v.clamp(-LIMIT, LIMIT));
        }
        match self.odf.f32(key) {
            Some(v) if v.is_finite() => Some((v as f64).clamp(-LIMIT, LIMIT)),
            _ => {
                if !raw.trim().trim_matches('"').is_empty() {
                    self.warnings.push(Warning::new(self.file, format!("{key} = {raw} is not a number")));
                }
                None
            }
        }
    }

    /// A non-negative quantity, zero when absent or negative.
    pub fn fixed(&mut self, key: &str) -> Fixed {
        Fixed::from_f64(self.num(key).unwrap_or(0.0).max(0.0))
    }

    /// Seconds as ticks.
    pub fn ticks(&mut self, key: &str) -> u64 {
        sta_core::seconds_to_ticks(self.num(key).unwrap_or(0.0).max(0.0))
    }

    /// A Boolean key. Under the classic value rules: Armada II and the Fleet Operations engines
    /// take the whole value `true` or `false` (any case), else its whole-number prefix, non-zero
    /// for true (a word reads false); Armada I reads only the whole-number prefix and keeps its
    /// default without one (read from the executables, static).
    pub fn flag(&mut self, key: &str) -> Option<bool> {
        let raw = self.odf.raw(key)?;
        if self.odf.value_rules() == sta_odf::ValueRules::Classic {
            let value = raw.trim();
            let a1 = self.odf.lookup_policy() == sta_odf::LookupPolicy::PrefixFirst;
            if !a1 && value.eq_ignore_ascii_case("true") {
                return Some(true);
            }
            if !a1 && value.eq_ignore_ascii_case("false") {
                return Some(false);
            }
            let digits = value.trim_start_matches(['+', '-']).starts_with(|c: char| c.is_ascii_digit());
            if !digits {
                self.warnings.push(Warning::new(self.file, format!("{key} = {raw} is not a flag; the engines read it as {}", if a1 { "absent" } else { "false" })));
                return (!a1).then_some(false);
            }
            return Some(atoi(value) != 0);
        }
        let b = self.odf.bool(key);
        if b.is_none() {
            self.warnings.push(Warning::new(self.file, format!("{key} = {raw} is not a flag")));
        }
        b
    }

    /// Text without quotes; `None` if absent or empty. Under the classic value rules only the
    /// text between the first two quotes counts, and a value without them is absent (with a
    /// warning), as the engines keep their default then.
    pub fn text(&mut self, key: &str) -> Option<String> {
        let text = self.odf.quoted(key);
        if text.is_none() && let Some(raw) = self.odf.raw(key) && !raw.trim().is_empty() {
            self.warnings.push(Warning::new(self.file, format!("{key} = {raw} is not quoted; the engines ignore it")));
        }
        text.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
    }
}

/// The engines' whole-number read (C `atoi`): leading blanks, an optional sign, then decimal
/// digits up to the first other character; no digits is zero. Quotes are not removed, so a
/// quoted number is zero too (read from the executable, static). Saturates instead of wrapping.
pub(crate) fn atoi(raw: &str) -> i64 {
    let s = raw.trim_start();
    let (negative, rest) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let magnitude = rest.bytes().take_while(u8::is_ascii_digit)
        .fold(0i64, |n, d| n.saturating_mul(10).saturating_add(i64::from(d - b'0')));
    if negative { -magnitude } else { magnitude }
}

/// Canonical numbered queries that can match an authored key under A1
/// prefix lookup. A key such as race10Extra can answer race1 and race10;
/// collecting only authored whole keys would silently lose both lookups.
pub(crate) fn prefix_numbered_indices(odf: &Odf, prefix: &str) -> BTreeSet<u64> {
    let prefix = prefix.to_ascii_lowercase();
    let mut indices = BTreeSet::new();
    for key in odf.keys() {
        let key = key.to_ascii_lowercase();
        let Some(rest) = key.strip_prefix(&prefix) else { continue };
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        for end in 1..=digits {
            if let Ok(index) = rest[..end].parse::<u64>()
                && rest[..end] == index.to_string()
            {
                indices.insert(index);
            }
        }
    }
    indices
}

/// Values of the numbered keys `{prefix}{n}` (case-insensitive), in number
/// order. Raw text; quotes retained.
pub(crate) fn numbered<'a>(odf: &'a Odf, prefix: &str) -> Vec<(u32, &'a str)> {
    let prefix = prefix.to_ascii_lowercase();
    if odf.lookup_policy() == sta_odf::LookupPolicy::PrefixFirst {
        return prefix_numbered_indices(odf, &prefix).into_iter().filter_map(|index| {
            Some((u32::try_from(index).ok()?, odf.raw(&format!("{prefix}{index}"))?))
        }).collect();
    }
    let mut out: Vec<(u32, &str)> = odf
        .keys()
        .filter_map(|k| {
            let l = k.to_ascii_lowercase();
            let n = l.strip_prefix(&prefix)?.parse::<u32>().ok()?;
            Some((n, odf.raw(k)?))
        })
        .collect();
    out.sort_by_key(|(n, _)| *n);
    out
}

/// A unit's armed `weapon#` slots, in number order. Every game arms slots
/// from one upward and stops at the first absent number, so `weapon0` and
/// every slot after a gap are never armed (executable and hooks, static).
/// Native keeps every numbered key.
pub(crate) fn weapon_slots(odf: &Odf, profile: Profile) -> Vec<(u32, &str)> {
    let all = numbered(odf, "weapon");
    if profile == Profile::Native {
        return all;
    }
    all.into_iter().filter(|(n, _)| *n >= 1).enumerate().take_while(|(i, (n, _))| *n as usize == i + 1).map(|(_, slot)| slot).collect()
}

/// Words of a value like `"hp01" "hp02"`, quotes removed.
pub(crate) fn words(raw: &str) -> Vec<String> {
    raw.split_whitespace().map(|w| w.trim_matches('"').to_owned()).filter(|w| !w.is_empty()).collect()
}

/// Where definitions' ODFs come from: `(name, version)` to text, as
/// `sta_odf::resolve_layered` asks.
pub type Loader<'a> = dyn FnMut(&str, usize) -> Option<String> + 'a;

/// A STA64-owned extension, not a native Armada key. Keep absence and
/// authored zero distinct; ODF resolution already applies inheritance.
fn build_queue_limit(file: &str, odf: &Odf, warnings: &mut Vec<Warning>) -> Option<u32> {
    let raw = odf.str("STA64_queueLimit")?;
    let value = raw.trim();
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
        && let Ok(n) = value.parse::<u32>()
    {
        return Some(n);
    }
    warnings.push(Warning::new(file, format!("STA64_queueLimit = {raw} is not an unsigned 32-bit decimal integer; using the profile default")));
    None
}

/// The FO producer flag uses integer truth, unlike the generic ODF flags.
/// Broader native malformed/overflow parsing is outside this bounded reader.
fn queue_instant_deduct(file: &str, odf: &Odf, warnings: &mut Vec<Warning>) -> Option<bool> {
    let raw = odf.str("queueInstantDeduct")?;
    let value = raw.trim();
    if value.eq_ignore_ascii_case("true") {
        return Some(true);
    }
    if value.eq_ignore_ascii_case("false") {
        return Some(false);
    }
    match value.parse::<i32>() {
        Ok(n) => Some(n != 0),
        Err(_) => {
            warnings.push(Warning::new(file, format!("queueInstantDeduct = {raw} is not a Boolean or signed 32-bit decimal integer")));
            None
        }
    }
}

/// Stock unit flags use a signed decimal prefix: A1 scans an integer,
/// A2/FO try Boolean words before their integer conversion. Out-of-range
/// and no-prefix native edge behavior is outside this bounded reader.
fn unit_flag(file: &str, odf: &Odf, key: &str, profile: Profile, warnings: &mut Vec<Warning>) -> bool {
    let Some(raw) = odf.str(key) else { return false };
    let value = raw.trim();
    let words = profile != Profile::Sta1Classic;
    if words && value.eq_ignore_ascii_case("true") {
        return true;
    }
    if words && value.eq_ignore_ascii_case("false") {
        return false;
    }
    let sign = usize::from(value.starts_with('+') || value.starts_with('-'));
    let digits = value.as_bytes()[sign..].iter().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 && let Ok(n) = value[..sign + digits].parse::<i32>() {
        return n != 0;
    }
    let expected = if words { "a Boolean or representable signed 32-bit decimal prefix" } else { "a representable signed 32-bit decimal prefix" };
    warnings.push(Warning::new(file, format!("{key} = {raw} is not {expected}; using false")));
    false
}

/// One profile hand-over for all content-side ODF consumers (ADR 0004 D4/D5).
pub(crate) fn resolve_for_profile(name: &str, profile: Profile, loader: &mut Loader<'_>) -> std::result::Result<Odf, sta_odf::OdfError> {
    if profile == Profile::Sta1Classic {
        return sta_odf::resolve_layered_with_policy(name, sta_odf::LookupPolicy::PrefixFirst, loader)
            .map(|odf| odf.with_value_rules(value_rules(profile)));
    }
    resolve_exact_for_profile(name, profile, loader)
}

/// The keys that name a craft's shield effect models. Only the Fleet Operations hooks read them (read from the hooks,
/// static); the client loads the models, so an unquoted name is reported here.
const SHIELD_MODEL_KEYS: [&str; 9] = ["ShieldHit", "ShieldHitCritical", "ShieldDown", "ShieldAdd", "ShieldSub", "ShieldSpecial1", "ShieldSpecial2", "ShieldSpecial3", "ShieldSpecial4"];

/// Every classic engine reads strings between quotes and numbers as their leading number
/// ([`sta_odf::ValueRules::Classic`]; read from the executables, static); Native is lenient.
pub fn value_rules(profile: Profile) -> sta_odf::ValueRules {
    if profile == Profile::Native { sta_odf::ValueRules::Lenient } else { sta_odf::ValueRules::Classic }
}

/// Resolve a whole-key consumer's definition with the mounted profile's
/// duplicate precedence. Stock Armada II 1.1 keeps each file's first
/// assignment (measured, #1069).
pub fn resolve_exact_for_profile(name: &str, profile: Profile, loader: &mut Loader<'_>) -> std::result::Result<Odf, sta_odf::OdfError> {
    let policy = match profile {
        Profile::Sta2Classic => sta_odf::LookupPolicy::ExactFirst,
        Profile::FleetOps4 => sta_odf::LookupPolicy::FirstDefinition,
        _ => sta_odf::LookupPolicy::Exact,
    };
    sta_odf::resolve_layered_with_policy(name, policy, loader).map(|odf| odf.with_value_rules(value_rules(profile)))
}

/// Build the database from ODFs found by `stems`. [`load`] is this over an
/// install; tests give an in-memory loader.
pub fn load_with(profile: Profile, mod_overrides: &Overrides, stems: &[String], loader: &mut Loader<'_>) -> Result<(ContentDb, Vec<Warning>)> {
    load_with_mount(profile, mod_overrides, stems, loader, None)
}

/// The damage keys of an ODF, with their rows per target class. A key that is absent or negative is zero.
pub(crate) fn class_damage(reader: &mut Reader<'_>) -> crate::def::ClassDamage {
    // Each key's plain value, and its rows per target class when it has any.
    let mut keyed = |key: &str| match crate::weapon::lookup(reader, key).filter(|table| table.iter().next().is_some()) {
        Some(table) => (table.base, table),
        None => (reader.fixed(key), crate::Lookup::default()),
    };
    let (damage, damage_rows) = keyed("damageBase");
    let (variance, variance_rows) = keyed("damageVariance");
    let (threshold, threshold_rows) = keyed("damageThreshold");
    let (shield, shield_crew) = keyed("shieldCrewModifier");
    let (hull, hull_crew) = keyed("hullCrewModifier");
    let rows = crate::def::BlastRows { damage: damage_rows, variance: variance_rows, threshold: threshold_rows, shield_crew, hull_crew };
    crate::def::ClassDamage {
        damage,
        variance: variance.max(Fixed::ZERO),
        crew_loss: crate::OrdnanceCrewLoss { threshold, shield, hull },
        rows: (rows != crate::def::BlastRows::default()).then(|| std::sync::Arc::new(rows)),
    }
}

pub(crate) fn explosion_blast(name: &str, profile: Profile, direct_shockwave: bool, loader: &mut Loader<'_>, warnings: &mut Vec<Warning>) -> Option<crate::SelfDestructBlast> {
    let explosion = match resolve_for_profile(name, profile, loader) {
        Ok(odf) => odf,
        Err(error) => {
            warnings.push(Warning::new(format!("{}.odf", stem(name)), format!("Explosion unavailable: {error}")));
            return None;
        }
    };
    let (shockwave_name, shockwave) = if direct_shockwave
        && explosion.class_label().is_some_and(|class| class.trim().eq_ignore_ascii_case(crate::explosion_object::SHOCKWAVE_CLASS))
    {
        (name.to_owned(), explosion)
    } else {
        let shockwave_name = explosion.str("shockwave")?.trim();
        if shockwave_name.is_empty() || shockwave_name.eq_ignore_ascii_case("null") {
            return None;
        }
        match resolve_for_profile(shockwave_name, profile, loader) {
            Ok(odf) => (shockwave_name.to_owned(), odf),
            Err(error) => {
                warnings.push(Warning::new(format!("{}.odf", stem(name)), format!("Shockwave {shockwave_name} unavailable: {error}")));
                return None;
            }
        }
    };
    let file = format!("{}.odf", stem(&shockwave_name));
    let mut reader = Reader { odf: &shockwave, file: &file, warnings };
    // An absent `radiusFactor` or `rate` takes the engine's value (read from the executable, static).
    let present = |reader: &mut Reader<'_>, key: &str| reader.num(key).map(|v| Fixed::from_f64(v.max(0.0)));
    let (radius_factor, rate) = crate::explosion::blast_defaults(present(&mut reader, "radiusFactor"), present(&mut reader, "rate"));
    let crate::def::ClassDamage { damage, variance, crew_loss, rows } = class_damage(&mut reader);
    let hurts = damage > Fixed::ZERO || rows.as_deref().is_some_and(|r| r.damage.iter().any(|(_, v)| v > Fixed::ZERO));
    let blast = crate::SelfDestructBlast { damage, radius_factor, rate, variance, crew_loss, rows };
    (hurts && blast.radius_factor > Fixed::ZERO && blast.rate > Fixed::ZERO).then_some(blast)
}

fn load_with_mount(profile: Profile, mod_overrides: &Overrides, stems: &[String], loader: &mut Loader<'_>, mount: Option<&sta_vfs::Vfs>) -> Result<(ContentDb, Vec<Warning>)> {
    let mut warnings = Vec::new();
    for name in &mod_overrides.unknown {
        warnings.push(Warning::new("info.ini", format!("[Features] {name} is not a feature switch")));
    }
    // Defaults < mod overrides < native unit keys < `Feature_<name>` keys.
    let features_of = |file: &str, odf: &Odf, native: &Overrides, warnings: &mut Vec<Warning>| {
        let own = Overrides::from_odf_keys(odf.keys().filter_map(|k| Some((k, odf.raw(k)?))));
        for name in &own.unknown {
            warnings.push(Warning::new(file, format!("Feature_{name} is not a feature switch")));
        }
        (resolve_features(profile, &[mod_overrides, native, &own]), own.get("fire_arcs"))
    };
    let mut resolved: BTreeMap<String, Option<Arc<Odf>>> = BTreeMap::new();
    let features = resolve_features(profile, &[mod_overrides]);
    let a1_features = features.a1_compat;
    let a1_module = mount.is_some_and(crate::profile::a1_compat);
    // Guide pp. 550–551. Only inspect the extension policy when a resolved
    // class actually uses the alias. Inactive mods keep normal classification.
    let hybrid = std::cell::LazyCell::new(|| profile.is_armada2() && mount.is_some_and(|vfs| {
        crate::profile::a2fo_module_selected(vfs, "A2FOHybridBuild")
            && crate::profile::a2fo_module_selected(vfs, "A2FOFeaturePack")
    }));
    let refits = std::cell::LazyCell::new(|| profile.is_armada2()
        && *hybrid && mount.is_some_and(|vfs| crate::profile::a2fo_module_selected(vfs, "A2FORefitYards")));
    let hybrid_host = |odf: &Odf| odf.class_label().is_some_and(|c| c.trim().eq_ignore_ascii_case("hybridbuild")) && *hybrid;
    let a1_officers = profile == Profile::Sta1Classic || a1_module || a1_features;
    let mut unclosed = std::collections::HashSet::new();
    let mut get = |name: &str, warn: &mut Vec<Warning>, loader: &mut Loader<'_>| -> Option<Arc<Odf>> {
        let key = stem(name);
        if let Some(o) = resolved.get(&key) {
            return o.clone();
        }
        let odf = match resolve_for_profile(&key, profile, loader) {
            Ok(o) => {
                if o.value_rules() == sta_odf::ValueRules::Classic {
                    for (name, value, at) in o.unclosed_strings() {
                        // A file many definitions include is named once.
                        if unclosed.insert(at.clone()) {
                            warn.push(Warning::new(&*at.file, format!("line {}: {name} = {value} has no closing quote; a text without it is ignored", at.line)));
                        }
                    }
                }
                Some(Arc::new(o))
            }
            Err(e) => {
                let detail = match e {
                    sta_odf::OdfError::IncludeNotFound(ref missing) if stem(missing) != key =>
                        format!("#include {missing:?} not found. This definition was skipped."),
                    _ => e.to_string(),
                };
                warn.push(Warning::new(format!("{key}.odf"), detail));
                None
            }
        };
        resolved.insert(key, odf.clone());
        odf
    };

    // First pass: classify.
    let mut units: Vec<(String, Arc<Odf>)> = Vec::new();
    let mut weapons: Vec<(String, Arc<Odf>)> = Vec::new();
    let mut race_upgrades = BTreeMap::<String, String>::new();
    let mut ambiguous_races = BTreeSet::<String>::new();
    for s in stems {
        let Some(odf) = get(s, &mut warnings, loader) else { continue };
        if a1_officers && let (Some(race), Some(upgrade)) = (odf.str("name"), odf.str("officerUpgradeODF")) {
            let race = race.trim().to_ascii_lowercase();
            let upgrade = stem(upgrade);
            if !race.is_empty() && !upgrade.is_empty()
                && race_upgrades.insert(race.clone(), upgrade.clone()).is_some_and(|old| old != upgrade)
            {
                ambiguous_races.insert(race);
            }
        }
        let kind = kind_of(&odf);
        // Armada I creates objects only from the class labels it registers, with no default class
        // (read from the executable, static): any other label creates no object, whatever `unitName` says.
        if profile == Profile::Sta1Classic && kind == Kind::Unit {
            let class = odf.class_label().unwrap_or("").trim().to_ascii_lowercase();
            if !A1_OBJECT_CLASSES.contains(&class.as_str()) {
                warnings.push(Warning::new(s, format!("class {class} does not exist in Armada I; file skipped")));
                continue;
            }
        }
        match kind {
            Kind::Unit => units.push((s.clone(), odf)),
            Kind::Weapon => weapons.push((s.clone(), odf)),
            Kind::Other if hybrid_host(&odf) => units.push((s.clone(), odf)),
            Kind::Other if a1_officers && odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case("upgrade")) => units.push((s.clone(), odf)),
            Kind::Other => {}
        }
    }
    for race in ambiguous_races {
        // Keep the race present so a conflicting declaration cannot trigger
        // the compatibility fallback to a build item.
        race_upgrades.insert(race.clone(), String::new());
        warnings.push(Warning::new("races.odf", format!("conflicting officerUpgradeODF for race {race}; no officer upgrade resolved")));
    }

    let mut builder = ContentDb::builder().profile(profile).features(features);
    let self_destruct_weapons: BTreeSet<String> = weapons.iter()
        .filter(|(_, odf)| odf.class_label().is_some_and(|class| class.eq_ignore_ascii_case("selfdestruct")))
        .map(|(name, _)| stem(name))
        .collect();
    let mut weapon_arcs = BTreeMap::new();
    let mut weapon_names = BTreeSet::new();
    let mut lookups = crate::weapon::LookupPool::default();
    let mut weapon_explosions = BTreeSet::new();
    let mut special_waves: Vec<(String, String)> = Vec::new();
    for (s, odf) in &weapons {
        let ord = odf.str("ordName").map(str::trim).filter(|o| !o.is_empty()).and_then(|o| {
            let found = get(o, &mut warnings, loader);
            if found.is_none() && !o.eq_ignore_ascii_case("null") {
                warnings.push(Warning::new(format!("{s}.odf"), format!("Ordnance ODF unavailable: {}.odf (ordName)", stem(o))));
            }
            found
        });
        let (mut def, arc) = crate::weapon::weapon_def_for_profile(
            s, odf, ord.as_deref(), profile, a1_module, &mut warnings,
        );
        weapon_explosions.extend([def.hull_impact.clone(), def.shield_impact.clone()].into_iter().flatten());
        special_waves.extend(def.special_wave.as_ref().map(|w| (stem(s), w.wave.clone())));
        if crate::stock_special::is_repulsion_wave(&def) {
            let name = crate::stock_special::REPULSION_WAVE_EXPLOSION;
            let wave = match resolve_for_profile(name, profile, loader) {
                Ok(odf) => {
                    let class = odf.class_label().unwrap_or_default().trim();
                    if !class.eq_ignore_ascii_case("shockwavecannon") {
                        warnings.push(Warning::new(format!("{name}.odf"), format!(
                            "Repulsion wave for {s} expects class shockwavecannon, found {class:?}. Using the resolved wave keys."
                        )));
                    }
                    Some(odf)
                }
                Err(error) => {
                    warnings.push(Warning::new(format!("{s}.odf"), format!("Repulsion wave explosion {name}.odf unavailable, using the class defaults: {error}")));
                    None
                }
            };
            let file = format!("{name}.odf");
            let mut reader = wave.as_ref().map(|odf| Reader { odf, file: &file, warnings: &mut warnings });
            let (effect, disable) = crate::stock_special::repulsion_wave(
                reader.as_mut(), def.special_wave.as_ref().map_or(Fixed::ZERO, |w| w.radius), profile != Profile::Native,
            );
            if let Some(special) = &mut def.a2_special {
                special.effect = crate::A2Effect::Stock(effect);
                special.duration = disable;
            }
        }
        for shot in crate::bio_pulse::shots(s, odf, &mut def, profile, &mut |name| get(name, &mut warnings, loader)) {
            weapon_explosions.extend([shot.hull_impact.clone(), shot.shield_impact.clone()].into_iter().flatten());
            builder = builder.weapon(shot);
        }
        if let Some(ground) = &mut def.ground_ordnance {
            // The engines' artillery class takes the explosion itself when it is a shockwave; the
            // Fleet Operations terrain-only cannon goes through the explosion's `shockwave` key.
            let stock = !def.fleet_policy.terrain_only;
            ground.blast = explosion_blast(&ground.explosion, profile, stock, loader, &mut warnings);
            weapon_explosions.insert(ground.explosion.clone());
        }
        if let Some(replace) = &def.replace {
            for (i, entry) in replace.entries.iter().enumerate() {
                for (j, class) in entry.classes.iter().enumerate() {
                    if class.odf.is_empty() || class.odf == "null" { continue; }
                    if let Err(e) = resolve_for_profile(&class.odf, profile, loader) {
                        warnings.push(Warning::new(format!("{s}.odf"), format!(
                            "Replacement ODF unavailable: {}.odf (replacement{i}class{j}). {e}", class.odf,
                        )));
                    }
                }
            }
        }
        let (weapon_features, fire_arcs) = features_of(&format!("{s}.odf"), odf, &Overrides::default(), &mut warnings);
        def.features = Some(weapon_features);
        // Armada I and the Armada II family apply a restricted arc whatever the A2X arc switch
        // says (their profiles leave that switch off): the engines test it for every weapon with
        // `restrictFireArc` (read from the executables, static). A weapon's own
        // `Feature_fire_arcs` key still decides.
        def.legacy_fire_arcs = fire_arcs.or((profile.is_original_game() && arc.is_some()).then_some(true));
        lookups.share(&mut def.base);
        def.arc = arc;
        weapon_arcs.insert(stem(s), arc);
        weapon_names.insert(stem(s));
        builder = builder.weapon(def);
    }

    let model = crate::ResourceModel::for_profile(profile);
    // SIM-44: cap files by stem, read once.
    let mut caps: BTreeMap<String, Option<Arc<crate::CapacityList>>> = BTreeMap::new();
    let mut self_destruct_blasts: BTreeMap<String, Option<crate::SelfDestructBlast>> = BTreeMap::new();
    let unit_names: BTreeSet<String> = units.iter().map(|(s, _)| stem(s)).collect();
    let craft_names = std::cell::LazyCell::new(|| units.iter()
        .filter(|(_, odf)| odf.class_label().is_some_and(|c| crate::ClassLabel::new(c.trim()).is_craft()))
        .map(|(name, _)| stem(name)).collect::<BTreeSet<_>>());
    let pods = std::cell::LazyCell::new(|| units.iter()
        .filter(|(_, odf)| odf.class_label().is_some_and(|c| c.trim().eq_ignore_ascii_case("pod")))
        .map(|(name, _)| stem(name)).collect::<BTreeSet<_>>());
    let mut explosion_names: Vec<String> = Vec::new();
    for (s, odf) in &units {
        let phys = match odf.str("physicsFile").map(str::trim).filter(|p| !p.is_empty()) {
            Some(p) => {
                let found = get(p, &mut warnings, loader);
                if found.is_none() {
                    let message = if profile == Profile::Sta1Classic {
                        format!("physicsFile {p} has no ODF; using the craft's own physics keys")
                    } else {
                        format!("physicsFile {p} has no ODF; the unit does not move")
                    };
                    warnings.push(Warning::new(format!("{s}.odf"), message));
                }
                found
            }
            None => None,
        };
        // The Armada II engine reads `combatPhysicsFile` from the physics file; STA64 uses
        // its set only for the Borg control's keys, so it is looked up only there.
        let combat = phys.as_deref().filter(|ph| profile.is_armada2()
            && crate::FlightControl::of_value(ph.str("physics")) == crate::FlightControl::Borg)
            .and_then(|ph| ph.str("combatPhysicsFile").map(str::trim).filter(|c| !c.is_empty()))
            .and_then(|c| {
                let found = get(c, &mut warnings, loader);
                if found.is_none() {
                    warnings.push(Warning::new(format!("{s}.odf"), format!("combatPhysicsFile {c} has no ODF; the physics file's keys are used")));
                }
                found
            });
        let is_hybrid = hybrid_host(odf);
        let class = if is_hybrid { "research" } else { odf.class_label().unwrap_or("") };
        if profile.has_fo_hook() {
            for key in SHIELD_MODEL_KEYS {
                if let Some(raw) = odf.raw(key).filter(|raw| !raw.trim().is_empty() && !raw.contains('"')) {
                    warnings.push(Warning::new(format!("{s}.odf"), format!("{key} = {raw} is not quoted; the engines ignore it")));
                }
            }
        }
        let mut def = crate::unit::unit_def_as(s, odf, class, (phys.as_deref(), combat.as_deref()), profile, a1_features, &mut warnings);
        let default_fireball = def.fx.explosion.is_none() && odf.raw("fireball").is_none() && takes_default_fireball(&def.class.0, profile);
        if default_fireball {
            def.fx.explosion = Some(DEFAULT_FIREBALL.to_owned());
        }
        // The explosion ODF a unit names (`fireball`) carries the sound of its death
        // (`explSound`, as stock `fireballexplode` / `rumbleexplode` ODFs set it).
        // Presentation only: sounds are not part of the content digest.
        if let Some(f) = def.fx.explosion.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
            let target = stem(f);
            match resolve_for_profile(&target, profile, loader) {
                Ok(e) => def.sounds.explode = crate::explosion::explosion_sound(&e, profile),
                // The engine's default is not the data's choice: an install or mod without it has no death explosion.
                Err(_) if default_fireball => {}
                // Native content can name an explosion effect directly.
                Err(e) if !f.eq_ignore_ascii_case("null") && (profile.is_original_game()
                    || f.rsplit_once('.').is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("odf"))) => warnings.push(Warning::new(format!("{s}.odf"), format!(
                    "Explosion ODF unavailable: {target}.odf (fireball). {e}",
                ))),
                Err(_) => {}
            }
        }
        // #1153: the explosion definitions the unit names are typed on the database.
        explosion_names.extend(def.fx.explosion.clone());
        // A node's resource: the slot its resource ODF fills (`amtlatinum` on Fleet Ops 4.0's
        // tritanium moon, `amtmetal` on Roots'), else the game's word for it in the text.
        if let Some(text) = odf.str("resource").map(str::trim).filter(|t| !t.is_empty()) {
            let node = resolve_for_profile(&stem(text), profile, loader).ok();
            let slot = node.as_ref().and_then(crate::resources::node_slot).or_else(|| model.slot_of_text(text));
            def.resource = Some(slot.unwrap_or(0) as u8);
            // SIM-62: the node's `canHaveOrbitalStation` (read from data: A2 `ResourcePlanet.odf` 1; moons, rocks 0).
            def.can_have_orbital_station = node.as_ref().and_then(|n| n.bool("canHaveOrbitalStation")).unwrap_or(false);
            // CON-51: the node's income keys, typed here (the sim's use is SIM-72's). Armada I has
            // none of them (`isInfinite`, `trickle*`, `miningRate`, `amt<R>`): its moons read
            // `infinite` instead, below (read from the executable, static).
            // Every Armada II family node kind takes the engine's node defaults; no hook reads or
            // patches the node keys (read from the executable and hooks, static).
            let engine_defaults = profile.is_armada2();
            def.node_income = node.as_ref().filter(|_| profile != Profile::Sta1Classic && !a1_features).and_then(|n| {
                crate::orbital_income::resolve_node(&format!("{}.odf", stem(text)), n, engine_defaults, &mut warnings)
            });
        }
        let file = format!("{s}.odf");
        // Armada I moons may omit `resource`. `ScrapClass` reads `infinite` as an integer
        // and the running moon leaves its stock unchanged when set (read from the executable, static).
        if profile == Profile::Sta1Classic && crate::resources::is_sta1_moon(odf) {
            def.resource.get_or_insert(crate::resources::DILITHIUM as u8);
            def.a1_infinite_moon = unit_flag(&file, odf, "infinite", profile, &mut warnings);
        }
        // `fleetCapFile` is read by the Dominion War hook only; the Armada engines and the
        // Evolution and Roots hooks have no reader (their caps are tech-tree lists). Native
        // content keeps the Dominion War rule so a mod can still cap a fleet from an ODF.
        // (read from the executable, static)
        if matches!(profile, Profile::Fo3 | Profile::Native)
            && let Some(cap) = odf.str("fleetCapFile").map(str::trim).filter(|c| !c.is_empty())
        {
            let key = stem(cap);
            if !caps.contains_key(&key) {
                let list = get(cap, &mut warnings, loader).map(|c| Arc::new(fleet_cap_list(&key, &c, &mut warnings)));
                if list.is_none() {
                    warnings.push(Warning::new(&file, format!("fleetCapFile {cap} has no ODF; no cap")));
                }
                caps.insert(key.clone(), list);
            }
            def.fleet_cap = caps.get(&key).cloned().flatten();
        }
        def.planet_role = crate::planet::resolve(&file, odf, profile, &mut warnings);
        def.planet_crew_gain = crate::planet::resolve_crew_gain(&file, odf, profile, def.planet_role, &mut warnings);
        def.planet_crew_modifier = crate::planet::resolve_crew_modifier(&file, odf, profile, def.planet_role, &mut warnings);
        def.planet_colonizable = crate::planet::resolve_colonizable(&file, odf, profile, def.planet_role, &mut warnings);
        def.planet_civilian_population_modifier =
            crate::planet::resolve_civilian_population_modifier(&file, odf, profile, def.planet_role, &mut warnings);
        def.planet_max_population = crate::planet::resolve_max_population(&file, odf, def.planet_role, &mut warnings);
        def.orbit_time = crate::planet::resolve_orbit_time(&file, odf, &def.class.0, profile, &mut warnings);
        def.build.queue_limit = build_queue_limit(&file, odf, &mut warnings);
        def.is_starbase = unit_flag(&file, odf, "is_starbase", profile, &mut warnings);
        def.is_transwarp_gate = def.class.0 == "sensor" && odf.bool("isTranswarpGate").unwrap_or(false);
        if a1_officers && def.class.0 == "starbase" {
            def.a1_base_officers = Some(crate::A1BaseOfficers {
                gain: officer_integer(&file, odf, "officerGain", 20, 1_000_000, &mut warnings),
                maximum_upgrades: officer_integer(&file, odf, "maximumUpgrades", 6, 256, &mut warnings) as u32,
                upgrade: None,
            });
        }
        if a1_officers && def.class.0 == "upgrade" {
            def.a1_officer_upgrade_gain = Some(officer_integer(&file, odf, "officerGain", 15, 1_000_000, &mut warnings));
        }
        let mut native = Overrides::default();
        if matches!(profile, Profile::Fo4 | Profile::FleetOps4 | Profile::Native)
            && let Some(on) = queue_instant_deduct(&file, odf, &mut warnings)
        {
            native.insert("pay_on_queue", on);
        }
        // Directional capacity is native to STA64. A legacy DLL list cannot veto an authored layout.
        if profile.is_armada2() && mod_overrides.get("directional_shields").is_none()
            && matches!(crate::unit::shield_mode(odf), Some(1..=5))
        {
            native.insert("directional_shields", true);
        }
        if profile.is_armada2() && mod_overrides.get("wreckage").is_none() && odf.raw("wreckage").is_some() {
            native.insert("wreckage", true);
        }
        let (unit_features, _) = features_of(&file, odf, &native, &mut warnings);
        if unit_features.wreckage && (profile.is_armada2() || profile == Profile::Native)
            && let Some(raw) = odf.str("wreckage")
            && odf.keys().any(|key| key.eq_ignore_ascii_case("wreckage"))
        {
            let target = stem(raw);
            // The extension accepts a finite percentage including fractions.
            // Reject malformed values instead of treating them as the default.
            let chance = odf.str("wreckageChance").map_or(Some(100.0), |text| {
                let value = text.trim();
                if value.len() >= 64 { return None; }
                value.parse::<f32>().ok().filter(|p| (0.0..=100.0).contains(p))
            });
            if !target.is_empty() {
                match chance {
                    None => warnings.push(Warning::new(&file, "invalid wreckageChance, expected 0..100")),
                    Some(0.0) => {}
                    Some(_) if !unit_names.contains(&target) => warnings.push(Warning::new(&file, format!("unknown wreckage class {target}"))),
                    Some(p) => def.wreckage = Some(crate::Wreckage {
                        target: DefRef::new(target),
                        threshold: (f64::from(p) * 4_294_967_296.0 / 100.0).ceil() as u64,
                    }),
                }
            }
        }
        let (directional, mounted) = (unit_features.directional_shields, unit_features.turrets);
        // `backwardAccel` has no effect where the unit's `brake_accel` is off (stock Armada II
        // reads it and never uses it: read from the executable, static).
        if !unit_features.brake_accel {
            def.movement.backward_accel = None;
        }
        def.movement.brake_accel = unit_features.brake_accel;
        def.features = Some(unit_features);
        // References to ODFs that are not definitions are dropped and listed,
        // so the database always builds.
        // Build an index into the surviving mount slots.
        let mut authored = std::mem::take(&mut def.mount_nodes).into_iter().peekable();
        let mut slot = 0u32;
        for (n, value) in weapon_slots(odf, profile) {
            let name = stem(value.trim().trim_matches('"').trim());
            let nodes = authored.next_if(|(index, _)| *index == n).map(|(_, nodes)| nodes);
            if !weapon_names.contains(&name) { continue; }
            if let Some(nodes) = nodes { def.mount_nodes.push((slot, nodes)); }
            slot += 1;
        }
        def.hardpoints.retain_mut(|h| {
            let w = stem(&h.weapon.odf);
            if !weapon_names.contains(&w) {
                warnings.push(Warning::new(&file, format!("weapon {} is not a defined weapon; hardpoint {} left empty", h.weapon.odf, h.node)));
                return false;
            }
            h.weapon = DefRef::new(w.clone());
            // A slot's own `STA64_fireArc<N>` wins over its weapon's arc.
            h.arc = h.arc.or_else(|| weapon_arcs.get(&w).copied().flatten());
            true
        });
        if directional {
            crate::unit::directional_shields(&mut def, odf, &file, &mut warnings);
        }
        if mounted {
            let mut used_nodes = BTreeSet::new();
            for (index, turret_name) in numbered(odf, "turret") {
                let node_key = format!("turretHardpoint{index}");
                let turret = (index <= 64).then(|| get(turret_name.trim().trim_matches('"').trim(), &mut warnings, loader)).flatten();
                let mount = odf.str(&node_key).map(str::trim).filter(|node| !node.is_empty())
                    .zip(turret.as_ref().filter(|t| t.class_label().is_some_and(|c| c.eq_ignore_ascii_case("turret"))));
                let Some((node, turret)) = mount.filter(|_| index <= 64) else {
                    warnings.push(Warning::new(&file, format!("turret{index}: expected a complete mount pair (0 through 64) and a turret ODF")));
                    continue;
                };
                let gun = turret.str("weapon1").map(stem).filter(|w| weapon_names.contains(w));
                let Some(gun) = gun else {
                    warnings.push(Warning::new(&file, format!("turret{index}: weapon1 is unresolved")));
                    continue;
                };
                let Ok(slot) = u8::try_from(def.hardpoints.len()) else {
                    warnings.push(Warning::new(&file, "too many weapon hardpoints; remaining turret mounts skipped"));
                    break;
                };
                if !used_nodes.insert(node.to_ascii_lowercase()) {
                    warnings.push(Warning::new(&file, format!("turret{index}: mount node {node:?} is already in use")));
                    continue;
                }
                let read = |key, fallback: f32, min: f32, max: f32| {
                    Fixed::from_f64(turret.f32(key).filter(|n| n.is_finite())
                        .unwrap_or(fallback).clamp(min, max) as f64)
                };
                let mut yaw_limits = [read("turretYawMin", -180., -180., 180.), read("turretYawMax", 180., -180., 180.)];
                let mut pitch_limits = [read("turretPitchMin", -10., -90., 90.), read("turretPitchMax", 85., -90., 90.)];
                yaw_limits.sort();
                pitch_limits.sort();
                def.hardpoints.push(crate::Hardpoint {
                    arc: weapon_arcs.get(&gun).copied().flatten(),
                    weapon: DefRef::new(gun),
                    node: format!("{node}_muzzle"),
                });
                def.turret_mounts.push(crate::def::TurretMount {
                    slot, node: node.to_owned(), yaw_rate: read("turretYawRate", 90., 0., 720.),
                    pitch_rate: read("turretPitchRate", 60., 0., 720.),
                    rest_yaw: read("turretRestYaw", 0., -180., 180.).clamp(yaw_limits[0], yaw_limits[1]),
                    rest_pitch: read("turretRestPitch", 0., -90., 90.).clamp(pitch_limits[0], pitch_limits[1]),
                    yaw_limits, pitch_limits,
                    return_to_rest: turret.bool("turretReturnToRest").unwrap_or(true),
                });
            }
        }
        if profile.is_original_game() || a1_module {
            // Resolve once for both the blast and the client's explosion table.
            // Explicit null (including an inherited one) suppresses the default. The engine gives it to every
            // craft class; here only to one whose explosion can go off: with a self-destruct weapon, a latinum
            // load that explodes, or as a mine array.
            let explodes = def.mine_array.is_some()
                || def.latinum_freighter.is_some_and(|freighter| freighter.explosion_units > Fixed::ZERO)
                || def.hardpoints.iter().any(|h| self_destruct_weapons.contains(&stem(&h.weapon.odf)));
            if odf.raw("selfDestruct").is_none() && explodes
            {
                def.stats.self_destruct = Some("xselfbal".to_owned());
            }
            if let Some(name) = def.stats.self_destruct.as_deref() {
                let key = stem(name);
                if !self_destruct_blasts.contains_key(&key) {
                    // The Armada II family builds the `selfDestruct` ODF as an explosion of its own
                    // class, so one that is a shockwave is the blast itself (read from the
                    // executables, static). Armada I is not traced; it keeps the fireball's ring.
                    let blast = explosion_blast(&key, profile, profile.is_armada2(), loader, &mut warnings);
                    self_destruct_blasts.insert(key.clone(), blast);
                }
                def.self_destruct_blast = self_destruct_blasts[&key].clone();
            }
        }
        explosion_names.extend(def.stats.self_destruct.clone());
        if *refits {
            if def.class.0 == "shipyard" {
                def.refit_yard = odf.str("refitHardpoint").zip(odf.str("buildHardpoint"))
                    .is_some_and(|(a, b)| !a.trim().is_empty() && a.trim().eq_ignore_ascii_case(b.trim()));
            } else if def.class.is_craft() {
                for slot in 0..16 {
                    let Some(value) = odf.str(&format!("refitItem{slot}")) else { continue };
                    let target = stem(value);
                    if def.refit_items.iter().any(|item| item.odf == target) { continue; }
                    if craft_names.contains(&target) {
                        def.refit_items.push(DefRef::new(target));
                    } else if !target.is_empty() {
                        warnings.push(Warning::new(&file, format!("refitItem{slot}: {value} is not a defined craft")));
                    }
                }
            }
        }
        if is_hybrid {
            crate::unit::resolve_hybrid_research(&mut def, &pods, &file, &mut warnings);
        }
        crate::unit::resolve_build_pages(&mut def, profile, &unit_names, &file, &mut warnings);
        def.build.list.retain_mut(|b| {
            let n = stem(&b.odf);
            if !unit_names.contains(&n) {
                warnings.push(Warning::new(&file, format!("build item {} is not a defined unit; dropped", b.odf)));
                return false;
            }
            *b = DefRef::new(n);
            true
        });
        crate::build_availability::settle(&mut def.build.availability, |name| unit_names.contains(name), &file, &mut warnings);
        if profile.has_fo_hook() && def.class.0 == "buildyard"
            && let Some(config) = odf.str("moduleConf").filter(|name| !name.trim().is_empty())
        {
            def.modules = get(config, &mut warnings, loader)
                .and_then(|config| crate::modules::BuildModules::read(odf, &config, &def.build.list));
            if def.modules.is_none() {
                warnings.push(Warning::new(&file, "moduleConf has no usable module and product catalogue"));
            }
        }
        if let Some(name) = def.free_unit.take() {
            let n = stem(&name);
            if unit_names.contains(&n) {
                def.free_unit = Some(n);
            } else {
                warnings.push(Warning::new(&file, format!("freighterName {name} is not a defined unit; no free unit")));
            }
        }
        if def.receives_freight_in(profile) {
            let keys: [_; crate::resources::SLOTS] = std::array::from_fn(|slot| crate::resources::odf_key(slot, "", "TransferRate"));
            let mut rates = keys.each_ref().map(|key| crate::orbital_income::read_nonneg(&file, odf, key, &mut warnings));
            // Armada I's mining class reads only dilithiumTransferRate (executable, static).
            if profile == Profile::Sta1Classic {
                rates[0].get_or_insert(Fixed::from_int(100));
                rates[1..].fill(None);
            }
            // A Native definition without transfer keys retains its default
            // rates, including the synthetic pack shared with fake::db().
            if profile.is_original_game() || keys.iter().any(|key| odf.raw(key).is_some()) {
                def.freight_transfer = Some(rates.map(|rate| rate.unwrap_or(Fixed::ZERO)));
            }
            // The engine composes the same key for crew and officers (read from the executable, static).
            if profile.is_armada2() {
                def.personnel_transfer = ["crewTransferRate", "officerTransferRate"]
                    .map(|key| crate::orbital_income::read_nonneg(&file, odf, key, &mut warnings).unwrap_or(Fixed::ZERO));
            }
            let mut reader = Reader { odf, file: &file, warnings: &mut warnings };
            def.freight_conversion = crate::freight::conversion(&mut reader, profile, &def.class.0);
        }
        // `resourcesCanHandle` is an Armada II family key; Armada I has no such string (read from
        // the executable, static).
        let reads_can_handle = profile != Profile::Sta1Classic && !a1_features;
        def.station_mining = crate::orbital_income::resolve_station(&file, odf, &def.class.0, def.free_unit.is_some(), reads_can_handle, &model, &mut warnings);
        // The planet mining class inherits a multiplier of one in every Armada II family profile;
        // no hook reads the key (read from the executable and hooks, static, #1786).
        if profile.is_armada2() && def.class.0 == "p_mining" && odf.raw("miningMultiplier").is_none()
            && let Some(station) = &mut def.station_mining
            && station.can_handle.is_some_and(|mask| mask.contains(&true))
        {
            station.multiplier = Some(Fixed::ONE);
        }
        if profile.is_armada2() && def.class.0 == "freighter" && def.mines() {
            def.mining_resources = crate::orbital_income::resource_mask(&file, odf, &model, &mut warnings);
        }
        builder = builder.unit(def);
    }

    // CON-52: the play-physics block (Armada I only). A mod or fixture without the file
    // is not an error: the model stays off, quietly. A file that is there and broken warns.
    if let Some(file) = profile.play_physics_file().filter(|_| !units.is_empty()) {
        let play = match resolve_for_profile(file, profile, loader) {
            Ok(odf) => crate::a1_physics::play_dynamics(&odf, &format!("{file}.odf"), &mut warnings),
            Err(e) => {
                if loader(&format!("{file}.odf"), 0).is_some() || loader(file, 0).is_some() {
                    warnings.push(Warning::new(format!("{file}.odf"), format!("{e}; the Armada I movement model stays off")));
                }
                None
            }
        };
        builder = builder.a1_play_physics(play);
    }

    // Names are unique by stem; `build` can only fail on a bug here.
    let (db, research_warnings) = builder.build()?.with_research_builds_warned();
    warnings.extend(research_warnings);
    let db = db.with_a1_officer_upgrades(a1_officers, &race_upgrades, &mut warnings);
    let mut explosions = crate::ExplosionTable::read(explosion_names.iter().chain(&weapon_explosions).map(String::as_str), profile, loader, &mut warnings);
    explosions.add_waves(special_waves.iter().map(|(w, n)| (w.as_str(), n.as_str())), profile, loader, &mut warnings);
    let db = db.with_explosions(explosions);
    let keys = crate::explosion_object::read(explosion_names.iter().chain(&weapon_explosions).map(String::as_str), &db, loader, &mut warnings);
    let db = db.with_sim_explosions(keys);
    Ok((db, warnings))
}

/// Build the database from every ODF of a mounted install.
pub fn load(vfs: &sta_vfs::Vfs, profile: Profile, index: &OdfIndex) -> Result<(ContentDb, Vec<Warning>)> {
    let stems: Vec<String> = index.iter().map(|(s, _)| s.to_owned()).collect();
    let mut overrides = Overrides::from_vfs(vfs);
    if profile.is_armada2() && overrides.get("turrets").is_none()
        && crate::profile::a2fo_module_selected(vfs, "A2FOTurrets")
    {
        overrides.insert("turrets", true);
    }
    let (db, mut warnings) = load_with_mount(
        profile, &overrides, &stems, &mut |n, v| index.load(vfs, n, v),
        Some(vfs),
    )?;
    // #1153: the chunk settings of the effective `ART_CFG.h` (self-includes expanded, ADR 0004 D11).
    let mut table = db.explosions().clone();
    if let Some(cfg) = crate::layered::cfg_h(vfs, "ART_CFG.h") {
        table.set_chunks(crate::ChunkCfg::from_cfg("ART_CFG.h", &cfg, &mut warnings));
    }
    Ok((db.with_explosions(table), warnings))
}

/// A `fleetCapFile` ODF (SIM-44) as a [`CapacityList`](crate::CapacityList), read as the
/// Dominion War hook reads it (read from the executable, static): `maxCap` the limit (absent: 1);
/// `fleetCapClass0`, `fleetCapClass1`, ... the members while the next index is present, weighted
/// by `fleetCapClass<n>capValue` (absent: 1); `simpleCapMode` (default off) skips the list and
/// counts each class naming the file on its own; `affectsAI` (default on) off refuses the
/// classes to AI players; `countConstructions` (default on) counts builds in progress;
/// `capTooltip`, `capTooltipReached` (absent: `capTooltip`), `capTooltipOver` (absent:
/// `capTooltipReached`) the texts.
pub(crate) fn fleet_cap_list(name: &str, odf: &Odf, warnings: &mut Vec<Warning>) -> crate::CapacityList {
    let file = format!("{name}.odf");
    let int = |key: &str, warnings: &mut Vec<Warning>| -> Option<i64> {
        let raw = odf.str(key)?.trim().trim_matches('"').trim().to_owned();
        let v = raw.parse::<i64>().ok().or_else(|| raw.parse::<f64>().ok().filter(|f| f.is_finite() && f.fract() == 0.0).map(|f| f as i64));
        if v.is_none() {
            warnings.push(Warning::new(&file, format!("{key} is not a whole number; ignored")));
        }
        v.map(|v| v.clamp(-1_000_000_000, 1_000_000_000))
    };
    let simple_mode = odf.bool("simpleCapMode").unwrap_or(false);
    let mut members = Vec::new();
    // The hook stops at the first index the file lacks.
    for n in 0u32.. {
        if simple_mode {
            break;
        }
        let Some(raw) = odf.str(&format!("fleetCapClass{n}")) else { break };
        let member = stem(raw.trim().trim_matches('"').trim());
        if !member.is_empty() {
            members.push((member, int(&format!("fleetCapClass{n}capValue"), warnings).unwrap_or(1)));
        }
    }
    let text = |key: &str| odf.str(key).map(|t| t.trim().trim_matches('"').to_owned());
    let tooltip = text("capTooltip").unwrap_or_default();
    let tooltip_reached = text("capTooltipReached").unwrap_or_else(|| tooltip.clone());
    let tooltip_over = text("capTooltipOver").unwrap_or_else(|| tooltip_reached.clone());
    crate::CapacityList {
        count_constructions: odf.bool("countConstructions").unwrap_or(true),
        name: name.to_owned(),
        max: int("maxCap", warnings).unwrap_or(1),
        tooltip,
        tooltip_reached,
        tooltip_over,
        members,
        simple_mode,
        refuses_ai: !odf.bool("affectsAI").unwrap_or(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::def::WeaponKind;
    use std::collections::HashMap;

    /// The engines ignore a string without its closing quote: each such line is named once, however many files
    /// include it. Native content reads it as text.
    #[test]
    fn a_string_without_its_closing_quote_is_reported_once() {
        let stems = ["one".to_owned(), "two".to_owned()];
        for (profile, reports) in [(Profile::Sta2Classic, 1), (Profile::Fo4, 1), (Profile::Native, 0)] {
            let (_, warnings) = load_with(profile, &Overrides::default(), &stems, &mut |name, _| Some(match name {
                "base.odf" => "classLabel = \"cruiser\"\n\nfixtureKey = \"open\n",
                _ => "#include \"base.odf\"\nunitName = \"Ship\"\n",
            }.to_owned())).unwrap();
            let named: Vec<_> = warnings.iter().filter(|w| w.message.contains("no closing quote")).map(ToString::to_string).collect();
            assert_eq!(named.len(), reports, "{profile:?}: {named:?}");
            assert!(named.iter().all(|w| w.starts_with("base.odf: line 3: fixtureKey")), "{named:?}");
        }
    }

    /// The Fleet Operations hooks ignore a shield model name without quotes; the other games never read the key.
    #[test]
    fn a_shield_model_without_quotes_is_reported_where_the_key_is_read() {
        for (profile, reports) in [(Profile::Fo3, 1), (Profile::FleetOps4, 1), (Profile::Fo4, 1), (Profile::Sta2Classic, 0), (Profile::Native, 0)] {
            let (_, warnings) = load_with(profile, &Overrides::default(), &["ship".into()], &mut |_, version| {
                (version == 0).then(|| "classLabel = \"cruiser\"\nunitName = \"Ship\"\nShieldHit = own_hit\nShieldDown = \"own_down\"\n".to_owned())
            }).unwrap();
            let named = warnings.iter().filter(|w| w.message.starts_with("Shield")).count();
            assert_eq!(named, reports, "{profile:?}: {warnings:?}");
        }
    }

    #[test]
    fn artillery_in_every_profile_resolves_an_explosion_that_is_itself_a_shockwave() {
        let files = [
            ("gun.odf", "classLabel = \"cannon\"\nordName = \"round\"\ntargetLocation = 1\nrange = 650\n"),
            ("round.odf", "classLabel = \"artillery\"\nobjectName = \"wave\"\nblastRadius = 95\nlifeSpan = 4\nshotSpeed = 250\n"),
            ("wave.odf", "classLabel = \"shockwavexplode\"\ndamageBase = 70\nradiusFactor = 1.5\nrate = 40\n"),
        ];
        // Before: only Armada I and stock Armada II; the Fleet Operations engines run the same class.
        for profile in Profile::ALL.into_iter().filter(|p| *p != Profile::Native) {
            let (db, warnings) = load_with(profile, &Overrides::default(), &["gun".into()], &mut |name, _| {
                files.iter().find(|(file, _)| name.eq_ignore_ascii_case(file)).map(|(_, body)| (*body).to_owned())
            }).unwrap();
            assert!(warnings.is_empty(), "{profile:?}: {warnings:?}");
            let weapon = db.weapon(db.key("gun").unwrap()).unwrap();
            let ground = weapon.ground_ordnance.as_ref().unwrap();
            assert_eq!(ground.explosion, "wave");
            assert_eq!(ground.radius, Fixed::from_int(95));
            assert_eq!(ground.life, sta_core::seconds_to_ticks(4.0));
            let blast = ground.blast.clone().unwrap();
            assert_eq!(blast.damage, Fixed::from_int(70));
            assert_eq!(blast.radius_factor, Fixed::from_f64(1.5));
            assert_eq!(blast.rate, Fixed::from_int(40));
        }
    }

    #[test]
    fn repulsion_wave_takes_force_arc_and_engine_hold_from_its_explosion() {
        use crate::stock_special::{PushWave, REPULSION_WAVE_EXPLOSION, StockSpecial};
        let launcher = ("pusher.odf", "classLabel = \"cannon\"\nspecial = 1\nordName = \"pushround\"\n");
        let ordnance = ("pushround.odf", "classLabel = \"repulsionwave\"\nrepulsionForce = 7\nwaveArc = 300\nspecialValue = 3\nsegments = 4\nexplosionRadius = 300\ndamageBase = 9\n");
        let wave_file = format!("{REPULSION_WAVE_EXPLOSION}.odf");
        let wave = "classLabel = \"shockwavecannon\"\nrepulsionForce = 12\nwaveArc = 60\ndisableTime = 5\nradiusFactor = 2\nrate = 25\ndamageBase = 40\n";
        let wave_effect = |force: f64, half: f64, [end, rate, damage]: [i32; 3]| StockSpecial::Repulsion {
            force: Fixed::from_f64(force),
            wave: Some(PushWave {
                cone_cos: crate::weapon::fire_arc(half.to_radians()).min_dot,
                end: Fixed::from_int(end),
                rate: Fixed::from_int(rate),
                damage: Fixed::from_int(damage),
            }),
        };
        // Native has no stock special weapons.
        for profile in Profile::ALL.into_iter().filter(|p| *p != Profile::Native) {
            for with_wave in [true, false] {
                let (db, warnings) = load_with(profile, &Overrides::default(), &["pusher".into()], &mut |name, _| {
                    if name.eq_ignore_ascii_case(&wave_file) {
                        return with_wave.then(|| wave.to_owned());
                    }
                    [launcher, ordnance].iter().find(|(file, _)| name.eq_ignore_ascii_case(file)).map(|(_, body)| (*body).to_owned())
                }).unwrap();
                let special = db.weapon(db.key("pusher").unwrap()).unwrap().a2_special.unwrap();
                // Before: the ordnance's force, arc and `specialValue` drove the wave.
                // The wedge ends at the last ray of the ray table (60 degrees and the default 10 rays: 28 degrees).
                // Without the explosion its class's defaults count, and it has no damage.
                let (effect, hold) = if with_wave {
                    (wave_effect(12.0, 28.0, [600, 25, 40]), 5.0)
                } else {
                    (wave_effect(50.0, 45.0, [1200, 10, 0]), 10.0)
                };
                assert_eq!(special.effect, crate::A2Effect::Stock(effect), "{profile:?} {with_wave}");
                assert_eq!(special.duration, sta_core::seconds_to_ticks(hold), "{profile:?} {with_wave}");
                assert_eq!(warnings.is_empty(), with_wave, "{profile:?}: {warnings:?}");
            }
        }
    }

    #[test]
    fn repulsion_wave_warns_for_missing_or_wrong_class_without_changing_the_rule() {
        let file = format!("{}.odf", crate::stock_special::REPULSION_WAVE_EXPLOSION);
        let load = |header: &str| {
            let (db, warnings) = load_with(Profile::Sta2Classic, &Overrides::default(), &["pulse".into()], &mut |name, _| {
                if name.eq_ignore_ascii_case(&file) {
                    return Some(format!("{header}\nrepulsionForce=23\nwaveArc=48\ndisableTime=7\n"));
                }
                match name {
                    "pulse.odf" => Some("classLabel=cannon\nspecial=1\nordName=\"cone\"\n".into()),
                    "cone.odf" => Some("classLabel=repulsionwave\nsegments=4\n".into()),
                    _ => None,
                }
            }).unwrap();
            (db.weapon(db.key("pulse").unwrap()).unwrap().a2_special.unwrap(), warnings)
        };
        let (expected, warnings) = load("classLabel=ShockWaveCannon");
        assert!(warnings.is_empty(), "{warnings:?}");
        for header in ["", "classLabel=fireballexplode"] {
            let (resolved, warnings) = load(header);
            assert_eq!(resolved, expected);
            assert!(warnings.iter().any(|w| w.file == file && w.message.contains("expects class shockwavecannon")), "{warnings:?}");
        }
    }

    #[test]
    fn self_destruct_art_uses_the_same_default_as_the_blast() {
        let files = [
            ("scout", "classLabel = wingman\nweapon1 = \"pulse\"\nfireball = \"normal\"\n"),
            ("pulse", "classLabel = selfdestruct\nspecial = 1\n"),
            ("plain", "classLabel = wingman\n"),
            ("disabled", "#include \"scout.odf\"\nselfDestruct = \"null\"\n"),
            ("child", "#include \"disabled.odf\"\nunitName = \"Child\"\n"),
            ("custom", "#include \"scout.odf\"\nselfDestruct = \"other\"\n"),
            ("xselfbal", "classLabel = fireballexplode\ndbName = \"flash\"\n"),
            ("normal", "classLabel = fireballexplode\ndbName = \"spark\"\n"),
            ("other", "classLabel = fireballexplode\ndbName = \"flare\"\n"),
        ];
        let stems: Vec<_> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let map: HashMap<_, _> = files.iter().map(|(name, body)| (format!("{name}.odf"), (*body).to_owned())).collect();
        for profile in Profile::ALL {
            let (db, _) = load_with(profile, &Overrides::default(), &stems, &mut |name, _| {
                map.get(&name.to_ascii_lowercase()).cloned()
            }).unwrap();
            let unit = |name: &str| db.unit(db.key(name).unwrap()).unwrap();
            let art = |name: &str| db.self_destruct_explosion_of(unit(name)).and_then(|x| x.model.as_deref());
            assert_eq!(art("scout"), (profile != Profile::Native).then_some("flash"), "{profile:?}");
            assert_eq!(db.explosion_of(unit("scout")).unwrap().model.as_deref(), Some("spark"));
            assert_eq!(art("custom"), Some("flare"));
            for name in ["plain", "disabled", "child"] {
                assert_eq!(art(name), None, "{profile:?} {name}");
            }
        }
    }

    /// In the Armada II family a `selfDestruct` that names a shockwave ODF is the blast itself; Armada I keeps
    /// reading the ring of a fireball only. Before: no blast in any profile.
    #[test]
    fn a_self_destruct_naming_a_shockwave_is_its_own_blast_in_the_armada_two_family() {
        let files = [
            ("ship", "classLabel = \"wingman\"\nweapon1 = \"gselfdes\"\nselfDestruct = \"ring\"\n"),
            ("gselfdes", "classLabel = \"selfdestruct\"\nwpnName = \"Self Destruct\"\nspecial = 1\n"),
            ("ring", "classLabel = \"shockwavexplode\"\ndamageBase = 50\nradiusFactor = 1\nrate = 10\n"),
        ];
        let stems: Vec<_> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let map: HashMap<_, _> = files.iter().map(|(name, body)| (format!("{name}.odf"), (*body).to_owned())).collect();
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (db, _) = load_with(profile, &Overrides::default(), &stems, &mut |name, _| map.get(&name.to_ascii_lowercase()).cloned()).unwrap();
            let blast = db.unit(db.key("ship").unwrap()).unwrap().self_destruct_blast.clone();
            assert_eq!(blast.map(|b| b.damage), profile.is_armada2().then(|| Fixed::from_int(50)), "{profile:?}");
        }
    }

    /// A latinum freighter whose load explodes and a mine array have the default `selfDestruct` too.
    #[test]
    fn a_mine_array_and_an_exploding_latinum_freighter_have_the_default_self_destruct() {
        let files = [
            ("mine", "classLabel = \"minearray\"\n"),
            ("nullmine", "classLabel = \"minearray\"\nselfDestruct = \"null\"\n"),
            ("hauler", "classLabel = \"freighter\"\nexplosionUnitsPerLatinum = 0.5\n"),
            ("quiet", "classLabel = \"freighter\"\nexplosionUnitsPerLatinum = 0\n"),
            ("xselfbal", "classLabel = \"fireballexplode\"\nshockwave = \"xselfd\"\n"),
            ("xselfd", "classLabel = \"shockwavexplode\"\ndamageBase = 380\n"),
        ];
        let stems: Vec<_> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let map: HashMap<_, _> = files.iter().map(|(name, body)| (format!("{name}.odf"), (*body).to_owned())).collect();
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (db, _) = load_with(profile, &Overrides::default(), &stems, &mut |name, _| map.get(&name.to_ascii_lowercase()).cloned()).unwrap();
            for (name, explodes) in [("mine", true), ("nullmine", false), ("hauler", true), ("quiet", false)] {
                assert_eq!(db.unit(db.key(name).unwrap()).unwrap().self_destruct_blast.is_some(), explodes, "{profile:?} {name}");
            }
        }
    }

    #[test]
    fn self_destruct_blast_resolves_default_override_and_explicit_null() {
        let files = [
            ("ship", "classLabel = \"wingman\"\nweapon1 = \"gselfdes\"\n"),
            ("override", "classLabel = \"wingman\"\nselfDestruct = \"custom\"\n"),
            ("disabled", "classLabel = \"wingman\"\nweapon1 = \"gselfdes\"\nselfDestruct = \"null\"\n"),
            ("gselfdes", "classLabel = \"selfdestruct\"\nwpnName = \"Self Destruct\"\nspecial = 1\n"),
            ("xselfbal", "classLabel = \"fireballexplode\"\nshockwave = \"xselfd\"\n"),
            ("xselfd", "classLabel = \"shockwavexplode\"\ndamageBase = 380\nradiusFactor = 1\nrate = 60\n"),
            ("custom", "classLabel = \"fireballexplode\"\nshockwave = \"customwave\"\n"),
            ("customwave", "classLabel = \"shockwavexplode\"\ndamageBase = 50\nradiusFactor = 0.5\nrate = 10\n"),
        ];
        let stems: Vec<_> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let map: HashMap<_, _> = files.iter().map(|(name, body)| (format!("{name}.odf"), (*body).to_owned())).collect();
        let (db, warnings) = load_with(Profile::Sta2Classic, &Overrides::default(), &stems, &mut |name, _| map.get(&name.to_ascii_lowercase()).cloned()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let blast = db.unit(db.key("ship").unwrap()).unwrap().self_destruct_blast.clone().unwrap();
        assert_eq!((blast.damage, blast.radius_factor, blast.rate), (Fixed::from_int(380), Fixed::ONE, Fixed::from_int(60)));
        let override_blast = db.unit(db.key("override").unwrap()).unwrap().self_destruct_blast.clone().unwrap();
        assert_eq!((override_blast.damage, override_blast.radius_factor, override_blast.rate), (Fixed::from_int(50), Fixed::from_f64(0.5), Fixed::from_int(10)));
        assert_eq!(db.unit(db.key("disabled").unwrap()).unwrap().self_destruct_blast, None);
    }

    #[test]
    fn a_transwarp_gate_flag_with_the_stock_trailing_semicolon_marks_the_gate() {
        // Stock Armada II's Borg transwarp hub writes `isTranswarpGate = 1;`.
        let files = [
            ("bportal", "classLabel = \"sensor\"\nisTranswarpGate = 1;\n"),
            ("plain", "classLabel = \"sensor\"\nisTranswarpGate = 1\n"),
            ("off", "classLabel = \"sensor\"\nisTranswarpGate = 0;\n"),
            ("notsensor", "classLabel = \"craft\"\nisTranswarpGate = 1;\n"),
        ];
        let stems: Vec<_> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let map: HashMap<_, _> = files.iter().map(|(name, body)| (format!("{name}.odf"), (*body).to_owned())).collect();
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (db, warnings) = load_with(profile, &Overrides::default(), &stems, &mut |name, _| map.get(&name.to_ascii_lowercase()).cloned()).unwrap();
            assert!(warnings.is_empty(), "{profile:?}: {warnings:?}");
            let gate = |n: &str| db.unit(db.key(n).unwrap()).unwrap().is_transwarp_gate;
            assert!(gate("bportal"), "{profile:?}");
            assert!(gate("plain"), "{profile:?}");
            assert!(!gate("off"), "{profile:?}");
            assert!(!gate("notsensor"), "{profile:?}: only a sensor array is a gate");
        }
    }

    /// #1783: a craft whose definitions never set `fireball` dies with the engine's default explosion in every game
    /// profile; an authored name or `null` is kept, and Native content gets none. Invented values.
    #[test]
    fn a_craft_without_fireball_takes_the_engines_default_explosion() {
        let default_body = "classLabel = \"fireballexplode\"\nexplSound = \"bang.wav\"\nlength = 1.5\n".to_owned();
        let files = [
            ("ship".to_owned(), "classLabel = \"wingman\"\n".to_owned()),
            ("child".to_owned(), "#include \"ship.odf\"\nunitName = \"Child\"\n".to_owned()),
            ("pod".to_owned(), "classLabel = \"pod\"\n".to_owned()),
            ("authored".to_owned(), "classLabel = \"wingman\"\nfireball = \"own\"\n".to_owned()),
            ("silent".to_owned(), "classLabel = \"wingman\"\nfireball = \"null\"\n".to_owned()),
            ("rock".to_owned(), "classLabel = \"asteroid\"\n".to_owned()),
            ("world".to_owned(), "classLabel = \"planet\"\n".to_owned()),
            ("own".to_owned(), "classLabel = \"fireballexplode\"\nlength = 2.5\n".to_owned()),
            (DEFAULT_FIREBALL.to_owned(), default_body),
        ];
        let stems: Vec<_> = files.iter().map(|(name, _)| name.clone()).collect();
        let map: HashMap<_, _> = files.iter().map(|(name, body)| (format!("{name}.odf"), body.clone())).collect();
        let explosion = |db: &ContentDb, unit: &str| db.key(unit).and_then(|key| db.unit(key)).and_then(|u| db.explosion_of(u)).map(|x| x.name.clone());
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (db, warnings) = load_with(profile, &Overrides::default(), &stems, &mut |name, _| map.get(&name.to_ascii_lowercase()).cloned()).unwrap();
            // Armada I has neither the asteroid nor the planet class: those two files create no object there.
            assert!(warnings.iter().all(|w| profile == Profile::Sta1Classic && w.message.contains("does not exist in Armada I")), "{profile:?}: {warnings:?}");
            // Before: no definition, so no death explosion and no death sound.
            for unit in ["ship", "child", "pod"] {
                assert_eq!(explosion(&db, unit).as_deref(), Some(DEFAULT_FIREBALL), "{profile:?} {unit}");
            }
            let ship = db.unit(db.key("ship").unwrap()).unwrap();
            assert_eq!(ship.sounds.explode.as_deref(), Some("bang.wav"), "{profile:?}");
            assert_eq!(explosion(&db, "authored").as_deref(), Some("own"), "{profile:?}");
            assert_eq!(explosion(&db, "silent"), None, "{profile:?}");
            assert_eq!(explosion(&db, "rock"), None, "{profile:?}: not a craft");
            let planet = explosion(&db, "world");
            assert_eq!(planet.as_deref(), profile.is_armada2().then_some(DEFAULT_FIREBALL), "{profile:?}");
        }
        let (db, warnings) = load_with(Profile::Native, &Overrides::default(), &stems, &mut |name, _| map.get(&name.to_ascii_lowercase()).cloned()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(explosion(&db, "ship"), None);
        // An install or mod without the default definition: no explosion, no warning.
        let bare: HashMap<_, _> = map.iter().filter(|(name, _)| !name.starts_with(DEFAULT_FIREBALL)).map(|(n, b)| (n.clone(), b.clone())).collect();
        let bare_stems: Vec<_> = stems.iter().filter(|s| *s != DEFAULT_FIREBALL).cloned().collect();
        let (db, warnings) = load_with(Profile::Sta2Classic, &Overrides::default(), &bare_stems, &mut |name, _| bare.get(&name.to_ascii_lowercase()).cloned()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(explosion(&db, "ship"), None);
    }

    #[test]
    fn a_self_destruct_shockwave_without_radius_factor_or_rate_takes_the_engine_defaults() {
        let files = [
            ("ship", "classLabel = \"wingman\"\nselfDestruct = \"boom\"\n"),
            ("boom", "classLabel = \"fireballexplode\"\nshockwave = \"wave\"\n"),
            ("wave", "classLabel = \"shockwavexplode\"\ndamageBase = 50\n"),
        ];
        let stems: Vec<_> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let map: HashMap<_, _> = files.iter().map(|(name, body)| (format!("{name}.odf"), (*body).to_owned())).collect();
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (db, warnings) = load_with(profile, &Overrides::default(), &stems, &mut |name, _| map.get(&name.to_ascii_lowercase()).cloned()).unwrap();
            assert!(warnings.is_empty(), "{profile:?}: {warnings:?}");
            let blast = db.unit(db.key("ship").unwrap()).unwrap().self_destruct_blast.clone();
            // Before: an absent key read as zero, so the unit had no blast at all.
            assert_eq!(blast.map(|b| (b.damage, b.radius_factor, b.rate)), Some((Fixed::from_int(50), Fixed::from_int(4), Fixed::from_int(10))), "{profile:?}");
        }
    }

    /// A shockwave's damage and crew keys may carry rows per target class, in every game with rings; they enter the
    /// content digest, and a shockwave without rows keeps its plain rule. Before: the rows were dropped.
    #[test]
    fn a_shockwave_keeps_its_rows_per_target_class() {
        let load = |profile, extra: &str| {
            let files = [
                ("ship", "classLabel = \"wingman\"\nselfDestruct = \"boom\"\n".to_owned()),
                ("boom", "classLabel = \"fireballexplode\"\nshockwave = \"wave\"\n".to_owned()),
                ("wave", format!("classLabel = \"shockwavexplode\"\ndamageBase = 50\n{extra}")),
            ];
            let stems: Vec<_> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
            let map: HashMap<_, _> = files.iter().map(|(name, body)| (format!("{name}.odf"), body.clone())).collect();
            load_with(profile, &Overrides::default(), &stems, &mut |name, _| map.get(&name.to_ascii_lowercase()).cloned()).unwrap().0
        };
        let blast = |db: &ContentDb| db.unit(db.key("ship").unwrap()).unwrap().self_destruct_blast.clone().unwrap();
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let plain = load(profile, "damageVariance = 3\n");
            assert_eq!(blast(&plain).rows, None, "{profile:?}");
            let rows = load(profile, "\"soft\" 80\ndamageVariance = 3\n\"soft\" 7\nhullCrewModifier = 1\n\"soft\" 2\n");
            let blast = blast(&rows);
            let (damage, variance, crew) = blast.against("soft.odf");
            assert_eq!((damage, variance, crew.hull), (Fixed::from_int(80), Fixed::from_int(7), Fixed::from_int(2)), "{profile:?}");
            let (damage, variance, crew) = blast.against("other.odf");
            assert_eq!((damage, variance, crew.hull), (Fixed::from_int(50), Fixed::from_int(3), Fixed::ONE), "{profile:?}");
            let without = load(profile, "damageVariance = 3\nhullCrewModifier = 1\n");
            assert_ne!(rows.digest(), without.digest(), "{profile:?}: the rows are digested");
        }
    }

    /// `backwardAccel` is kept where the unit's `brake_accel` is on (the Fleet Operations
    /// family) and cleared elsewhere, where the original never uses it. Invented values.
    #[test]
    fn backward_accel_follows_brake_accel() {
        let files = [
            ("ship", "classLabel = \"wingman\"\nphysicsFile = \"ship_phys\"\n"),
            ("ship_phys", "impulseSpeed = 50\ncombatSpeed = 40\nforwardAccel = 0.5\nbackwardAccel = 6\n"),
            ("plain", "classLabel = \"wingman\"\nphysicsFile = \"plain_phys\"\n"),
            ("plain_phys", "impulseSpeed = 50\ncombatSpeed = 40\nforwardAccel = 0.5\n"),
            ("stopless", "classLabel = \"wingman\"\nphysicsFile = \"stopless_phys\"\n"),
            ("stopless_phys", "impulseSpeed = 50\ncombatSpeed = 40\nforwardAccel = 0.5\nbackwardAccel = 0\n"),
        ];
        let stems: Vec<_> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let map: HashMap<_, _> = files.iter().map(|(name, body)| (format!("{name}.odf"), (*body).to_owned())).collect();
        for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (db, _) = load_with(profile, &Overrides::default(), &stems, &mut |name, _| map.get(&name.to_ascii_lowercase()).cloned()).unwrap();
            let on = profile.features().brake_accel;
            assert_eq!(on, matches!(profile, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4), "{profile:?}");
            let got = db.unit(db.key("ship").unwrap()).unwrap().movement;
            assert_eq!(got.backward_accel, on.then(|| Fixed::from_int(6)), "{profile:?}");
            assert_eq!(got.brake_accel, on, "{profile:?}");
            assert_eq!(db.unit(db.key("plain").unwrap()).unwrap().movement.backward_accel, None, "{profile:?}");
            // An explicit zero is a value where the hooks read it, not an absent key.
            assert_eq!(db.unit(db.key("stopless").unwrap()).unwrap().movement.backward_accel, on.then_some(Fixed::ZERO), "{profile:?}");
        }
    }

    /// #1765: an Armada I weapon with `restrictFireArc` fires inside the fixed bow wedge and
    /// ignores `fireArc`; the Armada II family keeps `fireArc`. Both apply a restricted arc
    /// with the A2X arc switch off, as the engines do. Invented values.
    #[test]
    fn armada_one_restricted_weapons_take_the_fixed_bow_wedge() {
        let files = [
            ("ship", "classLabel = \"wingman\"\nweapon1 = \"pulse\"\nweaponHardPoints1 = \"hp01\"\nweapon2 = \"wide\"\nweaponHardPoints2 = \"hp02\"\nweapon3 = \"free\"\nweaponHardPoints3 = \"hp03\"\n"),
            ("pulse", "classLabel = \"cannon\"\nwpnName = \"P\"\nrestrictFireArc = 1\n"),
            ("wide", "classLabel = \"cannon\"\nwpnName = \"W\"\nrestrictFireArc = 1\nfireArc = 1.5\n"),
            ("free", "classLabel = \"cannon\"\nwpnName = \"F\"\n"),
        ];
        let stems: Vec<_> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let map: HashMap<_, _> = files.iter().map(|(name, body)| (format!("{name}.odf"), (*body).to_owned())).collect();
        // The threshold's exact bits: 1 / sqrt(1 + 0.58^2) in Q32.32.
        let pinned = crate::weapon::a1_restricted_arc().min_dot;
        assert_eq!(pinned.to_bits(), 3715280668);
        let wedge = pinned.to_f32() as f64;
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (db, _) = load_with(profile, &Overrides::default(), &stems, &mut |name, _| map.get(&name.to_ascii_lowercase()).cloned()).unwrap();
            let ship = db.unit(db.key("ship").unwrap()).unwrap();
            let arcs: Vec<_> = ship.hardpoints.iter().map(|h| h.arc.map(|a| a.min_dot.to_f32() as f64)).collect();
            let enabled: Vec<_> = ship.hardpoints.iter().map(|h| db.legacy_fire_arcs(ship, db.weapon(h.weapon.key).unwrap())).collect();
            if profile == Profile::Sta1Classic {
                assert!((arcs[0].unwrap() - wedge).abs() < 1e-4 && (arcs[1].unwrap() - wedge).abs() < 1e-4, "{arcs:?}");
                assert_eq!(arcs[2], None);
                assert_eq!(enabled, [true, true, false]);
            } else {
                // No `fireArc`: the engines' fixed default half-width.
                assert!((arcs[0].unwrap() - crate::weapon::A2_FIRE_ARC_DEFAULT.cos()).abs() < 1e-4, "{profile:?}");
                assert!((arcs[1].unwrap() - 1.5f64.cos()).abs() < 1e-4, "{profile:?}");
                assert_eq!(enabled, [true, true, false], "{profile:?}");
            }
        }
    }

    /// The Armada II family (#1770, #1793): a restricted weapon with no `fireArc` takes the
    /// engines' fixed default half-width; zero, a negative value or a word gives an arc no
    /// target passes; no `restrictFireArc` fires all round. Native keeps its open arc for
    /// the first three. Invented values.
    #[test]
    fn armada_two_fire_arc_defaults_and_closed_arcs() {
        let files = [
            ("ship", "classLabel = \"craft\"\nweapon1 = \"bare\"\nweaponHardPoints1 = \"hp01\"\nweapon2 = \"zero\"\nweaponHardPoints2 = \"hp02\"\nweapon3 = \"word\"\nweaponHardPoints3 = \"hp03\"\nweapon4 = \"free\"\nweaponHardPoints4 = \"hp04\"\n\
                weapon5 = \"round\"\nweaponHardPoints5 = \"hp05\"\n"),
            ("bare", "classLabel = \"cannon\"\nwpnName = \"B\"\nrestrictFireArc = 1\n"),
            ("zero", "classLabel = \"cannon\"\nwpnName = \"Z\"\nrestrictFireArc = 1\nfireArc = 0\n"),
            ("word", "classLabel = \"cannon\"\nwpnName = \"W\"\nrestrictFireArc = 1\nfireArc = wide\n"),
            ("free", "classLabel = \"cannon\"\nwpnName = \"F\"\nfireArc = 0.2\n"),
            ("round", "classLabel = \"cannon\"\nwpnName = \"R\"\nrestrictFireArc = 1\nfireArc = 3.2\n"),
        ];
        let stems: Vec<_> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let map: HashMap<_, _> = files.iter().map(|(name, body)| (format!("{name}.odf"), (*body).to_owned())).collect();
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            let (db, _) = load_with(profile, &Overrides::default(), &stems, &mut |name, _| map.get(&name.to_ascii_lowercase()).cloned()).unwrap();
            let ship = db.unit(db.key("ship").unwrap()).unwrap();
            let arcs: Vec<_> = ship.hardpoints.iter().map(|h| h.arc).collect();
            // The weapon has the arc itself, for a craft that gains it in play.
            let own: Vec<_> = ship.hardpoints.iter().map(|h| db.weapon(h.weapon.key).unwrap().arc).collect();
            assert_eq!(own, arcs, "{profile:?}");
            if profile == Profile::Native {
                assert_eq!(arcs[..4], [None, None, None, None]);
                continue;
            }
            let default = arcs[0].expect("default arc");
            assert!((default.min_dot.to_f32() as f64 - 0.58f64.cos()).abs() < 1e-4, "{profile:?}");
            assert_eq!(arcs[1], Some(crate::weapon::CLOSED_ARC), "{profile:?}");
            assert_eq!(arcs[2], Some(crate::weapon::CLOSED_ARC), "{profile:?}");
            assert_eq!(arcs[3], None, "{profile:?}");
            // Above pi every angle passes the strict test, a target dead astern included.
            assert_eq!(arcs[4], Some(crate::weapon::OPEN_ARC), "{profile:?}");
        }
    }

    /// Armada II engine profiles look up a Borg craft's `combatPhysicsFile` for set 1 and
    /// digest the control class and Borg keys; other profiles keep the smooth default and
    /// their digest. Invented values.
    #[test]
    fn borg_keys_and_combat_file_per_profile() {
        let files = [
            ("rotor", "classLabel = \"wingman\"\nphysicsFile = \"rotor_phys\"\n"),
            ("rotor_phys", "impulseSpeed = 50\ncombatSpeed = 40\nphysics = \"Borg\"\nrotationStiffness = 2\nmaxRotationSpeed = 0.5\n\
                rotationAcceleration = 1\nbraccelControlStiffness = 2\nfrontBackInertia = 3\ntooSlowToTurn = 4\ncombatPhysicsFile = \"rotor_fight\"\n"),
            ("rotor_fight", "frontBackInertia = 12\nrotationStiffness = 6\n"),
        ];
        let stems: Vec<_> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let load = |profile, files: &[(&str, &str)]| {
            let map: HashMap<_, _> = files.iter().map(|(name, body)| (format!("{name}.odf"), (*body).to_owned())).collect();
            load_with(profile, &Overrides::default(), &stems, &mut |name, _| map.get(&name.to_ascii_lowercase()).cloned()).unwrap()
        };
        for profile in Profile::ALL {
            let (db, warnings) = load(profile, &files);
            let m = db.unit(db.key("rotor").unwrap()).unwrap().movement;
            let mut smooth = files;
            smooth[1].1 = "impulseSpeed = 50\ncombatSpeed = 40\nphysics = \"smooth\"\n";
            let (plain, _) = load(profile, &smooth);
            if profile.is_armada2() {
                assert!(warnings.is_empty(), "{profile:?} {warnings:?}");
                assert_eq!(m.control, crate::FlightControl::Borg, "{profile:?}");
                let b = m.borg.unwrap();
                assert_eq!((b.sets[0].front_back_inertia, b.sets[1].front_back_inertia), (Fixed::from_int(3), Fixed::from_int(12)), "{profile:?}");
                assert_eq!(b.rotation_stiffness, Fixed::from_int(6), "{profile:?}");
                assert_ne!(db.hash(), plain.hash(), "{profile:?}");
            } else {
                assert_eq!((m.control, m.borg), (crate::FlightControl::Smooth, None), "{profile:?}");
            }
        }
    }

    const FIXTURES: &[(&str, &str)] = &[
        (
            "fcruiser",
            "[GameObjectClass]\nclassLabel = \"wingman\"\nunitName = \"Cruiser Class\"\nrace = \"unitedfederation\"\nbasename = \"fed_cruiser\"\nScaleSOD = 1.5\n\
             physicsFile = \"smooth_100.odf\"\nmaxHealth = 4000\nmaxShields = 2000\nshieldRate = 3.0\ncrewCost = 250\nrangeScan = 900\n\
             weapon1 = \"fphaser\"\nweaponHardPoints1 = \"hp01\" \"hp02\"\nweapon2 = \"fcloak\"\nweaponHardPoints2 = \"root\"\nweapon3 = \"ghost\"\nweaponHardPoints3 = \"hp03\"\n\
             dilithiumCost = 600\nlatinumCost = 100\nbiomatterCost = 5\nbuildTime = 30\nofficerCost = 4\n\
             maxSpecialEnergy = 500\nspecialEnergyRate = 10\neventSelect = \"CruiserSelect\"\neventAcknowledge = \"CruiserAck\"\nfireball = \"x_large_explosion\"\n",
        ),
        ("smooth_100", "impulseSpeed = 140.0\ncombatSpeed = 140\nphysics = \"smooth\"\nforwardAccel = 2;\nturnOmega = 1.2f\nturnAlpha = 0.8\nturnOmegaFractionAtRest = 0.3\n"),
        (
            "fyard",
            "[GameObjectClass]\nclassLabel = \"shipyard\"\nunitName = \"Yard\"\nmaxHealth = 9000\nbuilditem1 = \"fcruiser\"\nbuilditem2 = \"fcruiser.odf\"\nbuilditem3 = \"fnothing\"\nbuilditem4 = \"NULL\"\n",
        ),
        (
            "fminer",
            "[GameObjectClass]\nclassLabel = \"freighter\"\nunitName = \"Miner\"\nmaxdilithium = 300\nminingRate = 20\ndilithiumTransferRate = 30\nmaxHealth = oops\n",
        ),
        ("moon", "[GameObjectClass]\nclassLabel = \"latinum\"\nunitName = \"Latinum\"\nresource = \"latinum\"\n"),
        ("cloakless", "[GameObjectClass]\nclassLabel = \"wingman\"\nphysicsFile = \"missing_phys.odf\"\n#include \"nowhere.odf\"\n"),
        (
            "fphaser",
            "[WeaponClass]\nclassLabel = \"cannon\"\nwpnName = \"Phaser\"\nordName = \"fphaser_ord\"\nrange = 600\nshotDelay = 1.5\nrestrictFireArc = 1\nfireArc = 1.5707963\nfireSound = \"phaser.wav\"\n",
        ),
        ("fphaser_ord", "[OrdnanceClass]\nclassLabel = \"phaser\"\ndamageBase = 12.5\nshotSpeed = 1e6\nlifespan = 0.5\nshotGeometry = \"phaser_beam\"\n"),
        (
            "fcloak",
            "[WeaponClass]\nclassLabel = \"cloakingdeviceimp\"\nwpnName = \"Cloak\"\neffectTimer = 2.0f\nenergyDrainRate = 15\nspecialEnergyCost = 50\ndisableWeapons = 0\ndecloakOnHit = 1\n",
        ),
        (
            "ftorp",
            "[WeaponClass]\nclassLabel = \"launcher\"\nwpnName = \"Torpedo\"\nordName = \"ftorp_ord\"\nrange = 900\nshotDelay = 3\nfireSound = \"torp.wav\"\n",
        ),
        ("ftorp_ord", "classLabel = \"photontorpedo\"\ndamageBase = 60\nshotSpeed = 400\n"),
        ("fpd", "classLabel = \"pointdefenselaser\"\nwpnName = \"PD\"\nrange = 250\nshotDelay = 0.25\n"),
        ("race_fed", "classLabel = \"race\"\n"),
    ];

    fn stems() -> Vec<String> {
        FIXTURES.iter().map(|(n, _)| (*n).to_owned()).collect()
    }

    fn fixture_db() -> (ContentDb, Vec<Warning>) {
        let map: HashMap<String, &str> = FIXTURES.iter().map(|(n, t)| (format!("{n}.odf"), *t)).collect();
        load_with(Profile::Fo4, &Overrides::default(), &stems(), &mut |n, v| {
            let n = if n.ends_with(".odf") { n.to_owned() } else { format!("{n}.odf") };
            if v == 0 { map.get(&n.to_ascii_lowercase()).map(|t| (*t).to_owned()) } else { None }
        })
        .unwrap()
    }

    fn near(a: Fixed, b: f64) -> bool {
        (a.to_f32() as f64 - b).abs() < 1e-4
    }

    #[test]
    fn free_unit_station_resolves_resource_mask_without_orbital_multiplier() {
        let files = [
            ("station.odf", "classLabel = \"mining\"\nunitName = \"Station\"\nfreighterName = \"freighter\"\nresourcesCanHandle = \"metal\"\nminingMultiplier = 2\n"),
            ("freighter.odf", "classLabel = \"freighter\"\nunitName = \"Freighter\"\n"),
        ];
        let load = |profile| load_with(profile, &Overrides::default(), &["station".into(), "freighter".into()], &mut |name, _| {
            files.iter().find(|(file, _)| *file == name).map(|(_, text)| (*text).to_owned())
        }).unwrap().0;
        let db = load(Profile::Fo4);
        let station = db.unit(db.key("station").unwrap()).unwrap();
        assert_eq!(station.free_unit.as_deref(), Some("freighter"));
        assert_eq!(station.station_mining.unwrap().multiplier, None);
        assert_eq!(station.station_mining.unwrap().can_handle, Some([false, false, true, false]));
        // Armada I has no such key.
        let db = load(Profile::Sta1Classic);
        let station = db.unit(db.key("station").unwrap()).unwrap();
        assert_eq!(station.free_unit.as_deref(), Some("freighter"));
        assert_eq!(station.station_mining, None);
    }

    #[test]
    fn armada2_family_freighters_mine_only_the_resources_they_name() {
        // Pin the separate node key because Armada I looks up its first matching prefix.
        let ship = "classLabel = \"freighter\"\nunitName = \"Prospector\"\nresource = \"dilithium\"\nmaxdilithium = 150\nmaxmetal = 75\n";
        let authored = format!("{ship}resourcesCanHandle = \"DILITHIUM\" \"tritan\"\n");
        let load = |profile, text: &str| {
            load_with(profile, &Overrides::default(), &["prospector".into()], &mut |name, _| {
                (name == "prospector.odf").then(|| text.to_owned())
            }).unwrap().0
        };
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let named = load(profile, &authored);
            let fallback = load(profile, ship);
            let miner = named.unit(named.key("prospector").unwrap()).unwrap();
            // `tritan` names no resource in any engine: only the dilithium is handled.
            assert_eq!(miner.mining_resources, Some([true, false, false, false]), "{profile:?}");
            assert!(miner.can_mine_resource(crate::resources::DILITHIUM), "{profile:?}");
            assert!(!miner.can_mine_resource(crate::resources::LATINUM), "{profile:?}");
            assert!(!miner.can_mine_resource(crate::resources::METAL), "{profile:?}: it has a hold for metal and does not name it");
            let miner = fallback.unit(fallback.key("prospector").unwrap()).unwrap();
            assert!(miner.can_mine_resource(crate::resources::METAL), "{profile:?}");
            assert_ne!(named.hash(), fallback.hash(), "{profile:?}");
        }
        for profile in [Profile::Native, Profile::Sta1Classic] {
            let authored = load(profile, &authored);
            assert_eq!(authored.unit(authored.key("prospector").unwrap()).unwrap().mining_resources, None);
            assert_eq!(authored.hash(), load(profile, ship).hash());
        }
    }

    #[test]
    fn armada2_family_freighters_carry_only_what_they_have_a_hold_for() {
        // No dilithium hold, a biomatter hold and a rate of its own (invented values).
        let text = "classLabel = \"freighter\"\nunitName = \"Hauler\"\nmaxdilithium = 0\nmaxbiomatter = 30\nminingRate = 44\n";
        let load = |profile| {
            let db = load_with(profile, &Overrides::default(), &["hauler".into()], &mut |name, _| {
                (name == "hauler.odf").then(|| text.to_owned())
            }).unwrap().0;
            db.unit(db.key("hauler").unwrap()).unwrap().clone()
        };
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let d = load(profile);
            assert_eq!(d.holds, Some([Fixed::ZERO, Fixed::ZERO, Fixed::ZERO, Fixed::from_int(30)]), "{profile:?}");
            assert!(!d.can_mine_resource(crate::resources::DILITHIUM), "{profile:?}");
            assert!(!d.can_mine_resource(crate::resources::LATINUM), "{profile:?}");
            assert!(d.can_mine_resource(crate::resources::BIOMATTER), "{profile:?}");
            // The freighter class reads no rate: the node's applies.
            assert_eq!(d.mining_rate, Fixed::ZERO, "{profile:?}");
        }
        // Armada I and Native keep STA64's hold default; only Native keeps the freighter's own
        // rate (Armada I has no `miningRate`).
        for profile in [Profile::Native, Profile::Sta1Classic] {
            let d = load(profile);
            assert_eq!(d.holds, None, "{profile:?}");
            assert!(d.can_mine_resource(crate::resources::DILITHIUM), "{profile:?}");
            let own = if profile == Profile::Native { Fixed::from_int(44) } else { Fixed::ZERO };
            assert_eq!(d.mining_rate, own, "{profile:?}");
        }
    }

    #[test]
    fn transfer_classes_and_resources_follow_the_engine() {
        let files = [
            ("port.odf", "classLabel = \"starbase\"\ndilithiumTransferRate = 17\n"),
            ("refinery.odf", "classLabel = \"mining\"\nmetalTransferRate = 19\n"),
            ("closed.odf", "classLabel = \"mining\"\ndilithiumTransferRate = 0\n"),
        ];
        let read = |name: &str, _| files.iter().find(|(f, _)| *f == name).map(|(_, text)| (*text).to_owned());
        for profile in Profile::ALL {
            let (db, _) = load_with(profile, &Overrides::default(), &["port".into(), "refinery".into(), "closed".into()], &mut { read }).unwrap();
            let rates = |name| db.unit(db.key(name).unwrap()).unwrap().freight_transfer;
            assert_eq!(rates("closed").unwrap()[0], Fixed::ZERO);
            let mining = rates("refinery").unwrap();
            if profile == Profile::Sta1Classic {
                assert!(rates("port").is_none());
                assert!(mining[0] > Fixed::ZERO);
                assert_eq!(mining[crate::resources::METAL], Fixed::ZERO);
            } else {
                assert_eq!(rates("port").unwrap()[0], Fixed::from_int(17));
                assert_eq!(mining[crate::resources::METAL], Fixed::from_int(19));
            }
        }
    }

    #[test]
    fn crew_and_officers_have_transfer_rates_of_their_own_in_the_armada_two_family() {
        let files = [
            ("port.odf", "classLabel = \"mining\"\ncrewTransferRate = 3\nofficerTransferRate = 0.5\n"),
            ("quay.odf", "classLabel = \"trading_station\"\n"),
        ];
        let read = |name: &str, _| files.iter().find(|(f, _)| *f == name).map(|(_, text)| (*text).to_owned());
        for profile in Profile::ALL {
            let (db, _) = load_with(profile, &Overrides::default(), &["port".into(), "quay".into()], &mut { read }).unwrap();
            let rates = |name| db.key(name).map(|key| db.unit(key).unwrap().personnel_transfer);
            let port = if profile.is_armada2() { [Fixed::from_int(3), Fixed::from_f64(0.5)] } else { [Fixed::ZERO; 2] };
            // Armada I has no trading station class: the file makes no object there.
            let quay = (profile != Profile::Sta1Classic).then_some([Fixed::ZERO; 2]);
            assert_eq!((rates("port"), rates("quay")), (Some(port), quay), "{profile:?}");
        }
    }

    #[test]
    fn only_the_armada_two_yards_read_always_recompute_rally_point() {
        let of = |class: &str| format!("classLabel = \"{class}\"\nalwaysRecomputeRallyPoint = 1\n");
        let files = [("yard.odf", of("shipyard")), ("base.odf", of("starbase")), ("market.odf", of("trading_station")), ("plain.odf", "classLabel = \"shipyard\"\n".into())];
        let read = |name: &str, _| files.iter().find(|(f, _)| *f == name).map(|(_, text): &(&str, String)| text.clone());
        for profile in Profile::ALL {
            let names = ["yard", "base", "market", "plain"];
            let (db, _) = load_with(profile, &Overrides::default(), &names.map(String::from), &mut { read }).unwrap();
            // A class the game does not have makes no object (the trading station in Armada I): no flag either.
            let read = names.map(|name| db.key(name).is_some_and(|key| db.unit(key).unwrap().always_recompute_rally));
            assert_eq!(read, [profile.is_armada2(), profile.is_armada2(), false, false], "{profile:?}");
        }
    }

    #[test]
    fn short_tritan_and_supply_spellings_are_read_by_no_profile() {
        // No engine or hook composes a resource key from these words, so the keys stay unread and
        // the word names no resource (read from the executables and hooks, static).
        let files = [
            ("races.odf", "numberOfRaces = 1\nrace0 = \"test\"\n"),
            ("test.odf", "name = \"test\"\nnormalTritan = 2\nnormalSupply = 4\nlotsTritan = 6\nlotsSupply = 9\n"),
            ("miner.odf", "classLabel = \"freighter\"\ntritanCost = 13\nsupplyCost = 3\nmaxTritan = 40\nmaxSupply = 7\n"),
            ("dock.odf", "classLabel = \"mining\"\nfreighterName = \"miner\"\nresourcesCanHandle = \"tritan\"\ntritanTransferRate = 30\n"),
            ("moon.odf", "classLabel = \"scrap\"\nresource = \"deposit\"\n"),
            ("deposit.odf", "amtTritan = 1200\namtSupply = 600\nisInfinite = 1\n"),
        ];
        let read = |name: &str, _| files.iter().find(|(f, _)| *f == name).map(|(_, text)| (*text).to_owned());
        for profile in [Profile::Native, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (db, warnings) = load_with(profile, &Overrides::default(), &["miner".into(), "dock".into(), "moon".into()], &mut { read }).unwrap();
            let (races, _) = crate::Races::load_with_profile(profile, &mut { read });
            let race = races.get("test").unwrap();
            assert_eq!((race.stock, race.lots_stock), ([0; 4], [0; 4]), "{profile:?}");
            let def = |name| db.unit(db.key(name).unwrap()).unwrap();
            assert!(def("miner").build.cost.is_empty(), "{profile:?}");
            assert_eq!((def("miner").max_latinum, def("miner").max_biomatter), (None, None), "{profile:?}");
            assert!(def("dock").freight_transfer.is_none_or(|rates| rates[1] == Fixed::ZERO), "{profile:?}");
            assert!(def("dock").station_mining.and_then(|m| m.can_handle).is_none_or(|mask| mask == [false; 4]), "{profile:?}");
            assert!(warnings.iter().any(|w| w.file == "dock.odf" && w.message.contains("tritan")), "{profile:?}: {warnings:?}");
            assert_eq!(def("moon").resource, Some(0), "{profile:?}");
            assert!(def("moon").node_income.is_none_or(|n| n.amounts[1].is_none() && n.amounts[3].is_none()), "{profile:?}");
        }
    }

    /// Armada I reads none of the Armada II node keys: a `resource` naming a node ODF with
    /// `isInfinite` and the trickle keys gives no node income there (read from the executable,
    /// static); the Armada II family reads them.
    #[test]
    fn armada_one_reads_no_node_income_keys() {
        let files = [
            ("moon.odf", "classLabel = \"scrap\"\nresource = \"deposit\"\n"),
            ("deposit.odf", "amtDilithium = 1200\nisInfinite = 1\ntrickleAmount = 5\ntrickleMiningRateFraction = 0.5\nminingRate = 3\n"),
        ];
        let read = |name: &str, _| files.iter().find(|(f, _)| *f == name).map(|(_, text)| (*text).to_owned());
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo4] {
            let (db, _) = load_with(profile, &Overrides::default(), &["moon".into()], &mut { read }).unwrap();
            let income = db.unit(db.key("moon").unwrap()).unwrap().node_income;
            if profile == Profile::Sta1Classic {
                assert_eq!(income, None);
            } else {
                assert_eq!(income.and_then(|n| n.infinite), Some(true), "{profile:?}");
            }
        }
        // #1763: the Armada I compatibility feature reads none of them either.
        let mut global = Overrides::default();
        global.insert("a1_compat", true);
        let (db, _) = load_with(Profile::Sta2Classic, &global, &["moon".into()], &mut { read }).unwrap();
        assert_eq!(db.unit(db.key("moon").unwrap()).unwrap().node_income, None);
    }

    #[test]
    fn explosion_sound_comes_from_the_fireball_odf() {
        let files = [
            ("ship.odf", "classLabel = \"wingman\"\nunitName = \"Ship\"\nfireball = \"boom\"\n"),
            ("quiet.odf", "classLabel = \"wingman\"\nunitName = \"Quiet\"\nfireball = \"silent\"\n"),
            ("lost.odf", "classLabel = \"wingman\"\nunitName = \"Lost\"\nfireball = \"nowhere\"\n"),
            ("boom.odf", "classLabel = \"fireballexplode\"\nexplSound = \"big_bang.wav\"\n"),
            ("silent.odf", "classLabel = \"fireballexplode\"\n"),
        ];
        let stems: Vec<String> = ["ship", "quiet", "lost"].map(String::from).to_vec();
        let (db, warnings) = load_with(Profile::Fo4, &Overrides::default(), &stems, &mut |name, _| {
            files.iter().find(|(file, _)| file.eq_ignore_ascii_case(name)).map(|(_, text)| (*text).to_owned())
        }).unwrap();
        let explode = |n: &str| db.unit(db.key(n).unwrap()).unwrap().sounds.explode.clone();
        assert_eq!(explode("ship").as_deref(), Some("big_bang.wav"));
        assert_eq!(explode("quiet"), None);
        assert_eq!(explode("lost"), None);
        assert!(warnings.iter().any(|w| w.file == "lost.odf" && w.message.contains("fireball") && w.message.contains("nowhere.odf")), "{warnings:?}");
    }

    /// #1787: the build-button availability keys and `requiredAlliedRace` are read where the Dominion War
    /// hook reads them (Fo3, Native), through `#include`, with empty and unknown slots kept in place.
    #[test]
    fn build_availability_keys_are_read_by_the_dominion_war_rule_only() {
        let files = [
            ("frame.odf", "buildItem2Availability = 2\n"),
            ("dock.odf", "#include \"frame.odf\"\nclassLabel = \"starbase\"\nbuildItem0 = \"zapper\"\nbuildItem1 = \"NULL\"\nbuildItem1Availability = 2\n\
                buildItem2 = \"hauler\"\nbuildItem3 = \"phantom\"\nbuildItem4 = \"zapper\"\nbuildItem4Availability = -1\n\
                buildItem4AvailabilityParent = 4\nbuildItem5 = \"hauler\"\nbuildItem5Availability = 8\nbuildItem5AvailabilityParent = 3\n"),
            ("zapper.odf", "classLabel = \"wingman\"\nrace = \"hivefolk\"\nrequiredAlliedRace = \"Starfarers\"\nbuildableByOwnerRaceOnly = 1\n"),
            ("hauler.odf", "classLabel = \"wingman\"\nrace = \"hivefolk\"\n"),
            ("plain.odf", "classLabel = \"starbase\"\nbuildItem0 = \"zapper\"\n"),
        ];
        let stems: Vec<String> = ["dock", "zapper", "hauler", "plain"].map(String::from).to_vec();
        for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (db, warnings) = load_with(profile, &Overrides::default(), &stems, &mut |name, _| {
                files.iter().find(|(file, _)| file.eq_ignore_ascii_case(name)).map(|(_, text)| (*text).to_owned())
            }).unwrap();
            let def = |n: &str| db.unit(db.key(n).unwrap()).unwrap();
            let reads = matches!(profile, Profile::Fo3 | Profile::Native);
            let slots = &def("dock").build.availability;
            assert!(def("plain").build.availability.is_empty(), "{profile:?}: no key set");
            assert_eq!(def("zapper").buildable_by_owner_race_only, reads, "{profile:?}");
            assert!(!def("hauler").buildable_by_owner_race_only);
            let written = if profile == Profile::Native { "starfarers" } else { "Starfarers" };
            assert_eq!(def("zapper").required_allied_race.as_deref(), reads.then_some(written), "{profile:?}");
            let crashes = warnings.iter().filter(|w| w.file == "dock.odf" && w.message.contains("crashes")).count();
            if !reads {
                assert!(slots.is_empty(), "{profile:?}");
                assert_eq!(crashes, 0, "{profile:?}");
                continue;
            }
            assert_eq!(slots.len(), crate::build_availability::SLOTS, "{profile:?}");
            let items: Vec<Option<&str>> = slots.iter().take(6).map(|s| s.item.as_ref().map(|i| i.odf.as_str())).collect();
            assert_eq!(items, vec![Some("zapper"), None, Some("hauler"), None, Some("zapper"), Some("hauler")], "{profile:?}");
            assert_eq!((slots[2].flags, slots[2].parent), (2, 2), "{profile:?}: from the include");
            assert_eq!((slots[0].flags, slots[0].parent), (0, 0), "{profile:?}: defaults");
            // -1 on its own slot, and a test on the unknown item's slot: both crash the original. A flag on
            // the empty slot itself has no button to evaluate.
            assert_eq!(crashes, 2, "{profile:?}: {warnings:?}");
            assert_eq!(crate::build_availability::list_slots(slots, &def("dock").build.list),
                vec![Some(0), Some(2), Some(4), Some(5)], "{profile:?}");
        }
    }

    /// #1433: `explosionChunks = 0` switches a unit's hull pieces off, also through its parent ODF; absent, they stay on.
    #[test]
    fn explosion_chunks_off_is_read_and_inherited() {
        let files = [
            ("plain.odf", "classLabel = \"wingman\"\nunitName = \"Plain\"\n"),
            ("off.odf", "classLabel = \"wingman\"\nunitName = \"Off\"\nexplosionChunks = 0\n"),
            ("child.odf", "#include \"off.odf\"\nunitName = \"Child\"\n"),
            ("on.odf", "classLabel = \"wingman\"\nunitName = \"On\"\nexplosionChunks = 1\n"),
        ];
        let stems: Vec<String> = ["plain", "off", "child", "on"].map(String::from).to_vec();
        let (db, _) = load_with(Profile::Fo3, &Overrides::default(), &stems, &mut |name, _| {
            files.iter().find(|(file, _)| file.eq_ignore_ascii_case(name)).map(|(_, text)| (*text).to_owned())
        }).unwrap();
        let off = |n: &str| db.unit(db.key(n).unwrap()).unwrap().fx.no_explosion_chunks;
        assert!(!off("plain") && off("off") && off("child") && !off("on"));
    }

    /// Every game arms `weapon#` slots from one upward and stops at the first absent number:
    /// `weapon0` and the slots after a gap are never armed. Native keeps every numbered key.
    #[test]
    fn weapon_slots_stop_at_the_first_gap() {
        let files = [
            ("gun.odf", "classLabel = \"cannon\"\n"),
            ("gappy.odf", "classLabel = \"wingman\"\nweapon0 = \"gun\"\nweaponHardpoints0 = \"hp0\"\nweapon1 = \"gun\"\nweaponHardpoints1 = \"hp1\"\n\
                weapon2 = \"gun\"\nweaponHardpoints2 = \"hp2\"\nweapon4 = \"gun\"\nweaponHardpoints4 = \"hp4\"\n"),
        ];
        let stems: Vec<String> = ["gun", "gappy"].map(String::from).to_vec();
        for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (db, _) = load_with(profile, &Overrides::default(), &stems, &mut |name, _| {
                files.iter().find(|(file, _)| file.eq_ignore_ascii_case(name)).map(|(_, text)| (*text).to_owned())
            }).unwrap();
            let unit = db.unit(db.key("gappy").unwrap()).unwrap();
            let nodes: Vec<&str> = unit.hardpoints.iter().map(|h| h.node.as_str()).collect();
            let expected: &[&str] = if profile == Profile::Native { &["hp0", "hp1", "hp2", "hp4"] } else { &["hp1", "hp2"] };
            assert_eq!(nodes, expected, "{profile:?}");
        }
    }

    #[test]
    fn missing_resolved_references_name_owner_command_and_target() {
        let files = [
            ("ship.odf", "classLabel = wingman\n#include \"lost_base.odf\"\n"),
            ("gun.odf", "classLabel = cannon\nordName = \"lost_ord.odf\"\n"),
            ("swap.odf", "classLabel = replaceweapon\nreplacement0class0 = \"lost_unit.odf\"\nreplacement0class1 = \"\"\n"),
        ];
        let stems = ["ship", "gun", "swap"].map(str::to_owned);
        let (db, warnings) = load_with(Profile::Fo4, &Overrides::default(), &stems, &mut |name, version| {
            (version == 0).then(|| files.iter().find(|(file, _)| file.eq_ignore_ascii_case(name)).map(|(_, text)| (*text).to_owned())).flatten()
        }).unwrap();
        let has = |file: &str, command: &str, target: &str| warnings.iter().any(|w| {
            w.file == file && w.message.contains(command) && w.message.contains(target)
        });
        assert!(has("ship.odf", "#include", "lost_base.odf"), "{warnings:?}");
        assert!(has("gun.odf", "ordName", "lost_ord.odf"), "{warnings:?}");
        assert!(has("swap.odf", "replacement0class0", "lost_unit.odf"), "{warnings:?}");
        assert!(!warnings.iter().any(|w| w.message.contains("replacement0class1")), "{warnings:?}");
        assert!(db.key("ship").is_none());
        assert!(db.key("gun").is_some() && db.key("swap").is_some());
    }

    #[test]
    fn kinds() {
        let o = |t: &str| sta_odf::resolve("x", &mut |_| Some(t.to_owned())).unwrap();
        assert_eq!(kind_of(&o("classLabel = \"wingman\"")), Kind::Unit);
        assert_eq!(kind_of(&o("classLabel = \"Weird\"\nunitName = \"x\"")), Kind::Unit);
        assert_eq!(kind_of(&o("classLabel = \"weird\"\nwpnName = \"x\"")), Kind::Weapon);
        assert_eq!(kind_of(&o("classLabel = \"replaceweapon\"")), Kind::Weapon);
        assert_eq!(kind_of(&o("classLabel = \"phaser\"")), Kind::Other);
        assert_eq!(kind_of(&o("impulseSpeed = 1")), Kind::Other);
    }

    #[test]
    fn units_come_out_typed() {
        let (db, _) = fixture_db();
        let c = db.unit(db.key("FCruiser").unwrap()).unwrap();
        assert_eq!((c.class.0.as_str(), c.race.as_str(), c.model.as_str()), ("wingman", "unitedfederation", "fed_cruiser"));
        assert!(near(c.scale, 1.5) && near(c.hull, 4000.0) && near(c.shields.max, 2000.0) && near(c.crew, 250.0) && near(c.sensor, 900.0));
        assert!(near(c.shields.recharge, 3.0 / sta_core::TICK_HZ as f64));
        // `brake_accel` mirrors the unit's feature (on for the fixture's profile).
        // The fixture's physics file sets neither key: the Armada II family's craft root values.
        assert_eq!(c.movement, crate::MoveStats {
            brake_accel: db.profile().features().brake_accel,
            too_close_to_turn: Fixed::from_int(25),
            path_lead: Fixed::from_f64(f64::from(30f32.sqrt())),
            ..crate::MoveStats::from_f32(140.0, 2.0, 1.2, 0.8, 0.3)
        });
        assert_eq!(c.build.ticks, sta_core::seconds_to_ticks(30.0));
        assert!(near(c.build.officers, 4.0));
        assert_eq!(c.build.cost.iter().map(|f| f.to_f32()).collect::<Vec<_>>(), vec![600.0, 100.0, 0.0, 5.0]);
        assert!(near(c.special_energy_max, 500.0) && near(c.special_energy_rate, 10.0));
        assert_eq!(c.sounds.voice.get(crate::VoiceTopic::Select), Some("CruiserSelect"));
        assert_eq!(c.sounds.voice.get(crate::VoiceTopic::Acknowledge), Some("CruiserAck"));
        assert_eq!(c.fx.explosion.as_deref(), Some("x_large_explosion"));
        assert_eq!(&*c.raw.name, "fcruiser");
    }

    #[test]
    fn hardpoints_resolve_and_unknown_weapons_are_dropped() {
        let (db, warnings) = fixture_db();
        let c = db.unit(db.key("fcruiser").unwrap()).unwrap();
        assert_eq!(c.hardpoints.len(), 2);
        assert_eq!(c.hardpoints[0].node, "hp01");
        assert_eq!(c.hardpoints[0].weapon.key, db.key("fphaser").unwrap());
        assert_eq!(c.hardpoints[1].node, "root");
        assert!(c.hardpoints[1].arc.is_none());
        let arc = c.hardpoints[0].arc.unwrap();
        assert!(near(arc.min_dot, 0.0) && arc.dir == (Fixed::ZERO, Fixed::ONE));
        assert!(warnings.iter().any(|w| w.file == "fcruiser.odf" && w.message.contains("ghost")), "{warnings:?}");
    }

    #[test]
    fn build_lists_keep_order_and_drop_unknowns() {
        let (db, warnings) = fixture_db();
        let y = db.unit(db.key("fyard").unwrap()).unwrap();
        let c = db.key("fcruiser").unwrap();
        assert_eq!(y.build.list.iter().map(|r| r.key).collect::<Vec<_>>(), vec![c, c]);
        assert!(warnings.iter().any(|w| w.file == "fyard.odf" && w.message.contains("fnothing")));
        assert!(!warnings.iter().any(|w| w.message.contains("NULL")), "NULL is a gap, not a reference... {warnings:?}");
    }

    #[test]
    fn weapons_come_out_typed() {
        let (db, _) = fixture_db();
        let p = db.weapon(db.key("fphaser").unwrap()).unwrap();
        assert_eq!((p.kind, p.class.0.as_str()), (WeaponKind::Beam, "phaser"));
        assert!(near(p.range, 600.0) && near(p.damage, 12.5));
        assert_eq!(p.refire, sta_core::seconds_to_ticks(1.5));
        assert_eq!(p.shot_speed, Fixed::ZERO);
        assert_eq!(p.duration, sta_core::seconds_to_ticks(0.5));
        assert_eq!(p.fire_sound.as_deref(), Some("phaser.wav"));
        assert_eq!(p.fx.as_deref(), Some("phaser_beam"));
        let t = db.weapon(db.key("ftorp").unwrap()).unwrap();
        assert_eq!((t.kind, t.class.0.as_str()), (WeaponKind::Projectile, "photontorpedo"));
        assert!(near(t.shot_speed, 400.0) && near(t.damage, 60.0));
        assert_eq!(db.weapon(db.key("fpd").unwrap()).unwrap().kind, WeaponKind::PointDefence);
    }

    #[test]
    fn specials_and_economy_keys_are_typed() {
        let (db, _) = fixture_db();
        let c = db.weapon(db.key("fcloak").unwrap()).unwrap();
        assert_eq!(c.class.0, "cloakingdeviceimp");
        assert_eq!(c.effect_ticks, sta_core::seconds_to_ticks(2.0));
        assert!(near(c.energy_drain, 15.0) && near(c.energy_cost, 50.0));
        assert!(!c.disable_weapons && c.decloak_on_hit);
        let m = db.unit(db.key("fminer").unwrap()).unwrap();
        assert!(m.mines() && near(m.max_dilithium, 300.0) && near(m.transfer_rate, 30.0));
        // The Armada II family's freighters read no `miningRate` (they mine at the node's rate)
        // and carry only what they have a hold for.
        assert_eq!(m.mining_rate, Fixed::ZERO);
        assert_eq!(m.holds, Some([Fixed::from_int(300), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]));
        assert_eq!(db.unit(db.key("moon").unwrap()).unwrap().resource, Some(1));
        assert_eq!(db.unit(db.key("fcruiser").unwrap()).unwrap().resource, None);
    }

    #[test]
    fn problems_are_warnings_not_panics() {
        let (db, warnings) = fixture_db();
        let text: Vec<String> = warnings.iter().map(|w| w.to_string()).collect();
        assert!(text.iter().any(|w| w.contains("fminer.odf") && w.contains("maxHealth")), "{text:?}");
        assert!(text.iter().any(|w| w.contains("cloakless.odf") && w.contains("nowhere")), "{text:?}");
        // The ODF with the missing include yields no definition, but is listed.
        assert!(db.key("cloakless").is_none());
        // Not definitions, and not warnings.
        assert!(db.key("race_fed").is_none() && db.key("fphaser_ord").is_none());
        assert!(!text.iter().any(|w| w.contains("race_fed") || w.contains("fphaser_ord")));
        assert_eq!(db.units().count(), 4);
        assert_eq!(db.weapons().count(), 4);
    }

    #[test]
    fn the_same_odfs_give_the_same_hash_in_any_order() {
        let (a, _) = fixture_db();
        let mut rev = stems();
        rev.reverse();
        let map: HashMap<String, &str> = FIXTURES.iter().map(|(n, t)| (format!("{n}.odf"), *t)).collect();
        let (b, _) = load_with(Profile::Fo4, &Overrides::default(), &rev, &mut |n, v| {
            let n = if n.ends_with(".odf") { n.to_owned() } else { format!("{n}.odf") };
            if v == 0 { map.get(&n.to_ascii_lowercase()).map(|t| (*t).to_owned()) } else { None }
        })
        .unwrap();
        assert_eq!(a.hash(), b.hash());
    }

    /// Defaults < `info.ini` `[Features]` < the ODF's `Feature_<name>` keys,
    /// per unit and per weapon; the database-wide set ignores the ODF keys.
    #[test]
    fn odf_keys_override_one_defs_feature() {
        let fixtures: &[(&str, &str)] = &[
            ("plain", "[GameObjectClass]\nclassLabel = \"wingman\"\nunitName = \"A\"\n"),
            ("noarcs", "[GameObjectClass]\nclassLabel = \"wingman\"\nunitName = \"B\"\nFeature_fire_arcs = 0\nFeature_bogus = 1\n"),
            ("pd", "[WeaponClass]\nclassLabel = \"cannon\"\nwpnName = \"PD\"\nFeature_a1_compat = 1\nFeature_turrets = 0\n"),
            ("gun", "[WeaponClass]\nclassLabel = \"cannon\"\nwpnName = \"Gun\"\n"),
        ];
        let map: HashMap<String, &str> = fixtures.iter().map(|(n, t)| (format!("{n}.odf"), *t)).collect();
        let stems: Vec<String> = fixtures.iter().map(|(n, _)| (*n).to_owned()).collect();
        let run = |profile: Profile, mod_ov: &Overrides| {
            load_with(profile, mod_ov, &stems, &mut |n, v| {
                let n = if n.ends_with(".odf") { n.to_owned() } else { format!("{n}.odf") };
                if v == 0 { map.get(&n.to_ascii_lowercase()).map(|t| (*t).to_owned()) } else { None }
            })
            .unwrap()
        };
        let (db, warnings) = run(Profile::Native, &Overrides::default());
        assert!(Profile::Native.features().fire_arcs && Profile::Native.features().turrets);
        let plain = db.unit(db.key("plain").unwrap()).unwrap();
        let noarcs = db.unit(db.key("noarcs").unwrap()).unwrap();
        assert!(db.unit_features(plain).fire_arcs);
        assert!(!db.unit_features(noarcs).fire_arcs, "the ODF switches it off for this unit");
        assert!(db.features().fire_arcs, "the database-wide set is untouched");
        let pd = db.weapon(db.key("pd").unwrap()).unwrap();
        let gun = db.weapon(db.key("gun").unwrap()).unwrap();
        assert!(db.weapon_features(pd).a1_compat && !db.features().a1_compat);
        assert!(!db.weapon_features(pd).turrets);
        assert_eq!(db.weapon_features(gun), db.features());
        assert!(warnings.iter().any(|w| w.file == "noarcs.odf" && w.message.contains("bogus")), "{warnings:?}");
        // A mod-level switch sits under the ODF key.
        let mod_ov = Overrides::from_info_ini("[Features]\nfire_arcs = 0\nturrets = 0\n");
        let (db2, _) = run(Profile::Native, &mod_ov);
        assert!(!db2.features().fire_arcs);
        assert!(!db2.unit_features(db2.unit(db2.key("plain").unwrap()).unwrap()).fire_arcs);
        // Overrides change the hash; unset ones do not.
        let (same, _) = run(Profile::Native, &Overrides::default());
        assert_eq!(same.hash(), db.hash());
        assert_ne!(db2.hash(), db.hash());
    }
}
