# Roots loader extras, part 2: AI control, acceleration, replacement hook and class objects (#2028 R1b)

## Follow-ups

- [x] `entity.accel` and `alpha` of a hover craft read what a script wrote; the original reports the movement controller's last computed value, which STA64 does not expose (#2028). (accepted: Entity accel and alpha controller values not exposed; rare)
- [ ] `GameObjectClass.name =` and `Map.min/max =` are counted with no effect until the rulings on class data and map bounds at run time.
- [ ] `Map.min/max.y` assumes normal map depth; use the match's map-depth option.
- [ ] `GetReplacementChild` reads the replacement links from STA64's replacement events (any replacement, not only the hook's `ReplaceObject`) and orders candidates by entity id; the links are not in saves yet (mission state is not saved).
- [x] `Path:remove(i)` keeps the loader's byte-count bug. A mod-facing opt-in for a correct removal is not added yet (#2028). (accepted: Bug-compatible Path remove kept; opt-in later)
