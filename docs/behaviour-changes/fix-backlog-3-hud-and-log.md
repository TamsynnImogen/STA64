# PR #3006: HUD panels, order lines and the Admiral's Log

## Panels of the stock HUD follow the originals more closely

Evidence grade: read from the executable, static. Not compared in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Panels that drift under a nanite hit | Sta2Classic, Fo3, FleetOps4, Fo4 | Every visible `<name>PanelArea` panel of the GUI cfg, the command palette and the minimap. | The cinematic view, minimap, ship display, command palette, button panel, resource panel and replay panel. The communication, objectives, message and pause windows and any other panel stay. | The original marks only these as movable. |
| Second row of the button panel (menu, help, palette) at the start of a match | Sta2Classic, Fo3, FleetOps4, Fo4 | Hidden at every match. | Hidden when the program starts; a later match finds it as the player left it. | The original changes it only with the more button. |
| A planet's population, stock HUD | all (the Armada II family has population) | On a line of STA64's own under the owner row, in the small text size. | In `infoSingleCaptainTextArea`, in `infoSingleCaptainTextColor` (else `infoTextColor`), when the cfg has that area; else as before. | The original writes it there. |
| Picture of a planet's metal bar | Sta2Classic, Fo3, FleetOps4, Fo4 | The picture `infoSinglePlanetMetalBar` names. | The picture `infoSingleDilithiumBar` names; `infoSinglePlanetMetalBar` is not read. | No engine reads `infoSinglePlanetMetalBar`. |
| Tint of a button border (`colorBorderNormal`, `colorBorderMouseOver`, `colorBorderDisabled`) | all | Multiplied into the picture in linear light. | Multiplied into the picture's stored (display) values, as the face colours are. | The originals tint a sprite with its vertex colour. |

## Order square, order ring, laid paths and map lines

Evidence grade: read from the executable, static (the Armada I patrol path: measured), except the rows marked as STA64's own.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `GRID_FX_MAX_SIZE` absent | all | The order point's square was sized from a stand-in value | It is sized from the value built into the originals, so it is a quarter larger | The built-in value was read |
| Order point square | Sta1Classic | Not drawn | Drawn on the mid plane, without a height post | Armada I draws it |
| Order point square and posts while input rests | all | Stayed at the last point under the in-game menu, a mission window, the chat box and the editor | Hidden until input runs again | STA64's own: the point is not tracked then |
| Armed Patrol, waypoint key held, command button | Sta2Classic, Fo3, FleetOps4, Fo4 | The click cancelled the armed Patrol | The click lays a point; letting the key go orders a patrol looping through the points | The originals send a laid path with the armed command |
| Armed Patrol's waypoint key | Sta1Classic | Always Tab | The player's `enter_waypoint` key | STA64's own wiring: one key for all waypoints |
| Tab after a path laid with a rebound waypoint key | all | The first Tab release did not switch the strategic icon mode | It switches it | STA64's own wiring |
| Range rings and fire arc preview | Fo3, FleetOps4, Fo4 | Drawn before the frame moved the craft and the placement ghost, one frame behind | Drawn after | STA64's own drawing order |

## How the Admiral's Log looks

Evidence grade: read from the executable, static, except where a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Build screen, order of the rows | Sta2Classic, Fo3, FleetOps4, Fo4 | opened by class name; a press chose the column, numbers always largest first | opens by date, earliest first; a press on the same column turns the order round, another column keeps the direction | the engine keeps one direction and flips it on the column already sorted |
| Tally screen, rows | Sta2Classic, Fo3, FleetOps4, Fo4 | one row per unit type, under the unit's name; rows past `bottomY` left out | one row per ship class (`shipClass`), under the class's text in the string table; every row laid out, the screen's rectangle cuts what runs past it | the engine tallies by ship class and has no row limit on this screen |
| Build screen, class names | Sta2Classic, Fo3, FleetOps4, Fo4 | as the ODF writes them | looked up in the string table, as on the Ships screen | the engine sends them through its string table |
| Ships screen, a destroyed ship | Sta2Classic, Fo3, FleetOps4, Fo4 | "destroyed by" and the side's name; no cause when none was known | the destroying craft's own name (its class without one), then its class and side in brackets on a second line; without a known craft the game's text for an unknown cause | the engine names the craft from its record |
| column headers of Battles, Build and Tally; Ships filter texts | Sta2Classic, Fo3, FleetOps4, Fo4 | STA64's own words | the label file's log section and the string table; STA64's words where the install has none, and for the first filter button | the engine reads them there |
| player button, second line | Sta2Classic, Fo3, FleetOps4, Fo4 | always the team number | a campaign mission and a match without teams: how the player stands to that side (ally, neutral, enemy); a match with teams: the team number | the engine chooses by the kind of match |
| scroll bar slider | Sta2Classic, Fo3, FleetOps4, Fo4 | could not be taken | a press on it takes it; the list follows in whole lines while the pointer is on the bar | the engine's bar |
| log pictures under a Fleet Operations hook | Fo3, FleetOps4, Fo4 | the `.png` of any mount came before every original file | mount by mount: the `.png`, then the original file, before the next mount is asked | read from the hook, static: it tries both names at one place before the next |
| native look and text export, Ships | Sta2Classic, Fo3, FleetOps4, Fo4 | one row per class with counts | one row per ship, by its own name, with how it ended | STA64's own list, brought in line with the Ships screen |
