# Pitch and roll attitude per game (PR #2256)

## Needs your check

- [?] Armada II family: order a ship to a point far above or below it across a warp-length distance; it now climbs or dives along its nose during the warp instead of on a straight line, and its nose stays pitched at warp. Bench question in #1772.
- [?] Armada II family: order a ship to a point a little above it, close by; it stops within `tooCloseToTurn` of the point and stays at the height it had, its nose returning to its resting pitch (or holding it). Bench question in #1772.

## Follow-ups

- [ ] Combat height bounds on the aim (Armada II family): the original levels the pitch aim of a craft above `SHIP_COMBAT_CEILING` that aims up, or below `SHIP_COMBAT_FLOOR` that aims down. STA64 reads the two keys for the order point only (client side), so the sim does not apply the bound. Needs the keys in the sim's rules (digested). (read from the executable, static; #2258; `pitchOmega` and `pitchAlpha` stay `partial` until then)
- [ ] Directly above or below its point (no horizontal distance left) a pitched craft halts and climbs straight at cruise speed (STA64 interim); the original pitches its nose up to vertical and flies along it.
- [ ] The yaw cone test (45 degrees, full speed outside it) still uses the level heading for a pitched craft; the original compares the pitched nose with the three-dimensional chase direction (read from the executable, static).
