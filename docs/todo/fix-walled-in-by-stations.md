# fix/walled-in-by-stations

- [ ] A ship outside a closed ring of stations stays outside; in the originals it slides over the stations like one inside. Decide whether STA64 follows: players may use rings of stations as walls.
- [?] Bench, stock Armada II: a ship ordered out of a closed ring of stations climbs over them (read from the executable, static; not measured).
- [ ] Known limit: a ship also flies over stations when the only way on the ground is one the narrow-way search does not find, such as a long curve between stations with hardly more room than the ship needs. A finer search would send it round.
- [ ] A ship flying over stations that also has to round a planet or a nebula: a planner aim above a station is pushed to the station's edge (`steer_around`, `bars_goals_of`), and the leg can end there for that tick. Ask that only of real goals.
- [ ] Known limit, as before the change: on a map large enough for the planner's coarser cells, a very small ship wedged between stations can stand on a cell that counts as free although it cannot reach the cell's middle. It then is not taken for walled in and keeps hanging (`Grid::open_entry`).
