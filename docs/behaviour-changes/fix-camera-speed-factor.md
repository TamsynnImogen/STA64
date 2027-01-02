# PR #1: A mod's camera speeds count, and Armada II's construction bar is in its place

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `SCROLL_ACCELERATION`, `MAX_SCROLL_SPEED` | all | not read | the map scrolls by the product of their ratios (mod over base game) faster or slower | read from the executable, static (Armada II family; Armada I not read): their product is the steady scroll speed |
| `KEYBOARD_SCROLL_RATE` | all | not read | the same for scrolling by key | the first value of the player's keyboard speed (same grade) |
| `ROTATION_SCROLL_COEFFICIENT`, `CINEMATIC_ROTATION_COEFFECIENT`, `ZOOM_SCROLL_COEFFICIENT` | all | not read | the same for turning, turning the tactical view by key, and zooming | Cedric's decision of 2027-01-02: a mod's value is a factor on STA64's own speed |
| a mod without these entries or with the base game's values, and every game without a mod | all | STA64's speeds | unchanged | same value, factor 1 |
| bar of a ship or station under construction on its card | A2, FO, Roots | placed from `infoSingleConstructionBarArea` | placed from `infoSingleConstructionArea`, with the layout's bar picture | the key these games read (read from the executable, static); Armada I reads the other one and is unchanged |
