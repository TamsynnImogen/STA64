# The drones weapon is drawn and does the original's damage (PR #0002)

## Needs your check

- [?] Fire a drones weapon at a ship in an Armada II profile: a swarm leaves the firing ship, works round the target with short beams, and flies home when the time is up. Look at the size of the models, the way they face and the beams. (read from the executable, static; not seen beside the original)

## Follow-ups

- [ ] More than 255 drones: `numDrones` is cut off there, as STA64 counts them in a byte; the original has no limit of its own (read from the executable, static). Nothing known uses so many.
- [ ] Drones, the last tenth of a second: the original counts its time down in single precision, and for some `duration` values the rounding gives one more update of damage (a tenth of a second) than the time has. STA64 hurts for exactly the time. Needs the original's time step confirmed before it is copied.
