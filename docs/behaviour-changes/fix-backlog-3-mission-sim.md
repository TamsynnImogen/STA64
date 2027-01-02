# PR #3011: Mission scripts in the simulation, and the campaign level

## Roots mission scripts read yards, docks and queues as the original does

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

## Objects follow what a Roots mission script writes on them

Evidence grade for every row: read from the executable and the Roots loader source, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Orbital station under a holding beam | every game with orbital stations | kept orbiting | stands still while its holding beam count is 1 or more, a script's `numberOfHoldingBeams` included | the engine runs the orbital step only below a count of 1 |
| `craft.systems.*.maxHitpoints = n` | all with mission Lua | every repair ended at the class's hit points; a higher maximum counted as reached there | every repair (the craft's own, a yard, a repair ship, a nebula) ends at the written maximum, above or below the class's, and the system comes back into service there; the health shown is of that maximum | the engine's repair compares with the craft's own maximum |
| `Planet.oldRace` | Roots missions | the race of the present holder, nil without one | the race the planet last lived under: it changes only once the people of the race before are gone, and stays when nobody holds the planet | the engine moves race and drawn population together |
| `UtritiumBall.timeLeft` on a ball no weapon made | Roots missions | read the class's `lifeTimer`; a write was counted | reads and sets the seconds the ball has left | every ball runs the same counter |
| Building beside a nebula a special weapon or a script made | Armada II family | blocked like a plain object in stock Armada II, never in the Fleet Operations games | blocks by its class (`addToPathPlanner`, `canWeBuildInHere`, `nebulaType`), as a map's nebula does | the engine registers every nebula's ground when it is made |

Checked and unchanged: a script's `allowConstruction` write changes no building site (the engine asks the switch only
as it makes the nebula), and a craft that cannot die survives a black hole, without engines hanging about its centre.

## Campaign difficulty changes damage, special weapons and Armada I computers, and has a control

Evidence for every rule: read from the executables, static. The Fleet Operations hooks do not touch these routines.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `EASY_DAMAGE`, `HARD_DAMAGE` | A1, A2, FO | not read; the campaign level left damage alone | in a single-player campaign mission the human player's craft and stations take damage times the entry on easy, or on hard and hardcore; the engine's own value when the header has none | the damage routine scales by the level for the local human team |
| a mission script's `Damage*` | A2, FO | the points as given | times the same factor for the human player's craft, the part that passes on to the hull included | the calls go through the same routine |
| `EASY_`, `DEFAULT_`, `HARD_SPECIAL_WEAPON_FIRE_MODIFIER` | A1, A2, FO | not read; the engine's own values were fixed | the header's values set the wait between special weapons ships fire on their own, in a skirmish too | the engines read the entries |
| the level behind that wait | A1, A2, FO | the computer player's own level, medium in a campaign mission | in a campaign mission the mission's level for every team; elsewhere the computer player's level, or the one its start location fixes | the routine asks for the campaign level first |
| `MEDIUM_`, `HARD_AI_COST_AND_SPEED_HANDICAP` | A1 | not read; computer players built at the human player's time and cost | outside a scripted mission medium and hard computer players build in that share of the time and pay that share of the resources, truncated; easy is unchanged | the build time and cost getters of a computer team |
| campaign difficulty control | all | settings file only | a choice on the front end's Game options page; Armada I has no hardcore; it counts from the next mission start | the place is STA64's own choice |
