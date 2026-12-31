//! The order flow around commands (Armada II family, read from the executable, static):
//!
//! - **COMBAT type bit.** The can-handle-new-command check refuses attack, anchored attack,
//!   transport attack and search-and-destroy from a craft whose class lacks the bit (absent
//!   counts as off; [`sta_content::UnitDef::combat_orders_refused`]). Auto-fire does not read
//!   the bit. Armada I has no such key.
//! - **`warpEnable`.** A special-weapon order on a weapon without it (absent counts as off)
//!   cancels the craft's warp: its movement and attack orders end, as a stop does (at a target; a
//!   press without one ends the warp alone, [`super::special_press`]).
//! - **`switchToAttack` and `needTarget`**, after a special ordered at a target fires (STA64 fires on
//!   the order, so the follow-up runs when the special took): with `switchToAttack` (absent
//!   on), an enemy target whose ordnance does not set `forceInvalidateTarget` becomes an
//!   attack order on it, any other special an attack order without a target (taken by a craft
//!   with the COMBAT type bit and a regular weapon). With the key
//!   off, `needTarget` on stops the craft and `needTarget` off (absent) leaves its order.
//!   A computer player fires its specials without an order; STA64 gives its targeted ones the
//!   follow-up all the same.
//!   Toggles (self-destruct, regeneration) and Fleet Operations rams take no follow-up: a
//!   ram is the craft's own run at its target, which any later order ends in STA64.
//!
//! Not modelled: the special order replacing the craft's order while it waits to fire (it
//! fires at once), a toggle-off or beam-cancel order is not told from a cast, and the
//! Armada I rule, which is not traced.

use sta_content::{A2Effect, ContentDb};
use sta_core::{EntityId, PlayerId};

use crate::command::{Command, CommandKind, Order, Target};
use crate::relations::Diplomacy;
use crate::specials::SpecialKind;
use crate::Sim;

impl Sim {
    /// The ids of `units` that may take an attack-class order: those whose class has the
    /// COMBAT type bit, as an Armada II family profile reads it (ids without a unit stay, for
    /// the order to refuse as it always did).
    pub(crate) fn with_combat_bit(&self, db: &ContentDb, units: &[EntityId]) -> Vec<EntityId> {
        units.iter().copied()
            .filter(|&id| !self.units.get(id).and_then(|u| db.unit(u.def)).is_some_and(|d| d.combat_orders_refused))
            .collect()
    }

    /// What follows a commanded special of `id` in `slot` that took (see the module docs).
    /// `warp_left`: the order already dropped the craft's warp (a converted Mine attack), so no
    /// stop ends it here.
    pub(crate) fn after_commanded_special(&mut self, db: &ContentDb, order: (PlayerId, u32), id: EntityId, slot: u8, target: Target, warp_left: bool) {
        // Without a target there is no order to follow up: the press alone counts ([`super::special_press`]).
        if target == Target::None {
            self.press_special(db, order.0, id, slot, true);
            return;
        }
        self.follow_commanded_special(db, order, id, slot, target, warp_left, true);
    }

    /// [`Sim::after_commanded_special`] for an order that switched a toggled special off in
    /// reach ([`Sim::a2_toggle_refire`]): the order counts as fired, but no shot leaves, so the
    /// target is not marked invalid.
    pub(crate) fn after_toggle_switch_off(&mut self, db: &ContentDb, order: (PlayerId, u32), id: EntityId, slot: u8, target: Target) {
        self.follow_commanded_special(db, order, id, slot, target, false, false);
    }

    /// [`Sim::after_commanded_special`] for a held order spent in reach while the special was
    /// not ready ([`Sim::a2_special_unready`]): no shot leaves, so the target is not marked
    /// invalid (STA64 reading, as for a switch-off).
    pub(crate) fn after_unfired_special(&mut self, db: &ContentDb, order: (PlayerId, u32), id: EntityId, slot: u8, target: Target) {
        self.follow_commanded_special(db, order, id, slot, target, false, false);
    }

