# The Admiral's Log follows a ship that changes class

## Needs your check

- [?] [FO3 FO4 Roots] Swap a ship once with `replacementRegisterAsNew` 0 and once with 1 (`replacementCreationType` 2 and 5), end the match and compare the Ships, Build and Score screens: one entry or two, the old one without an end, the built count. Read from the executables and the hooks, static. Bench (#2946).

## Follow-ups

- [ ] [FO3 FO4 Roots] The simulation keeps one row for every replacement of a match (`refit_log`) and hashes them all; a weapon that switches back and forth on a timer adds one each time. Drop the rows no living craft and no entry needs.
