# PR #2148: Roots engine systems and replace match the original

Evidence grade for every row: read from the executable, static (the Roots engine runs the stock Armada II system routines unchanged; the Roots loader writes the raw fields).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `craft.systems.*.permanentDisable` read | Fo4 | true for any system switched off other than by a script's `active = false` (a destroying hit, derelict, an Armada II `Disable*` call) | the flag alone: set by a script write or an Armada II `Disable*` call, not by a hit or a timed disable | the engine keeps timed and destroyed states apart from the flag |
| Armada II `Disable*` call | Fo4 | switch only | also sets (disable) or clears (enable) the permanent-disable flag | the call is the engine's permanent-disable routine |
| `craft.systems.*.active = true` on a destroyed system | Fo4 | refused: stayed off until repaired whole | switched on at zero hit points, destroyed latch dropped | the loader writes the flag raw and no update switches an online system off |
| repair of a permanently disabled system | Fo4 | passive repair skipped it only while off without the latch; yard and nebula repair mended it and switched it on | no passive, yard or nebula repair mends it or switches it on; a script's hit point write still mends it raw | every repair routine skips a system with the flag |
| passive repair of a damaged system a script's `active = false` took off | Fo4 | held, no mending | mended; back on once whole | passive repair does not look at the online flag |
| `entity:replace` motion | Fo3, FleetOps4, Fo4 | copied whenever the new craft's engines were not switched off | also needs the new class to give its engines hit points | a system without hit points starts offline and never comes online |
| `entity:replace` experience | Fo4 | remainder below zero dropped | kept below zero (and saved) | the hook subtracts without a clamp |
