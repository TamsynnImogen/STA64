# Roots keys: stopped craft and planets displace move goals (odf/roots-goal-displacement)

## Follow-ups

- [ ] Roots aura tag skips (`avoidanceClass`, Fo4 only): the weapon-enhancer aura does not apply its effect to allied craft of two tag values and the sensor-scrambler aura does not apply to allied craft of two tag values, one shared (read from the executable, static). Named constants next to `ROOTS_FIRE_FROM_CLOAK_CLASS` in `specials/mod.rs`; `auras` and `aura_rows` in `specials/stock.rs`.
- [ ] Below-grid placement (`distanceBelowGrid`, `moveBelowCombatArea`), Armada II family: place objects at their authored depth below the grid as the original does (read from the executable, static).
- [ ] Wormhole transit treats an absent `moveBelowCombatArea` as true (`crates/sta_sim/src/wormholes/transit.rs:145`, `unwrap_or(true)`): check the original's default for an absent key before the below-grid placement lands, and align both readers.
- [ ] Move-goal displacement, formation and follow points: the original also tests a follower's offset point (follow, guard, formation slot) and, when the followed craft is stopped, holds the follower instead of moving the point. STA64 applies the rule only to the move target; a formation follower steering at a slot inside a stopped outsider still flies in (separation pushes it out).
- [ ] Move-goal displacement, which orders: STA64 applies it to a craft with a move target and no job that aims it itself (attack, scripted order, mining, docking, repair, construction, wormhole transit); the original applies it in its move and idle command only. Any other target writer that lands inside a stopped craft off its centre would be displaced too: review when a new target writer is added.
- [ ] Move-goal displacement, Armada I: its own steering class rule (an object of lower class than the craft's own is ignored unless it is nearly stopped) is not modelled (Armada I paused).
