# Physics file without a positive combatSpeed (PR #2190)

## Follow-ups

- [ ] Move orders on a craft without a flight control (Armada II family, mod-only): a craft whose physics file sets no positive `combatSpeed` (or names none) never moves in the original or in STA64, but the original may still hold a move order: the order ends at once when the goal already lies within the class's inherited `tooCloseToTurn` (the craft root value), otherwise it stays open. STA64 does not let a unit without speed take a move order. Whether the original offers the order for such a craft (command availability by engines system) was not traced. No shipped data set has such a physics file. (build-ready: A2, FO 3.x, FO 4, Roots: no control, order ends only within the root `tooCloseToTurn` of the goal (executable, static); command availability not traced. A1: not concerned)
