# Mine arrays, asteroid rock motion and the rest of #2004 (PR #NNNN)

## Needs your check

- [?] Any profile: an asteroid field's rocks drift about each other while it is in sight and tumble on three axes; compare the drift and tumble speed with the original at the field's `orbitingSpeed` and `rotationSpeed` (rule read from the executable, static; bench question in #1772).
- [?] Armada II and Fleet Operations: build a mine array and bring an enemy ship near it; it should chase the ship, blow up on it and be gone, and fly back to where it was built when nothing is in range.

## Follow-ups

- [ ] Asteroid rocks: the engine steps them once per simulation frame of its own length; STA64 steps once per sim tick. The engine's frame length and whether its on-screen test is the camera view or the fog sight are not measured; STA64 moves a field's rocks while the field is in sight.
- [ ] Asteroid rocks: a rock's reach (which keeps the rocks inside the field) is taken from its model's box, half its diagonal; the engine takes its model's bounding sphere, so STA64's reach is a little larger.
- [ ] Asteroid rocks: the axis order and sense of the per-axis tumble are not measured (STA64 turns about the rock's own x, y and z at once).
- [ ] Asteroid rocks: Armada I has the same force and energy routine by its warning text; the routine was not traced line by line there.
- [ ] Mine arrays: the engine takes the first enemy its map grid lists; STA64 takes the one with the lowest id. A mine array under construction does nothing in STA64; when the engine's mine process starts for a craft being built is not traced.
- [ ] Mine arrays: the detonation flash is the self-destruct blast's; no own effect is drawn for the mine's end (the engine removes it without its death explosion).
- [ ] Armada I `yawRotationRate`: the turn-rate cap of the docking path follower. STA64's Armada I has no docking path follower yet (`dockingSpeedFactor`, its speed partner, is not applied either); both wait for that follower (#2004).
- [ ] `trekPhysicsFile` and the TrekPhysics match option (#2004): needs both physics sets per unit, a `GameOptions` field carried by saves and replays, and the lobby toggle.
