# PR #2043: Mission action calls for mods follow each game

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Patrol(unit, path)` (A1, A2) | all | Looped only the patrolling unit; the path itself was unchanged | Also marks the named path as looping, before the unit is checked: a later `Goto` along that path by any unit patrols it, even when the patrolling handle was dead | The engines keep the path type on the shared path and `Patrol` sets it first |
| `Goto(unit, path, ...)` along a looping path (A1, A2) | all | Flew the path's points once | Patrols the path (loops back to the first point) once `SetPathType(path, 2)` or a `Patrol` marked it; other path types stay one-way; a `Goto` with warp patrols without the warp leg (TODO line) | The engines read the path type as the unit flies; only 2 loops |
| `Load_Rules` / `Load_Action_Scripts` failure value (A1) | Sta1Classic | Returned 0 | Return -1 | The original's failure status; 0 can be a valid id there |
| `ReplaceObject(h, odf)` with an unknown ODF (A2) | all | Not bound | Returns 0 and keeps the object | Deliberate deviation: the stock engine deletes the object, then crashes on the failed build; the Fleet Operations hook checks first. STA64 never crashes and never loses the object |

