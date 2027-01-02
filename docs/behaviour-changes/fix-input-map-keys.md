# PR #0: Input.map decides the keys

A key the player set under Controls wins as before; saved settings are read as before. Grade of the words and what they
do: read from the executables, static (Fleet Operations and Roots run Armada II's routines; `cleanshot` from the hooks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| modifiers, waypoint, next ship, groups, grid, pause, menu, build page, tactical view | A1, A2, FO, Roots (the words each game looks up) | STA64's default keys, whatever the map says | the map's chord in place of the default; the default where the map has no such word | the map is the games' own key file, and mods ship their own |
| scroll, turn and zoom words | all originals | arrows and Ctrl with arrows only | the map's keys as well | Cedric's decision of 2027-01-02: STA64's camera keys stay, the file's are added |
| turn and zoom keys in the overview | all | only in the tactical view | in the overview too, at the same speed | the map's words work in both views |
| Armada I's order words | A1 | STA64's default keys; no key for harvest, rally, recrew, the alerts and back | the map's; a key of several orders presses the button on the page shown (INTERIM) | the game's own order keys |
| `fire_special_1` to `_5` | A1 | F1 to F5 | the map's keys; F1 to F5 without the words | the speed rail's own words |
| `toggle_orders`, `_ai`, `_trade`, `_formations` | A2, FO, Roots | by the button only | the key opens the palette page while its button is shown, and goes back | the palette's own words |
| select all, next idle ship by kind, next trading station, look at the next selected, leave groups, hide the HUD, reset the view, go to the start, screen picture, quick save | all originals, by the words each looks up | no such key | the map's key; can also be set under Controls | missing controls |
| Escape | all | opens the game menu | the same; with a hidden HUD it first brings the HUD back | no player is left without a HUD |
