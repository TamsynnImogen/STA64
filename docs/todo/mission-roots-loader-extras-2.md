# Roots loader extras, part 2: AI control, acceleration, replacement hook and class objects (#2028 R1b)

## Follow-ups

- [x] `entity.accel` and `alpha` of a hover craft read what a script wrote; the original reports the movement controller's last computed value, which STA64 does not expose (#2028). (accepted: Entity accel and alpha controller values not exposed; rare)
- [ ] `GameObjectClass.name =` and `Map.min/max =` are counted with no effect until the rulings on class data and map bounds at run time (#2028).
- [ ] `Race.number` is the race's place in STA64's race list; a race ODF the engine would fail to read may shift the original's numbering (not measured) (#2028).
- [ ] `Map.min`/`max` without map bounds from the host answer the zero vector (counted); `y` is STA64's map bound, not measured against the original's terrain bounds (#2028).
- [ ] `GetReplacementChild` reads the replacement links from STA64's replacement events (any replacement, not only the hook's `ReplaceObject`) and orders candidates by entity id; the links are not in saves yet (mission state is not saved) (#2028).
- [x] `Path:remove(i)` keeps the loader's byte-count bug. A mod-facing opt-in for a correct removal is not added yet (#2028). (accepted: Bug-compatible Path remove kept; opt-in later)
