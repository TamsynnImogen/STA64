//! Mission and communications relations between seats (SIM-63).
//!
//! Rule (read from the executables, static; Armada I and II): a relation is
//! one of Enemy / Neutral / Ally and is **directional**: `view(a, b)` is seat
//! a's own view of seat b. A mission's `SetRelation(a, b, r)` writes only that
//! one direction. Two readings exist:
//!
//! - *unconfirmed* (`view(a, b)`): a's view only. Auto-acquire, auto-fire,
//!   assist and the world view's per-player relation list use it, with the
//!   shooter's view of the target's perceived owner.
//! - *confirmed* (`confirmed(a, b)`): the worse of both views (Enemy < Neutral
//!   < Ally). Shared vision, point-defence cover and victory use it: only a
//!   mutual ally shares sight.
//!
//! Defaults, unchanged from before this module: seats of one team are Ally,
//! seats of different teams Enemy, a seat is Ally to itself, any pair with an
//! owner that is not a seat (the neutral owner) is Neutral. Only pairs a
//! mission changed are stored (an override equal to the default is removed),
//! so a game no mission touches has an empty table, an unchanged digest and
//! an unchanged snapshot body apart from the empty record.
//!
//! Unit level (Armada II family; read from the executables and the hooks,
//! static): the engine also keeps a per-object "enemy of all unlike" flag. A
//! quantum singularity sets it on the ship it builds, and under the Fleet
//! Operations hooks a replacement with `replacementEnemyOfAll` on each new
//! object. Nothing takes it off again. The engine's object-to-object tests
//! read the flag before the team relation: when either object carries it and the other's real owner is a
//! seat, the two are enemies exactly when their classes differ, whoever owns
//! them; and an object of a seat is the flagged object's ally exactly when it
//! is of the same class (asked of the flagged object only). The seat-to-seat
//! tests above ignore the flag.
//!
//! Two engine checks come before the flag and win over it: the asking object's
//! insanity byte (an insane object is everyone's enemy and nobody's ally) and
//! the controller or hologram team on either object. STA64 models insanity as
//! a transfer to the neutral owner (or the rogue status), which fires through
//! the rogue path and is no seat, and a computer override as a transfer of the
//! real owner, so neither reaches [`Diplomacy::units_enemy`] as a separate input;
//! the remaining gap (a flagged object under another player's control) is a todo
//! line of the replacement rules (#2251).
//!
//! [`Diplomacy::units_enemy`] and [`Diplomacy::units_ally`] are the unit-level
//! reading, used where a unit picks or fires at another on its own: the
//! automatic pick, answering an attacker, assists, auto-fire, the player
//! orders that pick their own targets (attack without a target, search and
//! destroy, the tactical attacks) and a guard's defence.
//!
//! Not modelled: explicit attack orders are never refused for relation (as in
//! the original); a commanded attack is dropped when the shooter's view of the
//! target changes after the order (see `Weapons::relation_changed`).

use std::collections::BTreeSet;

use sta_core::{ContentKey, EntityId, PlayerId, TeamId};

use crate::view::Relation;
use crate::world::Fnv;
use crate::Sim;

/// Snapshot code of a relation: 0 Enemy, 1 Neutral, 2 Ally (the executable's
/// numbering, which `SetRelation` passes unchanged). The wire edit uses the
/// `Relation` variant index instead (Ally 0, Neutral 1, Enemy 2).
pub fn code(r: Relation) -> u8 {
    match r {
        Relation::Enemy => 0,
        Relation::Neutral => 1,
        Relation::Ally => 2,
    }
}

/// Inverse of [`code`]; `None` for anything above 2.
pub fn from_code(c: u8) -> Option<Relation> {
    match c {
        0 => Some(Relation::Enemy),
        1 => Some(Relation::Neutral),
        2 => Some(Relation::Ally),
        _ => None,
    }
}

/// Snapshot row: `(from, to, code)`.
pub type RelationRows = Vec<(u8, u8, u8)>;

/// The mission overrides, ascending by `(from, to)`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Relations {
    rows: Vec<((PlayerId, PlayerId), Relation)>,
}

