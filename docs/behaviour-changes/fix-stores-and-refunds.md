# PR #0000: Stores, yields and refunds

Evidence grade for every row unless it says otherwise: read from the executables and hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `MAX_DILITHIUM`, `MAX_LATINUM`, `MAX_METAL`, `MAX_BIOMATTER` | A2, FO3, FO4, Roots | limited only what a mission script writes | every income stops at them: freighters, orbital stations, resource weapons, trade, exchange, refunds, promotions, destroyed-unit refunds, gifts; a freighter still unloads and the rest is lost | the engines' one team add. A header without an entry leaves no maximum (interim, as before) |
| dilithium given back by a captured yard's queue | A1 | past `cfgMaxDilithium` | stops at it | every gain stops there |
| crew of officer quarters given back by a cancel or a capture | A1 | in full | up to the team's crew capacity; a team above it is cut down to it | as above |
| yield of a mining beam | A1 | 15 a second | each shot moves the sixth `damageBase` value of its ordnance (a single value stands for all), at most what the moon has and the hold takes, and nothing between shots | the engine has no rate. That the amount moves with the shot, not at the hit a moment later, is interim |
| what is a resource moon | A1 | class label `scrap` without `scrapValue` and `scrapCost` | every object of class label `scrap` | the engine goes by the class alone |
| `resourcesCanHandle` of a freighter | FO3, FO4, Roots | not read | the freighter mines only what it names, as in A2 | the hooks leave the routine alone |
| mining weapon, its range and its beam, of a freighter with several | all with mining beams | range and drawn beam by the node's own resource | by the resource the freighter mines | the engines pick by the mined resource |
| mining shots of a paused freighter | A2, FO3, FO4, Roots | brought nothing | bring their load until their `lifeSpan` ends; the wait for the next shot stands still | the shots are objects of their own. That the wait stands still follows STA64's rule for every other weapon |
| decommissioning a ship while an enemy boarding party flies to it | Roots | accepted | refused, as for stations | read from the executable, static |
