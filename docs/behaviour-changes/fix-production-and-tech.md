# PR #0000: Building, paying and the tech tree follow each game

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
| queued job the tech tree refuses at its start | FO4, Roots | dropped in silence | dropped, and the computer says the order cannot be carried out | the hooks raise that line |
| stopping a construction ship while it builds | A2, FO | nothing back | whole price back | it cancels a running build |
| paid jobs of a destroyed producer | A2, FO | refunded | lost, except with `queueInstantDeduct = 1` (FO4, Roots) | the queue goes with the producer |
| paid jobs of a boarded producer with `queueInstantDeduct = 1` | FO4, Roots | lost | back to the old owner | such a producer refunds its queue |
| pod with `destroyMeWithResearchStation = 0` on a captured station | FO | went to the captor | stays with the old owner | the hooks move only the other pods |
