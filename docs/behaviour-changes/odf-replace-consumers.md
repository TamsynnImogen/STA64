# PR #2302: ODF: replace-weapon key readers under the Fleet Operations hooks

Evidence grade for every row: read from the hooks and the executables, static. Armada I, stock Armada II and Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `replacementMode` 3 | FO 3.x, FO 4.0, Roots | builds the class the source was replaced from, after the tech and fleet-cap tests | builds the class the source's label names (map or script label, else the class `label`), at the aim point with no offset and no admission test; nothing when the label names no class (the originals crash) | the hooks' replace weapon step |
| `replacementMode` 4 | FO 3.x, FO 4.0, Roots | builds the class the replacement chain began with, after the fleet-cap test | builds the source class's `nextrankClass`, at the aim point with no offset and no admission test; nothing without one (the originals crash) | the hooks' replace weapon step |
| failed instant replacement without `replacementKeepOwner` | FO 3.x | waits for the next `replacementInstantCycle`, never again without one | tries again every update until a result is admitted | the 3.x hook gates the cycle with `replacementKeepOwner` only |
