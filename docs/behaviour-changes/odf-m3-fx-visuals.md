# PR #2026: Commando, nanite, shield-type and build-animation effect keys follow each game (sweep M3)

Evidence grade for every row: read from the executables, static (Armada I, stock Armada II; the Fleet Operations
hooks and the Roots engine leave these routines unchanged, or the hook itself was read). Presentation only: no sim,
replay or snapshot change.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| commando team after its hit (`stayDuration`, `fallDuration`, `fallRate`, `rotationRate`) | all | nothing drawn after the hit | its `shotGeometry` model stays on the target for `stayDuration`, then falls `fallRate` per second for `fallDuration`, its pitch stepped by `rotationRate` each update; nothing when both times are 0 | the team class keeps the model on its target and drops it after the hit |
| nanite spin (`rollRate`) | all | steady recipe spin | the roll grows each update by `rollRate` x the update time and is applied again in full, so the spin speeds up over the flight | the nanite class re-applies its accumulated angle each update |
| `shieldGeometryName` | all | ignored; every ordnance draws the plain shield hit | picks the shield-effect type by exact name (Armada I two types, the Armada II family eight); another type draws its stock model, under the Fleet Operations hooks the target craft's key for the type | the ordnance class looks the name up in the engine's type list |
| shipyard `buildAnimation` | all | the yard's event tracks play forward and back on each build start and end; cycle tracks loop | the whole model goes to its last key while idle and its first while building (Armada II family; building outranks the repair dock), or on build events only in Armada I (shut until the first build ends) | the shipyard sets its animation flags from its building |
