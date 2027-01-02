//! Movement groups (SIM-76, ADR 0011 G1, G2, G3, G4): clusters, formation
//! slots, leader, offsets, destination, move mode and pace speeds.
//!
//! A move order to more than one craft creates one or more [`Group`] records
//! in simulation state; a craft ordered alone gets no group (G1).
//!
//! Rules implemented here (all evidence: read from the executable, static,
//! not measured, TOOL-26; formation data and config keys read from data,
//! CON-59):
//!
//! - **Clustering (G1).** In ascending [`EntityId`] order, each craft joins
//!   the nearest existing cluster of the same formation whose centroid is
//!   within [`GroupRules::cluster_radius`](sta_content::GroupRules::cluster_radius)
//!   (1200 in the Armada II family, 800 in 3D in Armada I), else starts a new
//!   cluster. A split places the groups across the mean bearing at intervals
//!   of `FORMATION_SPACING * ceil(sqrt(n))`. Armada I starts at the clicked point.
//!   An order onto a wormhole gate makes no group (`crate::wormholes`).
//! - **Formations and slot assignment (G3).** When the content ships formation
//!   files (`!db.formations().is_empty()`), slots are taken in file order from
//!   the chosen formation (or [`BuiltIn::Sheet`] if no `.frm` matches). The
//!   formation is centred on the cluster's centroid, oriented along the mean
//!   of its members' headings, and each slot's offset (stored in multiples of
//!   `FORMATION_SPACING`, like `m_shipRadius`) is scaled to world units as
//!   `slot.offset * (max(largest_member_radius, 28) / m_shipRadius)` by the
//!   members' collision radius; the engine's own class radius is an accepted
//!   difference in the Armada II family (`docs/DIFFERENCES.md`). The 28-unit
//!   floor stays in `sta_sim` until moved into `GroupRules` under G12. Each slot goes to the nearest unassigned
//!   craft whose `shipType` letter appears earliest in the slot's priority list
//!   (`?` matches any craft). Content without formation files falls back to
//!   SIM-02's hard-coded formation kinds (`FORM_NONE`..`FORM_WEDGE`), and
//!   explicit SIM-02 kinds (`FORM_LINE`, `FORM_COLUMN`, `FORM_WEDGE`) stay
//!   valid and keep their SIM-02 layout on all content until UI-54 replaces
//!   the HUD formations page. Roots takes its scale from another per-class
//!   value that is not identified; INTERIM: the Armada II rule.
//! - **Leader (G2).** Armada II family: the member in the lowest-rank slot
//!   taken (first in file order on a tie; STA64's tie-break).
//! - **Move mode (G4).** Resolved from `Order::Move`'s `mode` or the content's
//!   `cfgDEFAULT_TO_FORMATION_MOVE` (`DEFAULT_TO_FORMATION_MOVE` in Armada I).
//!   SIM-76 records the mode without changing per-tick steering yet (SIM-77
//!   and SIM-79 read it).
//! - **Leaving and pace speeds (G1, G7, G9, G10).** A member given another
//!   order, removed, transferred or dying leaves its group; the group's
//!   minimum cruise and warp speeds are recomputed, and if the leader left,
//!   the lowest-rank remaining member takes over without recomputing offsets
//!   (G9, INTERIM for all profiles until TOOL-26/TOOL-27). That is stock
//!   Armada II's rule. Fleet Operations 3.2.7 and Roots choose a new leader
//!   but do not give it the order, so the group probably stops there (static;
//!   the Roots readme says the followers continue); Armada I's followers
//!   probably stop (inferred).
//! - **End of a move (G10).** `Sim::prune_groups`. Roots appears never to
//!   dissolve a group (inferred); INTERIM: the Armada II rule. A formation follower still far
//!   from the destination then flies on to its place beside the leader.

pub mod a1;
pub mod formation_move;
pub mod group_move;
pub mod pace;
mod places;
mod rules;
pub(crate) mod solids;
#[cfg(test)]
mod cluster_places_tests;
#[cfg(test)]
mod stragglers_tests;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sta_content::{BuiltIn, ContentDb, Formation, GroupRules, Profile};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Vec3};

use crate::command::{MoveMode, Order};
use crate::movement::{FORM_NONE, FORM_WEDGE, fallback_slots};
use crate::world::{Entities, Fnv, Table};
use crate::Sim;

/// Minimum formation scale radius, world units: the floor on the largest member's
/// radius (read from the executables, static, stock Armada II and Roots; moves into `sta_content::GroupRules` under G12).
pub const FORMATION_RADIUS_FLOOR: Fixed = Fixed::from_int(28);

/// First `Order::Formation::kind` value reserved for content formation file ids
/// (`m_formationID = kind - FORM_CONTENT_BASE`, for ids `0..=127`). Values
/// `0..=3` remain SIM-02's `FORM_NONE`..`FORM_WEDGE`, and `4..=6` encode
/// built-in formations (`BuiltIn::X`, `BuiltIn::Cross`, `BuiltIn::Sheet`)
/// when no matching `.frm` file exists (STA64's own encoding on seam S2).
pub const FORM_CONTENT_BASE: u8 = 128;

/// `Order::Formation::kind` value for [`BuiltIn::X`].
pub const FORM_BUILTIN_X: u8 = 4;
/// `Order::Formation::kind` value for [`BuiltIn::Cross`].
pub const FORM_BUILTIN_CROSS: u8 = 5;
/// `Order::Formation::kind` value for [`BuiltIn::Sheet`].
pub const FORM_BUILTIN_SHEET: u8 = 6;

/// Encode a [`BuiltIn`] formation as an `Order::Formation::kind` byte.
pub fn built_in_formation_kind(kind: BuiltIn) -> u8 {
    match kind {
        BuiltIn::X => FORM_BUILTIN_X,
        BuiltIn::Cross => FORM_BUILTIN_CROSS,
        BuiltIn::Sheet => FORM_BUILTIN_SHEET,
    }
}

/// Decode a [`BuiltIn`] formation from `Order::Formation::kind`.
pub fn decode_built_in_formation_kind(kind: u8) -> Option<BuiltIn> {
    match kind {
        FORM_BUILTIN_X => Some(BuiltIn::X),
        FORM_BUILTIN_CROSS => Some(BuiltIn::Cross),
        FORM_BUILTIN_SHEET => Some(BuiltIn::Sheet),
        _ => None,
    }
}

/// Encode a content formation's `m_formationID` (`0..=127`) as an
/// `Order::Formation::kind` byte.
pub fn content_formation_kind(id: i32) -> Option<u8> {
    u8::try_from(id)
        .ok()
        .filter(|&v| v < 128)
        .map(|v| FORM_CONTENT_BASE + v)
}

/// The formation kind of the engine's formation number `id` in `db`: the content's formation file of that number,
/// else the built-in X formation for 2 (read from the executable, static), else none. Content without any formation
/// file has no built-in ones either ([`Sim::formation_kind_valid`]).
pub fn engine_formation_kind(db: &sta_content::ContentDb, id: i32) -> Option<u8> {
    if db.formations().by_id(id).is_some() {
        return content_formation_kind(id);
    }
    (id == 2 && !db.formations().is_empty()).then_some(FORM_BUILTIN_X)
}

/// Decode a content formation `m_formationID` from `Order::Formation::kind`;
/// returns `None` for SIM-02 kinds (`0..=3`), built-ins (`4..=6`), and
/// unassigned values (`7..128`).
pub fn decode_content_formation_kind(kind: u8) -> Option<i32> {
    kind.checked_sub(FORM_CONTENT_BASE).map(i32::from)
}

/// Identifier of an active movement group (ADR 0011 G1). Allocated as the
/// highest active id plus one (starting at 1), so active groups are ordered
/// deterministically across every peer and ids may be reused once all active
/// groups have dissolved (leaving zero state behind).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct GroupId(pub u32);

/// Built-in formation kind of the Armada II family (mirrors
/// [`sta_content::BuiltIn`] for serde in snapshots).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BuiltInFormation {
    X = 0,
    Cross = 1,
    Sheet = 2,
}

impl From<BuiltIn> for BuiltInFormation {
    fn from(kind: BuiltIn) -> Self {
        match kind {
            BuiltIn::X => BuiltInFormation::X,
            BuiltIn::Cross => BuiltInFormation::Cross,
            BuiltIn::Sheet => BuiltInFormation::Sheet,
        }
    }
}

impl From<BuiltInFormation> for BuiltIn {
    fn from(kind: BuiltInFormation) -> Self {
        match kind {
            BuiltInFormation::X => BuiltIn::X,
            BuiltInFormation::Cross => BuiltIn::Cross,
            BuiltInFormation::Sheet => BuiltIn::Sheet,
        }
    }
}

/// Which formation a [`Group`] uses (ADR 0011 G3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroupFormation {
    /// A `.frm` formation from `ContentDb::formations()`, by `m_formationID`.
    Content(i32),
    /// A code-built Armada II family formation.
    BuiltIn(BuiltInFormation),
    /// SIM-02's hard-coded kind (`FORM_NONE`..`FORM_WEDGE`), used when the
    /// content ships no formation data.
    Fallback(u8),
}

