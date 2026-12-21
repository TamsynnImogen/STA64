# ODF: guard orders keep station as in the original (PR #NNNN)

## Follow-ups

- [ ] Guard order, speed: the original scales a guard keeping station from its ward's speed, as it does for formation followers; STA64's guard flies at its own speed toward the station (interim). Tracked: #2233.
- [ ] Guard order, the ward's attacker: the original remembers who hit the ward last; STA64 keeps no such record and takes the nearest enemy whose order or guard fire targets the ward (interim). Tracked: #2233.
- [ ] Guard order, turning toward an enemy: the guard turns at its own turn rate while it holds near its far point; how the original's servo call treats speed there is not read (interim). Tracked: #2233.
- [ ] Guard order, not modelled: an AI fleet's guard flying its formation slot, following the ward through a wormhole (Armada II family), the guard's own fleet orientation, special weapons. Tracked: #2233.
- [ ] Guard order, Fleet Operations hooks: the hooks look a ward that is no live craft up again in the engine's list of every craft, matching a field of their own; no writer of that field was found (read from the executable, static), so STA64 has no fallback. Confirm on the bench that a guard of a destroyed or replaced ward stops. Tracked: #2233.
