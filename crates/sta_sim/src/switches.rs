//! Per-craft switches that missions set (SIM-58): `AllowAsTarget(object, team,
//! bool)`, `CraftCanRepair`, `ButItCanBeDerelicted`, `CraftCanRecrew`,
//! `HideObject`, `SetName` and `SetSpecialForcesFlag`. Every switch writes one
//! flag, mask bit or name on the unit; a unit with all defaults has no row.
//!
//! Rules (read from the Armada II executable, static; nothing measured):
//!
//! - **AllowAsTarget** writes one bit per team in the unit's own mask (set when
//!   disallowed). The mask is read only by the engine's target validity test and
//!   its candidate table, so it blocks *automatic* acquisition (idle, moving,
//!   guard, hunt, attack-without-target choices and assist's own best pick)
//!   and nothing else: an explicit attack order on the unit, firing at its
//!   commanded target and an assist order against an attacker are not
//!   blocked. [`Sim::auto_target_blocked`] is the one test; the weapons'
//!   target pick and the targeting candidate table call it. The bit is per
//!   seat here (the engine's team number is the seat).
//! - **CraftCanRepair** false: no shield regeneration (`combat::damage::recharge`
//!   skips the unit). The engine also stops hull regeneration and the repair
//!   system; STA64 has no hull regeneration or repair system to stop.
//! - **ButItCanBeDerelicted** is stored in snapshots and the digest and read
//!   by the casualty model. **CraftCanRecrew** false prevents station recovery
//!   and clears its active request (`crate::recrew`); re-enabling permits a
//!   new request. The switch starts unset and does not fabricate crew.
//! - **HideObject** and **SetSpecialForcesFlag** are two bits of the unit
//!   (`hidden`, `special_forces`); the engine reads hidden only when drawing and
//!   special forces in the script order gate, assist and the AI planner.
//!   An ownership change clears special forces (read from the executable, static).
//!   They are read with [`Sim::switches`]; the view carries the special-forces
//!   units as `AttrsView::special_forces` (derived each tick, LUA-28), which the
//!   mission bindings and the AI read. The mission bindings send `Edit::SpecialForces`
//!   and gate script orders on it; the AI leaves flagged craft out of its plans.
//! - **SetCanBeDecommissioned** (LUA-32): one more bit (`no_decommission`, hash bit 4), stored for a
//!   live craft or station (the engine's stations are crafts and carry the same flag; #1445). The
//!   decommission order refuses a unit that has it (`economy::recycle`); one already under way goes on.
//!   The tech assimilation weapon does not attack such a unit either (`specials::a2`).
//! - **SetName**: a display string (limited to [`MAX_NAME_BYTES`]).

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, PlayerId};

use crate::world::{Fnv, Table};
use crate::Sim;

/// Longest name a script may give a unit, in UTF-8 bytes.
pub const MAX_NAME_BYTES: usize = 64;

/// The switches a station takes as a craft does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StationSwitches {
    /// `CraftCanRepair`.
    pub repair: bool,
    /// `ButItCanBeDerelicted`.
    pub derelict: bool,
    /// `SetSpecialForcesFlag`.
    pub special_forces: bool,
}

impl StationSwitches {
    pub fn of(profile: sta_content::Profile) -> Self {
        use sta_content::Profile;
        match profile {
            // The engine's calls ask only whether the object is a craft, and its stations are (read
            // from the executable, static; the Fleet Operations hooks and Roots keep them).
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self { repair: true, derelict: true, special_forces: true },
            // Special forces read from the executable, static; the other two are not established.
            Profile::Sta1Classic => Self { repair: false, derelict: false, special_forces: true },
            // Ours, not chosen.
            Profile::Native => Self { repair: false, derelict: false, special_forces: false },
        }
    }
}

/// One unit's switches; the default row is never stored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switches {
    /// Bit `p` set: seat `p` may not pick this unit automatically.
    pub not_target_of: u32,
    /// `CraftCanRepair(false)`.
    pub no_repair: bool,
    /// `ButItCanBeDerelicted(true)`.
    pub derelict_ok: bool,
    /// `CraftCanRecrew`, `None` until set.
    pub recrew: Option<bool>,
    pub hidden: bool,
    pub special_forces: bool,
    pub name: Option<String>,
    /// `SetCanBeDecommissioned(false)` (LUA-32): the unit may not be decommissioned. The default
    /// is allowed, as the engine's craft constructor sets it (read from the executable, static).
    pub no_decommission: bool,
}

