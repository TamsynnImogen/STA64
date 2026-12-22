# PR #2485: deep maps: placement and separation follow the height band

Evidence grade for every row: read from the executable, static (stock Armada II; the
Fleet Operations hooks pass the placement box on to the same test, and Roots changes only
the slot `upBuffer` stood in). Only a match set up with the deep map depth changes; the
shallow and normal depths, scripted missions and Armada I play as before.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `downBuffer`, `upBuffer` | A2, FO3, FO4, Roots | no effect on the deep depth: every object above or below a station site blocked it | a site blocks only an object within the band of its model box grown by `downBuffer` and `upBuffer` (engine defaults when absent; Roots: `shieldScale`, absent meaning none), widened by the object's radius | the deep depth narrows the object layer to that band |
| starbase in the object layer | A2, FO3, FO4, Roots | passed over on every depth | not passed over on the deep depth | the exception applies below the deep depth only |
| starbase in the planners | A2, FO3, FO4, Roots | its footprint padded the station grid and the route planner on every depth | no station-grid cells and no planner footprint on the deep depth (collision shape unchanged) | the planners do not register a starbase on the deep depth |
| push off a planet | A2, FO3, FO4, Roots | flat: a ship far above or below a planet was pushed sideways | height counts: nothing beyond the radii's sum in space, a push along the line between the centres inside it | the misc-object push tests height on the deep depth |
