# PR #2182: Roots keys: game-setup build-time modifier, as in the original

Evidence grade: read from the executable, static (engines and Fleet Operations hooks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buildTime` absent | Sta2Classic, Fo3, FleetOps4, Fo4 | the item finished on the next tick | the item takes five seconds | the root object template of every Armada II-family engine gives 5.0 |
| recycling an item without `buildTime` | Sta2Classic, Fo3, FleetOps4, Fo4 | took no time (a share of one tick) | `DECONSTRUCT_PERCENT_TIME` of five seconds (stock Armada II: of the scaled five seconds; the hooks: times the modifier for `ship` or `trade_station` items), unless `recycleTime` is set | the recycle time follows the build time, whose absent value is the root template's 5.0 |
