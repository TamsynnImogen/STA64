# PR #1950: Target hardpoint keys follow each game

Evidence grade for every row: read from the executable, static (stock Armada II and
Armada I; the Fleet Operations hooks and the Roots engine leave these routines unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| when a hit's location is rolled | A2, FO | when the hit lands | when the shot is made; the shot carries it to its hit | the engine rolls it at ordnance creation and aims the shot there |
| `cfgFACING_WEIGHT`, `cfgFACING_CONSTANT` | A2, FO | read, not applied: the `*HitPercent` keys alone | that share of each location's weight comes from the distance of the shooter's firing node to the location's aim nodes; a unit with no aim nodes gives that share to the hull | the engine's location roll blends both |
| `criticalTargetHardpoints` in the location roll | FO | no part | its nodes take part in the facing blend for the hull location | the hook fills the hull location's list, which the blend reads |
| drawn beam or shot end | A2, FO | a location from a hash of the shot, by percentages | the location the simulation rolled at fire | the end is the rolled location's node |
| hit whose rolled system died before it landed | A2, FO | (rolled at the hit) | goes to the hull, no second crew loss (INTERIM, not measured) | the location now comes from the fire |
