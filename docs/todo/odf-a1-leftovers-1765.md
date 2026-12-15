# Armada I fire arc, collision radius, life-support drain and repair-time units (#1765)

## Needs your check

- [?] Recrew hold (#1765, #1772): bench whether an Armada I starbase pauses recrewing after it is hit. STA64 keeps the post-hit hold in every profile until the bench answers; the static read shows no hold in Armada I's starbase recrew routine (moderate confidence).
- [?] Armada I restricted fire arc (#1772): bench that a restricted weapon does not fire at a target abeam or astern. STA64 tests the wedge from the unit's centre; the original tests it from each hardpoint node.
- [?] Armada I `collisionRadius` (#1772): which uses of the object radius it changes (collision, weapon range, selection) is not traced; STA64 applies it wherever it uses the unit radius.

## Follow-ups

- [ ] Armada I `collisionRadius`: whether the original scales the value by `ScaleSOD` is not traced; STA64 takes it unscaled.
- [x] Armada I system repair at yards and repair beams: the original adds one whole point each time the per-point time runs out; STA64's service repairs continuously at the same average rate. Passive self-repair (all profiles) stays with #1775. (accepted: continuous repair at same average rate; difference not visible)
- [x] Armada I life support: the issue's "keeps crew whole" does not hold; the executable stores the drained crew as a float (static). Its guard reads one more per-craft value above zero (probably health); STA64 drains while the hull is above zero. (accepted: A1 life support drain guard differs slightly; edge case)
- [ ] Armada I target masks, hit roll (`toHitWarpModifier` / `warpToHitModifier`, the stop pair) and `regularWeaponDelay` (#883): the Armada I target pick for auto-fire is not traced and `regularWeaponDelay` is graded inferred for Armada I, so these stay open. (fix: Armada I `regularWeaponDelay`: when a special fires, every non-special weapon of the craft waits that many more seconds (same as Armada II; now read from the executable, not inferred), so STA64 should apply it in Armada I. Hit roll: the warp pair and the stop pair add to the hit chance by shooter and target speed state, each side only if its object allows modifiers. Target masks: used by the attack cursor and the computer player's special choice; the auto-fire target pick of regular weapons is still not traced; read from the executable, static)
- [ ] Armada I system repair at yards and repair beams: STA64 applies the Armada II crew-status and race factors (`a2_modified_system_time`) to Armada I's per-point time; Armada I's own repair-time modifier is not read yet. A per-point time too large for the fixed-point range falls back to an instant repair.
- [x] Armada I restricted fire arc: the wedge's `min_dot` came from `cos(atan(slope))` in `f64` at load; `1 / sqrt(1 + slope^2)` gives the same value from a correctly rounded operation, so no platform's libm can move it. Done in #1976: built from the square root, its bits pinned by a test.
