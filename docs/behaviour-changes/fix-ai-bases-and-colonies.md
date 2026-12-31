# PR #00: Computer players found bases and colonise planets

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
| `isResearchedByYard` pod in the build list of a starbase or research station of a computer player | FO3, FO4, Roots | ordered there again and again and always refused, so that builder built nothing else | left to the yards that list it | the hooks send the request to the yards |
