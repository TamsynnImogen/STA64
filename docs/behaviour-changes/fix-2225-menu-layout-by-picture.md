# PR #2238: Main menu: each Fleet Operations game's own form; title only without a main picture

Evidence grade: read from the executable, static (the Fleet Operations 3.x, 4.0 and Roots hooks: main form resources and its create and paint handlers). Roots' column also measured on a frame earlier; the 3.x and 4.0 column not checked on a frame.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| main menu title | Fo3, FleetOps4 (Stock look) | the mod's name and a divider drawn over the main picture | drawn only when the mount has no main picture | no Fleet Operations main form draws a title; the picture carries it |
| main menu title | Fo4 (Stock look) | never drawn, also on a mount without a main picture | drawn only when the mount has no main picture | STA64's stand-in for a missing picture, as in the other two |
| main menu buttons | Fo3, FleetOps4 (Stock look) | STA64's own column with wide boxes, Options above Map Editor, no version line | the 3.x/4.0 form's column of small pills centred on the picture, Map Editor above Options (labelled "Map Editor" instead of "Map editor", as on Roots), the version line under it | the 3.x and 4.0 hooks share one main form and give its buttons the small pill art |
