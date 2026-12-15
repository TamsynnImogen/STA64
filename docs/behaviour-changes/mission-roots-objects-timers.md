# PR #0000: Roots mission scripts: entity fields, finders, timers and cinematic callbacks behave as in the original

Evidence grade: read from the executable, static (the Roots Lua mission loader: its callback, method and
property names and its callback error texts). What each settable field does in the original is not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Cineractive.active = true` | every Lua mission (MMM) | no mission callback | calls `cineractiveBegin(self)` of each registered mission object at once, inside the assignment; an error in it is logged and does not reach the assigning script | the loader calls the mission's begin callback on every start |
| `cineractiveBegin` of a registered mission object | every Lua mission (MMM) | ignored, whatever its value | must be a function or nil, as `cineractiveUpdate` and `cineractiveFinish` must; `MMM.register` refuses other values | same rule as the other optional callbacks |
| `Timer:hook(id, receiver, fn, arg)` with a non-nil receiver | every Lua mission (MMM) | raised ("non-nil hook condition is unsupported") and aborted the hook | accepted; the callback is called as in the nil form, the receiver is unused | the loader's timer hook keeps a receiver object; what it passes from it is not established |
| `EntityFinder(object)` where the object has an `evaluate` method | every Lua mission (MMM) | raised ("predicate must be a function") | each candidate is tested with `object:evaluate(entity)` | the loader calls `evaluate` on finder objects |
| `entity.link`, `entity.expireOnClose`, `entity.deltaRoll`, `entity.deltaYaw`, `entity.deltaPitch`, `player.useWormholes` assignments | every Lua mission (MMM) | raised ("attempt to set an unknown field") and aborted the hook | accepted and counted as unsupported (no effect yet) | the loader defines these as settable fields of its wormhole, nebula and player classes |
| `Color(r, g, b)` | every Lua mission (MMM) | a permissive stub, counted as an unbound global | a colour value with `r`, `g`, `b` as given; other argument forms raise | the loader binds a `Color` class |
