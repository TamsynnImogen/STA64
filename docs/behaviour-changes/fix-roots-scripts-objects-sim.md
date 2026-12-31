# PR #0000: Objects follow what a Roots mission script writes on them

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
