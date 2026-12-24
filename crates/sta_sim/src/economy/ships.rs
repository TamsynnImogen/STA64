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
//!
//! The converted attack ([`ShipAttacks`]) keeps a craft or station target while the freighter's
//! view of its owner stays as it was when the order was given, and drops any other target at
//! once. The weapon's own fire test decides each step; a neutral craft passes it (the generic
//! test checks only allies and enemies), so on this path a special weapon takes a neutral target
//! too. While the weapon may not fire the freighter closes on the target and waits there. A
//! weapon named by the key that STA64 has no mount for never fires; the freighter still closes
//! in. A toggled weapon already running is switched off by the new order when it needs a target
//! (`needTarget`), and otherwise the order leaves it running and changes nothing else (read from
//! the executables, static).

use sta_content::ContentDb;
use sta_core::EntityId;

use std::collections::BTreeMap;

use crate::command::{Command, CommandKind, Order, Target};
use crate::view::Relation;
use crate::world::Entities;
use super::Economy;
use super::rules::{FreighterRules, FreighterWork};
use crate::view::UnitFlags;
use crate::world::EntityKind;
use crate::Sim;

/// The converted Mine attacks of the Armada II family: freighter, its target and the freighter's
/// view of the target's owner when the order was given, ascending freighter id. Saved, and hashed
/// once any row exists. Any later order of the freighter ends its row ([`Economy::cancel`]).
pub(crate) type ShipAttacks = BTreeMap<EntityId, (EntityId, Relation, bool)>;

/// A saved row: freighter, target, the view at order time, and whether the freighter was mining
/// before the order (its previous command, which a special without `switchToAttack` and
/// `needTarget` returns to).
pub(crate) type ShipAttackRow = (EntityId, EntityId, Relation, bool);

impl Economy {
    /// Ends the converted attacks of `ids` (a new order).
    pub(crate) fn end_ship_attacks(&mut self, ids: &[EntityId]) {
        for id in ids {
            self.ship_attacks.remove(id);
        }
    }

    /// The target of `id`'s converted Mine attack, if it runs one.
    pub(crate) fn ship_attack(&self, id: EntityId) -> Option<EntityId> {
        self.ship_attacks.get(&id).map(|&(t, _, _)| t)
    }

    /// The rows for the snapshot, ascending freighter id.
    pub(crate) fn ship_attack_rows(&self) -> Vec<ShipAttackRow> {
        self.ship_attacks.iter().map(|(&f, &(t, r, m))| (f, t, r, m)).collect()
    }

    /// Restore [`Self::ship_attack_rows`]; `None` for rows out of order, outside the Armada II
    /// family, or of anything but a freighter aimed at another unit.
    pub(crate) fn restore_ship_attacks(&mut self, rows: Vec<ShipAttackRow>, units: &Entities, db: Option<&ContentDb>) -> Option<()> {
        if rows.windows(2).any(|w| w[0].0 >= w[1].0) {
            return None;
        }
        if !rows.is_empty() {
            let db = db.filter(|db| FreighterRules::of(db.profile()).work == FreighterWork::RunByFreighter)?;
            let ok = rows.iter().all(|&(f, t, _, _)| f != t && units.contains(t)
                && units.get(f).and_then(|u| db.unit(u.def)).is_some_and(|d| d.weapon_for_ships.is_some()));
            if !ok {
                return None;
            }
        }
        self.ship_attacks = rows.into_iter().map(|(f, t, r, m)| (f, (t, r, m))).collect();
        Some(())
    }

    pub(super) fn hash_ship_attacks(&self, h: &mut crate::world::Fnv) {
        if self.ship_attacks.is_empty() {
            return;
        }
        h.u64(0x7368_6970_6174_6b73);
        h.u64(self.ship_attacks.len() as u64);
        for (&f, &(t, r, m)) in &self.ship_attacks {
            h.u64(u64::from(f.0));
            h.u64(u64::from(t.0));
            h.u64(r as u64);
            h.u64(u64::from(m));
        }
    }
}

/// How a freighter fires the weapon its `weaponIndexForShips` names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ShipsWeapon {
    /// A special in this slot.
    Special(u8),
    /// A weapon on a hardpoint: the attack order's fire, under the weapon's target masks.
    Hardpoint,
    /// A weapon STA64 has no mount for: it never fires.
    Unmounted,
}

