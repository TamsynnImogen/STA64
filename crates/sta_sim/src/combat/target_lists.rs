//! What each owner's weapons may pick from this tick.
//!
//! Every mount that looks for a target asks the same questions about every unit, and most of the answers
//! depend on the owner alone: whose enemy the unit is, whether the owner sees it, whether it may be a target
//! at all. They are answered once a tick and owner here, so a search walks only the units that are left:
//! none for an owner without an enemy, unless the weapon's `hitMode` names a relation other than enemy or a
//! unit carries the enemy-of-all-unlike flag. What depends on the searching unit or its weapon stays with the search.
//!
//! The lists keep the world's order (ascending id), which decides ties.

use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId};

use crate::relations::Diplomacy;
use crate::switches::SwitchTable;
use crate::view::{Relation, UnitFlags};
use crate::world::{Entities, Entity, Table};

/// A few lists of units, each found by its key.
type Lists<'a, K> = Vec<(K, Vec<&'a Entity>)>;

/// The world the weapons of one tick search, and the lists made of it so far. It holds the units, so nothing in it can
/// change while a list stands.
pub(crate) struct TargetLists<'a> {
    pub db: &'a ContentDb,
    pub units: &'a Entities,
    pub teams: Diplomacy<'a>,
    pub perception: &'a Table<PlayerId>,
    pub switches: &'a SwitchTable,
    /// By owner and whether the search asks the owner's sight.
    enemies: Lists<'a, (PlayerId, bool)>,
    /// By owner, `hitMode` (0 for one that names no relation) and whether the search asks the owner's sight.
    cannon: Lists<'a, (PlayerId, u8, bool)>,
}

impl<'a> TargetLists<'a> {
    pub fn new(db: &'a ContentDb, units: &'a Entities, teams: Diplomacy<'a>, perception: &'a Table<PlayerId>, switches: &'a SwitchTable) -> Self {
        TargetLists { db, units, teams, perception, switches, enemies: Vec::new(), cannon: Vec::new() }
    }

    /// The units that pass [`super::targeting::owner_may_pick`] for `owner`. `seen` is what the owner sees this tick,
    /// or `None` for a search that does not ask.
    pub fn enemies(&mut self, owner: PlayerId, seen: Option<&[EntityId]>) -> &[&'a Entity] {
        let key = (owner, seen.is_some());
        let i = self.enemies.iter().position(|(k, _)| *k == key).unwrap_or_else(|| {
            let list = self.units.iter()
                .filter(|t| super::targeting::owner_may_pick(self.db, owner, t, self.teams, self.perception, seen, Some(self.switches)))
                .collect();
            self.enemies.push((key, list));
            self.enemies.len() - 1
        });
        &self.enemies[i].1
    }

    /// The units a cannon of `owner` with this `hitMode` may find, as far as the owner decides it.
    pub fn for_cannon(&mut self, owner: PlayerId, mode: u8, seen: Option<&[EntityId]>) -> &[&'a Entity] {
        let named = names_a_relation(mode);
        let key = if named { (owner, mode, false) } else { (owner, 0, seen.is_some()) };
        let i = self.cannon.iter().position(|(k, _)| *k == key).unwrap_or_else(|| {
            let list = if named {
                self.units.iter().filter(|t| findable(self.db, t, mode, false) && self.has_relation(owner, t, mode)).collect()
            } else {
                let db = self.db;
                self.enemies(owner, seen).iter().copied().filter(|t| findable(db, t, 0, false)).collect()
            };
            self.cannon.push((key, list));
            self.cannon.len() - 1
        });
        &self.cannon[i].1
    }

    /// Does `target` have the relation to `owner` that `hitMode` 1 to 6 names? Any other mode names none.
    pub fn has_relation(&self, owner: PlayerId, target: &Entity, mode: u8) -> bool {
        let perceived = self.perception.get(target.id).copied().unwrap_or(target.owner);
        let relation = self.teams.view(owner, perceived);
        match mode {
            1 => true,
            2 => relation != Relation::Ally,
            3 => relation != Relation::Enemy,
            5 => relation == Relation::Ally,
            6 => target.owner == owner && relation == Relation::Ally,
            _ => relation == Relation::Enemy,
        }
    }
}

/// Does this `hitMode` name a relation? The others take the engine's valid-target test.
pub(super) fn names_a_relation(mode: u8) -> bool {
    matches!(mode, 1..=6)
}

/// May a cannon's search with this `hitMode` find `target` at all, whoever fires? `any_object`: it takes what is no
/// craft or station too. A `hitMode` that names a relation finds a `hidden = 1` or `ignoredAsTarget = 1` object
/// as any other (read from the Fleet Operations hooks, static).
pub(super) fn findable(db: &ContentDb, target: &Entity, mode: u8, any_object: bool) -> bool {
    let unit = super::cannon_targets::is_unit(target);
    (unit && target.hull[0] > Fixed::ZERO || any_object && !unit && target.kind != crate::world::EntityKind::Projectile)
        && !target.flags.contains(UnitFlags::DYING)
        && !target.is_unfinished()
        && db.unit(target.def).is_some_and(|def| names_a_relation(mode) || !(def.hidden || def.fleet_policy.ignored_target))
}
