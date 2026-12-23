# Replace weapon results warp in from off the map (PR #2450)

## Needs your check

- [?] #1772 Fleet Operations, Roots: how far a `warpIn` result flies; compare with the original. (The off-map start itself now follows the original's pick.)

## Follow-ups

- [x] `warpIn` (Fo3, FleetOps4, Fo4): the original's off-map pick replaces STA64's interim one. (done in odf-warp-in-pick: one random side, a random whole unit along it, a longer distance beyond west and east than beyond south and north, height zero, facing unturned; read from the executable, static)
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): a computer owner's results fly to its side's current target point in the original; STA64 keeps no such point and sends them to the owner (interim). Not wired in odf-warp-in-pick: the planner (`sta_ai::skirmish`) holds goals and their points, not one current target point per side, and which of them the original's point is was not read.
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): a result that is not a craft (a station class) is built at its destination without a flight; what the original does with one is not read.
- [x] `warpIn` with `replacementFindOpenSpot` (Fo3, FleetOps4, Fo4): the original's open-spot search clamps its point inside the map edge, so it would move an off-map start inside the map; STA64's own ring search does not clamp (#2300). (done in odf-warpin-speed-clamp: the open-spot search clamps by `MAP_EDGE_BUFFER` plus its fixed margin, skips candidates outside the edge buffer and answers the clamped point; read from the executable, static. The ring itself stays STA64's, #2300)
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): a refused result whose warp out ends on the map picks another point, as the original does; if STA64's navigation ever stops one short of the edge it would keep trying. Watch for a refused result that never leaves.
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): "takes no ordnance hits" covers every hit STA64 resolves through its damage step, area blasts included; whether the original's flag also stops blast damage is not read.
- [x] `warpIn` (Fo3, FleetOps4, Fo4): the hooks fly a result to the target object only when it is an enemy of the source (read from the hooks, static). Done in #2450: a target object that is no enemy sends the results to the owner.
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): what point the hooks fly to under a target object that is no enemy (the stored target point) is not read; STA64 takes the owner (interim).
- [x] `warpIn` (Fo3, FleetOps4, Fo4): the hooks override the craft's top speed with `warpInSpeed` for the flight; STA64 sets its warp speed, so a `warpInSpeed` below the craft's own top speed, or a match or mission with warp off, flies it at its own speed instead. (checked in odf-warpin-speed-clamp: claim did not hold. The hooks write the craft control's warp speed and its wish-to-warp flag, not the impulse speed (read from the hooks and the executable, static); the engine enters warp only while the warp speed is above the impulse speed, so a lower value flies at impulse, as STA64 does. No change)
- [ ] `warpIn` (Fo3, FleetOps4, Fo4): a refused result is removed in the hooks once its warp out has ended off the map; STA64 removes it as soon as it crosses the map edge (`warp_in::step_warp_ins`, `Phase::Leaving`). Not visible (nothing off the map is drawn); align if it ever matters.
- [x] `warpIn` (Fo3, FleetOps4, Fo4): whether a seat whose only remaining craft are results in flight stays in the match. Done in #2554: the last-seat test counts a craft for the side it has at that moment, and a result in flight has none, so the seat is left out until one arrives and loses if the others are all allied by then; STA64 no longer eliminates it while others still fight (read from the executable and the hooks, static).
