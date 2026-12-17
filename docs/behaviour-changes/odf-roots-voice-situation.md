# PR #2185: Roots keys: voice combat situation refreshed as in the original

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Combat situation behind `eventSelectCombat`, `eventSelectEasyCombat`, `eventSelectHardCombat`, `eventRepairCombat`, `eventMoveFleeCombat` | Fo3, FleetOps4, Fo4 | Counted afresh for every line | Kept per armed unit and reassessed at a fixed interval of game time, or at once when a counted unit dies; a line reads the last assessment (executable, static) | The original's combat assessment refreshes on that interval and on a tracked unit's death |
| Combat situation reach | Fo3, FleetOps4, Fo4 | Larger of the sensor range and every weapon's range, special weapons included | Larger of the scan range times the team's sensor upgrade and the longest regular weapon range (executable, static) | The original's radius is the team scan range or the longest regular weapon range |
| Decloaking units in the combat situation | Fo3, FleetOps4, Fo4 | Counted when seen | Not counted (executable, static; STA64 has no team-wide sight of cloaked units in these profiles) | The original skips decloaking units unless the team sees cloaked units |
