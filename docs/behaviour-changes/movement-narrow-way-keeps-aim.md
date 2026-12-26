# PR #2860: A ship in a tight gap between stations flies on instead of turning back and forth

Evidence grade: STA64's own steering; not measured in the originals, whose ships slide over stations (read from the executable, static).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a ship on a planned way, with a station on the leg to its next point | Native, Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | it took the first of the two ways round that keeps the full distance from every station, even one that leads back from the point; in a tight gap it turned back, found the way on clear a little farther out, and so to and fro until its order ended | outside the gap itself, the way round that leads on comes first, and one that leads back is taken only when nothing else is left (in Native and Sta1Classic no scene was found where this changes whether a ship arrives) | the planner led it there because it fits; error in STA64's own steering |
