# The Admiral's Log follows a ship that changes class

## Needs your check

- [?] [FO3 FO4 Roots] Swap a ship once with `replacementRegisterAsNew` 0 and once with 1 (`replacementCreationType` 2 and 5), end the match and compare the Ships, Build and Score screens: one entry or two, the old one without an end, the built count. Read from the executables and the hooks, static. Bench (#1772).

## Follow-ups

- [ ] [A2 FO3 FO4 Roots] Admiral's Log: the engine counts a class's built ships from the log's entries, so the ships a side starts with count too; STA64 counts the built ones and those that came of a change of class (read from the executable, static). It changes the military score.
- [ ] [A2 FO3 FO4 Roots] Admiral's Log: after a load STA64's log starts again. A ship that took another's place keeps its entry's class and origin, but ended entries and the counts from before the save are gone.
- [ ] [FO3 FO4 Roots] `Entity:replace` of a ship by something that is neither ship nor station still lists the ship as recycled; the hook leaves its entry without an end (read from the hook, static).
- [ ] [FO3 FO4 Roots] The simulation keeps one row for every replacement of a match (`refit_log`) and hashes them all; a weapon that switches back and forth on a timer adds one each time. Drop the rows no living craft and no entry needs.
