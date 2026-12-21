//! Armada II's campaign distress calls (read from the executable, static).
//! An attacked computer seat calls nearby defenders immediately, even while
//! strategic planning is disabled. Calls in the same strategic-map cell wait
//! ten game seconds. The script may replace the default two-cell search range.
//!
//! Strike-force dispatch and native command interruptibility are still separate
//! rules. Here a responding ship is idle, armed and available to the AI.

use super::{BTreeMap, Fixed, Order, OrderKey, Role, SimEvent, SkirmishController, Tick, Vec3, WorldView, role_of};
use sta_core::TICK_HZ;
use sta_sim::command::Command;
use sta_sim::view::{Relation, UnitFlags, UnitView};

const CELL_SIZE: i64 = 1000;
const COOLDOWN: Tick = 10 * TICK_HZ as Tick;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Distress {
    range: Fixed,
    bounds: (Vec3, Vec3),
    last_call: BTreeMap<(i64, i64), Tick>,
}

impl Distress {
    fn new(bounds: (Vec3, Vec3)) -> Self {
        Self { range: Fixed::from_int(2 * CELL_SIZE as i32), bounds, last_call: BTreeMap::new() }
    }

    fn receive(&mut self, at: Vec3, clock: Tick) -> bool {
        let whole = |v: Fixed| v.to_bits() / (1_i64 << 32);
        let (lo, hi) = self.bounds;
        let x = (whole(at.x) - whole(lo.x)) / CELL_SIZE;
        let z = (whole(hi.z) - whole(at.z)) / CELL_SIZE;
        let cols = (whole(hi.x) - whole(lo.x) + CELL_SIZE - 1) / CELL_SIZE;
        let rows = (whole(hi.z) - whole(lo.z) + CELL_SIZE - 1) / CELL_SIZE;
        if !(0..cols).contains(&x) || !(0..rows).contains(&z) { return false; }
        let cell = (x, z);
        if self.last_call.get(&cell).is_some_and(|&before| clock.saturating_sub(before) <= COOLDOWN) {
            return false;
        }
        self.last_call.insert(cell, clock);
        true
    }
}

fn combat_ready(unit: &UnitView) -> bool {
    let blocked = UnitFlags::DYING | UnitFlags::BUILDING | UnitFlags::DOCKED;
    unit.flags.0 & blocked.0 == 0
        && unit.hull[0] > Fixed::ZERO
        && !unit.crew.is_some_and(|[crew, capacity]| crew < Fixed::ONE && capacity > Fixed::ZERO)
}

impl SkirmishController {
    pub(crate) fn enable_campaign_distress(&mut self) {
        if self.cfg.content.profile() == sta_content::Profile::Sta2Classic {
            self.distress = self.cfg.map.as_ref().map(|map| Distress::new(map.bounds));
        }
    }

    pub(crate) fn set_distress_range(&mut self, range: Fixed) {
        if let Some(distress) = &mut self.distress {
            distress.range = if range > Fixed::ZERO { range } else { Fixed::from_int(2 * CELL_SIZE as i32) };
        }
    }

    pub(crate) fn answer_distress(&mut self, view: &WorldView, events: &[SimEvent], out: &mut Vec<Command>) {
        if self.distress.is_none() || events.is_empty() { return; }
        let seat = self.cfg.player;
        let Some(me) = view.player(seat).filter(|me| !me.eliminated) else { return; };
        let visible = view.visible_to(seat);
        for event in events {
            let SimEvent::Hit { target, by, .. } = *event else { continue; };
            let (Some(struck), Some(attacker)) = (view.unit(target), view.unit(by)) else { continue; };
            if struck.owner != seat || !combat_ready(attacker)
                || !me.relations.contains(&(attacker.owner, Relation::Enemy))
                || !visible.iter().any(|unit| unit.id == by)
            {
                continue;
            }
            let Some(distress) = &mut self.distress else { return; };
            if !distress.receive(struck.pos, view.clock) { continue; }
            let range = distress.range;
            let units: Vec<_> = view.units.iter().filter(|unit| {
                unit.owner == seat && combat_ready(unit) && unit.speed == Fixed::ZERO
                    && !unit.flags.contains(UnitFlags::ENGINES_OFF)
                    && !view.is_special_forces(unit.id)
                    && !view.is_getting_repaired(unit.id)
                    && role_of(&self.cfg.content, unit.def) == Role::Warship
                    && !view.transport_rows.iter().any(|(source, _)| *source == unit.id)
                    && (unit.pos.x - struck.pos.x).abs() <= range
                    && (unit.pos.z - struck.pos.z).abs() <= range
                    && self.orders.get(&unit.id) != Some(&OrderKey::Attack(by))
            }).map(|unit| unit.id).collect();
            if !units.is_empty() {
                let order = Order::Attack { units: units.clone(), target: by };
                self.issue(view.tick, out, units, order, Some(OrderKey::Attack(by)), None);
            }
        }
    }
}
