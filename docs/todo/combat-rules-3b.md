# Target choice and point defence: rules in one place (SIM-87, part 3b)

## Follow-ups

- [ ] Armada I: how a unit rates its targets (what the score divides by, whether it has a floor, whether the distance is measured in space, what an attack without a target does when none scores) has no evidence written down (`TargetChoice` in `crates/sta_sim/src/combat/rules.rs`). It keeps STA64's earlier pick.
- [ ] Fleet Operations and Roots: that a point defence also covers allies is taken over from Armada II, not looked at (`point_defence_covers_allies` in the same file).
- [ ] Fleet Operations 3: its ordnance defence still works as any other point defence; its hook's own scan is not built (`OrdnanceDefence`).
