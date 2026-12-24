# Pitch and roll attitude per game (PR #2256)

## Needs your check

- [?] Armada II family: order a ship to a point far above or below it across a warp-length distance; it now climbs or dives along its nose during the warp instead of on a straight line, and its nose stays pitched at warp. Bench question in #1772.
- [?] Armada II family: order a ship to a point a little above it, close by; it stops within `tooCloseToTurn` of the point and stays at the height it had, its nose returning to its resting pitch (or holding it). Bench question in #1772.

## Follow-ups

- [ ] Directly above or below its point (no horizontal distance left) a pitched craft halts and climbs straight at cruise speed (STA64 interim); the original pitches its nose up to vertical and flies along it.
- [ ] The yaw cone test (45 degrees, full speed outside it) still uses the level heading for a pitched craft; the original compares the pitched nose with the three-dimensional chase direction (read from the executable, static).
- [ ] After arriving, the original's stop holds the point where the craft stopped and brakes back to it along the nose; STA64's halt brakes to rest from where the arrival fired, so it ends a braking distance further along the nose (read from the executable, static).
- [ ] The close band's height test compares the aim's height with the craft's; the original compares the chase point's (they differ on a leg with more legs behind it). Predates #2256.
- [ ] Known deviation, not yet copied (stock Armada II only): when the speed a craft asks for is negative (a chase velocity against its nose, in the close band or within the far servo's 45-degree cone), stock keeps accelerating it forward at its forward acceleration with no impulse cap; STA64 floors the asked speed at zero. The Fleet Operations profiles never ask a negative speed (read from the executable and hooks, static). Related engine constants: #2274.
