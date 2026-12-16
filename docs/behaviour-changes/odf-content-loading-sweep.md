# PR #2133: content loading from the per-game sweep follows each game (Roots first)

Evidence grade for every row: read from the executable, static (the stock
engines and the Fleet Operations hooks), except where a row says otherwise.
Armada I is paused: its rows are unchanged unless named.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| XML tech tree booleans | Fo4 (Roots) | only `true`/`false`/`1`/`0`; any other number kept the default | any number (non-zero is true) or `true`/`false` in any case, as in FleetOps4 | Roots runs the Fleet Operations 4 hook's reader |
| `race` on `<object>` (XML tech tree) | Fo4 (Roots) | a race requirement | ignored; `race` counts on `<requirement>` only | same reader |
| requirement `<obj>` naming no class (XML tech tree) | FleetOps4, Fo4 | an unmet condition that blocked the build | not added to its requirement | the hook reader skips a name that resolves to no class |
| Roots settings folder in the install | Fo4 (Roots) | its files were indexed as base content under the folder's own path | a mod's copy (`mods/<name>/` under it) mounts as that mod layer's lowest loose root; the folder's root (saves, logs, settings) and save or log files in a copy never mount; other profiles ignore the folder | the Roots hook's file system loads a mod's copy; hook behaviour rebuilt as a native rule (ADR 0004 D2, D6) |
| `weapon#` after a gap, `weapon0` | every game profile | armed | never armed: slots are read from 1 and stop at the first absent number (shipped Fleet Operations and Roots data has gaps, so some units carry fewer weapons) | the class reader's slot loop |
| resource marker swap at map start | Sta1Classic, Sta2Classic | placed as its moon variant | placed as its own class | the swap is the Fleet Operations hooks' replace weapon |
| `GAME_OPTIONS_WARP` in `RTS_CFG.h` | every profile | `0` switched warp off for the content | not read; warp follows the match options | no engine has the name; the Fleet Operations hooks read it into a value nothing uses |
| `maxCrewGain` on a non-starbase station | Sta2Classic, Fo3, FleetOps4, Fo4 | added to the team's crew capacity | ignored | only the starbase class reads it |
| `maxCrewGain` absent on a starbase | Sta2Classic, Fo3, FleetOps4, Fo4 | nothing added | the class's built-in default | the starbase class constructor |
| `orbitTime` absent (class `p_mining`) | Sta2Classic, Fo3, FleetOps4, Fo4 | no orbit | the class's built-in orbit time | the class constructor's root value |
| `pathing_cost` absent (nebula) | Sta2Classic, Fo3, FleetOps4, Fo4 | `NEBULAE_PATHING_COST` | open space (`DEFAULT_TERRAIN_VALUE`); a nebula the content does not know too | no Armada II engine reads `NEBULAE_PATHING_COST` |
| `range`, `shotDelay` absent (weapon) | Sta2Classic, Fo3, FleetOps4, Fo4 | zero | the weapon class's built-in root values | the weapon class constructor |
| `rangeScan` absent (craft) | Sta2Classic, Fo3, FleetOps4, Fo4 | zero | the craft class's built-in root value | the craft class constructor |
| `requiredAlliedRace` | Fo3 | compared without case | resolved at load with exact case against the race files' `name`; the race numbered first is no requirement; an unknown name warns and is dropped (the original stops loading: STA64's interim) | the hook takes the race number from the engine's race lookup |
| `canWeBuildInHere` | Native | read into the content (and its digest) with no effect | not read | Native's site rule has no use for it (STA64's own profile; not an engine rule) |
| formation file with a value that fails | Sta2Classic, Fo3, FleetOps4, Fo4 | the bad row skipped, the rest kept | the whole file dropped (warning names file and line) | the engine's formation parser refuses the file |
| formation rows | Sta2Classic, Fo3, FleetOps4, Fo4 | one or more whole rows per line | a stream of values, eleven to a row, across lines | the engine's free-form parser |
| repeated `m_formationID` | Sta2Classic, Fo3, FleetOps4, Fo4 | the file first by id and path kept | the file read last (name order without case over the merged folder) replaces the earlier | the engine stores each file in its id's slot unchecked; the hooks list the merged folder sorted by name |
| packed `info.ini` of a mod with several root `.sta` files | every profile | the mod list took the first archive in lower-case order | byte order, as the mount and the chain read already did (not an engine rule: STA64's mount, ADR 0004 D6) | listing, load order and mount must agree |
| manifest dependency that is a link leaving the mods folder | every profile | mounted | refused with an error naming the dependency (STA64's rule, ADR 0004 D1, D6) | the same rule a `ParentMod` entry follows |
| link to a sibling mod in the manifest order | every profile | a second claim to the mod's id (duplicate-id error) | the same mod | STA64's rule |
