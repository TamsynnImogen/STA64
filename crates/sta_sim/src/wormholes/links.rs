//! Armada I wormhole links (#1480): the gate each gate sends a craft to, the gate waiting for a
//! partner, the owner team a script gave a gate, and the per-team travel switch.
//!
//! Rules (read from the Armada I executable, static, and measured on the original: creation-order
//! pairing, `LinkWormHoles` and its one-way leftovers, removal, and that neither the owner team
//! nor the travel switch stops a craft ordered into a gate):
//! - **A new gate** pairs with the gate left waiting, if any: both name each other and none waits;
//!   otherwise the new gate waits. So gates pair 1st with 2nd, 3rd with 4th, in creation order,
//!   over every gate of any team or definition.
//! - **A map's partners** are written over that pairing after the map's gates exist, one way: a
//!   gate names the partner its file gives, a null partner is none, and the waiting gate stays
//!   the one creation order left ([`WormholeLinks::set_partner`]).
//! - **`LinkWormHoles(a, b)`**: both name each other; a gate either one named before keeps
//!   naming it (one way); if either was waiting, none waits.
//! - **A removed gate**: its partner names none (whatever that partner named before) and, if no
//!   gate waits, waits. Gates that still named the removed one name none (STA64's choice: the
//!   original keeps a dangling reference).
//! - **Owner team** (`SetWormholeTeam`): stored per gate, none at first; a map save does not
//!   carry it (read from data and the executable, static). It stops nobody: a craft of another
//!   team ordered into the gate goes through. The original reads it only to save and load it.
//! - **Travel switch** (`EnableWormholeTravel(team, on)`): stored per team, off until set (human
//!   and computer teams of a campaign mission or a directly loaded map start off: measured). It
//!   stops no craft ordered into a gate either; its reader is the routing of a team's attacks
//!   and moves through gate pairs (`super::transit`, #1481).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, PlayerId};

use crate::world::Fnv;

/// One gate's link state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Gate {
    /// The gate a craft entering this one comes out of; `None`: unpaired.
    pub partner: Option<EntityId>,
    /// The team `SetWormholeTeam` gave it; `None`: never set (any team).
    pub owner: Option<PlayerId>,
}

/// Linked map gates. Armada I also keeps its dynamically built gates, the
/// waiting gate and the travel switches here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WormholeLinks {
    gates: BTreeMap<EntityId, Gate>,
    waiting: Option<EntityId>,
    travel: BTreeMap<PlayerId, bool>,
    deletes: BTreeSet<EntityId>,
    expires: BTreeSet<EntityId>,
}

/// The snapshot record (format 64).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct WormholeLinksRec {
    version: u8,
    /// Ascending gate ids.
    gates: Vec<(EntityId, Gate)>,
    waiting: Option<EntityId>,
    /// Ascending teams.
    travel: Vec<(PlayerId, bool)>,
}

impl WormholeLinks {
    pub(crate) fn is_empty(&self) -> bool {
        self.gates.is_empty() && self.waiting.is_none() && self.travel.is_empty() && self.deletes.is_empty() && self.expires.is_empty()
    }

    /// A new gate: it pairs with the waiting gate, or waits.
    pub(crate) fn made(&mut self, id: EntityId) {
        let partner = self.waiting.take().filter(|w| self.gates.contains_key(w));
        match partner {
            Some(p) => self.gates.get_mut(&p).expect("checked").partner = Some(id),
            None => self.waiting = Some(id),
        }
        self.gates.insert(id, Gate { partner, owner: None });
    }

    /// Place a gate whose partner comes from the map file.
    pub(crate) fn track(&mut self, id: EntityId) {
        self.gates.entry(id).or_insert(Gate { partner: None, owner: None });
    }

    /// The map's partner for `gate`, one way. False when either is not a gate.
    pub(crate) fn set_partner(&mut self, gate: EntityId, partner: Option<EntityId>) -> bool {
        if partner.is_some_and(|p| !self.gates.contains_key(&p)) {
            return false;
        }
        let Some(g) = self.gates.get_mut(&gate) else { return false };
        g.partner = partner;
        true
    }

    /// `LinkWormHoles(a, b)`. False when either is not a gate.
    pub(crate) fn link(&mut self, a: EntityId, b: EntityId) -> bool {
        if !self.gates.contains_key(&a) || !self.gates.contains_key(&b) {
            return false;
        }
        self.gates.get_mut(&a).expect("checked").partner = Some(b);
        self.gates.get_mut(&b).expect("checked").partner = Some(a);
        if self.waiting.is_some_and(|w| w == a || w == b) {
            self.waiting = None;
        }
        true
    }

    /// Armada II clears the first gate's old partner before linking the new pair
    /// (read from the executable, static).
    pub(crate) fn relink_a2(&mut self, a: EntityId, b: EntityId) -> bool {
        if !self.gates.contains_key(&a) || !self.gates.contains_key(&b) {
            return false;
        }
        if let Some(previous) = self.gates.get(&a).and_then(|gate| gate.partner) {
            self.set_partner(previous, None);
        }
        self.link(a, b)
    }

    /// `SetWormholeTeam`. False when `gate` is not a gate.
    pub(crate) fn set_owner(&mut self, gate: EntityId, owner: Option<PlayerId>) -> bool {
        let Some(g) = self.gates.get_mut(&gate) else { return false };
        g.owner = owner;
        true
    }

