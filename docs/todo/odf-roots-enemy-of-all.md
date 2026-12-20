# replacementEnemyOfAll: the enemy-of-all-unlike relation (PR #2270)

## Needs your check

- [?] Fleet Operations (3.x, 4.0, Roots): an own-side object of another class opens fire on a new object from a replacement with `replacementEnemyOfAll = 1` unprompted, and objects of the new object's class on an enemy side leave it alone (read from the hooks and the executables, static). Bench checklist #1772.

## Follow-ups

- [ ] The other readers of the object relation still ask the seats: the hit that raises an alert and counts for retaliation, a special that switches to an attack on its target, the automatic specials' enemy pick (4.0, Roots), boarding, kill credit for ranks, the Roots enemy-hit window of the invalid-target mark, freighter and mining enemy tests, and the computer player's view. Each needs its engine reader checked for the object test before it moves to the unit-level relation (#2251).
- [ ] Shared sight and point-defence cover use the confirmed seat relation; whether the engine's sight sharing reads the object ally test with the flag is not traced (#2251).
- [ ] The engine's object tests start with a forced-enemy flag and the mind-control checks, which win over this flag; STA64 has neither, so nothing precedes the flag. When mind control arrives, its test goes before the flag in `Diplomacy::units_enemy` (#2251).
