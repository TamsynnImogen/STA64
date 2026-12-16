# PR #2143: Roots player colour reads the seat's colour before a script sets it

Evidence grade: read from the executable, static (the engine and the Roots mission loader), the map record's position checked read from data.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `player.color` before a script write | A2, FO (missions) | white | the colour table entry the seat's team record in the map names; a player's own lobby colour choice no longer applies in missions | the original applies lobby colours only outside its scripted-mission game type; a mission's team keeps its map record's colour, which the loader's property reads |
| mission seat colour on screen | A2, FO (missions) | the seat's palette entry, or the player's own lobby colour choice | the map record's colour table entry, from the first tick; the lobby choice no longer applies in missions | the same team colour the hulls, marks and minimap take in the original's missions |
| content digest | A2, FO | `teamcolor.odf` not digested | a loaded `teamcolor.odf` is in the content digest, so that content's digest moves (content without the file, Armada I and content built in code keep theirs) | mission seats read their colour from it, so peers must agree on it |
