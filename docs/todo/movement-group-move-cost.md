# Pathfinding: a large group move does not rebuild every search field each tick (#2669)

## Follow-ups

- [x] The tick in which a very large group move is ordered is still long: every follower's goal is searched for the first time at once (#2669). (done without spreading it over ticks: each search heads for the ship that asks, so it looks at few cells; what is left of that tick is the first building of the path grids, `movement-shared-map-survey.md`)
- [x] Look up a craft's active group without searching the other groups' member lists. The derived index is rebuilt when a snapshot is loaded.
