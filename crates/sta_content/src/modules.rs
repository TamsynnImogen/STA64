//! Fleet Operations 4 `ModuleConf`. A construction yard accepts one choice
//! per group, with per-type limits, and resolves the sorted type code to an
//! authored build slot. The loader and code order are from the clean hook.

use std::collections::{BTreeMap, BTreeSet};

use sta_core::ContentKey;
use sta_odf::Odf;

use crate::def::DefRef;
use crate::digest::{Canon, group, quoted};
use crate::odf::stem;

#[derive(Debug, Clone)]
pub struct ModuleSlot {
    pub group: i32,
    pub kind: u8,
    pub requires: Option<String>,
    pub technology_entry: Option<String>,
    pub sprite: Option<String>,
    pub tooltip: Option<String>,
    pub rect: Option<[i32; 4]>,
}

#[derive(Debug, Clone)]
struct Product {
    types: Vec<u8>,
    def: DefRef,
}

#[derive(Debug, Clone)]
pub struct BuildModules {
    slots: Vec<ModuleSlot>,
    /// `<type>typeallowed` per module type: `None` no limit (0 or absent), else the most
    /// modules of the type one selection may hold (a negative value: none).
    limits: BTreeMap<u8, Option<usize>>,
    products: Vec<Product>,
}

impl BuildModules {
    pub(crate) fn read(yard: &Odf, config: &Odf, builds: &[DefRef]) -> Option<Self> {
        let count = config.i64("numberOfModules").filter(|n| (1..=64).contains(n))?;
        let mut slots = Vec::new();
        let mut limits = BTreeMap::new();
        for index in 0..count {
            let key = |field: &str| format!("Module{index}{field}");
            // The hook reads one character and lowercases it. A digit or symbol also
            // identifies a type and contributes to the sorted build code.
            let Some(kind) = config.str(&key("Type")).and_then(|s| s.as_bytes().first()).copied()
                .filter(u8::is_ascii_graphic).map(|value| value.to_ascii_lowercase()) else { continue };
            let text = |field| config.str(&key(field)).map(str::trim).filter(|s| !s.is_empty());
            slots.push(ModuleSlot {
                group: config.i64(&key("Group")).and_then(|n| i32::try_from(n).ok()).unwrap_or(0),
                kind,
                requires: text("RequiredTechnology").map(stem).filter(|name| name != "null"),
                technology_entry: text("TechnologyEntry").or_else(|| text("PseudoTechnology"))
                    .map(stem).filter(|name| !name.is_empty() && name != "null"),
                sprite: text("ButtonSprite").map(str::to_owned),
                tooltip: text("ButtonTooltip").map(str::to_owned),
                rect: config.list(&key("ButtonRect")).into_iter().map(str::parse::<i32>)
                    .collect::<Result<Vec<_>, _>>().ok().and_then(|values| <[i32; 4]>::try_from(values).ok())
                    .filter(|[_, _, w, h]| *w > 0 && *h > 0),
            });
            // 0 or absent: no limit; a negative value never lets a module of the type be
            // selected (the hooks enable a module while `limit == 0 || selected < limit`; read
            // from the hooks, static).
            limits.entry(kind).or_insert_with(|| match config.i64(&format!("{}typeallowed", char::from(kind))).unwrap_or(0) {
                0 => None,
                n => Some(n.clamp(0, count) as usize),
            });
        }
        let products: Vec<_> = (0..58).filter_map(|index| {
            let mut types = config.str(&format!("buildItem{index}code"))?.trim().to_ascii_lowercase().into_bytes();
            if !types.iter().all(u8::is_ascii_graphic) || types.len() > count as usize { return None; }
            types.sort_unstable();
            let name = stem(yard.str(&format!("buildItem{index}"))?);
            let def = builds.iter().find(|def| def.odf == name)?.clone();
            Some(Product { types, def })
        }).collect();
        (!slots.is_empty() && !products.is_empty()).then_some(Self { slots, limits, products })
    }

    pub(crate) fn resolve_products(&mut self, builds: &[DefRef]) {
        for product in &mut self.products {
            product.def.key = builds.iter().find(|def| def.odf == product.def.odf).map_or(ContentKey::NONE, |def| def.key);
        }
    }

    pub fn slots(&self) -> &[ModuleSlot] { &self.slots }

