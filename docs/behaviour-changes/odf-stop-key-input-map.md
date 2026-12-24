# PR #2562: commandHotkeys: the stop key comes from the install's input map

Armada I and STA64's own content are unchanged. Evidence for the original's side: read from the executable, static; the stop command's source flags are read from data. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stop key | Sta2Classic, Fo3, FleetOps4, Fo4 | S and Space, whatever the input map said. | The key the input map gives the stop pair of `commandHotkeys`. **Space no longer stops.** | The original has no other stop key. |
| Modifiers of the stop key | Sta2Classic, Fo3, FleetOps4, Fo4 | Refused with any modifier held. | The map's `+` and `-` lines decide. | As for every other pair. |
| Units the stop key goes to | Sta2Classic, Fo3, FleetOps4, Fo4 | Every own selected unit; a yard dropped its whole queue. | The units the stop command's source flags take, as its button does, whether the button shows or not. A yard the flags leave out keeps its queue. | The original gives a pair through the same check as its button. |
| Stop key while a map pick or a placement is armed | Sta2Classic, Fo3, FleetOps4, Fo4 | The pick stayed armed. | The pick ends when units stop. | As for every other pair in STA64. |
| Stop rebound under Controls | Sta2Classic, Fo3, FleetOps4, Fo4 | The player's key. | Unchanged: the player's key only, and the map's key does not stop. | STA64's own rule for every pair. |
| No input map, or none with a stop control STA64 can press | Sta2Classic, Fo3, FleetOps4, Fo4 | S and Space. | Unchanged. | STA64's own choice, so that a stop key always exists. |
| Controls page, stop tooltip | Sta2Classic, Fo3, FleetOps4, Fo4 | Showed STA64's keys. | Show the key in use; a key the map gives stop is refused for another action. | They would name a key that does nothing. |
