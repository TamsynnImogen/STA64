# PR #3059: Mission Lua: more of the Roots calls work

Evidence grade: read from the loader source and the executables, static. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `alwaysRecomputeRallyPoint` | Sta2Classic, Fo3, FleetOps4, Fo4 | A yard or trading station without the key worked its default rally point out anew each time. | It keeps the one it took when placed or when it changed hands. | As the original; only a station that moves or turns shows it. |
| `CargoShip.currentCargo` with goods, `nextCargo` with goods or no route | Fo4 | 0, the number of crew. | 6, one past the resources. | The original's number for "no resource". |
| `BuildQueue:push` | all with the call | Met the class's own queue limit; where queueing charges, still paid at the start. | Meets the list's ten; where queueing charges, free. | The original's list and payment rules. |
| `BuildQueue:clear` on a builder that charges as it queues | all with the call | No refund. | What waits is given back. | As the original. |
| `Player.slotType` of a seat whose start location fixes an easy or hard computer | Fo4 | The normal level, or the lobby's. | The start location's level. | The original writes it over the lobby's. |
| Script writes of `resources.crew`, `.officers` and of a colony ship's counters without an order | Fo4 | Counted and dropped. | Kept and read back. | Raw fields in the original. |
| `craft.systems.*.maxHitpoints` on a system the class gives no points | Fo4 | The system stayed absent. | Repairs mend it to the maximum and it comes online. | The original's repair and step rules. |
| `IonStorm.state`, `timeLeft` of a storm no weapon made | Fo4 | Read Open and the class's life; a write was counted. | Its real phase and hold; a write sets the hold. | One storm rule in the original. |
| `CargoShip.cargoName` | Fo4 | The first goods of that value at the station; "" once the station was gone. | The goods taken aboard. | The original's hold points at them. |
| `BuildQueue:pop`, `clear`, `remove` on a computer player's yard | all with the call | The planner still counted the removed jobs. | It does not. | The removed job is not under way. |
| Script save data | FleetOps4, Fo4, Fo3 | No `Save` or `Load`. | Both, without the original's hidden craft. | ADR 0010 V9. |
