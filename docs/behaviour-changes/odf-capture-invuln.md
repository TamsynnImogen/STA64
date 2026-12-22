# PR #2505: Capture: FO boarding invulnerability and starbase capture vision

Evidence grade: read from the executable and the Fleet Operations hooks, static (stock Armada II, FO 3.x, FO 4.0 and
Roots; the routines involved are identical in the three engines), checked twice independently. Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| craft (not `is_starbase`) taken by fighting the party of an ordnance's boarding effect (`boardingRate`) | Fo3, FleetOps4, Fo4 | owner and race change only | also invulnerable for 5 s of game time, with the remodulation (`ShieldSpecial2`) bubble; nothing when a remodulation-type invulnerability already runs on it (that one keeps its time) | the hooks' own boarding party starts a timed invulnerability on such a capture |
| starbase (`is_starbase`) taken by fighting boarders, any party kind | Sta2Classic, Fo3, FleetOps4, Fo4 | owner and race change only | the capturing player also sees everything the old owner sees for 5 s, one way only; ends at once when the station changes hands again | the engine gives the capturing team the old owner's view on such a capture |
