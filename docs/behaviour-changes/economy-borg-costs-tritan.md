# PR #1799: Borg resource costs per game; unread resource key spellings ignored

Evidence grade for every row: read from the executables and hooks, static (stock Armada II's cost
getters, the 3.x hook's patch of the latinum getter, the Evolution and Roots hooks' replacement
getters, race loaders and promotion routine; Armada I's and stock Armada II's key strings). Not
measured in game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Borg latinum exemption (derived from the race name when `latinumCostModifier` is absent) | Fo3, FleetOps4, Fo4, Native | a team of the Borg race paid no latinum for builds | it pays latinum like every race (FleetOps4 and Fo4: unless the race sets `usesLatinum = 0`; Native: unless it authors `latinumCostModifier`); Sta2Classic keeps the exemption | only stock Armada II's cost getter has the name test; the 3.x hook jumps over it, the Evolution and Roots hooks replace it with the race `uses<resource>` flags |
| race `usesDilithium`, `usesLatinum`, `usesMetal`, `usesBiomatter` | FleetOps4, Fo4 | ignored | `0` frees the race's teams of that resource's build cost | the Evolution and Roots hooks' cost getters return 0 for it; installed Roots-lineage mod data uses this to free a race of latinum, so the outcome there is unchanged |
| promotion payouts (`rankup<Resource>`) | Fo3, FleetOps4, Fo4 | the latinum part scaled by the race's latinum factor (Borg: nothing) | paid as authored | the hooks add the amounts to the team with no race test or race factor |
| short resource spellings (`tritanCost`, `supplyCost`, `maxTritan`, `maxSupply`, `amtTritan`, `amtSupply`, `normalTritan`, `lotsSupply`, `tritanTransferRate`, `recycleSupply`, ...) | every profile | read as the latinum or biomatter slot's key when the stock spelling was absent | ignored | every engine and hook composes these keys from the stock resource names; A2FOExtensions' `supplyCost`, `normalSupply` and `lotsSupply` fill a pool of their own, never the biomatter slot |
| `"tritan"` in `resourcesCanHandle` | every profile | the latinum resource | names no resource (a warning); only the other words count | no engine knows the word |
| `latinumCost`, `metalCost`, `biomatterCost` | Sta1Classic | read as build costs | ignored: only `dilithiumCost` | Armada I has no such keys |
| `recycleDilithium`, `recycleLatinum`, `recycleMetal`, `recycleBiomatter` | Sta1Classic, Sta2Classic | the payback amounts on decommission | ignored: the game's own payback rule applies | only the Fleet Operations hooks read them |
| replay format | every profile | format 26 recordings replayed | format 27; format 26 recordings are refused | promotion payouts under an authored `latinumCostModifier` change where the content digest does not move |
