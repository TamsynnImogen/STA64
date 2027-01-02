# Fleet caps follow the Dominion War hook only (PR #1797)

## Follow-ups

- [x] Replacement weapons: the replace weapon's own reading of `fleetCapFile` and whether it applies `affectsAI` were not traced; STA64 applies the build rule to a replacement, `affectsAI` included for an AI owner. (matches: In Dominion War a replacement slot is admitted through the same fleet-cap check as a build of the replacement class (that class's own cap file, `affectsAI` applied for an AI owner), skipped with `replacementIgnoreFleetCap` or `warpIn`. The replace weapon also reads a `fleetCapFile` of its own, but nothing uses that value. STA64 applies the build rule to the replacement with the same bypass and reads cap files for units only; read from the executable, static)