/// Whether the converted attack keeps `target` (the engine's target test for a commanded weapon):
/// a craft or station, unless the weapon takes planets only (`targetEnemyPlanetsOnly`), or a
/// planet when the weapon takes planets (`targetEnemyPlanets` or `targetEnemyPlanetsOnly`);
/// anything else is dropped at once (read from the executables, static).
fn keeps_target(db: &ContentDb, freighter: &sta_content::UnitDef, target: &crate::world::Entity) -> bool {
    let masks = freighter.weapon_for_ships.as_deref().and_then(|name| db.key(name)).and_then(|key| db.weapon(key))
        .map(|w| w.base.targets).unwrap_or_default();
    let planets_only = masks.enemy_planets_only == Some(true);
    if db.unit(target.def).is_some_and(|d| d.planet_role.is_some()) {
        planets_only || masks.enemy_planets == Some(true)
    } else {
        matches!(target.kind, EntityKind::Craft | EntityKind::Station) && !planets_only
    }
}

fn ships_weapon(db: &ContentDb, def: &sta_content::UnitDef) -> Option<ShipsWeapon> {
    let weapon = def.weapon_for_ships.as_deref().and_then(|name| db.key(name))?;
    Some(match crate::specials::specials_indexed(db, def).position(|(_, _, w)| w.key == weapon) {
        Some(slot) => ShipsWeapon::Special(u8::try_from(slot).ok()?),
        None if def.hardpoints.iter().any(|h| h.weapon.key == weapon) => ShipsWeapon::Hardpoint,
        None => ShipsWeapon::Unmounted,
    })
}

