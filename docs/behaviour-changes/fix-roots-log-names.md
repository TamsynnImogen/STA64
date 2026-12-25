# PR #2755: ships' names in the Admiral's Log, listener height in the tactical view

Evidence grade for every row: read from the executable or the hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Admiral's Log, first line of a Ships entry | Sta2Classic, Fo3, FleetOps4, Fo4 | the class, as the ODF writes it | the ship's own name, then the class from the game's string table in brackets; only the brackets when the ship has no name | the original writes both |
| Admiral's Log, a renamed ship | Sta2Classic, Fo3, FleetOps4, Fo4 | nothing changed | its entry takes the new name | the original's name setter renames the entry |
| `replacementKeepName` in the log | Fo3, FleetOps4, Fo4 | no effect | with the key the entry shows the old ship's name, without it the new ship's | follows from the two rows above |
| height sounds are heard from in the tactical view | FleetOps4, Fo4 | lowered, as in the normal view | the camera's own height | the hooks lower the listener in the normal view only |
