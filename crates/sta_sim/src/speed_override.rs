//! LUA-27: scripted impulse speed (`SetImpulseSpeed` / `ResetImpulseSpeed`).
//!
//! Rule (read from the executable, static; not measured in game): the call
//! overwrites the craft's one impulse-speed field, the same field the class
//! value fills at spawn, so there is no separate cap and no new state: the
//! override lives in `stats.max_speed`, which is already saved and digested.
//! Absolute world units per second, no range check beyond `>= 0`; orders do
//! not touch it. `Edit::MaxSpeed(id, None)`, ownership changes, cineractive
//! end, and Armada II engine research all restore the team-adjusted class
//! impulse. Engine research also reapplies the class warp speed.
//!
//! Deviations (STA64's, not read from the executable): the value is kept
//! between [`HELD_SPEED`] and [`MAX_OVERRIDE`]. A script that sets 0 holds a
//! ship; a literal 0 would make the unit unorderable and unsteppable (`orderable`
//! and `mobile` test `max_speed > 0`), so 0 is stored as the tiny held speed: the
//! craft drops to a crawl, still takes orders, and a reset frees it. The
//! ceiling keeps the fixed-point products of the movement code (squares of the
//! speed, `forward_accel * speed * distance` in the braking curve) from wrapping.
//! A held craft (at or below [`HELD_SPEED`]) never
//! warps, is not watched by the stuck-order timer, and turns at its impulse-speed limits (the smooth model). An override above the
//! definition's warp speed disables warp for that craft (movement compares the
//! two); not checked against the original.

use sta_core::{EntityId, Fixed};

/// Stock Armada II applies each gravity mine to both drive speeds, with a
/// floor of half the class's nominal combat speed.
pub(crate) fn a2_gravity_mine_speed(authored_combat: Fixed, speed: Fixed, fraction: Fixed) -> Fixed {
    (speed * fraction).max(authored_combat / Fixed::from_int(2))
}

/// What a script asking for speed 0 gets: a crawl (1/64 unit per second).
pub const HELD_SPEED: Fixed = Fixed::from_bits(1 << 26);
/// The highest override (units per second).
pub const MAX_OVERRIDE: Fixed = Fixed::from_int(1_000);

use crate::Sim;
use crate::view::UnitFlags;
use crate::world::EntityKind;

impl Sim {
    /// `Edit::MaxSpeed`: a live craft only. `Some(v)` writes `v` kept between [`HELD_SPEED`] and [`MAX_OVERRIDE`],
    /// `None` the definition's impulse (rejected when the unit has none).
    pub(crate) fn edit_max_speed(&mut self, id: EntityId, to: Option<Fixed>) -> bool {
        let class = self.class_impulse(id);
        let Some(u) = self.units.get_mut(id).filter(|u| {
            u.kind == EntityKind::Craft && u.hull[0] > Fixed::ZERO && !u.flags.contains(UnitFlags::DYING)
        }) else {
            return false;
        };
        match to.map(|v| v.max(HELD_SPEED).min(MAX_OVERRIDE)).or(class) {
            Some(v) => {
                u.stats.max_speed = v;
                true
            }
            None => false,
        }
    }

    fn class_impulse(&self, id: EntityId) -> Option<Fixed> {
        let u = self.units.get(id)?;
        self.content.as_deref()?.unit(u.def).map(|d| d.movement.max_speed * self.engine_upgrade(u.owner))
    }

    /// Back to the definition's impulse (team change, cineractive end); a unit
    /// without a definition keeps its value.
    pub(crate) fn reset_impulse(&mut self, id: EntityId) {
        if let (Some(v), Some(u)) = (self.class_impulse(id), self.units.get_mut(id).filter(|u| u.kind == EntityKind::Craft)) {
            u.stats.max_speed = v;
        }
    }

    /// The end of a cineractive resets every craft in the world.
    pub(crate) fn reset_all_impulse(&mut self) {
        let ids: Vec<EntityId> = self.units.iter().filter(|u| u.kind == EntityKind::Craft).map(|u| u.id).collect();
        for id in ids {
            self.reset_impulse(id);
        }
    }

    /// Craft whose current impulse differs from the definition's, ascending id.
    pub(crate) fn impulse_overrides(&self) -> Vec<(EntityId, Fixed)> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        let upgrades = crate::ship_upgrades::ShipUpgrades::collect(db, &self.units);
        self.units
            .iter()
            .filter(|u| u.kind == EntityKind::Craft)
            .filter_map(|u| {
                let d = db.unit(u.def)?;
                let factor = upgrades.multiplier(u.owner, crate::ship_upgrades::Effect::Engines);
                let speed = if db.profile() == sta_content::Profile::Sta2Classic {
                    self.specials.gravity_slow(u.id, self.clock).map_or(u.stats.max_speed, |slow| {
                        a2_gravity_mine_speed(d.movement.combat_speed, u.stats.max_speed, slow)
                    })
                } else {
                    u.stats.max_speed
                };
                (d.movement.max_speed * factor != speed).then_some((u.id, speed))
            })
            .collect()
    }
}