/// Per-follower G6 stuck-slot watch and solo-planning state (SIM-77,
/// ADR 0011 G6; evidence: read from the executable, static, not measured).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FollowerState {
    /// Ticks spent farther than `stuck_far_distance` without `stuck_far_progress`.
    pub far_ticks: u32,
    /// Distance to the live slot point at the start of the current far window.
    pub far_dist: Fixed,
    /// Ticks spent farther than `stuck_near_distance` without any progress.
    pub near_ticks: u32,
    /// Distance to the live slot point at the start of the current near window.
    pub near_dist: Fixed,
    /// When `Some(p)`, this follower could not hold its slot and is planning
    /// its own route to `p` until it catches up or `p` moves > `replan_distance`.
    pub solo_target: Option<Vec3>,
}

/// One member of a movement [`Group`] (ADR 0011 G1, G2, G3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub entity: EntityId,
    /// Zero-based slot index in assignment (file) order; breaks rank ties
    /// deterministically (STA64's tie-break).
    pub slot: u16,
    /// Slot rank from the formation; lowest rank leads in the Armada II family (G2).
    pub rank: i32,
    /// Scaled slot offset in formation-local space (`+Z` forward, `+X` right,
    /// `+Y` up), world units.
    pub offset: Vec3,
    /// Per-follower G6 stuck-slot watch and solo-planning state (SIM-77).
    pub state: FollowerState,
}

/// One active movement group in simulation state (ADR 0011 G1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub id: GroupId,
    pub formation: GroupFormation,
    /// Current leader craft (G2). Always present in `members`.
    pub leader: EntityId,
    /// Active members, strictly ascending by [`Member::entity`].
    pub members: Vec<Member>,
    /// Cluster destination, world coordinates.
    pub destination: Vec3,
    /// Resolved move mode for this group (G4).
    pub mode: MoveMode,
    /// Minimum cruise speed (`max_speed`) across current members (G7).
    pub min_cruise_speed: Fixed,
    /// Minimum warp speed (`warp_speed`) across current members (G7); zero if
    /// any member cannot warp.
    pub min_warp_speed: Fixed,
    /// A mission script fleet's move ([`crate::command::Edit::ScriptFleet`]): followers at warp
    /// are paced by the group's warp minimum alone and leave warp each on its own (B1b), where
    /// a player's group keeps G7's leader-relative pace.
    pub script_fleet: bool,
    /// The stretches of a group move flown in file past a solid (G5, the solids rule), from the
    /// order on; empty when nothing stands in the way.
    pub files: Vec<solids::Stretch>,
}

impl Group {
    /// Look up `id` in this group's members.
    pub fn member(&self, id: EntityId) -> Option<&Member> {
        let i = self.members.binary_search_by_key(&id, |m| m.entity).ok()?;
        Some(&self.members[i])
    }

    pub fn contains(&self, id: EntityId) -> bool {
        self.members.binary_search_by_key(&id, |m| m.entity).is_ok()
    }

    /// The leader's own [`Member`] entry.
    pub fn leader_member(&self) -> &Member {
        self.member(self.leader).expect("group leader is always a member")
    }

    /// Whether `at`, a point on the course of the member `id`, lies as near the destination as its place there
    /// can: the places are turned with the last leg, so only their distance is known.
    pub(crate) fn has_its_place_at(&self, id: EntityId, at: Vec3) -> bool {
        let reach = |offset: Vec3| formation_move::flat_dist_xz(offset, Vec3::ZERO);
        let own = self.offset_from_leader(id).map_or(Fixed::ZERO, reach);
        formation_move::within_xz(at, self.destination, own + reach(self.leader_member().offset) + Fixed::ONE)
    }

    /// `id`'s slot offset relative to the current leader's slot offset, in
    /// formation-local space. Zero for the leader itself.
    pub fn offset_from_leader(&self, id: EntityId) -> Option<Vec3> {
        let m = self.member(id)?;
        let l = self.member(self.leader)?;
        Some(Vec3 {
            x: m.offset.x - l.offset.x,
            y: m.offset.y - l.offset.y,
            z: m.offset.z - l.offset.z,
        })
    }

    fn recompute_pace(&mut self, units: &Entities) {
        let mut min_cruise: Option<Fixed> = None;
        let mut min_warp: Option<Fixed> = None;
        for m in &self.members {
            let Some(u) = units.get(m.entity) else { continue };
            min_cruise = Some(match min_cruise {
                Some(cur) => cur.min(u.stats.max_speed),
                None => u.stats.max_speed,
            });
            min_warp = Some(match min_warp {
                Some(cur) => cur.min(u.stats.warp_speed),
                None => u.stats.warp_speed,
            });
        }
        self.min_cruise_speed = min_cruise.unwrap_or(Fixed::ZERO);
        self.min_warp_speed = min_warp.unwrap_or(Fixed::ZERO);
    }

    fn elect_leader(&mut self) {
        if let Some(best) = self.members.iter().min_by_key(|m| (m.rank, m.slot)) {
            self.leader = best.entity;
        }
        let leader = self.leader;
        if let Some(m) = self.members.iter_mut().find(|m| m.entity == leader) {
            m.state = FollowerState::default();
        }
    }
}

/// Format-60 member record (pre-SIM-77, without [`FollowerState`]).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MemberV1 {
    pub entity: EntityId,
    pub slot: u16,
    pub rank: i32,
    pub offset: Vec3,
}

/// Format-60 group record (pre-SIM-77).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct GroupV1 {
    pub id: GroupId,
    pub formation: GroupFormation,
    pub leader: EntityId,
    pub members: Vec<MemberV1>,
    pub destination: Vec3,
    pub mode: MoveMode,
    pub min_cruise_speed: Fixed,
    pub min_warp_speed: Fixed,
}

/// Format-60 wire form of [`Groups`] in snapshots (SIM-76).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct GroupsRecV1 {
    pub version: u8,
    pub groups: Vec<GroupV1>,
}

/// Wire form of [`Groups`] in snapshots (format 61, SIM-77).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct GroupsRec {
    pub version: u8,
    pub groups: Vec<Group>,
}

/// Every active movement group, ascending by [`GroupId`].
#[derive(Debug, Clone, Default)]
pub struct Groups {
    groups: Vec<Group>,
    /// Derived from the authoritative member lists. Group ids survive removals from the vector.
    membership: Table<GroupId>,
    /// The points on each craft's way that lie in a group move's file (ADR 0011 G5): kept by
    /// craft, because one whose group dissolves still flies them (`Sim::leave_stalled_files`).
    filed: Table<Vec<Vec3>>,
    warned_relative_to_ship: bool,
}

impl Groups {
    /// Whether this simulation has logged the once-per-run warning for
    /// `FORMATIONS_RELATIVE_TO_SHIP = 1` under Armada I (SIM-80, ADR 0011 G8).
    pub fn warned_a1_relative_to_ship(&self) -> bool {
        self.warned_relative_to_ship
    }
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    pub fn len(&self) -> usize {
        self.groups.len()
    }

    /// Active groups in ascending [`GroupId`] order.
    pub fn iter(&self) -> impl Iterator<Item = &Group> {
        self.groups.iter()
    }

    pub fn get(&self, id: GroupId) -> Option<&Group> {
        let i = self.groups.binary_search_by_key(&id, |g| g.id).ok()?;
        Some(&self.groups[i])
    }

    /// The group `id` currently belongs to, if any.
    pub fn of_entity(&self, id: EntityId) -> Option<&Group> {
        self.get(*self.membership.get(id)?)
    }

    /// Active group members' resolved move modes, ascending by [`EntityId`].
    pub(crate) fn move_mode_rows(&self) -> Vec<(EntityId, MoveMode)> {
        let mut rows = Vec::new();
        for g in &self.groups {
            for m in &g.members {
                rows.push((m.entity, g.mode));
            }
        }
        rows.sort_by_key(|(id, _)| *id);
        rows
    }

    /// Active group members' assigned slot targets, ascending by [`EntityId`],
    /// so the client can draw each ship's sim-assigned waypoint line.
    pub(crate) fn target_rows(&self, units: &Entities, is_a1: bool) -> Vec<(EntityId, Vec3)> {
        let mut rows = Vec::new();
        for g in &self.groups {
            if g.mode == MoveMode::Formation {
                let leader_u = units.get(g.leader);
                let anchor = leader_u
                    .and_then(|u| u.target)
                    .unwrap_or_else(|| {
                        destination_target(
                            g,
                            g.leader_member().offset,
                            leader_u.map_or(g.destination, |u| u.pos),
                            is_a1,
                        )
                    });
                let heading = if is_a1 {
                    (Fixed::ZERO, Fixed::ONE)
                } else {
                    leader_u.map_or((Fixed::ZERO, Fixed::ONE), |u| u.heading)
                };
                let leader_offset = g.leader_member().offset;
                for m in &g.members {
                    let target = if m.entity == g.leader {
                        anchor
                    } else {
                        let rel = Vec3 {
                            x: m.offset.x - leader_offset.x,
                            y: m.offset.y - leader_offset.y,
                            z: m.offset.z - leader_offset.z,
                        };
                        let rot = rotate_offset(rel, heading);
                        Vec3 {
                            x: anchor.x + rot.x,
                            y: anchor.y + rot.y,
                            z: anchor.z + rot.z,
                        }
                    };
                    rows.push((m.entity, target));
                }
            } else {
                for m in &g.members {
                    let target = units
                        .get(m.entity)
                        .and_then(|u| u.target)
                        .unwrap_or(g.destination);
                    rows.push((m.entity, target));
                }
            }
        }
        rows.sort_by_key(|(id, _)| *id);
        rows
    }

