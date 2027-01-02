//! What mission scripts read back of simulation state that no other view row shows (#2028 batch
//! S1). The Roots loader's getters read the engine's own fields, so a value an Armada II call or
//! the simulation itself changed reads back as well as one the script wrote (read from the
//! loader source and the executables, static). Derived each tick; no state of its own.

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed, PlayerId};

use crate::view::UnitFlags;
use crate::world::EntityKind;
use crate::Sim;

/// The script reads ([`crate::view::WorldView::script_reads`]).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ScriptReadsView {
    /// Craft that turn, ascending id: the turn rate in radians a second, positive turning +x
    /// toward +z (`Edit::AngularVelocity` takes the same number).
    pub turn_rates: Vec<(EntityId, Fixed)>,
    /// Units not drawn (`Edit::Hidden`, the Armada II `HideObject` flag), ascending id.
    pub hidden: Vec<EntityId>,
    /// Every live wormhole gate, ascending id.
    pub gates: Vec<GateLinkRow>,
    /// Each team's wormhole-travel switch once set (`EnableWormholeTravel`), ascending team; a
    /// team not listed has it off.
    pub wormhole_travel: Vec<(PlayerId, bool)>,
    /// What each team's cargo ships unloaded at each team's stations, ascending `(from, to)`.
    /// Latinum is [`crate::attrs::AttrsView::latinum_traded`].
    pub traded: Vec<TradedRow>,
    /// Craft whose systems read as permanently disabled or have a maximum a script wrote,
    /// ascending id ([`crate::craft_systems`]).
    pub systems: Vec<crate::craft_systems::SystemRow>,
    /// Units with the per-object invincible flag ([`crate::specials::Specials::invincible`]),
    /// ascending id.
    pub invincible: Vec<EntityId>,
    /// Units a script barred from being decommissioned (`SetCanBeDecommissioned`), ascending id.
    pub no_decommission: Vec<EntityId>,
    /// The campaign level's factor on the damage a seat's craft and stations take, ascending seat; a seat not listed
    /// has none ([`crate::combat::difficulty`]).
    pub damage_taken: Vec<(PlayerId, Fixed)>,
}

/// A wormhole gate's link state ([`ScriptReadsView::gates`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateLinkRow {
    pub id: EntityId,
    /// The gate a craft entering this one comes out of; `None`: unpaired.
    pub partner: Option<EntityId>,
    /// That gate stands on the map, so a craft that enters comes out.
    pub exit: bool,
    /// The team `SetWormholeTeam` gave it; `None`: none (any team).
    pub owner: Option<PlayerId>,
    pub delete_on_transport: bool,
    pub expire_on_close: bool,
}

/// One team's deliveries to another ([`ScriptReadsView::traded`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradedRow {
    pub from: PlayerId,
    pub to: PlayerId,
    /// Crew, dilithium and metal.
    pub amounts: [Fixed; 3],
}

impl ScriptReadsView {
    /// The turn rate of `id`: zero when it does not turn.
    pub fn turn_rate(&self, id: EntityId) -> Fixed {
        self.turn_rates.binary_search_by_key(&id, |r| r.0).map_or(Fixed::ZERO, |i| self.turn_rates[i].1)
    }

    pub fn is_hidden(&self, id: EntityId) -> bool {
        self.hidden.binary_search(&id).is_ok()
    }

    pub fn gate(&self, id: EntityId) -> Option<&GateLinkRow> {
        self.gates.binary_search_by_key(&id, |r| r.id).ok().map(|i| &self.gates[i])
    }

    /// Whether `team` routes through gate pairs.
    pub fn wormhole_travel(&self, team: PlayerId) -> bool {
        self.wormhole_travel.binary_search_by_key(&team, |r| r.0).is_ok_and(|i| self.wormhole_travel[i].1)
    }

    pub fn is_invincible(&self, id: EntityId) -> bool {
        self.invincible.binary_search(&id).is_ok()
    }

    pub fn systems(&self, id: EntityId) -> Option<&crate::craft_systems::SystemRow> {
        self.systems.binary_search_by_key(&id, |r| r.id).ok().map(|i| &self.systems[i])
    }

    /// A script's `damage` to a system of a craft or station of `owner`, on the mission's level.
    pub fn damage_on_level(&self, owner: PlayerId, damage: Fixed) -> Fixed {
        self.damage_taken.binary_search_by_key(&owner, |r| r.0).map_or(damage, |i| crate::combat::difficulty::scaled(damage, self.damage_taken[i].1))
    }

    /// Crew, dilithium and metal `from`'s cargo ships unloaded at `to`'s stations.
    pub fn traded(&self, from: PlayerId, to: PlayerId) -> [Fixed; 3] {
        self.traded.binary_search_by_key(&(from, to), |r| (r.from, r.to)).map_or([Fixed::ZERO; 3], |i| self.traded[i].amounts)
    }
}

impl Sim {
    pub(crate) fn script_reads_view(&self) -> ScriptReadsView {
        let turn_rates = self.units.iter()
            .filter(|u| u.kind == EntityKind::Craft && u.omega != Fixed::ZERO)
            .map(|u| (u.id, u.omega))
            .collect();
        let hidden = self.switches.to_rows().into_iter().filter(|(_, s)| s.hidden).map(|(id, _)| id).collect();
        let no_decommission = self.switches.to_rows().into_iter().filter(|(_, s)| s.no_decommission).map(|(id, _)| id).collect();
        ScriptReadsView {
            turn_rates,
            hidden,
            gates: self.gate_link_rows(),
            wormhole_travel: self.wormhole_links.travel_rows(),
            traded: self.economy.other_traded_rows(),
            systems: self.craft_system_rows(),
            invincible: self.units.iter().filter(|u| self.specials.invincible(self.content.as_deref(), u, self.clock)).map(|u| u.id).collect(),
            no_decommission,
            damage_taken: self.subsystems.difficulty_rows().clone(),
        }
    }

    /// Every live gate: an Armada I gate in the links, or a unit of the gate class in the Armada II
    /// family, with the partner the routing uses ([`Sim::gate_pairs`]).
    fn gate_link_rows(&self) -> Vec<GateLinkRow> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        let a1 = db.features().a1_compat;
        if !a1 && !db.profile().is_armada2() {
            return Vec::new();
        }
        let live = |id: EntityId| self.units.get(id).is_some_and(|u| !u.flags.contains(UnitFlags::DYING));
        let mut ids: Vec<EntityId> = self.wormhole_links.gates().map(|(id, _)| id).filter(|&id| live(id)).collect();
        if !a1 {
            ids.extend(self.units.iter().filter(|u| self.is_a2_gate(u.id) && live(u.id)).map(|u| u.id));
        }
        if ids.is_empty() {
            return Vec::new();
        }
        ids.sort_unstable();
        ids.dedup();
        let pairs = self.gate_pairs();
        ids.into_iter()
            .map(|id| {
                let partner = pairs.iter().find(|&&(gate, _)| gate == id).map(|&(_, p)| p).filter(|&p| p != id);
                GateLinkRow {
                    id,
                    partner,
                    exit: partner.and_then(|p| self.units.get(p)).is_some_and(|p| self.on_map(p.pos)),
                    owner: self.wormhole_links.owner(id),
                    delete_on_transport: self.wormhole_links.deletes_on_transport(id),
                    expire_on_close: self.wormhole_links.expires_on_close(id),
                }
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "script_reads_tests.rs"]
mod tests;
