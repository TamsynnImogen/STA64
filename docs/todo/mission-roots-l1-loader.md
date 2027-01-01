# Roots mission API batch L1 and the v1 shot-handle rule (#2126)

## Follow-ups

- [x] A handle from `Entity.add` (a spawn request) does not follow its unit's successor when the engine later replaces that unit on the Fleet Operations hook profiles; handles found by `EntityFinder` or handed to hooks do. Give resolved spawn handles the unit's shared reference. (done: resolved spawn handles share the unit's reference)
- [x] Condition monitor hooks: on Roots a poll and `stop()` run the hooks in the order of the loader's hash map, the original's bucket rule (grouping by bucket, growth and the copy the loader walks), instead of insertion order. Read from the executable, static. Tests in `hook_buckets.rs` and `condition_monitors.rs`. (#2028)
- [?] Bench check of the hook order with hook ids that share a bucket in the loader's map, before and after the map grows: do they run in the order `hook_buckets.rs` emulates?
- [x] `Camera.target` answers the one place the camera was last centred on, whether by a point, an entity or a path point (read from the loader, static). STA64 remembers it only for a point: remember the scripted place in all three cases. (done: every form of the call is remembered)
- [x] `Entity.Type.BackgroundPlanet` is the class label `planet_obj` and `Entity.Type.ConstructionObject` the label `constPlaceholder` (read from the executable, static); both match nothing in STA64 yet. The trading station, repair ship and mine array stand in the class tree as STA64 has them. (done: both types match their class labels)
- [ ] `Debug.commandLine` answers `mods/` without the folder, as the folder name is local. If the host's pack list ever reaches the mission in the session setup (and the replay), answer `mods/<folder>/` from it.
- [x] `entity.name` of a wormhole answers a script-written name, else the name its map file gives it, else "" (`Sim::name_map_wormholes`, `roots_world::gate_name`; test `world_names::a_map_wormhole_answers_the_name_its_map_gives_it`). (#2028)
