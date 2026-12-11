# PR #1716: mining and economy keys follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I, stock Armada II, the
three Fleet Operations hook builds, the Roots engine for the stop row). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| freighter hold | Sta1Classic | `maxdilithium`, else a fixed fallback | `maxScrap`, else the engine's default; `maxdilithium` ignored | Armada I's freighter class reads `maxScrap` as its hold and has no `maxdilithium` key |
| `<resource>ConversionRate` | Sta2Classic, Fo3, FleetOps4, Fo4 | not read: a station banked the unloaded resource | a mining station or starbase with a rate above zero banks the amount times the rate as biomatter | the engine's transfer routine |
| `speedFractionCarryingLatinum` | Sta2Classic, Fo3, FleetOps4, Fo4 | not read: a latinum freighter moved at full speed | its speed cap is interpolated by the latinum load; the cap bounds warp too, so a laden freighter under one cannot enter warp and drops out of it | the freighter's simulate routine |
| `explosionUnitsPerLatinum` | Sta2Classic, Fo3, FleetOps4, Fo4 | not read: a latinum freighter died with its usual explosion | dying with latinum aboard, it explodes with its self-destruct explosion over load times the value | the freighter's explode routine |
| `destroyed<Resource>Cost`, `destroyedCrewCost` | Fo3, FleetOps4, Fo4 | not read | the owner pays them at lethal damage, when the dying phase starts, once (negative refunds; a pool floors at zero) | the hooks' destroy routine |
| stop order on a marked freighter | Fo4 | the freighter stopped | a human player's freighter whose `explosionUnitsPerLatinum` holds the Roots marker value goes back to mining | the Roots engine's stop handler |
