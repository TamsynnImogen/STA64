# PR #2253: Specials: the probe torpedo per game

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Non-special `areacannon` with `probetorpedo` ordnance | Sta2Classic, Fo3, FleetOps4, Fo4 | Fired nothing from an effect object; on a craft it fired as a weapon without damage at enemies | Fires one probe from the carrier at each craft and station in reach (not itself, up to `maxTargets`, past `hitCondition`), or one at a point its range away with none; never as a regular weapon | The engine's area launcher builds its ordnance per target hit (read from the executables, static) |
| Probe torpedo (`rangeScan`, `lifeSpan`, `shotSpeed`) | Sta2Classic, Fo3, FleetOps4, Fo4 | Not modelled | Flies toward the craft it was fired at (straight on once that is gone) and stops at the point it was fired at; scans `rangeScan` (absent: the engine's default) for its owner's team as a craft's sensors do, live and explored, until `lifeSpan` from launch (none: for ever) | The probe carries a craft's scanner (read from the executables, static) |
| `detectCloak` on a probe | Fo4 | No effect | A non-zero whole number makes the probe see fully cloaked craft in its scan | Roots copies the key into the probe's scanner (read from the executable, static) |

Armada I and Native are unchanged.
