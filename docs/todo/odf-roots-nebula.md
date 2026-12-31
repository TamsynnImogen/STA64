# Roots keys: nebula lifetime and reach (odf/roots-nebula)

## Follow-ups

- [ ] Armada II family: ground that a nebula blocks for stations stays blocked after the nebula has gone, until a removed station that overlaps it clears it (read from the executable, static). STA64 frees it at once (`production/site.rs`).
- [ ] Effect radius or drawing size: the build footprints (`ui/hud/object_footprints.rs`) show the sim's station-site block, so they follow the nebula's effect radius, as do the route planner's cost and the mission API's nebula radius; the minimap sizes a nebula by its model. Check against the original whether its placement overlay and the mission radius getter use `effectRadius` (the planner does) before changing any of them (review of #2196).
