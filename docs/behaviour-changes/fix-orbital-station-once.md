# PR #2978: An orbital station of a map is drawn once

Evidence grade: not measured; a fault of STA64's own since #2880, which puts the station on its planet's ring. The client looked for it where the map file has it.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| What is drawn of an orbital station the map places away from its ring | Sta2Classic, Fo3, FleetOps4, Fo4 (stations: Armada II's content only) | In a match or mission the station on the ring and a second one at the map file's place, which nothing could select, move or destroy; in the map view only the second one | The station, on the ring | One object, one picture |
| Editing such a station in the map editor | the same | Added a second station to the map file | Changes the station's own entry | The editor found no entry for it |