impl Relations {
    pub const fn new() -> Self {
        Relations { rows: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    fn get(&self, from: PlayerId, to: PlayerId) -> Option<Relation> {
        self.rows.binary_search_by_key(&(from, to), |r| r.0).ok().map(|i| self.rows[i].1)
    }

    /// Store `from`'s view of `to`, dropping the row when it equals the
    /// default (`default`), so equal states have one representation.
    pub(crate) fn set(&mut self, from: PlayerId, to: PlayerId, rel: Relation, default: Relation) {
        match self.rows.binary_search_by_key(&(from, to), |r| r.0) {
            Ok(i) if rel == default => {
                self.rows.remove(i);
            }
            Ok(i) => self.rows[i].1 = rel,
            Err(i) if rel != default => self.rows.insert(i, ((from, to), rel)),
            Err(_) => {}
        }
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("relations");
        h.u64(self.rows.len() as u64);
        for ((a, b), r) in &self.rows {
            h.u64(u64::from(a.0));
            h.u64(u64::from(b.0));
            h.u64(u64::from(code(*r)));
        }
    }

    pub fn to_rows(&self) -> RelationRows {
        let Relations { rows } = self;
        rows.iter().map(|((a, b), r)| (a.0, b.0, code(*r))).collect()
    }

    /// Rebuild from snapshot rows; an error naming the reason unless the rows ascend strictly,
    /// carry a known code and name two distinct seats of `players`, and none
    /// equals the default.
    pub fn from_rows(rows: &[(u8, u8, u8)], players: &[(PlayerId, TeamId)]) -> Result<Self, &'static str> {
        let mut out = Relations::new();
        let mut last = None;
        for &(a, b, c) in rows {
            let key = (PlayerId(a), PlayerId(b));
            let rel = from_code(c).ok_or("relation code unknown")?;
            let seat = |p: PlayerId| players.iter().any(|s| s.0 == p);
            if a == b || !seat(key.0) || !seat(key.1) {
                return Err("relation between seats that do not exist or a seat and itself");
            }
            if last.is_some_and(|l| l >= key) {
                return Err("relation rows out of order");
            }
            if rel == default_view(players, key.0, key.1) {
                return Err("relation row equals the default");
            }
            last = Some(key);
            out.rows.push((key, rel));
        }
        Ok(out)
    }
}

fn team_of(players: &[(PlayerId, TeamId)], p: PlayerId) -> Option<TeamId> {
    players.iter().find(|s| s.0 == p).map(|s| s.1)
}

/// The relation with no mission override.
pub fn default_view(players: &[(PlayerId, TeamId)], a: PlayerId, b: PlayerId) -> Relation {
    if a == b {
        return Relation::Ally;
    }
    match (team_of(players, a), team_of(players, b)) {
        (Some(x), Some(y)) if x == y => Relation::Ally,
        (Some(_), Some(_)) => Relation::Enemy,
        _ => Relation::Neutral,
    }
}

fn rank(r: Relation) -> u8 {
    code(r)
}

/// The units marked hostile to every other class: a quantum singularity's ships (Armada II family) and what a
/// replacement built (`replacementEnemyOfAll`, Fleet Operations hooks); see the module docs. Saved in one record appended in the development format,
/// in the digest once any exists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct EnemyOfAll(BTreeSet<EntityId>);

impl EnemyOfAll {
    pub(crate) const fn new() -> Self {
        EnemyOfAll(BTreeSet::new())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn contains(&self, id: EntityId) -> bool {
        self.0.contains(&id)
    }

    pub(crate) fn insert(&mut self, id: EntityId) {
        self.0.insert(id);
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.0.remove(&id);
    }

    /// The snapshot record: the marked units in id order.
    pub(crate) fn rows(&self) -> Vec<EntityId> {
        let EnemyOfAll(units) = self;
        units.iter().copied().collect()
    }

    /// `None` for rows out of order, repeated or of an unknown entity.
    pub(crate) fn from_rows(rows: Vec<EntityId>, exists: impl Fn(EntityId) -> bool) -> Option<Self> {
        if !rows.windows(2).all(|w| w[0] < w[1]) || !rows.iter().all(|&id| exists(id)) {
            return None;
        }
        Some(EnemyOfAll(rows.into_iter().collect()))
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("enemy_of_all");
        h.u64(self.0.len() as u64);
        for id in &self.0 {
            h.u64(id.0 as u64);
        }
    }
}

/// One side of a unit-level relation test: the unit, the owner the seat relation reads (the
/// perceived owner for a target, as the seat tests do), its real owner, which the flag's "belongs to
/// a player" test reads, and its class.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Side {
    pub id: EntityId,
    pub owner: PlayerId,
    pub real: PlayerId,
    pub class: ContentKey,
}

impl Side {
    /// `u` as seen with `owner` as its owner for the seat relation.
    pub(crate) fn of(u: &crate::world::Entity, owner: PlayerId) -> Self {
        Side { id: u.id, owner, real: u.owner, class: u.def }
    }
}

/// The seats and their relations, as the consumers ask for them.
#[derive(Clone, Copy)]
pub struct Diplomacy<'a> {
    pub players: &'a [(PlayerId, TeamId)],
    pub rel: &'a Relations,
    unlike: &'a EnemyOfAll,
}

