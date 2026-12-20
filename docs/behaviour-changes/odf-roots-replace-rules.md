# PR #2255: ODF: replace and replacement weapon rules per game

Evidence grade for every row: read from the hooks and the executables, static. Armada I, stock Armada II and Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `requiredCrew` | Roots | no effect | a non-zero low byte holds the replacement weapon while its owner has anything in its build queue: orders to use it are dropped, an instant replacement waits until the queue is empty, its shot and instant cycle timers stand still | the Roots hook's replace weapon step |
| `priorityBuild` on a full queue | FO 3.x, FO 4.0, Roots | refused | queued behind the job in progress; the queue's last job is dropped (its cost given back when it was paid on queueing) | the hooks put the waiting jobs back through the engine's capped push |
| `replacementEvent` | FO 3.x, FO 4.0, Roots | silent | said with the captain voice by the new vessel, or by the old one when it stays | the hooks' replace weapon step |
