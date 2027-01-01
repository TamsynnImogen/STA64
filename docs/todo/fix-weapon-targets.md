# Which enemy a ship turns to, fires at and leaves alone (PR #0)

## Needs your check

- [?] Stock Armada II, Fleet Operations 3.x and 4: idle ships beside an enemy base turn to the enemy they would fire at and stay where they stand; a group that arrives keeps its formation until everyone has stopped.
- [?] Fleet Operations and Roots: an attack ordered on a unit with `invalidAsTarget` fires one volley and then waits (read from the hooks, static).

## Follow-ups

- [ ] Continues `sweep-1-weapon-targets.md`, bullets of the pulse-phaser class: the content does not tell this class from a torpedo, so an ordnance defence cannot judge them by the firing side yet; the class has to be kept when the ordnance is read.
- [ ] A freighter with a hardpoint weapon and no order: whether STA64 lets it fire at an enemy in reach, while the original's freighter controller fires no regular weapon by itself (read from the executable, static), was not checked.
- [?] An idle ship whose own pick is marked for one update takes another enemy in reach and keeps it, also after the mark is gone, and may fly off to it. Check in the running games whether the ship comes back to the first enemy (review, read from the code only).
- [?] A ship that answers a marked attacker fires once and then holds fire while the mark is renewed, with no other enemy in reach. Check in the running games that a ship beside such an attacker does the same there (read from the executables, static).
- [ ] An idle armed craft that may turn to its pick scans for it once more each tick, beside the scan its weapons make. Measure it with `sta-bench` on a large idle fleet and share the weapons' scan if it shows.
