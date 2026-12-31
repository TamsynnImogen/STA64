# PR #000: Computer players: helping, scouting and fighting

Armada II family. Evidence grade for every row unless it says otherwise: read from the executables, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Who answers a call for help | A2, FO3, FO4, Roots | the seat's warships | every armed craft but freighters and construction ships, also with `canAttack = 0`; none without `combat = 1` | the engines' test |
| Strike forces after a call | A2, FO3, FO4, Roots | head for the attacker | head for the caller | as above |
| A caller that is transporting | A2, FO3, FO4, Roots | goes on | stops the transport outside missions | as above |
| All-out attack, own craft that are derelict or without engines or life support | A2, FO3, FO4 | ordered like the others | blown up, also the seat's last unit, which puts the seat out | as above |
| The same | Roots | ordered like the others | left alone | Roots' engine dropped the explosion |
| Warships in the planner | A2, FO3, FO4, Roots | any armed craft | not a class without `combat = 1`, whose attack orders are refused | no refused orders |
| A scout near an armed enemy | A2, FO3, FO4, Roots | flees only when hit | flees from one within its scan or weapon range | the engines' test |
| A person's scout and nebulae | A2, FO3, FO4, Roots | takes any point | never a point in a nebula that does damage or switches shields off | as above |
| Idle station of a computer player | A2, FO3, FO4, Roots | chooses specials by its autonomy | whatever its autonomy | as above |
| Range of an automatic special at an enemy | A2, FO3, FO4, Roots | as far as its shot reaches | the enemy's centre within `range` | as above |
| Marked enemies | A2, FO3, FO4, Roots | seen by two effects without a target | left out of all picks | as above |
| A point special chosen for a unit | A2, FO3, FO4, Roots | flies to where the unit was | follows the unit | as above |
| Ion storm, drones, cloak and weapon enhancers, sensor scrambler, quantum effect, self-destruct, `techassim` weapon | A2, FO3, FO4, Roots | never chosen, or as an effect without a score | chosen by their own scores | as above |
| What a technology assimilation beam takes | A2, FO3, FO4, Roots | a random `assimilatable` special | the first in mount order that the target's side has the technology for and the caster lacks | as above |
