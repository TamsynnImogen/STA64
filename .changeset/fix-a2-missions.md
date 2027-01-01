---
"sta64": minor
---

Missions play closer to the originals: ships sent along a path the map marks as a loop keep flying it, a mission's camera zoom works, and an Armada II mission map without a team table starts every team with the `STARTING_*` stocks of `RTS_CFG.h`. A converted mission no longer stops at a call with a handle it never set, `canPlayerSee` answers from the player's own scan, and `IsShipAliveAndOffMap` also answers for stations and map objects.
