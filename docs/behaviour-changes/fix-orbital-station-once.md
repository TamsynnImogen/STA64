# PR #2978: An orbital station of a map is drawn once

Evidence grade: not measured; a fault of STA64's own since #2880, which puts the station on its planet's ring. The client looked for it where the map file has it.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| What is drawn of an orbital station the map places away from its ring | Sta2Classic, Fo3, FleetOps4, Fo4 (stations: Armada II's content only) | In a match or mission the station on the ring and a second one at the map file's place, which nothing could select, move or destroy; in the map view only the second one | The station, on the ring | One object, one picture |
| Editing such a station in the map editor | the same | Added a second station to the map file | Changes the station's own entry | The editor found no entry for it |
| A map's own fleet of a seat that starts with its race's units instead | Sta1Classic, skirmish | The simulation left it out, but its pictures stayed where the map has it, with nothing behind them | Not drawn | The same lookup; found by reading the code |
| A ship whose class goes with its owner (`factionTextureSuffix`), placed by a map | Sta2Classic, Fo3, FleetOps4, Fo4 | Drawn as the owner's class, and once more as the class the map names | Drawn once, as the owner's class | The same lookup; found by reading the code |
| Ambient sound of a resource marker (`ambientSound`) | every game, where a marker is replaced by a moon | The marker's sound played beside the sound of the moon that replaces it | Only the moon's sound | The marker is not in the game any more |
