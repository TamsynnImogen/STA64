# Which enemy a ship turns to, fires at and leaves alone (PR #0)

## Needs your check

- [?] Stock Armada II, Fleet Operations 3.x and 4: idle ships beside an enemy base turn to the enemy they would fire at and stay where they stand; a group that arrives keeps its formation until everyone has stopped.
- [?] Fleet Operations and Roots: an attack ordered on a unit with `invalidAsTarget` fires one volley and then waits (read from the hooks, static).

## Follow-ups

- [ ] Continues `sweep-1-weapon-targets.md`, bullets of the pulse-phaser class: the content does not tell this class from a torpedo, so an ordnance defence cannot judge them by the firing side yet; the class has to be kept when the ordnance is read.
- [ ] A freighter with a hardpoint weapon and no order: whether STA64 lets it fire at an enemy in reach, while the original's freighter controller fires no regular weapon by itself (read from the executable, static), was not checked.
