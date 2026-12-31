# PR #0000: Minimap: warnings, remembered stations and orders

Evidence grade: read from the executable, static, except where a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Marker`, `Text` of the events table | all | shown for the warning of a pause only | every event that plays shows its text, and its ring at the unit it is about; an event about no unit has a text and no ring | each engine raises these events at an object and shows both lines of the entry |
| `Marker` outside the map | all | the part of it that reached the map was drawn | no ring | the engine tests the place against the map |
| last-seen copies of stations | all with copies | no mark on the minimap | a dot or map icon as the living station's, in the colour of the owner it had | the copies are drawn in the same pass |
| an armed command and the minimap | Fo3, FleetOps4, Fo4 | the right press dropped the command and the click moved the selection | the command is aimed at the point, as in Armada II | the Fleet Operations builds leave Armada II's minimap input as it is |
| cursor over the minimap with a command or building armed | Sta2Classic, Fo3, FleetOps4, Fo4 | the arrow | the command's own cursor on open ground, its refused one where the command needs an object | same |
| repair on the minimap | FleetOps4, Fo4 | nothing | a green line from each selected craft on its way to a yard, and the repair yard picture on the yards on offer | the Fleet Operations 4 hook adds both |
| dragging in the minimap | all | a drag that left the square went on along its edge | it rests until the pointer is back on the square. Armada I: not read | the display must hold the pointer |
| dragging in the minimap in the tactical view | all | the view jumped from craft to craft while the button was held | one step per click. Armada I: not read | the tactical view takes the click only |
| a minimap click with Alt in the tactical view | all | looked at the nearest craft | looks at the point itself. Armada I: not read | Alt turns the snap off |
| the camera's outline in the tactical view | all | a white trapezoid | a yellow circle round the point the camera turns about, with a tick on the side it looks to. Armada I: not read | the tactical camera has its own outline |
| `minimapShipFilterBorder`, `minimapStationFilterBorder` | Sta2Classic, Fo3, FleetOps4, Fo4 | not read, no border | the named border, else the standard one | the filters are standard buttons |
| `MinimapMessage(object, ...)` | all | units only | any object of the map, nebulae and asteroid fields included, and a craft that has just been destroyed | the call asks only for an object of the map |
