# Flight and mine keys from sweep slice M2 (PR #2005)

## Needs your check

- [?] Stock Armada II, Fleet Operations: order a ship to a point well above or below it and watch the climb: STA64 now flies it level for one tick, then pitches the nose toward the point at the `pitchOmega` / `pitchAlpha` limits and climbs along the nose (read from the executable, static; bench question in #1772).
- [?] Stock Armada II, Fleet Operations: a ship banks into its turns by `rollCoupling` (read from the executable, static; how far it banks on screen is not measured).
- [?] Inside the too-close-to-turn band the yaw stops; STA64 keeps the pitch servo aiming at the point there so the craft still reaches the point's height. Whether the original keeps it on is not traced (bench question in #1772).

## Follow-ups

- [ ] Warp legs: a smooth craft at warp, entering it or leaving it still moves its height on STA64's straight line to the goal, not along its pitched nose.
- [ ] Hardpoints in the simulation: shot origins and arc tests are placed with the heading only; the original's transform tilts them with pitch and bank (the renderer already draws shot origins with both).
- [ ] A physics file without `pitchOmega`: STA64 gives the craft no pitch servo (straight-line heights); the original leaves the servo's values undefined. Absent `pitchAlpha` is taken as 1, the at-rest fractions as 1.
- [ ] Hover control: an Armada II hover craft flies smooth in STA64 (interim) and so pitches by the smooth keys if its file sets them; the original's hover control has its own pitch keys.
- [ ] Steep approaches: arrival is decided on the horizontal distance alone, and a pitched craft keeps the line of sight to its point, so a point high above or below a short horizontal approach (an elevated berth, a target at another height) can leave the craft halted off the point's height, where `climb_line` used to land it on the height. Add a test with a steep goal and decide whether the arrival waits for the height (review of #2005).
- [ ] Renderer at a vertical pitch: `flight_rotation` builds the model rotation with `looking_to(nose, Y)`, which loses the heading at a pitch of 90 degrees (the yaw then follows the sign of a rounding remainder), and `pitchDefault` can ask an idle craft for exactly that. Compose heading, pitch and bank as separate rotations instead (review of #2005).
- [ ] Facing a target in range (`smooth::face`) runs the idle pitch rule; whether the original's facing servo also pitches toward the target is not traced (review of #2005).
- [ ] Deferred from this slice (tracked in #2004): the `trekPhysicsFile` match option, the mine array keys (`acceleration`, `drag`, `returnSpeed`, `slowDownDist`, `accelCont`), the asteroid force model (`orbitingSpeed`) and Armada I's docking turn cap (`yawRotationRate`).
