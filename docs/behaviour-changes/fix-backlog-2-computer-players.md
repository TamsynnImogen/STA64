# PR #2988: Computer players cloak, found bases and help each other

## Computer players cloak and keep formation

Armada II family. Evidence grade for every row unless it says otherwise: read from the executables, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `EASY_AI_CLOAK_PERCENT`, `MEDIUM_AI_CLOAK_PERCENT`, `HARD_AI_CLOAK_PERCENT`, `cfg_MIN_MOVE_DISTANCE_FOR_CLOAK` | A2, FO3, FO4, Roots | not read; a computer's craft never cloaked for a move | a craft sent farther than the distance cloaks by the chance of its player's level, unless an enemy hit it within a second (Roots: three) | the engines' own rule |
| Scout order | A2, FO3, FO4, Roots | every craft that can cloaks | a computer's craft by the same chance; a human player's stays as it is | only the computer's routine cloaks |
| Formation behind a cloaked leader | A2, FO3, FO4, Roots | followers stay visible | a computer's followers cloak too | as above |
| Cloaked computer craft on a move, itself or an ally in scanner range under attack | Roots | stays cloaked | decloaks | Roots' own change |
| Attack without a target, fully cloaked | Roots | stays cloaked and does not fire | decloaks | Roots does not ask for a target; the other games do and keep the old rule |
| Recloak wait of a Fleet Operations cloak that takes weapons and shields | FO3, FO4, Roots | applies to everyone | not to a computer's craft | the hooks leave it out |
| Fleets of a computer player | A2, FO3, FO4, Roots | ships move one by one to the same point | they fly in formation, at warp too: sieges in formation file 1, the others in 2 (without a file, 2 is the built-in X) | the engines' formation numbers |
| Spotter of a siege | A2, FO3, FO4, Roots | flies visibly | cloaks if it can, and goes to green alert | as the engines do |
| Ship that repairs another, its fleet under attack | A2, FO3, FO4, Roots | sent to defend | stays at its repair | as the engines do |
| Escort goal | A2, FO3, FO4, Roots | the ships guard the escorted craft | they fly to where it is, each time the goal is carried out | the engines give a plain move |
| All-out attack | A2, FO3, FO4, Roots | takes enemies in sight | also the enemy stations seen at some time | as the engines do |
| Order of a formation's leader given up as stuck | all | the computer player forgets the leader's order only | that of every member, so all are sent again | STA64's own watch |
| `SetStayInFormationWhileMoving`, a fleet sent at warp | A2, FO3, FO4, Roots | ignored at warp | followed | as for a plain move |

## Computer players found bases and colonise planets

Armada II family. Evidence grade for every row unless it says otherwise: read from the executables, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Station sites of a computer player | A2, FO3, FO4, Roots | all round its start | round the base of the row's `m_base_num`: the first at its starbase, a starbase's beside a planet (else at a resource), a mining or trading station's at the resource it is shortest of | the engines' own bases |
| `cfgPLANET_BASE_BUILD_BUFFER`, `cfgRESOURCE_LATINUM_SPACING` | A2, FO3, FO4, Roots | not read | distance of a planet's base from its surface; least distance of a resource's base from the others | as above |
| `resource_distance_multiplier`, `resource_health_multiplier` | A2, FO3, FO4, Roots | stored only | weigh the resource a base is founded at | as above |
| `resourcesCanHandle` of a starbase, mining or trading station | A2, FO3, FO4, Roots | read only with a free freighter | also the resources a computer player founds a base for it at | as above |
| Unsafe base | A2, FO3, FO4, Roots | kept | dropped at the next station order when its losses and threat are above its limit and twice those of the safest resource | as above |
| Every base dropped | A2, FO3, FO4, Roots | cannot happen | the next station order founds base 0 again | ours: the original may stop building for good |
| Several rows of one station in a build list | A2, FO3, FO4, Roots | only the first row's number was built | each row asks for its number on top of the earlier ones, at its own base | the engines' count |
| No room round a base | A2, FO3, FO4, Roots | wider rings round the start | the next base; with none free no station is ordered | as above |
| Number of bases | Roots | 10 | 11, and a base also goes to a resource with nothing left | Roots' own change |
| Site `warpIn` results of a computer player fly to | FO3, FO4, Roots | place of the station that founded the base | the base's own site | as above |
| `checkTechnologyAvailable` | A2, FO3, FO4, Roots | builds followed the Instant Action plan of the seat's race, whatever its list named | they follow the plan the seat holds now, in missions too, and only for the units of its build list | the engines ask the current plan |
| Idle colony ship of a computer player | A2, FO3, FO4, Roots | stays where it is | colonises the nearest free planet, a safe one first; outside missions one that can cleanse also another side's | as the engines do |
| Idle scout of a computer player | A2, FO3, FO4, Roots | idle when it stands still | idle when it has no order; one held on its way to the rally point goes on | the engines ask for the order |
| Station order of a computer player's construction ship | every game | forgotten 90 seconds after it was given, also while the ship was still flying to its site: the ship then got another site half-way | kept for as long as the ship is under way, and forgotten after that time only once it stands with nothing begun. The stuck-order watch still ends an order that gets no nearer | ours, not measured: a long way is no failed order |

## Computer players: helping, scouting and fighting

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
