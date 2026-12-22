# Follow-ups from smooth-control pitch aim bound (#2258)

- [?] Attack-point orders (`Order::AttackPoint`, `Order::TacticalAttackPoint`): whether the original Armada II family clamps attack-point heights to `[SHIP_COMBAT_FLOOR, SHIP_COMBAT_CEILING]` is not measured; STA64 leaves attack points unclamped so the aim point is not shifted.
- [?] Warp-out and `step_shaped` warp-exit pitch aim bound: whether the original applies the combat ceiling/floor pitch aim bound during warp-out and shaped warp-exit phases is not measured; STA64 applies it in `straight_pitched` and `smooth::step`.
- [x] Map-depth option (`SKINNY_SHIP_COMBAT_FLOOR`/`CEILING`, `DEEP_SPACE_SHIP_COMBAT_FLOOR`/`CEILING`): when STA64 models the match's map-depth option, swap the combat height band keys accordingly for both order-point clamping and the smooth-control pitch aim bound.
