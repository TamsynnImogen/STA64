# PR #2848: A ship pressed against a station turns away from it

Evidence grade: STA64's own steering; not measured in the originals, whose ships slide over stations (read from the executable, static).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a ship that a station stops on its heading, with its way round leading to a point nearer than its `tooCloseToTurn` | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | at more than arrival speed it kept that point, did not turn toward it, and pressed against the station on the same heading until its order ended | it steers for a point far enough away to turn to, as a slow ship already did, and between two stations takes first the way round its bow points to more; where every way round is stopped by a station it touches, it tries the way straight on | a ship that is held in place flies nowhere, whatever speed it counts as having; error in STA64's own steering |
