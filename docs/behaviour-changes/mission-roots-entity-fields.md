# PR #NNNN: Roots mission scripts: wormhole fields, handle fields, timers, finders and colours follow the Lua loader

Evidence grade: read from the executable, static (the Roots Lua mission loader and its Lua binding
library; the wormhole setters in the Armada II engine).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `wormhole.link = other` | every Lua mission (MMM) | accepted, no effect, counted as unsupported | links the two gates when both are wormholes (the Armada II partner edit); nothing otherwise; reads back on that handle | the loader calls the engine's partner setter |
| `wormhole.expireOnClose = b` | every Lua mission (MMM) | accepted, no effect, counted as unsupported | arms the gate's expiry on close whatever `b` is, `false` included (bug-compatible) | the engine's setter writes 1 whatever it is given |
| `player.useWormholes = b` | every Lua mission (MMM) | accepted, no effect, counted as unsupported | the team's wormhole travel switch, the edit of Armada II's `EnableWormholeTravel` | the loader writes the same team byte |
| `deltaRoll` / `deltaYaw` / `deltaPitch` = 0 | every Lua mission (MMM) | counted as unsupported | stored, not counted (the loader zeroes the spin weights at mission start); other values still counted | the loader's own start rule |
| a field the class does not have, on an entity, player, `Objectives` or timer handle (`Objectives.show` among them) | every Lua mission (MMM) | write raised ("attempt to set an unknown field") and aborted the hook | stored on that handle and read back; another handle of the same unit does not see it | luabind stores unknown fields per instance and never raises |
| `EntityFinder` filter that raises | every Lua mission (MMM) | the error aborted the search and the hook | logged and counted as passed: the other filters still decide | the loader logs the error and treats the filter as passed |
| `Timer:hook(id, receiver, fn, arg)` with a receiver that is not nil or false | every Lua mission (MMM) | `fn(timer, hook)` | `fn(receiver, timer, hook)` | the loader passes the receiver first |
| `hook.argument` of a timer hook given nil | every Lua mission (MMM) | the hook id | nil | the loader keeps the argument as given |
| `Timer:hook` with an id the timer already has | every Lua mission (MMM) | raised ("duplicate hook id") | returns false; the first hook stays (a new hook returns true; `unhook` returns whether it removed one) | the loader's return values |
| `Timer(id, ...)` while a timer with that id runs | every Lua mission (MMM) | raised ("duplicate id"); a stopped id re-used that timer's slot, so an old handle drove the new timer | always a new, independent timer; old handles keep their own; `Timer.find(id)` returns the first running one, else the latest; `Timer.getAll()` lists every timer made | the loader appends a new timer with no lookup |
| `Color(...)` | every Lua mission (MMM) | `(r, g, b)` only; `tostring` gave `Color(r, g, b)` | also `Color()` and packed `Color(0xRRGGBB)`; `+`, `-`, `*`, `/`, `Color.lerp`; no clamping; `tostring` gives `r,g,b` | the loader's colour class |
