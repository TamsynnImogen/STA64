# Pathfinding: the map is surveyed once for all body sizes

## Follow-ups

- [ ] A solid that drifts through the planner's cells makes it build the grid of every body size again each time a cell changes (about 700 grids in two minutes for nine ships of mixed sizes), and drops their search fields. Each build is cheap now, but only the cells round the solid's old and new place need another look: take the last grid of that size, set those cells from the open costs and the solids there, and keep its fields when nothing on them changed.
- [ ] The tick in which 200 ships are ordered at once on a large map still takes about 120 ms of computing time. What is left is mostly the path grids, which the first tick builds from nothing for every body size; the searches are now the smaller part (#2669).
