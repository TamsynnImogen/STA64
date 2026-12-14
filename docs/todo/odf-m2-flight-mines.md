# Flight and mine keys from sweep slice M2 (PR #NNNN)

## Needs your check

- [?] Stock Armada II, Fleet Operations: order a ship to a point well above or below it and watch the climb: STA64 now flies it level for one tick, then pitches the nose toward the point at the `pitchOmega` / `pitchAlpha` limits and climbs along the nose (read from the executable, static; bench question in #1772).
- [?] Stock Armada II, Fleet Operations: a ship banks into its turns by `rollCoupling` (read from the executable, static; how far it banks on screen is not measured).
- [?] Inside the too-close-to-turn band the yaw stops; STA64 keeps the pitch servo aiming at the point there so the craft still reaches the point's height. Whether the original keeps it on is not traced (bench question in #1772).

## Follow-ups

- [ ] Warp legs: a smooth craft at warp, entering it or leaving it still moves its height on STA64's straight line to the goal, not along its pitched nose.
- [ ] Hardpoints in the simulation: shot origins and arc tests are placed with the heading only; the original's transform tilts them with pitch and bank (the renderer already draws shot origins with both).
- [ ] A physics file without `pitchOmega`: STA64 gives the craft no pitch servo (straight-line heights); the original leaves the servo's values undefined. Absent `pitchAlpha` is taken as 1, the at-rest fractions as 1.
- [ ] Hover control: an Armada II hover craft flies smooth in STA64 (interim) and so pitches by the smooth keys if its file sets them; the original's hover control has its own pitch keys.
- [ ] Deferred from this slice (tracked in #2004): the `trekPhysicsFile` match option, the mine array keys (`acceleration`, `drag`, `returnSpeed`, `slowDownDist`, `accelCont`), the asteroid force model (`orbitingSpeed`) and Armada I's docking turn cap (`yawRotationRate`).
