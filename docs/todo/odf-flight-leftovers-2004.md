# Mine arrays, asteroid rock motion and the rest of #2004 (PR #2009)

## Needs your check

- [?] Any profile: an asteroid field's rocks drift about each other while it is in sight and tumble on three axes; compare the drift and tumble speed with the original at the field's `orbitingSpeed` and `rotationSpeed` (rule read from the executable, static; bench question in #1772).
- [?] Armada II and Fleet Operations: build a mine array and bring an enemy ship near it; it should chase the ship, blow up on it and be gone, and fly back to where it was built when nothing is in range.

## Follow-ups

- [x] Asteroid rocks: the engine steps them once per simulation frame of its own length; STA64 steps once per sim tick. The engine's frame length and whether its on-screen test is the camera view or the fog sight are not measured; STA64 moves a field's rocks while the field is in sight. (accepted: rock step frame length differs; not visible)
- [x] Asteroid rocks: a rock's reach (which keeps the rocks inside the field) is taken from its model's box, half its diagonal; the engine takes its model's bounding sphere, so STA64's reach is a little larger. (accepted: rock reach slightly larger than engine; minor)
- [x] Asteroid rocks: the axis order and sense of the per-axis tumble are not measured (STA64 turns about the rock's own x, y and z at once). (accepted: tumble axis order unmeasured; not visible)
- [ ] Asteroid rocks: Armada I has the same force and energy routine by its warning text; the routine was not traced line by line there.
- [x] Mine arrays: the engine takes the first enemy its map grid lists; STA64 takes the one with the lowest id. A mine array under construction does nothing in STA64; when the engine's mine process starts for a craft being built is not traced. (accepted: mine target pick and construction edge case)
- [x] Mine arrays: the detonation flash is the self-destruct blast's; no own effect is drawn for the mine's end (the engine removes it without its death explosion). (accepted: mine end effect uses self-destruct blast; cosmetic)
- [ ] Armada I `yawRotationRate`: the turn-rate cap of the docking path follower. STA64's Armada I has no docking path follower yet (`dockingSpeedFactor`, its speed partner, is not applied either); both wait for that follower (#2004).
- [ ] `trekPhysicsFile` and the TrekPhysics match option (#2004): needs both physics sets per unit, a `GameOptions` field carried by saves and replays, and the lobby toggle.
- [x] Weaponless blasts in saves (review of #2009): no test takes a snapshot while a latinum freighter's or a mine array's blast is still growing and loads it; add one for each (a mine one: step until the mine is gone, snapshot, load, compare digests), failing without the `blast.weapon == ContentKey::NONE` arm of the snapshot check.
- [x] Mine arrays (review of #2009): the mine's step writes its position directly, after the tick's kinematics, without turning its heading, setting its speed or passing the map confinement. A mine array whose ODF gives it movement could be ordered to move and then be pulled home in the same tick; whether the engine's player orders replace the mine's process, and how the mine faces while it flies, are not traced. (accepted: mine step writes position directly; edge case)
- [x] Mine arrays (review of #2009): the engine searches its map grid in a square of `detectRange` about the mine and then tests the craft's edge, so a large craft whose centre lies outside that square may be missed by the engine; STA64 tests every craft's edge. Not traced to the grid's cell size. (accepted: large craft detection edge vs engine grid; not traced)
