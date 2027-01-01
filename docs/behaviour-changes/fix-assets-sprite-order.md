# PR #3005: The race's interface table wins over the common one

Evidence grade: measured (stock Armada II, Roots and Armada I: tables of our own with a name in both files); read from the executable, static (Fleet Operations runs Armada II's code here, no change found in the hook library).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a sprite name that both the common interface table and the race's `interfaceSprites` table define | all | the common table's picture | the race's picture; the icons of Armada I's three resource readouts keep the common table's | the originals read the common table first and the race's after it into one list and find the newest definition first |
| `interfaceSpritesOverrideGlobal` (race ODF key of earlier STA64 versions) | all | `1` let the race's table win | accepted without a warning, no effect | the race's table always wins; the originals do not read the key |
