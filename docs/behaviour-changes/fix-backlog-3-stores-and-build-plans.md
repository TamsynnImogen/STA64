# PR #3015: Stores, production, tech and the computer's build plans

## Stores, yields and refunds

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

## Building, paying and the tech tree follow each game

Evidence grade: read from the executables and the Fleet Operations hooks, static, unless a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `usesCrew = 0` in a race file | FO4, Roots | crew was paid and tested | builds cost no crew and start with an empty crew pool, not below zero | the hooks skip the crew of such a race |
| dilithium price test of a build | A2, FO | exact | half a unit may be missing; the stock ends at zero | the original's test rounds that way |
| dilithium price test of a replacement weapon | FO4, Roots | exact | as for a build | the same test |
| race the tech tree asks about | all | the race of the producer's class | the race of the player who owns it | a captured yard follows its owner |
| `buildItem#Availability` on a `buildyard` | FO3 | could hide items of the module page | ignored | the module page does not read it |
| value of shield and weapon upgrade pods | FO3 | the highest level | the pod finished last | each finished pod writes the value |
| script order for an item the tech tree does not offer | A2, FO3 | refused | built | only buttons and the computer's planner ask |
| the same | FO4, Roots | refused | queued, dropped when it would start | the tree is asked as the job starts |
| stopping a construction ship while it builds | A2, FO | nothing back | whole price back | it cancels a running build |
| paid jobs of a destroyed producer | A2, FO | refunded | lost, except with `queueInstantDeduct = 1` (FO4, Roots) | the queue goes with the producer |
| paid jobs of a boarded producer with `queueInstantDeduct = 1` | FO4, Roots | lost | back to the old owner | such a producer refunds its queue |
| pod with `destroyMeWithResearchStation = 0` on a captured station | FO | went to the captor | stays with the old owner | the hooks move only the other pods |

## Computer players build the freighters their plan asks for

Evidence grade for every row unless it says otherwise: read from the executables and hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Freighters of a computer player with a build list | A2, FO3, FO4, Roots | as many as `min_resource_force` (3 without it), before anything else; the list's own freighter rows were ignored | the rows of `the_build_list`, in its order, each on top of the earlier rows of the same freighter | the engines treat them like any other row |
| `min_resource_force` | A2, FO3, FO4, Roots | number of freighters to keep | only the needed force of a resource goal, and the number to keep for a plan without a build list | as above |
| Computer player without a freighter | A2, FO3, FO4, Roots | builds one first | the same, but it does not wait for it when nothing is left to mine | ours: it must not stop building for good |
| Freighter rows with twelve freighters or nothing left to mine | A2, FO3, FO4, Roots | cannot happen | passed over | as above |
| Easy and hard computer player's number of freighters | A2, FO3, FO4, Roots | 2 and 4 | what the list asks for, at every difficulty | the engines have no such number |
| What the plan asks of each resource (freighters' choice of moon) | A2, FO3, FO4, Roots | authored costs | costs with the seat's handicap, the unit cost option and its race's rules | the engines use the cost getters |
| Officer limit of 0 | all | a computer player ordered what needs officers again and again, and the match refused it | it passes such units over and builds the rest of its list | ours |
| Cell width of the computer player's map | A2, FO3, FO4, Roots | no map, and so no strategic planner, above 4 million cells a layer | the width is doubled until a layer has 65536 cells at most | ours: memory and size of saves |
| `rankupDilithium`, `rankupLatinum`, `rankupMetal`, `rankupBiomatter` | FO3, FO4, Roots | paid as authored | times the unit cost option and a computer player's cost handicap, not truncated | the hooks scale them |
| Resources the use of a hook weapon or a replacement costs, and `required<Resource>` | FO3, FO4, Roots | as authored | times the same factor, not truncated | the hooks scale them |

## Computer fleets call their ships off the way to a repair yard

Armada II family. Evidence grade for every row unless it says otherwise: read from the executables and hooks, static (two readers).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A computer fleet's orders (gathering, moving in, attacking, a siege's targets) and a ship of the fleet on its way to a repair yard | A2, FO3, FO4, Roots | the ship was left out of every order and went on to the yard | it gets the orders like the others, leaves the yard's line and stays in the fleet | the engines give a fleet's orders to every ship the fleet lists |
| A computer fleet's orders and a ship of the fleet that warps to its base for want of a yard | FO3, FO4, Roots | the ship was left out of every order while it flew there | it gets the orders like the others and turns round; it carries no mark, so it may warp to its base again | the engines give a fleet's orders to every ship the fleet lists; whether they mark this trip was not read (docs/todo) |
| The order to go after the attacker of a fleet's ship, and a ship on its way to repair | A2 | left out | sent like the others | stock leaves out only a repair ship at work; the hooks and Roots leave the ship out, as before |
| A computer player's ship that left for a yard by itself (`retreatStrength`, `crewRetreatRatio`, `crewRedStatus`) and was called off by an order | A2, FO3, FO4, Roots | left for the yard again with the next hit, or when idle | does not leave a second time and takes no new goal, until it has left a yard after a repair, changed sides or a script cleared its special-forces flag | the engines' repair routine marks the craft |
| Such a ship once its fleet has ended (its attack is over, or only such ships are left in it), or in no fleet, with nothing to do | A2, FO3, FO4, Roots | did not occur | taken out of the fleet and ordered to a yard, which ends the mark | STA64's own, an accepted difference (docs/DIFFERENCES.md): the engines leave it standing |
| An idle station of a computer player that is special forces | A2 (the station class that chooses while idle), FO3, FO4, Roots | chose no special weapon | chooses like the other idle stations; with an attack under way the tests are as before | the idle routine asks neither the autonomy nor the flag |
