# PR #2126: Roots mission API batch L1 and the v1 shot-handle rule

Evidence grade: read from the loader source (`EntityFinder`, condition monitors, `Game.updateTime`, `Debug.commandLine`, `Camera`, `Entity.Type` numbers, the shot classes); read from the executable, static (the engine's craft and producer classes, replacement links, `Race.find` by number).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `EntityFinder:find(n)` with a number | all | the number was a player filter | the number is the most matches to return; the search stops at the n-th match, so later candidates are not filtered; a number below one returns every match. `findOne` keeps the player filter | the loader's counted form |
| `EntityFinder:findOne()` with filter functions | all | every candidate was filtered, the first match returned | filtering stops at the first match | the loader's `findOne` is the counted form with one |
| `Monitor(id, ...)` with an id a monitor already has | all | raised | makes another monitor; `Monitor.find` answers the first running one | the loader keeps a list, not a map |
| `Monitor(id, state, table, fn, arg)` and `monitor:hook(id, type, table, fn, arg)` with a table | all | raised | the condition is called `fn(table, monitor, arg)` when the table is not nil, the hook `fn(table, monitor, hook)` when it is truthy | the loader's receivers |
| `monitor:hook` with an id the monitor already has | all | raised | dropped silently; the first hook stays | the loader's hook map |
| `monitor:unhook(id or hook)` | all | answered nothing; took only an id | answers whether it removed a hook; takes a hook object too | the loader's return value |
| `monitor.hooks` | all | the number of hooks | a table of the hook objects by id | the loader's getter |
| `monitor:stop()` on a stopped monitor | all | did nothing | runs the `OnStop` hooks again | the loader has no running check |
| `Game.updateTime` above zero | all (scripts that set it) | only timers, condition monitors and the registered callbacks waited for the update pass | text input, entity hooks and event monitors wait for it too; the events of the ticks in between reach them at the pass | the loader's single update pass |
| Handles of a unit the engine replaced | Fo3, FleetOps4, Fo4 | kept naming the unit that was gone (only its hooks moved) | every handle names the successor from the update pass that sees the replacement | the loader's reference is shared by all handles of a unit |
| `entity.name` of a craft no script renamed | all | `""` | the name the simulation drew from `possibleCraftNames`, with the repeat suffix; `""` when it drew none | the loader reads the engine's craft name |
| `entity.name` on classes other than craft and wormholes | all | read the script's name, a write was a rename edit | an unknown field: a write stays on that handle, a read answers it or the counted stub | the loader binds `name` on craft and wormholes only |
| `Entity.Type.*` | all | strings (the type names) | the loader's numbers; `isType` and the finder's `type` take them (the names still work) | scripts compare and store the numbers |
| `isType(Entity.Type.Craft)` | all | false for planets, research pods, planet mining bases, mining stations, cargo ships and colonies (the mining station and cargo ship were looked up by labels the engine does not use) | follows the engine's craft classes by class label | the engine's craft constructor sets the craft type on all of them |
| `isType(Entity.Type.Wormhole)` and the terrain types | all | never true for a wormhole gate; terrain types matched only their own label | true by the engine's class labels (wormhole, area effect and terrain classes) | the gate's class label is not the type name |
| `Debug.commandLine` | all | always `""` | `mods/<folder>/` for the mod the game runs, `""` without one; `include` and `Objectives.load` paths that start with it still resolve | the loader's answer; STA64 mounts the mod into one tree |
| `Camera.target = v` | all | raised (no setter) | centres the camera on `v`, as `Camera:center(v)` | the loader's property setter |
| `Camera:center(path, index)` | all | raised | centres the camera on that path point (the Armada II `CenterCamera` path form) | the loader's third form |
| `Race.find(number)` | all | raised | the race with that `number` (its place in the race list), nil when none | the engine's find by number |
| Shot classes (`Ordnance`, `Explosion`, `Beam`, `Phaser`, `BeamToggle`, `Missile`, `PhotonTorpedo`, `Bullet`, `Artillery`, `PulsePhaser`, `OrdnanceDamage`) | all | permissive stubs (any member a callable stub table) | no shot handles in v1, read-only handles after alpha (#2124): every member reads nil and a write changes nothing, both counted; `OrdnanceDamage.DamageFlags.*` are bound with the loader's values | Cedric's ruling of 2026-12-15 (#2124) |
