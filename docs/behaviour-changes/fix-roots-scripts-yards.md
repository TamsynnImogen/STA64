# PR #00: Roots mission scripts read yards, docks and queues as the original does

Only Fleet Operations 4 (Roots) mission scripts read these names. The `alwaysRecomputeRallyPoint` row also holds in play. Evidence for the original's side: read from the executable and the loader, static. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `lastBuilt` | Fo4 | Only units finished since the script started. | The unit the producer last finished, whenever that was, also after a load. | The original keeps it with the producer. |
| `BuildQueue.timeRemaining` with nothing being built | Fo4 | 0. | What a cancelled build had left, until the next one starts; 0 after a finished one. | The original's timer stops where it is. |
| `rallyPoint` while none is set | Fo4 | The zero vector. | Where the yard or trading station sends its craft by default. | The original stores that point. |
| `alwaysRecomputeRallyPoint` | Sta2Classic, Fo3, FleetOps4, Fo4 | Not read: a set rally point stayed. | **A set rally point lasts until the next new or repaired ship leaves the yard.** | The original works the point out again at every use. |
| `BuildQueue:push` | Fo4 | Refused what the yard could not build or research; charged at once where queueing charges; a class with `priorityBuild` went to the front. | Goes to the back while the queue is under its limit, whatever the class; paid for as it starts. A player's order is unchanged. | The original's push has no other check. |
| `transferRates.crew`, `.officers` | Fo4 | 0. | The class's `crewTransferRate` and `officerTransferRate`. | As the original. |
| `miningQueue` vectors | Fo4 | Always level. | Along the dock node's own axis, up or down included. | As the original. |
| `repairQueue` on a class that neither repairs nor decommissions | Fo4 | An empty queue. | nil. | The original's object crashes the game. |
| `dockingState`, `dockedShip`, `isShipDocked` as a trader leaves | Fo4 | Exit and the trader for as long as it flew clear. | Exit for one update, then an empty berth. | As the original. |
| `buildFreighter()` with a cloak that engages at spawn | Fo4 | The freighter appeared uncloaked. | It cloaks as any other new unit. | Every new object takes this step. |
