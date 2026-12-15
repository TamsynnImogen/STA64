# PR #2067: Roots loader class objects for mods: read-only class fields

Evidence grade: read from the executable, static (the Roots Lua mission loader binary and its
published source; the Armada II class constructors and the Roots hook's repair ship class).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `entity.class.repairRate` on a repair ship | every Lua mission (MMM) | a permissive stub, counted as an unbound field | the class's `repairRate`, the engine's default when the ODF has none | the loader's class factory gives a repair ship's class its repair ship class object |
| `entity.class.repairRate` on any other class | every Lua mission (MMM) | a permissive stub, counted | nil | the property exists only on the repair ship class object |
| `entity.class.radius`, `gravityRadius`, `eventRadius`, `gravityForce`, `rotation`, `scaleSize`, `rotationSpeed`, `damage`, `lifetime`, `scalingStepSize`, `scalingCount` | every Lua mission (MMM) | a permissive stub, counted | nil, not counted | the loader's `class` property builds a plain class object for every terrain object; its area-effect, black hole, latinum nebula, scrap and utritium ball class objects are built only by the object wrappers' own class getter, which nothing calls |
| assignments to any of the twelve class fields above | every Lua mission (MMM) | stored on the stub, no effect | accepted and counted as unsupported, no effect | a class edit changes the class for every unit of it, which waits on a ruling |