    fn alloc_id(&self) -> GroupId {
        let next = self
            .groups
            .last()
            .map_or(0, |g| g.id.0)
            .checked_add(1)
            .expect("group id overflow");
        GroupId(next)
    }

    /// Remove `ids` from their groups. In a group whose leader left, the lowest-rank member that
    /// stays takes over (G9); of a `MoveMode::Formation` group it is returned with the stored
    /// destination, which it takes over too. Pace speeds are recomputed (G7, G10). An empty group
    /// is dropped.
    ///
    /// Craft that leave together must be given together: one by one, the next of them would be
    /// handed the destination just before it leaves itself.
    pub(crate) fn leave(&mut self, ids: &[EntityId], units: &Entities, db: Option<&ContentDb>) -> Vec<(EntityId, Vec3)> {
        let armada_one = db.filter(|d| d.profile() == Profile::Sta1Classic);
        let mut takeovers = Vec::new();
        for &id in ids {
            self.membership.remove(id);
        }
        self.groups.retain_mut(|g| {
            let before = g.members.len();
            g.members.retain(|m| !ids.contains(&m.entity));
            if g.members.len() == before {
                return true;
            }
            if g.members.is_empty() {
                return false;
            }
            if ids.contains(&g.leader) {
                if let Some(db) = armada_one {
                    a1::elect_a1_leader(g, units, db);
                } else {
                    g.elect_leader();
                }
                if g.mode == MoveMode::Formation {
                    let leader_pos = units.get(g.leader).map_or(g.destination, |u| u.pos);
                    takeovers.push((g.leader, destination_target(g, g.leader_member().offset, leader_pos, armada_one.is_some())));
                }
            }
            g.recompute_pace(units);
            true
        });
        takeovers
    }

    /// Tests: put follower `id` into solo mode (ADR 0011 G6) toward `to`.
    #[cfg(test)]
    pub(crate) fn force_solo_target(&mut self, id: EntityId, to: Vec3) {
        if let Some(m) = self.groups.iter_mut().flat_map(|g| g.members.iter_mut()).find(|m| m.entity == id) {
            m.state = FollowerState { solo_target: Some(to), ..FollowerState::default() };
        }
    }

    /// Move the point `from` of a file on the way of `id` to `to`.
    pub(crate) fn move_file_point(&mut self, id: EntityId, from: Vec3, to: Vec3) {
        for p in self.filed.get_mut(id).into_iter().flatten().filter(|p| (p.x, p.z) == (from.x, from.z)) {
            *p = to;
        }
    }

    /// The points on the way of `id` that lie in a file, for the map bounds to keep in.
    pub(crate) fn file_points_mut(&mut self, id: EntityId) -> impl Iterator<Item = &mut Vec3> {
        self.filed.get_mut(id).into_iter().flatten()
    }

    /// The points on each craft's way that lie in a file, ascending.
    pub(crate) fn filed(&self) -> impl Iterator<Item = (EntityId, &[Vec3])> {
        self.filed.iter().map(|(id, points)| (id, points.as_slice()))
    }

    /// Move the solo point of follower `id` (ADR 0011 G6) to `to`, if it flies one.
    pub(crate) fn move_solo_target(&mut self, id: EntityId, to: Vec3) {
        if let Some(m) = self.groups.iter_mut().flat_map(|g| g.members.iter_mut()).find(|m| m.entity == id)
            && m.state.solo_target.is_some()
        {
            m.state.solo_target = Some(to);
        }
    }

    /// `new` flies on along the waypoints of `old`: those in a file stay marked as such, so that it
    /// can leave the file too (`Sim::leave_stalled_files`).
    pub(crate) fn hand_on_file(&mut self, old: EntityId, new: EntityId) {
        if let Some(points) = self.filed.get(old).cloned() {
            self.filed.insert(new, points);
        }
    }

    pub(crate) fn replace_member(&mut self, old: EntityId, new: EntityId, units: &Entities) {
        if let Some(points) = self.filed.remove(old) {
            self.filed.insert(new, points);
        }
        let Some(group) = self.groups.iter_mut().find(|g| g.contains(old)) else { return };
        let index = group.members.binary_search_by_key(&old, |member| member.entity).expect("member exists");
        self.membership.remove(old);
        self.membership.insert(new, group.id);
        group.members[index].entity = new;
        group.members.sort_unstable_by_key(|member| member.entity);
        if group.leader == old {
            group.leader = new;
        }
        group.recompute_pace(units);
    }

    /// Mark the groups holding any of `units` as a script fleet's move; false when none does.
    pub(crate) fn mark_script_fleet(&mut self, units: &[EntityId]) -> bool {
        let mut any = false;
        for g in &mut self.groups {
            if units.iter().any(|&id| g.contains(id)) {
                g.script_fleet = true;
                any = true;
            }
        }
        any
    }

    pub(crate) fn to_rec(&self) -> GroupsRec {
        let Groups { groups: _ /* below */, membership: _ /* derived */, filed: _ /* a record of its own */, warned_relative_to_ship: _ /* only a line in the log */ } = self;
        GroupsRec {
            version: 2,
            groups: self.groups.clone(),
        }
    }

    #[cfg(test)]
    pub(crate) fn to_v1_bytes(&self) -> Vec<u8> {
        let rec = GroupsRecV1 {
            version: 1,
            groups: self
                .groups
                .iter()
                .map(|g| GroupV1 {
                    id: g.id,
                    formation: g.formation,
                    leader: g.leader,
                    members: g
                        .members
                        .iter()
                        .map(|m| MemberV1 {
                            entity: m.entity,
                            slot: m.slot,
                            rank: m.rank,
                            offset: m.offset,
                        })
                        .collect(),
                    destination: g.destination,
                    mode: g.mode,
                    min_cruise_speed: g.min_cruise_speed,
                    min_warp_speed: g.min_warp_speed,
                })
                .collect(),
        };
        postcard::to_allocvec(&rec).expect("v1 groups serialise")
    }

