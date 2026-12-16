# PR #2134: Roots mission API batch H1: team colours, entity scale and script text on screen

Evidence grade: read from the executable, static (and the loader source).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| mission `print` | Roots | written to the mission log only | also shown as a white line in a list of twenty down the left of the screen, kept until `clearPrint`; a print past the twentieth line clears the list first (the other profiles keep the log only) | the Roots loader's `print` (read from the loader source) |
| `deltaRoll`, `deltaPitch`, `deltaYaw` | Roots loader | stored on the handle on any entity; a value other than 0 counted as unsupported | on a nebula kept per nebula, read by every handle of it and sent to the clients; on anything else plain handle fields, not counted | the loader binds them on nebulae only (read from the loader source) |
| `Map.Visibility` | Roots loader | the counted stub | nil; the constants are on `Map_.Visibility` | the loader's property reads a table that does not exist (read from the loader source) |
| `player.color = c` | Roots loader | counted, changed nothing | sets the seat's team and minimap colour, which clients draw hulls, marks and the radar in; `player.color` reads it back. Unlike a lobby colour choice, a script colour does not swap another seat's colour away to keep seats apart: two seats may share one | the loader writes both colours as given (read from the loader source) |
| `entity.scale` on a self-scaling class | Roots loader | — | a unit whose class animates its own scale (a gate opening, a special's field) keeps its animation and does not show the script's scale | the engine's own scale animation overwrites the value each update (read from the executable, static) |
