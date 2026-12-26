# PR #2849: Unowned scavengers and missile craft use their weapon without research

Evidence grade: read from the executables and the hooks, static; which trees leave a weapon out is read from data. Armada I and Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| tractor of an unowned craft with the salvage controller | A2, FO 3.x, FO 4, Roots | fired only if the tech tree lists it and its needs are met | fires whether or not it is researched | the engine asks the tech tree where a special is chosen (buttons, automatic use, repair of others), not where a commanded special fires; the controller commands it directly |
| `missileDetonator` special of a craft with the missile controller | A2, FO 3.x, FO 4, Roots | the craft reached its target and nothing happened unless the tech tree lists the weapon and its needs are met | the weapon goes off at the target whether or not it is researched | the controller fires it directly |

Not changed: a special ordered by a player, automatic use, repair and cloaking still need the research. Shipped content is reached in Armada II and Fleet Operations 4: some of their trees leave the scavenger's tractor out, and none lists the detonator. The trees of Fleet Operations 3.x list the tractor. Roots' own data has no craft with the salvage controller, and its match trees list its detonator.