    fn selected_types(&self, mask: u64, unlocked: impl Fn(&ModuleSlot) -> bool) -> Option<Vec<u8>> {
        if self.slots.len() < 64 && mask >> self.slots.len() != 0 { return None; }
        let mut groups = BTreeSet::new();
        let mut types = Vec::new();
        for (index, slot) in self.slots.iter().enumerate() {
            if mask & (1 << index) == 0 { continue; }
            if !groups.insert(slot.group) || !unlocked(slot) { return None; }
            types.push(slot.kind);
        }
        types.sort_unstable();
        self.within_limits(&types).then_some(types)
    }

    fn within_limits(&self, types: &[u8]) -> bool {
        types.chunk_by(|a, b| a == b).all(|kind| self.limits.get(&kind[0]).is_some_and(|n| n.is_none_or(|n| kind.len() <= n)))
    }

    /// Toggle one slot, replacing another selection in its group if present.
    pub fn select(&self, mask: u64, index: usize, unlocked: impl Fn(&ModuleSlot) -> bool) -> Option<u64> {
        let slot = self.slots.get(index)?;
        let bit = 1 << index;
        if mask & bit != 0 { return Some(mask & !bit); }
        let group = self.slots.iter().enumerate().filter(|(_, other)| other.group == slot.group)
            .fold(0, |bits, (i, _)| bits | (1 << i));
        let next = (mask & !group) | bit;
        self.selected_types(next, unlocked).map(|_| next)
    }

    /// The authored product of the selected modules, in build slot order.
    pub fn product(&self, mask: u64, unlocked: impl Fn(&ModuleSlot) -> bool) -> Option<ContentKey> {
        let types = self.selected_types(mask, unlocked)?;
        self.products.iter().find(|p| p.types == types).map(|p| p.def.key).filter(|&key| key != ContentKey::NONE)
    }

    /// Check that a direct build command for a module product can be assembled
    /// using a distinct unlocked group for every type in its code.
    pub fn permits_product(&self, what: ContentKey, unlocked: impl Fn(&ModuleSlot) -> bool) -> bool {
        if !self.products.iter().any(|p| p.def.key == what) { return true; }
        let groups: Vec<_> = self.slots.iter().map(|slot| slot.group).collect::<BTreeSet<_>>().into_iter().collect();
        let mut available = BTreeMap::<u8, u64>::new();
        for slot in self.slots.iter().filter(|slot| unlocked(slot)) {
            let group = groups.binary_search(&slot.group).expect("authored group");
            *available.entry(slot.kind).or_default() |= 1 << group;
        }
        self.products.iter().filter(|p| p.def.key == what).any(|product| {
            if !self.within_limits(&product.types) || product.types.len() > groups.len() { return false; }
            let candidates: Vec<_> = product.types.iter().map(|kind| available.get(kind).copied().unwrap_or(0)).collect();
            let mut assignment = vec![None; groups.len()];
            (0..candidates.len()).all(|slot| assign_group(slot, &candidates, &mut assignment, &mut 0))
        })
    }

    pub(crate) fn rules_text(&self) -> String {
        let slots = self.slots.iter().map(|slot| group(Canon::new().int("group", slot.group).int("type", slot.kind)
            .raw("requires", &slot.requires.as_deref().map_or_else(|| "-".into(), quoted))));
        let limits = self.limits.iter().map(|(kind, n)| n.map_or_else(|| format!("{kind}:-"), |n| format!("{kind}:{n}")));
        let products = self.products.iter().map(|p| group(Canon::new().list("types", p.types.iter().map(ToString::to_string))
            .text("product", &p.def.odf)));
        group(Canon::new().list("slots", slots).list("limits", limits).list("products", products))
    }
}

impl ModuleSlot {
    /// Unsatisfied gates shared by the configuration buttons and build admission.
    pub fn missing_technology(&self, db: &crate::ContentDb, state: &dyn crate::TechState) -> Option<String> {
        let native = self.requires.as_deref().filter(|tech| state.count(tech) == 0)
            .map(|tech| crate::techtree::module_technology::object_label(db, tech));
        let extension = self.technology_entry.as_deref().filter(|_| db.rules().a2fo_module_technology()).and_then(|name| {
            let Some(tree) = db.tech_tree() else { return Some(name.to_owned()) };
            if tree.has_module_technology(name) {
                return tree.module_missing(name, db, state);
            }
            // A real project uses the extension's older recursive technology gate.
            let backed = db.key(name).is_some_and(|key| db.unit(key).is_some());
            (!backed || !tree.availability(name, state).is_available()).then(|| crate::techtree::module_technology::object_label(db, name))
        });
        match (native, extension) {
            (Some(native), Some(extension)) => Some(format!("{native} AND ({extension})")),
            (part, None) | (None, part) => part,
        }
    }
}

