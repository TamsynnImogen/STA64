# PR #2095: Close out todo items: done, duplicate and accepted (triage 2026-12-15)

Evidence grade: mixed; per row (read from the executable, static / measured / not measured as each todo item states). No code changes: these are existing deviations that the triage accepted as deliberate and that are now recorded here.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Admiral's Log save button | all | the original writes its own file and shows a one-button popup | STA64 keeps its own text export and status line | deliberate deviation (read from the executable, static) |
| Admiral's Log background | Fleet Operations hooks | the hooks replace the window background and paint the title | STA64 draws the layout background in every profile | deliberate deviation (read from the hook, static) |
| selection size | Armada I | the original selects at most eight units | STA64 selects more; the panel draws the first eight | deliberate deviation (measured, read from the executable) |
| unknown event name in a voice slot | Armada I, Armada II | the table's first event plays | silence | deliberate deviation (not measured) |
| `SELECTION_CIRCLE_*`, `USE_LIGHTING_FOR_SELECTION` | Armada I | read by the header, never used by the engine | parsed, not honoured | the engine ignores them (read from the executable, static) |
| failed-objective colour | classic looks | the original has no failed state | failed objectives show as open | deliberate deviation (not measured) |
| nebula damage with directional shields | options | the originals have one pool | the first pool is hit | STA64 option, no original behaviour (not measured) |
| `Add_Team_To_Group` | Armada I mission API | adds the rule-engine character to a group whose callbacks may attach AI rules | bookkeeping only | known deviation (read from the executable, static) |
| `GetInputControlPointer`, `MonitorInputControls` | mission Lua | per-client input values | reads 0, no callback | per-client input stays out of lockstep Lua (ADR decision) |
| `Path:remove`, `Vector.cross` | Roots mission Lua | loader bugs | kept bug-compatible | bug-compatible by decision; opt-in later |
| nebula lights | all | no limit | at most eight lights reach the hulls | deliberate limit (not measured) |
| black hole cast by an immortal caster | all | no such test | refused | the cast removes the shooter (STA64 rule since #1471) |
| `replacementFindOpenSpot` | Fleet Operations | the engine's open-spot routine | STA64's own ring search | deliberate substitute (not measured) |
| stop key labels | all | pair read from the table | STA64's own stop key in every case | deliberate choice |
| `shotInfo` name length | all | fixed-size field cuts long names | the whole name | harmless edge (read from the executable, static) |
| `backwardAccel` absent | Fleet Operations | value undefined | the forward acceleration | original leaves it undefined |
