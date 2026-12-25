# PR #2562: commandHotkeys: the stop key comes from the install's input map

Armada I and STA64's own content are unchanged. Evidence for the original's side: read from the executable, static; the stop command's source flags are read from data. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stop key | Sta2Classic, Fo3, FleetOps4, Fo4 | S and Space, whatever the input map said. | The key the input map gives the stop pair of `commandHotkeys`. **Space no longer stops.** | The original has no other stop key. |
| Modifiers of the stop key | Sta2Classic, Fo3, FleetOps4, Fo4 | Refused with any modifier held. | The map's `+` and `-` lines decide. | As for every other pair. |
| Units the stop key goes to | Sta2Classic, Fo3, FleetOps4, Fo4 | Every own selected unit. | Every own selected unit, if at least one has the stop command's source flags; else none, so yards or stations alone do not stop. | The flags only decide whether the command exists for the selection. |
| Units the Stop button goes to | Sta2Classic, Fo3, FleetOps4, Fo4 | Only the selected units with the source flags. | As the key: every own selected unit once one has them. | The same routine in the original. |
| Stop on a producer that is building | Sta2Classic, Fo3, FleetOps4, Fo4 | Dropped its whole queue. | Ends the current build only; the rest of the queue goes on. | The original's stop takes one item. |
| Stop rebound under Controls | Sta2Classic, Fo3, FleetOps4, Fo4 | The player's key. | Unchanged: the player's key only, and the map's key does not stop. | STA64's own rule for every pair. |
| No input map, or none with a stop control STA64 can press | Sta2Classic, Fo3, FleetOps4, Fo4 | S and Space. | Unchanged. | STA64's own choice, so that a stop key always exists. |
| Controls page, stop tooltip | Sta2Classic, Fo3, FleetOps4, Fo4 | Showed STA64's keys. | Show the key in use; a key the map gives stop is refused for another action. | They would name a key that does nothing. |
