# PR #2626: Mods inside a Roots install run the Roots rules

Evidence grade: read from the hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `AssetVersion` 40000 to 49999 of a mod in a Roots install | FleetOps4 → Fo4 | Fleet Operations 4 rules, menus and HUD | Roots rules, menus and HUD | the original never picks rules by the number; the engine of the install sets them |
| `AssetVersion` 30000 to 39999 of a mod in a Roots install | Fo3 → Fo4 | Fleet Operations 3 rules | Roots rules | the same; the original also shows a warning the player can dismiss |
| `standalone` mod without `AssetVersion` or `Profile` in a Roots install whose base states a Roots number under another name | Sta2Classic or another fallback → Fo4 | rules guessed from names and folders | Roots rules, menus and HUD | the same |
| `Profile=roots` beside an `AssetVersion` 30000 to 49999 in a Roots install | Fo4 | a load warning that the two disagree | no warning | the number selects the Roots rules there too |
| Saves, replays and network games of such a mod | Fo4 | accepted by the old rules | earlier ones are refused with the usual message; peers must run the mod under the same rules | the rules digest differs |

The install counts as Roots by the `AssetVersion` of its base `Data/info.ini`, or, when a mod replaced that file, by the major version in `Data/packages.ini`.

Unchanged: an explicit `Profile`, every other `AssetVersion`, and mods in any other install.
