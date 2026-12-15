# PR #2046: Roots mission calls: the remaining loader functions follow the original

Evidence grade: read from the executable, static (the Roots Lua loader's source and binary).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Entity.movementAutonomy =`, `Entity.specialWeaponAutonomy =` | Roots Lua missions | accepted, counted as unsupported, no effect | sets the craft's level, for any owner, without a Stop; reads give the level | the loader calls the engine's level setter |
| `Player.name =` | Roots Lua missions | accepted, counted, no effect | names the seat; every handle reads the name | the loader writes the team's name |
| `Game.allowSave` read | Roots Lua missions | true | false, whatever was set | the loader's getter answers false |
| `Game.allowSave =`, `allowWarp =`, `ferengiCanSteal =`, `ferengiCanTrade =` | Roots Lua missions | stored on the table, no effect | the save switch and the Armada II switches of the same names | the loader's setters call those engine switches |
| `EntityFinder(table)` | Roots Lua missions | a plain table with `evaluate` was an object filter | a plain table is a list of filters; only a class instance is an object filter | the loader's constructor iterates a table |
| `EntityFinder(number)` and an object without `evaluate` | Roots Lua missions | an error, or every candidate failed the filter | no filter: every entity matches | the loader's constructor makes no filter |
| `MonitorHook.Type.*` | Roots Lua missions | `OnTrue` only (a string); other kinds raised | the loader's numbers; `OnFalse`, `WhileTrue`, `WhileFalse` fire on each poll, `OnStop` on `stop()` | the loader's monitor picks one kind per poll |
| A condition monitor whose condition raises | Roots Lua missions | state unchanged, no hooks | counts as false (its `OnFalse` / `WhileFalse` hooks run) | the loader returns false on a condition error |
| `giveOrder(Order.RedAlert / YellowAlert / GreenAlert)` | Roots Lua missions | counted as unsupported, no effect | the alert order, as the player's buttons give it | the loader sends the command for the unit itself |
| `path:append`, `prepend`, `set` | Roots Lua missions | counted stubs | change the path's points; a new name becomes a path with its first point (deliberate deviation: the loader makes the empty path at `Path(name)`; STA64's own `Path.exists` has no loader counterpart and keeps answering false for a path without points) | the loader edits the engine path |
| `entity.systems`, `entity:replace`, `entity:hook`, `Player:racePostLoad`, `Matrix`, `UI.Justify` | Roots Lua missions | counted stubs | bound as the loader binds them | the loader's bindings |
