# PR #2852: Special weapons ordered by a mission script or held on the way fire without research

Evidence grade: read from the executables and the hooks, static; which trees leave a weapon out is read from data. Armada I and Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Special_Attack` of a mission script | A2, FO 3.x, FO 4, Roots | nothing happened unless the mission's tech tree lists the weapon and its needs are met | the craft fires its mounted weapon at a target in reach whether or not it is researched (a cloak still needs its research) | the script call gives the attack command directly; the engine asks the tech tree only where a special is chosen (buttons, automatic use, repair of others) |
| a player's special ordered out of reach, its technology lost while the craft closes in | A2, FO 3.x, FO 4, Roots | the craft arrived and did not fire; the order stayed | the craft fires on arrival | the research is asked when the order is given, not when it fires |

Not changed: a special needs its research when a player or a computer player orders it. Shipped content is reached: the special weapons that stock Armada II's missions order by script are in none of those missions' own tech trees. The second row can happen in every Armada II family game, whose trees tie many specials to a building that can be lost.
