# PR #1726: physics selector and Borg flight keys are read per game

Evidence grade for every row: read from the executable, static (stock Armada II;
the Fleet Operations engines and hooks leave the routine unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| physics file without a positive `combatSpeed` | Sta2Classic, Fo3, FleetOps4, Fo4 | the unit moved at its `impulseSpeed` (combat speed taken as the impulse speed) | the unit never moves, with a load warning | the engine gives such a craft no flight control |