    /// Upgrade a format-60 `GroupsRecV1` (pre-SIM-77) by giving every member
    /// a fresh [`FollowerState::default()`] (G6 watches start anew on load).
    pub(crate) fn from_rec_v1(
        rec: GroupsRecV1,
        units: &Entities,
        content: Option<&ContentDb>,
    ) -> Result<Groups, &'static str> {
        if rec.version != 1 {
            return Err("unknown groups record version");
        }
        let upgraded = GroupsRec {
            version: 2,
            groups: rec
                .groups
                .into_iter()
                .map(|g| Group {
                    id: g.id,
                    formation: g.formation,
                    leader: g.leader,
                    members: g
                        .members
                        .into_iter()
                        .map(|m| Member {
                            entity: m.entity,
                            slot: m.slot,
                            rank: m.rank,
                            offset: m.offset,
                            state: FollowerState::default(),
                        })
                        .collect(),
                    destination: g.destination,
                    mode: g.mode,
                    min_cruise_speed: g.min_cruise_speed,
                    min_warp_speed: g.min_warp_speed,
                    script_fleet: false,
                    files: Vec::new(),
                })
                .collect(),
        };
        Self::from_rec(upgraded, units, content)
    }

    pub(crate) fn from_rec(
        rec: GroupsRec,
        units: &Entities,
        content: Option<&ContentDb>,
    ) -> Result<Groups, &'static str> {
        if rec.version != 2 {
            return Err("unknown groups record version");
        }
        let has_formations = content.is_some_and(|db| !db.formations().is_empty());
        let mut membership = Table::new();
        let mut prev_id: Option<GroupId> = None;
        for g in &rec.groups {
            if g.id.0 == 0 {
                return Err("group id out of range");
            }
            if prev_id.is_some_and(|p| g.id <= p) {
                return Err("groups out of order");
            }
            prev_id = Some(g.id);
            match g.formation {
                GroupFormation::Content(id) => {
                    if !content.is_some_and(|db| db.formations().by_id(id).is_some()) {
                        return Err("unknown content formation id");
                    }
                }
                GroupFormation::BuiltIn(_) => {
                    if !has_formations {
                        return Err("built-in formation without formation content");
                    }
                }
                GroupFormation::Fallback(k) => {
                    if k > FORM_WEDGE {
                        return Err("unknown fallback formation kind");
                    }
                }
            }
            if g.members.is_empty() {
                return Err("empty group");
            }
            if g.min_cruise_speed < Fixed::ZERO || g.min_warp_speed < Fixed::ZERO {
                return Err("negative group pace speed");
            }
            if g.files.iter().any(|f| f.gap <= Fixed::ZERO) {
                return Err("a file without room between its craft");
            }
            if g.members.windows(2).any(|w| w[0].entity >= w[1].entity) {
                return Err("group members out of order");
            }
            let mut seen_slots = BTreeSet::new();
            for m in &g.members {
                if units.get(m.entity).is_none() {
                    return Err("group member does not exist");
                }
                if membership.insert(m.entity, g.id).is_some() {
                    return Err("entity belongs to more than one group");
                }
                if !seen_slots.insert(m.slot) {
                    return Err("duplicate slot in group");
                }
                if m.state.far_dist < Fixed::ZERO || m.state.near_dist < Fixed::ZERO {
                    return Err("negative follower watch distance");
                }
            }
            if !g.contains(g.leader) {
                return Err("group leader is not a member");
            }
        }
        Ok(Groups { groups: rec.groups, membership, filed: Table::default(), warned_relative_to_ship: false })
    }

    /// The points in files ([`Groups::filed`]) of a snapshot.
    pub(crate) fn restore_filed(&mut self, rows: Vec<(EntityId, Vec<Vec3>)>, units: &Entities) -> Option<()> {
        if rows.iter().any(|(id, points)| points.is_empty() || units.get(*id).is_none()) {
            return None;
        }
        self.filed = Table::from_rows(rows)?;
        Some(())
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        for (id, points) in self.filed.iter() {
            h.str("filed");
            h.u64(u64::from(id.0));
            h.u64(points.len() as u64);
            for f in points.iter().flat_map(|p| [p.x, p.y, p.z]) {
                h.fixed(f);
            }
        }
        if self.groups.is_empty() {
            return;
        }
        h.str("groups-v2");
        h.u64(self.groups.len() as u64);
        for g in &self.groups {
            h.u64(u64::from(g.id.0));
            match g.formation {
                GroupFormation::Content(id) => {
                    h.u64(1);
                    h.u64(id as u32 as u64);
                }
                GroupFormation::BuiltIn(b) => {
                    h.u64(2);
                    h.u64(b as u64);
                }
                GroupFormation::Fallback(k) => {
                    h.u64(3);
                    h.u64(u64::from(k));
                }
            }
            h.u64(u64::from(g.leader.0));
            h.u64(match g.mode {
                MoveMode::Formation => 1,
                MoveMode::Group => 2,
            });
            for f in [
                g.destination.x,
                g.destination.y,
                g.destination.z,
                g.min_cruise_speed,
                g.min_warp_speed,
            ] {
                h.fixed(f);
            }
            if g.script_fleet {
                h.str("script-fleet");
            }
            if !g.files.is_empty() {
                h.str("files");
                h.u64(g.files.len() as u64);
                for f in &g.files {
                    for x in [f.from.x, f.from.y, f.from.z, f.to.x, f.to.y, f.to.z, f.gap] {
                        h.fixed(x);
                    }
                }
            }
            h.u64(g.members.len() as u64);
            for m in &g.members {
                h.u64(u64::from(m.entity.0));
                h.u64(u64::from(m.slot));
                h.u64(m.rank as u32 as u64);
                for f in [m.offset.x, m.offset.y, m.offset.z] {
                    h.fixed(f);
                }
                h.u64(u64::from(m.state.far_ticks));
                h.fixed(m.state.far_dist);
                h.u64(u64::from(m.state.near_ticks));
                h.fixed(m.state.near_dist);
                match m.state.solo_target {
                    Some(p) => {
                        h.u64(1);
                        for f in [p.x, p.y, p.z] {
                            h.fixed(f);
                        }
                    }
                    None => h.u64(0),
                }
            }
        }
    }
}

/// The place at `g`'s stored destination for a member with slot offset `offset`, coming from `from`:
/// for a newly promoted leader taking the destination over (G9), and for a straggler without a leader.
fn destination_target(g: &Group, offset: Vec3, from: Vec3, is_a1: bool) -> Vec3 {
    if !is_a1 && matches!(g.formation, GroupFormation::Fallback(FORM_NONE)) {
        return g.destination;
    }
    let bearing = if is_a1 {
        (Fixed::ZERO, Fixed::ONE)
    } else {
        unit_vec_xz(g.destination.x - from.x, g.destination.z - from.z)
            .unwrap_or((Fixed::ZERO, Fixed::ONE))
    };
    let rot = rotate_offset(offset, bearing);
    Vec3 {
        x: g.destination.x + rot.x,
        y: g.destination.y + rot.y,
        z: g.destination.z + rot.z,
    }
}

/// Rotate a formation-local offset (`+Z` forward, `+X` right, `+Y` up) into
/// world space for a unit XZ `heading = (fx, fz)` (Direct3D left-handed XZ,
/// matching `movement.rs`).
pub fn rotate_offset(offset: Vec3, heading: (Fixed, Fixed)) -> Vec3 {
    let (fx, fz) = heading;
    Vec3 {
        x: fx * offset.z + fz * offset.x,
        y: offset.y,
        z: fz * offset.z - fx * offset.x,
    }
}

/// Squared XZ distance in raw fixed-point bits, exact and overflow-free.
pub(crate) fn dist_sq_xz(a: Vec3, b: Vec3) -> u128 {
    let dx = a.x.to_bits().abs_diff(b.x.to_bits()) as u128;
    let dz = a.z.to_bits().abs_diff(b.z.to_bits()) as u128;
    dx.saturating_mul(dx).saturating_add(dz.saturating_mul(dz))
}

/// Unit XZ vector of `(dx, dz)` without `Fixed * Fixed` overflow on large maps;
/// `None` when both components are zero.
pub(crate) fn unit_vec_xz(dx: Fixed, dz: Fixed) -> Option<(Fixed, Fixed)> {
    if dx == Fixed::ZERO && dz == Fixed::ZERO {
        return None;
    }
    let ax = dx.to_bits().unsigned_abs() as u128;
    let az = dz.to_bits().unsigned_abs() as u128;
    let len_bits = ax.saturating_mul(ax).saturating_add(az.saturating_mul(az)).isqrt();
    if len_bits == 0 {
        return None;
    }
    let hx = (((dx.to_bits() as i128) << 32) / (len_bits as i128)) as i64;
    let hz = (((dz.to_bits() as i128) << 32) / (len_bits as i128)) as i64;
    Some((Fixed::from_bits(hx), Fixed::from_bits(hz)))
}

/// Exact integer `ceil(sqrt(n))`.
fn ceil_sqrt(n: usize) -> i32 {
    if n == 0 {
        return 0;
    }
    let r = n.isqrt();
    if r * r == n { r as i32 } else { (r + 1) as i32 }
}

pub(crate) fn ship_type_char(db: Option<&ContentDb>, def: ContentKey) -> Option<char> {
    db?.unit(def)?
        .stats
        .ship_type
        .as_deref()?
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase())
}

/// Position of `ship_char` in a slot's priority list (0 is highest priority).
/// `?` matches any craft; `-` is an unused entry; no match returns `ship_types.len()`.
fn slot_priority(ship_types: &[char], ship_char: Option<char>) -> usize {
    for (idx, &ch) in ship_types.iter().enumerate() {
        if ch == '-' {
            continue;
        }
        if ch == '?' {
            return idx;
        }
        if let Some(sc) = ship_char && ch.to_ascii_uppercase() == sc {
            return idx;
        }
    }
    ship_types.len()
}

/// A cluster formed during one move order before slot assignment.
struct Cluster {
    formation: u8,
    members: Vec<EntityId>,
    sum_x: Fixed,
    sum_y: Fixed,
    sum_z: Fixed,
}

impl Cluster {
    fn centroid(&self) -> Vec3 {
        let n = Fixed::from_int(self.members.len() as i32);
        Vec3 { x: self.sum_x / n, y: self.sum_y / n, z: self.sum_z / n }
    }
}

/// Group `ids` (ascending, all present) into clusters by same formation and
/// nearest centroid within `cluster_radius` (ADR 0011 G1; evidence: read from
/// the executable, static, not measured).
fn build_clusters(sim: &Sim, ids: &[EntityId], cluster_radius: Fixed, is_a1: bool) -> Vec<Cluster> {
    let r = cluster_radius.to_bits().max(0) as u128;
    let r_sq = r.saturating_mul(r);
    let mut clusters: Vec<Cluster> = Vec::new();
    for &id in ids {
        let pos = sim.unit(id).map_or(Vec3::ZERO, |u| u.pos);
        let form = sim.movement.course(id).map_or(FORM_NONE, |c| c.formation);
        let best = clusters
            .iter()
            .enumerate()
            .filter(|(_, c)| c.formation == form)
            .filter_map(|(idx, c)| {
                let centroid = c.centroid();
                let distance = if is_a1 { a1::dist_sq_xyz(pos, centroid) } else { dist_sq_xz(pos, centroid) };
                let near = if is_a1 { distance < r_sq } else { distance <= r_sq };
                near.then_some((distance, idx))
            })
            .min();
        if let Some((_, idx)) = best {
            let c = &mut clusters[idx];
            c.members.push(id);
            c.sum_x = c.sum_x + pos.x;
            c.sum_y = c.sum_y + pos.y;
            c.sum_z = c.sum_z + pos.z;
        } else {
            clusters.push(Cluster {
                formation: form,
                members: vec![id],
                sum_x: pos.x,
                sum_y: pos.y,
                sum_z: pos.z,
            });
        }
    }
    clusters
}

