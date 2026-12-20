# Replace and replacement weapon rules per game (#2255)

## Needs your check

- [?] Roots `requiredCrew` (bench #1772): a starbase whose replacement weapon sets the key and that has a job in its build queue ignores the weapon's button until the queue is empty; an instant replacement goes off as the queue empties (read from the hook, static).

## Follow-ups

- [ ] `replacementEnemyOfAll` (Fleet Operations hooks): the enemy-of-all-unlike relation is not modelled; the key is read and has no effect (#2251).
- [ ] `replacementDontRemoveFootprint` (Fleet Operations hooks): a station replacement without the key loses its grid block where the old box was in the original; STA64 keeps it. With the key, an old `destroyFootprint` footprint is not kept in the original; STA64 keeps it (#2252).
- [ ] `priorityBuild` for a race that pays on queueing (4.0 hook): the cost of the jobs the hook takes out and puts back is not traced; STA64 charges the priority job and refunds the lost one. The 3.x profile never pays on queueing (#2254).
- [ ] Replacement weapon fire sound: the hooks play the weapon's `fireSound` after the voice line; STA64 plays none (#2254).
- [ ] Replacement voice line: the original passes no race when it says the line; which voice set the speaker's class picks is not traced; STA64 plays it in the local player's race (#2254).
- [ ] Roots `requiredCrew` on an owner that is not a producer: the hook reads an unrelated field in place of the queue; STA64 never holds (#2254).
