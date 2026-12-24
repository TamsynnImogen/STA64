# PR #2647: Prices and recycling refunds follow the cost options

Evidence grade for every row: read from the executables and hooks, static. Not measured in game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Build button and placement ghost: can the player pay | A2 family | tested the listed cost: below 100 percent unit cost they refused what the simulation would build, above it they allowed what it refused | test the price the simulation charges (unit cost modifier, race cost rules) | one price for the player and the simulation |
| Resource costs in a build tooltip | A2 family | the listed cost | the price the player pays; a resource the player's race does not use is not listed | the engine's tooltip reads the team's cost getters |
| Officer shortage line for a waiting build | A2 family | its dilithium test used the listed cost | uses the price the player pays | the engine tests the team's dilithium cost first |
| Refund by recycle fractions, and the yard chosen by them | FleetOps4, Fo4 | a share of the listed cost (less resources the race does not use) | a share of the price the owner pays now: unit cost modifier and a computer seat's cost handicap included, truncated | the hooks pay the fractions of their cost getters |
| Refund of a unit without `recycle<Resource>` amounts | Fo3 | the race or yard fractions of the listed cost, and its crew | its crew only; the fractions still weigh the yards when one is chosen | the hook pays the four authored amounts and has no fractions |
| `recycleDilithium`, `recycleLatinum`, `recycleMetal`, `recycleBiomatter` | Fo3, FleetOps4, Fo4 | paid as listed | times the unit cost modifier and a computer seat's cost handicap, not truncated | the hooks multiply the amounts by that factor |
