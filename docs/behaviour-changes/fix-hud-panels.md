# PR #0000: Panels of the stock HUD follow the originals more closely

Evidence grade: read from the executable, static. Not compared in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Panels that drift under a nanite hit | Sta2Classic, Fo3, FleetOps4, Fo4 | Every visible `<name>PanelArea` panel of the GUI cfg, the command palette and the minimap. | The cinematic view, minimap, ship display, command palette, button panel, resource panel and replay panel. The communication, objectives, message and pause windows and any other panel stay. | The original marks only these as movable. |
| Second row of the button panel (menu, help, palette) at the start of a match | Sta2Classic, Fo3, FleetOps4, Fo4 | Hidden at every match. | Hidden when the program starts; a later match finds it as the player left it. | The original changes it only with the more button. |
| A planet's population, stock HUD | all (the Armada II family has population) | On a line of STA64's own under the owner row, in the small text size. | In `infoSingleCaptainTextArea`, in `infoSingleCaptainTextColor` (else `infoTextColor`), when the cfg has that area; else as before. | The original writes it there. |
| Picture of a planet's metal bar | Sta2Classic, Fo3, FleetOps4, Fo4 | The picture `infoSinglePlanetMetalBar` names. | The picture `infoSingleDilithiumBar` names; `infoSinglePlanetMetalBar` is not read. | No engine reads `infoSinglePlanetMetalBar`. |
| Tint of a button border (`colorBorderNormal`, `colorBorderMouseOver`, `colorBorderDisabled`) | all | Multiplied into the picture in linear light. | Multiplied into the picture's stored (display) values, as the face colours are. | The originals tint a sprite with its vertex colour. |
