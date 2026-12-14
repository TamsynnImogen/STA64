# PR #2001: Tooltip, voice and warning keys from sweep slice M2 follow each game

Evidence grade for every row: read from the executable, static (stock Armada II and Armada I; the Fleet Operations
4 rows read from the hooks, static). Not measured on the running original.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| right-click on a sensor array with `isTranswarpGate` while its transwarp gate is open | all | the array's own vote (attack when hostile, else a move to the point) and its cursor | a move of the selected movers onto the gate's near end, which takes them through, with the wormhole cursor; whoever owns the array | the craft's right-click action asks the array for its gate and takes the wormhole action before any test of owner |
| repair ship ordered to repair a friendly station that is no repair yard for it | A2, FO | the repair line (or the no-shipyard line) | `eventRepairTargetStation` (silent when absent) | the repair-other order picks the station topic by the target's station flag |
| queued build waiting for officers | A2, FO | silent | the local player's race `insufficientOfficersEvent`, while the head waits, spaced by the event's trigger interval | the build start says it after the dilithium test |
| `hullTooltip` | FleetOps4, Fo4 | not read | replaces the unit's name in the single selection's hull picture tooltip, through the string table | the hooks read it and pass it through the string lookup |
