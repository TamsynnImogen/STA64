# Roots mission API batch L1 and the v1 shot-handle rule (#2126)

## Follow-ups

- [ ] A handle from `Entity.add` (a spawn request) does not follow its unit's successor when the engine later replaces that unit on the Fleet Operations hook profiles; handles found by `EntityFinder` or handed to hooks do. Give resolved spawn handles the unit's shared reference. (#2028)
- [ ] Condition monitor hooks: same-bucket hook ids run next to each other in the loader; STA64 runs insertion order. The loader keeps a monitor's hooks in a small string-keyed hash map and walks a copy, so the order is the order added except that a hook whose id lands in the bucket of an earlier hook runs right after it (read from the loader source, static). (#2028)
- [?] Bench check of the hook order with two hook ids that collide in the loader's map: does the second run right after the first, as read? (#2028)
- [ ] `Camera.target` reads the last Vector a script centred on; centring on an entity or a path point leaves it as it was. Decide whether those centres should read back too (still deterministic: the scripted place, not the live camera). (#2028)
- [ ] `Entity.Type.BackgroundPlanet` and `Entity.Type.ConstructionObject` match no class label yet; the trading station, repair ship and mine array follow the loader's class tree because their engine constructors were not traced. Read the labels from the executable. (#2028)
- [ ] Read-only shot handles after alpha (#2124): `EntityFinder`, the entity hooks and `isType` over the shots, and the shot members as reads. Until then the shot classes read nil and are counted. (#2124)
- [ ] `Debug.commandLine` answers `mods/` without the folder, as the folder name is local. If the host's pack list ever reaches the mission in the session setup (and the replay), answer `mods/<folder>/` from it. (#2028)
- [ ] `entity.name` of a wormhole answers a script-written name (saved, #2125) or ""; the loader answers the gate's display name when no script named it. Trace where the engine takes it from, then answer it from content or sim state, deterministically. (#2028)
