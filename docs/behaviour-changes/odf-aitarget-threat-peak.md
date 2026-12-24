# PR #2556: AItargetLocation: the temporal weapon's threat-peak score and the field cannon's random part

Evidence grade for every row: read from the executables and the hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `AItargetLocation`, temporal (stasis) weapon whose caster is not under fire, or without a shielded enemy pick or enough enemy `attackPower` | Sta2Classic, Fo3, FleetOps4, Fo4 | never cast on its own | cast at the peak of its team's threat map, at the map's middle height, once the peak is above a minimum and an enemy is within `range` | the original's second location branch for the effect |
| the score of a growing-field cannon | Sta2Classic, Fo3, FleetOps4, Fo4 | the enemies' weighted `attackPower` (interim) | the same plus a random part drawn from the sim's stream for every scoring of a weapon ready to fire | the original draws it there |
| content digest | Sta2Classic, Fo3, FleetOps4, Fo4, only content with such a temporal weapon | the base plan was not digested | the base plan's `recompute_strategy_period` is | it now decides when a team's peak is refreshed in the sim |
