use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile, WeaponDef};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Vec3};

use super::Scripted;
use crate::Sim;
use crate::command::Target;
use crate::view::UnitFlags;
use crate::world::{Entities, EntityKind, Fnv, Table};

/// Armada I temporarily takes over the craft's process while a scripted
/// special is pending. A completed cast gives control back to its last task.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct SpecialAttack {
    slot: u8,
    weapon: ContentKey,
    target: Target,
    detour: Option<Detour>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Detour {
    return_to: Option<Vec3>,
}

impl SpecialAttack {
    pub(super) fn replace_target(&mut self, old: EntityId, new: EntityId) {
        if self.target == Target::Entity(old) {
            self.target = Target::Entity(new);
        }
    }

    pub(super) fn hash_into(&self, h: &mut Fnv, v3: impl Copy + Fn(&mut Fnv, &Vec3)) {
        h.u64(u64::from(self.slot));
        h.u64(u64::from(self.weapon.0));
        match self.target {
            Target::None => h.u64(0),
            Target::Entity(id) => {
                h.u64(1);
                h.u64(u64::from(id.0));
            }
            Target::Point(at) => {
                h.u64(2);
                v3(h, &at);
            }
        }
        match self.detour {
            None => h.u64(0),
            Some(Detour { return_to: None }) => h.u64(1),
            Some(Detour { return_to: Some(at) }) => {
                h.u64(2);
                v3(h, &at);
            }
        }
    }
}

impl Scripted {
    pub(crate) fn a1_special_pending(&self, id: EntityId) -> bool {
        self.special_attacks.get(id).is_some()
    }

    pub(crate) fn a1_special_detouring(&self, id: EntityId) -> bool {
        self.special_attacks.get(id).is_some_and(|process| process.detour.is_some())
    }

    pub(crate) fn a1_special_rows(&self) -> Vec<(EntityId, SpecialAttack)> {
        self.special_attacks.iter().map(|(id, process)| (id, *process)).collect()
    }

    pub(crate) fn restore_a1_specials(
        &mut self, rows: Vec<(EntityId, SpecialAttack)>, units: &Entities, db: Option<&ContentDb>,
    ) -> Option<()> {
        if rows.is_empty() { return Some(()) }
        let db = db.filter(|db| db.profile() == Profile::Sta1Classic)?;
        if rows.iter().any(|(id, process)| {
            matches!(process.target, Target::Entity(EntityId::NONE))
                || db.weapon(process.weapon).is_none()
                || units.get(*id).is_none_or(|unit| !matches!(unit.kind, EntityKind::Craft | EntityKind::Station))
        }) {
            return None;
        }
        self.special_attacks = Table::from_rows(rows)?;
        Some(())
    }
}

impl Sim {
    pub(crate) fn order_a1_special_attack(
        &mut self, player: PlayerId, id: EntityId, slot: u8, target: Target,
    ) -> bool {
        let Some(db) = self.content.as_deref().filter(|db| db.profile() == Profile::Sta1Classic) else {
            return false;
        };
        let Some(unit) = self.units.get(id) else { return false };
        let Some(weapon) = self.a1_script_special(db, id, slot) else { return false };
        if player != PlayerId::SCRIPT || !matches!(unit.kind, EntityKind::Craft | EntityKind::Station)
            || unit.hull[0] <= Fixed::ZERO || unit.is_unfinished() || self.production.is_welding(id)
            || self.wormhole_transit.is_stuffed(id) || self.wormhole_transit.in_transit(id)
            || matches!(target, Target::Entity(other) if !self.live_special_target(other))
            || matches!(target, Target::Point(at) if !crate::specials::authored_a1_gate_exit(db, player, weapon)
                && !self.bounds.is_none_or(|(min, max)|
                    at.x >= min.x && at.x <= max.x && at.z >= min.z && at.z <= max.z))
        {
            return false;
        }
        let detour = self.scripted.special_attacks.get(id).and_then(|active| active.detour);
        self.scripted.special_attacks.insert(id, SpecialAttack { slot, weapon: weapon.key, target, detour });
        true
    }

    fn a1_script_special<'a>(&self, db: &'a ContentDb, id: EntityId, slot: u8) -> Option<&'a WeaponDef> {
        let def = db.unit(self.units.get(id)?.def)?;
        let (_, _, weapon) = crate::specials::with_assimilated(db, def, self.specials.assimilated(id))
            .nth(usize::from(slot))?;
        (weapon.a1_special.is_some() || weapon.a2_special.is_some()).then_some(weapon)
    }

    fn live_special_target(&self, id: EntityId) -> bool {
        self.units.get(id).is_some_and(|unit| unit.hull[0] > Fixed::ZERO && !unit.flags.contains(UnitFlags::DYING))
    }

    pub(super) fn step_a1_special_attack(&mut self, db: &ContentDb, id: EntityId) {
        let Some(SpecialAttack { slot, target, weapon, detour }) = self.scripted.special_attacks.get(id).copied() else { return };
        let Some(weapon) = self.a1_script_special(db, id, slot).filter(|w| w.key == weapon) else {
            self.finish_a1_special_attack(id);
            return;
        };
        let at = match target {
            Target::None => None,
            Target::Point(at) => Some(at),
            Target::Entity(other) if self.live_special_target(other) => self.units.get(other).map(|unit| unit.pos),
            Target::Entity(_) => {
                self.finish_a1_special_attack(id);
                return;
            }
        };
        if self.order_a2_special(db, PlayerId::SCRIPT, id, slot, target)
            .or_else(|| self.order_a1_special(db, PlayerId::SCRIPT, id, slot, target)) == Some(true)
        {
            self.finish_a1_special_attack(id);
            return;
        }
        let Some(unit) = self.units.get(id) else { return };
        if let Some(at) = at.filter(|&at| unit.kind == EntityKind::Craft && unit.mobile()
            && weapon.range > Fixed::ZERO && !crate::specials::a1::in_range(unit.pos, at, weapon.range))
        {
            let previous = unit.target;
            if detour.is_none() {
                if let Some(process) = self.scripted.special_attacks.get_mut(id) {
                    process.detour = Some(Detour { return_to: previous });
                }
                self.leave_group(id);
                self.watchdog.remove(id);
            }
            self.set_target(id, Some(at));
        } else if detour.is_some() {
            self.set_target(id, None);
        }
    }

    fn finish_a1_special_attack(&mut self, id: EntityId) {
        if let Some(process) = self.scripted.special_attacks.remove(id)
            && let Some(detour) = process.detour
        {
            self.set_target(id, detour.return_to);
        }
    }
}
