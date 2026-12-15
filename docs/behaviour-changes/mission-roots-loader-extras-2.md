# PR #0000: Roots loader extras for mods, part 2: AI control, acceleration, replacement hook and class objects

Evidence grade: read from the executable, static (the Roots Lua loader's source and binary; `Path.remove` checked in the Roots loader binary, the race numbering, the class's unit name and the appended script interface slot in the engine and the Fleet Operations hooks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `entity.class` | Roots Lua missions | the class label as a string | the class object: `label`, `odf`, `name` (the ODF's `unitName`) | the loader returns its class object |
| `GameObjectClass.name =` | Roots Lua missions | (no class object) | counted, no effect (deliberate until a ruling on class data at run time; the loader renames the class for every unit of it) | waits on a ruling |
| `Player.isAI` | Roots Lua missions | always false | the seat's AI-team flag (`IsAITeam`) | the loader asks the engine's AI-team test |
| `entity.aiControlled` | Roots Lua missions | stored on the handle | the owner's AI-team flag | the loader's property |
| `entity.accel`, `entity.alpha` | Roots Lua missions | stored on the handle | read back what a script wrote, the zero vector before; no effect on motion (a hover craft in the original reports its controller's last value instead: interim) | the engine's controllers recompute or ignore the fields |
| `Path:remove(i)` | Roots Lua missions | counted stub | the loader's removal, bug-compatible: it copies a byte count equal to the number of points, so the last point goes whatever `i` is and the first bytes of the list come from the copy | the loader's code, the same in the Roots binary |
| `Race.number`, `Objective.text`, `Monitor.find`, `Monitor.getAll`, `Resources.Type.*`, `Map.min`, `Map.max` | Roots Lua missions | counted stubs, or nil (`Map`, `Resources`) | bound as the loader binds them | the loader's bindings |
| `Map.min =`, `Map.max =` | Roots Lua missions | (no `Map`) | counted, no effect (deliberate until a ruling on map bounds at run time; the loader moves the bounds and rebuilds the minimap) | waits on a ruling |
| `hook.hookType` (entity and monitor hooks), `hook.pattern` (text input hooks) | Roots Lua missions | read from a copy; a write stayed on that copy | a write changes the hook | the loader's hook objects are the hooks |
| `GetReplacementChild(h)` | Fleet Operations 3.x, Evolution and Roots mission DLLs | the converter stopped at the call (unknown slot); no binding | named by the converter; 0 for a live `h`, else the live successor through replacements | the slot the Fleet Operations hook appends |
