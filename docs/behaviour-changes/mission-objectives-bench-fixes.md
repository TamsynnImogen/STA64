# PR #2045: Mission end timing and minimap marks follow each game

Evidence grade: read from the executable, static (the Armada I mission end and the Armada II
minimap mark and grid calls), the Roots Lua loader's source (its minimap mark), and measured on the
original (the Armada II ring's look and the grid's return after a cineractive).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `SucceedMission(time, text)` / `FailMission(time, text)` | Armada I | the mission was marked finished at the call; the first call's outcome was kept and the host waited until `time` | the call records the end and the mission keeps running; it ends on the first tick the game clock (which stands still while a script pauses the world) is past `time`; a later call replaces an earlier one; a cheat can still override an end that is not yet due; the client's outcome (debrief, retry) comes when the end is due and the mission then closes with no further wait | the original stores the time as given and ends once its clock is strictly past it |
| `MinimapMessage(object, radius, step)` / `MinimapMessage(path, radius, step, point)` | Armada II, Fleet Operations, Roots mission DLLs | nothing drawn (counted as an unhandled presentation request) | a thin white ring on the minimap at the object or path point, `radius + 1` units out, one unit smaller every `step` seconds, gone after `radius` steps; a new call restarts it; nothing in the 3D view, no text, no sound | the engine's mark routine is Armada I's and does nothing else; a ring of this look measured on the original |
| `UI:addMinimapMark(position, radius, step, colour)` | every Lua mission (MMM) | unbound name (stub, counted as unsupported) | the same ring at the `Vector`, in the `Color` given (channels kept between 0 and 1) | the loader hands the engine the same mark with the colour |
| `GridVisible(shown)` | Armada II, Fleet Operations, Roots mission DLLs | no effect, counted as an unhandled presentation request | no effect and not counted; the grid still hides during a cineractive and comes back with the normal view afterwards without a script call | the engine's script call returns at once; the grid's return measured on the original |
