# Roots keys: nebula lifetime and reach (odf/roots-nebula)

## Follow-ups

- [ ] Armada II family: ground that a nebula blocks for stations stays blocked after the nebula has gone, until a removed station that overlaps it clears it (read from the executable, static). STA64 frees it at once (`production/site.rs`).
- [ ] Armada II family: a nebula blocks stations in a square that reaches its `effectRadius` to each side of its centre; the wider margin belongs to the route cost only. Nothing is blocked by a class with `canWeBuildInHere` or without `addToPathPlanner` (read from the executable, static). STA64 blocks, and shows, a square two and a half times as wide, so much ground round a nebula cannot be built on. The separate object test (`nebulaType` 6) stays as it is.