fn assign_group(slot: usize, candidates: &[u64], assignment: &mut [Option<usize>], seen: &mut u64) -> bool {
    let mut groups = candidates[slot];
    while groups != 0 {
        let index = groups.trailing_zeros() as usize;
        let bit = 1 << index;
        groups &= !bit;
        if *seen & bit != 0 { continue; }
        *seen |= bit;
        if assignment[index].is_none_or(|other| assign_group(other, candidates, assignment, seen)) {
            assignment[index] = Some(slot);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_codes_sort_choices_and_admit_only_distinct_unlocked_groups() {
        let odf = |name, source: &str| sta_odf::resolve(name, &mut |_| Some(source.into())).unwrap();
        let yard = odf("yard", "buildItem0 = \"first\"\nbuildItem1 = \"second\"\nbuildItem2 = \"excess\"");
        let config = odf("modules", "numberOfModules = 4\nModule0Group = 0\nModule0Type = \"A\"\nModule0RequiredTechnology = \"lab\"\nModule1Group = 0\nModule1Type = \"B\"\nModule2Group = 1\nModule2Type = \"A\"\nModule3Group = 1\nModule3Type = \"C\"\naTypeAllowed = 1\nbTypeAllowed = 1\ncTypeAllowed = 1\nbuildItem0code = \"bA\"\nbuildItem1code = \"ca\"\nbuildItem2code = \"aa\"");
        let builds: Vec<_> = ["first", "second", "excess"].into_iter().enumerate()
            .map(|(i, name)| DefRef { odf: name.into(), key: ContentKey(i as u32 + 1) }).collect();
        let modules = BuildModules::read(&yard, &config, &builds).unwrap();
        let unlocked = |slot: &ModuleSlot| slot.requires.as_deref().is_none_or(|name| name == "lab");
        let locked = |slot: &ModuleSlot| slot.requires.is_none();
        assert_eq!(modules.product(0b0110, locked), Some(ContentKey(1)));
        assert_eq!(modules.select(0b1001, 3, locked), Some(0b0001), "removal still works after a prerequisite is lost");
        assert_eq!(modules.select(0b0001, 1, locked), Some(0b0010), "one choice in group zero");
        assert_eq!(modules.select(0b0100, 0, unlocked), None, "a type limit of one applies across groups");
        assert_eq!(modules.product(0b1001, unlocked), Some(ContentKey(2)));
        assert!(!modules.permits_product(ContentKey(2), locked), "both available types are in the same group without the lab");
        assert!(modules.permits_product(ContentKey(2), unlocked));
        assert!(!modules.permits_product(ContentKey(3), unlocked));
    }

    /// `<type>typeallowed` 0 or absent sets no limit; a negative value blocks the type (read
    /// from the hooks, static; invented names).
    #[test]
    fn a_type_limit_of_zero_or_none_is_unlimited_and_a_negative_one_blocks() {
        let odf = |name, source: &str| sta_odf::resolve(name, &mut |_| Some(source.into())).unwrap();
        let yard = odf("yard", "buildItem0 = \"twin\"\nbuildItem1 = \"pair\"\nbuildItem2 = \"never\"");
        let config = odf("modules", "numberOfModules = 5\nModule0Group = 0\nModule0Type = \"a\"\nModule1Group = 1\nModule1Type = \"a\"\n\
            Module2Group = 2\nModule2Type = \"b\"\nModule3Group = 3\nModule3Type = \"b\"\nModule4Group = 4\nModule4Type = \"c\"\n\
            bTypeAllowed = 0\ncTypeAllowed = -1\nbuildItem0code = \"aa\"\nbuildItem1code = \"bb\"\nbuildItem2code = \"c\"");
        let builds: Vec<_> = ["twin", "pair", "never"].into_iter().enumerate()
            .map(|(i, name)| DefRef { odf: name.into(), key: ContentKey(i as u32 + 1) }).collect();
        let modules = BuildModules::read(&yard, &config, &builds).unwrap();
        let open = |_: &ModuleSlot| true;
        assert_eq!(modules.product(0b00011, open), Some(ContentKey(1)), "absent: two of a type");
        assert_eq!(modules.product(0b01100, open), Some(ContentKey(2)), "zero: two of a type");
        assert_eq!(modules.select(0, 4, open), None, "negative: never selectable");
        assert_eq!(modules.product(0b10000, open), None);
        assert!(!modules.permits_product(ContentKey(3), open));
        assert!(modules.permits_product(ContentKey(1), open) && modules.permits_product(ContentKey(2), open));
    }

    #[test]
    fn hook_yards_match_nonletter_types_and_enforce_their_limits() {
        use crate::{Overrides, Profile};
        let definitions = [
            (
                "workshop",
                "classLabel = \"buildyard\"\nmaxHealth = 100\nmoduleConf = \"panel\"\nbuildItem0 = \"pair\"\nbuildItem1 = \"twins\"",
            ),
            (
                "panel",
                r#"numberOfModules = 3
Module0Type = "7wide"
Module0Group = 0
Module1Type = "+"
Module1Group = 1
Module2Type = "7"
Module2Group = 2
7typeAllowed = 1
buildItem0code = "+7"
buildItem1code = "77""#,
            ),
            ("pair", "classLabel = \"wingman\"\nmaxHealth = 50"),
            ("twins", "classLabel = \"wingman\"\nmaxHealth = 60"),
        ];
        let names: Vec<_> = definitions
            .iter()
            .map(|(name, _)| name.to_string())
            .collect();
        for profile in Profile::ALL {
            let (db, _) =
                crate::odf::load_with(profile, &Overrides::default(), &names, &mut |key, _| {
                    definitions
                        .iter()
                        .find(|(name, _)| *name == key.trim_end_matches(".odf"))
                        .map(|(_, text)| (*text).to_owned())
                })
                .unwrap();
            if profile == Profile::Sta1Classic {
                assert!(db.key("workshop").is_none(), "Armada I has no build yard class");
                continue;
            }
            let yard = db.unit(db.key("workshop").unwrap()).unwrap();
            let modules = db.build_modules(yard);
            if !matches!(profile, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4) {
                assert!(modules.is_none(), "{profile:?}");
                continue;
            }
            let modules = modules.expect("a numeric type and a punctuation type");
            let open = |_: &ModuleSlot| true;
            let pair = db.key("pair").unwrap();
            assert_eq!(modules.product(0b011, open), Some(pair));
            assert_eq!(modules.select(0b001, 2, open), None);
            assert!(modules.permits_product(pair, open));
            assert!(!modules.permits_product(pair, |s| s.kind != b'+'));
            assert!(!modules.permits_product(db.key("twins").unwrap(), open));
        }
    }

    /// Every Fleet Operations hook build has the BuildYard class, reads its `moduleConf` and disposes of
    /// the yard after a launch; the classic profiles have no such class (invented names).
    #[test]
    fn build_yard_modules_and_single_use_apply_under_every_fo_hook() {
        use crate::{Overrides, Profile};
        let definitions = [
            ("yard", "classLabel = \"buildyard\"\nmaxHealth = 100\nmoduleConf = \"choices\"\nbuildItem0 = \"scout\""),
            ("choices", "numberOfModules = 1\nModule0Type = \"a\"\naTypeAllowed = 1\nbuildItem0code = \"a\""),
            ("scout", "classLabel = \"wingman\"\nmaxHealth = 100"),
        ];
        let names: Vec<_> = definitions.iter().map(|(name, _)| name.to_string()).collect();
        for profile in Profile::ALL {
            let (db, _) = crate::odf::load_with(profile, &Overrides::default(), &names, &mut |key, _| {
                definitions.iter().find(|(name, _)| *name == key.trim_end_matches(".odf")).map(|(_, text)| (*text).to_owned())
            }).unwrap();
            if profile == Profile::Sta1Classic {
                assert!(db.key("yard").is_none(), "Armada I has no build yard class");
                continue;
            }
            let yard = db.unit(db.key("yard").unwrap()).unwrap();
            let fo = profile.has_fo_hook();
            assert_eq!(db.is_single_use_yard(yard), fo, "{profile:?}");
            assert_eq!(db.build_modules(yard).is_some(), fo, "{profile:?}");
        }
    }
}
