# Stock race list count

## Needs your check

- [?] #1793 Compare a stock list without a count with the same list declaring one race. Repeat under each hook before changing implicit hook lists.

## Remaining

- [ ] Race list (Sta2Classic, Fo3, FleetOps4, Fo4): every `race<i>` entry within the count builds a race in slot i, in order, with the next race number; an empty or unreadable entry still takes its slot as a race with all defaults (placeholder name), so later slots and numbers do not move. The Fleet Operations and Roots hooks do not change this loop: they only enlarge each race record and read their extra race keys after the stock ones. Looking a race up by name (the ODF `race` key, scripts, `requiredAlliedRace`) is an exact, case-sensitive compare with the race file's `name`, first match wins; the Admiral's Log race switch compares without case. STA64 skips such entries and folds case (`crates/sta_content/src/race.rs`). Note: two related rows were accepted as dormant differences (odf-ms1-defaults.md Races #1793, docs-odf-verdicts-d6.md `name`); implementing this line supersedes them. Not traced: the Fleet Operations 4.0 and Roots XML tech tree's race requirement compare (keep STA64's compare there). (build-ready: A2: slot per entry, placeholder race for an empty entry, exact-case lookup (executable, static). FO 3.x, FO 4, Roots: same loop; the hooks wrap the race constructor and destructor and the allocation in the list loader only (hook, static). A1: paused)
