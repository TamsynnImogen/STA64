//! Collective XP module selection and authored rank families. Resolve each chain
//! once at mount time, before the simulation accepts awards or producer orders.
use super::{Arc, BTreeMap, ContentDb, ContentKey, Def, Fixed, Profile, UnitDef, Warning};

impl ContentDb {
    pub(super) fn load_collective_xp(&mut self, vfs: &sta_vfs::Vfs, races: &crate::Races, warnings: &mut Vec<Warning>) {
        let (collective, native_ranks) = match self.profile {
            Profile::Native => (self.features.collective_xp, true),
            Profile::Fo3 | Profile::Fo4 | Profile::FleetOps4 => (crate::profile::a2fo_module_selected(vfs, "A2FOCollectiveXP"), false),
            Profile::Sta1Classic | Profile::Sta2Classic => (false, false),
        };
        if collective && !races.collective_xp.is_empty() {
            self.collective_xp = Arc::from(races.collective_xp.as_slice());
            if native_ranks {
                for (_, def) in &mut self.defs {
                    if let Def::Unit(unit) = def {
                        let raw = unit.raw.clone();
                        let file = format!("{}.odf", unit.odf);
                        crate::unit::read_rank(unit, &mut crate::odf::Reader { odf: &raw, file: &file, warnings });
                    }
                }
            }
            self.rank_families = self.resolve_rank_families();
        }
    }

    /// Whether this mount has at least one enabled collective faction.
    pub fn has_collective_xp(&self) -> bool { !self.collective_xp.is_empty() }

    /// Per-seat collective experience is opt-in through the effective race ODF.
    pub fn collective_xp_modifier(&self, race: &str) -> Option<Fixed> {
        self.collective_xp.iter().find(|(key, _)| key.eq_ignore_ascii_case(race)).map(|row| row.1)
    }

    /// Every level of a validated native rank family, including the terminal class.
    pub fn rank_family(&self, key: ContentKey) -> Option<&[ContentKey]> {
        self.rank_families.get(&key).map(AsRef::as_ref)
    }

    fn resolve_rank_families(&self) -> BTreeMap<ContentKey, Arc<[ContentKey]>> {
        let mut parents = BTreeMap::<ContentKey, usize>::new();
        for unit in self.units().filter(|u| u.rank.as_ref().and_then(|r| r.promotion.as_ref()).is_some()) {
            if let Some(key) = unit.next_rank_class.as_deref().and_then(|name| self.key(name)) {
                *parents.entry(key).or_default() += 1;
            }
        }
        let mut families = BTreeMap::new();
        for base in self.units().filter(|u| u.rank.as_ref().is_some_and(|r| r.level == 1)) {
            let Some(chain) = self.rank_chain(base) else { continue };
            let mut unique = true;
            for &key in chain.iter() {
                unique &= key == base.key || parents.get(&key) == Some(&1);
                // Prefer a valid explicit origin. Otherwise each link back to
                // level one must have exactly one predecessor.
                if unique || self.unit(key).and_then(|u| u.original_class.as_deref()) == Some(base.odf.as_str()) {
                    families.insert(key, chain.clone());
                }
            }
        }
        families
    }

    fn rank_chain(&self, base: &UnitDef) -> Option<Arc<[ContentKey]>> {
        let mut chain = Vec::new();
        let mut unit = base;
        loop {
            // Consecutive levels also reject cycles.
            let level = chain.len() + 1;
            let authored_level: f64 = unit.raw.str("XPLevel")?.trim().parse().ok()?;
            if unit.hidden || level > 64 || authored_level != level as f64 || unit.rank.as_ref()?.level != level as i32 {
                return None;
            }
            chain.push(unit.key);
            let Some(name) = &unit.next_rank_class else { return Some(chain.into()) };
            let xp: f64 = unit.raw.str("nextRankXP")?.trim().parse().ok()?;
            if !xp.is_finite() || xp <= 0.0 || unit.rank.as_ref()?.promotion.is_none() { return None; }
            unit = self.unit(self.key(name)?)?;
        }
    }
}
