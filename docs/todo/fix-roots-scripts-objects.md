# Roots scripts: objects, fields and map

- [?] Bench: does a weapon a script adds with `entity:addWeapon(name)` fire, and does it go with the craft when the engine replaces it? STA64 fires it from the first hardpoint entry and does not carry it over (the second half is inferred).
- [?] `Map:getVisibility(pos, player)`: which cells at the rim of a sight circle count. STA64 takes a cell whose centre is in range; the engine's own fill rule is not read (interim).
- [ ] `GameObjectClass.name = s`: a per-match class override in the simulation (digest, saved, a new edit and a view row), and every place of the client that shows a unit's name reads it.
- [ ] `Map.min = v` and `Map.max = v`: a per-match override of the map's bounds in the simulation (digest, saved). Confinement, the nebula field, sensors, warp-in, wormholes, the computer players' map and the client's camera, fog and minimap are built from the bounds once and must follow.
- [ ] A one-shot timer restarted inside its own hook: the original stops it after the hooks have run, STA64 keeps it running (read from the loader source, static).
- [ ] The Refit look keeps the map's own stars when a script names another starfield ODF (its sky is a placeholder).
- [?] Run the campaign readiness tool over the converted and the Roots missions: a `stub field entity.<name>`, `player.<name>` or `Objectives.<name>` it lists is either a member of the original that STA64 does not bind yet (the stand-in, the script goes on: bind it) or a name the original does not have either (nil, a call of it stops the script as in the original).
