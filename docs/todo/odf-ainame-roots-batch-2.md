# aiName: the mine controller's chase and an object's missing current command (PR #2550)

## Needs your check

- [?] Roots, stock Armada II, Fleet Operations 3.x and 4: a mine array of the install still chases an enemy that comes near and flies home after it (#2400).

## Follow-ups

- [ ] The mine controller on a class other than the mine array does nothing in STA64 (inferred; what the original does there is not traced) (#2400).
- [?] The mine controller's `InStopMode`, `InAttackMode` and `OutOfSpecialAttackMode` answer false (inferred from the missing craft process, as for an object without a controller; only the current command was traced for the mine controller) (#2400).
