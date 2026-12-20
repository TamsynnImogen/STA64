//! Authored per-craft ammunition and resupply policy.

use std::collections::BTreeMap;

use sta_core::Fixed;

use crate::{UnitDef, Warning, odf::Reader};

pub const LABELS: [&str; 3] = ["Photon Torpedoes", "Quantum Torpedoes", "Shuttle Craft"];
pub const PREFIXES: [&str; 3] = ["photonTorpedo", "quantumTorpedo", "shuttleCraft"];
pub type Amounts = [Fixed; 3];
const MAXIMUMS: [&str; 3] = ["maxPhotonTorpedoes", "maxQuantumTorpedoes", "maxShuttleCraft"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Recharge {
    #[default]
    None,
    Automatic,
    Resupply,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Store {
    pub capacity: Fixed,
    pub rate: Fixed,
    pub recharge: Recharge,
}

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub stores: [Store; 3],
    pub provider: Option<Provider>,
    pub target_type: String,
}

impl Config {
    pub fn capacity(&self) -> Amounts {
        self.stores.map(|store| store.capacity)
    }
}

#[derive(Debug, Clone)]
pub struct Provider {
    pub enabled: bool,
    pub range: Fixed,
    pub self_supply: bool,
    pub filter: TargetFilter,
}

impl Provider {
    pub fn for_unit(unit: &UnitDef) -> Option<&Self> {
        static YARD: std::sync::LazyLock<Provider> = std::sync::LazyLock::new(|| Provider {
            enabled: true,
            range: Fixed::from_int(200),
            self_supply: true,
            filter: TargetFilter::default(),
        });
        unit.ammunition.provider.as_ref().or_else(|| {
            matches!(unit.class.0.as_str(), "shipyard" | "repairship").then(|| &*YARD)
        }).filter(|provider| provider.enabled && provider.range > Fixed::ZERO)
    }
}

#[derive(Debug, Clone)]
pub struct TargetFilter {
    pub default_allow: bool,
    pub types: BTreeMap<String, bool>,
    pub odfs: BTreeMap<String, bool>,
}

impl Default for TargetFilter {
    fn default() -> Self {
        Self { default_allow: true, types: BTreeMap::new(), odfs: BTreeMap::new() }
    }
}

impl TargetFilter {
    fn parse(text: &str) -> Option<Self> {
        let mut filter = Self { default_allow: false, ..Self::default() };
        for token in text.split_whitespace() {
            if token == "*" {
                filter.default_allow = true;
                continue;
            }
            let (rule, allow) = token.strip_prefix('!').map_or((token, true), |rule| (rule, false));
            let (kind, key) = rule.split_once(':')?;
            let key = key.to_ascii_lowercase();
            let (rules, key) = if kind.eq_ignore_ascii_case("type") {
                (&mut filter.types, key.as_str())
            } else if kind.eq_ignore_ascii_case("odf") {
                (&mut filter.odfs, key.strip_suffix(".odf").unwrap_or(&key))
            } else {
                return None;
            };
            if key.is_empty() || key.contains([':', '!', '*', '/', '\\'])
                || rules.insert(key.to_owned(), allow).is_some_and(|previous| previous != allow)
            {
                return None;
            }
        }
        Some(filter)
    }

    pub fn allows(&self, receiver: &UnitDef) -> bool {
        self.odfs.get(&receiver.odf)
            .or_else(|| self.types.get(&receiver.ammunition.target_type))
            .copied().unwrap_or(self.default_allow)
    }

    pub(crate) fn read(r: &mut Reader<'_>) -> Self {
        let Some(text) = r.odf.str("resupplyValidTargets") else { return Self::default() };
        Self::parse(text).unwrap_or_else(|| {
            r.warnings.push(Warning::new(r.file, "invalid resupplyValidTargets; all other craft denied"));
            Self { default_allow: false, ..Self::default() }
        })
    }
}

fn nonnegative(r: &mut Reader<'_>, key: &str) -> Fixed {
    match r.num(key) {
        Some(value) if value >= 0.0 => Fixed::from_f64(value.min(1.0e9)),
        Some(_) => {
            r.warnings.push(Warning::new(r.file, format!("negative {key}; ignored")));
            Fixed::ZERO
        }
        None => Fixed::ZERO,
    }
}

pub(crate) fn read_craft(r: &mut Reader<'_>, class: &str) -> Config {
    let stores = std::array::from_fn(|i| {
        let capacity = nonnegative(r, MAXIMUMS[i]);
        if capacity == Fixed::ZERO {
            return Store::default();
        }
        let rate = nonnegative(r, &format!("{}Rate", PREFIXES[i]));
        let mode = format!("{}RechargeMode", PREFIXES[i]);
        let recharge = match r.num(&mode) {
            Some(1.0) => Recharge::Automatic,
            Some(2.0) => Recharge::Resupply,
            Some(0.0) | None => Recharge::None,
            Some(_) => {
                r.warnings.push(Warning::new(r.file, format!("invalid {mode}; recharge disabled")));
                Recharge::None
            }
        };
        Store { capacity, rate, recharge }
    });
    let provider = ["torpedoResupply", "torpedoResupplyRange", "canResupplySelf", "resupplyValidTargets"]
        .into_iter().any(|key| r.odf.raw(key).is_some()).then(|| Provider {
            enabled: r.flag("torpedoResupply").unwrap_or(matches!(class, "shipyard" | "repairship")),
            range: if r.odf.raw("torpedoResupplyRange").is_some() {
                nonnegative(r, "torpedoResupplyRange")
            } else {
                Fixed::from_int(200)
            },
            self_supply: if r.odf.raw("canResupplySelf").is_none() {
                true
            } else {
                match r.num("canResupplySelf") {
                    Some(1.0) => true,
                    Some(0.0) => false,
                    _ => {
                        r.warnings.push(Warning::new(r.file, "canResupplySelf requires 0 or 1; self-resupply disabled"));
                        false
                    }
                }
            },
            filter: TargetFilter::read(r),
        });
    let target_type = r.odf.str("resupplyTargetType").map(str::to_owned).unwrap_or_default().trim().to_ascii_lowercase();
    Config { stores, provider, target_type }
}

/// A2FOEnergySystems registers one store per launcher after inheritance.
/// Multiple positive costs leave the weapon unmetered. Native supports an
/// atomic debit across stores and must keep every authored amount.
pub(crate) fn read_costs(r: &mut Reader<'_>, profile: crate::Profile) -> Amounts {
    let costs = PREFIXES.map(|prefix| nonnegative(r, &format!("{prefix}Cost")));
    if profile.is_armada2() && costs.iter().filter(|&&cost| cost > Fixed::ZERO).count() > 1 {
        r.warnings.push(Warning::new(r.file, "multiple positive ammunition costs on one launcher, ignoring all store costs"));
        return [Fixed::ZERO; 3];
    }
    costs
}
