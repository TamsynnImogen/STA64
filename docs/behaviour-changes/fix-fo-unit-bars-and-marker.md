# PR #2790: Fleet Operations 3.x, 4 and Roots: when units show bars, the marker and their group number

Evidence grade: measured in Fleet Operations 4 and Roots, read from the executable, static, for Fleet Operations 3.x, unless a row says otherwise. Armada I and stock Armada II are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| bars on a damaged unit | FO 3.x, FO 4, Roots | every damaged unit in view, whoever owns it | the local player's own damaged units only | measured; 3.x static |
| bars on a selected unit | FO 3.x, FO 4 | only when damaged or while the hover readout is up | always, whoever owns it | measured in FO 4; 3.x static |
| bars on the hovered unit | FO 3.x, FO 4, Roots | after Armada II's delay, brightening | at once and without a fade, unowned units too | measured (FO 4: within the frames the bench drew); 3.x static |
| bars on other selected units while one is hovered | FO 3.x, FO 4 | only those of the hovered unit's team, no stations | every selected unit, stations too | static; stations measured in FO 4 |
| special-energy bar | FO 3.x, FO 4 | drawn with the others | never drawn | measured in FO 4; 3.x static |
| strength of the bars | FO 3.x, FO 4, Roots | full, or the hover fade | full on the hovered unit, a little weaker on the others | static |
| bars on moons, asteroids, background planets and other terrain | FO 3.x, FO 4, Roots | when damaged, or while the hover readout was up | none | static |
| bars on planets | FO 4, Roots | as on any unit | none | measured in Roots; FO 4 static |
| marker | FO 3.x, FO 4 | Armada I's flat marker under selected and hovered units | the race's bracket, facing the camera, on the hovered unit only | measured in FO 4; 3.x inferred from its data |
| marker on planets | FO 4, Roots | as on any unit | none | measured in Roots; FO 4 inferred |
| control-group number | FO 3.x, FO 4, Roots | not drawn | on selected units, stations included | static |
