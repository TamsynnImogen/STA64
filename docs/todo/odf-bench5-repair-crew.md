# Bench batch 5: Armada I repair, crew, recrew and regular weapon delay (#1772, #1775, #1765, #1785, #2022)

## Follow-ups

- [ ] Armada I passive repair: measure the pace of a damaged but not destroyed system, whether a script-switched-off system comes back on, and whether yard or repair-ship service adds to it.
- [ ] Armada I planet crew bonus (#1785): whether a base keeps the bonus when its planet leaves the world, and which planet a captured base uses (STA64: the planets that entered the world before the base's current id); bases and planets placed by the map file, which STA64 orders by load order (not benched); the absent `planetCrewAccumulationModifier` default (STA64: 1; the static read (#2118) finds a non-neutral built-in value). The static read also links a base only to a planet within a fixed engine distance (none seen on the bench at the distances it tried; STA64 has no limit), by surface distance in the horizontal plane with the first planet in list order winning a tie (STA64: centre distance, lowest id), and relinks after a load from current positions (STA64 keeps no link; it recomputes from entity order).
- [ ] Armada I recrew limit (#1765): the bench base refilled from the team only up to its `crewCost`, not its maximum crew; STA64 recrews to the maximum.
- [ ] Armada I restricted fire arc (#1772): the bench matched STA64's wedge but did not separate where it is measured from; STA64 tests it from the unit's centre, the original from each hardpoint (read from the executable, static). Test from the hardpoint, or bench a weapon far off the centre.
