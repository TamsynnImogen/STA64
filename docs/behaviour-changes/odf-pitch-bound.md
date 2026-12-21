# PR #2425: Level smooth-control pitch aim at the combat ceiling and floor

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `pitchOmega`, `pitchAlpha`, `SHIP_COMBAT_CEILING`, `SHIP_COMBAT_FLOOR` | Sta2Classic, Fo3, FleetOps4, Fo4 | A smooth-control craft above `SHIP_COMBAT_CEILING` aiming up, or below `SHIP_COMBAT_FLOOR` aiming down, kept pitching toward the goal beyond the bound. | The vertical component of the craft's aim is zeroed before the direction servo runs when above `SHIP_COMBAT_CEILING` aiming up or below `SHIP_COMBAT_FLOOR` aiming down, so the craft flies level there. | Matches the Armada II family executables and Fleet Operations hooks (read from the executables, static). |
