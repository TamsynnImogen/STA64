# PR #1948: Station placement buffers follow each game

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `footPrintBuffer` in the object test | Sta2Classic | Added to every side of the box tested against other objects | Only widens the map-edge test and the station grid; the object test uses the box with side buffers alone (executable, static) | The engine removes the buffer again before its object scan |
| Station grid layer | Sta2Classic, Fo3, FleetOps4, Fo4 | Not modelled | A site's box widened by its `footPrintBuffer` may not overlap another station's box widened by that station's positive `footPrintBuffer`, unless `addToPlanner = 0` (executable, static) | Placed stations block the engine's placement grid with that padding |
| `footPrintBuffer` default | Sta2Classic, Fo3, FleetOps4, Fo4 | Absent read as 0 | Absent on an `is_starbase` class: the engine's larger default; else 0 (executable, static) | Engine default per class |
| `MAP_EDGE_BUFFER` (`RTS_CFG.h`) | Sta2Classic, Fo3, FleetOps4, Fo4 | Not read; a site could end on the map edge | A site's buffered box must lie strictly inside the map shrunk by the header's margin; unset leaves no margin (executable, static) | The engine reads the margin from the header |
| Starbases in the object test | Sta2Classic, Fo3, FleetOps4, Fo4 | A starbase blocked by its own box | Passed over at the default map depth; it blocks through the station grid (executable, static) | Engine skips `is_starbase` classes there |
| Station box under Fleet Operations | Fo3, FleetOps4 (without A2FOStationRotation) | Square from the model's clearance radius | The stock box with side buffers, fixed orientation, for placement and route planning (executable, static) | The hooks pass the stock box to the stock placement routine and leave planner registration stock |
| Rotated `footPrintBuffer` | A2FOStationRotation profiles, Fo4 | Dropped from the rotated box | Widens every side of the rotated box for the map edge and the grid (executable, static) | The rotated footprint includes it |
| `southBuffer` default | Fo4 | Absent read as 0 | Absent: Roots' small positive engine default (executable, static) | Roots engine default |
| Route-planner station box | Sta2Classic | Included `footPrintBuffer` | Side buffers only (executable, static) | The padding only blocks the placement grid |
