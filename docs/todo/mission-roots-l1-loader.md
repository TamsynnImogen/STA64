# Roots mission API batch L1 and the v1 shot-handle rule (#2126)

## Follow-ups

- [ ] A handle from `Entity.add` (a spawn request) does not follow its unit's successor when the engine later replaces that unit on the Fleet Operations hook profiles; handles found by `EntityFinder` or handed to hooks do. Give resolved spawn handles the unit's shared reference. (#2028)
- [x] Condition monitor hooks: on Roots a poll and `stop()` run the hooks in the order of the loader's hash map, the original's bucket rule (grouping by bucket, growth and the copy the loader walks), instead of insertion order. Read from the executable, static. Tests in `hook_buckets.rs` and `condition_monitors.rs`. (#2028)
- [?] Bench check of the hook order with hook ids that share a bucket in the loader's map, before and after the map grows: do they run in the order `hook_buckets.rs` emulates? (#2028)
- [ ] `Camera.target` reads the last Vector a script centred on; centring on an entity or a path point leaves it as it was. Decide whether those centres should read back too (still deterministic: the scripted place, not the live camera). (#2028)
- [ ] `Entity.Type.BackgroundPlanet` and `Entity.Type.ConstructionObject` match no class label yet; the trading station, repair ship and mine array follow the loader's class tree because their engine constructors were not traced. Read the labels from the executable. (#2028)
- [ ] Read-only shot handles after alpha (#2124): `EntityFinder`, the entity hooks and `isType` over the shots, and the shot members as reads. Until then the shot classes read nil and are counted. (#2124)
- [ ] `Debug.commandLine` answers `mods/` without the folder, as the folder name is local. If the host's pack list ever reaches the mission in the session setup (and the replay), answer `mods/<folder>/` from it. (#2028)
- [ ] `entity.name` of a wormhole answers a script-written name (saved, #2125) or ""; the loader answers the gate's display name when no script named it. Trace where the engine takes it from, then answer it from content or sim state, deterministically. (#2028)
