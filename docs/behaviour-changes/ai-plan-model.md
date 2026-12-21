# PR #2451: computer player plan model and strategic config (Armada II family)

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet
Operations builds and Roots run the plan routines unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `patrol_one_in_n` when the race's Instant Action plan leaves it out | Sta2Classic, Fo3, FleetOps4, Fo4 | STA64's value | the base plan's value (STA64's value only when no plan sets one of at least one) | every plan file is laid over the base plan, and teams start from it |
| `resource_dilithium_tendency`, `resource_latinum_tendency`, `resource_metal_tendency` when the loaded plans leave them out | Sta2Classic, Fo3, FleetOps4, Fo4, skirmish and mission seats | 0 | the base plan's value, else 0 | as above |