impl Switches {
    fn is_default(&self) -> bool {
        *self == Switches::default()
    }
}

/// Every unit's switches, ascending id.
#[derive(Debug, Clone, Default)]
pub struct SwitchTable {
    rows: Table<Switches>,
}

impl SwitchTable {
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.rows.remove(id);
    }

    pub fn get(&self, id: EntityId) -> Switches {
        self.rows.get(id).cloned().unwrap_or_default()
    }

    pub(crate) fn edit(&mut self, id: EntityId, f: impl FnOnce(&mut Switches)) {
        let mut s = self.rows.remove(id).unwrap_or_default();
        f(&mut s);
        if !s.is_default() {
            self.rows.insert(id, s);
        }
    }

    /// The units with a seat barred from picking them (`AllowAsTarget`), with the barred seats' bits, ascending id.
    pub(crate) fn barred_rows(&self) -> Vec<(EntityId, u32)> {
        self.rows.iter().filter(|(_, s)| s.not_target_of != 0).map(|(id, s)| (id, s.not_target_of)).collect()
    }

    /// Seat `by` may not pick `id` automatically.
    pub(crate) fn blocked_for(&self, id: EntityId, by: PlayerId) -> bool {
        by.0 < 32 && self.rows.get(id).is_some_and(|s| s.not_target_of & (1 << by.0) != 0)
    }

    pub(crate) fn no_repair(&self, id: EntityId) -> bool {
        self.rows.get(id).is_some_and(|s| s.no_repair)
    }

    /// The craft's name as text (`None`: the entry its class list gave it, if any).
    pub(crate) fn set_name(&mut self, id: EntityId, name: Option<String>) {
        self.edit(id, |s| s.name = name);
    }

    /// The names held as text, ascending id: a script's (`Edit::Name`), or one a craft took over
    /// from another that is no entry of its class's list (`crate::craft_names`).
    pub(crate) fn names(&self) -> Vec<(EntityId, String)> {
        self.rows.iter().filter_map(|(id, s)| s.name.clone().map(|n| (id, n))).collect()
    }

    /// Units with the special-forces flag set, ascending id (the view's list, LUA-28).
    pub(crate) fn special_forces(&self) -> Vec<EntityId> {
        self.rows.iter().filter(|(_, s)| s.special_forces).map(|(id, _)| id).collect()
    }

    pub(crate) fn to_rows(&self) -> Vec<(EntityId, Switches)> {
        let SwitchTable { rows } = self;
        rows.iter().map(|(id, s)| (id, s.clone())).collect()
    }

    pub(crate) fn from_rows(rows: Vec<(EntityId, Switches)>) -> Option<SwitchTable> {
        if rows.iter().any(|(_, s)| s.is_default() || s.name.as_ref().is_some_and(|n| n.len() > MAX_NAME_BYTES)) {
            return None;
        }
        Some(SwitchTable { rows: Table::from_rows(rows)? })
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("switches-v1");
        h.u64(self.rows.len() as u64);
        for (id, s) in self.rows.iter() {
            h.u64(id.0 as u64);
            h.u64(u64::from(s.not_target_of));
            h.u64(u64::from(s.no_repair) | u64::from(s.derelict_ok) << 1 | u64::from(s.hidden) << 2 | u64::from(s.special_forces) << 3 | u64::from(s.no_decommission) << 4);
            h.u64(match s.recrew { None => 0, Some(false) => 1, Some(true) => 2 });
            h.str(s.name.as_deref().unwrap_or(""));
        }
    }
}

impl Sim {
    /// The switches of a live unit.
    pub fn switches(&self, id: EntityId) -> Option<Switches> {
        self.units.get(id).map(|_| self.switches.get(id))
    }