/// Side-by-side destinations for the clusters of one move order (ADR 0011 G1):
/// shifted by `FORMATION_SPACING * ceil(sqrt(n))` across the mean bearing from
/// all ordered craft to `to`.
fn cluster_destinations(clusters: &[Cluster], to: Vec3, spacing: Fixed) -> Vec<Vec3> {
    if clusters.len() <= 1 {
        return vec![to; clusters.len()];
    }
    let total_n: usize = clusters.iter().map(|c| c.members.len()).sum();
    let total_nf = Fixed::from_int(total_n as i32);
    let (mut sx, mut sz) = (Fixed::ZERO, Fixed::ZERO);
    for c in clusters {
        sx = sx + c.sum_x;
        sz = sz + c.sum_z;
    }
    let (mean_x, mean_z) = (sx / total_nf, sz / total_nf);
    let (fx, fz) = unit_vec_xz(to.x - mean_x, to.z - mean_z).unwrap_or((Fixed::ZERO, Fixed::ONE));
    // Perpendicular to the right across the mean bearing (+X when facing +Z).
    let (rx, rz) = (fz, -fx);

    // Order clusters left-to-right across the mean bearing so side-by-side
    // destinations do not make clusters cross paths (tie-break: creation order).
    let mut order: Vec<usize> = (0..clusters.len()).collect();
    order.sort_by_key(|&i| {
        let c = clusters[i].centroid();
        let lat = (c.x - mean_x) * rx + (c.z - mean_z) * rz;
        (lat, i)
    });

    let widths: Vec<Fixed> = order
        .iter()
        .map(|&i| spacing * Fixed::from_int(ceil_sqrt(clusters[i].members.len())))
        .collect();
    let total_width = widths.iter().copied().fold(Fixed::ZERO, |a, b| a + b);
    let half = Fixed::from_int(2);
    let mut cursor = -total_width / half;

    let mut dests = vec![to; clusters.len()];
    for (&cluster_idx, &w) in order.iter().zip(&widths) {
        let shift = cursor + w / half;
        dests[cluster_idx] = Vec3 {
            x: to.x + rx * shift,
            y: to.y,
            z: to.z + rz * shift,
        };
        cursor = cursor + w;
    }
    dests
}

/// Assign formation slots for a cluster under the Armada II family rules
/// (ADR 0011 G2, G3; evidence: read from data and the executable, static, not
/// measured). Returns `(members sorted by EntityId, leader)`.
fn assign_content_slots(
    sim: &Sim,
    db: &ContentDb,
    formation: &Formation,
    members_ids: &[EntityId],
    centroid: Vec3,
    cluster_dest: Vec3,
    spacing: Fixed,
) -> (Vec<Member>, EntityId) {
    // Mean of members' headings, falling back to bearing toward destination, then +Z.
    let (mut hx, mut hz) = (Fixed::ZERO, Fixed::ZERO);
    for &id in members_ids {
        if let Some(u) = sim.unit(id) {
            hx = hx + u.heading.0;
            hz = hz + u.heading.1;
        }
    }
    let mean_heading = unit_vec_xz(hx, hz)
        .or_else(|| unit_vec_xz(cluster_dest.x - centroid.x, cluster_dest.z - centroid.z))
        .unwrap_or((Fixed::ZERO, Fixed::ONE));

    // Scale by largest member radius over m_shipRadius (G3; floor 28; which radius: `docs/DIFFERENCES.md`).
    // Both `slot.offset` and `formation.radius` are in multiples of `FORMATION_SPACING`, so
    // `slot.offset * (max_r / formation.radius)` scales directly to world units without
    // multiplying and dividing by `spacing`.
    let max_r = members_ids
        .iter()
        .map(|&id| sim.unit(id).map_or(Fixed::ZERO, |u| sim.full_radius(u.def)))
        .fold(FORMATION_RADIUS_FLOOR, Fixed::max);
    let scale = if formation.radius > Fixed::ZERO {
        max_r / formation.radius
    } else {
        spacing
    };

    // Overflow grid placed strictly behind every defined slot (`z <= min_slot_z - 1`)
    // so an overflow craft can never share coordinates with a defined formation slot
    // (STA64's own overflow rule; INTERIM, not measured).
    let overflow_count = members_ids.len().saturating_sub(formation.slots.len());
    let overflow_cols = ceil_sqrt(overflow_count).max(1) as usize;
    let back_z = formation
        .slots
        .iter()
        .map(|s| s.offset.z)
        .fold(Fixed::ZERO, Fixed::min)
        - Fixed::ONE;
    let max_defined_rank = formation.slots.iter().map(|s| s.rank).max().unwrap_or(0);
    let any_type = ['?', '-', '-', '-', '-', '-', '-'];

    let mut remaining: Vec<(EntityId, Vec3, Option<char>)> = members_ids
        .iter()
        .map(|&id| {
            let (pos, ship_ch) = sim.unit(id).map_or((Vec3::ZERO, None), |u| {
                (u.pos, ship_type_char(Some(db), u.def))
            });
            (id, pos, ship_ch)
        })
        .collect();

    let mut assigned = Vec::with_capacity(members_ids.len());
    for slot_idx in 0..members_ids.len() {
        let (rank, raw_offset, ship_types) = if slot_idx < formation.slots.len() {
            let s = &formation.slots[slot_idx];
            (s.rank, s.offset, s.ship_types)
        } else {
            let k = slot_idx - formation.slots.len();
            let row = k / overflow_cols;
            let col = k % overflow_cols;
            let row_len = (overflow_count - row * overflow_cols).min(overflow_cols);
            let half = Fixed::from_int(row_len as i32 - 1) / Fixed::from_int(2);
            let ox = Fixed::from_int(col as i32) - half;
            let oz = back_z - Fixed::from_int(row as i32);
            let extra = k as i32 + 1;
            (max_defined_rank.saturating_add(extra), Vec3 { x: ox, y: Fixed::ZERO, z: oz }, any_type)
        };
        let local_offset = Vec3 {
            x: raw_offset.x * scale,
            y: raw_offset.y * scale,
            z: raw_offset.z * scale,
        };
        let rotated = rotate_offset(local_offset, mean_heading);
        let slot_world = Vec3 {
            x: centroid.x + rotated.x,
            y: centroid.y + rotated.y,
            z: centroid.z + rotated.z,
        };

        let pick = remaining
            .iter()
            .enumerate()
            .min_by_key(|(_, (id, pos, ship_ch))| {
                (slot_priority(&ship_types, *ship_ch), dist_sq_xz(*pos, slot_world), *id)
            })
            .map(|(i, _)| i)
            .expect("remaining is non-empty");
        let (entity, _, _) = remaining.remove(pick);
        assigned.push(Member {
            entity,
            slot: slot_idx as u16,
            rank,
            offset: local_offset,
            state: FollowerState::default(),
        });
    }

    // Leader is the craft in the lowest-rank slot taken (first in file order on a tie, G2).
    let leader = assigned
        .iter()
        .min_by_key(|m| (m.rank, m.slot))
        .expect("cluster has at least one member")
        .entity;
    assigned.sort_by_key(|m| m.entity);
    (assigned, leader)
}

impl Sim {
    /// Active movement groups (ADR 0011 G1).
    pub fn groups(&self) -> &Groups {
        &self.groups
    }

    /// The movement group `id` belongs to, if any.
    pub fn group_of(&self, id: EntityId) -> Option<&Group> {
        self.groups.of_entity(id)
    }

    /// Resolved group-movement rules for the mounted content (or Native defaults).
    pub(crate) fn group_rules(&self) -> GroupRules {
        self.content
            .as_deref()
            .map_or_else(|| GroupRules::defaults(Profile::Native), ContentDb::group_rules)
    }

