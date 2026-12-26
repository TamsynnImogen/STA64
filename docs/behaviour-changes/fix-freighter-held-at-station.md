# PR #2837: A ship no longer stays pressed against a station with a free way beside it

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Way round a station the ship touches, where the station's collision outline is longer than wide | Sta2Classic, Fo3, FleetOps4, Fo4 | A detour that grazes the station counted as free. The station stopped the ship on it, and the free way round the other side was never tried: the ship stood there at full speed until its order ended | The detour counts as blocked, the ship takes the other way | Error in STA64's own steering |
| Ship in a hole between stations that it fits into, the ways out narrower than the ship | all | Tried to leave through a way too narrow for it, for ever | Flies out over the stations, like a ship that stations shut in otherwise | Not getting stuck comes first; the original's ships slide over stations (read from the executable, static) |
