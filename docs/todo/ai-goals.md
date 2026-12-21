# Computer player goals and ship pairing, Armada II family (PR #NNNN)

## Follow-ups

- [ ] The goals pair ships and carry goals out, but no order follows yet: the fleets part (#2050, strategic planner part 4) turns each carried-out goal into a new fleet sent to the goal's cell at a random height (escort ships follow their craft), tags the ships with the goal's kind for distress answers, and retires the waves and home defence.
- [ ] The engines run an extra map and planning pass for a team when one of its stations calls for help; STA64 has no skirmish distress call yet (planner part 5), so the pass is not forced.
- [?] In the engines the station counts, the resources and the cells to explore next are one copy each team's map pass rewrites. A team's matching steps fall after other teams' map passes, so with several computer teams the "done" test of an attack-base, defend, explore or resource goal during matching can read another team's map. STA64 reads the seat's own map (each controller is separate); sharing one copy between seats' controllers would be needed for bug-compatibility.
- [?] How the engines settle a lost ship's commitment before the next release, and whether dropping a pairing releases its ships, were not read. STA64 releases the ship in both cases (interim; a ship is never held by a goal nobody walks).
- [?] The engines round the running priority to single precision after each term; STA64 sums the terms in fixed point. Orders can differ only where priorities exceed single precision's whole-number range or ties hinge on a rounded fraction (interim).
- [ ] A goal grid from a small `goal_map_resolution` holds five goals per cell for each computer seat, all written into saves; a tighter cell limit (see the strategic map's follow-up) would bound it.