static NO_RELATIONS: Relations = Relations::new();
static NO_UNLIKE: EnemyOfAll = EnemyOfAll::new();

impl<'a> Diplomacy<'a> {
    pub fn new(players: &'a [(PlayerId, TeamId)], rel: &'a Relations) -> Self {
        Diplomacy { players, rel, unlike: &NO_UNLIKE }
    }

    /// The same, with the units marked hostile to every other class for the unit-level tests.
    pub(crate) fn with_unlike(self, unlike: &'a EnemyOfAll) -> Self {
        Diplomacy { unlike, ..self }
    }

    /// Seats only, no mission overrides (standalone steps and tests).
    pub fn plain(players: &'a [(PlayerId, TeamId)]) -> Self {
        Diplomacy { players, rel: &NO_RELATIONS, unlike: &NO_UNLIKE }
    }

    pub fn is_seat(&self, p: PlayerId) -> bool {
        team_of(self.players, p).is_some()
    }

    /// May `u` look for enemies of its own: a seat's unit, and one that is hostile to every other class whoever owns it.
    /// Such a unit of no team picks its targets as an idle craft of a player does (read from the executable, static;
    /// Armada II family).
    pub(crate) fn fights_for_itself(&self, u: &crate::world::Entity) -> bool {
        self.is_seat(u.owner) || self.unlike.contains(u.id)
    }

    /// `a`'s own view of `b` (unconfirmed).
    pub fn view(&self, a: PlayerId, b: PlayerId) -> Relation {
        if a == b {
            return Relation::Ally;
        }
        self.rel.get(a, b).unwrap_or_else(|| default_view(self.players, a, b))
    }

    /// The worse of both views (confirmed).
    pub fn confirmed(&self, a: PlayerId, b: PlayerId) -> Relation {
        let (x, y) = (self.view(a, b), self.view(b, a));
        if rank(x) <= rank(y) { x } else { y }
    }

    /// `a` may pick `b` on its own: both are seats and a's view of b is Enemy.
    pub fn is_enemy(&self, a: PlayerId, b: PlayerId) -> bool {
        match (team_of(self.players, a), team_of(self.players, b)) {
            (Some(x), Some(y)) => a != b && self.rel.get(a, b).map_or(x != y, |view| view == Relation::Enemy),
            _ => false,
        }
    }

    /// Unit `a` may pick unit `b` on its own: when either carries the enemy-of-all-unlike flag and
    /// the other's real owner is a seat, exactly when their classes differ; else [`Self::is_enemy`]
    /// of the owners (see the module docs).
    pub(crate) fn units_enemy(&self, a: Side, b: Side) -> bool {
        self.flag_enemy(a, b).unwrap_or_else(|| self.is_enemy(a.owner, b.owner))
    }

    /// What the enemy-of-all-unlike flag says about `b` as `a`'s enemy, or `None` where the owners decide.
    fn flag_enemy(&self, a: Side, b: Side) -> Option<bool> {
        let flagged = (self.unlike.contains(a.id) && self.is_seat(b.real)) || (self.unlike.contains(b.id) && self.is_seat(a.real));
        flagged.then_some(a.class != b.class)
    }

    /// What `a`'s enemy-of-all-unlike flag says about `b` as its ally, or `None` where the owners decide.
    fn flag_ally(&self, a: Side, b: Side) -> Option<bool> {
        (self.unlike.contains(a.id) && self.is_seat(b.real)).then_some(a.class == b.class)
    }

    /// Whether unit `b` is unit `a`'s enemy, and whether it is its ally: the flag where it decides, else `a`'s owner's own
    /// view.
    pub(crate) fn units_view(&self, a: Side, b: Side) -> (bool, bool) {
        let view = self.view(a.owner, b.owner);
        (self.flag_enemy(a, b).unwrap_or(view == Relation::Enemy), self.flag_ally(a, b).unwrap_or(view == Relation::Ally))
    }

    /// May a unit of `a` be the enemy of one whose owner it takes for `b`, as far as the owners decide it? While any
    /// unit carries the enemy-of-all-unlike flag they decide nothing.
    pub(crate) fn owners_may_be_enemies(&self, a: PlayerId, b: PlayerId) -> bool {
        !self.owners_decide_enemies() || self.is_enemy(a, b)
    }

    /// Does no unit carry the enemy-of-all-unlike flag, so [`Self::units_enemy`] is [`Self::is_enemy`] of the owners?
    pub(crate) fn owners_decide_enemies(&self) -> bool {
        self.unlike.is_empty()
    }

