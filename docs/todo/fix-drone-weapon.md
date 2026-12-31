# The drones weapon is drawn and does the original's damage (PR #0002)

## Needs your check

- [?] Fire a drones weapon at a ship in an Armada II profile: a swarm leaves the firing ship, works round the target with short beams, and flies home when the time is up. Look at the size of the models, the way they face and the beams. (read from the executable, static; not seen beside the original)

## Follow-ups

- [ ] More than 255 drones: `numDrones` is cut off there, as STA64 counts them in a byte; the original has no limit of its own (read from the executable, static). Nothing known uses so many.
- [ ] Drones, the last tenth of a second: the original counts its time down in single precision, and for some `duration` values the rounding gives one more update of damage (a tenth of a second) than the time has. STA64 hurts for exactly the time. Needs the original's time step confirmed before it is copied.
- [ ] Two flights of drones from the same ship that land on one target in the same tick are equal effects, and `effects.retain(|e| *e != effect)` in `specials/a2/step.rs` removes equal effects together. Today a flight is only removed that way when its weapon has no drone data, which holds for both, so nothing is lost; remove one effect by its place in the list so that this stays true when a flight can end early on its own.
