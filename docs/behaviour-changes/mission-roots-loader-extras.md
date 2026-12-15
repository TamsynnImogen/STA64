# PR #2061: Roots loader extras for mods: vectors, entity, player, race and wormhole fields

Evidence grade: read from the executable, static (the Roots Lua loader's source and binary; `Vector.cross` and `Race.instantActionSlot` checked in the Roots loader binary, the alert setter in the Roots engine).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Vector.length` | Roots Lua missions | a method, `v:length()` | a property, `v.length`; `v:length()` raises | the loader binds it as a property |
| `Vector * Vector` | Roots Lua missions | the dot product | raises; `v:dot(w)` is the dot product | the loader has no such operator |
| `number * Vector`, `Vector + number` | Roots Lua missions | scaled the vector / raised on a field read | raise | the loader binds `Vector * number` only |
| `Vector:distance(w)` | Roots Lua missions | the distance | not bound (nil, as any unknown name) | not a loader name |
| `Vector:cross(w)` | Roots Lua missions | counted stub | the loader's formula, x component `y*w.y - z*w.y` (bug-compatible; the Roots binary has the same code) | the loader's method |
| `Vector:normalize`, `lerp`, `dot`, `lengthSquared`, `Vector / number`, `Vector * Matrix` | Roots Lua missions | counted stubs or raised | bound as the loader binds them | the loader's bindings |
| `Craft.shieldsValue =` | Roots Lua missions | stored on the handle | the shields as an amount, kept within the maximum (deliberate: STA64's shield pools never exceed it; the loader writes the raw value) | the loader's setter |
| `Entity.hide`, `underAttack`, `specialEnergy`, `specialEnergyValue` (read), `Craft.impulseSpeed`, `Craft.alert` | Roots Lua missions | counted stubs, or stored on the handle | bound on the existing edits and queries | the loader's properties |
| `Wormhole.owner` read | Roots Lua missions | the unit's owner | the gate's team (nil until a script sets one) | the loader reads the gate's team |
| `Wormhole.owner =`, `deleteOnTransport`, `status` | Roots Lua missions | stored on the handle | the gate team, the delete-on-transport switch, the gate state | the loader's properties |
| `Player.resources.tritanium`, `collectiveConnections`, `supply` | Roots Lua missions | counted stubs | latinum, metal, biomatter | the loader's aliases |
| `Player.resources.officers` | Roots Lua missions | counted stub | nil | the team container has no such name |
| `Player:getAmountTraded`, `UI:showTradesTo`, `Camera:zoom`, `TextInput.hooks`, `TextInput:hook` with four arguments | Roots Lua missions | counted stubs, or raised (four-argument hook) | bound as the loader binds them | the loader's bindings |
| `Race.boardingStrength`, `repairStrength`, `displayName`, `instantActionSlot` | Roots Lua missions | counted stubs | the race ODF's values | the loader reads the race record raw |
| `Game.updateTime` | Roots Lua missions | stored on the table, no effect | spaces the update passes (timers, condition monitors, registered callbacks) | the loader's update gate |
| `Debug.commandLine` | Roots Lua missions | counted stub | `""` always (deliberate: the loader answers `mods/<name>/` from its `/mod` switch; STA64 mounts mod files into one tree, so paths need no prefix) | the loader's property |
| `Camera:project(v)` | Roots Lua missions | counted stub | the zero vector always (deliberate: the loader answers the local camera's screen point; mission Lua runs in lockstep and replays, so STA64 answers what the loader answers without a camera) | determinism; Cedric's ruling |
