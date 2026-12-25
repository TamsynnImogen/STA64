//! Ownership ODFs are resolved against the winning mounted definitions.
//! A suffix can name a texture alone. Only a real pair of unit classes
//! changes the simulation or its digest.

use super::*;

/// Variant to canonical stem, then canonical stem and faction to variant.
/// Keep the table sparse. Neither capture nor map loading needs to format a
/// filename or visit the filesystem.
#[derive(Default, Debug, Clone)]
pub(super) struct OwnerVariants {
    bases: BTreeMap<ContentKey, ContentKey>,
    targets: BTreeMap<ContentKey, Vec<(String, ContentKey)>>,
}

impl OwnerVariants {
    pub(super) fn resolve(db: &ContentDb, suffixes: &[(String, String)]) -> Self {
        let mut result = Self::default();
        if suffixes.is_empty() {
            return result;
        }
        // A base always sorts before its variants. Don't build a second
        // family for an already suffixed class (e.g. scout_b_k).
        for (i, (name, def)) in db.defs.iter().enumerate() {
            if !matches!(def, Def::Unit(_)) { continue; }
            let Some((stem, suffix)) = suffixes.iter()
                .filter_map(|(_, s)| name.strip_suffix(s.as_str()).map(|base| (base, s)))
                .max_by_key(|(_, s)| s.len()) else { continue };
            let Some(base) = db.key(stem).filter(|&k| db.unit(k).is_some()) else { continue };
            if result.bases.contains_key(&base) { continue; }
            let target = ContentKey(i as u32);
            result.bases.insert(target, base);
            let choices = result.targets.entry(base).or_default();
            for (race, s) in suffixes {
                if s == suffix { choices.push((race.clone(), target)); }
            }
        }
        result
    }

    pub(super) fn digest(&self) -> Option<DigestEntry> {
        if self.targets.is_empty() { return None; }
        let mut data = Canon::new();
        data.list("classes", self.targets.iter().flat_map(|(base, choices)| {
            choices.iter().map(move |(race, target)| format!("{}:{}:{}", base.0, quoted(race), target.0))
        }));
        Some(DigestEntry::new("race:owner-variants", data.finish()))
    }
}

impl ContentDb {
    /// Content built in code, with its races' `factionTextureSuffix` as (race, lower-case suffix).
    pub fn with_owner_suffixes(mut self, suffixes: &[(String, String)]) -> ContentDb {
        self.owner_variants = Arc::new(OwnerVariants::resolve(&self, suffixes));
        self
    }

    /// Whether this installation has at least one usable ODF pair.
    pub fn has_owner_variants(&self) -> bool {
        !self.owner_variants.targets.is_empty()
    }

    /// Resolve an owner's class, falling back to the unsuffixed class on
    /// recapture. The simulation also checks that the vessel kind agrees.
    pub fn owner_variant(&self, current: ContentKey, race: &str) -> ContentKey {
        let variants = &self.owner_variants;
        let base = variants.bases.get(&current).copied().unwrap_or(current);
        variants.targets.get(&base).and_then(|choices| choices.iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(race)))
            .map_or(base, |(_, key)| *key)
    }
}
