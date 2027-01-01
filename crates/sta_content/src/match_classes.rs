//! The classes a match can bring into play, from the craft, stations and map objects that are in it.

use std::collections::BTreeSet;

use sta_core::ContentKey;

use crate::ContentDb;

/// Units and the weapons they carry, closed over their build lists. A race that is not in the match has no unit to
/// start from, so its weapons stay out. What a replacement weapon turns a unit into is not followed: one such weapon
/// can name a unit of every race, and the one it makes is added when it is in the match. Where a race starts with a
/// unit that is only replaced later, its `preloadUnits#` ([`ContentDb::race_preload_units`]) name what comes then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatchClasses {
    units: BTreeSet<ContentKey>,
    weapons: BTreeSet<ContentKey>,
}

impl MatchClasses {
    /// Adds a unit of the match and all it can have built. Whether a weapon came in with it.
    pub fn add(&mut self, db: &ContentDb, unit: ContentKey) -> bool {
        if self.units.contains(&unit) || db.unit(unit).is_none() {
            return false;
        }
        let before = self.weapons.len();
        let mut open = vec![unit];
        while let Some(key) = open.pop() {
            let Some(unit) = db.unit(key) else { continue };
            if !self.units.insert(key) {
                continue;
            }
            open.extend(unit.build.list.iter().map(|d| d.key));
            self.weapons.extend(unit.hardpoints.iter().map(|h| h.weapon.key).filter(|w| db.weapon(*w).is_some()));
        }
        self.weapons.len() > before
    }

    /// The weapons, in the order of the content.
    pub fn weapons(&self) -> impl Iterator<Item = ContentKey> + '_ {
        self.weapons.iter().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lifecycle::{ReplaceClass, ReplaceDef, ReplaceEntry};
    use crate::{DefRef, Hardpoint, UnitDef, WeaponDef, WeaponKind};

    fn unit(name: &str, guns: &[&str], builds: &[&str]) -> UnitDef {
        let mut u = UnitDef::new(name, "craft");
        u.hardpoints = guns.iter().map(|g| Hardpoint { weapon: DefRef::new(*g), node: String::new(), arc: None }).collect();
        u.build.list = builds.iter().map(|b| DefRef::new(*b)).collect();
        u
    }

    fn names(db: &ContentDb, from: &[&str]) -> Vec<String> {
        let mut classes = MatchClasses::default();
        for name in from {
            classes.add(db, db.key(name).unwrap());
        }
        classes.weapons().map(|k| db.name(k).unwrap().to_owned()).collect()
    }

    #[test]
    fn the_weapons_of_a_match_are_those_its_units_lead_to() {
        let mut turn = WeaponDef::new("turn", "replaceweapon", WeaponKind::Projectile);
        let class = ReplaceClass { odf: "changed".into(), weight: 1, offset: Default::default() };
        turn.replace = Some(ReplaceDef {
            instant: [false; 3], delay: 0, mode: 0, required_officers: None,
            entries: vec![ReplaceEntry { condition: None, classes: vec![class] }], options: Default::default(),
        });
        let db = ["ray", "bolt", "far"].into_iter().fold(ContentDb::builder().weapon(turn), |b, w| b.weapon(WeaponDef::new(w, "phaser", WeaponKind::Beam)))
            .unit(unit("base", &[], &["yard"]))
            .unit(unit("yard", &["ray"], &["ship", "base"]))
            .unit(unit("ship", &["turn"], &[]))
            .unit(unit("changed", &["bolt"], &[]))
            .unit(unit("other", &["far"], &[]))
            .build().unwrap();
        assert_eq!(names(&db, &[]), [""; 0]);
        assert_eq!(names(&db, &["base"]), ["ray", "turn"], "through build lists, which may run in a circle");
        assert_eq!(names(&db, &["base", "changed"]), ["bolt", "ray", "turn"], "what a replacement made, once it is there");
        assert_eq!(names(&db, &["other"]), ["far"]);
        assert_eq!(names(&db, &["other", "ship"]), ["far", "turn"]);
        let mut classes = MatchClasses::default();
        let ship = db.key("ship").unwrap();
        assert!(classes.add(&db, ship) && !classes.add(&db, ship), "the second of a class brings nothing new");
        assert!(!classes.add(&db, ContentKey::NONE));
    }
}
