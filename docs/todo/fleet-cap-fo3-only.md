# Fleet caps follow the Dominion War hook only (PR #1797)

## Follow-ups

- [ ] Bench (#1772), Dominion War: a cap file without `maxCap` allows one unit; `simpleCapMode = 1` caps each class naming the file on its own; `affectsAI = 0` keeps AI players from building the classes at all.
- [ ] Bench (#1772): in Fleet Operations 4.0 and Roots, a unit naming a `fleetCapFile` is not limited by that file (STA64 no longer applies it there).
- [ ] Fleet-cap tooltips are read (`capTooltip`, `capTooltipReached`, `capTooltipOver` with the hook's fallbacks) but the build button still shows STA64's own "is full" text; draw the cap texts with the used and maximum counts. (build-ready: no per-game rule needed: the cap texts and their hook fallbacks are already read (FO 3.x only); draw them with the used and maximum counts)
- [x] Replacement weapons: the replace weapon's own reading of `fleetCapFile` and whether it applies `affectsAI` were not traced; STA64 applies the build rule to a replacement, `affectsAI` included for an AI owner. (matches: In Dominion War a replacement slot is admitted through the same fleet-cap check as a build of the replacement class (that class's own cap file, `affectsAI` applied for an AI owner), skipped with `replacementIgnoreFleetCap` or `warpIn`. The replace weapon also reads a `fleetCapFile` of its own, but nothing uses that value. STA64 applies the build rule to the replacement with the same bypass and reads cap files for units only; read from the executable, static)
