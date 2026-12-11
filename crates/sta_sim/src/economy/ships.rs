//! Freighters that "mine" enemy ships: in the Armada II engine a freighter whose class names a
//! weapon with `weaponIndexForShips` takes a Mine order on an enemy craft or station (no resource
//! node) as an attack with that weapon (read from the executable, static). The mining cursor on
//! such targets is the client's ([`crate::context::context_order`]).

use sta_content::ContentDb;
use sta_core::EntityId;

use crate::command::{Command, CommandKind, Order, Target};
use crate::view::UnitFlags;
use crate::world::EntityKind;
use crate::Sim;

impl Sim {
    /// Gives the units of a Mine order on `node` that attack it with their ships weapon that
    /// attack, and returns the others for the mining order, and whether any attack was taken.
    pub(crate) fn mine_ships(&mut self, db: &ContentDb, c: &Command, units: &[EntityId], node: EntityId)
        -> (Vec<EntityId>, bool)
    {
        let Some((owner, kind)) = self.unit(node)
            .filter(|t| t.hull[0] > sta_core::Fixed::ZERO && !t.flags.contains(UnitFlags::DYING))
            .map(|t| (t.owner, t.kind))
        else {
            return (units.to_vec(), false);
        };
        if !matches!(kind, EntityKind::Craft | EntityKind::Station) {
            return (units.to_vec(), false);
        }
        let mut rest = Vec::new();
        let mut attackers = Vec::new();
        let mut taken = false;
        for &id in units {
            let Some((unit_owner, def)) = self.unit(id).and_then(|u| Some((u.owner, db.unit(u.def)?))) else {
                rest.push(id);
                continue;
            };
            let Some(weapon) = def.weapon_for_ships.as_deref().and_then(|name| db.key(name)) else {
                rest.push(id);
                continue;
            };
            if id == node || !crate::relations::Diplomacy::new(&self.players, &self.relations).is_enemy(unit_owner, owner) {
                rest.push(id);
                continue;
            }
            match crate::specials::specials_indexed(db, def).position(|(_, _, w)| w.key == weapon) {
                Some(slot) => {
                    let Ok(slot) = u8::try_from(slot) else { continue };
                    let order = Order::Special { units: vec![id], slot, target: Target::Entity(node) };
                    taken |= self.apply(&Command { player: c.player, seq: c.seq, kind: CommandKind::Order(order) });
                }
                None if def.hardpoints.iter().any(|h| h.weapon.key == weapon) => attackers.push(id),
                // The named weapon is not mounted: the order does nothing for this unit.
                None => {}
            }
        }
        if !attackers.is_empty() {
            let order = Order::Attack { units: attackers, target: node };
            taken |= self.apply(&Command { player: c.player, seq: c.seq, kind: CommandKind::Order(order) });
        }
        (rest, taken)
    }
}
