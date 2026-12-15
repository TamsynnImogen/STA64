# Roots loader extras, part 2: AI control, acceleration, replacement hook and class objects (#2028 R1b)

## Follow-ups

- [x] `entity.accel` and `alpha` of a hover craft read what a script wrote; the original reports the movement controller's last computed value, which STA64 does not expose (#2028). (accepted: Entity accel and alpha controller values not exposed; rare)
- [ ] `GameObjectClass.name =` and `Map.min/max =` are counted with no effect until the rulings on class data and map bounds at run time (#2028).
- [ ] `Race.number` (bench): on Roots, put an unreadable race ODF in the middle of the race list and read the following race's number; if it does not shift, number races by their list slot instead of their place among the races STA64 could read. (settled: The engine numbers races by a counter in the race constructor and builds a race for every entry within the count, an unreadable one included (stock reading; the Roots hook replaces race construction); read from the executable, static)
- [ ] `Map.min`/`max`: answer `y` with the match's combat floor and ceiling. (fix: `Map.min`/`max` return the engine's terrain bounds; their `y` is the combat floor and ceiling in force for the match (set at map load from the header by game type and map-depth option, see the order-point notes), not a separate map bound; read from the executable, static)
- [ ] `GetReplacementChild` reads the replacement links from STA64's replacement events (any replacement, not only the hook's `ReplaceObject`) and orders candidates by entity id; the links are not in saves yet (mission state is not saved) (#2028).
- [x] `Path:remove(i)` keeps the loader's byte-count bug. A mod-facing opt-in for a correct removal is not added yet (#2028). (accepted: Bug-compatible Path remove kept; opt-in later)
