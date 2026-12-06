//! The stock strategic map's main enemy base cell.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use sta_core::{Fixed, PlayerId, Vec3};
use sta_sim::view::{Relation, UnitFlags};
use sta_sim::world::{EntityKind, NEUTRAL};

use super::{Ctx, special_forces};

/// Shipped strategic AI configuration, in game units per cell.
const ARMADA_ONE_CELL: i32 = 400;
const ARMADA_TWO_CELL: i32 = 800;

/// Static executable evidence: each station adds one to its cell, even under
/// shroud. The first row-major cell with the highest count supplies its centre.
pub(super) fn main_enemy_base(ctx: &Ctx, owner: PlayerId, armada_one: bool) -> Option<Vec3> {
    let cell = Fixed::from_int(if armada_one { ARMADA_ONE_CELL } else { ARMADA_TWO_CELL });
    let (lo, hi) = ctx.map_bounds?;
    let mut counts = BTreeMap::<(i64, i64), u32>::new();
    for unit in &ctx.view.units {
        if unit.owner == owner || (!unit.owner.is_player() && !(armada_one && unit.owner == NEUTRAL))
            || unit.flags.contains(UnitFlags::DYING)
            || special_forces::removed_this_tick(ctx, unit.id)
            || ctx.relation(owner, unit.owner) == Relation::Ally
            || ctx.def(unit).is_none_or(|d| EntityKind::of_def(d) != EntityKind::Station)
        {
            continue;
        }
        let pos = ctx.placed(unit.id, unit.pos);
        if pos.x < lo.x || pos.x >= hi.x || pos.z <= lo.z || pos.z > hi.z {
            continue;
        }
        let row = (hi.z - pos.z).to_bits() / cell.to_bits();
        let col = (pos.x - lo.x).to_bits() / cell.to_bits();
        *counts.entry((row, col)).or_default() += 1;
    }
    let (row, col) = counts.into_iter().max_by_key(|&(coord, count)| (count, Reverse(coord))).map_or((0, 0), |(coord, _)| coord);
    let offset = |n: i64| Fixed::from_bits(n.saturating_mul(cell.to_bits()).saturating_add(cell.to_bits() / 2));
    Some(Vec3 { x: lo.x + offset(col), y: Fixed::ZERO, z: hi.z - offset(row) })
}