impl Sim {
    /// Gives the units of a Mine order on `node` that attack it with their ships weapon that
    /// attack, and returns the others for the mining order, and whether any unit took it.
    pub(crate) fn mine_ships(&mut self, db: &ContentDb, c: &Command, units: &[EntityId], node: EntityId)
        -> (Vec<EntityId>, bool)
    {
        let attacks_any_target = FreighterRules::of(db.profile()).work == FreighterWork::RunByFreighter;
        let Some((owner, kind)) = self.unit(node)
            .filter(|t| !t.flags.contains(UnitFlags::DYING)
                && (t.hull[0] > sta_core::Fixed::ZERO || !matches!(t.kind, EntityKind::Craft | EntityKind::Station)))
            .filter(|t| t.kind != EntityKind::Resource || !db.unit(t.def).is_none_or(EntityKind::mineable_def))
            .map(|t| (t.owner, t.kind))
        else {
            return (units.to_vec(), false);
        };
        let craft = matches!(kind, EntityKind::Craft | EntityKind::Station);
        if !attacks_any_target && !craft {
            return (units.to_vec(), false);
        }
        let mut rest = Vec::new();
        let mut attackers = Vec::new();
        let mut converted = Vec::new();
        let mut special_taken = Vec::new();
        let mut kept = Vec::new();
        let mut pending = Vec::new();
        let mut shots = Vec::new();
        let mut taken = false;
        for &id in units {
            let Some((unit_owner, def)) = self.unit(id).and_then(|u| Some((u.owner, db.unit(u.def)?))) else {
                rest.push(id);
                continue;
            };
            let Some(weapon) = ships_weapon(db, def) else {
                rest.push(id);
                continue;
            };
            let dip = crate::relations::Diplomacy::new(&self.players, &self.relations);
            if !attacks_any_target && (id == node || !dip.is_enemy(unit_owner, owner)) {
                rest.push(id);
                continue;
            }
            if c.player.is_player() && unit_owner != c.player {
                rest.push(id);
                continue;
            }
            // The engine takes its view of the owner the target shows.
            let relation = dip.view(unit_owner, self.perceived_owner(node).unwrap_or(owner));
            let enemy = dip.is_enemy(unit_owner, owner);
            let was_mining = self.economy.is_mining(id);
            if attacks_any_target {
                self.leave_warp_for_ships_weapon(db, def, id);
            }
            // The engine keeps a craft target while that view holds, and drops any other at once.
            let held = attacks_any_target && id != node && self.units.get(node).is_some_and(|t| keeps_target(db, def, t));
            match weapon {
                ShipsWeapon::Special(slot) => {
                    // A toggled weapon running already: one that needs a target is switched off
                    // and fires anew; any other keeps running and the order changes nothing more.
                    if attacks_any_target && self.specials.a2.channel_running(id, slot) {
                        let need_target = crate::specials::with_assimilated(db, def, self.specials.assimilated(id))
                            .nth(usize::from(slot)).is_some_and(|(_, _, w)| w.base.need_target == Some(true));
                        if !need_target {
                            kept.push(id);
                            converted.push(id);
                            continue;
                        }
                        self.specials.a2.end_channel(id, slot);
                    }
                    self.mine_cast = attacks_any_target;
                    let order = Order::Special { units: vec![id], slot, target: Target::Entity(node) };
                    let took = self.apply(&Command { player: c.player, seq: c.seq, kind: CommandKind::Order(order) });
                    self.mine_cast = false;
                    if took {
                        special_taken.push(id);
                        if attacks_any_target {
                            shots.push((id, slot, was_mining));
                        }
                    } else if held {
                        pending.push((id, node, relation, was_mining));
                    }
                    taken |= took;
                    converted.push(id);
                }
                ShipsWeapon::Hardpoint => {
                    // The Armada II family attacks any craft or station: the weapon's target
                    // masks decide whether it fires (a neutral passes, an own or allied unit
                    // only where the weapon targets allies). Native: an enemy only.
                    if held || !attacks_any_target && craft && id != node && enemy {
                        attackers.push(id);
                    }
                    if held {
                        pending.push((id, node, relation, was_mining));
                    }
                    converted.push(id);
                }
                ShipsWeapon::Unmounted if attacks_any_target => {
                    if held {
                        pending.push((id, node, relation, was_mining));
                    }
                    converted.push(id);
                }
                // Native: the order does nothing for this unit.
                ShipsWeapon::Unmounted => {}
            }
        }
        if !attackers.is_empty() {
            let order = Order::Attack { units: attackers, target: node };
            taken |= self.apply(&Command { player: c.player, seq: c.seq, kind: CommandKind::Order(order) });
        }
        if attacks_any_target && !converted.is_empty() {
            // The engine sets the attack command and clears the node whether or not the weapon
            // will fire: the freighter leaves its work (cargo and remembered station kept), and
            // like any new order in STA64 it ends the freighter's attack and a script's order.
            let refused: Vec<EntityId> = converted.iter().copied()
                .filter(|&id| !special_taken.contains(&id) && !kept.contains(&id) && self.weapons.attack_of(id) != Some(node))
                .collect();
            if !refused.is_empty() {
                self.weapons.stop_attack(&self.units, c.player, &refused);
                self.clear_scripted(c.player, &refused);
            }
            self.economy.cancel(Some(db), &self.units, c.player, &converted);
            self.economy.drop_nodes(&converted);
            for (id, target, relation, was_mining) in pending {
                self.economy.ship_attacks.insert(id, (target, relation, was_mining));
            }
            for (id, slot, was_mining) in shots {
                // The attack command replaces the freighter's course and any scripted order (its
                // path starts at the craft's own position), so what follows the shot starts from
                // a craft that holds (read from the executable, static).
                self.clear_scripted(c.player, &[id]);
                self.set_target(id, None);
                self.movement.clear_waypoints(id);
                self.after_converted_shot(db, c.player, id, slot, node, was_mining);
            }
            taken = true;
        }
        (rest, taken)
    }

