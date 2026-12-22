# PR #2499: HUD: effect bar tooltip join, blink finding and mouse lines in the input map

Evidence grade: read from the executable and the Fleet Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Effect bar weapon tooltip | Fo3, FleetOps4, Fo4 | The verbose text replaced the title after the verbose delay. | From the verbose delay the title, the string table's tooltip separator and the verbose text show in one box. | The original joins them. |
| Input map mouse button lines | Sta2Classic, Fo3, FleetOps4, Fo4 | A command bound to a mouse button in the input map never fired. | A left, middle or right button line holds while the button is down, like a key line. | The original tests the button like a key. |
