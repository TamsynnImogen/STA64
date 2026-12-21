# PR #2425: Level smooth-control pitch aim at the combat ceiling and floor

Evidence grade: read from the Armada II executable, static (FO3, FO4 and Roots derived).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `pitchOmega`, `pitchAlpha`, `SHIP_COMBAT_CEILING`, `SHIP_COMBAT_FLOOR` | Sta2Classic, Fo3, FleetOps4, Fo4 | Move goals kept any height, and a smooth-control craft above `SHIP_COMBAT_CEILING` aiming up (or below `SHIP_COMBAT_FLOOR` aiming down) kept pitching toward a goal beyond the bound. | Move goals, path points and build exits are clamped to `[SHIP_COMBAT_FLOOR, SHIP_COMBAT_CEILING]` (Armada II executable plain defaults when absent), and a smooth-control craft's vertical aim is zeroed before the direction servo runs when above `SHIP_COMBAT_CEILING` aiming up or below `SHIP_COMBAT_FLOOR` aiming down (`face` and `pursue` legs stay unbounded). | Matches the Armada II executable (read from the Armada II executable, static; FO3, FO4 and Roots derived). |
