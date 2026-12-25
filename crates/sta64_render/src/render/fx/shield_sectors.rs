//! Lifetime of the ordinary weapon impact on an authored A2FOExtensions
//! shield. Damage, special models and the persistent outline have their own
//! owners. The native rule applies to a resolved weapon hit, even if the
//! rest of the shield still has charge.

use bevy::prelude::Component;
use sta_content::{ContentDb, UnitDef};
use sta_sim::{ContentKey, EntityId, Fixed, SimEvent, UnitView, WorldView};

use super::stock_shield_hits::shield_type;

#[derive(Component, Clone, Copy, Debug)]
pub(super) struct Sector(u8);

impl Sector {
    fn resolved(db: &ContentDb, view: &WorldView, target: EntityId, by: EntityId, weapon: ContentKey, facing: u8) -> Option<Self> {
        if by == target || by == EntityId::NONE {
            return None;
        }
        if !authored(db, view, target, facing) {
            return None;
        }
        view.unit(by)?;
        (!db.weapon(weapon)?.base.ignore_shield.unwrap_or(false)).then_some(Self(facing))
    }

    /// Only the normal (type 0) hit follows the charge in the struck sector.
    pub(super) fn hit(db: &ContentDb, view: &WorldView, target: EntityId, by: EntityId, weapon: ContentKey, facing: u8) -> Option<Self> {
        let sector = Self::resolved(db, view, target, by, weapon, facing)?;
        (shield_type(db.profile(), db.weapon(weapon)?) == Some(0)).then_some(sector)
    }

    /// Before a delayed beam has delivered a Hit, the public simulation
    /// selector can resolve the four-way layout. Keep the existing fallback
    /// for other layouts until the simulation exposes its template selector.
    pub(super) fn incoming(db: &ContentDb, view: &WorldView, target: EntityId, by: EntityId, weapon: ContentKey) -> Option<Self> {
        let unit = view.unit(target)?;
        let template = db.unit(unit.def)?.shield_facings?;
        if !template.iter().all(|&cap| cap > Fixed::ZERO) {
            return None;
        }
        let facing = sta_sim::combat::weapons::facing(unit.heading, unit.pos, view.unit(by)?.pos);
        Self::hit(db, view, target, by, weapon, facing)
    }

    /// A tracked effect stops at the extension's empty-charge threshold in
    /// shield points. A later recharge never restarts that effect.
    pub(super) fn fraction(self, unit: &UnitView) -> Option<f32> {
        let [now, max] = unit.shields[usize::from(self.0)].map(|amount| amount.to_f32());
        (now > 0.0001 && max > 0.0).then(|| (now / max).clamp(0.0, 1.0))
    }
}

/// Damage emits the down event immediately after its hit. Match the pair,
/// not every down event on the same object or in the same frame.
pub(super) fn paired_down(previous: Option<&SimEvent>, db: &ContentDb, view: &WorldView, id: EntityId, side: u8) -> bool {
    let Some(&SimEvent::Hit { target, by, weapon, facing, shield, .. }) = previous else { return false };
    target == id && facing == side && shield > Fixed::ZERO
        && Sector::resolved(db, view, target, by, weapon, facing).is_some()
}

/// The charge of each shield sector a definition gives a charge of its own (A2FOExtensions); `None` without such sectors.
pub(super) fn sectors(db: &ContentDb, def: &UnitDef) -> Option<[Fixed; 4]> {
    def.shield_facings.filter(|_| db.profile().is_armada2() && db.unit_features(def).directional_shields)
}

/// Whether the side of the craft is such a sector.
fn authored(db: &ContentDb, view: &WorldView, id: EntityId, side: u8) -> bool {
    let caps = view.unit(id).and_then(|u| db.unit(u.def)).and_then(|def| sectors(db, def));
    caps.is_some_and(|caps| caps.get(usize::from(side)).is_some_and(|&cap| cap > Fixed::ZERO))
}

/// The craft and the authored sector a shot struck. The extension resolves them for every weapon with a shooter, one
/// that ignores shields included; a blast or a shot whose shooter is gone goes to the craft's whole charge instead.
/// INTERIM: a hit without damage counts too (whether the original runs its damage routine then is not established).
pub(super) fn struck(ev: &SimEvent, db: &ContentDb, view: &WorldView) -> Option<(EntityId, u8)> {
    let &SimEvent::Hit { target, by, weapon, facing, .. } = ev else { return None };
    (by != target && by != EntityId::NONE && view.unit(by).is_some() && db.weapon(weapon).is_some() && authored(db, view, target, facing)).then_some((target, facing))
}