    /// One step of the converted Mine attacks ([`ShipAttacks`]): a target that is gone, no craft
    /// or station, or whose owner the freighter now sees otherwise is dropped and the freighter
    /// waits where it is; a special weapon fires once its own test lets it; while it may not,
    /// the freighter closes on the target and waits within reach. A hardpoint weapon's attack
    /// order closes in and fires under its masks; a later order that replaced it ends the row.
    pub(crate) fn step_ship_attacks(&mut self, db: &ContentDb) {
        if self.economy.ship_attacks.is_empty() {
            return;
        }
        let rows = self.economy.ship_attack_rows();
        for (id, target, relation, was_mining) in rows {
            let Some((owner, def)) = self.units.get(id).filter(|u| u.hull[0] > sta_core::Fixed::ZERO && !u.flags.contains(UnitFlags::DYING))
                .and_then(|u| Some((u.owner, db.unit(u.def)?)))
            else {
                self.economy.ship_attacks.remove(&id);
                continue;
            };
            let weapon = ships_weapon(db, def);
            let dip = crate::relations::Diplomacy::new(&self.players, &self.relations);
            let live = self.units.get(target).filter(|t| keeps_target(db, def, t)
                && t.hull[0] > sta_core::Fixed::ZERO && !t.flags.contains(UnitFlags::DYING)
                && dip.view(owner, self.perceived_owner(target).unwrap_or(t.owner)) == relation);
            let Some(at) = live.map(|t| t.pos) else {
                self.economy.ship_attacks.remove(&id);
                if self.weapons.attack_of(id) == Some(target) {
                    self.weapons.stop_attack(&self.units, sta_core::PlayerId::SCRIPT, &[id]);
                }
                if weapon != Some(ShipsWeapon::Hardpoint) {
                    self.set_target(id, None);
                }
                continue;
            };
            match weapon {
                Some(ShipsWeapon::Hardpoint) => {
                    if self.weapons.attack_of(id) != Some(target) {
                        self.economy.ship_attacks.remove(&id);
                    }
                }
                Some(ShipsWeapon::Special(slot)) => {
                    if self.specials.a2.channel_running(id, slot) {
                        continue;
                    }
                    // The converted attack is a commanded special the engine stores, whoever owns
                    // the freighter (`LastSpecialBeneficial`).
                    self.latch_commanded_special(db, sta_core::PlayerId::SCRIPT, id, slot, Target::Entity(target));
                    self.mine_cast = true;
                    let took = self.order_a2_special(db, owner, id, slot, Target::Entity(target)) == Some(true);
                    self.mine_cast = false;
                    if took {
                        self.economy.ship_attacks.remove(&id);
                        self.set_target(id, None);
                        self.after_converted_shot(db, owner, id, slot, target, was_mining);
                    } else {
                        let reach = self.a2_special_in_reach(db, id, slot, Target::Entity(target));
                        self.set_target(id, (!reach).then_some(at));
                    }
                }
                Some(ShipsWeapon::Unmounted) => {
                    let range = def.weapon_for_ships.as_deref().and_then(|name| db.key(name))
                        .and_then(|key| db.weapon(key)).map_or(sta_core::Fixed::ZERO, |w| w.range);
                    let reach = self.units.get(target).zip(self.units.get(id))
                        .is_some_and(|(t, u)| crate::specials::a2_special_in_reach_of(db, u, t, range));
                    self.set_target(id, (!reach).then_some(at));
                }
                None => {
                    self.economy.ship_attacks.remove(&id);
                }
            }
        }
    }

    /// The converted order on a weapon without `warpEnable` (absent counts as off) drops the
    /// freighter's warp before anything else, also when a running beam then leaves the order as
    /// it was: the engine clears the craft's warp request, which ends a warp move and takes the
    /// craft out of warp, and nothing else (read from the executable, static). STA64 ends the
    /// warp course and the warp phase directly: the stop order's other effects do not apply.
    fn leave_warp_for_ships_weapon(&mut self, db: &ContentDb, def: &sta_content::UnitDef, id: EntityId) {
        let warp_enable = def.weapon_for_ships.as_deref().and_then(|name| db.key(name))
            .and_then(|key| db.weapon(key)).and_then(|w| w.base.warp_enable);
        if warp_enable == Some(true) {
            return;
        }
        if matches!(self.scripted.job(id), Some(crate::orders::Job::Warp)) {
            self.scripted.remove(id);
        }
        let fast = self.units.get(id).is_some_and(|u| u.mobile() && u.speed > u.stats.max_speed);
        self.approach_warp.stop(id, fast);
    }

    /// What follows the first shot of a converted Mine attack: the engine ends the attack command
    /// there (read from the executable, static). With `switchToAttack` (absent: on) or
    /// `needTarget`, the special order's follow-up ([`Sim::after_commanded_special`]: an attack
    /// on an enemy target, else one without a target, or a stop). With neither, the freighter
    /// returns to its previous command: a freighter that was mining goes on as after a Mine
    /// order without a node (its node was cleared), any other one stays where it is.
    fn after_converted_shot(&mut self, db: &ContentDb, player: sta_core::PlayerId, id: EntityId, slot: u8, target: EntityId, was_mining: bool) {
        // The warp went when the order was given ([`Self::leave_warp_for_ships_weapon`]).
        self.after_commanded_special(db, (player, 0), id, slot, Target::Entity(target), true);
        let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { return };
        let Some((_, _, w)) = crate::specials::with_assimilated(db, def, self.specials.assimilated(id)).nth(usize::from(slot)) else { return };
        if !w.base.switch_to_attack.unwrap_or(true) && !w.base.need_target.unwrap_or(false) && was_mining {
            let order = Order::Mine { units: vec![id], node: EntityId::NONE };
            self.apply_command(&Command { player, seq: 0, kind: CommandKind::Order(order) });
        }
    }
}
