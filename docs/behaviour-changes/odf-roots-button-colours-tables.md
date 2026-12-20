# PR #2257: button face colours and Admiral's Log table screens per game

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet
Operations 3.x and Evolution engines and Roots run the same routines, the Evolution and Roots hooks
redraw the command grid with the same colours in the same order). The panel group's normal and
mouse-over tints were also measured on stock Armada II. Armada I and Native do not change.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `colorNormal`, `colorMouseOver`, `colorPressed`, `colorActive`, `colorDisabled` on the button panel | Fo3, FleetOps4, Fo4 | STA64's own tints (lighter on hover, grey when pressed or disabled) | the shared button ODF's five colours, multiplied in display values | the panel's buttons are standard buttons in every Armada II family engine |
| the same on the button panel | Sta2Classic | normal, hover and pressed from the button ODF; disabled and active STA64's own | all five from the button ODF | as above |
| the same on the command grid (commands, build items, specials) | Sta2Classic, Fo3, FleetOps4, Fo4 | the button ODF's colours multiplied in linear light; hover before active | multiplied in display values; an armed or lit button keeps the active colour while hovered (disabled, pressed, active, hover, normal) | the button routine's vertex colour and state order |
| the same on the minimap filter buttons, the pause box's unpause button, the objectives okay button | Sta2Classic, Fo3, FleetOps4, Fo4 | plain picture (filters) or STA64's own tints | the button ODF's colours by state; the filters also play the HUD button sounds (under any stock look whose interface config defines the filter areas, Native included) | they are standard buttons; the button class plays the rollover sound |
| `horizontalOverlay`, `verticalOverlay` | Sta2Classic, Fo3, FleetOps4, Fo4 | drawn under the lists, stretched to the rectangle; a rectangle with no size took the picture's size | drawn last, at the picture's own size, cut to the rectangle; no size draws nothing | the overlay routine copies the picture unscaled into the rectangle after the rest |
| `generalTextColor` on the Tally effectiveness text | Sta2Classic, Fo3, FleetOps4, Fo4 | the selected player's colour | `generalTextColor` | the Tally screen sets it on that label |
| `generalTextColor` on the Timeline legend | Sta2Classic, Fo3, FleetOps4, Fo4 | `generalTextColor` | the engine's default label colour | the Timeline screen sets no colour on its labels |
| `generalTextColor` parts outside 0..1 | Sta2Classic, Fo3, FleetOps4, Fo4 | held to 0..1 | converted as part times 255, truncated, low eight bits (in range: up to one step darker; outside: wraps) | the engine's conversion |
