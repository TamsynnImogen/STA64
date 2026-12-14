# FO build and replacement keys from sweep slice M2

Open lines are tracked in #1969 (the keys this PR leaves) and the bench questions in #1772.

- [ ] [FO] `invincible`: hits, nebula damage, the damage specials and script hull writes honour it; other hull losses (collisions, gravity fall, self-destruct, kill orders) are not checked against it yet. Statically the engine's health setter drops every decrease of an invincible object, so each such path that lowers hull should honour the flag too (review of #1996).
- [ ] [FO] `invincible`: the script property of the same name still sets STA64's cannot-die flag (hull floor, ten crew instead of derelict). In the hooks both write the engine's one invincible byte; split the script property onto the ODF rule, or record why not.
- [?] [FO] `transferExtraWeapons`: the recreated extra-weapon effects keep the time they had left; whether the hooks restart the timer is not traced.
- [?] [FO] `priorityBuild`: the hooks lose the last job when the re-queue meets a full queue; STA64 refuses a job for a full queue first, so that loss never happens. Whether the original admits a priority job to a full queue is not traced.
- [?] [FO] `priorityBuild` on a queue whose head waits unpaid (pay on start): the job goes in front of it, as the hooks take out an unstarted head; not checked in a game.
- [ ] [FO4 Roots] `footprintAligned`: the grid size of the snap is an engine value the hook imports, not identified; and the Roots extension flag that drops the half-cell offset is not named. Both static questions before the snap can be implemented.
