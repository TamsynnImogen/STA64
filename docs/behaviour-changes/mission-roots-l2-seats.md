# PR #2123: Roots mission API batch L2: seats and session, deterministic slotType

Evidence grade: read from the executable, static, and from the mission loader's source.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Player.slotType` | all | `"Human"` for the seat local to the machine running the script, `"None"` for every other seat | the seat's lobby kind as the loader's number, taken from the shared game setup: human seats (any machine) `Human`, computer seats by level, a mission's own computer seat `AI_Normal`, a seat the game does not have `None` | the old answer differed between machines, which breaks lockstep; the original answers the team's slot kind |
| `SlotType.*` | all | strings equal to their names | the loader's numbers | `slotType` answers numbers, and scripts compare the two |
| `Player.isAI` | all | true for an AI team, whether or not its AI is switched on | true for an AI team whose AI is switched on; `isAI = b` switches both flags and the seat's lobby kind (before: no setter) | the loader's getter and setter |
| `Player.maxOfficers = n` | all | stored as a number of zero or more (a negative write stored zero, a fraction kept) | stores the whole number as written, negative values included, and reads it back; the officer cap treats a negative limit as zero; a saved game may hold a negative limit | the loader stores a whole number with no check |
| `Game.gameSpeed` | all | answered 1 (the slowest setting); every write counted | answers the profile's default speed setting (Roots: `cfgDEFAULT_GAMESPEED`, other profiles the compiled default); a write below one is ignored without being counted; a Roots header that sets either game-speed key moves the content digest | the session speed in the original's setting units; the session speed itself does not reach scripts yet |
| `Map.min.y`, `Map.max.y` | all | the map's own lower and upper bound | the combat floor and ceiling (`SHIP_COMBAT_FLOOR`, `SHIP_COMBAT_CEILING`; where unset, interim defaults: the Armada I engine's, the Armada II ones are not read) | the original's terrain corners carry the match's combat floor and ceiling |
| `TextInput.text`, `TextInput.active` | all | not bound | `""` and false on every machine | the line being typed and the open chat box are each machine's own input, which lockstep mission Lua cannot read |
| `craft.shieldsValue = x` above the maximum | all | fills the shields to the maximum (unchanged) | unchanged; recorded as a deliberate difference: the original stores the value as written | STA64's shield pools stay within their maximum; no script use of an over-maximum write is known |
