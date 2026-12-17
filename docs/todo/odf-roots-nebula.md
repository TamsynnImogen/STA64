# Roots keys: nebula lifetime and reach (odf/roots-nebula)

## Needs your check

- [?] Bench (#1772): a nebula whose `lifeTimer` runs out: the drawing and the effect go together on the update after the timer drops below zero, and a craft inside loses the nebula's effects on the next update (lingering only for the short system off-timers). Static rule; whether the original removes it cleanly is the bench item of `odf-roots-lifetime-loss.md`.

## Follow-ups

- [ ] Nebula removal and the planners (every game; dormant for expiry in shipped data): the original never takes a removed or expired nebula out of its path-planner and warp-inhibition rectangles, so the computer still pays the nebula's path cost and is still kept from warping there. STA64's route planner keeps it as well, but its station-site test lets a station be built where a removed nebula stood (STA64's choice); measure whether the original's site grid also keeps the block, then follow it (read from the executable, static; site grid not traced).
- [ ] A mission's `RemoveObject` on a nebula also runs the engine's general object clean-up before the deletion; an expiry runs only the deletion. Whether the clean-up changes anything a player sees for a nebula is not traced (bench, #1772).
- [ ] Effect radius or drawing size: the build footprints (`ui/hud/object_footprints.rs`) show the sim's station-site block, so they follow the nebula's effect radius, as do the route planner's cost and the mission API's nebula radius; the minimap sizes a nebula by its model. Check against the original whether its placement overlay and the mission radius getter use `effectRadius` (the planner does) before changing any of them (review of #2196).
