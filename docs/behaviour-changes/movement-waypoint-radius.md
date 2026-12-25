# PR #0000: A wide ship reaches a waypoint from its own radius away

Evidence grade: read from the executable, static (the same code in stock Armada II, Fleet Operations 3 and 4 and Roots; Armada I has no such radius and is unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| how near a ship must come to a waypoint with more legs behind it | Sta2Classic, Fo3, FleetOps4, Fo4 | within `pathLeadDistance`, whatever its size; wide ships on one patrol pushed each other off the shared point, which then never counted, until the stuck-order watch ended their orders | within `pathLeadDistance`, or within its bounding radius plus ten units where that is more | the rule of the original; no ship stops on its own patrol |
