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
| `GetInputControlPointer`, `MonitorInputControls` | mission Lua | per-client input values | reads 0, no callback | per-client input stays out of lockstep Lua (ADR decision) |
| `Path:remove`, `Vector.cross` | Roots mission Lua | loader bugs | kept bug-compatible | bug-compatible by decision; opt-in later |
| nebula lights | all | no limit | at most eight lights reach the hulls | deliberate limit (not measured) |
| black hole cast by an immortal caster | all | no such test | refused | the cast removes the shooter (STA64 rule since #1471) |
| `replacementFindOpenSpot` | Fleet Operations | the engine's open-spot routine | STA64's own ring search | deliberate substitute (not measured) |
| stop key labels | all | pair read from the table | STA64's own stop key in every case | deliberate choice |
| `shotInfo` name length | all | fixed-size field cuts long names | the whole name | harmless edge (read from the executable, static) |
| `backwardAccel` absent | Fleet Operations | value undefined | the forward acceleration | original leaves it undefined |
| `cfgTIMELINE_FREQ` not positive | all | the original snapshots the log timeline every step | STA64 keeps the default interval | harmless edge, a timeline per step is never useful (read from the executable, static) |
| `turnControlSquared` fractional value | all | the original reads a fractional value as false | any non-zero number is true | edge nobody plausibly writes; shipped data uses whole values (read from the executable, static) |
| `upgradeLevel` above the original's range | all | higher levels overrun the original's team table | STA64 accepts a wider range | the original's behaviour is a memory overrun (read from the executable, static) |
| `SHOW_SW_AUTONOMY` threshold | all | threshold differs for a small fractional maximum special energy | STA64's threshold | edge, dormant in shipped data (read from the executable, static) |
| race lookup by name; nameless or missing race | all | case-sensitive lookup, first match wins; a placeholder race for a nameless or missing entry | names fold case; such entries are skipped | dormant in every shipped install (read from the executable, static) |
| `cityTextureName`, command ODF keys | Armada I | the engine has no reader | read in every profile | harmless: no Armada I data sets them (read from the executable, static) |
| mining station free unit crew | Armada II family | crew below the unit's cost is not clamped | crew stops at zero | interim clamp; no negative crew shown (read from the executable, static) |
| `timeAtMaxSize=` without a space | Armada I | matched as a line prefix, so the form without a space is ignored | both forms read | STA64's parser keeps no spacing (read from the executable, static) |
| `systemIconLowColor`, all-zero layout colours | Roots | the loader drops the blue channel; an all-zero colour keeps the built-in one | the layout's colour as written | loader quirk, dormant in Roots data (read from the executable, static) |
| out-of-range team numbers in mission calls | mission Lua | the original reads past its tables (undefined) | the call raises and is counted | the original's result is undefined (read from the executable, static) |
| `GetAttackLocation` with two objects at one point | mission Lua | division by zero (NaN) | the call raises and is counted | the original's result is not a number (read from the executable, static) |
| Armada I system repair at yards and by beams | Armada I | one whole point each time the per-point time runs out | continuous repair at the same average rate | same rate; smoother display (read from the executable, static) |
| Armada I weapon, ordnance and explosion class labels | Armada I | a label missing from its own registry creates nothing | classified by `wpnName` or the weapon class list | lenient for mods; stock labels all resolve (read from the executable, static) |
| `crewAffectsWeaponDelay` without crew capacity | Armada I | a ship with no crew capacity counts as fully crewed | units without a crew maximum are skipped | same result with the shipped thresholds (read from the executable, static) |
| asteroid rock reach | all | the model's bounding sphere | half the diagonal of the model's box (slightly larger) | minor (read from the executable, static) |
| mine array target | all | the first enemy the map grid lists | the enemy with the lowest id | deterministic order; not traced further (read from the executable, static) |
| `initialScale` above `maxScale` | all | the effect ends after one step at `maxScale` | clamped to `maxScale`, holds at full reach | edge of malformed data (read from the executable, static) |
| trade and recycle labels | Armada II family | `isBuy` with another resource divides by zero; a zero-rate yard is taken | zero is shown; yards without a rate are skipped | the original's result is a division by zero (read from the executable, static) |
| absent `pitchOmega`; `impulseSpeed` not positive | all | servo values undefined; a control capped at no speed | no pitch servo; the craft stays static | the original leaves the values undefined (read from the executable, static) |
| Armada I nebula light chance not positive | Armada I | division by zero | the nebula gets its light | the original's result is a division by zero (read from the executable, static) |
| wave lights and cloak ripple | all | worked out per vertex | worked out per pixel | deliberate rendering choice (read from the executable, static) |
| construction reveal and worker bee aim | all | first detail level; a random revealed face | richest detail level; the latest revealed faces | differs only for unusual models; a random pick is not reproducible (read from the executable, static) |
| Fleet Operations repair-yard ties | Fleet Operations | float score | STA64's fixed-point score, first tie wins | deterministic sim (read from the hooks, static) |
| hidden object lights | all | not established | an object hidden from the player sheds no light | STA64 choice, no fog leak (not measured) |
| warp routing above or below planets | all | the gate measures in space | the planner is flat, routes round on the map plane | interim, pinned by a test (not measured) |
| fleet leader speed cap | mission API | fleet leaders only | every group leader | same effect for fleet moves (read from the executable, static) |
| `Vector` `==`, unary `-`, `tostring` | Roots mission Lua | identity compare, no unary minus | STA64 additions | harmless extras for scripts (read from the loader, static) |
