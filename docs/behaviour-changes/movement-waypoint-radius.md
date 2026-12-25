# PR #2732: A wide ship reaches a waypoint from its own radius away

Evidence grade: read from the executable, static (the same code in stock Armada II, Fleet Operations 3 and 4 and Roots; Armada I has no such radius and keeps `pathLeadDistance` alone).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| how near a ship must come to a waypoint with more legs behind it | Sta2Classic, Fo3, FleetOps4, Fo4 | within `pathLeadDistance`, whatever its size; wide ships on one patrol pushed each other off the shared point, which then never counted, until the stuck-order watch ended their orders | within `pathLeadDistance`, or within its bounding radius plus ten units where that is more | the rule of the original; no ship stops on its own patrol |
| an attacking ship with legs queued behind its attack, near its approach point | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | turned to the queued leg within `pathLeadDistance` of the approach point, though the attack had not ended | flies to its approach point and stops there; the queued legs wait until the attack ends, and in Armada I a far one no longer lets it go to warp near its target (STA64's own rule, not measured) | the queued legs are not its course yet |
