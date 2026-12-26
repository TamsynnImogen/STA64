# Searching cannons find hidden craft (combat/hidden-targets)

## Needs your check

- [?] Roots: at the start of a skirmish the resource moons are explored on the map and the minimap for you.

## Follow-ups

- [ ] `[FO3 FO4 Roots]` A mission script that searches or counts craft also finds the hidden craft on the moons, since they are craft in the original's list too (inferred from their class, not measured).
- [ ] `[FO3 FO4 Roots]` A map marker with several classes in an entry: STA64 picks by the marker's number, for the moon as for what stands beside it; the original draws by `randomweight` (read from the hooks, static).
- [ ] `[A2 FO3 FO4 Roots]` Whether a station under construction or an object that is dying still marks the ground under it as explored for a computer player was not read; STA64 marks it.
- [ ] `[Roots]` The one tick at the start of a match in which every computer seat gets its helper craft around the moons takes longer than a tick has on a map with many moons and several computer seats. Profile it, and drop this if there is no simple gain.
- [ ] `[FO3 FO4 Roots]` A moon inside a nebula that does damage loses its hidden craft within the first second, so a search may come too late to reveal it. It follows from the nebula rule read from the executable; not measured in the original.
