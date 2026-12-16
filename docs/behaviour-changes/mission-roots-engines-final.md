# PR #2155: Roots mission Lua: engine systems and replace leftovers closed

Evidence grade for every row: read from the executable, static. The rules come from the stock Armada II system routines; the Fleet Operations 3.x, Fleet Operations 4.0 and Roots executables carry the same code for them (read from the executable, static, same code). Sta1Classic and Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Armada II `Disable*(false)` call | Sta2Classic, Fo3, FleetOps4, Fo4 | switched the system on at once | clears the permanent-disable flag only; the system is back at the next update when whole and no timed disable runs (a class that gives the system no hit points still switches it on at once) | the call is the engine's permanent-disable routine, and only the update brings a system back |
| Armada II `Damage*` call leaving a system at zero hit points | Sta2Classic, Fo3, FleetOps4, Fo4 | system stayed on | switched off and latched until whole, with the system's crew loss, as a hit; the points beyond the system's go to the hull past the shields (an immortal craft keeps its hull floor) | the call runs the engine's system damage routine, which passes the rest on to the hull |
| location roll on a system switched on at zero hit points | Sta2Classic, Fo3, FleetOps4, Fo4 | weighed nothing | weighs its hit percentage unless a timed disable holds it; its next hit takes it out again with its crew loss | the roll weighs every online system whatever its hit points |
| passive repair of a system switched on at zero hit points | Sta2Classic, Fo3, FleetOps4, Fo4 | not mended | mended | passive repair looks only at the hit points |
| cloak hold lifting from a destroyed weapons system being mended | Sta2Classic, Fo3, FleetOps4, Fo4 | weapons back on once below full damage | stay off until whole | a destroyed system comes back only when whole |
| Armada II `Damage*` call on a phase-cloaked craft | Sta2Classic, Fo3, FleetOps4, Fo4 | system damaged | nothing taken, system or hull | the craft's damage routine returns first for a phased craft |