    /// Apply a switch edit; `None` when `e` is not one.
    pub(crate) fn apply_switch_edit(&mut self, e: &crate::command::Edit) -> Option<bool> {
        use crate::command::Edit;
        let live = |s: &Sim, id: EntityId| {
            s.units.get(id).is_some_and(|u| u.hull[0] > sta_core::Fixed::ZERO && !u.flags.contains(crate::view::UnitFlags::DYING))
        };
        Some(match e {
            Edit::AllowAsTarget { id, player, allowed } => {
                if !live(self, *id) || !player.is_player() || player.0 >= 32 {
                    return Some(false);
                }
                self.switches.edit(*id, |s| {
                    if *allowed { s.not_target_of &= !(1 << player.0) } else { s.not_target_of |= 1 << player.0 }
                });
                true
            }
            Edit::CraftCanRepair(id, on) => {
                self.craft_switch(*id, |r| r.repair, |s| s.no_repair = !on)
            }
            Edit::DerelictAllowed(id, on) => {
                self.craft_switch(*id, |r| r.derelict, |s| s.derelict_ok = *on)
            }
            Edit::CanRecrew(id, on) => {
                let ok = self.units.get(*id).is_some_and(|u| {
                    matches!(u.kind, crate::world::EntityKind::Craft | crate::world::EntityKind::Station)
                        && u.hull[0] > sta_core::Fixed::ZERO
                        && !u.flags.contains(crate::view::UnitFlags::DYING)
                });
                if ok {
                    self.switches.edit(*id, |s| s.recrew = Some(*on));
                }
                ok
            },
            Edit::Hidden(id, on) => live(self, *id) && {
                self.switches.edit(*id, |s| s.hidden = *on);
                true
            },
            Edit::SpecialForces(id, on) => {
                let done = self.craft_switch(*id, |r| r.special_forces, |s| s.special_forces = *on);
                // The engine's mark of a repair trip is this flag: clearing it ends the mark (`repair::Repairs::trip_marked`).
                if done && !*on {
                    self.repairs.unmark_trip(*id);
                }
                done
            }
            // The engine's stations are crafts and carry the same flag (read from the executable, static).
            Edit::Decommissionable(id, on) => {
                let ok = self.units.get(*id).is_some_and(|u| {
                    matches!(u.kind, crate::world::EntityKind::Craft | crate::world::EntityKind::Station)
                        && u.hull[0] > sta_core::Fixed::ZERO
                        && !u.flags.contains(crate::view::UnitFlags::DYING)
                });
                if ok {
                    self.switches.edit(*id, |s| s.no_decommission = !on);
                }
                ok
            }
            Edit::Name(id, name) => {
                // The engine's stations are crafts and take a name too (read from the executable, static).
                let a2 = self.content.as_deref().is_some_and(|db| db.profile().is_armada2());
                let craft = self.units.get(*id).is_some_and(|u| {
                    u.kind == crate::world::EntityKind::Craft || a2 && u.kind == crate::world::EntityKind::Station
                });
                if name.len() > MAX_NAME_BYTES || !craft || !live(self, *id) {
                    return Some(false);
                }
                if self.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic) {
                    self.switches.set_name(*id, (!name.is_empty()).then(|| name.clone()));
                } else {
                    self.set_craft_name(*id, name);
                }
                true
            }
            _ => return None,
        })
    }

    /// A computer player takes its craft `id` out of its planner ([`crate::command::CommandKind::Reserve`]).
    pub(crate) fn reserve_craft(&mut self, seat: sta_core::PlayerId, id: EntityId) -> bool {
        self.ai_seats.contains(&seat)
            && self.units.get(id).is_some_and(|u| u.owner == seat)
            && self.craft_switch(id, |_| false, |s| s.special_forces = true)
    }

    /// A switch of a craft, and of a station where `station` says so.
    fn craft_switch(&mut self, id: EntityId, station: impl FnOnce(StationSwitches) -> bool, f: impl FnOnce(&mut Switches)) -> bool {
        let station = self.content.as_deref().is_some_and(|db| station(StationSwitches::of(db.profile())));
        let ok = self.units.get(id).is_some_and(|u| {
            (u.kind == crate::world::EntityKind::Craft || station && u.kind == crate::world::EntityKind::Station) && u.hull[0] > sta_core::Fixed::ZERO && !u.flags.contains(crate::view::UnitFlags::DYING)
        });
        if ok {
            self.switches.edit(id, f);
        }
        ok
    }
}
