# PR #0000: Guards also follow a station that changes class by rank or owner

Completes the record of #2810 (`fix-guard-follows-replacement.md`), which already made this change without naming it.

Evidence grade: the rank-up is read from the hook of Roots, static; the change of class with a new owner is inferred from it. Neither is measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Guards of a station that changes class by a rank or with a new owner | Fo3, FleetOps4, Fo4 | The guards stopped (those of a ship already went on) | The guards go on with the station in its new class, also when the new owner is an enemy | A rank-up keeps the log entry, and the hooks look the ward up by it |
