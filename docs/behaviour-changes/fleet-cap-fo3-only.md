# PR #NNNN: Fleet caps follow the Dominion War hook only

Evidence grade for every row: read from the executable, static (the Dominion War hook's cap-file reader and build
check; no reader in the Armada engines or the Fleet Operations 4.0 and Roots hooks). Not measured in the running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `fleetCapFile` | Sta1Classic, Sta2Classic, FleetOps4, Fo4 | the named cap file limited builds and replacements | ignored; caps come from the tech tree only | only the Dominion War hook reads the key |
| `maxCap` absent | Fo3, Native | no limit of the file's own | one unit | the hook's default is 1 |
| the build's own weight | Fo3, Native | refused once the weighted count reached `maxCap`, whatever the new unit weighs | allowed while the weighted count plus the new unit's own weight stays at or below `maxCap`; a class the list does not name weighs nothing | the hook adds the new unit's weight before comparing |
| `countConstructions` | Fo3, Native | builds in progress never counted | counted unless the file sets 0 | the hook reads the key, default on |
| `simpleCapMode` | Fo3, Native | not read; the class list was used | each class naming the file counted on its own, weight 1; the list is not read | the hook reads the key |
| `affectsAI = 0` | Fo3, Native | not read; AI players capped like anyone | AI players may not build the classes at all | the hook's check refuses AI players when the key is off |
| `fleetCapClass#` | Fo3, Native | every index read, gaps skipped | the list stops at the first missing index | the hook reads indices from 0 while the key exists |
| `capTooltipOver` | Fo3, Native | read from `capTooltipReached` | read from `capTooltipOver`, falling back to `capTooltipReached`; `capTooltipReached` falls back to `capTooltip` | the hook's fallback chain |
