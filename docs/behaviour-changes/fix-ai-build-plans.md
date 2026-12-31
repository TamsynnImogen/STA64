# PR #0000: Computer players build the freighters their plan asks for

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