    #[allow(clippy::too_many_arguments)]
    fn follow_commanded_special(&mut self, db: &ContentDb, (player, seq): (PlayerId, u32), id: EntityId, slot: u8, target: Target, warp_left: bool, mark: bool) {
        if !db.profile().is_armada2() {
            return;
        }
        let Some(unit) = self.units.get(id) else { return };
        let Some(def) = db.unit(unit.def) else { return };
        let Some((_, kind, w)) = crate::specials::with_assimilated(db, def, self.specials.assimilated(id)).nth(usize::from(slot)) else { return };
        let w = w.clone();
        // An aimed special shared with Armada I is a commanded special like the family's own: the engine's follow-up asks
        // no weapon class (read from the executable, static).
        let fires = match kind {
            SpecialKind::Cloak | SpecialKind::A2(_) => true,
            SpecialKind::A1(kind) => crate::specials::a1::aim(kind).is_some(),
            _ => false,
        };
        self.follow_commanded_weapon(db, (player, seq), id, &w, fires, target, warp_left, mark);
    }

    /// What follows a shot of the weapon an order commanded, a special in its slot or a regular
    /// `missileDetonator` weapon (see the module docs). `fires`: the shot takes a follow-up;
    /// a kind that fires nothing takes none (the mark still applies). `mark`: the shot marks its target invalid.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn follow_commanded_weapon(&mut self, db: &ContentDb, (player, seq): (PlayerId, u32), id: EntityId, w: &sta_content::WeaponDef, fires: bool, target: Target, warp_left: bool, mark: bool) {
        if !db.profile().is_armada2() {
            return;
        }
        let Some(unit) = self.units.get(id) else { return };
        let (owner, hull) = (unit.owner, unit.hull[0]);
        let Some(refused) = db.unit(unit.def).map(|def| def.combat_orders_refused) else { return };
        // The cast marks its target invalid for the caster's team (`combat::invalid_target`).
        if let Target::Entity(t) = target
            && mark
        {
            self.mark_on_commanded_special(db, w, id, t);
        }
        // A toggle or a point-defence switch is no cast that fires. A Fleet Operations ram is
        // the craft's own run at its target, which any later order ends in STA64: no follow-up
        // (the hook's ram process is not traced).
        let toggle = matches!(w.a2_special.map(|s| s.effect), Some(A2Effect::SelfDestruct(_) | A2Effect::Regeneration(_)));
        let ram = w.a2_special.is_some_and(|s| s.effect.is_ram());
        if !fires || toggle || ram || hull <= sta_core::Fixed::ZERO {
            return;
        }
        let order = |this: &mut Sim, order: Order| {
            this.apply_command(&Command { player, seq, kind: CommandKind::Order(order) })
        };
        let mut stopped = false;
        if !warp_left && w.base.warp_enable != Some(true) && (self.approach_warp.contains(id) || self.scripted.is_warp(id)) {
            order(self, Order::Stop { units: vec![id] });
            stopped = true;
        }
        let need_target = w.base.need_target.unwrap_or(false);
        if w.base.switch_to_attack.unwrap_or(true) {
            let dip = Diplomacy::new(&self.players, &self.relations);
            let enemy = match target {
                Target::Entity(t) if w.base.force_invalidate_target != Some(true) => self.units.get(t)
                    .filter(|t| t.hull[0] > sta_core::Fixed::ZERO && !t.flags.contains(crate::view::UnitFlags::DYING) && dip.is_enemy(owner, t.owner))
                    .map(|t| t.id),
                _ => None,
            };
            match enemy {
                Some(t) => {
                    order(self, Order::Attack { units: vec![id], target: t });
                }
                // The engine's new-command check takes an attack without a target from a craft
                // whose class has the COMBAT type bit and that has a weapon list, and that list
                // holds the specials too: there is no regular-weapon test (read from the
                // executable, static). Only the Armada II family gets here: the function returns
                // at the top for Armada I and Native, which keep their specials as they were.
                None if !refused => {
                    order(self, Order::AttackAny { units: vec![id] });
                }
                None => {}
            }
        } else if !stopped && need_target {
            order(self, Order::Stop { units: vec![id] });
        }
    }
}