    /// The team `SetWormholeTeam` gave `gate`, if any.
    pub(crate) fn owner(&self, gate: EntityId) -> Option<PlayerId> {
        self.gates.get(&gate).and_then(|g| g.owner)
    }

    pub(crate) fn owner_allows(&self, gate: EntityId, player: PlayerId) -> bool {
        self.gates.get(&gate).and_then(|gate| gate.owner).is_none_or(|owner| owner == player)
    }

    /// `EnableWormholeTravel`.
    pub(crate) fn set_travel(&mut self, team: PlayerId, on: bool) {
        self.travel.insert(team, on);
    }

    pub(crate) fn set_delete_on_transport(&mut self, gate: EntityId, on: bool) {
        if on {
            self.deletes.insert(gate);
        } else {
            self.deletes.remove(&gate);
        }
    }

    pub(crate) fn deletes_on_transport(&self, gate: EntityId) -> bool {
        self.deletes.contains(&gate)
    }

    pub(crate) fn delete_gates(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.deletes.iter().copied()
    }

    pub(crate) fn set_expire_on_close(&mut self, gate: EntityId) {
        self.expires.insert(gate);
    }

    pub(crate) fn expires_on_close(&self, gate: EntityId) -> bool {
        self.expires.contains(&gate)
    }

    pub(crate) fn expiring_gates(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.expires.iter().copied()
    }

    /// An entity left the world.
    pub(crate) fn removed(&mut self, id: EntityId, a1: bool) {
        self.deletes.remove(&id);
        self.expires.remove(&id);
        let Some(gone) = self.gates.remove(&id) else { return };
        if self.waiting == Some(id) {
            self.waiting = None;
        }
        if a1 && let Some(p) = gone.partner
            && let Some(partner) = self.gates.get_mut(&p)
        {
            partner.partner = None;
            if self.waiting.is_none() {
                self.waiting = Some(p);
            }
        }
        for g in self.gates.values_mut().filter(|g| g.partner == Some(id)) {
            g.partner = None;
        }
    }

    /// Every gate with its link state, ascending ids.
    pub(crate) fn gates(&self) -> impl Iterator<Item = (EntityId, Gate)> + '_ {
        self.gates.iter().map(|(&id, &g)| (id, g))
    }

    #[cfg(test)]
    pub(crate) fn waiting(&self) -> Option<EntityId> {
        self.waiting
    }

    /// Whether `team` may route through gate pairs (off until a script turns it on).
    pub(crate) fn travel_on(&self, team: PlayerId) -> bool {
        self.travel.get(&team).copied().unwrap_or(false)
    }

    /// Every travel switch set, ascending team.
    pub(crate) fn travel_rows(&self) -> Vec<(PlayerId, bool)> {
        self.travel.iter().map(|(&t, &on)| (t, on)).collect()
    }

    #[cfg(test)]
    pub(crate) fn travel(&self, team: PlayerId) -> Option<bool> {
        self.travel.get(&team).copied()
    }

    /// Nothing is hashed while empty, so a sim without gates keeps its digests.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("wormhole-links-v1");
        let id = |e: Option<EntityId>| e.map_or(0, |e| u64::from(e.0) + 1);
        for (&gate, g) in &self.gates {
            h.u64(u64::from(gate.0));
            h.u64(id(g.partner));
            h.u64(g.owner.map_or(0, |p| u64::from(p.0) + 1));
        }
        h.u64(id(self.waiting));
        for (&team, &on) in &self.travel {
            h.u64(u64::from(team.0) << 1 | u64::from(on));
        }
        if !self.deletes.is_empty() {
            h.str("wormhole-delete-on-transport");
            for id in self.delete_gates() { h.u64(u64::from(id.0)); }
        }
        if !self.expires.is_empty() {
            h.str("wormhole-expire-on-close");
            for id in self.expiring_gates() { h.u64(u64::from(id.0)); }
        }
    }

    pub(crate) fn to_rec(&self) -> WormholeLinksRec {
        let WormholeLinks {
            gates,
            waiting,
            travel,
            // Records of their own: `delete_gates`, `expiring_gates`.
            deletes: _,
            expires: _,
        } = self;
        WormholeLinksRec {
            version: 1,
            gates: gates.iter().map(|(&id, &gate)| (id, gate)).collect(),
            waiting: *waiting,
            travel: travel.iter().map(|(&t, &on)| (t, on)).collect(),
        }
    }

    /// The links of `rec`; `is_unit` says which entities exist. Refused when a gate, partner or
    /// the waiting gate is unknown, or rows are out of order.
    pub(crate) fn from_rec(rec: WormholeLinksRec, is_unit: impl Fn(EntityId) -> bool) -> Result<Self, &'static str> {
        if rec.version != 1 {
            return Err("unknown wormhole links record version");
        }
        if !rec.gates.windows(2).all(|w| w[0].0 < w[1].0) || !rec.travel.windows(2).all(|w| w[0].0 < w[1].0) {
            return Err("wormhole links out of order");
        }
        let gates: BTreeMap<EntityId, Gate> = rec.gates.into_iter().collect();
        let known = |id: EntityId| gates.contains_key(&id);
        if !gates.keys().all(|&g| is_unit(g)) || !gates.values().filter_map(|g| g.partner).all(known) || !rec.waiting.is_none_or(known) {
            return Err("wormhole links name an unknown gate");
        }
        Ok(WormholeLinks { gates, waiting: rec.waiting, travel: rec.travel.into_iter().collect(), ..Default::default() })
    }
}