    /// Unit `b` counts as unit `a`'s ally: when `a` carries the enemy-of-all-unlike flag and `b`'s
    /// real owner is a seat, exactly when they are of one class; else [`Self::confirmed_ally`] of
    /// the owners. Only the asking unit's flag counts, as in the engine.
    pub(crate) fn units_ally(&self, a: Side, b: Side) -> bool {
        self.flag_ally(a, b).unwrap_or_else(|| self.confirmed_ally(b.owner, a.owner))
    }

    /// Mutual allies, which share sight and count as friends in victory.
    /// Two owners that are not seats (the neutral owner, or every owner of a
    /// seatless sim) are on one side, as team equality of "no team" was before.
    pub fn confirmed_ally(&self, a: PlayerId, b: PlayerId) -> bool {
        a == b || (!self.is_seat(a) && !self.is_seat(b)) || self.confirmed(a, b) == Relation::Ally
    }
}

impl Sim {
    /// Who is allied with or hostile to whom: the seats with the relations a mission or a player set between them.
    /// The unit-level tests add [`Diplomacy::with_unlike`]. It borrows the whole match: only a caller that changes
    /// another part of the match while it holds the lookup builds it from the two fields itself.
    pub(crate) fn diplomacy(&self) -> Diplomacy<'_> {
        Diplomacy::new(&self.players, &self.relations)
    }

    pub(crate) fn set_diplomacy(&mut self, from: PlayerId, to: PlayerId, relation: Relation) -> bool {
        self.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic)
            && self.objectives.stances_may_change()
            && self.communications_peers(from, to) && !self.is_eliminated(from)
            && self.set_relation(from, to, relation)
    }

    pub(crate) fn set_relation(&mut self, from: PlayerId, to: PlayerId, relation: Relation) -> bool {
        let diplomacy = self.diplomacy();
        if from == to || !diplomacy.is_seat(from) || !diplomacy.is_seat(to) {
            return false;
        }
        let before = diplomacy.view(from, to);
        self.relations.set(from, to, relation, default_view(&self.players, from, to));
        if before != relation {
            // A changed view releases commanded attacks on the perceived seat.
            let dropped: Vec<_> = self.weapons.attacks().into_iter()
                .filter(|&(shooter, target)| {
                    self.units.get(shooter).is_some_and(|u| u.owner == from)
                        && self.perceived_owner(target) == Some(to)
                })
                .map(|(shooter, _)| shooter)
                .collect();
            self.lose_targets(&dropped);
        }
        true
    }

    /// How each craft that attacks `target`, by order or on its own, sees the owner it shows.
    pub(crate) fn views_of_target(&self, target: EntityId) -> Vec<(EntityId, Relation)> {
        let Some(shown) = self.perceived_owner(target) else { return Vec::new() };
        let teams = self.diplomacy();
        self.weapons.attackers_of(target).into_iter()
            .filter_map(|id| Some((id, teams.view(self.units.get(id)?.owner, shown))))
            .collect()
    }

    /// After `target` shows another owner: the attacks on it let go of it whose craft now sees it otherwise than in
    /// `before` ([`Self::views_of_target`] from before the change).
    pub(crate) fn end_attacks_under_a_new_view(&mut self, target: EntityId, before: &[(EntityId, Relation)]) {
        let after = self.views_of_target(target);
        let ended: Vec<_> = before.iter().filter(|row| !after.contains(row)).map(|row| row.0).collect();
        self.lose_targets(&ended);
    }

    pub(crate) fn end_attacks(&mut self, ids: &[EntityId]) {
        self.weapons.stop_attack(&self.units, PlayerId::SCRIPT, ids);
        for &id in ids {
            if let Some(u) = self.units.get_mut(id).filter(|u| u.kind == crate::world::EntityKind::Craft) {
                u.target = None;
            }
            self.approach_warp.end(id);
        }
    }
}

/// An attack on a craft or station ends when the attacker comes to see the owner it shows otherwise (enemy,
/// neutral, ally) than when the attack began, as after a capture or a change of the shown owner.
pub(crate) fn attack_ends_with_the_view(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // Measured: ordered and picked attacks, on a human's and a computer's seat. The real owner alone does not
        // count.
        Profile::Fo4 => true,
        // The attack state compares the two at every step (read from the executable, static; the Fleet Operations
        // hooks keep it).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => true,
        // Not established.
        Profile::Sta1Classic => false,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

#[cfg(test)]
#[path = "relations_tests.rs"]
mod tests;
