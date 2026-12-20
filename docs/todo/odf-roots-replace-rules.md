# Replace and replacement weapon rules per game (#2255)

## Needs your check

- [?] Roots `requiredCrew` (bench #1772): a starbase whose replacement weapon sets the key and that has a job in its build queue ignores the weapon's button until the queue is empty; an instant replacement goes off as the queue empties (read from the hook, static).

## Follow-ups

- [ ] `replacementEnemyOfAll` (Fleet Operations hooks): the enemy-of-all-unlike relation is not modelled; the key is read and has no effect (#2251).
- [ ] `replacementDontRemoveFootprint` (Fleet Operations hooks): a station replacement without the key loses its grid block where the old box was in the original; STA64 keeps it. With the key, an old `destroyFootprint` footprint is not kept in the original; STA64 keeps it (#2252).
- [ ] `priorityBuild` for a race that pays on queueing: the cost of the jobs the hooks take out and put back is not traced, and the 3.x hook queues the priority job without a cost check; STA64 charges it and refunds the lost job (#2254).
- [ ] Replacement weapon fire sound: the hooks play the weapon's `fireSound` after the voice line; STA64 plays none (#2254).
- [ ] Roots `requiredCrew` on an owner that is not a producer: the hook reads an unrelated field in place of the queue; STA64 never holds (#2254).
