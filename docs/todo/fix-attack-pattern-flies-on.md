# Ships keep flying their attack pattern (fix/attack-pattern-flies-on)

## Needs your check

- [?] Roots mods and stock Armada II: a ship with circle, cloverleaf or fly-by ordered keeps moving round its target, after an attack order and after Search and Destroy (#2873).

## Follow-ups

- [ ] Open point for docs/DIFFERENCES.md, needs an acceptance: with the next point of a circle or cloverleaf off the map or inside a solid, STA64 flies the free part of the circle to and fro and takes the next free point of the cloverleaf (along the station's edge when no point is free), and a fly-by run also ends where the ship came to a stand; the engines pull the point back to the map's edge and let ships slide over stations (read from the executables, static).
- [ ] A ship can still be wedged between a large target and a station close beside it, on a fly-by or a cloverleaf: the way to the next point is blocked on both sides.
