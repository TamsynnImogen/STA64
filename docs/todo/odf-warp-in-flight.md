# Replace weapon results warp in from off the map (PR #2450)

## Needs your check

- [?] #1772 Fleet Operations, Roots: where a `warpIn` result starts off the map (the original's off-map pick is not read; STA64 takes a random map edge, a random place along it and a fixed distance beyond it, facing the map) and how far it flies; compare with the original.

## Follow-ups

- [ ] `warpIn` (Fo3, FleetOps4, Fo4): read the original's off-map pick and replace STA64's interim one (`warp_in::OFF_MAP_DISTANCE`, random edge).
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): a computer owner's results fly to its side's current target point in the original; STA64 keeps no such point and sends them to the owner (interim).
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): a result that is not a craft (a station class) is built at its destination without a flight; what the original does with one is not read.
- [ ] `warpIn` with `replacementFindOpenSpot` (Fo3, FleetOps4, Fo4): the original's open-spot search clamps its point inside the map edge, so it would move an off-map start inside the map; STA64's own ring search does not clamp (#2300).
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): a refused result whose warp out ends on the map picks another point, as the original does; if STA64's navigation ever stops one short of the edge it would keep trying. Watch for a refused result that never leaves.
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): "takes no ordnance hits" covers every hit STA64 resolves through its damage step, area blasts included; whether the original's flag also stops blast damage is not read.
- [x] `warpIn` (Fo3, FleetOps4, Fo4): the hooks fly a result to the target object only when it is an enemy of the source (read from the hooks, static). Done in #2450: a target object that is no enemy sends the results to the owner.
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): what point the hooks fly to under a target object that is no enemy (the stored target point) is not read; STA64 takes the owner (interim).
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): the hooks override the craft's top speed with `warpInSpeed` for the flight; STA64 sets its warp speed, so a `warpInSpeed` below the craft's own top speed, or a match or mission with warp off, flies it at its own speed instead.
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): a refused result is removed in the hooks once its warp out has ended off the map; STA64 removes it as soon as it crosses the map edge (`warp_in::step_warp_ins`, `Phase::Leaving`). Not visible (nothing off the map is drawn); align if it ever matters.
- [?] `warpIn` (Fo3, FleetOps4, Fo4): a seat whose only remaining craft are results in flight (neutral) is eliminated in STA64 when it loses a unit to damage, and its results then leave on arrival; whether the original's elimination counts them is not read.
