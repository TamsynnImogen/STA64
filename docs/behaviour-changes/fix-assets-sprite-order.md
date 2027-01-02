# PR #3005: The race's interface table wins over the common one

Evidence grade: measured (stock Armada II, Roots and Armada I: tables of our own with a name in both files; the icons: stock Armada I; Fleet Operations 4: the same on one button); read from the executable, static (Fleet Operations 3 runs Armada II's code here, no change found in the hook library).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a sprite name that both the common interface table and the race's `interfaceSprites` table define | all | the common table's picture | the race's picture, wherever the HUD looks in both tables; the objectives panel, the bridge scene and the marks drawn in the world still read the common table only | the originals read the common table first and the race's after it into one list and find the newest definition first |
| a button or picture with several candidate names (a build item's model name, then its ODF name), where the tables define different ones | all | the common table was asked for every name before the race's | the first name that either table has | the originals hold both tables in one list |
| the icons of the three separate resource readouts of Armada I's HUD | Sta1Classic, and any HUD layout with such readouts | the picture in its own colours | the picture multiplied by the local player's map colour | the original sets that colour before it draws these icons (measured: stock Armada I with a red, a blue and a green player; a yellow icon is dark green for a blue player there too) |
| `interfaceSpritesOverrideGlobal` (race ODF key of earlier STA64 versions) | all | `1` let the race's table win | accepted without a warning, no effect | the race's table always wins; the originals do not read the key |
