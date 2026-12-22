# PR #2477: ODF: pitch limits follow the shallow and deep map variants

Evidence grade: read from the Armada II executable, static (FO3, FO4 and Roots derived).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `pitchOmega`, `pitchAlpha`, `SHIP_COMBAT_FLOOR`, `SHIP_COMBAT_CEILING`, `SKINNY_SHIP_COMBAT_FLOOR`, `SKINNY_SHIP_COMBAT_CEILING`, `DEEP_SPACE_SHIP_COMBAT_FLOOR`, `DEEP_SPACE_SHIP_COMBAT_CEILING` | Sta2Classic, Fo3, FleetOps4, Fo4 | Every match used the plain floor and ceiling for the move-goal clamp, the build exit and rally clamp and the pitch aim levelling. | A match set up with a map depth (a new game option, normal by default, ignored by Armada I and Native) uses the shallow, plain or deep pair; an entry the header omits keeps the executable's own value for that pair. The three pairs' keys that the simulation reads are digested when set. A scripted mission's setup leaves the depth normal. | The original's terrain takes the pair its game setup's map depth selects (read from the Armada II executable, static; FO3, FO4 and Roots derived). |
| `GameOptions` map depth | all | no such option | `GameOptions::map_depth`, carried by the lobby state, the start message, the save header, the snapshot and the replay; network protocol 111, save container 9 | the option has to reach every peer and every save |

No default match changes: the depth is normal unless a setup sets it, and the game setup menus do not offer it yet.
