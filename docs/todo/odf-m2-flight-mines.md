# Flight and mine keys from sweep slice M2 (PR #2005)

## Needs your check

- [?] Stock Armada II, Fleet Operations: order a ship to a point well above or below it and watch the climb: STA64 now flies it level for one tick, then pitches the nose toward the point at the `pitchOmega` / `pitchAlpha` limits and climbs along the nose (read from the executable, static; bench question in #1772).
- [?] Stock Armada II, Fleet Operations: a ship banks into its turns by `rollCoupling` (read from the executable, static; how far it banks on screen is not measured).
- [?] Inside the too-close-to-turn band the yaw stops; STA64 keeps the pitch servo aiming at the point there so the craft still reaches the point's height. Whether the original keeps it on is not traced (bench question in #1772).

## Follow-ups

- [ ] Warp legs: a smooth craft at warp, entering it or leaving it still moves its height on STA64's straight line to the goal, not along its pitched nose.
- [ ] Hardpoints in the simulation: place shot origins and arc tests with the unit's full orientation (heading, pitch and bank), as the original's transform does and as the renderer already draws them. (build-ready: Every profile: node positions through the full object transform (executable, static))
- [x] A physics file without `pitchOmega`: STA64 gives the craft no pitch servo (straight-line heights); the original leaves the servo's values undefined. Absent `pitchAlpha` is taken as 1, the at-rest fractions as 1. (accepted: Original leaves servo values undefined without pitchOmega)
- [ ] Hover control: an Armada II hover craft flies smooth in STA64 (interim) and so pitches by the smooth keys if its file sets them; the original's hover control has its own pitch keys.
- [x] Steep approaches: arrival is decided on the horizontal distance alone, so a point high above or below a short horizontal approach could leave a pitched craft halted off the point's height. Interim (STA64): such a craft brakes where it is and settles straight onto the height at up to its cruise speed before it counts as arrived; test `a_steep_goal_settles_on_its_height_before_arriving` (review of #2005).
- [ ] Steep approaches in the original: how the engine handles a height left over at arrival is not traced; replace the interim settle when it is.
- [x] Renderer at a vertical pitch: `flight_rotation` now composes the heading's yaw, the pitch and the bank as separate rotations, so the heading survives a pitch of 90 degrees; test `the_flight_rotation_keeps_the_heading_at_a_vertical_pitch` (review of #2005).
- [ ] When a pitched craft faces a target in range, pass the target's elevation (the angle from the horizontal distance and height difference) to the pitch servo as its goal instead of running the idle pitch rule. (fix: Settled: a smooth craft standing still and shooting steers its direction toward the target, which sets both the pitch goal (the target's elevation angle) and the yaw goal; so a craft facing a target in range pitches toward it. STA64's facing step runs the idle pitch rule instead; read from the executable, static)
- [ ] Deferred from this slice (tracked in #2004): the `trekPhysicsFile` match option, the mine array keys (`acceleration`, `drag`, `returnSpeed`, `slowDownDist`, `accelCont`), the asteroid force model (`orbitingSpeed`) and Armada I's docking turn cap (`yawRotationRate`).
