# PR #2143: Roots player colour reads the seat's colour before a script sets it

Evidence grade: read from the executable, static (the engine and the Roots mission loader), the map record's position checked read from data.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `player.color` before a script write | A2, FO, Native (missions) | white | the colour table entry the seat's team record in the map names | the original applies lobby colours only outside its scripted-mission game type; a mission's team keeps its map record's colour, which the loader's property reads |
| mission seat colour on screen | A2, FO, Native (missions) | the seat's palette entry | the map record's colour table entry, from the first tick | the same team colour the hulls, marks and minimap take in the original's missions |
