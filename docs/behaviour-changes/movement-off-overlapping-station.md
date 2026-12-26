# PR #2867: A ship pressed against overlapping stations moves off them

Evidence grade: STA64's own steering; not measured in the originals, whose ships slide over stations (read from the executable, static).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a ship that touches a station while both ways round the station on its leg, and the leg itself, are stopped | Sta2Classic, Fo3, FleetOps4, Fo4 | it kept flying one of the stopped ways and stood there, often until its order ended | it first moves straight off the station it goes round, then flies on | two stations can overlap, and the ways round one then press the ship into the other; error in STA64's own steering |
