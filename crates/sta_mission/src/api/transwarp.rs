//! Transwarp gate queries shared by the `A1` and `A2` tables. Both games read the sensor
//! array's `isTranswarpGate` for them (read from the executable, static, Armada I and the Armada II
//! family alike).

use sta_core::EntityId;

use crate::api::Ctx;

/// `GetTranswarpExitWormhole(gate)`: the far end of the wormhole the gate's generator holds open,
/// when `gate` is a live sensor array whose class has `isTranswarpGate`; else none.
pub(crate) fn exit_wormhole(ctx: &Ctx, gate: EntityId) -> Option<EntityId> {
    let unit = ctx.alive(gate)?;
    if !ctx.def(unit).is_some_and(|def| def.class.0 == "sensor" && def.is_transwarp_gate) {
        return None;
    }
    let exits = &ctx.view.a1_specials.transwarp_exits;
    let i = exits.binary_search_by_key(&gate, |row| row.0).ok()?;
    ctx.alive(exits[i].1).map(|exit| exit.id)
}

/// `GetNearestTranswarpGate(origin)`: the nearest live sensor array with `isTranswarpGate` by
/// distance on the map plane, of any team, other than `origin` itself; the first in view order on
/// a tie.
pub(crate) fn nearest_gate(ctx: &Ctx, origin: EntityId) -> Option<EntityId> {
    let from = ctx.alive(origin)?.pos;
    let mut nearest = (f32::INFINITY, None);
    for gate in &ctx.view.units {
        if gate.id == origin || ctx.alive(gate.id).is_none()
            || !ctx.def(gate).is_some_and(|def| def.class.0 == "sensor" && def.is_transwarp_gate)
        {
            continue;
        }
        let dx = from.x.to_f32() - gate.pos.x.to_f32();
        let dz = from.z.to_f32() - gate.pos.z.to_f32();
        let distance = dx * dx + dz * dz;
        if distance < nearest.0 {
            nearest = (distance, Some(gate.id));
        }
    }
    nearest.1
}
