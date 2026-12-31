# Ships with a short `pathLeadDistance` turn and fly at their speed

## Follow-ups

- [ ] The point a craft steers at moves in steps in the Armada II family: it stays where it is until the craft is nearer than the lead distance, then jumps ahead along the path by a fixed step, ten units in the stock engine and Fleet Operations and eighty in Roots (read from the executables, static). STA64 keeps it at exactly the lead distance. It concerns how every ship rounds its corners, so it needs its own before and after counts.
