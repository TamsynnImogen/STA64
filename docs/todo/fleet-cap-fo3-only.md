# Fleet caps follow the Dominion War hook only (PR #1797)

## Follow-ups

- [ ] Bench (#1772): in Dominion War, a cap file without `maxCap` allows one unit; `simpleCapMode = 1` caps each class naming the file on its own (static reading: the hook counts only the class being built); `affectsAI = 0` keeps AI players from building the classes at all (static reading of the hook's check, against what the key's name suggests).
- [ ] Bench (#1772): in Fleet Operations 4.0 and Roots, a unit naming a `fleetCapFile` is not limited by that file (STA64 no longer applies it there).
- [ ] Fleet-cap tooltips are read (`capTooltip`, `capTooltipReached`, `capTooltipOver` with the hook's fallbacks) but the build button still shows STA64's own "is full" text; draw the cap texts with the used and maximum counts.
- [ ] Replacement weapons: the replace weapon's own reading of `fleetCapFile` and whether it applies `affectsAI` were not traced; STA64 applies the build rule to a replacement, `affectsAI` included for an AI owner.
