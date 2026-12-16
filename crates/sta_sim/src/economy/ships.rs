//! Freighters that "mine" ships: in the Armada II engine a freighter whose class names a weapon
//! with `weaponIndexForShips` takes a Mine order on a live object that is no resource node and no
//! transfer station as an attack with that weapon, and its node is cleared (read from the
//! executable, static). The mining cursor on such targets is the client's
//! ([`crate::context::context_order`]).
//!
//! The Armada II family converts the order whatever the object's owner or kind: the engine tests
//! neither. Whether the weapon then fires is the weapon's own target rule (the stock extraction
//! beam: a craft, no planet, not the freighter's own team or an ally, a hold not full); where it
//! refuses, the freighter still stops mining (read from the executables, static; Roots and the
//! Fleet Operations hooks run the same target and fire routines). Native keeps STA64's earlier
//! rule: only an enemy craft or station is attacked.

use sta_content::ContentDb;
use sta_core::EntityId;

use crate::command::{Command, CommandKind, Order, Target};
use crate::view::UnitFlags;
use crate::world::EntityKind;
use crate::Sim;

impl Sim {
    /// Gives the units of a Mine order on `node` that attack it with their ships weapon that
    /// attack, and returns the others for the mining order, and whether any unit took it.
    pub(crate) fn mine_ships(&mut self, db: &ContentDb, c: &Command, units: &[EntityId], node: EntityId)
        -> (Vec<EntityId>, bool)
    {
        let armada2 = db.profile().is_armada2();
        let Some((owner, kind)) = self.unit(node)
            .filter(|t| !t.flags.contains(UnitFlags::DYING)
                && (t.hull[0] > sta_core::Fixed::ZERO || !matches!(t.kind, EntityKind::Craft | EntityKind::Station)))
            .filter(|t| t.kind != EntityKind::Resource || !db.unit(t.def).is_none_or(EntityKind::mineable_def))
            .map(|t| (t.owner, t.kind))
        else {
            return (units.to_vec(), false);
        };
        if !armada2 && !matches!(kind, EntityKind::Craft | EntityKind::Station) {
            return (units.to_vec(), false);
        }
        let mut rest = Vec::new();
        let mut attackers = Vec::new();
        let mut converted = Vec::new();
        let mut special_taken = Vec::new();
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
            if !armada2 && (id == node || !crate::relations::Diplomacy::new(&self.players, &self.relations).is_enemy(unit_owner, owner)) {
                rest.push(id);
                continue;
            }
            if c.player.is_player() && unit_owner != c.player {
                rest.push(id);
                continue;
            }
            match crate::specials::specials_indexed(db, def).position(|(_, _, w)| w.key == weapon) {
                Some(slot) => {
                    let Ok(slot) = u8::try_from(slot) else { continue };
                    let order = Order::Special { units: vec![id], slot, target: Target::Entity(node) };
                    let took = self.apply(&Command { player: c.player, seq: c.seq, kind: CommandKind::Order(order) });
                    if took {
                        special_taken.push(id);
                    }
                    taken |= took;
                    converted.push(id);
                }
                None if def.hardpoints.iter().any(|h| h.weapon.key == weapon) => {
                    // A hardpoint weapon attacks only an enemy craft or station, as before. The
                    // engine fires the named weapon through its per-slot fire routine (the
                    // freighter's own automatic regular fire is empty), so the weapon's fire test
                    // decides, and that test also passes a neutral craft (read from the
                    // executable, static); STA64 does not fire at a neutral one yet (open, see
                    // `docs/todo/odf-giveorder-final.md`).
                    if matches!(kind, EntityKind::Craft | EntityKind::Station) && id != node
                        && crate::relations::Diplomacy::new(&self.players, &self.relations).is_enemy(unit_owner, owner)
                    {
                        attackers.push(id);
                    }
                    converted.push(id);
                }
                // The named weapon is not mounted: the order does nothing for this unit (it
                // neither mines nor attacks; the engine's case was not read, open).
                None => {}
            }
        }
        if !attackers.is_empty() {
            let order = Order::Attack { units: attackers, target: node };
            taken |= self.apply(&Command { player: c.player, seq: c.seq, kind: CommandKind::Order(order) });
        }
        if armada2 && !converted.is_empty() {
            // The engine sets the attack command and clears the node whether or not the weapon
            // will fire: a refused attack leaves the freighter off its work (cargo and remembered
            // station kept), and like any new order in STA64 it ends the freighter's attack and
            // a script's order. Running beams are left alone (`docs/todo/odf-giveorder-final.md`).
            let refused: Vec<EntityId> = converted.iter().copied()
                .filter(|&id| !special_taken.contains(&id) && self.weapons.attack_of(id) != Some(node))
                .collect();
            if !refused.is_empty() {
                self.weapons.stop_attack(&self.units, c.player, &refused);
                self.clear_scripted(c.player, &refused);
            }
            self.economy.cancel(Some(db), &self.units, c.player, &converted);
            self.economy.drop_nodes(&converted);
            taken = true;
        }
        (rest, taken)
    }
}