    /// The units a move, stop or formation order of `player` takes, ascending:
    /// not welding (a stop ignores that), alive, able to move, and the
    /// player's own (scripts and the bench may order any).
    pub(crate) fn movers(&self, player: PlayerId, units: &[EntityId], stop: bool) -> Vec<EntityId> {
        let mut ids: Vec<EntityId> = units
            .iter()
            .copied()
            .filter(|&id| {
                (stop || !self.production.is_welding(id))
                    && self
                        .unit(id)
                        .is_some_and(|u| u.orderable() && (!player.is_player() || u.owner == player))
            })
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// Whether `Order::Formation { kind }` is valid for the mounted content
    /// (ADR 0011 G3): SIM-02's `FORM_NONE`..`FORM_WEDGE` (`0..=3`) stay valid
    /// on every profile until UI-54 replaces the HUD formations page; values
    /// `>= FORM_CONTENT_BASE` select a content `.frm` formation by its
    /// `m_formationID` when the content ships formation files.
    pub(crate) fn formation_kind_valid(&self, kind: u8) -> bool {
        if kind <= FORM_WEDGE {
            return true;
        }
        if decode_built_in_formation_kind(kind).is_some() {
            return self
                .content
                .as_deref()
                .is_some_and(|db| !db.formations().is_empty());
        }
        let Some(fid) = decode_content_formation_kind(kind) else {
            return false;
        };
        self.content
            .as_deref()
            .is_some_and(|db| !db.formations().is_empty() && db.formations().by_id(fid).is_some())
    }

    /// The move mode `id`'s current move runs under: its group's mode if it is
    /// in a group, else the content's default for a moving craft (ADR 0011 G4).
    /// `None` when the craft is idle or the sim has no content.
    pub fn move_mode(&self, id: EntityId) -> Option<MoveMode> {
        if let Some(g) = self.groups.of_entity(id) {
            return Some(g.mode);
        }
        let db = self.content.as_ref()?;
        let unit = self.unit(id)?;
        let moving =
            unit.target.is_some() || self.movement.course(id).is_some_and(|c| !c.waypoints.is_empty());
        moving.then(|| MoveMode::resolve(None, &db.group_rules()))
    }

    /// Remove `id` from its group, and if a new leader takes over a formation
    /// group, give it the stored destination (G9).
    pub(crate) fn leave_group(&mut self, id: EntityId) {
        self.leave_groups(&[id]);
    }

    /// [`Sim::leave_group`] of the craft of one order, all at once: none of them takes over.
    pub(crate) fn leave_groups(&mut self, ids: &[EntityId]) {
        for (new_leader, dest) in self.groups.leave(ids, &self.units, self.content.as_deref()) {
            if formation_move::is_formation_move_profile(self.content.as_deref())
                && let Some(u) = self.units.get_mut(new_leader)
            {
                u.target = Some(dest);
            }
        }
    }

    /// Create movement group(s) for a move order to `ids` (ascending, non-empty)
    /// and return each craft's initial route `(id, waypoints)` (non-empty).
    ///
    /// - One craft (`ids.len() == 1`) leaves any old group (when starting
    ///   immediately) and gets no group (G1).
    /// - More than one craft clusters by formation and `cluster_radius`,
    ///   assigns side-by-side destinations and formation slots (G1, G2, G3, G4),
    ///   and records each cluster as a [`Group`] when the move starts now.
    /// - In `MoveMode::Group` (Armada II family), followers receive the leader's
    ///   captured route shifted by each leg's rotated offset (G5, SIM-79).
    pub(crate) fn plan_group_move(
        &mut self,
        ids: &[EntityId],
        to: Vec3,
        queue: bool,
        mode: Option<MoveMode>,
    ) -> Vec<(EntityId, Vec<Vec3>)> {
        let is_idle = |sim: &Sim, id: EntityId| {
            sim.unit(id).is_some_and(|u| u.target.is_none()) && sim.weapons.attack_of(id).is_none()
        };

        if ids.len() < 2 {
            let id = ids[0];
            if !queue || is_idle(self, id) {
                self.leave_group(id);
            }
            return vec![(id, vec![to])];
        }

        // INTERIM / known gap (SIM-76): a queued multi-craft move appends
        // shifted destinations to each craft's waypoints without creating a
        // queued group record; in a mixed batch (some busy, some idle), idle
        // craft start moving immediately without forming a new group.
        let start_now = !queue || ids.iter().all(|&id| is_idle(self, id));
        if start_now {
            self.leave_groups(ids);
        } else {
            // Queued move on a mixed batch: any idle craft starts now and leaves its old group.
            let idle: Vec<EntityId> = ids.iter().copied().filter(|&id| is_idle(self, id)).collect();
            self.leave_groups(&idle);
        }

        // No group onto a gate: each craft flies to the gate itself (G1). A gate closed to their
        // owner, or beyond the map's edge and out of reach of them all, is an ordinary point.
        let gates = self.paired_gates();
        let onto_gate = |sim: &Sim, dest: Vec3| {
            ids.iter().all(|&id| sim.units.get(id).is_some_and(|u| crate::wormholes::enters_gate_at(&gates, dest, u.owner)))
                && ids.iter().any(|&id| sim.units.get(id).is_some_and(|u| sim.gate_takes_from_the_map(&gates, u, dest)))
        };
        if onto_gate(self, to) {
            return ids.iter().map(|&id| (id, vec![to])).collect();
        }

        let rules = self.group_rules();
        let resolved_mode = MoveMode::resolve(mode, &rules);
        let has_formations = self.content.as_deref().is_some_and(|db| !db.formations().is_empty());

        let is_a1 = a1::is_a1_profile(self.content.as_deref());
        if is_a1 && rules.formations_relative_to_ship && !self.groups.warned_relative_to_ship {
            self.groups.warned_relative_to_ship = true;
            eprintln!(
                "warning: FORMATIONS_RELATIVE_TO_SHIP = 1 is not measured for Armada I; \
                 keeping axis-aligned offsets (behaviour of 0)"
            );
        }

        let clusters = build_clusters(self, ids, rules.cluster_radius, is_a1);
        let dests = if is_a1 {
            a1::cluster_destinations(self, &clusters, ids, to, rules.formation_spacing)
        } else {
            cluster_destinations(&clusters, to, rules.formation_spacing)
        };

        let mut targets: Vec<(EntityId, Vec<Vec3>)> = Vec::with_capacity(ids.len());
        let apart = self.content.as_deref().is_some_and(|db| rules::cluster_places_are_kept_apart(db.profile()));
        let mut given = places::Places::default();
        for (cluster, cluster_dest) in clusters.into_iter().zip(dests) {
            let centroid = cluster.centroid();
            let bearing = if is_a1 {
                (Fixed::ZERO, Fixed::ONE)
            } else {
                unit_vec_xz(cluster_dest.x - centroid.x, cluster_dest.z - centroid.z)
                    .unwrap_or((Fixed::ZERO, Fixed::ONE))
            };

            // Explicit SIM-02 kinds (`FORM_LINE`, `FORM_COLUMN`, `FORM_WEDGE`)
            // keep their SIM-02 layout on every profile until UI-54 replaces
            // the HUD formations page. `FORM_NONE` (0) uses content formation 0
            // (else BuiltIn::Sheet) when formation files exist, or SIM-02's
            // unspread move otherwise. Under Armada I (`Sta1Classic`), G3
            // uses a square grid of `ceil(sqrt(n))` cells aligned to map axes.
            let gate_dest = onto_gate(self, cluster_dest);
            let explicit_sim02 = cluster.formation > FORM_NONE && cluster.formation <= FORM_WEDGE;
            let (formation_tag, members, leader) = if gate_dest {
                // A group ordered onto a wormhole gate must target the gate's
                // centre so every member enters the gate (wormholes.rs).
                let raw = fallback_slots(FORM_NONE, cluster.members.len());
                let members: Vec<Member> = cluster
                    .members
                    .iter()
                    .zip(raw)
                    .enumerate()
                    .map(|(i, (&entity, (fwd, lat)))| Member {
                        entity,
                        slot: i as u16,
                        rank: i as i32,
                        offset: Vec3 { x: lat, y: Fixed::ZERO, z: fwd },
                        state: FollowerState::default(),
                    })
                    .collect();
                let leader = members[0].entity;
                (GroupFormation::Fallback(FORM_NONE), members, leader)
            } else if is_a1 {
                let (members, leader) =
                    a1::assign_a1_slots(self, &cluster.members, rules.formation_spacing);
                (GroupFormation::Fallback(FORM_NONE), members, leader)
            } else if has_formations && !explicit_sim02 {
                let db = self.content.as_deref().expect("checked above");
                if let Some(built_kind) = decode_built_in_formation_kind(cluster.formation) {
                    let built = Formation::built_in(built_kind, cluster.members.len());
                    let (members, leader) = assign_content_slots(
                        self,
                        db,
                        &built,
                        &cluster.members,
                        centroid,
                        cluster_dest,
                        rules.formation_spacing,
                    );
                    (GroupFormation::BuiltIn(built_kind.into()), members, leader)
                } else {
                    let requested_id = decode_content_formation_kind(cluster.formation).unwrap_or(0);
                    if let Some(f) = db.formations().by_id(requested_id) {
                        let (members, leader) = assign_content_slots(
                            self,
                            db,
                            f,
                            &cluster.members,
                            centroid,
                            cluster_dest,
                            rules.formation_spacing,
                        );
                        (GroupFormation::Content(f.id.expect("file formation has id")), members, leader)
                    } else {
                        let built = Formation::built_in(BuiltIn::Sheet, cluster.members.len());
                        let (members, leader) = assign_content_slots(
                            self,
                            db,
                            &built,
                            &cluster.members,
                            centroid,
                            cluster_dest,
                            rules.formation_spacing,
                        );
                        (GroupFormation::BuiltIn(BuiltInFormation::Sheet), members, leader)
                    }
                }
            } else if !explicit_sim02 {
                // Non-A1 content without formation files and no explicit SIM-02
                // kind: spread with `BuiltIn::Sheet` so a group never stacks on
                // one point (stored as `Fallback(FORM_NONE)` to keep snapshot compatibility).
                let built = Formation::built_in(BuiltIn::Sheet, cluster.members.len());
                let (members, leader) = if let Some(db) = self.content.as_deref() {
                    assign_content_slots(
                        self,
                        db,
                        &built,
                        &cluster.members,
                        centroid,
                        cluster_dest,
                        rules.formation_spacing,
                    )
                } else {
                    let members: Vec<Member> = cluster
                        .members
                        .iter()
                        .zip(built.slots.iter())
                        .enumerate()
                        .map(|(i, (&entity, s))| Member {
                            entity,
                            slot: i as u16,
                            rank: s.rank,
                            offset: Vec3 {
                                x: s.offset.x * rules.formation_spacing,
                                y: s.offset.y * rules.formation_spacing,
                                z: s.offset.z * rules.formation_spacing,
                            },
                            state: FollowerState::default(),
                        })
                        .collect();
                    let leader = members[0].entity;
                    (members, leader)
                };
                (GroupFormation::Fallback(FORM_NONE), members, leader)
            } else {
                // Explicit SIM-02 kind (1..=3) on content without formation data.
                let kind = cluster.formation;
                let raw = fallback_slots(kind, cluster.members.len());
                let members: Vec<Member> = cluster
                    .members
                    .iter()
                    .zip(raw)
                    .enumerate()
                    .map(|(i, (&entity, (fwd, lat)))| Member {
                        entity,
                        slot: i as u16,
                        rank: i as i32,
                        offset: Vec3 { x: lat, y: Fixed::ZERO, z: fwd },
                        state: FollowerState::default(),
                    })
                    .collect();
                let leader = members[0].entity;
                (GroupFormation::Fallback(kind), members, leader)
            };

            let has_offsets = !gate_dest;
            // Content `.frm` files can define dozens of slots centred across the full
            // table, leaving the first few taken slots far behind `(0, 0, 0)`. Centre
            // the taken slots' layout on `cluster_dest` (G3) so the group moves to the
            // clicked destination instead of stopping short or flying backwards.
            let layout_centre = if matches!(formation_tag, GroupFormation::Content(_)) && !members.is_empty() {
                let n = Fixed::from_int(members.len() as i32);
                let sum = members.iter().fold(Vec3::ZERO, |acc, m| Vec3 {
                    x: acc.x + m.offset.x,
                    y: acc.y + m.offset.y,
                    z: acc.z + m.offset.z,
                });
                Vec3 { x: sum.x / n, y: sum.y / n, z: sum.z / n }
            } else {
                Vec3::ZERO
            };
            // Where a craft of this cluster comes to rest, relative to the cluster's destination.
            let place = |offset: Vec3| {
                let rel = Vec3 {
                    x: offset.x - layout_centre.x,
                    y: offset.y - layout_centre.y,
                    z: offset.z - layout_centre.z,
                };
                rotate_offset(rel, bearing)
            };
            let cluster_dest = if has_offsets && apart {
                let places: Vec<(Vec3, Fixed)> = members
                    .iter()
                    .map(|m| (place(m.offset), self.unit(m.entity).map_or(Fixed::ZERO, |u| self.body_radius(u.def))))
                    .collect();
                let keeps = self.keeps_among(members.iter().map(|m| m.entity));
                given.settle(self, cluster_dest, to, (bearing.1, -bearing.0), &places, keeps)
            } else {
                cluster_dest
            };
            let leader_offset = members
                .iter()
                .find(|m| m.entity == leader)
                .map_or(Vec3::ZERO, |m| m.offset);
            let mut files = Vec::new();
            if resolved_mode == MoveMode::Group && start_now {
                let leader_dest = if has_offsets {
                    places::add(cluster_dest, place(leader_offset))
                } else {
                    cluster_dest
                };
                let planned = self.group_move_routes(
                    &members,
                    leader,
                    leader_dest,
                    cluster_dest,
                    has_offsets,
                );
                targets.extend(planned.routes);
                files = planned.files;
                for (id, points) in planned.filed {
                    let points = points.into_iter().map(|p| self.clamp_move_goal(p)).collect();
                    self.groups.filed.insert(id, points);
                }
            } else {
                for m in &members {
                    let target = if !has_offsets {
                        cluster_dest
                    } else {
                        places::add(cluster_dest, place(m.offset))
                    };
                    targets.push((m.entity, vec![target]));
                }
            }

            if start_now {
                let id = self.groups.alloc_id();
                let mut group = Group {
                    id,
                    formation: formation_tag,
                    leader,
                    members,
                    destination: cluster_dest,
                    mode: resolved_mode,
                    min_cruise_speed: Fixed::ZERO,
                    min_warp_speed: Fixed::ZERO,
                    script_fleet: false,
                    files,
                };
                group.recompute_pace(&self.units);
                for member in &group.members {
                    self.groups.membership.insert(member.entity, group.id);
                }
                self.groups.groups.push(group);
            }
        }

        targets.sort_by_key(|(id, _)| *id);
        targets
    }

    /// `leader` flies to `destination` with every craft of `places` in its place beside it (relative to the leader,
    /// [`Member::offset`]'s axes), as one formation move. Craft in another group leave it.
    pub(crate) fn fly_in_places(&mut self, leader: EntityId, places: &[(EntityId, Vec3)], destination: Vec3) {
        let mut offsets = vec![(leader, Vec3::ZERO)];
        offsets.extend_from_slice(places);
        let ids: Vec<EntityId> = offsets.iter().map(|o| o.0).collect();
        self.leave_groups(&ids);
        let mut members: Vec<Member> = offsets.into_iter().enumerate()
            .map(|(i, (entity, offset))| Member { entity, slot: i as u16, rank: i as i32, offset, state: FollowerState::default() })
            .collect();
        members.sort_unstable_by_key(|m| m.entity);
        let mut group = Group {
            id: self.groups.alloc_id(),
            formation: GroupFormation::Fallback(FORM_NONE),
            leader,
            members,
            destination,
            mode: MoveMode::Formation,
            min_cruise_speed: Fixed::ZERO,
            min_warp_speed: Fixed::ZERO,
            script_fleet: false,
            files: Vec::new(),
        };
        group.recompute_pace(&self.units);
        for member in &group.members {
            self.groups.membership.insert(member.entity, group.id);
        }
        self.groups.groups.push(group);
        self.set_target(leader, Some(destination));
    }

    /// A member given another order leaves its group (ADR 0011 G1, G10).
    /// Called after any accepted order in `Sim::apply`. Exhaustive over `Order`
    /// so every new order variant must explicitly decide whether it leaves or
    /// keeps a movement group.
    pub(crate) fn groups_after_order(&mut self, player: PlayerId, order: &Order) {
        if self.groups.is_empty() {
            return;
        }
        let units: &[EntityId] = match order {
            Order::GiftUnits { .. } | Order::GiftResource { .. } | Order::SetDiplomacy { .. } | Order::SetAlliedVictory(_) => return,
            // Handled by `plan_group_move` before targets are written.
            Order::Move { .. } | Order::MoveWarp { .. } => return,
            // Non-movement toggles, formation preference, and station-only orders
            // do not interrupt an active movement group.
            Order::Formation { .. }
            | Order::Cloak { .. }
            | Order::Special { .. }
            | Order::SpecialPressed { .. }
            | Order::Autonomy { .. }
            | Order::Rally { .. }
            | Order::Recrew { .. }
            | Order::TransportHero { .. }
            | Order::A1SpecialAttack { .. }
            | Order::Alert { .. }
            | Order::AttackMode { .. }
            | Order::RecycleResources { .. }
            | Order::CancelBuild { .. }
            | Order::StopTransport { .. } => return,
            // Movement-replacing orders: the ordered craft leave their group.
            Order::Stop { units }
            | Order::StandDown { units }
            | Order::StopKeepingQueue { units }
            | Order::Attack { units, .. }
            | Order::TacticalAttack { units, .. }
            | Order::Mine { units, .. }
            | Order::Patrol { units, .. }
            | Order::SearchAndDestroy { units }
            | Order::Scout { units }
            | Order::AttackAny { units }
            | Order::AttackPoint { units, .. }
            | Order::TacticalAttackPoint { units, .. }
            | Order::Follow { units, .. }
            | Order::Guard { units, .. }
            | Order::Colonize { units, .. }
            | Order::Transport { units, .. }
            | Order::Decommission { units, .. }
            | Order::Trade { units, .. } => units,
            // Only the craft the order took: those bound for a yard (which `apply_repair` took out already) and the
            // repair ships sent to a target. A craft of the selection that needs no repair goes on with its group.
            Order::Repair { units, .. } | Order::PriorityRepair { units, .. } => {
                let taken: Vec<EntityId> = units.iter().copied()
                    .filter(|&id| self.repairs.yard_of(id).is_some() || self.repairs.beam_of(id).is_some())
                    .filter(|&id| self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player))
                    .collect();
                self.leave_groups(&taken);
                return;
            }
            Order::Build { builder, .. } | Order::BuildFacing { builder, .. } | Order::Refit { source: builder, .. } => std::slice::from_ref(builder),
        };
        let leaving: Vec<EntityId> = units.iter().copied()
            .filter(|&id| self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player))
            .collect();
        self.leave_groups(&leaving);
    }

    /// The rows of [`crate::attrs::AttrsView::order_rows`]: each craft in a movement group, with
    /// an ordered attack target or on a repair job, ascending id.
    pub(crate) fn order_rows(&self) -> Vec<crate::attrs::OrderRow> {
        use crate::attrs::{OrderRow, RepairJob};
        let mut rows: Vec<OrderRow> = Vec::new();
        for u in self.units.iter() {
            let leader = self.groups.of_entity(u.id).map(|g| g.leader);
            let attack = self.weapons.attack_of(u.id);
            let repair = if self.repairs.beam_of(u.id).is_some() {
                RepairJob::RepairingOther
            } else if self.repairs.yard_of(u.id).is_some() || self.repairs.is_priority(u.id) {
                RepairJob::GettingRepaired
            } else {
                RepairJob::None
            };
            if leader.is_some() || attack.is_some() || repair != RepairJob::None {
                rows.push(OrderRow { unit: u.id, leader, attack, repair });
            }
        }
        rows.sort_by_key(|r| r.unit);
        rows
    }

    /// The rows of [`crate::attrs::AttrsView::under_way`].
    pub(crate) fn under_way(&self) -> Vec<EntityId> {
        self.units.iter().filter(|u| u.kind == crate::world::EntityKind::Craft && u.target.is_some()).map(|u| u.id).collect()
    }

    /// Raise [`SimEvent::Ordered`](crate::SimEvent) for an accepted order a mission's script
    /// fleets react to (B1b): a move or warp move of one unit or onto a wormhole gate, and the build, mine, colonize,
    /// repair, search-and-destroy and scout orders. The mission host applies each game's rule.
    /// `by_script`: a mission script gave it in the seat's name.
    pub(crate) fn report_fleet_order(&mut self, c: &crate::command::Command, order: &Order, by_script: bool) {
        use crate::event::OrderedKind as K;
        // The engines' own order for it; a script sends its craft to a point, which takes none out.
        if let Order::Move { units, to, .. } | Order::MoveWarp { units, to, .. } = order
            && !by_script
            && self.is_gate_destination(*to)
        {
            self.events.push(crate::SimEvent::Ordered { units: units.to_vec(), player: c.player, seq: c.seq, kind: K::Wormhole, by_script });
        }
        let (units, kind): (&[EntityId], K) = match order {
            Order::Move { units, .. } if units.len() == 1 => (units, K::Move),
            Order::MoveWarp { units, .. } if units.len() == 1 => (units, K::MoveWarp),
            Order::Build { builder, .. } | Order::BuildFacing { builder, .. } | Order::Refit { source: builder, .. } => (std::slice::from_ref(builder), K::Build),
            Order::Mine { units, .. } => (units, K::Mine),
            Order::Colonize { units, .. } => (units, K::Colonize),
            Order::Repair { units, .. } | Order::PriorityRepair { units, .. } => (units, K::Repair),
            Order::SearchAndDestroy { units } => (units, K::SearchAndDestroy),
            Order::Scout { units } => (units, K::Scout),
            _ => return,
        };
        self.events.push(crate::SimEvent::Ordered { units: units.to_vec(), player: c.player, seq: c.seq, kind, by_script });
    }

    /// The formation `g` has dissolved: a follower still on its way there, or at rest farther than `near`
    /// from the destination, flies on to its own place there, beside the leader. Until now it steered at a
    /// point that moved with the group, at a point of the leader's track, or at the solo point of its way
    /// back into the formation (ADR 0011 G6); kept as its order, one of those would end its move early.
    /// `constrain_targets` then keeps the place on the map. The same on a warp move.
    ///
    /// The original's ships stay in their fleet when the move ends, and its followers hold a command to
    /// follow the leader at their offset, not a point (read from the executable, static, in part,
    /// stock Armada II). The other games follow by STA64's own choice, not measured.
    fn send_stragglers_to_their_places(&mut self, g: &Group, near: Fixed, is_a1: bool) {
        // A leader already on its next order, or after an enemy, no longer marks the destination.
        let leader = self
            .units
            .get(g.leader)
            .map(|l| (l.target.unwrap_or(l.pos), l.heading))
            .filter(|&(anchor, _)| formation_move::within_xz(anchor, g.destination, near));
        // Where a leader that has moved on flies to; one after an enemy has no such order.
        let next = self
            .units
            .get(g.leader)
            .and_then(|l| l.target)
            .filter(|_| leader.is_none() && !self.has_own_job_beyond_a_move(g.leader));
        for m in g.members.iter().filter(|m| m.entity != g.leader) {
            if self.has_own_job_beyond_a_move(m.entity) {
                continue;
            }
            let Some(u) = self.units.get(m.entity) else { continue };
            // One that has moved on to its next, queued order keeps it: its course no longer holds that
            // order. Its target is by the leader's new one, or far from here though the craft is close;
            // one just past `near` but close to the craft is still a point on its way here.
            let close = |at: Vec3| formation_move::within_xz(at, g.destination, near);
            let moved_on = u.target.is_some_and(|t| {
                next.is_some_and(|n| formation_move::within_xz(t, n, near)) || close(u.pos) && !close(t) && !formation_move::within_xz(t, u.pos, near)
            });
            if moved_on || u.target.is_none() && close(u.pos) {
                continue;
            }
            let place = match (leader, g.offset_from_leader(m.entity)) {
                (Some((anchor, heading)), Some(offset)) => {
                    let rot = rotate_offset(offset, if is_a1 { (Fixed::ZERO, Fixed::ONE) } else { heading });
                    Vec3 { x: anchor.x + rot.x, y: anchor.y + rot.y, z: anchor.z + rot.z }
                }
                // No leader there, or it was lost in this very tick.
                _ => destination_target(g, m.offset, u.pos, is_a1),
            };
            let place = self.clamp_move_goal(place);
            // At rest in its place already: no new move.
            let reach = u.stats.too_close_to_turn.max(crate::kinematics::arrive_distance());
            if u.target.is_none() && crate::kinematics::way_to_rest(u, place) <= reach {
                continue;
            }
            if let Some(u) = self.units.get_mut(m.entity) {
                u.target = Some(place);
            }
        }
    }

    /// Drop members that are gone or dying, and dissolve groups once the
    /// rule's share of members (`dissolve_share_percent`) is within
    /// `dissolve_distance` of the destination (ADR 0011 G10; evidence: read
    /// from the executable, static, not measured; Roots interim uses the
    /// Armada II rule). Empty or all-idle groups are also dropped.
    pub(crate) fn prune_groups(&mut self) {
        let gone: Vec<EntityId> = self.groups.filed.iter().map(|(id, _)| id).filter(|&id| self.units.get(id).is_none()).collect();
        for id in gone {
            self.groups.filed.remove(id);
        }
        if self.groups.is_empty() {
            return;
        }
        let rules = self.group_rules();
        let armada_one = self.content.as_deref().filter(|db| db.profile() == Profile::Sta1Classic);
        let formation_profile = formation_move::is_formation_move_profile(self.content.as_deref());
        let is_a1 = armada_one.is_some();
        let mut ended = Vec::new();
        let mut i = 0;
        while i < self.groups.groups.len() {
            let mut changed = false;
            {
                let g = &mut self.groups.groups[i];
                let before = g.members.len();
                g.members.retain(|m| {
                    let alive = self.units.get(m.entity).is_some() && !self.dying.contains(m.entity);
                    if !alive {
                        self.groups.membership.remove(m.entity);
                    }
                    alive
                });
                if g.members.len() != before {
                    changed = true;
                }
            }
            let (dissolved, all_idle) = {
                let g = &self.groups.groups[i];
                let total = g.members.len();
                if total == 0 {
                    (true, true)
                } else {
                    let near = g
                        .members
                        .iter()
                        .filter(|m| {
                            self.units.get(m.entity).is_some_and(|u| {
                                formation_move::within_xz(u.pos, g.destination, rules.dissolve_distance)
                            })
                        })
                        .count();
                    let by_share = near * 100 >= total * (rules.dissolve_share_percent as usize);
                    let all_idle = g.members.iter().all(|m| {
                        self.units.get(m.entity).is_none_or(|u| u.target.is_none())
                            && self
                                .movement
                                .course(m.entity)
                                .is_none_or(|c| c.waypoints.is_empty())
                    });
                    (by_share || all_idle, all_idle)
                }
            };
            if dissolved {
                let g = self.groups.groups.remove(i);
                for member in &g.members {
                    self.groups.membership.remove(member.entity);
                }
                // With nobody under way their orders have ended, and no new one is given.
                if g.mode == MoveMode::Formation && !all_idle {
                    ended.push(g);
                }
            } else {
                if changed {
                    let takeover = {
                        let g = &mut self.groups.groups[i];
                        let mut takeover = None;
                        if !g.contains(g.leader) {
                            if let Some(db) = armada_one {
                                a1::elect_a1_leader(g, &self.units, db);
                            } else {
                                g.elect_leader();
                            }
                            if formation_profile && g.mode == MoveMode::Formation {
                                let leader_pos =
                                    self.units.get(g.leader).map_or(g.destination, |u| u.pos);
                                takeover = Some((
                                    g.leader,
                                    destination_target(g, g.leader_member().offset, leader_pos, armada_one.is_some()),
                                ));
                            }
                        }
                        g.recompute_pace(&self.units);
                        takeover
                    };
                    if let Some((new_leader, dest)) = takeover
                        && let Some(u) = self.units.get_mut(new_leader)
                    {
                        u.target = Some(dest);
                    }
                }
                i += 1;
            }
        }
        for g in &ended {
            self.send_stragglers_to_their_places(g, rules.dissolve_distance, is_a1);
        }
    }
}
