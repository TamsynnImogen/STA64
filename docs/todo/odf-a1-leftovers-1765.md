# Armada I fire arc, collision radius, life-support drain and repair-time units (#1765)

## Needs your check

- [?] Recrew hold (#1765, #1772): bench whether an Armada I starbase pauses recrewing after it is hit. STA64 keeps the post-hit hold in every profile until the bench answers; the static read shows no hold in Armada I's starbase recrew routine (moderate confidence).
- [?] Armada I restricted fire arc (#1772): bench that a restricted weapon does not fire at a target abeam or astern. STA64 tests the wedge from the unit's centre; the original tests it from each hardpoint node.
- [?] Armada I `collisionRadius` (#1772): which uses of the object radius it changes (collision, weapon range, selection) is not traced; STA64 applies it wherever it uses the unit radius.

## Follow-ups

- [ ] Armada I `collisionRadius`: whether the original scales the value by `ScaleSOD` is not traced; STA64 takes it unscaled.
- [ ] Armada I system repair at yards and repair beams: the original adds one whole point each time the per-point time runs out; STA64's service repairs continuously at the same average rate. Passive self-repair (all profiles) stays with #1775.
- [ ] Armada I life support: the issue's "keeps crew whole" does not hold; the executable stores the drained crew as a float (static). Its guard reads one more per-craft value above zero (probably health); STA64 drains while the hull is above zero.
- [ ] Armada I target masks, hit roll (`toHitWarpModifier` / `warpToHitModifier`, the stop pair) and `regularWeaponDelay` (#883): the Armada I target pick for auto-fire is not traced and `regularWeaponDelay` is graded inferred for Armada I, so these stay open.
