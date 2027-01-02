# What the Admiral's Log counts (fix/admirals-log-counts)

## Needs your check

- [?] [A2] Fight at two planets at once, end the match and open Battles: one battle per place, also where nobody was lost.
- [?] [A2] Capture a ship with a boarding party. Your Ships list has a new entry for it, the old owner's says who took it.
- [?] [A2 FO Roots] Save in the middle of a match, load and end it. The log covers the time before the save as well.

## Follow-ups

- [ ] [FO3 FO4 Roots] The hooks put records of their own in place of the engine's for a craft that changes owner and for a craft destroyed during its decommission; what they write is not read. Until then the entry of a captured craft goes on, and a craft destroyed on its way to be taken apart is listed as recycled (`LogRules` in `admirals_log/rules.rs`).
- [ ] [A2 FO3 FO4 Roots] The Build screen's lost column counts only entries ended by a killer in the engine; STA64 counts every destroyed craft (read from the executable, static).
- [ ] [A2 FO3 FO4 Roots] A fight with a craft of no seat opens no battle in STA64's log; whether the engine lists one is not read.
- [ ] [A2 FO3 FO4 Roots] Whether research pods are in the list the engine sums for a side's strength is not read; STA64 counts ships and stations only.
